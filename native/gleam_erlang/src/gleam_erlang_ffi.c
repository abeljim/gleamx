/* The native externals of gleam_erlang, on the native runtime's processes
 * (see "Processes" in the gleamx repository's docs/native-backend.md). They
 * follow gleam_erlang_ffi.erl and the Erlang functions the modules call.
 *
 * Arguments are borrowed and results owned, like every native external's.
 *
 * Values are as on Erlang where the Gleam code relies on it: a subject's
 * messages are `#(tag, message)` tuples, the runtime's monitor messages are
 * `#(DOWN, monitor, process, pid, reason)` and trapped exits
 * `#(EXIT, pid, reason)`, with atoms for DOWN, EXIT, process and the
 * reasons `normal` and `killed`. A selector is a dict from keys to handlers,
 * as in gleam_erlang_ffi.erl: `#(tag, size)` for tuples, a monitor, or the
 * `Anything` constructor (the word of a constructor without fields, tag 0)
 * for any message. */
#include "gleam_rt.h"

#include <stdio.h>
#include <stdlib.h>

static gleam_value atom_named(const char *name) { return gleam_rt_atom(name, strlen(name)); }

/* --- gleam/erlang/atom ----------------------------------------------------- */

gleam_value gleam_erlang_atom_get(gleam_value name) {
  gleam_value atom = gleam_rt_atom_existing(gleam_string_data(name), gleam_string_length(name));
  return atom == 0 ? gleam_error(GLEAM_NIL) : gleam_ok(atom);
}

gleam_value gleam_erlang_atom_create(gleam_value name) {
  return gleam_rt_atom(gleam_string_data(name), gleam_string_length(name));
}

gleam_value gleam_erlang_atom_to_string(gleam_value atom) {
  size_t length;
  const char *name = gleam_rt_atom_name(atom, &length);
  return gleam_string_new(name, length);
}

gleam_value gleam_erlang_is_atom(gleam_value data) {
  return gleam_bool(gleam_is_id(data, GLEAM_ID_ATOM));
}

gleam_value gleam_erlang_identity(gleam_value value) { return gleam_dup(value); }

/* --- gleam/erlang/reference -------------------------------------------- */

gleam_value gleam_erlang_reference_new(void) { return gleam_rt_make_reference(); }

/* --- gleam/erlang/charlist ---------------------------------------------- */

/* unicode:characters_to_binary: a list of code points as UTF-8. */
gleam_value gleam_erlang_charlist_to_string(gleam_value list) {
  size_t length = 0;
  for (gleam_value cell = list; !gleam_list_is_empty(cell); cell = gleam_list_tail(cell)) {
    int64_t c = gleam_int_value(gleam_list_head(cell));
    length += c < 0x80 ? 1 : c < 0x800 ? 2 : c < 0x10000 ? 3 : 4;
  }
  char *bytes = (char *)malloc(length == 0 ? 1 : length);
  if (bytes == NULL) {
    abort();
  }
  size_t at = 0;
  for (gleam_value cell = list; !gleam_list_is_empty(cell); cell = gleam_list_tail(cell)) {
    uint32_t c = (uint32_t)gleam_int_value(gleam_list_head(cell));
    if (c < 0x80) {
      bytes[at++] = (char)c;
    } else if (c < 0x800) {
      bytes[at++] = (char)(0xC0 | c >> 6);
      bytes[at++] = (char)(0x80 | (c & 0x3F));
    } else if (c < 0x10000) {
      bytes[at++] = (char)(0xE0 | c >> 12);
      bytes[at++] = (char)(0x80 | ((c >> 6) & 0x3F));
      bytes[at++] = (char)(0x80 | (c & 0x3F));
    } else {
      bytes[at++] = (char)(0xF0 | c >> 18);
      bytes[at++] = (char)(0x80 | ((c >> 12) & 0x3F));
      bytes[at++] = (char)(0x80 | ((c >> 6) & 0x3F));
      bytes[at++] = (char)(0x80 | (c & 0x3F));
    }
  }
  gleam_value string = gleam_string_new(bytes, length);
  free(bytes);
  return string;
}

/* unicode:characters_to_list: the code points of a String. */
gleam_value gleam_erlang_charlist_from_string(gleam_value string) {
  const unsigned char *bytes = (const unsigned char *)gleam_string_data(string);
  size_t length = gleam_string_length(string);
  size_t count = 0;
  for (size_t i = 0; i < length; i++) {
    count += (bytes[i] & 0xC0) != 0x80;
  }
  gleam_value *points = (gleam_value *)malloc((count == 0 ? 1 : count) * sizeof(gleam_value));
  if (points == NULL) {
    abort();
  }
  size_t n = 0;
  for (size_t i = 0; i < length;) {
    uint32_t c = bytes[i];
    size_t size = c < 0x80 ? 1 : c < 0xE0 ? 2 : c < 0xF0 ? 3 : 4;
    c = size == 1 ? c : size == 2 ? c & 0x1F : size == 3 ? c & 0x0F : c & 0x07;
    for (size_t j = 1; j < size && i + j < length; j++) {
      c = c << 6 | (bytes[i + j] & 0x3F);
    }
    points[n++] = gleam_int((int64_t)c);
    i += size;
  }
  gleam_value list = gleam_list_empty();
  while (n > 0) {
    list = gleam_list_cons(points[--n], list);
  }
  free(points);
  return list;
}

/* --- gleam/erlang/node ------------------------------------------------------- */

/* A native program is not a distributed node. */
gleam_value gleam_erlang_node_self(void) { return atom_named("nonode@nohost"); }

gleam_value gleam_erlang_node_visible(void) { return gleam_list_empty(); }

/* Error(LocalNodeIsNotAlive). */
gleam_value gleam_erlang_node_connect(gleam_value node) {
  (void)node;
  return gleam_error(gleam_nullary(1));
}

/* --- gleam/erlang/application --------------------------------------------- */

/* A native program has no OTP applications, so no priv directories. */
gleam_value gleam_erlang_priv_directory(gleam_value name) {
  (void)name;
  return gleam_error(GLEAM_NIL);
}

/* --- gleam/erlang/process: processes -------------------------------------- */

gleam_value gleam_erlang_self(void) { return gleam_rt_self(); }

gleam_value gleam_erlang_spawn(gleam_value function) {
  return gleam_rt_spawn(gleam_dup(function), 1);
}

gleam_value gleam_erlang_spawn_unlinked(gleam_value function) {
  return gleam_rt_spawn(gleam_dup(function), 0);
}

static uint64_t name_counter;

/* An atom `<prefix>$<unique positive integer>`. */
gleam_value gleam_erlang_new_name(gleam_value prefix) {
  size_t length = gleam_string_length(prefix);
  char *name = (char *)malloc(length + 32);
  if (name == NULL) {
    abort();
  }
  memcpy(name, gleam_string_data(prefix), length);
  int suffix = snprintf(name + length, 32, "$%llu", (unsigned long long)++name_counter);
  gleam_value atom = gleam_rt_atom(name, length + (size_t)suffix);
  free(name);
  return atom;
}

gleam_value gleam_erlang_send(gleam_value pid, gleam_value message) {
  gleam_rt_send(pid, gleam_dup(message));
  return GLEAM_NIL;
}

gleam_value gleam_erlang_is_alive(gleam_value pid) { return gleam_bool(gleam_rt_is_alive(pid)); }

gleam_value gleam_erlang_sleep(gleam_value milliseconds) {
  gleam_rt_sleep(gleam_int_value(milliseconds));
  return GLEAM_NIL;
}

gleam_value gleam_erlang_sleep_forever(void) {
  gleam_rt_sleep(-1);
  return GLEAM_NIL;
}

gleam_value gleam_erlang_flush_messages(void) {
  gleam_rt_flush_messages();
  return GLEAM_NIL;
}

/* --- Receiving ------------------------------------------------------------- */

static int is_tuple(gleam_value value) {
  return gleam_is_fields(value) && gleam_header_of(value)->kind == GLEAM_KIND_FIELDS &&
         gleam_header_of(value)->tag == 0 && gleam_header_of(value)->count > 0;
}

/* The tag of a subject's messages: `Subject(owner, tag)`'s tag or
 * `NamedSubject(name)`'s name (borrowed). */
static gleam_value subject_tag(gleam_value subject) {
  return gleam_tag(subject) == 0 ? gleam_field(subject, 1) : gleam_field(subject, 0);
}

static int match_subject(void *context, gleam_value message) {
  gleam_value tag = *(gleam_value *)context;
  return is_tuple(message) && gleam_header_of(message)->count == 2 &&
         gleam_rt_eq(gleam_field(message, 0), tag) == GLEAM_TRUE;
}

/* The message of a `#(tag, message)` (owned): the message (owned). */
static gleam_value payload(gleam_value message) {
  gleam_value value = gleam_dup(gleam_field(message, 1));
  gleam_drop(message);
  return value;
}

gleam_value gleam_erlang_receive(gleam_value subject, gleam_value timeout) {
  gleam_value tag = subject_tag(subject);
  gleam_value message;
  int found = gleam_rt_receive(match_subject, &tag, gleam_int_value(timeout), &message);
  return found ? gleam_ok(payload(message)) : gleam_error(GLEAM_NIL);
}

gleam_value gleam_erlang_receive_forever(gleam_value subject) {
  gleam_value tag = subject_tag(subject);
  gleam_value message;
  (void)gleam_rt_receive(match_subject, &tag, -1, &message);
  return payload(message);
}

/* --- Selectors --------------------------------------------------------------- */

gleam_value gleam_erlang_new_selector(void) { return gleam_rt_dict_new(); }

gleam_value gleam_erlang_insert_selector_handler(gleam_value selector, gleam_value key,
                                                 gleam_value handler) {
  return gleam_rt_dict_insert(selector, gleam_dup(key), gleam_dup(handler));
}

gleam_value gleam_erlang_remove_selector_handler(gleam_value selector, gleam_value key) {
  return gleam_rt_dict_delete(selector, key);
}

/* maps:merge(A, B): B's handlers win. */
gleam_value gleam_erlang_merge_selector(gleam_value a, gleam_value b) {
  gleam_value result = gleam_dup(a);
  gleam_dict_iter iter;
  gleam_value key, handler;
  gleam_rt_dict_iter_start(&iter, b);
  while (gleam_rt_dict_iter_next(&iter, &key, &handler)) {
    gleam_value next = gleam_rt_dict_insert(result, gleam_dup(key), gleam_dup(handler));
    gleam_drop(result);
    result = next;
  }
  return result;
}

static gleam_value wrap_handler(void *wrap, gleam_value key, gleam_value handler) {
  (void)key;
  return gleam_rt_call1(gleam_dup(*(gleam_value *)wrap), gleam_dup(handler));
}

/* Each handler of `selector` replaced by `wrap(handler)` (map_selector's
 * Gleam body makes `wrap`, since C cannot make closures). */
gleam_value gleam_erlang_map_handlers(gleam_value selector, gleam_value wrap) {
  return gleam_rt_dict_map_values(selector, wrap_handler, &wrap);
}

static gleam_value atom_down(void) { return atom_named("DOWN"); }

static int is_down(gleam_value message) {
  return is_tuple(message) && gleam_header_of(message)->count == 5 &&
         gleam_field(message, 0) == atom_down();
}

typedef struct {
  gleam_value handlers;
  gleam_value handler; /* borrowed from `handlers`, once one matches */
  int down;            /* whether it is a monitor's handler */
} selection;

static int match_selector(void *context, gleam_value message) {
  selection *s = (selection *)context;
  if (is_down(message)) {
    s->handler = gleam_rt_dict_get(s->handlers, gleam_field(message, 1));
    if (s->handler != 0) {
      s->down = 1;
      return 1;
    }
  }
  if (is_tuple(message)) {
    gleam_value key = gleam_tuple2(gleam_dup(gleam_field(message, 0)),
                                   gleam_int(gleam_header_of(message)->count));
    s->handler = gleam_rt_dict_get(s->handlers, key);
    gleam_drop(key);
    if (s->handler != 0) {
      s->down = 0;
      return 1;
    }
  }
  /* The `Anything` constructor. */
  s->handler = gleam_rt_dict_get(s->handlers, gleam_nullary(0));
  s->down = 0;
  return s->handler != 0;
}

gleam_value gleam_erlang_cast_down_message(gleam_value message);

/* `handler(message)`, or `handler(cast_down_message(message))` for a
 * monitor's handler (owned message). */
static gleam_value run_handler(selection *s, gleam_value message) {
  if (s->down) {
    gleam_value down = gleam_erlang_cast_down_message(message);
    gleam_drop(message);
    message = down;
  }
  return gleam_rt_call1(gleam_dup(s->handler), message);
}

gleam_value gleam_erlang_select(gleam_value selector, gleam_value timeout) {
  selection s = {selector, 0, 0};
  gleam_value message;
  if (gleam_rt_receive(match_selector, &s, gleam_int_value(timeout), &message)) {
    return gleam_ok(run_handler(&s, message));
  }
  return gleam_error(GLEAM_NIL);
}

gleam_value gleam_erlang_select_forever(gleam_value selector) {
  selection s = {selector, 0, 0};
  gleam_value message;
  (void)gleam_rt_receive(match_selector, &s, -1, &message);
  return run_handler(&s, message);
}

/* --- Monitors, links and exits ------------------------------------------- */

gleam_value gleam_erlang_monitor(gleam_value flag, gleam_value pid) {
  (void)flag;
  return gleam_rt_monitor(pid);
}

gleam_value gleam_erlang_demonitor(gleam_value monitor) {
  gleam_rt_demonitor(monitor);
  return GLEAM_NIL;
}

/* cast_exit_reason: `normal` is Normal (tag 0), `killed` Killed (tag 1),
 * anything else Abnormal(reason) (tag 2). */
gleam_value gleam_erlang_cast_exit_reason(gleam_value reason) {
  if (reason == atom_named("normal")) {
    return gleam_nullary(0);
  }
  if (reason == atom_named("killed")) {
    return gleam_nullary(1);
  }
  gleam_value abnormal = gleam_object_new(2, 1);
  gleam_set_field(abnormal, 0, gleam_dup(reason));
  return abnormal;
}

/* `#(DOWN, monitor, process, pid, reason)` to ProcessDown(monitor, pid,
 * reason) (tag 0). */
gleam_value gleam_erlang_cast_down_message(gleam_value message) {
  gleam_value down = gleam_object_new(0, 3);
  gleam_set_field(down, 0, gleam_dup(gleam_field(message, 1)));
  gleam_set_field(down, 1, gleam_dup(gleam_field(message, 3)));
  gleam_set_field(down, 2, gleam_erlang_cast_exit_reason(gleam_field(message, 4)));
  return down;
}

gleam_value gleam_erlang_link(gleam_value pid) { return gleam_bool(gleam_rt_link(pid)); }

gleam_value gleam_erlang_unlink(gleam_value pid) {
  gleam_rt_unlink(pid);
  return GLEAM_TRUE;
}

gleam_value gleam_erlang_kill(gleam_value pid, gleam_value flag) {
  (void)flag;
  gleam_rt_exit(pid, atom_named("kill"));
  return GLEAM_TRUE;
}

gleam_value gleam_erlang_send_exit(gleam_value pid, gleam_value reason) {
  gleam_rt_exit(pid, reason);
  return GLEAM_TRUE;
}

gleam_value gleam_erlang_normal_reason(void) { return atom_named("normal"); }

gleam_value gleam_erlang_trap_exits(gleam_value trap) {
  gleam_rt_trap_exits(gleam_bool_value(trap));
  return GLEAM_NIL;
}

/* --- Timers ------------------------------------------------------------------ */

/* erlang:send_after(Delay, Destination, Message). */
gleam_value gleam_erlang_send_after(gleam_value delay, gleam_value destination,
                                    gleam_value message) {
  return gleam_rt_send_after(destination, gleam_int_value(delay), gleam_dup(message));
}

/* erlang:cancel_timer(Timer): the milliseconds left, or `false`. */
gleam_value gleam_erlang_cancel_timer(gleam_value timer) {
  int64_t left = gleam_rt_cancel_timer(timer);
  return left < 0 ? gleam_dynamic_bool(0) : gleam_int(left);
}

/* --- Names --------------------------------------------------------------------- */

gleam_value gleam_erlang_register(gleam_value pid, gleam_value name) {
  return gleam_rt_register(name, pid) ? gleam_ok(GLEAM_NIL) : gleam_error(GLEAM_NIL);
}

gleam_value gleam_erlang_unregister(gleam_value name) {
  return gleam_rt_unregister(name) ? gleam_ok(GLEAM_NIL) : gleam_error(GLEAM_NIL);
}

gleam_value gleam_erlang_process_named(gleam_value name) {
  gleam_value pid = gleam_rt_whereis(name);
  return pid == 0 ? gleam_error(GLEAM_NIL) : gleam_ok(pid);
}
