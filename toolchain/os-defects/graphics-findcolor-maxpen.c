/*
 * graphics.library: FindColor() with MaxPen -1 on a colour map without
 * palette sharing reads one entry past the end, and can return it
 *
 * Library   graphics.library 47 (Kickstart 3.2)
 *
 * Autodoc   FindColor NOTES: "In order to use the MaxPen=-1 feature, you
 *           must have initialized palette sharing via AttachPalExtra() (all
 *           intuition screens do this). Otherwise, MaxPen=-1 will search all
 *           colors in the colormap."
 *
 * Steps     GetColorMap(32) (no PalExtra). Every entry white, entry 5 dark
 *           grey ($33333333), all with SetRGB32CM(). FindColor(cm, 0, 0, 0,
 *           -1), for black. Entry 32 would be read from the word after
 *           ColorTable and the word after LowColorBits; where such a word is
 *           not in the colour map's own tables, this program takes it with
 *           AllocAbs() and writes black there, then white, so the result
 *           does not depend on what happens to be in memory.
 *
 * Expected  5 both times: the darkest of entries 0 to 31. FindColor(cm, 0,
 *           0, 0, 31) is 5.
 *
 * Observed  32 with black after the tables, a pen the map does not have;
 *           5 with white there. The search covers 33 entries, the last one
 *           in memory the colour map does not own.
 *
 * Seen on   FS-UAE (A1200, 68020, Kickstart 3.2 ROM 47.96, exec 47.7):
 *           graphics.library 47.4.
 *           Miggy1200 (AmigaOS 3.2.3, Kickstart 47.115, exec 47.13):
 *           graphics.library 47.10.
 *
 * Build     SAS/C:  sc graphics-findcolor-maxpen.c LINK NOSTACKCHECK
 *           GCC:    m68k-amigaos-gcc -noixemul -o graphics-findcolor-maxpen graphics-findcolor-maxpen.c
 *           vbcc:   vc +aos68k -o graphics-findcolor-maxpen graphics-findcolor-maxpen.c
 *
 * Run it from a Shell. It prints DEFECT PRESENT or DEFECT ABSENT.
 */

#include <exec/execbase.h>
#include <exec/memory.h>
#include <dos/dos.h>
#include <graphics/gfxbase.h>
#include <graphics/view.h>
#include <proto/exec.h>
#include <proto/dos.h>
#include <proto/graphics.h>

#define COUNT 32
#define TRIES 8

extern struct ExecBase *SysBase;
struct GfxBase *GfxBase;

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

/* TRUE if the word is one of the colour map's own table words. */
static BOOL Own(struct ColorMap *cm, UWORD *word)
{
    UWORD *ct = (UWORD *)cm->ColorTable, *lo = (UWORD *)cm->LowColorBits;

    return (BOOL)((word >= ct && word < ct + COUNT) || (word >= lo && word < lo + COUNT));
}

/* Takes the 8 bytes holding the word with AllocAbs(); NULL if in use. */
static APTR Claim(UWORD *word)
{
    return AllocAbs(8, (APTR)((ULONG)word & ~7UL));
}

int main(void)
{
    struct ColorMap *cm[TRIES], *map = NULL;
    UWORD *after[2];
    APTR claim[2];
    LONG darkest = 0, black = 0, white = 0;
    int t, i, n = 0;

    GfxBase = (struct GfxBase *)OpenLibrary("graphics.library", 39);
    if (!GfxBase) {
        PutStr("needs graphics.library 39\n");
        return RETURN_FAIL;
    }
    ShowLib(&SysBase->LibNode);
    ShowLib(&GfxBase->LibNode);

    /* A colour map whose words after the tables can be taken. */
    for (t = 0; t < TRIES && !map; t++) {
        cm[n] = GetColorMap(COUNT);
        if (!cm[n])
            break;
        map = cm[n++];
        after[0] = (UWORD *)map->ColorTable + COUNT;
        after[1] = (UWORD *)map->LowColorBits + COUNT;
        claim[0] = claim[1] = NULL;
        for (i = 0; i < 2 && map; i++) {
            if (Own(map, after[i]))
                continue;
            claim[i] = Claim(after[i]);
            if (!claim[i]) {
                if (claim[0])
                    FreeMem(claim[0], 8);
                map = NULL;
            }
        }
    }
    if (!map) {
        PutStr("the memory after the colour tables was in use: run again\n");
    } else {
        Printf("ColorTable $%08lx, LowColorBits $%08lx, PalExtra $%08lx\n", (LONG)map->ColorTable,
               (LONG)map->LowColorBits, (LONG)map->PalExtra);
        for (i = 0; i < COUNT; i++)
            SetRGB32CM(map, i, 0xFFFFFFFF, 0xFFFFFFFF, 0xFFFFFFFF);
        SetRGB32CM(map, 5, 0x33333333, 0x33333333, 0x33333333);
        darkest = FindColor(map, 0, 0, 0, COUNT - 1);

        for (i = 0; i < 2; i++)
            if (claim[i])
                *after[i] = 0x0000;
        black = FindColor(map, 0, 0, 0, -1);
        for (i = 0; i < 2; i++)
            if (claim[i])
                *after[i] = 0x0FFF;
        white = FindColor(map, 0, 0, 0, -1);
        for (i = 0; i < 2; i++)
            if (claim[i])
                FreeMem(claim[i], 8);

        Printf("FindColor(black, MaxPen %ld) = %ld\n", (LONG)COUNT - 1, darkest);
        Printf("FindColor(black, MaxPen -1) = %ld with black after the tables\n", black);
        Printf("FindColor(black, MaxPen -1) = %ld with white after the tables\n", white);
    }
    for (i = 0; i < n; i++)
        FreeColorMap(cm[i]);
    CloseLibrary(&GfxBase->LibNode);

    if (!map)
        return RETURN_FAIL;
    if (black >= COUNT || white >= COUNT) {
        Printf("DEFECT PRESENT: pen %ld of a map of %ld\n", black >= COUNT ? black : white, (LONG)COUNT);
        return RETURN_WARN;
    }
    PutStr("DEFECT ABSENT\n");
    return RETURN_OK;
}
