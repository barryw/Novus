/*
 * rexxsyslib.library Autodoc: IsRexxMsg() is FALSE for a RexxMsg made with
 * CreateRexxMsg() (a documentation gap)
 *
 * Library   rexxsyslib.library 47 (AmigaOS 3.2)
 *
 * Autodoc   IsRexxMsg: "This function can be used to determine if a message
 *           came from an ARexx program." RESULTS: "TRUE if it is an ARexx
 *           message, FALSE if not." CreateRexxMsg: "allocates an ARexx
 *           message packet".
 *
 * Steps     CreateRexxMsg() with a port of this program, then IsRexxMsg() on
 *           it; then again with the message's ln_Name pointing at a "REXX"
 *           string of this program's own.
 *
 * Expected  Either TRUE ("it is an ARexx message"), or an Autodoc that says
 *           what is tested.
 *
 * Observed  FALSE for the message as CreateRexxMsg() made it (ln_Name NULL);
 *           TRUE once ln_Name points at "REXX". IsRexxMsg() tests only that
 *           name, which the interpreter sets on what an ARexx program sends.
 *           A host cannot use it to tell a command from another program
 *           (a valid RexxMsg) from any other message, and the Autodoc does
 *           not say so. Not a fault in the code; the Autodoc should name the
 *           test.
 *
 * Seen on   FS-UAE (A1200, 68020, Kickstart 3.2 ROM 47.96, exec 47.7):
 *           rexxsyslib.library 47.2.
 *           Miggy1200 (AmigaOS 3.2.3, Kickstart 47.115, exec 47.13):
 *           rexxsyslib.library 47.2.
 *
 * Build     SAS/C:  sc rexxsyslib-isrexxmsg.c LINK NOSTACKCHECK
 *           GCC:    m68k-amigaos-gcc -noixemul -o rexxsyslib-isrexxmsg rexxsyslib-isrexxmsg.c
 *           vbcc:   vc +aos68k -o rexxsyslib-isrexxmsg rexxsyslib-isrexxmsg.c
 *
 * Run it from a Shell. RexxMast need not run. It prints DEFECT PRESENT or
 * DEFECT ABSENT.
 */

#include <exec/execbase.h>
#include <dos/dos.h>
#include <rexx/rxslib.h>
#include <rexx/storage.h>
#include <proto/exec.h>
#include <proto/dos.h>
#include <proto/rexxsyslib.h>

extern struct ExecBase *SysBase;
struct RxsLib *RexxSysBase;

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
    static char rexx[] = "REXX";
    struct MsgPort *port;
    struct RexxMsg *msg = NULL;
    BOOL made = FALSE, named = FALSE;
    int rc = RETURN_FAIL;

    RexxSysBase = (struct RxsLib *)OpenLibrary("rexxsyslib.library", 36);
    if (!RexxSysBase) {
        PutStr("needs rexxsyslib.library 36\n");
        return RETURN_FAIL;
    }
    ShowLib(&SysBase->LibNode);
    ShowLib(&RexxSysBase->rl_Node);

    port = CreateMsgPort();
    if (port)
        msg = CreateRexxMsg(port, NULL, NULL);
    if (msg) {
        Printf("CreateRexxMsg: ln_Name $%08lx\n", (LONG)msg->rm_Node.mn_Node.ln_Name);
        made = IsRexxMsg(msg) ? TRUE : FALSE;
        Printf("IsRexxMsg, as made:              %s\n", (LONG)(made ? "TRUE" : "FALSE"));
        msg->rm_Node.mn_Node.ln_Name = rexx;
        named = IsRexxMsg(msg) ? TRUE : FALSE;
        Printf("IsRexxMsg, ln_Name -> own \"REXX\": %s\n", (LONG)(named ? "TRUE" : "FALSE"));
        msg->rm_Node.mn_Node.ln_Name = NULL;
        DeleteRexxMsg(msg);
        if (!made) {
            PutStr("DEFECT PRESENT (documentation)\n");
            rc = RETURN_WARN;
        } else {
            PutStr("DEFECT ABSENT\n");
            rc = RETURN_OK;
        }
    } else {
        PutStr("no port or no message\n");
    }
    if (port)
        DeleteMsgPort(port);
    CloseLibrary(&RexxSysBase->rl_Node);
    return rc;
}
