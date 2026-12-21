// Curated notes for NDK 3.2R4 public vectors without a matching local Autodoc page.
// Keep source and uncertainty visible; never infer return codes from an older ABI.
pub(crate) fn vector_doc(module: &str, name: &str) -> Option<&'static str> {
    Some(match (module, name) {
        ("bsdsocket", "inet_addr") => "Parses a NUL-terminated numeric IPv4 address using the active socket provider. Returns its network-order address or INADDR_NONE (also the broadcast address). See the Roadshow TCP/IP supplement, bsdsocket_lib.sfd.",
        ("chooser", "ShowChooser") => "Displays the pop-up of a chooser created with `CHOOSER_Hidden` set. Pass its live object, owning window, and position. `gadgets/chooser.h` describes hidden chooser use; local NDK does not define the return value.",
        ("chooser", "HideChooser") => "Dismisses a pop-up previously displayed for a hidden chooser. Pass the same live object and window. See `CHOOSER_Hidden` in `gadgets/chooser.h`.",

        ("graphics", "FreeVPortCopLists") => "Frees intermediate copper lists owned by a viewport, including its user copper list. Historic NDK graphics Autodoc says the viewport's list fields are cleared. Use only on a viewport whose copper lists are no longer in use; source: NDK 3.9 `graphics.doc` and NDK 3.2R4 `graphics.doc/UCopperListInit`.",
        ("graphics", "FreeCopList") => "Frees an intermediate `CopList` and its associated allocation. Supply a valid list no longer used by a viewport. Source: NDK 3.9 `graphics.doc/FreeCopList`; ABI matches NDK 3.2R4 SFD.",
        ("graphics", "FreeCprList") => "Frees a hardware `cprlist` allocation. Supply a valid list no longer used by the display. Source: NDK 3.9 `graphics.doc/FreeCprList`; ABI matches NDK 3.2R4 SFD.",

        ("texteditor", "TEXTEDITOR_GetClass") => "Returns the texteditor gadget class pointer. Keep `texteditor.gadget` open while using this pointer; do not free it. Source: `gadgets/texteditor.h` and the NDK class getter convention.",
        ("texteditor", "HighlightSetFormat") => "Sets style for a text range in response to a texteditor highlight challenge. Use `TBSTYLE_*` flags from `gadgets/texteditor.h`; pass the live editor object and the positions from its highlight callback. The local NDK does not further define position units or range endpoints.",
        ("arexx", "AREXX_GetClass") => "Returns the ARexx class pointer. Keep `arexx.class` open while using this pointer; do not free it. Source: `classes/arexx.h` and the NDK class getter convention.",

        ("translator", "Translate") => "Converts English input bytes to narrator.device phonemes in a caller-owned output buffer. Return `0` means complete; a negative result means output filled at a word boundary, and its negation is the input offset for resuming. Source: NDK 3.9 `translator.doc/Translate`; the NDK 3.2R4 SFD has the same register ABI.",

        ("diskfont", "WriteFontContents") => "Writes a `FontContentsHeader` for `fontName` beneath the supplied fonts directory lock. This changes disk data. NDK 3.2R4 publishes the C prototype in `clib/diskfont_protos.h` but no result-code contract; check current diskfont documentation before interpreting the returned `LONG`.",
        ("diskfont", "WriteDiskFontHeaderA" | "WriteDiskFontHeader") => "Writes a disk-font header from `TextFont` to `fileName`; the `A` form accepts a terminated tag list and the variadic form accepts target ABI words. This changes disk data. NDK 3.2R4 publishes the prototype in `clib/diskfont_protos.h` but no tag or result-code contract for this call.",
        ("diskfont", "ObtainCharsetInfo") => "Queries character-set information by converting a known tag/value to a requested tag. `diskfont/diskfonttag.h` defines `DFCS_NUMBER`, `DFCS_NEXTNUMBER`, `DFCS_NAME`, `DFCS_MIMENAME`, and `DFCS_MAPTABLE`. Pointer-valued results are returned in a target-width `ULONG`; local NDK does not define their lifetime or failure sentinel.",

        ("asl", "AllocFileRequest") => "Allocates a legacy ASL file requester. Pair a non-null result with `FreeFileRequest`; prefer `AllocAslRequest` for new code. Source: NDK 3.2R4 SFD obsolete note and NDK 3.9 `asl.doc/AllocFileRequest`.",
        ("asl", "FreeFileRequest") => "Frees a legacy file requester returned by `AllocFileRequest`. New code should pair `AllocAslRequest` with `FreeAslRequest`. Source: NDK 3.2R4 SFD obsolete note and NDK 3.9 `asl.doc/FreeFileRequest`.",
        ("asl", "RequestFile") => "Shows a legacy file requester and waits for selection. Pass a live requester from `AllocFileRequest`; prefer `AslRequest` for new code. Source: NDK 3.2R4 SFD obsolete note and NDK 3.9 `asl.doc/RequestFile`.",

        ("expansion", "AllocBoardMem") => "Reserves expansion address space for a board size code during autoconfiguration. NDK 3.2R4 declares this vector `VOID`; older manuals describe a returned slot, which callers of this binding cannot use. Use only in expansion setup code. Source: `clib/expansion_protos.h` and historical A500 Technical Reference, section 3.3.",
        ("expansion", "ConfigChain") => "Configures expansion boards beginning at `baseAddr` and links discovered boards into the configuration list. Intended for early system startup. NDK 3.2R4 declares this vector `VOID`; older manuals describe an error result, which callers of this binding cannot use. Source: `clib/expansion_protos.h` and historical A500 Technical Reference, section 3.3.",
        ("expansion", "FreeBoardMem") => "Releases expansion slots reserved for a board. Pass the original start slot and matching size code exactly once; historical documentation says double-free can trigger a system alert. Source: NDK 3.2R4 `clib/expansion_protos.h` and A500 Technical Reference, section 3.3.",

        ("intuition", "OpenIntuition" | "Intuition" | "AlohaWorkbench") => "NDK 3.2R4 `intuition_lib.sfd` explicitly marks this public vector intentionally undocumented. It supplies an ABI signature but no application call contract. Prefer documented Intuition APIs; do not call this vector without separately verified system-specific requirements.",
        ("intuition", "IntuitionControlA" | "IntuitionControl") => "NDK 3.2R4 declares this V47 vector in `intuition_lib.sfd` but gives no public tag, result, or lifetime contract. The `A` form takes a terminated `TagItem` list; the variadic form takes target ABI words. Do not guess tag values or result meanings.",

        ("amigaguide", "LoadXRef" | "ExpungeXRef") => "NDK 3.2R4 lists this name in the AmigaGuide ARexx host interface overview and exposes a vector in `amigaguide_lib.sfd`, but supplies no direct-call contract. Do not assume the ARexx host syntax describes this vector's pointer ownership, result, or call context.",
        _ => return None,
    })
}

/// What amiga-sys's own link-library function does beyond, or against, the
/// NDK 3.2R4 library of the same name; shown after its Autodoc.
pub(crate) fn support_note(module: &str, name: &str) -> Option<&'static str> {
    Some(match (module, name) {
        ("alib", "ArgArrayInit") => "From Workbench this opens `icon.library` itself, which `ArgArrayDone` closes; NDK 3.2R4's uses the program's `IconBase`.",
        ("alib", "ArgString" | "ArgInt" | "HotKey") => "Opens the library it needs for the call; NDK 3.2R4's uses the program's global base.",
        ("alib", "InvertString") => "Escapes are as this Autodoc gives them, and one it does not list refuses the string. NDK 3.2R4's `amiga.lib` makes every escape a backslash.",
        ("alib", "dbf") => "Bit 16 of `exp` is the sign of the number, as documented; NDK 3.2R4's C entry drops it.",
        ("ddebug", "DDoFmt") => "Sends each character to `putChProc` with `putChData` in A3, as this Autodoc says; NDK 3.2R4's `ddebug.lib` sends them to the parallel port.",
        ("ddebug", "DGetChar" | "dgetchar" | "dgetch" | "DGetCh" | "dgetc" | "DGetNum" | "dgetnum") => "`ddebug.lib` reads nothing from the parallel port: like NDK 3.2R4's, this never returns.",
        ("ddebug", "DMayGetChar" | "DMayGetCh") => "Always -1: `ddebug.lib` reads nothing from the parallel port.",
        ("ddebug", "DPutChar" | "dputchar" | "dputch" | "DPutCh" | "dputc" | "DPutStr" | "dputstr" | "dputs" | "DPutS" | "DPutFmt" | "DPrintF" | "dprintf") => "Waits for the parallel port's BUSY line to clear before each byte, for ever if nothing takes the output.",
        _ => return None,
    })
}

pub(crate) fn support_doc(module: &str, name: &str) -> Option<&'static str> {
    Some(match (module, name) {
        ("alib", "waitbeam") => "Waits for a display beam position using the NDK `amiga.lib` helper. Its local C prototype supplies no detailed timing or valid-range contract; use documented `graphics.library/WaitTOF` for a frame wait.",
        ("debug", "KDoFmt") => "Formats data with the debug output callback supplied by the caller. Match `dataStream`, `putChProc`, and `putChData` to the NDK C prototype in `clib/debug_protos.h`; the local Autodocs do not specify this helper's callback ABI.",
        _ => return None,
    })
}
