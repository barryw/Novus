/*
 * intuition.library: DoubleClick() returns with D2 changed
 *
 * Library   intuition.library 47 (AmigaOS 3.2). Not in 40 (3.1), 39 (3.0)
 *           or 37 (2.04): there D2 comes back as it was given.
 *
 * Autodoc   DoubleClick(StartSecs, StartMicros, CurrentSecs, CurrentMicros)
 *                       D0         D1           D2           D3
 *           Like every library function it may change only D0, D1, A0 and
 *           A1; D2 to D7 and A2 to A6 are the caller's, argument registers
 *           included.
 *
 * Steps     Call DoubleClick (-102) with D0 = 1000, D1 = 900000, D2 = 1001,
 *           D3 = 300000 and look at D2 and D3 when it returns. A C compiler
 *           cannot show this, so a 24-word stub (CallVector, below) loads
 *           the registers, calls the vector and stores them afterwards.
 *
 * Expected  D2 = 1001 and D3 = 300000 after the call.
 *
 * Observed  D2 = -1, D3 = 300000. A compiled caller that keeps a value in
 *           D2 across the call (as GCC and SAS/C may) loses it: a program
 *           that keeps a click's seconds in D2 never sees a double click.
 *
 * Seen on   FS-UAE (A1200, 68020, Kickstart 3.2 ROM 47.96, exec 47.7):
 *           intuition.library 47.51.
 *           Miggy1200 (AmigaOS 3.2.3, Kickstart 47.115, exec 47.13):
 *           intuition.library 47.53.
 *
 * Build     SAS/C:  sc intuition-doubleclick-d2.c LINK NOSTACKCHECK
 *           GCC:    m68k-amigaos-gcc -noixemul -o intuition-doubleclick-d2 intuition-doubleclick-d2.c
 *           vbcc:   vc +aos68k -o intuition-doubleclick-d2 intuition-doubleclick-d2.c
 *           The stub is 68020 machine code in a UWORD array, so the file
 *           needs no assembler and no compiler's inline assembly; its source
 *           is beside each word. It takes its arguments on the stack (the
 *           default of all three compilers; do not build with register
 *           arguments) and keeps D2-D7/A2-A6.
 *
 * Run it from a Shell. It prints DEFECT PRESENT or DEFECT ABSENT.
 */

#include <exec/execbase.h>
#include <dos/dos.h>
#include <intuition/intuitionbase.h>
#include <proto/exec.h>
#include <proto/dos.h>
#include <proto/intuition.h>

extern struct ExecBase *SysBase;
struct IntuitionBase *IntuitionBase;

/* Registers in and out of CallVector. */
struct Call {
    ULONG d0, d1, d2, d3, a0, a1;
};

/* LONG CallVector(struct Library *base, LONG offset, struct Call *c):
 * loads D0-D3/A0-A1 from c, calls base+offset with A6 = base, stores
 * D0-D3/A0-A1 back into c and returns D0. */
static const UWORD CallVectorCode[] = {
    0x48e7, 0x3f3e,         /* movem.l d2-d7/a2-a6,-(sp)                       */
    0x246f, 0x0038,         /* movea.l 56(sp),a2        ; c                    */
    0x2c6f, 0x0030,         /* movea.l 48(sp),a6        ; base                 */
    0x264e,                 /* movea.l a6,a3                                   */
    0xd7ef, 0x0034,         /* adda.l  52(sp),a3        ; base + offset        */
    0x4cd2, 0x030f,         /* movem.l (a2),d0-d3/a0-a1                        */
    0x4e93,                 /* jsr     (a3)                                    */
    0x2f08,                 /* move.l  a0,-(sp)                                */
    0x206f, 0x003c,         /* movea.l 60(sp),a0        ; c                    */
    0x48d0, 0x000f,         /* movem.l d0-d3,(a0)                              */
    0x215f, 0x0010,         /* move.l  (sp)+,16(a0)                            */
    0x2149, 0x0014,         /* move.l  a1,20(a0)                               */
    0x4cdf, 0x7cfc,         /* movem.l (sp)+,d2-d7/a2-a6                       */
    0x4e75                  /* rts                                             */
};

typedef LONG (*CallVectorFunc)(struct Library *, LONG, struct Call *);
static CallVectorFunc CallVector;    /* CallVectorCode, set in main() */

#define LVO_DoubleClick (-102)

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
    struct Call c;
    LONG result;

    CallVector = (CallVectorFunc)CallVectorCode;
    IntuitionBase = (struct IntuitionBase *)OpenLibrary("intuition.library", 36);
    if (!IntuitionBase) {
        PutStr("needs intuition.library 36\n");
        return RETURN_FAIL;
    }
    ShowLib(&SysBase->LibNode);
    ShowLib(&IntuitionBase->LibNode);

    c.d0 = 1000;  c.d1 = 900000;
    c.d2 = 1001;  c.d3 = 300000;
    c.a0 = 0;     c.a1 = 0;
    result = CallVector(&IntuitionBase->LibNode, LVO_DoubleClick, &c);
    CloseLibrary(&IntuitionBase->LibNode);

    Printf("DoubleClick(1000, 900000, 1001, 300000) = %ld\n", (LONG)(WORD)result);
    Printf("D2 before 1001, after %ld\n", (LONG)c.d2);
    Printf("D3 before 300000, after %ld\n", (LONG)c.d3);
    if (c.d2 != 1001 || c.d3 != 300000) {
        PutStr("DEFECT PRESENT\n");
        return RETURN_WARN;
    }
    PutStr("DEFECT ABSENT\n");
    return RETURN_OK;
}
