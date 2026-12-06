/* Processes: BEAM-style lightweight processes, each with its own heap and
 * stack, run by schedulers: a thread per core (M:N), which steal processes
 * from each other's run queues. See "Processes" in docs/native-backend.md
 * and gleam_rt.h.
 *
 * Part of gleam_rt.c's translation unit (after gleam_rt_dict.c): it uses
 * the heaps, panics and object helpers defined there.
 *
 * - A process's control block (`gleam_process`) is at the lowest address
 *   of its stack's region, which is aligned to its size: code running in a
 *   process finds it from the stack pointer (`this_process`), wherever the
 *   process runs. Nothing a process uses is thread-local.
 * - A process runs until it waits for a message, sleeps, exits, or is
 *   preempted at the stack check of a Gleam function's entry (the monitor
 *   thread sets the stack limit of a process that ran PREEMPT_NANOSECONDS
 *   without a switch to the maximum).
 * - Each process allocates in its own heap and only references objects of
 *   its heap (or static ones). A message is copied into a fragment (memory
 *   of its own) by its sender, and from the fragment into the receiver's
 *   heap when the receiver takes it: the sender never touches the
 *   receiver's heap, which another thread may be using. When a process
 *   exits, its heap is freed all at once.
 * - A process's shared state (its inbox, links, monitors, whether it waits
 *   and for what) is locked by the lock of its slot in the process table.
 *   A thread holds at most one such lock at a time.
 * - Exit signals are asynchronous: a process exits when it next runs
 *   (soon: its stack limit makes it check), on its own stack.
 * - A thread switches into a process only when no thread is still
 *   switching away from it (`on_cpu`); only the idle loop, which holds no
 *   process, waits for that.
 * - Pids and references are ID objects (gleam_rt.h).
 * - The runtime makes the values of gleam_native's `gleam/native/process`
 *   types that it delivers (exit reasons, `Down`, `ExitMessage`), with the
 *   layouts gleam_rt.h gives.
 */
#include <errno.h>
#include <time.h>

#if PROCESSES_SUPPORTED
#include <sys/mman.h>
#include <unistd.h>
#endif

/* --- IDs: pids and references ------------------------------------------- */

static gleam_value id_new(uint16_t which, uint64_t id) {
  gleam_header *header = gleam_object_alloc(GLEAM_KIND_ID, which, 0, sizeof(uint64_t));
  memcpy(header + 1, &id, sizeof(id));
  return gleam_from_pointer(header);
}

static uint64_t reference_counter;

gleam_value gleam_rt_make_reference(void) {
  return id_new(GLEAM_ID_REFERENCE, __atomic_add_fetch(&reference_counter, 1, __ATOMIC_RELAXED));
}

/* --- Exit reasons ---------------------------------------------------------- */

/* gleam/native/process.ExitReason: Normal, Killed, Abnormal(String). */
#define REASON_NORMAL gleam_nullary(0)
#define REASON_KILLED gleam_nullary(1)

/* Abnormal(text) (owned). */
static gleam_value reason_abnormal(const char *text) {
  gleam_value reason = gleam_object_new(2, 1);
  gleam_set_field(reason, 0, gleam_string(text));
  return reason;
}

/* --- Context switches ---------------------------------------------------- */

/* gleam_rt_context_switch(&from, to) saves the callee-saved registers on
 * the current stack, stores the stack pointer in `from`, and continues
 * where the stack `to` was saved (or a new process's first frame: see
 * `stack_prepare`). */
void gleam_rt_context_switch(void **from, void *to);

#if defined(__APPLE__)
#define ASM_SYMBOL "_gleam_rt_context_switch"
#define ASM_TYPE ""
#else
#define ASM_SYMBOL "gleam_rt_context_switch"
#define ASM_TYPE ".type gleam_rt_context_switch, %function\n"
#endif

#if defined(__x86_64__) && PROCESSES_SUPPORTED
/* System V: rbx, rbp and r12 to r15 (pushed in this order). */
__asm__(".text\n"
        ".globl " ASM_SYMBOL "\n" ASM_TYPE ".p2align 4\n" ASM_SYMBOL ":\n"
        "  pushq %rbp\n"
        "  pushq %rbx\n"
        "  pushq %r12\n"
        "  pushq %r13\n"
        "  pushq %r14\n"
        "  pushq %r15\n"
        "  movq %rsp, (%rdi)\n"
        "  movq %rsi, %rsp\n"
        "  popq %r15\n"
        "  popq %r14\n"
        "  popq %r13\n"
        "  popq %r12\n"
        "  popq %rbx\n"
        "  popq %rbp\n"
        "  ret\n");
#define SWITCH_FRAME_WORDS 8 /* r15 to rbp, the return address, padding */
#define SWITCH_FRAME_RETURN 6
#elif defined(__aarch64__) && PROCESSES_SUPPORTED
/* AAPCS64: x19 to x30 and d8 to d15. */
__asm__(".text\n"
        ".globl " ASM_SYMBOL "\n" ASM_TYPE ".p2align 2\n" ASM_SYMBOL ":\n"
        "  sub sp, sp, #160\n"
        "  stp x19, x20, [sp, #0]\n"
        "  stp x21, x22, [sp, #16]\n"
        "  stp x23, x24, [sp, #32]\n"
        "  stp x25, x26, [sp, #48]\n"
        "  stp x27, x28, [sp, #64]\n"
        "  stp x29, x30, [sp, #80]\n"
        "  stp d8, d9, [sp, #96]\n"
        "  stp d10, d11, [sp, #112]\n"
        "  stp d12, d13, [sp, #128]\n"
        "  stp d14, d15, [sp, #144]\n"
        "  mov x9, sp\n"
        "  str x9, [x0]\n"
        "  mov sp, x1\n"
        "  ldp x19, x20, [sp, #0]\n"
        "  ldp x21, x22, [sp, #16]\n"
        "  ldp x23, x24, [sp, #32]\n"
        "  ldp x25, x26, [sp, #48]\n"
        "  ldp x27, x28, [sp, #64]\n"
        "  ldp x29, x30, [sp, #80]\n"
        "  ldp d8, d9, [sp, #96]\n"
        "  ldp d10, d11, [sp, #112]\n"
        "  ldp d12, d13, [sp, #128]\n"
        "  ldp d14, d15, [sp, #144]\n"
        "  add sp, sp, #160\n"
        "  ret\n");
#define SWITCH_FRAME_WORDS 20
#define SWITCH_FRAME_RETURN 11 /* x30 */
#else
void gleam_rt_context_switch(void **from, void *to) {
  (void)from;
  (void)to;
  abort();
}
#endif

/* --- Growable id collections ----------------------------------------------- */

/* A growable array of ids. */
typedef struct {
  uint64_t *items;
  size_t length;
  size_t capacity;
} id_list;

static void id_list_push(id_list *list, uint64_t id) {
  if (list->length == list->capacity) {
    list->capacity = list->capacity == 0 ? 4 : 2 * list->capacity;
    list->items = (uint64_t *)realloc(list->items, list->capacity * sizeof(uint64_t));
    if (list->items == NULL) {
      out_of_memory();
    }
  }
  list->items[list->length++] = id;
}

static void id_list_free(id_list *list) {
  free(list->items);
  *list = (id_list){NULL, 0, 0};
}

/* Removes the (reference, process) pair with `reference` from `list` (of
 * flattened pairs), returning the process, or 0 if there is none. */
static uint64_t pair_remove(id_list *list, uint64_t reference) {
  for (size_t i = 0; i < list->length; i += 2) {
    if (list->items[i] == reference) {
      uint64_t process = list->items[i + 1];
      list->items[i] = list->items[list->length - 2];
      list->items[i + 1] = list->items[list->length - 1];
      list->length -= 2;
      return process;
    }
  }
  return 0;
}

/* A set of ids: open addressing, with ID_SET_EMPTY and ID_SET_REMOVED
 * (no process id is either) marking free slots. Links are sets, since a
 * process (a supervisor, the parent of many) can have many, and exits remove
 * them one by one. */
#define ID_SET_EMPTY UINT64_MAX
#define ID_SET_REMOVED (UINT64_MAX - 1)
typedef struct {
  uint64_t *slots;
  size_t capacity; /* a power of 2, or 0 */
  size_t count;    /* ids */
  size_t used;     /* ids and removed slots */
} id_set;

static size_t id_set_start(const id_set *set, uint64_t id) {
  return (size_t)((id * 0x9E3779B97F4A7C15u) >> 32) & (set->capacity - 1);
}

static int id_set_contains(const id_set *set, uint64_t id) {
  if (set->capacity == 0) {
    return 0;
  }
  for (size_t i = id_set_start(set, id);; i = (i + 1) & (set->capacity - 1)) {
    if (set->slots[i] == id) {
      return 1;
    }
    if (set->slots[i] == ID_SET_EMPTY) {
      return 0;
    }
  }
}

static void id_set_add(id_set *set, uint64_t id);

static void id_set_grow(id_set *set) {
  uint64_t *old = set->slots;
  size_t old_capacity = set->capacity;
  /* Twice as large, unless it is mostly removed slots. */
  set->capacity = old_capacity == 0 ? 8 : 2 * set->count + 2 > old_capacity ? 2 * old_capacity
                                                                            : old_capacity;
  set->slots = (uint64_t *)malloc(set->capacity * sizeof(uint64_t));
  if (set->slots == NULL) {
    out_of_memory();
  }
  for (size_t i = 0; i < set->capacity; i++) {
    set->slots[i] = ID_SET_EMPTY;
  }
  set->count = 0;
  set->used = 0;
  for (size_t i = 0; i < old_capacity; i++) {
    if (old[i] != ID_SET_EMPTY && old[i] != ID_SET_REMOVED) {
      id_set_add(set, old[i]);
    }
  }
  free(old);
}

/* Adds `id` (if it is not in the set). */
static void id_set_add(id_set *set, uint64_t id) {
  if (id_set_contains(set, id)) {
    return;
  }
  if (2 * (set->used + 1) > set->capacity) {
    id_set_grow(set);
  }
  for (size_t i = id_set_start(set, id);; i = (i + 1) & (set->capacity - 1)) {
    if (set->slots[i] == ID_SET_EMPTY || set->slots[i] == ID_SET_REMOVED) {
      set->used += set->slots[i] == ID_SET_EMPTY;
      set->slots[i] = id;
      set->count++;
      return;
    }
  }
}

/* Removes `id`, returning whether it was in the set. */
static int id_set_remove(id_set *set, uint64_t id) {
  if (set->capacity == 0) {
    return 0;
  }
  for (size_t i = id_set_start(set, id);; i = (i + 1) & (set->capacity - 1)) {
    if (set->slots[i] == id) {
      set->slots[i] = ID_SET_REMOVED;
      set->count--;
      return 1;
    }
    if (set->slots[i] == ID_SET_EMPTY) {
      return 0;
    }
  }
}

/* Takes any id out of a non-empty set. */
static uint64_t id_set_pop(id_set *set) {
  for (size_t i = 0;; i++) {
    uint64_t id = set->slots[i];
    if (id != ID_SET_EMPTY && id != ID_SET_REMOVED) {
      set->slots[i] = ID_SET_REMOVED;
      set->count--;
      return id;
    }
  }
}

static void id_set_free(id_set *set) {
  free(set->slots);
  *set = (id_set){NULL, 0, 0, 0};
}

/* --- Fragments and copying values ------------------------------------------ */

/* A fragment: the memory of a message in flight, copied there by its
 * sender, a list of chunks of objects allocated one after the other. The
 * receiver copies the message into its heap and frees the fragment. */
typedef struct chunk {
  struct chunk *next;
  char *bump;
  char *end;
} chunk;

#define CHUNK_FIRST 256
#define CHUNK_MAX ((size_t)64 * 1024)

static void *fragment_alloc(chunk **fragment, size_t size) {
  size = (size + 7) & ~(size_t)7;
  chunk *c = *fragment;
  if (c == NULL || (size_t)(c->end - c->bump) < size) {
    size_t capacity = c == NULL ? CHUNK_FIRST : 2 * (size_t)(c->end - (char *)(c + 1));
    capacity = capacity > CHUNK_MAX ? CHUNK_MAX : capacity;
    capacity = capacity < size ? size : capacity;
    c = (chunk *)malloc(sizeof(chunk) + capacity);
    if (c == NULL) {
      out_of_memory();
    }
    c->bump = (char *)(c + 1);
    c->end = c->bump + capacity;
    c->next = *fragment;
    *fragment = c;
  }
  void *object = c->bump;
  c->bump += size;
  return object;
}

static void fragment_free(chunk *fragment) {
  while (fragment != NULL) {
    chunk *next = fragment->next;
    free(fragment);
    fragment = next;
  }
}

/* Where copy_value copies to: a heap (the running process's, or that of a
 * process being spawned), or a fragment. */
typedef struct {
  gleam_heap *heap;
  chunk **fragment;
} copy_target;

static void *copy_alloc(copy_target to, size_t size) {
  return to.heap != NULL ? heap_alloc(to.heap, size) : fragment_alloc(to.fragment, size);
}

/* The running thread's copies of objects referenced more than once, by
 * original, so that a value's shared parts stay shared in its copy (an
 * object referenced once cannot be reached twice). Open addressing; cleared
 * after each copy. */
static size_t copy_slot(thread_cache *cache, gleam_value from) {
  size_t mask = cache->copy_capacity - 1;
  size_t i = (size_t)((from >> 3) * 0x9E3779B97F4A7C15u) & mask;
  while (cache->copy_table[i].from != 0 && cache->copy_table[i].from != from) {
    i = (i + 1) & mask;
  }
  return i;
}

static void copy_table_insert(thread_cache *cache, gleam_value from, gleam_value to) {
  if (2 * (cache->copy_count + 1) > cache->copy_capacity) {
    size_t old_capacity = cache->copy_capacity;
    copy_entry *old = cache->copy_table;
    cache->copy_capacity = old_capacity == 0 ? 64 : 2 * old_capacity;
    cache->copy_table = (copy_entry *)calloc(cache->copy_capacity, sizeof(copy_entry));
    if (cache->copy_table == NULL) {
      out_of_memory();
    }
    for (size_t i = 0; i < old_capacity; i++) {
      if (old[i].from != 0) {
        cache->copy_table[copy_slot(cache, old[i].from)] = old[i];
      }
    }
    free(old);
  }
  size_t slot = copy_slot(cache, from);
  cache->copy_table[slot].from = from;
  cache->copy_table[slot].to = to;
  cache->copy_count++;
}

/* A copy of `object` (a counted object) in `to`, with rc 1, whose fields
 * still hold the original's values (they are copied next). A bit array
 * slice becomes a bit array holding its bytes. */
static gleam_value copy_object(copy_target to, gleam_value object) {
  gleam_header *header = gleam_header_of(object);
  if (header->kind == GLEAM_KIND_BITS) {
    /* Like gleam_bits_alloc. */
    uint64_t length = gleam_bits_length(object);
    size_t bytes = (size_t)((length + 7) / 8);
    gleam_header *copy = (gleam_header *)copy_alloc(to, 24 + bytes);
    *copy = (gleam_header){1, 0, GLEAM_KIND_BITS, 0};
    uint8_t *data = (uint8_t *)copy + 24;
    memcpy((char *)copy + 8, &length, sizeof(length));
    memcpy((char *)copy + 16, &data, sizeof(data));
    for (size_t i = 0; i < bytes; i++) {
      data[i] = gleam_bits_byte(object, i);
    }
    return gleam_from_pointer(copy);
  }
  size_t size = object_size(header);
  gleam_header *copy = (gleam_header *)copy_alloc(to, size);
  memcpy(copy, header, size);
  copy->rc = 1;
  return gleam_from_pointer(copy);
}

/* A copy of `value` (borrowed, from the running process's heap or a
 * fragment) in `to` (owned by it). Static objects are shared, not
 * copied. */
static gleam_value copy_value(copy_target to, gleam_value value) {
  thread_cache *cache = this_cache();
  work_list *list = &cache->copy_list;
  gleam_value root = value;
  size_t base = list->length;
  work_push(list, (gleam_value)(uintptr_t)&root);
  while (list->length > base) {
    gleam_value *field = (gleam_value *)(uintptr_t)list->items[--list->length];
    gleam_value from = *field;
    if (gleam_is_immediate(from)) {
      continue;
    }
    uint32_t rc = gleam_header_of(from)->rc;
    if (rc == 0) {
      continue;
    }
    if (rc > 1 && cache->copy_capacity != 0) {
      copy_entry *entry = &cache->copy_table[copy_slot(cache, from)];
      if (entry->from == from) {
        *field = gleam_dup(entry->to);
        continue;
      }
    }
    gleam_value copy = copy_object(to, from);
    if (rc > 1) {
      copy_table_insert(cache, from, copy);
    }
    *field = copy;
    gleam_header *header = gleam_header_of(copy);
    size_t count;
    gleam_value *values = object_values(header, &count);
    uint64_t raw = object_raw(header);
    for (size_t i = 0; i < count; i++) {
      if (!bit_set(raw, i) && !gleam_is_immediate(values[i])) {
        work_push(list, (gleam_value)(uintptr_t)&values[i]);
      }
    }
  }
  if (cache->copy_count != 0) {
    memset(cache->copy_table, 0, cache->copy_capacity * sizeof(copy_entry));
    cache->copy_count = 0;
  }
  return root;
}

static gleam_value copy_to_heap(gleam_heap *heap, gleam_value value) {
  copy_target to = {heap, NULL};
  return copy_value(to, value);
}

/* A copy of `value` (borrowed) in a new fragment (`*fragment`, NULL if the
 * copy needs no memory). */
static gleam_value copy_to_fragment(chunk **fragment, gleam_value value) {
  *fragment = NULL;
  copy_target to = {NULL, fragment};
  return copy_value(to, value);
}

/* --- Processes ----------------------------------------------------------- */

typedef struct message {
  struct message *next;
  uint32_t kind; /* GLEAM_MESSAGE_* */
  uint64_t key;  /* a subject's tag, a monitor, or 0 */
  /* In the receiver's heap, or in `fragment` (until the receiver takes
   * it). */
  gleam_value value;
  chunk *fragment;
} message;

static message *message_new(unsigned kind, uint64_t key, gleam_value value, chunk *fragment) {
  message *m = (message *)malloc(sizeof(message));
  if (m == NULL) {
    out_of_memory();
  }
  m->next = NULL;
  m->kind = kind;
  m->key = key;
  m->value = value;
  m->fragment = fragment;
  return m;
}

/* Frees a message not taken, and its value (in the running process's heap,
 * unless in a fragment). */
static void message_discard(message *m) {
  if (m->fragment != NULL) {
    fragment_free(m->fragment);
  } else {
    gleam_drop(m->value);
  }
  free(m);
}

/* Frees a message of a process that exited, whose heap is freed. */
static void message_forget(message *m) {
  fragment_free(m->fragment);
  free(m);
}

enum {
  PROCESS_RUNNING,  /* a scheduler runs it */
  PROCESS_RUNNABLE, /* in a run queue */
  PROCESS_WAITING,  /* waiting for a message, a timer, I/O or an exit signal */
  PROCESS_EXITED
};

/* What a process waits for in wait_once, besides a timer. */
enum { WAIT_SLEEP, WAIT_MESSAGE, WAIT_IO, WAIT_JOB };

struct scheduler;

/* A process's control block, at the start of its stack's region. */
typedef struct gleam_process {
  /* What generated code uses (gleam_rt.h): */
  uintptr_t stack_limit; /* atomic: preempting and signalling set it to the maximum */
  uintptr_t own_limit;   /* the stack limit, when not preempted */
  gleam_heap heap;

  uint64_t id; /* generation << 32 | slot */
  struct scheduler *scheduler; /* running it, or the last one that did */
  int on_cpu;  /* atomic: a thread runs it, or is switching away from it */
  uint32_t is_main;
  uint32_t panic_caught;
  uint32_t deep;          /* whether it went deeper than STACK_SHALLOW */
  uintptr_t stack_floor;  /* STACK_SLACK bytes above the end of its stack */
  void *sp;               /* the saved stack pointer, when not running */
  jmp_buf *panic_handler; /* where a panic in it jumps to */
  jmp_buf *top_handler;   /* where a spawned process exits from */
  gleam_value entry;      /* the closure a new process runs, then 0 */
  gleam_value (*c_entry)(void); /* or the C function */
  /* Why it is exiting (in its heap): set before jumping to a panic
   * handler, by a panic or an exit signal. */
  gleam_value exit_reason;
  message *messages; /* taken from the inbox, in its heap or fragments */
  message **last;    /* the `next` of the last one, or &messages */
  uint64_t wait;     /* atomic: the number of its current wait, for timers */
  void *job;         /* its blocking call (gleam_rt_blocking), or NULL */
  int wait_fd;       /* the descriptor it waits for (under io_lock), or -1 */
  id_set handles;    /* the descriptors of its handles (under io_lock) */

  /* Under its slot's lock: */
  uint32_t state;    /* atomic: PROCESS_* */
  uint32_t wake_on_message;
  uint32_t trap_exits;
  uint32_t exiting;  /* atomic: an exit signal ends it when it runs */
  uint32_t io_ready; /* atomic: the descriptor it waits for may be ready */
  uint32_t job_done; /* atomic: its blocking call is done */
  /* The reason it exits with when `exiting`: an immediate, or a value in
   * `exit_fragment`. */
  gleam_value exit_signal;
  chunk *exit_fragment;
  message *inbox; /* messages sent to it, not yet taken */
  message **inbox_last;
  id_set links;
  /* The monitors it holds: (reference, process) pairs, flattened. */
  id_list monitors;
  /* The monitors of it: (reference, watcher) pairs, flattened. */
  id_list watchers;
  uint64_t name; /* its registered name (a reference's id), or 0 */

  struct gleam_process *next_runnable; /* in a run queue */
} gleam_process;

_Static_assert(offsetof(gleam_process, stack_limit) == GLEAM_RT_PROCESS_STACK_LIMIT &&
                   offsetof(gleam_process, heap) + offsetof(gleam_heap, classes) ==
                       GLEAM_RT_PROCESS_SIZE_CLASSES &&
                   offsetof(gleam_process, heap) + offsetof(gleam_heap, live) ==
                       GLEAM_RT_PROCESS_LIVE_OBJECTS,
               "gleam_rt.h and llvm/body.rs rely on this layout");

/* Its block takes the first BLOCK_BYTES of a stack's region. */
#define BLOCK_BYTES (((sizeof(gleam_process) + 4095) / 4096) * 4096)

uintptr_t gleam_rt_process_mask;
uintptr_t gleam_rt_process_base;

/* The process the running code is part of (from the stack pointer). */
static inline gleam_process *this_process(void) {
  uintptr_t sp;
#if defined(__x86_64__)
  __asm__("movq %%rsp, %0" : "=r"(sp));
#else
  __asm__("mov %0, sp" : "=r"(sp));
#endif
  return (gleam_process *)((sp & gleam_rt_process_mask) | gleam_rt_process_base);
}

static gleam_heap *this_heap(void) { return &this_process()->heap; }

static jmp_buf **panic_handler_slot(void) { return &this_process()->panic_handler; }

/* --- The process table ------------------------------------------------------- */

/* A process's id is its slot's generation << 32 | its slot's index. Slots
 * are in chunks of SLOT_CHUNK, never freed, so a slot's address never
 * changes; freed slots are reused (LIFO). Slot 0 is never used, so no id is
 * 0 (which means no process). A slot's lock locks its process's
 * shared state, and the slot's process and generation. */
#define SLOT_CHUNK_BITS 12
#define SLOT_CHUNK (1u << SLOT_CHUNK_BITS)
#define SLOT_CHUNKS (1u << (32 - SLOT_CHUNK_BITS))

typedef struct {
  spinlock lock;
  uint32_t generation;
  gleam_process *process;
} slot;

static slot *slot_chunks[SLOT_CHUNKS];
static spinlock slots_lock = SPINLOCK_INIT; /* the free slots and new chunks */
static uint32_t slots_used = 1;             /* in use or freed, and slot 0 */
static uint32_t *free_slots;
static size_t free_slot_count;
static size_t free_slot_capacity;

static uint32_t id_slot(uint64_t id) { return (uint32_t)id; }
static uint32_t id_generation(uint64_t id) { return (uint32_t)(id >> 32); }

/* The slot of an index, or NULL if its chunk was never made. */
static slot *slot_at(uint32_t index) {
  slot *chunk = __atomic_load_n(&slot_chunks[index >> SLOT_CHUNK_BITS], __ATOMIC_ACQUIRE);
  return chunk != NULL ? &chunk[index & (SLOT_CHUNK - 1)] : NULL;
}

static void table_add(gleam_process *process) {
  uint32_t index;
  spin_lock(&slots_lock);
  if (free_slot_count != 0) {
    index = free_slots[--free_slot_count];
  } else {
    index = slots_used++;
    if ((index & (SLOT_CHUNK - 1)) == 0 || index == 1) {
      slot *chunk = (slot *)calloc(SLOT_CHUNK, sizeof(slot));
      if (chunk == NULL) {
        out_of_memory();
      }
      __atomic_store_n(&slot_chunks[index >> SLOT_CHUNK_BITS], chunk, __ATOMIC_RELEASE);
    }
  }
  spin_unlock(&slots_lock);
  slot *s = slot_at(index);
  spin_lock(&s->lock);
  process->id = (uint64_t)s->generation << 32 | index;
  s->process = process;
  spin_unlock(&s->lock);
}

/* Takes `process` out of the table, its slot locked. */
static void table_remove_locked(gleam_process *process) {
  slot *s = slot_at(id_slot(process->id));
  s->process = NULL;
  s->generation++;
}

static void slot_free(uint32_t index) {
  spin_lock(&slots_lock);
  if (free_slot_count == free_slot_capacity) {
    free_slot_capacity = free_slot_capacity == 0 ? 64 : 2 * free_slot_capacity;
    free_slots = (uint32_t *)realloc(free_slots, free_slot_capacity * sizeof(uint32_t));
    if (free_slots == NULL) {
      out_of_memory();
    }
  }
  free_slots[free_slot_count++] = index;
  spin_unlock(&slots_lock);
}

/* The live process with `id`, its slot locked, or NULL. */
static gleam_process *process_lock(uint64_t id) {
  slot *s = slot_at(id_slot(id));
  if (s == NULL) {
    return NULL;
  }
  spin_lock(&s->lock);
  gleam_process *process = s->process;
  if (process == NULL || process->id != id) {
    spin_unlock(&s->lock);
    return NULL;
  }
  return process;
}

/* Locks a process known to be in the table (the running one). */
static void self_lock(gleam_process *process) { spin_lock(&slot_at(id_slot(process->id))->lock); }

static void process_unlock(gleam_process *process) {
  spin_unlock(&slot_at(id_slot(process->id))->lock);
}

static gleam_value pid_new(uint64_t id) { return id_new(GLEAM_ID_PID, id); }

/* Writes `<0.slot.generation>`. */
static int pid_format(uint64_t id, char *out, size_t size) {
  return snprintf(out, size, "<0.%u.%u>", (unsigned)id_slot(id), (unsigned)id_generation(id));
}

/* --- Time ---------------------------------------------------------------- */

static uint64_t now_nanoseconds(void) {
  struct timespec now;
  clock_gettime(CLOCK_MONOTONIC, &now);
  return (uint64_t)now.tv_sec * 1000000000u + (uint64_t)now.tv_nsec;
}

/* The deadline `milliseconds` from now. */
static uint64_t deadline_after(int64_t milliseconds) {
  return now_nanoseconds() + (uint64_t)milliseconds * 1000000u;
}

/* The milliseconds until `deadline` (rounded up), or -1 if it is
 * UINT64_MAX (none). */
static int milliseconds_until(uint64_t deadline) {
  if (deadline == UINT64_MAX) {
    return -1;
  }
  uint64_t now = now_nanoseconds();
  if (deadline <= now) {
    return 0;
  }
  uint64_t wait = (deadline - now + 999999u) / 1000000u;
  return wait > INT32_MAX ? INT32_MAX : (int)wait;
}

/* --- Schedulers ------------------------------------------------------------ */

/* A timer wakes a waiting process (`fragment` NULL and `reference` 0) or
 * sends a message (`gleam_rt_send_after`). Each scheduler has its timers:
 * a binary min-heap by deadline, then creation order. */
typedef struct {
  uint64_t deadline;
  uint64_t order;
  uint64_t process; /* waking: the process, and its wait */
  uint64_t wait;
  uint64_t reference;   /* sending: the timer's reference id, else 0 */
  uint64_t tag;         /* sending: the subject's tag */
  uint64_t destination; /* sending: a Pid's id, or a name's */
  uint32_t to_name;
  gleam_value message; /* sending: in `fragment` */
  chunk *fragment;
} timer;

typedef struct scheduler {
  thread_cache cache;
  uint32_t index;
  void *idle_sp; /* its idle loop's stack pointer, while it runs a process */
  /* Set before a switch, for the code continuing after it: the process
   * switched away from (whose `on_cpu` it clears), and one that exited
   * (which it frees). */
  gleam_process *previous;
  gleam_process *zombie;
  gleam_process *running; /* atomic: for the monitor thread */
  uint64_t switches;      /* atomic */
  uint64_t seen_switches; /* the monitor thread's */
  uint64_t seen_epoch;    /* atomic: close_epoch at its last switch */
  uint64_t schedules;     /* for polling I/O every IO_POLL_EVERY */

  /* The run queue: `runnext`, a process woken by the one running, runs
   * next; then the FIFO queue. */
  spinlock queue_lock;
  gleam_process *runnext;
  gleam_process *head;
  gleam_process *tail;
  size_t length; /* atomic: in the queue and runnext */

  spinlock timer_lock;
  timer *timers;
  size_t timer_count;
  size_t timer_capacity;
  uint64_t next_deadline; /* atomic: timers[0]'s, or UINT64_MAX */

#if PROCESSES_SUPPORTED
  pthread_cond_t wake; /* under idle_lock */
  int notified;        /* under idle_lock: woken to look for work */
  int spinning;        /* looking for work after being woken */
  struct scheduler *next_parked;
#endif
} scheduler;

static scheduler *schedulers;
static uint32_t scheduler_count;  /* made */
static uint32_t schedulers_running; /* atomic: with a thread (1 until the first spawn) */
static uint64_t timer_order;      /* atomic */
static uint64_t timers_pending;   /* atomic: in all schedulers */

static thread_cache *this_cache(void) { return &this_process()->scheduler->cache; }

/* The idle loop's state, under idle_lock. */
#if PROCESSES_SUPPORTED
static pthread_mutex_t idle_lock = PTHREAD_MUTEX_INITIALIZER;
static uint32_t idle_count;     /* atomic: schedulers parked or polling */
static uint32_t spinning_count; /* atomic: schedulers woken and looking for work */
static scheduler *parked;       /* waiting on their `wake` */
static int poller_busy;         /* a scheduler waits in the poller */
#endif

/* I/O, in gleam_rt_io.c (the same translation unit). */
static int io_active(void);
static void io_poll(scheduler *s, int timeout);
static void io_maybe_poll(scheduler *s);
static void io_poll_now(scheduler *s);
static void io_wake_poller(void);
static void io_forget(gleam_process *process);
static void handles_close(gleam_process *process);
static void closes_flush(void);
/* Descriptors closed by their handles, to close for real once no thread
 * can be using them (gleam_rt_io.c), and the number of closes so far. */
static size_t closes_pending; /* atomic */
static uint64_t close_epoch;  /* atomic */

/* --- Run queues -------------------------------------------------------------- */

static void queue_append_locked(scheduler *s, gleam_process *process) {
  process->next_runnable = NULL;
  if (s->tail != NULL) {
    s->tail->next_runnable = process;
  } else {
    s->head = process;
  }
  s->tail = process;
}

static gleam_process *queue_take_locked(scheduler *s) {
  gleam_process *process = s->runnext;
  if (process != NULL) {
    s->runnext = NULL;
  } else {
    process = s->head;
    if (process == NULL) {
      return NULL;
    }
    s->head = process->next_runnable;
    if (s->head == NULL) {
      s->tail = NULL;
    }
  }
  __atomic_store_n(&s->length, s->length - 1, __ATOMIC_RELAXED);
  return process;
}

static gleam_process *queue_pop(scheduler *s) {
  if (__atomic_load_n(&s->length, __ATOMIC_RELAXED) == 0) {
    return NULL;
  }
  spin_lock(&s->queue_lock);
  gleam_process *process = queue_take_locked(s);
  spin_unlock(&s->queue_lock);
  return process;
}

/* Whether some scheduler has a process to run. */
static int work_anywhere(void) {
  uint32_t running = __atomic_load_n(&schedulers_running, __ATOMIC_ACQUIRE);
  for (uint32_t i = 0; i < running; i++) {
    if (__atomic_load_n(&schedulers[i].length, __ATOMIC_RELAXED) != 0) {
      return 1;
    }
  }
  return 0;
}

static void notify_idle(void);

/* Puts `process` (RUNNABLE) in `s`'s run queue: next (`next`), or last.
 * An idle scheduler is woken to steal it, unless it runs next: the process
 * that woke it is likely to wait soon (a reply), and waking a thread for
 * every message would cost more than the message. If it keeps running
 * instead, the monitor thread wakes one. */
static void make_runnable(scheduler *s, gleam_process *process, int next) {
  int queued = 1;
  spin_lock(&s->queue_lock);
  if (next) {
    gleam_process *displaced = s->runnext;
    s->runnext = process;
    queued = displaced != NULL;
    if (displaced != NULL) {
      queue_append_locked(s, displaced);
    }
  } else {
    queue_append_locked(s, process);
  }
  __atomic_store_n(&s->length, s->length + 1, __ATOMIC_RELAXED);
  spin_unlock(&s->queue_lock);
  if (queued) {
    notify_idle();
  }
}

/* Takes processes from other schedulers' queues for `thief`: half of a
 * queue's, the first of which it returns, the others going to its queue.
 * Then, if there are none, a process waiting in another's `runnext` while
 * that one keeps running the same process. */
static gleam_process *steal(scheduler *thief) {
  uint32_t running = __atomic_load_n(&schedulers_running, __ATOMIC_ACQUIRE);
  if (running < 2) {
    return NULL;
  }
  for (uint32_t k = 1; k < running; k++) {
    scheduler *victim = &schedulers[(thief->index + k) % running];
    size_t length = __atomic_load_n(&victim->length, __ATOMIC_RELAXED);
    if (length == 0) {
      continue;
    }
    spin_lock(&victim->queue_lock);
    gleam_process *first = NULL;
    gleam_process *taken = NULL, **taken_last = &taken;
    size_t count = 0;
    size_t want = (victim->length - (victim->runnext != NULL) + 1) / 2;
    while (count < want && victim->head != NULL) {
      gleam_process *process = victim->head;
      victim->head = process->next_runnable;
      if (victim->head == NULL) {
        victim->tail = NULL;
      }
      if (first == NULL) {
        first = process;
      } else {
        process->next_runnable = NULL;
        *taken_last = process;
        taken_last = &process->next_runnable;
      }
      count++;
    }
    __atomic_store_n(&victim->length, victim->length - count, __ATOMIC_RELAXED);
    spin_unlock(&victim->queue_lock);
    if (first == NULL) {
      continue;
    }
    if (taken != NULL) {
      spin_lock(&thief->queue_lock);
      size_t moved = 0;
      while (taken != NULL) {
        gleam_process *process = taken;
        taken = process->next_runnable;
        queue_append_locked(thief, process);
        moved++;
      }
      __atomic_store_n(&thief->length, thief->length + moved, __ATOMIC_RELAXED);
      spin_unlock(&thief->queue_lock);
    }
    return first;
  }
  /* A `runnext` is only taken from a scheduler that keeps running the
   * process that woke it: one that is about to wait runs it next itself. */
  for (uint32_t k = 1; k < running; k++) {
    scheduler *victim = &schedulers[(thief->index + k) % running];
    if (__atomic_load_n(&victim->runnext, __ATOMIC_RELAXED) == NULL) {
      continue;
    }
    uint64_t switches = __atomic_load_n(&victim->switches, __ATOMIC_ACQUIRE);
    uint64_t start = now_nanoseconds();
    while (now_nanoseconds() - start < 5000) {
      cpu_relax();
    }
    if (__atomic_load_n(&victim->switches, __ATOMIC_ACQUIRE) != switches) {
      continue;
    }
    spin_lock(&victim->queue_lock);
    gleam_process *process = victim->runnext;
    if (process != NULL) {
      victim->runnext = NULL;
      __atomic_store_n(&victim->length, victim->length - 1, __ATOMIC_RELAXED);
    }
    spin_unlock(&victim->queue_lock);
    if (process != NULL) {
      return process;
    }
  }
  return NULL;
}

/* --- Timers -------------------------------------------------------------- */

static int timer_before(const timer *a, const timer *b) {
  return a->deadline != b->deadline ? a->deadline < b->deadline : a->order < b->order;
}

static void timer_swap(scheduler *s, size_t i, size_t j) {
  timer t = s->timers[i];
  s->timers[i] = s->timers[j];
  s->timers[j] = t;
}

static void timer_sift_up(scheduler *s, size_t i) {
  while (i > 0 && timer_before(&s->timers[i], &s->timers[(i - 1) / 2])) {
    timer_swap(s, i, (i - 1) / 2);
    i = (i - 1) / 2;
  }
}

static void timer_sift_down(scheduler *s, size_t i) {
  for (;;) {
    size_t smallest = i, left = 2 * i + 1, right = 2 * i + 2;
    if (left < s->timer_count && timer_before(&s->timers[left], &s->timers[smallest])) {
      smallest = left;
    }
    if (right < s->timer_count && timer_before(&s->timers[right], &s->timers[smallest])) {
      smallest = right;
    }
    if (smallest == i) {
      return;
    }
    timer_swap(s, i, smallest);
    i = smallest;
  }
}

static void timers_changed_locked(scheduler *s) {
  __atomic_store_n(&s->next_deadline, s->timer_count != 0 ? s->timers[0].deadline : UINT64_MAX,
                   __ATOMIC_RELAXED);
}

/* Adds a timer to `s`, the running process's scheduler. */
static void timer_add(scheduler *s, timer t) {
  t.order = __atomic_fetch_add(&timer_order, 1, __ATOMIC_RELAXED);
  spin_lock(&s->timer_lock);
  if (s->timer_count == s->timer_capacity) {
    s->timer_capacity = s->timer_capacity == 0 ? 16 : 2 * s->timer_capacity;
    s->timers = (timer *)realloc(s->timers, s->timer_capacity * sizeof(timer));
    if (s->timers == NULL) {
      out_of_memory();
    }
  }
  s->timers[s->timer_count] = t;
  timer_sift_up(s, s->timer_count++);
  timers_changed_locked(s);
  spin_unlock(&s->timer_lock);
  __atomic_add_fetch(&timers_pending, 1, __ATOMIC_RELAXED);
}

static timer timer_remove_at_locked(scheduler *s, size_t i) {
  timer t = s->timers[i];
  s->timers[i] = s->timers[--s->timer_count];
  if (i < s->timer_count) {
    timer_sift_down(s, i);
    timer_sift_up(s, i);
  }
  timers_changed_locked(s);
  __atomic_sub_fetch(&timers_pending, 1, __ATOMIC_RELAXED);
  return t;
}

static int deliver_fragment(scheduler *s, uint64_t id, unsigned kind, uint64_t key,
                            gleam_value value, chunk *fragment, int next);
static uint64_t name_lookup(uint64_t name);

/* Fires `s`'s timers that are due. */
static void timers_fire(scheduler *s) {
  uint64_t now = now_nanoseconds();
  while (__atomic_load_n(&s->next_deadline, __ATOMIC_RELAXED) <= now) {
    spin_lock(&s->timer_lock);
    if (s->timer_count == 0 || s->timers[0].deadline > now) {
      spin_unlock(&s->timer_lock);
      return;
    }
    timer t = timer_remove_at_locked(s, 0);
    spin_unlock(&s->timer_lock);
    if (t.reference == 0) {
      gleam_process *process = process_lock(t.process);
      if (process == NULL) {
        continue;
      }
      int wake = process->state == PROCESS_WAITING &&
                 __atomic_load_n(&process->wait, __ATOMIC_RELAXED) == t.wait;
      if (wake) {
        __atomic_store_n(&process->state, PROCESS_RUNNABLE, __ATOMIC_RELAXED);
      }
      process_unlock(process);
      if (wake) {
        make_runnable(s, process, 0);
      }
      continue;
    }
    uint64_t id = t.to_name ? name_lookup(t.destination) : t.destination;
    if (id == 0 ||
        !deliver_fragment(s, id, GLEAM_MESSAGE_SUBJECT, t.tag, t.message, t.fragment, 0)) {
      fragment_free(t.fragment);
    }
  }
}

/* --- Stacks ------------------------------------------------------------------ */

/* A process's stack's region: process_stack_bytes, a power of 2, aligned to
 * it, its block first. Regions are mapped STACKS_PER_SLAB at a time and
 * never unmapped: an exited process's goes to `free_stacks`, for the next
 * new process (mapping and unmapping each stack took 20 us a process). A
 * process that went deeper than STACK_SHALLOW bytes gives its stack's other
 * pages back to the system when it exits; most never do, and skip that
 * system call. */
#define STACKS_PER_SLAB 16
#define STACK_SHALLOW ((size_t)64 * 1024)
static size_t process_stack_bytes;
static spinlock stacks_lock = SPINLOCK_INIT;
static char **free_stacks;
static size_t free_stack_count;
static size_t free_stack_capacity;
static char *slab_next;
static size_t slab_stacks_left;

static char *stack_new(void) {
  spin_lock(&stacks_lock);
  char *stack = NULL;
  if (free_stack_count != 0) {
    stack = free_stacks[--free_stack_count];
  }
#if PROCESSES_SUPPORTED
  else {
    if (slab_stacks_left == 0) {
      int flags = MAP_PRIVATE | MAP_ANONYMOUS;
#if defined(MAP_NORESERVE)
      flags |= MAP_NORESERVE;
#endif
#if defined(MAP_STACK)
      flags |= MAP_STACK;
#endif
      /* One region more, to align them. */
      size_t bytes = (STACKS_PER_SLAB + 1) * process_stack_bytes;
      char *slab = (char *)mmap(NULL, bytes, PROT_READ | PROT_WRITE, flags, -1, 0);
      if (slab == MAP_FAILED) {
        out_of_memory();
      }
      char *aligned = (char *)(((uintptr_t)slab + process_stack_bytes - 1) &
                               ~(uintptr_t)(process_stack_bytes - 1));
      if (aligned != slab) {
        munmap(slab, (size_t)(aligned - slab));
      }
      char *end = aligned + STACKS_PER_SLAB * process_stack_bytes;
      if (end != slab + bytes) {
        munmap(end, (size_t)(slab + bytes - end));
      }
      slab_next = aligned;
      slab_stacks_left = STACKS_PER_SLAB;
    }
    stack = slab_next;
    slab_next += process_stack_bytes;
    slab_stacks_left--;
  }
#endif
  spin_unlock(&stacks_lock);
  return stack;
}

static void stack_release(char *stack, int deep) {
#if PROCESSES_SUPPORTED
  if (deep) {
    /* Its block stays. */
    char *start = stack + BLOCK_BYTES;
    size_t bytes = process_stack_bytes - STACK_SHALLOW - BLOCK_BYTES;
#if defined(MADV_FREE)
    if (madvise(start, bytes, MADV_FREE) != 0)
#endif
      (void)madvise(start, bytes, MADV_DONTNEED);
  }
#else
  (void)deep;
#endif
  spin_lock(&stacks_lock);
  if (free_stack_count == free_stack_capacity) {
    free_stack_capacity = free_stack_capacity == 0 ? 64 : 2 * free_stack_capacity;
    free_stacks = (char **)realloc(free_stacks, free_stack_capacity * sizeof(char *));
    if (free_stacks == NULL) {
      out_of_memory();
    }
  }
  free_stacks[free_stack_count++] = stack;
  spin_unlock(&stacks_lock);
}

GLEAM_NORETURN static void process_entry(void);

/* A new process in a fresh region, not yet in the table. */
static gleam_process *process_new(void) {
  char *stack = stack_new();
  gleam_process *process = (gleam_process *)stack;
  memset(process, 0, sizeof(gleam_process));
  heap_init(&process->heap);
  process->last = &process->messages;
  process->inbox_last = &process->inbox;
  process->wait_fd = -1;
  process->state = PROCESS_RUNNABLE;
#if PROCESSES_SUPPORTED
  /* Switching to it runs process_entry. */
  uintptr_t top = ((uintptr_t)stack + process_stack_bytes) & ~(uintptr_t)15;
  uint64_t *frame = (uint64_t *)(top - SWITCH_FRAME_WORDS * sizeof(uint64_t));
  memset(frame, 0, SWITCH_FRAME_WORDS * sizeof(uint64_t));
  frame[SWITCH_FRAME_RETURN] = (uint64_t)(uintptr_t)process_entry;
  process->sp = frame;
  process->own_limit = top - STACK_SHALLOW;
  process->stack_limit = process->own_limit;
#endif
  process->stack_floor = (uintptr_t)stack + BLOCK_BYTES + STACK_SLACK;
  return process;
}

/* Frees an exited process (not running), its messages and its heap, into
 * `s`'s cache. */
static void process_free(scheduler *s, gleam_process *process) {
  message *m = process->messages;
  while (m != NULL) {
    message *next = m->next;
    message_forget(m);
    m = next;
  }
  m = process->inbox;
  while (m != NULL) {
    message *next = m->next;
    message_forget(m);
    m = next;
  }
  fragment_free(process->exit_fragment);
  heap_free_all(&s->cache, &process->heap);
  id_set_free(&process->links);
  id_set_free(&process->handles);
  id_list_free(&process->monitors);
  id_list_free(&process->watchers);
  stack_release((char *)process, (int)process->deep);
}

/* --- Switching ---------------------------------------------------------------- */

GLEAM_NORETURN static void process_die(gleam_process *self);
static void set_exit_reason(gleam_process *process, gleam_value reason);
GLEAM_NORETURN static void exit_from_signal(gleam_process *self);

/* After a switch on `s`'s thread: releases the process switched away from,
 * and frees one that exited. */
static void switch_done(scheduler *s) {
  gleam_process *previous = s->previous;
  if (previous != NULL) {
    s->previous = NULL;
    __atomic_store_n(&previous->on_cpu, 0, __ATOMIC_RELEASE);
  }
  gleam_process *zombie = s->zombie;
  if (zombie != NULL) {
    s->zombie = NULL;
    process_free(s, zombie);
  }
  __atomic_store_n(&s->seen_epoch, __atomic_load_n(&close_epoch, __ATOMIC_ACQUIRE),
                   __ATOMIC_RELEASE);
}

/* Runs in a process each time it continues after a switch. */
static void after_switch(void) {
  gleam_process *self = this_process();
  switch_done(self->scheduler);
  if (__atomic_load_n(&self->exiting, __ATOMIC_ACQUIRE)) {
    exit_from_signal(self);
  }
}

/* Prepares `s`'s thread to run `next` (taken from a run queue, not on any
 * thread's CPU). */
static void switch_prepare(scheduler *s, gleam_process *next) {
  __atomic_store_n(&next->on_cpu, 1, __ATOMIC_RELAXED);
  next->scheduler = s;
  __atomic_store_n(&next->state, PROCESS_RUNNING, __ATOMIC_RELAXED);
  __atomic_store_n(&next->stack_limit, next->own_limit, __ATOMIC_RELAXED);
  __atomic_store_n(&s->running, next, __ATOMIC_RELAXED);
  __atomic_add_fetch(&s->switches, 1, __ATOMIC_RELEASE);
}

GLEAM_NORETURN static void deadlock(void);

/* `self`, running on `s`, is waiting, runnable (in a queue) or exited:
 * runs another process, or `s`'s idle loop. Returns when `self` runs again
 * (on any scheduler), never if it exited. */
static void schedule_away(gleam_process *self) {
  scheduler *s = self->scheduler;
#if !PROCESSES_SUPPORTED
  /* The only process: it waits here. */
  for (;;) {
    timers_fire(s);
    if (queue_pop(s) == self) {
      __atomic_store_n(&self->state, PROCESS_RUNNING, __ATOMIC_RELAXED);
      after_switch();
      return;
    }
    uint64_t deadline = __atomic_load_n(&s->next_deadline, __ATOMIC_RELAXED);
    if (io_active()) {
      io_poll(s, milliseconds_until(deadline));
    } else if (deadline != UINT64_MAX) {
      uint64_t now = now_nanoseconds();
      if (deadline > now) {
        uint64_t wait = deadline - now;
        struct timespec duration = {(time_t)(wait / 1000000000u), (long)(wait % 1000000000u)};
        while (nanosleep(&duration, &duration) != 0 && errno == EINTR) {
        }
      }
    } else {
      deadlock();
    }
  }
#endif
  timers_fire(s);
  io_maybe_poll(s);
  if (__atomic_load_n(&closes_pending, __ATOMIC_RELAXED) != 0) {
    closes_flush();
  }
  gleam_process *next = queue_pop(s);
  if (next == self) {
    __atomic_store_n(&self->state, PROCESS_RUNNING, __ATOMIC_RELAXED);
    return;
  }
  s->previous = self;
  if (next != NULL && __atomic_load_n(&next->on_cpu, __ATOMIC_ACQUIRE) == 0) {
    switch_prepare(s, next);
    gleam_rt_context_switch(&self->sp, next->sp);
  } else {
    if (next != NULL) {
      /* Still being switched away from on another thread: the idle loop
       * waits for that (here, this thread would hold `self`, which that
       * thread may wait for). */
      spin_lock(&s->queue_lock);
      gleam_process *displaced = s->runnext;
      s->runnext = next;
      if (displaced != NULL) {
        queue_append_locked(s, displaced);
      }
      __atomic_store_n(&s->length, s->length + 1, __ATOMIC_RELAXED);
      spin_unlock(&s->queue_lock);
    }
    __atomic_store_n(&s->running, NULL, __ATOMIC_RELAXED);
    __atomic_add_fetch(&s->switches, 1, __ATOMIC_RELEASE);
    gleam_rt_context_switch(&self->sp, s->idle_sp);
  }
  after_switch();
}

static void yield(gleam_process *self) {
  __atomic_store_n(&self->state, PROCESS_RUNNABLE, __ATOMIC_RELAXED);
  make_runnable(self->scheduler, self, 0);
  schedule_away(self);
}

GLEAM_NORETURN static void deadlock(void) {
  fflush(stdout);
  fputs("error: deadlock\n", stderr);
  fputs("message: Every process is waiting for a message, with no timer running and no I/O\n"
        "pending.\n",
        stderr);
  exit(1);
}

#if PROCESSES_SUPPORTED

/* Wakes a parked scheduler to look for work, unless one already is. */
static void notify_idle(void) {
  __atomic_thread_fence(__ATOMIC_SEQ_CST);
  if (__atomic_load_n(&idle_count, __ATOMIC_RELAXED) == 0 ||
      __atomic_load_n(&spinning_count, __ATOMIC_RELAXED) != 0) {
    return;
  }
  pthread_mutex_lock(&idle_lock);
  if (parked != NULL) {
    scheduler *woken = parked;
    parked = woken->next_parked;
    woken->next_parked = NULL;
    woken->notified = 1;
    __atomic_add_fetch(&spinning_count, 1, __ATOMIC_RELAXED);
    pthread_cond_signal(&woken->wake);
  } else if (poller_busy) {
    io_wake_poller();
  }
  pthread_mutex_unlock(&idle_lock);
}

static void cond_wait_until(pthread_cond_t *cond, uint64_t deadline) {
  if (deadline == UINT64_MAX) {
    pthread_cond_wait(cond, &idle_lock);
    return;
  }
#if defined(__APPLE__)
  uint64_t now = now_nanoseconds();
  uint64_t wait = deadline > now ? deadline - now : 0;
  struct timespec relative = {(time_t)(wait / 1000000000u), (long)(wait % 1000000000u)};
  pthread_cond_timedwait_relative_np(cond, &idle_lock, &relative);
#else
  struct timespec absolute = {(time_t)(deadline / 1000000000u), (long)(deadline % 1000000000u)};
  pthread_cond_timedwait(cond, &idle_lock, &absolute);
#endif
}

/* `s` found nothing to run: waits until there may be something (a process
 * made runnable, a timer of its due, I/O). */
static void park(scheduler *s) {
  pthread_mutex_lock(&idle_lock);
  if (s->spinning) {
    s->spinning = 0;
    __atomic_sub_fetch(&spinning_count, 1, __ATOMIC_RELAXED);
  }
  __atomic_add_fetch(&idle_count, 1, __ATOMIC_SEQ_CST);
  __atomic_thread_fence(__ATOMIC_SEQ_CST);
  if (work_anywhere()) {
    __atomic_sub_fetch(&idle_count, 1, __ATOMIC_RELAXED);
    pthread_mutex_unlock(&idle_lock);
    return;
  }
  uint64_t deadline = __atomic_load_n(&s->next_deadline, __ATOMIC_RELAXED);
  if (__atomic_load_n(&idle_count, __ATOMIC_RELAXED) ==
          __atomic_load_n(&schedulers_running, __ATOMIC_RELAXED) &&
      __atomic_load_n(&timers_pending, __ATOMIC_RELAXED) == 0 && !io_active()) {
    deadlock();
  }
  if (io_active() && !poller_busy) {
    poller_busy = 1;
    pthread_mutex_unlock(&idle_lock);
    io_poll(s, milliseconds_until(deadline));
    pthread_mutex_lock(&idle_lock);
    poller_busy = 0;
  } else if (deadline > now_nanoseconds()) {
    s->notified = 0;
    s->next_parked = parked;
    parked = s;
    cond_wait_until(&s->wake, deadline);
    if (s->notified) {
      s->spinning = 1;
    } else {
      /* Timed out (or woken spuriously): still on the parked list. */
      for (scheduler **at = &parked; *at != NULL; at = &(*at)->next_parked) {
        if (*at == s) {
          *at = s->next_parked;
          break;
        }
      }
      s->next_parked = NULL;
    }
  }
  __atomic_sub_fetch(&idle_count, 1, __ATOMIC_RELAXED);
  pthread_mutex_unlock(&idle_lock);
}

/* A process for idle `s` to run: its own, a stolen one, or one woken
 * meanwhile. */
static gleam_process *find_work(scheduler *s) {
  for (;;) {
    timers_fire(s);
    if (__atomic_load_n(&closes_pending, __ATOMIC_RELAXED) != 0) {
      closes_flush();
    }
    gleam_process *process = queue_pop(s);
    if (process == NULL && io_active()) {
      io_poll_now(s);
      process = queue_pop(s);
    }
    if (process == NULL) {
      process = steal(s);
    }
    if (process != NULL) {
      if (s->spinning) {
        s->spinning = 0;
        __atomic_sub_fetch(&spinning_count, 1, __ATOMIC_RELAXED);
        if (work_anywhere()) {
          notify_idle();
        }
      }
      return process;
    }
    park(s);
  }
}

/* A scheduler's idle loop, on its thread's own stack: runs processes, and
 * continues each time one switches to it. */
GLEAM_NORETURN static void scheduler_loop(scheduler *s) {
  for (;;) {
    switch_done(s);
    __atomic_store_n(&s->running, NULL, __ATOMIC_RELAXED);
    gleam_process *process = find_work(s);
    /* It may still be being switched away from on another thread. */
    while (__atomic_load_n(&process->on_cpu, __ATOMIC_ACQUIRE) != 0) {
      cpu_relax();
    }
    switch_prepare(s, process);
    gleam_rt_context_switch(&s->idle_sp, process->sp);
  }
}

static void *scheduler_thread(void *argument) { scheduler_loop((scheduler *)argument); }

#else

static void notify_idle(void) {}

#endif

/* --- Preemption ------------------------------------------------------------ */

/* A process running this long without a switch is preempted: another one
 * runs if there is one, and timers fire. */
#define PREEMPT_NANOSECONDS 10000000u

#if PROCESSES_SUPPORTED
static void *monitor_main(void *unused) {
  (void)unused;
  struct timespec period = {0, PREEMPT_NANOSECONDS};
  for (;;) {
    nanosleep(&period, NULL);
    uint32_t running = __atomic_load_n(&schedulers_running, __ATOMIC_ACQUIRE);
    for (uint32_t i = 0; i < running; i++) {
      scheduler *s = &schedulers[i];
      uint64_t switches = __atomic_load_n(&s->switches, __ATOMIC_ACQUIRE);
      gleam_process *process = __atomic_load_n(&s->running, __ATOMIC_RELAXED);
      if (switches == s->seen_switches && process != NULL) {
        /* A process that exited meanwhile is at worst a region reused by
         * another process, which then checks once for nothing. */
        __atomic_store_n(&process->stack_limit, UINTPTR_MAX, __ATOMIC_RELAXED);
        /* What waits in its queue meanwhile is for idle schedulers. */
        if (__atomic_load_n(&s->length, __ATOMIC_RELAXED) != 0) {
          notify_idle();
        }
      }
      s->seen_switches = switches;
    }
    if (__atomic_load_n(&closes_pending, __ATOMIC_RELAXED) != 0) {
      closes_flush();
    }
  }
  return NULL;
}

static pthread_t thread_start(void *(*run)(void *), void *argument, size_t stack) {
  pthread_t thread;
  pthread_attr_t attributes;
  pthread_attr_init(&attributes);
  pthread_attr_setdetachstate(&attributes, PTHREAD_CREATE_DETACHED);
  pthread_attr_setstacksize(&attributes, stack);
  if (pthread_create(&thread, &attributes, run, argument) != 0) {
    fputs("error: cannot start a thread\n", stderr);
    exit(1);
  }
  pthread_attr_destroy(&attributes);
  return thread;
}
#endif

static int threads_started;

/* Starts the other schedulers' threads and the monitor, at the first
 * spawn. */
static void threads_start(void) {
  threads_started = 1;
#if PROCESSES_SUPPORTED
  (void)thread_start(monitor_main, NULL, 64 * 1024);
  for (uint32_t i = 1; i < scheduler_count; i++) {
    __atomic_store_n(&schedulers_running, i + 1, __ATOMIC_RELEASE);
    (void)thread_start(scheduler_thread, &schedulers[i], 256 * 1024);
  }
#endif
}

GLEAM_RT_PRESERVE_ALL void gleam_rt_stack_check(void) {
  gleam_process *self = this_process();
  uintptr_t sp = (uintptr_t)__builtin_frame_address(0);
  if (__atomic_load_n(&self->stack_limit, __ATOMIC_RELAXED) != self->own_limit) {
    /* Preempted, or signalled. */
    __atomic_store_n(&self->stack_limit, self->own_limit, __ATOMIC_RELAXED);
    if (sp > self->own_limit) {
      if (__atomic_load_n(&self->exiting, __ATOMIC_ACQUIRE)) {
        exit_from_signal(self);
      }
      scheduler *s = self->scheduler;
      timers_fire(s);
      io_maybe_poll(s);
      if (__atomic_load_n(&s->length, __ATOMIC_RELAXED) != 0) {
        yield(self);
      }
      return;
    }
  }
  if (sp > self->stack_floor && !self->deep) {
    /* Deeper than STACK_SHALLOW for the first time. */
    self->deep = 1;
    self->own_limit = self->stack_floor;
    __atomic_store_n(&self->stack_limit, self->own_limit, __ATOMIC_RELAXED);
    return;
  }
  stack_overflow();
}

/* --- Messages ---------------------------------------------------------------- */

/* Appends `m` to `process`'s inbox, `process` locked: returns whether to
 * wake it (made RUNNABLE, to be put in a run queue once unlocked). */
static int inbox_append_locked(gleam_process *process, message *m) {
  *process->inbox_last = m;
  process->inbox_last = &m->next;
  if (process->state == PROCESS_WAITING && process->wake_on_message) {
    __atomic_store_n(&process->state, PROCESS_RUNNABLE, __ATOMIC_RELAXED);
    return 1;
  }
  return 0;
}

/* Delivers a message whose value is in `fragment` to the process `id`,
 * waking it into `s`'s run queue (`next`: to run next). Returns 0 if there
 * is no such process; the fragment is then the caller's. */
static int deliver_fragment(scheduler *s, uint64_t id, unsigned kind, uint64_t key,
                            gleam_value value, chunk *fragment, int next) {
  message *m = message_new(kind, key, value, fragment);
  gleam_process *process = process_lock(id);
  if (process == NULL) {
    free(m);
    return 0;
  }
  int wake = inbox_append_locked(process, m);
  process_unlock(process);
  if (wake) {
    make_runnable(s, process, next);
  }
  return 1;
}

/* Delivers `value` (owned, in the running process's heap) to `self`. */
static void deliver_self(gleam_process *self, unsigned kind, uint64_t key, gleam_value value) {
  message *m = message_new(kind, key, value, NULL);
  self_lock(self);
  (void)inbox_append_locked(self, m);
  process_unlock(self);
}

/* Delivers a copy of `value` (borrowed, from the running process's heap)
 * to the process `id`. Returns 0 if there is no such process. */
static int deliver_copy(gleam_process *self, uint64_t id, unsigned kind, uint64_t key,
                        gleam_value value) {
  chunk *fragment;
  gleam_value copy = copy_to_fragment(&fragment, value);
  if (!deliver_fragment(self->scheduler, id, kind, key, copy, fragment, 1)) {
    fragment_free(fragment);
    return 0;
  }
  return 1;
}

/* The registered names: (name, process) pairs, under names_lock (taken
 * before a slot's lock, never after). */
typedef struct {
  uint64_t name; /* a reference's id */
  uint64_t process;
} registration;

static spinlock names_lock = SPINLOCK_INIT;
static registration *registrations;
static size_t registration_count;
static size_t registration_capacity;

static int registration_find_locked(uint64_t name, size_t *index) {
  for (size_t i = 0; i < registration_count; i++) {
    if (registrations[i].name == name) {
      *index = i;
      return 1;
    }
  }
  return 0;
}

/* The process registered under `name`, or 0. */
static uint64_t name_lookup(uint64_t name) {
  size_t index;
  spin_lock(&names_lock);
  uint64_t id = registration_find_locked(name, &index) ? registrations[index].process : 0;
  spin_unlock(&names_lock);
  return id;
}

/* The id of the process a destination (borrowed: a Pid, or a name) names,
 * or 0 if it names none. */
static uint64_t destination_id(gleam_value destination) {
  if (gleam_id_which(destination) == GLEAM_ID_PID) {
    return gleam_id_value(destination);
  }
  return name_lookup(gleam_id_value(destination));
}

int gleam_rt_send(gleam_value destination, uint64_t tag, gleam_value value) {
  gleam_process *self = this_process();
  uint64_t id = destination_id(destination);
  if (id == self->id) {
    deliver_self(self, GLEAM_MESSAGE_SUBJECT, tag, value);
    return 1;
  }
  int sent = id != 0 && deliver_copy(self, id, GLEAM_MESSAGE_SUBJECT, tag, value);
  gleam_drop(value);
  return sent;
}

/* Waits (for `what`, and until `deadline` if not 0) until woken: returns
 * when the process runs again, which may be early. */
static void wait_once(gleam_process *self, uint64_t deadline, int what, int *timer_set) {
  if (deadline != 0 && !*timer_set) {
    timer t = {0};
    t.deadline = deadline;
    t.process = self->id;
    t.wait = __atomic_load_n(&self->wait, __ATOMIC_RELAXED);
    timer_add(self->scheduler, t);
    *timer_set = 1;
  }
  self_lock(self);
  if (self->exiting) {
    /* Signalled before it could wait. */
    process_unlock(self);
    exit_from_signal(self);
  }
  int ready = (what == WAIT_MESSAGE && self->inbox != NULL) ||
              (what == WAIT_IO && self->io_ready) || (what == WAIT_JOB && self->job_done);
  if (ready) {
    process_unlock(self);
    return;
  }
  __atomic_store_n(&self->state, PROCESS_WAITING, __ATOMIC_RELAXED);
  self->wake_on_message = what == WAIT_MESSAGE;
  process_unlock(self);
  schedule_away(self);
}

/* Moves `self`'s inbox to the end of its messages: 0 if it was empty. */
static int inbox_take(gleam_process *self) {
  self_lock(self);
  message *inbox = self->inbox;
  if (inbox != NULL) {
    *self->last = inbox;
    self->last = self->inbox_last;
    self->inbox = NULL;
    self->inbox_last = &self->inbox;
  }
  process_unlock(self);
  return inbox != NULL;
}

/* The value of a message taken (owned, in the running process's heap). */
static gleam_value message_open(gleam_process *self, message *m) {
  gleam_value value = m->value;
  if (m->fragment != NULL) {
    value = copy_to_heap(&self->heap, value);
    fragment_free(m->fragment);
  }
  free(m);
  return value;
}

/* The end of a wait: its timer, if any, is stale now. */
static void wait_done(gleam_process *self) {
  __atomic_add_fetch(&self->wait, 1, __ATOMIC_RELAXED);
}

int gleam_rt_receive(int (*match)(void *context, unsigned kind, uint64_t key), void *context,
                     int64_t timeout, unsigned *kind, uint64_t *key, gleam_value *result) {
  gleam_process *self = this_process();
  message **at = &self->messages;
  uint64_t deadline = timeout > 0 ? deadline_after(timeout) : 0;
  int timer_set = 0;
  int found = 0;
  for (;;) {
    for (; *at != NULL; at = &(*at)->next) {
      message *m = *at;
      if (match(context, m->kind, m->key)) {
        *at = m->next;
        if (self->last == &m->next) {
          self->last = at;
        }
        *kind = m->kind;
        *key = m->key;
        *result = message_open(self, m);
        found = 1;
        break;
      }
    }
    if (found || inbox_take(self)) {
      if (found) {
        break;
      }
      continue;
    }
    if (timeout == 0 || (timeout > 0 && now_nanoseconds() >= deadline)) {
      break;
    }
    wait_once(self, deadline, WAIT_MESSAGE, &timer_set);
  }
  wait_done(self);
  return found;
}

void gleam_rt_flush_messages(void) {
  gleam_process *self = this_process();
  if (__atomic_load_n(&self->state, __ATOMIC_RELAXED) != PROCESS_EXITED) {
    (void)inbox_take(self);
  }
  message *m = self->messages;
  while (m != NULL) {
    message *next = m->next;
    message_discard(m);
    m = next;
  }
  self->messages = NULL;
  self->last = &self->messages;
}

void gleam_rt_sleep(int64_t milliseconds) {
  gleam_process *self = this_process();
  if (milliseconds == 0) {
    if (__atomic_load_n(&self->scheduler->length, __ATOMIC_RELAXED) != 0) {
      yield(self);
    }
    return;
  }
  uint64_t deadline = milliseconds > 0 ? deadline_after(milliseconds) : 0;
  int timer_set = 0;
  while (deadline == 0 || now_nanoseconds() < deadline) {
    wait_once(self, deadline, WAIT_SLEEP, &timer_set);
  }
  wait_done(self);
}

/* --- Timers: send_after ------------------------------------------------------ */

gleam_value gleam_rt_send_after(gleam_value destination, uint64_t tag, int64_t delay,
                                gleam_value value) {
  gleam_process *self = this_process();
  gleam_value reference = gleam_rt_make_reference();
  timer t = {0};
  t.deadline = deadline_after(delay < 0 ? 0 : delay);
  t.reference = gleam_id_value(reference);
  t.tag = tag;
  t.destination = gleam_id_value(destination);
  t.to_name = gleam_id_which(destination) != GLEAM_ID_PID;
  t.message = copy_to_fragment(&t.fragment, value);
  gleam_drop(value);
  timer_add(self->scheduler, t);
  return reference;
}

int64_t gleam_rt_cancel_timer(gleam_value reference) {
  uint64_t id = gleam_id_value(reference);
  uint32_t count = threads_started ? scheduler_count : 1;
  for (uint32_t i = 0; i < count; i++) {
    scheduler *s = &schedulers[i];
    spin_lock(&s->timer_lock);
    for (size_t j = 0; j < s->timer_count; j++) {
      if (s->timers[j].reference == id) {
        timer t = timer_remove_at_locked(s, j);
        spin_unlock(&s->timer_lock);
        fragment_free(t.fragment);
        uint64_t now = now_nanoseconds();
        return t.deadline <= now ? 0 : (int64_t)((t.deadline - now + 999999u) / 1000000u);
      }
    }
    spin_unlock(&s->timer_lock);
  }
  return -1;
}

/* --- Names ----------------------------------------------------------------- */

int gleam_rt_register(gleam_value name, gleam_value pid) {
  size_t index;
  uint64_t id = gleam_id_value(name);
  int registered = 0;
  spin_lock(&names_lock);
  if (!registration_find_locked(id, &index)) {
    gleam_process *process = process_lock(gleam_id_value(pid));
    if (process != NULL && process->name == 0 && !process->exiting) {
      if (registration_count == registration_capacity) {
        registration_capacity = registration_capacity == 0 ? 8 : 2 * registration_capacity;
        registrations =
            (registration *)realloc(registrations, registration_capacity * sizeof(registration));
        if (registrations == NULL) {
          out_of_memory();
        }
      }
      registrations[registration_count++] = (registration){id, process->id};
      process->name = id;
      registered = 1;
    }
    if (process != NULL) {
      process_unlock(process);
    }
  }
  spin_unlock(&names_lock);
  return registered;
}

/* Unregisters `name` (only if registered to `owner`, unless that is 0). */
static int unregister_id(uint64_t name, uint64_t owner) {
  size_t index;
  int found = 0;
  spin_lock(&names_lock);
  if (registration_find_locked(name, &index) &&
      (owner == 0 || registrations[index].process == owner)) {
    gleam_process *process = process_lock(registrations[index].process);
    if (process != NULL) {
      process->name = 0;
      process_unlock(process);
    }
    registrations[index] = registrations[--registration_count];
    found = 1;
  }
  spin_unlock(&names_lock);
  return found;
}

int gleam_rt_unregister(gleam_value name) { return unregister_id(gleam_id_value(name), 0); }

gleam_value gleam_rt_whereis(gleam_value name) {
  uint64_t id = name_lookup(gleam_id_value(name));
  return id == 0 ? 0 : pid_new(id);
}

/* --- Exit signals, links and monitors --------------------------------------- */

/* ExitMessage(pid, reason) (owned; reason borrowed). */
static gleam_value exit_message_new(uint64_t from, gleam_value reason) {
  gleam_value value = gleam_object_new(0, 2);
  gleam_set_field(value, 0, pid_new(from));
  gleam_set_field(value, 1, gleam_dup(reason));
  return value;
}

/* Down(monitor, pid, reason) (owned; reason borrowed). */
static gleam_value down_new(uint64_t monitor, uint64_t from, gleam_value reason) {
  gleam_value value = gleam_object_new(0, 3);
  gleam_set_field(value, 0, id_new(GLEAM_ID_REFERENCE, monitor));
  gleam_set_field(value, 1, pid_new(from));
  gleam_set_field(value, 2, gleam_dup(reason));
  return value;
}

/* An exit signal to `target` (locked, not the running process): `exit`,
 * an ExitMessage in `fragment`, or a kill (`kill`, `exit` 0), which always
 * ends it, with reason Killed. A process trapping exits gets the
 * ExitMessage; others ignore Normal, and exit with any other reason when
 * they next run. Sets `*used` if it keeps the fragment; returns whether to
 * wake the target (made RUNNABLE). */
static int signal_locked(gleam_process *target, gleam_value exit, chunk *fragment, int kill,
                         int *used) {
  if (!kill && target->trap_exits) {
    *used = 1;
    return inbox_append_locked(target, message_new(GLEAM_MESSAGE_EXIT, 0, exit, fragment));
  }
  gleam_value reason = kill ? REASON_KILLED : gleam_field(exit, 1);
  if ((!kill && reason == REASON_NORMAL) || target->exiting) {
    return 0;
  }
  target->exit_signal = reason;
  if (!kill) {
    target->exit_fragment = fragment;
    *used = 1;
  }
  __atomic_store_n(&target->exiting, 1, __ATOMIC_RELEASE);
  /* If it is running, it checks at its next stack check. */
  __atomic_store_n(&target->stack_limit, UINTPTR_MAX, __ATOMIC_RELAXED);
  if (target->state == PROCESS_WAITING) {
    __atomic_store_n(&target->state, PROCESS_RUNNABLE, __ATOMIC_RELAXED);
    return 1;
  }
  return 0;
}

/* `self` exits now, with the reason of the exit signal that ended it. */
GLEAM_NORETURN static void exit_from_signal(gleam_process *self) {
  self_lock(self);
  gleam_value reason = self->exit_signal;
  chunk *fragment = self->exit_fragment;
  self->exit_fragment = NULL;
  process_unlock(self);
  if (fragment != NULL) {
    reason = copy_to_heap(&self->heap, reason);
    fragment_free(fragment);
  }
  set_exit_reason(self, reason);
  process_die(self);
}

/* An exit signal from `self` with `reason` (borrowed) to `id`, or a kill. */
static void exit_signal(gleam_process *self, uint64_t id, gleam_value reason, int kill) {
  if (id == self->id) {
    if (!kill && self->trap_exits) {
      deliver_self(self, GLEAM_MESSAGE_EXIT, 0, exit_message_new(id, reason));
      return;
    }
    if (!kill && reason == REASON_NORMAL) {
      return;
    }
    set_exit_reason(self, kill ? REASON_KILLED : gleam_dup(reason));
    process_die(self);
  }
  chunk *fragment = NULL;
  gleam_value exit = 0;
  if (!kill) {
    gleam_value local = exit_message_new(self->id, reason);
    exit = copy_to_fragment(&fragment, local);
    gleam_drop(local);
  }
  int used = 0;
  gleam_process *target = process_lock(id);
  if (target != NULL) {
    int wake = signal_locked(target, exit, fragment, kill, &used);
    process_unlock(target);
    if (wake) {
      make_runnable(self->scheduler, target, 0);
    }
  }
  if (!used) {
    fragment_free(fragment);
  }
}

void gleam_rt_exit(gleam_value pid, gleam_value reason) {
  gleam_process *self = this_process();
  exit_signal(self, gleam_id_value(pid), reason, 0);
}

void gleam_rt_kill(gleam_value pid) {
  gleam_process *self = this_process();
  exit_signal(self, gleam_id_value(pid), REASON_KILLED, 1);
}

void gleam_rt_exit_self(gleam_value reason) {
  gleam_process *self = this_process();
  if (self->is_main && reason == REASON_NORMAL) {
    fflush(stdout);
    exit(0);
  }
  set_exit_reason(self, gleam_dup(reason));
  process_die(self);
}

void gleam_rt_trap_exits(int trap) {
  gleam_process *self = this_process();
  self_lock(self);
  self->trap_exits = (uint32_t)(trap != 0);
  process_unlock(self);
}

int gleam_rt_is_alive(gleam_value pid) {
  gleam_process *process = process_lock(gleam_id_value(pid));
  if (process == NULL) {
    return 0;
  }
  int alive = !process->exiting;
  process_unlock(process);
  return alive;
}

gleam_value gleam_rt_self(void) { return pid_new(this_process()->id); }

int gleam_rt_link(gleam_value pid) {
  gleam_process *self = this_process();
  uint64_t id = gleam_id_value(pid);
  if (id == self->id) {
    return 1;
  }
  /* Its side first: if the other process exits before it has the link, the
   * link is taken back; after, its exit finds it. */
  self_lock(self);
  id_set_add(&self->links, id);
  process_unlock(self);
  gleam_process *process = process_lock(id);
  if (process == NULL) {
    self_lock(self);
    id_set_remove(&self->links, id);
    process_unlock(self);
    return 0;
  }
  id_set_add(&process->links, self->id);
  process_unlock(process);
  return 1;
}

void gleam_rt_unlink(gleam_value pid) {
  gleam_process *self = this_process();
  uint64_t id = gleam_id_value(pid);
  self_lock(self);
  id_set_remove(&self->links, id);
  process_unlock(self);
  gleam_process *process = process_lock(id);
  if (process != NULL) {
    id_set_remove(&process->links, self->id);
    process_unlock(process);
  }
}

gleam_value gleam_rt_monitor(gleam_value pid) {
  gleam_process *self = this_process();
  gleam_value reference = gleam_rt_make_reference();
  uint64_t monitor = gleam_id_value(reference);
  uint64_t id = gleam_id_value(pid);
  self_lock(self);
  id_list_push(&self->monitors, monitor);
  id_list_push(&self->monitors, id);
  if (id == self->id) {
    /* Its Down never comes. */
    id_list_push(&self->watchers, monitor);
    id_list_push(&self->watchers, id);
    process_unlock(self);
    return reference;
  }
  process_unlock(self);
  gleam_process *process = process_lock(id);
  if (process != NULL) {
    id_list_push(&process->watchers, monitor);
    id_list_push(&process->watchers, self->id);
    process_unlock(process);
    return reference;
  }
  self_lock(self);
  (void)pair_remove(&self->monitors, monitor);
  process_unlock(self);
  gleam_value reason = reason_abnormal("not alive");
  deliver_self(self, GLEAM_MESSAGE_DOWN, monitor, down_new(monitor, id, reason));
  gleam_drop(reason);
  return reference;
}

/* Removes the Down messages of `monitor` from a list of messages. */
static void remove_downs(message **list, message ***last, uint64_t monitor) {
  for (message **at = list; *at != NULL;) {
    message *m = *at;
    if (m->kind == GLEAM_MESSAGE_DOWN && m->key == monitor) {
      *at = m->next;
      if (*last == &m->next) {
        *last = at;
      }
      message_discard(m);
    } else {
      at = &m->next;
    }
  }
}

void gleam_rt_demonitor(gleam_value monitor) {
  gleam_process *self = this_process();
  uint64_t reference = gleam_id_value(monitor);
  self_lock(self);
  uint64_t target = pair_remove(&self->monitors, reference);
  if (target == self->id) {
    (void)pair_remove(&self->watchers, reference);
    target = 0;
  }
  /* Its Down message, if it came, goes too. */
  remove_downs(&self->inbox, &self->inbox_last, reference);
  process_unlock(self);
  remove_downs(&self->messages, &self->last, reference);
  gleam_process *process = target == 0 ? NULL : process_lock(target);
  if (process != NULL) {
    (void)pair_remove(&process->watchers, reference);
    process_unlock(process);
  }
}

/* --- Spawning and exiting --------------------------------------------------- */

static int check_leaks;
static int leaks_found; /* atomic */

/* `self` (running) exits with `reason` (borrowed): takes it out of the
 * table, unregisters its name and signals its links and monitors. */
static void process_finish(gleam_process *self, gleam_value reason) {
  self_lock(self);
  __atomic_store_n(&self->state, PROCESS_EXITED, __ATOMIC_RELAXED);
  table_remove_locked(self);
  id_set links = self->links;
  id_list monitors = self->monitors;
  id_list watchers = self->watchers;
  self->links = (id_set){NULL, 0, 0, 0};
  self->monitors = (id_list){NULL, 0, 0};
  self->watchers = (id_list){NULL, 0, 0};
  uint64_t name = self->name;
  /* No message comes now. */
  if (self->inbox != NULL) {
    *self->last = self->inbox;
    self->last = self->inbox_last;
    self->inbox = NULL;
    self->inbox_last = &self->inbox;
  }
  process_unlock(self);
  slot_free(id_slot(self->id));
  io_forget(self);
  handles_close(self);
  if (name != 0) {
    (void)unregister_id(name, self->id);
  }
  scheduler *s = self->scheduler;
  for (size_t i = 0; i < monitors.length; i += 2) {
    gleam_process *target = process_lock(monitors.items[i + 1]);
    if (target != NULL) {
      (void)pair_remove(&target->watchers, monitors.items[i]);
      process_unlock(target);
    }
  }
  for (size_t i = 0; i < watchers.length; i += 2) {
    uint64_t monitor = watchers.items[i];
    chunk *fragment;
    gleam_value down = down_new(monitor, self->id, reason);
    gleam_value copy = copy_to_fragment(&fragment, down);
    gleam_drop(down);
    gleam_process *watcher = process_lock(watchers.items[i + 1]);
    int used = 0, wake = 0;
    if (watcher != NULL) {
      /* Unless it demonitored meanwhile. */
      if (pair_remove(&watcher->monitors, monitor) != 0) {
        used = 1;
        wake = inbox_append_locked(watcher,
                                   message_new(GLEAM_MESSAGE_DOWN, monitor, copy, fragment));
      }
      process_unlock(watcher);
    }
    if (wake) {
      make_runnable(s, watcher, 0);
    }
    if (!used) {
      fragment_free(fragment);
    }
  }
  while (links.count != 0) {
    uint64_t id = id_set_pop(&links);
    chunk *fragment;
    gleam_value exit = exit_message_new(self->id, reason);
    gleam_value copy = copy_to_fragment(&fragment, exit);
    gleam_drop(exit);
    gleam_process *linked = process_lock(id);
    int used = 0, wake = 0;
    if (linked != NULL) {
      /* Unless it unlinked meanwhile. */
      if (id_set_remove(&linked->links, self->id)) {
        wake = signal_locked(linked, copy, fragment, 0, &used);
      }
      process_unlock(linked);
    }
    if (wake) {
      make_runnable(s, linked, 0);
    }
    if (!used) {
      fragment_free(fragment);
    }
  }
  id_set_free(&links);
  id_list_free(&monitors);
  id_list_free(&watchers);
}

/* Spawns a process running `function` (owned; GLEAM_NIL with `c_entry`),
 * linked to the running one if `link`, monitored by it with the monitor
 * `monitor` unless that is 0 (before it can run, and exit). */
static uint64_t spawn(gleam_value function, gleam_value (*c_entry)(void), int link,
                      uint64_t monitor) {
  if (!PROCESSES_SUPPORTED) {
    fflush(stdout);
    fputs("error: processes are not supported on this platform yet\n", stderr);
    exit(1);
  }
  gleam_process *self = this_process();
  gleam_process *process = process_new();
  process->entry = copy_to_heap(&process->heap, function);
  process->c_entry = c_entry;
  gleam_drop(function);
  table_add(process);
  if (link) {
    self_lock(self);
    id_set_add(&self->links, process->id);
    process_unlock(self);
    self_lock(process);
    id_set_add(&process->links, self->id);
    process_unlock(process);
  }
  if (monitor != 0) {
    self_lock(self);
    id_list_push(&self->monitors, monitor);
    id_list_push(&self->monitors, process->id);
    process_unlock(self);
    self_lock(process);
    id_list_push(&process->watchers, monitor);
    id_list_push(&process->watchers, self->id);
    process_unlock(process);
  }
  if (!threads_started) {
    threads_start();
  }
  make_runnable(self->scheduler, process, 0);
  return process->id;
}

gleam_value gleam_rt_spawn(gleam_value function, int link) {
  return pid_new(spawn(function, NULL, link, 0));
}

/* The current process exits with `reason` (owned, in its heap): signals
 * its links and monitors, then lets the next process run. */
GLEAM_NORETURN static void process_exit(gleam_value reason, int normal) {
  gleam_process *self = this_process();
  self->panic_handler = NULL;
  self->top_handler = NULL;
  process_finish(self, reason);
  gleam_drop(reason);
  if (check_leaks && normal && !self->panic_caught) {
    gleam_rt_flush_messages();
    if (self->heap.live != 0) {
      char pid[64];
      pid_format(self->id, pid, sizeof pid);
      fflush(stdout);
      fprintf(stderr, "gleam_rt: %lld objects leaked by process %s\n",
              (long long)self->heap.live, pid);
      __atomic_store_n(&leaks_found, 1, __ATOMIC_RELAXED);
    }
  }
  self->scheduler->zombie = self;
  schedule_away(self);
  abort(); /* unreachable: nothing switches to an exited process */
}

/* Writes an exit reason (borrowed) to stderr. */
static void reason_print(gleam_value reason) {
  if (reason == REASON_NORMAL) {
    fputs("Normal", stderr);
  } else if (reason == REASON_KILLED) {
    fputs("Killed", stderr);
  } else {
    gleam_value text = gleam_field(reason, 0);
    fputs("Abnormal(", stderr);
    fwrite(gleam_string_data(text), 1, gleam_string_length(text), stderr);
    fputs(")", stderr);
  }
}

/* `self` (the current process) ends with its `exit_reason`, after an exit
 * signal: a spawned process exits, the main process stops the program (or
 * the `gleam_rt_catch_panic` it runs in returns). */
GLEAM_NORETURN static void process_die(gleam_process *self) {
  if (!self->is_main) {
    longjmp(*self->top_handler, 1);
  }
  fflush(stdout);
  fputs("error: exit\n", stderr);
  fputs("message: The main process got an exit signal: ", stderr);
  reason_print(self->exit_reason);
  fputc('\n', stderr);
  if (self->panic_handler != NULL) {
    /* It goes on: the signal is spent. */
    self_lock(self);
    __atomic_store_n(&self->exiting, 0, __ATOMIC_RELAXED);
    process_unlock(self);
    longjmp(*self->panic_handler, 1);
  }
  exit(1);
}

/* --- Panics in processes ---------------------------------------------------- */

/* The exit reason of a panic: Abnormal(message). */
static gleam_value panic_reason(gleam_value message) {
  gleam_value reason = gleam_object_new(2, 1);
  gleam_set_field(reason, 0, message);
  return reason;
}

/* Writes the panicking process to stderr, if it is not the main one. */
static void report_process(void) {
  gleam_process *self = this_process();
  if (!self->is_main) {
    char pid[64];
    pid_format(self->id, pid, sizeof pid);
    fprintf(stderr, "process: %s\n", pid);
  }
}

/* Sets the exit reason of `process` (in its heap), dropping the one it had
 * (if any). */
static void set_exit_reason(gleam_process *process, gleam_value reason) {
  if (process->exit_reason != 0) {
    gleam_drop(process->exit_reason);
  }
  process->exit_reason = reason;
}

static void process_panicked(gleam_value reason) { set_exit_reason(this_process(), reason); }

/* A panic handler of `gleam_rt_catch_panic` caught a panic: returns its
 * reason (owned). */
static gleam_value process_panic_caught(void) {
  gleam_process *self = this_process();
  self->panic_caught = 1;
  gleam_value reason = self->exit_reason;
  self->exit_reason = 0;
  return reason == 0 ? reason_abnormal("panic") : reason;
}

int gleam_rt_catch_panic_closure(gleam_value closure, gleam_value *result) {
  jmp_buf handler;
  jmp_buf *volatile outer = running_panic_handler;
  if (setjmp(handler) != 0) {
    running_panic_handler = outer;
    *result = process_panic_caught();
    return 0;
  }
  running_panic_handler = &handler;
  gleam_value value = gleam_rt_call0(closure);
  running_panic_handler = outer;
  *result = value;
  return 1;
}

/* Whether a message is the Down message of the monitor `context` points to. */
static int match_down(void *context, unsigned kind, uint64_t key) {
  return kind == GLEAM_MESSAGE_DOWN && key == *(uint64_t *)context;
}

int gleam_rt_run_in_process(gleam_value (*run)(void)) {
  if (!PROCESSES_SUPPORTED) {
    gleam_value result;
    if (gleam_rt_catch_panic(run, &result)) {
      gleam_drop(result);
      return 1;
    }
    return 0;
  }
  gleam_value monitor = gleam_rt_make_reference();
  uint64_t reference = gleam_id_value(monitor);
  gleam_value pid = pid_new(spawn(GLEAM_NIL, run, 0, reference));
  unsigned kind;
  uint64_t key;
  gleam_value down;
  (void)gleam_rt_receive(match_down, &reference, -1, &kind, &key, &down);
  int normal = gleam_field(down, 2) == REASON_NORMAL;
  gleam_drop(down);
  gleam_drop(monitor);
  gleam_drop(pid);
  return normal;
}

/* --- Start ------------------------------------------------------------------- */

GLEAM_NORETURN static void process_entry(void) {
  jmp_buf top;
  if (setjmp(top) != 0) {
    gleam_process *self = this_process();
    gleam_value reason = self->exit_reason;
    self->exit_reason = 0;
    process_exit(reason, 0);
  }
  gleam_process *self = this_process();
  self->top_handler = &top;
  /* A panic in the main process stops the program. */
  self->panic_handler = self->is_main ? NULL : &top;
  after_switch();
  if (self->c_entry != NULL) {
    gleam_drop(self->c_entry());
  } else {
    gleam_value entry = self->entry;
    self->entry = 0;
    gleam_drop(gleam_rt_call0(entry));
  }
  process_exit(REASON_NORMAL, 1);
}

/* Whether the main process leaked objects, or a process did (reported
 * already), when GLEAM_RT_CHECK_LEAKS is 1. */
static int process_leaks(void) {
  if (!check_leaks) {
    return 0;
  }
  gleam_rt_flush_messages(); /* messages never received are not leaks */
  gleam_process *self = this_process();
  if (self->heap.live != 0 && !self->panic_caught) {
    fprintf(stderr, "gleam_rt: %lld objects leaked\n", (long long)self->heap.live);
    return 1;
  }
  return __atomic_load_n(&leaks_found, __ATOMIC_RELAXED);
}

/* The main process's entry: the program ends when it returns. */
static gleam_value main_entry(void) {
  gleam_main();
  fflush(stdout);
  exit(process_leaks() ? 3 : 0);
}

#define DEFAULT_PROCESS_STACK_BYTES ((size_t)8 * 1024 * 1024)

static void settings_init(void) {
  size_t bytes = DEFAULT_PROCESS_STACK_BYTES;
  const char *size = getenv("GLEAM_RT_STACK_SIZE");
  if (size != NULL) {
    unsigned long long requested = strtoull(size, NULL, 10);
    if (requested >= 4 * STACK_SLACK + BLOCK_BYTES) {
      bytes = (size_t)requested;
    }
  }
  /* A power of 2, so that a region can be aligned to its size. */
  process_stack_bytes = 1;
  while (process_stack_bytes < bytes) {
    process_stack_bytes *= 2;
  }
  const char *leaks = getenv("GLEAM_RT_CHECK_LEAKS");
  check_leaks = leaks != NULL && strcmp(leaks, "1") == 0;
  scheduler_count = 1;
#if PROCESSES_SUPPORTED
  long cores = sysconf(_SC_NPROCESSORS_ONLN);
  scheduler_count = cores > 0 ? (uint32_t)cores : 1;
  const char *count = getenv("GLEAM_RT_SCHEDULERS");
  if (count != NULL) {
    unsigned long requested = strtoul(count, NULL, 10);
    if (requested >= 1) {
      scheduler_count = (uint32_t)requested;
    }
  }
  if (scheduler_count > 1024) {
    scheduler_count = 1024;
  }
#endif
}

static void schedulers_init(void) {
  schedulers = (scheduler *)calloc(scheduler_count, sizeof(scheduler));
  if (schedulers == NULL) {
    out_of_memory();
  }
#if PROCESSES_SUPPORTED
  pthread_condattr_t attributes;
  pthread_condattr_init(&attributes);
#if !defined(__APPLE__)
  pthread_condattr_setclock(&attributes, CLOCK_MONOTONIC);
#endif
#endif
  for (uint32_t i = 0; i < scheduler_count; i++) {
    scheduler *s = &schedulers[i];
    s->index = i;
    s->next_deadline = UINT64_MAX;
#if PROCESSES_SUPPORTED
    pthread_cond_init(&s->wake, &attributes);
#endif
  }
#if PROCESSES_SUPPORTED
  pthread_condattr_destroy(&attributes);
#endif
  schedulers_running = 1;
}

#if PROCESSES_SUPPORTED

static void processes_main(void) {
  settings_init();
  gleam_rt_process_mask = ~(uintptr_t)(process_stack_bytes - 1);
  gleam_rt_process_base = 0;
  schedulers_init();
  gleam_process *main_process = process_new();
  main_process->is_main = 1;
  main_process->c_entry = main_entry;
  table_add(main_process);
  scheduler *s = &schedulers[0];
  make_runnable(s, main_process, 0);
  /* This thread is scheduler 0's. */
  scheduler_loop(s);
}

#else

/* Without processes, the main process's block is this, and it runs on the
 * main thread's stack. */
static gleam_process lone_process;

static void processes_main(void) {
  settings_init();
  schedulers_init();
  gleam_rt_process_mask = 0;
  gleam_rt_process_base = (uintptr_t)&lone_process;
  heap_init(&lone_process.heap);
  lone_process.last = &lone_process.messages;
  lone_process.inbox_last = &lone_process.inbox;
  lone_process.wait_fd = -1;
  lone_process.is_main = 1;
  lone_process.scheduler = &schedulers[0];
  lone_process.state = PROCESS_RUNNING;
  lone_process.deep = 1;
  lone_process.own_limit = main_stack_limit();
  lone_process.stack_limit = lone_process.own_limit;
  lone_process.stack_floor = lone_process.own_limit;
  table_add(&lone_process);
  (void)main_entry();
  exit(0);
}

#endif
