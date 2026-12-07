/* Process-wide TLS shared by every std copy in one Amiga Hunk.
 *
 * A key is a small index, and each registered Exec task owns an array of
 * values indexed by key. Looking up the running task is the hot path of every
 * `thread_local!` access, so the last task found is cached, and the cache is
 * checked without any OS call: task records are never freed before process
 * exit, so a stale cache entry is always readable and simply fails the
 * comparison with the running task. */
typedef unsigned int u32;
typedef struct Task Task;

struct Task {
    Task *next;
    u32 id;        /* Exec task address; 0 marks a record free for reuse. */
    void **values; /* Touched only by the owning task. */
    u32 count;
};

void __novus_tls_run_dtors(void);
struct State {
    Task *tasks;
    Task *cache;
    void (**destructors)(void *);
    u32 keys;
    u32 capacity;
};
struct State __novus_tls_state;

/* LLVM's m68k C backend uses PC16 for globals; Hunk BSS can be >64 KiB away. */
static inline struct State *state(void) {
    struct State *result;
    __asm volatile("move.l #__novus_tls_state, %0" : "=r"(result));
    return result;
}

static inline void (**cleanup_hook(void))(void) {
    void (**result)(void);
    __asm volatile("move.l #__amiga_tls_cleanup_hook, %0" : "=r"(result));
    return result;
}

static inline void (**destructor_hook(void))(void) {
    void (**result)(void);
    __asm volatile("move.l #__amiga_tls_destructor_hook, %0" : "=r"(result));
    return result;
}

static inline u32 exec_base(void) { return *(volatile u32 *)4; }

static inline void forbid(void) {
    register u32 base __asm("a6") = exec_base();
    __asm volatile("jsr (-132, %%a6)" : : "a"(base) : "d0", "d1", "a0", "a1", "cc", "memory");
}

static inline void permit(void) {
    register u32 base __asm("a6") = exec_base();
    __asm volatile("jsr (-138, %%a6)" : : "a"(base) : "d0", "d1", "a0", "a1", "cc", "memory");
}

static inline void *allocate(u32 size) {
    register u32 base __asm("a6") = exec_base();
    register u32 amount __asm("d0") = size;
    register u32 flags __asm("d1") = 0x10001; /* MEMF_PUBLIC | MEMF_CLEAR */
    __asm volatile("jsr (-198, %%a6)" : "+d"(amount), "+d"(flags) : "a"(base) : "a0", "a1", "cc", "memory");
    return (void *)amount;
}

static inline void release(void *memory, u32 size) {
    register u32 base __asm("a6") = exec_base();
    register void *address __asm("a1") = memory;
    register u32 amount __asm("d0") = size;
    __asm volatile("jsr (-210, %%a6)" : "+a"(address), "+d"(amount) : "a"(base) : "d1", "a0", "cc", "memory");
}

/* ExecBase.ThisTask, the public field FindTask(NULL) returns. */
static inline u32 current_task(void) { return *(volatile u32 *)(exec_base() + 276); }

static Task *find_task(u32 id) {
    for (Task *task = state()->tasks; task; task = task->next) {
        if (task->id == id) return task;
    }
    return 0;
}

static Task *current_registered_task(void) {
    u32 id = current_task();
    Task *task = state()->cache;
    if (task && task->id == id) return task;
    forbid();
    task = find_task(id);
    if (task) state()->cache = task;
    permit();
    return task; /* Only this Exec task can unregister its own record. */
}

int __novus_tls_registered(void) { return current_registered_task() != 0; }

static void cleanup(void) {
    struct State *all = state();
    all->cache = 0;
    while (all->tasks) {
        Task *task = all->tasks;
        all->tasks = task->next;
        if (task->values) release(task->values, task->count * sizeof(void *));
        release(task, sizeof(*task));
    }
    if (all->destructors) release(all->destructors, all->capacity * sizeof(void *));
    all->destructors = 0;
    all->keys = all->capacity = 0;
    *cleanup_hook() = 0;
    *destructor_hook() = 0;
}

int __novus_tls_register(void) {
    u32 id = current_task();
    if (current_registered_task()) return 1;
    forbid();
    Task *task = find_task(0); /* A record left by a finished task. */
    if (task) task->id = id;
    permit();
    if (task) return 1;
    task = allocate(sizeof(*task));
    if (!task) return 0;
    task->id = id;
    forbid();
    task->next = state()->tasks;
    state()->tasks = task;
    *cleanup_hook() = cleanup;
    *destructor_hook() = __novus_tls_run_dtors;
    permit();
    return 1;
}

/* Returns the key's index plus one; zero means out of memory. */
void *__novus_tls_create(void (*destructor)(void *)) {
    struct State *all = state();
    for (;;) {
        forbid();
        u32 capacity = all->capacity;
        if (all->keys < capacity) {
            u32 index = all->keys++;
            all->destructors[index] = destructor;
            *cleanup_hook() = cleanup;
            *destructor_hook() = __novus_tls_run_dtors;
            permit();
            return (void *)(index + 1);
        }
        permit();
        u32 larger = capacity + 32;
        void (**table)(void *) = allocate(larger * sizeof(void *));
        if (!table) return 0;
        forbid();
        if (all->capacity != capacity) { /* Another task grew the table first. */
            permit();
            release(table, larger * sizeof(void *));
            continue;
        }
        void (**old)(void *) = all->destructors;
        for (u32 index = 0; index < all->keys; ++index) table[index] = old[index];
        all->destructors = table;
        all->capacity = larger;
        *cleanup_hook() = cleanup;
        permit();
        if (old) release(old, capacity * sizeof(void *));
    }
}

void *__novus_tls_get(void *key) {
    Task *task = current_registered_task();
    u32 index = (u32)key - 1;
    return task && index < task->count ? task->values[index] : 0;
}

int __novus_tls_set(void *key, void *value) {
    Task *task = current_registered_task();
    if (!task) return 1; /* Foreign Exec tasks have no Rust TLS lifetime. */
    u32 index = (u32)key - 1;
    if (index >= task->count) {
        if (!value) return 1;
        u32 count = index + 16;
        void **values = allocate(count * sizeof(void *));
        if (!values) return 0;
        for (u32 at = 0; at < task->count; ++at) values[at] = task->values[at];
        if (task->values) release(task->values, task->count * sizeof(void *));
        task->values = values;
        task->count = count;
    }
    task->values[index] = value;
    return 1;
}

void __novus_tls_discard(void) {
    Task *task = current_registered_task();
    if (!task) return;
    void **values = task->values;
    u32 count = task->count;
    task->values = 0;
    task->count = 0;
    task->id = 0; /* The record stays listed for the next task to reuse. */
    if (values) release(values, count * sizeof(void *));
}

void __novus_tls_run_dtors(void) {
    Task *task = current_registered_task();
    if (!task) return;
    for (u32 round = 0; round < 4; ++round) {
        int ran = 0;
        for (u32 index = 0; index < task->count; ++index) {
            void *value = task->values[index];
            if (!value) continue;
            forbid(); /* Another task may be replacing the table. */
            void (*destructor)(void *) = state()->destructors[index];
            permit();
            if (destructor) {
                task->values[index] = 0;
                destructor(value);
                ran = 1;
            }
        }
        if (!ran) break;
    }
    __novus_tls_discard();
}
