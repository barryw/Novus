/* Process-wide TLS shared by every std copy in one Amiga Hunk. */
typedef unsigned int u32;
typedef struct Key Key;
typedef struct Value Value;
typedef struct Task Task;

struct Key {
    Key *next;
    void (*destructor)(void *);
};
struct Value {
    Value *next;
    Key *key;
    void *value;
};
struct Task {
    Task *next;
    u32 id;
    Value *values;
};

void __novus_tls_run_dtors(void);
struct State { Key *keys; Task *tasks; };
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

static inline u32 current_task(void) {
    register u32 base __asm("a6") = exec_base();
    register void *name __asm("a1") = 0;
    register u32 task __asm("d0");
    __asm volatile("jsr (-294, %%a6)" : "=d"(task), "+a"(name) : "a"(base) : "d1", "a0", "cc", "memory");
    return task;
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

static Task *find_task(u32 id) {
    for (Task *task = state()->tasks; task; task = task->next) {
        if (task->id == id) return task;
    }
    return 0;
}

static Task *current_registered_task(void) {
    u32 id = current_task();
    forbid();
    Task *task = find_task(id);
    permit();
    return task; /* Only this Exec task can unregister its own record. */
}

int __novus_tls_registered(void) { return current_registered_task() != 0; }

static void release_values(Task *task) {
    Value *value = task->values;
    while (value) {
        Value *next = value->next;
        release(value, sizeof(*value));
        value = next;
    }
    release(task, sizeof(*task));
}

static void cleanup(void) {
    while (state()->tasks) {
        Task *task = state()->tasks;
        state()->tasks = task->next;
        release_values(task);
    }
    while (state()->keys) {
        Key *key = state()->keys;
        state()->keys = key->next;
        release(key, sizeof(*key));
    }
    *cleanup_hook() = 0;
    *destructor_hook() = 0;
}

int __novus_tls_register(void) {
    u32 id = current_task();
    forbid();
    int registered = find_task(id) != 0;
    permit();
    if (registered) return 1;
    Task *fresh = allocate(sizeof(*fresh));
    if (!fresh) return 0;
    fresh->id = id;
    forbid();
    if (find_task(id)) {
        permit();
        release(fresh, sizeof(*fresh));
        return 1;
    }
    fresh->next = state()->tasks;
    state()->tasks = fresh;
    *cleanup_hook() = cleanup;
    *destructor_hook() = __novus_tls_run_dtors;
    permit();
    return 1;
}

void *__novus_tls_create(void (*destructor)(void *)) {
    Key *key = allocate(sizeof(*key));
    if (!key) return 0;
    key->destructor = destructor;
    forbid();
    key->next = state()->keys;
    state()->keys = key;
    *cleanup_hook() = cleanup;
    *destructor_hook() = __novus_tls_run_dtors;
    permit();
    return key;
}

void *__novus_tls_get(Key *key) {
    Task *task = current_registered_task();
    if (task) {
        for (Value *entry = task->values; entry; entry = entry->next) {
            if (entry->key == key) return entry->value;
        }
    }
    return 0;
}

int __novus_tls_set(Key *key, void *value) {
    Task *task = current_registered_task();
    if (!task) return 1; /* Foreign Exec tasks have no Rust TLS lifetime. */
    for (Value *entry = task->values; entry; entry = entry->next) {
        if (entry->key == key) {
            entry->value = value;
            return 1;
        }
    }
    if (!value) return 1;
    Value *entry = allocate(sizeof(*entry));
    if (!entry) return 0;
    entry->key = key;
    entry->value = value;
    entry->next = task->values;
    task->values = entry;
    return 1;
}

static Task *unlink_current(void) {
    u32 id = current_task();
    forbid();
    Task **link = &state()->tasks;
    while (*link && (*link)->id != id) link = &(*link)->next;
    Task *task = *link;
    if (task) *link = task->next;
    permit();
    return task;
}

void __novus_tls_discard(void) {
    Task *task = unlink_current();
    if (task) release_values(task);
}

void __novus_tls_run_dtors(void) {
    Task *task = current_registered_task();
    if (!task) return;
    for (u32 round = 0; round < 4; ++round) {
        int ran = 0;
        for (Value *entry = task->values; entry; entry = entry->next) {
            if (entry->value && entry->key->destructor) {
                void *value = entry->value;
                entry->value = 0;
                entry->key->destructor(value);
                ran = 1;
            }
        }
        if (!ran) break;
    }
    __novus_tls_discard();
}
