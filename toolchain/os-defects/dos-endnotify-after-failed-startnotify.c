/*
 * dos.library: EndNotify() after a StartNotify() that failed sends its
 * packet to message port NULL
 *
 * Library   dos.library 47 (Kickstart 3.2)
 *
 * Autodoc   EndNotify: "Removes a notification request.  Safe to call even
 *           if StartNotify() failed."
 *
 * Steps     For each name (NIL:, then a device that does not exist, with
 *           requesters off), fill a NotifyRequest for NRF_SEND_SIGNAL and
 *           call StartNotify(); it fails and nr_Handler stays NULL. Then
 *           EndNotify() on the same request.
 *
 * Expected  EndNotify() returns and does nothing.
 *
 * Observed  EndNotify() sends ACTION_REMOVE_NOTIFY to nr_Handler without
 *           looking at it: exec PutMsg() is called with port NULL, which
 *           treats the memory at address 0 as a MsgPort (links the message
 *           into a list there and signals or causes whatever it finds).
 *           Kickstart 3.2 ROM, A1200: EndNotify ($FA31F0) passes nr_Handler
 *           to its packet routine ($FA4380), which calls PutMsg() at
 *           $F9DE64. The guard below sees the call for both names, from
 *           $00F9DE68 (3.2) and from $00F9DE40 (3.2.3). Run with CRASH to
 *           make the call without the guard: under FS-UAE (3.2) the program
 *           did not return; on the Miggy1200 (3.2.3) the screen went black
 *           within 20 seconds and the machine started again.
 *
 * Seen on   FS-UAE (A1200, 68020, Kickstart 3.2 ROM 47.96, exec 47.7):
 *           dos.library 47.23.
 *           Miggy1200 (AmigaOS 3.2.3, Kickstart 47.115, exec 47.13):
 *           dos.library 47.30.
 *
 * How       So that the program can show the call rather than suffer it,
 *           SetFunction() puts a guard on exec's PutMsg() while EndNotify()
 *           runs. A PutMsg() by this task to port NULL whose message
 *           carries a DosPacket is counted, its return address and packet
 *           type recorded, and answered as a handler would (dp_Res1
 *           DOSTRUE, message put on the packet's reply port); every other
 *           call goes on to the original. The guard (GuardCode, below) is
 *           copied into memory of its own, where it keeps its counters, and
 *           is removed at the end.
 *
 * Build     SAS/C:  sc dos-endnotify-after-failed-startnotify.c LINK NOSTACKCHECK
 *           GCC:    m68k-amigaos-gcc -noixemul -o dos-endnotify-after-failed-startnotify dos-endnotify-after-failed-startnotify.c
 *           vbcc:   vc +aos68k -o dos-endnotify-after-failed-startnotify dos-endnotify-after-failed-startnotify.c
 *           The guard is 68020 machine code in a UWORD array, so the file
 *           needs no assembler and no compiler's inline assembly; its source
 *           is beside each word.
 *
 * Run it from a Shell. It prints DEFECT PRESENT or DEFECT ABSENT. With the
 * argument CRASH it calls EndNotify() without the guard: reboot afterwards.
 */

#include <exec/execbase.h>
#include <exec/memory.h>
#include <exec/tasks.h>
#include <dos/dos.h>
#include <dos/dosextens.h>
#include <dos/notify.h>
#include <dos/rdargs.h>
#include <proto/exec.h>
#include <proto/dos.h>

extern struct ExecBase *SysBase;
extern struct DosLibrary *DOSBase;

#define LVO_PutMsg (-366)

/* At the end of the copy of GuardCode. */
struct Ctl {
    struct Task *target;    /* whose calls are guarded              */
    ULONG count;            /* PutMsg() calls with port NULL        */
    ULONG caller;           /* the first one's return address       */
    ULONG old;              /* the PutMsg() patched                 */
    ULONG type;             /* the first one's dp_Type              */
};

static const UWORD GuardCode[] = {
    /* PatchPutMsg: A0 port, A1 message, A6 SysBase */
    0x2008,                 /*    move.l  a0,d0                              */
    0x6644,                 /*    bne.s   old            ; a port: as before */
    0x41fa, 0x004a,         /*    lea     ctl(pc),a0                         */
    0x202e, 0x0114,         /*    move.l  276(a6),d0     ; ThisTask          */
    0xb090,                 /*    cmp.l   (a0),d0                            */
    0x6636,                 /*    bne.s   null           ; another task      */
    0x2029, 0x000a,         /*    move.l  10(a1),d0      ; ln_Name: packet   */
    0x6730,                 /*    beq.s   null                               */
    0x52a8, 0x0004,         /*    addq.l  #1,4(a0)       ; count             */
    0x2f09,                 /*    move.l  a1,-(sp)                           */
    0x2240,                 /*    movea.l d0,a1                              */
    0x4aa8, 0x0008,         /*    tst.l   8(a0)          ; first?            */
    0x660c,                 /*    bne.s   reply                              */
    0x216f, 0x0004, 0x0008, /*    move.l  4(sp),8(a0)    ; return address    */
    0x2169, 0x0008, 0x0010, /*    move.l  8(a1),16(a0)   ; dp_Type           */
    0x70ff,                 /* reply: moveq #-1,d0                           */
    0x2340, 0x000c,         /*    move.l  d0,12(a1)      ; dp_Res1 DOSTRUE   */
    0x42a9, 0x0010,         /*    clr.l   16(a1)         ; dp_Res2 0         */
    0x2069, 0x0004,         /*    movea.l 4(a1),a0       ; dp_Port: reply    */
    0x225f,                 /*    movea.l (sp)+,a1       ; the message       */
    0x2f3a, 0x001a,         /*    move.l  ctl+12(pc),-(sp)                   */
    0x4e75,                 /*    rts                    ; old PutMsg()      */
    0x91c8,                 /* null: suba.l a0,a0        ; port NULL again   */
    0x2f3a, 0x0012,         /* old: move.l ctl+12(pc),-(sp)                  */
    0x4e75,                 /*    rts                                        */
    0x4e71                  /*    nop                    ; ctl long-aligned  */
    /* ctl (word 40): struct Ctl */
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

/* StartNotify() on name; if it failed, EndNotify(). TRUE if EndNotify()
 * put a message to port NULL (only counted while the guard is on). */
static BOOL Try(const char *name, BYTE signal, struct Ctl *ctl)
{
    struct NotifyRequest nr;
    LONG ok, error;
    UBYTE *p;
    ULONG n;

    for (p = (UBYTE *)&nr, n = 0; n < sizeof(nr); n++)
        p[n] = 0;
    nr.nr_Name = (STRPTR)name;
    nr.nr_Flags = NRF_SEND_SIGNAL;
    nr.nr_stuff.nr_Signal.nr_Task = FindTask(NULL);
    nr.nr_stuff.nr_Signal.nr_SignalNum = (UBYTE)signal;
    ok = StartNotify(&nr);
    error = IoErr();
    Printf("StartNotify(\"%s\") = %ld, IoErr %ld, nr_Handler $%08lx\n", (LONG)name, ok, error, (LONG)nr.nr_Handler);
    if (ok) {
        EndNotify(&nr);
        PutStr("  StartNotify() succeeded: not the case looked for\n");
        return FALSE;
    }
    if (!ctl) {
        PutStr("  EndNotify() without the guard...\n");
        Flush(Output());
        EndNotify(&nr);
        PutStr("  EndNotify() returned\n");
        return FALSE;
    }
    ctl->count = ctl->caller = ctl->type = 0;
    EndNotify(&nr);
    if (ctl->count) {
        Printf("  EndNotify(): %ld PutMsg() to port NULL, from $%08lx,\n", (LONG)ctl->count, (LONG)ctl->caller);
        Printf("  packet type %ld%s\n", (LONG)ctl->type,
               (LONG)(ctl->type == ACTION_REMOVE_NOTIFY ? " (ACTION_REMOVE_NOTIFY)" : ""));
        return TRUE;
    }
    PutStr("  EndNotify() returned without a PutMsg() to port NULL\n");
    return FALSE;
}

int main(void)
{
    struct Process *me = (struct Process *)FindTask(NULL);
    APTR window = me->pr_WindowPtr;
    LONG crash = 0;
    struct RDArgs *rda;
    struct Ctl *ctl;
    UBYTE *code;
    APTR was;
    BYTE signal;
    BOOL present;

    rda = ReadArgs("CRASH/S", &crash, NULL);
    if (!rda) {
        PrintFault(IoErr(), NULL);
        return RETURN_FAIL;
    }
    FreeArgs(rda);
    ShowLib(&SysBase->LibNode);
    ShowLib(&DOSBase->dl_lib);
    signal = AllocSignal(-1);
    if (signal < 0) {
        PutStr("no signal\n");
        return RETURN_FAIL;
    }
    me->pr_WindowPtr = (APTR)-1;    /* no "insert volume" requester */

    if (crash) {
        Try("NIL:", signal, NULL);
        me->pr_WindowPtr = window;
        FreeSignal(signal);
        return RETURN_OK;
    }

    code = (UBYTE *)AllocMem(sizeof(GuardCode) + sizeof(struct Ctl), MEMF_PUBLIC | MEMF_CLEAR);
    if (!code) {
        PutStr("no memory\n");
        FreeSignal(signal);
        return RETURN_FAIL;
    }
    CopyMem((APTR)GuardCode, code, sizeof(GuardCode));
    CacheClearU();
    ctl = (struct Ctl *)(code + sizeof(GuardCode));
    ctl->target = &me->pr_Task;
    /* Disable(): interrupt code may call PutMsg() before ctl->old is set. */
    Disable();
    ctl->old = (ULONG)SetFunction(&SysBase->LibNode, LVO_PutMsg, (ULONG (*)())code);
    Enable();

    present = Try("NIL:", signal, ctl);
    if (Try("NOSUCHDEVICE:file", signal, ctl))
        present = TRUE;

    Disable();
    was = SetFunction(&SysBase->LibNode, LVO_PutMsg, (ULONG (*)())ctl->old);
    if (was != (APTR)code)      /* patched again since: put that back */
        SetFunction(&SysBase->LibNode, LVO_PutMsg, (ULONG (*)())was);
    Enable();
    me->pr_WindowPtr = window;
    FreeSignal(signal);
    if (was == (APTR)code) {
        Delay(50);              /* a task preempted in the guard leaves it */
        FreeMem(code, sizeof(GuardCode) + sizeof(struct Ctl));
    } else {
        PutStr("another program patched PutMsg() meanwhile: the guard stays\n");
    }

    if (present) {
        PutStr("DEFECT PRESENT\n");
        return RETURN_WARN;
    }
    PutStr("DEFECT ABSENT\n");
    return RETURN_OK;
}
