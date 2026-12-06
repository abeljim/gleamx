/* The native externals of `gust/tls`: TLS over gleam_native's TCP sockets
 * with OpenSSL, on the runtime's event loop (gleam_rt.h).
 *
 * - A context is an SSL_CTX, an Int: kept for the program's life.
 * - A TLS socket is its TCP socket's handle, with the connection (an SSL
 *   and a lock) attached to the handle (gleam_rt_handle_attach), freed once
 *   the handle is closed and nobody can be using it.
 * - OpenSSL reads and writes the descriptor through a BIO of ours, which
 *   sends with MSG_NOSIGNAL: a peer gone does not raise SIGPIPE.
 * - When OpenSSL wants to read or write and cannot yet, the process waits
 *   for the descriptor (gleam_rt_wait_fd), with the lock released: one
 *   process can wait to receive while another sends. The connection and
 *   the descriptor are got again from the handle after each wait, which
 *   finds them gone if the socket was closed meanwhile.
 * - OpenSSL's error queue is per thread: a call and the reading of its
 *   errors happen without waiting in between, so on one thread.
 *
 * Arguments are borrowed and results owned. */
#if !defined(_GNU_SOURCE) && defined(__linux__)
#define _GNU_SOURCE
#endif

#include "gleam_rt.h"

#include <arpa/inet.h>
#include <errno.h>
#include <pthread.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/socket.h>
#include <time.h>

#include <openssl/bio.h>
#include <openssl/err.h>
#include <openssl/ssl.h>
#include <openssl/x509v3.h>

#if defined(MSG_NOSIGNAL)
#define SEND_FLAGS MSG_NOSIGNAL
#else
#define SEND_FLAGS 0
#endif

/* --- Errors: gust/tls.TlsError ---------------------------------------------------- */

/* Closed, Timeout (tags 0 and 1, no fields), Failed(reason: String) (tag
 * 2). */
#define TLS_CLOSED gleam_nullary(0)
#define TLS_TIMEOUT gleam_nullary(1)

static gleam_value failed(const char *reason) {
  gleam_value error = gleam_object_new(2, 1);
  gleam_set_field(error, 0, gleam_string(reason));
  return error;
}

/* Error(Failed(OpenSSL's reason for the last error, or `otherwise`)),
 * emptying the thread's error queue. */
static gleam_value openssl_error(const char *otherwise) {
  unsigned long code = ERR_get_error();
  char reason[256];
  if (code == 0) {
    snprintf(reason, sizeof reason, "%s", otherwise);
  } else {
    const char *text = ERR_reason_error_string(code);
    snprintf(reason, sizeof reason, "%s", text != NULL ? text : otherwise);
  }
  ERR_clear_error();
  return gleam_error(failed(reason));
}

/* --- Time --------------------------------------------------------------------------- */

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

/* --- The BIO: the descriptor, without SIGPIPE ------------------------------------------ */

static int bio_write(BIO *bio, const char *data, int length) {
  int fd = (int)(intptr_t)BIO_get_data(bio);
  BIO_clear_retry_flags(bio);
  ssize_t n = send(fd, data, (size_t)length, SEND_FLAGS);
  if (n < 0 && (errno == EAGAIN || errno == EWOULDBLOCK || errno == EINTR)) {
    BIO_set_retry_write(bio);
  }
  return (int)n;
}

static int bio_read(BIO *bio, char *data, int length) {
  int fd = (int)(intptr_t)BIO_get_data(bio);
  BIO_clear_retry_flags(bio);
  ssize_t n = recv(fd, data, (size_t)length, 0);
  if (n < 0 && (errno == EAGAIN || errno == EWOULDBLOCK || errno == EINTR)) {
    BIO_set_retry_read(bio);
  }
  return (int)n;
}

static int bio_puts(BIO *bio, const char *string) {
  return bio_write(bio, string, (int)strlen(string));
}

static long bio_ctrl(BIO *bio, int command, long number, void *pointer) {
  (void)bio;
  (void)number;
  (void)pointer;
  switch (command) {
  case BIO_CTRL_FLUSH: /* writes are not buffered */
    return 1;
  default:
    return 0;
  }
}

static int bio_create(BIO *bio) {
  BIO_set_init(bio, 1);
  return 1;
}

static BIO_METHOD *bio_method;

static void bio_method_init(void) {
  bio_method = BIO_meth_new(BIO_get_new_index() | BIO_TYPE_SOURCE_SINK, "gust socket");
  if (bio_method == NULL) {
    abort();
  }
  BIO_meth_set_write(bio_method, bio_write);
  BIO_meth_set_read(bio_method, bio_read);
  BIO_meth_set_puts(bio_method, bio_puts);
  BIO_meth_set_ctrl(bio_method, bio_ctrl);
  BIO_meth_set_create(bio_method, bio_create);
}

/* --- Contexts ------------------------------------------------------------------------- */

static void context_setup(SSL_CTX *context) {
  static pthread_once_t once = PTHREAD_ONCE_INIT;
  pthread_once(&once, bio_method_init);
  SSL_CTX_set_min_proto_version(context, TLS1_2_VERSION);
  /* A peer closing without close_notify, as many do, is the end of the
   * stream. */
  SSL_CTX_set_options(context, SSL_OP_IGNORE_UNEXPECTED_EOF | SSL_OP_NO_RENEGOTIATION);
  SSL_CTX_set_mode(context, SSL_MODE_ENABLE_PARTIAL_WRITE | SSL_MODE_ACCEPT_MOVING_WRITE_BUFFER);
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

/* ALPN: the server picks the first of its protocols (in wire format) the
 * client offers, or none. */
typedef struct {
  unsigned char *protocols;
  unsigned length;
} alpn_protocols;

static int alpn_select(SSL *ssl, const unsigned char **out, unsigned char *out_length,
                       const unsigned char *in, unsigned in_length, void *data) {
  (void)ssl;
  alpn_protocols *server = (alpn_protocols *)data;
  unsigned char *selected;
  if (SSL_select_next_proto(&selected, out_length, server->protocols, server->length, in,
                            in_length) != OPENSSL_NPN_NEGOTIATED) {
    return SSL_TLSEXT_ERR_NOACK;
  }
  *out = selected;
  return SSL_TLSEXT_ERR_OK;
}

/* The wire format of a List(String) of protocols, or NULL if one is empty
 * or longer than 255 bytes. */
static unsigned char *alpn_wire(gleam_value list, unsigned *length) {
  size_t total = 0;
  for (gleam_value l = list; !gleam_list_is_empty(l); l = gleam_list_tail(l)) {
    size_t n = gleam_string_length(gleam_list_head(l));
    if (n == 0 || n > 255) {
      return NULL;
    }
    total += 1 + n;
  }
  unsigned char *wire = (unsigned char *)malloc(total == 0 ? 1 : total);
  if (wire == NULL) {
    abort();
  }
  size_t at = 0;
  for (gleam_value l = list; !gleam_list_is_empty(l); l = gleam_list_tail(l)) {
    gleam_value protocol = gleam_list_head(l);
    size_t n = gleam_string_length(protocol);
    wire[at++] = (unsigned char)n;
    memcpy(wire + at, gleam_string_data(protocol), n);
    at += n;
  }
  *length = (unsigned)total;
  return wire;
}

/* server_context(certificates, key, protocols): Result(Int, String). */
gleam_value gust_tls_server_context(gleam_value certificates, gleam_value key,
                                    gleam_value protocols) {
  unsigned wire_length = 0;
  unsigned char *wire = alpn_wire(protocols, &wire_length);
  if (wire == NULL) {
    return gleam_error(gleam_string("invalid protocol name"));
  }
  SSL_CTX *context = SSL_CTX_new(TLS_server_method());
  if (context == NULL) {
    free(wire);
    ERR_clear_error();
    return gleam_error(gleam_string("cannot make a context"));
  }
  context_setup(context);
  char *certificates_path = c_string(certificates);
  char *key_path = c_string(key);
  const char *problem = NULL;
  if (SSL_CTX_use_certificate_chain_file(context, certificates_path) != 1) {
    problem = "cannot read the certificate file";
  } else if (SSL_CTX_use_PrivateKey_file(context, key_path, SSL_FILETYPE_PEM) != 1) {
    problem = "cannot read the key file";
  } else if (SSL_CTX_check_private_key(context) != 1) {
    problem = "the key does not match the certificate";
  }
  free(certificates_path);
  free(key_path);
  if (problem != NULL) {
    ERR_clear_error();
    SSL_CTX_free(context);
    free(wire);
    return gleam_error(gleam_string(problem));
  }
  if (wire_length != 0) {
    alpn_protocols *alpn = (alpn_protocols *)malloc(sizeof(alpn_protocols));
    if (alpn == NULL) {
      abort();
    }
    alpn->protocols = wire;
    alpn->length = wire_length;
    SSL_CTX_set_alpn_select_cb(context, alpn_select, alpn);
  } else {
    free(wire);
  }
  return gleam_ok(gleam_int((int64_t)(intptr_t)context));
}

/* client_context(verify, authorities, protocols): Result(Int, String).
 * `verify`: 0 verifies nothing, 1 with the system's authorities, 2 with
 * those of the file `authorities`. */
gleam_value gust_tls_client_context(gleam_value verify, gleam_value authorities,
                                    gleam_value protocols) {
  unsigned wire_length = 0;
  unsigned char *wire = alpn_wire(protocols, &wire_length);
  if (wire == NULL) {
    return gleam_error(gleam_string("invalid protocol name"));
  }
  SSL_CTX *context = SSL_CTX_new(TLS_client_method());
  if (context == NULL) {
    free(wire);
    ERR_clear_error();
    return gleam_error(gleam_string("cannot make a context"));
  }
  context_setup(context);
  const char *problem = NULL;
  switch (gleam_int_value(verify)) {
  case 0:
    SSL_CTX_set_verify(context, SSL_VERIFY_NONE, NULL);
    break;
  case 1:
    SSL_CTX_set_verify(context, SSL_VERIFY_PEER, NULL);
    if (SSL_CTX_set_default_verify_paths(context) != 1) {
      problem = "cannot read the system's certificate authorities";
    }
    break;
  default: {
    SSL_CTX_set_verify(context, SSL_VERIFY_PEER, NULL);
    char *path = c_string(authorities);
    if (SSL_CTX_load_verify_locations(context, path, NULL) != 1) {
      problem = "cannot read the certificate authorities file";
    }
    free(path);
  }
  }
  if (problem == NULL && wire_length != 0 &&
      SSL_CTX_set_alpn_protos(context, wire, wire_length) != 0) {
    problem = "cannot set the protocols";
  }
  free(wire);
  if (problem != NULL) {
    ERR_clear_error();
    SSL_CTX_free(context);
    return gleam_error(gleam_string(problem));
  }
  return gleam_ok(gleam_int((int64_t)(intptr_t)context));
}

/* --- Connections ---------------------------------------------------------------------- */

typedef struct {
  SSL *ssl;
  int lock; /* atomic */
} connection;

static void connection_lock(connection *c) {
  while (__atomic_exchange_n(&c->lock, 1, __ATOMIC_ACQUIRE)) {
    while (__atomic_load_n(&c->lock, __ATOMIC_RELAXED)) {
#if defined(__x86_64__) || defined(__i386__)
      __builtin_ia32_pause();
#elif defined(__aarch64__)
      __asm__ __volatile__("yield");
#endif
    }
  }
}

static void connection_unlock(connection *c) { __atomic_store_n(&c->lock, 0, __ATOMIC_RELEASE); }

/* Frees a connection, once its handle is closed and nobody uses it. */
static void connection_release(void *data) {
  connection *c = (connection *)data;
  SSL_free(c->ssl);
  free(c);
}

/* The connection of a TLS socket's handle, locked, and its descriptor in
 * `*fd`: NULL if the socket is closed. */
static connection *connection_get(int64_t handle, int *fd) {
  connection *c = (connection *)gleam_rt_handle_data(handle);
  if (c == NULL) {
    return NULL;
  }
  connection_lock(c);
  *fd = gleam_rt_handle_fd(handle);
  if (*fd < 0) {
    connection_unlock(c);
    return NULL;
  }
  return c;
}

/* Waits for a socket's descriptor to be ready for what OpenSSL wants
 * (`error`: SSL_ERROR_WANT_READ or SSL_ERROR_WANT_WRITE) until `deadline`:
 * 0 (Ok to try again) or an Error. */
static gleam_value wait_for(int64_t handle, int error, uint64_t deadline) {
  int fd = gleam_rt_handle_fd(handle);
  if (fd < 0) {
    return gleam_error(TLS_CLOSED);
  }
  unsigned events = error == SSL_ERROR_WANT_WRITE ? GLEAM_RT_WRITABLE : GLEAM_RT_READABLE;
  int ready = gleam_rt_wait_fd(fd, events, left(deadline));
  if (ready < 0) {
    return gleam_error(failed("another process is waiting for this socket"));
  }
  if (gleam_rt_handle_fd(handle) < 0) {
    return gleam_error(TLS_CLOSED);
  }
  return ready ? 0 : gleam_error(TLS_TIMEOUT);
}

/* What to do after an OpenSSL call on `c` returned `result`: 0 to wait
 * (with `*wait` set to what for), or an Error. The thread's error queue is
 * emptied. */
static gleam_value after_call(connection *c, int result, int *wait) {
  int error = SSL_get_error(c->ssl, result);
  switch (error) {
  case SSL_ERROR_WANT_READ:
  case SSL_ERROR_WANT_WRITE:
    ERR_clear_error();
    *wait = error;
    return 0;
  case SSL_ERROR_ZERO_RETURN:
    ERR_clear_error();
    return gleam_error(TLS_CLOSED);
  case SSL_ERROR_SYSCALL: {
    int saved = errno;
    if (ERR_peek_error() != 0) {
      return openssl_error("TLS error");
    }
    if (saved == EPIPE || saved == ECONNRESET || saved == ENOTCONN || saved == EBADF ||
        saved == 0) {
      return gleam_error(TLS_CLOSED);
    }
    return gleam_error(failed(strerror(saved)));
  }
  default:
    if (error == SSL_ERROR_SSL && SSL_get_verify_result(c->ssl) != X509_V_OK) {
      const char *reason = X509_verify_cert_error_string(SSL_get_verify_result(c->ssl));
      ERR_clear_error();
      char message[300];
      snprintf(message, sizeof message, "certificate verify failed: %s", reason);
      return gleam_error(failed(message));
    }
    return openssl_error("TLS error");
  }
}

/* Runs the handshake of the TLS socket `handle` until `deadline`: Ok(Nil)
 * or an Error. */
static gleam_value handshake(int64_t handle, uint64_t deadline) {
  for (;;) {
    int fd;
    connection *c = connection_get(handle, &fd);
    if (c == NULL) {
      return gleam_error(TLS_CLOSED);
    }
    ERR_clear_error();
    int result = SSL_do_handshake(c->ssl);
    int wait = 0;
    gleam_value error = result == 1 ? 0 : after_call(c, result, &wait);
    connection_unlock(c);
    if (result == 1) {
      return gleam_ok(GLEAM_NIL);
    }
    if (error == 0) {
      error = wait_for(handle, wait, deadline);
    }
    if (error != 0) {
      return error;
    }
  }
}

/* Makes the TCP socket `handle` a TLS one of `context`, as a server or a
 * client: 0, or an Error. */
static gleam_value connection_new(int64_t handle, SSL_CTX *context, int server,
                                  const char *host) {
  int fd = gleam_rt_handle_fd(handle);
  if (fd < 0) {
    return gleam_error(TLS_CLOSED);
  }
  if (gleam_rt_handle_data(handle) != NULL) {
    return gleam_error(failed("the socket is a TLS socket already"));
  }
  connection *c = (connection *)calloc(1, sizeof(connection));
  SSL *ssl = SSL_new(context);
  BIO *bio = BIO_new(bio_method);
  if (c == NULL || ssl == NULL || bio == NULL) {
    abort();
  }
  BIO_set_data(bio, (void *)(intptr_t)fd);
  SSL_set_bio(ssl, bio, bio);
  /* Read records ahead, a receive returning what came in several. */
  SSL_set_read_ahead(ssl, 1);
  if (server) {
    SSL_set_accept_state(ssl);
  } else {
    SSL_set_connect_state(ssl);
    if (host != NULL) {
      /* Server name indication, and the name verification checks. */
      SSL_set_tlsext_host_name(ssl, host);
      unsigned char address[16];
      int is_address = inet_pton(AF_INET, host, address) == 1 || inet_pton(AF_INET6, host, address) == 1;
      if (is_address) {
        X509_VERIFY_PARAM_set1_ip_asc(SSL_get0_param(ssl), host);
      } else {
        SSL_set1_host(ssl, host);
      }
    }
  }
  c->ssl = ssl;
  if (!gleam_rt_handle_attach(handle, c, connection_release)) {
    connection_release(c);
    return gleam_error(TLS_CLOSED);
  }
  return 0;
}

/* accept(context, handle, timeout): Result(Nil, TlsError). */
gleam_value gust_tls_accept(gleam_value context, gleam_value socket, gleam_value timeout) {
  int64_t handle = gleam_int_value(socket);
  uint64_t deadline = deadline_of(gleam_int_value(timeout));
  gleam_value error =
      connection_new(handle, (SSL_CTX *)(intptr_t)gleam_int_value(context), 1, NULL);
  return error != 0 ? error : handshake(handle, deadline);
}

/* connect(context, handle, host, timeout): Result(Nil, TlsError). `host`
 * may be empty: no name is sent or verified then. */
gleam_value gust_tls_connect(gleam_value context, gleam_value socket, gleam_value host,
                             gleam_value timeout) {
  int64_t handle = gleam_int_value(socket);
  uint64_t deadline = deadline_of(gleam_int_value(timeout));
  char *name = gleam_string_length(host) == 0 ? NULL : c_string(host);
  gleam_value error =
      connection_new(handle, (SSL_CTX *)(intptr_t)gleam_int_value(context), 0, name);
  free(name);
  return error != 0 ? error : handshake(handle, deadline);
}

/* --- Sending and receiving ------------------------------------------------------------- */

/* send(handle, bits): Result(Nil, TlsError). Waits for room as long as it
 * takes. */
gleam_value gust_tls_send(gleam_value socket, gleam_value bits) {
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
    int fd;
    connection *c = connection_get(handle, &fd);
    if (c == NULL) {
      result = gleam_error(TLS_CLOSED);
      break;
    }
    ERR_clear_error();
    size_t chunk = size - sent > INT32_MAX ? INT32_MAX : size - sent;
    int n = SSL_write(c->ssl, data + sent, (int)chunk);
    int wait = 0;
    gleam_value error = n > 0 ? 0 : after_call(c, n, &wait);
    connection_unlock(c);
    if (n > 0) {
      sent += (size_t)n;
      continue;
    }
    if (error == 0) {
      error = wait_for(handle, wait, 0);
    }
    if (error != 0) {
      result = error;
      break;
    }
  }
  free(copy);
  return result != 0 ? result : gleam_ok(GLEAM_NIL);
}

#define RECEIVE_BYTES ((size_t)64 * 1024)

/* receive(handle, timeout): Result(BitArray, TlsError), the bytes that
 * came, at least one. */
gleam_value gust_tls_receive(gleam_value socket, gleam_value timeout) {
  int64_t handle = gleam_int_value(socket);
  uint64_t deadline = deadline_of(gleam_int_value(timeout));
  uint8_t *buffer = (uint8_t *)malloc(RECEIVE_BYTES);
  if (buffer == NULL) {
    abort();
  }
  gleam_value result = 0;
  while (result == 0) {
    int fd;
    connection *c = connection_get(handle, &fd);
    if (c == NULL) {
      result = gleam_error(TLS_CLOSED);
      break;
    }
    ERR_clear_error();
    int n = SSL_read(c->ssl, buffer, (int)RECEIVE_BYTES);
    if (n > 0) {
      /* And the records read ahead, without waiting. */
      size_t received = (size_t)n;
      while (received < RECEIVE_BYTES && SSL_has_pending(c->ssl)) {
        int more = SSL_read(c->ssl, buffer + received, (int)(RECEIVE_BYTES - received));
        if (more <= 0) {
          break;
        }
        received += (size_t)more;
      }
      ERR_clear_error();
      connection_unlock(c);
      gleam_value bits = gleam_bits_alloc((uint64_t)received * 8);
      memcpy(gleam_bits_bytes(bits), buffer, received);
      result = gleam_ok(bits);
      break;
    }
    int wait = 0;
    gleam_value error = after_call(c, n, &wait);
    connection_unlock(c);
    if (error == 0) {
      error = wait_for(handle, wait, deadline);
    }
    result = error;
  }
  free(buffer);
  return result;
}

/* pending(handle): whether bytes came that a receive would return without
 * reading the socket. */
gleam_value gust_tls_pending(gleam_value socket) {
  int fd;
  connection *c = connection_get(gleam_int_value(socket), &fd);
  if (c == NULL) {
    return GLEAM_FALSE;
  }
  int pending = SSL_has_pending(c->ssl);
  connection_unlock(c);
  return gleam_bool(pending);
}

/* protocol(handle): Result(String, Nil), the protocol ALPN chose. */
gleam_value gust_tls_protocol(gleam_value socket) {
  int fd;
  connection *c = connection_get(gleam_int_value(socket), &fd);
  if (c == NULL) {
    return gleam_error(GLEAM_NIL);
  }
  const unsigned char *protocol;
  unsigned length = 0;
  SSL_get0_alpn_selected(c->ssl, &protocol, &length);
  gleam_value result = length == 0 ? gleam_error(GLEAM_NIL)
                                   : gleam_ok(gleam_string_new((const char *)protocol, length));
  connection_unlock(c);
  return result;
}

/* shutdown(handle): Result(Nil, TlsError). Sends close_notify, without
 * waiting for room or for the peer's. */
gleam_value gust_tls_shutdown(gleam_value socket) {
  int fd;
  connection *c = connection_get(gleam_int_value(socket), &fd);
  if (c == NULL) {
    return gleam_error(TLS_CLOSED);
  }
  ERR_clear_error();
  int result = SSL_shutdown(c->ssl);
  ERR_clear_error();
  connection_unlock(c);
  return result >= 0 ? gleam_ok(GLEAM_NIL) : gleam_error(TLS_CLOSED);
}
