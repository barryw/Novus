// Reviewed methods of the intuition.library handle. Each replaces the method
// ndkgen would generate for the vector of the same name; the raw vector stays.
// Reviewed against the NDK 3.2 intuition.doc Autodocs.

use core::cell::Cell;
use core::ffi::CStr;
use core::marker::PhantomData;
use core::ptr::NonNull;

/// IDCMP bits the NDK header reserves for the system; never passed on.
const IDCMP_PRIVATE: t::ULONG = t::IDCMP_LONELYMESSAGE | t::IDCMP_WBENCHMESSAGE;

/// The most tags one open takes: above the number of different tags of either
/// kind, and a list that fits one stack array.
const MAX_TAGS: usize = 64;

/// A `TAG_DONE`-terminated copy of `tags`; `None` for more than [`MAX_TAGS`].
fn tag_list(tags: &[t::TagItem]) -> Option<[t::TagItem; MAX_TAGS + 1]> {
    let mut list = [t::TagItem { ti_Tag: t::TAG_DONE, ti_Data: 0 }; MAX_TAGS + 1];
    list[..MAX_TAGS].get_mut(..tags.len())?.copy_from_slice(tags);
    Some(list)
}

/// What `SetWindowTitles` takes for "leave the title as it is".
const KEEP_TITLE: *mut u8 = usize::MAX as *mut u8;

/// A copy of `title` in Exec memory, for Intuition to keep the pointer of.
/// A guard owns it and frees it once Intuition has let go of it. `None`
/// without memory.
fn copy_title(title: &CStr) -> Option<*mut u8> {
    let bytes = title.to_bytes_with_nul();
    // SAFETY: AllocVec takes any size and these requirements.
    let copy = unsafe { crate::exec::AllocVec(crate::exec_base(), bytes.len() as t::ULONG, t::MEMF_PUBLIC) }.cast::<u8>();
    if copy.is_null() {
        return None;
    }
    // SAFETY: the block is new and has room for these bytes.
    unsafe { copy.copy_from_nonoverlapping(bytes.as_ptr(), bytes.len()) };
    Some(copy)
}

/// Frees a title from [`copy_title`]; NULL and [`KEEP_TITLE`] are no copies.
///
/// # Safety
/// Intuition must not hold the pointer any more, and nothing else frees it.
unsafe fn free_title(copy: *mut u8) {
    if copy != KEEP_TITLE {
        // SAFETY: AllocVec returned this block, or it is NULL, which FreeVec accepts.
        unsafe { crate::exec::FreeVec(crate::exec_base(), copy.cast()) };
    }
}

/// Points the `tag` item of `list` at a copy of its text and returns the
/// copy, NULL when the list has no such item. `Err` without memory, and when
/// the tag is given twice.
///
/// # Safety
/// The data of every `tag` item must be a NUL-terminated string.
unsafe fn own_title(list: &mut [t::TagItem], tag: t::Tag) -> Result<*mut u8, ()> {
    let mut copy: *mut u8 = core::ptr::null_mut();
    for item in list.iter_mut().filter(|item| item.ti_Tag == tag) {
        if !copy.is_null() {
            // SAFETY: Intuition has not seen the copy.
            unsafe { free_title(copy) };
            return Err(());
        }
        // SAFETY: the caller's promise.
        copy = copy_title(unsafe { CStr::from_ptr(item.ti_Data as *const core::ffi::c_char) }).ok_or(())?;
        item.ti_Data = copy as u32;
    }
    Ok(copy)
}

/// Defines the constructors of a typed tag: each takes one value of a type
/// that cannot name memory and stores it as the tag's data word.
macro_rules! value_tags {
    ($type:ty: $($(#[$doc:meta])* $name:ident($value:ty) = $tag:ident;)*) => {
        impl $type {$(
            $(#[$doc])*
            pub fn $name(value: $value) -> Self { Self::new(t::$tag, value as u32) }
        )*}
    };
}

/// One of the system's overscan regions, for [`ScreenTag::Overscan`] and
/// [`Library::QueryOverscan`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u16)]
pub enum Overscan {
    /// `OSCAN_TEXT`: wholly visible, the user's preference; the Workbench's region.
    Text = t::OSCAN_TEXT as u16,
    /// `OSCAN_STANDARD`: edges just out of view, the user's preference.
    Standard = t::OSCAN_STANDARD as u16,
    /// `OSCAN_MAX`: the largest region the display handles comfortably.
    Max = t::OSCAN_MAX as u16,
    /// `OSCAN_VIDEO`: the largest region that can be displayed at all.
    Video = t::OSCAN_VIDEO as u16,
}

/// A font attribute that never changes, for a tag that points at it.
struct RomFont(t::TextAttr);

// SAFETY: the attributes and the names they point to are constants that nothing writes.
unsafe impl Sync for RomFont {}

/// `topaz.font` at 8 and 9 pixels, the sizes in ROM. A screen may keep
/// pointing at the attribute it opened with, so it lives for good.
static TOPAZ: [RomFont; 2] = [topaz(8), topaz(9)];

const fn topaz(height: t::UWORD) -> RomFont {
    RomFont(t::TextAttr { ta_Name: c"topaz.font".as_ptr() as t::STRPTR, ta_YSize: height, ta_Style: 0, ta_Flags: t::FPF_ROMFONT as t::UBYTE })
}

/// One attribute of a screen to open, for [`Library::OpenScreenTagList`].
/// Each constructor is the `SA_` tag of the same name with a value that
/// cannot be wrong for it; the tags that take pointers to other structures
/// (bitmaps, fonts, hooks, other screens) and `SA_PubName` are left to the
/// raw vector. A tag given twice has no use, and a list of
/// more than 64 tags is refused.
#[derive(Clone, Copy)]
#[repr(transparent)]
pub struct ScreenTag<'a>(t::TagItem, PhantomData<&'a ()>);

impl<'a> ScreenTag<'a> {
    fn new(tag: t::Tag, data: u32) -> Self { Self(t::TagItem { ti_Tag: tag, ti_Data: data }, PhantomData) }

    /// `SA_Title`: the text of the screen's title bar. The screen gets a
    /// copy of its own, so the text is borrowed for the opening call only.
    /// Given twice, the screen does not open.
    pub fn Title(title: &'a CStr) -> Self { Self::new(t::SA_Title, title.as_ptr() as u32) }

    /// `SA_Overscan`: the display clip, one of the system's overscan regions.
    pub fn Overscan(region: Overscan) -> Self { Self::new(t::SA_Overscan, region as u32) }

    /// `SA_Font` with topaz 8, the font in ROM: the font of the screen's
    /// title bar, menus, requesters and the windows on it that do not set
    /// their own, in place of the user's preferred one. Intuition does not
    /// load fonts from disk, so other fonts are left to the raw vector.
    pub fn Topaz8() -> Self { Self::new(t::SA_Font, &TOPAZ[0].0 as *const t::TextAttr as u32) }

    /// `SA_Font` with topaz 9, the other size of topaz in ROM; see [`ScreenTag::Topaz8`].
    pub fn Topaz9() -> Self { Self::new(t::SA_Font, &TOPAZ[1].0 as *const t::TextAttr as u32) }

    /// `SA_Pens` with an empty pen array: the screen and its windows get the
    /// embossed look of AmigaOS 2 with the default pens.
    pub fn DefaultPens() -> Self {
        static NO_PENS: [t::UWORD; 1] = [!0];
        Self::new(t::SA_Pens, NO_PENS.as_ptr() as u32)
    }

    /// `SA_Pens`: the pens of the screen's `DrawInfo`, in the order of the
    /// `DETAILPEN`...`BARCONTOURPEN` indices; the pens not given keep
    /// Intuition's defaults, and an empty slice is [`ScreenTag::DefaultPens`].
    /// Like it, the tag gives the screen the embossed look. The terminator
    /// Intuition wants is added for it, and the array is only read during
    /// the opening call. Read the result with [`DrawInfo::pen`].
    ///
    /// Entries past those this Intuition has are left out: 9 before V39
    /// (through `HIGHLIGHTTEXTPEN`), 12 from V39 (through `BARTRIMPEN`), 13
    /// from V47. The Autodoc does not say what Intuition does with a pen the
    /// screen has no colour for, so the screen does not open (error zero) if
    /// a pen is not below two to the power of its [`ScreenTag::Depth`], or
    /// if this tag is given twice.
    pub fn Pens(pens: &'a [t::UWORD]) -> Self { Self::new(PENS | pens.len().min(0xFFFF) as u32, pens.as_ptr() as u32) }

    /// `SA_Colors`: colours the screen's palette starts with, so that it
    /// never shows others; choose them together with [`ScreenTag::Pens`].
    /// Each `ColorSpec` is a colour register and red, green and blue of 0
    /// to 15 (Intuition recognises the bottom four bits; the rest are
    /// cleared here). As in C, an entry with a negative `ColorIndex` ends
    /// the array early; the terminator is added for it, and the array is
    /// only read during the opening call.
    ///
    /// The screen does not open (error zero) if a `ColorIndex` is not below
    /// the number of registers of its colour map, or if this tag is given
    /// twice. From V39 on the Autodoc gives that number as two to the power
    /// of the screen's [`ScreenTag::Depth`] but not less than 32 (256 at
    /// most here); V37 does not say, and Kickstart 2.04 was seen to give
    /// every screen 32, which is the bound used there.
    pub fn Colors(colors: &'a [t::ColorSpec]) -> Self { Self::new(COLORS | colors.len().min(0xFFFF) as u32, colors.as_ptr() as u32) }

    /// `SA_Colors32` (V39): the colours of registers 0, 1, 2, ... as red,
    /// green and blue 32-bit left-justified fractions, as `LoadRGB32` takes
    /// them; they have precedence over [`ScreenTag::Colors`]. The table
    /// Intuition wants is built for it, and the array is only read during
    /// the opening call. Before V39, which does not know the tag, it is
    /// left out: give [`ScreenTag::Colors`] there.
    ///
    /// The screen does not open (error zero) for more colours than its
    /// colour map has registers (see [`ScreenTag::Colors`]), or if this tag
    /// is given twice.
    pub fn Colors32(colors: &'a [[t::ULONG; 3]]) -> Self { Self::new(COLORS32 | colors.len().min(0xFFFF) as u32, colors.as_ptr() as u32) }
}

/// What [`ScreenTag::Pens`] puts in `ti_Tag`, with the number of pens in
/// the low word; `OpenScreenTagList` makes `SA_Pens` of it. No tag of
/// Intuition's has this value: those have `TAG_USER` set.
const PENS: t::Tag = 0x4000_0000;
/// [`ScreenTag::Colors`], with the number of entries in the low word.
const COLORS: t::Tag = 0x4001_0000;
/// [`ScreenTag::Colors32`], with the number of colours in the low word.
const COLORS32: t::Tag = 0x4002_0000;

/// Exec memory for a table an opening call reads, freed when dropped.
struct Scratch(*mut u8);

impl Scratch {
    /// Room for `count` values of `T`, cleared; `None` without memory.
    fn new<T>(count: usize) -> Option<Self> {
        // SAFETY: AllocVec takes any size and these requirements.
        let memory = unsafe { crate::exec::AllocVec(crate::exec_base(), (count * size_of::<T>()) as t::ULONG, t::MEMF_PUBLIC | t::MEMF_CLEAR) };
        (!memory.is_null()).then_some(Self(memory.cast()))
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        // SAFETY: AllocVec returned this block, or it is NULL, which FreeVec accepts; the call that read it has returned.
        unsafe { crate::exec::FreeVec(crate::exec_base(), self.0.cast()) };
    }
}

value_tags! { ScreenTag<'_>:
    /// `SA_Left`: the left edge, in the screen's own pixels.
    Left(i16) = SA_Left;
    /// `SA_Top`: the top edge.
    Top(i16) = SA_Top;
    /// `SA_Width`: the width, or `STDSCREENWIDTH` (-1) for the display clip's.
    Width(i16) = SA_Width;
    /// `SA_Height`: the height, or `STDSCREENHEIGHT` (-1) for the display clip's.
    Height(i16) = SA_Height;
    /// `SA_Depth`: the number of bitplanes; 1 when not given. Before V39, where
    /// Intuition does not check it, anything but 1 to 8 is refused with `OSERR_TOODEEP`.
    Depth(u8) = SA_Depth;
    /// `SA_DisplayID`: the display mode, from `graphics/modeid.h`. A
    /// dual-playfield mode (an identifier with the `DUALPF` or `PFBA` bit,
    /// such as `LORESDPF_KEY`), which Intuition does not support, is refused
    /// with `OSERR_UNKNOWNMODE`.
    DisplayID(u32) = SA_DisplayID;
    /// `SA_DetailPen`: the pen for details such as the text of the title bar; 0 when not given.
    /// Refused like a pen of [`ScreenTag::Pens`] when the screen has no colour for it.
    DetailPen(u8) = SA_DetailPen;
    /// `SA_BlockPen`: the pen for block fills such as the title bar; 1 when not given.
    /// Refused like [`ScreenTag::DetailPen`].
    BlockPen(u8) = SA_BlockPen;
    /// `SA_ShowTitle`: whether the title bar shows in front of backdrop windows; true when not given.
    ShowTitle(bool) = SA_ShowTitle;
    /// `SA_Behind`: open behind all other screens.
    Behind(bool) = SA_Behind;
    /// `SA_Quiet`: Intuition draws no title bar or screen gadgets.
    Quiet(bool) = SA_Quiet;
    /// `SA_AutoScroll`: a screen larger than its display clip scrolls when the pointer reaches an edge.
    AutoScroll(bool) = SA_AutoScroll;
    /// `SA_FullPalette`: take all 32 preferences colours, not the first four.
    FullPalette(bool) = SA_FullPalette;
    /// `SA_SysFont` 1 when true: the Workbench screen's preferred font; 0, the fixed-width default, when false.
    WorkbenchFont(bool) = SA_SysFont;
}

/// The tags [`WindowTag::Screen`] makes, which no `WA_` tag shares: their
/// data is the address of the screen guard's tracked state, so that the
/// window can be listed as made from the screen. [`screen_of`] turns them
/// into `WA_CustomScreen` and `WA_PubScreen` before Intuition sees them.
const SCREEN_OWN: t::Tag = t::TAG_USER | 0x4E56_0001;
const SCREEN_VISITOR: t::Tag = t::TAG_USER | 0x4E56_0002;

/// The `WA_CustomScreen` or `WA_PubScreen` tag a tag of
/// [`WindowTag::Screen`] stands for, and the screen guard's state; `None`
/// for any other tag.
///
/// # Safety
/// The tag must come from a `WindowTag` whose borrow of the screen guard is
/// live, and the result must not be used after it ends.
unsafe fn screen_of<'s>(tag: &t::TagItem) -> Option<(t::TagItem, &'s crate::exit::Tracked<HeldScreen>)> {
    let id = match tag.ti_Tag {
        SCREEN_OWN => t::WA_CustomScreen,
        SCREEN_VISITOR => t::WA_PubScreen,
        _ => return None,
    };
    // SAFETY: the caller's; `WindowTag::Screen` stored the address of the guard's state.
    let held = unsafe { &*(tag.ti_Data as *const crate::exit::Tracked<HeldScreen>) };
    Some((t::TagItem { ti_Tag: id, ti_Data: held.screen as u32 }, held))
}

/// One attribute of a window to open, for [`Library::OpenWindowTagList`].
/// Each constructor is the `WA_` tag of the same name with a value that
/// cannot be wrong for it; the tags that take pointers to other structures
/// (gadgets, bitmaps, images, hooks, pointer objects) and `WA_Flags` are left
/// to the raw vector. A tag given twice has no use, and a list of more than
/// 64 tags is refused.
///
/// `'s` is the borrow of a screen guard, which lasts while the window is
/// open; `'c` that of texts and a zoom box, needed for the opening call only.
#[derive(Clone, Copy)]
#[repr(transparent)]
pub struct WindowTag<'s, 'c>(t::TagItem, PhantomData<(&'s (), &'c ())>);

impl<'s, 'c> WindowTag<'s, 'c> {
    /// For [`WindowTag::MaxWidth`] and [`WindowTag::MaxHeight`], and the
    /// maxima of [`Library::WindowLimits`]: as large as possible (C's `~0`).
    pub const NO_LIMIT: u16 = !0;

    fn new(tag: t::Tag, data: u32) -> Self { Self(t::TagItem { ti_Tag: tag, ti_Data: data }, PhantomData) }

    /// `WA_Title`: the text of the window's title bar. The window gets a
    /// copy of its own, so the text is borrowed for the opening call only.
    /// Given twice, the window does not open.
    pub fn Title(title: &'c CStr) -> Self { Self::new(t::WA_Title, title.as_ptr() as u32) }

    /// `WA_ScreenTitle`: the screen's title while this window is active;
    /// copied like [`WindowTag::Title`].
    pub fn ScreenTitle(title: &'c CStr) -> Self { Self::new(t::WA_ScreenTitle, title.as_ptr() as u32) }

    /// Open on this screen: `WA_CustomScreen` for a screen this program
    /// opened, `WA_PubScreen` (a visitor window) for a locked public screen.
    /// The screen guard stays borrowed while the window is open.
    pub fn Screen(screen: &'s Screen<'_>) -> Self {
        Self::new(if screen.owned() { SCREEN_OWN } else { SCREEN_VISITOR }, &raw const screen.held as u32)
    }

    /// `WA_PubScreenName`: open as a visitor on the public screen of this
    /// name. Without [`WindowTag::PubScreenFallBack`] the window does not
    /// open if there is no such screen.
    pub fn PubScreenName(name: &'c CStr) -> Self { Self::new(t::WA_PubScreenName, name.as_ptr() as u32) }

    /// `WA_IDCMP`: the events to report at the window's port, `IDCMP_`
    /// flags. The two bits reserved for the system are cleared.
    pub fn IDCMP(flags: t::ULONG) -> Self { Self::new(t::WA_IDCMP, flags & !IDCMP_PRIVATE) }

    /// `WA_Zoom`: left, top, width and height of the window's alternate
    /// position, which also gives it a zoom gadget. Intuition copies the
    /// four words. With a width or height below 1 the window does not open.
    pub fn Zoom(position: &'c [t::WORD; 4]) -> Self { Self::new(t::WA_Zoom, position.as_ptr() as u32) }
}

value_tags! { WindowTag<'_, '_>:
    /// `WA_Left`: the left edge on its screen.
    Left(i16) = WA_Left;
    /// `WA_Top`: the top edge.
    Top(i16) = WA_Top;
    /// `WA_Width`: the width, borders included.
    Width(u16) = WA_Width;
    /// `WA_Height`: the height, borders included.
    Height(u16) = WA_Height;
    /// `WA_DetailPen`: the pen for the window's details, such as the text of its
    /// title bar; the screen's when not given. The Autodoc does not say what
    /// Intuition does with a pen the screen has no colour for: the window does not
    /// open unless the pen is below two to the power of the screen's depth, and
    /// the screen is named with [`WindowTag::Screen`], so that its depth is known.
    DetailPen(u8) = WA_DetailPen;
    /// `WA_BlockPen`: the pen for the window's block fills, such as its title bar;
    /// the screen's when not given. Refused like [`WindowTag::DetailPen`].
    BlockPen(u8) = WA_BlockPen;
    /// `WA_InnerWidth`: the width inside the borders.
    InnerWidth(u16) = WA_InnerWidth;
    /// `WA_InnerHeight`: the height inside the borders.
    InnerHeight(u16) = WA_InnerHeight;
    /// `WA_MinWidth`: the least width the user can size to; 0 for the opening width.
    MinWidth(u16) = WA_MinWidth;
    /// `WA_MinHeight`: the least height; 0 for the opening height.
    MinHeight(u16) = WA_MinHeight;
    /// `WA_MaxWidth`: the greatest width the user can give the window.
    /// [`WindowTag::NO_LIMIT`] is C's `~0`, as large as possible: the limit
    /// is a `UWORD` in the `Window`, and Kickstart 2.04, 3.0 and 3.2 keep
    /// 65535 for the word and for the longword alike. 0, and a width below
    /// the one the window opens with, leave the opening width as the limit.
    /// A limit above the screen's width is kept as given.
    MaxWidth(u16) = WA_MaxWidth;
    /// `WA_MaxHeight`: the greatest height; as [`WindowTag::MaxWidth`].
    MaxHeight(u16) = WA_MaxHeight;
    /// `WA_PubScreenFallBack`: use the default public screen when the named one is not available.
    PubScreenFallBack(bool) = WA_PubScreenFallBack;
    /// `WA_AutoAdjust`: let Intuition move or shrink the window to fit its screen; true when not given.
    AutoAdjust(bool) = WA_AutoAdjust;
    /// `WA_MouseQueue`: the most `IDCMP_MOUSEMOVE` messages left unanswered at one time.
    MouseQueue(u16) = WA_MouseQueue;
    /// `WA_RptQueue`: the most repeated-key messages left unanswered at one time.
    RptQueue(u16) = WA_RptQueue;
    /// `WA_SizeGadget`: a sizing gadget.
    SizeGadget(bool) = WA_SizeGadget;
    /// `WA_SizeBRight`: the sizing gadget takes its room from the right border.
    SizeBRight(bool) = WA_SizeBRight;
    /// `WA_SizeBBottom`: the sizing gadget takes its room from the bottom border.
    SizeBBottom(bool) = WA_SizeBBottom;
    /// `WA_DragBar`: a title bar the window is dragged by.
    DragBar(bool) = WA_DragBar;
    /// `WA_DepthGadget`: a depth gadget.
    DepthGadget(bool) = WA_DepthGadget;
    /// `WA_CloseGadget`: a close gadget, reported as `IDCMP_CLOSEWINDOW`.
    CloseGadget(bool) = WA_CloseGadget;
    /// `WA_Backdrop`: a window behind all others on its screen.
    Backdrop(bool) = WA_Backdrop;
    /// `WA_Borderless`: no border.
    Borderless(bool) = WA_Borderless;
    /// `WA_Activate`: become the active window on opening.
    Activate(bool) = WA_Activate;
    /// `WA_RMBTrap`: the right mouse button is reported, not used for menus.
    RMBTrap(bool) = WA_RMBTrap;
    /// `WA_ReportMouse`: mouse movement is reported from the start.
    ReportMouse(bool) = WA_ReportMouse;
    /// `WA_GimmeZeroZero`: the interior has its own layer with its origin inside the borders.
    GimmeZeroZero(bool) = WA_GimmeZeroZero;
    /// `WA_SimpleRefresh`: the program redraws damage; give only when true.
    SimpleRefresh(bool) = WA_SimpleRefresh;
    /// `WA_SmartRefresh`: the system keeps hidden parts; give only when true.
    SmartRefresh(bool) = WA_SmartRefresh;
    /// `WA_NoCareRefresh`: no refresh events are wanted.
    NoCareRefresh(bool) = WA_NoCareRefresh;
    /// `WA_MenuHelp`: the Help key during a menu session is reported as `IDCMP_MENUHELP`.
    MenuHelp(bool) = WA_MenuHelp;
    /// `WA_NewLookMenus`: menus in the screen's menu pens, from Intuition V39 on; V37 ignores the tag.
    /// Give `GTMN_NewLookMenus` to GadTools' `LayoutMenusA` as well.
    NewLookMenus(bool) = WA_NewLookMenus;
}

/// A new title for [`Library::SetWindowTitles`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Title<'a> {
    /// Leave the title as it is (the NDK's -1).
    Keep,
    /// No title: a blank title bar (the NDK's 0).
    Blank,
    /// This text, of which the window gets a copy of its own.
    Text(&'a CStr),
}

impl Title<'_> {
    /// What `SetWindowTitles` is given: -1, 0 or a copy of the text. `None`
    /// without memory for the copy.
    fn copy(self) -> Option<*mut u8> {
        match self {
            Title::Keep => Some(KEEP_TITLE),
            Title::Blank => Some(core::ptr::null_mut()),
            Title::Text(text) => copy_title(text),
        }
    }
}

/// A screen: one this program opened with [`Library::OpenScreenTagList`],
/// closed when dropped, or a public screen held open by
/// [`Library::LockPubScreen`], unlocked when dropped.
///
/// A screen that cannot be closed, because a window opened through the raw
/// vectors is still on it, is left open by the drop;
/// [`Library::CloseScreen`] reports that.
///
/// The guard owns the copy of the title Intuition shows. The copy is freed
/// once the screen has closed, and stays with a screen that is left open.
///
/// The screen is closed or unlocked when the guard is dropped, or when the
/// program ends if the guard is forgotten (see [`crate::exit`]). What was
/// made from it through this crate (windows, `DrawInfo`, `VisualInfo`, pens
/// of its colour map) goes first. A screen that a window of another program
/// is still open on cannot be closed: it is left open, with its title, as
/// waiting for that program could take for ever.
pub struct Screen<'a> {
    intuition: &'a Library,
    screen: NonNull<t::Screen>,
    held: crate::exit::Tracked<HeldScreen>,
}

// Nothing to give back here: the listed state does that. The impl makes the
// compiler keep what this value borrows alive until it is dropped, so the
// library handle cannot be dropped first and free the state under it.
impl Drop for Screen<'_> {
    fn drop(&mut self) {}
}

/// A screen to close or unlock, listed by [`crate::exit`].
struct HeldScreen {
    intuition: Base,
    screen: *mut t::Screen,
    /// Opened by this program, so closed; otherwise locked, so unlocked.
    owned: bool,
    /// The copy of `SA_Title` the open screen points to, or NULL.
    title: *mut u8,
}

impl HeldScreen {
    /// Closes or unlocks; false if the screen would not close.
    fn release(&self) -> bool {
        // SAFETY: the state owns the screen or the lock, and is not used again after a true result.
        unsafe {
            if self.owned {
                let closed = CloseScreen(self.intuition, self.screen) != 0;
                if closed {
                    // The screen is gone, and with it the only user of its title.
                    free_title(self.title);
                }
                closed
            } else {
                UnlockPubScreen(self.intuition, core::ptr::null(), self.screen);
                true
            }
        }
    }
}

impl Drop for HeldScreen {
    fn drop(&mut self) {
        self.release();
    }
}

impl<'a> Screen<'a> {
    /// Lists a screen. `None`, with the screen closed or unlocked, when
    /// there is no memory to list it.
    fn held(intuition: &'a Library, screen: NonNull<t::Screen>, owned: bool, title: *mut u8) -> Option<Self> {
        let state = HeldScreen { intuition: intuition.as_raw(), screen: screen.as_ptr(), owned, title };
        // SAFETY: the guard borrows the handle, so it cannot outlive it.
        let held = unsafe { crate::exit::Tracked::with_parent(state, intuition.parent()) }.ok()?;
        Some(Self { intuition, screen, held })
    }

    /// Takes a screen obtained elsewhere. `None`, with the screen closed or
    /// unlocked, when there is no memory to list it for [`crate::exit`].
    ///
    /// # Safety
    /// With `owned`, `screen` must be a screen this task opened, that nothing
    /// else closes, and whose title strings live for `'a`. Without, it must
    /// be a screen locked by `LockPubScreen`, and the guard takes over that
    /// one lock.
    pub unsafe fn from_raw(intuition: &'a Library, screen: NonNull<t::Screen>, owned: bool) -> Option<Self> {
        Self::held(intuition, screen, owned, core::ptr::null_mut())
    }

    /// For what is made from the screen and must go before it closes.
    pub(crate) fn parent(&self) -> crate::exit::Parent<'_> { self.held.parent() }

    /// True for a screen this program opened; false for a locked public screen.
    fn owned(&self) -> bool { self.held.owned }

    /// The screen, for raw vector calls.
    pub fn as_raw(&self) -> NonNull<t::Screen> { self.screen }

    /// Gives up the screen without closing or unlocking it. The copy of its
    /// title is never freed, so the screen stays valid for as long as it is
    /// open.
    ///
    /// # Safety
    /// Something must close or unlock it: nothing does at exit.
    pub unsafe fn into_raw(self) -> NonNull<t::Screen> {
        let (held, screen) = crate::exit::take!(self, held, screen);
        core::mem::forget(held.into_inner());
        screen
    }

    /// The screen's `RastPort`, for the raw graphics.library vectors. It is
    /// not layered: what is drawn through it is not clipped to the screen's
    /// windows. Intuition draws through it too; [`Screen::rport`] gives a
    /// RastPort of the program's own on the same bitmap.
    pub fn rast_port(&self) -> NonNull<t::RastPort> {
        // SAFETY: the screen is open; the address of a field is taken, nothing is read.
        unsafe { NonNull::new_unchecked(&raw mut (*self.screen.as_ptr()).RastPort) }
    }

    /// The screen's `ViewPort`, for graphics.library.
    pub fn view_port(&self) -> NonNull<t::ViewPort> {
        // SAFETY: as for `rast_port`.
        unsafe { NonNull::new_unchecked(&raw mut (*self.screen.as_ptr()).ViewPort) }
    }

    /// The screen's `Layer_Info`, for layers.library.
    pub fn layer_info(&self) -> NonNull<t::Layer_Info> {
        // SAFETY: as for `rast_port`.
        unsafe { NonNull::new_unchecked(&raw mut (*self.screen.as_ptr()).LayerInfo) }
    }

    /// The screen's left edge now; negative when it is scrolled.
    pub fn left_edge(&self) -> t::WORD {
        // SAFETY: the screen is open while the guard lives; one word is read.
        unsafe { (*self.screen.as_ptr()).LeftEdge }
    }

    /// The screen's top edge now; positive when it is pulled down.
    pub fn top_edge(&self) -> t::WORD {
        // SAFETY: as for `left_edge`.
        unsafe { (*self.screen.as_ptr()).TopEdge }
    }

    /// The width of the screen's bitmap.
    pub fn width(&self) -> t::WORD {
        // SAFETY: as for `left_edge`.
        unsafe { (*self.screen.as_ptr()).Width }
    }

    /// The height of the screen's bitmap.
    pub fn height(&self) -> t::WORD {
        // SAFETY: as for `left_edge`.
        unsafe { (*self.screen.as_ptr()).Height }
    }

    /// `Font`: the screen's default font, by name and size; the name is the
    /// screen's and lasts while the screen is open.
    pub fn font(&self) -> Option<TextAttr<'_>> {
        // SAFETY: the screen is open; its `Font` is NULL or a `TextAttr` with
        // a NUL-terminated name, both the screen's own for as long as it is open.
        unsafe {
            let font = (*self.screen.as_ptr()).Font;
            if font.is_null() || (*font).ta_Name.is_null() {
                return None;
            }
            Some(TextAttr { ta_Name: CStr::from_ptr((*font).ta_Name.cast()), ta_YSize: (*font).ta_YSize, ta_Style: (*font).ta_Style, ta_Flags: (*font).ta_Flags })
        }
    }

    /// The font of the screen's `RastPort` (`Screen.RastPort.Font`), which
    /// need not be the font of [`Screen::font`]: its name, size, style and
    /// flags, copied with task switching forbidden; a window opened on the
    /// screen starts with this font. `None` for a RastPort without a font,
    /// and for a font whose name with its NUL is longer than the 32 bytes
    /// of `MAXFONTNAME`.
    pub fn rast_port_font(&self) -> Option<crate::graphics::FontAttr> {
        // SAFETY: the screen is open; its RastPort's font is NULL or a font
        // that is open whenever no other task runs.
        unsafe { crate::graphics::FontAttr::of(&raw const (*self.screen.as_ptr()).RastPort.Font) }
    }

    /// A RastPort on the bitmap the screen displays, as a guard the
    /// graphics handle's methods take: `ReadPixel`, `ReadPixelArray8` and
    /// `ClipBlit` out of it read what is on the screen, its title bar
    /// included. It is a RastPort of the guard's own (`InitRastPort`, with
    /// the screen's `RastPort.BitMap`), not the screen's, which Intuition
    /// draws through at any time. It has no layer, so nothing is clipped to
    /// the screen's windows, and no font until `SetFont` gives it one.
    ///
    /// On a public screen from [`Library::LockPubScreen`] it only reads:
    /// every drawing method refuses it, since what is on that screen
    /// belongs to other programs. On a screen this program opened it can
    /// be drawn into, over the screen's windows, which are all the
    /// program's own; a window drawn over does not learn of it.
    ///
    /// What is read is what the bitmap holds at that moment. For a picture
    /// that no window moves across meanwhile C locks the screen's layers
    /// (`LockLayerInfo` and `LockLayers`); that stops all window handling
    /// on the screen until the unlock and deadlocks a task that then waits
    /// for Intuition, so it is left to the raw layers.library vectors with
    /// [`Screen::layer_info`].
    ///
    /// `None` without memory, and for a standard bitmap larger than this
    /// system's blitter handles.
    pub fn rport<'r>(&'r self, gfx: &'r crate::graphics::Library) -> Option<crate::graphics::RastPort<'r>> {
        // SAFETY: the screen is open while its guard is borrowed, and its
        // RastPort names the bitmap it displays.
        unsafe { crate::graphics::RastPort::of_screen(gfx, NonNull::new((*self.screen.as_ptr()).RastPort.BitMap)?, !self.owned()) }
    }

    /// The bitmap the screen displays (`Screen.RastPort.BitMap`, which the
    /// header asks for in place of `&Screen.BitMap`), borrowed: a source
    /// for `BltBitMap` and `BltBitMapRastPort`. That of a public screen is
    /// read-only ([`BitMap::is_read_only`](crate::graphics::BitMap::is_read_only));
    /// that of a screen this program opened may also be blitted into. See
    /// [`Screen::rport`] for what is read and for locking.
    ///
    /// `None` for a bitmap that is not a standard planar one, as a graphics
    /// card's (read that through [`Screen::rport`]), and for one larger
    /// than this system's blitter handles.
    pub fn bitmap<'r>(&'r self, gfx: &'r crate::graphics::Library) -> Option<crate::graphics::BitMap<'r>> {
        // SAFETY: as for `rport`.
        unsafe { crate::graphics::BitMap::of_screen(gfx, NonNull::new((*self.screen.as_ptr()).RastPort.BitMap)?, !self.owned()) }
    }

    /// The colour map of the screen's ViewPort (`ViewPort.ColorMap`),
    /// borrowed: for `GetRGB4`, `GetRGB32`, `FindColor`, and its length.
    /// `None` if the ViewPort has none. Pens obtained from it are released
    /// before the screen closes, also when their guards are forgotten.
    pub fn color_map<'r>(&'r self, gfx: &'r crate::graphics::Library) -> Option<crate::graphics::ColorMap<'r>> {
        // SAFETY: the screen is open while its guard is borrowed; Intuition
        // made its colour map with `GetColorMap` and frees it only when the
        // screen, whose state is the owner, closes. The guard does not own it.
        unsafe { Some(crate::graphics::ColorMap::of(gfx, NonNull::new((*self.screen.as_ptr()).ViewPort.ColorMap)?, self.parent())) }
    }

    /// `BarHeight`: the height of the screen's title bar, less one.
    pub fn bar_height(&self) -> t::BYTE {
        // SAFETY: as for `left_edge`.
        unsafe { (*self.screen.as_ptr()).BarHeight }
    }

    /// `WBorTop`: the top border of a window on this screen, without its title bar.
    pub fn wbor_top(&self) -> t::BYTE {
        // SAFETY: as for `left_edge`.
        unsafe { (*self.screen.as_ptr()).WBorTop }
    }

    /// `WBorLeft`: the left border of a window on this screen.
    pub fn wbor_left(&self) -> t::BYTE {
        // SAFETY: as for `left_edge`.
        unsafe { (*self.screen.as_ptr()).WBorLeft }
    }

    /// `WBorRight`: the right border of a window on this screen.
    pub fn wbor_right(&self) -> t::BYTE {
        // SAFETY: as for `left_edge`.
        unsafe { (*self.screen.as_ptr()).WBorRight }
    }

    /// `WBorBottom`: the bottom border of a window on this screen.
    pub fn wbor_bottom(&self) -> t::BYTE {
        // SAFETY: as for `left_edge`.
        unsafe { (*self.screen.as_ptr()).WBorBottom }
    }

}

/// A screen's rendering information from [`Library::GetScreenDrawInfo`],
/// given back when dropped, or when the program ends if it is forgotten
/// (see [`crate::exit`]); always before its screen closes. It keeps its
/// screen guard borrowed.
pub struct DrawInfo<'s> {
    _life: core::marker::PhantomData<&'s ()>,
    info: NonNull<t::DrawInfo>,
    _held: crate::exit::Tracked<HeldDrawInfo>,
}

// Nothing to give back here: the listed state does that. The impl makes the
// compiler keep what this value borrows alive until it is dropped, so the
// library handle cannot be dropped first and free the state under it.
impl Drop for DrawInfo<'_> {
    fn drop(&mut self) {}
}

/// A `DrawInfo` to give back, listed by [`crate::exit`] as made from its screen.
struct HeldDrawInfo {
    intuition: Base,
    screen: *mut t::Screen,
    info: *mut t::DrawInfo,
}

impl Drop for HeldDrawInfo {
    fn drop(&mut self) {
        // SAFETY: GetScreenDrawInfo returned this structure for this screen, still open.
        unsafe { FreeScreenDrawInfo(self.intuition, self.screen, self.info) };
    }
}

impl DrawInfo<'_> {
    /// The read-only `DrawInfo` structure, for raw vector calls.
    pub fn as_raw(&self) -> NonNull<t::DrawInfo> { self.info }

    /// `dri_Version`: which fields the structure has.
    pub fn version(&self) -> t::UWORD {
        // SAFETY: the structure is valid until FreeScreenDrawInfo.
        unsafe { self.info.as_ref().dri_Version }
    }

    /// `dri_Depth`: the screen's number of bitplanes.
    pub fn depth(&self) -> t::UWORD {
        // SAFETY: as for `version`.
        unsafe { self.info.as_ref().dri_Depth }
    }

    /// The pen for a use, `dri_Pens[index]` with a `DETAILPEN`...`BARTRIMPEN`
    /// index; `None` past the `dri_NumPens` this screen has.
    pub fn pen(&self, index: usize) -> Option<t::UWORD> {
        // SAFETY: dri_Pens has dri_NumPens entries, valid until FreeScreenDrawInfo.
        unsafe {
            let info = self.info.as_ref();
            (index < info.dri_NumPens as usize && !info.dri_Pens.is_null()).then(|| info.dri_Pens.add(index).read())
        }
    }
}

/// A window from [`Library::OpenWindowTagList`], closed when dropped. It can
/// only be used by the task that opened it.
///
/// The guard owns the copies of the titles Intuition shows, and frees them
/// after the window has closed. It also owns what is attached to the window:
/// the GadTools gadget list [`Library::AddGList`] moved in, the menus
/// [`Library::SetMenuStrip`] moved in and the font [`Window::set_font`]
/// moved in. [`Library::RemoveGList`] and
/// [`Library::ClearMenuStrip`] give them back; a window that is dropped
/// detaches them, closes, and then frees them. Likewise the AppWindow the
/// workbench handle's `AddAppWindowA` made of it, which is removed before
/// the window closes.
///
/// What a gadget list and menus borrow must outlive the window: get the
/// screen first, then its `VisualInfo`, then open the window.
///
/// A window this program opened is closed when the guard is dropped, or
/// when the program ends if the guard is forgotten (see [`crate::exit`]),
/// with everything attached to it detached first, and always before its
/// screen closes. A gadget list, menus or a font that goes first, as when
/// its library handle is dropped while the window's guard is forgotten,
/// takes itself out of the window before it is freed.
pub struct Window<'a> {
    intuition: &'a Library,
    window: NonNull<t::Window>,
    // What is attached is dropped before `held` closes the window.
    /// The font [`Window::set_font`] gave the window's RastPort in its place.
    kept: Option<crate::graphics::TextFont<'a>>,
    /// The GadTools gadget list in the window.
    gadgets: Option<crate::gadtools::GadgetList<'a>>,
    /// The window's menu strip.
    menus: Option<crate::gadtools::Menus<'a>>,
    /// Workbench's AppWindow for the window.
    app_window: Option<crate::wb::AppWindow<'a>>,
    held: crate::exit::Tracked<HeldWindow>,
}

/// A window to close, or to leave as it was found, listed by [`crate::exit`].
pub(crate) struct HeldWindow {
    intuition: Base,
    window: *mut t::Window,
    /// False for a window of someone else's ([`Window::borrow_raw`]), which is not closed.
    owned: bool,
    /// The copy the window's `Title` points to, or NULL; for a borrowed
    /// window `KEEP_TITLE` until one is set through the guard.
    title: Cell<*mut u8>,
    /// The copy the window's `ScreenTitle` points to, as for `title`.
    screen_title: Cell<*mut u8>,
    /// The titles a borrowed window had when its guard was made, set back
    /// in place of the copies when the guard goes.
    original: Cell<(*mut u8, *mut u8)>,
    /// The chip memory copy of the sprite [`Library::SetPointer`] gave the window, or NULL.
    pointer: Cell<*mut u8>,
    /// `IN_REFRESH` and `REFRESHED`.
    pub(crate) state: Cell<u8>,
    /// The window's fonts.
    font: crate::graphics::FontSlot,
    /// The state of the gadget list in the window, or NULL, and how many
    /// Intuition gadgets it had when added.
    gadgets: Cell<*const crate::gadtools::HeldGadgets>,
    gadget_count: Cell<t::WORD>,
    /// The state of the window's menu strip, or NULL.
    menus: Cell<*const crate::gadtools::HeldMenus>,
    /// The state of Workbench's AppWindow for the window, or NULL. It is
    /// listed as made from its port, so either can go first: whichever
    /// does unlinks the other.
    app: Cell<*const crate::wb::HeldApp>,
    /// Workbench would not remove the AppWindow: the window must stay open.
    listed: Cell<bool>,
    /// GadTools, opened once more for the messages taken through it, which
    /// are given back through it; NULL until the first.
    gadtools: Cell<*mut t::Library>,
    /// The window's owner closed it behind the guard's back ([`HeldWindow::lost`]).
    gone: Cell<bool>,
}

impl HeldWindow {
    /// Notes that the owner of a borrowed window has closed it, as
    /// window.class does when its user iconifies it: nothing of the window
    /// is touched again. The gadget list, menus and font attached through
    /// the guard are unlinked from it, to be freed by their own guards.
    pub(crate) fn lost(&self) {
        let gadgets = self.gadgets.replace(core::ptr::null());
        if !gadgets.is_null() {
            // SAFETY: the list's state is live while the window names it.
            unsafe { (*gadgets).set_window(core::ptr::null()) };
        }
        let menus = self.menus.replace(core::ptr::null());
        if !menus.is_null() {
            // SAFETY: as for the gadgets.
            unsafe { (*menus).set_window(core::ptr::null()) };
        }
        self.font.close();
        self.state.set(0);
        self.gone.set(true);
    }

    /// GadTools, kept open until the window's state goes, after the
    /// messages listed as made from it: a GadTools handle dropped while
    /// such a message is forgotten does not unload what gives it back.
    /// `None` if it cannot be opened.
    pub(crate) fn keep_gadtools(&self) -> Option<*mut t::Library> {
        if self.gadtools.get().is_null() {
            // SAFETY: ExecBase is valid and the name is NUL-terminated; any version will do.
            let base = unsafe { crate::exec::OpenLibrary(crate::exec_base(), crate::gadtools::NAME.as_ptr().cast(), 0) };
            self.gadtools.set(base);
        }
        let base = self.gadtools.get();
        (!base.is_null()).then_some(base)
    }

    /// Gives back what [`HeldWindow::keep_gadtools`] opened.
    fn close_gadtools(&self) {
        let base = self.gadtools.replace(core::ptr::null_mut());
        if !base.is_null() {
            // SAFETY: `keep_gadtools` opened it once; the messages taken through it are replied.
            unsafe { crate::exec::CloseLibrary(crate::exec_base(), base) };
        }
    }

    /// Ends a refresh whose guard was forgotten, so that the window's layers
    /// do not stay locked.
    pub(crate) fn end_stale_refresh(&self) {
        if self.state.get() & IN_REFRESH != 0 {
            // SAFETY: the window is open and in the refresh state `GT_BeginRefresh` put it in.
            unsafe { EndRefresh(self.intuition, self.window, 1) };
            self.state.set(self.state.get() & !IN_REFRESH);
        }
    }

    /// Takes the gadget list out of the window (`RemoveGList`), replies the
    /// queued messages that name one of its gadgets, and unlinks the list's
    /// state. Nothing for a window without one.
    pub(crate) fn detach_gadgets(&self) {
        self.end_stale_refresh();
        let gadgets = self.gadgets.replace(core::ptr::null());
        if gadgets.is_null() {
            return;
        }
        let window = self.window;
        // SAFETY: the window is open and these gadgets were added to it by
        // `AddGList` and not removed since; their state is live while the
        // window names it. As many are removed as were added, and
        // RemoveGList ends their chain with NULL. With task switching
        // forbidden nothing else changes the port's list; the messages on it
        // are IntuiMessages from Intuition, and one whose `IAddress` is a
        // gadget of the chain is taken off and replied, as nothing must look
        // at that gadget again.
        unsafe {
            let head = (*gadgets).head();
            RemoveGList(self.intuition, window, head, self.gadget_count.get());
            let exec = crate::exec_base();
            crate::exec::Forbid(exec);
            let port = (*window).UserPort;
            let mut node = if port.is_null() { core::ptr::null_mut() } else { (*port).mp_MsgList.lh_Head };
            while !node.is_null() && !(*node).ln_Succ.is_null() {
                let next = (*node).ln_Succ;
                let address = (*node.cast::<t::IntuiMessage>()).IAddress.cast::<t::Gadget>();
                let mut gadget = head;
                while !gadget.is_null() && gadget != address {
                    gadget = (*gadget).NextGadget;
                }
                if !gadget.is_null() {
                    crate::exec::Remove(exec, node);
                    crate::exec::ReplyMsg(exec, node.cast());
                }
                node = next;
            }
            crate::exec::Permit(exec);
            (*gadgets).set_window(core::ptr::null());
        }
        self.state.set(self.state.get() & !REFRESHED);
    }

    /// Clears the window's menu strip (`ClearMenuStrip`) and unlinks the
    /// menus' state. Nothing for a window without one.
    pub(crate) fn detach_menus(&self) {
        self.end_stale_refresh();
        let menus = self.menus.replace(core::ptr::null());
        if !menus.is_null() {
            // SAFETY: the window is open and has this strip, whose state is
            // live while the window names it; clearing may wait for the user.
            unsafe {
                ClearMenuStrip(self.intuition, self.window);
                (*menus).set_window(core::ptr::null());
            }
        }
    }

    /// Takes the window off Workbench's list of AppWindows through the
    /// AppWindow's state; false if Workbench would not, and the window must
    /// then stay open.
    fn remove_app(&self) -> bool {
        let app = self.app.get();
        if app.is_null() {
            return true;
        }
        // SAFETY: the AppWindow's state is live while this one names it: it
        // unlinks itself before it goes.
        let removed = unsafe { (*app).remove() };
        if !removed {
            self.listed.set(true);
        }
        removed
    }

    /// Unlinks the AppWindow's state, so that it never names this one again.
    fn unlink_app(&self) {
        let app = self.app.replace(core::ptr::null());
        if !app.is_null() {
            // SAFETY: as for `remove_app`.
            unsafe { (*app).set_window(core::ptr::null()) };
        }
    }

    /// Notes that the AppWindow's state goes first, as when its port is
    /// dropped while the window is forgotten: if Workbench would not remove
    /// the AppWindow, the window must stay open.
    pub(crate) fn app_gone(&self, removed: bool) {
        self.app.set(core::ptr::null());
        if !removed {
            self.listed.set(true);
        }
    }
}

impl Drop for HeldWindow {
    fn drop(&mut self) {
        // The window's messages, listed as made from its state, are replied.
        self.close_gadtools();
        if self.gone.get() {
            self.unlink_app();
            // SAFETY: the window is closed, and with it the only user of the copies.
            unsafe {
                free_title(self.title.get());
                free_title(self.screen_title.get());
                crate::exec::FreeVec(crate::exec_base(), self.pointer.get().cast());
            }
            return;
        }
        self.detach_menus();
        self.detach_gadgets();
        // Workbench must let go of the window before it closes. A window
        // Workbench will not take off its list of AppWindows stays open.
        let stays = !self.owned || self.listed.get() || !self.remove_app();
        self.unlink_app();
        if stays {
            // The window stays open: it gets its first font and the default
            // pointer back.
            // SAFETY: the window is open; its first font stays open with it.
            unsafe { self.font.unkeep() };
            self.font.close();
            if !self.pointer.get().is_null() {
                // SAFETY: the window is open; the sprite copy goes after Intuition has let go of it.
                unsafe {
                    ClearPointer(self.intuition, self.window);
                    crate::exec::FreeVec(crate::exec_base(), self.pointer.replace(core::ptr::null_mut()).cast());
                }
            }
            if !self.owned {
                // A borrowed window gets back the titles it had, and the
                // copies it showed in their place are freed. One of this
                // program's own that Workbench keeps shows its copies for good.
                // A title still `KEEP_TITLE` was never set through the guard.
                let (title, screen_title) = (self.title.replace(KEEP_TITLE), self.screen_title.replace(KEEP_TITLE));
                let (old, old_screen) = self.original.get();
                let pick = |set: *mut u8, old: *mut u8| if set == KEEP_TITLE { KEEP_TITLE } else { old };
                // SAFETY: the window is open and its owner's titles live
                // while it is; after the call no window shows the copies.
                unsafe {
                    if title != KEEP_TITLE || screen_title != KEEP_TITLE {
                        SetWindowTitles(self.intuition, self.window, pick(title, old), pick(screen_title, old_screen));
                    }
                    free_title(title);
                    free_title(screen_title);
                }
            }
            return;
        }
        self.font.close();
        // DOS requesters on this window (`dos::requesters_on`) do not outlive it.
        crate::dos::forget_window(self.window.cast());
        // SAFETY: the state owns the open window; what was made from it, its
        // messages among them, went first. Intuition frees those still queued.
        unsafe { CloseWindow(self.intuition, self.window) };
        // SAFETY: the window is closed, and its screen shows its own title again.
        unsafe {
            free_title(self.title.get());
            free_title(self.screen_title.get());
            crate::exec::FreeVec(crate::exec_base(), self.pointer.get().cast());
        }
    }
}

/// [`HeldWindow::state`]: `GT_BeginRefresh` was called and `GT_EndRefresh` not yet.
pub(crate) const IN_REFRESH: u8 = 4;
/// [`HeldWindow::state`]: `GT_RefreshWindow` was called for the gadget list in the window.
pub(crate) const REFRESHED: u8 = 8;

impl<'a> Window<'a> {
    /// Lists a window, made from `parent`. `None`, with the window closed if
    /// it is `owned`, when there is no memory to list it.
    ///
    /// # Safety
    /// The window must be open and this task's, and the guard must not
    /// outlive what `parent` names.
    unsafe fn held(intuition: &'a Library, window: NonNull<t::Window>, owned: bool, title: *mut u8, screen_title: *mut u8, parent: crate::exit::Parent<'_>) -> Option<Self> {
        let state = HeldWindow {
            intuition: intuition.as_raw(),
            window: window.as_ptr(),
            owned,
            title: Cell::new(title),
            screen_title: Cell::new(screen_title),
            original: Cell::new((core::ptr::null_mut(), core::ptr::null_mut())),
            pointer: Cell::new(core::ptr::null_mut()),
            state: Cell::new(0),
            // SAFETY: the window is open and has a RastPort.
            font: unsafe { crate::graphics::FontSlot::new((*window.as_ptr()).RPort) },
            gadgets: Cell::new(core::ptr::null()),
            gadget_count: Cell::new(0),
            menus: Cell::new(core::ptr::null()),
            app: Cell::new(core::ptr::null()),
            listed: Cell::new(false),
            gadtools: Cell::new(core::ptr::null_mut()),
            gone: Cell::new(false),
        };
        // SAFETY: the caller's.
        let held = unsafe { crate::exit::Tracked::with_parent(state, parent) }.ok()?;
        Some(Self { intuition, window, kept: None, gadgets: None, menus: None, app_window: None, held })
    }

    /// The window's tracked state, for gadget lists, menus and messages.
    pub(crate) fn state(&self) -> &HeldWindow { &self.held }

    /// For what is made from the window and must go before it closes.
    pub(crate) fn parent(&self) -> crate::exit::Parent<'_> { self.held.parent() }

    /// Takes a window obtained elsewhere, which this value then owns.
    /// `None`, with the window closed, when there is no memory to list it
    /// for [`crate::exit`].
    ///
    /// # Safety
    /// `window` must be a window this task opened and nothing else closes,
    /// with no menu strip, with a `UserPort` that is NULL or the one
    /// Intuition made for it, no message from that port still unreplied, and
    /// title strings and a screen that live for `'a`, and with the font its
    /// RastPort has now staying open while the window is. The guard does
    /// not free the titles the window has now.
    pub unsafe fn from_raw(intuition: &'a Library, window: NonNull<t::Window>) -> Option<Self> {
        // SAFETY: the caller's; the guard borrows the handle.
        unsafe { Self::held(intuition, window, true, core::ptr::null_mut(), core::ptr::null_mut(), intuition.parent()) }
    }

    /// Wraps a window that someone else owns and closes, such as the one a
    /// window.class object opened (`WINDOW_Window`). Dropping the guard
    /// leaves the window open; it only takes out the gadget list and the
    /// menus that were attached through it, and gives the window back its
    /// titles, font and pointer, freeing the copies
    /// [`Library::SetWindowTitles`] and [`Library::SetPointer`] made through
    /// it. `None` when there is no memory to list it for [`crate::exit`].
    ///
    /// # Safety
    /// Until the guard is dropped, `window` must stay open on its screen and
    /// be used by this task only, and nothing but the guard's methods may
    /// attach or clear a menu strip or a GadTools gadget list. The owner may
    /// take messages from the window's `UserPort` and change its IDCMP
    /// flags itself, as window.class does in `WM_HANDLEINPUT`, if it replies
    /// each message before a method of the guard is next called. No message
    /// from that port may be unreplied when the guard is made, and the font
    /// its RastPort has then must stay open while the guard lives.
    ///
    /// The guard must be dropped before the owner closes the window: in a
    /// struct, put the guard in a field before the value that closes it.
    pub unsafe fn borrow_raw(intuition: &'a Library, window: NonNull<t::Window>) -> Option<Self> {
        // SAFETY: the caller's.
        unsafe { Self::borrow_from(intuition, window, intuition.parent()) }
    }

    /// [`Window::borrow_raw`] for a window that what `parent` names closes,
    /// such as a window.class object: the guard's state goes before it.
    ///
    /// # Safety
    /// As for [`Window::borrow_raw`], and the guard must not outlive what `parent` names.
    pub(crate) unsafe fn borrow_from(intuition: &'a Library, window: NonNull<t::Window>, parent: crate::exit::Parent<'_>) -> Option<Self> {
        // SAFETY: the caller's. The titles the window has now are its owner's,
        // and `KEEP_TITLE` marks a title the guard has not set.
        unsafe {
            let titles = ((*window.as_ptr()).Title, (*window.as_ptr()).ScreenTitle);
            let guard = Self::held(intuition, window, false, KEEP_TITLE, KEEP_TITLE, parent)?;
            guard.held.original.set(titles);
            Some(guard)
        }
    }

    /// The window, for raw vector calls.
    pub fn as_raw(&self) -> NonNull<t::Window> { self.window }

    /// Gives up the window without closing it. The copies of its titles and
    /// pointer are never freed, and the gadget list, menus and font
    /// attached to it stay attached and are never freed, so the window
    /// stays valid for as long as it is open. Its AppWindow, if it has one,
    /// stays on Workbench's list until its port goes or the program ends:
    /// close the window only after that.
    ///
    /// # Safety
    /// Something must close it: nothing does at exit.
    pub unsafe fn into_raw(self) -> NonNull<t::Window> {
        let mut this = core::mem::ManuallyDrop::new(self);
        // What is attached stays with the window, given up as it is.
        if let Some(gadgets) = this.gadgets.take() {
            // SAFETY: the list is in the window, which keeps it for good.
            unsafe { gadgets.into_attached() };
        }
        if let Some(menus) = this.menus.take() {
            // SAFETY: as for the gadgets.
            unsafe { menus.into_attached() };
        }
        if let Some(font) = this.kept.take() {
            // SAFETY: the window shows the font for good.
            unsafe { font.into_raw() };
        }
        // The AppWindow's state, listed as made from its port, must not name
        // the window's state, which goes now.
        this.held.unlink_app();
        core::mem::forget(this.app_window.take());
        // SAFETY: the field is read once, and the value is not dropped.
        let held = unsafe { core::ptr::read(&this.held) };
        // Forgotten messages of the window are replied first; then only
        // GadTools' extra opening is given back, and the rest is kept.
        let state = core::mem::ManuallyDrop::new(held.into_inner());
        state.close_gadtools();
        state.font.close();
        this.window
    }

    /// The window's RastPort as a guard the graphics handle's drawing
    /// methods take (`Move`, `Text`, `RectFill`, `EraseRect`, `SetFont`, ...)
    /// and the gadtools handle's `DrawBevelBoxA`. Drawing is clipped to the
    /// window. A font given with `SetFont` lasts until the guard is dropped,
    /// when the window gets back its own font; making another guard does
    /// the same. The window's own font is the one it opened with, or the
    /// one [`Window::set_font`] gave it to keep.
    pub fn rport<'r>(&'r self, gfx: &'r crate::graphics::Library) -> crate::graphics::RastPort<'r> {
        // SAFETY: the window is open and this task's while it is borrowed;
        // its slot names the font the window keeps open, or what its
        // RastPort had when the guard was made, which stays open with the window.
        unsafe { crate::graphics::RastPort::of_window(gfx, self.rast_port(), &self.held.font) }
    }

    /// Gives the window's RastPort a font that stays (graphics.library
    /// `SetFont` on the window's `RPort`, as in C): every guard from
    /// [`Window::rport`] then draws text in it without setting it again.
    /// The window owns the font from here on, and gets the font it opened
    /// with back before it closes the font; the font the window kept before
    /// is returned. Should the font be closed first, as when its library
    /// handle is dropped while the window's guard is forgotten, the window
    /// gets its first font back then.
    ///
    /// ```no_run
    /// let (intuition, gfx) = (amiga_sys::Intuition::open(37)?, amiga_sys::Graphics::open(37)?);
    /// let mut window = intuition.OpenWindowTagList(&[]).ok_or("no window")?;
    /// window.set_font(gfx.OpenFont(c"topaz.font", 9, 0, 0).ok_or("no topaz 9")?);
    /// let rp = window.rport(&gfx);
    /// gfx.Move(&rp, 20, 30);
    /// gfx.Text(&rp, b"in the window's font");
    /// # Ok::<(), Box<dyn core::error::Error>>(())
    /// ```
    pub fn set_font(&mut self, font: crate::graphics::TextFont<'a>) -> Option<crate::graphics::TextFont<'a>> {
        // SAFETY: the window is open and this task's; no guard of its
        // RastPort lives while the window is borrowed exclusively; the font
        // is open and the window holds it until it is taken back or the
        // window's first font is set back.
        unsafe { self.held.font.keep(&font) };
        self.kept.replace(font)
    }

    /// Takes back the font [`Window::set_font`] gave the window, whose
    /// RastPort gets the font it opened with again. `None` if the window
    /// keeps no font.
    pub fn take_font(&mut self) -> Option<crate::graphics::TextFont<'a>> {
        let font = self.kept.take()?;
        // SAFETY: as for `set_font`; the font the window opened with stays
        // open with the window, and the RastPort is given it before the
        // other can be closed. A RastPort that had no font has none again.
        unsafe { self.held.font.unkeep() };
        Some(font)
    }

    /// The font [`Window::set_font`] gave the window to keep, to measure
    /// with or to read its size.
    pub fn font(&self) -> Option<&crate::graphics::TextFont<'a>> { self.kept.as_ref() }

    /// The GadTools gadget list in the window, if [`Library::AddGList`] put
    /// one there: `window.gadgets()?.gadget(id)` finds a gadget in it.
    pub fn gadgets(&self) -> Option<&crate::gadtools::GadgetList<'a>> { self.gadgets.as_ref() }

    /// The window's menu strip, if [`Library::SetMenuStrip`] attached one:
    /// what [`Library::ItemAddress`] takes.
    pub fn menu_strip(&self) -> Option<&crate::gadtools::Menus<'a>> { self.menus.as_ref() }

    /// Workbench's AppWindow for the window, if the workbench handle's
    /// `AddAppWindowA` added one and `RemoveAppWindow` has not removed it.
    pub fn app_window(&self) -> Option<&crate::wb::AppWindow<'a>> { self.app_window.as_ref() }

    /// Gives the window its AppWindow to keep; it has none.
    pub(crate) fn set_app_window(&mut self, app: crate::wb::AppWindow<'a>) {
        // The two states are linked, so that if the guard is forgotten the
        // AppWindow is removed before the window closes, whichever goes first.
        app.state().set_window(&raw const *self.held);
        self.held.app.set(app.state());
        self.app_window = Some(app);
    }

    /// Takes the window off Workbench's list of AppWindows
    /// (`RemoveAppWindow`). `None` for a window that is not on it, and
    /// false when Workbench did not remove it: the window keeps it then,
    /// and is left open when it is dropped.
    pub(crate) fn remove_app_window(&mut self) -> Option<bool> {
        let removed = self.app_window.as_ref()?.remove();
        if removed {
            self.held.unlink_app();
            self.app_window = None;
        } else {
            self.held.listed.set(true);
        }
        Some(removed)
    }

    /// The window's `RastPort` (`RPort`), for graphics.library. Drawing
    /// through it is clipped to the window.
    pub fn rast_port(&self) -> NonNull<t::RastPort> {
        // SAFETY: an open window has a RastPort.
        unsafe { NonNull::new_unchecked((*self.window.as_ptr()).RPort) }
    }

    /// The `ViewPort` of the window's screen, for graphics.library.
    pub fn view_port(&self) -> NonNull<t::ViewPort> {
        // SAFETY: an open window keeps its screen open; the address of a field is taken.
        unsafe { NonNull::new_unchecked(&raw mut (*(*self.window.as_ptr()).WScreen).ViewPort) }
    }

    /// The window's screen (`WScreen`), which stays open while the window is.
    pub fn screen(&self) -> NonNull<t::Screen> {
        // SAFETY: an open window has a screen.
        unsafe { NonNull::new_unchecked((*self.window.as_ptr()).WScreen) }
    }

    /// The port IDCMP messages arrive at (`UserPort`); `None` while the
    /// window asks for no events. [`Library::ModifyIDCMP`] makes and removes it.
    pub fn user_port(&self) -> Option<NonNull<t::MsgPort>> {
        // SAFETY: the window is open.
        NonNull::new(unsafe { (*self.window.as_ptr()).UserPort })
    }

    /// The signal that says a message arrived, as a mask for `Wait`; zero
    /// while the window asks for no events.
    pub fn signal_mask(&self) -> t::ULONG {
        // SAFETY: the port belongs to the open window.
        self.user_port().map_or(0, |port| 1 << (unsafe { (*port.as_ptr()).mp_SigBit } & 31))
    }

    /// Takes the next IDCMP message from the window's port, if one is
    /// waiting (exec's `GetMsg`). The message is replied when dropped; reply
    /// soon, Intuition waits for some of them.
    ///
    /// `None` while a GadTools gadget list is in the window
    /// ([`Library::AddGList`]): its messages must pass through GadTools, so
    /// take them with the gadtools handle's `GT_GetIMsg`, which serves a
    /// window without a list as well. Messages stay queued meanwhile; none
    /// is lost.
    pub fn get_msg(&self) -> Option<IntuiMessage<'_>> {
        if self.gadgets.is_some() {
            return None;
        }
        let port = self.user_port()?;
        // SAFETY: the port is the window's; only Intuition sends to it, and it
        // sends IntuiMessages. The message borrows the window's guard.
        let (message, held) = unsafe { HeldMessage::take(port, self.parent()) }?;
        Some(IntuiMessage { message, _held: held, _life: core::marker::PhantomData })
    }

    /// The window's left edge on its screen now.
    pub fn left_edge(&self) -> t::WORD {
        // SAFETY: the window is open while the guard lives; one field is read.
        unsafe { (*self.window.as_ptr()).LeftEdge }
    }

    /// The window's top edge now.
    pub fn top_edge(&self) -> t::WORD {
        // SAFETY: the window is open while the guard lives; one field is read.
        unsafe { (*self.window.as_ptr()).TopEdge }
    }

    /// The window's width now, borders included.
    pub fn width(&self) -> t::WORD {
        // SAFETY: the window is open while the guard lives; one field is read.
        unsafe { (*self.window.as_ptr()).Width }
    }

    /// The window's height now, borders included.
    pub fn height(&self) -> t::WORD {
        // SAFETY: the window is open while the guard lives; one field is read.
        unsafe { (*self.window.as_ptr()).Height }
    }

    /// The window's `WFLG_` flags now.
    pub fn flags(&self) -> t::ULONG {
        // SAFETY: the window is open while the guard lives; one field is read.
        unsafe { (*self.window.as_ptr()).Flags }
    }

    /// The events the window asks for now, `IDCMP_` flags.
    pub fn idcmp_flags(&self) -> t::ULONG {
        // SAFETY: the window is open while the guard lives; one field is read.
        unsafe { (*self.window.as_ptr()).IDCMPFlags }
    }

    /// `BorderLeft`: the width of the window's left border.
    pub fn border_left(&self) -> t::BYTE {
        // SAFETY: the window is open while the guard lives; one field is read.
        unsafe { (*self.window.as_ptr()).BorderLeft }
    }

    /// `BorderTop`: the height of the window's top border, title bar included.
    pub fn border_top(&self) -> t::BYTE {
        // SAFETY: the window is open while the guard lives; one field is read.
        unsafe { (*self.window.as_ptr()).BorderTop }
    }

    /// `BorderRight`: the width of the window's right border.
    pub fn border_right(&self) -> t::BYTE {
        // SAFETY: the window is open while the guard lives; one field is read.
        unsafe { (*self.window.as_ptr()).BorderRight }
    }

    /// `BorderBottom`: the height of the window's bottom border.
    pub fn border_bottom(&self) -> t::BYTE {
        // SAFETY: the window is open while the guard lives; one field is read.
        unsafe { (*self.window.as_ptr()).BorderBottom }
    }

    /// The width inside the borders now: `Width - BorderLeft - BorderRight`.
    pub fn inner_width(&self) -> t::WORD {
        self.width() - t::WORD::from(self.border_left()) - t::WORD::from(self.border_right())
    }

    /// The height inside the borders now: `Height - BorderTop - BorderBottom`.
    pub fn inner_height(&self) -> t::WORD {
        self.height() - t::WORD::from(self.border_top()) - t::WORD::from(self.border_bottom())
    }

    /// `MouseX`: the pointer's position relative to the window's left edge.
    pub fn mouse_x(&self) -> t::WORD {
        // SAFETY: the window is open while the guard lives; one field is read.
        unsafe { (*self.window.as_ptr()).MouseX }
    }

    /// `MouseY`: the pointer's position relative to the window's top edge.
    pub fn mouse_y(&self) -> t::WORD {
        // SAFETY: the window is open while the guard lives; one field is read.
        unsafe { (*self.window.as_ptr()).MouseY }
    }

    /// Ends a refresh whose guard was forgotten, so that the window's layers
    /// do not stay locked. A live refresh borrows the window exclusively, so
    /// whoever has the window finds only a stale one.
    pub(crate) fn end_stale_refresh(&self) { self.held.end_stale_refresh() }

    /// Begins a refresh with Intuition's `BeginRefresh`, for a window without GadTools gadgets.
    pub(crate) fn begin_refresh(&self) {
        // SAFETY: the window is open; `end_stale_refresh` ends the refresh.
        unsafe { BeginRefresh(self.intuition.as_raw(), self.window.as_ptr()) };
        self.held.state.set(self.held.state.get() | IN_REFRESH);
    }

    /// `IN_REFRESH` and `REFRESHED`.
    pub(crate) fn refresh_state(&self) -> &Cell<u8> { &self.held.state }

    /// Takes the gadget list out of the window (`RemoveGList`) and replies
    /// the queued messages that name one of its gadgets.
    fn take_gadgets(&mut self) -> Option<crate::gadtools::GadgetList<'a>> {
        self.end_stale_refresh();
        let list = self.gadgets.take()?;
        self.held.detach_gadgets();
        Some(list)
    }

    /// Clears the window's menu strip (`ClearMenuStrip`).
    fn take_menus(&mut self) -> Option<crate::gadtools::Menus<'a>> {
        self.end_stale_refresh();
        let menus = self.menus.take()?;
        self.held.detach_menus();
        Some(menus)
    }
}

impl Drop for Window<'_> {
    fn drop(&mut self) {
        // Workbench's AppWindow is removed through its guard, which counts
        // the users of its port; a window Workbench keeps on its list stays
        // open. The fields then go in order: the font, gadget list and menus
        // take themselves out of the window, and the window's state closes it.
        self.remove_app_window();
    }
}

/// An IDCMP message from [`Window::get_msg`], replied when dropped. It keeps
/// its window borrowed: the window cannot be closed, nor its events changed,
/// before the message has gone back. A message that is forgotten is replied
/// before its window closes, or when the program ends (see [`crate::exit`]).
pub struct IntuiMessage<'w> {
    _life: core::marker::PhantomData<&'w ()>,
    message: NonNull<t::IntuiMessage>,
    _held: crate::exit::Tracked<HeldMessage>,
}

// Nothing to give back here: the listed state does that. The impl makes the
// compiler keep what this value borrows alive until it is dropped, so the
// library handle cannot be dropped first and free the state under it.
impl Drop for IntuiMessage<'_> {
    fn drop(&mut self) {}
}

/// A message to reply, listed by [`crate::exit`] as made from its window.
pub(crate) struct HeldMessage(*mut t::Message);

impl Drop for HeldMessage {
    fn drop(&mut self) {
        // SAFETY: GetMsg returned this message, it is replied once, and its
        // window, listed before it, is still open.
        unsafe { crate::exec::ReplyMsg(crate::exec_base(), self.0) };
    }
}

impl HeldMessage {
    /// Takes the next message from a window's port, listed as made from the
    /// window. `None` when there is none, and when there is no memory to list
    /// one, which then stays queued.
    ///
    /// # Safety
    /// `port` must be the open window's `UserPort`, to which only Intuition
    /// sends, and the result must not outlive the window's guard.
    pub(crate) unsafe fn take(port: NonNull<t::MsgPort>, window: crate::exit::Parent<'_>) -> Option<(NonNull<t::IntuiMessage>, crate::exit::Tracked<Self>)> {
        let node = crate::exit::Reserved::new()?;
        // SAFETY: the caller's.
        let message = NonNull::new(unsafe { crate::exec::GetMsg(crate::exec_base(), port.as_ptr()) })?;
        // SAFETY: the caller's.
        Some((message.cast(), unsafe { node.list(Self(message.as_ptr()), window) }))
    }
}

impl IntuiMessage<'_> {
    /// The message, for raw vector calls. It is Intuition's: read it only.
    pub fn as_raw(&self) -> NonNull<t::IntuiMessage> { self.message }

    /// `Class`: the event, one `IDCMP_` flag.
    pub fn class(&self) -> t::ULONG { self.read().Class }

    /// `Code`: a key, a menu number or another detail of the event.
    pub fn code(&self) -> t::UWORD { self.read().Code }

    /// `Qualifier`: the shift keys and buttons held, `IEQUALIFIER_` flags.
    pub fn qualifier(&self) -> t::UWORD { self.read().Qualifier }

    /// `IAddress`: the gadget or other object of the event. Not to be used
    /// after the message is replied unless the object is the program's own.
    pub fn address(&self) -> t::APTR { self.read().IAddress }

    /// `MouseX`: the pointer's position relative to the window, or a movement.
    pub fn mouse_x(&self) -> t::WORD { self.read().MouseX }

    /// `MouseY`: the pointer's position relative to the window, or a movement.
    pub fn mouse_y(&self) -> t::WORD { self.read().MouseY }

    /// `Seconds`: when the event happened.
    pub fn seconds(&self) -> t::ULONG { self.read().Seconds }

    /// `Micros`: the microseconds of [`IntuiMessage::seconds`].
    pub fn micros(&self) -> t::ULONG { self.read().Micros }

    /// Sends the message back (exec's `ReplyMsg`), as dropping it does.
    pub fn reply(self) {}

    fn read(&self) -> &t::IntuiMessage {
        // SAFETY: the message is the program's until it is replied.
        unsafe { self.message.as_ref() }
    }
}


/// A font by name and size: the NDK's `TextAttr` with a name that cannot
/// dangle. [`Screen::font`] gives the screen's; GadTools' `NewGadget` takes one.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct TextAttr<'a> {
    /// `ta_Name`: the font's name, such as `topaz.font`.
    pub ta_Name: &'a CStr,
    /// `ta_YSize`: the font's height.
    pub ta_YSize: t::UWORD,
    /// `ta_Style`: `FSF_` style flags.
    pub ta_Style: t::UBYTE,
    /// `ta_Flags`: `FPF_` flags.
    pub ta_Flags: t::UBYTE,
}

impl<'a> From<&'a crate::graphics::FontAttr> for TextAttr<'a> {
    fn from(font: &'a crate::graphics::FontAttr) -> Self {
        Self { ta_Name: font.ta_Name(), ta_YSize: font.ta_YSize, ta_Style: font.ta_Style, ta_Flags: font.ta_Flags }
    }
}

/// `MENUNUM`: the menu's ordinal in a menu number; `NOMENU` for none.
pub const fn MENUNUM(n: t::UWORD) -> t::UWORD { n & 0x1F }
/// `ITEMNUM`: the item's ordinal in a menu number; `NOITEM` for none.
pub const fn ITEMNUM(n: t::UWORD) -> t::UWORD { (n >> 5) & 0x3F }
/// `SUBNUM`: the sub-item's ordinal in a menu number; `NOSUB` for none.
pub const fn SUBNUM(n: t::UWORD) -> t::UWORD { (n >> 11) & 0x1F }
/// `SHIFTMENU`: a menu's ordinal, placed for a menu number.
pub const fn SHIFTMENU(n: t::UWORD) -> t::UWORD { n & 0x1F }
/// `SHIFTITEM`: an item's ordinal, placed for a menu number.
pub const fn SHIFTITEM(n: t::UWORD) -> t::UWORD { (n & 0x3F) << 5 }
/// `SHIFTSUB`: a sub-item's ordinal, placed for a menu number.
pub const fn SHIFTSUB(n: t::UWORD) -> t::UWORD { (n & 0x1F) << 11 }
/// `FULLMENUNUM`: the menu number of a menu, item and sub-item. `NOITEM`
/// and `NOSUB` select the whole menu, `NOSUB` alone the item.
pub const fn FULLMENUNUM(menu: t::UWORD, item: t::UWORD, sub: t::UWORD) -> t::UWORD { SHIFTSUB(sub) | SHIFTITEM(item) | SHIFTMENU(menu) }

/// Intuition's own lock from [`Library::LockIBase`], surrendered when
/// dropped, or when the program ends if it is forgotten (see
/// [`crate::exit`]) and the task that took it is the one that ends the
/// program: a lock of a thread that has gone cannot be surrendered by
/// another task.
pub struct IBaseLock<'a> {
    _life: core::marker::PhantomData<&'a ()>,
    _held: crate::exit::Tracked<HeldIBaseLock>,
}

// Nothing to give back here: the listed state does that. The impl makes the
// compiler keep what this value borrows alive until it is dropped, so the
// library handle cannot be dropped first and free the state under it.
impl Drop for IBaseLock<'_> {
    fn drop(&mut self) {}
}

/// Intuition's lock to surrender, listed by [`crate::exit`].
struct HeldIBaseLock {
    intuition: Base,
    lock: t::ULONG,
    /// The task that took it, the only one that may surrender it.
    task: *mut t::Task,
}

impl Drop for HeldIBaseLock {
    fn drop(&mut self) {
        // SAFETY: FindTask(NULL) only reads the running task.
        if unsafe { crate::exec::FindTask(crate::exec_base(), core::ptr::null()) } == self.task {
            // SAFETY: LockIBase returned this lock to this task and it is surrendered once.
            unsafe { UnlockIBase(self.intuition, self.lock) };
        }
    }
}

/// The text of a requester, for [`Library::EasyRequestArgs`]: the NDK's
/// `EasyStruct` without the fields the method fills in.
#[derive(Clone, Copy, Debug)]
pub struct EasyStruct<'a> {
    /// `es_Title`: the requester window's title; `None` for the reference
    /// window's title, or "System Request" without one.
    pub title: Option<&'a CStr>,
    /// `es_TextFormat`: the message, lines separated by `\n`.
    pub text: &'a CStr,
    /// `es_GadgetFormat`: the gadgets' labels, separated by `|`.
    pub gadgets: &'a CStr,
}

/// A requester text [`Library::EasyRequestArgs`] did not show: it holds a
/// `%` that is not written `%%`, it names no gadget, or it is too long.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct BadFormat;

impl core::fmt::Display for BadFormat {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("requester text has a lone %, no gadget, or is too long")
    }
}

impl core::error::Error for BadFormat {}

/// True when `RawDoFmt` would take no argument for this format string:
/// every `%` is one of a `%%` pair.
fn takes_no_arguments(format: &CStr) -> bool {
    let mut bytes = format.to_bytes().iter();
    while let Some(byte) = bytes.next() {
        if *byte == b'%' && bytes.next() != Some(&b'%') {
            return false;
        }
    }
    true
}

/// The longest requester title, in bytes: with the depth gadget it fits the
/// title bar of a window 640 pixels wide in an 8-pixel font (80 characters).
const REQUEST_TITLE: usize = 60;
/// The longest line of a requester's text, in bytes: 560 of 640 pixels, the
/// rest for borders and margins.
const REQUEST_LINE: usize = 70;
/// The most lines of a requester's text: 96 of 200 pixels, the rest for the
/// title bar, the gadgets and margins.
const REQUEST_LINES: usize = 12;
/// The longest gadget format, in bytes, and the most gadgets: 48 characters
/// and 40 pixels of frame and spacing for each of 6 gadgets are 624 pixels.
const REQUEST_GADGET_BYTES: usize = 48;
const REQUEST_GADGETS: usize = 6;

impl Library {
    /// Keeps a public screen from closing (`LockPubScreen`): the named one,
    /// or the default public screen for `None`. The lock is released when
    /// the result is dropped. `None` if there is no such public screen. For
    /// the default screen or "Workbench", the Workbench screen is opened if
    /// it is not.
    ///
    /// ```no_run
    /// let intuition = amiga_sys::Intuition::open(37)?;
    /// let screen = intuition.LockPubScreen(None).ok_or("no public screen")?;
    /// let (width, height) = (screen.width(), screen.height());
    /// # Ok::<(), Box<dyn core::error::Error>>(())
    /// ```
    pub fn LockPubScreen<'n>(&self, name: impl Into<Option<&'n CStr>>) -> Option<Screen<'_>> {
        let name = name.into().map_or(core::ptr::null(), |name| name.as_ptr().cast());
        // SAFETY: the name is NUL-terminated or NULL and only read during the call.
        let screen = NonNull::new(unsafe { LockPubScreen(self.as_raw(), name) })?;
        Screen::held(self, screen, false, core::ptr::null_mut())
    }

    /// Releases a public screen lock (`UnlockPubScreen`), as dropping it
    /// does. A screen this program opened is closed, if it can be.
    pub fn UnlockPubScreen(&self, screen: Screen<'_>) {
        drop(screen);
    }

    /// Opens a screen of this program's own (`OpenScreenTagList` without a
    /// `NewScreen`), closed when the result is dropped. With no tags it is a
    /// screen of the default mode, size and colours. On failure the error is
    /// the `OSERR_` code Intuition gave, zero if it gave none.
    ///
    /// Refused before Intuition sees them: more than 64 tags or a title given
    /// twice (zero), no memory for the copy of the title (`OSERR_NOMEM`), a
    /// dual-playfield display mode (`OSERR_UNKNOWNMODE`), before V39 a
    /// depth that is not 1 to 8 (`OSERR_TOODEEP`), a pen the depth has no
    /// colour for, a colour the colour map has no register for, or
    /// [`ScreenTag::Pens`], [`ScreenTag::Colors`] or [`ScreenTag::Colors32`]
    /// given twice (zero), and no memory for a colour table (`OSERR_NOMEM`).
    ///
    /// ```no_run
    /// use amiga_sys::intuition::{ScreenTag, WindowTag};
    /// let intuition = amiga_sys::Intuition::open(37)?;
    /// let screen = intuition.OpenScreenTagList(&[ScreenTag::Title(c"Mine"), ScreenTag::Depth(2), ScreenTag::DefaultPens()])
    ///     .map_err(|code| format!("OpenScreenTagList failed: {code}"))?;
    /// let window = intuition.OpenWindowTagList(&[WindowTag::Screen(&screen), WindowTag::Backdrop(true)]);
    /// # Ok::<(), Box<dyn core::error::Error>>(())
    /// ```
    pub fn OpenScreenTagList<'a>(&'a self, tags: &[ScreenTag<'_>]) -> Result<Screen<'a>, t::ULONG> {
        let mut error: t::ULONG = 0;
        // SAFETY: ScreenTag is a transparent TagItem.
        let tags = unsafe { core::slice::from_raw_parts(tags.as_ptr().cast::<t::TagItem>(), tags.len()) };
        // Before V39 Intuition takes any depth, and a `BitMap` has room for 8 planes.
        if self.version() < 39 && tags.iter().any(|tag| tag.ti_Tag == t::SA_Depth && !(1..=8).contains(&tag.ti_Data)) {
            return Err(t::OSERR_TOODEEP);
        }
        // Intuition gives a screen one `RasInfo`; a dual-playfield mode needs two.
        if tags.iter().any(|tag| tag.ti_Tag == t::SA_DisplayID && tag.ti_Data & (t::DUALPF | t::PFBA) != 0) {
            return Err(t::OSERR_UNKNOWNMODE);
        }
        let mut list = tag_list(tags).ok_or(0u32)?;
        // Pens: none beyond the colours of the depth asked for, which is 1 when not given.
        let colours = 1u32 << tags.iter().filter(|tag| tag.ti_Tag == t::SA_Depth).map(|tag| tag.ti_Data).min().unwrap_or(1).min(16);
        let known = if self.version() >= 47 { 13 } else if self.version() >= 39 { 12 } else { 9 };
        let (mut pens, mut given) = ([!0 as t::UWORD; 14], false);
        // The colour map's registers: "1<<depth, but not less than 32" from
        // V39 on; V37 gives every screen 32 (observed on Kickstart 2.04).
        let registers = if self.version() >= 39 { colours.clamp(32, 256) as usize } else { 32 };
        let (mut table, mut table32) = (Scratch(core::ptr::null_mut()), Scratch(core::ptr::null_mut()));
        let (mut coloured, mut coloured32) = (false, false);
        for item in &mut list {
            if item.ti_Tag & !0xFFFF == COLORS {
                // SAFETY: only `ScreenTag::Colors` makes this tag, from a slice of this length borrowed past this call.
                let wanted = unsafe { core::slice::from_raw_parts(item.ti_Data as *const t::ColorSpec, (item.ti_Tag & 0xFFFF) as usize) };
                let wanted = &wanted[..wanted.iter().position(|colour| colour.ColorIndex < 0).unwrap_or(wanted.len())];
                if coloured || wanted.iter().any(|colour| colour.ColorIndex as usize >= registers) {
                    return Err(0);
                }
                table = Scratch::new::<t::ColorSpec>(wanted.len() + 1).ok_or(t::OSERR_NOMEM)?;
                let copy = table.0.cast::<t::ColorSpec>();
                // SAFETY: the block is aligned for a `ColorSpec` and has room for every entry and the terminator.
                unsafe {
                    for (index, colour) in wanted.iter().enumerate() {
                        copy.add(index).write(t::ColorSpec { ColorIndex: colour.ColorIndex, Red: colour.Red & 15, Green: colour.Green & 15, Blue: colour.Blue & 15 });
                    }
                    copy.add(wanted.len()).write(t::ColorSpec { ColorIndex: -1, Red: 0, Green: 0, Blue: 0 });
                }
                (*item, coloured) = (t::TagItem { ti_Tag: t::SA_Colors, ti_Data: copy as u32 }, true);
            } else if item.ti_Tag & !0xFFFF == COLORS32 {
                // SAFETY: only `ScreenTag::Colors32` makes this tag, from a slice of this length borrowed past this call.
                let wanted = unsafe { core::slice::from_raw_parts(item.ti_Data as *const [t::ULONG; 3], (item.ti_Tag & 0xFFFF) as usize) };
                if coloured32 || wanted.len() > registers {
                    return Err(0);
                }
                (*item, coloured32) = (t::TagItem { ti_Tag: t::TAG_IGNORE, ti_Data: 0 }, true);
                if self.version() >= 39 && !wanted.is_empty() {
                    // One record: the count and the first register, the colours, and a count of zero.
                    table32 = Scratch::new::<t::ULONG>(wanted.len() * 3 + 2).ok_or(t::OSERR_NOMEM)?;
                    let copy = table32.0.cast::<t::ULONG>();
                    // SAFETY: the block is aligned for longwords, has room for all of the record and its end, and is cleared.
                    unsafe {
                        copy.write((wanted.len() as t::ULONG) << 16);
                        copy.add(1).copy_from_nonoverlapping(wanted.as_ptr().cast(), wanted.len() * 3);
                    }
                    *item = t::TagItem { ti_Tag: t::SA_Colors32, ti_Data: copy as u32 };
                }
            } else if item.ti_Tag & !0xFFFF == PENS {
                // SAFETY: only `ScreenTag::Pens` makes this tag, from a slice of this length borrowed past this call.
                let wanted = unsafe { core::slice::from_raw_parts(item.ti_Data as *const t::UWORD, (item.ti_Tag & 0xFFFF) as usize) };
                let wanted = &wanted[..wanted.len().min(known)];
                if given || wanted.iter().any(|pen| u32::from(*pen) >= colours) {
                    return Err(0);
                }
                pens[..wanted.len()].copy_from_slice(wanted);
                (*item, given) = (t::TagItem { ti_Tag: t::SA_Pens, ti_Data: pens.as_ptr() as u32 }, true);
            } else if matches!(item.ti_Tag, t::SA_DetailPen | t::SA_BlockPen) && item.ti_Data >= colours {
                return Err(0);
            }
        }
        let twice = tags.iter().filter(|tag| tag.ti_Tag == t::SA_Title).count() > 1;
        // SAFETY: only `ScreenTag::Title` makes this tag, from a string borrowed past this call.
        let title = unsafe { own_title(&mut list, t::SA_Title) }.map_err(|()| if twice { 0 } else { t::OSERR_NOMEM })?;
        let own = [t::TagItem { ti_Tag: t::SA_ErrorCode, ti_Data: &raw mut error as u32 }, t::TagItem { ti_Tag: t::TAG_MORE, ti_Data: list.as_ptr() as u32 }];
        // SAFETY: the list is terminated and lives through the call; its
        // only pointers are a writable ULONG, a pen array ending in ~0 that
        // Intuition copies into the screen's DrawInfo, colour tables with
        // their terminators that name only registers the colour map has and
        // are read to set the palette, and a title the guard keeps until
        // the screen has closed.
        let screen = NonNull::new(unsafe { OpenScreenTagList(self.as_raw(), core::ptr::null(), own.as_ptr()) });
        // The palette is set; the tables have no user.
        drop((table, table32));
        match screen {
            // Without memory to list it, the screen is closed again and its title freed.
            Some(screen) => Screen::held(self, screen, true, title).ok_or(t::OSERR_NOMEM),
            None => {
                // SAFETY: no screen was made to use the copy.
                unsafe { free_title(title) };
                Err(error)
            }
        }
    }

    /// Closes a screen (`CloseScreen`) and reports whether it closed. A
    /// screen with a window still open on it stays open and is handed back,
    /// as it is when there is no memory to keep it listed for
    /// [`crate::exit`] should it stay open. A public screen lock is
    /// released. What was made from the screen through this crate and
    /// forgotten goes first.
    pub fn CloseScreen<'a>(&self, screen: Screen<'a>) -> Result<(), Screen<'a>> {
        // The memory to list the screen again, should it stay open, is taken first.
        let Some(node) = crate::exit::Reserved::new() else { return Err(screen) };
        let (intuition, screen, held) = crate::exit::take!(screen, intuition, screen, held);
        // Unlisting drops the forgotten windows, DrawInfos and pens made from
        // the screen, which must go before it closes.
        let state = held.into_inner();
        if state.release() {
            core::mem::forget(state);
            Ok(())
        } else {
            // SAFETY: the guard borrows the handle, so it cannot outlive it.
            let held = unsafe { node.list(state, intuition.parent()) };
            Err(Screen { intuition, screen, held })
        }
    }

    /// Brings a screen in front of all others (`ScreenToFront`).
    pub fn ScreenToFront(&self, screen: &Screen<'_>) {
        // SAFETY: the screen is open.
        unsafe { ScreenToFront(self.as_raw(), screen.screen.as_ptr()) };
    }

    /// Sends a screen behind all others (`ScreenToBack`).
    pub fn ScreenToBack(&self, screen: &Screen<'_>) {
        // SAFETY: the screen is open.
        unsafe { ScreenToBack(self.as_raw(), screen.screen.as_ptr()) };
    }

    /// Moves a screen by this many of its pixels, as far as it can go
    /// (`MoveScreen`).
    pub fn MoveScreen(&self, screen: &Screen<'_>, dx: t::WORD, dy: t::WORD) {
        // SAFETY: the screen is open; Intuition limits the movement.
        unsafe { MoveScreen(self.as_raw(), screen.screen.as_ptr(), dx, dy) };
    }

    /// Shows the screen's title bar in front of backdrop windows, or behind
    /// all windows (`ShowTitle`).
    pub fn ShowTitle(&self, screen: &Screen<'_>, showIt: bool) {
        // SAFETY: the screen is open.
        unsafe { ShowTitle(self.as_raw(), screen.screen.as_ptr(), showIt as t::BOOL) };
    }

    /// Flashes a screen, or every screen for `None` (`DisplayBeep`).
    pub fn DisplayBeep<'s>(&self, screen: impl Into<Option<&'s Screen<'s>>>) {
        let screen = screen.into().map_or(core::ptr::null_mut(), |screen| screen.screen.as_ptr());
        // SAFETY: the screen is open, or NULL for all screens.
        unsafe { DisplayBeep(self.as_raw(), screen) };
    }

    /// The pens, depth and other rendering information of a screen
    /// (`GetScreenDrawInfo`), given back when the result is dropped.
    pub fn GetScreenDrawInfo<'s>(&'s self, screen: &'s Screen<'_>) -> Option<DrawInfo<'s>> {
        // SAFETY: the screen is open and stays so while the result borrows its guard.
        let info = NonNull::new(unsafe { GetScreenDrawInfo(self.as_raw(), screen.screen.as_ptr()) })?;
        let state = HeldDrawInfo { intuition: self.as_raw(), screen: screen.screen.as_ptr(), info: info.as_ptr() };
        // SAFETY: the result borrows the screen guard, so it cannot outlive it.
        let held = unsafe { crate::exit::Tracked::with_parent(state, screen.parent()) }.ok()?;
        Some(DrawInfo { info, _held: held, _life: core::marker::PhantomData })
    }

    /// Gives back a screen's rendering information (`FreeScreenDrawInfo`), as
    /// dropping it does.
    pub fn FreeScreenDrawInfo(&self, drawInfo: DrawInfo<'_>) {
        drop(drawInfo);
    }

    /// Opens a window (`OpenWindowTagList` without a `NewWindow`), closed
    /// when the result is dropped, or when the program ends if it is
    /// forgotten (see [`crate::exit`]). With no tags it opens on the default
    /// public screen. `None` if it cannot be opened: no memory, no free
    /// signal for its port, or a position and size its screen cannot hold.
    /// A width or height that is not 1 to 32767, of the window or of its
    /// zoom box, or an inner one above 32513, is refused here: Kickstart 2.04
    /// hangs on a size that is zero or, as a signed word, negative. So are
    /// more than 64 tags and a title given twice; without memory for the
    /// copies of the titles the window does not open either.
    ///
    /// ```no_run
    /// use amiga_sys::intuition::WindowTag;
    /// use amiga_sys::types::IDCMP_CLOSEWINDOW;
    /// let exec = amiga_sys::Exec::open(37)?;
    /// let intuition = amiga_sys::Intuition::open(37)?;
    /// let window = intuition.OpenWindowTagList(&[
    ///     WindowTag::Title(c"Hello"), WindowTag::InnerWidth(320), WindowTag::InnerHeight(100),
    ///     WindowTag::DragBar(true), WindowTag::DepthGadget(true), WindowTag::CloseGadget(true),
    ///     WindowTag::IDCMP(IDCMP_CLOSEWINDOW),
    /// ]).ok_or("no window")?;
    /// loop {
    ///     exec.Wait(window.signal_mask());
    ///     while let Some(message) = window.get_msg() {
    ///         if message.class() == IDCMP_CLOSEWINDOW {
    ///             return Ok(());
    ///         }
    ///     }
    /// }
    /// # Ok::<(), Box<dyn core::error::Error>>(())
    /// ```
    pub fn OpenWindowTagList<'a>(&'a self, tags: &[WindowTag<'a, '_>]) -> Option<Window<'a>> {
        // SAFETY: WindowTag is a transparent TagItem.
        let tags = unsafe { core::slice::from_raw_parts(tags.as_ptr().cast::<t::TagItem>(), tags.len()) };
        // Sizes are signed words to Intuition, and Kickstart 2.04 never returns
        // from opening a window whose width or height is zero or negative.
        // Borders add at most 254 to an inner size.
        let refused = |tag: &t::TagItem| match tag.ti_Tag {
            t::WA_Width | t::WA_Height => !(1..=0x7FFF).contains(&tag.ti_Data),
            t::WA_InnerWidth | t::WA_InnerHeight => tag.ti_Data > 0x7FFF - 254,
            t::WA_Zoom => {
                // SAFETY: only `WindowTag::Zoom` makes this tag, from an array borrowed past this call.
                let zoom = unsafe { *(tag.ti_Data as *const [t::WORD; 4]) };
                zoom[2] < 1 || zoom[3] < 1
            }
            _ => false,
        };
        if tags.iter().any(refused) {
            return None;
        }
        // SAFETY: the tags are borrowed for the screen guard's lifetime, past this call.
        let screen = tags.iter().find_map(|tag| unsafe { screen_of(tag) });
        if tags.iter().any(|tag| matches!(tag.ti_Tag, t::WA_DetailPen | t::WA_BlockPen)) {
            let screen = screen?.0.ti_Data as *mut t::Screen;
            // SAFETY: only `WindowTag::Screen` names a screen, from a guard
            // of an open screen; its DrawInfo is valid until it is freed.
            let depth = unsafe {
                let info = NonNull::new(GetScreenDrawInfo(self.as_raw(), screen))?;
                let depth = info.as_ref().dri_Depth;
                FreeScreenDrawInfo(self.as_raw(), screen, info.as_ptr());
                depth
            };
            if tags.iter().any(|tag| matches!(tag.ti_Tag, t::WA_DetailPen | t::WA_BlockPen) && tag.ti_Data >= 1 << depth.min(16)) {
                return None;
            }
        }
        let mut list = tag_list(tags)?;
        for item in &mut list {
            // SAFETY: as above.
            if let Some((tag, _)) = unsafe { screen_of(item) } {
                *item = tag;
            }
        }
        // A window on a screen of a guard goes before the screen; any other
        // goes before this handle closes Intuition.
        let parent = screen.map_or(self.parent(), |(_, held)| held.parent());
        // SAFETY: only `WindowTag::Title` and `WindowTag::ScreenTitle` make
        // these tags, from strings borrowed past this call.
        let title = unsafe { own_title(&mut list, t::WA_Title) }.ok()?;
        // SAFETY: as above.
        let Ok(screen_title) = (unsafe { own_title(&mut list, t::WA_ScreenTitle) }) else {
            // SAFETY: Intuition has not seen the copy.
            unsafe { free_title(title) };
            return None;
        };
        // SAFETY: the list is terminated and lives through the call; its
        // pointers are titles the guard keeps until the window has closed, a
        // zoom box and a name only read now, and screens whose guards stay
        // borrowed while the window is open.
        match NonNull::new(unsafe { OpenWindowTagList(self.as_raw(), core::ptr::null(), list.as_ptr()) }) {
            // SAFETY: the window is open and this task's; the result borrows
            // the screen guard, if there is one, and this handle.
            Some(window) => unsafe { Window::held(self, window, true, title, screen_title, parent) },
            None => {
                // SAFETY: no window was made to use the copies.
                unsafe {
                    free_title(title);
                    free_title(screen_title);
                }
                None
            }
        }
    }

    /// Adds a GadTools gadget list to a window (`AddGList` with all of the
    /// list and no requester) at `position` in the window's gadget list, `!0`
    /// for the end. The window owns the list from here on, until
    /// [`Library::RemoveGList`] gives it back or the window is dropped.
    /// Follow it with [`Library::RefreshGList`] and the gadtools handle's
    /// `GT_RefreshWindow`, as the GadTools Autodoc asks. The handles
    /// `CreateGadgetA` returned stay good for the gadtools calls that take
    /// the window.
    ///
    /// `Err` with the list, and nothing added, when the window already has
    /// a gadget list or was opened with `WA_NoCareRefresh` (which GadTools
    /// precludes), when a `CreateGadgetA` on the list failed, and when its
    /// gadgets were made with the `VisualInfo` of another screen.
    ///
    /// Gadgets that are not GadTools' (BOOPSI objects, a program's own
    /// `Gadget` structures) go through the raw vectors of the same names:
    /// `amiga_sys::intuition::AddGList(intuition.as_raw(), ...)`,
    /// `RemoveGList` and `RefreshGList`.
    pub fn AddGList<'w>(&self, window: &mut Window<'w>, gadget: crate::gadtools::GadgetList<'w>, position: t::UWORD) -> Result<(), crate::gadtools::GadgetList<'w>> {
        window.end_stale_refresh();
        let Some(count) = gadget.count().filter(|_| window.gadgets.is_none() && window.flags() & t::WFLG_NOCAREREFRESH == 0 && gadget.fits(window.screen())) else {
            return Err(gadget);
        };
        // SAFETY: the window is open; the list is `count` complete GadTools
        // gadgets ending in NULL, in no window, and the window keeps it,
        // valid and out of other lists, until it is removed.
        unsafe { AddGList(self.as_raw(), window.window.as_ptr(), gadget.head(), position, count, core::ptr::null_mut()) };
        // Each names the other, so that whichever state goes first takes the list out of the window.
        gadget.state().set_window(window.state());
        window.held.gadgets.set(gadget.state());
        window.held.gadget_count.set(count);
        window.gadgets = Some(gadget);
        Ok(())
    }

    /// Takes the GadTools gadget list out of its window (`RemoveGList`) and
    /// gives it back, to be freed or added again. It may wait for the user
    /// to release the mouse button. `None` for a window without one.
    ///
    /// Messages already queued that name one of the removed gadgets are
    /// replied unseen: the gadgets may be freed before they would be read.
    /// Every other message stays queued and is delivered afterwards, by
    /// `GT_GetIMsg` or [`Window::get_msg`].
    pub fn RemoveGList<'w>(&self, window: &mut Window<'w>) -> Option<crate::gadtools::GadgetList<'w>> {
        window.take_gadgets()
    }

    /// Draws the GadTools gadgets of a window (`RefreshGList` with all of
    /// the attached list and no requester). Nothing is done for a window
    /// without a list. Other gadgets are drawn with the raw vector
    /// `amiga_sys::intuition::RefreshGList`.
    pub fn RefreshGList(&self, window: &Window<'_>) {
        window.end_stale_refresh();
        if let Some(list) = &window.gadgets {
            // SAFETY: the gadgets are in the open window, `gadget_count` of
            // them, and no refresh is under way: a live one borrows the window exclusively.
            unsafe { RefreshGList(self.as_raw(), list.head(), window.window.as_ptr(), core::ptr::null_mut(), window.held.gadget_count.get()) };
        }
    }

    /// Attaches menus to a window (`SetMenuStrip`). The window owns them
    /// from here on, until [`Library::ClearMenuStrip`] gives them back or
    /// the window is dropped; [`Window::menu_strip`] reads them meanwhile.
    /// It may wait until the user has finished with a menu.
    ///
    /// `Err` with the menus, and nothing attached, when the window already
    /// has a strip, and when the menus were not laid out with
    /// `LayoutMenusA` or were laid out for another screen.
    pub fn SetMenuStrip<'w>(&self, window: &mut Window<'w>, menu: crate::gadtools::Menus<'w>) -> Result<(), crate::gadtools::Menus<'w>> {
        self.strip(window, menu, false)
    }

    /// Detaches the menu strip from its window (`ClearMenuStrip`) and gives
    /// the menus back, to be changed, attached again or freed. It may wait
    /// until the user has finished with a menu. `None` for a window without
    /// a strip.
    pub fn ClearMenuStrip<'w>(&self, window: &mut Window<'w>) -> Option<crate::gadtools::Menus<'w>> {
        window.take_menus()
    }

    /// Attaches menus again after [`Library::ClearMenuStrip`]
    /// (`ResetMenuStrip`): Intuition does not measure them again, which the
    /// Autodoc allows when only `CHECKED` and `ITEMENABLED` flags changed
    /// since `SetMenuStrip`. That is all a program can change in them; for
    /// menus that were never attached since they were last laid out this
    /// calls `SetMenuStrip` instead, so it is always the right call after
    /// `ClearMenuStrip`. `Err` where [`Library::SetMenuStrip`] gives it.
    pub fn ResetMenuStrip<'w>(&self, window: &mut Window<'w>, menu: crate::gadtools::Menus<'w>) -> Result<(), crate::gadtools::Menus<'w>> {
        self.strip(window, menu, true)
    }

    /// `SetMenuStrip`, or `ResetMenuStrip` with `again` for menus that were set before.
    fn strip<'w>(&self, window: &mut Window<'w>, menu: crate::gadtools::Menus<'w>, again: bool) -> Result<(), crate::gadtools::Menus<'w>> {
        window.end_stale_refresh();
        // SAFETY: the window is open; one field is read.
        let free = window.menus.is_none() && unsafe { (*window.window.as_ptr()).MenuStrip.is_null() };
        if !free || !menu.ready(window.screen()) {
            return Err(menu);
        }
        // SAFETY: the window is open and has no strip; the menus are a
        // complete, laid out strip from `CreateMenusA`, every menu with an
        // item, in no window, and the window keeps them, valid and
        // unchanged, until the strip is cleared. `ResetMenuStrip` is used
        // only for menus that were set before, in which only `CHECKED` and
        // `ITEMENABLED` flags can have changed.
        unsafe {
            if again && menu.was_set() {
                ResetMenuStrip(self.as_raw(), window.window.as_ptr(), menu.as_raw().as_ptr());
            } else {
                SetMenuStrip(self.as_raw(), window.window.as_ptr(), menu.as_raw().as_ptr());
            }
        }
        // As for a gadget list, each names the other.
        menu.attach(window.state());
        window.held.menus.set(menu.held());
        window.menus = Some(menu);
        Ok(())
    }

    /// Enables a menu, an item or a sub-item of a window's strip (`OnMenu`).
    /// `menuNumber` is a menu number as [`FULLMENUNUM`] makes it, with
    /// `NOITEM` and `NOSUB` for a whole menu. False, with nothing done, when
    /// the window has no strip or the strip no such menu, item or sub-item.
    pub fn OnMenu(&self, window: &Window<'_>, menuNumber: t::UWORD) -> bool {
        window.end_stale_refresh();
        let found = window.menus.as_ref().is_some_and(|menus| menus.exists(menuNumber));
        if found {
            // SAFETY: the window is open with this strip, which has what the number selects.
            unsafe { OnMenu(self.as_raw(), window.window.as_ptr(), menuNumber) };
        }
        found
    }

    /// Disables a menu, an item or a sub-item of a window's strip
    /// (`OffMenu`); see [`Library::OnMenu`].
    pub fn OffMenu(&self, window: &Window<'_>, menuNumber: t::UWORD) -> bool {
        window.end_stale_refresh();
        let found = window.menus.as_ref().is_some_and(|menus| menus.exists(menuNumber));
        if found {
            // SAFETY: the window is open with this strip, which has what the number selects.
            unsafe { OffMenu(self.as_raw(), window.window.as_ptr(), menuNumber) };
        }
        found
    }

    /// The item or sub-item a menu number selects in these menus
    /// (`ItemAddress`), to read its flags, its `NextSelect` and its user
    /// data. `None` for `MENUNULL` and for a number that selects nothing in
    /// them; the strip is searched here, since `ItemAddress` itself trusts
    /// the number. A window's strip is [`Window::menu_strip`].
    ///
    /// Only Intuition writes `NextSelect`, when the user picks several items
    /// in one go; in an item that was never picked it was seen to be 0 (V37,
    /// V39, V47), which is a valid menu number, not `MENUNULL`. Follow the
    /// chain only from the code of an `IDCMP_MENUPICK` message.
    ///
    /// ```no_run
    /// # fn picked(intuition: &amiga_sys::Intuition, window: &amiga_sys::intuition::Window<'_>, mut code: u16) -> Option<()> {
    /// // An `IDCMP_MENUPICK` message's code names the first item chosen.
    /// while let Some(item) = intuition.ItemAddress(window.menu_strip()?, code) {
    ///     let (id, checked) = (item.user_data(), item.flags() & amiga_sys::types::CHECKED as u16 != 0);
    ///     code = item.next_select();
    /// }
    /// # Some(()) }
    /// ```
    pub fn ItemAddress<'m>(&self, menuStrip: &'m crate::gadtools::Menus<'_>, menuNumber: t::UWORD) -> Option<crate::gadtools::MenuItem<'m>> {
        menuStrip.item(menuNumber)
    }

    /// Asks Intuition to make a window the active one (`ActivateWindow`).
    /// It happens later; `IDCMP_ACTIVEWINDOW` reports it. The Autodoc warns
    /// that calling this in a tight loop can overflow Intuition's queue of
    /// deferred actions: call it in answer to something the user did.
    pub fn ActivateWindow(&self, window: &Window<'_>) {
        // SAFETY: the window is open.
        unsafe { ActivateWindow(self.as_raw(), window.window.as_ptr()) };
    }

    /// Activates a GadTools STRING_KIND or INTEGER_KIND gadget of the
    /// window's list, so that the user can type without clicking in it
    /// (`ActivateGadget` with no requester). True if Intuition activated
    /// it, which needs the window to be active and no other gadget or menu
    /// in use. False, with Intuition not asked, for a gadget of another
    /// kind, one that is disabled, and one that is not in the list in the
    /// window.
    pub fn ActivateGadget(&self, gadgets: &crate::gadtools::Gadget, window: &Window<'_>) -> bool {
        window.end_stale_refresh();
        // SAFETY: the gadget is an enabled string gadget of the list in this open window.
        window.gadgets.as_ref().is_some_and(|list| list.activatable(gadgets)) && unsafe { ActivateGadget(self.as_raw(), gadgets.as_raw().as_ptr(), window.window.as_ptr(), core::ptr::null_mut()) } != 0
    }

    /// Closes a window (`CloseWindow`), as dropping it does. It may wait
    /// while the user is busy with the window's gadgets.
    pub fn CloseWindow(&self, window: Window<'_>) {
        drop(window);
    }

    /// Changes which events a window reports (`ModifyIDCMP`), `IDCMP_` flags
    /// with the two bits reserved for the system cleared. The first flags
    /// make the window's port, zero removes it. False if the port could not
    /// be made.
    pub fn ModifyIDCMP(&self, window: &mut Window<'_>, flags: t::ULONG) -> bool {
        // SAFETY: the window is open, this task opened it, and no message of
        // its port is held: each borrows the guard this call has exclusively.
        unsafe { ModifyIDCMP(self.as_raw(), window.window.as_ptr(), flags & !IDCMP_PRIVATE) != 0 }
    }

    /// Sets the window's title and the title its screen shows while the
    /// window is active (`SetWindowTitles`). The window gets copies of the
    /// texts, so they are borrowed for the call only. False, with both
    /// titles as they were, without memory for the copies.
    pub fn SetWindowTitles(&self, window: &Window<'_>, windowTitle: Title<'_>, screenTitle: Title<'_>) -> bool {
        let Some(window_title) = windowTitle.copy() else {
            return false;
        };
        let Some(screen_title) = screenTitle.copy() else {
            // SAFETY: Intuition has not seen the copy.
            unsafe { free_title(window_title) };
            return false;
        };
        // SAFETY: the window is open; each title is 0, -1 or a NUL-terminated
        // copy the guard keeps until the window has another or has closed.
        unsafe { SetWindowTitles(self.as_raw(), window.window.as_ptr(), window_title, screen_title) };
        for (owned, new) in [(&window.held.title, window_title), (&window.held.screen_title, screen_title)] {
            if new != KEEP_TITLE {
                // SAFETY: Intuition changes both titles at once ("immediately"),
                // so it has the new pointer and the old copy has no user.
                unsafe { free_title(owned.replace(new)) };
            }
        }
        true
    }

    /// Asks Intuition to move a window by this much (`MoveWindow`). It
    /// happens later, as far as the screen allows; `IDCMP_CHANGEWINDOW`
    /// reports it.
    pub fn MoveWindow(&self, window: &Window<'_>, dx: t::WORD, dy: t::WORD) {
        // SAFETY: the window is open; Intuition checks the final position.
        unsafe { MoveWindow(self.as_raw(), window.window.as_ptr(), dx, dy) };
    }

    /// Asks Intuition to change a window's size by this much (`SizeWindow`).
    /// It happens later, within what the screen allows.
    pub fn SizeWindow(&self, window: &Window<'_>, dx: t::WORD, dy: t::WORD) {
        // SAFETY: the window is open; Intuition checks the final size.
        unsafe { SizeWindow(self.as_raw(), window.window.as_ptr(), dx, dy) };
    }

    /// Asks Intuition to give a window this position and size
    /// (`ChangeWindowBox`). It happens later, limited to what is legal.
    pub fn ChangeWindowBox(&self, window: &Window<'_>, left: t::WORD, top: t::WORD, width: t::WORD, height: t::WORD) {
        // SAFETY: the window is open; Intuition limits position and size.
        unsafe { ChangeWindowBox(self.as_raw(), window.window.as_ptr(), left, top, width, height) };
    }

    /// Asks Intuition to switch a window to its alternate position and size
    /// (`ZipWindow`), as its zoom gadget does.
    pub fn ZipWindow(&self, window: &Window<'_>) {
        // SAFETY: the window is open.
        unsafe { ZipWindow(self.as_raw(), window.window.as_ptr()) };
    }

    /// Asks Intuition to bring a window in front of the others on its screen
    /// (`WindowToFront`).
    pub fn WindowToFront(&self, window: &Window<'_>) {
        // SAFETY: the window is open.
        unsafe { WindowToFront(self.as_raw(), window.window.as_ptr()) };
    }

    /// Asks Intuition to send a window behind the others on its screen
    /// (`WindowToBack`).
    pub fn WindowToBack(&self, window: &Window<'_>) {
        // SAFETY: the window is open.
        unsafe { WindowToBack(self.as_raw(), window.window.as_ptr()) };
    }

    /// Redraws a window's border, title and gadgets (`RefreshWindowFrame`).
    /// It cannot be called between `GT_BeginRefresh` and `GT_EndRefresh`,
    /// where it could deadlock: the refresh borrows the window exclusively.
    pub fn RefreshWindowFrame(&self, window: &Window<'_>) {
        window.end_stale_refresh();
        // SAFETY: the window is open and this is not between BeginRefresh and
        // EndRefresh: the one safe method that begins a refresh borrows the window.
        unsafe { RefreshWindowFrame(self.as_raw(), window.window.as_ptr()) };
    }

    /// Sets the sizes the user can give a window (`WindowLimits`). Zero
    /// leaves a limit as it is; `!0` as a maximum means as large as
    /// possible. A minimum above the window's size or a maximum below it is
    /// not set, and the result is then false.
    pub fn WindowLimits(&self, window: &Window<'_>, widthMin: t::UWORD, heightMin: t::UWORD, widthMax: t::UWORD, heightMax: t::UWORD) -> bool {
        let limit = |max: t::UWORD| if max == !0 { !0 } else { max as t::ULONG };
        // SAFETY: the window is open; limits out of range are ignored.
        unsafe { WindowLimits(self.as_raw(), window.window.as_ptr(), widthMin as t::LONG, heightMin as t::LONG, limit(widthMax), limit(heightMax)) != 0 }
    }

    /// Sets how many mouse movement messages may wait unanswered for a
    /// window (`SetMouseQueue`) and returns the previous limit.
    pub fn SetMouseQueue(&self, window: &Window<'_>, queueLength: t::UWORD) -> Option<t::UWORD> {
        // SAFETY: the window is open.
        let previous = unsafe { SetMouseQueue(self.as_raw(), window.window.as_ptr(), queueLength) };
        (previous >= 0).then_some(previous as t::UWORD)
    }

    /// Starts or stops the reporting of mouse movement to a window
    /// (`ReportMouse`).
    pub fn ReportMouse(&self, flag: bool, window: &Window<'_>) {
        // SAFETY: the window is open.
        unsafe { ReportMouse(self.as_raw(), flag as t::BOOL, window.window.as_ptr()) };
    }

    /// Gives a window the default pointer again (`ClearPointer`).
    pub fn ClearPointer(&self, window: &Window<'_>) {
        // SAFETY: the window is open.
        unsafe { ClearPointer(self.as_raw(), window.window.as_ptr()) };
        // SAFETY: AllocVec made the sprite SetPointer gave the window, or it is
        // NULL; the window no longer uses it.
        unsafe { crate::exec::FreeVec(crate::exec_base(), window.held.pointer.replace(core::ptr::null_mut()).cast()) };
    }

    /// Gives a window a pointer of its own, shown while the window is active
    /// (`SetPointer`). Each entry of `image` is one line of the sprite, the
    /// words of its two bit planes, and the sprite is `width` pixels wide,
    /// 1 to 16. `xOffset` and `yOffset` place its top-left corner relative to
    /// the mouse position: -7 centres a 16-pixel sprite across it. One clear
    /// line, `&[[0, 0]]`, hides the pointer.
    ///
    /// The image is copied to chip memory, which the window guard keeps until
    /// [`Library::ClearPointer`], the next `SetPointer`, or the window closes.
    /// False, with the pointer unchanged, for an empty image, a width out of
    /// range, or no chip memory.
    ///
    /// ```no_run
    /// use amiga_sys::intuition::WindowTag;
    /// let intuition = amiga_sys::Intuition::open(37)?;
    /// let window = intuition.OpenWindowTagList(&[WindowTag::Title(c"No pointer")]).ok_or("no window")?;
    /// intuition.SetPointer(&window, &[[0, 0]], 16, 0, 0).then_some(()).ok_or("no chip memory")?;
    /// # Ok::<(), Box<dyn core::error::Error>>(())
    /// ```
    pub fn SetPointer(&self, window: &Window<'_>, image: &[[u16; 2]], width: u16, xOffset: i16, yOffset: i16) -> bool {
        let lines = image.len();
        if lines == 0 || lines > i16::MAX as usize - 2 || !(1..=16).contains(&width) {
            return false;
        }
        // SAFETY: AllocVec takes any size and these requirements.
        let sprite = unsafe { crate::exec::AllocVec(crate::exec_base(), ((lines + 2) * 4) as t::ULONG, t::MEMF_CHIP | t::MEMF_CLEAR) }.cast::<[u16; 2]>();
        if sprite.is_null() {
            return false;
        }
        // SAFETY: the block has room for the clear position words, the lines
        // and the clear end words, in that order.
        unsafe { core::ptr::copy_nonoverlapping(image.as_ptr(), sprite.add(1), lines) };
        // SAFETY: the window is open; the sprite is laid out as the ROM Kernel
        // Manual requires, in chip memory, and stays there until the window's
        // next ClearPointer, SetPointer or CloseWindow.
        unsafe { SetPointer(self.as_raw(), window.window.as_ptr(), sprite.cast(), lines as t::WORD, width as t::WORD, xOffset, yOffset) };
        // SAFETY: the window now shows the new sprite, not the one it had.
        unsafe { crate::exec::FreeVec(crate::exec_base(), window.held.pointer.replace(sprite.cast()).cast()) };
        true
    }

    /// The `ViewPort` of a window's screen (`ViewPortAddress`), valid while
    /// the window is open.
    pub fn ViewPortAddress(&self, window: &Window<'_>) -> NonNull<t::ViewPort> {
        window.view_port()
    }

    /// Intuition's idea of the time, seconds and microseconds
    /// (`CurrentTime`). It is updated at most sixty times a second.
    pub fn CurrentTime(&self) -> (t::ULONG, t::ULONG) {
        let (mut seconds, mut micros) = (0, 0);
        // SAFETY: both point to a writable ULONG.
        unsafe { CurrentTime(self.as_raw(), &mut seconds, &mut micros) };
        (seconds, micros)
    }

    /// One of the system's overscan regions for a display mode
    /// (`QueryOverscan`); `None` if the mode's monitor does not exist.
    pub fn QueryOverscan(&self, displayID: t::ULONG, oScanType: Overscan) -> Option<t::Rectangle> {
        let mut rect = t::Rectangle { MinX: 0, MinY: 0, MaxX: 0, MaxY: 0 };
        // SAFETY: the rectangle is writable; any mode identifier may be asked about.
        (unsafe { QueryOverscan(self.as_raw(), displayID, &mut rect, oScanType as t::WORD) } != 0).then_some(rect)
    }

    /// A copy of the user's Intuition preferences (`GetPrefs`), all of the
    /// structure.
    pub fn GetPrefs(&self) -> t::Preferences {
        // SAFETY: Preferences is numbers and byte arrays, for which zero is valid.
        let mut preferences: t::Preferences = unsafe { core::mem::zeroed() };
        // SAFETY: the buffer is writable for the size given.
        unsafe { GetPrefs(self.as_raw(), &mut preferences, core::mem::size_of::<t::Preferences>() as t::WORD) };
        preferences
    }

    /// A copy of the preferences Intuition starts with (`GetDefPrefs`), all
    /// of the structure.
    pub fn GetDefPrefs(&self) -> t::Preferences {
        // SAFETY: Preferences is numbers and byte arrays, for which zero is valid.
        let mut preferences: t::Preferences = unsafe { core::mem::zeroed() };
        // SAFETY: the buffer is writable for the size given.
        unsafe { GetDefPrefs(self.as_raw(), &mut preferences, core::mem::size_of::<t::Preferences>() as t::WORD) };
        preferences
    }

    /// Shows a requester and waits for the user's answer (`EasyRequestArgs`
    /// with no arguments). `window` chooses the screen and the default title;
    /// without it the requester is on the default public screen. The answer
    /// is the gadget's number: from the left 1, 2, ..., and 0 for the
    /// rightmost. With `idcmp`, any of those `IDCMP_` events also ends the
    /// requester: the answer is then -1 and `idcmp` holds the one that did.
    ///
    /// The texts are `RawDoFmt` formats; since no arguments are given, a `%`
    /// must be written `%%`. A text with a lone `%`, and gadget labels that
    /// are empty or hold a newline, are refused with [`BadFormat`].
    ///
    /// Intuition does not handle a requester whose title is too long or
    /// whose gadgets do not fit, so texts that would not fit a screen of 640
    /// by 200 pixels in an 8-pixel font are refused with [`BadFormat`] too: a
    /// title (the one given, or else `window`'s) of more than 60 bytes, a
    /// text of more than 12 lines or with a line of more than 70 bytes, and a
    /// gadget format of more than 48 bytes or 6 gadgets. On a smaller screen
    /// or with a larger font a shorter text may still not fit; what Intuition
    /// does then is not documented.
    ///
    /// ```no_run
    /// use amiga_sys::intuition::EasyStruct;
    /// let intuition = amiga_sys::Intuition::open(37)?;
    /// let text = EasyStruct { title: Some(c"Disk"), text: c"The disk is 100%% full.\nDelete the old files?", gadgets: c"Delete|Cancel" };
    /// let delete = intuition.EasyRequestArgs(None, &text, None)? == 1;
    /// # Ok::<(), Box<dyn core::error::Error>>(())
    /// ```
    pub fn EasyRequestArgs<'r, 'w: 'r, 'i>(&self, window: impl Into<Option<&'r Window<'w>>>, easyStruct: &EasyStruct<'_>, idcmpPtr: impl Into<Option<&'i mut t::ULONG>>) -> Result<t::LONG, BadFormat> {
        let window = window.into();
        easyStruct.check(window)?;
        let easy = t::EasyStruct {
            es_StructSize: core::mem::size_of::<t::EasyStruct>() as t::ULONG,
            es_Flags: 0,
            es_Title: easyStruct.title.map_or(core::ptr::null(), |title| title.as_ptr().cast()),
            es_TextFormat: easyStruct.text.as_ptr().cast(),
            es_GadgetFormat: easyStruct.gadgets.as_ptr().cast(),
        };
        let window = window.map_or(core::ptr::null_mut(), |window| window.window.as_ptr());
        let idcmp = idcmpPtr.into().map_or(core::ptr::null_mut(), |idcmp| {
            *idcmp &= !IDCMP_PRIVATE;
            core::ptr::from_mut(idcmp)
        });
        // SAFETY: the window is open or NULL, the structure and its strings
        // live through the call, the formats take no arguments, and the
        // flags are a writable ULONG or NULL.
        Ok(unsafe { EasyRequestArgs(self.as_raw(), window, &easy, idcmp, core::ptr::null()) })
    }

    /// Takes Intuition's own lock (`LockIBase` with lock number zero), so
    /// that the lists of screens and windows in `IntuitionBase` do not
    /// change while they are read. Surrendered when the result is dropped.
    /// `None`, with nothing locked, without the little memory it takes to
    /// list the lock for [`crate::exit`].
    ///
    /// # Safety
    /// While the lock is held the task must call no function of Intuition,
    /// graphics, layers or DOS, nor any other high-level system function,
    /// and must not wait: all of Intuition's input handling stops until the
    /// lock is dropped. It must not be taken while a layer or `Layer_Info`
    /// lock is held, nor between `BeginRefresh` and `EndRefresh`.
    #[must_use]
    pub unsafe fn LockIBase(&self) -> Option<IBaseLock<'_>> {
        // The memory is taken before the lock, while the task may still allocate.
        let node = crate::exit::Reserved::new()?;
        // SAFETY: FindTask(NULL) only reads the running task.
        let task = unsafe { crate::exec::FindTask(crate::exec_base(), core::ptr::null()) };
        // SAFETY: the caller keeps the rules above.
        let lock = unsafe { LockIBase(self.as_raw(), 0) };
        // SAFETY: the result borrows the handle, so it cannot outlive it.
        let held = unsafe { node.list(HeldIBaseLock { intuition: self.as_raw(), lock, task }, self.parent()) };
        Some(IBaseLock { _held: held, _life: core::marker::PhantomData })
    }

    /// Surrenders Intuition's lock (`UnlockIBase`), as dropping it does.
    pub fn UnlockIBase(&self, ibLock: IBaseLock<'_>) {
        drop(ibLock);
    }
}

impl V39<'_> {
    /// Chooses a window's pointer (`SetWindowPointerA`): the user's busy
    /// pointer with `busy`, the default pointer without. With `delay` the
    /// change waits a moment and is dropped if another follows at once.
    pub fn SetWindowPointerA(&self, window: &Window<'_>, busy: bool, delay: bool) {
        let tags = crate::Tags::new().tag(t::WA_BusyPointer, busy).tag(t::WA_PointerDelay, delay);
        // SAFETY: the window is open; the list is terminated and holds two booleans.
        unsafe { SetWindowPointerA(self.as_raw(), window.window.as_ptr(), tags.as_ptr()) };
    }

    /// Turns gadget help on or off for a window and the others of its help
    /// group (`HelpControl` with `HC_GADGETHELP` or zero).
    pub fn HelpControl(&self, window: &Window<'_>, gadgetHelp: bool) {
        // SAFETY: the window is open; the flags are one of the two values allowed.
        unsafe { HelpControl(self.as_raw(), window.window.as_ptr(), if gadgetHelp { t::HC_GADGETHELP } else { 0 }) };
    }
}

// ---------------------------------------------------------------------------
// BOOPSI objects, the ReAction classes, and non-blocking system requesters.
// Reviewed against intuition.doc and the class Autodocs of NDK 3.2
// (window_cl, layout_gc, listbrowser_gc, chooser_gc, clicktab_gc, string_gc,
// integer_gc, slider_gc, scroller_gc, space_gc, getfile_gc, label_ic,
// bevel_ic, button_gc, checkbox_gc).
// ---------------------------------------------------------------------------

/// The head of a block of Exec memory an object or list owns: the next block
/// of its chain and the tag the block was made for. The bytes follow.
#[repr(C)]
pub(crate) struct Kept {
    pub(crate) next: *mut Kept,
    tag: t::Tag,
}

impl Kept {
    /// A block holding `parts` one after the other, each followed by a NUL
    /// if `terminate`. NULL without memory.
    pub(crate) fn new<'p>(tag: t::Tag, parts: impl Iterator<Item = &'p [u8]> + Clone, terminate: bool) -> *mut Kept {
        let size = core::mem::size_of::<Kept>() + parts.clone().map(|part| part.len() + terminate as usize).sum::<usize>();
        // SAFETY: AllocVec takes any size and these requirements.
        let block = unsafe { crate::exec::AllocVec(crate::exec_base(), size as t::ULONG, t::MEMF_PUBLIC | t::MEMF_CLEAR) }.cast::<Kept>();
        if !block.is_null() {
            // SAFETY: the block is new, cleared, and has room for the head and every part.
            unsafe {
                (*block).tag = tag;
                let mut at = Self::bytes(block);
                for part in parts {
                    at.copy_from_nonoverlapping(part.as_ptr(), part.len());
                    at = at.add(part.len() + terminate as usize);
                }
            }
        }
        block
    }

    /// Where the bytes of a block start.
    pub(crate) fn bytes(block: *mut Kept) -> *mut u8 { block.wrapping_add(1).cast() }

    /// Frees a chain of blocks.
    ///
    /// # Safety
    /// Every block must be from [`Kept::new`], freed once, and nothing may read it afterwards.
    pub(crate) unsafe fn free(mut chain: *mut Kept) {
        while !chain.is_null() {
            // SAFETY: the caller's; the link is read before the block goes.
            unsafe {
                let next = (*chain).next;
                crate::exec::FreeVec(crate::exec_base(), chain.cast());
                chain = next;
            }
        }
    }
}

/// Defines, in the module of a ReAction class that shows an Exec list of its
/// own nodes, the node guard `Node`, the list guard `List` and `NewList`.
/// `$accept` decides from the list's `info`, its length and a node's `info`
/// whether the node may be added, and gives the list's new `info`.
macro_rules! node_list {
    ($class:literal, $alloc:literal, $free:ident, $labels:literal, $start:expr, $accept:expr) => {
        #[doc = concat!("A ", $class, " node from [`Library::", $alloc, "`], freed when dropped. The class keeps its")]
        /// nodes private: this is a handle to one. The node owns a copy of
        /// the text it shows.
        ///
        #[doc = concat!("A gadget shows the nodes of a [`List`] given to it with `", $labels, "`: [`List::AddTail`] moves a node in.")]
        pub struct Node<'a> {
            library: &'a Library,
            node: core::ptr::NonNull<t::Node>,
            /// The copy of the text, or NULL.
            text: *mut crate::intuition::Kept,
            /// What the list's rule looks at.
            info: u32,
        }

        impl<'a> Node<'a> {
            /// Wraps a node obtained elsewhere, which this value then owns.
            ///
            /// # Safety
            #[doc = concat!("`node` must be a node from the raw `", $alloc, "` of this library that")]
            /// nothing else frees, linked in no list when this value is dropped or
            /// given to a [`List`], and everything its attributes point to must
            /// stay valid for `'a`.
            pub unsafe fn from_raw(library: &'a Library, node: core::ptr::NonNull<t::Node>) -> Self { Self { library, node, text: core::ptr::null_mut(), info: 0 } }

            /// The node, for raw vector calls.
            pub fn as_raw(&self) -> core::ptr::NonNull<t::Node> { self.node }

            /// Gives up the node without freeing it; free it with the raw
            #[doc = concat!("`", stringify!($free), "`. The copy of its text is never freed, so the node stays valid.")]
            pub fn into_raw(self) -> core::ptr::NonNull<t::Node> {
                let node = self.node;
                core::mem::forget(self);
                node
            }
        }

        impl Drop for Node<'_> {
            fn drop(&mut self) {
                // SAFETY: the allocator returned this node, nothing else frees
                // it, and it is in no list: a list takes a node over without
                // dropping it. Its text is its own and has no other reader.
                unsafe {
                    $free(self.library.as_raw(), self.node.as_ptr());
                    crate::intuition::Kept::free(self.text);
                }
            }
        }

        #[doc = concat!("An Exec list of ", $class, " nodes from [`Library::NewList`], for `", $labels, "`. It owns its")]
        /// nodes and their texts and frees them when dropped. A gadget that
        /// is given the list owns it; the object that holds the gadget
        /// detaches the list before it gives it back or frees it.
        pub struct List<'a> {
            library: &'a Library,
            /// The list header: Exec memory of the list's own, which never moves.
            list: core::ptr::NonNull<t::List>,
            texts: *mut crate::intuition::Kept,
            count: usize,
            info: u32,
        }

        impl<'a> List<'a> {
            /// Wraps a list a guard gave up with [`List::into_raw`], which
            /// this value then owns.
            ///
            /// # Safety
            /// `list` must be the header from `into_raw` of a list of this
            /// library, attached to no gadget, and every node in it one from
            /// this library's allocator that nothing else frees. `info` must
            /// be what the list's rule keeps: 0 for a chooser, the number of
            /// columns every node has for a listbrowser, and for a clicktab 1
            /// if each node's number is its position, else 0.
            pub unsafe fn from_raw(library: &'a Library, list: core::ptr::NonNull<t::List>, info: u32) -> Self {
                let mut made = Self { library, list, texts: core::ptr::null_mut(), count: 0, info };
                // SAFETY: the caller's list is initialised; its nodes are counted.
                unsafe {
                    let mut node = list.as_ref().lh_Head;
                    while !(*node).ln_Succ.is_null() {
                        (made.count, node) = (made.count + 1, (*node).ln_Succ);
                    }
                }
                made
            }

            /// The list header, for raw vector calls. It belongs to the guard.
            pub fn as_raw(&self) -> core::ptr::NonNull<t::List> { self.list }

            /// Gives up the list without freeing it. The header, the nodes
            /// and the copies of their texts stay valid; give the list back
            /// to a guard with [`List::from_raw`] to free it.
            pub fn into_raw(self) -> core::ptr::NonNull<t::List> {
                let list = self.list;
                core::mem::forget(self);
                list
            }

            /// Adds a node at the end of the list (exec's `AddTail`), which
            /// owns it from here on. `Err` with the node when the list does
            /// not take it; see [`Library::NewList`].
            pub fn AddTail(&mut self, node: Node<'a>) -> Result<(), Node<'a>> {
                let accept: fn(u32, usize, u32) -> Option<u32> = $accept;
                let Some(info) = accept(self.info, self.count, node.info) else {
                    return Err(node);
                };
                // SAFETY: the list is initialised and in no gadget (a gadget's
                // list is owned by its object); the node is in no list; its
                // text block is linked into the list's chain, freed after the nodes.
                unsafe {
                    crate::exec::AddTail(crate::exec_base(), self.list.as_ptr(), node.node.as_ptr());
                    if !node.text.is_null() {
                        (*node.text).next = self.texts;
                        self.texts = node.text;
                    }
                }
                (self.info, self.count) = (info, self.count + 1);
                core::mem::forget(node);
                Ok(())
            }

            /// How many nodes the list has.
            pub fn len(&self) -> usize { self.count }

            /// True for a list without nodes.
            pub fn is_empty(&self) -> bool { self.count == 0 }

            /// What the list's rule keeps about its nodes.
            pub(crate) fn info(&self) -> u32 { self.info }

            /// The node at `position` in the list's present order.
            #[allow(dead_code)]
            pub(crate) fn node(&self, position: usize) -> Option<core::ptr::NonNull<t::Node>> {
                if position >= self.count {
                    return None;
                }
                // SAFETY: the list is initialised and has `count` nodes, in
                // whatever order its gadget sorted them into.
                unsafe {
                    let mut node = self.list.as_ref().lh_Head;
                    for _ in 0..position {
                        node = (*node).ln_Succ;
                    }
                    core::ptr::NonNull::new(node).filter(|node| !node.as_ref().ln_Succ.is_null())
                }
            }
        }

        impl Drop for List<'_> {
            fn drop(&mut self) {
                // SAFETY: the list is in no gadget, or its object would own
                // it; every node came from this library's allocator and is
                // freed once, then the texts the nodes pointed to, then the header.
                unsafe {
                    loop {
                        let node = crate::exec::RemHead(crate::exec_base(), self.list.as_ptr());
                        if node.is_null() {
                            break;
                        }
                        $free(self.library.as_raw(), node);
                    }
                    crate::intuition::Kept::free(self.texts);
                    crate::exec::FreeVec(crate::exec_base(), self.list.as_ptr().cast());
                }
            }
        }

        impl Library {
            #[doc = concat!("An empty Exec list for `", $labels, "` (amiga.lib's `NewList` on a header the guard owns).")]
            /// `None` without memory.
            pub fn NewList(&self) -> Option<List<'_>> {
                // SAFETY: AllocVec takes any size and these requirements.
                let list = core::ptr::NonNull::new(unsafe { crate::exec::AllocVec(crate::exec_base(), core::mem::size_of::<t::List>() as t::ULONG, t::MEMF_PUBLIC | t::MEMF_CLEAR) }.cast::<t::List>())?;
                // SAFETY: the header is new; this is what `NewList` does.
                unsafe {
                    let header = list.as_ptr();
                    (*header).lh_Head = (&raw mut (*header).lh_Tail).cast();
                    (*header).lh_TailPred = (&raw mut (*header).lh_Head).cast();
                }
                Some(List { library: self, list, texts: core::ptr::null_mut(), count: 0, info: $start })
            }
        }
    };
}
pub(crate) use node_list;

/// Which class an object is of: what decides the typed tags and methods it
/// takes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub enum ClassKind {
    /// A class this module has no typed tags for: one wrapped with
    /// [`Class::from_raw`], or `rootclass`, `icclass` or `modelclass` by name.
    Other,
    /// A gadget class of Intuition's own, by name: it takes the `GA_` tags.
    RomGadget,
    /// window.class.
    Window,
    /// layout.gadget.
    Layout,
    /// The page class of layout.gadget.
    Page,
    /// button.gadget.
    Button,
    /// checkbox.gadget.
    CheckBox,
    /// chooser.gadget.
    Chooser,
    /// clicktab.gadget.
    ClickTab,
    /// getfile.gadget.
    GetFile,
    /// integer.gadget.
    Integer,
    /// listbrowser.gadget.
    ListBrowser,
    /// scroller.gadget.
    Scroller,
    /// slider.gadget.
    Slider,
    /// space.gadget.
    Space,
    /// string.gadget.
    String,
    /// label.image.
    Label,
    /// bevel.image.
    Bevel,
}

/// The bit of a class in a tag's set of classes.
const fn class(kind: ClassKind) -> u32 { 1 << kind as u32 }

/// The ReAction gadget classes.
const REACTION_GADGETS: u32 = class(ClassKind::Layout)
    | class(ClassKind::Page)
    | class(ClassKind::Button)
    | class(ClassKind::CheckBox)
    | class(ClassKind::Chooser)
    | class(ClassKind::ClickTab)
    | class(ClassKind::GetFile)
    | class(ClassKind::Integer)
    | class(ClassKind::ListBrowser)
    | class(ClassKind::Scroller)
    | class(ClassKind::Slider)
    | class(ClassKind::Space)
    | class(ClassKind::String);
/// Every subclass of `gadgetclass` known here.
const GADGETS: u32 = REACTION_GADGETS | class(ClassKind::RomGadget);
/// The ReAction image classes.
const IMAGES: u32 = class(ClassKind::Label) | class(ClassKind::Bevel);
/// The classes that come from a disk library and may use DOS.
const DISK: u32 = REACTION_GADGETS | IMAGES | class(ClassKind::Window);

/// The classes in Intuition's ROM that can be made by name with no
/// attribute given: `rootclass`, the interconnection classes, and
/// `gadgetclass` with its subclasses. They are part of Intuition, so
/// nothing has to be kept open for them.
const ROM_CLASSES: [(&CStr, ClassKind); 9] = [
    (c"rootclass", ClassKind::Other),
    (c"icclass", ClassKind::Other),
    (c"modelclass", ClassKind::Other),
    (c"gadgetclass", ClassKind::RomGadget),
    (c"buttongclass", ClassKind::RomGadget),
    (c"frbuttonclass", ClassKind::RomGadget),
    (c"strgclass", ClassKind::RomGadget),
    (c"propgclass", ClassKind::RomGadget),
    (c"groupgclass", ClassKind::RomGadget),
];

/// A BOOPSI class to make objects of, for [`Library::NewObjectA`]: the
/// `classPtr` and `classID` of the NDK in one value. A ReAction class comes
/// from the `..._GetClass` method of its library handle, which stays
/// borrowed; a class of Intuition's own from [`Class::public`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Class<'a> {
    class: *mut t::IClass,
    name: Option<&'static CStr>,
    kind: ClassKind,
    /// The version of the class library; zero when not known.
    version: u16,
    library: PhantomData<&'a ()>,
}

impl<'a> Class<'a> {
    /// The class a `..._GetClass` vector returned, of a library open for `'a`.
    pub(crate) fn of(class: *mut t::IClass, kind: ClassKind, version: u16) -> Option<Self> {
        (!class.is_null()).then_some(Self { class, name: None, kind, version, library: PhantomData })
    }

    /// A public class of Intuition's own, by its name in
    /// `intuition/classusr.h`: `rootclass`, `icclass`, `modelclass`,
    /// `gadgetclass`, `buttongclass`, `frbuttonclass`, `strgclass`,
    /// `propgclass` or `groupgclass`. `None` for any other name: a public
    /// class from a disk library exists only while that library is open,
    /// which a name does not ensure (use the library's `..._GetClass`), and
    /// the image classes and `pointerclass` need attributes that point to
    /// other structures (use [`Class::from_raw`]).
    pub fn public(classID: &CStr) -> Option<Class<'static>> {
        let (name, kind) = *ROM_CLASSES.iter().find(|(name, _)| *name == classID)?;
        Some(Class { class: core::ptr::null_mut(), name: Some(name), kind, version: 0, library: PhantomData })
    }

    /// Wraps a class obtained elsewhere, such as one from `MakeClass`. Its
    /// objects are of [`ClassKind::Other`] and take raw tags only.
    ///
    /// # Safety
    /// `class` must be a BOOPSI class that exists, with its dispatcher
    /// loaded, for `'a`, and whose objects can be made with an empty tag list.
    pub unsafe fn from_raw(class: NonNull<t::IClass>) -> Self {
        Self { class: class.as_ptr(), name: None, kind: ClassKind::Other, version: 0, library: PhantomData }
    }

    /// The class pointer, for raw vector calls; `None` for a class by name.
    pub fn as_raw(&self) -> Option<NonNull<t::IClass>> { NonNull::new(self.class) }

    /// Which class this is.
    pub fn kind(&self) -> ClassKind { self.kind }
}

/// `WINDOW_Position`: where a window.class window opens.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub enum Position {
    /// `WPOS_CENTERSCREEN`: centred on its screen.
    CenterScreen = t::WPOS_CENTERSCREEN as u8,
    /// `WPOS_CENTERMOUSE`: centred under the pointer.
    CenterMouse = t::WPOS_CENTERMOUSE as u8,
    /// `WPOS_TOPLEFT`: at the top left, below the screen's title bar.
    TopLeft = t::WPOS_TOPLEFT as u8,
    /// `WPOS_FULLSCREEN`: at the top left, filling the visible part of the screen.
    FullScreen = t::WPOS_FULLSCREEN as u8,
}

/// The direction of a layout group, a slider or a scroller.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Orientation {
    /// `LAYOUT_ORIENT_HORIZ`, `SORIENT_HORIZ`: side by side, or left to right.
    Horizontal,
    /// `LAYOUT_ORIENT_VERT`, `SORIENT_VERT`: one above the other, or top to bottom.
    Vertical,
}

impl Orientation {
    /// `FREEHORIZ` or `FREEVERT`, which sliders and scrollers take.
    fn freedom(self) -> u32 { if self == Orientation::Horizontal { t::SORIENT_HORIZ } else { t::SORIENT_VERT } }
}

/// A bevel of `images/bevel.h`, for the `..._BevelStyle` tags and `BEVEL_Style`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub enum Bevel {
    /// `BVS_THIN`: a thin bevel.
    Thin = t::BVS_THIN as u8,
    /// `BVS_BUTTON`: the bevel of a button.
    Button = t::BVS_BUTTON as u8,
    /// `BVS_GROUP`: the box around a group.
    Group = t::BVS_GROUP as u8,
    /// `BVS_FIELD`: the bevel of a text field.
    Field = t::BVS_FIELD as u8,
    /// `BVS_NONE`: no bevel.
    None = t::BVS_NONE as u8,
    /// `BVS_DROPBOX`: a drop box.
    DropBox = t::BVS_DROPBOX as u8,
    /// `BVS_SBAR_HORIZ`: a vertical separator bar (the NDK's naming).
    SBarHoriz = t::BVS_SBAR_HORIZ as u8,
    /// `BVS_SBAR_VERT`: a horizontal separator bar (the NDK's naming).
    SBarVert = t::BVS_SBAR_VERT as u8,
    /// `BVS_BOX`: a thin black border.
    Box = t::BVS_BOX as u8,
}

/// The list a chooser, clicktab or listbrowser gadget shows: what
/// [`Object::labels`] lends and [`Object::take_labels`] gives back.
pub enum Labels<'a> {
    /// The `CHOOSER_Labels` of a chooser.gadget.
    Chooser(crate::chooser::List<'a>),
    /// The `CLICKTAB_Labels` of a clicktab.gadget.
    ClickTab(crate::clicktab::List<'a>),
    /// The `LISTBROWSER_Labels` of a listbrowser.gadget.
    ListBrowser(crate::listbrowser::List<'a>),
}

impl Labels<'_> {
    /// The list header and the number of nodes.
    fn parts(&self) -> (NonNull<t::List>, usize, u32) {
        match self {
            Labels::Chooser(list) => (list.as_raw(), list.len(), list.info()),
            Labels::ClickTab(list) => (list.as_raw(), list.len(), list.info()),
            Labels::ListBrowser(list) => (list.as_raw(), list.len(), list.info()),
        }
    }

    /// The tag a gadget is given the list with.
    fn tag(&self) -> t::Tag {
        match self {
            Labels::Chooser(_) => t::CHOOSER_Labels,
            Labels::ClickTab(_) => t::CLICKTAB_Labels,
            Labels::ListBrowser(_) => t::LISTBROWSER_Labels,
        }
    }
}

/// [`ObjectTag::flags`]: only when the object is made.
const AT_NEW: u8 = 1;
/// [`ObjectTag::flags`]: for a window.class object, only while its window is closed.
const WHEN_CLOSED: u8 = 2;
/// [`ObjectTag::flags`]: a `CHILD_` tag, which follows the child it is for.
const OF_CHILD: u8 = 4;
/// [`ObjectTag::flags`]: adds the object it carries to a layout or page.
const ADDS: u8 = 8;

/// What a tag carries besides its data word.
enum Carried<'a, 'c> {
    /// Nothing: the data word is the value.
    Value,
    /// A text, copied here. With `kept` the object keeps the pointer and the
    /// copy lives as long as the object; without, the class copies the text
    /// during the call.
    Text { text: &'c CStr, kept: bool },
    /// The four words of `WA_Zoom`, copied and kept.
    Zoom([t::WORD; 4]),
    /// An object the receiver owns from here on.
    Child(Object<'a>),
    /// A label list the gadget owns from here on.
    Labels(Labels<'a>),
    /// Column information the gadget owns from here on.
    Columns(crate::listbrowser::ColumnInfo<'a>),
    /// A message port the window object owns from here on.
    Port(crate::exec::MsgPort<'a>),
}

/// One attribute of a BOOPSI object, for [`Library::NewObjectA`],
/// [`Library::SetAttrsA`] and [`Library::SetGadgetAttrsA`]. Each constructor
/// is the tag of the same name in the NDK headers, with a value that cannot
/// be wrong for it, and knows the classes that take it: a list with a tag
/// for another class than the object's is refused whole, before the object
/// sees it. The tags that take hooks, images, bitmaps, fonts and other
/// pointers are left to [`ObjectTag::raw`].
///
/// A tag that carries an [`Object`], a label list, column information or a
/// message port moves it into the object the tag is given to, which owns it
/// from then on. `'a` is the borrow of the libraries, screens and other
/// things the object keeps using; `'c` that of texts, which are copied.
pub struct ObjectTag<'a, 'c> {
    tag: t::Tag,
    data: u32,
    /// The classes that take the tag, as bits of [`class`].
    classes: u32,
    flags: u8,
    carried: Carried<'a, 'c>,
}

impl<'a, 'c> ObjectTag<'a, 'c> {
    fn new(tag: t::Tag, data: u32, classes: u32, flags: u8) -> Self { Self { tag, data, classes, flags, carried: Carried::Value } }

    fn text(tag: t::Tag, text: &'c CStr, classes: u32, flags: u8, kept: bool) -> Self { Self { carried: Carried::Text { text, kept }, ..Self::new(tag, 0, classes, flags) } }

    fn child(tag: t::Tag, object: Object<'a>, classes: u32, flags: u8) -> Self { Self { carried: Carried::Child(object), ..Self::new(tag, 0, classes, flags) } }

    /// Any tag with any data, for what the typed constructors leave out.
    ///
    /// # Safety
    /// `data` must be what the class of the object the tag is given to
    /// documents for `tag`, and what it points to must stay valid for as
    /// long as that class keeps it. The tag must not make the object own or
    /// disown another object (see [`Object::adopt`]), and must not give a
    /// window.class object a menu strip, a shared port or a hook.
    pub unsafe fn raw(tag: t::Tag, data: u32) -> Self { Self::new(tag, data, !0, 0) }

    /// A `WA_` tag for a window.class object, with the values and checks of
    /// [`Library::OpenWindowTagList`]. The object keeps copies of the texts
    /// and the zoom box, which it reads each time its window opens.
    /// window.class sets the position, the inner size and the title at any
    /// time and the rest only while the window is closed (so says its
    /// Autodoc); a list that would change the rest of an open window is
    /// refused. `WA_DetailPen` and `WA_BlockPen` are refused: what Intuition
    /// does with a pen the screen has no colour for is not documented, and
    /// the screen is not known before the window opens.
    ///
    /// The Autodoc lists the `WA_` tags window.class supports. One it does
    /// not list either reaches `OpenWindowTagList` unchanged or is ignored;
    /// its value is valid either way.
    pub fn WA(tag: WindowTag<'a, 'c>) -> Self {
        let (id, data) = (tag.0.ti_Tag, tag.0.ti_Data);
        let any_time = matches!(id, t::WA_Left | t::WA_Top | t::WA_Width | t::WA_Height | t::WA_InnerWidth | t::WA_InnerHeight | t::WA_Title);
        let classes = if matches!(id, t::WA_DetailPen | t::WA_BlockPen) { 0 } else { class(ClassKind::Window) };
        let mut made = Self::new(id, data, classes, if any_time { 0 } else { WHEN_CLOSED });
        // SAFETY: only `WindowTag::Title`, `ScreenTitle` and `PubScreenName`
        // make these tags, from a string borrowed for `'c`; only
        // `WindowTag::Zoom` makes that tag, from four words borrowed for `'c`.
        unsafe {
            match id {
                t::WA_Title | t::WA_ScreenTitle | t::WA_PubScreenName => made.carried = Carried::Text { text: CStr::from_ptr(data as *const core::ffi::c_char), kept: true },
                t::WA_Zoom => made.carried = Carried::Zoom(*(data as *const [t::WORD; 4])),
                _ => {}
            }
        }
        made
    }

    /// `WINDOW_Layout`: the layout.gadget object that fills the window. The
    /// window object owns it and disposes of it with itself. Only when the
    /// window object is made.
    pub fn WINDOW_Layout(layout: Object<'a>) -> Self { Self::child(t::WINDOW_Layout, layout, class(ClassKind::Window), AT_NEW) }

    /// `WINDOW_AppPort`: the port for the window's messages from Workbench,
    /// which gives it an iconify gadget's use and `WM_ICONIFY`. The window
    /// object owns the port, replies what is left at it when it goes, and
    /// deletes it; [`Object::app_port`] lends it, for its signal. Only when
    /// the window object is made.
    pub fn WINDOW_AppPort(port: crate::exec::MsgPort<'a>) -> Self { Self { carried: Carried::Port(port), ..Self::new(t::WINDOW_AppPort, 0, class(ClassKind::Window), AT_NEW) } }

    /// `WINDOW_Position`: where the window opens. Only while it is closed.
    pub fn WINDOW_Position(position: Position) -> Self { Self::new(t::WINDOW_Position, position as u32, class(ClassKind::Window), WHEN_CLOSED) }

    /// `WINDOW_IconTitle`: the title of the icon of the iconified window; the object keeps a copy.
    pub fn WINDOW_IconTitle(title: &'c CStr) -> Self { Self::text(t::WINDOW_IconTitle, title, class(ClassKind::Window), WHEN_CLOSED, true) }

    /// `LAYOUT_AddChild`: a gadget object added at the end of the group,
    /// which owns it and disposes of it with itself. The `CHILD_` tags that
    /// follow are for this child. Any ReAction gadget, a group included.
    ///
    /// In [`Library::NewObjectA`], or for layout.gadget V47 and later in
    /// [`Library::SetGadgetAttrsA`]: the Autodoc says setting it was not
    /// supported before, and must go through `SetGadgetAttrs`. Follow a set
    /// on an open window with `WM_RETHINK`.
    pub fn LAYOUT_AddChild(gadget: Object<'a>) -> Self { Self::child(t::LAYOUT_AddChild, gadget, class(ClassKind::Layout), ADDS) }

    /// `LAYOUT_AddImage`: as [`ObjectTag::LAYOUT_AddChild`], for a label.image or bevel.image object.
    pub fn LAYOUT_AddImage(image: Object<'a>) -> Self { Self::child(t::LAYOUT_AddImage, image, class(ClassKind::Layout), ADDS) }

    /// `CHILD_Label`: a label.image object shown beside the child added
    /// just before; the group owns it.
    pub fn CHILD_Label(label: Object<'a>) -> Self { Self::child(t::CHILD_Label, label, class(ClassKind::Layout), OF_CHILD) }

    /// `PAGE_Add`: a gadget object, usually a group, added as the next page
    /// of a page object, which owns it. Only when the page object is made.
    pub fn PAGE_Add(page: Object<'a>) -> Self { Self::child(t::PAGE_Add, page, class(ClassKind::Page), ADDS | AT_NEW) }

    /// `LAYOUT_Orientation`: side by side or one above the other.
    pub fn LAYOUT_Orientation(orientation: Orientation) -> Self {
        Self::new(t::LAYOUT_Orientation, if orientation == Orientation::Horizontal { t::LAYOUT_ORIENT_HORIZ } else { t::LAYOUT_ORIENT_VERT }, class(ClassKind::Layout), 0)
    }

    /// `LAYOUT_BevelStyle`: the bevel drawn around the group.
    pub fn LAYOUT_BevelStyle(style: Bevel) -> Self { Self::new(t::LAYOUT_BevelStyle, style as u32, class(ClassKind::Layout), 0) }

    /// `SLIDER_Orientation`: the direction the knob moves in.
    pub fn SLIDER_Orientation(orientation: Orientation) -> Self { Self::new(t::SLIDER_Orientation, orientation.freedom(), class(ClassKind::Slider), 0) }

    /// `SCROLLER_Orientation`: the direction the knob moves in.
    pub fn SCROLLER_Orientation(orientation: Orientation) -> Self { Self::new(t::SCROLLER_Orientation, orientation.freedom(), class(ClassKind::Scroller), 0) }

    /// `SPACE_BevelStyle`: the bevel the gadget draws around its area. The
    /// header calls it broken before space.gadget 45.1: refused before V46,
    /// since a version alone does not tell 45.0 from 45.1.
    pub fn SPACE_BevelStyle(style: Bevel) -> Self { Self::new(t::SPACE_BevelStyle, style as u32, class(ClassKind::Space), 0) }

    /// `BEVEL_Style`: the bevel a bevel.image draws.
    pub fn BEVEL_Style(style: Bevel) -> Self { Self::new(t::BEVEL_Style, style as u32, class(ClassKind::Bevel), 0) }

    /// `GA_Text`: the gadget's label. The object keeps a copy.
    pub fn GA_Text(text: &'c CStr) -> Self { Self::text(t::GA_Text, text, GADGETS, 0, true) }

    /// `LABEL_Text`: the text of a label.image. The object keeps a copy. Only when it is made.
    pub fn LABEL_Text(text: &'c CStr) -> Self { Self::text(t::LABEL_Text, text, class(ClassKind::Label), AT_NEW, true) }

    /// `STRINGA_TextVal`: the text of a string.gadget, which copies it into
    /// its buffer. A text longer than the gadget's `STRINGA_MaxChars` less
    /// one is cut to that here.
    pub fn STRINGA_TextVal(text: &'c CStr) -> Self { Self::text(t::STRINGA_TextVal, text, class(ClassKind::String), 0, false) }

    /// `GETFILE_TitleText`: the title of the file requester. The object keeps a copy.
    pub fn GETFILE_TitleText(text: &'c CStr) -> Self { Self::text(t::GETFILE_TitleText, text, class(ClassKind::GetFile), 0, true) }

    /// `GETFILE_FullFile`: the whole file name, drawer included. The object keeps a copy.
    pub fn GETFILE_FullFile(name: &'c CStr) -> Self { Self::text(t::GETFILE_FullFile, name, class(ClassKind::GetFile), 0, true) }

    /// `GETFILE_File`: the file's name without its drawer. The object keeps a copy.
    pub fn GETFILE_File(name: &'c CStr) -> Self { Self::text(t::GETFILE_File, name, class(ClassKind::GetFile), 0, true) }

    /// `GETFILE_Drawer`: the drawer. The object keeps a copy.
    pub fn GETFILE_Drawer(name: &'c CStr) -> Self { Self::text(t::GETFILE_Drawer, name, class(ClassKind::GetFile), 0, true) }

    /// `CHOOSER_Labels`: the list of choices, which the gadget owns from
    /// here on. A list the gadget had before is detached first
    /// (`CHOOSER_Labels` set to `~0`, as the Autodoc asks) and freed
    /// afterwards, and the gadget's choice goes back to the first (for a
    /// listbrowser, to no row) unless the same list of tags sets it.
    pub fn CHOOSER_Labels(labels: crate::chooser::List<'a>) -> Self { Self { carried: Carried::Labels(Labels::Chooser(labels)), ..Self::new(t::CHOOSER_Labels, 0, class(ClassKind::Chooser), 0) } }

    /// `CLICKTAB_Labels`: the list of tabs; see [`ObjectTag::CHOOSER_Labels`].
    pub fn CLICKTAB_Labels(labels: crate::clicktab::List<'a>) -> Self { Self { carried: Carried::Labels(Labels::ClickTab(labels)), ..Self::new(t::CLICKTAB_Labels, 0, class(ClassKind::ClickTab), 0) } }

    /// `LISTBROWSER_Labels`: the list of rows; see
    /// [`ObjectTag::CHOOSER_Labels`]. Refused if its rows have fewer
    /// columns than the gadget's column information.
    pub fn LISTBROWSER_Labels(labels: crate::listbrowser::List<'a>) -> Self { Self { carried: Carried::Labels(Labels::ListBrowser(labels)), ..Self::new(t::LISTBROWSER_Labels, 0, class(ClassKind::ListBrowser), 0) } }

    /// `LISTBROWSER_ColumnInfo`: the columns, which the gadget owns from
    /// here on. Only when the gadget is made.
    pub fn LISTBROWSER_ColumnInfo(info: crate::listbrowser::ColumnInfo<'a>) -> Self { Self { carried: Carried::Columns(info), ..Self::new(t::LISTBROWSER_ColumnInfo, 0, class(ClassKind::ListBrowser), AT_NEW) } }

    /// `LISTBROWSER_Selected`: the selected row, by its position in the
    /// list; `None` for no row (the NDK's -1). Refused past the end of the list.
    pub fn LISTBROWSER_Selected(row: Option<t::UWORD>) -> Self { Self::new(t::LISTBROWSER_Selected, row.map_or(!0, u32::from), class(ClassKind::ListBrowser), 0) }
}

/// Defines the constructors of tags whose data is one value of a type that
/// cannot name memory: each is named as its tag and takes the classes that
/// take the tag and its flags.
macro_rules! object_tags {
    ($($(#[$doc:meta])* $name:ident($value:ty) = $classes:expr, $flags:expr;)*) => {
        impl ObjectTag<'_, '_> {$(
            $(#[$doc])*
            pub fn $name(value: $value) -> Self { Self::new(t::$name, value as u32, $classes, $flags) }
        )*}
    };
}

object_tags! {
    /// `GA_ID`: the number that says which gadget an event is from.
    GA_ID(u16) = GADGETS, 0;
    /// `GA_RelVerify`: report the gadget when it is released.
    GA_RelVerify(bool) = GADGETS, 0;
    /// `GA_Disabled`: the gadget is ghosted and takes no input.
    GA_Disabled(bool) = GADGETS, 0;
    /// `GA_Selected`: the gadget is selected; the state of a checkbox.
    GA_Selected(bool) = GADGETS, 0;
    /// `GA_TabCycle`: the Tab key moves to and from this gadget.
    GA_TabCycle(bool) = GADGETS, 0;
    /// `GA_ReadOnly`: the gadget shows its value and takes no input.
    GA_ReadOnly(bool) = GADGETS, 0;
    /// `WINDOW_IconifyGadget`: an iconify gadget in the title bar. Only while the window is closed.
    WINDOW_IconifyGadget(bool) = class(ClassKind::Window), WHEN_CLOSED;
    /// `WINDOW_LockWidth`: the user cannot change the window's width. Only while it is closed.
    WINDOW_LockWidth(bool) = class(ClassKind::Window), WHEN_CLOSED;
    /// `WINDOW_LockHeight`: the user cannot change the window's height. Only while it is closed.
    WINDOW_LockHeight(bool) = class(ClassKind::Window), WHEN_CLOSED;
    /// `LAYOUT_SpaceInner`: space between the children.
    LAYOUT_SpaceInner(bool) = class(ClassKind::Layout), 0;
    /// `LAYOUT_SpaceOuter`: space around the group.
    LAYOUT_SpaceOuter(bool) = class(ClassKind::Layout), 0;
    /// `LAYOUT_DeferLayout`: the window's task lays the group out, not the input task.
    LAYOUT_DeferLayout(bool) = class(ClassKind::Layout), 0;
    /// `CHILD_WeightedWidth`: the child's share of spare width, 0 for its minimum; 100 when not given.
    CHILD_WeightedWidth(u16) = class(ClassKind::Layout), OF_CHILD;
    /// `CHILD_WeightedHeight`: the child's share of spare height.
    CHILD_WeightedHeight(u16) = class(ClassKind::Layout), OF_CHILD;
    /// `CHILD_MinWidth`: the child's least width in pixels.
    CHILD_MinWidth(u16) = class(ClassKind::Layout), OF_CHILD;
    /// `CHILD_MinHeight`: the child's least height in pixels.
    CHILD_MinHeight(u16) = class(ClassKind::Layout), OF_CHILD;
    /// `CHILD_NominalSize`: ask the child for its nominal size, not its minimum.
    CHILD_NominalSize(bool) = class(ClassKind::Layout), OF_CHILD;
    /// `PAGE_Current`: the page shown, counted from 0. Refused past the pages the object was made with.
    PAGE_Current(u16) = class(ClassKind::Page), 0;
    /// `INTEGER_Number`: the number. The class brings it into the range of
    /// `INTEGER_Minimum` and `INTEGER_Maximum`. Like those, refused if it
    /// has more characters, sign included, than the gadget's `INTEGER_MaxChars`.
    INTEGER_Number(i32) = class(ClassKind::Integer), 0;
    /// `INTEGER_Minimum`: the least number.
    INTEGER_Minimum(i32) = class(ClassKind::Integer), 0;
    /// `INTEGER_Maximum`: the greatest number.
    INTEGER_Maximum(i32) = class(ClassKind::Integer), 0;
    /// `INTEGER_MaxChars`: the most characters of the number, sign included:
    /// 1 to 11, 10 when not given. Only when the gadget is made.
    INTEGER_MaxChars(u8) = class(ClassKind::Integer), AT_NEW;
    /// `INTEGER_Arrows`: buttons that step the number.
    INTEGER_Arrows(bool) = class(ClassKind::Integer), 0;
    /// `STRINGA_MaxChars`: the most characters of the text, its NUL
    /// included: 2 to 128 (`SG_DEFAULTMAXCHARS`, the size of the gadget's
    /// own buffers; more needs buffers given with raw tags). 128 when not
    /// given. Only when the gadget is made.
    STRINGA_MaxChars(u8) = class(ClassKind::String), AT_NEW;
    /// `SLIDER_Level`: the level.
    SLIDER_Level(i16) = class(ClassKind::Slider), 0;
    /// `SLIDER_Min`: the least level.
    SLIDER_Min(i16) = class(ClassKind::Slider), 0;
    /// `SLIDER_Max`: the greatest level.
    SLIDER_Max(i16) = class(ClassKind::Slider), 0;
    /// `SCROLLER_Top`: the first visible unit.
    SCROLLER_Top(i16) = class(ClassKind::Scroller), 0;
    /// `SCROLLER_Visible`: how many units are visible.
    SCROLLER_Visible(i16) = class(ClassKind::Scroller), 0;
    /// `SCROLLER_Total`: how many units there are.
    SCROLLER_Total(i16) = class(ClassKind::Scroller), 0;
    /// `SPACE_MinWidth`: the least width of the area.
    SPACE_MinWidth(u16) = class(ClassKind::Space), 0;
    /// `SPACE_MinHeight`: the least height of the area.
    SPACE_MinHeight(u16) = class(ClassKind::Space), 0;
    /// `SPACE_Transparent`: the gadget does not erase its area before it redraws.
    SPACE_Transparent(bool) = class(ClassKind::Space), 0;
    /// `GETFILE_DoSaveMode`: the requester asks for a file to save to.
    GETFILE_DoSaveMode(bool) = class(ClassKind::GetFile), 0;
    /// `GETFILE_DrawersOnly`: the requester asks for a drawer.
    GETFILE_DrawersOnly(bool) = class(ClassKind::GetFile), 0;
    /// `GETFILE_ReadOnly`: the name is shown, not edited in the gadget. Only when the gadget is made.
    GETFILE_ReadOnly(bool) = class(ClassKind::GetFile), AT_NEW;
    /// `CHOOSER_PopUp`: a pop-up menu that shows the choice made. Only when the gadget is made.
    CHOOSER_PopUp(bool) = class(ClassKind::Chooser), AT_NEW;
    /// `CHOOSER_DropDown`: a drop-down menu under a title. Only when the gadget is made.
    CHOOSER_DropDown(bool) = class(ClassKind::Chooser), AT_NEW;
    /// `CHOOSER_Selected`: the choice, by its position in the list. Refused past the end of the list.
    CHOOSER_Selected(u16) = class(ClassKind::Chooser), 0;
    /// `CLICKTAB_Current`: the current tab. The headers call it both a
    /// position and a tab's number, so it is refused unless it is 0 or the
    /// tabs are numbered by position and the list has one of this number.
    CLICKTAB_Current(u16) = class(ClassKind::ClickTab), 0;
    /// `LISTBROWSER_Top`: the first visible row. Refused past the end of the list.
    LISTBROWSER_Top(u16) = class(ClassKind::ListBrowser), 0;
    /// `LISTBROWSER_MakeVisible`: a row to scroll into view. Refused past the end of the list.
    LISTBROWSER_MakeVisible(u16) = class(ClassKind::ListBrowser), 0;
    /// `LISTBROWSER_ShowSelected`: the selected row stays highlighted.
    LISTBROWSER_ShowSelected(bool) = class(ClassKind::ListBrowser), 0;
    /// `LISTBROWSER_MultiSelect`: several rows can be selected.
    LISTBROWSER_MultiSelect(bool) = class(ClassKind::ListBrowser), AT_NEW;
    /// `LISTBROWSER_ColumnTitles`: the columns have titles. Refused unless
    /// the gadget has column information with a title for every column.
    LISTBROWSER_ColumnTitles(bool) = class(ClassKind::ListBrowser), 0;
    /// `LISTBROWSER_TitleClickable`: a click on a title is reported
    /// (`LBRE_TITLECLICK`). Refused like [`ObjectTag::LISTBROWSER_ColumnTitles`].
    LISTBROWSER_TitleClickable(bool) = class(ClassKind::ListBrowser), 0;
    /// `LISTBROWSER_SortColumn`: the column the list is sorted by. Refused
    /// for a column the gadget's column information does not have.
    LISTBROWSER_SortColumn(u16) = class(ClassKind::ListBrowser), 0;
    /// `LISTBROWSER_MinVisible`: the least number of rows the gadget shows.
    LISTBROWSER_MinVisible(u16) = class(ClassKind::ListBrowser), 0;
}

/// A number an object can be asked for, for [`Library::GetAttr`]: each is
/// the attribute of the same name, with the classes that have it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Attr(t::Tag, u32);

/// Defines the attributes of [`Attr`] and the two types like it.
macro_rules! attrs {
    ($type:ident: $($(#[$doc:meta])* $name:ident = $classes:expr;)*) => {
        #[allow(non_upper_case_globals)]
        impl $type {$(
            $(#[$doc])*
            pub const $name: $type = $type(t::$name, $classes);
        )*}
    };
}

attrs! { Attr:
    /// The signals to `Wait` for before `WM_HANDLEINPUT`. Observed with
    /// window.class 47: the window's signal while it is open, and always
    /// that of the port given with `WINDOW_AppPort`.
    WINDOW_SigMask = class(ClassKind::Window);
    /// The window's left edge, also while it is closed.
    WA_Left = class(ClassKind::Window);
    /// The window's top edge.
    WA_Top = class(ClassKind::Window);
    /// The window's inner width.
    WA_InnerWidth = class(ClassKind::Window);
    /// The window's inner height.
    WA_InnerHeight = class(ClassKind::Window);
    /// Nonzero when the gadget is selected: the state of a checkbox.
    GA_Selected = GADGETS;
    /// Nonzero when the gadget is disabled.
    GA_Disabled = GADGETS;
    /// The gadget's number.
    GA_ID = GADGETS;
    /// The page shown.
    PAGE_Current = class(ClassKind::Page);
    /// The number, as a signed longword.
    INTEGER_Number = class(ClassKind::Integer);
    /// The level, as a signed word in a longword.
    SLIDER_Level = class(ClassKind::Slider);
    /// The first visible unit.
    SCROLLER_Top = class(ClassKind::Scroller);
    /// The position of the choice in the list.
    CHOOSER_Selected = class(ClassKind::Chooser);
    /// The current tab.
    CLICKTAB_Current = class(ClassKind::ClickTab);
    /// The position of the selected row, `!0` for none.
    LISTBROWSER_Selected = class(ClassKind::ListBrowser);
    /// The first visible row.
    LISTBROWSER_Top = class(ClassKind::ListBrowser);
    /// How many rows are selected.
    LISTBROWSER_NumSelected = class(ClassKind::ListBrowser);
    /// What the gadget last reported, `LBRE_` flags.
    LISTBROWSER_RelEvent = class(ClassKind::ListBrowser);
    /// The column of the last report.
    LISTBROWSER_RelColumn = class(ClassKind::ListBrowser);
    /// The column the list is sorted by.
    LISTBROWSER_SortColumn = class(ClassKind::ListBrowser);
}

/// A text an object can be asked for, for [`Object::GetAttrString`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct StringAttr(t::Tag, u32);

attrs! { StringAttr:
    /// What a string.gadget holds.
    STRINGA_TextVal = class(ClassKind::String);
    /// The whole file name of a getfile.gadget.
    GETFILE_FullFile = class(ClassKind::GetFile);
    /// The file's name without its drawer.
    GETFILE_File = class(ClassKind::GetFile);
    /// The drawer.
    GETFILE_Drawer = class(ClassKind::GetFile);
}

/// A box an object can be asked for, for [`Object::GetAttrBox`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct BoxAttr(t::Tag, u32);

attrs! { BoxAttr:
    /// The area of a space.gadget the program draws in, relative to its window.
    SPACE_AreaBox = class(ClassKind::Space);
}

/// A method with its arguments, for [`Object::DoMethodA`] and the V39
/// handle's `DoGadgetMethodA`: the message structure of the same name in
/// the NDK headers, built for the call. `WM_OPEN` and `WM_HANDLEINPUT`,
/// whose results are not plain numbers, are [`Object::WM_OPEN`] and
/// [`Object::WM_HANDLEINPUT`]. `LM_ADDCHILD` and the other `LM_` methods of
/// `gadgets/layout.h` are marked as AmigaOS 4 only there; AmigaOS 3.2 adds
/// a child with [`ObjectTag::LAYOUT_AddChild`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[allow(non_camel_case_types)]
pub enum Method {
    /// window.class: closes the window and keeps the gadgets. The object's
    /// [`Object::window`] is gone first, with the menu strip attached through it.
    WM_CLOSE,
    /// window.class: closes the window and shows an icon on the Workbench
    /// for it. Needs `WINDOW_AppPort`, refused without. [`Object::WM_OPEN`]
    /// brings the window back. The menu strip is cleared first, as for
    /// `WM_CLOSE`, also when the class then leaves the window open: observed
    /// with window.class 47, the result is 0 and the window stays where
    /// Workbench is not running.
    WM_ICONIFY,
    /// window.class: lays the open window out again, as after a child was added.
    WM_RETHINK,
    /// listbrowser.gadget (V42 of it): sorts the attached list by a column,
    /// `LBMSORT_REVERSE` with `reverse`, comparing texts. Refused for a
    /// column the gadget's column information does not have. Only through
    /// the V39 handle's `DoGadgetMethodA`, which gives the gadget what it
    /// needs to redraw; [`Object::DoMethodA`] refuses it.
    LBM_SORT {
        /// `lbs_Column`: the column to sort by.
        lbs_Column: u16,
        /// `lbs_Direction`: `LBMSORT_REVERSE` when true, `LBMSORT_FORWARD` otherwise.
        reverse: bool,
    },
    /// getfile.gadget: shows its file requester over the object's open
    /// window and waits for the user. The result is 1 when a file was
    /// chosen. Refused while the window is closed, and for a plain task.
    GFILE_REQUEST,
}

/// The next [`Record::serial`].
// ponytail: wraps after 2^32 objects; a wider counter if a program ever makes that many
static OBJECT_SERIAL: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(1);

/// What an [`Object`] keeps for itself and for each object it owns.
struct Record<'a> {
    next: *mut Record<'a>,
    object: *mut core::ffi::c_void,
    /// A number no other record has, so that a handle is not taken for a
    /// later object at the same address.
    serial: u32,
    kind: ClassKind,
    /// The version of the class library, zero when not known.
    version: u16,
    /// `STRINGA_MaxChars` or `INTEGER_MaxChars`; for a page, its number of pages.
    limit: u16,
    /// The copies of texts and the zoom box the object points to.
    texts: *mut Kept,
    labels: Option<Labels<'a>>,
    columns: Option<crate::listbrowser::ColumnInfo<'a>>,
    port: Option<crate::exec::MsgPort<'a>>,
}

impl<'a> Record<'a> {
    /// A record for an object of this class that is not made yet. NULL without memory.
    fn new(kind: ClassKind, version: u16) -> *mut Self {
        // SAFETY: AllocVec takes any size and these requirements.
        let record = unsafe { crate::exec::AllocVec(crate::exec_base(), core::mem::size_of::<Self>() as t::ULONG, t::MEMF_PUBLIC) }.cast::<Self>();
        if !record.is_null() {
            let limit = match kind {
                ClassKind::String => t::SG_DEFAULTMAXCHARS as u16,
                ClassKind::Integer => 10,
                _ => 0,
            };
            let serial = OBJECT_SERIAL.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
            // SAFETY: the block is new and large enough.
            unsafe { record.write(Self { next: core::ptr::null_mut(), object: core::ptr::null_mut(), serial, kind, version, limit, texts: core::ptr::null_mut(), labels: None, columns: None, port: None }) };
        }
        record
    }

    /// Frees a record and what it owns.
    ///
    /// # Safety
    /// The record must be from [`Record::new`], freed once, and its object
    /// must be disposed of or never made: nothing reads what it owns any more.
    unsafe fn free(record: *mut Self) {
        // SAFETY: the caller's. The port's messages are Workbench's, sent
        // for the app window or icon the disposed object has removed: each
        // is replied before the port's guard deletes the port.
        unsafe {
            if let Some(port) = &(*record).port {
                loop {
                    let message = crate::exec::GetMsg(crate::exec_base(), port.as_raw().as_ptr());
                    if message.is_null() {
                        break;
                    }
                    crate::exec::ReplyMsg(crate::exec_base(), message);
                }
            }
            let texts = (*record).texts;
            core::ptr::drop_in_place(record);
            Kept::free(texts);
            crate::exec::FreeVec(crate::exec_base(), record.cast());
        }
    }

    /// Frees a record of an object whose owner was forgotten, leaving the
    /// label list, column information and port it holds to their own
    /// tracking: each is listed by [`crate::exit`] on its own and, made
    /// before the object, goes after it; the library handle it borrowed may
    /// already be gone, so it is not dropped here.
    ///
    /// # Safety
    /// As for [`Record::free`].
    unsafe fn free_forgotten(record: *mut Self) {
        // SAFETY: the caller's; each owner is read once and not dropped.
        unsafe {
            core::mem::forget(core::ptr::read(&(*record).labels));
            core::mem::forget(core::ptr::read(&(*record).columns));
            core::mem::forget(core::ptr::read(&(*record).port));
            Kept::free((*record).texts);
            crate::exec::FreeVec(crate::exec_base(), record.cast());
        }
    }
}

/// An object of an [`Object`]: itself, or one it owns. A copyable handle
/// that does not keep the object alive: the methods that take it with its
/// `Object` check that it names one of that `Object`'s objects, and refuse
/// it otherwise, as they do once the object is disposed of.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Handle {
    object: NonNull<core::ffi::c_void>,
    serial: u32,
    kind: ClassKind,
}

impl Handle {
    /// The object, for raw vector calls. It belongs to the [`Object`] that owns it.
    pub fn as_raw(&self) -> NonNull<core::ffi::c_void> { self.object }

    /// The class the object was made of.
    pub fn kind(&self) -> ClassKind { self.kind }
}

/// A BOOPSI object from [`Library::NewObjectA`], disposed of when dropped
/// (`DisposeObject`), with every object it owns. It can only be used by the
/// task that made it.
///
/// An object given to another with a tag such as
/// [`ObjectTag::LAYOUT_AddChild`] or [`ObjectTag::WINDOW_Layout`] moves into
/// it: the receiver disposes of it, so it can be neither disposed of twice
/// nor forgotten. Take its [`Object::handle`] first; the handle stays good,
/// with the `Object` at the top, for setting and reading its attributes.
///
/// The object also owns what its objects were given: copies of texts, label
/// lists, column information and an app port, all freed after the objects.
/// A window.class object owns the guard of its open window as well.
///
/// What the objects borrow must outlive the `Object`: open the libraries
/// and get the screen first.
///
/// The object is disposed of when the value is dropped, or when the program
/// ends if it is forgotten (see [`crate::exit`]), and when the Intuition
/// handle is dropped while it is forgotten. The label lists, column
/// information and port of a forgotten object are then left to their own
/// tracking, which gives them back after it.
pub struct Object<'a> {
    intuition: &'a Library,
    /// The object's own record, followed by those of the objects it owns.
    records: NonNull<Record<'a>>,
    /// The window of a window.class object, while it is open; its state is
    /// listed as made from the object's, so it goes first.
    window: Option<Window<'a>>,
    held: crate::exit::Tracked<HeldObject>,
}

/// An object to dispose of, listed by [`crate::exit`].
struct HeldObject {
    intuition: Base,
    /// The records, as in [`Object`]. Their lifetime is erased: what they
    /// borrow is only dropped when the owner was, while it was still borrowed.
    records: *mut Record<'static>,
    /// The owner was dropped, so what the records own is alive and goes with them.
    dropped: bool,
}

impl Drop for HeldObject {
    fn drop(&mut self) {
        // SAFETY: the object is alive, this state's, owned by no other
        // object and in no gadget list of the program's making; disposing
        // of it closes its window, whose guard went first, and disposes of
        // the objects it owns. Only then is what they pointed to freed.
        unsafe {
            let mut record = self.records;
            DisposeObject(self.intuition, (*record).object);
            while !record.is_null() {
                let next = (*record).next;
                if self.dropped {
                    Record::free(record);
                } else {
                    Record::free_forgotten(record);
                }
                record = next;
            }
        }
    }
}

impl<'a> Object<'a> {
    /// Lists a made object with its record. `None`, with the object
    /// disposed of and the record freed, without memory to list it.
    ///
    /// # Safety
    /// The record's object must be made and this task's, owned by nothing
    /// else, and the result must not outlive `intuition`.
    unsafe fn held(intuition: &'a Library, records: NonNull<Record<'a>>) -> Option<Self> {
        let state = HeldObject { intuition: intuition.as_raw(), records: records.as_ptr().cast(), dropped: true };
        // SAFETY: the caller's.
        let mut held = unsafe { crate::exit::Tracked::with_parent(state, intuition.parent()) }.ok()?;
        held.dropped = false;
        Some(Self { intuition, records, window: None, held })
    }

    /// Takes an object obtained elsewhere, which this value then owns.
    /// `None` without memory, with the object not disposed of.
    ///
    /// # Safety
    /// `object` must be a BOOPSI object of a class of `kind` that this task
    /// made, that no other object owns and nothing else disposes of, in no
    /// window's or requester's gadget list, with no window open, and its
    /// class and everything it points to must stay valid for `'a`.
    pub unsafe fn from_raw(intuition: &'a Library, object: NonNull<core::ffi::c_void>, kind: ClassKind) -> Option<Self> {
        let node = crate::exit::Reserved::new()?;
        let records = NonNull::new(Record::new(kind, 0))?;
        // SAFETY: the record is new.
        unsafe { (*records.as_ptr()).object = object.as_ptr() };
        let state = HeldObject { intuition: intuition.as_raw(), records: records.as_ptr().cast(), dropped: false };
        // SAFETY: the guard borrows the handle, so it cannot outlive it.
        let held = unsafe { node.list(state, intuition.parent()) };
        Some(Self { intuition, records, window: None, held })
    }

    /// The object, for raw vector calls.
    pub fn as_raw(&self) -> NonNull<core::ffi::c_void> { self.handle().object }

    /// Gives up the object without disposing of it. What it was given
    /// through this value is never freed, so the object stays valid; a
    /// window it has open stays open.
    ///
    /// # Safety
    /// Something must dispose of it: nothing does at exit.
    pub unsafe fn into_raw(self) -> NonNull<core::ffi::c_void> {
        let object = self.as_raw();
        let mut this = core::mem::ManuallyDrop::new(self);
        // The window's guard gives the window back as it found it.
        this.window = None;
        // SAFETY: the field is read once, and the value is not dropped.
        core::mem::forget(unsafe { core::ptr::read(&this.held) }.into_inner());
        object
    }

    /// The handle of the object itself.
    pub fn handle(&self) -> Handle {
        // SAFETY: the first record is the object's own, alive with the value.
        let record = unsafe { self.records.as_ref() };
        // SAFETY: a record of a made object has its address.
        Handle { object: unsafe { NonNull::new_unchecked(record.object) }, serial: record.serial, kind: record.kind }
    }

    /// The class the object was made of.
    pub fn kind(&self) -> ClassKind { self.handle().kind }

    /// The record of a handle, if it names one of this value's objects.
    // ponytail: walks the records; a table if a window ever has thousands of objects
    fn find(&self, member: Handle) -> Option<NonNull<Record<'a>>> {
        let mut record = self.records.as_ptr();
        // SAFETY: the records are the value's own, linked until it is dropped.
        unsafe {
            while !record.is_null() && ((*record).object != member.object.as_ptr() || (*record).serial != member.serial) {
                record = (*record).next;
            }
        }
        NonNull::new(record)
    }

    /// Makes this value the owner of `child` and of all `child` owns,
    /// keeping its handles good: what the tags that carry an object do.
    ///
    /// # Safety
    /// One of this value's objects must own `child` in BOOPSI's sense: it
    /// disposes of `child` when it is disposed of itself, as after a raw
    /// tag or method gave it the object.
    pub unsafe fn adopt(&mut self, child: Object<'a>) {
        let mut child = core::mem::ManuallyDrop::new(child);
        child.window = None;
        // The child is no longer listed on its own: its records go with this value's.
        // SAFETY: the field is read once, and the value is not dropped.
        core::mem::forget(unsafe { core::ptr::read(&child.held) }.into_inner());
        // SAFETY: both chains are alive and end in NULL; the child's records
        // join this value's, which frees them after its own object is disposed of.
        unsafe {
            let mut last = self.records.as_ptr();
            while !(*last).next.is_null() {
                last = (*last).next;
            }
            (*last).next = child.records.as_ptr();
        }
    }

    /// Frees the records and what they own without disposing of the object:
    /// for a child a failed `NewObjectA` was given, which the class may have
    /// disposed of already.
    fn give_up(self) {
        let mut this = core::mem::ManuallyDrop::new(self);
        this.window = None;
        // SAFETY: the field is read once, and the value is not dropped.
        let state = core::mem::ManuallyDrop::new(unsafe { core::ptr::read(&this.held) }.into_inner());
        let mut record = state.records;
        // SAFETY: the records are this value's; their object is not read again.
        unsafe {
            while !record.is_null() {
                let next = (*record).next;
                Record::free(record);
                record = next;
            }
        }
    }

    /// The open window of a window.class object: the guard the menu calls,
    /// the drawing methods and `EasyRequestArgs` take. `None` while it is
    /// closed or iconified. [`Method::WM_CLOSE`], [`Method::WM_ICONIFY`]
    /// and dropping the object take the value exclusively, so no borrow of
    /// the window outlives it.
    pub fn window(&self) -> Option<&Window<'a>> { self.window.as_ref() }

    /// The port given with [`ObjectTag::WINDOW_AppPort`]: add its
    /// `signal_mask` to the signals waited for, and call
    /// [`Object::WM_HANDLEINPUT`] when it arrives.
    pub fn app_port(&self) -> Option<&crate::exec::MsgPort<'a>> {
        // SAFETY: the first record is the object's own.
        unsafe { self.records.as_ref() }.port.as_ref()
    }

    /// The label list a chooser, clicktab or listbrowser gadget shows, to
    /// read: its length, and for a listbrowser the user data of its rows in
    /// the order the gadget has sorted them into.
    pub fn labels(&self, member: Handle) -> Option<&Labels<'a>> {
        // SAFETY: the record is this value's and borrowed with it.
        unsafe { (*self.find(member)?.as_ptr()).labels.as_ref() }
    }

    /// Takes the label list back from its gadget, to change or free it: the
    /// gadget's labels are set to `~0` first, which the Autodocs ask for
    /// before a list is touched, through `SetGadgetAttrsA` with the open
    /// window. Give the list again with the class's `..._Labels` tag.
    pub fn take_labels(&mut self, member: Handle) -> Option<Labels<'a>> {
        let record = self.find(member)?.as_ptr();
        // SAFETY: the record is this value's, borrowed exclusively.
        let labels = unsafe { (*record).labels.take() }?;
        self.send(record, true, &[t::TagItem { ti_Tag: labels.tag(), ti_Data: !0 }, t::TagItem { ti_Tag: t::TAG_DONE, ti_Data: 0 }]);
        Some(labels)
    }

    /// The window pointer of the open window, or NULL.
    fn window_ptr(&self) -> *mut t::Window { self.window.as_ref().map_or(core::ptr::null_mut(), |window| window.as_raw().as_ptr()) }

    /// `SetGadgetAttrsA` with the open window and a refresh if asked for,
    /// or `SetAttrsA`, with a finished tag list for one of the objects.
    fn send(&self, record: *mut Record<'a>, gadget: bool, items: &[t::TagItem]) -> t::ULONG {
        let (intuition, window) = (self.intuition.as_raw(), self.window_ptr());
        // SAFETY: the object is alive and this value's; the list ends with
        // TAG_DONE and was checked against the object's class; the window
        // is NULL or the open one the object is in, as it is owned by the
        // window object at the top. A nonzero result asks for a redraw of
        // this one gadget, which is not between BeginRefresh and EndRefresh:
        // no method of a window.class window's guard begins one.
        unsafe {
            let object = (*record).object;
            if !gadget {
                return SetAttrsA(intuition, object, items.as_ptr());
            }
            let result = SetGadgetAttrsA(intuition, object.cast(), window, core::ptr::null_mut(), items.as_ptr());
            if result != 0 && !window.is_null() {
                RefreshGList(intuition, object.cast(), window, core::ptr::null_mut(), 1);
            }
            result
        }
    }

    /// Reads one longword attribute of one of the objects.
    fn get(&self, member: Handle, attribute: t::Tag, classes: u32) -> Option<t::ULONG> {
        let record = self.find(member)?.as_ptr();
        let mut value: t::ULONG = 0;
        // SAFETY: the object is alive and this value's; its class has the
        // attribute and stores one longword for it.
        unsafe { (classes & class((*record).kind) != 0 && GetAttr(self.intuition.as_raw(), attribute, (*record).object, &mut value) != 0).then_some(value) }
    }

    /// Sends a message to one of the objects, as amiga.lib's `DoMethodA` does:
    /// through the dispatcher of the object's class.
    ///
    /// # Safety
    /// `message` must be a complete message of a method of the object's class.
    unsafe fn method(&self, record: *mut Record<'a>, message: &mut [u32]) -> t::ULONG {
        let result: u32;
        // SAFETY: the object is alive; the caller answers for the message.
        // A BOOPSI object follows its `struct _Object`, whose last field is
        // its class, and the class starts with its dispatcher hook: the
        // hook's entry is called with the hook in A0, the object in A2 and
        // the message in A1, returns in D0 and keeps the other registers,
        // as `utility.library/CallHookPkt` documents for every hook.
        unsafe {
            let object = (*record).object;
            let class = object.cast::<*mut t::IClass>().sub(1).read();
            core::arch::asm!(
                "jsr ({entry})",
                entry = in(reg_addr) (*class).cl_Dispatcher.h_Entry.map_or(0, |entry| entry as usize as u32),
                lateout("d0") result,
                lateout("d1") _,
                inlateout("a0") class as u32 => _,
                inlateout("a1") message.as_mut_ptr() as u32 => _,
                // A dispatcher may not keep A2, whatever the convention says.
                inlateout("a2") object as u32 => _,
            );
        }
        result
    }

    /// Lets go of the window guard, and with it of the menu strip attached
    /// through it, before the window closes.
    fn forget_window(&mut self) {
        self.window = None;
    }

    /// Makes the guard agree with the window the object says it has, after
    /// a method that may have closed or opened it.
    fn sync_window(&mut self) {
        let now = self.get(self.handle(), t::WINDOW_Window, !0).unwrap_or(0) as *mut t::Window;
        if let Some(window) = self.window.take_if(|window| window.as_raw().as_ptr() != now) {
            // The window the guard names is gone: nothing of it is touched
            // again, and what was attached through the guard is freed.
            window.held.lost();
        }
        if let (None, Some(window)) = (&self.window, NonNull::new(now)) {
            // SAFETY: as in `WM_OPEN`: the object's open window, which only
            // the object closes; the guard goes before the object's state.
            self.window = unsafe { Window::borrow_from(self.intuition, window, self.held.parent()) };
        }
    }

    /// Opens the window of a window.class object (`WM_OPEN`) unless it is
    /// open, also after `WM_ICONIFY`, and lends it. `None` if it cannot be
    /// opened, for an object of another class, and for a plain task (the
    /// class may use DOS).
    ///
    /// The window is closed by `WM_CLOSE`, `WM_ICONIFY` or the object's
    /// drop, none of which the borrow checker allows while the result or
    /// anything borrowed from it is in use. Menus go on it with
    /// [`Object::SetMenuStrip`].
    pub fn WM_OPEN(&mut self) -> Option<&Window<'a>> {
        // SAFETY: the first record is the object's own.
        let record = self.records.as_ptr();
        if self.kind() != ClassKind::Window || !crate::in_process() {
            return None;
        }
        if self.window.is_none() {
            // SAFETY: WM_OPEN takes no arguments. Its result is the window
            // this task now has open through the object, which alone closes
            // it: in `WM_CLOSE`, `WM_ICONIFY` and its disposal, each after
            // the guard is dropped. The object was given no menu strip,
            // shared port or hook, so the only strip is one attached through
            // the guard; window.class takes and replies the window's
            // messages inside WM_HANDLEINPUT, so none is held between calls;
            // the font is the one the window opened with.
            let window = NonNull::new(unsafe { self.method(record, &mut [t::WM_OPEN]) } as *mut t::Window)?;
            // SAFETY: as above; the guard goes before the object's state.
            // Without memory for it the window stays open, and is not lent.
            self.window = unsafe { Window::borrow_from(self.intuition, window, self.held.parent()) };
        }
        self.window.as_ref()
    }

    /// Handles the window's input (`WM_HANDLEINPUT`) and returns the next
    /// event the program is to know of: the result, whose high word is the
    /// `WMHI_` class (mask with `WMHI_CLASSMASK`) and whose low word is the
    /// gadget's ID or the menu number, and the `Code` of the message.
    /// `None` when there is no more (`WMHI_LASTMSG`), for an object of
    /// another class and for a plain task.
    ///
    /// Call it until it gives `None` whenever a signal of
    /// [`Attr::WINDOW_SigMask`] or of the [`Object::app_port`] arrives; also
    /// while the window is iconified, where it reports `WMHI_UNICONIFY`.
    ///
    /// The Autodoc names no case in which window.class closes or opens the
    /// window in this method. Should the object's window be another
    /// afterwards, the guard is given up without touching the old window,
    /// and a strip attached through it is never freed.
    ///
    /// ```no_run
    /// # fn events(exec: &amiga_sys::Exec, intuition: &amiga_sys::Intuition, object: &mut amiga_sys::intuition::Object<'_>) -> Option<()> {
    /// use amiga_sys::intuition::Attr;
    /// use amiga_sys::types::{WMHI_CLASSMASK, WMHI_CLOSEWINDOW, WMHI_GADGETUP, WMHI_GADGETMASK};
    /// loop {
    ///     exec.Wait(intuition.GetAttr(Attr::WINDOW_SigMask, object, object.handle())?);
    ///     while let Some((result, code)) = object.WM_HANDLEINPUT() {
    ///         match result & WMHI_CLASSMASK {
    ///             WMHI_CLOSEWINDOW => return Some(()),
    ///             WMHI_GADGETUP => println!("gadget {} code {code}", result & WMHI_GADGETMASK),
    ///             _ => {}
    ///         }
    ///     }
    /// }
    /// # }
    /// ```
    pub fn WM_HANDLEINPUT(&mut self) -> Option<(t::ULONG, t::UWORD)> {
        if self.kind() != ClassKind::Window || !crate::in_process() {
            return None;
        }
        let mut code: t::UWORD = 0;
        // SAFETY: a wmHandle message: the method and a pointer to a writable word.
        let result = unsafe { self.method(self.records.as_ptr(), &mut [t::WM_HANDLEINPUT, &raw mut code as u32]) };
        self.sync_window();
        (result != t::WMHI_LASTMSG).then_some((result, code))
    }

    /// Sends one of the objects a method that needs no `GadgetInfo`, as
    /// amiga.lib's `DoMethodA` does, and returns its result. `None`, with
    /// nothing sent, for a handle that is not one of this value's objects,
    /// a method of another class than the object's, and what the method
    /// names as refused.
    pub fn DoMethodA(&mut self, member: Handle, message: Method) -> Option<t::ULONG> {
        let record = self.find(member)?.as_ptr();
        // SAFETY: the record is this value's.
        let kind = unsafe { (*record).kind };
        let on_window = kind == ClassKind::Window && crate::in_process();
        // SAFETY: each message is the structure of its method, for an object of the method's class.
        unsafe {
            match message {
                Method::WM_CLOSE | Method::WM_ICONIFY if on_window && (message == Method::WM_CLOSE || (*record).port.is_some()) => {
                    self.forget_window();
                    let result = self.method(record, &mut [if message == Method::WM_CLOSE { t::WM_CLOSE } else { t::WM_ICONIFY }]);
                    // A window that stayed open has its guard again.
                    self.sync_window();
                    Some(result)
                }
                Method::WM_RETHINK if on_window && self.window.is_some() => Some(self.method(record, &mut [t::WM_RETHINK])),
                // A gfileRequest with the window the requester locks.
                Method::GFILE_REQUEST if kind == ClassKind::GetFile && self.window.is_some() && crate::in_process() => Some(self.method(record, &mut [t::GFILE_REQUEST, self.window_ptr() as u32])),
                _ => None,
            }
        }
    }

    /// Copies a text one of the objects holds into `buffer`, cut to fit, and returns
    /// it (`GetAttr`, which gives a pointer into the object). Task
    /// switching is forbidden during the copy, since the user's typing
    /// changes the text. `None` where [`Library::GetAttr`] gives it, for an
    /// object without the text, and for an empty buffer.
    pub fn GetAttrString<'b>(&self, attrID: StringAttr, member: Handle, buffer: &'b mut [u8]) -> Option<&'b CStr> {
        let room = buffer.len().checked_sub(1)?;
        let text = NonNull::new(self.get(member, attrID.0, attrID.1)? as *mut u8)?.as_ptr();
        // SAFETY: the attribute is a pointer to the NUL-terminated string
        // the living object holds; no other task changes it during the copy.
        unsafe {
            crate::exec::Forbid(crate::exec_base());
            let mut length = 0;
            while length < room && *text.add(length) != 0 {
                buffer[length] = *text.add(length);
                length += 1;
            }
            crate::exec::Permit(crate::exec_base());
            buffer[length] = 0;
            CStr::from_bytes_with_nul(&buffer[..=length]).ok()
        }
    }

    /// Reads a box from one of the objects (`GetAttr`, which gives a pointer to an
    /// `IBox` in the object). `None` where [`Library::GetAttr`] gives it.
    pub fn GetAttrBox(&self, attrID: BoxAttr, member: Handle) -> Option<t::IBox> {
        let area = NonNull::new(self.get(member, attrID.0, attrID.1)? as *mut t::IBox)?;
        // SAFETY: the attribute is a pointer to an IBox inside the living object.
        Some(unsafe { area.as_ptr().read() })
    }

    /// Attaches menus to the open window of a window.class object
    /// ([`Library::SetMenuStrip`] on [`Object::window`]). The window guard
    /// owns them until [`Object::ClearMenuStrip`] gives them back or the
    /// window closes. `Err` with the menus while the window is closed, and
    /// where `SetMenuStrip` gives it. Ask for `IDCMP_MENUPICK` with
    /// `WA_IDCMP` to be told of picks as `WMHI_MENUPICK`.
    pub fn SetMenuStrip(&mut self, menu: crate::gadtools::Menus<'a>) -> Result<(), crate::gadtools::Menus<'a>> {
        match self.window.as_mut() {
            Some(window) => self.intuition.SetMenuStrip(window, menu),
            None => Err(menu),
        }
    }

    /// Attaches menus again after [`Object::ClearMenuStrip`]; see [`Library::ResetMenuStrip`].
    pub fn ResetMenuStrip(&mut self, menu: crate::gadtools::Menus<'a>) -> Result<(), crate::gadtools::Menus<'a>> {
        match self.window.as_mut() {
            Some(window) => self.intuition.ResetMenuStrip(window, menu),
            None => Err(menu),
        }
    }

    /// Detaches the menu strip from the open window and gives the menus
    /// back; see [`Library::ClearMenuStrip`].
    pub fn ClearMenuStrip(&mut self) -> Option<crate::gadtools::Menus<'a>> {
        let window = self.window.as_mut()?;
        self.intuition.ClearMenuStrip(window)
    }
}

impl Drop for Object<'_> {
    fn drop(&mut self) {
        // The strip attached through the window's guard is cleared while the window is open.
        self.forget_window();
        // What the records own is alive while the value is: the state that
        // disposes of the object, when the value's fields go, frees it too.
        self.held.dropped = true;
    }
}

/// The most tags one object call takes.
const MAX_OBJECT_TAGS: usize = 48;

/// How many characters a number has in decimal, its sign included.
fn digits(number: i32) -> u16 {
    let (mut count, mut rest) = (1 + (number < 0) as u16, number.unsigned_abs() / 10);
    while rest != 0 {
        (count, rest) = (count + 1, rest / 10);
    }
    count
}

/// A [`Prepared`] in Exec memory of its own: it is too large for the 4K
/// stack a program may run on.
struct Held<'a, 'c>(NonNull<Prepared<'a, 'c>>);

impl<'a, 'c> Held<'a, 'c> {
    /// An empty list for an object whose record has this `limit`. `None` without memory.
    fn new(limit: u16) -> Option<Self> {
        // SAFETY: AllocVec takes any size and these requirements.
        let block = NonNull::new(unsafe { crate::exec::AllocVec(crate::exec_base(), core::mem::size_of::<Prepared<'_, '_>>() as t::ULONG, t::MEMF_PUBLIC | t::MEMF_CLEAR) }.cast::<Prepared<'a, 'c>>())?;
        // SAFETY: the block is new and large enough. Cleared memory is what
        // every field but the tags starts as: TAG_DONE items, NULL chains, false.
        unsafe {
            for index in 0..MAX_OBJECT_TAGS {
                (&raw mut (*block.as_ptr()).tags[index]).write(None);
            }
            (*block.as_ptr()).limit = limit;
        }
        Some(Self(block))
    }
}

impl<'a, 'c> core::ops::Deref for Held<'a, 'c> {
    type Target = Prepared<'a, 'c>;
    // SAFETY: the block is initialised and this value's until it is dropped.
    fn deref(&self) -> &Self::Target { unsafe { self.0.as_ref() } }
}

impl core::ops::DerefMut for Held<'_, '_> {
    // SAFETY: as for `deref`.
    fn deref_mut(&mut self) -> &mut Self::Target { unsafe { self.0.as_mut() } }
}

impl Drop for Held<'_, '_> {
    fn drop(&mut self) {
        // SAFETY: the block is initialised, dropped once and then freed.
        unsafe {
            core::ptr::drop_in_place(self.0.as_ptr());
            crate::exec::FreeVec(crate::exec_base(), self.0.as_ptr().cast());
        }
    }
}

/// A tag list that passed the checks of [`Library::prepare`], with what its
/// tags carried.
struct Prepared<'a, 'c> {
    tags: [Option<ObjectTag<'a, 'c>>; MAX_OBJECT_TAGS],
    /// Room for a tag that resets the selection after each list of labels.
    items: [t::TagItem; MAX_OBJECT_TAGS + 4],
    /// New copies the object will point to.
    kept: *mut Kept,
    /// Copies only read during the call.
    lent: *mut Kept,
    /// The record's new `limit`.
    limit: u16,
    /// True when the list brings a label list.
    labels: bool,
}

impl<'a> Prepared<'a, '_> {
    /// After the call: moves what the tags carried into `owner`, whose
    /// record `record` is the receiving object's.
    ///
    /// # Safety
    /// The object of `record`, one of `owner`'s, must have been given the
    /// list, so that it owns the children and points to the rest.
    unsafe fn commit(&mut self, owner: &mut Object<'a>, record: *mut Record<'a>) {
        // SAFETY: the record is `owner`'s and alive; what replaces a list,
        // column information or text is in the object now, so the old one has no reader.
        unsafe {
            (*record).limit = self.limit;
            for tag in self.tags.iter_mut().filter_map(Option::take) {
                match tag.carried {
                    Carried::Child(child) => owner.adopt(child),
                    Carried::Labels(labels) => (*record).labels = Some(labels),
                    Carried::Columns(columns) => (*record).columns = Some(columns),
                    Carried::Port(port) => (*record).port = Some(port),
                    _ => {}
                }
            }
            while !self.kept.is_null() {
                let (new, mut link) = (self.kept, &raw mut (*record).texts);
                self.kept = (*new).next;
                // The copy this one replaces goes.
                while !(*link).is_null() {
                    let old = *link;
                    if (*old).tag == (*new).tag {
                        *link = (*old).next;
                        (*old).next = core::ptr::null_mut();
                        Kept::free(old);
                    } else {
                        link = &raw mut (*old).next;
                    }
                }
                (*new).next = (*record).texts;
                (*record).texts = new;
            }
        }
    }

    /// After a `NewObjectA` that failed: the Autodocs do not say whether a
    /// class that fails to make an object disposes of the objects it was
    /// given, so those are given up, not disposed of a second time.
    /// What the children's records own is freed; the objects themselves are
    /// disposed of by the class or lost, and nothing uses them again.
    fn fail(&mut self) {
        for tag in self.tags.iter_mut().filter_map(Option::take) {
            if let Carried::Child(child) = tag.carried {
                child.give_up();
            }
        }
    }
}

impl Drop for Prepared<'_, '_> {
    fn drop(&mut self) {
        // SAFETY: the call is over or was never made: nothing reads the copies.
        unsafe {
            Kept::free(self.kept);
            Kept::free(self.lent);
        }
    }
}

impl Library {
    /// Checks a tag list against the class and state of the object it is
    /// for and builds the list the object is given. `record` is the
    /// object's; `new` when it is being made; `open` while the window
    /// object at the top has its window open; `gadget` for `SetGadgetAttrsA`.
    fn prepare<'a, 'c>(&self, record: &Record<'a>, new: bool, open: bool, gadget: bool, tags: impl IntoIterator<Item = ObjectTag<'a, 'c>>) -> Option<Held<'a, 'c>> {
        let mut held = Held::new(record.limit)?;
        let prepared = &mut *held;
        let mut count = 0;
        for tag in tags {
            // Past the limit the list is refused; what it carried is dropped with it.
            *prepared.tags.get_mut(count)? = Some(tag);
            count += 1;
        }
        let kind = record.kind;
        // What the object will have once the list is applied.
        let (mut length, mut regular, mut node_columns) = record.labels.as_ref().map_or((0, 1, 0), |labels| (labels.parts().1, labels.parts().2, labels.parts().2));
        let (mut columns, mut titled) = record.columns.as_ref().map_or((None, false), |info| (Some(info.columns()), info.titled()));
        let mut pages = record.limit;
        let mut owned = [0u8; 4];
        for tag in prepared.tags.iter().flatten() {
            match &tag.carried {
                Carried::Labels(labels) => {
                    (length, regular, node_columns) = (labels.parts().1, labels.parts().2, labels.parts().2);
                    (prepared.labels, owned[0]) = (true, owned[0] + 1);
                }
                Carried::Columns(info) => (columns, titled, owned[1]) = (Some(info.columns()), info.titled(), owned[1] + 1),
                Carried::Port(_) => owned[2] += 1,
                Carried::Child(_) if tag.tag == t::WINDOW_Layout => owned[3] += 1,
                Carried::Child(_) if tag.tag == t::PAGE_Add => pages += 1,
                _ => {}
            }
            if matches!(tag.tag, t::STRINGA_MaxChars | t::INTEGER_MaxChars) {
                prepared.limit = tag.data as u16;
            }
        }
        if kind == ClassKind::Page {
            prepared.limit = pages;
        }
        // Rows narrower than the columns shown are not documented to be handled.
        let fits = kind != ClassKind::ListBrowser || length == 0 || node_columns >= u32::from(columns.unwrap_or(1));
        if owned.iter().any(|count| *count > 1) || !fits {
            return None;
        }
        let limit = prepared.limit;
        // The list of labels goes first, whatever its place: the tags that
        // name a row are then about this list. A gadget that already lives
        // forgets the row it had selected in its old list.
        let mut out = 0;
        let mut emit = |items: &mut [t::TagItem], tag: t::Tag, data: u32| {
            items[out] = t::TagItem { ti_Tag: tag, ti_Data: data };
            out += 1;
        };
        for tag in prepared.tags.iter().flatten() {
            if let Carried::Labels(labels) = &tag.carried {
                emit(&mut prepared.items, tag.tag, labels.parts().0.as_ptr() as u32);
                match labels {
                    _ if new => {}
                    Labels::Chooser(_) => emit(&mut prepared.items, t::CHOOSER_Selected, 0),
                    Labels::ClickTab(_) => emit(&mut prepared.items, t::CLICKTAB_Current, 0),
                    Labels::ListBrowser(_) => {
                        emit(&mut prepared.items, t::LISTBROWSER_Selected, !0);
                        emit(&mut prepared.items, t::LISTBROWSER_Top, 0);
                    }
                }
            }
        }
        let mut after_child = false;
        for index in 0..count {
            let tag = prepared.tags[index].as_ref()?;
            let (id, data) = (tag.tag, tag.data);
            let child = match &tag.carried {
                Carried::Child(child) => Some(child.kind()),
                _ => None,
            };
            let child_is = |classes: u32| child.is_some_and(|kind| classes & class(kind) != 0);
            let allowed = tag.classes & class(kind) != 0
                && (tag.flags & AT_NEW == 0 || new)
                && (tag.flags & WHEN_CLOSED == 0 || !open)
                && (tag.flags & OF_CHILD == 0 || after_child)
                // Adding to a living group: layout.gadget V47, through SetGadgetAttrs.
                && (tag.flags & ADDS == 0 || new || (gadget && record.version >= 47))
                && match id {
                    t::WA_Width | t::WA_Height => (1..=0x7FFF).contains(&data),
                    t::WA_InnerWidth | t::WA_InnerHeight => data <= 0x7FFF - 254,
                    t::WA_Zoom => matches!(tag.carried, Carried::Zoom(zoom) if zoom[2] >= 1 && zoom[3] >= 1),
                    t::WINDOW_Layout => child_is(class(ClassKind::Layout)),
                    t::LAYOUT_AddChild | t::PAGE_Add => child_is(REACTION_GADGETS),
                    t::LAYOUT_AddImage => child_is(IMAGES),
                    t::CHILD_Label => child_is(class(ClassKind::Label)),
                    t::SPACE_BevelStyle => record.version >= 46,
                    t::STRINGA_MaxChars => (2..=t::SG_DEFAULTMAXCHARS).contains(&data),
                    t::INTEGER_MaxChars => (1..=11).contains(&data),
                    t::INTEGER_Number | t::INTEGER_Minimum | t::INTEGER_Maximum => digits(data as i32) <= limit,
                    t::PAGE_Current => data < u32::from(limit),
                    t::CHOOSER_Selected => data == 0 || (data as usize) < length,
                    t::CLICKTAB_Current => data == 0 || (regular == 1 && (data as usize) < length),
                    t::LISTBROWSER_Selected => data == !0 || (data as usize) < length,
                    t::LISTBROWSER_Top | t::LISTBROWSER_MakeVisible => data == 0 || (data as usize) < length,
                    t::LISTBROWSER_SortColumn => columns.is_some_and(|columns| data < u32::from(columns)),
                    t::LISTBROWSER_ColumnTitles | t::LISTBROWSER_TitleClickable => data == 0 || (columns.is_some() && titled),
                    _ => true,
                };
            if !allowed {
                return None;
            }
            after_child = tag.flags & (ADDS | OF_CHILD) != 0 && id != t::PAGE_Add;
            let data = match &tag.carried {
                Carried::Value => data,
                Carried::Text { text, kept } => {
                    let bytes = text.to_bytes();
                    // A string gadget's buffer holds `limit` bytes, NUL included.
                    let bytes = if id == t::STRINGA_TextVal { &bytes[..bytes.len().min(usize::from(limit).saturating_sub(1))] } else { bytes };
                    let copy = NonNull::new(Kept::new(id, core::iter::once(bytes), true))?.as_ptr();
                    let chain = if *kept { &mut prepared.kept } else { &mut prepared.lent };
                    // SAFETY: the block is new and joins a chain `prepared` frees or hands on.
                    unsafe { (*copy).next = *chain };
                    *chain = copy;
                    Kept::bytes(copy) as u32
                }
                Carried::Zoom(zoom) => {
                    let words = zoom.map(t::WORD::to_be_bytes);
                    let copy = NonNull::new(Kept::new(id, words.iter().map(|word| word.as_slice()), false))?.as_ptr();
                    // SAFETY: as for a text.
                    unsafe { (*copy).next = prepared.kept };
                    prepared.kept = copy;
                    Kept::bytes(copy) as u32
                }
                Carried::Child(child) => child.as_raw().as_ptr() as u32,
                Carried::Labels(_) => continue,
                Carried::Columns(info) => info.as_raw().as_ptr() as u32,
                Carried::Port(port) => port.as_raw().as_ptr() as u32,
            };
            emit(&mut prepared.items, id, data);
        }
        Some(held)
    }

    /// Makes an object of a class (`NewObjectA`; the [`Class`] is its
    /// `classPtr` or `classID`), disposed of when the result is dropped.
    /// The tags are taken by value, from an array or a `Vec`: those that
    /// carry an object move it into the new one.
    ///
    /// `None` when the class cannot make the object, and, with the class
    /// not asked, for more than 48 tags, a tag that is not for this class
    /// or that its constructor names as refused, a list that brings two
    /// label lists, column lists, ports or layouts, a `CHILD_` tag that
    /// follows no child, without memory for a copy, and for a ReAction
    /// class when the caller is a plain task (the classes may use DOS).
    /// What a refused list carried is freed and its objects are disposed
    /// of. When the class itself fails, the objects the list carried are
    /// given up without being disposed of: the Autodocs do not say whether
    /// the failing class has disposed of them.
    ///
    /// ```no_run
    /// use amiga_sys::intuition::{ObjectTag, Orientation, WindowTag};
    /// use amiga_sys::types::{IDCMP_CLOSEWINDOW, IDCMP_GADGETUP};
    /// let intuition = amiga_sys::Intuition::open(39)?;
    /// let (windows, layouts, buttons) = (amiga_sys::Window::open(44)?, amiga_sys::Layout::open(44)?, amiga_sys::Button::open(44)?);
    /// let button = intuition.NewObjectA(buttons.BUTTON_GetClass().ok_or("no class")?, [
    ///     ObjectTag::GA_ID(1), ObjectTag::GA_RelVerify(true), ObjectTag::GA_Text(c"_Press"),
    /// ]).ok_or("no button")?;
    /// let pressed = button.handle();
    /// let group = intuition.NewObjectA(layouts.LAYOUT_GetClass().ok_or("no class")?, [
    ///     ObjectTag::LAYOUT_Orientation(Orientation::Vertical),
    ///     ObjectTag::LAYOUT_AddChild(button), ObjectTag::CHILD_WeightedHeight(0),
    /// ]).ok_or("no group")?;
    /// let mut window = intuition.NewObjectA(windows.WINDOW_GetClass().ok_or("no class")?, [
    ///     ObjectTag::WA(WindowTag::Title(c"Hello")), ObjectTag::WA(WindowTag::CloseGadget(true)),
    ///     ObjectTag::WA(WindowTag::DragBar(true)), ObjectTag::WA(WindowTag::IDCMP(IDCMP_CLOSEWINDOW | IDCMP_GADGETUP)),
    ///     ObjectTag::WINDOW_Layout(group),
    /// ]).ok_or("no window object")?;
    /// window.WM_OPEN().ok_or("no window")?;
    /// intuition.SetGadgetAttrsA(&mut window, pressed, [ObjectTag::GA_Disabled(true)]);
    /// // Dropping `window` closes it and disposes of the group and the button.
    /// # Ok::<(), Box<dyn core::error::Error>>(())
    /// ```
    pub fn NewObjectA<'a, 'c>(&'a self, classPtr: Class<'a>, tagList: impl IntoIterator<Item = ObjectTag<'a, 'c>>) -> Option<Object<'a>> {
        if DISK & class(classPtr.kind) != 0 && !crate::in_process() {
            return None;
        }
        let record = NonNull::new(Record::new(classPtr.kind, classPtr.version))?;
        // SAFETY: the record is new and this function's until an object owns it.
        let prepared = self.prepare(unsafe { record.as_ref() }, true, false, false, tagList);
        let Some(mut prepared) = prepared else {
            // SAFETY: no object was made.
            unsafe { Record::free(record.as_ptr()) };
            return None;
        };
        let name = classPtr.name.map_or(core::ptr::null(), |name| name.as_ptr().cast());
        // SAFETY: the class exists for `'a`, by pointer from an open class
        // library or by the name of a class in Intuition's ROM; the list
        // ends with TAG_DONE and holds only tags of this class with values
        // of the documented type, whose pointers are copies, lists and
        // objects the new object's record owns from here on.
        let Some(object) = NonNull::new(unsafe { NewObjectA(self.as_raw(), classPtr.class, name, prepared.items.as_ptr()) }) else {
            prepared.fail();
            // SAFETY: no object was made.
            unsafe { Record::free(record.as_ptr()) };
            return None;
        };
        // SAFETY: the record is new; the object was given the list. Without
        // memory to list it, the object is disposed of with the children it
        // was given, and only their records are left to free.
        unsafe {
            (*record.as_ptr()).object = object.as_ptr();
            let Some(mut made) = Object::held(self, record) else {
                prepared.fail();
                return None;
            };
            prepared.commit(&mut made, record.as_ptr());
            Some(made)
        }
    }

    /// Disposes of an object and of all it owns (`DisposeObject`), as
    /// dropping it does. A window it has open is closed.
    pub fn DisposeObject(&self, object: Object<'_>) {
        drop(object);
    }

    /// `SetAttrsA` or `SetGadgetAttrsA` for one of the objects of `object`.
    fn change<'a, 'c>(&self, object: &mut Object<'a>, member: Handle, gadget: bool, tags: impl IntoIterator<Item = ObjectTag<'a, 'c>>) -> Option<t::ULONG> {
        let record = object.find(member)?.as_ptr();
        // SAFETY: the record is `object`'s, borrowed exclusively.
        let mut prepared = self.prepare(unsafe { &*record }, false, object.window.is_some(), gadget, tags)?;
        // SAFETY: as above.
        if gadget && GADGETS & class(unsafe { (*record).kind }) == 0 {
            return None;
        }
        // SAFETY: as above. A list the gadget shows is detached before another replaces it.
        if let Some(old) = unsafe { (*record).labels.as_ref() }.filter(|_| prepared.labels) {
            object.send(record, true, &[t::TagItem { ti_Tag: old.tag(), ti_Data: !0 }, t::TagItem { ti_Tag: t::TAG_DONE, ti_Data: 0 }]);
        }
        let result = object.send(record, gadget, &prepared.items);
        // SAFETY: the object of `record` was given the list.
        unsafe { prepared.commit(object, record) };
        Some(result)
    }

    /// Sets attributes of an object (`SetAttrsA`): `member` is `object`
    /// itself or one of the objects it owns. The result is the object's own.
    /// For a gadget use [`Library::SetGadgetAttrsA`], which lets it redraw.
    ///
    /// `None`, with nothing set and what the list carried freed, for a
    /// handle that is not one of `object`'s, and for a list
    /// [`Library::NewObjectA`] would refuse or one with a tag that can
    /// only be given when the object is made.
    pub fn SetAttrsA<'a, 'c>(&self, object: &mut Object<'a>, member: Handle, tagList: impl IntoIterator<Item = ObjectTag<'a, 'c>>) -> Option<t::ULONG> {
        self.change(object, member, false, tagList)
    }

    /// Sets attributes of a gadget (`SetGadgetAttrsA` with no requester):
    /// `gadget` is `object` itself or a gadget it owns. The window is the
    /// open window of `object` when that is a window.class object, so the
    /// gadget redraws; where the gadget asks for it by a nonzero result,
    /// `RefreshGList` is called for it as well. The result is the gadget's.
    ///
    /// `None` where [`Library::SetAttrsA`] gives it, and for an object that
    /// is not a gadget.
    pub fn SetGadgetAttrsA<'a, 'c>(&self, object: &mut Object<'a>, gadget: Handle, tagList: impl IntoIterator<Item = ObjectTag<'a, 'c>>) -> Option<t::ULONG> {
        self.change(object, gadget, true, tagList)
    }

    /// Reads a number from an object (`GetAttr`): `member` is `object`
    /// itself or one of the objects it owns. `None` for a handle that is
    /// not one of `object`'s, an attribute of another class, and when the
    /// object says it has no such attribute.
    pub fn GetAttr(&self, attrID: Attr, object: &Object<'_>, member: Handle) -> Option<t::ULONG> {
        object.get(member, attrID.0, attrID.1)
    }
}

impl V39<'_> {
    /// Sends a gadget a method that wants a `GadgetInfo`
    /// (`DoGadgetMethodA` with no requester): `gad` is `object` itself or a
    /// gadget it owns, and the window is the open window of `object` when
    /// that is a window.class object, so that the gadget can redraw.
    /// `None`, with nothing sent, for a handle that is not one of
    /// `object`'s and for a method that is not [`Method::LBM_SORT`] for a
    /// listbrowser: the vector writes the `GadgetInfo` into the second
    /// longword of the message, which the other methods use for an
    /// argument of their own.
    pub fn DoGadgetMethodA(&self, object: &mut Object<'_>, gad: Handle, message: Method) -> Option<t::ULONG> {
        let record = object.find(gad)?.as_ptr();
        // SAFETY: the record is `object`'s.
        let (kind, columns) = unsafe { ((*record).kind, (*record).columns.as_ref().map_or(0, |info| info.columns())) };
        let Method::LBM_SORT { lbs_Column, reverse } = message else {
            return None;
        };
        if kind != ClassKind::ListBrowser || lbs_Column >= columns {
            return None;
        }
        let mut sort = [t::LBM_SORT, 0, lbs_Column as u32, if reverse { t::LBMSORT_REVERSE } else { t::LBMSORT_FORWARD }, 0];
        // SAFETY: the gadget is alive and `object`'s; the window is NULL or
        // the open one it is in; the message is a whole lbSort with room
        // for the GadgetInfo and no compare hook.
        Some(unsafe { DoGadgetMethodA(self.as_raw(), (*record).object.cast(), object.window_ptr(), core::ptr::null_mut(), sort.as_mut_ptr().cast()) })
    }
}

impl EasyStruct<'_> {
    /// What [`Library::EasyRequestArgs`] documents as refused, for a
    /// requester whose default title is `window`'s.
    fn check(&self, window: Option<&Window<'_>>) -> Result<(), BadFormat> {
        let gadgets = self.gadgets.to_bytes();
        if !takes_no_arguments(self.text) || !takes_no_arguments(self.gadgets) || gadgets.is_empty() || gadgets.contains(&b'\n') {
            return Err(BadFormat);
        }
        let title = match (self.title, window) {
            (Some(title), _) => title.to_bytes().len(),
            // SAFETY: the window is open; its title is NULL, a copy its guard
            // owns, or a string `Window::from_raw` was promised.
            (None, Some(window)) => unsafe {
                let title = (*window.window.as_ptr()).Title;
                if title.is_null() { 0 } else { CStr::from_ptr(title.cast()).to_bytes().len() }
            },
            (None, None) => 0,
        };
        let mut lines = self.text.to_bytes().split(|byte| *byte == b'\n');
        if title > REQUEST_TITLE
            || lines.clone().count() > REQUEST_LINES
            || lines.any(|line| line.len() > REQUEST_LINE)
            || gadgets.len() > REQUEST_GADGET_BYTES
            || gadgets.split(|byte| *byte == b'|').count() > REQUEST_GADGETS
        {
            return Err(BadFormat);
        }
        Ok(())
    }
}

/// A requester from [`Library::BuildEasyRequestArgs`], which the program
/// handles itself with [`Library::SysReqHandler`]; removed when dropped
/// (`FreeSysRequest`), or when the program ends if it is forgotten (see
/// [`crate::exit`]), before its reference window closes. It keeps its
/// reference window borrowed, and owns copies of its texts.
///
/// Intuition may return 0 or 1 in place of a window when it cannot show
/// the requester: the guard then holds that answer, which
/// [`SysRequest::answer`] and `SysReqHandler` give, and no window.
pub struct SysRequest<'r> {
    _life: core::marker::PhantomData<&'r ()>,
    /// The requester's window, or the answer Intuition gave in its place.
    window: Result<NonNull<t::Window>, t::LONG>,
    held: crate::exit::Tracked<HeldSysRequest>,
}

// Nothing to give back here: the listed state does that. The impl makes the
// compiler keep what this value borrows alive until it is dropped, so the
// library handle cannot be dropped first and free the state under it.
impl Drop for SysRequest<'_> {
    fn drop(&mut self) {}
}

/// A requester to free, listed by [`crate::exit`] as made from its
/// reference window, or from the Intuition handle without one.
struct HeldSysRequest {
    intuition: Base,
    /// The requester's window, or NULL when Intuition answered in its place.
    window: *mut t::Window,
    /// The `EasyStruct` and its strings.
    texts: *mut Kept,
}

impl Drop for HeldSysRequest {
    fn drop(&mut self) {
        // SAFETY: BuildEasyRequestArgs returned this window, it is freed
        // once, and no message of its port is held: SysReqHandler replies
        // them. Then nothing reads the texts.
        unsafe {
            if !self.window.is_null() {
                FreeSysRequest(self.intuition, self.window);
            }
            Kept::free(self.texts);
        }
    }
}

impl<'r> SysRequest<'r> {
    /// Takes a requester obtained elsewhere, which this value then frees.
    /// `None`, with the requester freed, when there is no memory to list it
    /// for [`crate::exit`].
    ///
    /// # Safety
    /// `window` must be a window the raw `BuildEasyRequestArgs` or
    /// `BuildSysRequest` returned to this task, not 0 or 1, that nothing
    /// else frees, and what it was built from must stay valid for `'r`.
    pub unsafe fn from_raw(intuition: &'r Library, window: NonNull<t::Window>) -> Option<Self> {
        let state = HeldSysRequest { intuition: intuition.as_raw(), window: window.as_ptr(), texts: core::ptr::null_mut() };
        // SAFETY: the guard borrows the handle, so it cannot outlive it.
        let held = unsafe { crate::exit::Tracked::with_parent(state, intuition.parent()) }.ok()?;
        Some(Self { window: Ok(window), held, _life: core::marker::PhantomData })
    }

    /// The requester's window, for raw vector calls; `None` when Intuition
    /// gave an answer in its place. Never close it: drop the guard.
    pub fn as_raw(&self) -> Option<NonNull<t::Window>> { self.window.ok() }

    /// Gives up the requester without freeing it; free it with the raw
    /// `FreeSysRequest`. The copies of its texts are never freed.
    ///
    /// # Safety
    /// Something must free it: nothing does at exit.
    pub unsafe fn into_raw(self) -> Option<NonNull<t::Window>> {
        let (held, window) = crate::exit::take!(self, held, window);
        core::mem::forget(held.into_inner());
        window.ok()
    }

    /// The answer Intuition gave in place of a requester it could not show:
    /// 0, to be taken as the rightmost gadget ("cancel"), or 1, as the
    /// leftmost. `None` when the requester is shown.
    pub fn answer(&self) -> Option<t::LONG> { self.window.err() }

    /// The signal of the requester window's port, as a mask for `Wait`;
    /// zero when there is no window.
    pub fn signal_mask(&self) -> t::ULONG {
        // SAFETY: the window is open until the guard is dropped; its port is read.
        self.window.map_or(0, |window| unsafe {
            let port = (*window.as_ptr()).UserPort;
            if port.is_null() { 0 } else { 1 << ((*port).mp_SigBit & 31) }
        })
    }
}


impl Library {
    /// Shows a requester without waiting for the answer
    /// (`BuildEasyRequestArgs` with no arguments), removed when the result
    /// is dropped. `window` chooses the screen and the default title, and
    /// stays borrowed; without it the requester is on the default public
    /// screen. `idcmp` are `IDCMP_` events that also end the requester, the
    /// two bits reserved for the system cleared. Wait for
    /// [`SysRequest::signal_mask`] and ask [`Library::SysReqHandler`].
    ///
    /// The texts are checked as [`Library::EasyRequestArgs`] checks them,
    /// and for the same reason no arguments are taken: format the text
    /// first. The requester keeps copies of them.
    ///
    /// The Autodoc documents two results that are not windows, 0 and 1,
    /// for a requester that could not be shown; see [`SysRequest::answer`].
    ///
    /// ```no_run
    /// use amiga_sys::intuition::EasyStruct;
    /// let exec = amiga_sys::Exec::open(37)?;
    /// let intuition = amiga_sys::Intuition::open(37)?;
    /// let text = EasyStruct { title: Some(c"Copy"), text: c"Copying 12 files...", gadgets: c"Stop" };
    /// let request = intuition.BuildEasyRequestArgs(None, &text, 0)?;
    /// let stopped = loop {
    ///     // ... copy the next file, then look for an answer without waiting.
    ///     if let Some(answer) = intuition.SysReqHandler(&request, None, false) {
    ///         break answer == 0;
    ///     }
    /// };
    /// intuition.FreeSysRequest(request);
    /// # Ok::<(), Box<dyn core::error::Error>>(())
    /// ```
    pub fn BuildEasyRequestArgs<'r, 'w: 'r>(&'r self, window: impl Into<Option<&'r Window<'w>>>, easyStruct: &EasyStruct<'_>, idcmp: t::ULONG) -> Result<SysRequest<'r>, BadFormat> {
        let window = window.into();
        easyStruct.check(window)?;
        // The memory to list the requester is taken first: a requester
        // cannot be taken down again before it has been handled.
        let node = crate::exit::Reserved::new().ok_or(BadFormat)?;
        // The Autodoc does not say when Intuition stops reading the
        // structure and its strings: copies live as long as the requester.
        let head = [0u8; core::mem::size_of::<t::EasyStruct>()];
        let title = easyStruct.title.map_or(&[][..], CStr::to_bytes_with_nul);
        let parts = [&head[..], title, easyStruct.text.to_bytes_with_nul(), easyStruct.gadgets.to_bytes_with_nul()];
        let texts = NonNull::new(Kept::new(0, parts.into_iter(), false)).ok_or(BadFormat)?.as_ptr();
        // SAFETY: the block has room for the structure, which is aligned
        // there, and the strings behind it.
        let built = unsafe {
            let easy = Kept::bytes(texts).cast::<t::EasyStruct>();
            let strings = easy.add(1).cast::<u8>();
            easy.write(t::EasyStruct {
                es_StructSize: core::mem::size_of::<t::EasyStruct>() as t::ULONG,
                es_Flags: 0,
                es_Title: if title.is_empty() { core::ptr::null() } else { strings.cast() },
                es_TextFormat: strings.add(title.len()).cast(),
                es_GadgetFormat: strings.add(title.len() + parts[2].len()).cast(),
            });
            let window = window.map_or(core::ptr::null_mut(), |window| window.window.as_ptr());
            // SAFETY: the window is open or NULL and stays open while the
            // result borrows its guard; the structure and its strings live
            // until the requester is freed; the formats take no arguments.
            BuildEasyRequestArgs(self.as_raw(), window, easy, idcmp & !IDCMP_PRIVATE, core::ptr::null())
        };
        let window_or_answer = match built as usize {
            answer @ (0 | 1) => Err(answer as t::LONG),
            _ => match NonNull::new(built) {
                Some(built) => Ok(built),
                None => {
                    // SAFETY: no requester was made to read the copies.
                    unsafe { Kept::free(texts) };
                    return Err(BadFormat);
                }
            },
        };
        let state = HeldSysRequest { intuition: self.as_raw(), window: window_or_answer.map_or(core::ptr::null_mut(), NonNull::as_ptr), texts };
        // A requester on a window goes before the window closes.
        let parent = window.map_or(self.parent(), Window::parent);
        // SAFETY: the result borrows the window's guard, if any, and this handle.
        let held = unsafe { node.list(state, parent) };
        Ok(SysRequest { window: window_or_answer, held, _life: core::marker::PhantomData })
    }

    /// Handles the input of a requester (`SysReqHandler`) and returns the
    /// answer once there is one: the gadget's number as
    /// [`Library::EasyRequestArgs`] gives it, or -1 when one of the events
    /// asked for with `idcmp` ended it, which `idcmpPtr` then holds. `None`
    /// while there is no answer (the NDK's -2). With `waitInput` the call
    /// waits for the next message first. The requester stays until its
    /// guard is dropped, and can be asked again.
    ///
    /// For a requester Intuition could not show, the result is its
    /// [`SysRequest::answer`] at once and Intuition is not called: the
    /// Autodoc does not say that this vector takes 0 or 1.
    pub fn SysReqHandler<'i>(&self, window: &SysRequest<'_>, idcmpPtr: impl Into<Option<&'i mut t::ULONG>>, waitInput: bool) -> Option<t::LONG> {
        let request = match window.window {
            Ok(request) => request,
            Err(answer) => return Some(answer),
        };
        let idcmp = idcmpPtr.into().map_or(core::ptr::null_mut(), core::ptr::from_mut);
        // SAFETY: the window is a requester's, not freed; the flags are a writable ULONG or NULL.
        let answer = unsafe { SysReqHandler(self.as_raw(), request.as_ptr(), idcmp, waitInput as t::BOOL) };
        (answer != -2).then_some(answer)
    }

    /// Removes a requester (`FreeSysRequest`), as dropping it does.
    pub fn FreeSysRequest(&self, window: SysRequest<'_>) {
        drop(window);
    }
}
