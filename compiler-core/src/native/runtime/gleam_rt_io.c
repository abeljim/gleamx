/* I/O for processes: the scheduler's event loop, a pool of threads for
 * blocking calls, and handles (file descriptors owned by processes). See
 * "I/O" in docs/native-backend.md and gleam_rt.h.
 *
 * Part of gleam_rt.c's translation unit (after gleam_rt_process.c), and
 * libc's only: epoll on Linux, poll() elsewhere (or with -DGLEAM_RT_POLL),
 * pthreads for the pool.
 *
 * - A process waits for a descriptor to be readable or writable with
 *   gleam_rt_wait_fd: other processes run meanwhile. A descriptor has at
 *   most one process waiting to read and one to write. As in Go's netpoll,
 *   epoll watches a descriptor from its first wait until it closes,
 *   edge-triggered, and an edge that comes while nobody waits is remembered
 *   for the next wait: a wait costs no system call (registering and
 *   unregistering at each wait cost a third of a TCP round trip). poll()
 *   watches the directions processes wait for.
 * - The scheduler polls when nothing is runnable (sleeping in the poller
 *   until a descriptor is ready, a blocking call is done or the next timer
 *   is due), and without waiting every IO_POLL_EVERY schedules otherwise.
 * - gleam_rt_blocking runs a C function on a pool thread while its process
 *   waits: for calls with no non-blocking form (getaddrinfo, files). Done
 *   calls are queued and announced through a pipe the poller watches.
 * - A handle is a descriptor owned by a process: closed when the process
 *   exits, unless given to another. Its id is generation << 32 | fd, so an
 *   id outlives neither a close nor the reuse of its descriptor.
 */
#include <fcntl.h>
#include <unistd.h>

#if defined(__linux__) && !defined(GLEAM_RT_POLL)
#include <sys/epoll.h>
#define IO_EPOLL 1
#else
#include <poll.h>
#define IO_EPOLL 0
#endif

#define NO_PROCESS UINT64_MAX

/* --- Descriptors -------------------------------------------------------------- */

typedef struct {
  uint64_t reader;     /* the process waiting to read it, or NO_PROCESS */
  uint64_t writer;     /* the process waiting to write to it, or NO_PROCESS */
  uint32_t generation; /* of its handles */
  /* epoll: whether it is registered (edge-triggered, for both directions,
   * from the first wait until it closes), and the GLEAM_RT_* events that
   * came while nobody waited for them (a wait for one returns at once).
   * poll(): the events waited for. */
  uint32_t registered;
  uint32_t ready;
  uint64_t owner; /* the process owning its handle, or NO_PROCESS */
} descriptor;

static descriptor *descriptors;
static size_t descriptor_count; /* descriptors[0 .. descriptor_count) exist */
static size_t io_waiters;       /* processes in gleam_rt_wait_fd */

static descriptor *descriptor_of(int fd) {
  if ((size_t)fd >= descriptor_count) {
    size_t count = descriptor_count == 0 ? 64 : descriptor_count;
    while (count <= (size_t)fd) {
      count *= 2;
    }
    descriptors = (descriptor *)realloc(descriptors, count * sizeof(descriptor));
    if (descriptors == NULL) {
      out_of_memory();
    }
    for (size_t i = descriptor_count; i < count; i++) {
      descriptors[i] = (descriptor){NO_PROCESS, NO_PROCESS, 0, 0, 0, NO_PROCESS};
    }
    descriptor_count = count;
  }
  return &descriptors[fd];
}

#if IO_EPOLL
static int epoll_fd = -1;
#endif

/* The pipe pool threads write to when a call is done. */
static int wake_pipe[2] = {-1, -1};

static void io_init(void);

/* Gets the poller to watch `fd` for what processes wait for. Returns 0 if
 * it cannot (epoll cannot watch regular files, which are always ready). */
static int descriptor_watch(int fd) {
  descriptor *d = descriptor_of(fd);
#if IO_EPOLL
  if (d->registered) {
    return 1;
  }
  io_init();
  struct epoll_event event = {0};
  event.events = EPOLLIN | EPOLLOUT | EPOLLRDHUP | EPOLLET;
  event.data.fd = fd;
  if (epoll_ctl(epoll_fd, EPOLL_CTL_ADD, fd, &event) != 0) {
    return 0;
  }
  d->registered = 1;
#else
  d->registered = (d->reader != NO_PROCESS ? GLEAM_RT_READABLE : 0) |
                  (d->writer != NO_PROCESS ? GLEAM_RT_WRITABLE : 0);
#endif
  return 1;
}

/* Wakes the process with id `id` waiting for `fd`, if it still is. */
static void wake_waiter(uint64_t id, int fd) {
  gleam_process *process = process_lookup(id);
  if (process != NULL && process->wait_fd == fd) {
    process->io_ready = 1;
    if (process->state == PROCESS_WAITING) {
      make_runnable(process);
    }
  }
}

/* `fd` is ready for `events` (GLEAM_RT_*): wakes its waiters (or, with
 * epoll, remembers the events nobody waits for). */
static void descriptor_ready(int fd, uint32_t events) {
  descriptor *d = descriptor_of(fd);
  if (events & GLEAM_RT_READABLE) {
    if (d->reader != NO_PROCESS) {
      uint64_t reader = d->reader;
      d->reader = NO_PROCESS;
      wake_waiter(reader, fd);
    } else {
      d->ready |= GLEAM_RT_READABLE;
    }
  }
  if (events & GLEAM_RT_WRITABLE) {
    if (d->writer != NO_PROCESS) {
      uint64_t writer = d->writer;
      d->writer = NO_PROCESS;
      wake_waiter(writer, fd);
    } else {
      d->ready |= GLEAM_RT_WRITABLE;
    }
  }
#if !IO_EPOLL
  d->ready = 0;
  descriptor_watch(fd);
#endif
}

int gleam_rt_wait_fd(int fd, unsigned events, int64_t timeout) {
  gleam_process *self = current;
  descriptor *d = descriptor_of(fd);
  if (((events & GLEAM_RT_READABLE) && d->reader != NO_PROCESS) ||
      ((events & GLEAM_RT_WRITABLE) && d->writer != NO_PROCESS)) {
    return -1; /* another process waits for it already */
  }
  if (d->ready & events) {
    /* An edge came since the caller last tried. */
    d->ready &= ~events;
    return 1;
  }
  if (events & GLEAM_RT_READABLE) {
    d->reader = self->id;
  }
  if (events & GLEAM_RT_WRITABLE) {
    d->writer = self->id;
  }
  if (!descriptor_watch(fd)) {
    d->reader = d->reader == self->id ? NO_PROCESS : d->reader;
    d->writer = d->writer == self->id ? NO_PROCESS : d->writer;
    return 1;
  }
  self->wait_fd = fd;
  self->io_ready = 0;
  io_waiters++;
  uint64_t deadline = timeout > 0 ? deadline_after(timeout) : 0;
  int timer_set = 0;
  while (!self->io_ready && timeout != 0 &&
         (deadline == 0 || now_nanoseconds() < deadline)) {
    wait_once(deadline, 0, &timer_set);
  }
  /* Timed out, or the descriptor closed (gleam_rt_handle_close). */
  d = descriptor_of(fd);
  if (d->reader == self->id) {
    d->reader = NO_PROCESS;
  }
  if (d->writer == self->id) {
    d->writer = NO_PROCESS;
  }
#if !IO_EPOLL
  descriptor_watch(fd);
#endif
  io_waiters--;
  self->wait_fd = -1;
  self->wait++;
  return (int)self->io_ready;
}

/* `process` exits while waiting for a descriptor. */
static void io_forget(gleam_process *process) {
  if (process->wait_fd < 0) {
    return;
  }
  descriptor *d = descriptor_of(process->wait_fd);
  if (d->reader == process->id) {
    d->reader = NO_PROCESS;
  }
  if (d->writer == process->id) {
    d->writer = NO_PROCESS;
  }
#if !IO_EPOLL
  descriptor_watch(process->wait_fd);
#endif
  io_waiters--;
  process->wait_fd = -1;
}

/* --- The pool of threads for blocking calls ------------------------------- */

#define POOL_MAX_THREADS 16

typedef struct job {
  struct job *next;
  void (*run)(void *data);
  void (*cleanup)(void *data);
  void *data;
  uint64_t process;
} job;

static pthread_mutex_t pool_lock = PTHREAD_MUTEX_INITIALIZER;
static pthread_cond_t pool_wake = PTHREAD_COND_INITIALIZER;
static job *pool_pending;      /* to run, LIFO is fine: each waits alone */
static job *pool_done;         /* run, to report */
static int pool_threads;
static int pool_idle;
static size_t jobs_in_flight;  /* submitted and not reported (scheduler) */

static void *pool_main(void *unused) {
  (void)unused;
  for (;;) {
    pthread_mutex_lock(&pool_lock);
    while (pool_pending == NULL) {
      pool_idle++;
      pthread_cond_wait(&pool_wake, &pool_lock);
      pool_idle--;
    }
    job *j = pool_pending;
    pool_pending = j->next;
    pthread_mutex_unlock(&pool_lock);
    j->run(j->data);
    pthread_mutex_lock(&pool_lock);
    j->next = pool_done;
    pool_done = j;
    pthread_mutex_unlock(&pool_lock);
    char byte = 1;
    while (write(wake_pipe[1], &byte, 1) < 0 && errno == EINTR) {
    }
  }
  return NULL;
}

/* Reports the calls the pool has done: wakes their processes, or cleans up
 * after the ones whose process exited. */
static void pool_report(void) {
  char bytes[64];
  while (read(wake_pipe[0], bytes, sizeof bytes) > 0) {
  }
  pthread_mutex_lock(&pool_lock);
  job *done = pool_done;
  pool_done = NULL;
  pthread_mutex_unlock(&pool_lock);
  while (done != NULL) {
    job *j = done;
    done = j->next;
    jobs_in_flight--;
    gleam_process *process = process_lookup(j->process);
    if (process != NULL && process->job == j) {
      process->job_done = 1;
      if (process->state == PROCESS_WAITING) {
        make_runnable(process);
      }
    } else {
      if (j->cleanup != NULL) {
        j->cleanup(j->data);
      }
      free(j);
    }
  }
}

int gleam_rt_blocking(void (*run)(void *data), void (*cleanup)(void *data), void *data) {
  io_init();
  job *j = (job *)malloc(sizeof(job));
  if (j == NULL) {
    out_of_memory();
  }
  *j = (job){NULL, run, cleanup, data, current->id};
  pthread_mutex_lock(&pool_lock);
  j->next = pool_pending;
  pool_pending = j;
  if (pool_idle == 0 && pool_threads < POOL_MAX_THREADS) {
    pthread_t thread;
    pthread_attr_t attributes;
    pthread_attr_init(&attributes);
    pthread_attr_setdetachstate(&attributes, PTHREAD_CREATE_DETACHED);
    if (pthread_create(&thread, &attributes, pool_main, NULL) == 0) {
      pool_threads++;
    }
    pthread_attr_destroy(&attributes);
  }
  pthread_cond_signal(&pool_wake);
  pthread_mutex_unlock(&pool_lock);
  jobs_in_flight++;
  gleam_process *self = current;
  self->job = j;
  self->job_done = 0;
  int timer_set = 0;
  while (!self->job_done) {
    wait_once(0, 0, &timer_set);
  }
  self->job = NULL;
  self->wait++;
  free(j);
  return 1;
}

/* --- The event loop ---------------------------------------------------------- */

/* Polls without waiting every this many schedules, when there is always a
 * process to run. */
#define IO_POLL_EVERY 61

static uint64_t schedules;

/* Whether a process waits for a descriptor or a blocking call. */
static int io_active(void) { return io_waiters != 0 || jobs_in_flight != 0; }

static void io_init(void) {
  if (wake_pipe[0] >= 0) {
    return;
  }
  if (pipe(wake_pipe) != 0) {
    out_of_memory();
  }
  for (int i = 0; i < 2; i++) {
    fcntl(wake_pipe[i], F_SETFL, fcntl(wake_pipe[i], F_GETFL) | O_NONBLOCK);
    fcntl(wake_pipe[i], F_SETFD, FD_CLOEXEC);
  }
#if IO_EPOLL
  epoll_fd = epoll_create1(EPOLL_CLOEXEC);
  if (epoll_fd < 0) {
    out_of_memory();
  }
  struct epoll_event event = {0};
  event.events = EPOLLIN;
  event.data.fd = wake_pipe[0];
  epoll_ctl(epoll_fd, EPOLL_CTL_ADD, wake_pipe[0], &event);
#endif
}

/* Waits up to `timeout` milliseconds (forever if negative) for descriptors
 * to be ready or blocking calls to be done, and wakes their processes. */
static void io_poll(int timeout) {
  io_init();
#if IO_EPOLL
  struct epoll_event events[64];
  int count = epoll_wait(epoll_fd, events, 64, timeout);
  for (int i = 0; i < count; i++) {
    int fd = events[i].data.fd;
    if (fd == wake_pipe[0]) {
      pool_report();
      continue;
    }
    uint32_t e = events[i].events;
    uint32_t ready = ((e & (EPOLLIN | EPOLLRDHUP | EPOLLHUP | EPOLLERR)) ? GLEAM_RT_READABLE : 0) |
                     ((e & (EPOLLOUT | EPOLLHUP | EPOLLERR)) ? GLEAM_RT_WRITABLE : 0);
    descriptor_ready(fd, ready);
  }
#else
  static struct pollfd *fds;
  static size_t fds_capacity;
  size_t count = 1;
  for (size_t fd = 0; fd < descriptor_count; fd++) {
    count += descriptors[fd].registered != 0;
  }
  if (count > fds_capacity) {
    fds_capacity = 2 * count;
    fds = (struct pollfd *)realloc(fds, fds_capacity * sizeof(struct pollfd));
    if (fds == NULL) {
      out_of_memory();
    }
  }
  fds[0] = (struct pollfd){wake_pipe[0], POLLIN, 0};
  size_t n = 1;
  for (size_t fd = 0; fd < descriptor_count; fd++) {
    uint32_t want = descriptors[fd].registered;
    if (want != 0) {
      fds[n++] = (struct pollfd){(int)fd,
                                 (short)(((want & GLEAM_RT_READABLE) ? POLLIN : 0) |
                                         ((want & GLEAM_RT_WRITABLE) ? POLLOUT : 0)),
                                 0};
    }
  }
  if (poll(fds, (nfds_t)n, timeout) <= 0) {
    return;
  }
  if (fds[0].revents != 0) {
    pool_report();
  }
  for (size_t i = 1; i < n; i++) {
    short e = fds[i].revents;
    if (e == 0) {
      continue;
    }
    uint32_t ready = ((e & (POLLIN | POLLHUP | POLLERR | POLLNVAL)) ? GLEAM_RT_READABLE : 0) |
                     ((e & (POLLOUT | POLLHUP | POLLERR | POLLNVAL)) ? GLEAM_RT_WRITABLE : 0);
    descriptor_ready(fds[i].fd, ready);
  }
#endif
}

/* Called by the scheduler before it picks the next process. */
static void io_maybe_poll(void) {
  if (io_active() && ++schedules % IO_POLL_EVERY == 0) {
    io_poll(0);
  }
}

/* --- Handles ------------------------------------------------------------------ */

/* 30 bits of generation, so that ids are fixnums. */
static int64_t handle_id(int fd, uint32_t generation) {
  return (int64_t)((uint64_t)(generation & 0x3FFFFFFFu) << 32 | (uint32_t)fd);
}

int64_t gleam_rt_handle_open(int fd) {
  descriptor *d = descriptor_of(fd);
  d->generation++;
  d->owner = current->id;
  id_set_add(&current->handles, (uint64_t)fd);
  return handle_id(fd, d->generation);
}

int gleam_rt_handle_fd(int64_t handle) {
  int fd = (int)(uint32_t)handle;
  if (handle < 0 || (size_t)fd >= descriptor_count) {
    return -1;
  }
  descriptor *d = &descriptors[fd];
  return d->owner != NO_PROCESS && handle_id(fd, d->generation) == handle ? fd : -1;
}

/* Closes `fd`, the descriptor of an open handle: its waiters wake (and find
 * the handle closed). */
static void descriptor_close(int fd) {
  descriptor *d = descriptor_of(fd);
  gleam_process *owner = process_lookup(d->owner);
  if (owner != NULL) {
    id_set_remove(&owner->handles, (uint64_t)fd);
  }
  d->owner = NO_PROCESS;
  d->generation++;
  descriptor_ready(fd, GLEAM_RT_READABLE | GLEAM_RT_WRITABLE);
#if IO_EPOLL
  if (d->registered) {
    struct epoll_event event = {0};
    epoll_ctl(epoll_fd, EPOLL_CTL_DEL, fd, &event);
  }
#endif
  d->registered = 0;
  d->ready = 0;
  while (close(fd) != 0 && errno == EINTR) {
  }
}

int gleam_rt_handle_close(int64_t handle) {
  int fd = gleam_rt_handle_fd(handle);
  if (fd < 0) {
    return 0;
  }
  descriptor_close(fd);
  return 1;
}

int gleam_rt_handle_give(int64_t handle, gleam_value pid) {
  int fd = gleam_rt_handle_fd(handle);
  gleam_process *to = pid_process(pid);
  if (fd < 0 || to == NULL || descriptors[fd].owner != current->id) {
    return 0;
  }
  id_set_remove(&current->handles, (uint64_t)fd);
  id_set_add(&to->handles, (uint64_t)fd);
  descriptors[fd].owner = to->id;
  return 1;
}

/* `process` exits: its handles close. */
static void handles_close(gleam_process *process) {
  while (process->handles.count != 0) {
    descriptor_close((int)id_set_pop(&process->handles));
  }
}
