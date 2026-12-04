/* gleam/dict on the native target: dicts are the runtime's persistent hash
 * tries (`gleam_rt_dict_*` in gleam_rt.h), like Erlang maps are the BEAM's.
 *
 * Externals borrow their arguments and return owned values. A
 * `TransientDict` is a `Dict`: the "transient" updates are persistent ones,
 * since a borrowed dict cannot be known to be unshared. */
#include "gleam_rt.h"

gleam_value gleam_stdlib_dict_new(void) { return gleam_rt_dict_new(); }

gleam_value gleam_stdlib_dict_size(gleam_value dict) {
  return gleam_int((int64_t)gleam_rt_dict_size(dict));
}

gleam_value gleam_stdlib_dict_get(gleam_value dict, gleam_value key) {
  gleam_value value = gleam_rt_dict_get(dict, key);
  return value == 0 ? gleam_error(GLEAM_NIL) : gleam_ok(gleam_dup(value));
}

gleam_value gleam_stdlib_dict_do_has_key(gleam_value key, gleam_value dict) {
  return gleam_bool(gleam_rt_dict_get(dict, key) != 0);
}

gleam_value gleam_stdlib_dict_do_insert(gleam_value key, gleam_value value, gleam_value dict) {
  return gleam_rt_dict_insert(dict, gleam_dup(key), gleam_dup(value));
}

gleam_value gleam_stdlib_dict_transient_insert(gleam_value key, gleam_value value,
                                               gleam_value transient) {
  return gleam_rt_dict_insert(transient, gleam_dup(key), gleam_dup(value));
}

gleam_value gleam_stdlib_dict_transient_delete(gleam_value key, gleam_value transient) {
  return gleam_rt_dict_delete(transient, key);
}

/* maps:update_with(Key, Fun, Init, Map). */
gleam_value gleam_stdlib_dict_transient_update_with(gleam_value key, gleam_value fun,
                                                    gleam_value init, gleam_value transient) {
  gleam_value existing = gleam_rt_dict_get(transient, key);
  gleam_value value = existing == 0 ? gleam_dup(init)
                                    : gleam_rt_call1(gleam_dup(fun), gleam_dup(existing));
  return gleam_rt_dict_insert(transient, gleam_dup(key), value);
}

static gleam_value call_map(void *fun, gleam_value key, gleam_value value) {
  return gleam_rt_call2(gleam_dup(*(gleam_value *)fun), gleam_dup(key), gleam_dup(value));
}

gleam_value gleam_stdlib_dict_do_map_values(gleam_value fun, gleam_value dict) {
  return gleam_rt_dict_map_values(dict, call_map, &fun);
}

/* maps:fold(Fun, Init, Map): `fun(key, value, acc)`. */
gleam_value gleam_stdlib_dict_do_fold(gleam_value fun, gleam_value initial, gleam_value dict) {
  gleam_value acc = gleam_dup(initial);
  gleam_dict_iter iter;
  gleam_value key, value;
  gleam_rt_dict_iter_start(&iter, dict);
  while (gleam_rt_dict_iter_next(&iter, &key, &value)) {
    acc = gleam_rt_call3(gleam_dup(fun), gleam_dup(key), gleam_dup(value), acc);
  }
  return acc;
}

/* The list of `part(key, value)` for every entry, in iteration order (like
 * maps:to_list, maps:keys and maps:values: sorted by key for a dict of at
 * most 32 entries). */
static gleam_value entries_list(gleam_value dict, gleam_value (*part)(gleam_value key,
                                                                      gleam_value value)) {
  gleam_value list = GLEAM_EMPTY_LIST;
  gleam_value last = 0;
  gleam_dict_iter iter;
  gleam_value key, value;
  gleam_rt_dict_iter_start(&iter, dict);
  while (gleam_rt_dict_iter_next(&iter, &key, &value)) {
    /* Appended to the new, still unshared list: its last cell's tail is
     * set when the next cell exists. */
    gleam_value cell = gleam_list_cons(part(key, value), GLEAM_EMPTY_LIST);
    if (last == 0) {
      list = cell;
    } else {
      gleam_set_field(last, 1, cell);
    }
    last = cell;
  }
  return list;
}

static gleam_value entry_pair(gleam_value key, gleam_value value) {
  return gleam_tuple2(gleam_dup(key), gleam_dup(value));
}

static gleam_value entry_key(gleam_value key, gleam_value value) {
  (void)value;
  return gleam_dup(key);
}

static gleam_value entry_value(gleam_value key, gleam_value value) {
  (void)key;
  return gleam_dup(value);
}

gleam_value gleam_stdlib_dict_to_list(gleam_value dict) { return entries_list(dict, entry_pair); }

gleam_value gleam_stdlib_dict_keys(gleam_value dict) { return entries_list(dict, entry_key); }

gleam_value gleam_stdlib_dict_values(gleam_value dict) { return entries_list(dict, entry_value); }
