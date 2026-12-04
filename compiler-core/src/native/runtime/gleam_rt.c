/* The Gleam native runtime. See docs/native-backend.md and gleam_rt.h.
 *
 * Single-threaded: reference counts are not atomic, and the work lists below
 * are global.
 */
#include "gleam_rt.h"

#include <math.h>
#include <setjmp.h>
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

/* Whether a caught panic abandoned objects, so leaks are not reported. */
static int panic_caught;

/* Where a panic jumps to, if it is caught (`gleam_rt_catch_panic`). */
static jmp_buf *panic_handler;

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

/* Dicts, in gleam_rt_dict.c (the same translation unit). */
static gleam_value *dict_values(gleam_header *header, size_t *count);
static int dict_equal(gleam_value a, gleam_value b);

/* The value words an object holds: fields, captures, or a dict node's keys,
 * values and children. */
static gleam_value *object_values(gleam_header *header, size_t *count) {
  switch (header->kind) {
  case GLEAM_KIND_FIELDS:
    *count = header->count;
    return (gleam_value *)(header + 1);
  case GLEAM_KIND_CLOSURE:
    *count = header->count;
    return (gleam_value *)(header + 1) + 1;
  case GLEAM_KIND_BITS:
    /* A slice (count 1) holds the bit array owning its bytes. */
    *count = header->count;
    return (gleam_value *)(header + 1) + 2;
  case GLEAM_KIND_DICT:
    return dict_values(header, count);
  default:
    *count = 0;
    return NULL;
  }
}

gleam_value gleam_rt_reset(gleam_value object, uint64_t kept) {
  gleam_header *header = gleam_header_of(object);
  if (header->rc != 1) {
    if (header->rc != 0) {
      header->rc--;
    }
    return GLEAM_NIL;
  }
  gleam_value *fields = (gleam_value *)(header + 1);
  for (unsigned i = 0; i < header->count; i++) {
    gleam_value field = fields[i];
    fields[i] = GLEAM_NIL;
    if (i >= 64 || !((kept >> i) & 1)) {
      gleam_drop(field);
    }
  }
  return object;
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
    return gleam_rt_bits_equal(a, b);
  case GLEAM_KIND_INT:
    /* Ints are canonical: equal BIGINTs have the same sign and limbs. */
    return gleam_rt_int_compare(a, b) == 0;
  case GLEAM_KIND_DICT:
    return dict_equal(a, b);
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
  /* Pairs of values to compare, on an explicit stack above `base`: comparing
   * dicts compares their keys and values with nested calls. */
  size_t base = eq_list.length;
  work_push(&eq_list, a);
  work_push(&eq_list, b);
  while (eq_list.length > base) {
    gleam_value y = eq_list.items[--eq_list.length];
    gleam_value x = eq_list.items[--eq_list.length];
    if (x == y) {
      continue;
    }
    if (gleam_is_immediate(x) || gleam_is_immediate(y) || !objects_equal(x, y)) {
      eq_list.length = base;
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

gleam_value gleam_rt_string_starts_with(gleam_value a, gleam_value prefix) {
  size_t length = gleam_string_length(prefix);
  return gleam_bool(gleam_string_length(a) >= length &&
                    memcmp(gleam_string_data(a), gleam_string_data(prefix), length) == 0);
}

gleam_value gleam_rt_string_drop_prefix(gleam_value a, gleam_value prefix) {
  size_t length = gleam_string_length(prefix);
  return gleam_string_new(gleam_string_data(a) + length, gleam_string_length(a) - length);
}

/* --- Inspection -------------------------------------------------------- */

/* A growable byte buffer. */
typedef struct {
  char *data;
  size_t length;
  size_t capacity;
} text_buffer;

static void text_append(text_buffer *text, const char *bytes, size_t length) {
  if (text->length + length > text->capacity) {
    size_t capacity = text->capacity == 0 ? 64 : text->capacity * 2;
    while (capacity < text->length + length) {
      capacity *= 2;
    }
    char *data = (char *)realloc(text->data, capacity);
    if (data == NULL) {
      out_of_memory();
    }
    text->data = data;
    text->capacity = capacity;
  }
  if (length != 0) {
    memcpy(text->data + text->length, bytes, length);
  }
  text->length += length;
}

static void text_puts(text_buffer *text, const char *string) {
  text_append(text, string, strlen(string));
}

static void text_int(text_buffer *text, int64_t n) {
  char digits[24];
  int length = snprintf(digits, sizeof digits, "%lld", (long long)n);
  text_append(text, digits, (size_t)length);
}

/* Writes `x` like Erlang's `float_to_list(X, [short])` to `out` (at least
 * 32 bytes), returning the length: the shortest digits that read back as
 * `x`, in decimal notation (`0.001`, `100.0`) when that is no longer than
 * the scientific notation (`1.0e-4`, `1.0e3`) and |x| < 2^53, else in
 * scientific notation. */
static size_t format_float(double x, char *out) {
  if (x != x) {
    strcpy(out, "NaN");
    return 3;
  }
  size_t length = 0;
  if (signbit(x)) {
    out[length++] = '-';
    x = -x;
  }
  if (x == HUGE_VAL) {
    strcpy(out + length, "Infinity");
    return length + 8;
  }
  if (x == 0.0) {
    strcpy(out + length, "0.0");
    return length + 3;
  }
  /* The shortest precision that reads back: "d.ddde+XX". */
  char scientific[40];
  for (int precision = 0; precision <= 17; precision++) {
    snprintf(scientific, sizeof scientific, "%.*e", precision, x);
    if (strtod(scientific, NULL) == x) {
      break;
    }
  }
  char digits[24];
  int digit_count = 0;
  const char *c = scientific;
  for (; *c != 'e'; c++) {
    if (*c >= '0' && *c <= '9') {
      digits[digit_count++] = *c;
    }
  }
  int exponent = atoi(c + 1);
  while (digit_count > 1 && digits[digit_count - 1] == '0') {
    digit_count--;
  }

  char exponent_text[8];
  int exponent_length = snprintf(exponent_text, sizeof exponent_text, "%d", exponent);
  int scientific_length = 2 + (digit_count > 1 ? digit_count - 1 : 1) + 1 + exponent_length;
  int decimal_length;
  if (exponent >= 0) {
    decimal_length = digit_count <= exponent + 1 ? exponent + 3 : digit_count + 1;
  } else {
    decimal_length = 1 - exponent + digit_count;
  }

  char *p = out + length;
  if (x < 9007199254740992.0 && decimal_length <= scientific_length) {
    if (exponent >= 0) {
      for (int i = 0; i <= exponent || i < digit_count; i++) {
        if (i == exponent + 1) {
          *p++ = '.';
        }
        *p++ = i < digit_count ? digits[i] : '0';
      }
      if (digit_count <= exponent + 1) {
        *p++ = '.';
        *p++ = '0';
      }
    } else {
      *p++ = '0';
      *p++ = '.';
      for (int i = 0; i < -exponent - 1; i++) {
        *p++ = '0';
      }
      memcpy(p, digits, (size_t)digit_count);
      p += digit_count;
    }
  } else {
    *p++ = digits[0];
    *p++ = '.';
    if (digit_count > 1) {
      memcpy(p, digits + 1, (size_t)digit_count - 1);
      p += digit_count - 1;
    } else {
      *p++ = '0';
    }
    *p++ = 'e';
    memcpy(p, exponent_text, (size_t)exponent_length);
    p += exponent_length;
  }
  *p = 0;
  return (size_t)(p - out);
}

gleam_value gleam_rt_float_to_string(double x) {
  char digits[40];
  return gleam_string_new(digits, format_float(x, digits));
}

/* The length of the UTF-8 sequence at `bytes` and its code point, or 0 if
 * it is not valid UTF-8 (overlong, a surrogate, above U+10FFFF, cut). */
static size_t utf8_decode(const unsigned char *bytes, size_t length, uint32_t *code_point) {
  unsigned char first = bytes[0];
  size_t size;
  uint32_t value;
  uint32_t minimum;
  if (first < 0x80) {
    *code_point = first;
    return 1;
  } else if ((first & 0xE0) == 0xC0) {
    size = 2;
    value = first & 0x1F;
    minimum = 0x80;
  } else if ((first & 0xF0) == 0xE0) {
    size = 3;
    value = first & 0x0F;
    minimum = 0x800;
  } else if ((first & 0xF8) == 0xF0) {
    size = 4;
    value = first & 0x07;
    minimum = 0x10000;
  } else {
    return 0;
  }
  if (size > length) {
    return 0;
  }
  for (size_t i = 1; i < size; i++) {
    if ((bytes[i] & 0xC0) != 0x80) {
      return 0;
    }
    value = (value << 6) | (bytes[i] & 0x3F);
  }
  if (value < minimum || value > 0x10FFFF || (value >= 0xD800 && value <= 0xDFFF)) {
    return 0;
  }
  *code_point = value;
  return size;
}

static int is_utf8(const unsigned char *bytes, size_t length) {
  uint32_t code_point;
  for (size_t i = 0; i < length;) {
    size_t size = utf8_decode(bytes + i, length - i, &code_point);
    if (size == 0) {
      return 0;
    }
    i += size;
  }
  return 1;
}

/* Bytes like Erlang's `echo`: a quoted string with escapes when they are
 * UTF-8, else `<<1, 2>>`; `trailing_bits` (1 to 7) more bits after the
 * bytes make it a bit array, `<<1, 2:size(3)>>`. */
static void inspect_bytes(text_buffer *text, const unsigned char *bytes, size_t length,
                          unsigned trailing_bits) {
  if (trailing_bits == 0 && is_utf8(bytes, length)) {
    text_puts(text, "\"");
    uint32_t code_point;
    for (size_t i = 0; i < length;) {
      size_t size = utf8_decode(bytes + i, length - i, &code_point);
      switch (code_point) {
      case '"':
        text_puts(text, "\\\"");
        break;
      case '\\':
        text_puts(text, "\\\\");
        break;
      case '\r':
        text_puts(text, "\\r");
        break;
      case '\n':
        text_puts(text, "\\n");
        break;
      case '\t':
        text_puts(text, "\\t");
        break;
      case '\f':
        text_puts(text, "\\f");
        break;
      default:
        if (code_point < 32 || (code_point >= 127 && code_point < 160)) {
          char escape[16];
          int escape_length = snprintf(escape, sizeof escape, "\\u{%04X}", (unsigned)code_point);
          text_append(text, escape, (size_t)escape_length);
        } else {
          text_append(text, (const char *)bytes + i, size);
        }
      }
      i += size;
    }
    text_puts(text, "\"");
    return;
  }
  text_puts(text, "<<");
  for (size_t i = 0; i < length; i++) {
    if (i != 0) {
      text_puts(text, ", ");
    }
    text_int(text, bytes[i]);
  }
  if (trailing_bits != 0) {
    if (length != 0) {
      text_puts(text, ", ");
    }
    text_int(text, bytes[length] >> (8 - trailing_bits));
    text_puts(text, ":size(");
    text_int(text, trailing_bits);
    text_puts(text, ")");
  }
  text_puts(text, ">>");
}

/* The arguments of the custom type whose fields are being printed: a
 * field's GLEAM_TYPE_PARAM n is args[n], itself relative to `outer`. */
typedef struct inspect_env {
  const gleam_type_desc *const *args;
  uint64_t count;
  const struct inspect_env *outer;
} inspect_env;

enum { ITEM_VALUE, ITEM_TEXT, ITEM_LIST_REST };

/* Work to do, on an explicit stack so deep values do not overflow the C
 * stack. ITEM_LIST_REST prints the elements of the list `value` after the
 * first one, then `]`. */
typedef struct {
  int kind;
  gleam_value value;
  const gleam_type_desc *type;
  const inspect_env *env;
  const char *text;
} inspect_item;

typedef struct {
  text_buffer text;
  inspect_item *items;
  size_t length;
  size_t capacity;
  /* Every environment allocated, freed at the end. */
  inspect_env **envs;
  size_t env_count;
  size_t env_capacity;
} inspector;

static void *grow(void *items, size_t *capacity, size_t size) {
  *capacity = *capacity == 0 ? 32 : *capacity * 2;
  void *grown = realloc(items, *capacity * size);
  if (grown == NULL) {
    out_of_memory();
  }
  return grown;
}

static void push_item(inspector *in, int kind, gleam_value value, const gleam_type_desc *type,
                      const inspect_env *env, const char *text) {
  if (in->length == in->capacity) {
    in->items = (inspect_item *)grow(in->items, &in->capacity, sizeof(inspect_item));
  }
  inspect_item *item = &in->items[in->length++];
  item->kind = kind;
  item->value = value;
  item->type = type;
  item->env = env;
  item->text = text;
}

static void push_value(inspector *in, gleam_value value, const gleam_type_desc *type,
                       const inspect_env *env) {
  push_item(in, ITEM_VALUE, value, type, env, NULL);
}

static void push_text(inspector *in, const char *text) {
  push_item(in, ITEM_TEXT, 0, NULL, NULL, text);
}

static const inspect_env *new_env(inspector *in, const gleam_type_desc *const *args,
                                  uint64_t count, const inspect_env *outer) {
  inspect_env *env = (inspect_env *)malloc(sizeof(inspect_env));
  if (env == NULL) {
    out_of_memory();
  }
  env->args = args;
  env->count = count;
  env->outer = outer;
  if (in->env_count == in->env_capacity) {
    in->envs = (inspect_env **)grow(in->envs, &in->env_capacity, sizeof(inspect_env *));
  }
  in->envs[in->env_count++] = env;
  return env;
}

static int is_object(gleam_value value, uint8_t kind) {
  return !gleam_is_immediate(value) && gleam_header_of(value)->kind == kind;
}

/* Whether `value` is a list cell: a FIELDS object with tag 1 and 2 fields. */
static int is_list_cell(gleam_value value) {
  if (!is_object(value, GLEAM_KIND_FIELDS)) {
    return 0;
  }
  gleam_header *header = gleam_header_of(value);
  return header->tag == 1 && header->count == 2;
}

static int is_list(gleam_value value) {
  while (is_list_cell(value)) {
    value = gleam_list_tail(value);
  }
  return value == GLEAM_EMPTY_LIST;
}

/* `(fields)`, the field `i` of type `types[i]` (unknown when `types` is
 * NULL). */
static void push_fields(inspector *in, gleam_value object, const gleam_type_desc *const *types,
                        const inspect_env *env) {
  size_t count = gleam_header_of(object)->count;
  text_puts(&in->text, "(");
  push_text(in, ")");
  for (size_t i = count; i > 0; i--) {
    push_value(in, gleam_field(object, i - 1), types == NULL ? NULL : types[i - 1], env);
    if (i > 1) {
      push_text(in, ", ");
    }
  }
}

/* A list, `[1, 2]`, or `charlist.from_string("ab")` like on Erlang when
 * every element could be an Int and is in 32..126. */
static void inspect_list(inspector *in, gleam_value list, const gleam_type_desc *element,
                         const inspect_env *env, uint64_t element_kind) {
  int charlist = list != GLEAM_EMPTY_LIST &&
                 (element_kind == GLEAM_TYPE_INT || element_kind == GLEAM_TYPE_UTF_CODEPOINT ||
                  element_kind == GLEAM_TYPE_UNKNOWN);
  for (gleam_value cell = list; charlist && cell != GLEAM_EMPTY_LIST;
       cell = gleam_list_tail(cell)) {
    gleam_value head = gleam_list_head(cell);
    charlist = gleam_is_immediate(head) && gleam_int_value(head) >= 32 &&
               gleam_int_value(head) <= 126;
  }
  if (charlist) {
    text_puts(&in->text, "charlist.from_string(\"");
    for (gleam_value cell = list; cell != GLEAM_EMPTY_LIST; cell = gleam_list_tail(cell)) {
      char c = (char)gleam_int_value(gleam_list_head(cell));
      text_append(&in->text, &c, 1);
    }
    text_puts(&in->text, "\")");
    return;
  }
  text_puts(&in->text, "[");
  if (list == GLEAM_EMPTY_LIST) {
    text_puts(&in->text, "]");
    return;
  }
  push_item(in, ITEM_LIST_REST, gleam_list_tail(list), element, env, NULL);
  push_value(in, gleam_list_head(list), element, env);
}

/* For qsort: entries (key, value) by key. */
static int compare_entries(const void *a, const void *b) {
  return gleam_rt_compare(*(const gleam_value *)a, *(const gleam_value *)b);
}

static void inspect_function(inspector *in, int64_t arity) {
  text_puts(&in->text, "//fn(");
  if (arity < 0) {
    text_puts(&in->text, "...");
  }
  for (int64_t i = 0; i < arity; i++) {
    char name[3] = {',', ' ', (char)('a' + i % 26)};
    text_append(&in->text, i == 0 ? name + 2 : name, i == 0 ? 1 : 3);
  }
  text_puts(&in->text, ") { ... }");
}

/* A dict like on Erlang, `dict.from_list([#(key, value), ..])`, its entries
 * sorted by key (`gleam_rt_compare`) so the output only depends on the
 * entries. The keys and values are of `key_type` and `value_type`. */
static void push_dict(inspector *in, gleam_value dict, const gleam_type_desc *key_type,
                      const gleam_type_desc *value_type, const inspect_env *env) {
  size_t count = (size_t)gleam_rt_dict_size(dict);
  text_puts(&in->text, "dict.from_list([");
  push_text(in, "])");
  if (count == 0) {
    return;
  }
  gleam_value *entries = (gleam_value *)malloc(2 * count * sizeof(gleam_value));
  if (entries == NULL) {
    out_of_memory();
  }
  gleam_dict_iter iter;
  size_t length = 0;
  gleam_rt_dict_iter_start(&iter, dict);
  while (gleam_rt_dict_iter_next(&iter, &entries[2 * length], &entries[2 * length + 1])) {
    length++;
  }
  /* Small dicts iterate in key order already. */
  if (length > GLEAM_DICT_SORTED_MAX) {
    qsort(entries, length, 2 * sizeof(gleam_value), compare_entries);
  }
  for (size_t i = length; i > 0; i--) {
    push_text(in, ")");
    push_value(in, entries[2 * (i - 1) + 1], value_type, env);
    push_text(in, ", ");
    push_value(in, entries[2 * (i - 1)], key_type, env);
    push_text(in, "#(");
    if (i > 1) {
      push_text(in, ", ");
    }
  }
  free(entries);
}

/* Objects printed the same whatever their type: Floats, Strings, bit
 * arrays, BIGINTs. Returns 0 for other values. */
static int inspect_scalar(inspector *in, gleam_value value) {
  if (gleam_is_immediate(value)) {
    return 0;
  }
  gleam_header *header = gleam_header_of(value);
  switch (header->kind) {
  case GLEAM_KIND_FLOAT: {
    char digits[40];
    text_append(&in->text, digits, format_float(gleam_float_value(value), digits));
    return 1;
  }
  case GLEAM_KIND_STRING:
    inspect_bytes(&in->text, (const unsigned char *)gleam_string_data(value),
                  gleam_string_length(value), 0);
    return 1;
  case GLEAM_KIND_INT: {
    gleam_value digits = gleam_rt_int_to_string(value);
    text_append(&in->text, gleam_string_data(digits), gleam_string_length(digits));
    gleam_drop(digits);
    return 1;
  }
  case GLEAM_KIND_BITS: {
    /* The bits may start at any bit of the data (a slice): copy them to
     * whole bytes first. */
    uint64_t bits = gleam_bits_length(value);
    size_t byte_count = (size_t)((bits + 7) / 8);
    unsigned char *bytes = malloc(byte_count == 0 ? 1 : byte_count);
    if (bytes == NULL) {
      abort();
    }
    for (size_t i = 0; i < byte_count; i++) {
      bytes[i] = gleam_bits_byte(value, i);
    }
    inspect_bytes(&in->text, bytes, (size_t)(bits / 8), (unsigned)(bits % 8));
    free(bytes);
    return 1;
  }
  default:
    return 0;
  }
}

/* A value whose type is not known: immediates are Ints, FIELDS objects
 * lists or tuples when they look like one, else `//native(#tag(fields))`. */
static void inspect_untyped(inspector *in, gleam_value value) {
  if (gleam_is_immediate(value)) {
    text_int(&in->text, gleam_int_value(value));
    return;
  }
  if (inspect_scalar(in, value)) {
    return;
  }
  gleam_header *header = gleam_header_of(value);
  switch (header->kind) {
  case GLEAM_KIND_CLOSURE:
    /* A closure does not record its arity. */
    inspect_function(in, -1);
    return;
  case GLEAM_KIND_DICT:
    push_dict(in, value, NULL, NULL, NULL);
    return;
  case GLEAM_KIND_FIELDS:
    if (header->count == 0) {
      /* Only Dynamic atoms are FIELDS objects without fields. */
      text_puts(&in->text, header->tag == GLEAM_DYNAMIC_TRUE    ? "True"
                           : header->tag == GLEAM_DYNAMIC_FALSE ? "False"
                                                                : "Nil");
    } else if (is_list(value)) {
      inspect_list(in, value, NULL, NULL, GLEAM_TYPE_UNKNOWN);
    } else if (header->tag == 0) {
      text_puts(&in->text, "#");
      push_fields(in, value, NULL, NULL);
    } else {
      text_puts(&in->text, "//native(#");
      text_int(&in->text, header->tag);
      push_text(in, ")");
      push_fields(in, value, NULL, NULL);
    }
    return;
  default:
    text_puts(&in->text, "//native(?)");
    return;
  }
}

/* A value of a custom type; 0 if the constructor is not known. */
static int inspect_custom(inspector *in, gleam_value value, const gleam_type_desc *type,
                          const inspect_env *env) {
  const gleam_custom_type_desc *custom = type->custom;
  uint64_t tag;
  if (gleam_is_immediate(value)) {
    tag = (uint64_t)(value >> 1);
  } else if (is_object(value, GLEAM_KIND_FIELDS)) {
    tag = gleam_header_of(value)->tag;
  } else {
    return 0;
  }
  if (custom == NULL || tag >= custom->constructor_count) {
    return 0;
  }
  const gleam_constructor_desc *constructor = &custom->constructors[tag];
  if (gleam_is_immediate(value)) {
    if (constructor->field_count != 0) {
      return 0;
    }
    text_puts(&in->text, constructor->name);
    return 1;
  }
  if (constructor->field_count != gleam_header_of(value)->count) {
    return 0;
  }
  text_puts(&in->text, constructor->name);
  const inspect_env *fields_env =
      type->count == 0 ? NULL : new_env(in, type->args, type->count, env);
  push_fields(in, value, constructor->fields, fields_env);
  return 1;
}

static void inspect_value(inspector *in, gleam_value value, const gleam_type_desc *type,
                          const inspect_env *env) {
  /* Replace type parameters by their arguments. */
  while (type != NULL && type->kind == GLEAM_TYPE_PARAM) {
    if (env == NULL || type->count >= env->count) {
      type = NULL;
      break;
    }
    type = env->args[type->count];
    env = env->outer;
  }
  uint64_t kind = type == NULL ? GLEAM_TYPE_UNKNOWN : type->kind;
  int immediate = gleam_is_immediate(value);
  switch (kind) {
  case GLEAM_TYPE_INT:
  case GLEAM_TYPE_UTF_CODEPOINT:
    if (immediate) {
      text_int(&in->text, gleam_int_value(value));
      return;
    }
    break;
  case GLEAM_TYPE_FLOAT:
  case GLEAM_TYPE_STRING:
  case GLEAM_TYPE_BIT_ARRAY:
    if (inspect_scalar(in, value)) {
      return;
    }
    break;
  case GLEAM_TYPE_BOOL:
    if (value == GLEAM_TRUE || value == GLEAM_FALSE) {
      text_puts(&in->text, value == GLEAM_TRUE ? "True" : "False");
      return;
    }
    break;
  case GLEAM_TYPE_NIL:
    if (value == GLEAM_NIL) {
      text_puts(&in->text, "Nil");
      return;
    }
    break;
  case GLEAM_TYPE_LIST:
    if (is_list(value)) {
      const gleam_type_desc *element = type->args[0];
      /* The element's kind, for the charlist check. */
      const gleam_type_desc *resolved = element;
      const inspect_env *resolved_env = env;
      while (resolved != NULL && resolved->kind == GLEAM_TYPE_PARAM) {
        if (resolved_env == NULL || resolved->count >= resolved_env->count) {
          resolved = NULL;
          break;
        }
        resolved = resolved_env->args[resolved->count];
        resolved_env = resolved_env->outer;
      }
      uint64_t element_kind = resolved == NULL ? GLEAM_TYPE_UNKNOWN : resolved->kind;
      inspect_list(in, value, element, env, element_kind);
      return;
    }
    break;
  case GLEAM_TYPE_RESULT:
    if (is_object(value, GLEAM_KIND_FIELDS) && gleam_header_of(value)->count == 1) {
      int ok = gleam_header_of(value)->tag == 0;
      text_puts(&in->text, ok ? "Ok" : "Error");
      push_fields(in, value, type->args + (ok ? 0 : 1), env);
      return;
    }
    break;
  case GLEAM_TYPE_TUPLE:
    if (type->count == 0 && value == gleam_nullary(0)) {
      text_puts(&in->text, "#()");
      return;
    }
    if (is_object(value, GLEAM_KIND_FIELDS) && gleam_header_of(value)->count == type->count) {
      text_puts(&in->text, "#");
      push_fields(in, value, type->args, env);
      return;
    }
    break;
  case GLEAM_TYPE_FN:
    if (is_object(value, GLEAM_KIND_CLOSURE)) {
      inspect_function(in, (int64_t)type->count);
      return;
    }
    break;
  case GLEAM_TYPE_CUSTOM:
    if (inspect_custom(in, value, type, env)) {
      return;
    }
    break;
  case GLEAM_TYPE_DICT:
    if (is_object(value, GLEAM_KIND_DICT)) {
      push_dict(in, value, type->args[0], type->args[1], env);
      return;
    }
    break;
  default:
    break;
  }
  inspect_untyped(in, value);
}

gleam_value gleam_rt_inspect(gleam_value value, const gleam_type_desc *type) {
  inspector in = {0};
  push_value(&in, value, type, NULL);
  while (in.length != 0) {
    inspect_item item = in.items[--in.length];
    switch (item.kind) {
    case ITEM_TEXT:
      text_puts(&in.text, item.text);
      break;
    case ITEM_LIST_REST:
      if (item.value == GLEAM_EMPTY_LIST) {
        text_puts(&in.text, "]");
      } else {
        text_puts(&in.text, ", ");
        push_item(&in, ITEM_LIST_REST, gleam_list_tail(item.value), item.type, item.env, NULL);
        push_value(&in, gleam_list_head(item.value), item.type, item.env);
      }
      break;
    default:
      inspect_value(&in, item.value, item.type, item.env);
      break;
    }
  }
  gleam_value result = gleam_string_new(in.text.data, in.text.length);
  free(in.text.data);
  free(in.items);
  for (size_t i = 0; i < in.env_count; i++) {
    free(in.envs[i]);
  }
  free(in.envs);
  return result;
}

gleam_value gleam_rt_echo(gleam_value header, gleam_value text) {
  text_buffer out = {0};
  text_append(&out, gleam_string_data(header), gleam_string_length(header));
  text_puts(&out, "\n");
  text_append(&out, gleam_string_data(text), gleam_string_length(text));
  text_puts(&out, "\n");
  fflush(stdout);
  fwrite(out.data, 1, out.length, stderr);
  fflush(stderr);
  free(out.data);
  return GLEAM_NIL;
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
  if (panic_handler != NULL) {
    longjmp(*panic_handler, 1);
  }
  exit(1);
}

int gleam_rt_catch_panic(gleam_value (*run)(void), gleam_value *result) {
  jmp_buf handler;
  jmp_buf *volatile outer = panic_handler;
  if (setjmp(handler) != 0) {
    panic_handler = outer;
    panic_caught = 1;
    return 0;
  }
  panic_handler = &handler;
  gleam_value value = run();
  panic_handler = outer;
  *result = value;
  return 1;
}

/* --- Entry point ------------------------------------------------------- */

int main(int argc, char **argv) {
  stored_argc = argc;
  stored_argv = argv;
  gleam_main();
  fflush(stdout);
  const char *check_leaks = getenv("GLEAM_RT_CHECK_LEAKS");
  if (check_leaks != NULL && strcmp(check_leaks, "1") == 0 && live_objects != 0 &&
      !panic_caught) {
    fprintf(stderr, "gleam_rt: %lld objects leaked\n", (long long)live_objects);
    return 3;
  }
  return 0;
}
