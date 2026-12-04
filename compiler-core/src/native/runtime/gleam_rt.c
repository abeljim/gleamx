/* The Gleam native runtime. See docs/native-backend.md and gleam_rt.h.
 *
 * Single-threaded: reference counts are not atomic, and the work lists below
 * are global.
 */
#include "gleam_rt.h"

#include <stdio.h>
#include <stdlib.h>
#include <string.h>

/* --- Command line and leak checking ------------------------------------ */

static int stored_argc;
static char **stored_argv;

int gleam_rt_argc(void) { return stored_argc; }
char **gleam_rt_argv(void) { return stored_argv; }

/* Objects allocated and not yet freed. */
static int64_t live_objects;

/* --- Memory ------------------------------------------------------------ */

static void out_of_memory(void) {
  fputs("error: out of memory\n", stderr);
  abort();
}

void *gleam_rt_alloc(size_t size) {
  void *object = malloc(size);
  if (object == NULL) {
    out_of_memory();
  }
  live_objects++;
  return object;
}

/* A growable stack of words, reused between calls (the runtime never
 * re-enters a function using one). */
typedef struct {
  gleam_value *items;
  size_t length;
  size_t capacity;
} work_list;

static void work_push(work_list *list, gleam_value value) {
  if (list->length == list->capacity) {
    size_t capacity = list->capacity == 0 ? 256 : list->capacity * 2;
    gleam_value *items = (gleam_value *)realloc(list->items, capacity * sizeof(gleam_value));
    if (items == NULL) {
      out_of_memory();
    }
    list->items = items;
    list->capacity = capacity;
  }
  list->items[list->length++] = value;
}

static work_list free_list;

/* The value words an object holds: fields or captures. */
static gleam_value *object_values(gleam_header *header, size_t *count) {
  switch (header->kind) {
  case GLEAM_KIND_FIELDS:
    *count = header->count;
    return (gleam_value *)(header + 1);
  case GLEAM_KIND_CLOSURE:
    *count = header->count;
    return (gleam_value *)(header + 1) + 1;
  default:
    *count = 0;
    return NULL;
  }
}

void gleam_rt_free(gleam_value value) {
  /* `current` is an object whose last reference was dropped. Its children
   * whose count reaches zero are freed next: one directly (so a list is
   * freed in a loop without growing the work list), the rest through the
   * work list. Never recursive, so long lists don't overflow the C stack. */
  gleam_value current = value;
  for (;;) {
    gleam_header *header = gleam_header_of(current);
    size_t count;
    gleam_value *values = object_values(header, &count);
    gleam_value next = 0;
    for (size_t i = 0; i < count; i++) {
      gleam_value child = values[i];
      if (gleam_is_immediate(child)) {
        continue;
      }
      gleam_header *child_header = gleam_header_of(child);
      if (child_header->rc == 1) {
        if (next != 0) {
          work_push(&free_list, next);
        }
        next = child;
      } else if (child_header->rc != 0) {
        child_header->rc--;
      }
    }
    free(header);
    live_objects--;
    if (next != 0) {
      current = next;
    } else if (free_list.length != 0) {
      current = free_list.items[--free_list.length];
    } else {
      return;
    }
  }
}

void gleam_rt_drop(gleam_value value) { gleam_drop(value); }

/* --- Equality ---------------------------------------------------------- */

static work_list eq_list;

static int bits_equal(gleam_header *a, gleam_header *b) {
  uint64_t a_bits, b_bits;
  memcpy(&a_bits, a + 1, sizeof(uint64_t));
  memcpy(&b_bits, b + 1, sizeof(uint64_t));
  if (a_bits != b_bits) {
    return 0;
  }
  const unsigned char *a_bytes = (const unsigned char *)(a + 1) + sizeof(uint64_t);
  const unsigned char *b_bytes = (const unsigned char *)(b + 1) + sizeof(uint64_t);
  size_t whole = (size_t)(a_bits / 8);
  if (memcmp(a_bytes, b_bytes, whole) != 0) {
    return 0;
  }
  unsigned rest = (unsigned)(a_bits % 8);
  if (rest == 0) {
    return 1;
  }
  unsigned char mask = (unsigned char)(0xFFu << (8 - rest));
  return (a_bytes[whole] & mask) == (b_bytes[whole] & mask);
}

static int strings_equal(gleam_value a, gleam_value b) {
  size_t length = gleam_string_length(a);
  return length == gleam_string_length(b) &&
         memcmp(gleam_string_data(a), gleam_string_data(b), length) == 0;
}

/* Whether two objects of the same kind are equal, pushing pairs of values
 * still to compare. */
static int objects_equal(gleam_value a, gleam_value b) {
  gleam_header *a_header = gleam_header_of(a);
  gleam_header *b_header = gleam_header_of(b);
  if (a_header->kind != b_header->kind) {
    return 0;
  }
  switch (a_header->kind) {
  case GLEAM_KIND_FLOAT:
    return gleam_float_value(a) == gleam_float_value(b);
  case GLEAM_KIND_STRING:
    return strings_equal(a, b);
  case GLEAM_KIND_BITS:
    return bits_equal(a_header, b_header);
  case GLEAM_KIND_CLOSURE: {
    void *a_code, *b_code;
    memcpy(&a_code, a_header + 1, sizeof(void *));
    memcpy(&b_code, b_header + 1, sizeof(void *));
    if (a_code != b_code) {
      return 0;
    }
  }
    /* fall through: compare the captures */
  case GLEAM_KIND_FIELDS: {
    if (a_header->tag != b_header->tag || a_header->count != b_header->count) {
      return 0;
    }
    size_t count;
    gleam_value *a_values = object_values(a_header, &count);
    gleam_value *b_values = object_values(b_header, &count);
    /* Pushed in reverse, so fields are compared first to last. */
    for (size_t i = count; i > 0; i--) {
      if (a_values[i - 1] != b_values[i - 1]) {
        work_push(&eq_list, a_values[i - 1]);
        work_push(&eq_list, b_values[i - 1]);
      }
    }
    return 1;
  }
  default:
    return 0;
  }
}

gleam_value gleam_rt_eq(gleam_value a, gleam_value b) {
  /* Pairs of values to compare, on an explicit stack. */
  eq_list.length = 0;
  work_push(&eq_list, a);
  work_push(&eq_list, b);
  while (eq_list.length != 0) {
    gleam_value y = eq_list.items[--eq_list.length];
    gleam_value x = eq_list.items[--eq_list.length];
    if (x == y) {
      continue;
    }
    if (gleam_is_immediate(x) || gleam_is_immediate(y) || !objects_equal(x, y)) {
      eq_list.length = 0;
      return GLEAM_FALSE;
    }
  }
  return GLEAM_TRUE;
}

gleam_value gleam_rt_string_eq(gleam_value a, gleam_value b) {
  return gleam_bool(a == b || strings_equal(a, b));
}

/* --- Strings ----------------------------------------------------------- */

gleam_value gleam_rt_string_concat(gleam_value a, gleam_value b) {
  size_t a_length = gleam_string_length(a);
  size_t b_length = gleam_string_length(b);
  size_t length = a_length + b_length;
  gleam_header *header =
      gleam_object_alloc(GLEAM_KIND_STRING, 0, 0, sizeof(uint64_t) + length + 1);
  uint64_t length64 = length;
  memcpy(header + 1, &length64, sizeof(uint64_t));
  char *data = (char *)(header + 1) + sizeof(uint64_t);
  memcpy(data, gleam_string_data(a), a_length);
  memcpy(data + a_length, gleam_string_data(b), b_length);
  data[length] = 0;
  return gleam_from_pointer(header);
}

/* --- Panics ------------------------------------------------------------ */

void gleam_rt_panic(uint32_t kind, const char *module, size_t module_length,
                    const char *function, size_t function_length, uint32_t line,
                    gleam_value message) {
  const char *name;
  const char *default_message;
  switch (kind) {
  case GLEAM_PANIC_TODO:
    name = "todo";
    default_message = "`todo` expression evaluated. This code has not yet been implemented.";
    break;
  case GLEAM_PANIC_LET_ASSERT:
    name = "let assert";
    default_message = "Pattern match failed, no pattern matched the value.";
    break;
  case GLEAM_PANIC_ASSERT:
    name = "assert";
    default_message = "Assertion failed.";
    break;
  default:
    name = "panic";
    default_message = "`panic` expression evaluated.";
    break;
  }
  fflush(stdout);
  fprintf(stderr, "error: %s\n", name);
  fprintf(stderr, "module: %.*s\n", (int)module_length, module);
  fprintf(stderr, "function: %.*s\n", (int)function_length, function);
  fprintf(stderr, "line: %u\n", (unsigned)line);
  fputs("message: ", stderr);
  if (message != 0) {
    fwrite(gleam_string_data(message), 1, gleam_string_length(message), stderr);
  } else {
    fputs(default_message, stderr);
  }
  fputc('\n', stderr);
  exit(1);
}

/* --- Entry point ------------------------------------------------------- */

int main(int argc, char **argv) {
  stored_argc = argc;
  stored_argv = argv;
  gleam_main();
  fflush(stdout);
  const char *check_leaks = getenv("GLEAM_RT_CHECK_LEAKS");
  if (check_leaks != NULL && strcmp(check_leaks, "1") == 0 && live_objects != 0) {
    fprintf(stderr, "gleam_rt: %lld objects leaked\n", (long long)live_objects);
    return 3;
  }
  return 0;
}
