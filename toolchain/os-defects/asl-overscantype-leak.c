/*
 * asl.library: a screen mode request with ASLSM_DoOverscanType that finds
 * no mode loses 32 bytes per call
 *
 * Library   asl.library 47.11 (AmigaOS 3.2)
 *
 * Autodoc   AslRequest: FALSE with IoErr() ERROR_NO_MORE_ENTRIES "indicates
 *           no modes were available for display in the screen mode
 *           requester". Nothing says memory is kept.
 *
 * Steps     AllocAslRequest(ASL_ScreenModeRequest), then AslRequest() with
 *           ASLSM_MinWidth and ASLSM_MinHeight 0x70000000 and ASLSM_MinDepth
 *           200, which no display mode meets, so the request returns FALSE
 *           at once with ERROR_NO_MORE_ENTRIES and no window opens; then
 *           FreeAslRequest(). 100 times with ASLSM_DoOverscanType FALSE and
 *           100 times with it TRUE, AvailMem(MEMF_ANY) before and after each
 *           100.
 *
 * Expected  No memory lost either way.
 *
 * Observed  With ASLSM_DoOverscanType TRUE, 32 bytes are lost per request
 *           and FreeAslRequest() does not give them back. With it FALSE,
 *           nothing is lost.
 *
 * Seen on   FS-UAE (A1200, 68020, Kickstart 3.2 ROM 47.96, exec 47.7):
 *           asl.library 47.11.
 *           Miggy1200 (AmigaOS 3.2.3, Kickstart 47.115, exec 47.13):
 *           asl.library 47.11.
 *
 * Build     SAS/C:  sc asl-overscantype-leak.c LINK NOSTACKCHECK
 *           GCC:    m68k-amigaos-gcc -noixemul -o asl-overscantype-leak asl-overscantype-leak.c
 *           vbcc:   vc +aos68k -o asl-overscantype-leak asl-overscantype-leak.c
 *
 * Run it from a Shell. It prints DEFECT PRESENT or DEFECT ABSENT.
 */

#include <exec/execbase.h>
#include <exec/memory.h>
#include <dos/dos.h>
#include <utility/tagitem.h>
#include <libraries/asl.h>
#include <proto/exec.h>
#include <proto/dos.h>
#include <proto/asl.h>

#define ROUNDS 100

extern struct ExecBase *SysBase;
struct Library *AslBase;

static void ShowLib(struct Library *lib)
{
    char id[80];
    const char *s = lib->lib_IdString ? (const char *)lib->lib_IdString : "";
    int i;

    for (i = 0; i < 79 && s[i] && s[i] != '\r' && s[i] != '\n'; i++)
        id[i] = s[i];
    id[i] = 0;
    Printf("%s %ld.%ld, %s\n",(LONG)lib->lib_Node.ln_Name, (LONG)lib->lib_Version, (LONG)lib->lib_Revision, (LONG)id);
}

/* Bytes AvailMem() lost over ROUNDS allocate/request/free cycles, and the
 * request's IoErr(). FALSE if a request could not be made or succeeded. */
static BOOL Lost(ULONG overscan, LONG *lost, LONG *error)
{
    struct TagItem tags[5];
    struct ScreenModeRequester *req;
    ULONG before = 0;
    LONG i;

    tags[0].ti_Tag = ASLSM_MinWidth;        tags[0].ti_Data = 0x70000000;
    tags[1].ti_Tag = ASLSM_MinHeight;       tags[1].ti_Data = 0x70000000;
    tags[2].ti_Tag = ASLSM_MinDepth;        tags[2].ti_Data = 200;
    tags[3].ti_Tag = ASLSM_DoOverscanType;  tags[3].ti_Data = overscan;
    tags[4].ti_Tag = TAG_DONE;              tags[4].ti_Data = 0;

    /* Five rounds first, so that whatever asl.library keeps is in place. */
    for (i = -5; i < ROUNDS; i++) {
        if (i == 0)
            before = AvailMem(MEMF_ANY);
        req = (struct ScreenModeRequester *)AllocAslRequest(ASL_ScreenModeRequest, NULL);
        if (!req)
            return FALSE;
        if (AslRequest(req, tags)) {
            FreeAslRequest(req);
            return FALSE;
        }
        *error = IoErr();
        FreeAslRequest(req);
    }
    *lost = (LONG)(before - AvailMem(MEMF_ANY));
    return TRUE;
}

int main(void)
{
    LONG off = 0, on = 0, errorOff = 0, errorOn = 0;
    BOOL valid;

    AslBase = OpenLibrary("asl.library", 38);
    if (!AslBase) {
        PutStr("needs asl.library 38\n");
        return RETURN_FAIL;
    }
    ShowLib(&SysBase->LibNode);
    ShowLib(AslBase);

    valid = Lost(FALSE, &off, &errorOff) && Lost(TRUE, &on, &errorOn);
    CloseLibrary(AslBase);
    if (!valid) {
        PutStr("a requester could not be made, or a request succeeded: test not valid\n");
        return RETURN_FAIL;
    }
    Printf("ASLSM_DoOverscanType FALSE: IoErr %ld, %ld bytes lost in %ld requests\n", errorOff, off, (LONG)ROUNDS);
    Printf("ASLSM_DoOverscanType TRUE:  IoErr %ld, %ld bytes lost in %ld requests,\n  %ld bytes each\n",
           errorOn, on, (LONG)ROUNDS, on / ROUNDS);
    if (on - off >= 8 * ROUNDS) {
        PutStr("DEFECT PRESENT\n");
        return RETURN_WARN;
    }
    PutStr("DEFECT ABSENT\n");
    return RETURN_OK;
}
