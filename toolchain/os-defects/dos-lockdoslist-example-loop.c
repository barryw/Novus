/*
 * dos.library Autodoc: the LockDosList() example never ends
 *
 * Library   dos.library Autodoc (NDK 3.2); the behaviour is the same in
 *           dos.library 37, 39, 40 and 47
 *
 * Autodoc   LockDosList gives this example to "search for all volumes of a
 *           specific name":
 *               dl = LockDosList(LDF_VOLUMES|LDF_READ);
 *               while (dl = FindDosEntry(dl,name,LDF_VOLUMES))
 *               { ... }
 *           FindDosEntry says "Starts with the entry dlist", and so it does:
 *           given the entry it returned, it returns that entry again. The
 *           two Autodocs disagree, and the example loops forever once it
 *           finds a volume.
 *
 * Steps     Take the volume name of RAM: from a lock on it. Run the example
 *           loop with that name, stopping it after 10 rounds, and print the
 *           entry each round returns.
 *
 * Expected  (from the example) The RAM: volume once, then NULL.
 *
 * Observed  The same entry every round; without the limit the loop does not
 *           end. A documentation fault: the example should start each search
 *           after the entry found, e.g. FindDosEntry(NextDosEntry(dl,
 *           LDF_VOLUMES), name, LDF_VOLUMES) after the first, or
 *           FindDosEntry should be documented to start after dlist.
 *
 * Seen on   FS-UAE (A1200, 68020, Kickstart 3.2 ROM 47.96, exec 47.7):
 *           dos.library 47.23.
 *           Miggy1200 (AmigaOS 3.2.3, Kickstart 47.115, exec 47.13):
 *           dos.library 47.30.
 *
 * Build     SAS/C:  sc dos-lockdoslist-example-loop.c LINK NOSTACKCHECK
 *           GCC:    m68k-amigaos-gcc -noixemul -o dos-lockdoslist-example-loop dos-lockdoslist-example-loop.c
 *           vbcc:   vc +aos68k -o dos-lockdoslist-example-loop dos-lockdoslist-example-loop.c
 *
 * Run it from a Shell. It prints DEFECT PRESENT or DEFECT ABSENT.
 */

#include <exec/execbase.h>
#include <dos/dos.h>
#include <dos/dosextens.h>
#include <proto/exec.h>
#include <proto/dos.h>

#define LIMIT 10

extern struct ExecBase *SysBase;
extern struct DosLibrary *DOSBase;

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

int main(void)
{
    struct DosList *dl, *found[LIMIT];
    struct FileLock *fl;
    char name[32];
    UBYTE *bstr;
    BPTR lock;
    int i, n;

    ShowLib(&SysBase->LibNode);
    ShowLib(&DOSBase->dl_lib);

    /* The name of the RAM: volume, as its lock's volume entry has it. */
    lock = Lock("RAM:", SHARED_LOCK);
    if (!lock) {
        PutStr("cannot lock RAM:\n");
        return RETURN_FAIL;
    }
    fl = (struct FileLock *)BADDR(lock);
    bstr = (UBYTE *)BADDR(((struct DosList *)BADDR(fl->fl_Volume))->dol_Name);
    for (i = 0; i < bstr[0] && i < 31; i++)
        name[i] = bstr[i + 1];
    name[i] = 0;
    UnLock(lock);

    /* The Autodoc's example, stopped after LIMIT rounds. */
    n = 0;
    dl = LockDosList(LDF_VOLUMES | LDF_READ);
    while (n < LIMIT && (dl = FindDosEntry(dl, name, LDF_VOLUMES)))
        found[n++] = dl;
    UnLockDosList(LDF_VOLUMES | LDF_READ);

    for (i = 0; i < n && found[i] == found[0]; i++)
        ;
    Printf("volume name \"%s\"; the loop ran %ld rounds%s\n", (LONG)name, (LONG)n, (LONG)(n == LIMIT ? " (stopped)" : ""));
    if (n)
        Printf("FindDosEntry returned $%08lx in rounds 1 to %ld\n", (LONG)found[0], (LONG)i);
    if (n >= 2 && found[1] == found[0]) {
        PutStr("DEFECT PRESENT\n");
        return RETURN_WARN;
    }
    PutStr("DEFECT ABSENT\n");
    return RETURN_OK;
}
