/* The native externals of `gleam/native/tcp`: non-blocking sockets (libc's
 * BSD sockets) on the runtime's event loop and handles (gleam_rt.h; "I/O"
 * in gleamx's docs/native-backend.md). A socket is a handle, an Int.
 * Arguments are borrowed and results owned. */
#if !defined(_GNU_SOURCE) && defined(__linux__)
#define _GNU_SOURCE
#endif

#include "gleam_rt.h"

#include <arpa/inet.h>
#include <errno.h>
#include <fcntl.h>
#include <netdb.h>
#include <netinet/in.h>
#include <netinet/tcp.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <signal.h>
#include <sys/socket.h>
#include <time.h>
#include <unistd.h>

#if defined(__linux__)
#include <pthread.h>
#include <sys/sendfile.h>
#include <sys/syscall.h>
#endif

#if defined(MSG_NOSIGNAL)
#define SEND_FLAGS MSG_NOSIGNAL
#else
#define SEND_FLAGS 0
#endif

/* --- Errors: gleam/native/tcp.TcpError ------------------------------------- */

/* Closed, Timeout, ConnectionRefused, AddressInUse, HostNotFound (tags 0 to
 * 4, no fields), Failed(reason: String) (tag 5). */
#define TCP_CLOSED gleam_nullary(0)
#define TCP_TIMEOUT gleam_nullary(1)
#define TCP_CONNECTION_REFUSED gleam_nullary(2)
#define TCP_ADDRESS_IN_USE gleam_nullary(3)
#define TCP_HOST_NOT_FOUND gleam_nullary(4)

static gleam_value failed(const char *reason) {
  gleam_value error = gleam_object_new(5, 1);
  gleam_set_field(error, 0, gleam_string(reason));
  return error;
}

/* Error(the TcpError of `errno` value `error`). */
static gleam_value error_of(int error) {
  switch (error) {
  case ECONNREFUSED:
    return gleam_error(TCP_CONNECTION_REFUSED);
  case EADDRINUSE:
    return gleam_error(TCP_ADDRESS_IN_USE);
  case EPIPE:
  case ECONNRESET:
  case ENOTCONN:
  case EBADF:
    return gleam_error(TCP_CLOSED);
  case ETIMEDOUT:
    return gleam_error(TCP_TIMEOUT);
  default:
    return gleam_error(failed(strerror(error)));
  }
}

/* --- Helpers ------------------------------------------------------------------ */

static uint64_t now_milliseconds(void) {
  struct timespec now;
  clock_gettime(CLOCK_MONOTONIC, &now);
  return (uint64_t)now.tv_sec * 1000u + (uint64_t)now.tv_nsec / 1000000u;
}

/* The deadline of `timeout` milliseconds (0: none, when negative). */
static uint64_t deadline_of(int64_t timeout) {
  return timeout < 0 ? 0 : now_milliseconds() + (uint64_t)timeout;
}

/* The milliseconds left until `deadline` (-1: forever, when it is 0). */
static int64_t left(uint64_t deadline) {
  if (deadline == 0) {
    return -1;
  }
  uint64_t now = now_milliseconds();
  return now >= deadline ? 0 : (int64_t)(deadline - now);
}

/* Waits for the socket `handle` to be ready for `events` until `deadline`:
 * 0 (Ok to try again) or an Error. */
static gleam_value wait_for(int64_t handle, unsigned events, uint64_t deadline) {
  int fd = gleam_rt_handle_fd(handle);
  if (fd < 0) {
    return gleam_error(TCP_CLOSED);
  }
  int ready = gleam_rt_wait_fd(fd, events, left(deadline));
  if (ready < 0) {
    return gleam_error(failed("another process is waiting for this socket"));
  }
  if (gleam_rt_handle_fd(handle) < 0) {
    return gleam_error(TCP_CLOSED);
  }
  return ready ? 0 : gleam_error(TCP_TIMEOUT);
}

static int would_block(int error) {
  return error == EAGAIN || error == EWOULDBLOCK || error == EINTR;
}

/* Makes a new socket descriptor non-blocking, closed on exec and without
 * SIGPIPE. */
static void socket_setup(int fd) {
  fcntl(fd, F_SETFL, fcntl(fd, F_GETFL) | O_NONBLOCK);
  fcntl(fd, F_SETFD, FD_CLOEXEC);
#if defined(SO_NOSIGPIPE)
  int one = 1;
  setsockopt(fd, SOL_SOCKET, SO_NOSIGPIPE, &one, sizeof one);
#endif
}

/* A NUL-terminated copy of a String (to free). */
static char *c_string(gleam_value string) {
  size_t length = gleam_string_length(string);
  char *copy = (char *)malloc(length + 1);
  if (copy == NULL) {
    abort();
  }
  memcpy(copy, gleam_string_data(string), length);
  copy[length] = '\0';
  return copy;
}

/* --- Resolving ---------------------------------------------------------------- */

typedef struct {
  char *host;
  char service[16];
  int flags;
  struct addrinfo *addresses;
  int error;
} resolution;

static void resolve_run(void *data) {
  resolution *r = (resolution *)data;
  struct addrinfo hints;
  memset(&hints, 0, sizeof hints);
  hints.ai_family = AF_UNSPEC;
  hints.ai_socktype = SOCK_STREAM;
  hints.ai_flags = r->flags | AI_NUMERICSERV;
  r->error = getaddrinfo(r->host, r->service, &hints, &r->addresses);
}

static void resolve_free(void *data) {
  resolution *r = (resolution *)data;
  if (r->error == 0 && r->addresses != NULL) {
    freeaddrinfo(r->addresses);
  }
  free(r->host);
  free(r);
}

/* The addresses of `host` (a String) and `port`: numeric hosts right away,
 * names on the runtime's pool (getaddrinfo blocks). NULL if there are
 * none. */
static resolution *resolve(gleam_value host, int64_t port, int flags) {
  resolution *r = (resolution *)calloc(1, sizeof(resolution));
  if (r == NULL) {
    abort();
  }
  r->host = c_string(host);
  snprintf(r->service, sizeof r->service, "%lld", (long long)port);
  unsigned char buffer[sizeof(struct in6_addr)];
  int numeric = inet_pton(AF_INET, r->host, buffer) == 1 || inet_pton(AF_INET6, r->host, buffer) == 1;
  r->flags = flags | (numeric ? AI_NUMERICHOST : 0);
  if (numeric) {
    resolve_run(r);
  } else {
    gleam_rt_blocking(resolve_run, resolve_free, r);
  }
  if (r->error != 0) {
    resolve_free(r);
    return NULL;
  }
  return r;
}

/* --- Listening and accepting ------------------------------------------------ */

/* listen(address, port): Result(handle, TcpError). */
gleam_value gleam_native_tcp_listen(gleam_value address, gleam_value port) {
  resolution *r = resolve(address, gleam_int_value(port), AI_PASSIVE);
  if (r == NULL) {
    return gleam_error(failed("invalid address"));
  }
  int error = 0;
  for (struct addrinfo *a = r->addresses; a != NULL; a = a->ai_next) {
    int fd = socket(a->ai_family, a->ai_socktype, a->ai_protocol);
    if (fd < 0) {
      error = errno;
      continue;
    }
    int one = 1, zero = 0;
    setsockopt(fd, SOL_SOCKET, SO_REUSEADDR, &one, sizeof one);
    if (a->ai_family == AF_INET6) {
      setsockopt(fd, IPPROTO_IPV6, IPV6_V6ONLY, &zero, sizeof zero);
    }
    if (bind(fd, a->ai_addr, a->ai_addrlen) != 0 || listen(fd, SOMAXCONN) != 0) {
      error = errno;
      close(fd);
      continue;
    }
    socket_setup(fd);
    resolve_free(r);
    return gleam_ok(gleam_int(gleam_rt_handle_open(fd)));
  }
  resolve_free(r);
  return error_of(error);
}

/* The port a socket (handle) is bound to, or -1. */
gleam_value gleam_native_tcp_port(gleam_value handle) {
  int fd = gleam_rt_handle_fd(gleam_int_value(handle));
  struct sockaddr_storage address;
  socklen_t length = sizeof address;
  if (fd < 0 || getsockname(fd, (struct sockaddr *)&address, &length) != 0) {
    return gleam_int(-1);
  }
  if (address.ss_family == AF_INET6) {
    return gleam_int(ntohs(((struct sockaddr_in6 *)&address)->sin6_port));
  }
  return gleam_int(ntohs(((struct sockaddr_in *)&address)->sin_port));
}

/* peer(socket): Result(#(address, port), TcpError). */
gleam_value gleam_native_tcp_peer(gleam_value handle) {
  int fd = gleam_rt_handle_fd(gleam_int_value(handle));
  if (fd < 0) {
    return gleam_error(TCP_CLOSED);
  }
  struct sockaddr_storage address;
  socklen_t length = sizeof address;
  if (getpeername(fd, (struct sockaddr *)&address, &length) != 0) {
    return error_of(errno);
  }
  char text[INET6_ADDRSTRLEN];
  int port;
  if (address.ss_family == AF_INET6) {
    struct sockaddr_in6 *in6 = (struct sockaddr_in6 *)&address;
    inet_ntop(AF_INET6, &in6->sin6_addr, text, sizeof text);
    port = ntohs(in6->sin6_port);
  } else {
    struct sockaddr_in *in = (struct sockaddr_in *)&address;
    inet_ntop(AF_INET, &in->sin_addr, text, sizeof text);
    port = ntohs(in->sin_port);
  }
  return gleam_ok(gleam_tuple2(gleam_string(text), gleam_int(port)));
}

/* accept(listener, timeout): Result(handle, TcpError). */
gleam_value gleam_native_tcp_accept(gleam_value listener, gleam_value timeout) {
  int64_t handle = gleam_int_value(listener);
  uint64_t deadline = deadline_of(gleam_int_value(timeout));
  for (;;) {
    int fd = gleam_rt_handle_fd(handle);
    if (fd < 0) {
      return gleam_error(TCP_CLOSED);
    }
    int client = accept(fd, NULL, NULL);
    if (client >= 0) {
      socket_setup(client);
      int one = 1;
      setsockopt(client, IPPROTO_TCP, TCP_NODELAY, &one, sizeof one);
      return gleam_ok(gleam_int(gleam_rt_handle_open(client)));
    }
    if (!would_block(errno) && errno != ECONNABORTED) {
      return error_of(errno);
    }
    gleam_value error = wait_for(handle, GLEAM_RT_READABLE, deadline);
    if (error != 0) {
      return error;
    }
  }
}

/* --- Connecting ----------------------------------------------------------------- */

/* connect(host, port, timeout): Result(handle, TcpError). */
gleam_value gleam_native_tcp_connect(gleam_value host, gleam_value port, gleam_value timeout) {
  uint64_t deadline = deadline_of(gleam_int_value(timeout));
  resolution *r = resolve(host, gleam_int_value(port), 0);
  if (r == NULL) {
    return gleam_error(TCP_HOST_NOT_FOUND);
  }
  int error = ECONNREFUSED;
  for (struct addrinfo *a = r->addresses; a != NULL; a = a->ai_next) {
    int fd = socket(a->ai_family, a->ai_socktype, a->ai_protocol);
    if (fd < 0) {
      error = errno;
      continue;
    }
    socket_setup(fd);
    /* A handle already, so that it closes if the process is killed while it
     * connects. */
    int64_t handle = gleam_rt_handle_open(fd);
    if (connect(fd, a->ai_addr, a->ai_addrlen) != 0) {
      if (errno != EINPROGRESS) {
        error = errno;
        gleam_rt_handle_close(handle);
        continue;
      }
      gleam_value waited = wait_for(handle, GLEAM_RT_WRITABLE, deadline);
      if (waited != 0) {
        gleam_rt_handle_close(handle);
        resolve_free(r);
        return waited;
      }
      socklen_t length = sizeof error;
      if (getsockopt(fd, SOL_SOCKET, SO_ERROR, &error, &length) != 0) {
        error = errno;
      }
      if (error != 0) {
        gleam_rt_handle_close(handle);
        continue;
      }
    }
    int one = 1;
    setsockopt(fd, IPPROTO_TCP, TCP_NODELAY, &one, sizeof one);
    resolve_free(r);
    return gleam_ok(gleam_int(handle));
  }
  resolve_free(r);
  return error_of(error);
}

/* --- Sending and receiving ------------------------------------------------- */

/* send(socket, bits): Result(Nil, TcpError). Waits for room as long as it
 * takes. */
gleam_value gleam_native_tcp_send(gleam_value socket, gleam_value bits) {
  int64_t handle = gleam_int_value(socket);
  uint64_t length = gleam_bits_length(bits);
  if (length % 8 != 0) {
    return gleam_error(failed("not a whole number of bytes"));
  }
  size_t size = (size_t)(length / 8);
  const uint8_t *data = gleam_bits_data(bits);
  uint8_t *copy = NULL;
  if (gleam_bits_offset(bits) != 0) {
    copy = (uint8_t *)malloc(size == 0 ? 1 : size);
    if (copy == NULL) {
      abort();
    }
    for (size_t i = 0; i < size; i++) {
      copy[i] = gleam_bits_byte(bits, i);
    }
    data = copy;
  }
  gleam_value result = 0; /* an Error, once there is one */
  size_t sent = 0;
  while (sent < size) {
    int fd = gleam_rt_handle_fd(handle);
    if (fd < 0) {
      result = gleam_error(TCP_CLOSED);
      break;
    }
    ssize_t n = send(fd, data + sent, size - sent, SEND_FLAGS);
    if (n >= 0) {
      sent += (size_t)n;
      continue;
    }
    if (!would_block(errno)) {
      result = error_of(errno);
      break;
    }
    gleam_value error = wait_for(handle, GLEAM_RT_WRITABLE, 0);
    if (error != 0) {
      result = error;
      break;
    }
  }
  free(copy);
  return result != 0 ? result : gleam_ok(GLEAM_NIL);
}

/* --- Sending files ------------------------------------------------------------ */

#define FILE_CHUNK_BYTES ((size_t)64 * 1024)

/* Sends up to `count` bytes of the file `in` at `*offset` to the socket
 * `fd`, advancing `*offset`: what send() would return. */
static ssize_t send_file_chunk(int fd, int in, int64_t *offset, size_t count, uint8_t **buffer) {
#if defined(__linux__)
  /* sendfile has no MSG_NOSIGNAL: SIGPIPE, if a peer gone raises it, is
   * blocked on this thread for the call, and taken back. The process can
   * be on another thread after waiting, so it is blocked call by call. */
  sigset_t pipe_signal, old;
  sigemptyset(&pipe_signal);
  sigaddset(&pipe_signal, SIGPIPE);
  pthread_sigmask(SIG_BLOCK, &pipe_signal, &old);
  off_t position = (off_t)*offset;
  ssize_t n = sendfile(fd, in, &position, count);
  int error = errno;
  /* It can raise SIGPIPE and still return the bytes it sent first. */
  int short_send = n < 0 ? error == EPIPE : (size_t)n < count;
  if (short_send && !sigismember(&old, SIGPIPE)) {
    struct timespec zero = {0, 0};
    while (sigtimedwait(&pipe_signal, NULL, &zero) < 0 && errno == EINTR) {
    }
  }
  pthread_sigmask(SIG_SETMASK, &old, NULL);
  if (n > 0) {
    *offset = (int64_t)position;
  }
  if (n >= 0 || (error != EINVAL && error != ENOSYS && error != EOPNOTSUPP)) {
    errno = error;
    return n;
  }
  /* A file sendfile cannot send (some special files): copied. */
#endif
  if (*buffer == NULL) {
    *buffer = (uint8_t *)malloc(FILE_CHUNK_BYTES);
    if (*buffer == NULL) {
      abort();
    }
  }
  size_t size = count < FILE_CHUNK_BYTES ? count : FILE_CHUNK_BYTES;
  ssize_t got = pread(in, *buffer, size, (off_t)*offset);
  if (got <= 0) {
    if (got < 0 && errno == EAGAIN) {
      errno = EIO;
    }
    return got;
  }
  ssize_t sent = send(fd, *buffer, (size_t)got, SEND_FLAGS);
  if (sent > 0) {
    *offset += sent;
  }
  return sent;
}

/* Whether the bytes [offset, offset + count) of the file `in` are all in
 * the page cache, so that sending them does not wait for the disk: asked
 * without waiting with cachestat(2) (Linux 6.5). 0 when it is not known. */
#if defined(__linux__)
#ifndef SYS_cachestat
#define SYS_cachestat 451
#endif
struct gleam_cachestat_range {
  uint64_t offset;
  uint64_t length;
};
struct gleam_cachestat {
  uint64_t cached, dirty, writeback, evicted, recently_evicted;
};
static int cachestat_missing; /* atomic */
#endif

static int cached(int in, int64_t offset, size_t count) {
#if defined(__linux__)
  if (__atomic_load_n(&cachestat_missing, __ATOMIC_RELAXED)) {
    return 0;
  }
  static long page_size;
  if (page_size == 0) {
    page_size = sysconf(_SC_PAGESIZE);
  }
  struct gleam_cachestat_range range = {(uint64_t)offset, (uint64_t)count};
  struct gleam_cachestat status;
  if (syscall(SYS_cachestat, in, &range, &status, 0) != 0) {
    if (errno == ENOSYS || errno == EPERM) {
      __atomic_store_n(&cachestat_missing, 1, __ATOMIC_RELAXED);
    }
    return 0;
  }
  uint64_t first = (uint64_t)offset / (uint64_t)page_size;
  uint64_t end = ((uint64_t)offset + count + (uint64_t)page_size - 1) / (uint64_t)page_size;
  return status.cached >= end - first;
#else
  (void)in;
  (void)offset;
  (void)count;
  return 0;
#endif
}

/* A chunk sent on the runtime's pool, with descriptors of its own: the
 * process can be killed, and its handles closed, while it is sent. */
typedef struct {
  int fd, in;
  int64_t offset;
  size_t count;
  ssize_t sent;
  int error;
  uint8_t *buffer;
} send_job;

static void send_job_run(void *data) {
  send_job *job = (send_job *)data;
  job->sent = send_file_chunk(job->fd, job->in, &job->offset, job->count, &job->buffer);
  job->error = errno;
}

static void send_job_free(void *data) {
  send_job *job = (send_job *)data;
  close(job->fd);
  close(job->in);
  free(job->buffer);
  free(job);
}

/* send_file_chunk, on the pool. */
static ssize_t send_file_chunk_blocking(int fd, int in, int64_t *offset, size_t count) {
  send_job *job = (send_job *)calloc(1, sizeof(send_job));
  if (job == NULL) {
    abort();
  }
  job->fd = dup(fd);
  job->in = dup(in);
  if (job->fd < 0 || job->in < 0) {
    int error = errno;
    if (job->fd >= 0) {
      close(job->fd);
    }
    if (job->in >= 0) {
      close(job->in);
    }
    free(job);
    errno = error;
    return -1;
  }
  job->offset = *offset;
  job->count = count;
  gleam_rt_blocking(send_job_run, send_job_free, job);
  ssize_t sent = job->sent;
  int error = job->error;
  *offset = job->offset;
  send_job_free(job);
  errno = error;
  return sent;
}

/* How much of a file is sent at a time: what is not in the page cache is
 * sent on the pool, a chunk at a time. */
#define SEND_FILE_CHUNK ((int64_t)4 << 20)

/* send_file(socket, file, offset, count): Result(Nil, TcpError). Sends
 * `count` bytes of the file (a handle of gleam/native/file) from `offset`,
 * with sendfile(2) on Linux: from the page cache to the socket without
 * copying them. A chunk whose pages are not all in the cache is sent by a
 * thread of the runtime's pool, which waits for the disk instead of the
 * scheduler. */
gleam_value gleam_native_tcp_send_file(gleam_value socket, gleam_value file, gleam_value offset,
                                       gleam_value count) {
  int64_t handle = gleam_int_value(socket);
  int64_t file_handle = gleam_int_value(file);
  int64_t at = gleam_int_value(offset);
  int64_t left = gleam_int_value(count);
  if (at < 0 || left < 0) {
    return gleam_error(failed("a negative offset or number of bytes"));
  }
  uint8_t *buffer = NULL;
  gleam_value result = 0;
  while (left > 0) {
    int fd = gleam_rt_handle_fd(handle);
    if (fd < 0) {
      result = gleam_error(TCP_CLOSED);
      break;
    }
    int in = gleam_rt_handle_fd(file_handle);
    if (in < 0) {
      result = gleam_error(failed("the file is closed"));
      break;
    }
    size_t chunk = (size_t)(left < SEND_FILE_CHUNK ? left : SEND_FILE_CHUNK);
    int64_t before = at;
    ssize_t n = cached(in, at, chunk) ? send_file_chunk(fd, in, &at, chunk, &buffer)
                                      : send_file_chunk_blocking(fd, in, &at, chunk);
    if (n > 0) {
      left -= at - before;
      continue;
    }
    if (n == 0) {
      result = gleam_error(failed("the file is shorter than the bytes to send"));
      break;
    }
    if (!would_block(errno)) {
      result = error_of(errno);
      break;
    }
    gleam_value error = wait_for(handle, GLEAM_RT_WRITABLE, 0);
    if (error != 0) {
      result = error;
      break;
    }
  }
  free(buffer);
  return result != 0 ? result : gleam_ok(GLEAM_NIL);
}

#define RECEIVE_BYTES ((size_t)64 * 1024)

/* The bytes `receive` reads into a buffer of RECEIVE_BYTES: Ok(BitArray),
 * an Error, or 0 to wait and try again. */
static gleam_value receive_into(int fd, uint8_t *buffer) {
  ssize_t n = recv(fd, buffer, RECEIVE_BYTES, 0);
  if (n > 0) {
    gleam_value bits = gleam_bits_alloc((uint64_t)n * 8);
    memcpy(gleam_bits_bytes(bits), buffer, (size_t)n);
    return gleam_ok(bits);
  }
  if (n == 0) {
    return gleam_error(TCP_CLOSED);
  }
  return would_block(errno) ? 0 : error_of(errno);
}

/* receive(socket, timeout): Result(BitArray, TcpError), the bytes that
 * came, at least one. */
gleam_value gleam_native_tcp_receive(gleam_value socket, gleam_value timeout) {
  int64_t handle = gleam_int_value(socket);
  uint64_t deadline = deadline_of(gleam_int_value(timeout));
  /* Processes on other threads receive at the same time: each has its
   * buffer. */
  uint8_t *buffer = (uint8_t *)malloc(RECEIVE_BYTES);
  if (buffer == NULL) {
    abort();
  }
  gleam_value result = 0;
  while (result == 0) {
    int fd = gleam_rt_handle_fd(handle);
    if (fd < 0) {
      result = gleam_error(TCP_CLOSED);
      break;
    }
    result = receive_into(fd, buffer);
    if (result == 0) {
      result = wait_for(handle, GLEAM_RT_READABLE, deadline);
    }
  }
  free(buffer);
  return result;
}

/* receive_exact(socket, bytes, timeout): Result(BitArray, TcpError). */
gleam_value gleam_native_tcp_receive_exact(gleam_value socket, gleam_value count,
                                           gleam_value timeout) {
  int64_t handle = gleam_int_value(socket);
  uint64_t deadline = deadline_of(gleam_int_value(timeout));
  int64_t size = gleam_int_value(count);
  if (size < 0) {
    return gleam_error(failed("a negative number of bytes"));
  }
  gleam_value bits = gleam_bits_alloc((uint64_t)size * 8);
  uint8_t *data = gleam_bits_bytes(bits);
  size_t received = 0;
  while (received < (size_t)size) {
    int fd = gleam_rt_handle_fd(handle);
    if (fd < 0) {
      gleam_drop(bits);
      return gleam_error(TCP_CLOSED);
    }
    ssize_t n = recv(fd, data + received, (size_t)size - received, 0);
    if (n > 0) {
      received += (size_t)n;
      continue;
    }
    gleam_value error = n == 0 ? gleam_error(TCP_CLOSED)
                        : !would_block(errno)
                            ? error_of(errno)
                            : wait_for(handle, GLEAM_RT_READABLE, deadline);
    if (error != 0) {
      gleam_drop(bits);
      return error;
    }
  }
  return gleam_ok(bits);
}

/* notify(socket, tag): Result(Nil, TcpError). */
gleam_value gleam_native_tcp_notify(gleam_value socket, gleam_value tag) {
  int fd = gleam_rt_handle_fd(gleam_int_value(socket));
  if (fd < 0) {
    return gleam_error(TCP_CLOSED);
  }
  if (gleam_rt_notify_fd(fd, (uint64_t)gleam_int_value(tag)) < 0) {
    return gleam_error(failed("another process is waiting for this socket"));
  }
  return gleam_ok(GLEAM_NIL);
}

/* --- Closing and giving ---------------------------------------------------- */

/* shutdown(socket): stops sending (the peer reads the end). */
gleam_value gleam_native_tcp_shutdown(gleam_value socket) {
  int fd = gleam_rt_handle_fd(gleam_int_value(socket));
  if (fd < 0) {
    return gleam_error(TCP_CLOSED);
  }
  return shutdown(fd, SHUT_WR) == 0 ? gleam_ok(GLEAM_NIL) : error_of(errno);
}

gleam_value gleam_native_tcp_close(gleam_value socket) {
  gleam_rt_handle_close(gleam_int_value(socket));
  return GLEAM_NIL;
}

gleam_value gleam_native_tcp_give(gleam_value socket, gleam_value pid) {
  return gleam_bool(gleam_rt_handle_give(gleam_int_value(socket), pid));
}
