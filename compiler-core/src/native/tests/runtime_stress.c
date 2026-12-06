/* A stress test of the runtime's allocator and heaps, including the
 * runtime (which calls `gleam_main`) to reach its internals. See
 * "Allocation" and "Processes" in docs/native-backend.md.
 *
 * It keeps SLOTS owned values and replaces random ones with new objects of
 * every kind and of sizes on both sides of the small-object limit: Floats,
 * Strings, bit arrays and their slices, Ints, records (with and without raw
 * Float fields), closures, lists and dicts, sharing parts of the other
 * slots' values. Each slot's deep hash
 * (`gleam_rt_hash`) is recorded when it is made and checked when it is
 * dropped, and all of them now and then, so two live objects sharing memory
 * are noticed even where AddressSanitizer cannot see (inside the
 * allocator's pages). Every so often all slots are dropped at once, to
 * empty and reuse pages. Every so often too, all slots are copied into
 * another heap, as messages are, and the copies checked against them, then
 * dropped, or freed with their heap at once. The runtime reports leaks at
 * exit when GLEAM_RT_CHECK_LEAKS=1 (exit status 3).
 *
 * `tests/llvm.rs` (runtime_allocator_stress) runs it with the runtime as
 * is, with -DGLEAM_RT_SYSTEM_MALLOC (objects malloc'ed one by one, their
 * sizes checked when freed) and with -DGLEAM_RT_WEAK_HASH=0x3FF (dict
 * collision nodes). The optional argument is the number of steps. Under the
 * sanitizers, with the runtime written out (`runtime::GLEAM_RT_C`):
 *
 *   clang -O1 -g -fsanitize=address,undefined -DGLEAM_RT_SYSTEM_MALLOC \
 *     -I <dir of gleam_rt.h and gleam_rt.c> runtime_stress.c -lm -pthread \
 *     -o stress
 *   GLEAM_RT_CHECK_LEAKS=1 ./stress 100000
 *
 * (also without -DGLEAM_RT_SYSTEM_MALLOC: ASan then only sees the pages as
 * a whole, but UBSan and the hash checks still apply). */
#include "gleam_rt.c"

#include <stdio.h>
#include <stdlib.h>

/* The entry module defines it; nothing here calls a closure. */
gleam_value gleam_rt_call0(gleam_value closure) {
  (void)closure;
  abort();
}

#define SLOTS 1024

static gleam_value slots[SLOTS];
static uint64_t hashes[SLOTS];
/* An upper bound of the nodes hashing a slot's value visits (shared parts
 * count each time), kept below MAX_WEIGHT so checks stay fast. */
static uint64_t weights[SLOTS];
#define MAX_WEIGHT 4000
/* The weight of the value being made. */
static uint64_t weight;
static uint64_t random_state = 0x9E3779B97F4A7C15u;

/* xorshift64* */
static uint64_t random_next(void) {
  random_state ^= random_state >> 12;
  random_state ^= random_state << 25;
  random_state ^= random_state >> 27;
  return random_state * 0x2545F4914F6CDD1Du;
}

static uint64_t below(uint64_t n) { return random_next() % n; }

static void fail(const char *what, size_t slot) {
  fprintf(stderr, "runtime_stress: %s (slot %zu)\n", what, slot);
  exit(1);
}

static void check(size_t slot) {
  if (gleam_rt_hash(slots[slot]) != hashes[slot]) {
    fail("an object changed while it was live", slot);
  }
}

/* A value for a field: an immediate or a new reference to a slot's value. */
static gleam_value some_field(void) {
  size_t slot = (size_t)below(SLOTS);
  if (below(3) == 0 || weight + weights[slot] > MAX_WEIGHT) {
    return gleam_int((int64_t)below(1000));
  }
  weight += weights[slot];
  return gleam_dup(slots[slot]);
}

/* A slot's value of `kind`, or 0 if a random slot does not hold one. */
static gleam_value slot_of_kind(uint8_t kind) {
  size_t slot = (size_t)below(SLOTS);
  gleam_value value = slots[slot];
  if (gleam_is_immediate(value) || gleam_header_of(value)->kind != kind ||
      weight + weights[slot] > MAX_WEIGHT) {
    return 0;
  }
  weight += weights[slot];
  return value;
}

static gleam_value make_string(void) {
  static char buffer[700];
  size_t length = below(4) == 0 ? (size_t)below(700) : (size_t)below(64);
  for (size_t i = 0; i < length; i++) {
    buffer[i] = (char)('a' + below(26));
  }
  return gleam_string_new(buffer, length);
}

static gleam_value make_bits(void) {
  static uint8_t buffer[600];
  uint64_t length = below(4) == 0 ? below(8 * sizeof buffer) : below(300);
  for (size_t i = 0; i < sizeof buffer; i++) {
    buffer[i] = (uint8_t)random_next();
  }
  return gleam_bits_new(buffer, length);
}

static gleam_value make_slice(void) {
  gleam_value bits = slot_of_kind(GLEAM_KIND_BITS);
  if (bits == 0) {
    return make_bits();
  }
  uint64_t length = gleam_bits_length(bits);
  uint64_t offset = below(length + 1);
  /* Long slices share the bytes (a slice object), short ones copy. */
  return gleam_rt_bits_slice(bits, offset, below(length - offset + 1));
}

static gleam_value make_int(void) {
  gleam_value a = slot_of_kind(GLEAM_KIND_INT);
  gleam_value b = slot_of_kind(GLEAM_KIND_INT);
  if (a != 0 && b != 0 && gleam_bigint_length(a) + gleam_bigint_length(b) <= 40) {
    return below(2) == 0 ? gleam_rt_int_mul(a, b) : gleam_rt_int_add(a, b);
  }
  return gleam_rt_int_from_u64(random_next() | (uint64_t)1 << 63);
}

static gleam_value make_fields(void) {
  /* Mostly small (1 to 6 fields), sometimes up to 40 (328 bytes), or 70
   * with raw fields only among the first 64. A third are RAW_FIELDS. */
  uint8_t count = (uint8_t)(below(4) == 0 ? 1 + below(below(8) == 0 ? 70 : 40) : 1 + below(6));
  uint64_t raw = 0;
  if (below(3) == 0) {
    raw = random_next() & (count >= 64 ? ~(uint64_t)0 : ((uint64_t)1 << count) - 1);
  }
  gleam_value object = gleam_record_new((uint16_t)below(4), count, raw);
  for (uint8_t i = 0; i < count; i++) {
    if (gleam_field_is_raw(object, i)) {
      gleam_set_raw_field(object, i, (double)(int64_t)random_next() / 7.0);
    } else {
      gleam_set_field(object, i, some_field());
    }
  }
  return object;
}

static gleam_value make_closure(void) {
  uint8_t count = (uint8_t)below(35);
  gleam_header *header = gleam_object_alloc(GLEAM_KIND_CLOSURE, 0, count, 8 + 8 * (size_t)count);
  void *code = (void *)(uintptr_t)(8 * below(1000));
  memcpy(header + 1, &code, sizeof code);
  gleam_value closure = gleam_from_pointer(header);
  for (uint8_t i = 0; i < count; i++) {
    ((gleam_value *)(header + 1))[1 + i] = some_field();
  }
  return closure;
}

static gleam_value make_list(void) {
  uint64_t length = below(8) == 0 ? below(MAX_WEIGHT / 2) : below(50);
  weight += length;
  gleam_value list = gleam_list_empty();
  for (uint64_t i = 0; i < length; i++) {
    gleam_value head = below(8) == 0 ? some_field() : gleam_int((int64_t)i);
    list = gleam_list_cons(head, list);
  }
  return list;
}

static gleam_value make_dict(void) {
  gleam_value dict = slot_of_kind(GLEAM_KIND_DICT);
  dict = dict == 0 ? gleam_rt_dict_new() : gleam_dup(dict);
  uint64_t steps = 1 + below(40);
  weight += steps; /* the keys */
  for (uint64_t i = 0; i < steps; i++) {
    gleam_value key = below(2) == 0 ? gleam_int((int64_t)below(500)) : make_string();
    gleam_value next;
    if (below(3) == 0) {
      next = gleam_rt_dict_delete(dict, key);
      gleam_drop(key);
    } else {
      next = gleam_rt_dict_insert(dict, key, some_field());
    }
    gleam_drop(dict);
    dict = next;
  }
  return dict;
}

static gleam_value make_value(void) {
  switch (below(11)) {
  case 0:
    return gleam_float((double)random_next());
  case 1:
    return make_string();
  case 2: {
    gleam_value a = slot_of_kind(GLEAM_KIND_STRING);
    gleam_value b = slot_of_kind(GLEAM_KIND_STRING);
    return a != 0 && b != 0 ? gleam_rt_string_concat(a, b) : make_string();
  }
  case 3:
    return make_bits();
  case 4:
    return make_slice();
  case 5:
    return make_int();
  case 6:
  case 7:
    return make_fields();
  case 8:
    return make_closure();
  case 9:
    return make_list();
  default:
    return make_dict();
  }
}

static void replace(size_t slot) {
  check(slot);
  gleam_drop(slots[slot]);
  slots[slot] = gleam_nil();
  weights[slot] = 1;
  weight = 1;
  slots[slot] = make_value();
  weights[slot] = weight;
  hashes[slot] = gleam_rt_hash(slots[slot]);
}

/* The heap copies go to. */
static gleam_heap other_heap = HEAP_INIT;

/* Copies every slot into `other_heap` and checks the copies; then drops
 * them all (`free_all` 0), checking that the heap is left empty, or drops
 * half of them and frees the heap at once. */
static void check_copies(int free_all) {
  static gleam_value copies[SLOTS];
  for (size_t i = 0; i < SLOTS; i++) {
    copies[i] = copy_value(&other_heap, slots[i]);
  }
  for (size_t i = 0; i < SLOTS; i++) {
    if (gleam_rt_hash(copies[i]) != hashes[i] || gleam_rt_eq(copies[i], slots[i]) != GLEAM_TRUE) {
      fail("a copy differs", i);
    }
  }
  heap_switch(&other_heap);
  for (size_t i = 0; i < SLOTS; i++) {
    if (!free_all || i % 2 == 0) {
      gleam_drop(copies[i]);
    }
  }
  heap_switch(&main_heap);
  if (free_all) {
    heap_free_all(&other_heap);
  } else if (other_heap.live != 0) {
    fail("copies leaked", 0);
  }
}

void gleam_main(void) {
  long steps = 100000;
  if (gleam_rt_argc() > 1) {
    steps = atol(gleam_rt_argv()[1]);
  }
  for (size_t i = 0; i < SLOTS; i++) {
    slots[i] = gleam_nil();
    hashes[i] = gleam_rt_hash(slots[i]);
    weights[i] = 1;
  }
  for (long step = 1; step <= steps; step++) {
    replace((size_t)below(SLOTS));
    if (step % 5000 == 0) {
      for (size_t i = 0; i < SLOTS; i++) {
        check(i);
      }
      check_copies(step % 10000 == 0);
    }
    if (step % 15000 == 0) {
      for (size_t i = 0; i < SLOTS; i++) {
        check(i);
        gleam_drop(slots[i]);
        slots[i] = gleam_nil();
        hashes[i] = gleam_rt_hash(slots[i]);
        weights[i] = 1;
      }
    }
  }
  for (size_t i = 0; i < SLOTS; i++) {
    check(i);
    gleam_drop(slots[i]);
  }
  printf("ok\n");
}
