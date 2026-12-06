/* `gleam/int` and `gleam/float` externals, with the semantics of the Erlang
 * target's (`erlang:integer_to_binary`, `binary_to_float`, `math:pow`, ...).
 * The Int algorithms are in the runtime (gleam_rt_int.c). Arguments are
 * borrowed, results owned. */
#include "gleam_rt.h"

#include <math.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>

static GLEAM_NORETURN void number_panic(const char *module, const char *function,
                                        const char *message) {
  gleam_rt_panic(GLEAM_PANIC_PANIC, module, strlen(module), function, strlen(function), 0,
                 gleam_string(message));
}

/* --- Int ------------------------------------------------------------------ */

static gleam_value parsed_int(gleam_value int_or_zero) {
  return int_or_zero == 0 ? gleam_error(GLEAM_NIL) : gleam_ok(int_or_zero);
}

gleam_value gleam_stdlib_int_parse(gleam_value string) {
  return parsed_int(gleam_rt_int_from_string(gleam_string_data(string), gleam_string_length(string)));
}

/* `base` is from 2 to 36 (`int.base_parse` checks). */
gleam_value gleam_stdlib_int_do_base_parse(gleam_value string, gleam_value base) {
  return parsed_int(gleam_rt_int_from_base_string(
      gleam_string_data(string), gleam_string_length(string), (unsigned)gleam_int_value(base)));
}

gleam_value gleam_stdlib_int_to_string(gleam_value n) { return gleam_rt_int_to_string(n); }

/* `base` is from 2 to 36 (`int.to_base_string` checks). */
gleam_value gleam_stdlib_int_do_to_base_string(gleam_value n, gleam_value base) {
  return gleam_rt_int_to_base_string(n, (unsigned)gleam_int_value(base));
}

static gleam_value int_to_float(gleam_value n, const char *module, const char *function) {
  double x;
  if (!gleam_rt_int_to_double(n, &x)) {
    /* Erlang's `float/1` raises `badarg`. */
    number_panic(module, function, "The Int is too large to be converted to a Float");
  }
  return gleam_float(x);
}

gleam_value gleam_stdlib_int_to_float(gleam_value n) {
  return int_to_float(n, "gleam/int", "to_float");
}

gleam_value gleam_stdlib_int_bitwise_and(gleam_value a, gleam_value b) {
  return gleam_rt_int_and(a, b);
}

gleam_value gleam_stdlib_int_bitwise_or(gleam_value a, gleam_value b) {
  return gleam_rt_int_or(a, b);
}

gleam_value gleam_stdlib_int_bitwise_exclusive_or(gleam_value a, gleam_value b) {
  return gleam_rt_int_xor(a, b);
}

gleam_value gleam_stdlib_int_bitwise_not(gleam_value a) { return gleam_rt_int_not(a); }

/* A shift amount: beyond the int64_t range it saturates, which shifts every
 * bit out (right) or panics with a system limit (left), as on Erlang. */
static int64_t shift_amount(gleam_value shift) {
  int fits;
  int64_t amount = gleam_int_to_i64(shift, &fits);
  if (fits) {
    return amount;
  }
  return gleam_bigint_negative(shift) ? INT64_MIN : INT64_MAX;
}

gleam_value gleam_stdlib_int_bitwise_shift_left(gleam_value a, gleam_value shift) {
  return gleam_rt_int_shift_left(a, shift_amount(shift));
}

gleam_value gleam_stdlib_int_bitwise_shift_right(gleam_value a, gleam_value shift) {
  return gleam_rt_int_shift_right(a, shift_amount(shift));
}

/* --- Float ---------------------------------------------------------------- */

/* Erlang's `binary_to_float` (sys_chars_to_double in erts): an optional
 * sign, digits, a `.` or `,`, digits, and optionally `e` or `E`, an optional
 * sign and digits. The text ends at the first NUL byte, as Erlang reads it as
 * a C string. Values beyond the finite doubles are errors; tiny ones
 * underflow to 0.0. */
gleam_value gleam_stdlib_float_parse(gleam_value string) {
  const char *text = gleam_string_data(string);
  size_t length = gleam_string_length(string);
  const char *nul = memchr(text, 0, length);
  if (nul != NULL) {
    length = (size_t)(nul - text);
  }
  size_t i = 0;
  if (i < length && (text[i] == '+' || text[i] == '-')) {
    i++;
  }
  size_t digits_start = i;
  while (i < length && text[i] >= '0' && text[i] <= '9') {
    i++;
  }
  if (i == digits_start || i == length || (text[i] != '.' && text[i] != ',')) {
    return gleam_error(GLEAM_NIL);
  }
  size_t point = i++;
  digits_start = i;
  while (i < length && text[i] >= '0' && text[i] <= '9') {
    i++;
  }
  if (i == digits_start) {
    return gleam_error(GLEAM_NIL);
  }
  if (i < length && (text[i] == 'e' || text[i] == 'E')) {
    i++;
    if (i < length && (text[i] == '+' || text[i] == '-')) {
      i++;
    }
    digits_start = i;
    while (i < length && text[i] >= '0' && text[i] <= '9') {
      i++;
    }
    if (i == digits_start) {
      return gleam_error(GLEAM_NIL);
    }
  }
  if (i != length) {
    return gleam_error(GLEAM_NIL);
  }
  /* strtod wants a NUL-terminated string with a `.` (the C locale's). */
  char *copy = malloc(length + 1);
  if (copy == NULL) {
    fputs("error: out of memory\n", stderr);
    abort();
  }
  memcpy(copy, text, length);
  copy[length] = 0;
  copy[point] = '.';
  double x = strtod(copy, NULL);
  free(copy);
  if (!isfinite(x)) {
    return gleam_error(GLEAM_NIL);
  }
  return gleam_ok(gleam_float(x));
}

gleam_value gleam_stdlib_float_to_string(gleam_value x) {
  return gleam_rt_float_to_string(gleam_float_value(x));
}

gleam_value gleam_stdlib_float_ceiling(gleam_value x) {
  return gleam_float(ceil(gleam_float_value(x)));
}

gleam_value gleam_stdlib_float_floor(gleam_value x) {
  return gleam_float(floor(gleam_float_value(x)));
}

/* JavaScript's `Math.round`: to the nearest Int, halves towards positive
 * infinity. `float.round` only uses it on non-negative Floats, where it is
 * Erlang's `round/1`. `x - floor(x)` is exact for every double. */
gleam_value gleam_stdlib_float_js_round(gleam_value x) {
  double value = gleam_float_value(x);
  double rounded = floor(value);
  if (value - rounded >= 0.5) {
    rounded += 1.0;
  }
  return gleam_rt_int_from_double(rounded);
}

gleam_value gleam_stdlib_float_truncate(gleam_value x) {
  return gleam_rt_int_from_double(gleam_float_value(x));
}

gleam_value gleam_stdlib_float_do_to_float(gleam_value n) {
  return int_to_float(n, "gleam/float", "to_precision");
}

/* `math:pow`, `math:log` and `math:exp`. The Gleam wrappers rule out the
 * arguments without a real result; where Erlang raises `badarith` on
 * overflow, the result is infinite, like other native Float arithmetic. */
gleam_value gleam_stdlib_float_do_power(gleam_value base, gleam_value exponent) {
  return gleam_float(pow(gleam_float_value(base), gleam_float_value(exponent)));
}

gleam_value gleam_stdlib_float_do_log(gleam_value x) {
  return gleam_float(log(gleam_float_value(x)));
}

gleam_value gleam_stdlib_float_exponential(gleam_value x) {
  return gleam_float(exp(gleam_float_value(x)));
}

/* `rand:uniform/0`: a Float in [0.0, 1.0), from xoshiro256** (Blackman and
 * Vigna) seeded once per process from /dev/urandom, or from the clock and an
 * address when that cannot be read. */
/* Each thread's own (processes run on several threads); safe as
 * thread-local since nothing here switches processes. */
static _Thread_local uint64_t random_state[4];
static _Thread_local int random_seeded;

static uint64_t splitmix64(uint64_t *x) {
  uint64_t z = (*x += 0x9E3779B97F4A7C15ull);
  z = (z ^ (z >> 30)) * 0xBF58476D1CE4E5B9ull;
  z = (z ^ (z >> 27)) * 0x94D049BB133111EBull;
  return z ^ (z >> 31);
}

static void random_seed(void) {
  uint64_t seed = 0;
  FILE *urandom = fopen("/dev/urandom", "rb");
  if (urandom == NULL || fread(&seed, sizeof seed, 1, urandom) != 1) {
    seed = (uint64_t)time(NULL) ^ ((uint64_t)clock() << 32) ^ (uint64_t)(uintptr_t)&seed;
  }
  if (urandom != NULL) {
    fclose(urandom);
  }
  for (int i = 0; i < 4; i++) {
    random_state[i] = splitmix64(&seed);
  }
  random_seeded = 1;
}

static uint64_t rotate_left(uint64_t x, int k) { return (x << k) | (x >> (64 - k)); }

static uint64_t random_next(void) {
  if (!random_seeded) {
    random_seed();
  }
  uint64_t *s = random_state;
  uint64_t result = rotate_left(s[1] * 5, 7) * 9;
  uint64_t t = s[1] << 17;
  s[2] ^= s[0];
  s[3] ^= s[1];
  s[1] ^= s[2];
  s[0] ^= s[3];
  s[2] ^= t;
  s[3] = rotate_left(s[3], 45);
  return result;
}

gleam_value gleam_stdlib_float_random(void) {
  /* 53 random bits, scaled to [0, 1). */
  return gleam_float((double)(random_next() >> 11) * 0x1.0p-53);
}
