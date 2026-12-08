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
        Self::new(if screen.owned { t::WA_CustomScreen } else { t::WA_PubScreen }, screen.screen.as_ptr() as u32)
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
pub struct Screen<'a> {
    intuition: &'a Library,
    screen: NonNull<t::Screen>,
    owned: bool,
    /// The copy of `SA_Title` the open screen points to, or NULL.
    title: *mut u8,
}

impl<'a> Screen<'a> {
    /// Wraps a screen obtained elsewhere.
    ///
    /// # Safety
    /// With `owned`, `screen` must be a screen this task opened, that nothing
    /// else closes, and whose title strings live for `'a`. Without, it must
    /// be a screen locked by `LockPubScreen`, and the guard takes over that
    /// one lock.
    pub unsafe fn from_raw(intuition: &'a Library, screen: NonNull<t::Screen>, owned: bool) -> Self {
        Self { intuition, screen, owned, title: core::ptr::null_mut() }
    }

    /// The screen, for raw vector calls.
    pub fn as_raw(&self) -> NonNull<t::Screen> { self.screen }

    /// Gives up the screen without closing or unlocking it. The copy of its
    /// title is never freed, so the screen stays valid for as long as it is
    /// open.
    pub fn into_raw(self) -> NonNull<t::Screen> {
        let screen = self.screen;
        core::mem::forget(self);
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
        unsafe { crate::graphics::RastPort::of_screen(gfx, NonNull::new((*self.screen.as_ptr()).RastPort.BitMap)?, !self.owned) }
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
        unsafe { crate::graphics::BitMap::of_screen(gfx, NonNull::new((*self.screen.as_ptr()).RastPort.BitMap)?, !self.owned) }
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

    /// Closes or unlocks; false if the screen would not close.
    fn release(&self) -> bool {
        // SAFETY: the guard owns the screen or the lock, and is not used again after a true result.
        unsafe {
            if self.owned {
                let closed = CloseScreen(self.intuition.as_raw(), self.screen.as_ptr()) != 0;
                if closed {
                    // The screen is gone, and with it the only user of its title.
                    free_title(self.title);
                }
                closed
            } else {
                UnlockPubScreen(self.intuition.as_raw(), core::ptr::null(), self.screen.as_ptr());
                true
            }
        }
    }
}

impl Drop for Screen<'_> {
    fn drop(&mut self) {
        self.release();
    }
}

/// A screen's rendering information from [`Library::GetScreenDrawInfo`],
/// given back when dropped. It keeps its screen guard borrowed.
pub struct DrawInfo<'s> {
    intuition: &'s Library,
    screen: NonNull<t::Screen>,
    info: NonNull<t::DrawInfo>,
    borrowed: PhantomData<&'s ()>,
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

impl Drop for DrawInfo<'_> {
    fn drop(&mut self) {
        // SAFETY: GetScreenDrawInfo returned this structure for this screen, still open.
        unsafe { FreeScreenDrawInfo(self.intuition.as_raw(), self.screen.as_ptr(), self.info.as_ptr()) };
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
pub struct Window<'a> {
    intuition: &'a Library,
    window: NonNull<t::Window>,
    /// False for a window of someone else's ([`Window::borrow_raw`]), which is not closed.
    owned: bool,
    /// The copy the window's `Title` points to, or NULL.
    title: Cell<*mut u8>,
    /// The copy the window's `ScreenTitle` points to, or NULL.
    screen_title: Cell<*mut u8>,
    /// The font the window's RastPort had when the guard was made.
    font: *mut t::TextFont,
    /// The font [`Window::set_font`] gave the window's RastPort in its place.
    kept: Option<crate::graphics::TextFont<'a>>,
    /// `IN_REFRESH` and `REFRESHED`.
    pub(crate) state: Cell<u8>,
    /// The GadTools gadget list in the window, and how many Intuition gadgets it had when added.
    gadgets: Option<crate::gadtools::GadgetList<'a>>,
    gadget_count: t::WORD,
    /// The window's menu strip.
    menus: Option<crate::gadtools::Menus<'a>>,
    /// Workbench's AppWindow for the window.
    app_window: Option<crate::wb::AppWindow<'a>>,
}

/// [`Window::state`]: `GT_BeginRefresh` was called and `GT_EndRefresh` not yet.
pub(crate) const IN_REFRESH: u8 = 4;
/// [`Window::state`]: `GT_RefreshWindow` was called for the gadget list in the window.
pub(crate) const REFRESHED: u8 = 8;

impl<'a> Window<'a> {
    fn new(intuition: &'a Library, window: NonNull<t::Window>, owned: bool, title: *mut u8, screen_title: *mut u8) -> Self {
        // SAFETY: the window is open and has a RastPort, whose font pointer is read.
        let font = unsafe { (*(*window.as_ptr()).RPort).Font };
        Self { intuition, window, owned, title: Cell::new(title), screen_title: Cell::new(screen_title), font, kept: None, state: Cell::new(0), gadgets: None, gadget_count: 0, menus: None, app_window: None }
    }

    /// Wraps a window obtained elsewhere, which this value then owns.
    ///
    /// # Safety
    /// `window` must be a window this task opened and nothing else closes,
    /// with no menu strip, with a `UserPort` that is NULL or the one
    /// Intuition made for it, no message from that port still unreplied, and
    /// title strings and a screen that live for `'a`, and with the font its
    /// RastPort has now staying open while the window is. The guard does
    /// not free the titles the window has now.
    pub unsafe fn from_raw(intuition: &'a Library, window: NonNull<t::Window>) -> Self {
        Self::new(intuition, window, true, core::ptr::null_mut(), core::ptr::null_mut())
    }

    /// Wraps a window that someone else owns and closes, such as the one a
    /// window.class object opened (`WINDOW_Window`). Dropping the guard
    /// leaves the window open; it only takes out the gadget list and the
    /// menus that were attached through it. Title copies made by
    /// [`Library::SetWindowTitles`] through it are never freed.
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
    pub unsafe fn borrow_raw(intuition: &'a Library, window: NonNull<t::Window>) -> Self {
        Self::new(intuition, window, false, core::ptr::null_mut(), core::ptr::null_mut())
    }

    /// The window, for raw vector calls.
    pub fn as_raw(&self) -> NonNull<t::Window> { self.window }

    /// Gives up the window without closing it. The copies of its titles are
    /// never freed and a font it keeps is never closed, so the window stays
    /// valid for as long as it is open.
    pub fn into_raw(self) -> NonNull<t::Window> {
        let window = self.window;
        core::mem::forget(self);
        window
    }

    /// The window's RastPort as a guard the graphics handle's drawing
    /// methods take (`Move`, `Text`, `RectFill`, `EraseRect`, `SetFont`, ...)
    /// and the gadtools handle's `DrawBevelBoxA`. Drawing is clipped to the
    /// window. A font given with `SetFont` lasts until the guard is dropped,
    /// when the window gets back its own font; making another guard does
    /// the same. The window's own font is the one it opened with, or the
    /// one [`Window::set_font`] gave it to keep.
    pub fn rport<'r>(&'r self, gfx: &'r crate::graphics::Library) -> crate::graphics::RastPort<'r> {
        let font = self.kept.as_ref().map_or(self.font, |font| font.as_raw().as_ptr());
        // SAFETY: the window is open and this task's while it is borrowed;
        // `font` is the font the window keeps open, or what its RastPort
        // had when the guard was made, which stays open with the window.
        unsafe { crate::graphics::RastPort::of_window(gfx, self.rast_port(), font) }
    }

    /// Gives the window's RastPort a font that stays (graphics.library
    /// `SetFont` on the window's `RPort`, as in C): every guard from
    /// [`Window::rport`] then draws text in it without setting it again.
    /// The window owns the font from here on and closes it after it has
    /// closed itself; the font the window kept before is returned.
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
        // is open and the window keeps it so until the RastPort has another.
        unsafe { crate::graphics::SetFont(font.base(), self.rast_port().as_ptr(), font.as_raw().as_ptr()) };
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
        unsafe {
            if self.font.is_null() {
                (*self.rast_port().as_ptr()).Font = self.font;
            } else {
                crate::graphics::SetFont(font.base(), self.rast_port().as_ptr(), self.font);
            }
        }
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
        self.app_window = Some(app);
    }

    /// Takes the window off Workbench's list of AppWindows
    /// (`RemoveAppWindow`). `None` for a window that is not on it, and
    /// false when Workbench did not remove it: the window keeps it then.
    pub(crate) fn remove_app_window(&mut self) -> Option<bool> {
        let removed = self.app_window.as_ref()?.remove();
        if removed {
            self.app_window = None;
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
        // SAFETY: the port is the window's; only Intuition sends to it, and it sends IntuiMessages.
        let message = NonNull::new(unsafe { crate::exec::GetMsg(crate::exec_base(), port.as_ptr()) })?;
        Some(IntuiMessage { message: message.cast(), window: PhantomData })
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
    pub(crate) fn end_stale_refresh(&self) {
        if self.state.get() & IN_REFRESH != 0 {
            // SAFETY: the window is open and in the refresh state `GT_BeginRefresh` put it in.
            unsafe { EndRefresh(self.intuition.as_raw(), self.window.as_ptr(), 1) };
            self.state.set(self.state.get() & !IN_REFRESH);
        }
    }

    /// Begins a refresh with Intuition's `BeginRefresh`, for a window without GadTools gadgets.
    pub(crate) fn begin_refresh(&self) {
        // SAFETY: the window is open; `end_stale_refresh` ends the refresh.
        unsafe { BeginRefresh(self.intuition.as_raw(), self.window.as_ptr()) };
        self.state.set(self.state.get() | IN_REFRESH);
    }

    /// Takes the gadget list out of the window (`RemoveGList`) and replies
    /// the queued messages that name one of its gadgets.
    fn take_gadgets(&mut self) -> Option<crate::gadtools::GadgetList<'a>> {
        self.end_stale_refresh();
        let list = self.gadgets.take()?;
        let window = self.window.as_ptr();
        // SAFETY: the window is open and these gadgets were added to it by
        // `AddGList` and not removed since; as many are removed as were
        // added, and RemoveGList ends their chain with NULL. With task
        // switching forbidden nothing else changes the port's list; the
        // messages on it are IntuiMessages from Intuition, and one whose
        // `IAddress` is a gadget of the chain is taken off and replied, as
        // nothing must look at that gadget again.
        unsafe {
            RemoveGList(self.intuition.as_raw(), window, list.head(), self.gadget_count);
            let exec = crate::exec_base();
            crate::exec::Forbid(exec);
            let port = (*window).UserPort;
            let mut node = if port.is_null() { core::ptr::null_mut() } else { (*port).mp_MsgList.lh_Head };
            while !node.is_null() && !(*node).ln_Succ.is_null() {
                let next = (*node).ln_Succ;
                let address = (*node.cast::<t::IntuiMessage>()).IAddress.cast::<t::Gadget>();
                let mut gadget = list.head();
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
        }
        list.release();
        self.state.set(self.state.get() & !REFRESHED);
        Some(list)
    }

    /// Clears the window's menu strip (`ClearMenuStrip`).
    fn take_menus(&mut self) -> Option<crate::gadtools::Menus<'a>> {
        self.end_stale_refresh();
        let menus = self.menus.take()?;
        // SAFETY: the window is open and has this strip; clearing may wait for the user.
        unsafe { ClearMenuStrip(self.intuition.as_raw(), self.window.as_ptr()) };
        menus.release();
        Some(menus)
    }
}

impl Drop for Window<'_> {
    fn drop(&mut self) {
        // Detached now, freed when this returns: after the window has closed.
        let (_menus, _gadgets) = (self.take_menus(), self.take_gadgets());
        // A window that stays open gets its font back; the font the guard
        // kept is closed when this returns.
        let _font = if self.owned { self.kept.take() } else { self.take_font() };
        // Workbench must let go of the window before it closes. A window
        // Workbench will not take off its list of AppWindows stays open.
        let listed = self.remove_app_window() == Some(false);
        if self.owned && !listed {
            // SAFETY: the guard owns the open window; no message of its port is
            // held, each borrows the guard. Intuition frees those still queued.
            unsafe { CloseWindow(self.intuition.as_raw(), self.window.as_ptr()) };
            // SAFETY: the window is closed, and its screen shows its own title again.
            unsafe {
                free_title(self.title.get());
                free_title(self.screen_title.get());
            }
        }
    }
}

/// An IDCMP message from [`Window::get_msg`], replied when dropped. It keeps
/// its window borrowed: the window cannot be closed, nor its events changed,
/// before the message has gone back.
pub struct IntuiMessage<'w> {
    message: NonNull<t::IntuiMessage>,
    window: PhantomData<&'w ()>,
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

impl Drop for IntuiMessage<'_> {
    fn drop(&mut self) {
        // SAFETY: GetMsg returned this message and it is replied once.
        unsafe { crate::exec::ReplyMsg(crate::exec_base(), self.message.as_ptr().cast()) };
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

/// Intuition's own lock from [`Library::LockIBase`], surrendered when dropped.
pub struct IBaseLock<'a> {
    intuition: &'a Library,
    lock: t::ULONG,
}

impl Drop for IBaseLock<'_> {
    fn drop(&mut self) {
        // SAFETY: LockIBase returned this lock to this task and it is surrendered once.
        unsafe { UnlockIBase(self.intuition.as_raw(), self.lock) };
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
        Some(Screen { intuition: self, screen, owned: false, title: core::ptr::null_mut() })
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
            Some(screen) => Ok(Screen { intuition: self, screen, owned: true, title }),
            None => {
                // SAFETY: no screen was made to use the copy.
                unsafe { free_title(title) };
                Err(error)
            }
        }
    }

    /// Closes a screen (`CloseScreen`) and reports whether it closed. A
    /// screen with a window still open on it stays open and is handed back.
    /// A public screen lock is released.
    pub fn CloseScreen<'a>(&self, screen: Screen<'a>) -> Result<(), Screen<'a>> {
        if screen.release() {
            core::mem::forget(screen);
            Ok(())
        } else {
            Err(screen)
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
        Some(DrawInfo { intuition: self, screen: screen.screen, info, borrowed: PhantomData })
    }

    /// Gives back a screen's rendering information (`FreeScreenDrawInfo`), as
    /// dropping it does.
    pub fn FreeScreenDrawInfo(&self, drawInfo: DrawInfo<'_>) {
        drop(drawInfo);
    }

    /// Opens a window (`OpenWindowTagList` without a `NewWindow`), closed
    /// when the result is dropped. With no tags it opens on the default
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
        if tags.iter().any(|tag| matches!(tag.ti_Tag, t::WA_DetailPen | t::WA_BlockPen)) {
            let screen = tags.iter().find(|tag| matches!(tag.ti_Tag, t::WA_CustomScreen | t::WA_PubScreen))?.ti_Data as *mut t::Screen;
            // SAFETY: only `WindowTag::Screen` makes these tags, from a guard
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
            Some(window) => Some(Window::new(self, window, true, title, screen_title)),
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
        gadget.hold();
        (window.gadgets, window.gadget_count) = (Some(gadget), count);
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
            unsafe { RefreshGList(self.as_raw(), list.head(), window.window.as_ptr(), core::ptr::null_mut(), window.gadget_count) };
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
        menu.hold();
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
        for (owned, new) in [(&window.title, window_title), (&window.screen_title, screen_title)] {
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
        let gadgets = easyStruct.gadgets.to_bytes();
        if !takes_no_arguments(easyStruct.text) || !takes_no_arguments(easyStruct.gadgets) || gadgets.is_empty() || gadgets.contains(&b'\n') {
            return Err(BadFormat);
        }
        let window = window.into();
        let title = match (easyStruct.title, window) {
            (Some(title), _) => title.to_bytes().len(),
            // SAFETY: the window is open; its title is NULL, a copy its guard
            // owns, or a string `Window::from_raw` was promised.
            (None, Some(window)) => unsafe {
                let title = (*window.window.as_ptr()).Title;
                if title.is_null() { 0 } else { CStr::from_ptr(title.cast()).to_bytes().len() }
            },
            (None, None) => 0,
        };
        let mut lines = easyStruct.text.to_bytes().split(|byte| *byte == b'\n');
        if title > REQUEST_TITLE
            || lines.clone().count() > REQUEST_LINES
            || lines.any(|line| line.len() > REQUEST_LINE)
            || gadgets.len() > REQUEST_GADGET_BYTES
            || gadgets.split(|byte| *byte == b'|').count() > REQUEST_GADGETS
        {
            return Err(BadFormat);
        }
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
    ///
    /// # Safety
    /// While the lock is held the task must call no function of Intuition,
    /// graphics, layers or DOS, nor any other high-level system function,
    /// and must not wait: all of Intuition's input handling stops until the
    /// lock is dropped. It must not be taken while a layer or `Layer_Info`
    /// lock is held, nor between `BeginRefresh` and `EndRefresh`.
    #[must_use]
    pub unsafe fn LockIBase(&self) -> IBaseLock<'_> {
        // SAFETY: the caller keeps the rules above.
        IBaseLock { intuition: self, lock: unsafe { LockIBase(self.as_raw(), 0) } }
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
