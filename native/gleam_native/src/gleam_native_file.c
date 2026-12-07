/* The native externals of `gleam/native/file`. Regular files cannot be
 * waited for (they are always "ready", though reading them can wait for
 * the disk), so calls that can block run on the runtime's pool
 * (gleam_rt_blocking) while their process waits, other processes running.
 * On Linux, opens and reads are tried at once first, in ways that fail
 * rather than wait (openat2's RESOLVE_CACHED, preadv2's RWF_NOWAIT): they
 * go to the pool only when what they need is not in the kernel's caches.
 *
 * An open file is a handle (gleam_rt.h), an Int: it belongs to the
 * process that opened it, and closes when that process exits. Arguments
 * are borrowed and results owned. */
#if !defined(_GNU_SOURCE) && defined(__linux__)
#define _GNU_SOURCE
#endif

#include "gleam_rt.h"

#include <errno.h>
#include <fcntl.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <sys/uio.h>
#include <unistd.h>

#if defined(__linux__) && defined(RWF_NOWAIT)
#define CACHED_READS 1
#else
#define CACHED_READS 0
#endif

#if defined(__linux__)
#include <sys/syscall.h>
#endif
#if defined(__linux__) && defined(SYS_openat2)
#define CACHED_OPENS 1
/* <linux/openat2.h>'s, which C libraries may not have. */
struct gleam_open_how {
  uint64_t flags;
  uint64_t mode;
  uint64_t resolve;
};
#define GLEAM_RESOLVE_CACHED 0x20
/* atomic: openat2 or RESOLVE_CACHED is missing (Linux before 5.12). */
static int cached_opens_missing;
#else
#define CACHED_OPENS 0
#endif

/* --- Errors: gleam/native/file.FileError ------------------------------------ */

/* NotFound, PermissionDenied, IsDirectory, Closed (tags 0 to 3, no
 * fields), Failed(reason: String) (tag 4). */
#define FILE_NOT_FOUND gleam_nullary(0)
#define FILE_PERMISSION_DENIED gleam_nullary(1)
#define FILE_IS_DIRECTORY gleam_nullary(2)
#define FILE_CLOSED gleam_nullary(3)

static gleam_value failed(const char *reason) {
  gleam_value error = gleam_object_new(4, 1);
  gleam_set_field(error, 0, gleam_string(reason));
  return error;
}

/* Error(the FileError of `errno` value `error`). */
static gleam_value error_of(int error) {
  switch (error) {
  case ENOENT:
  case ENOTDIR:
    return gleam_error(FILE_NOT_FOUND);
  case EACCES:
  case EPERM:
    return gleam_error(FILE_PERMISSION_DENIED);
  case EISDIR:
    return gleam_error(FILE_IS_DIRECTORY);
  case EBADF:
    return gleam_error(FILE_CLOSED);
  default:
    return gleam_error(failed(strerror(error)));
  }
}

/* --- Information: gleam/native/file.FileInfo ------------------------------- */

/* RegularFile, Directory, Other (tags 0 to 2). */
static gleam_value kind_of(mode_t mode) {
  return gleam_nullary(S_ISREG(mode) ? 0 : S_ISDIR(mode) ? 1 : 2);
}

/* FileInfo(size, kind, modified) (tag 0, 3 fields). */
static gleam_value info_of(const struct stat *status) {
  gleam_value info = gleam_object_new(0, 3);
  gleam_set_field(info, 0, gleam_int((int64_t)status->st_size));
  gleam_set_field(info, 1, kind_of(status->st_mode));
  gleam_set_field(info, 2, gleam_int((int64_t)status->st_mtime));
  return info;
}

/* --- Jobs on the pool ---------------------------------------------------------- */

/* What a blocking call needs, and what it found. Its process may be killed
 * while it runs: `job_free` then frees it (closing a descriptor it opened
 * that nobody took). */
typedef struct {
  char *path;
  int fd;          /* opened (or given), or -1 */
  int owns_fd;     /* close `fd` when the job is freed */
  int error;       /* errno, or 0 */
  struct stat status;
  uint8_t *buffer; /* read into, or written from */
  size_t size;     /* the bytes of `buffer` read or to write */
  size_t count;    /* the bytes to read */
  int64_t offset;
} file_job;

static file_job *job_new(gleam_value path) {
  file_job *job = (file_job *)calloc(1, sizeof(file_job));
  if (job == NULL) {
    abort();
  }
  job->fd = -1;
  if (path != 0) {
    size_t length = gleam_string_length(path);
    job->path = (char *)malloc(length + 1);
    if (job->path == NULL) {
      abort();
    }
    memcpy(job->path, gleam_string_data(path), length);
    job->path[length] = '\0';
  }
  return job;
}

static void job_free(void *data) {
  file_job *job = (file_job *)data;
  if (job->owns_fd && job->fd >= 0) {
    close(job->fd);
  }
  free(job->path);
  free(job->buffer);
  free(job);
}

/* Reads `job->count` bytes at `job->offset` into `job->buffer` from
 * `job->size` on, stopping early at the end of the file. */
static void read_rest(file_job *job) {
  while (job->size < job->count) {
    ssize_t n = pread(job->fd, job->buffer + job->size, job->count - job->size,
                      (off_t)(job->offset + (int64_t)job->size));
    if (n > 0) {
      job->size += (size_t)n;
    } else if (n == 0) {
      break;
    } else if (errno != EINTR) {
      job->error = errno;
      break;
    }
  }
}

static void run_read(void *data) { read_rest((file_job *)data); }

/* Not blocking: opening a FIFO does not wait for a writer. */
#define OPEN_FLAGS (O_RDONLY | O_CLOEXEC | O_NONBLOCK)

/* `job->fd` opened: its status, and an error for a directory. */
static void opened(file_job *job, int fd) {
  job->fd = fd;
  job->owns_fd = 1;
  if (fstat(fd, &job->status) != 0) {
    job->error = errno;
  } else if (S_ISDIR(job->status.st_mode)) {
    job->error = EISDIR;
  }
}

/* Opens `job->path` to read: an error for a directory. */
static void open_path(file_job *job) {
  int fd;
  do {
    fd = open(job->path, OPEN_FLAGS);
  } while (fd < 0 && errno == EINTR);
  if (fd < 0) {
    job->error = errno;
    return;
  }
  opened(job, fd);
}

/* Opens `job->path` at once if the kernel has everything it needs to in
 * memory (Linux's openat2 with RESOLVE_CACHED): 0 if that would wait (for
 * the disk, say), and the pool must open it. */
static int open_cached(file_job *job) {
#if CACHED_OPENS
  if (__atomic_load_n(&cached_opens_missing, __ATOMIC_RELAXED)) {
    return 0;
  }
  struct gleam_open_how how = {OPEN_FLAGS, 0, GLEAM_RESOLVE_CACHED};
  long fd;
  do {
    fd = syscall(SYS_openat2, AT_FDCWD, job->path, &how, sizeof how);
  } while (fd < 0 && errno == EINTR);
  if (fd >= 0) {
    opened(job, (int)fd);
    return 1;
  }
  switch (errno) {
  case EAGAIN:
    return 0;
  case ENOSYS:
  case EINVAL: /* RESOLVE_CACHED unknown */
    __atomic_store_n(&cached_opens_missing, 1, __ATOMIC_RELAXED);
    return 0;
  default:
    job->error = errno;
    return 1;
  }
#else
  (void)job;
  return 0;
#endif
}

static void run_open(void *data) { open_path((file_job *)data); }

static void run_stat(void *data) {
  file_job *job = (file_job *)data;
  if (stat(job->path, &job->status) != 0) {
    job->error = errno;
  }
}

/* Opens and reads a whole file. */
static void run_read_file(void *data) {
  file_job *job = (file_job *)data;
  open_path(job);
  if (job->error != 0) {
    return;
  }
  job->count = (size_t)job->status.st_size;
  job->buffer = (uint8_t *)malloc(job->count == 0 ? 1 : job->count);
  if (job->buffer == NULL) {
    job->error = ENOMEM;
    return;
  }
  read_rest(job);
}

static void run_write_file(void *data) {
  file_job *job = (file_job *)data;
  int fd;
  do {
    fd = open(job->path, O_WRONLY | O_CREAT | O_TRUNC | O_CLOEXEC, 0666);
  } while (fd < 0 && errno == EINTR);
  if (fd < 0) {
    job->error = errno;
    return;
  }
  job->fd = fd;
  job->owns_fd = 1;
  size_t written = 0;
  while (written < job->size) {
    ssize_t n = write(fd, job->buffer + written, job->size - written);
    if (n >= 0) {
      written += (size_t)n;
    } else if (errno != EINTR) {
      job->error = errno;
      return;
    }
  }
}

static void run_delete(void *data) {
  file_job *job = (file_job *)data;
  if (unlink(job->path) != 0) {
    job->error = errno;
  }
}

/* Runs `run` on the pool. The job is the caller's to free afterwards (the
 * pool frees it if the process is killed meanwhile). */
static void run_blocking(void (*run)(void *), file_job *job) {
  gleam_rt_blocking(run, job_free, job);
}

/* --- Opening, reading and closing ----------------------------------------- */

/* open(path): Result(handle, FileError). */
gleam_value gleam_native_file_open(gleam_value path) {
  file_job *job = job_new(path);
  if (!open_cached(job)) {
    run_blocking(run_open, job);
  }
  gleam_value result;
  if (job->error != 0) {
    result = error_of(job->error);
  } else {
    /* The handle owns the descriptor now. */
    job->owns_fd = 0;
    result = gleam_ok(gleam_int(gleam_rt_handle_open(job->fd)));
  }
  job_free(job);
  return result;
}

/* info(file): Result(FileInfo, FileError). fstat does not wait for the
 * disk: an open file's inode is in memory. */
gleam_value gleam_native_file_info(gleam_value handle) {
  int fd = gleam_rt_handle_fd(gleam_int_value(handle));
  if (fd < 0) {
    return gleam_error(FILE_CLOSED);
  }
  struct stat status;
  if (fstat(fd, &status) != 0) {
    return error_of(errno);
  }
  return gleam_ok(info_of(&status));
}

/* path_info(path): Result(FileInfo, FileError). */
gleam_value gleam_native_file_path_info(gleam_value path) {
  file_job *job = job_new(path);
  run_blocking(run_stat, job);
  gleam_value result = job->error != 0 ? error_of(job->error) : gleam_ok(info_of(&job->status));
  job_free(job);
  return result;
}

/* Ok(the bytes of `job->buffer` read) or the error reading them. */
static gleam_value read_result(file_job *job) {
  if (job->error != 0) {
    return error_of(job->error);
  }
  return gleam_ok(gleam_bits_new(job->buffer, (uint64_t)job->size * 8));
}

/* read(file, offset, count): Result(BitArray, FileError), up to `count`
 * bytes at `offset` (fewer at the end of the file). */
gleam_value gleam_native_file_read(gleam_value handle, gleam_value offset, gleam_value count) {
  int64_t at = gleam_int_value(offset);
  int64_t wanted = gleam_int_value(count);
  if (at < 0 || wanted < 0) {
    return gleam_error(failed("a negative offset or number of bytes"));
  }
  int fd = gleam_rt_handle_fd(gleam_int_value(handle));
  if (fd < 0) {
    return gleam_error(FILE_CLOSED);
  }
  /* No bigger a buffer than the file needs (for small reads, it does not
   * matter). */
  struct stat status;
  if (wanted > 65536 && fstat(fd, &status) == 0 && S_ISREG(status.st_mode)) {
    int64_t left = status.st_size > at ? (int64_t)status.st_size - at : 0;
    wanted = wanted < left ? wanted : left;
  }
  file_job *job = job_new(0);
  job->fd = fd;
  job->offset = at;
  job->count = (size_t)wanted;
  job->buffer = (uint8_t *)malloc(job->count == 0 ? 1 : job->count);
  if (job->buffer == NULL) {
    abort();
  }
#if CACHED_READS
  /* What the page cache has, without waiting for the disk. */
  while (job->size < job->count) {
    struct iovec vector = {job->buffer + job->size, job->count - job->size};
    ssize_t n = preadv2(fd, &vector, 1, (off_t)(at + (int64_t)job->size), RWF_NOWAIT);
    if (n > 0) {
      job->size += (size_t)n;
      continue;
    }
    if (n == 0) {
      /* The end of the file. */
      job->count = job->size;
    } else if (errno == EINTR) {
      continue;
    } else if (errno != EAGAIN && errno != EOPNOTSUPP && errno != ENOSYS) {
      job->error = errno;
    }
    break;
  }
#endif
  if (job->error == 0 && job->size < job->count) {
    /* The process can be killed while the pool reads: the handle (and its
     * descriptor) can then close before the read is done, so the pool
     * reads a descriptor of its own. */
    job->fd = dup(fd);
    if (job->fd < 0) {
      job->error = errno;
    } else {
      job->owns_fd = 1;
      run_blocking(run_read, job);
    }
  }
  gleam_value result = read_result(job);
  job_free(job);
  return result;
}

/* close(file). */
gleam_value gleam_native_file_close(gleam_value handle) {
  gleam_rt_handle_close(gleam_int_value(handle));
  return GLEAM_NIL;
}

/* --- Whole files ------------------------------------------------------------ */

/* read_file(path): Result(BitArray, FileError). */
gleam_value gleam_native_file_read_file(gleam_value path) {
  file_job *job = job_new(path);
  run_blocking(run_read_file, job);
  gleam_value result = read_result(job);
  job_free(job);
  return result;
}

/* write_file(path, bits): Result(Nil, FileError). */
gleam_value gleam_native_file_write_file(gleam_value path, gleam_value bits) {
  uint64_t length = gleam_bits_length(bits);
  if (length % 8 != 0) {
    return gleam_error(failed("not a whole number of bytes"));
  }
  file_job *job = job_new(path);
  job->size = (size_t)(length / 8);
  job->buffer = (uint8_t *)malloc(job->size == 0 ? 1 : job->size);
  if (job->buffer == NULL) {
    abort();
  }
  if (gleam_bits_offset(bits) == 0) {
    memcpy(job->buffer, gleam_bits_data(bits), job->size);
  } else {
    for (size_t i = 0; i < job->size; i++) {
      job->buffer[i] = gleam_bits_byte(bits, i);
    }
  }
  run_blocking(run_write_file, job);
  gleam_value result = job->error != 0 ? error_of(job->error) : gleam_ok(GLEAM_NIL);
  job_free(job);
  return result;
}

/* delete(path): Result(Nil, FileError). */
gleam_value gleam_native_file_delete(gleam_value path) {
  file_job *job = job_new(path);
  run_blocking(run_delete, job);
  gleam_value result = job->error != 0 ? error_of(job->error) : gleam_ok(GLEAM_NIL);
  job_free(job);
  return result;
}
