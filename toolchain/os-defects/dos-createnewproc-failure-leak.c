/*
 * dos.library: CreateNewProc() that cannot copy the caller's local variables
 * returns NULL and keeps the new Process, its stack and a MemList
 *
 * Library   dos.library 47 (Kickstart 3.2)
 *
 * Autodoc   CreateNewProc, RESULT: "process - The created process, or NULL.
 *           Note that if it returns NULL, you must free any items that were
 *           passed in via tags, such as if you passed in a new current
 *           directory with NP_CurrentDir." Nothing else is said to stay
 *           allocated. NP_CopyVars "Copy local shell variables" defaults to
 *           TRUE.
 *
 * Steps     CreateNewProc() with NP_Entry, NP_Name and NP_StackSize 16384
 *           only, from a Shell, AvailMem(MEMF_ANY) before and after. A
 *           process that is made returns at once; the program waits until it
 *           has gone before it measures.
 *           1. Real low memory: a local variable (SetVar GVF_LOCAL_ONLY) so
 *              large that no free block can hold a copy of it, while there is
 *              plenty of memory for the Process.
 *           2. Fault injection: once counting the AllocMem() and AllocVec()
 *              calls this task makes during CreateNewProc(), then once for
 *              each, making just that call fail.
 *           3. As 2, with NP_CopyVars FALSE.
 *
 * How       Before each measurement an AllocMem() that cannot succeed makes
 *           exec's low-memory handlers expunge what they can, so that the
 *           failure being tested does not free memory while it is measured.
 *           Steps 2 and 3: SetFunction() puts a wrapper on exec's AllocMem()
 *           and AllocVec(). It counts the calls made by this task while it
 *           is armed and returns NULL for the chosen one, recording its size,
 *           requirements and return address; every other call goes on to the
 *           original. The wrapper (FaultCode, below) is copied into memory of
 *           its own, where it keeps its counters, and is removed at the end.
 *
 * Expected  Whenever CreateNewProc() returns NULL, AvailMem() is as before.
 *
 * Observed  1. NULL, and 16656 bytes lost: the Process with its stack
 *              (16632 bytes, one AllocMem) and a 24-byte MemList.
 *           2. The same 16656 bytes are lost when any allocation made to copy
 *              a local variable fails: for each variable an AllocVec() of the
 *              LocalVar and its name (and the AllocMem() inside it), and an
 *              AllocMem() of its value. When an earlier allocation fails,
 *              nothing is lost; when a later one fails, the process is made.
 *           3. Nothing is lost whichever allocation fails.
 *           That is dos.library 47.23. With 47.30 (AmigaOS 3.2.3) every NULL
 *           result loses 264 bytes more, also when the first allocation
 *           fails and with NP_CopyVars FALSE: 16920 bytes in 1 and 2, 264
 *           in 3. Where the 264 bytes go was not traced.
 *
 * Seen on   FS-UAE (A1200, 68020, Kickstart 3.2 ROM 47.96, exec 47.7):
 *           dos.library 47.23.
 *           Miggy1200 (AmigaOS 3.2.3, Kickstart 47.115, exec 47.13):
 *           dos.library 47.30.
 *
 * Build     SAS/C:  sc dos-createnewproc-failure-leak.c LINK NOSTACKCHECK
 *           GCC:    m68k-amigaos-gcc -noixemul -o dos-createnewproc-failure-leak dos-createnewproc-failure-leak.c
 *           vbcc:   vc +aos68k -o dos-createnewproc-failure-leak dos-createnewproc-failure-leak.c
 *           The wrapper is 68020 machine code in a UWORD array, so the file
 *           needs no assembler and no compiler's inline assembly; its source
 *           is beside each word.
 *
 * Run it from a Shell (the Shell's own variables, such as RC and Result2,
 * are local variables). It prints DEFECT PRESENT or DEFECT ABSENT. The memory
 * it shows lost stays lost until a reboot.
 */

#include <exec/execbase.h>
#include <exec/memory.h>
#include <exec/tasks.h>
#include <dos/dos.h>
#include <dos/dosextens.h>
#include <dos/dostags.h>
#include <dos/var.h>
#include <proto/exec.h>
#include <proto/dos.h>

extern struct ExecBase *SysBase;
extern struct DosLibrary *DOSBase;

#define STACK 16384
#define NAME  "createnewproc-repro"
#define LVO_AllocMem (-198)
#define LVO_AllocVec (-684)

/* At the end of the copy of FaultCode. */
struct Ctl {
    struct Task *target;    /* whose calls are counted                    */
    ULONG countdown;        /* 0: off; the call that brings it to 0 fails */
    ULONG counted;          /* calls counted                              */
    ULONG kind;             /* failed call: 1 AllocMem, 2 AllocVec        */
    ULONG size, flags;      /* its D0 and D1                              */
    ULONG caller;           /* its return address                         */
    ULONG oldMem, oldVec;   /* the functions patched                      */
};

static const UWORD FaultCode[] = {
    /* PatchAllocMem (word 0) */
    0x41fa, 0x006a,         /*    lea     ctl(pc),a0                         */
    0x4aa8, 0x0004,         /*    tst.l   4(a0)            ; armed?          */
    0x671c,                 /*    beq.s   old1                               */
    0x226e, 0x0114,         /*    movea.l 276(a6),a1       ; ThisTask        */
    0xb3d0,                 /*    cmpa.l  (a0),a1          ; target?         */
    0x6614,                 /*    bne.s   old1                               */
    0x52a8, 0x0008,         /*    addq.l  #1,8(a0)         ; counted         */
    0x53a8, 0x0004,         /*    subq.l  #1,4(a0)         ; countdown       */
    0x660a,                 /*    bne.s   old1                               */
    0x217c, 0x0000, 0x0001, 0x000c, /* move.l #1,12(a0)    ; kind AllocMem   */
    0x6032,                 /*    bra.s   fail                               */
    0x2068, 0x001c,         /* old1: movea.l 28(a0),a0     ; old AllocMem    */
    0x4ed0,                 /*    jmp     (a0)                               */
    /* PatchAllocVec (word 22) */
    0x41fa, 0x003e,         /*    lea     ctl(pc),a0                         */
    0x4aa8, 0x0004,         /*    tst.l   4(a0)                              */
    0x671c,                 /*    beq.s   old2                               */
    0x226e, 0x0114,         /*    movea.l 276(a6),a1                         */
    0xb3d0,                 /*    cmpa.l  (a0),a1                            */
    0x6614,                 /*    bne.s   old2                               */
    0x52a8, 0x0008,         /*    addq.l  #1,8(a0)                           */
    0x53a8, 0x0004,         /*    subq.l  #1,4(a0)                           */
    0x660a,                 /*    bne.s   old2                               */
    0x217c, 0x0000, 0x0002, 0x000c, /* move.l #2,12(a0)    ; kind AllocVec   */
    0x6006,                 /*    bra.s   fail                               */
    0x2068, 0x0020,         /* old2: movea.l 32(a0),a0     ; old AllocVec    */
    0x4ed0,                 /*    jmp     (a0)                               */
    /* fail (word 44) */
    0x2140, 0x0010,         /*    move.l  d0,16(a0)        ; size            */
    0x2141, 0x0014,         /*    move.l  d1,20(a0)        ; requirements    */
    0x2157, 0x0018,         /*    move.l  (sp),24(a0)      ; return address  */
    0x7000,                 /*    moveq   #0,d0            ; NULL            */
    0x4e75,                 /*    rts                                        */
    /* Entry (word 52): the new process returns at once */
    0x7000,                 /*    moveq   #0,d0                              */
    0x4e75                  /*    rts                                        */
    /* ctl (word 54): struct Ctl */
};

/* The wrapper's counters and the tags for CreateNewProc(). */
struct Test {
    struct Ctl *ctl;
    struct TagItem tags[5];
};

static void ShowLib(struct Library *lib)
{
    char id[80];
    const char *s = lib->lib_IdString ? (const char *)lib->lib_IdString : "";
    int i;

    for (i = 0; i < 79 && s[i] && s[i] != '\r' && s[i] != '\n'; i++)
        id[i] = s[i];
    id[i] = 0;
    Printf("%s %ld.%ld, %s\n", (LONG)lib->lib_Node.ln_Name, (LONG)lib->lib_Version, (LONG)lib->lib_Revision, (LONG)id);
}

/* Has exec's low-memory handlers expunge what they can now, so that a
 * failing allocation does not free memory while it is measured. */
static void Expunge(void)
{
    APTR mem = AllocMem(0x7FFFFFF0, MEMF_PUBLIC);

    if (mem)
        FreeMem(mem, 0x7FFFFFF0);
}

/* Waits up to five seconds for the process to have gone; TRUE if it has. */
static BOOL Gone(void)
{
    struct Task *t;
    int i;

    for (i = 0; i < 250; i++) {
        Forbid();
        t = FindTask(NAME);
        Permit();
        if (!t)
            return TRUE;
        Delay(1);
    }
    return FALSE;
}

/* CreateNewProc() with the countdown given (0: no fault); the bytes it
 * lost, -1 if a process it made did not end. *made: whether it made one. */
static LONG Create(struct Test *t, ULONG countdown, BOOL *made)
{
    struct Process *p;
    ULONG before;

    Delay(5);
    Expunge();
    t->ctl->counted = 0;
    t->ctl->kind = 0;
    before = AvailMem(MEMF_ANY);
    t->ctl->countdown = countdown;
    p = CreateNewProc(t->tags);
    t->ctl->countdown = 0;
    *made = p ? TRUE : FALSE;
    if (!Gone())
        return -1;
    Delay(5);
    return (LONG)(before - AvailMem(MEMF_ANY));
}

/* Step 1. The bytes lost; -2 if the low memory could not be arranged. */
static LONG LowMemory(struct Test *t, BOOL *made, ULONG *size, ULONG *largest)
{
    UBYTE *value;
    ULONG before;
    struct Process *p;
    LONG lost = -2;

    Expunge();
    *size = AvailMem(MEMF_LARGEST) / 2;
    if (*size < 262144)
        return -2;
    *size -= 65536;
    value = (UBYTE *)AllocMem(*size, MEMF_ANY);
    if (!value)
        return -2;
    if (SetVar(NAME, value, (LONG)*size, GVF_LOCAL_ONLY | GVF_BINARY_VAR)) {
        *largest = AvailMem(MEMF_LARGEST);
        if (*largest < *size && *largest > STACK + 65536) {
            Delay(5);
            Expunge();
            before = AvailMem(MEMF_ANY);
            p = CreateNewProc(t->tags);
            *made = p ? TRUE : FALSE;
            if (Gone()) {
                Delay(5);
                lost = (LONG)(before - AvailMem(MEMF_ANY));
            } else {
                lost = -1;
            }
        }
        DeleteVar(NAME, GVF_LOCAL_ONLY);
    }
    FreeMem(value, *size);
    return lost;
}

/* Steps 2 and 3: each call made to fail in turn; the most lost by a NULL
 * result, or -1 if the test went wrong. */
static LONG Faults(struct Test *t, BOOL print)
{
    struct Ctl *ctl = t->ctl;
    ULONG calls, n, made = 0, nulls = 0;
    LONG lost, worst = 0;
    BOOL p;

    lost = Create(t, 0x7fffffff, &p);
    calls = ctl->counted;
    if (lost == -1 || !p) {
        PutStr("  CreateNewProc() failed without a fault: test not valid\n");
        return -1;
    }
    for (n = 1; n <= calls; n++) {
        lost = Create(t, n, &p);
        if (lost == -1) {
            PutStr("  the process did not end: test not valid\n");
            return -1;
        }
        if (p) {
            made++;
            continue;
        }
        nulls++;
        if (lost > worst)
            worst = lost;
        if (print)
            Printf("  %2ld %s(%5ld,$%05lx) from $%08lx fails: NULL, %5ld lost\n", (LONG)n,
                   (LONG)(ctl->kind == 2 ? "AllocVec" : "AllocMem"), (LONG)ctl->size, (LONG)ctl->flags,
                   (LONG)ctl->caller, lost);
    }
    Printf("  %ld calls: %ld failed CreateNewProc() (NULL), %ld did not\n", (LONG)calls, (LONG)nulls, (LONG)made);
    return worst;
}

int main(void)
{
    struct Test t;
    struct Ctl *ctl;
    UBYTE *code;
    APTR mem, vec;
    ULONG size = 0, largest = 0;
    LONG low, all, novars;
    BOOL made = FALSE;

    ShowLib(&SysBase->LibNode);
    ShowLib(&DOSBase->dl_lib);

    code = (UBYTE *)AllocMem(sizeof(FaultCode) + sizeof(struct Ctl), MEMF_PUBLIC | MEMF_CLEAR);
    if (!code) {
        PutStr("no memory\n");
        return RETURN_FAIL;
    }
    CopyMem((APTR)FaultCode, code, sizeof(FaultCode));
    CacheClearU();
    ctl = t.ctl = (struct Ctl *)(code + sizeof(FaultCode));
    ctl->target = FindTask(NULL);

    t.tags[0].ti_Tag = NP_Entry;      t.tags[0].ti_Data = (ULONG)(code + 2 * 52);
    t.tags[1].ti_Tag = NP_Name;       t.tags[1].ti_Data = (ULONG)NAME;
    t.tags[2].ti_Tag = NP_StackSize;  t.tags[2].ti_Data = STACK;
    t.tags[3].ti_Tag = TAG_DONE;      t.tags[3].ti_Data = 0;
    t.tags[4].ti_Tag = TAG_DONE;      t.tags[4].ti_Data = 0;

    /* Once first: what is allocated the first time only stays. */
    if (Create(&t, 0, &made) == -1 || !made) {
        PutStr("CreateNewProc() failed: test not valid\n");
        FreeMem(code, sizeof(FaultCode) + sizeof(struct Ctl));
        return RETURN_FAIL;
    }

    Printf("CreateNewProc(NP_Entry, NP_Name, NP_StackSize %ld):\n", (LONG)STACK);
    low = LowMemory(&t, &made, &size, &largest);
    if (low == -2)
        PutStr("1. low memory could not be arranged: skipped\n");
    else
        Printf("1. local variable of %ld bytes, largest free block %ld:\n   %s, %ld bytes lost\n", (LONG)size,
               (LONG)largest, (LONG)(made ? "process made" : "NULL"), low);

    Forbid();
    ctl->oldMem = (ULONG)SetFunction(&SysBase->LibNode, LVO_AllocMem, (ULONG (*)())code);
    ctl->oldVec = (ULONG)SetFunction(&SysBase->LibNode, LVO_AllocVec, (ULONG (*)())(code + 2 * 22));
    Permit();
    PutStr("2. each AllocMem()/AllocVec() made to fail in turn:\n");
    all = Faults(&t, TRUE);
    t.tags[3].ti_Tag = NP_CopyVars;   t.tags[3].ti_Data = FALSE;
    PutStr("3. the same with NP_CopyVars FALSE:\n");
    novars = Faults(&t, FALSE);
    Forbid();
    mem = SetFunction(&SysBase->LibNode, LVO_AllocMem, (ULONG (*)())ctl->oldMem);
    vec = SetFunction(&SysBase->LibNode, LVO_AllocVec, (ULONG (*)())ctl->oldVec);
    if (mem != (APTR)code)      /* patched again since: put that back */
        SetFunction(&SysBase->LibNode, LVO_AllocMem, (ULONG (*)())mem);
    if (vec != (APTR)(code + 2 * 22))
        SetFunction(&SysBase->LibNode, LVO_AllocVec, (ULONG (*)())vec);
    Permit();
    if (mem == (APTR)code && vec == (APTR)(code + 2 * 22))
        FreeMem(code, sizeof(FaultCode) + sizeof(struct Ctl));
    else
        PutStr("another program patched AllocMem()/AllocVec() meanwhile: the wrapper stays\n");

    if (low == -1 || all < 0 || novars < 0)
        return RETURN_FAIL;
    Printf("most lost by a NULL result: 1. %ld  2. %ld  3. %ld bytes\n", low < 0 ? 0 : low, all, novars);
    if ((low >= 24 && !made) || all >= 24) {
        PutStr("DEFECT PRESENT\n");
        return RETURN_WARN;
    }
    PutStr("DEFECT ABSENT\n");
    return RETURN_OK;
}
