/*
 * commodities.library: ParseIX() accepts a description that names no key,
 * and the result matches the key left of 1
 *
 * Library   commodities.library 45 (AmigaOS 3.2)
 *
 * Autodoc   ParseIX: "failureCode - 0 if all went well, -1 if tokens after
 *           end (code spec), -2 if 'description' was NULL".
 *           CxObjError: COERR_BADFILTER "happens if no sense can be made out
 *           of a description string".
 *
 * Steps     ParseIX() on "alt ,", "alt", ",", " ", "rawkey" and "ctrl alt",
 *           none of which names a key, and on "alt a" and "" for comparison.
 *           For each, MatchIX() with a raw key event of code 0 (the key left
 *           of 1) and the qualifiers the result asks for, and CxObjError()
 *           of CxFilter() made from the same string.
 *
 * Expected  A description without a key is refused (a nonzero result, and
 *           COERR_BADFILTER for the filter), or at least matches no key it
 *           does not name. "" is not NULL, so it is not -2.
 *
 * Observed  ParseIX() returns 0 with ix_Code 0 for all six; MatchIX() of
 *           raw key 0 is TRUE, and the filters have no error, so a commodity
 *           given such a hotkey reacts to the key left of 1. "" returns -2,
 *           which the Autodoc gives only for NULL.
 *
 * Seen on   FS-UAE (A1200, 68020, Kickstart 3.2 ROM 47.96, exec 47.7):
 *           commodities.library 45.2.
 *           Miggy1200 (AmigaOS 3.2.3, Kickstart 47.115, exec 47.13):
 *           commodities.library 45.2.
 *
 * Build     SAS/C:  sc commodities-parseix-nokey.c LINK NOSTACKCHECK
 *           GCC:    m68k-amigaos-gcc -noixemul -o commodities-parseix-nokey commodities-parseix-nokey.c
 *           vbcc:   vc +aos68k -o commodities-parseix-nokey commodities-parseix-nokey.c
 *
 * Run it from a Shell. It prints DEFECT PRESENT or DEFECT ABSENT.
 */

#include <exec/execbase.h>
#include <dos/dos.h>
#include <devices/inputevent.h>
#include <libraries/commodities.h>
#include <proto/exec.h>
#include <proto/dos.h>
#include <proto/commodities.h>

extern struct ExecBase *SysBase;
struct Library *CxBase;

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

/* TRUE if the description parses to an IX that matches raw key 0. */
static BOOL Try(const char *description)
{
    struct InputEvent ie;
    CxObj *filter;
    IX ix;
    LONG result, error = -1;
    BOOL match = FALSE;
    UBYTE *p;
    ULONG n;

    for (p = (UBYTE *)&ix, n = 0; n < sizeof(ix); n++)
        p[n] = 0;
    for (p = (UBYTE *)&ie, n = 0; n < sizeof(ie); n++)
        p[n] = 0;
    ix.ix_Version = IX_VERSION;
    result = ParseIX((STRPTR)description, &ix);
    if (result == 0) {
        ie.ie_Class = IECLASS_RAWKEY;
        ie.ie_Code = 0;
        ie.ie_Qualifier = ix.ix_Qualifier;
        match = MatchIX(&ie, &ix) ? TRUE : FALSE;
    }
    filter = CxFilter(description);
    if (filter) {
        error = CxObjError(filter);
        DeleteCxObj(filter);
    }
    Printf("%3ld   %2ld  $%04lx $%04lx $%04lx  %-8s  %ld\n", result, (LONG)ix.ix_Class, (LONG)ix.ix_Code,
           (LONG)ix.ix_CodeMask, (LONG)ix.ix_Qualifier, (LONG)(result ? "-" : match ? "MATCHES" : "no match"), error);
    return (BOOL)(result == 0 && match);
}

int main(void)
{
    static const char *const nokey[] = { "\"alt ,\"", "alt ,", "\"alt\"", "alt", "\",\"", ",", "\" \"", " ",
                                         "\"rawkey\"", "rawkey", "\"ctrl alt\"", "ctrl alt" };
    int i, present = 0;

    CxBase = OpenLibrary("commodities.library", 37);
    if (!CxBase) {
        PutStr("needs commodities.library 37\n");
        return RETURN_FAIL;
    }
    ShowLib(&SysBase->LibNode);
    ShowLib(CxBase);

    PutStr("           ParseIX class code  mask  qual   raw key 0 CxObjError\n");
    PutStr("Descriptions that name no key:\n");
    for (i = 0; i < 12; i += 2) {
        Printf("%-10s ", (LONG)nokey[i]);
        if (Try(nokey[i + 1]))
            present++;
    }
    PutStr("For comparison:\n");
    Printf("%-10s ", (LONG)"\"alt a\"");
    Try("alt a");
    Printf("%-10s ", (LONG)"\"\"");
    Try("");
    CloseLibrary(CxBase);

    Printf("%ld of 6 descriptions without a key were accepted and match raw key 0\n", (LONG)present);
    if (present) {
        PutStr("DEFECT PRESENT\n");
        return RETURN_WARN;
    }
    PutStr("DEFECT ABSENT\n");
    return RETURN_OK;
}
