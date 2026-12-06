/* The native externals of `gleam/native/process`, on the runtime's
 * processes (gleam_rt.h; "Processes" in gleamx's docs/native-backend.md).
 * Arguments are borrowed and results owned, like every native external's.
 * Subjects' tags and names' and monitors' ids are Ints, the keys of
 * mailbox messages. */
#include "gleam_rt.h"

#include <time.h>

gleam_value gleam_native_self(void) { return gleam_rt_self(); }

gleam_value gleam_native_spawn(gleam_value function) {
  return gleam_rt_spawn(gleam_dup(function), 1);
}

gleam_value gleam_native_spawn_unlinked(gleam_value function) {
  return gleam_rt_spawn(gleam_dup(function), 0);
}

gleam_value gleam_native_is_alive(gleam_value pid) { return gleam_bool(gleam_rt_is_alive(pid)); }

gleam_value gleam_native_sleep(gleam_value milliseconds) {
  gleam_rt_sleep(gleam_int_value(milliseconds));
  return GLEAM_NIL;
}

gleam_value gleam_native_sleep_forever(void) {
  gleam_rt_sleep(-1);
  return GLEAM_NIL;
}

gleam_value gleam_native_coerce(gleam_value value) { return gleam_dup(value); }

gleam_value gleam_native_new_reference(void) { return gleam_rt_make_reference(); }

gleam_value gleam_native_reference_id(gleam_value reference) {
  return gleam_int((int64_t)gleam_id_value(reference));
}

gleam_value gleam_native_unique_integer(void) {
  gleam_value reference = gleam_rt_make_reference();
  int64_t id = (int64_t)gleam_id_value(reference);
  gleam_drop(reference);
  return gleam_int(id);
}

/* --- Messages ---------------------------------------------------------------- */

gleam_value gleam_native_send(gleam_value pid, gleam_value tag, gleam_value message) {
  (void)gleam_rt_send(pid, (uint64_t)gleam_int_value(tag), gleam_dup(message));
  return GLEAM_NIL;
}

gleam_value gleam_native_send_named(gleam_value name, gleam_value message) {
  return gleam_bool(gleam_rt_send(name, gleam_id_value(name), gleam_dup(message)));
}

static int match_tag(void *context, unsigned kind, uint64_t key) {
  return kind == GLEAM_MESSAGE_SUBJECT && key == *(uint64_t *)context;
}

gleam_value gleam_native_receive(gleam_value tag, gleam_value timeout) {
  uint64_t key = (uint64_t)gleam_int_value(tag);
  unsigned kind;
  uint64_t found;
  gleam_value message;
  if (gleam_rt_receive(match_tag, &key, gleam_int_value(timeout), &kind, &found, &message)) {
    return gleam_ok(message);
  }
  return gleam_error(GLEAM_NIL);
}

gleam_value gleam_native_receive_forever(gleam_value tag) {
  uint64_t key = (uint64_t)gleam_int_value(tag);
  unsigned kind;
  uint64_t found;
  gleam_value message;
  (void)gleam_rt_receive(match_tag, &key, -1, &kind, &found, &message);
  return message;
}

typedef struct {
  gleam_value subjects; /* Dict(Int, _) */
  gleam_value monitors; /* Dict(Int, _) */
  int any_monitor;
  int exits;
} selection;

static int match_selection(void *context, unsigned kind, uint64_t key) {
  const selection *s = (const selection *)context;
  switch (kind) {
  case GLEAM_MESSAGE_SUBJECT:
    return gleam_rt_dict_get(s->subjects, gleam_int((int64_t)key)) != 0;
  case GLEAM_MESSAGE_DOWN:
    return s->any_monitor || gleam_rt_dict_get(s->monitors, gleam_int((int64_t)key)) != 0;
  default:
    return s->exits;
  }
}

/* The first message the selection selects: Ok(#(kind, key, message)).
 * Keys are fixnums, so the Ints made to look them up need no freeing. */
gleam_value gleam_native_select(gleam_value subjects, gleam_value monitors, gleam_value any_monitor,
                                gleam_value exits, gleam_value timeout) {
  selection s = {subjects, monitors, gleam_bool_value(any_monitor), gleam_bool_value(exits)};
  unsigned kind;
  uint64_t key;
  gleam_value message;
  if (!gleam_rt_receive(match_selection, &s, gleam_int_value(timeout), &kind, &key, &message)) {
    return gleam_error(GLEAM_NIL);
  }
  gleam_value fields[3] = {gleam_int((int64_t)kind), gleam_int((int64_t)key), message};
  return gleam_ok(gleam_tuple(3, fields));
}

gleam_value gleam_native_flush_messages(void) {
  gleam_rt_flush_messages();
  return GLEAM_NIL;
}

/* --- Exits, links and monitors ------------------------------------------- */

gleam_value gleam_native_monitor(gleam_value pid) { return gleam_rt_monitor(pid); }

gleam_value gleam_native_demonitor(gleam_value monitor) {
  gleam_rt_demonitor(monitor);
  return GLEAM_NIL;
}

gleam_value gleam_native_link(gleam_value pid) { return gleam_bool(gleam_rt_link(pid)); }

gleam_value gleam_native_unlink(gleam_value pid) {
  gleam_rt_unlink(pid);
  return GLEAM_NIL;
}

gleam_value gleam_native_trap_exits(gleam_value trap) {
  gleam_rt_trap_exits(gleam_bool_value(trap));
  return GLEAM_NIL;
}

gleam_value gleam_native_kill(gleam_value pid) {
  gleam_rt_kill(pid);
  return GLEAM_NIL;
}

gleam_value gleam_native_exit(gleam_value pid, gleam_value reason) {
  gleam_rt_exit(pid, reason);
  return GLEAM_NIL;
}

gleam_value gleam_native_exit_self(gleam_value reason) { gleam_rt_exit_self(reason); }

/* --- Timers and names -------------------------------------------------------- */

/* Milliseconds since some point in the past (monotonic). */
gleam_value gleam_native_monotonic_time(void) {
  struct timespec now;
  clock_gettime(CLOCK_MONOTONIC, &now);
  return gleam_int((int64_t)now.tv_sec * 1000 + now.tv_nsec / 1000000);
}


gleam_value gleam_native_send_after(gleam_value destination, gleam_value tag, gleam_value delay,
                                    gleam_value message) {
  return gleam_rt_send_after(destination, (uint64_t)gleam_int_value(tag), gleam_int_value(delay),
                             gleam_dup(message));
}

gleam_value gleam_native_cancel_timer(gleam_value timer) {
  return gleam_int(gleam_rt_cancel_timer(timer));
}

gleam_value gleam_native_register(gleam_value name, gleam_value pid) {
  return gleam_bool(gleam_rt_register(name, pid));
}

gleam_value gleam_native_unregister(gleam_value name) {
  return gleam_bool(gleam_rt_unregister(name));
}

gleam_value gleam_native_whereis(gleam_value name) {
  gleam_value pid = gleam_rt_whereis(name);
  return pid == 0 ? gleam_error(GLEAM_NIL) : gleam_ok(pid);
}
