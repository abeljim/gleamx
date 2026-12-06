/* Dicts, hashing and the total order of values. See "Dicts" in
 * docs/native-backend.md and gleam_rt.h.
 *
 * Concatenated after gleam_rt.c (one translation unit): it uses its work
 * lists, and gleam_rt.c calls `dict_values` and `dict_equal`.
 *
 * A dict is a CHAMP trie (Steindorf and Vinju's compressed hash array
 * mapped prefix tree) of DICT objects:
 *
 *   offset 0   header: tag DICT_BITMAP or DICT_COLLISION; count = the number
 *              of value words of a bitmap node (at most 64), 0 otherwise
 *   offset 8   uint64_t size: the number of entries under the node
 *   offset 16  uint32_t datamap, uint32_t nodemap (bitmap nodes)
 *   offset 24  value words: the entries (key, value) in the order of their
 *              datamap bits, then the child nodes in the order of their
 *              nodemap bits; a collision node holds `size` entries
 *
 * A bitmap node at depth d (shift 5 * d) places a key by the 5 bits of its
 * hash from `shift`: an entry when no other key under the node has those
 * bits, else a child node holding all such keys. 13 levels use all 64 bits;
 * keys whose hashes are equal end up in a collision node at depth 13, which
 * lists them. The trie is canonical: a node other than the root holds at
 * least 2 entries (one left after a delete moves up into its parent), so
 * the trie of a set of keys does not depend on the order they were inserted
 * in, except for the order of a collision node's entries.
 *
 * The child nodes are counted references held in value words, so freeing,
 * which walks value words, frees the trie, and versions of a dict share the
 * nodes an update did not copy. A dict is its root node; the empty dict is
 * a static node.
 */

enum { DICT_BITMAP = 0, DICT_COLLISION = 1 };

#define DICT_FANOUT_BITS 5
/* The shift of the deepest bitmap level: its 4 bits are the hash's last. */
#define DICT_LAST_SHIFT 60

typedef struct {
  gleam_header header;
  uint64_t size;
  uint32_t datamap;
  uint32_t nodemap;
  gleam_value values[];
} dict_node;

static dict_node empty_dict = {{0, DICT_BITMAP, GLEAM_KIND_DICT, 0}, 0, 0, 0};

_Alignas(8) const gleam_header gleam_rt_dynamic_atoms[3] = {
    {0, GLEAM_DYNAMIC_NIL, GLEAM_KIND_FIELDS, 0},
    {0, GLEAM_DYNAMIC_FALSE, GLEAM_KIND_FIELDS, 0},
    {0, GLEAM_DYNAMIC_TRUE, GLEAM_KIND_FIELDS, 0},
};

static dict_node *dict_node_of(gleam_value value) { return (dict_node *)(uintptr_t)value; }

static uint32_t dict_popcount(uint32_t x) {
  x = x - ((x >> 1) & 0x55555555u);
  x = (x & 0x33333333u) + ((x >> 2) & 0x33333333u);
  return (((x + (x >> 4)) & 0x0F0F0F0Fu) * 0x01010101u) >> 24;
}

/* The number of entries a node holds itself (not in its children). */
static uint32_t node_entries(const dict_node *node) {
  return node->header.tag == DICT_COLLISION ? (uint32_t)node->size : dict_popcount(node->datamap);
}

static uint32_t node_children(const dict_node *node) {
  return node->header.tag == DICT_COLLISION ? 0 : dict_popcount(node->nodemap);
}

/* For gleam_rt.c: the value words of a DICT object. */
static gleam_value *dict_values(gleam_header *header, size_t *count) {
  dict_node *node = (dict_node *)header;
  *count = 2 * (size_t)node_entries(node) + node_children(node);
  return node->values;
}

/* For gleam_rt.c: the size of a DICT object, as `node_alloc` allocated it. */
static size_t dict_node_bytes(const gleam_header *header) {
  const dict_node *node = (const dict_node *)header;
  size_t value_count = node->header.tag == DICT_COLLISION ? 2 * (size_t)node->size : header->count;
  return sizeof(dict_node) + sizeof(gleam_value) * value_count;
}

/* A new node with `value_count` value words, to be filled in. */
static dict_node *node_alloc(uint16_t tag, size_t value_count, uint64_t size, uint32_t datamap,
                             uint32_t nodemap) {
  uint8_t count = tag == DICT_BITMAP ? (uint8_t)value_count : 0;
  dict_node *node = (dict_node *)gleam_object_alloc(GLEAM_KIND_DICT, tag, count,
                                                    16 + sizeof(gleam_value) * value_count);
  node->size = size;
  node->datamap = datamap;
  node->nodemap = nodemap;
  return node;
}

/* The position of `bit` among the bits of `map`. */
static uint32_t dict_bit_index(uint32_t map, uint32_t bit) { return dict_popcount(map & (bit - 1)); }

static uint32_t dict_hash_bit(uint64_t hash, unsigned shift) {
  return (uint32_t)1 << ((hash >> shift) & 31);
}

static int dict_keys_equal(gleam_value a, gleam_value b) {
  if (a == b) {
    return 1;
  }
  /* An immediate only equals itself. */
  return !gleam_is_immediate(a) && !gleam_is_immediate(b) && gleam_rt_eq(a, b) == GLEAM_TRUE;
}

/* --- The trie walk ---------------------------------------------------- */

/* Walks the trie of `dict` depth first: the entries of nodes[depth] from
 * positions[depth], then its children. Done when depth is -1. */
static void trie_start(gleam_dict_iter *iter, gleam_value dict) {
  iter->sorted_count = 0;
  iter->sorted_next = 0;
  iter->depth = 0;
  iter->nodes[0] = dict;
  iter->positions[0] = 0;
}

static int trie_next(gleam_dict_iter *iter, gleam_value *key, gleam_value *value) {
  while (iter->depth >= 0) {
    const dict_node *node = dict_node_of(iter->nodes[iter->depth]);
    uint32_t position = iter->positions[iter->depth];
    uint32_t entries = node_entries(node);
    if (position < entries) {
      *key = node->values[2 * position];
      *value = node->values[2 * position + 1];
      iter->positions[iter->depth]++;
      return 1;
    }
    if (position < entries + node_children(node)) {
      iter->positions[iter->depth]++;
      iter->depth++;
      iter->nodes[iter->depth] = node->values[2 * entries + (position - entries)];
      iter->positions[iter->depth] = 0;
      continue;
    }
    iter->depth--;
  }
  return 0;
}

/* --- Hashing ---------------------------------------------------------- */

static work_list hash_list;

/* splitmix64's finalizer: every bit of the result depends on every bit of
 * `x`, which the trie needs since it uses the hash 5 bits at a time. */
static uint64_t hash_finish(uint64_t x) {
  x ^= x >> 30;
  x *= 0xBF58476D1CE4E5B9u;
  x ^= x >> 27;
  x *= 0x94D049BB133111EBu;
  x ^= x >> 31;
  return x;
}

static uint64_t hash_step(uint64_t h, uint64_t x) {
  return ((h << 27 | h >> 37) ^ x) * 0x9E3779B97F4A7C15u;
}

static uint64_t hash_bytes(uint64_t h, const uint8_t *bytes, size_t length) {
  h = hash_step(h, length);
  size_t i = 0;
  for (; i + 8 <= length; i += 8) {
    uint64_t word;
    memcpy(&word, bytes + i, 8);
    h = hash_step(h, word);
  }
  uint64_t rest = 0;
  for (size_t shift = 0; i < length; i++, shift += 8) {
    rest |= (uint64_t)bytes[i] << shift;
  }
  return hash_step(h, rest);
}

static uint64_t hash_value(gleam_value value);

/* A dict's hash does not depend on the order of its entries (equal dicts
 * can have their colliding keys in different orders): the sum of the
 * entries' hashes. */
static uint64_t hash_dict(gleam_value dict) {
  uint64_t sum = 0;
  gleam_dict_iter iter;
  gleam_value key, value;
  trie_start(&iter, dict);
  while (trie_next(&iter, &key, &value)) {
    sum += hash_finish(hash_value(key) ^ hash_value(value) * 0xD6E8FEB86659FD93u);
  }
  return sum;
}

/* `h` and the hash of a double: of its bits, which `gleam_rt_eq` compares. */
static uint64_t hash_double(uint64_t h, double d) {
  uint64_t bits;
  memcpy(&bits, &d, sizeof bits);
  return hash_step(h, bits);
}

/* The hash of every part of `value`, visited in a fixed order (an object's
 * kind, tag and size, then its fields), on an explicit stack. Consistent
 * with `gleam_rt_eq`: Ints are canonical, Floats are their bits, bit arrays compare
 * their bits whatever their representation, dicts their entries. The raw
 * fields of a RAW_FIELDS object are hashed when it is visited, before its
 * other fields (equal objects have the same raw fields). */
static uint64_t hash_value(gleam_value value) {
  uint64_t h = 0x243F6A8885A308D3u;
  if (gleam_is_immediate(value)) {
    return hash_finish(hash_step(h, value));
  }
  size_t base = hash_list.length;
  work_push(&hash_list, value);
  while (hash_list.length > base) {
    gleam_value x = hash_list.items[--hash_list.length];
    if (gleam_is_immediate(x)) {
      h = hash_step(h, x);
      continue;
    }
    gleam_header *header = gleam_header_of(x);
    /* A BITS object's tag is where its bits start, not part of its value:
     * a slice and a copy of its bits are equal. */
    uint64_t tag = header->kind == GLEAM_KIND_BITS ? 0 : header->tag;
    h = hash_step(h, (uint64_t)header->kind << 32 | tag);
    switch (header->kind) {
    case GLEAM_KIND_FLOAT:
      h = hash_double(h, gleam_float_value(x));
      break;
    case GLEAM_KIND_STRING:
      h = hash_bytes(h, (const uint8_t *)gleam_string_data(x), gleam_string_length(x));
      break;
    case GLEAM_KIND_BITS: {
      uint64_t length = gleam_bits_length(x);
      h = hash_step(h, length);
      uint64_t bytes = (length + 7) / 8;
      for (uint64_t i = 0; i < bytes; i++) {
        h = hash_step(h, gleam_bits_byte(x, i));
      }
      break;
    }
    case GLEAM_KIND_INT: {
      uint64_t length = gleam_bigint_length(x);
      const uint64_t *limbs = gleam_bigint_limbs(x);
      for (uint64_t i = 0; i < length; i++) {
        h = hash_step(h, limbs[i]);
      }
      break;
    }
    case GLEAM_KIND_DICT:
      h = hash_step(h, dict_node_of(x)->size);
      h = hash_step(h, hash_dict(x));
      break;
    case GLEAM_KIND_ID:
      h = hash_step(h, gleam_id_value(x));
      break;
    case GLEAM_KIND_CLOSURE: {
      void *code;
      memcpy(&code, header + 1, sizeof code);
      h = hash_step(h, (uint64_t)(uintptr_t)code);
    }
      /* fall through: the captures */
    case GLEAM_KIND_FIELDS:
    case GLEAM_KIND_RAW_FIELDS: {
      h = hash_step(h, header->count);
      size_t count;
      gleam_value *values = object_values(header, &count);
      uint64_t raw = object_raw(header);
      for (size_t i = 0; raw != 0 && i < count; i++) {
        if (bit_set(raw, i)) {
          h = hash_double(h, gleam_raw_field(x, i));
        }
      }
      for (size_t i = count; i > 0; i--) {
        if (!bit_set(raw, i - 1)) {
          work_push(&hash_list, values[i - 1]);
        }
      }
      break;
    }
    default:
      break;
    }
  }
  return hash_finish(h);
}

uint64_t gleam_rt_hash(gleam_value value) {
#ifdef GLEAM_RT_WEAK_HASH
  /* For testing collisions: few distinct hashes, so many keys collide. */
  return hash_value(value) & GLEAM_RT_WEAK_HASH;
#else
  return hash_value(value);
#endif
}

/* --- Ordering --------------------------------------------------------- */

static work_list order_list;

/* Erlang's term order puts numbers before atoms, references, functions,
 * pids, tuples, maps, lists and binaries. Immediates are Ints, Bools, Nil,
 * `[]` or constructors without fields, which cannot be told apart: they all
 * count as numbers. */
enum {
  RANK_NUMBER,
  RANK_ATOM,
  RANK_REFERENCE,
  RANK_CLOSURE,
  RANK_PID,
  RANK_FIELDS,
  RANK_DICT,
  RANK_BYTES
};

static int order_rank(gleam_value value) {
  if (gleam_is_immediate(value)) {
    return RANK_NUMBER;
  }
  switch (gleam_header_of(value)->kind) {
  case GLEAM_KIND_CLOSURE:
    return RANK_CLOSURE;
  case GLEAM_KIND_FIELDS:
  case GLEAM_KIND_RAW_FIELDS:
    return RANK_FIELDS;
  case GLEAM_KIND_DICT:
    return RANK_DICT;
  case GLEAM_KIND_STRING:
  case GLEAM_KIND_BITS:
    return RANK_BYTES;
  case GLEAM_KIND_ID:
    return gleam_id_which(value) == GLEAM_ID_ATOM        ? RANK_ATOM
           : gleam_id_which(value) == GLEAM_ID_REFERENCE ? RANK_REFERENCE
                                                         : RANK_PID;
  default:
    return RANK_NUMBER;
  }
}

/* On `order_list`, a pair of these says that the pair below it is not two
 * words but the bits of two doubles, raw fields. No word is 0. */
#define ORDER_RAW_MARK ((gleam_value)0)

static int order_sign(int64_t x) { return x < 0 ? -1 : x > 0; }

static int order_u64(uint64_t a, uint64_t b) { return a < b ? -1 : a > b; }

static int order_is_float(gleam_value value) {
  return !gleam_is_immediate(value) && gleam_header_of(value)->kind == GLEAM_KIND_FLOAT;
}

/* An Int as a double, for comparing it with a Float. */
static double order_int_to_double(gleam_value value) {
  if (gleam_is_immediate(value)) {
    return (double)gleam_int_value(value);
  }
  double x = 0.0;
  uint64_t length = gleam_bigint_length(value);
  const uint64_t *limbs = gleam_bigint_limbs(value);
  for (uint64_t i = length; i > 0; i--) {
    x = x * 18446744073709551616.0 + (double)limbs[i - 1];
  }
  return gleam_bigint_negative(value) ? -x : x;
}

/* NaN (from Float overflow) comes after every other number. */
static int order_doubles(double a, double b) {
  if (a != a || b != b) {
    return (a != a) - (b != b);
  }
  return a < b ? -1 : a > b;
}

static int order_numbers(gleam_value a, gleam_value b) {
  int a_float = order_is_float(a), b_float = order_is_float(b);
  if (!a_float && !b_float) {
    return (int)gleam_rt_int_compare(a, b);
  }
  double x = a_float ? gleam_float_value(a) : order_int_to_double(a);
  double y = b_float ? gleam_float_value(b) : order_int_to_double(b);
  int order = order_doubles(x, y);
  /* An Int before an equal Float. */
  return order != 0 ? order : b_float - a_float;
}

/* Byte `i` of a String or bit array. */
static uint8_t order_byte_at(gleam_value value, uint64_t i) {
  if (gleam_header_of(value)->kind == GLEAM_KIND_STRING) {
    return (uint8_t)gleam_string_data(value)[i];
  }
  return gleam_bits_byte(value, i);
}

static uint64_t order_bit_length(gleam_value value) {
  if (gleam_header_of(value)->kind == GLEAM_KIND_STRING) {
    return 8 * (uint64_t)gleam_string_length(value);
  }
  return gleam_bits_length(value);
}

/* Bytewise, then the shorter first, like Erlang binaries. */
static int order_bytes(gleam_value a, gleam_value b) {
  uint64_t a_bits = order_bit_length(a), b_bits = order_bit_length(b);
  if (gleam_header_of(a)->kind == GLEAM_KIND_STRING &&
      gleam_header_of(b)->kind == GLEAM_KIND_STRING) {
    size_t a_length = gleam_string_length(a), b_length = gleam_string_length(b);
    int order = memcmp(gleam_string_data(a), gleam_string_data(b),
                       a_length < b_length ? a_length : b_length);
    return order != 0 ? order_sign(order) : order_u64(a_length, b_length);
  }
  uint64_t bytes = ((a_bits < b_bits ? a_bits : b_bits) + 7) / 8;
  for (uint64_t i = 0; i < bytes; i++) {
    int order = (int)order_byte_at(a, i) - (int)order_byte_at(b, i);
    if (order != 0) {
      return order_sign(order);
    }
  }
  return order_u64(a_bits, b_bits);
}

/* Compares two different words of the same rank, pushing the pairs of
 * fields still to compare when they are equal so far. */
static int order_shallow(gleam_value a, gleam_value b, int rank) {
  switch (rank) {
  case RANK_NUMBER:
    return order_numbers(a, b);
  case RANK_BYTES:
    return order_bytes(a, b);
  case RANK_DICT: {
    /* By size, then by hash: a total order, but not Erlang's. */
    int order = order_u64(dict_node_of(a)->size, dict_node_of(b)->size);
    return order != 0 ? order : order_u64(hash_value(a), hash_value(b));
  }
  case RANK_ATOM: {
    size_t a_length, b_length;
    const char *a_name = gleam_rt_atom_name(a, &a_length);
    const char *b_name = gleam_rt_atom_name(b, &b_length);
    int order = memcmp(a_name, b_name, a_length < b_length ? a_length : b_length);
    return order != 0 ? order_sign(order) : order_u64(a_length, b_length);
  }
  case RANK_REFERENCE:
  case RANK_PID:
    return order_u64(gleam_id_value(a), gleam_id_value(b));
  default:
    break;
  }
  gleam_header *a_header = gleam_header_of(a);
  gleam_header *b_header = gleam_header_of(b);
  if (rank == RANK_CLOSURE) {
    void *a_code, *b_code;
    memcpy(&a_code, a_header + 1, sizeof a_code);
    memcpy(&b_code, b_header + 1, sizeof b_code);
    if (a_code != b_code) {
      return order_u64((uint64_t)(uintptr_t)a_code, (uint64_t)(uintptr_t)b_code);
    }
  }
  /* Like tuples (records are tuples on Erlang): by size, then fields; a
   * list cell's fields are its head then its tail, so lists compare
   * element-wise. */
  if (a_header->count != b_header->count) {
    return a_header->count < b_header->count ? -1 : 1;
  }
  if (a_header->tag != b_header->tag) {
    return a_header->tag < b_header->tag ? -1 : 1;
  }
  /* Values of different types can have the same size and tag. */
  uint64_t a_raw = object_raw(a_header), b_raw = object_raw(b_header);
  if (a_header->kind != b_header->kind || a_raw != b_raw) {
    return a_header->kind != b_header->kind ? order_u64(a_header->kind, b_header->kind)
                                            : order_u64(a_raw, b_raw);
  }
  size_t count;
  gleam_value *a_values = object_values(a_header, &count);
  gleam_value *b_values = object_values(b_header, &count);
  for (size_t i = count; i > 0; i--) {
    work_push(&order_list, a_values[i - 1]);
    work_push(&order_list, b_values[i - 1]);
    if (bit_set(a_raw, i - 1)) {
      /* The pair below holds the bits of two doubles. */
      work_push(&order_list, ORDER_RAW_MARK);
      work_push(&order_list, ORDER_RAW_MARK);
    }
  }
  return 0;
}

int gleam_rt_compare(gleam_value a, gleam_value b) {
  size_t base = order_list.length;
  work_push(&order_list, a);
  work_push(&order_list, b);
  int order = 0;
  while (order == 0 && order_list.length > base) {
    gleam_value y = order_list.items[--order_list.length];
    gleam_value x = order_list.items[--order_list.length];
    if (x == ORDER_RAW_MARK) {
      /* Raw fields: compared as numbers, like FLOAT objects. */
      gleam_value y_bits = order_list.items[--order_list.length];
      gleam_value x_bits = order_list.items[--order_list.length];
      double x_double, y_double;
      memcpy(&x_double, &x_bits, sizeof x_double);
      memcpy(&y_double, &y_bits, sizeof y_double);
      order = order_doubles(x_double, y_double);
      continue;
    }
    if (x == y) {
      continue;
    }
    int x_rank = order_rank(x), y_rank = order_rank(y);
    order = x_rank != y_rank ? (x_rank < y_rank ? -1 : 1) : order_shallow(x, y, x_rank);
  }
  order_list.length = base;
  return order;
}

/* --- Iteration ---------------------------------------------------------- */

void gleam_rt_dict_iter_start(gleam_dict_iter *iter, gleam_value dict) {
  trie_start(iter, dict);
  if (dict_node_of(dict)->size > GLEAM_DICT_SORTED_MAX) {
    return;
  }
  /* A small dict: walk the whole trie now, insertion sorting the entries
   * by key. */
  gleam_value key, value;
  uint32_t count = 0;
  while (trie_next(iter, &key, &value)) {
    uint32_t i = count++;
    while (i > 0 && gleam_rt_compare(iter->sorted[2 * (i - 1)], key) > 0) {
      iter->sorted[2 * i] = iter->sorted[2 * (i - 1)];
      iter->sorted[2 * i + 1] = iter->sorted[2 * (i - 1) + 1];
      i--;
    }
    iter->sorted[2 * i] = key;
    iter->sorted[2 * i + 1] = value;
  }
  iter->sorted_count = count;
}

int gleam_rt_dict_iter_next(gleam_dict_iter *iter, gleam_value *key, gleam_value *value) {
  if (iter->depth >= 0) {
    return trie_next(iter, key, value);
  }
  /* The sorted entries of a small dict (none after a trie walk). */
  if (iter->sorted_next == iter->sorted_count) {
    return 0;
  }
  *key = iter->sorted[2 * iter->sorted_next];
  *value = iter->sorted[2 * iter->sorted_next + 1];
  iter->sorted_next++;
  return 1;
}

/* --- Lookup and equality ------------------------------------------------ */

gleam_value gleam_rt_dict_new(void) { return gleam_from_pointer(&empty_dict); }

uint64_t gleam_rt_dict_size(gleam_value dict) { return dict_node_of(dict)->size; }

/* The value of `key`, whose hash is `hash`, borrowed; 0 if absent. */
static gleam_value dict_lookup(gleam_value dict, gleam_value key, uint64_t hash) {
  const dict_node *node = dict_node_of(dict);
  for (unsigned shift = 0;; shift += DICT_FANOUT_BITS) {
    if (node->header.tag == DICT_COLLISION) {
      for (uint64_t i = 0; i < node->size; i++) {
        if (dict_keys_equal(node->values[2 * i], key)) {
          return node->values[2 * i + 1];
        }
      }
      return 0;
    }
    uint32_t bit = dict_hash_bit(hash, shift);
    if (node->datamap & bit) {
      uint32_t i = dict_bit_index(node->datamap, bit);
      return dict_keys_equal(node->values[2 * i], key) ? node->values[2 * i + 1] : 0;
    }
    if (!(node->nodemap & bit)) {
      return 0;
    }
    node = dict_node_of(node->values[2 * dict_popcount(node->datamap) + dict_bit_index(node->nodemap, bit)]);
  }
}

gleam_value gleam_rt_dict_get(gleam_value dict, gleam_value key) {
  if (dict_node_of(dict)->size == 0) {
    return 0;
  }
  return dict_lookup(dict, key, gleam_rt_hash(key));
}

/* For gleam_rt.c's `gleam_rt_eq`: dicts are equal when they have the same
 * size and every key of one maps to an equal value in the other, whatever
 * the order their entries were inserted in. */
static int dict_equal(gleam_value a, gleam_value b) {
  if (dict_node_of(a)->size != dict_node_of(b)->size) {
    return 0;
  }
  gleam_dict_iter iter;
  gleam_value key, value;
  trie_start(&iter, a);
  while (trie_next(&iter, &key, &value)) {
    gleam_value other = dict_lookup(b, key, gleam_rt_hash(key));
    if (other == 0 || (other != value && gleam_rt_eq(value, other) != GLEAM_TRUE)) {
      return 0;
    }
  }
  return 1;
}

/* --- Updates ------------------------------------------------------------- */

/* A copy of `node` (borrowed) holding a new reference to each of its value
 * words except `skip` (an index, or -1), which the caller sets. */
static dict_node *node_copy(const dict_node *node, int64_t skip) {
  size_t count = 2 * (size_t)node_entries(node) + node_children(node);
  dict_node *copy =
      node_alloc(node->header.tag, count, node->size, node->datamap, node->nodemap);
  for (size_t i = 0; i < count; i++) {
    copy->values[i] = (int64_t)i == skip ? 0 : gleam_dup(node->values[i]);
  }
  return copy;
}

/* A node holding the entries (k0, v0) and (k1, v1) (owned, moved in) of
 * different keys with hashes h0 and h1, at `shift`. */
static gleam_value node_pair(gleam_value k0, gleam_value v0, uint64_t h0, gleam_value k1,
                             gleam_value v1, uint64_t h1, unsigned shift) {
  if (shift > DICT_LAST_SHIFT) {
    /* Every bit of the hashes was used: they are equal. */
    dict_node *node = node_alloc(DICT_COLLISION, 4, 2, 0, 0);
    node->values[0] = k0;
    node->values[1] = v0;
    node->values[2] = k1;
    node->values[3] = v1;
    return gleam_from_pointer(node);
  }
  uint32_t bit0 = dict_hash_bit(h0, shift), bit1 = dict_hash_bit(h1, shift);
  if (bit0 == bit1) {
    dict_node *node = node_alloc(DICT_BITMAP, 1, 2, 0, bit0);
    node->values[0] = node_pair(k0, v0, h0, k1, v1, h1, shift + DICT_FANOUT_BITS);
    return gleam_from_pointer(node);
  }
  dict_node *node = node_alloc(DICT_BITMAP, 4, 2, bit0 | bit1, 0);
  int first = bit0 < bit1 ? 0 : 2;
  node->values[first] = k0;
  node->values[first + 1] = v0;
  node->values[2 - first] = k1;
  node->values[3 - first] = v1;
  return gleam_from_pointer(node);
}

static gleam_value collision_insert(gleam_value node_value, gleam_value key, gleam_value value,
                                    int *added) {
  const dict_node *node = dict_node_of(node_value);
  for (uint64_t i = 0; i < node->size; i++) {
    if (dict_keys_equal(node->values[2 * i], key)) {
      gleam_drop(key);
      if (node->values[2 * i + 1] == value) {
        gleam_drop(value);
        return gleam_dup(node_value);
      }
      dict_node *copy = node_copy(node, (int64_t)(2 * i + 1));
      copy->values[2 * i + 1] = value;
      return gleam_from_pointer(copy);
    }
  }
  *added = 1;
  size_t count = 2 * (size_t)node->size;
  dict_node *copy = node_alloc(DICT_COLLISION, count + 2, node->size + 1, 0, 0);
  for (size_t i = 0; i < count; i++) {
    copy->values[i] = gleam_dup(node->values[i]);
  }
  copy->values[count] = key;
  copy->values[count + 1] = value;
  return gleam_from_pointer(copy);
}

/* `node_value` (borrowed) with `key` (of hash `hash`) mapped to `value` (key
 * and value owned): a new reference, the node itself when nothing changes.
 * Sets `*added` when the key is new. */
static gleam_value node_insert(gleam_value node_value, unsigned shift, uint64_t hash,
                               gleam_value key, gleam_value value, int *added) {
  const dict_node *node = dict_node_of(node_value);
  if (node->header.tag == DICT_COLLISION) {
    return collision_insert(node_value, key, value, added);
  }
  uint32_t bit = dict_hash_bit(hash, shift);
  uint32_t entries = dict_popcount(node->datamap);
  if (node->datamap & bit) {
    uint32_t i = dict_bit_index(node->datamap, bit);
    gleam_value old_key = node->values[2 * i];
    gleam_value old_value = node->values[2 * i + 1];
    if (dict_keys_equal(old_key, key)) {
      gleam_drop(key);
      if (old_value == value) {
        gleam_drop(value);
        return gleam_dup(node_value);
      }
      dict_node *copy = node_copy(node, 2 * i + 1);
      copy->values[2 * i + 1] = value;
      return gleam_from_pointer(copy);
    }
    /* Another key with the same bits here: both move to a new child. */
    *added = 1;
    gleam_value child =
        node_pair(gleam_dup(old_key), gleam_dup(old_value), gleam_rt_hash(old_key), key, value,
                  hash, shift + DICT_FANOUT_BITS);
    uint32_t children = dict_popcount(node->nodemap);
    uint32_t nodemap = node->nodemap | bit;
    uint32_t j = dict_bit_index(nodemap, bit);
    dict_node *copy = node_alloc(DICT_BITMAP, 2 * (entries - 1) + children + 1, node->size + 1,
                                 node->datamap & ~bit, nodemap);
    gleam_value *out = copy->values;
    for (uint32_t e = 0; e < entries; e++) {
      if (e != i) {
        *out++ = gleam_dup(node->values[2 * e]);
        *out++ = gleam_dup(node->values[2 * e + 1]);
      }
    }
    for (uint32_t c = 0; c <= children; c++) {
      if (c == j) {
        *out++ = child;
      }
      if (c < children) {
        *out++ = gleam_dup(node->values[2 * entries + c]);
      }
    }
    return gleam_from_pointer(copy);
  }
  if (node->nodemap & bit) {
    uint32_t slot = 2 * entries + dict_bit_index(node->nodemap, bit);
    gleam_value child = node->values[slot];
    int child_added = 0;
    gleam_value new_child =
        node_insert(child, shift + DICT_FANOUT_BITS, hash, key, value, &child_added);
    if (new_child == child) {
      gleam_drop(new_child);
      return gleam_dup(node_value);
    }
    *added = child_added;
    dict_node *copy = node_copy(node, slot);
    copy->values[slot] = new_child;
    copy->size += (uint64_t)child_added;
    return gleam_from_pointer(copy);
  }
  /* A new entry. */
  *added = 1;
  uint32_t children = dict_popcount(node->nodemap);
  uint32_t datamap = node->datamap | bit;
  uint32_t i = dict_bit_index(datamap, bit);
  dict_node *copy =
      node_alloc(DICT_BITMAP, 2 * (entries + 1) + children, node->size + 1, datamap, node->nodemap);
  gleam_value *out = copy->values;
  for (uint32_t e = 0; e <= entries; e++) {
    if (e == i) {
      *out++ = key;
      *out++ = value;
    }
    if (e < entries) {
      *out++ = gleam_dup(node->values[2 * e]);
      *out++ = gleam_dup(node->values[2 * e + 1]);
    }
  }
  for (uint32_t c = 0; c < children; c++) {
    *out++ = gleam_dup(node->values[2 * entries + c]);
  }
  return gleam_from_pointer(copy);
}

gleam_value gleam_rt_dict_insert(gleam_value dict, gleam_value key, gleam_value value) {
  int added = 0;
  return node_insert(dict, 0, gleam_rt_hash(key), key, value, &added);
}

/* A collision node without its entry `index`. */
static gleam_value collision_remove(const dict_node *node, uint64_t index) {
  size_t count = 2 * (size_t)node->size;
  dict_node *copy = node_alloc(DICT_COLLISION, count - 2, node->size - 1, 0, 0);
  gleam_value *out = copy->values;
  for (size_t i = 0; i < count; i++) {
    if (i / 2 != index) {
      *out++ = gleam_dup(node->values[i]);
    }
  }
  return gleam_from_pointer(copy);
}

/* `node_value` (borrowed) without `key`: a new reference, or 0 when it does
 * not have the key. A node other than the root with a single entry left is
 * returned as is; its parent moves the entry up. */
static gleam_value node_delete(gleam_value node_value, unsigned shift, uint64_t hash,
                               gleam_value key) {
  const dict_node *node = dict_node_of(node_value);
  if (node->header.tag == DICT_COLLISION) {
    for (uint64_t i = 0; i < node->size; i++) {
      if (dict_keys_equal(node->values[2 * i], key)) {
        return collision_remove(node, i);
      }
    }
    return 0;
  }
  uint32_t bit = dict_hash_bit(hash, shift);
  uint32_t entries = dict_popcount(node->datamap);
  uint32_t children = dict_popcount(node->nodemap);
  if (node->datamap & bit) {
    uint32_t i = dict_bit_index(node->datamap, bit);
    if (!dict_keys_equal(node->values[2 * i], key)) {
      return 0;
    }
    if (node->size == 1) {
      return gleam_rt_dict_new();
    }
    dict_node *copy = node_alloc(DICT_BITMAP, 2 * (entries - 1) + children, node->size - 1,
                                 node->datamap & ~bit, node->nodemap);
    gleam_value *out = copy->values;
    for (uint32_t v = 0; v < 2 * entries + children; v++) {
      if (v / 2 != i || v >= 2 * entries) {
        *out++ = gleam_dup(node->values[v]);
      }
    }
    return gleam_from_pointer(copy);
  }
  if (!(node->nodemap & bit)) {
    return 0;
  }
  uint32_t j = dict_bit_index(node->nodemap, bit);
  uint32_t slot = 2 * entries + j;
  gleam_value new_child = node_delete(node->values[slot], shift + DICT_FANOUT_BITS, hash, key);
  if (new_child == 0) {
    return 0;
  }
  if (dict_node_of(new_child)->size != 1) {
    dict_node *copy = node_copy(node, slot);
    copy->values[slot] = new_child;
    copy->size--;
    return gleam_from_pointer(copy);
  }
  /* The child has a single entry left (its first two value words, in a
   * bitmap or a collision node): it becomes an entry of this node. */
  uint32_t datamap = node->datamap | bit;
  uint32_t i = dict_bit_index(datamap, bit);
  dict_node *copy = node_alloc(DICT_BITMAP, 2 * (entries + 1) + children - 1, node->size - 1,
                               datamap, node->nodemap & ~bit);
  gleam_value *out = copy->values;
  for (uint32_t e = 0; e <= entries; e++) {
    if (e == i) {
      *out++ = gleam_dup(dict_node_of(new_child)->values[0]);
      *out++ = gleam_dup(dict_node_of(new_child)->values[1]);
    }
    if (e < entries) {
      *out++ = gleam_dup(node->values[2 * e]);
      *out++ = gleam_dup(node->values[2 * e + 1]);
    }
  }
  for (uint32_t c = 0; c < children; c++) {
    if (c != j) {
      *out++ = gleam_dup(node->values[2 * entries + c]);
    }
  }
  gleam_drop(new_child);
  return gleam_from_pointer(copy);
}

gleam_value gleam_rt_dict_delete(gleam_value dict, gleam_value key) {
  if (dict_node_of(dict)->size == 0) {
    return gleam_dup(dict);
  }
  gleam_value result = node_delete(dict, 0, gleam_rt_hash(key), key);
  return result == 0 ? gleam_dup(dict) : result;
}

/* The same trie with every value mapped. If `map` panics, the partly
 * filled copy is leaked, like everything a caught panic abandons. */
static gleam_value node_map(gleam_value node_value,
                            gleam_value (*map)(void *context, gleam_value key, gleam_value value),
                            void *context) {
  const dict_node *node = dict_node_of(node_value);
  uint32_t entries = node_entries(node);
  uint32_t children = node_children(node);
  dict_node *copy = node_alloc(node->header.tag, 2 * (size_t)entries + children, node->size,
                               node->datamap, node->nodemap);
  for (uint32_t e = 0; e < entries; e++) {
    copy->values[2 * e] = gleam_dup(node->values[2 * e]);
    copy->values[2 * e + 1] = map(context, node->values[2 * e], node->values[2 * e + 1]);
  }
  for (uint32_t c = 0; c < children; c++) {
    copy->values[2 * entries + c] = node_map(node->values[2 * entries + c], map, context);
  }
  return gleam_from_pointer(copy);
}

gleam_value gleam_rt_dict_map_values(gleam_value dict,
                                     gleam_value (*map)(void *context, gleam_value key,
                                                        gleam_value value),
                                     void *context) {
  if (dict_node_of(dict)->size == 0) {
    return gleam_dup(dict);
  }
  return node_map(dict, map, context);
}
