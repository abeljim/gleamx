/* I/O for processes: the schedulers' event loop, a pool of threads for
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
 * - One scheduler polls at a time (`poll_lock`): an idle one waits in the
 *   poller until a descriptor is ready, a blocking call is done, its next
 *   timer is due or it is woken (through the pipe) for a process to run;
 *   busy ones poll without waiting every IO_POLL_EVERY schedules.
 * - gleam_rt_blocking runs a C function on a pool thread while its process
 *   waits: for calls with no non-blocking form (getaddrinfo, files). Done
 *   calls are queued and announced through a pipe the poller watches.
 * - A handle is a descriptor owned by a process: closed when the process
 *   exits, unless given to another. Its id is generation << 32 | fd, so an
 *   id outlives neither a close nor the reuse of its descriptor. Closing a
 *   handle shuts its socket down at once, but closes the descriptor only
 *   once every scheduler has switched processes since (or is idle): a
 *   process on another thread may be about to use the descriptor it got
 *   from the handle, which must not be a new one with the same number by
 *   then. A process gets a descriptor from a handle again after waiting.
 * - A handle can carry data (gleam_rt_handle_attach), such as a TLS
 *   session, released when its descriptor is really closed: a process uses
 *   the data it got from the handle until it waits, like the descriptor.
 * - Instead of waiting to read, a process can ask to be sent a message
 *   when a descriptor is readable (gleam_rt_notify_fd), to wait for it and
 *   for other messages at once, like Erlang's `{active, once}` sockets. The
 *   request takes the descriptor's reader's place until the message is
 *   sent, and counts as a process waiting for I/O.
 * - Each descriptor has its lock, taken before a process's lock, never
 *   after, and never with another descriptor's: processes waiting for
 *   different descriptors, or opening and closing them, do not wait for
 *   each other. A process's handles (the set of their descriptors) are
 *   under its lock. The closes waiting are under `close_lock`, taken after
 *   a descriptor's or alone. The descriptors' table never moves (it grows
 *   a page at a time, under `table_lock`), so that a handle's descriptor
 *   is found without a lock (gleam_rt_handle_fd): a handle's generation
 *   and owner are written atomically.
 */
#include <fcntl.h>
#include <unistd.h>

#if PROCESSES_SUPPORTED
#include <poll.h>
#include <sys/socket.h>
#endif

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
  uint64_t notify;     /* the tag of the message to send `reader` instead of
                          waking it (gleam_rt_notify_fd), or 0 */
  uint64_t writer;     /* the process waiting to write to it, or NO_PROCESS */
  uint32_t generation; /* of its handles */
  /* epoll: whether it is registered (edge-triggered, for both directions,
   * from the first wait until it closes), and the GLEAM_RT_* events that
   * came while nobody waited for them (a wait for one returns at once).
   * poll(): the events waited for. */
  uint32_t registered;
  uint32_t ready;
  uint64_t owner; /* the process owning its handle, or NO_PROCESS */
  void *data;     /* attached to its handle (gleam_rt_handle_attach) */
  void (*release)(void *data);
  spinlock lock; /* the fields above */
} descriptor;

static spinlock table_lock = SPINLOCK_INIT; /* making the table's pages */
static size_t io_waiters; /* atomic: processes in gleam_rt_wait_fd */

/* The descriptors' table: pages of descriptors, made as descriptors with
 * their numbers are used, and kept. Descriptors up to 2^26 (systems allow
 * a million by default). */
#define DESCRIPTOR_PAGE_BITS 10
#define DESCRIPTOR_PAGE_SIZE ((size_t)1 << DESCRIPTOR_PAGE_BITS)
#define DESCRIPTOR_PAGES (((size_t)1 << 26) >> DESCRIPTOR_PAGE_BITS)
static descriptor *descriptor_pages[DESCRIPTOR_PAGES]; /* atomic */
static size_t descriptor_count; /* atomic: [0 .. descriptor_count) exist */

/* The descriptor `fd`, or NULL if its page was never made (it was never
 * used). Unlocked: its fields may be changing. */
static descriptor *descriptor_peek(int fd) {
  if (fd < 0 || (size_t)fd >= DESCRIPTOR_PAGES * DESCRIPTOR_PAGE_SIZE) {
    return NULL;
  }
  descriptor *page =
      __atomic_load_n(&descriptor_pages[(size_t)fd >> DESCRIPTOR_PAGE_BITS], __ATOMIC_ACQUIRE);
  return page == NULL ? NULL : &page[(size_t)fd & (DESCRIPTOR_PAGE_SIZE - 1)];
}

/* The descriptor `fd`, its page made if needed. */
static descriptor *descriptor_of(int fd) {
  descriptor *d = descriptor_peek(fd);
  if (d != NULL) {
    return d;
  }
  size_t index = (size_t)fd >> DESCRIPTOR_PAGE_BITS;
  if (fd < 0 || index >= DESCRIPTOR_PAGES) {
    fputs("error: a file descriptor's number is too high for the runtime\n", stderr);
    abort();
  }
  spin_lock(&table_lock);
  d = descriptor_peek(fd);
  if (d == NULL) {
    descriptor *page = (descriptor *)malloc(DESCRIPTOR_PAGE_SIZE * sizeof(descriptor));
    if (page == NULL) {
      out_of_memory();
    }
    for (size_t i = 0; i < DESCRIPTOR_PAGE_SIZE; i++) {
      page[i] = (descriptor){NO_PROCESS, 0,    NO_PROCESS, 0,   0,
                             0,          NO_PROCESS, NULL, NULL, SPINLOCK_INIT};
    }
    __atomic_store_n(&descriptor_pages[index], page, __ATOMIC_RELEASE);
    if ((index + 1) * DESCRIPTOR_PAGE_SIZE > __atomic_load_n(&descriptor_count, __ATOMIC_RELAXED)) {
      __atomic_store_n(&descriptor_count, (index + 1) * DESCRIPTOR_PAGE_SIZE, __ATOMIC_RELEASE);
    }
    d = &page[(size_t)fd & (DESCRIPTOR_PAGE_SIZE - 1)];
  }
  spin_unlock(&table_lock);
  return d;
}

/* The descriptor `fd`, locked. */
static descriptor *descriptor_lock(int fd) {
  descriptor *d = descriptor_of(fd);
  spin_lock(&d->lock);
  return d;
}

static void descriptor_unlock(descriptor *d) { spin_unlock(&d->lock); }

#if IO_EPOLL
static int epoll_fd = -1;
#endif

/* The pipe pool threads write to when a call is done, and wakers when the
 * poller should look for processes to run. */
static int wake_pipe[2] = {-1, -1};
static int io_initialized; /* atomic */
static spinlock init_lock = SPINLOCK_INIT;

static void io_init(void) {
  if (__atomic_load_n(&io_initialized, __ATOMIC_ACQUIRE)) {
    return;
  }
  spin_lock(&init_lock);
  if (!io_initialized) {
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
    event.data.u64 = (uint32_t)wake_pipe[0];
    epoll_ctl(epoll_fd, EPOLL_CTL_ADD, wake_pipe[0], &event);
#endif
    __atomic_store_n(&io_initialized, 1, __ATOMIC_RELEASE);
  }
  spin_unlock(&init_lock);
}

static void io_wake_poller(void) {
  if (__atomic_load_n(&io_initialized, __ATOMIC_ACQUIRE)) {
    char byte = 1;
    while (write(wake_pipe[1], &byte, 1) < 0 && errno == EINTR) {
    }
  }
}

#if !IO_EPOLL
/* Whether a scheduler waits in poll(). */
static int poll_waiting; /* atomic */
#endif

#if IO_EPOLL
/* What epoll gives back with `fd`'s events: the descriptor and its
 * handles' generation, so that events of a descriptor closed meanwhile
 * (a poller may have them when it closes) do not count for another with
 * the same number. */
static uint64_t epoll_tag(int fd, uint32_t generation) {
  return (uint64_t)generation << 32 | (uint32_t)fd;
}
#endif

/* Gets the poller to watch `fd` for what processes wait for, its lock
 * held. Returns 0 if it cannot (epoll cannot watch regular files, which
 * are always ready). */
static int descriptor_watch(int fd) {
  descriptor *d = descriptor_of(fd);
#if IO_EPOLL
  if (d->registered) {
    return 1;
  }
  io_init();
  struct epoll_event event = {0};
  event.events = EPOLLIN | EPOLLOUT | EPOLLRDHUP | EPOLLET;
  event.data.u64 = epoll_tag(fd, d->generation);
  if (epoll_ctl(epoll_fd, EPOLL_CTL_ADD, fd, &event) != 0) {
    return 0;
  }
  d->registered = 1;
#else
  io_init();
  uint32_t before = d->registered;
  uint32_t now = (d->reader != NO_PROCESS ? GLEAM_RT_READABLE : 0) |
                 (d->writer != NO_PROCESS ? GLEAM_RT_WRITABLE : 0);
  /* The poller sets poll_waiting before reading what to watch, and this
   * writes it before reading poll_waiting (both sequentially consistent):
   * either the poller watches it, or it is woken to. */
  __atomic_store_n(&d->registered, now, __ATOMIC_SEQ_CST);
  if ((now & ~before) != 0 && __atomic_load_n(&poll_waiting, __ATOMIC_SEQ_CST)) {
    /* poll() watches what was waited for when it started. */
    io_wake_poller();
  }
#endif
  return 1;
}

/* Wakes the process with id `id` waiting for `fd`, if it still is, into
 * `s`'s run queue (`fd`'s lock held). */
static void wake_waiter(scheduler *s, uint64_t id, int fd) {
  gleam_process *process = process_lock(id);
  if (process == NULL) {
    return;
  }
  int wake = 0;
  if (__atomic_load_n(&process->wait_fd, __ATOMIC_RELAXED) == fd) {
    __atomic_store_n(&process->io_ready, 1, __ATOMIC_RELAXED);
    if (process->state == PROCESS_WAITING) {
      __atomic_store_n(&process->state, PROCESS_RUNNABLE, __ATOMIC_RELAXED);
      wake = 1;
    }
  }
  process_unlock(process);
  if (wake) {
    make_runnable(s, process, 0);
  }
}

/* `fd` is ready for `events` (GLEAM_RT_*): wakes its waiters (or, with
 * epoll, remembers the events nobody waits for). Its lock held. */
static void descriptor_ready(scheduler *s, int fd, uint32_t events) {
  descriptor *d = descriptor_of(fd);
  uint64_t reader = NO_PROCESS, writer = NO_PROCESS, notify = 0;
  if (events & GLEAM_RT_READABLE) {
    if (d->reader != NO_PROCESS) {
      reader = d->reader;
      notify = d->notify;
      d->reader = NO_PROCESS;
      d->notify = 0;
    } else {
      d->ready |= GLEAM_RT_READABLE;
    }
  }
  if (events & GLEAM_RT_WRITABLE) {
    if (d->writer != NO_PROCESS) {
      writer = d->writer;
      d->writer = NO_PROCESS;
    } else {
      d->ready |= GLEAM_RT_WRITABLE;
    }
  }
#if !IO_EPOLL
  d->ready = 0;
  descriptor_watch(fd);
#endif
  if (notify != 0) {
    /* Unless it exited meanwhile. */
    (void)deliver_fragment(s, reader, GLEAM_MESSAGE_SUBJECT, notify, GLEAM_NIL, NULL, 0);
    __atomic_sub_fetch(&io_waiters, 1, __ATOMIC_RELAXED);
  } else if (reader != NO_PROCESS) {
    wake_waiter(s, reader, fd);
  }
  if (writer != NO_PROCESS) {
    wake_waiter(s, writer, fd);
  }
}

/* Cancels the running process's request to be notified that `fd` is
 * readable, if there is one. Its lock held. */
static void notify_cancel(gleam_process *self, descriptor *d) {
  if (d->notify != 0 && d->reader == self->id) {
    d->reader = NO_PROCESS;
    d->notify = 0;
    __atomic_sub_fetch(&io_waiters, 1, __ATOMIC_RELAXED);
  }
}

int gleam_rt_notify_fd(int fd, uint64_t tag) {
  gleam_process *self = this_process();
  /* The caller may not have read everything that came: the poller only
   * sees new bytes coming (edge-triggered). */
  int readable = 0;
  if (tag != 0) {
    struct pollfd poll_fd = {fd, POLLIN, 0};
    readable = poll(&poll_fd, 1, 0) > 0;
  }
  descriptor *d = descriptor_lock(fd);
  notify_cancel(self, d);
  if (tag == 0) {
#if !IO_EPOLL
    if (d->registered) {
      descriptor_watch(fd);
    }
#endif
    descriptor_unlock(d);
    return 1;
  }
  if (d->reader != NO_PROCESS) {
    descriptor_unlock(d);
    return -1; /* another process waits for it already */
  }
  if (!readable && (d->ready & GLEAM_RT_READABLE) == 0) {
    d->reader = self->id;
    d->notify = tag;
    if (descriptor_watch(fd)) {
      __atomic_add_fetch(&io_waiters, 1, __ATOMIC_RELAXED);
      descriptor_unlock(d);
      return 1;
    }
    d->reader = NO_PROCESS;
    d->notify = 0;
  }
  /* Readable, or it cannot be watched. */
  d->ready &= ~(uint32_t)GLEAM_RT_READABLE;
  descriptor_unlock(d);
  deliver_self(self, GLEAM_MESSAGE_SUBJECT, tag, GLEAM_NIL);
  return 1;
}

int gleam_rt_wait_fd(int fd, unsigned events, int64_t timeout) {
  gleam_process *self = this_process();
  descriptor *d = descriptor_lock(fd);
  if (events & GLEAM_RT_READABLE) {
    notify_cancel(self, d);
  }
  if (((events & GLEAM_RT_READABLE) && d->reader != NO_PROCESS) ||
      ((events & GLEAM_RT_WRITABLE) && d->writer != NO_PROCESS)) {
    descriptor_unlock(d);
    return -1; /* another process waits for it already */
  }
  if (d->ready & events) {
    /* An edge came since the caller last tried. */
    d->ready &= ~events;
    descriptor_unlock(d);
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
    descriptor_unlock(d);
    return 1;
  }
  __atomic_store_n(&self->wait_fd, fd, __ATOMIC_RELAXED);
  __atomic_store_n(&self->io_ready, 0, __ATOMIC_RELAXED);
  __atomic_add_fetch(&io_waiters, 1, __ATOMIC_RELAXED);
  descriptor_unlock(d);
  uint64_t deadline = timeout > 0 ? deadline_after(timeout) : 0;
  int timer_set = 0;
  while (!__atomic_load_n(&self->io_ready, __ATOMIC_RELAXED) && timeout != 0 &&
         (deadline == 0 || now_nanoseconds() < deadline)) {
    wait_once(self, deadline, WAIT_IO, &timer_set);
  }
  /* Timed out, or the descriptor closed (gleam_rt_handle_close). */
  d = descriptor_lock(fd);
  if (d->reader == self->id) {
    d->reader = NO_PROCESS;
  }
  if (d->writer == self->id) {
    d->writer = NO_PROCESS;
  }
#if !IO_EPOLL
  if (d->registered) {
    descriptor_watch(fd);
  }
#endif
  __atomic_sub_fetch(&io_waiters, 1, __ATOMIC_RELAXED);
  __atomic_store_n(&self->wait_fd, -1, __ATOMIC_RELAXED);
  descriptor_unlock(d);
  wait_done(self);
  return (int)__atomic_load_n(&self->io_ready, __ATOMIC_RELAXED);
}

/* `process` exits while waiting for a descriptor. */
static void io_forget(gleam_process *process) {
  int fd = __atomic_load_n(&process->wait_fd, __ATOMIC_RELAXED);
  if (fd < 0) {
    return;
  }
  descriptor *d = descriptor_lock(fd);
  if (d->reader == process->id) {
    d->reader = NO_PROCESS;
  }
  if (d->writer == process->id) {
    d->writer = NO_PROCESS;
  }
#if !IO_EPOLL
  if (d->registered) {
    descriptor_watch(fd);
  }
#endif
  __atomic_sub_fetch(&io_waiters, 1, __ATOMIC_RELAXED);
  __atomic_store_n(&process->wait_fd, -1, __ATOMIC_RELAXED);
  descriptor_unlock(d);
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
static job *pool_pending;     /* to run, LIFO is fine: each waits alone */
static job *pool_done;        /* run, to report */
static int pool_threads;
static int pool_idle;
static size_t jobs_in_flight; /* atomic: submitted and not reported */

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
    io_wake_poller();
  }
  return NULL;
}

/* Reports the calls the pool has done: wakes their processes into `s`'s
 * run queue, or cleans up after the ones whose process exited. */
static void pool_report(scheduler *s) {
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
    __atomic_sub_fetch(&jobs_in_flight, 1, __ATOMIC_RELAXED);
    gleam_process *process = process_lock(j->process);
    int mine = 0, wake = 0;
    if (process != NULL) {
      mine = process->job == j;
      if (mine) {
        __atomic_store_n(&process->job_done, 1, __ATOMIC_RELAXED);
        if (process->state == PROCESS_WAITING) {
          __atomic_store_n(&process->state, PROCESS_RUNNABLE, __ATOMIC_RELAXED);
          wake = 1;
        }
      }
      process_unlock(process);
    }
    if (wake) {
      make_runnable(s, process, 0);
    }
    if (!mine) {
      if (j->cleanup != NULL) {
        j->cleanup(j->data);
      }
      free(j);
    }
  }
}

int gleam_rt_blocking(void (*run)(void *data), void (*cleanup)(void *data), void *data) {
  gleam_process *self = this_process();
  io_init();
  job *j = (job *)malloc(sizeof(job));
  if (j == NULL) {
    out_of_memory();
  }
  *j = (job){NULL, run, cleanup, data, self->id};
  self_lock(self);
  self->job = j;
  __atomic_store_n(&self->job_done, 0, __ATOMIC_RELAXED);
  process_unlock(self);
  __atomic_add_fetch(&jobs_in_flight, 1, __ATOMIC_RELAXED);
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
  int timer_set = 0;
  while (!__atomic_load_n(&self->job_done, __ATOMIC_RELAXED)) {
    wait_once(self, 0, WAIT_JOB, &timer_set);
  }
  self_lock(self);
  self->job = NULL;
  process_unlock(self);
  wait_done(self);
  free(j);
  return 1;
}

/* --- The event loop ---------------------------------------------------------- */

/* Polls without waiting every this many schedules, when there is always a
 * process to run. */
#define IO_POLL_EVERY 61

/* One scheduler polls at a time. */
static spinlock poll_lock = SPINLOCK_INIT;

/* Whether a process waits for a descriptor or a blocking call. */
static int io_active(void) {
  return __atomic_load_n(&io_waiters, __ATOMIC_RELAXED) != 0 ||
         __atomic_load_n(&jobs_in_flight, __ATOMIC_RELAXED) != 0;
}

/* Waits up to `timeout` milliseconds (forever if negative) for descriptors
 * to be ready or blocking calls to be done, and wakes their processes into
 * `s`'s run queue. poll_lock held. */
static void io_poll_locked(scheduler *s, int timeout) {
  io_init();
#if IO_EPOLL
  struct epoll_event events[64];
  int count = epoll_wait(epoll_fd, events, 64, timeout);
  for (int i = 0; i < count; i++) {
    int fd = (int)(uint32_t)events[i].data.u64;
    uint32_t generation = (uint32_t)(events[i].data.u64 >> 32);
    if (fd == wake_pipe[0]) {
      pool_report(s);
      continue;
    }
    uint32_t e = events[i].events;
    uint32_t ready = ((e & (EPOLLIN | EPOLLRDHUP | EPOLLHUP | EPOLLERR)) ? GLEAM_RT_READABLE : 0) |
                     ((e & (EPOLLOUT | EPOLLHUP | EPOLLERR)) ? GLEAM_RT_WRITABLE : 0);
    descriptor *d = descriptor_lock(fd);
    /* Unless it closed meanwhile. */
    if (d->registered && d->generation == generation) {
      descriptor_ready(s, fd, ready);
    }
    descriptor_unlock(d);
  }
#else
  static struct pollfd *fds;
  static size_t fds_capacity;
  if (timeout != 0) {
    /* Before reading what to watch: see descriptor_watch. */
    __atomic_store_n(&poll_waiting, 1, __ATOMIC_SEQ_CST);
  }
  size_t limit = __atomic_load_n(&descriptor_count, __ATOMIC_ACQUIRE);
  size_t count = 1;
  for (size_t fd = 0; fd < limit; fd++) {
    descriptor *d = descriptor_peek((int)fd);
    count += d != NULL && __atomic_load_n(&d->registered, __ATOMIC_SEQ_CST) != 0;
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
  for (size_t fd = 0; fd < limit && n < count; fd++) {
    descriptor *d = descriptor_peek((int)fd);
    uint32_t want = d == NULL ? 0 : __atomic_load_n(&d->registered, __ATOMIC_SEQ_CST);
    if (want != 0) {
      fds[n++] = (struct pollfd){(int)fd,
                                 (short)(((want & GLEAM_RT_READABLE) ? POLLIN : 0) |
                                         ((want & GLEAM_RT_WRITABLE) ? POLLOUT : 0)),
                                 0};
    }
  }
  int ready = poll(fds, (nfds_t)n, timeout);
  __atomic_store_n(&poll_waiting, 0, __ATOMIC_RELAXED);
  if (ready <= 0) {
    return;
  }
  if (fds[0].revents != 0) {
    pool_report(s);
  }
  for (size_t i = 1; i < n; i++) {
    short e = fds[i].revents;
    if (e == 0) {
      continue;
    }
    uint32_t ready = ((e & (POLLIN | POLLHUP | POLLERR | POLLNVAL)) ? GLEAM_RT_READABLE : 0) |
                     ((e & (POLLOUT | POLLHUP | POLLERR | POLLNVAL)) ? GLEAM_RT_WRITABLE : 0);
    descriptor *d = descriptor_lock(fds[i].fd);
    /* Unless it closed meanwhile. */
    if (d->registered) {
      descriptor_ready(s, fds[i].fd, ready);
    }
    descriptor_unlock(d);
  }
#endif
}

static void io_poll(scheduler *s, int timeout) {
  spin_lock(&poll_lock);
  io_poll_locked(s, timeout);
  spin_unlock(&poll_lock);
}

/* Polls without waiting, unless another scheduler is polling. */
static void io_poll_now(scheduler *s) {
  if (io_active() && spin_trylock(&poll_lock)) {
    io_poll_locked(s, 0);
    spin_unlock(&poll_lock);
  }
}

/* Called by a scheduler before it picks the next process. */
static void io_maybe_poll(scheduler *s) {
  if (io_active() && ++s->schedules % IO_POLL_EVERY == 0) {
    io_poll_now(s);
  }
}

/* --- Closing descriptors ------------------------------------------------------ */

typedef struct {
  int fd;
  uint64_t epoch; /* close_epoch after it */
  void *data;     /* its handle's, to release then */
  void (*release)(void *data);
} pending_close;

/* Under close_lock (taken after a descriptor's lock, or alone): a ring of the closes
 * waiting, oldest (lowest epoch) first, `closes_pending` long. */
static spinlock close_lock = SPINLOCK_INIT;
static pending_close *pending_closes;
static size_t pending_close_capacity; /* 0 or a power of 2 */
static size_t pending_close_first;

/* Closes `fd` and releases its handle's data. */
static void close_now(int fd, void *data, void (*release)(void *data)) {
  while (close(fd) != 0 && errno == EINTR) {
  }
  if (release != NULL) {
    release(data);
  }
}

/* Closes `fd` and releases its handle's data once no thread can be using
 * them (see the top). Its lock held. Returns 1 if the close waits: the
 * caller shuts a socket down then, so that its peer knows at once (after
 * unlocking: the descriptor is not closed before the running process
 * waits). */
static int close_later(int fd, void *data, void (*release)(void *data)) {
  if (__atomic_load_n(&schedulers_running, __ATOMIC_ACQUIRE) < 2) {
    close_now(fd, data, release);
    return 0;
  }
  spin_lock(&close_lock);
  if (closes_pending == pending_close_capacity) {
    /* A bigger ring, its closes in order from its start. */
    size_t capacity = pending_close_capacity == 0 ? 64 : 2 * pending_close_capacity;
    pending_close *ring = (pending_close *)malloc(capacity * sizeof(pending_close));
    if (ring == NULL) {
      out_of_memory();
    }
    for (size_t i = 0; i < closes_pending; i++) {
      ring[i] = pending_closes[(pending_close_first + i) & (pending_close_capacity - 1)];
    }
    free(pending_closes);
    pending_closes = ring;
    pending_close_capacity = capacity;
    pending_close_first = 0;
  }
  /* Under close_lock: the ring stays in epoch order. */
  uint64_t epoch = __atomic_add_fetch(&close_epoch, 1, __ATOMIC_ACQ_REL);
  pending_closes[(pending_close_first + closes_pending) & (pending_close_capacity - 1)] =
      (pending_close){fd, epoch, data, release};
  __atomic_store_n(&closes_pending, closes_pending + 1, __ATOMIC_RELEASE);
  spin_unlock(&close_lock);
  return 1;
}

/* Closes the descriptors no thread can be using now: every scheduler
 * running a process switched since they were closed. They are taken off
 * the ring, then closed without the lock (their numbers are not reused
 * before), a batch at a time. */
static void closes_flush(void) {
  if (__atomic_load_n(&closes_pending, __ATOMIC_ACQUIRE) == 0 || !spin_trylock(&close_lock)) {
    return;
  }
  uint64_t oldest = UINT64_MAX;
  uint32_t running = __atomic_load_n(&schedulers_running, __ATOMIC_ACQUIRE);
  for (uint32_t i = 0; i < running; i++) {
    scheduler *s = &schedulers[i];
    uint64_t seen = __atomic_load_n(&s->seen_epoch, __ATOMIC_ACQUIRE);
    if (__atomic_load_n(&s->running, __ATOMIC_ACQUIRE) != NULL && seen < oldest) {
      oldest = seen;
    }
  }
  for (;;) {
    pending_close done[64];
    size_t count = 0;
    while (count < sizeof done / sizeof done[0] && closes_pending != 0 &&
           pending_closes[pending_close_first].epoch <= oldest) {
      done[count++] = pending_closes[pending_close_first];
      pending_close_first = (pending_close_first + 1) & (pending_close_capacity - 1);
      __atomic_store_n(&closes_pending, closes_pending - 1, __ATOMIC_RELEASE);
    }
    int more = count == sizeof done / sizeof done[0];
    spin_unlock(&close_lock);
    for (size_t i = 0; i < count; i++) {
      close_now(done[i].fd, done[i].data, done[i].release);
    }
    if (!more || !spin_trylock(&close_lock)) {
      return;
    }
  }
}

/* --- Handles ------------------------------------------------------------------ */

/* 30 bits of generation, so that ids are fixnums. */
static int64_t handle_id(int fd, uint32_t generation) {
  return (int64_t)((uint64_t)(generation & 0x3FFFFFFFu) << 32 | (uint32_t)fd);
}

int64_t gleam_rt_handle_open(int fd) {
  gleam_process *self = this_process();
  descriptor *d = descriptor_lock(fd);
  __atomic_store_n(&d->generation, d->generation + 1, __ATOMIC_RELEASE);
#if IO_EPOLL
  if (d->registered) {
    /* Watched already (waited for without a handle): its events get the
     * new generation. */
    struct epoll_event event = {0};
    event.events = EPOLLIN | EPOLLOUT | EPOLLRDHUP | EPOLLET;
    event.data.u64 = epoll_tag(fd, d->generation);
    epoll_ctl(epoll_fd, EPOLL_CTL_MOD, fd, &event);
  }
#endif
  __atomic_store_n(&d->owner, self->id, __ATOMIC_RELEASE);
  self_lock(self);
  id_set_add(&self->handles, (uint64_t)fd);
  process_unlock(self);
  int64_t id = handle_id(fd, d->generation);
  descriptor_unlock(d);
  return id;
}

/* The descriptor of an open handle, or -1. With its lock held, or without
 * it: a handle closing meanwhile can then be found open, but its
 * descriptor is not closed (nor its number reused) before the process
 * using it waits (see the top). */
static int handle_fd_of(int64_t handle) {
  int fd = (int)(uint32_t)handle;
  descriptor *d = handle < 0 ? NULL : descriptor_peek(fd);
  if (d == NULL) {
    return -1;
  }
  uint32_t generation = __atomic_load_n(&d->generation, __ATOMIC_ACQUIRE);
  uint64_t owner = __atomic_load_n(&d->owner, __ATOMIC_ACQUIRE);
  return owner != NO_PROCESS && handle_id(fd, generation) == handle ? fd : -1;
}

int gleam_rt_handle_fd(int64_t handle) { return handle_fd_of(handle); }

/* The descriptor of an open handle, locked, or NULL. */
static descriptor *handle_lock(int64_t handle, int *fd) {
  *fd = handle_fd_of(handle);
  if (*fd < 0) {
    return NULL;
  }
  descriptor *d = descriptor_lock(*fd);
  if (handle_fd_of(handle) < 0) {
    /* Closed meanwhile. */
    descriptor_unlock(d);
    *fd = -1;
    return NULL;
  }
  return d;
}

/* Closes `fd`, the descriptor of an open handle: its waiters wake (and find
 * the handle closed). Its lock held, in a process. Returns what
 * close_later does. */
static int descriptor_close(int fd) {
  descriptor *d = descriptor_of(fd);
  gleam_process *owner = process_lock(d->owner);
  if (owner != NULL) {
    id_set_remove(&owner->handles, (uint64_t)fd);
    process_unlock(owner);
  }
  __atomic_store_n(&d->owner, NO_PROCESS, __ATOMIC_RELEASE);
  __atomic_store_n(&d->generation, d->generation + 1, __ATOMIC_RELEASE);
  descriptor_ready(this_process()->scheduler, fd, GLEAM_RT_READABLE | GLEAM_RT_WRITABLE);
#if IO_EPOLL
  if (d->registered) {
    struct epoll_event event = {0};
    epoll_ctl(epoll_fd, EPOLL_CTL_DEL, fd, &event);
  }
#endif
  __atomic_store_n(&d->registered, 0, __ATOMIC_RELAXED);
  d->ready = 0;
  void *data = d->data;
  void (*release)(void *) = d->release;
  __atomic_store_n(&d->data, NULL, __ATOMIC_RELAXED);
  d->release = NULL;
  return close_later(fd, data, release);
}

int gleam_rt_handle_attach(int64_t handle, void *data, void (*release)(void *data)) {
  int fd;
  descriptor *d = handle_lock(handle, &fd);
  if (d == NULL) {
    return 0;
  }
  d->release = release;
  __atomic_store_n(&d->data, data, __ATOMIC_RELEASE);
  descriptor_unlock(d);
  return 1;
}

void *gleam_rt_handle_data(int64_t handle) {
  int fd = handle_fd_of(handle);
  return fd >= 0 ? __atomic_load_n(&descriptor_peek(fd)->data, __ATOMIC_ACQUIRE) : NULL;
}

/* Shuts down a socket whose close waits. */
static void close_shutdown(int fd) {
#if PROCESSES_SUPPORTED
  (void)shutdown(fd, SHUT_RDWR);
#else
  (void)fd;
#endif
}

int gleam_rt_handle_close(int64_t handle) {
  int fd;
  descriptor *d = handle_lock(handle, &fd);
  if (d == NULL) {
    return 0;
  }
  int later = descriptor_close(fd);
  descriptor_unlock(d);
  if (later) {
    close_shutdown(fd);
  }
  return 1;
}

int gleam_rt_handle_give(int64_t handle, gleam_value pid) {
  gleam_process *self = this_process();
  int fd;
  descriptor *d = handle_lock(handle, &fd);
  if (d == NULL) {
    return 0;
  }
  int given = 0;
  if (d->owner == self->id) {
    /* A process's handles are under its lock: one at a time. */
    gleam_process *to = process_lock(gleam_id_value(pid));
    if (to != NULL) {
      id_set_add(&to->handles, (uint64_t)fd);
      uint64_t to_id = to->id;
      process_unlock(to);
      if (to_id != self->id) {
        self_lock(self);
        id_set_remove(&self->handles, (uint64_t)fd);
        process_unlock(self);
      }
      __atomic_store_n(&d->owner, to_id, __ATOMIC_RELEASE);
      given = 1;
    }
  }
  descriptor_unlock(d);
  return given;
}

/* `process` exits: its handles close. It is out of the table already, so
 * no other process changes its handles now (closing one of them, another
 * finds no owner to take it from). */
static void handles_close(gleam_process *process) {
  while (process->handles.count != 0) {
    int fd = (int)id_set_pop(&process->handles);
    descriptor *d = descriptor_lock(fd);
    /* Unless closed meanwhile by another process. */
    int later = d->owner == process->id && descriptor_close(fd);
    descriptor_unlock(d);
    if (later) {
      close_shutdown(fd);
    }
  }
}
