/*
 * mathtrans.library: SPSincos() takes the address for the cosine from A0,
 * not from D1
 *
 * Library   mathtrans.library 47 (AmigaOS 3.2)
 *
 * Autodoc   fnum3 = SPSincos(pfnum2, fnum1)
 *                            d1.l    d0.l
 *           "It computes the cosine and places it in *pfnum2. It computes
 *           the sine and returns it as a result." The FD and SFD files say
 *           SPSincos(cosResult,parm)(d1,d0).
 *
 * Steps     Call SPSincos (-54) with D0 = 2.0 (fast floating point
 *           $80000042), D1 = the address of one long word and A0 = the
 *           address of another, both holding $12345678. A C compiler
 *           decides what is in A0, so a 24-word stub (CallVector, below)
 *           sets the registers and calls the vector. The results are turned
 *           into integers (times 1000000) with mathffp.library.
 *
 * Expected  The long word D1 points at holds cos(2) = -0.416147; the one A0
 *           points at is untouched; D0 = sin(2) = 0.909297.
 *
 * Observed  The long word D1 points at is untouched; cos(2) is written where
 *           A0 points. A program that passes the address in D1 only, as
 *           documented, gets no cosine, and four bytes are written wherever
 *           A0 happens to point.
 *
 * Seen on   FS-UAE (A1200, 68020, Kickstart 3.2 ROM 47.96, exec 47.7):
 *           mathtrans.library 47.1.
 *           Miggy1200 (AmigaOS 3.2.3, Kickstart 47.115, exec 47.13):
 *           mathtrans.library 47.1.
 *
 * Build     SAS/C:  sc mathtrans-sincos-a0.c LINK NOSTACKCHECK
 *           GCC:    m68k-amigaos-gcc -noixemul -o mathtrans-sincos-a0 mathtrans-sincos-a0.c
 *           vbcc:   vc +aos68k -o mathtrans-sincos-a0 mathtrans-sincos-a0.c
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
#include <proto/exec.h>
#include <proto/dos.h>

extern struct ExecBase *SysBase;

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

#define LVO_SPSincos (-54)      /* mathtrans.library: (d1,d0) */
#define LVO_SPFix    (-30)      /* mathffp.library: (d0)      */
#define LVO_SPFlt    (-36)      /* mathffp.library: (d0)      */
#define LVO_SPMul    (-78)      /* mathffp.library: (d1,d0)   */
#define FFP_TWO      0x80000042UL
#define UNTOUCHED    0x12345678UL

struct Library *MathBase, *MathTransBase;

static ULONG Call2(struct Library *base, LONG offset, ULONG d0, ULONG d1)
{
    struct Call c;

    c.d0 = d0; c.d1 = d1; c.d2 = c.d3 = c.a0 = c.a1 = 0;
    return (ULONG)CallVector(base, offset, &c);
}

/* A fast floating point number times 1000000, as an integer. */
static LONG Micro(ULONG ffp)
{
    return (LONG)Call2(MathBase, LVO_SPFix, Call2(MathBase, LVO_SPMul, Call2(MathBase, LVO_SPFlt, 1000000, 0), ffp), 0);
}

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
    ULONG viaD1 = UNTOUCHED, viaA0 = UNTOUCHED;
    int rc = RETURN_FAIL;

    CallVector = (CallVectorFunc)CallVectorCode;
    MathBase = OpenLibrary("mathffp.library", 33);
    MathTransBase = OpenLibrary("mathtrans.library", 33);
    if (!MathBase || !MathTransBase) {
        PutStr("needs mathffp.library and mathtrans.library\n");
    } else {
        ShowLib(&SysBase->LibNode);
        ShowLib(MathBase);
        ShowLib(MathTransBase);

        c.d0 = FFP_TWO;
        c.d1 = (ULONG)&viaD1;
        c.a0 = (ULONG)&viaA0;
        c.d2 = c.d3 = c.a1 = 0;
        CallVector(MathTransBase, LVO_SPSincos, &c);

        Printf("SPSincos(2.0): sine (D0) $%08lx = %ld/1000000\n", c.d0, Micro(c.d0));
        Printf("long word at D1: $%08lx%s\n", viaD1, (LONG)(viaD1 == UNTOUCHED ? " (untouched)" : ""));
        if (viaD1 != UNTOUCHED)
            Printf("  = %ld/1000000\n", Micro(viaD1));
        Printf("long word at A0: $%08lx%s\n", viaA0, (LONG)(viaA0 == UNTOUCHED ? " (untouched)" : ""));
        if (viaA0 != UNTOUCHED)
            Printf("  = %ld/1000000\n", Micro(viaA0));
        if (viaD1 == UNTOUCHED || viaA0 != UNTOUCHED) {
            PutStr("DEFECT PRESENT\n");
            rc = RETURN_WARN;
        } else {
            PutStr("DEFECT ABSENT\n");
            rc = RETURN_OK;
        }
    }
    if (MathTransBase)
        CloseLibrary(MathTransBase);
    if (MathBase)
        CloseLibrary(MathBase);
    return rc;
}
