/* Processes: BEAM-style lightweight processes, each with its own heap and
 * stack, run by a scheduler on the program's thread. See "Processes" in
 * docs/native-backend.md and gleam_rt.h.
 *
 * Part of gleam_rt.c's translation unit (after gleam_rt_dict.c): it uses
 * the heaps, panics and object helpers defined there.
 *
 * - A process runs until it waits for a message, sleeps, exits, or is
 *   preempted at the stack check of a Gleam function's entry (the monitor
 *   thread lowers `gleam_rt_stack_limit` to the maximum when the same
 *   process has run for PREEMPT_NANOSECONDS).
 * - Each process allocates in its own heap and only references objects of
 *   its heap (or static ones): a message is copied into the receiver's
 *   heap. When a process exits, its heap is freed all at once.
 * - Pids, references and atoms are ID objects (gleam_rt.h).
 */
#include <errno.h>
#include <time.h>

#if !defined(_WIN32)
#include <sys/mman.h>
#endif

/* --- IDs: pids, references and atoms ------------------------------------ */

static gleam_value id_new(uint16_t which, uint64_t id) {
  gleam_header *header = gleam_object_alloc(GLEAM_KIND_ID, which, 0, sizeof(uint64_t));
  memcpy(header + 1, &id, sizeof(id));
  return gleam_from_pointer(header);
}

static uint64_t reference_counter;

gleam_value gleam_rt_make_reference(void) { return id_new(GLEAM_ID_REFERENCE, ++reference_counter); }

/* Atoms are static (immortal) ID objects, one per name, in a hash table
 * that only grows (like the BEAM's atom table). */
typedef struct {
  gleam_header header;
  uint64_t id;
  const char *name; /* NUL-terminated */
  uint64_t length;
} atom_object;

static atom_object **atom_table;
static size_t atom_capacity; /* a power of 2, or 0 */
static size_t atom_count;

static uint64_t atom_hash(const char *name, size_t length) {
  uint64_t h = 1469598103934665603u;
  for (size_t i = 0; i < length; i++) {
    h = (h ^ (unsigned char)name[i]) * 1099511628211u;
  }
  return h;
}

/* The slot of the atom `name`, or of the free slot it would take. */
static size_t atom_slot(const char *name, size_t length) {
  size_t mask = atom_capacity - 1;
  size_t i = (size_t)atom_hash(name, length) & mask;
  for (;;) {
    atom_object *atom = atom_table[i];
    if (atom == NULL ||
        (atom->length == length && memcmp(atom->name, name, length) == 0)) {
      return i;
    }
    i = (i + 1) & mask;
  }
}

static void atom_table_grow(void) {
  size_t old_capacity = atom_capacity;
  atom_object **old = atom_table;
  atom_capacity = old_capacity == 0 ? 256 : 2 * old_capacity;
  atom_table = (atom_object **)calloc(atom_capacity, sizeof(atom_object *));
  if (atom_table == NULL) {
    out_of_memory();
  }
  for (size_t i = 0; i < old_capacity; i++) {
    if (old[i] != NULL) {
      atom_table[atom_slot(old[i]->name, old[i]->length)] = old[i];
    }
  }
  free(old);
}

gleam_value gleam_rt_atom_existing(const char *name, size_t length) {
  if (atom_capacity == 0) {
    return 0;
  }
  atom_object *atom = atom_table[atom_slot(name, length)];
  return atom == NULL ? 0 : gleam_from_pointer(&atom->header);
}

gleam_value gleam_rt_atom(const char *name, size_t length) {
  gleam_value existing = gleam_rt_atom_existing(name, length);
  if (existing != 0) {
    return existing;
  }
  if (2 * (atom_count + 1) > atom_capacity) {
    atom_table_grow();
  }
  atom_object *atom = (atom_object *)malloc(sizeof(atom_object) + length + 1);
  if (atom == NULL) {
    out_of_memory();
  }
  char *copy = (char *)(atom + 1);
  memcpy(copy, name, length);
  copy[length] = '\0';
  atom->header = (gleam_header){0, GLEAM_ID_ATOM, GLEAM_KIND_ID, 0};
  atom->id = atom_count++;
  atom->name = copy;
  atom->length = length;
  atom_table[atom_slot(name, length)] = atom;
  return gleam_from_pointer(&atom->header);
}

const char *gleam_rt_atom_name(gleam_value atom, size_t *length) {
  const atom_object *object = (const atom_object *)(const void *)gleam_header_of(atom);
  *length = (size_t)object->length;
  return object->name;
}

/* An atom from a C string literal. */
static gleam_value atom_of(const char *name) { return gleam_rt_atom(name, strlen(name)); }

/* The atoms the runtime uses, set by `processes_init`. */
static gleam_value atom_normal, atom_kill, atom_killed, atom_noproc, atom_down, atom_exit,
    atom_process;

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

#if defined(__x86_64__) && !defined(_WIN32)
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
#define PROCESSES_SUPPORTED 1
#elif defined(__aarch64__) && !defined(_WIN32)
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
#define PROCESSES_SUPPORTED 1
#else
#define PROCESSES_SUPPORTED 0
void gleam_rt_context_switch(void **from, void *to) {
  (void)from;
  (void)to;
  abort();
}
#endif

/* --- Processes and their table ------------------------------------------- */

typedef struct message {
  struct message *next;
  gleam_value value; /* in the receiver's heap */
} message;

/* Message nodes no longer used, for new messages. */
static message *free_messages;

static void message_free(message *m) {
  m->next = free_messages;
  free_messages = m;
}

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

static void id_set_remove(id_set *set, uint64_t id) {
  if (set->capacity == 0) {
    return;
  }
  for (size_t i = id_set_start(set, id);; i = (i + 1) & (set->capacity - 1)) {
    if (set->slots[i] == id) {
      set->slots[i] = ID_SET_REMOVED;
      set->count--;
      return;
    }
    if (set->slots[i] == ID_SET_EMPTY) {
      return;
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

enum {
  PROCESS_RUNNING,  /* the current process */
  PROCESS_RUNNABLE, /* in the run queue */
  PROCESS_WAITING,  /* waiting for a message, a timer or an exit signal */
  PROCESS_EXITED
};

typedef struct gleam_process {
  uint64_t id; /* generation << 32 | slot */
  uint32_t state;
  uint32_t trap_exits;
  /* Waiting: woken by a message (receiving) or not (sleeping). */
  uint32_t wake_on_message;
  /* The main process got an exit signal while not running: it stops the
   * program (see `process_die`) when it runs next. */
  uint32_t exiting;
  uint32_t panic_caught;
  uint64_t wait; /* the number of its current wait, for its timers */
  gleam_heap *heap;
  gleam_heap own_heap;
  void *sp;     /* the saved stack pointer, when not running */
  char *stack;  /* its stack (NULL for the main process) */
  /* gleam_rt_stack_limit while it runs: first STACK_SHALLOW bytes below the
   * top of its stack, then, once it goes deeper (`deep`), `stack_floor`. */
  uintptr_t stack_limit;
  uintptr_t stack_floor; /* STACK_SLACK bytes above the end of its stack */
  uint32_t deep;
  jmp_buf *panic_handler; /* when not running */
  jmp_buf *top_handler;   /* where a spawned process exits from */
  gleam_value entry;      /* the closure a new process runs, then 0 */
  gleam_value (*c_entry)(void); /* or the C function */
  /* Why it is exiting (in its heap): set before jumping to a panic
   * handler, by a panic or an exit signal. */
  gleam_value exit_reason;
  message *messages;
  message **last; /* the `next` of the last message, or &messages */
  id_set links;
  /* The monitors it holds: (reference, process) pairs, flattened. */
  id_list monitors;
  /* The monitors of it: (reference, watcher) pairs, flattened. */
  id_list watchers;
  gleam_value name; /* its registered name (an atom), or 0 */
  struct gleam_process *next_runnable;
  struct gleam_process *previous_runnable;
} gleam_process;

static gleam_process main_process;
static gleam_process *current = &main_process;

/* processes[slot]: the live process of the slot, or NULL; generations[slot]:
 * the generation of its next process. Freed slots are reused (LIFO). */
static gleam_process **processes;
static uint32_t *generations;
static uint32_t process_slots; /* in use or freed */
static uint32_t process_capacity;
static uint32_t *free_slots;
static uint32_t free_slot_count;

static uint32_t id_slot(uint64_t id) { return (uint32_t)id; }
static uint32_t id_generation(uint64_t id) { return (uint32_t)(id >> 32); }

static gleam_process *process_lookup(uint64_t id) {
  uint32_t slot = id_slot(id);
  if (slot >= process_slots) {
    return NULL;
  }
  gleam_process *process = processes[slot];
  return process != NULL && process->id == id ? process : NULL;
}

static void process_table_add(gleam_process *process) {
  uint32_t slot;
  if (free_slot_count != 0) {
    slot = free_slots[--free_slot_count];
  } else {
    if (process_slots == process_capacity) {
      process_capacity = process_capacity == 0 ? 64 : 2 * process_capacity;
      processes = (gleam_process **)realloc(processes, process_capacity * sizeof(gleam_process *));
      generations = (uint32_t *)realloc(generations, process_capacity * sizeof(uint32_t));
      free_slots = (uint32_t *)realloc(free_slots, process_capacity * sizeof(uint32_t));
      if (processes == NULL || generations == NULL || free_slots == NULL) {
        out_of_memory();
      }
    }
    slot = process_slots++;
    generations[slot] = 0;
  }
  process->id = (uint64_t)generations[slot] << 32 | slot;
  processes[slot] = process;
}

static void process_table_remove(gleam_process *process) {
  uint32_t slot = id_slot(process->id);
  processes[slot] = NULL;
  generations[slot]++;
  free_slots[free_slot_count++] = slot;
}

static gleam_value pid_new(uint64_t id) { return id_new(GLEAM_ID_PID, id); }

/* Writes `<0.slot.generation>`. */
static int pid_format(uint64_t id, char *out, size_t size) {
  return snprintf(out, size, "<0.%u.%u>", (unsigned)id_slot(id), (unsigned)id_generation(id));
}

/* The process a Pid (borrowed) names, if it is alive. */
static gleam_process *pid_process(gleam_value pid) { return process_lookup(gleam_id_value(pid)); }

/* --- Copying values between heaps --------------------------------------- */

/* Copies of objects referenced more than once, by original, so that a
 * value's shared parts stay shared in its copy (an object referenced once
 * cannot be reached twice). Open addressing; cleared after each copy. */
typedef struct {
  gleam_value from;
  gleam_value to;
} copy_entry;

static copy_entry *copy_table;
static size_t copy_capacity; /* a power of 2, or 0 */
static size_t copy_count;
static work_list copy_list; /* addresses of the fields still to copy */

static size_t copy_slot(gleam_value from) {
  size_t mask = copy_capacity - 1;
  size_t i = (size_t)((from >> 3) * 0x9E3779B97F4A7C15u) & mask;
  while (copy_table[i].from != 0 && copy_table[i].from != from) {
    i = (i + 1) & mask;
  }
  return i;
}

static void copy_table_insert(gleam_value from, gleam_value to) {
  if (2 * (copy_count + 1) > copy_capacity) {
    size_t old_capacity = copy_capacity;
    copy_entry *old = copy_table;
    copy_capacity = old_capacity == 0 ? 64 : 2 * old_capacity;
    copy_table = (copy_entry *)calloc(copy_capacity, sizeof(copy_entry));
    if (copy_table == NULL) {
      out_of_memory();
    }
    for (size_t i = 0; i < old_capacity; i++) {
      if (old[i].from != 0) {
        copy_table[copy_slot(old[i].from)] = old[i];
      }
    }
    free(old);
  }
  size_t slot = copy_slot(from);
  copy_table[slot].from = from;
  copy_table[slot].to = to;
  copy_count++;
}

/* A copy of `object` (a counted object) in `heap`, with rc 1, whose
 * fields still hold the original's values (they are copied next). A bit
 * array slice becomes a bit array holding its bytes. */
static gleam_value copy_object(gleam_heap *heap, gleam_value object) {
  gleam_header *header = gleam_header_of(object);
  if (header->kind == GLEAM_KIND_BITS) {
    /* Like gleam_bits_alloc. */
    uint64_t length = gleam_bits_length(object);
    size_t bytes = (size_t)((length + 7) / 8);
    gleam_header *copy = (gleam_header *)heap_alloc(heap, 24 + bytes);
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
  gleam_header *copy = (gleam_header *)heap_alloc(heap, size);
  memcpy(copy, header, size);
  copy->rc = 1;
  return gleam_from_pointer(copy);
}

/* A copy of `value` (borrowed, from any heap) in `heap` (owned by it).
 * Static objects are shared, not copied. */
static gleam_value copy_value(gleam_heap *heap, gleam_value value) {
  gleam_value root = value;
  size_t base = copy_list.length;
  work_push(&copy_list, (gleam_value)(uintptr_t)&root);
  while (copy_list.length > base) {
    gleam_value *field = (gleam_value *)(uintptr_t)copy_list.items[--copy_list.length];
    gleam_value from = *field;
    if (gleam_is_immediate(from)) {
      continue;
    }
    uint32_t rc = gleam_header_of(from)->rc;
    if (rc == 0) {
      continue;
    }
    if (rc > 1 && copy_capacity != 0) {
      copy_entry *entry = &copy_table[copy_slot(from)];
      if (entry->from == from) {
        *field = gleam_dup(entry->to);
        continue;
      }
    }
    gleam_value to = copy_object(heap, from);
    if (rc > 1) {
      copy_table_insert(from, to);
    }
    *field = to;
    gleam_header *header = gleam_header_of(to);
    size_t count;
    gleam_value *values = object_values(header, &count);
    uint64_t raw = object_raw(header);
    for (size_t i = 0; i < count; i++) {
      if (!bit_set(raw, i) && !gleam_is_immediate(values[i])) {
        work_push(&copy_list, (gleam_value)(uintptr_t)&values[i]);
      }
    }
  }
  if (copy_count != 0) {
    memset(copy_table, 0, copy_capacity * sizeof(copy_entry));
    copy_count = 0;
  }
  return root;
}


/* Drops `value`, an object of `heap`. */
static void drop_in(gleam_heap *heap, gleam_value value) {
  if (gleam_is_immediate(value)) {
    return;
  }
  gleam_heap *here = current_heap;
  heap_switch(heap);
  gleam_drop(value);
  heap_switch(here);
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

static void sleep_until(uint64_t deadline) {
  uint64_t now = now_nanoseconds();
  if (deadline <= now) {
    return;
  }
  uint64_t wait = deadline - now;
  struct timespec duration = {(time_t)(wait / 1000000000u), (long)(wait % 1000000000u)};
  while (nanosleep(&duration, &duration) != 0 && errno == EINTR) {
  }
}

/* --- Timers -------------------------------------------------------------- */

/* A timer wakes a waiting process (`reference` 0) or sends a message
 * (`gleam_rt_send_after`). The timers are a binary min-heap by deadline,
 * then creation order. */
typedef struct {
  uint64_t deadline;
  uint64_t order;
  uint64_t process;   /* waking: the process, and its wait */
  uint64_t wait;
  uint64_t reference; /* sending: the timer's reference id */
  gleam_value destination; /* sending: a Pid or a name, in timer_heap */
  gleam_value message;     /* sending: in timer_heap */
} timer;

static timer *timers;
static size_t timer_count;
static size_t timer_capacity;
static uint64_t timer_order;

/* Where the messages of pending `send_after` timers live. */
static gleam_heap timer_heap = HEAP_INIT;

static int timer_before(const timer *a, const timer *b) {
  return a->deadline != b->deadline ? a->deadline < b->deadline : a->order < b->order;
}

static void timer_swap(size_t i, size_t j) {
  timer t = timers[i];
  timers[i] = timers[j];
  timers[j] = t;
}

static void timer_sift_up(size_t i) {
  while (i > 0 && timer_before(&timers[i], &timers[(i - 1) / 2])) {
    timer_swap(i, (i - 1) / 2);
    i = (i - 1) / 2;
  }
}

static void timer_sift_down(size_t i) {
  for (;;) {
    size_t smallest = i, left = 2 * i + 1, right = 2 * i + 2;
    if (left < timer_count && timer_before(&timers[left], &timers[smallest])) {
      smallest = left;
    }
    if (right < timer_count && timer_before(&timers[right], &timers[smallest])) {
      smallest = right;
    }
    if (smallest == i) {
      return;
    }
    timer_swap(i, smallest);
    i = smallest;
  }
}

static void timer_add(timer t) {
  if (timer_count == timer_capacity) {
    timer_capacity = timer_capacity == 0 ? 16 : 2 * timer_capacity;
    timers = (timer *)realloc(timers, timer_capacity * sizeof(timer));
    if (timers == NULL) {
      out_of_memory();
    }
  }
  t.order = timer_order++;
  timers[timer_count] = t;
  timer_sift_up(timer_count++);
}

static timer timer_remove_at(size_t i) {
  timer t = timers[i];
  timers[i] = timers[--timer_count];
  if (i < timer_count) {
    timer_sift_down(i);
    timer_sift_up(i);
  }
  return t;
}

/* --- The run queue and switching ----------------------------------------- */

static gleam_process *run_head;
static gleam_process *run_tail;

/* Read by the monitor thread. */
static uint64_t switch_count;

static void make_runnable(gleam_process *process) {
  process->state = PROCESS_RUNNABLE;
  process->next_runnable = NULL;
  process->previous_runnable = run_tail;
  if (run_tail != NULL) {
    run_tail->next_runnable = process;
  } else {
    run_head = process;
  }
  run_tail = process;
}

/* Takes `process`, a RUNNABLE process, out of the run queue. */
static void run_queue_remove(gleam_process *process) {
  if (process->previous_runnable != NULL) {
    process->previous_runnable->next_runnable = process->next_runnable;
  } else {
    run_head = process->next_runnable;
  }
  if (process->next_runnable != NULL) {
    process->next_runnable->previous_runnable = process->previous_runnable;
  } else {
    run_tail = process->previous_runnable;
  }
}

static gleam_process *run_queue_pop(void) {
  gleam_process *process = run_head;
  if (process != NULL) {
    run_queue_remove(process);
  }
  return process;
}

/* A process that exited, whose stack and heap are freed once another one
 * runs. */
static gleam_process *zombie;

/* Stacks are mapped STACKS_PER_SLAB at a time and never unmapped: an
 * exited process's stack goes to `free_stacks`, for the next new process
 * (mapping and unmapping each stack took 20 us a process). A process that
 * went deeper than STACK_SHALLOW bytes gives its stack's other pages back
 * to the system when it exits; most never do, and skip that system call. */
#define STACKS_PER_SLAB 16
#define STACK_SHALLOW ((size_t)64 * 1024)
static size_t process_stack_bytes;
static char **free_stacks;
static size_t free_stack_count;
static size_t free_stack_capacity;
static char *slab_next;
static size_t slab_stacks_left;

static void stack_release(char *stack, int deep) {
#if PROCESSES_SUPPORTED
  if (deep) {
#if defined(MADV_FREE)
    if (madvise(stack, process_stack_bytes - STACK_SHALLOW, MADV_FREE) != 0)
#endif
      (void)madvise(stack, process_stack_bytes - STACK_SHALLOW, MADV_DONTNEED);
  }
#else
  (void)deep;
#endif
  if (free_stack_count == free_stack_capacity) {
    free_stack_capacity = free_stack_capacity == 0 ? 64 : 2 * free_stack_capacity;
    free_stacks = (char **)realloc(free_stacks, free_stack_capacity * sizeof(char *));
    if (free_stacks == NULL) {
      out_of_memory();
    }
  }
  free_stacks[free_stack_count++] = stack;
}

static void id_list_free(id_list *list) {
  free(list->items);
  *list = (id_list){NULL, 0, 0};
}

/* Frees an exited process, which is not the current one. */
static void process_free(gleam_process *process) {
  message *m = process->messages;
  while (m != NULL) {
    message *next = m->next;
    message_free(m);
    m = next;
  }
  heap_free_all(&process->own_heap);
  stack_release(process->stack, (int)process->deep);
  id_set_free(&process->links);
  id_list_free(&process->monitors);
  id_list_free(&process->watchers);
  free(process);
}

static void zombie_free(void) {
  gleam_process *process = zombie;
  zombie = NULL;
  process_free(process);
}

GLEAM_NORETURN static void process_die(gleam_process *self);
static void process_finish(gleam_process *process, gleam_value reason);
static void set_exit_reason(gleam_process *process, gleam_value reason);

/* Runs in a process each time it continues after a switch. */
static void after_switch(void) {
  if (zombie != NULL) {
    zombie_free();
  }
  if (current->exiting) {
    process_die(current);
  }
}

static void switch_to(gleam_process *next) {
  gleam_process *self = current;
  self->panic_handler = panic_handler;
  current = next;
  next->state = PROCESS_RUNNING;
  heap_switch(next->heap);
  panic_handler = next->panic_handler;
  __atomic_store_n(&gleam_rt_stack_limit, next->stack_limit, __ATOMIC_RELAXED);
  __atomic_add_fetch(&switch_count, 1, __ATOMIC_RELAXED);
  gleam_rt_context_switch(&self->sp, next->sp);
  after_switch();
}

GLEAM_NORETURN static void deadlock(void) {
  fflush(stdout);
  fputs("error: deadlock\n", stderr);
  fputs("message: Every process is waiting for a message, and no timer is running.\n", stderr);
  exit(1);
}

static void timers_fire(void);

/* Runs the next runnable process, firing timers and sleeping until one
 * fires when there is none. The current process has been made runnable,
 * waiting or exited: this returns when it is running again (never, if it
 * exited). */
static void schedule(void) {
  for (;;) {
    if (timer_count != 0) {
      timers_fire();
    }
    gleam_process *next = run_queue_pop();
    if (next != NULL) {
      if (next != current) {
        switch_to(next);
      } else {
        next->state = PROCESS_RUNNING;
      }
      return;
    }
    if (timer_count == 0) {
      deadlock();
    }
    sleep_until(timers[0].deadline);
  }
}

static void yield(void) {
  make_runnable(current);
  schedule();
}

/* --- Preemption ------------------------------------------------------------ */

/* A process running this long without a switch is preempted: another one
 * runs if there is one, and timers fire. */
#define PREEMPT_NANOSECONDS 10000000u

#if PROCESSES_SUPPORTED
static void *monitor_main(void *unused) {
  (void)unused;
  uint64_t seen = 0;
  struct timespec period = {0, PREEMPT_NANOSECONDS};
  for (;;) {
    nanosleep(&period, NULL);
    uint64_t switches = __atomic_load_n(&switch_count, __ATOMIC_RELAXED);
    if (switches == seen) {
      __atomic_store_n(&gleam_rt_stack_limit, UINTPTR_MAX, __ATOMIC_RELAXED);
      /* Counts as a switch: the next one is due a period later. */
      __atomic_add_fetch(&switch_count, 1, __ATOMIC_RELAXED);
    }
    seen = __atomic_load_n(&switch_count, __ATOMIC_RELAXED);
  }
  return NULL;
}
#endif

static int monitor_started;

static void monitor_start(void) {
#if PROCESSES_SUPPORTED
  pthread_t thread;
  pthread_attr_t attributes;
  pthread_attr_init(&attributes);
  pthread_attr_setdetachstate(&attributes, PTHREAD_CREATE_DETACHED);
  pthread_attr_setstacksize(&attributes, 64 * 1024);
  if (pthread_create(&thread, &attributes, monitor_main, NULL) == 0) {
    monitor_started = 1;
  }
  pthread_attr_destroy(&attributes);
#endif
}

GLEAM_RT_PRESERVE_ALL void gleam_rt_stack_check(void) {
  gleam_process *self = current;
  uintptr_t sp = (uintptr_t)__builtin_frame_address(0);
  if (__atomic_load_n(&gleam_rt_stack_limit, __ATOMIC_RELAXED) != self->stack_limit) {
    /* Preempted. */
    __atomic_store_n(&gleam_rt_stack_limit, self->stack_limit, __ATOMIC_RELAXED);
    if (sp > self->stack_limit) {
      if (timer_count != 0) {
        timers_fire();
      }
      if (run_head != NULL) {
        yield();
      }
      return;
    }
  }
  if (sp > self->stack_floor && !self->deep) {
    /* Deeper than STACK_SHALLOW for the first time. */
    self->deep = 1;
    self->stack_limit = self->stack_floor;
    __atomic_store_n(&gleam_rt_stack_limit, self->stack_limit, __ATOMIC_RELAXED);
    return;
  }
  stack_overflow();
}

/* --- Messages ---------------------------------------------------------------- */

/* Appends `value` (in `process`'s heap, owned) to `process`'s messages. */
static void deliver(gleam_process *process, gleam_value value) {
  message *m = free_messages;
  if (m != NULL) {
    free_messages = m->next;
  } else {
    m = (message *)malloc(sizeof(message));
    if (m == NULL) {
      out_of_memory();
    }
  }
  m->next = NULL;
  m->value = value;
  *process->last = m;
  process->last = &m->next;
  if (process->state == PROCESS_WAITING && process->wake_on_message) {
    make_runnable(process);
  }
}

void gleam_rt_send(gleam_value pid, gleam_value value) {
  gleam_process *process = pid_process(pid);
  if (process == NULL) {
    gleam_drop(value);
    return;
  }
  if (process == current) {
    deliver(process, value);
    return;
  }
  gleam_value copy = copy_value(process->heap, value);
  gleam_drop(value);
  deliver(process, copy);
}

/* Waits (sleeping, unless `on_message`) until `deadline` (0: forever) or,
 * if `on_message`, a message arrives: returns when the process runs again,
 * which may be early. */
static void wait_once(uint64_t deadline, int on_message, int *timer_set) {
  gleam_process *self = current;
  if (deadline != 0 && !*timer_set) {
    timer t = {0};
    t.deadline = deadline;
    t.process = self->id;
    t.wait = self->wait;
    timer_add(t);
    *timer_set = 1;
  }
  self->state = PROCESS_WAITING;
  self->wake_on_message = (uint32_t)on_message;
  schedule();
}

int gleam_rt_receive(int (*match)(void *context, gleam_value message), void *context,
                     int64_t timeout, gleam_value *result) {
  gleam_process *self = current;
  message **at = &self->messages;
  uint64_t deadline = timeout > 0 ? deadline_after(timeout) : 0;
  int timer_set = 0;
  int found = 0;
  for (;;) {
    for (; *at != NULL; at = &(*at)->next) {
      message *m = *at;
      if (match(context, m->value)) {
        *at = m->next;
        if (self->last == &m->next) {
          self->last = at;
        }
        *result = m->value;
        message_free(m);
        found = 1;
        break;
      }
    }
    if (found || timeout == 0 || (timeout > 0 && now_nanoseconds() >= deadline)) {
      break;
    }
    wait_once(deadline, 1, &timer_set);
  }
  self->wait++; /* its timer, if any, is stale now */
  return found;
}

void gleam_rt_flush_messages(void) {
  gleam_process *self = current;
  message *m = self->messages;
  while (m != NULL) {
    message *next = m->next;
    gleam_drop(m->value);
    message_free(m);
    m = next;
  }
  self->messages = NULL;
  self->last = &self->messages;
}

void gleam_rt_sleep(int64_t milliseconds) {
  if (milliseconds == 0) {
    if (run_head != NULL) {
      yield();
    }
    return;
  }
  uint64_t deadline = milliseconds > 0 ? deadline_after(milliseconds) : 0;
  int timer_set = 0;
  while (deadline == 0 || now_nanoseconds() < deadline) {
    wait_once(deadline, 0, &timer_set);
  }
  current->wait++;
}

/* --- Timers: firing, send_after ----------------------------------------- */

static int registration_find(gleam_value name, size_t *index);

typedef struct {
  gleam_value name; /* an atom */
  uint64_t process;
} registration;

static registration *registrations;

/* The process a timer's destination names, if any. */
static gleam_process *destination_process(gleam_value destination) {
  if (gleam_id_which(destination) == GLEAM_ID_PID) {
    return pid_process(destination);
  }
  size_t index;
  return registration_find(destination, &index) ? process_lookup(registrations[index].process)
                                                : NULL;
}

static void timers_fire(void) {
  uint64_t now = now_nanoseconds();
  while (timer_count != 0 && timers[0].deadline <= now) {
    timer t = timer_remove_at(0);
    if (t.reference == 0) {
      gleam_process *process = process_lookup(t.process);
      if (process != NULL && process->state == PROCESS_WAITING && process->wait == t.wait) {
        make_runnable(process);
      }
      continue;
    }
    gleam_process *process = destination_process(t.destination);
    if (process != NULL) {
      deliver(process, copy_value(process->heap, t.message));
    }
    drop_in(&timer_heap, t.message);
    drop_in(&timer_heap, t.destination);
  }
}

gleam_value gleam_rt_send_after(gleam_value destination, int64_t delay, gleam_value value) {
  gleam_value reference = gleam_rt_make_reference();
  timer t = {0};
  t.deadline = deadline_after(delay < 0 ? 0 : delay);
  t.reference = gleam_id_value(reference);
  t.destination = copy_value(&timer_heap, destination);
  t.message = copy_value(&timer_heap, value);
  gleam_drop(value);
  timer_add(t);
  return reference;
}

int64_t gleam_rt_cancel_timer(gleam_value reference) {
  uint64_t id = gleam_id_value(reference);
  for (size_t i = 0; i < timer_count; i++) {
    if (timers[i].reference == id) {
      timer t = timer_remove_at(i);
      drop_in(&timer_heap, t.message);
      drop_in(&timer_heap, t.destination);
      uint64_t now = now_nanoseconds();
      return t.deadline <= now ? 0 : (int64_t)((t.deadline - now + 999999u) / 1000000u);
    }
  }
  return -1;
}

/* --- Names ----------------------------------------------------------------- */

static size_t registration_count;
static size_t registration_capacity;

static int registration_find(gleam_value name, size_t *index) {
  for (size_t i = 0; i < registration_count; i++) {
    if (registrations[i].name == name) {
      *index = i;
      return 1;
    }
  }
  return 0;
}

int gleam_rt_register(gleam_value name, gleam_value pid) {
  size_t index;
  gleam_process *process = pid_process(pid);
  if (process == NULL || process->name != 0 || registration_find(name, &index)) {
    return 0;
  }
  if (registration_count == registration_capacity) {
    registration_capacity = registration_capacity == 0 ? 8 : 2 * registration_capacity;
    registrations =
        (registration *)realloc(registrations, registration_capacity * sizeof(registration));
    if (registrations == NULL) {
      out_of_memory();
    }
  }
  registrations[registration_count++] = (registration){name, process->id};
  process->name = name;
  return 1;
}

int gleam_rt_unregister(gleam_value name) {
  size_t index;
  if (!registration_find(name, &index)) {
    return 0;
  }
  gleam_process *process = process_lookup(registrations[index].process);
  if (process != NULL) {
    process->name = 0;
  }
  registrations[index] = registrations[--registration_count];
  return 1;
}

gleam_value gleam_rt_whereis(gleam_value name) {
  size_t index;
  if (!registration_find(name, &index)) {
    return 0;
  }
  return pid_new(registrations[index].process);
}

/* --- Exit signals, links and monitors --------------------------------------- */

/* Delivers `#(EXIT, from, reason)` to `process` (reason borrowed from the
 * current heap). */
static void deliver_exit_message(gleam_process *process, uint64_t from, gleam_value reason) {
  gleam_heap *here = current_heap;
  heap_switch(process->heap);
  gleam_value fields[3] = {atom_exit, pid_new(from), copy_value(current_heap, reason)};
  gleam_value value = gleam_tuple(3, fields);
  heap_switch(here);
  deliver(process, value);
}

/* Delivers `#(DOWN, monitor, process, pid, reason)` to `process` (reason
 * borrowed from the current heap). */
static void deliver_down(gleam_process *process, uint64_t monitor, uint64_t from,
                         gleam_value reason) {
  gleam_heap *here = current_heap;
  heap_switch(process->heap);
  gleam_value fields[5] = {atom_down, id_new(GLEAM_ID_REFERENCE, monitor), atom_process,
                           pid_new(from), copy_value(current_heap, reason)};
  gleam_value value = gleam_tuple(5, fields);
  heap_switch(here);
  deliver(process, value);
}

/* An exit signal with `reason` (borrowed, from the current heap) from
 * process `from` to `process`: through a link (`linked`) or from
 * `gleam_rt_exit`. Like Erlang's: a process trapping exits gets an `EXIT`
 * message, unless `reason` is `kill` (not through a link), which always
 * kills it (with reason `killed`); others ignore `normal` and exit with any
 * other reason. */
/* How many processes that were not running are being ended (their exits
 * signal their links, which can end other ones), and the exit reason of a
 * fatal signal to the current process met meanwhile (in its heap), or 0:
 * the current process exits once they are all ended, rather than jumping
 * out of the middle of it. */
static int ending;
static gleam_value deferred_exit;

static void exit_signal(gleam_process *process, uint64_t from, gleam_value reason, int linked) {
  int kill = !linked && reason == atom_kill;
  if (!kill && process->trap_exits) {
    deliver_exit_message(process, from, reason);
    return;
  }
  if (!kill && reason == atom_normal) {
    return;
  }
  gleam_value final = kill ? atom_killed : reason;
  if (process == current) {
    if (ending != 0) {
      if (deferred_exit == 0) {
        deferred_exit = gleam_dup(final);
      }
      return;
    }
    set_exit_reason(process, gleam_dup(final));
    process_die(process);
  }
  if (process == &main_process) {
    if (!process->exiting) {
      process->exiting = 1;
      set_exit_reason(process, copy_value(process->heap, final));
      if (process->state == PROCESS_WAITING) {
        make_runnable(process);
      }
    }
    return;
  }
  /* It is not running: it exits now, its stack discarded. */
  if (process->state == PROCESS_RUNNABLE) {
    run_queue_remove(process);
  }
  ending++;
  process_finish(process, final);
  process_free(process);
  ending--;
  if (ending == 0 && deferred_exit != 0) {
    gleam_value deferred = deferred_exit;
    deferred_exit = 0;
    set_exit_reason(current, deferred);
    process_die(current);
  }
}

void gleam_rt_exit(gleam_value pid, gleam_value reason) {
  gleam_process *process = pid_process(pid);
  if (process != NULL) {
    exit_signal(process, current->id, reason, 0);
  }
}

void gleam_rt_trap_exits(int trap) { current->trap_exits = (uint32_t)(trap != 0); }

int gleam_rt_is_alive(gleam_value pid) { return pid_process(pid) != NULL; }

gleam_value gleam_rt_self(void) { return pid_new(current->id); }

int gleam_rt_link(gleam_value pid) {
  gleam_process *process = pid_process(pid);
  if (process == NULL) {
    return 0;
  }
  if (process == current) {
    return 1;
  }
  id_set_add(&current->links, process->id);
  id_set_add(&process->links, current->id);
  return 1;
}

void gleam_rt_unlink(gleam_value pid) {
  gleam_process *process = pid_process(pid);
  uint64_t id = gleam_id_value(pid);
  id_set_remove(&current->links, id);
  if (process != NULL) {
    id_set_remove(&process->links, current->id);
  }
}

/* Removes the (reference, process) pair with `reference` from `list`,
 * returning the process, or 0 if there is none. */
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

gleam_value gleam_rt_monitor(gleam_value pid) {
  gleam_value reference = gleam_rt_make_reference();
  uint64_t id = gleam_id_value(reference);
  gleam_process *process = pid_process(pid);
  if (process == NULL) {
    deliver_down(current, id, gleam_id_value(pid), atom_noproc);
    return reference;
  }
  id_list_push(&current->monitors, id);
  id_list_push(&current->monitors, process->id);
  id_list_push(&process->watchers, id);
  id_list_push(&process->watchers, current->id);
  return reference;
}

/* Whether `value` is the DOWN message of monitor `reference`. */
static int is_down_of(gleam_value value, uint64_t reference) {
  if (!gleam_is_fields(value) || gleam_header_of(value)->count != 5 ||
      gleam_field(value, 0) != atom_down) {
    return 0;
  }
  gleam_value monitor = gleam_field(value, 1);
  return gleam_is_id(monitor, GLEAM_ID_REFERENCE) && gleam_id_value(monitor) == reference;
}

void gleam_rt_demonitor(gleam_value monitor) {
  uint64_t reference = gleam_id_value(monitor);
  uint64_t target = pair_remove(&current->monitors, reference);
  gleam_process *process = target == 0 ? NULL : process_lookup(target);
  if (process != NULL) {
    (void)pair_remove(&process->watchers, reference);
  }
  /* Like `erlang:demonitor(Monitor, [flush])`. */
  for (message **at = &current->messages; *at != NULL;) {
    message *m = *at;
    if (is_down_of(m->value, reference)) {
      *at = m->next;
      if (current->last == &m->next) {
        current->last = at;
      }
      gleam_drop(m->value);
      message_free(m);
    } else {
      at = &m->next;
    }
  }
}

/* --- Spawning and exiting --------------------------------------------------- */

static int check_leaks;
static int leaks_found;

/* `process` exited with `reason` (borrowed, from the current heap): takes
 * it out of the table, unregisters its name and signals its links and
 * monitors. */
static void process_finish(gleam_process *process, gleam_value reason) {
  process->state = PROCESS_EXITED;
  process_table_remove(process);
  if (process->name != 0) {
    (void)gleam_rt_unregister(process->name);
  }
  for (size_t i = 0; i < process->monitors.length; i += 2) {
    gleam_process *target = process_lookup(process->monitors.items[i + 1]);
    if (target != NULL) {
      (void)pair_remove(&target->watchers, process->monitors.items[i]);
    }
  }
  for (size_t i = 0; i < process->watchers.length; i += 2) {
    gleam_process *watcher = process_lookup(process->watchers.items[i + 1]);
    if (watcher != NULL) {
      (void)pair_remove(&watcher->monitors, process->watchers.items[i]);
      deliver_down(watcher, process->watchers.items[i], process->id, reason);
    }
  }
  /* Last: a signal can end another process, which signals its links. */
  while (process->links.count != 0) {
    uint64_t id = id_set_pop(&process->links);
    gleam_process *linked = process_lookup(id);
    if (linked != NULL) {
      id_set_remove(&linked->links, process->id);
      exit_signal(linked, process->id, reason, 1);
    }
  }
}

static char *stack_new(void) {
  if (free_stack_count != 0) {
    return free_stacks[--free_stack_count];
  }
#if PROCESSES_SUPPORTED
  if (slab_stacks_left == 0) {
    int flags = MAP_PRIVATE | MAP_ANONYMOUS;
#if defined(MAP_NORESERVE)
    flags |= MAP_NORESERVE;
#endif
#if defined(MAP_STACK)
    flags |= MAP_STACK;
#endif
    void *slab = mmap(NULL, STACKS_PER_SLAB * process_stack_bytes, PROT_READ | PROT_WRITE, flags,
                      -1, 0);
    if (slab == MAP_FAILED) {
      out_of_memory();
    }
    slab_next = (char *)slab;
    slab_stacks_left = STACKS_PER_SLAB;
  }
  char *stack = slab_next;
  slab_next += process_stack_bytes;
  slab_stacks_left--;
  return stack;
#else
  return NULL;
#endif
}

GLEAM_NORETURN static void process_entry(void);

/* Sets up `process`'s stack so that switching to it runs process_entry. */
static void stack_prepare(gleam_process *process) {
#if PROCESSES_SUPPORTED
  uintptr_t top = ((uintptr_t)process->stack + process_stack_bytes) & ~(uintptr_t)15;
  uint64_t *frame = (uint64_t *)(top - SWITCH_FRAME_WORDS * sizeof(uint64_t));
  memset(frame, 0, SWITCH_FRAME_WORDS * sizeof(uint64_t));
  frame[SWITCH_FRAME_RETURN] = (uint64_t)(uintptr_t)process_entry;
  process->sp = frame;
  process->stack_limit = top - STACK_SHALLOW;
#endif
  process->stack_floor = (uintptr_t)process->stack + STACK_SLACK;
}

gleam_value gleam_rt_spawn(gleam_value function, int link) {
  if (!PROCESSES_SUPPORTED) {
    fflush(stdout);
    fputs("error: processes are not supported on this platform yet\n", stderr);
    exit(1);
  }
  gleam_process *process = (gleam_process *)calloc(1, sizeof(gleam_process));
  /* `function` is GLEAM_NIL for gleam_rt_run_in_process, which sets
   * `c_entry`. */
  if (process == NULL) {
    out_of_memory();
  }
  heap_init(&process->own_heap);
  process->heap = &process->own_heap;
  process->last = &process->messages;
  process->stack = stack_new();
  stack_prepare(process);
  process->entry = copy_value(process->heap, function);
  gleam_drop(function);
  process_table_add(process);
  if (link) {
    id_set_add(&current->links, process->id);
    id_set_add(&process->links, current->id);
  }
  make_runnable(process);
  if (!monitor_started) {
    monitor_start();
  }
  return pid_new(process->id);
}

/* The current process exits with `reason` (owned, in its heap): signals
 * its links and monitors, then lets the next process run. */
GLEAM_NORETURN static void process_exit(gleam_value reason, int normal) {
  gleam_process *self = current;
  panic_handler = NULL;
  self->top_handler = NULL;
  process_finish(self, reason);
  gleam_drop(reason);
  if (check_leaks && normal && !self->panic_caught) {
    gleam_rt_flush_messages();
    if (gleam_rt_live_objects != 0) {
      char pid[64];
      pid_format(self->id, pid, sizeof pid);
      fflush(stdout);
      fprintf(stderr, "gleam_rt: %lld objects leaked by process %s\n",
              (long long)gleam_rt_live_objects, pid);
      leaks_found = 1;
    }
  }
  zombie = self;
  schedule();
  abort(); /* unreachable: nothing switches to an exited process */
}

GLEAM_NORETURN static void process_entry(void) {
  jmp_buf top;
  if (setjmp(top) != 0) {
    gleam_process *self = current;
    gleam_value reason = self->exit_reason;
    self->exit_reason = 0;
    process_exit(reason, 0);
  }
  current->top_handler = &top;
  panic_handler = &top;
  after_switch();
  if (current->c_entry != NULL) {
    gleam_drop(current->c_entry());
  } else {
    gleam_value entry = current->entry;
    current->entry = 0;
    gleam_drop(gleam_rt_call0(entry));
  }
  process_exit(atom_normal, 1);
}

/* `self` (the current process) ends with its `exit_reason`, after an exit
 * signal: a spawned process exits, the main process stops the program (or
 * the `gleam_rt_catch_panic` it runs in returns). */
GLEAM_NORETURN static void process_die(gleam_process *self) {
  self->exiting = 0;
  if (self != &main_process) {
    longjmp(*self->top_handler, 1);
  }
  gleam_value text = gleam_inspect_untyped(self->exit_reason);
  fflush(stdout);
  fputs("error: exit\n", stderr);
  fputs("message: The main process got an exit signal: ", stderr);
  fwrite(gleam_string_data(text), 1, gleam_string_length(text), stderr);
  fputc('\n', stderr);
  gleam_drop(text);
  if (panic_handler != NULL) {
    longjmp(*panic_handler, 1);
  }
  exit(1);
}

/* --- Panics in processes ---------------------------------------------------- */

/* The exit reason of a panic, like Erlang's: a dict of `gleam_error` (the
 * kind of panic, an atom), `message`, `module`, `function` and `line`. */
static gleam_value panic_reason(const char *kind, gleam_value message, const char *module,
                                size_t module_length, const char *function,
                                size_t function_length, uint32_t line) {
  gleam_value dict = gleam_rt_dict_new();
  dict = gleam_rt_dict_insert(dict, atom_of("gleam_error"), atom_of(kind));
  dict = gleam_rt_dict_insert(dict, atom_of("message"), message);
  if (module != NULL) {
    dict = gleam_rt_dict_insert(dict, atom_of("module"), gleam_string_new(module, module_length));
    dict = gleam_rt_dict_insert(dict, atom_of("function"),
                                gleam_string_new(function, function_length));
    dict = gleam_rt_dict_insert(dict, atom_of("line"), gleam_int((int64_t)line));
  }
  return dict;
}

/* Writes the panicking process to stderr, if it is not the main one. */
static void report_process(void) {
  if (current != &main_process) {
    char pid[64];
    pid_format(current->id, pid, sizeof pid);
    fprintf(stderr, "process: %s\n", pid);
  }
}


/* Sets the exit reason of `process` (in its heap), dropping the one it had
 * (if any). */
static void set_exit_reason(gleam_process *process, gleam_value reason) {
  if (process->exit_reason != 0) {
    drop_in(process->heap, process->exit_reason);
  }
  process->exit_reason = reason;
}

static void process_panicked(gleam_value reason) { set_exit_reason(current, reason); }

/* A panic handler of `gleam_rt_catch_panic` caught a panic: returns its
 * reason (owned). */
static gleam_value process_panic_caught(void) {
  current->panic_caught = 1;
  gleam_value reason = current->exit_reason;
  current->exit_reason = 0;
  return reason == 0 ? GLEAM_NIL : reason;
}

int gleam_rt_catch_panic_closure(gleam_value closure, gleam_value *result) {
  jmp_buf handler;
  jmp_buf *volatile outer = panic_handler;
  if (setjmp(handler) != 0) {
    panic_handler = outer;
    *result = process_panic_caught();
    return 0;
  }
  panic_handler = &handler;
  gleam_value value = gleam_rt_call0(closure);
  panic_handler = outer;
  *result = value;
  return 1;
}

/* Whether a message is the DOWN message of the monitor `context` points
 * to (a reference id). */
static int match_down(void *context, gleam_value value) {
  return is_down_of(value, *(uint64_t *)context);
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
  gleam_value pid = gleam_rt_spawn(GLEAM_NIL, 0);
  pid_process(pid)->c_entry = run;
  gleam_value monitor = gleam_rt_monitor(pid);
  uint64_t reference = gleam_id_value(monitor);
  gleam_value down;
  (void)gleam_rt_receive(match_down, &reference, -1, &down);
  int normal = gleam_field(down, 4) == atom_normal;
  gleam_drop(down);
  gleam_drop(monitor);
  gleam_drop(pid);
  return normal;
}

/* Whether the main process leaked objects, or a process did (reported
 * already), when GLEAM_RT_CHECK_LEAKS is 1. */
static int process_leaks(void) {
  if (!check_leaks) {
    return 0;
  }
  gleam_rt_flush_messages(); /* messages never received are not leaks */
  if (gleam_rt_live_objects != 0 && !main_process.panic_caught) {
    fprintf(stderr, "gleam_rt: %lld objects leaked\n", (long long)gleam_rt_live_objects);
    return 1;
  }
  return leaks_found;
}

/* --- Start ------------------------------------------------------------------- */

#define DEFAULT_PROCESS_STACK_BYTES ((size_t)8 * 1024 * 1024)

static void processes_init(void) {
  main_process.heap = &main_heap;
  main_process.state = PROCESS_RUNNING;
  main_process.last = &main_process.messages;
  main_process.stack_limit = gleam_rt_stack_limit;
  main_process.stack_floor = gleam_rt_stack_limit;
  main_process.deep = 1;
  process_table_add(&main_process);
  atom_normal = atom_of("normal");
  atom_kill = atom_of("kill");
  atom_killed = atom_of("killed");
  atom_noproc = atom_of("noproc");
  atom_down = atom_of("DOWN");
  atom_exit = atom_of("EXIT");
  atom_process = atom_of("process");
  /* Atoms every Erlang system has, for `atom.get`. */
  static const char *const common[] = {"ok", "error", "true", "false", "nil", "undefined", "infinity"};
  for (size_t i = 0; i < sizeof common / sizeof common[0]; i++) {
    (void)atom_of(common[i]);
  }
  process_stack_bytes = DEFAULT_PROCESS_STACK_BYTES;
  const char *size = getenv("GLEAM_RT_STACK_SIZE");
  if (size != NULL) {
    unsigned long long bytes = strtoull(size, NULL, 10);
    if (bytes >= 4 * STACK_SLACK) {
      process_stack_bytes = (size_t)bytes;
    }
  }
  const char *leaks = getenv("GLEAM_RT_CHECK_LEAKS");
  check_leaks = leaks != NULL && strcmp(leaks, "1") == 0;
}
