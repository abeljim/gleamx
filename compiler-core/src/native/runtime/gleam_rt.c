/* The Gleam native runtime. See docs/native-backend.md and gleam_rt.h.
 *
 * Processes run on several threads (gleam_rt_process.c), but each value
 * belongs to one process's heap and only that process touches it, so
 * reference counts are not atomic. What threads share (the page pool, the
 * process table, mailboxes, timers, I/O) is locked; what each thread uses
 * on its own (work lists, a cache of pages) is its scheduler's
 * (`thread_cache`), and what each process does (its heap, its panic
 * handler) its own.
 */
#if !defined(_GNU_SOURCE) && defined(__linux__)
#define _GNU_SOURCE /* pthread_getattr_np */
#endif

#include "gleam_rt.h"

#include <math.h>
#include <setjmp.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#if !defined(__x86_64__) && !defined(__aarch64__)
#error "the Gleam native target supports the x86_64 and aarch64 architectures"
#endif

#if !defined(_WIN32)
#include <pthread.h>
#include <sys/resource.h>
#endif

/* --- Command line and leak checking ------------------------------------ */

static int stored_argc;
static char **stored_argv;

int gleam_rt_argc(void) { return stored_argc; }
char **gleam_rt_argv(void) { return stored_argv; }

/* Processes, in gleam_rt_process.c (the same translation unit). */
GLEAM_NORETURN static void processes_main(void);
static void report_process(void);
static void process_panicked(gleam_value reason);
static gleam_value process_panic_caught(void);
static gleam_value panic_reason(gleam_value message);

/* Where a panic jumps to, if it is caught (`gleam_rt_catch_panic`) or ends
 * a spawned process: the running process's. */
static jmp_buf **panic_handler_slot(void);
#define running_panic_handler (*panic_handler_slot())

/* Whether processes (and so threads) are supported: they need a context
 * switch (gleam_rt_process.c), written for these systems. */
#if (defined(__x86_64__) || defined(__aarch64__)) && !defined(_WIN32)
#define PROCESSES_SUPPORTED 1
#else
#define PROCESSES_SUPPORTED 0
#endif

/* --- Locks ------------------------------------------------------------- */

/* A spin lock, for the short critical sections of data threads share: it
 * yields the thread after spinning a while, so a holder that was
 * descheduled gets to run. */
typedef struct {
  int locked;
} spinlock;

#define SPINLOCK_INIT {0}

static inline void cpu_relax(void) {
#if defined(__x86_64__)
  __asm__ __volatile__("pause");
#elif defined(__aarch64__)
  __asm__ __volatile__("yield");
#endif
}

#if PROCESSES_SUPPORTED
#include <sched.h>
#endif

__attribute__((noinline)) static void spin_wait(int *word) {
  for (unsigned spins = 0; __atomic_load_n(word, __ATOMIC_RELAXED) != 0; spins++) {
    if (spins < 64) {
      cpu_relax();
    } else {
#if PROCESSES_SUPPORTED
      sched_yield();
#endif
    }
  }
}

static inline void spin_lock(spinlock *lock) {
  while (__atomic_exchange_n(&lock->locked, 1, __ATOMIC_ACQUIRE) != 0) {
    spin_wait(&lock->locked);
  }
}

static inline int spin_trylock(spinlock *lock) {
  return __atomic_load_n(&lock->locked, __ATOMIC_RELAXED) == 0 &&
         __atomic_exchange_n(&lock->locked, 1, __ATOMIC_ACQUIRE) == 0;
}

static inline void spin_unlock(spinlock *lock) {
  __atomic_store_n(&lock->locked, 0, __ATOMIC_RELEASE);
}

/* --- Memory ------------------------------------------------------------ */

static void out_of_memory(void) {
  fputs("error: out of memory\n", stderr);
  abort();
}

/* A growable stack of words, reused between calls: each thread has its
 * own (`thread_cache`), and the runtime never re-enters a function using
 * one, nor switches processes in it. */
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

/* Dicts, in gleam_rt_dict.c (the same translation unit). */
static gleam_value *dict_values(gleam_header *header, size_t *count);
static size_t dict_node_bytes(const gleam_header *header);
static int dict_equal(gleam_value a, gleam_value b);

/* The size in bytes of a heap object, from its header and length fields.
 * Invariant: it is exactly the size the object was allocated with (the
 * allocation helpers in gleam_rt.h ensure it), since freeing tells small
 * objects from large ones this way. */
__attribute__((always_inline)) static inline size_t object_size(const gleam_header *header) {
  const char *object = (const char *)header;
  uint64_t length;
  switch (header->kind) {
  case GLEAM_KIND_FIELDS:
    return 8 + 8 * (size_t)header->count;
  case GLEAM_KIND_CLOSURE:
  case GLEAM_KIND_RAW_FIELDS: /* the fields, then the raw field mask */
    return 16 + 8 * (size_t)header->count;
  case GLEAM_KIND_FLOAT:
    return 16;
  case GLEAM_KIND_STRING:
    /* The byte length, the bytes and a NUL. */
    memcpy(&length, object + 8, sizeof(length));
    return 16 + (size_t)length + 1;
  case GLEAM_KIND_BITS:
    if (header->count == 1) {
      return 32; /* a slice: length, data pointer, owner */
    }
    memcpy(&length, object + 8, sizeof(length));
    return 24 + (size_t)((length + 7) / 8);
  case GLEAM_KIND_INT:
    /* The limb count, then the limbs. */
    memcpy(&length, object + 8, sizeof(length));
    return 16 + 8 * (size_t)length;
  case GLEAM_KIND_DICT:
    return dict_node_bytes(header);
  case GLEAM_KIND_ID:
    return 16;
  default:
    fputs("gleam_rt: freeing an object of unknown kind\n", stderr);
    abort();
  }
}

/* The largest small object, in words (see below). */
#define SMALL_WORDS 32
#define SMALL_MAX (8 * SMALL_WORDS)

typedef struct free_block {
  struct free_block *next;
} free_block;

/* The caches of recently freed blocks of the small-object size classes
 * (`recent` below): class n, of blocks of 8 * n bytes, at index n of a
 * heap's `classes`. Generated code pops the running process's inline for
 * objects of known size (llvm/body.rs, `alloc_small`, which also increments
 * its live object count), so their layout is fixed: 16 bytes per class,
 * `recent` at offset 0, `recent_count` at 8, and the running process's at
 * GLEAM_RT_PROCESS_SIZE_CLASSES in its block. Always empty with
 * GLEAM_RT_SYSTEM_MALLOC, so that generated code then calls
 * gleam_rt_alloc. */
typedef struct {
  free_block *recent;    /* the last blocks of the class freed */
  uint64_t recent_count; /* how many (at most RECENT_MAX) */
} gleam_rt_size_class;

_Static_assert(sizeof(gleam_rt_size_class) == 16 && offsetof(gleam_rt_size_class, recent_count) == 8,
               "llvm/body.rs relies on this layout");

/* Large objects (and every object with GLEAM_RT_SYSTEM_MALLOC) are
 * malloc'ed after one of these, which links them into their heap's `large`
 * list, so that a heap can free them all at once. */
typedef struct large_object {
  struct large_object *next;
  struct large_object *previous;
#ifdef GLEAM_RT_SYSTEM_MALLOC
  uint64_t size; /* the size the object was allocated with */
  uint64_t unused;
#endif
} large_object;

#ifndef GLEAM_RT_SYSTEM_MALLOC

/* Small objects (at most SMALL_MAX bytes) come from size classes of 8-byte
 * granularity: class n holds blocks of 8 * n bytes, n from 1 to SMALL_WORDS
 * (a Float is class 2, a list cell or 2-field record class 3). Larger
 * objects use malloc and free. See "Allocation" in docs/native-backend.md.
 *
 * The blocks of a class are in pages, each holding blocks of one class
 * after a `page` header: SMALL_PAGE_BYTES-aligned regions of
 * SMALL_PAGE_BYTES bytes (small pages) or BIG_PAGE_BYTES-aligned ones of
 * BIG_PAGE_BYTES (big pages). Pages come from segments of BIG_PAGE_BYTES,
 * each a big page or BIG_PAGE_BYTES / SMALL_PAGE_BYTES small ones.
 * Each page has its own free list (free list sharding, as in mimalloc), so
 * the blocks a class hands out next are near each other, and a page whose
 * blocks are all free is reset, to hand out its blocks in address order
 * again (or to serve another class). With one free list per class, the
 * order of freed blocks spreads over the whole heap over time, and so do
 * the cells of lists built from them: walking them misses the cache at
 * every cell.
 *
 * Every page in use belongs to one heap (below): each process allocates
 * from pages of its own, which it frees all at once when it exits. A heap
 * takes small pages until it has HEAP_SMALL_PAGES pages, then big ones, so
 * that a small process needs little memory (a page per class it uses), and
 * a big heap the big pages it is faster with (blocks allocated in turn are
 * contiguous over more memory: with small pages, `records` in native/bench
 * takes 65% more cycles, for the same instructions).
 *
 * Allocating a block of class n takes, in order:
 * 1. the last block freed into the class's `recent` list, a cache of up
 *    to RECENT_MAX blocks of the class freed recently (likely in the CPU's
 *    cache, and an object freed and another allocated in turn, like a
 *    tree's path being copied, reuse the same blocks; the pages count these
 *    blocks as used),
 * 2. a block from the free list of the class's current page,
 * 3. a block from the never used rest of the current page ([bump, end)),
 * 4. after the current page is full: a page of the class with room
 *    (`available[n]`: a page goes there when a block of it is freed while
 *    it is full), else an empty page (`pool`), else a new page.
 * Freeing puts a block in its class's `recent` list, or when that is full,
 * on its page's free list.
 *
 * Invariants:
 * - Every block is 8-aligned, which is all objects need (their fields are
 *   8-byte words or doubles): pages are aligned to their size, the header
 *   takes PAGE_HEADER bytes and block sizes are multiples of 8.
 * - A free block's first word links it to the next block of its class's
 *   `recent` list or of its page's free list.
 * - The page of a block is the block's address rounded down to
 *   BIG_PAGE_BYTES (its segment) if that is a big page, else to
 *   SMALL_PAGE_BYTES (`page_of`): the first page of a segment says which.
 * - A page's `used` counts its blocks not on its free list or unused rest;
 *   when it drops to 0, the page is reset (`page_emptied`).
 * - A page is in exactly one PAGE_* state. A heap's `available[n]` lists
 *   exactly its AVAILABLE pages of class n, its `full` its FULL pages, and
 *   `pools` the EMPTY pages, which belong to no heap.
 * - Freeing finds an object's class from its header (`object_size`); for a
 *   small object, only whether it is small matters, since its block's
 *   class is its page's.
 * - Only the current heap's objects are freed (a process only references
 *   objects of its own heap, and static ones), so a block freed goes back
 *   to the current heap.
 *
 * Pages are never returned to the system: the memory a program holds is
 * its peak small-object usage, in whole pages (plus what malloc holds for
 * large objects). Empty pages are reused by any heap and class.
 *
 * Single-threaded, like the rest of the runtime. Building the runtime with
 * -DGLEAM_RT_SYSTEM_MALLOC allocates every object with malloc instead (for
 * AddressSanitizer and Valgrind; see below). */
#if defined(__GNUC__)
#define GLEAM_RT_NOINLINE __attribute__((noinline))
#else
#define GLEAM_RT_NOINLINE
#endif

#define SMALL_PAGE_BYTES ((size_t)4 * 1024)
#define BIG_PAGE_BYTES ((size_t)64 * 1024)
#define PAGE_HEADER 64

/* The pages a heap has before it takes big pages. */
#define HEAP_SMALL_PAGES 16

/* Segments are taken from arenas: the first holds ARENA_MIN_SEGMENTS
 * segments, each next one twice as many as the previous one, up to
 * ARENA_MAX_SEGMENTS, so a small program needs little memory and a large
 * heap few arenas. */
#define ARENA_MIN_SEGMENTS 1
#define ARENA_MAX_SEGMENTS 512

enum {
  PAGE_CURRENT,   /* its class allocates from it: current_pages[words] */
  PAGE_FULL,      /* it had no room left when it was current: in full */
  PAGE_AVAILABLE, /* not current, with room: in available[words] */
  PAGE_EMPTY      /* no blocks in use and no class: in the pool */
};

typedef struct page {
  free_block *free; /* the free blocks */
  char *bump;       /* [bump, end): blocks never used yet */
  char *end;
  struct page *previous; /* in available[words] or full (or the pool) */
  struct page *next;
  uint32_t used;  /* blocks holding objects */
  uint32_t words; /* the size class (0 for an EMPTY page) */
  uint32_t state; /* PAGE_* */
  uint32_t big;   /* whether it is a big page */
} page;

_Static_assert(sizeof(page) <= PAGE_HEADER, "page header too large");

/* The page every class starts with: full, so the first allocation takes a
 * real page. It is never freed into (it has no blocks). */
static page no_page = {NULL, NULL, NULL, NULL, NULL, 0, 0, PAGE_CURRENT, 0};

#define NO_PAGE4 &no_page, &no_page, &no_page, &no_page
#define NO_PAGE32 NO_PAGE4, NO_PAGE4, NO_PAGE4, NO_PAGE4, NO_PAGE4, NO_PAGE4, NO_PAGE4, NO_PAGE4
_Static_assert(SMALL_WORDS == 32, "update HEAP_INIT");

#endif

/* A heap: the objects of a process (see "Processes" in
 * docs/native-backend.md), which it alone references (messages are
 * copied), freed all at once when it exits. It is in the process's block,
 * where generated code finds the running process's `classes` and `live`
 * (gleam_rt.h). Only its process allocates in it and frees from it, except
 * that the process spawning it copies its function into it before it
 * runs. */
typedef struct gleam_heap {
  gleam_rt_size_class classes[SMALL_WORDS + 1];
  int64_t live; /* objects allocated and not yet freed */
#ifndef GLEAM_RT_SYSTEM_MALLOC
  page *current_pages[SMALL_WORDS + 1]; /* index 0 unused */
  page *available[SMALL_WORDS + 1];     /* doubly linked */
  page *full;                           /* doubly linked */
  size_t pages;                         /* not EMPTY */
#endif
  large_object *large; /* doubly linked */
} gleam_heap;

#ifndef GLEAM_RT_SYSTEM_MALLOC
#define HEAP_INIT {.current_pages = {&no_page, NO_PAGE32}}
#else
#define HEAP_INIT {.live = 0}
#endif

static void heap_init(gleam_heap *heap) { *heap = (gleam_heap)HEAP_INIT; }

/* What a thread (a scheduler: see gleam_rt_process.c) uses on its own. */
typedef struct {
  gleam_value from;
  gleam_value to;
} copy_entry;

typedef struct thread_cache {
#ifndef GLEAM_RT_SYSTEM_MALLOC
  /* EMPTY pages, small ([0]) and big ([1]), linked by `next`. */
  page *pools[2];
  size_t pool_counts[2];
#endif
  work_list free_list;  /* gleam_rt_free */
  work_list eq_list;    /* gleam_rt_eq */
  work_list hash_list;  /* gleam_rt_hash */
  work_list order_list; /* gleam_rt_compare */
  work_list copy_list;  /* copy_value */
  /* copy_value's copies of objects referenced more than once. */
  copy_entry *copy_table;
  size_t copy_capacity;
  size_t copy_count;
} thread_cache;

/* The running process's heap, and the running thread's cache (in
 * gleam_rt_process.c): only for code running in a process. */
static gleam_heap *this_heap(void);
static thread_cache *this_cache(void);

/* A large object of `heap`. */
static void *large_new(gleam_heap *heap, size_t size) {
  large_object *object = (large_object *)malloc(sizeof(large_object) + size);
  if (object == NULL) {
    out_of_memory();
  }
  object->previous = NULL;
  object->next = heap->large;
  if (object->next != NULL) {
    object->next->previous = object;
  }
  heap->large = object;
  return object + 1;
}

static void large_delete(gleam_heap *heap, void *block) {
  large_object *object = (large_object *)block - 1;
  if (object->previous != NULL) {
    object->previous->next = object->next;
  } else {
    heap->large = object->next;
  }
  if (object->next != NULL) {
    object->next->previous = object->previous;
  }
  free(object);
}

static void large_delete_all(gleam_heap *heap) {
  large_object *object = heap->large;
  while (object != NULL) {
    large_object *next = object->next;
    free(object);
    object = next;
  }
  heap->large = NULL;
}

#ifndef GLEAM_RT_SYSTEM_MALLOC

/* The most blocks `classes[n].recent` holds. */
#define RECENT_MAX 64

/* EMPTY pages are in the pools of threads (`thread_cache`), which take and
 * give back POOL_BATCH of them at a time from and to the shared pool, and
 * keep at most POOL_KEEP of each size. The shared pool and the arenas are
 * locked by `pages_lock`. */
#define POOL_BATCH 16
#define POOL_KEEP 64
static spinlock pages_lock = SPINLOCK_INIT;
static page *shared_pools[2];
static size_t shared_counts[2];

/* The rest of the current arena: segments never used yet. */
static char *arena_next;
static char *arena_end;
static size_t arena_segments;

static page *page_of(const void *block) {
  page *segment = (page *)((uintptr_t)block & ~(uintptr_t)(BIG_PAGE_BYTES - 1));
  return segment->big ? segment
                      : (page *)((uintptr_t)block & ~(uintptr_t)(SMALL_PAGE_BYTES - 1));
}

/* Makes `p` an empty page of class `words` with all its blocks unused. */
static void page_reset(page *p, uint32_t words) {
  size_t bytes = 8 * (size_t)words;
  size_t page_bytes = p->big ? BIG_PAGE_BYTES : SMALL_PAGE_BYTES;
  p->free = NULL;
  p->bump = (char *)p + PAGE_HEADER;
  p->end = p->bump + (page_bytes - PAGE_HEADER) / bytes * bytes;
  p->used = 0;
  p->words = words;
}

/* A segment never used. */
static char *segment_new(void) {
  if (arena_next == arena_end) {
    arena_segments = arena_segments == 0                  ? ARENA_MIN_SEGMENTS
                     : arena_segments < ARENA_MAX_SEGMENTS ? 2 * arena_segments
                                                           : ARENA_MAX_SEGMENTS;
    arena_next = (char *)aligned_alloc(BIG_PAGE_BYTES, arena_segments * BIG_PAGE_BYTES);
    if (arena_next == NULL) {
      out_of_memory();
    }
    arena_end = arena_next + arena_segments * BIG_PAGE_BYTES;
  }
  char *segment = arena_next;
  arena_next += BIG_PAGE_BYTES;
  return segment;
}

static void page_list_push(page **list, page *p) {
  p->previous = NULL;
  p->next = *list;
  if (p->next != NULL) {
    p->next->previous = p;
  }
  *list = p;
}

static void page_list_remove(page **list, page *p) {
  if (p->previous != NULL) {
    p->previous->next = p->next;
  } else {
    *list = p->next;
  }
  if (p->next != NULL) {
    p->next->previous = p->previous;
  }
}

static void cache_pool_push(thread_cache *cache, page *p) {
  p->next = cache->pools[p->big];
  cache->pools[p->big] = p;
  cache->pool_counts[p->big]++;
}

/* Gives pages of `cache`'s pools beyond POOL_KEEP to the shared pool. */
static void pool_trim(thread_cache *cache) {
  for (int big = 0; big < 2; big++) {
    if (cache->pool_counts[big] <= POOL_KEEP) {
      continue;
    }
    spin_lock(&pages_lock);
    while (cache->pool_counts[big] > POOL_KEEP - POOL_BATCH) {
      page *p = cache->pools[big];
      cache->pools[big] = p->next;
      cache->pool_counts[big]--;
      p->next = shared_pools[big];
      shared_pools[big] = p;
      shared_counts[big]++;
    }
    spin_unlock(&pages_lock);
  }
}

/* Gives `p`, a page of `heap` whose blocks are all free, back to the
 * running thread's pool (`cache`), without trimming it. */
static void pool_push(thread_cache *cache, gleam_heap *heap, page *p) {
  heap->pages--;
  p->words = 0;
  p->state = PAGE_EMPTY;
  cache_pool_push(cache, p);
}

/* An EMPTY page, big or not, from `cache`'s pool, which takes a batch from
 * the shared pool or new segments when it is empty. */
static page *pool_take(thread_cache *cache, uint32_t big) {
  if (cache->pools[big] == NULL) {
    spin_lock(&pages_lock);
    for (int i = 0; i < POOL_BATCH && shared_pools[big] != NULL; i++) {
      page *p = shared_pools[big];
      shared_pools[big] = p->next;
      shared_counts[big]--;
      cache_pool_push(cache, p);
    }
    if (cache->pools[big] == NULL) {
      char *segment = segment_new();
      if (big) {
        page *p = (page *)segment;
        p->big = 1;
        p->words = 0;
        p->state = PAGE_EMPTY;
        cache_pool_push(cache, p);
      } else {
        /* A segment of small pages. */
        for (size_t offset = 0; offset < BIG_PAGE_BYTES; offset += SMALL_PAGE_BYTES) {
          page *small = (page *)(segment + offset);
          small->big = 0;
          small->words = 0;
          small->state = PAGE_EMPTY;
          cache_pool_push(cache, small);
        }
      }
    }
    spin_unlock(&pages_lock);
  }
  page *p = cache->pools[big];
  cache->pools[big] = p->next;
  cache->pool_counts[big]--;
  return p;
}

/* A page for class `words` of `heap` to allocate from, which has room. */
static page *page_take(gleam_heap *heap, uint32_t words) {
  page *p = heap->available[words];
  if (p != NULL) {
    page_list_remove(&heap->available[words], p);
    return p;
  }
  p = pool_take(this_cache(), heap->pages >= HEAP_SMALL_PAGES);
  heap->pages++;
  page_reset(p, words);
  return p;
}

/* A block of `words` words (1 to SMALL_WORDS) of `heap` when its class's
 * `recent` is empty: from the current page of its class, else from another
 * page. Out of line, so that the fast path saves no registers. */
GLEAM_RT_NOINLINE static void *small_alloc(gleam_heap *heap, size_t words) {
  page *p = heap->current_pages[words];
  free_block *block = p->free;
  if (block == NULL && p->bump == p->end) {
    if (p != &no_page) {
      p->state = PAGE_FULL;
      page_list_push(&heap->full, p);
    }
    p = page_take(heap, (uint32_t)words);
    p->state = PAGE_CURRENT;
    heap->current_pages[words] = p;
    block = p->free;
  }
  p->used++;
  if (block != NULL) {
    p->free = block->next;
    return block;
  }
  /* [bump, end) is a whole number of blocks, at least one. */
  void *fresh = p->bump;
  p->bump += 8 * words;
  return fresh;
}

/* `gleam_rt_alloc` in `heap`: the running process's, or the heap of a
 * process being spawned. */
static void *heap_alloc(gleam_heap *heap, size_t size) {
  heap->live++;
  size_t words = (size + 7) / 8; /* at least 1: an object has a header */
  if (words > SMALL_WORDS) {
    return large_new(heap, size);
  }
  gleam_rt_size_class *class = &heap->classes[words];
  free_block *block = class->recent;
  if (block == NULL) {
    return small_alloc(heap, words);
  }
  class->recent = block->next;
  class->recent_count--;
  return block;
}

void *gleam_rt_alloc(size_t size) { return heap_alloc(this_heap(), size); }

/* `p`, a page of `heap`, had its last block in use freed. */
static void page_emptied(gleam_heap *heap, page *p) {
  switch (p->state) {
  case PAGE_CURRENT:
    /* Allocate from the start of the page again, in address order. */
    page_reset(p, p->words);
    return;
  case PAGE_AVAILABLE:
    page_list_remove(&heap->available[p->words], p);
    break;
  case PAGE_FULL:
    page_list_remove(&heap->full, p);
    break;
  default:
    break;
  }
  thread_cache *cache = this_cache();
  pool_push(cache, heap, p);
  pool_trim(cache);
}

/* Returns a block of `heap` to its page. */
GLEAM_RT_NOINLINE static void page_release(gleam_heap *heap, free_block *block) {
  page *p = page_of(block);
  block->next = p->free;
  p->free = block;
  if (--p->used == 0) {
    page_emptied(heap, p);
  } else if (p->state == PAGE_FULL) {
    /* It has room again. */
    page_list_remove(&heap->full, p);
    p->state = PAGE_AVAILABLE;
    page_list_push(&heap->available[p->words], p);
  }
}

/* Releases the memory of an object of `heap` being freed (whose fields
 * are dropped already, or being dropped). */
static inline void object_release(gleam_heap *heap, gleam_header *header) {
  heap->live--;
  size_t words = (object_size(header) + 7) / 8;
  if (words > SMALL_WORDS) {
    large_delete(heap, header);
    return;
  }
  free_block *block = (free_block *)(void *)header;
  gleam_rt_size_class *class = &heap->classes[words];
  if (class->recent_count == RECENT_MAX) {
    page_release(heap, block);
    return;
  }
  block->next = class->recent;
  class->recent = block;
  class->recent_count++;
}

/* Frees all of `heap`'s objects at once, without dropping their fields
 * (they are all in `heap`, or static), its pages going to `cache`'s pool.
 * The blocks in its `recent` caches go with their pages. */
static void heap_free_all(thread_cache *cache, gleam_heap *heap) {
  for (size_t words = 1; words <= SMALL_WORDS; words++) {
    page *p = heap->current_pages[words];
    if (p != &no_page) {
      pool_push(cache, heap, p);
      heap->current_pages[words] = &no_page;
    }
    while ((p = heap->available[words]) != NULL) {
      heap->available[words] = p->next;
      pool_push(cache, heap, p);
    }
  }
  page *p;
  while ((p = heap->full) != NULL) {
    heap->full = p->next;
    pool_push(cache, heap, p);
  }
  pool_trim(cache);
  large_delete_all(heap);
  memset(heap->classes, 0, sizeof(heap->classes));
  heap->live = 0;
}

#else

/* GLEAM_RT_SYSTEM_MALLOC: every object is malloc'ed after a large_object
 * holding its size, and freed with free(), so AddressSanitizer and
 * Valgrind see each object's lifetime (use after free, double free, leaks).
 * Freeing checks the invariant the size classes rely on: the object's
 * header gives the size it was allocated with. */

static void *heap_alloc(gleam_heap *heap, size_t size) {
  void *object = large_new(heap, size);
  ((large_object *)object - 1)->size = size;
  heap->live++;
  return object;
}

void *gleam_rt_alloc(size_t size) { return heap_alloc(this_heap(), size); }

static void object_release(gleam_heap *heap, gleam_header *header) {
  uint64_t allocated = ((large_object *)(void *)header - 1)->size;
  size_t size = object_size(header);
  if (size != allocated) {
    fprintf(stderr, "gleam_rt: an object of kind %u was allocated with %llu bytes, freed with %llu\n",
            (unsigned)header->kind, (unsigned long long)allocated, (unsigned long long)size);
    abort();
  }
  large_delete(heap, header);
  heap->live--;
}

static void heap_free_all(thread_cache *cache, gleam_heap *heap) {
  (void)cache;
  large_delete_all(heap);
  heap->live = 0;
}

#endif


/* The value words an object holds: fields, captures, or a dict node's keys,
 * values and children. The fields of a RAW_FIELDS object whose bit is set in
 * `object_raw` are raw doubles, not words. */
static gleam_value *object_values(gleam_header *header, size_t *count) {
  switch (header->kind) {
  case GLEAM_KIND_FIELDS:
  case GLEAM_KIND_RAW_FIELDS:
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

/* The raw field mask of an object (see "RAW_FIELDS objects" in
 * gleam_rt.h): 0 unless it is a RAW_FIELDS object. */
static uint64_t object_raw(const gleam_header *header) {
  return header->kind == GLEAM_KIND_RAW_FIELDS ? gleam_raw_mask(gleam_from_pointer(header)) : 0;
}

/* Whether bit `i` of `mask` (a raw field mask, or kept fields) is set. */
static int bit_set(uint64_t mask, size_t i) { return i < 64 && ((mask >> i) & 1) != 0; }

/* The reset of a unique object: drops its fields but the kept ones. The
 * token keeps the kind, count and mask: freeing it skips the raw fields, and
 * a `Reuse` checks the kind and count. */
static gleam_value reset_fields(gleam_value object, uint64_t kept) {
  gleam_header *header = gleam_header_of(object);
  uint64_t raw = object_raw(header);
  gleam_value *fields = (gleam_value *)(header + 1);
  for (unsigned i = 0; i < header->count; i++) {
    if (bit_set(raw, i)) {
      continue;
    }
    gleam_value field = fields[i];
    fields[i] = GLEAM_NIL;
    if (!bit_set(kept, i)) {
      gleam_drop(field);
    }
  }
  return object;
}

gleam_value gleam_rt_reset(gleam_value object, uint64_t kept) {
  gleam_header *header = gleam_header_of(object);
  if (header->rc != 1) {
    if (header->rc != 0) {
      header->rc--;
    }
    return GLEAM_NIL;
  }
  return reset_fields(object, kept);
}

gleam_value gleam_rt_reset_unique(gleam_value object, uint64_t kept) {
#ifdef GLEAM_RT_SYSTEM_MALLOC
  /* The debugging allocator also checks the compiler's proof. */
  if (gleam_header_of(object)->rc != 1) {
    fprintf(stderr, "gleam_rt: a unique reset of an object with %u references\n",
            (unsigned)gleam_header_of(object)->rc);
    abort();
  }
#endif
  return reset_fields(object, kept);
}

void gleam_rt_free(gleam_value value) {
  /* `current` is an object whose last reference was dropped. Its children
   * whose count reaches zero are freed next: one directly (so a list is
   * freed in a loop without growing the work list), the rest through the
   * work list. Never recursive, so long lists don't overflow the C stack. */
  gleam_heap *heap = this_heap();
  work_list *free_list = NULL; /* the thread's, once needed */
  gleam_value current = value;
  for (;;) {
    gleam_header *header = gleam_header_of(current);
    size_t count;
    gleam_value *values = object_values(header, &count);
    uint64_t raw = object_raw(header);
    gleam_value next = 0;
    for (size_t i = 0; i < count; i++) {
      gleam_value child = values[i];
      if (gleam_is_immediate(child) || bit_set(raw, i)) {
        continue;
      }
      gleam_header *child_header = gleam_header_of(child);
      if (child_header->rc == 1) {
        if (next != 0) {
          if (free_list == NULL) {
            free_list = &this_cache()->free_list;
          }
          work_push(free_list, next);
        }
        next = child;
      } else if (child_header->rc != 0) {
        child_header->rc--;
      }
    }
    object_release(heap, header);
    if (next != 0) {
      current = next;
    } else if (free_list != NULL && free_list->length != 0) {
      current = free_list->items[--free_list->length];
    } else {
      return;
    }
  }
}

void gleam_rt_drop(gleam_value value) { gleam_drop(value); }

/* --- Equality ---------------------------------------------------------- */

/* The running thread's (gleam_rt_eq does not switch processes). */
#define eq_list (this_cache()->eq_list)

static int strings_equal(gleam_value a, gleam_value b) {
  size_t length = gleam_string_length(a);
  return length == gleam_string_length(b) &&
         memcmp(gleam_string_data(a), gleam_string_data(b), length) == 0;
}

/* Whether two Floats are equal: exactly, like Erlang's `=:=`, so
 * `0.0 != -0.0`. */
static int floats_equal(double a, double b) {
  uint64_t a_bits, b_bits;
  memcpy(&a_bits, &a, sizeof a_bits);
  memcpy(&b_bits, &b, sizeof b_bits);
  return a_bits == b_bits;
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
    return floats_equal(gleam_float_value(a), gleam_float_value(b));
  case GLEAM_KIND_STRING:
    return strings_equal(a, b);
  case GLEAM_KIND_BITS:
    return gleam_rt_bits_equal(a, b);
  case GLEAM_KIND_INT:
    /* Ints are canonical: equal BIGINTs have the same sign and limbs. */
    return gleam_rt_int_compare(a, b) == 0;
  case GLEAM_KIND_DICT:
    return dict_equal(a, b);
  case GLEAM_KIND_ID:
    return a_header->tag == b_header->tag && gleam_id_value(a) == gleam_id_value(b);
  case GLEAM_KIND_CLOSURE: {
    void *a_code, *b_code;
    memcpy(&a_code, a_header + 1, sizeof(void *));
    memcpy(&b_code, b_header + 1, sizeof(void *));
    if (a_code != b_code) {
      return 0;
    }
  }
    /* fall through: compare the captures */
  case GLEAM_KIND_FIELDS:
  case GLEAM_KIND_RAW_FIELDS: {
    uint64_t raw = object_raw(a_header);
    if (a_header->tag != b_header->tag || a_header->count != b_header->count ||
        raw != object_raw(b_header)) {
      return 0;
    }
    size_t count;
    gleam_value *a_values = object_values(a_header, &count);
    gleam_value *b_values = object_values(b_header, &count);
    /* Raw fields are compared like FLOAT objects. */
    for (size_t i = 0; raw != 0 && i < count; i++) {
      if (bit_set(raw, i) && !floats_equal(gleam_raw_field(a, i), gleam_raw_field(b, i))) {
        return 0;
      }
    }
    /* Pushed in reverse, so fields are compared first to last. */
    for (size_t i = count; i > 0; i--) {
      if (!bit_set(raw, i - 1) && a_values[i - 1] != b_values[i - 1]) {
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

enum { ITEM_VALUE, ITEM_TEXT, ITEM_LIST_REST, ITEM_RAW_FLOAT };

/* Work to do, on an explicit stack so deep values do not overflow the C
 * stack. ITEM_LIST_REST prints the elements of the list `value` after the
 * first one, then `]`. ITEM_RAW_FLOAT prints the raw field `value` holds
 * the bits of, a double. */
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

static void inspect_float(inspector *in, double x) {
  char digits[40];
  text_append(&in->text, digits, format_float(x, digits));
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
 * NULL). Raw fields are Floats, whatever `types` says. */
static void push_fields(inspector *in, gleam_value object, const gleam_type_desc *const *types,
                        const inspect_env *env) {
  size_t count = gleam_header_of(object)->count;
  uint64_t raw = object_raw(gleam_header_of(object));
  text_puts(&in->text, "(");
  push_text(in, ")");
  for (size_t i = count; i > 0; i--) {
    if (bit_set(raw, i - 1)) {
      push_item(in, ITEM_RAW_FLOAT, gleam_field(object, i - 1), NULL, NULL, NULL);
    } else {
      push_value(in, gleam_field(object, i - 1), types == NULL ? NULL : types[i - 1], env);
    }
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
/* A pid as `//native(<0.slot.generation>)`, a reference as
 * `//native(#Ref<0.id>)`. */
static void inspect_id(text_buffer *text, gleam_value value) {
  char buffer[64];
  uint64_t id = gleam_id_value(value);
  switch (gleam_id_which(value)) {
  case GLEAM_ID_PID:
    snprintf(buffer, sizeof buffer, "//native(<0.%u.%u>)", (unsigned)(uint32_t)id,
             (unsigned)(id >> 32));
    text_puts(text, buffer);
    return;
  default:
    snprintf(buffer, sizeof buffer, "//native(#Ref<0.%llu>)", (unsigned long long)id);
    text_puts(text, buffer);
    return;
  }
}

static int inspect_scalar(inspector *in, gleam_value value) {
  if (gleam_is_immediate(value)) {
    return 0;
  }
  gleam_header *header = gleam_header_of(value);
  switch (header->kind) {
  case GLEAM_KIND_FLOAT:
    inspect_float(in, gleam_float_value(value));
    return 1;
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
  case GLEAM_KIND_ID:
    inspect_id(&in->text, value);
    return 1;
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
  case GLEAM_KIND_RAW_FIELDS:
    /* A record, never a list cell: a tuple when its tag is 0, like FIELDS. */
    if (header->tag == 0) {
      text_puts(&in->text, "#");
    } else {
      text_puts(&in->text, "//native(#");
      text_int(&in->text, header->tag);
      push_text(in, ")");
    }
    push_fields(in, value, NULL, NULL);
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
  } else if (gleam_is_fields(value)) {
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
    case ITEM_RAW_FLOAT: {
      double x;
      memcpy(&x, &item.value, sizeof(x));
      inspect_float(&in, x);
      break;
    }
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

/* Ends the running code after a panic was reported: jumps to the panic
 * handler, if there is one, else exits. `reason` (owned) is the panic's
 * reason: the exit reason of the process it ends, if it ends one, or what
 * `gleam_rt_catch_panic_closure` returns. */
GLEAM_NORETURN static void panic_unwind(gleam_value reason) {
  if (running_panic_handler == NULL) {
    exit(1);
  }
  process_panicked(reason);
  longjmp(*running_panic_handler, 1);
}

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
  report_process();
  gleam_value reason = GLEAM_NIL;
  if (running_panic_handler != NULL) {
    reason = panic_reason(message != 0 ? gleam_dup(message) : gleam_string(default_message));
  }
  panic_unwind(reason);
}

int gleam_rt_catch_panic(gleam_value (*run)(void), gleam_value *result) {
  jmp_buf handler;
  jmp_buf *volatile outer = running_panic_handler;
  if (setjmp(handler) != 0) {
    running_panic_handler = outer;
    gleam_drop(process_panic_caught());
    return 0;
  }
  running_panic_handler = &handler;
  gleam_value value = run();
  running_panic_handler = outer;
  *result = value;
  return 1;
}

/* --- Stack checks ----------------------------------------------------- */

/* A Gleam function making calls checks on entry that the stack pointer is
 * above the running process's stack limit, and calls gleam_rt_stack_check
 * when it is not. The limit is STACK_SLACK bytes above the end of the stack,
 * for the C functions (the runtime's, externals) running below Gleam ones.
 * See "Stack checks" in docs/native-backend.md. */
#define STACK_SLACK ((uintptr_t)64 * 1024)

/* The main thread's stack size when the system does not say. */
#define DEFAULT_STACK_BYTES ((uintptr_t)8 * 1024 * 1024)

#if !PROCESSES_SUPPORTED

/* The lowest address of the main thread's stack, or 0 if unknown. */
static uintptr_t main_stack_low(void) {
#if defined(__linux__)
  pthread_attr_t attributes;
  uintptr_t low = 0;
  if (pthread_getattr_np(pthread_self(), &attributes) == 0) {
    void *address;
    size_t size;
    if (pthread_attr_getstack(&attributes, &address, &size) == 0) {
      low = (uintptr_t)address;
    }
    pthread_attr_destroy(&attributes);
  }
  return low;
#elif defined(__APPLE__)
  pthread_t self = pthread_self();
  return (uintptr_t)pthread_get_stackaddr_np(self) - pthread_get_stacksize_np(self);
#else
  return 0;
#endif
}

/* The stack limit of code running on the main thread's stack (where
 * processes are not supported), or 0 when its end is unknown. */
static uintptr_t main_stack_limit(void) {
  uintptr_t here = (uintptr_t)__builtin_frame_address(0);
  uintptr_t low = main_stack_low();
#if !defined(_WIN32)
  if (low == 0) {
    struct rlimit limit;
    uintptr_t size = DEFAULT_STACK_BYTES;
    if (getrlimit(RLIMIT_STACK, &limit) == 0 && limit.rlim_cur != RLIM_INFINITY &&
        limit.rlim_cur < size) {
      size = (uintptr_t)limit.rlim_cur;
    }
    low = here - size;
  }
#endif
  return low != 0 && low + 2 * STACK_SLACK < here ? low + STACK_SLACK : 0;
}

#endif

/* A process's stack is exhausted: reports it like a panic. */
GLEAM_NORETURN static void stack_overflow(void) {
  static const char message[] = "Function calls nested too deeply.";
  fflush(stdout);
  fputs("error: stack overflow\n", stderr);
  fprintf(stderr, "message: %s\n", message);
  report_process();
  gleam_value reason = GLEAM_NIL;
  if (running_panic_handler != NULL) {
    reason = panic_reason(gleam_string("stack overflow"));
  }
  panic_unwind(reason);
}

/* gleam_rt_stack_check is in gleam_rt_process.c: it also preempts. */

/* --- Entry point ------------------------------------------------------- */

int main(int argc, char **argv) {
  stored_argc = argc;
  stored_argv = argv;
  /* Runs gleam_main in the main process, and exits when it returns. */
  processes_main();
}
