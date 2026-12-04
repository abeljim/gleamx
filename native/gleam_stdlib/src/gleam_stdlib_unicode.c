/* Unicode support of the native gleam_stdlib. See gleam_stdlib_unicode.h. */
#include "gleam_stdlib_unicode.h"

#include "gleam_stdlib_unicode_tables.h"

/* --- UTF-8 -------------------------------------------------------------- */

uint32_t gleam_stdlib_unicode_decode(const uint8_t *s, size_t n, size_t i, size_t *length) {
  uint32_t b0 = s[i];
  *length = 1;
  if (b0 < 0x80) {
    return b0;
  }
  size_t count;
  uint32_t cp;
  uint32_t min;
  if (b0 >= 0xC2 && b0 <= 0xDF) {
    count = 2;
    cp = b0 & 0x1F;
    min = 0x80;
  } else if (b0 >= 0xE0 && b0 <= 0xEF) {
    count = 3;
    cp = b0 & 0x0F;
    min = 0x800;
  } else if (b0 >= 0xF0 && b0 <= 0xF4) {
    count = 4;
    cp = b0 & 0x07;
    min = 0x10000;
  } else {
    return GLEAM_STDLIB_UNICODE_INVALID + b0;
  }
  if (n - i < count) {
    return GLEAM_STDLIB_UNICODE_INVALID + b0;
  }
  for (size_t k = 1; k < count; k++) {
    uint32_t b = s[i + k];
    if ((b & 0xC0) != 0x80) {
      return GLEAM_STDLIB_UNICODE_INVALID + b0;
    }
    cp = (cp << 6) | (b & 0x3F);
  }
  if (cp < min || cp > 0x10FFFF || (cp >= 0xD800 && cp <= 0xDFFF)) {
    return GLEAM_STDLIB_UNICODE_INVALID + b0;
  }
  *length = count;
  return cp;
}

size_t gleam_stdlib_unicode_encode(uint32_t cp, uint8_t out[4]) {
  if (cp < 0x80) {
    out[0] = (uint8_t)cp;
    return 1;
  }
  if (cp < 0x800) {
    out[0] = (uint8_t)(0xC0 | (cp >> 6));
    out[1] = (uint8_t)(0x80 | (cp & 0x3F));
    return 2;
  }
  if (cp < 0x10000) {
    out[0] = (uint8_t)(0xE0 | (cp >> 12));
    out[1] = (uint8_t)(0x80 | ((cp >> 6) & 0x3F));
    out[2] = (uint8_t)(0x80 | (cp & 0x3F));
    return 3;
  }
  out[0] = (uint8_t)(0xF0 | (cp >> 18));
  out[1] = (uint8_t)(0x80 | ((cp >> 12) & 0x3F));
  out[2] = (uint8_t)(0x80 | ((cp >> 6) & 0x3F));
  out[3] = (uint8_t)(0x80 | (cp & 0x3F));
  return 4;
}

int gleam_stdlib_unicode_valid(const uint8_t *s, size_t n) {
  size_t i = 0;
  while (i < n) {
    if (s[i] < 0x80) {
      i++;
      continue;
    }
    size_t length;
    if (gleam_stdlib_unicode_decode(s, n, i, &length) >= GLEAM_STDLIB_UNICODE_INVALID) {
      return 0;
    }
    i += length;
  }
  return 1;
}

/* --- Grapheme clusters ---------------------------------------------------- */

#define HANGUL_FIRST 0xAC00u
#define HANGUL_LAST 0xD7A3u
#define PLANE_14_FIRST 0xE0000u
#define PLANE_14_LAST 0xE0FFFu

/* The properties of a code point (see gleam_stdlib_unicode_tables.h). */
static unsigned props(uint32_t cp) {
  if (cp >= HANGUL_FIRST && cp <= HANGUL_LAST) {
    return (cp - HANGUL_FIRST) % 28 == 0 ? GLEAM_GCB_LV : GLEAM_GCB_LVT;
  }
  uint32_t index;
  if (cp < 0x20000) {
    index = cp;
  } else if (cp >= PLANE_14_FIRST && cp <= PLANE_14_LAST) {
    index = cp - PLANE_14_FIRST + 0x20000;
  } else if (cp >= GLEAM_STDLIB_UNICODE_INVALID) {
    return GLEAM_GCB_CONTROL; /* an invalid byte stands alone */
  } else {
    return 0;
  }
  uint32_t block = gleam_unicode_props_index[index >> GLEAM_UNICODE_PROPS_SHIFT];
  return gleam_unicode_props_blocks[(block << GLEAM_UNICODE_PROPS_SHIFT) +
                                    (index & ((1u << GLEAM_UNICODE_PROPS_SHIFT) - 1))];
}

static unsigned gcb(unsigned p) { return p & 0x0F; }

static int is_control(unsigned p) {
  unsigned g = gcb(p);
  return g == GLEAM_GCB_CONTROL || g == GLEAM_GCB_CR || g == GLEAM_GCB_LF;
}

/* OTP's `is_extend`: Extend, SpacingMark and ZWJ, which never start a new
 * cluster except after a control. */
static int is_extend(unsigned p) {
  unsigned g = gcb(p);
  return g == GLEAM_GCB_EXTEND || g == GLEAM_GCB_SPACINGMARK || g == GLEAM_GCB_ZWJ;
}

/* The end of a run of extending code points starting at `j`. */
static size_t extend_run(const uint8_t *s, size_t n, size_t j) {
  while (j < n) {
    size_t length;
    uint32_t cp = gleam_stdlib_unicode_decode(s, n, j, &length);
    if (!is_extend(props(cp))) {
      break;
    }
    j += length;
  }
  return j;
}

/* After an Extended_Pictographic: (Extend* ZWJ Extended_Pictographic)*
 * Extend* ZWJ? (GB9, GB11). */
static size_t ext_pict_run(const uint8_t *s, size_t n, size_t j) {
  while (j < n) {
    size_t length;
    unsigned p = props(gleam_stdlib_unicode_decode(s, n, j, &length));
    if (gcb(p) == GLEAM_GCB_ZWJ) {
      j += length;
      if (j >= n) {
        break;
      }
      if (!(props(gleam_stdlib_unicode_decode(s, n, j, &length)) & GLEAM_UNICODE_EXT_PICT)) {
        break;
      }
      j += length;
    } else if (is_extend(p)) {
      j += length;
    } else {
      break;
    }
  }
  return j;
}

/* After an Indic consonant: GB9c, as OTP implements it. Its consonants and
 * linkers are Indic_Syllabic_Category Consonant and Virama (in every
 * script, where UAX #29 has Indic_Conjunct_Break, which covers six), and
 * any extending code point may come between a linker and the consonant. */
static size_t indic_run(const uint8_t *s, size_t n, size_t j) {
  int linked = 0;
  while (j < n) {
    size_t length;
    unsigned p = props(gleam_stdlib_unicode_decode(s, n, j, &length));
    if (p & GLEAM_UNICODE_INDIC_LINKER) {
      linked = 1;
    } else if (is_extend(p)) {
      /* keeps `linked` */
    } else if (linked && (p & GLEAM_UNICODE_INDIC_CONSONANT)) {
      linked = 0;
    } else {
      break;
    }
    j += length;
  }
  return j;
}

/* Hangul syllable sequences (GB6 to GB8): `state` is the GCB value of the
 * last code point, L, V (or LV) or T (or LVT). */
static size_t hangul_run(const uint8_t *s, size_t n, size_t j, unsigned state) {
  while (j < n) {
    size_t length;
    unsigned g = gcb(props(gleam_stdlib_unicode_decode(s, n, j, &length)));
    if (state == GLEAM_GCB_L &&
        (g == GLEAM_GCB_L || g == GLEAM_GCB_V || g == GLEAM_GCB_LV || g == GLEAM_GCB_LVT)) {
      state = g == GLEAM_GCB_LV ? GLEAM_GCB_V : g == GLEAM_GCB_LVT ? GLEAM_GCB_T : g;
    } else if (state == GLEAM_GCB_V && (g == GLEAM_GCB_V || g == GLEAM_GCB_T)) {
      state = g;
    } else if (state == GLEAM_GCB_T && g == GLEAM_GCB_T) {
      /* stays T */
    } else {
      break;
    }
    j += length;
  }
  return extend_run(s, n, j);
}

size_t gleam_stdlib_unicode_grapheme_end(const uint8_t *s, size_t n, size_t i) {
  size_t length;
  uint32_t cp = gleam_stdlib_unicode_decode(s, n, i, &length);
  size_t j = i + length;
  unsigned p;
  /* Prepend characters join what follows them, unless it is a control
   * (GB9b, GB5). */
  for (;;) {
    if (cp == '\r') {
      return j < n && s[j] == '\n' ? j + 1 : j;
    }
    p = props(cp);
    if (is_control(p) || j >= n) {
      return j;
    }
    if (cp < 0x100) {
      /* Latin-1: none extend, so another Latin-1 character starts a new
       * cluster (OTP's fast path). */
      if (p & GLEAM_UNICODE_EXT_PICT) {
        return ext_pict_run(s, n, j);
      }
      return s[j] < 0xC4 ? j : extend_run(s, n, j);
    }
    if (gcb(p) != GLEAM_GCB_PREPEND) {
      break;
    }
    uint32_t next = gleam_stdlib_unicode_decode(s, n, j, &length);
    if (is_control(props(next))) {
      return j;
    }
    cp = next;
    j += length;
  }
  switch (gcb(p)) {
  case GLEAM_GCB_L:
  case GLEAM_GCB_V:
  case GLEAM_GCB_T:
    return hangul_run(s, n, j, gcb(p));
  case GLEAM_GCB_LV:
    return hangul_run(s, n, j, GLEAM_GCB_V);
  case GLEAM_GCB_LVT:
    return hangul_run(s, n, j, GLEAM_GCB_T);
  case GLEAM_GCB_REGIONAL_INDICATOR: {
    /* A pair of regional indicators (GB12, GB13). */
    uint32_t next = gleam_stdlib_unicode_decode(s, n, j, &length);
    if (gcb(props(next)) == GLEAM_GCB_REGIONAL_INDICATOR) {
      j += length;
    }
    return extend_run(s, n, j);
  }
  default:
    break;
  }
  if (p & GLEAM_UNICODE_EXT_PICT) {
    return ext_pict_run(s, n, j);
  }
  if (p & GLEAM_UNICODE_INDIC_CONSONANT) {
    return indic_run(s, n, j);
  }
  return extend_run(s, n, j);
}

/* --- Case mapping ------------------------------------------------------- */

static size_t case_map(uint32_t cp, uint32_t out[3], const uint8_t *index, const uint8_t *blocks,
                       unsigned shift, uint32_t limit, const gleam_unicode_case_kind *kinds) {
  unsigned kind = 0;
  if (cp < limit) {
    kind = blocks[((uint32_t)index[cp >> shift] << shift) + (cp & ((1u << shift) - 1))];
  }
  const gleam_unicode_case_kind *k = &kinds[kind];
  switch (k->length) {
  case 0:
    out[0] = cp;
    return 1;
  case 1:
    out[0] = (uint32_t)((int32_t)cp + k->cps[0]);
    return 1;
  default:
    for (size_t m = 0; m < k->length; m++) {
      out[m] = (uint32_t)k->cps[m];
    }
    return k->length;
  }
}

size_t gleam_stdlib_unicode_uppercase(uint32_t cp, uint32_t out[3]) {
  return case_map(cp, out, gleam_unicode_upper_index, gleam_unicode_upper_blocks,
                  GLEAM_UNICODE_UPPER_SHIFT, GLEAM_UNICODE_UPPER_LIMIT, gleam_unicode_upper_kinds);
}

size_t gleam_stdlib_unicode_lowercase(uint32_t cp, uint32_t out[3]) {
  return case_map(cp, out, gleam_unicode_lower_index, gleam_unicode_lower_blocks,
                  GLEAM_UNICODE_LOWER_SHIFT, GLEAM_UNICODE_LOWER_LIMIT, gleam_unicode_lower_kinds);
}
