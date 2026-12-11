/*
 * dos.library: AssignLate() and AssignPath() with a name of 31 or more
 * characters fail and lose 16 bytes each time
 *
 * Library   dos.library 47 (Kickstart 3.2)
 *
 * Autodoc   AssignLate, AssignPath: "success - Success/failure indicator of
 *           the operation". The Autodocs give no longest name.
 *
 * Steps     100 times each, AvailMem(MEMF_ANY) before and after, with a
 *           31-character name: AssignLock(name, Lock("RAM:")) and UnLock()
 *           of the lock after the failure; AssignLock(name, 0);
 *           AssignLate(name, "RAM:"); AssignPath(name, "RAM:"). Then, for
 *           comparison, with a 30-character name, which succeeds and is
 *           removed with AssignLock(name, 0).
 *
 * Expected  The 31-character name is refused or accepted; either way no
 *           memory is lost.
 *
 * Observed  All four fail with IoErr() 210 (ERROR_INVALID_COMPONENT_NAME).
 *           AssignLate() and AssignPath() lose 16 bytes each time;
 *           AssignLock() loses nothing. The 30-character name loses
 *           nothing.
 *
 * Seen on   FS-UAE (A1200, 68020, Kickstart 3.2 ROM 47.96, exec 47.7):
 *           dos.library 47.23.
 *           Miggy1200 (AmigaOS 3.2.3, Kickstart 47.115, exec 47.13):
 *           dos.library 47.30.
 *
 * Build     SAS/C:  sc dos-assign-long-name-leak.c LINK NOSTACKCHECK
 *           GCC:    m68k-amigaos-gcc -noixemul -o dos-assign-long-name-leak dos-assign-long-name-leak.c
 *           vbcc:   vc +aos68k -o dos-assign-long-name-leak dos-assign-long-name-leak.c
 *
 * Run it from a Shell. It prints DEFECT PRESENT or DEFECT ABSENT. It leaves
 * no assign behind.
 */

#include <exec/execbase.h>
#include <exec/memory.h>
#include <dos/dos.h>
#include <proto/exec.h>
#include <proto/dos.h>

#define ROUNDS 100

extern struct ExecBase *SysBase;
extern struct DosLibrary *DOSBase;

/* 31 and 30 characters. */
static const char LongName[]  = "NovusAssignNameOf31Characters01";
static const char ShortName[] = "NovusAssignNameOf30Characters0";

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

/* One call of the kind given; TRUE if it succeeded, the assign then removed. */
static BOOL Assign(int kind, const char *name, LONG *error)
{
    BPTR lock;
    BOOL ok;

    switch (kind) {
    case 0:
        lock = Lock("RAM:", SHARED_LOCK);
        if (!lock)
            return FALSE;
        ok = AssignLock((STRPTR)name, lock);
        *error = IoErr();
        if (!ok)
            UnLock(lock);
        break;
    case 1:
        ok = AssignLock((STRPTR)name, 0);   /* nothing to cancel */
        *error = IoErr();
        return ok;
    case 2:
        ok = AssignLate((STRPTR)name, "RAM:");
        *error = IoErr();
        break;
    default:
        ok = AssignPath((STRPTR)name, "RAM:");
        *error = IoErr();
        break;
    }
    if (ok)
        AssignLock((STRPTR)name, 0);
    return ok;
}

/* Bytes lost over ROUNDS calls; how many succeeded and the last IoErr(). */
static LONG Lost(int kind, const char *name, LONG *succeeded, LONG *error)
{
    ULONG before = 0;
    LONG i;

    *succeeded = 0;
    for (i = -5; i < ROUNDS; i++) {
        if (i == 0) {
            before = AvailMem(MEMF_ANY);
            *succeeded = 0;
        }
        if (Assign(kind, name, error))
            ++*succeeded;
    }
    return (LONG)(before - AvailMem(MEMF_ANY));
}

int main(void)
{
    static const char *const call[] = { "AssignLock(name,lock)", "AssignLock(name,0)", "AssignLate", "AssignPath" };
    LONG lost, ok, error;
    BOOL present = FALSE;
    int kind;

    ShowLib(&SysBase->LibNode);
    ShowLib(&DOSBase->dl_lib);

    Printf("%ld calls each, %ld-character name \"%s\":\n", (LONG)ROUNDS, (LONG)sizeof(LongName) - 1, (LONG)LongName);
    for (kind = 0; kind < 4; kind++) {
        lost = Lost(kind, LongName, &ok, &error);
        Printf("%-21s %3ld succeeded, IoErr %ld, %5ld bytes lost\n", (LONG)call[kind], ok, error, lost);
        if (lost >= 8 * ROUNDS)
            present = TRUE;
    }
    Printf("For comparison, %ld characters, \"%s\":\n", (LONG)sizeof(ShortName) - 1, (LONG)ShortName);
    for (kind = 0; kind < 4; kind++) {
        if (kind == 1)
            continue;
        lost = Lost(kind, ShortName, &ok, &error);
        Printf("%-21s %3ld succeeded, %5ld bytes lost\n", (LONG)call[kind], ok, lost);
    }
    if (present) {
        PutStr("DEFECT PRESENT\n");
        return RETURN_WARN;
    }
    PutStr("DEFECT ABSENT\n");
    return RETURN_OK;
}
