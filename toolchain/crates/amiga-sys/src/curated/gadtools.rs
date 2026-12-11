// Reviewed methods of the gadtools.library handle. Each replaces the method
// ndkgen would generate for the vector of the same name; the raw vector stays.
// Reviewed against the NDK 3.2 gadtools.doc Autodocs and libraries/gadtools.h.
//
// The shape is the C one: `GetVisualInfoA`, `CreateContext`, `CreateGadgetA`
// with a `NewGadget` and tags, Intuition's `AddGList`, `GT_RefreshWindow`,
// `GT_GetIMsg`; `CreateMenusA` with a `NewMenu` array, `LayoutMenusA`,
// Intuition's `SetMenuStrip`. Guards carry the order of teardown.

use core::cell::Cell;
use core::ffi::CStr;
use core::marker::PhantomData;
use core::ptr::NonNull;
use crate::intuition::{IN_REFRESH, REFRESHED, Screen, TextAttr, Window};

/// `NM_BARLABEL`: the `nm_Label` of a separator bar. [`NewMenu::barlabel`]
/// makes such an entry.
pub const NM_BARLABEL: *const u8 = usize::MAX as *const u8;

/// The most tags one call takes.
const MAX_TAGS: usize = 24;

/// Cleared Exec memory; NULL without memory.
fn alloc(size: usize) -> *mut u8 {
    // SAFETY: AllocVec takes any size and these requirements.
    unsafe { crate::exec::AllocVec(crate::exec_base(), size.max(1) as t::ULONG, t::MEMF_PUBLIC | t::MEMF_CLEAR).cast() }
}

/// Frees memory from [`alloc`]; NULL is no memory.
///
/// # Safety
/// Nothing may use the memory any more, and nothing else frees it.
unsafe fn free(memory: *mut u8) {
    // SAFETY: AllocVec returned this block, or it is NULL, which FreeVec accepts.
    unsafe { crate::exec::FreeVec(crate::exec_base(), memory.cast()) };
}

/// A NUL-terminated copy of `text`; NULL without memory.
fn copy_text(text: &[u8]) -> *mut u8 {
    let copy = alloc(text.len() + 1);
    if !copy.is_null() {
        // SAFETY: the block is new, cleared and one byte longer than the text.
        unsafe { copy.copy_from_nonoverlapping(text.as_ptr(), text.len()) };
    }
    copy
}

/// A NULL-terminated array of pointers to copies of `labels`, all in one
/// block: what `GTCY_Labels` and `GTMX_Labels` take. NULL without memory.
fn copy_label_array(labels: &[&CStr]) -> *mut u8 {
    let pointers = (labels.len() + 1) * size_of::<*const u8>();
    let block = alloc(pointers + labels.iter().map(|label| label.to_bytes_with_nul().len()).sum::<usize>());
    if block.is_null() {
        return block;
    }
    let mut text = block.wrapping_add(pointers);
    for (index, label) in labels.iter().enumerate() {
        let bytes = label.to_bytes_with_nul();
        // SAFETY: the block has room for every pointer, a NULL after them
        // (it is cleared) and every string; AllocVec aligns it for pointers.
        unsafe {
            block.cast::<*const u8>().add(index).write(text);
            text.copy_from_nonoverlapping(bytes.as_ptr(), bytes.len());
        }
        text = text.wrapping_add(bytes.len());
    }
    block
}

/// An Exec `List` whose nodes are named by copies of `rows`, all in one
/// block: what `GTLV_Labels` takes. NULL without memory.
fn copy_label_list(rows: &[&CStr]) -> *mut u8 {
    let nodes = size_of::<t::List>() + rows.len() * size_of::<t::Node>();
    let block = alloc(nodes + rows.iter().map(|row| row.to_bytes_with_nul().len()).sum::<usize>());
    if block.is_null() {
        return block;
    }
    let list = block.cast::<t::List>();
    let first = block.wrapping_add(size_of::<t::List>()).cast::<t::Node>();
    let mut text = block.wrapping_add(nodes);
    // SAFETY: the block has room for the header, every node and every
    // string, and is aligned for them; the header's two overlapping nodes
    // are addressed as Exec defines them.
    unsafe {
        let head = (&raw mut (*list).lh_Head).cast::<t::Node>();
        let tail = (&raw mut (*list).lh_Tail).cast::<t::Node>();
        (*list).lh_Head = if rows.is_empty() { tail } else { first };
        (*list).lh_TailPred = if rows.is_empty() { head } else { first.add(rows.len() - 1) };
        for (index, row) in rows.iter().enumerate() {
            let bytes = row.to_bytes_with_nul();
            text.copy_from_nonoverlapping(bytes.as_ptr(), bytes.len());
            first.add(index).write(t::Node {
                ln_Succ: if index + 1 < rows.len() { first.add(index + 1) } else { tail },
                ln_Pred: if index > 0 { first.add(index - 1) } else { head },
                ln_Type: 0,
                ln_Pri: 0,
                ln_Name: text.cast(),
            });
            text = text.add(bytes.len());
        }
    }
    block
}

/// GadTools' drawing information for a screen from
/// [`Library::GetVisualInfoA`], freed when dropped (`FreeVisualInfo`), or
/// when the program ends if it is forgotten (see [`crate::exit`]); always
/// before its screen goes. It keeps its screen guard borrowed, and every
/// gadget list and menu made with it keeps it borrowed in turn, as does the
/// window they are attached to: get it before the window is opened. A
/// gadget list made with it that is still alive when it goes, in a window
/// whose guard was forgotten, is taken out of that window and freed first.
pub struct VisualInfo<'s> {
    _life: core::marker::PhantomData<&'s ()>,
    info: NonNull<core::ffi::c_void>,
    screen: NonNull<t::Screen>,
    held: crate::exit::Tracked<HeldVisual>,
}

// Nothing to give back here: the listed state does that. The impl makes the
// compiler keep what this value borrows alive until it is dropped, so the
// library handle cannot be dropped first and free the state under it.
impl Drop for VisualInfo<'_> {
    fn drop(&mut self) {}
}

/// A `VisualInfo` to free, listed by [`crate::exit`] as made from its screen.
struct HeldVisual {
    /// GadTools, opened once more by [`pin`].
    gadtools: Base,
    info: *mut core::ffi::c_void,
}

impl Drop for HeldVisual {
    fn drop(&mut self) {
        // SAFETY: GetVisualInfoA returned it for a screen that is still open
        // or locked; the gadget lists made with it, listed as made from it,
        // are gone. The opening `pin` took is given back after.
        unsafe {
            FreeVisualInfo(self.gadtools, self.info);
            unpin(self.gadtools);
        }
    }
}

/// Opens GadTools once more, for a state that is listed as made from
/// something other than the GadTools handle, such as a screen or a window,
/// and frees through GadTools: that state may go after the handle has
/// closed the library, which this opening keeps loaded. `None` if it cannot
/// be opened.
fn pin() -> Option<Base> {
    // SAFETY: ExecBase is valid and NAME is NUL-terminated; any version will do.
    let base = unsafe { crate::exec::OpenLibrary(crate::exec_base(), NAME.as_ptr().cast(), 0) };
    (!base.is_null()).then_some(base)
}

/// Gives back the opening [`pin`] took.
///
/// # Safety
/// `base` must be what `pin` returned, given back once, after its last use.
unsafe fn unpin(base: Base) {
    // SAFETY: the caller's.
    unsafe { crate::exec::CloseLibrary(crate::exec_base(), base) };
}

impl VisualInfo<'_> {
    /// The private data, for raw vector calls.
    pub fn as_raw(&self) -> NonNull<core::ffi::c_void> { self.info }
}

/// The kind of a GadTools gadget, for [`Library::CreateGadgetA`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub enum Kind {
    /// `BUTTON_KIND`: an action button.
    Button = t::BUTTON_KIND as u8,
    /// `CHECKBOX_KIND`: an on/off box.
    Checkbox = t::CHECKBOX_KIND as u8,
    /// `INTEGER_KIND`: a number the user types.
    Integer = t::INTEGER_KIND as u8,
    /// `LISTVIEW_KIND`: a scrolling list.
    ListView = t::LISTVIEW_KIND as u8,
    /// `MX_KIND`: radio buttons.
    Mx = t::MX_KIND as u8,
    /// `NUMBER_KIND`: a number shown, not edited.
    Number = t::NUMBER_KIND as u8,
    /// `CYCLE_KIND`: one of several choices, stepped through.
    Cycle = t::CYCLE_KIND as u8,
    /// `PALETTE_KIND`: a choice of colour.
    Palette = t::PALETTE_KIND as u8,
    /// `SCROLLER_KIND`: a scroll bar.
    Scroller = t::SCROLLER_KIND as u8,
    /// `SLIDER_KIND`: a level.
    Slider = t::SLIDER_KIND as u8,
    /// `STRING_KIND`: a text the user types.
    String = t::STRING_KIND as u8,
    /// `TEXT_KIND`: a text shown, not edited.
    Text = t::TEXT_KIND as u8,
}

/// Where a label or title goes, for [`GadgetTag::GTMX_TitlePlace`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub enum Place {
    /// `PLACETEXT_LEFT`.
    Left = t::PLACETEXT_LEFT as u8,
    /// `PLACETEXT_RIGHT`.
    Right = t::PLACETEXT_RIGHT as u8,
    /// `PLACETEXT_ABOVE`.
    Above = t::PLACETEXT_ABOVE as u8,
    /// `PLACETEXT_BELOW`.
    Below = t::PLACETEXT_BELOW as u8,
}

/// The direction of a scroller or slider, for [`GadgetTag::PGA_Freedom`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub enum Freedom {
    /// `LORIENT_HORIZ`.
    Horizontal = t::LORIENT_HORIZ as u8,
    /// `LORIENT_VERT`.
    Vertical = t::LORIENT_VERT as u8,
}

/// What to make a gadget from: the NDK's `NewGadget`, with fields that
/// cannot dangle. `'v` is the borrow of the `VisualInfo`, which lasts as long
/// as the gadget list; the texts are copied and borrowed for the call only.
#[derive(Clone, Copy)]
pub struct NewGadget<'v, 'c> {
    /// The gadget's left edge in its window.
    pub ng_LeftEdge: t::WORD,
    /// The gadget's top edge in its window.
    pub ng_TopEdge: t::WORD,
    /// The gadget's width; at least 1.
    pub ng_Width: t::WORD,
    /// The gadget's height; at least 1.
    pub ng_Height: t::WORD,
    /// The gadget's label, of which the list keeps a copy.
    pub ng_GadgetText: Option<&'c CStr>,
    /// The font of the label, of which the list keeps a copy. It must be one
    /// `OpenFont` finds: a ROM font or one already in memory.
    pub ng_TextAttr: TextAttr<'c>,
    /// The identifier events report: [`Gadget::gadget_id`].
    pub ng_GadgetID: t::UWORD,
    /// `PLACETEXT_` flags and `NG_HIGHLABEL`; other bits are cleared.
    pub ng_Flags: t::ULONG,
    /// The drawing information of the screen the gadget's window is on.
    pub ng_VisualInfo: &'v VisualInfo<'v>,
    /// A number of the program's own: [`Gadget::user_data`].
    pub ng_UserData: t::ULONG,
}

/// One attribute of a GadTools gadget, for [`Library::CreateGadgetA`] and
/// [`Library::GT_SetGadgetAttrsA`]. Each constructor is the tag of the same
/// name with a value that cannot be wrong for it. Which kinds take a tag,
/// and whether when creating, when setting or both, is the Autodoc's; a tag
/// its kind or the call does not take makes the call fail. A tag GadTools
/// got in V39 is left out for an older GadTools.
///
/// Texts and labels are copied: they are borrowed for the call only, and the
/// gadget list owns what GadTools is given.
#[derive(Clone, Copy)]
pub struct GadgetTag<'c> {
    tag: t::Tag,
    data: u32,
    /// The length of the text or slice `data` points to.
    len: usize,
    borrowed: PhantomData<&'c ()>,
}

impl<'c> GadgetTag<'c> {
    const fn new(tag: t::Tag, data: u32) -> Self { Self { tag, data, len: 0, borrowed: PhantomData } }

    fn text(tag: t::Tag, text: &'c CStr) -> Self { Self { len: text.to_bytes().len(), ..Self::new(tag, text.as_ptr() as u32) } }

    fn labels(tag: t::Tag, labels: &'c [&'c CStr]) -> Self { Self { len: labels.len(), ..Self::new(tag, labels.as_ptr() as u32) } }

    /// `GTST_String` (STRING_KIND, create and set): the gadget's contents,
    /// cut to its `GTST_MaxChars`.
    pub fn GTST_String(string: &'c CStr) -> Self { Self::text(t::GTST_String, string) }

    /// `GTTX_Text` (TEXT_KIND, create and set): the text shown. The list
    /// keeps the copy the gadget points to, so `GTTX_CopyText` is not needed.
    pub fn GTTX_Text(text: &'c CStr) -> Self { Self::text(t::GTTX_Text, text) }

    /// `GTCY_Labels` (CYCLE_KIND, required to create; set): the choices, at
    /// least one. Setting them without `GTCY_Active` makes the first active.
    pub fn GTCY_Labels(labels: &'c [&'c CStr]) -> Self { Self::labels(t::GTCY_Labels, labels) }

    /// `GTMX_Labels` (MX_KIND, required to create): the choices, at least one.
    pub fn GTMX_Labels(labels: &'c [&'c CStr]) -> Self { Self::labels(t::GTMX_Labels, labels) }

    /// `GTLV_Labels` (LISTVIEW_KIND, create and set): the rows. The list
    /// builds the Exec list GadTools shows; when set, the old one is detached
    /// first (`GTLV_Labels` of `~0`) and freed afterwards, as the Autodoc
    /// asks, and from V39 a selection beyond the new rows is removed.
    pub fn GTLV_Labels(rows: &'c [&'c CStr]) -> Self { Self::labels(t::GTLV_Labels, rows) }

    /// `GTLV_Selected` (LISTVIEW_KIND, create and set): the selected row,
    /// which must exist. `None` for no selection; GadTools can be told to
    /// remove a selection from V39 on only, so before V39 a `None` that is
    /// set is left out like the other V39 tags, and the selection stays.
    pub fn GTLV_Selected(row: Option<t::UWORD>) -> Self { Self::new(t::GTLV_Selected, row.map_or(!0, u32::from)) }

    /// `GTLV_ShowSelected` with NULL (LISTVIEW_KIND, create): show the
    /// selected row, beneath the list in V37 and highlighted from V39.
    pub fn GTLV_ShowSelected() -> Self { Self::new(t::GTLV_ShowSelected, 0) }

    /// `GTMX_TitlePlace` (MX_KIND, create, V39): show the label, here.
    pub fn GTMX_TitlePlace(place: Place) -> Self { Self::new(t::GTMX_TitlePlace, place as u32) }

    /// `PGA_Freedom` (SCROLLER_KIND and SLIDER_KIND, create): the direction;
    /// horizontal when not given.
    pub fn PGA_Freedom(freedom: Freedom) -> Self { Self::new(t::PGA_Freedom, freedom as u32) }
}

/// Defines the constructors of [`GadgetTag`] that take one number or boolean.
macro_rules! gadget_tags {
    ($($(#[$doc:meta])* $name:ident($value:ty);)*) => {
        impl GadgetTag<'_> {$(
            $(#[$doc])*
            pub fn $name(value: $value) -> Self { Self::new(t::$name, value as u32) }
        )*}
    };
}

gadget_tags! {
    /// `GT_Underscore` (all kinds, create): the character in the label that underlines the one after it.
    GT_Underscore(u8);
    /// `GA_Disabled` (all kinds but NUMBER_KIND and TEXT_KIND, create and set; LISTVIEW_KIND and MX_KIND from V39).
    GA_Disabled(bool);
    /// `GA_Immediate` (SCROLLER_KIND and SLIDER_KIND; BUTTON_KIND, INTEGER_KIND and STRING_KIND from V39; create): report `IDCMP_GADGETDOWN`.
    GA_Immediate(bool);
    /// `GA_RelVerify` (SCROLLER_KIND and SLIDER_KIND, create): report `IDCMP_GADGETUP`.
    GA_RelVerify(bool);
    /// `GA_TabCycle` (INTEGER_KIND and STRING_KIND, create): Tab moves to the next such gadget; true when not given.
    GA_TabCycle(bool);
    /// `GTCB_Checked` (CHECKBOX_KIND, create and set).
    GTCB_Checked(bool);
    /// `GTCB_Scaled` (CHECKBOX_KIND, create, V39): scale the box to the gadget's size.
    GTCB_Scaled(bool);
    /// `GTCY_Active` (CYCLE_KIND, create and set): the active choice, which must exist.
    GTCY_Active(u16);
    /// `GTMX_Active` (MX_KIND, create and set): the active choice, which must exist.
    GTMX_Active(u16);
    /// `GTMX_Spacing` (MX_KIND, create): pixels between the choices beyond the font's height.
    GTMX_Spacing(u16);
    /// `GTMX_Scaled` (MX_KIND, create, V39): scale the buttons to the gadget's size.
    GTMX_Scaled(bool);
    /// `GTIN_Number` (INTEGER_KIND, create and set).
    GTIN_Number(i32);
    /// `GTIN_MaxChars` (INTEGER_KIND, create): the most digits, 1 to 32; 10 when not given.
    GTIN_MaxChars(u16);
    /// `GTLV_Top` (LISTVIEW_KIND, create and set): the first row shown; GadTools limits it. A `UWORD` here; [`GetTag::GTLV_Top`] reads it into the longword every attribute is read into.
    GTLV_Top(u16);
    /// `GTLV_MakeVisible` (LISTVIEW_KIND, create and set, V39): scroll this row into view.
    GTLV_MakeVisible(u16);
    /// `GTLV_ReadOnly` (LISTVIEW_KIND, create).
    GTLV_ReadOnly(bool);
    /// `GTLV_ScrollWidth` (LISTVIEW_KIND, create): the scroll bar's width, above zero; 16 when not given.
    GTLV_ScrollWidth(u16);
    /// `LAYOUTA_Spacing` (LISTVIEW_KIND, create): extra pixels between rows.
    LAYOUTA_Spacing(u16);
    /// `GTNM_Number` (NUMBER_KIND, create and set).
    GTNM_Number(i32);
    /// `GTNM_Border` (NUMBER_KIND, create): a recessed border.
    GTNM_Border(bool);
    /// `GTTX_Border` (TEXT_KIND, create): a recessed border.
    GTTX_Border(bool);
    /// `GTPA_Depth` (PALETTE_KIND, create): bitplanes of colours offered, 1 to 8; 1 when not given. The gadget must be large enough for them: see [`Library::CreateGadgetA`].
    GTPA_Depth(u8);
    /// `GTPA_Color` (PALETTE_KIND, create and set): the selected pen, one the palette offers.
    GTPA_Color(u8);
    /// `GTPA_ColorOffset` (PALETTE_KIND, create): the first pen offered.
    GTPA_ColorOffset(u8);
    /// `GTPA_IndicatorWidth` (PALETTE_KIND, create): an indicator of the selected colour to the left, this wide.
    GTPA_IndicatorWidth(u16);
    /// `GTPA_IndicatorHeight` (PALETTE_KIND, create): an indicator above, this high.
    GTPA_IndicatorHeight(u16);
    /// `GTSC_Top` (SCROLLER_KIND, create and set): not negative.
    GTSC_Top(i16);
    /// `GTSC_Total` (SCROLLER_KIND, create and set): not negative.
    GTSC_Total(i16);
    /// `GTSC_Visible` (SCROLLER_KIND, create and set): at least 1.
    GTSC_Visible(i16);
    /// `GTSC_Arrows` (SCROLLER_KIND, create): arrow buttons of this size.
    GTSC_Arrows(u16);
    /// `GTSL_Min` (SLIDER_KIND, create): the lowest level; 0 when not given. It must be below `GTSL_Max`.
    GTSL_Min(i16);
    /// `GTSL_Max` (SLIDER_KIND, create): the highest level; 15 when not given.
    GTSL_Max(i16);
    /// `GTSL_Level` (SLIDER_KIND, create and set): the level, limited to the slider's range.
    GTSL_Level(i16);
    /// `GTST_MaxChars` (STRING_KIND, create): the most characters, 1 to 32766; 64 when not given.
    GTST_MaxChars(u16);
}

/// One attribute to read, for [`V39::GT_GetGadgetAttrsA`]: the tag of the
/// same name and the longword its value is stored in, as the Autodoc
/// demands for every attribute. A tag the gadget's kind does not have makes
/// the call read nothing.
#[repr(transparent)]
pub struct GetTag<'c>(t::TagItem, PhantomData<&'c mut u32>);

/// Defines the constructors of [`GetTag`].
macro_rules! get_tags {
    ($($(#[$doc:meta])* $name:ident;)*) => {
        impl<'c> GetTag<'c> {$(
            $(#[$doc])*
            pub fn $name(value: &'c mut u32) -> Self { Self(t::TagItem { ti_Tag: t::$name, ti_Data: core::ptr::from_mut(value) as u32 }, PhantomData) }
        )*}
    };
}

get_tags! {
    /// `GA_Disabled` (all kinds but NUMBER_KIND and TEXT_KIND): not zero when disabled.
    GA_Disabled;
    /// `GTCB_Checked` (CHECKBOX_KIND): not zero when checked.
    GTCB_Checked;
    /// `GTCY_Active` (CYCLE_KIND): the active choice.
    GTCY_Active;
    /// `GTMX_Active` (MX_KIND): the active choice.
    GTMX_Active;
    /// `GTIN_Number` (INTEGER_KIND): the number entered.
    GTIN_Number;
    /// `GTNM_Number` (NUMBER_KIND): the number shown.
    GTNM_Number;
    /// `GTLV_Top` (LISTVIEW_KIND): the first row shown.
    GTLV_Top;
    /// `GTLV_Selected` (LISTVIEW_KIND): the selected row, a `UWORD`; `~0` for none.
    GTLV_Selected;
    /// `GTPA_Color` (PALETTE_KIND): the selected pen.
    GTPA_Color;
    /// `GTPA_ColorOffset` (PALETTE_KIND): the first pen offered.
    GTPA_ColorOffset;
    /// `GTSC_Top` (SCROLLER_KIND).
    GTSC_Top;
    /// `GTSC_Total` (SCROLLER_KIND).
    GTSC_Total;
    /// `GTSC_Visible` (SCROLLER_KIND).
    GTSC_Visible;
    /// `GTSL_Min` (SLIDER_KIND), a `WORD`.
    GTSL_Min;
    /// `GTSL_Max` (SLIDER_KIND), a `WORD`.
    GTSL_Max;
    /// `GTSL_Level` (SLIDER_KIND), a `WORD`.
    GTSL_Level;
    /// `GTLV_Total` (LISTVIEW_KIND, V47): the number of rows. Before GadTools V47 the call reads nothing; [`Gadget::label_count`] counts them in every version.
    GTLV_Total;
    /// `GTLV_Visible` (LISTVIEW_KIND, V47): the number of rows the listview has room for, which may be more than it has. Before GadTools V47 the call reads nothing.
    GTLV_Visible;
    /// `GTLV_Labels` (LISTVIEW_KIND): the address of the Exec `List` of the rows, which is the gadget list's own copy; it is freed when the rows are next set. A number to compare or to hand to raw code; [`Gadget::label`] reads a row.
    GTLV_Labels;
    /// `GTCY_Labels` (CYCLE_KIND): the address of the NULL-terminated array of the choices, the gadget list's own copy, freed when they are next set; [`Gadget::label`] reads a choice.
    GTCY_Labels;
    /// `GTPA_ColorTable` (PALETTE_KIND): the address of the table of pens the palette offers; 0, a one-to-one mapping, for every palette made here.
    GTPA_ColorTable;
    /// `GTST_String` (STRING_KIND): the address of the gadget's buffer, which the user's typing changes; [`Gadget::string`] copies it.
    GTST_String;
    /// `GTTX_Text` (TEXT_KIND): the address of the text shown, the gadget list's own copy, freed when it is next set; [`Gadget::label`] copies it.
    GTTX_Text;
}

/// True for an attribute the Autodoc lists as readable for the kind in
/// this version of GadTools.
fn readable(version: u16, kind: Kind, tag: t::Tag) -> bool {
    use Kind::*;
    (version >= 47 || !matches!(tag, t::GTLV_Total | t::GTLV_Visible)) && matches!(
        (tag, kind),
        (t::GA_Disabled, Button | Checkbox | Cycle | Integer | ListView | Mx | Palette | Scroller | Slider | String)
            | (t::GTCB_Checked, Checkbox)
            | (t::GTCY_Active, Cycle)
            | (t::GTMX_Active, Mx)
            | (t::GTIN_Number, Integer)
            | (t::GTNM_Number, Number)
            | (t::GTLV_Top | t::GTLV_Selected | t::GTLV_Total | t::GTLV_Visible | t::GTLV_Labels, ListView)
            | (t::GTCY_Labels, Cycle)
            | (t::GTST_String, String)
            | (t::GTTX_Text, Text)
            | (t::GTPA_Color | t::GTPA_ColorOffset | t::GTPA_ColorTable, Palette)
            | (t::GTSC_Top | t::GTSC_Total | t::GTSC_Visible, Scroller)
            | (t::GTSL_Min | t::GTSL_Max | t::GTSL_Level, Slider)
    )
}

/// The tag list a call hands to GadTools.
struct Out {
    items: [t::TagItem; MAX_TAGS + 9],
    len: usize,
}

impl Out {
    fn new() -> Self { Self { items: [t::TagItem { ti_Tag: t::TAG_DONE, ti_Data: 0 }; MAX_TAGS + 9], len: 0 } }

    /// Appends a tag; the lists are sized so that every call's tags fit.
    fn push(&mut self, tag: t::Tag, data: u32) {
        self.items[self.len] = t::TagItem { ti_Tag: tag, ti_Data: data };
        self.len += 1;
    }
}

/// What a gadget's values are checked against.
#[derive(Clone, Copy)]
struct Limits {
    /// Choices of a cycle or mx gadget, rows of a listview.
    count: usize,
    /// A slider's range.
    min: i16,
    max: i16,
    /// The most characters of a string gadget.
    max_chars: usize,
    /// The first pen of a palette and how many it offers.
    low: u32,
    colors: u32,
}

/// What a tag list asks for that is checked once all of it is read.
#[derive(Default)]
struct Wanted<'c> {
    text: Option<&'c [u8]>,
    labels: Option<&'c [&'c CStr]>,
    active: Option<u32>,
    selected: Option<u32>,
    level: Option<i16>,
    color: Option<u32>,
    /// The width and height a palette's indicator takes from it.
    indicator: (u32, u32),
}

/// The next [`Record::serial`].
// ponytail: wraps after 2^32 gadgets; a wider counter if a program ever makes that many
static SERIAL: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(0);

/// What the list owns for one gadget. GadTools points into these blocks.
struct Record {
    next: *mut Record,
    /// The gadget, or NULL if GadTools did not make it.
    gadget: *mut t::Gadget,
    /// A number no other record has, so that a handle is not taken for a
    /// later gadget that came to lie at the same address.
    serial: u32,
    kind: Kind,
    limits: Limits,
    /// The copy of the label.
    label: *mut u8,
    /// A `TextAttr` and the copy of its name.
    font: *mut u8,
    /// The copy of `GTTX_Text` or `GTST_String` last given.
    text: *mut u8,
    /// The label array or Exec list last given.
    labels: *mut u8,
}

/// A list of GadTools gadgets from [`Library::CreateContext`], freed with all
/// its gadgets when dropped (`FreeGadgets`). It owns the place
/// `CreateContext` keeps the list's head in, which never moves, and copies
/// of every text, label array and Exec list its gadgets were given.
///
/// [`Intuition::AddGList`](crate::Intuition::AddGList) moves the list into a
/// window, which owns it until `RemoveGList` gives it back. A new set of
/// gadgets for the same window, as after a change of its size, is another
/// list: remove this one, free it, create and add the other.
///
/// The list is freed when dropped, or when the program ends if it is
/// forgotten (see [`crate::exit`]), and before the `VisualInfo` its gadgets
/// were made with. A list that is freed while it is in a window, whose guard
/// was forgotten, is taken out of the window first.
pub struct GadgetList<'v> {
    /// The gadget the next one is created after.
    last: *mut t::Gadget,
    /// The `VisualInfo` of the list's gadgets, once it has one.
    visual: Option<&'v VisualInfo<'v>>,
    /// A `CreateGadgetA` failed in GadTools; the list can only be freed.
    failed: bool,
    held: crate::exit::Tracked<HeldGadgets>,
}

// Nothing to give back here: the listed state does that. The impl makes the
// compiler keep what this value borrows alive until it is dropped, so the
// library handle cannot be dropped first and free the state under it.
impl Drop for GadgetList<'_> {
    fn drop(&mut self) {}
}

/// A gadget list to free, listed by [`crate::exit`] as made from its
/// `VisualInfo` once it has one.
pub(crate) struct HeldGadgets {
    gadtools: Base,
    /// Where `CreateContext` stored the head: Exec memory of the list's own.
    slot: *mut *mut t::Gadget,
    records: *mut Record,
    /// The state of the window the list is in, or NULL.
    window: Cell<*const crate::intuition::HeldWindow>,
}

impl HeldGadgets {
    /// The first gadget of the list.
    pub(crate) fn head(&self) -> *mut t::Gadget {
        // SAFETY: the slot is the list's own memory, written by `CreateContext`.
        unsafe { self.slot.read() }
    }

    /// Notes the window the list went into, or NULL when it left it.
    pub(crate) fn set_window(&self, window: *const crate::intuition::HeldWindow) { self.window.set(window) }
}

impl Drop for HeldGadgets {
    fn drop(&mut self) {
        let window = self.window.get();
        if !window.is_null() {
            // SAFETY: the window is open while it names this state, which it
            // does until the list leaves it; this takes the list out.
            unsafe { (*window).detach_gadgets() };
        }
        // SAFETY: the head is the one `CreateContext` stored, freed once; the
        // gadgets are in no window. Only then is what the gadgets pointed to
        // freed, and after that the opening `pin` took is given back.
        unsafe {
            FreeGadgets(self.gadtools, self.head());
            let mut record = self.records;
            while !record.is_null() {
                let next = (*record).next;
                for block in [(*record).label, (*record).font, (*record).text, (*record).labels, record.cast()] {
                    free(block);
                }
                record = next;
            }
            free(self.slot.cast());
            unpin(self.gadtools);
        }
    }
}

impl GadgetList<'_> {
    /// The list's state, for the window it goes into.
    pub(crate) fn state(&self) -> &HeldGadgets { &self.held }

    /// Gives up a list that stays in its window for good, for
    /// `intuition::Window::into_raw`.
    ///
    /// # Safety
    /// The window must keep the list until something else frees it.
    pub(crate) unsafe fn into_attached(self) {
        core::mem::forget(crate::exit::take!(self, held).into_inner());
    }

    /// The first gadget of the list (the context gadget), for raw vector
    /// calls. It belongs to the list.
    pub fn as_raw(&self) -> NonNull<t::Gadget> {
        // SAFETY: `CreateContext` succeeded, so the head is not NULL.
        unsafe { NonNull::new_unchecked(self.head()) }
    }

    /// The gadget that was created with this `ng_GadgetID`; of several, the
    /// one created first. A program that rebuilds its gadgets can find them
    /// again this way instead of keeping the handles.
    pub fn gadget(&self, id: t::UWORD) -> Option<Gadget> {
        let (mut found, mut record) = (None, self.held.records);
        // SAFETY: the records are the list's own, linked until it is
        // dropped, and a gadget that is not NULL lives as long.
        unsafe {
            while let Some(this) = NonNull::new(record) {
                if !(*record).gadget.is_null() && (*(*record).gadget).GadgetID == id {
                    found = Some(Gadget::of(this));
                }
                record = (*record).next;
            }
        }
        found
    }

    pub(crate) fn head(&self) -> *mut t::Gadget { self.held.head() }

    /// How many Intuition gadgets the list has, if it may be added to a
    /// window: not after a `CreateGadgetA` failed.
    pub(crate) fn count(&self) -> Option<t::WORD> {
        if self.failed {
            return None;
        }
        let (mut count, mut gadget) = (0, self.head());
        while !gadget.is_null() {
            count += 1;
            // SAFETY: the gadgets of a list in no window are linked by GadTools and end in NULL.
            gadget = unsafe { (*gadget).NextGadget };
        }
        t::WORD::try_from(count).ok()
    }

    /// True if the gadgets were made for this screen, or there are none.
    pub(crate) fn fits(&self, screen: NonNull<t::Screen>) -> bool {
        self.visual.is_none_or(|visual| visual.screen == screen)
    }

    /// The record of a handle, if it is one of this list's gadgets.
    // ponytail: walks the list; a table if a window ever has thousands of gadgets
    fn find(&self, gadget: &Gadget) -> Option<NonNull<Record>> {
        let mut record = self.held.records;
        // SAFETY: the records are the list's own, linked until it is dropped;
        // the handle's pointers are only compared.
        unsafe {
            while !record.is_null() && (record != gadget.record.as_ptr() || (*record).gadget != gadget.gadget.as_ptr() || (*record).serial != gadget.serial) {
                record = (*record).next;
            }
        }
        NonNull::new(record)
    }

    /// The handle of the gadget at this address, if `CreateGadgetA` returned it for this list.
    fn at(&self, address: *mut t::Gadget) -> Option<Gadget> {
        let mut record = self.held.records;
        // SAFETY: as for `find`; a record that matches has a live gadget.
        unsafe {
            while !record.is_null() && ((*record).gadget != address || address.is_null()) {
                record = (*record).next;
            }
            Some(Gadget::of(NonNull::new(record)?))
        }
    }

    /// True for an enabled string or integer gadget of this list.
    pub(crate) fn activatable(&self, gadget: &Gadget) -> bool {
        // SAFETY: a handle the list knows has a live gadget, whose flags are read.
        self.find(gadget).is_some() && matches!(gadget.kind, Kind::String | Kind::Integer) && unsafe { (*gadget.gadget.as_ptr()).Flags } & t::GFLG_DISABLED as u16 == 0
    }
}

/// A gadget of a [`GadgetList`], from [`Library::CreateGadgetA`],
/// [`GadgetList::gadget`] or [`IMsg::gadget`]: a copyable handle with what
/// the gadget was created as. It does not keep its list alive; the methods
/// that take it with a window check that it is one of the gadgets in that
/// window, and refuse it otherwise, as they do once its list is freed.
#[derive(Clone, Copy)]
pub struct Gadget {
    gadget: NonNull<t::Gadget>,
    record: NonNull<Record>,
    serial: u32,
    kind: Kind,
    id: t::UWORD,
    user_data: t::ULONG,
    /// `LeftEdge`, `TopEdge`, `Width`, `Height` as GadTools set them.
    place: [t::WORD; 4],
}

impl Gadget {
    /// # Safety
    /// The record must be one of a live list, with a gadget that is not NULL.
    unsafe fn of(record: NonNull<Record>) -> Self {
        // SAFETY: the caller's; the fields read here do not change after creation.
        unsafe {
            let (kind, serial, gadget) = ((*record.as_ptr()).kind, (*record.as_ptr()).serial, &*(*record.as_ptr()).gadget);
            Self { gadget: NonNull::from(gadget), record, serial, kind, id: gadget.GadgetID, user_data: gadget.UserData as t::ULONG, place: [gadget.LeftEdge, gadget.TopEdge, gadget.Width, gadget.Height] }
        }
    }

    /// The gadget, for raw vector calls. It belongs to its list and is
    /// freed with it.
    pub fn as_raw(&self) -> NonNull<t::Gadget> { self.gadget }

    /// The kind the gadget was created as.
    pub fn kind(&self) -> Kind { self.kind }

    /// `GadgetID`: the `ng_GadgetID` it was created with.
    pub fn gadget_id(&self) -> t::UWORD { self.id }

    /// `UserData`: the `ng_UserData` it was created with.
    pub fn user_data(&self) -> t::ULONG { self.user_data }

    /// `LeftEdge`: where GadTools put the gadget.
    pub fn left_edge(&self) -> t::WORD { self.place[0] }

    /// `TopEdge`: where GadTools put the gadget.
    pub fn top_edge(&self) -> t::WORD { self.place[1] }

    /// `Width`: the size GadTools gave the gadget.
    pub fn width(&self) -> t::WORD { self.place[2] }

    /// `Height`: the size GadTools gave the gadget.
    pub fn height(&self) -> t::WORD { self.place[3] }

    /// The Intuition string gadget of a STRING_KIND or INTEGER_KIND gadget
    /// that is in the list in `window`.
    fn string_gadget(&self, window: &Window<'_>) -> Option<&t::Gadget> {
        window.gadgets()?.find(self)?;
        // SAFETY: the list in the window knows the handle, so the gadget is alive.
        let gadget = unsafe { self.gadget.as_ref() };
        (matches!(self.kind, Kind::String | Kind::Integer) && gadget.GadgetType & t::GTYP_GTYPEMASK as u16 == t::GTYP_STRGADGET as u16).then_some(gadget)
    }

    /// Copies what a STRING_KIND or INTEGER_KIND gadget in `window` holds
    /// (the `Buffer` of its `StringInfo`) into `buffer`, cut to fit, and
    /// returns it. Task switching is forbidden during the copy, since the
    /// user's typing changes the text. `None` for another kind of gadget,
    /// for one that is not in the list in the window, and for an empty
    /// buffer.
    pub fn string<'b>(&self, window: &Window<'_>, buffer: &'b mut [u8]) -> Option<&'b CStr> {
        let length = self.string_into(window, buffer)?;
        CStr::from_bytes_with_nul(&buffer[..=length]).ok()
    }

    /// As [`Gadget::string`], but returns the length of the text: `buffer`
    /// holds that many bytes and a NUL after them, and stays the caller's
    /// to read, which suits a chain of `Option`s.
    pub fn string_into(&self, window: &Window<'_>, buffer: &mut [u8]) -> Option<usize> {
        let info = self.string_gadget(window)?.SpecialInfo.cast::<t::StringInfo>();
        if info.is_null() {
            return None;
        }
        // SAFETY: the gadget is an Intuition string gadget, whose
        // `SpecialInfo` is a `StringInfo` with a NUL-terminated `Buffer` of
        // `MaxChars` bytes; no other task runs while it is read.
        unsafe {
            crate::exec::Forbid(crate::exec_base());
            let length = copy_out((*info).Buffer, ((*info).MaxChars.max(1) - 1) as usize, buffer);
            crate::exec::Permit(crate::exec_base());
            length
        }
    }

    /// Whether the user is typing in a STRING_KIND or INTEGER_KIND gadget
    /// in `window`: `GACT_ACTIVEGADGET` in the gadget's `Activation`, as it
    /// was when the word was read. Intuition sets and clears the flag from
    /// its own task as the user clicks, presses Return or Tab, or works
    /// another window, and sends no event for every such change, so the
    /// answer can be out of date as soon as it is given (the header: "you
    /// cannot count on its value persisting while you do something on your
    /// program's task"): use it to tell the user why a key did nothing, not
    /// to decide what is safe to do. While it is true the keyboard goes to
    /// the gadget, and menu shortcuts (Right-Amiga keys) are not reported.
    ///
    /// `None` for another kind of gadget and for one that is not in the
    /// list in the window.
    pub fn is_active(&self, window: &Window<'_>) -> Option<bool> {
        let gadget = self.string_gadget(window)?;
        // SAFETY: the gadget is alive. Intuition may write the word; one read sees the old or the new.
        Some(unsafe { (&raw const gadget.Activation).read_volatile() } & t::GACT_ACTIVEGADGET as u16 != 0)
    }

    /// The record of the gadget, if it is in the list in `window`, and the
    /// number of labels it has.
    fn labelled(&self, window: &Window<'_>) -> Option<(NonNull<Record>, usize)> {
        let record = window.gadgets()?.find(self)?;
        // SAFETY: the record is one of the list the window owns.
        Some((record, unsafe { (*record.as_ptr()).limits.count }))
    }

    /// How many rows a LISTVIEW_KIND gadget in `window` has, or choices a
    /// CYCLE_KIND or MX_KIND gadget: those it was last given. `None` for
    /// another kind of gadget and for one that is not in the list in the
    /// window.
    pub fn label_count(&self, window: &Window<'_>) -> Option<usize> {
        Some(self.labelled(window)?.1).filter(|_| matches!(self.kind, Kind::ListView | Kind::Cycle | Kind::Mx))
    }

    /// Copies one of the texts a gadget in `window` shows into `buffer`,
    /// cut to fit and followed by a NUL, and returns its length: row
    /// `index` of a LISTVIEW_KIND gadget (`GTLV_Labels`), choice `index` of
    /// a CYCLE_KIND or MX_KIND gadget (`GTCY_Labels`, `GTMX_Labels`), and
    /// with `index` 0 the text of a TEXT_KIND gadget (`GTTX_Text`). These
    /// are the copies the gadget list made of what the gadget was last
    /// given, which is what GadTools points to; no V39 is needed.
    ///
    /// `None` for an index the gadget has no text for, a TEXT_KIND gadget
    /// that was given none, another kind of gadget, one that is not in the
    /// list in the window, and an empty buffer.
    pub fn label(&self, window: &Window<'_>, index: usize, buffer: &mut [u8]) -> Option<usize> {
        let (record, count) = self.labelled(window)?;
        // SAFETY: the record and its blocks are the list's own and change
        // only through `GT_SetGadgetAttrsA`, which this task is not in. A
        // listview's block is an Exec `List` and `count` nodes after it
        // (`copy_label_list`), a cycle's or mx's an array of `count`
        // pointers (`copy_label_array`); every text ends in a NUL.
        unsafe {
            let (labels, text) = ((*record.as_ptr()).labels, (*record.as_ptr()).text);
            let text: *const u8 = match self.kind {
                Kind::ListView if index < count && !labels.is_null() => (*labels.add(size_of::<t::List>()).cast::<t::Node>().add(index)).ln_Name.cast(),
                Kind::Cycle | Kind::Mx if index < count && !labels.is_null() => labels.cast::<*const u8>().add(index).read(),
                Kind::Text if index == 0 => text,
                _ => return None,
            };
            copy_out(text, usize::MAX, buffer)
        }
    }
}

/// Copies the text at `text`, at most `most` bytes of it, into `buffer`,
/// cut to fit, with a NUL after it, and returns its length. `None` for NULL
/// and for an empty buffer.
///
/// # Safety
/// `text` must be NULL or readable up to its NUL or for `most` bytes.
unsafe fn copy_out(text: *const u8, most: usize, buffer: &mut [u8]) -> Option<usize> {
    let room = buffer.len().checked_sub(1)?.min(most);
    if text.is_null() {
        return None;
    }
    let mut length = 0;
    // SAFETY: the caller's.
    while length < room && unsafe { *text.add(length) } != 0 {
        // SAFETY: the caller's.
        buffer[length] = unsafe { *text.add(length) };
        length += 1;
    }
    buffer[length] = 0;
    Some(length)
}

/// A message from [`Library::GT_GetIMsg`], given back when dropped
/// (`GT_ReplyIMsg`). It keeps the window borrowed: its gadgets cannot leave
/// it, nor the window close, before the message has gone back. A message
/// that is forgotten is given back before its window closes, or when the
/// program ends (see [`crate::exit`]).
pub struct IMsg<'m> {
    message: NonNull<t::IntuiMessage>,
    window: &'m Window<'m>,
    _held: crate::exit::Tracked<HeldIMsg>,
}

// Nothing to give back here: the listed state does that. The impl makes the
// compiler keep what this value borrows alive until it is dropped, so the
// library handle cannot be dropped first and free the state under it.
impl Drop for IMsg<'_> {
    fn drop(&mut self) {}
}

/// A message to give back, listed by [`crate::exit`] as made from its window.
struct HeldIMsg {
    /// GadTools, kept open by the window, or NULL for a message of a window
    /// without a gadget list, which GadTools never saw.
    gadtools: Base,
    message: *mut t::IntuiMessage,
}

impl Drop for HeldIMsg {
    fn drop(&mut self) {
        // SAFETY: GT_GetIMsg or GetMsg returned this message and it is
        // replied once, the same way, while its window, listed before it,
        // is still open and keeps GadTools open.
        unsafe {
            if self.gadtools.is_null() {
                crate::exec::ReplyMsg(crate::exec_base(), self.message.cast());
            } else {
                GT_ReplyIMsg(self.gadtools, self.message);
            }
        }
    }
}

impl IMsg<'_> {
    /// The message, for raw vector calls. It is GadTools': read it only.
    pub fn as_raw(&self) -> NonNull<t::IntuiMessage> { self.message }

    fn read(&self) -> &t::IntuiMessage {
        // SAFETY: the message is the program's to read until it is replied.
        unsafe { self.message.as_ref() }
    }

    /// `Class`: the event, one `IDCMP_` flag.
    pub fn class(&self) -> t::ULONG { self.read().Class }

    /// `Code`: a key, a menu number, a slider's level, a listview's row or another detail of the event.
    pub fn code(&self) -> t::UWORD { self.read().Code }

    /// `Qualifier`: the shift keys and buttons held, `IEQUALIFIER_` flags.
    pub fn qualifier(&self) -> t::UWORD { self.read().Qualifier }

    /// `MouseX`: the pointer's position relative to the window.
    pub fn mouse_x(&self) -> t::WORD { self.read().MouseX }

    /// `MouseY`: the pointer's position relative to the window.
    pub fn mouse_y(&self) -> t::WORD { self.read().MouseY }

    /// `Seconds`: when the event happened.
    pub fn seconds(&self) -> t::ULONG { self.read().Seconds }

    /// `Micros`: the microseconds of [`IMsg::seconds`].
    pub fn micros(&self) -> t::ULONG { self.read().Micros }

    /// The gadget in `IAddress`, for `IDCMP_GADGETUP`, `IDCMP_GADGETDOWN`
    /// and `IDCMP_MOUSEMOVE`: read its [`Gadget::gadget_id`]. `None` for
    /// other classes, and when the address is not that of a gadget
    /// `CreateGadgetA` returned for the list in the window; the address is
    /// only compared, never read through.
    pub fn gadget(&self) -> Option<Gadget> {
        if self.class() & (t::IDCMP_GADGETUP | t::IDCMP_GADGETDOWN | t::IDCMP_MOUSEMOVE) == 0 {
            return None;
        }
        self.window.gadgets()?.at(self.read().IAddress.cast())
    }
}

/// A refresh begun by [`Library::GT_BeginRefresh`], ended when dropped
/// (`GT_EndRefresh` with TRUE). It keeps the window borrowed exclusively:
/// until it ends, the window can only be drawn into, through
/// [`Refresh::rport`].
pub struct Refresh<'r> {
    gadtools: &'r Library,
    window: &'r Window<'r>,
    /// Begun with Intuition's `BeginRefresh`: the window has no gadget list.
    plain: bool,
}

impl Refresh<'_> {
    /// The window's RastPort, as [`Window::rport`] gives it: drawing is
    /// clipped to what needs refreshing.
    pub fn rport<'g>(&'g self, gfx: &'g crate::graphics::Library) -> crate::graphics::RastPort<'g> { self.window.rport(gfx) }
}

impl Drop for Refresh<'_> {
    fn drop(&mut self) {
        if self.plain {
            self.window.end_stale_refresh();
        } else if self.window.refresh_state().get() & IN_REFRESH != 0 {
            // SAFETY: the window is open and GT_BeginRefresh was called for it by this guard.
            unsafe { GT_EndRefresh(self.gadtools.as_raw(), self.window.as_raw().as_ptr(), 1) };
            self.window.refresh_state().set(self.window.refresh_state().get() & !IN_REFRESH);
        }
    }
}

/// The frame [`BevelTag::GTBB_FrameType`] draws.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub enum Frame {
    /// `BBFT_BUTTON`: as around a button.
    Button = t::BBFT_BUTTON as u8,
    /// `BBFT_RIDGE`: as around a string gadget.
    Ridge = t::BBFT_RIDGE as u8,
    /// `BBFT_ICONDROPBOX`: as for an icon drop box.
    IconDropBox = t::BBFT_ICONDROPBOX as u8,
}

/// One tag of [`Library::DrawBevelBoxA`].
#[derive(Clone, Copy)]
#[repr(transparent)]
pub struct BevelTag<'a>(t::TagItem, PhantomData<&'a ()>);

impl<'a> BevelTag<'a> {
    /// `GT_VisualInfo`: the drawing information of the window's screen. Required.
    pub fn GT_VisualInfo(vi: &'a VisualInfo<'_>) -> Self { Self(t::TagItem { ti_Tag: t::GT_VisualInfo, ti_Data: core::ptr::from_ref(vi) as u32 }, PhantomData) }

    /// `GTBB_Recessed`: a recessed box, not a raised one.
    pub fn GTBB_Recessed() -> Self { Self(t::TagItem { ti_Tag: t::GTBB_Recessed, ti_Data: 1 }, PhantomData) }

    /// `GTBB_FrameType` (V39; left out before): the kind of frame.
    pub fn GTBB_FrameType(frame: Frame) -> Self { Self(t::TagItem { ti_Tag: t::GTBB_FrameType, ti_Data: frame as u32 }, PhantomData) }
}

/// One entry of the array [`Library::CreateMenusA`] takes: the NDK's
/// `NewMenu`, with strings that cannot dangle. An array is the titles, each
/// followed by its items, each of those by its sub-items, and
/// [`NewMenu::END`] last, as in C.
#[derive(Clone, Copy)]
#[repr(transparent)]
pub struct NewMenu<'a>(t::NewMenu, PhantomData<&'a CStr>);

// SAFETY: the pointers are to strings borrowed immutably for 'a (`&'a CStr`,
// itself `Send` and `Sync`), NULL or the `NM_BARLABEL` marker; nothing is
// written through them. This lets an array be a `static`.
unsafe impl Send for NewMenu<'_> {}
// SAFETY: as above.
unsafe impl Sync for NewMenu<'_> {}

impl<'a> NewMenu<'a> {
    /// `NM_END`: the last entry of every array.
    pub const END: NewMenu<'static> = NewMenu(t::NewMenu { nm_Type: t::NM_END as u8, nm_Label: core::ptr::null(), nm_CommKey: core::ptr::null(), nm_Flags: 0, nm_MutualExclude: 0, nm_UserData: core::ptr::null_mut() }, PhantomData);

    /// An entry in the order of the C structure. `nm_Type` is `NM_TITLE`,
    /// `NM_ITEM` or `NM_SUB`. `nm_CommKey` is the command key, or with
    /// `NM_COMMANDSTRING` a text shown in its place (V39; the header says V37
    /// clears the flag, so the text's first character is the key there). `nm_Flags` are
    /// `NM_MENUDISABLED` for a title, and `CHECKIT`, `CHECKED`, `MENUTOGGLE`,
    /// `NM_ITEMDISABLED` and `NM_COMMANDSTRING` for an item; other bits are
    /// cleared. `nm_MutualExclude` has a bit for each item of the same menu
    /// that this one, when checked, unchecks. `nm_UserData` is a number of
    /// the program's own, read back from the item.
    pub const fn new(nm_Type: u8, nm_Label: &'a CStr, nm_CommKey: Option<&'a CStr>, nm_Flags: u16, nm_MutualExclude: i32, nm_UserData: u32) -> Self {
        let allowed = match nm_Type as u32 {
            t::NM_TITLE => t::NM_MENUDISABLED,
            t::NM_ITEM | t::NM_SUB => t::CHECKIT | t::CHECKED | t::MENUTOGGLE | t::NM_ITEMDISABLED | t::NM_COMMANDSTRING,
            _ => 0,
        };
        let key = match nm_CommKey {
            Some(key) => key.as_ptr(),
            None => core::ptr::null(),
        };
        NewMenu(t::NewMenu { nm_Type, nm_Label: nm_Label.as_ptr().cast(), nm_CommKey: key.cast(), nm_Flags: nm_Flags & allowed as u16, nm_MutualExclude, nm_UserData: nm_UserData as t::APTR }, PhantomData)
    }

    /// A separator bar: an `NM_ITEM` or `NM_SUB` entry whose label is
    /// [`NM_BARLABEL`].
    pub const fn barlabel(nm_Type: u8) -> NewMenu<'static> {
        NewMenu(t::NewMenu { nm_Type, nm_Label: NM_BARLABEL.cast(), nm_CommKey: core::ptr::null(), nm_Flags: 0, nm_MutualExclude: 0, nm_UserData: core::ptr::null_mut() }, PhantomData)
    }
}

/// True for an array `CreateMenusA` and Intuition can take: it starts with
/// a title, every menu has an item, sub-items follow an item, nothing is
/// beyond what a menu number can name (31 menus, 63 items, 31 sub-items),
/// no command key is empty, and it ends with `NM_END`.
fn well_formed(newmenu: &[NewMenu<'_>]) -> bool {
    let (mut menus, mut items, mut subs) = (0, 0, 0);
    for entry in newmenu {
        let bar = entry.0.nm_Label == NM_BARLABEL.cast();
        // SAFETY: a command key that is not NULL came from a `CStr`.
        let no_key = !entry.0.nm_CommKey.is_null() && unsafe { *entry.0.nm_CommKey.cast::<u8>() } == 0;
        match entry.0.nm_Type as u32 {
            t::NM_END => return menus > 0 && items > 0,
            t::NM_TITLE if !bar && (menus == 0 || items > 0) && menus < 31 => (menus, items, subs) = (menus + 1, 0, 0),
            t::NM_ITEM if menus > 0 && items < 63 && !no_key => (items, subs) = (items + 1, 0),
            t::NM_SUB if items > 0 && subs < 31 && !no_key => subs += 1,
            _ => return false,
        }
    }
    false
}

/// One tag of [`Library::CreateMenusA`] and [`Library::LayoutMenusA`].
#[derive(Clone, Copy)]
#[repr(transparent)]
pub struct MenuTag(t::TagItem);

impl MenuTag {
    /// `GTMN_FrontPen`: the pen of the menus' text; for `LayoutMenusA` from V39 only, left out before.
    pub fn GTMN_FrontPen(pen: u8) -> Self { Self(t::TagItem { ti_Tag: t::GTMN_FrontPen, ti_Data: pen as u32 }) }

    /// `GTMN_NewLookMenus` (`LayoutMenusA`, V39; V37 ignores it): lay out for a window opened with `WA_NewLookMenus`.
    pub fn GTMN_NewLookMenus(new_look: bool) -> Self { Self(t::TagItem { ti_Tag: t::GTMN_NewLookMenus, ti_Data: new_look as u32 }) }
}

/// [`Menus::state`]: `LayoutMenusA` succeeded.
const LAID_OUT: u8 = 1;
/// [`Menus::state`]: `SetMenuStrip` took the menus since they were laid out.
const WAS_SET: u8 = 4;

/// Menus from [`Library::CreateMenusA`], freed when dropped (`FreeMenus`).
/// They own copies of the strings of the `NewMenu` array they were made
/// from, which GadTools does not copy, and once laid out they borrow the
/// `VisualInfo`.
///
/// [`Intuition::SetMenuStrip`](crate::Intuition::SetMenuStrip) moves them
/// into a window, which owns them until `ClearMenuStrip` gives them back;
/// they are changed ([`Menus::item_mut`]) only while detached, as Intuition
/// demands.
///
/// They are freed when dropped, or when the program ends if they are
/// forgotten (see [`crate::exit`]), and when the GadTools handle is dropped
/// while they are forgotten: menus that are then a window's strip, of a
/// window whose guard was forgotten too, are cleared from it first.
pub struct Menus<'a> {
    menu: NonNull<t::Menu>,
    visual: Option<&'a VisualInfo<'a>>,
    state: Cell<u8>,
    held: crate::exit::Tracked<HeldMenus>,
}

// Nothing to give back here: the listed state does that. The impl makes the
// compiler keep what this value borrows alive until it is dropped, so the
// library handle cannot be dropped first and free the state under it.
impl Drop for Menus<'_> {
    fn drop(&mut self) {}
}

/// Menus to free, listed by [`crate::exit`] as made from the GadTools handle.
pub(crate) struct HeldMenus {
    gadtools: Base,
    menu: *mut t::Menu,
    /// The copy of the array and its strings.
    strings: *mut u8,
    /// The state of the window whose strip the menus are, or NULL.
    window: Cell<*const crate::intuition::HeldWindow>,
}

impl HeldMenus {
    /// Notes the window whose strip the menus became, or NULL when they left it.
    pub(crate) fn set_window(&self, window: *const crate::intuition::HeldWindow) { self.window.set(window) }
}

impl Drop for HeldMenus {
    fn drop(&mut self) {
        let window = self.window.get();
        if !window.is_null() {
            // SAFETY: the window is open while it names this state, which it
            // does until the menus leave it; this clears its strip.
            unsafe { (*window).detach_menus() };
        }
        // SAFETY: CreateMenusA returned these menus, freed once and no
        // window's strip; their strings go after them.
        unsafe {
            FreeMenus(self.gadtools, self.menu);
            free(self.strings);
        }
    }
}

impl Menus<'_> {
    /// The first `Menu`, for raw vector calls. It belongs to this value.
    pub fn as_raw(&self) -> NonNull<t::Menu> { self.menu }

    /// The menus' state, for the window whose strip they become.
    pub(crate) fn held(&self) -> &HeldMenus { &self.held }

    /// Gives up menus that stay a window's strip for good, for
    /// `intuition::Window::into_raw`.
    ///
    /// # Safety
    /// The window must keep the menus until something else frees them.
    pub(crate) unsafe fn into_attached(self) {
        core::mem::forget(crate::exit::take!(self, held).into_inner());
    }

    /// True if the menus may become the strip of a window on this screen.
    pub(crate) fn ready(&self, screen: NonNull<t::Screen>) -> bool {
        self.state.get() & LAID_OUT != 0 && self.visual.is_some_and(|visual| visual.screen == screen)
    }

    /// True if `SetMenuStrip` took the menus since they were laid out.
    pub(crate) fn was_set(&self) -> bool { self.state.get() & WAS_SET != 0 }

    /// The menus became the strip of the window with this state.
    pub(crate) fn attach(&self, window: &crate::intuition::HeldWindow) {
        self.state.set(self.state.get() | WAS_SET);
        self.held.set_window(window);
    }

    /// The menu a menu number selects and, unless the number has `NOITEM`,
    /// its item or sub-item. `None` for what the menus do not have.
    fn locate(&self, number: t::UWORD) -> Option<(NonNull<t::Menu>, Option<NonNull<t::MenuItem>>)> {
        use crate::intuition::{ITEMNUM, MENUNUM, SUBNUM};
        // SAFETY: the menus are linked by `CreateMenusA`, end in NULL and
        // live while this value does; only links are followed.
        unsafe {
            let mut menu = self.menu.as_ptr();
            for _ in 0..MENUNUM(number) {
                menu = (*NonNull::new(menu)?.as_ptr()).NextMenu;
            }
            let menu = NonNull::new(menu)?;
            if MENUNUM(number) as u32 == t::NOMENU {
                return None;
            }
            if ITEMNUM(number) as u32 == t::NOITEM {
                return (SUBNUM(number) as u32 == t::NOSUB).then_some((menu, None));
            }
            let mut item = (*menu.as_ptr()).FirstItem;
            for _ in 0..ITEMNUM(number) {
                item = (*NonNull::new(item)?.as_ptr()).NextItem;
            }
            if SUBNUM(number) as u32 != t::NOSUB {
                item = (*NonNull::new(item)?.as_ptr()).SubItem;
                for _ in 0..SUBNUM(number) {
                    item = (*NonNull::new(item)?.as_ptr()).NextItem;
                }
            }
            Some((menu, Some(NonNull::new(item)?)))
        }
    }

    /// True if the menus have the menu, item or sub-item of this number.
    pub(crate) fn exists(&self, number: t::UWORD) -> bool { self.locate(number).is_some() }

    pub(crate) fn item(&self, number: t::UWORD) -> Option<MenuItem<'_>> {
        Some(MenuItem { item: self.locate(number)?.1?, borrowed: PhantomData })
    }

    /// `GTMENU_USERDATA`: the `nm_UserData` of the title of the menu with
    /// this ordinal (the `MENUNUM` of a menu number); `None` without such a menu.
    pub fn menu_user_data(&self, menu: t::UWORD) -> Option<t::ULONG> {
        let menu = self.locate(crate::intuition::FULLMENUNUM(menu, t::NOITEM as u16, t::NOSUB as u16)).filter(|_| menu < 31)?.0;
        // SAFETY: `CreateMenusA` puts the user data after each `Menu`.
        Some(unsafe { menu.as_ptr().add(1).cast::<t::ULONG>().read() })
    }

    /// The item or sub-item a menu number selects, to change its flags:
    /// what C does between `ClearMenuStrip` and `ResetMenuStrip`. Menus a
    /// program holds are no window's strip. `None` for a number that selects
    /// no item.
    pub fn item_mut(&mut self, menuNumber: t::UWORD) -> Option<MenuItemMut<'_>> {
        Some(MenuItemMut { item: self.locate(menuNumber)?.1?, borrowed: PhantomData })
    }
}

/// An item or sub-item of [`Menus`], from
/// [`Intuition::ItemAddress`](crate::Intuition::ItemAddress), to read.
#[derive(Clone, Copy)]
pub struct MenuItem<'m> {
    item: NonNull<t::MenuItem>,
    borrowed: PhantomData<&'m ()>,
}

impl<'m> MenuItem<'m> {
    /// The item, for raw vector calls. It belongs to its menus.
    pub fn as_raw(&self) -> NonNull<t::MenuItem> { self.item }

    /// `Flags`: `CHECKED`, `ITEMENABLED`, `CHECKIT` and the others. Intuition
    /// changes `CHECKED` as the user chooses, so read it when the
    /// `IDCMP_MENUPICK` arrives.
    pub fn flags(&self) -> t::UWORD {
        // SAFETY: the item lives as long as its menus, which are borrowed. Intuition may write the word; one read sees the old or the new.
        unsafe { (&raw const (*self.item.as_ptr()).Flags).read_volatile() }
    }

    /// `NextSelect`: the menu number of the next item the user chose in the
    /// same session, `MENUNULL` after the last.
    pub fn next_select(&self) -> t::UWORD {
        // SAFETY: as for `flags`.
        unsafe { (&raw const (*self.item.as_ptr()).NextSelect).read_volatile() }
    }

    /// `MutualExclude`: a bit for each item of the same menu this one unchecks.
    pub fn mutual_exclude(&self) -> t::LONG {
        // SAFETY: as for `flags`; the field is not changed after creation.
        unsafe { (*self.item.as_ptr()).MutualExclude }
    }

    /// `GTMENUITEM_USERDATA`: the `nm_UserData` of the item's entry.
    pub fn user_data(&self) -> t::ULONG {
        // SAFETY: `CreateMenusA` puts the user data after each `MenuItem`.
        unsafe { self.item.as_ptr().add(1).cast::<t::ULONG>().read() }
    }

    /// The `IntuiText` in `ItemFill`, for an item that is a text. The
    /// `ITEMTEXT` flag says which it is: set, `ItemFill` is an `IntuiText`;
    /// clear, an `Image`, which is what GadTools makes for a separator bar.
    fn intui_text(&self) -> Option<&'m t::IntuiText> {
        // SAFETY: the item lives as long as its menus, which are borrowed
        // and came from `CreateMenusA`; with `ITEMTEXT`, a flag that never
        // changes, its `ItemFill` is NULL or an `IntuiText` GadTools made,
        // which only `LayoutMenusA` writes, with the menus borrowed exclusively.
        unsafe { (self.flags() as u32 & t::ITEMTEXT != 0).then(|| (*self.item.as_ptr()).ItemFill.cast::<t::IntuiText>().as_ref()).flatten() }
    }

    /// The pen the item's text is written in (`FrontPen` of the `IntuiText`
    /// in `ItemFill`): what `GTMN_FrontPen` set when the menus were made or
    /// laid out. `None` for a separator bar, which is an image.
    pub fn text_pen(&self) -> Option<t::UBYTE> { Some(self.intui_text()?.FrontPen) }

    /// The item's label (`IText` of the `IntuiText` in `ItemFill`): the
    /// copy the menus own. `None` for a separator bar.
    pub fn text(&self) -> Option<&'m CStr> {
        let text = self.intui_text()?.IText;
        // SAFETY: the label is NULL or the NUL-terminated copy `CreateMenusA`
        // was given, which the menus own and the borrow of them outlives.
        (!text.is_null()).then(|| unsafe { CStr::from_ptr(text.cast()) })
    }
}

/// An item or sub-item of detached [`Menus`], from [`Menus::item_mut`], to
/// change.
pub struct MenuItemMut<'m> {
    item: NonNull<t::MenuItem>,
    borrowed: PhantomData<&'m mut ()>,
}

impl MenuItemMut<'_> {
    /// `Flags`, as [`MenuItem::flags`].
    pub fn flags(&self) -> t::UWORD {
        // SAFETY: the item lives as long as its menus, which are borrowed and in no window.
        unsafe { (*self.item.as_ptr()).Flags }
    }

    /// `MutualExclude`, as [`MenuItem::mutual_exclude`]. Intuition applies
    /// it when the user checks an item; a program that sets `CHECKED`
    /// clears it on the excluded items itself.
    pub fn mutual_exclude(&self) -> t::LONG {
        // SAFETY: as for `flags`.
        unsafe { (*self.item.as_ptr()).MutualExclude }
    }

    /// Sets or clears `CHECKED`: one of the two changes after which
    /// `ResetMenuStrip` is allowed.
    pub fn set_checked(&mut self, checked: bool) { self.set(t::CHECKED as t::UWORD, checked) }

    /// Sets or clears `ITEMENABLED`, the other such change; what `OnMenu`
    /// and `OffMenu` do to an item of an attached strip.
    pub fn set_enabled(&mut self, enabled: bool) { self.set(t::ITEMENABLED as t::UWORD, enabled) }

    /// Sets `NextSelect`, the menu number of the next item of a multiple
    /// selection (`MENUNULL` for none), which otherwise only Intuition
    /// writes when the user picks several items in one go: for a program
    /// that tests how it follows the chain. Any number may be given;
    /// [`Intuition::ItemAddress`](crate::Intuition::ItemAddress) finds no
    /// item for one that selects nothing.
    pub fn set_next_select(&mut self, next: t::UWORD) {
        // SAFETY: the item belongs to menus borrowed exclusively and in no window, so Intuition neither reads nor writes it.
        unsafe { (*self.item.as_ptr()).NextSelect = next };
    }

    fn set(&mut self, flag: t::UWORD, on: bool) {
        // SAFETY: the item belongs to menus borrowed exclusively and in no window.
        unsafe { (*self.item.as_ptr()).Flags = (*self.item.as_ptr()).Flags & !flag | if on { flag } else { 0 } };
    }
}

impl Library {
    /// Gets the drawing information GadTools needs for a screen
    /// (`GetVisualInfoA` without tags), freed when the result is dropped.
    /// The screen guard stays borrowed. `None` without memory.
    ///
    /// ```no_run
    /// use amiga_sys::gadtools::{GadgetTag, Kind, NewGadget};
    /// use amiga_sys::intuition::WindowTag;
    /// use amiga_sys::types as t;
    /// let (exec, intuition, gadtools) = (amiga_sys::Exec::open(37)?, amiga_sys::Intuition::open(37)?, amiga_sys::Gadtools::open(37)?);
    /// let screen = intuition.LockPubScreen(None).ok_or("no screen")?;
    /// let vi = gadtools.GetVisualInfoA(&screen).ok_or("no visual info")?;
    /// let mut window = intuition.OpenWindowTagList(&[
    ///     WindowTag::Screen(&screen), WindowTag::InnerWidth(200), WindowTag::InnerHeight(40), WindowTag::CloseGadget(true),
    ///     WindowTag::DragBar(true), WindowTag::IDCMP(t::IDCMP_CLOSEWINDOW | t::IDCMP_REFRESHWINDOW | t::BUTTONIDCMP),
    /// ]).ok_or("no window")?;
    /// let mut list = gadtools.CreateContext().ok_or("no memory")?;
    /// let ng = NewGadget {
    ///     ng_LeftEdge: window.border_left() as i16 + 10, ng_TopEdge: window.border_top() as i16 + 10, ng_Width: 100, ng_Height: 14,
    ///     ng_GadgetText: Some(c"_Beep"), ng_TextAttr: screen.font().ok_or("no font")?, ng_GadgetID: 1,
    ///     ng_Flags: t::PLACETEXT_IN, ng_VisualInfo: &vi, ng_UserData: 0,
    /// };
    /// gadtools.CreateGadgetA(Kind::Button, &mut list, &ng, &[GadgetTag::GT_Underscore(b'_')]).ok_or("no gadget")?;
    /// intuition.AddGList(&mut window, list, !0).map_err(|_| "gadgets not added")?;
    /// intuition.RefreshGList(&window);
    /// gadtools.GT_RefreshWindow(&window);
    /// loop {
    ///     exec.Wait(window.signal_mask());
    ///     loop {
    ///         let Some(message) = gadtools.GT_GetIMsg(&window) else { break };
    ///         let (class, id) = (message.class(), message.gadget().map(|gadget| gadget.gadget_id()));
    ///         gadtools.GT_ReplyIMsg(message);
    ///         match (class, id) {
    ///             (t::IDCMP_CLOSEWINDOW, _) => return Ok(()),
    ///             (t::IDCMP_REFRESHWINDOW, _) => drop(gadtools.GT_BeginRefresh(&mut window)),
    ///             (t::IDCMP_GADGETUP, Some(1)) => intuition.DisplayBeep(&screen),
    ///             _ => {}
    ///         }
    ///     }
    /// }
    /// # Ok::<(), Box<dyn core::error::Error>>(())
    /// ```
    pub fn GetVisualInfoA<'s>(&'s self, screen: &'s Screen<'_>) -> Option<VisualInfo<'s>> {
        let gadtools = pin()?;
        // SAFETY: the screen is open or locked and stays so while the result borrows its guard; no tags.
        let Some(info) = NonNull::new(unsafe { GetVisualInfoA(gadtools, screen.as_raw().as_ptr(), core::ptr::null()) }) else {
            // SAFETY: nothing was made through the opening.
            unsafe { unpin(gadtools) };
            return None;
        };
        // Dropping the state on failure frees the info and gives back the opening.
        let state = HeldVisual { gadtools, info: info.as_ptr() };
        // SAFETY: the result borrows the screen guard, so it cannot outlive it.
        let held = unsafe { crate::exit::Tracked::with_parent(state, screen.parent()) }.ok()?;
        Some(VisualInfo { info, screen: screen.as_raw(), held, _life: core::marker::PhantomData })
    }

    /// Frees a screen's drawing information (`FreeVisualInfo`), as dropping
    /// it does.
    pub fn FreeVisualInfo(&self, vi: VisualInfo<'_>) {
        drop(vi);
    }

    /// Starts a list of gadgets (`CreateContext`), freed with its gadgets
    /// when the result is dropped. The gadget pointer `CreateContext` writes
    /// through is the list's own. `None` without memory.
    ///
    /// The list is freed when dropped, or when the program ends if it is
    /// forgotten (see [`crate::exit`]); once it has a gadget it goes with
    /// its `VisualInfo`, and until then with this handle.
    pub fn CreateContext(&self) -> Option<GadgetList<'_>> {
        // Once listed as made from the VisualInfo, the list may be freed
        // after this handle has closed GadTools; it keeps GadTools open itself.
        let gadtools = pin()?;
        let Some(slot) = NonNull::new(alloc(size_of::<*mut t::Gadget>()).cast::<*mut t::Gadget>()) else {
            // SAFETY: nothing was made through the opening.
            unsafe { unpin(gadtools) };
            return None;
        };
        // SAFETY: the slot is writable, holds NULL and stays where it is until FreeGadgets.
        let context = unsafe { CreateContext(gadtools, slot.as_ptr()) };
        if context.is_null() {
            // SAFETY: nothing was made that could point to the slot, nor through the opening.
            unsafe {
                free(slot.as_ptr().cast());
                unpin(gadtools);
            }
            return None;
        }
        // Dropping the state on failure frees the context and gives back the opening.
        let state = HeldGadgets { gadtools, slot: slot.as_ptr(), records: core::ptr::null_mut(), window: Cell::new(core::ptr::null()) };
        // SAFETY: the list borrows the handle, so it cannot outlive it.
        let held = unsafe { crate::exit::Tracked::with_parent(state, self.parent()) }.ok()?;
        Some(GadgetList { last: context, visual: None, failed: false, held })
    }

    /// Frees a list and its gadgets (`FreeGadgets`), as dropping it does.
    pub fn FreeGadgets(&self, gad: GadgetList<'_>) {
        drop(gad);
    }

    /// Reads one tag of a list: `Some(true)` to pass it on as it is,
    /// `Some(false)` when it is left out or settled later, `None` for a tag
    /// the kind or the call does not take, or a value out of range.
    fn admit<'c>(&self, create: bool, kind: Kind, tag: &GadgetTag<'c>, limits: &mut Limits, wanted: &mut Wanted<'c>) -> Option<bool> {
        use Kind::*;
        let since39 = Some(self.version() >= 39);
        let data = tag.data;
        Some(match (tag.tag, kind) {
            (t::GT_Underscore, _) if create => true,
            (t::GA_Disabled, Button | Checkbox | Cycle | Integer | Palette | Scroller | Slider | String) => true,
            (t::GA_Disabled, ListView | Mx) => return since39,
            (t::GA_Immediate | t::GA_RelVerify, Scroller | Slider) if create => true,
            (t::GA_Immediate, Button | Integer | String) if create => return since39,
            (t::GA_TabCycle, Integer | String) if create => true,
            (t::GTCB_Checked, Checkbox) => true,
            (t::GTCB_Scaled, Checkbox) if create => return since39,
            (t::GTCY_Labels | t::GTMX_Labels | t::GTLV_Labels, _) if matches!((tag.tag, kind), (t::GTCY_Labels, Cycle) | (t::GTLV_Labels, ListView)) || (create && kind == Mx && tag.tag == t::GTMX_Labels) => {
                // SAFETY: only the three label constructors make these tags, from a slice borrowed for 'c.
                wanted.labels = Some(unsafe { core::slice::from_raw_parts(data as *const &'c CStr, tag.len) });
                false
            }
            (t::GTCY_Active, Cycle) | (t::GTMX_Active, Mx) => {
                wanted.active = Some(data);
                false
            }
            (t::GTMX_Spacing, Mx) if create => true,
            (t::GTMX_Scaled | t::GTMX_TitlePlace, Mx) if create => return since39,
            (t::GTIN_Number, Integer) | (t::GTNM_Number, Number) => true,
            (t::GTIN_MaxChars, Integer) if create && (1..=32).contains(&data) => true,
            (t::GTLV_Top, ListView) => true,
            (t::GTLV_MakeVisible, ListView) => return since39,
            (t::GTLV_Selected, ListView) => {
                wanted.selected = Some(data);
                false
            }
            (t::GTLV_ReadOnly | t::GTLV_ShowSelected | t::LAYOUTA_Spacing, ListView) if create => true,
            (t::GTLV_ScrollWidth, ListView) if create && data > 0 => true,
            (t::GTNM_Border, Number) | (t::GTTX_Border, Text) if create => true,
            (t::GTPA_Depth, Palette) if create && (1..=8).contains(&data) => {
                limits.colors = 1 << data;
                true
            }
            (t::GTPA_ColorOffset, Palette) if create => {
                limits.low = data;
                true
            }
            (t::GTPA_Color, Palette) => {
                wanted.color = Some(data);
                false
            }
            (t::GTPA_IndicatorWidth, Palette) if create => {
                wanted.indicator.0 = data;
                true
            }
            (t::GTPA_IndicatorHeight, Palette) if create => {
                wanted.indicator.1 = data;
                true
            }
            (t::GTSC_Top | t::GTSC_Total, Scroller) if data <= 0x7FFF => true,
            (t::GTSC_Visible, Scroller) if (1..=0x7FFF).contains(&data) => true,
            (t::GTSC_Arrows, Scroller) if create => true,
            (t::PGA_Freedom, Scroller | Slider) if create => true,
            (t::GTSL_Min, Slider) if create => {
                limits.min = data as i16;
                true
            }
            (t::GTSL_Max, Slider) if create => {
                limits.max = data as i16;
                true
            }
            (t::GTSL_Level, Slider) => {
                wanted.level = Some(data as i16);
                false
            }
            (t::GTST_String, String) | (t::GTTX_Text, Text) => {
                // SAFETY: only the two text constructors make these tags, from a string borrowed for 'c.
                wanted.text = Some(unsafe { core::slice::from_raw_parts(data as *const u8, tag.len) });
                false
            }
            (t::GTST_MaxChars, String) if create && (1..=0x7FFE).contains(&data) => {
                limits.max_chars = data as usize;
                false
            }
            _ => return None,
        })
    }

    /// Checks what was held back by [`Library::admit`] against the gadget's
    /// limits and appends it to `out`. Returns the new text and label blocks
    /// the gadget will point to (NULL for none), or `None`, with nothing
    /// allocated, for a value out of range or without memory.
    fn settle(&self, create: bool, kind: Kind, limits: &mut Limits, wanted: &Wanted<'_>, out: &mut Out) -> Option<(*mut u8, *mut u8)> {
        use Kind::*;
        // A listview always has a list of the gadget list's own.
        let labels = wanted.labels.or((create && kind == ListView).then_some(&[]));
        if let Some(labels) = labels {
            if labels.len() > 0x7FFE || (kind != ListView && labels.is_empty()) {
                return None;
            }
            limits.count = labels.len();
        } else if create && matches!(kind, Cycle | Mx) {
            return None;
        }
        // The first choice is active unless another is asked for.
        let active = wanted.active.or((matches!(kind, Cycle | Mx) && labels.is_some()).then_some(0));
        if active.is_some_and(|active| active as usize >= limits.count) {
            return None;
        }
        if let Some(active) = active {
            out.push(if kind == Cycle { t::GTCY_Active } else { t::GTMX_Active }, active);
        }
        match wanted.selected {
            // No selection is what a new listview has; it can be set from V39 on, and is left out before.
            Some(u32::MAX) if create || self.version() < 39 => {}
            Some(row) if row != u32::MAX && row as usize >= limits.count => return None,
            Some(row) => out.push(t::GTLV_Selected, row),
            None => {}
        }
        if kind == Slider {
            if limits.min >= limits.max {
                return None;
            }
            if let Some(level) = wanted.level.or(create.then_some(0)) {
                out.push(t::GTSL_Level, level.clamp(limits.min, limits.max) as u32);
            }
        }
        if kind == Palette {
            if limits.low + limits.colors > 256 {
                return None;
            }
            let pens = limits.low..limits.low + limits.colors;
            // The default pen 1 where the palette offers it, else its first.
            if let Some(color) = wanted.color.or(create.then_some(if pens.contains(&1) { 1 } else { limits.low })) {
                if !pens.contains(&color) {
                    return None;
                }
                out.push(t::GTPA_Color, color);
            }
        }
        if create && kind == String {
            out.push(t::GTST_MaxChars, limits.max_chars as u32);
        }
        let text = match wanted.text {
            Some(text) => {
                let copy = copy_text(if kind == String { &text[..text.len().min(limits.max_chars)] } else { text });
                if copy.is_null() {
                    return None;
                }
                out.push(if kind == String { t::GTST_String } else { t::GTTX_Text }, copy as u32);
                copy
            }
            None => core::ptr::null_mut(),
        };
        let block = match labels {
            Some(labels) => {
                let block = if kind == ListView { copy_label_list(labels) } else { copy_label_array(labels) };
                if block.is_null() {
                    // SAFETY: GadTools has not seen the copy.
                    unsafe { free(text) };
                    return None;
                }
                out.push(match kind { Cycle => t::GTCY_Labels, Mx => t::GTMX_Labels, _ => t::GTLV_Labels }, block as u32);
                block
            }
            None => core::ptr::null_mut(),
        };
        Some((text, block))
    }

    /// Creates a gadget of `kind` at the end of a list (`CreateGadgetA`; the
    /// list stands for the previous gadget). The result is a handle for
    /// [`Library::GT_SetGadgetAttrsA`]; the gadget itself belongs to the
    /// list. See [`Library::GetVisualInfoA`] for a whole window.
    ///
    /// `None`, with the list as it was, for more than 24 tags, a tag the
    /// kind does not take when created, a value out of the range its
    /// constructor names, a width or height below 1, a `VisualInfo` other
    /// than that of the list's earlier gadgets, and without memory for the
    /// copies. `None` also when GadTools does not make the gadget (no
    /// memory, a font `OpenFont` does not find); the list then takes no more
    /// gadgets and cannot be added to a window, as GadTools may have left it
    /// incomplete: free it.
    ///
    /// The Autodoc does not say how small a gadget of each kind may be.
    /// GadTools itself refuses some that are too small. A palette is refused
    /// here unless, beside its indicator, it is at least 8 by 8 pixels and
    /// has 16 pixels for each colour: a smaller one was seen to crash.
    pub fn CreateGadgetA<'v>(&self, kind: Kind, gad: &mut GadgetList<'v>, ng: &NewGadget<'v, '_>, taglist: &[GadgetTag<'_>]) -> Option<Gadget> {
        if gad.failed || ng.ng_Width < 1 || ng.ng_Height < 1 || taglist.len() > MAX_TAGS || gad.visual.is_some_and(|visual| !core::ptr::eq(visual, ng.ng_VisualInfo)) {
            return None;
        }
        let mut limits = Limits { count: 0, min: 0, max: 15, max_chars: 64, low: 0, colors: 2 };
        let (mut wanted, mut out) = (Wanted::default(), Out::new());
        for tag in taglist {
            if self.admit(true, kind, tag, &mut limits, &mut wanted)? {
                out.push(tag.tag, tag.data);
            }
        }
        if kind == Kind::Palette {
            // GadTools V47 was seen to crash on a palette of 256 colours in one pixel.
            let (width, height) = ((ng.ng_Width as u32).saturating_sub(wanted.indicator.0), (ng.ng_Height as u32).saturating_sub(wanted.indicator.1));
            if width < 8 || height < 8 || width * height < 16 * limits.colors {
                return None;
            }
        }
        let (text, labels) = self.settle(true, kind, &mut limits, &wanted, &mut out)?;
        if gad.visual.is_none() {
            // The first gadget names the VisualInfo: from here on the list is
            // listed as made from it, so that it is freed before it.
            let node = crate::exit::Reserved::new()?;
            // SAFETY: the field is read once and written back at once, and
            // nothing between can unwind. Nothing is made from the list, and
            // it is in no window, which would own it. It borrows the
            // VisualInfo, so it cannot outlive it.
            unsafe {
                let state = core::ptr::read(&gad.held).into_inner();
                core::ptr::write(&mut gad.held, node.list(state, ng.ng_VisualInfo.held.parent()));
            }
        }
        let record = alloc(size_of::<Record>()).cast::<Record>();
        let label = ng.ng_GadgetText.map_or(core::ptr::null_mut(), |text| copy_text(text.to_bytes()));
        let name = ng.ng_TextAttr.ta_Name.to_bytes();
        let font = alloc(size_of::<t::TextAttr>() + name.len() + 1);
        if record.is_null() || font.is_null() || (label.is_null() && ng.ng_GadgetText.is_some()) {
            // SAFETY: GadTools has seen none of the blocks.
            unsafe { [text, labels, label, font, record.cast()].into_iter().for_each(|block| free(block)) };
            return None;
        }
        // SAFETY: the font block has room for a TextAttr and the name after it, and is cleared.
        unsafe {
            let copy = font.add(size_of::<t::TextAttr>());
            copy.copy_from_nonoverlapping(name.as_ptr(), name.len());
            font.cast::<t::TextAttr>().write(t::TextAttr { ta_Name: copy.cast(), ta_YSize: ng.ng_TextAttr.ta_YSize, ta_Style: ng.ng_TextAttr.ta_Style, ta_Flags: ng.ng_TextAttr.ta_Flags });
        }
        let mut new = t::NewGadget {
            ng_LeftEdge: ng.ng_LeftEdge,
            ng_TopEdge: ng.ng_TopEdge,
            ng_Width: ng.ng_Width,
            ng_Height: ng.ng_Height,
            ng_GadgetText: label.cast(),
            ng_TextAttr: font.cast(),
            ng_GadgetID: ng.ng_GadgetID,
            ng_Flags: ng.ng_Flags & (t::PLACETEXT_LEFT | t::PLACETEXT_RIGHT | t::PLACETEXT_ABOVE | t::PLACETEXT_BELOW | t::PLACETEXT_IN | t::NG_HIGHLABEL),
            ng_VisualInfo: ng.ng_VisualInfo.info.as_ptr(),
            ng_UserData: ng.ng_UserData as t::APTR,
        };
        // SAFETY: the previous gadget is the context or the one made last in
        // this list, which is in no window: the program has it. The
        // NewGadget is valid for the call; its label and font, and every
        // pointer in the tags, are blocks the list owns until after
        // FreeGadgets; its VisualInfo is borrowed for as long as the list
        // lives. The tags are those the Autodoc lists for the kind, with
        // values in range, and end in TAG_DONE.
        let gadget = unsafe { CreateGadgetA(self.as_raw(), kind as t::ULONG, gad.last, &mut new, out.items.as_ptr()) };
        // SAFETY: the record block is new and large enough. It is linked
        // even after a failure: what GadTools left of the gadget may point
        // to the blocks, which are then freed after FreeGadgets.
        unsafe { record.write(Record { next: gad.held.records, gadget, serial: SERIAL.fetch_add(1, core::sync::atomic::Ordering::Relaxed), kind, limits, label, font, text, labels }) };
        gad.held.records = record;
        gad.visual = Some(ng.ng_VisualInfo);
        if gadget.is_null() {
            gad.failed = true;
            return None;
        }
        gad.last = gadget;
        // SAFETY: the record was just written, with a gadget that is not NULL.
        Some(unsafe { Gadget::of(NonNull::new_unchecked(record)) })
    }

    /// The window of `win`, ready for a GadTools call on its gadgets: it
    /// has a gadget list, `GT_RefreshWindow` was called for it, no refresh
    /// is under way, and `gad`, if given, is one of the list's gadgets,
    /// whose record is returned.
    fn ready(&self, win: &Window<'_>, gad: Option<&Gadget>) -> Option<(*mut t::Window, Option<NonNull<Record>>)> {
        // A live refresh borrows the window exclusively, so one still marked is stale.
        win.end_stale_refresh();
        let list = win.gadgets().filter(|_| win.refresh_state().get() & REFRESHED != 0)?;
        let record = match gad {
            Some(gad) => Some(list.find(gad)?),
            None => None,
        };
        Some((win.as_raw().as_ptr(), record))
    }

    /// Changes attributes of a gadget in its window and redraws it
    /// (`GT_SetGadgetAttrsA`). True when GadTools was given the tags.
    ///
    /// False, with nothing changed, for a gadget that is not in the list in
    /// the window, before `GT_RefreshWindow`, for more than 24 tags, a tag
    /// the kind does not take when set, a value out of the range its
    /// constructor names, and without memory for a copy. It cannot be
    /// called during a refresh: [`Library::GT_BeginRefresh`] borrows the
    /// window exclusively.
    pub fn GT_SetGadgetAttrsA(&self, gad: &Gadget, win: &Window<'_>, taglist: &[GadgetTag<'_>]) -> bool {
        self.set(gad, win, taglist).is_some()
    }

    fn set(&self, gad: &Gadget, win: &Window<'_>, taglist: &[GadgetTag<'_>]) -> Option<()> {
        let (window, Some(record)) = self.ready(win, Some(gad))? else {
            return None;
        };
        if taglist.len() > MAX_TAGS {
            return None;
        }
        let record = record.as_ptr();
        // SAFETY: the record is one of the list the window owns.
        let (kind, mut limits) = unsafe { ((*record).kind, (*record).limits) };
        let (mut wanted, mut out) = (Wanted::default(), Out::new());
        for tag in taglist {
            if self.admit(false, kind, tag, &mut limits, &mut wanted)? {
                out.push(tag.tag, tag.data);
            }
        }
        let rows = wanted.labels.filter(|_| kind == Kind::ListView);
        if let (Some(rows), None, true) = (rows, wanted.selected, self.version() >= 39) {
            // The Autodoc does not say what becomes of a selection beyond the new rows.
            let mut selected = !0u32;
            let get = [t::TagItem { ti_Tag: t::GTLV_Selected, ti_Data: &raw mut selected as u32 }, t::TagItem { ti_Tag: t::TAG_DONE, ti_Data: 0 }];
            // SAFETY: V39 or later; the gadget is a listview in this open window and the value a writable longword.
            unsafe { GT_GetGadgetAttrsA(self.as_raw(), gad.gadget.as_ptr(), window, core::ptr::null_mut(), get.as_ptr()) };
            if selected as u16 as usize >= rows.len() {
                wanted.selected = Some(!0);
            }
        }
        let (text, labels) = self.settle(false, kind, &mut limits, &wanted, &mut out)?;
        // SAFETY: the gadget is one of the list in this open window, which
        // is not being refreshed; no requester. The tags are those the
        // Autodoc lists for setting on this kind, with values in range, end
        // in TAG_DONE, and point only to blocks the list owns from here on.
        // A listview's rows are detached before the new ones are given. The
        // record is written through the list's own pointer; nothing borrows it.
        unsafe {
            if rows.is_some() {
                let detach = [t::TagItem { ti_Tag: t::GTLV_Labels, ti_Data: !0 }, t::TagItem { ti_Tag: t::TAG_DONE, ti_Data: 0 }];
                GT_SetGadgetAttrsA(self.as_raw(), gad.gadget.as_ptr(), window, core::ptr::null_mut(), detach.as_ptr());
            }
            GT_SetGadgetAttrsA(self.as_raw(), gad.gadget.as_ptr(), window, core::ptr::null_mut(), out.items.as_ptr());
            // The gadget has the new blocks; the ones before have no user.
            (*record).limits = limits;
            if !text.is_null() {
                free(core::mem::replace(&mut (*record).text, text));
            }
            if !labels.is_null() {
                free(core::mem::replace(&mut (*record).labels, labels));
            }
        }
        Some(())
    }

    /// Draws the GadTools gadgets of a window for the first time
    /// (`GT_RefreshWindow`), after [`Intuition::AddGList`](crate::Intuition::AddGList)
    /// and `RefreshGList`. The other GadTools calls on the window's gadgets
    /// do nothing before it. Nothing is done for a window without a gadget
    /// list.
    pub fn GT_RefreshWindow(&self, win: &Window<'_>) {
        win.end_stale_refresh();
        if win.gadgets().is_some() {
            // SAFETY: the window is open and has the GadTools gadgets `AddGList` gave it; no requester.
            unsafe { GT_RefreshWindow(self.as_raw(), win.as_raw().as_ptr(), core::ptr::null_mut()) };
            win.refresh_state().set(win.refresh_state().get() | REFRESHED);
        }
    }

    /// Takes the next message of a window, if one is waiting (`GT_GetIMsg`
    /// on its `UserPort`). It is given back when the result is dropped.
    ///
    /// Which call gives a window's messages depends on what is in it:
    ///
    /// | the window has | `GT_GetIMsg` | [`Window::get_msg`] |
    /// |---|---|---|
    /// | no gadget list | the next message, by exec's `GetMsg` | the next message |
    /// | a list, before `GT_RefreshWindow` | `None` | `None` |
    /// | a list, after `GT_RefreshWindow` | the next message that is not GadTools' own business | `None` |
    ///
    /// A message neither call gives stays queued, so a loop on `GT_GetIMsg`
    /// alone sees every message in order, across `RemoveGList` and
    /// `AddGList`; only messages about gadgets that were removed are gone
    /// (see `RemoveGList`). `None` also for a window with no port.
    pub fn GT_GetIMsg<'m>(&'m self, iport: &'m Window<'_>) -> Option<IMsg<'m>> {
        iport.end_stale_refresh();
        let port = iport.user_port()?;
        let node = crate::exit::Reserved::new()?;
        let (gadtools, message) = if iport.gadgets().is_none() {
            // SAFETY: the port is the window's; only Intuition sends to it, and it sends IntuiMessages.
            (core::ptr::null_mut(), unsafe { crate::exec::GetMsg(crate::exec_base(), port.as_ptr()) }.cast())
        } else if iport.refresh_state().get() & REFRESHED != 0 {
            // The message is given back through GadTools, which the window
            // keeps open so that it can be after this handle is gone.
            let gadtools = iport.state().keep_gadtools()?;
            // SAFETY: the port is the UserPort of an open window that has GadTools gadgets.
            (gadtools, unsafe { GT_GetIMsg(gadtools, port.as_ptr()) })
        } else {
            return None;
        };
        let message = NonNull::new(message)?;
        // SAFETY: the message borrows the window's guard, whose state is the parent.
        let held = unsafe { node.list(HeldIMsg { gadtools, message: message.as_ptr() }, iport.parent()) };
        Some(IMsg { message, window: iport, _held: held })
    }

    /// Gives a message back (`GT_ReplyIMsg`), as dropping it does.
    pub fn GT_ReplyIMsg(&self, imsg: IMsg<'_>) {
        drop(imsg);
    }

    /// Begins the refresh an `IDCMP_REFRESHWINDOW` asks for
    /// (`GT_BeginRefresh`; Intuition's `BeginRefresh` for a window without
    /// a gadget list); it ends when the result is dropped. Every such
    /// message must be answered at least with
    /// `drop(gadtools.GT_BeginRefresh(&mut window))`, once the message has
    /// been given back: it borrows the window too. A `while let` loop keeps
    /// its message's borrow to the end of the body, so take messages with
    /// `let Some(message) = gadtools.GT_GetIMsg(&window) else { break };`.
    ///
    /// Until the result is dropped the window is borrowed exclusively and
    /// can only be drawn into, through [`Refresh::rport`]. Intuition's
    /// Autodoc warns that other Intuition calls, and DOS calls, can deadlock
    /// the system meanwhile; the methods that take the window cannot be
    /// called, but no type keeps a program from DOS.
    pub fn GT_BeginRefresh<'r>(&'r self, win: &'r mut Window<'_>) -> Refresh<'r> {
        let window: &'r Window<'r> = win;
        window.end_stale_refresh();
        let plain = window.gadgets().is_none();
        if plain {
            window.begin_refresh();
        } else {
            // SAFETY: the window is open; GT_EndRefresh follows when the guard
            // is dropped, or Intuition's EndRefresh from the window's guard if it is forgotten.
            unsafe { GT_BeginRefresh(self.as_raw(), window.as_raw().as_ptr()) };
            window.refresh_state().set(window.refresh_state().get() | IN_REFRESH);
        }
        Refresh { gadtools: self, window, plain }
    }

    /// Ends a refresh as complete (`GT_EndRefresh` with TRUE), as dropping
    /// it does. An incomplete end needs the screen's layers locked across
    /// passes and is left to the raw vector.
    pub fn GT_EndRefresh(&self, refresh: Refresh<'_>) {
        drop(refresh);
    }

    /// Draws a bevelled box into a RastPort (`DrawBevelBoxA`), such as a
    /// window's from [`Window::rport`]. It is not a gadget: draw it again
    /// when the window is refreshed. False, with nothing drawn, without a
    /// [`BevelTag::GT_VisualInfo`], for a width or height below 1, for more
    /// than 8 tags, and for a box the RastPort's drawing methods would
    /// refuse (see [`RastPort`](crate::graphics::RastPort)).
    pub fn DrawBevelBoxA(&self, rport: &crate::graphics::RastPort<'_>, left: t::WORD, top: t::WORD, width: t::WORD, height: t::WORD, taglist: &[BevelTag<'_>]) -> bool {
        let mut list = [t::TagItem { ti_Tag: t::TAG_DONE, ti_Data: 0 }; 9];
        let (mut len, mut visual) = (0, false);
        if taglist.len() > 8 || width < 1 || height < 1 || !rport.takes(left as i32, top as i32, left as i32 + width as i32 - 1, top as i32 + height as i32 - 1) {
            return false;
        }
        for tag in taglist {
            let mut item = tag.0;
            if item.ti_Tag == t::GT_VisualInfo {
                // SAFETY: only `BevelTag::GT_VisualInfo` makes this tag, from a guard borrowed past this call.
                (item.ti_Data, visual) = (unsafe { &*(item.ti_Data as *const VisualInfo<'_>) }.info.as_ptr() as u32, true);
            } else if item.ti_Tag == t::GTBB_FrameType && self.version() < 39 {
                continue;
            }
            list[len] = item;
            len += 1;
        }
        if visual {
            // SAFETY: the guard keeps the RastPort valid, and the box is
            // clipped by its layer or inside its bitmap; the list ends in
            // TAG_DONE and has a VisualInfo that is not freed.
            unsafe { DrawBevelBoxA(self.as_raw(), rport.as_raw().as_ptr(), left, top, width, height, list.as_ptr()) };
        }
        visual
    }

    /// Makes menus from an array of [`NewMenu`] (`CreateMenusA`, with
    /// `GTMN_FullMenu`), freed when the result is dropped. The menus get
    /// copies of the array's strings, so the array is borrowed for the call
    /// only. Lay the menus out with [`Library::LayoutMenusA`] before they go
    /// to [`Intuition::SetMenuStrip`](crate::Intuition::SetMenuStrip).
    ///
    /// The error is GadTools' `GTMENU_` code. `GTMENU_INVALID` is given
    /// here, before GadTools sees the array, unless it starts with a title,
    /// gives every menu an item and sub-items only to items, stays within
    /// 31 menus, 63 items a menu and 31 sub-items an item, has no empty
    /// command key, and ends with [`NewMenu::END`]; so are more than 8 tags.
    ///
    /// ```no_run
    /// use amiga_sys::gadtools::{MenuTag, NewMenu};
    /// use amiga_sys::intuition::{FULLMENUNUM, WindowTag};
    /// use amiga_sys::types as t;
    /// static MENU: [NewMenu<'static>; 6] = [
    ///     NewMenu::new(t::NM_TITLE as u8, c"Project", None, 0, 0, 0),
    ///     NewMenu::new(t::NM_ITEM as u8, c"Open...", Some(c"O"), 0, 0, 1),
    ///     NewMenu::new(t::NM_ITEM as u8, c"Save", Some(c"S"), t::NM_ITEMDISABLED as u16, 0, 2),
    ///     NewMenu::barlabel(t::NM_ITEM as u8),
    ///     NewMenu::new(t::NM_ITEM as u8, c"Quit", Some(c"Q"), 0, 0, 3),
    ///     NewMenu::END,
    /// ];
    /// let (intuition, gadtools) = (amiga_sys::Intuition::open(37)?, amiga_sys::Gadtools::open(37)?);
    /// let screen = intuition.LockPubScreen(None).ok_or("no screen")?;
    /// let vi = gadtools.GetVisualInfoA(&screen).ok_or("no visual info")?;
    /// let mut menus = gadtools.CreateMenusA(&MENU, &[]).map_err(|code| format!("CreateMenusA: {code}"))?;
    /// if !gadtools.LayoutMenusA(&mut menus, &vi, &[MenuTag::GTMN_NewLookMenus(true)]) {
    ///     return Err("LayoutMenusA".into());
    /// }
    /// let mut window = intuition.OpenWindowTagList(&[WindowTag::Screen(&screen), WindowTag::NewLookMenus(true), WindowTag::IDCMP(t::IDCMP_MENUPICK)]).ok_or("no window")?;
    /// intuition.SetMenuStrip(&mut window, menus).map_err(|_| "no strip")?;
    /// // "Save" becomes available.
    /// intuition.OnMenu(&window, FULLMENUNUM(0, 1, t::NOSUB as u16));
    /// // "Save" gets a checkmark's worth of change: clear, change, reset.
    /// if let Some(mut menus) = intuition.ClearMenuStrip(&mut window) {
    ///     menus.item_mut(FULLMENUNUM(0, 1, t::NOSUB as u16)).ok_or("no item")?.set_enabled(false);
    ///     intuition.ResetMenuStrip(&mut window, menus).map_err(|_| "no strip")?;
    /// }
    /// while let Some(message) = window.get_msg() {
    ///     let mut code = message.code();
    ///     while let Some(item) = intuition.ItemAddress(window.menu_strip().ok_or("no strip")?, code) {
    ///         if item.user_data() == 3 {
    ///             return Ok(());
    ///         }
    ///         code = item.next_select();
    ///     }
    /// }
    /// # Ok::<(), Box<dyn core::error::Error>>(())
    /// ```
    pub fn CreateMenusA(&self, newmenu: &[NewMenu<'_>], taglist: &[MenuTag]) -> Result<Menus<'_>, t::ULONG> {
        if !well_formed(newmenu) || taglist.len() > 8 {
            return Err(t::GTMENU_INVALID);
        }
        // SAFETY: a label or key that is neither NULL nor the bar marker came from a `CStr`.
        let length = |text: *const u8| if text.is_null() || text == NM_BARLABEL { 0 } else { unsafe { CStr::from_ptr(text.cast()) }.to_bytes_with_nul().len() };
        // A well formed array has its `NM_END`.
        let entries = &newmenu[..=newmenu.iter().position(|entry| entry.0.nm_Type as u32 == t::NM_END).unwrap_or(0)];
        let array = entries.len() * size_of::<t::NewMenu>();
        let strings = alloc(array + entries.iter().map(|entry| length(entry.0.nm_Label.cast()) + length(entry.0.nm_CommKey.cast())).sum::<usize>());
        if strings.is_null() {
            return Err(t::GTMENU_NOMEM);
        }
        let mut text = strings.wrapping_add(array);
        for (index, entry) in entries.iter().enumerate() {
            let mut copy = entry.0;
            let mut keep = |from: *const u8| {
                let (to, bytes) = (text, length(from));
                // SAFETY: the block has room for every string after the array; `from` is readable for its length.
                unsafe { to.copy_from_nonoverlapping(from, bytes) };
                text = text.wrapping_add(bytes);
                if bytes == 0 { from } else { to.cast_const() }
            };
            copy.nm_Label = keep(entry.0.nm_Label.cast()).cast();
            copy.nm_CommKey = keep(entry.0.nm_CommKey.cast()).cast();
            // SAFETY: the block starts with room for every entry and is aligned for them.
            unsafe { strings.cast::<t::NewMenu>().add(index).write(copy) };
        }
        let mut error: t::ULONG = 0;
        let mut list = [t::TagItem { ti_Tag: t::TAG_DONE, ti_Data: 0 }; 11];
        list[0] = t::TagItem { ti_Tag: t::GTMN_FullMenu, ti_Data: 1 };
        list[1] = t::TagItem { ti_Tag: t::GTMN_SecondaryError, ti_Data: &raw mut error as u32 };
        for (item, tag) in list[2..].iter_mut().zip(taglist.iter().filter(|tag| tag.0.ti_Tag == t::GTMN_FrontPen)) {
            *item = tag.0;
        }
        // SAFETY: the copied array ends with NM_END and holds only text
        // entries and bars; its strings are copies the menus own until after
        // FreeMenus. The tags end in TAG_DONE and the error is a zeroed, writable ULONG.
        match NonNull::new(unsafe { CreateMenusA(self.as_raw(), strings.cast(), list.as_mut_ptr()) }) {
            Some(menu) => {
                // Dropping the state on failure frees the menus and their strings.
                let state = HeldMenus { gadtools: self.as_raw(), menu: menu.as_ptr(), strings, window: Cell::new(core::ptr::null()) };
                // SAFETY: the menus borrow the handle, so they cannot outlive it.
                let held = unsafe { crate::exit::Tracked::with_parent(state, self.parent()) }.map_err(|_| t::GTMENU_NOMEM)?;
                Ok(Menus { menu, visual: None, state: Cell::new(0), held })
            }
            None => {
                // SAFETY: no menus were made to point to the copies.
                unsafe { free(strings) };
                Err(if error == 0 { t::GTMENU_NOMEM } else { error })
            }
        }
    }

    /// Frees menus (`FreeMenus`), as dropping them does.
    pub fn FreeMenus(&self, menu: Menus<'_>) {
        drop(menu);
    }

    /// Positions menus and their items for a screen (`LayoutMenusA`), in the
    /// screen's font. Menus a program holds are no window's strip. The
    /// `VisualInfo` stays borrowed for as long as the menus live, also in a
    /// window: get it before the menus and the window. False if GadTools
    /// fails and for more than 8 tags; the menus cannot be attached then.
    pub fn LayoutMenusA<'a>(&self, firstmenu: &mut Menus<'a>, vi: &'a VisualInfo<'_>, taglist: &[MenuTag]) -> bool {
        if taglist.len() > 8 {
            return false;
        }
        let mut list = [t::TagItem { ti_Tag: t::TAG_DONE, ti_Data: 0 }; 9];
        // Before V39 `LayoutMenusA` has no tag but `GTMN_TextAttr`.
        for (item, tag) in list.iter_mut().zip(taglist.iter().filter(|_| self.version() >= 39)) {
            *item = tag.0;
        }
        // SAFETY: the menus are from CreateMenusA, not freed and no window's
        // strip; the VisualInfo is not freed; the tags are two numbers and end in TAG_DONE.
        let done = unsafe { LayoutMenusA(self.as_raw(), firstmenu.menu.as_ptr(), vi.info.as_ptr(), list.as_ptr()) } != 0;
        firstmenu.visual = Some(vi);
        firstmenu.state.set(if done { LAID_OUT } else { 0 });
        done
    }
}

impl V39<'_> {
    /// Reads attributes of a gadget in its window (`GT_GetGadgetAttrsA`)
    /// into the longwords of the tags, and returns how many were read: the
    /// number of tags when all went well. Zero, with nothing read, for a
    /// gadget that is not in the list in the window, before
    /// `GT_RefreshWindow`, for more than 16 tags, and when a tag is not one
    /// the Autodoc lists as readable for the gadget's kind, or is one this
    /// version of GadTools does not have (`GTLV_Total` and `GTLV_Visible`
    /// before V47).
    ///
    /// The attributes that are texts are read as addresses; copies of the
    /// texts themselves come from [`Gadget::string`] and [`Gadget::label`],
    /// which need no V39.
    pub fn GT_GetGadgetAttrsA(&self, gad: &Gadget, win: &Window<'_>, taglist: &mut [GetTag<'_>]) -> t::LONG {
        let mut list = [t::TagItem { ti_Tag: t::TAG_DONE, ti_Data: 0 }; 17];
        let Some((window, _)) = self.ready(win, Some(gad)).filter(|_| taglist.len() <= 16 && taglist.iter().all(|tag| readable(self.version(), gad.kind(), tag.0.ti_Tag))) else {
            return 0;
        };
        for (item, tag) in list.iter_mut().zip(taglist.iter()) {
            *item = tag.0;
        }
        // SAFETY: the gadget is one of the list in this open window; no
        // requester; the list ends in TAG_DONE and every value points to a
        // longword borrowed exclusively for the call.
        unsafe { GT_GetGadgetAttrsA(self.as_raw(), gad.gadget.as_ptr(), window, core::ptr::null_mut(), list.as_ptr()) }
    }
}
