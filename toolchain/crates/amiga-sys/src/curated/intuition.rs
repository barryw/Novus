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
/// (bitmaps, fonts, colour tables, hooks, other screens) and `SA_PubName`
/// are left to the raw vector. A tag given twice has no use, and a list of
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
    /// `WA_InnerWidth`: the width inside the borders.
    InnerWidth(u16) = WA_InnerWidth;
    /// `WA_InnerHeight`: the height inside the borders.
    InnerHeight(u16) = WA_InnerHeight;
    /// `WA_MinWidth`: the least width the user can size to; 0 for the opening width.
    MinWidth(u16) = WA_MinWidth;
    /// `WA_MinHeight`: the least height; 0 for the opening height.
    MinHeight(u16) = WA_MinHeight;
    /// `WA_MaxWidth`: the greatest width; 0 for the opening width, `!0` for no limit.
    MaxWidth(u16) = WA_MaxWidth;
    /// `WA_MaxHeight`: the greatest height; 0 for the opening height, `!0` for no limit.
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

    /// The screen's `RastPort`, for graphics.library. It is not layered: what
    /// is drawn through it is not clipped to the screen's windows.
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
/// after the window has closed.
pub struct Window<'a> {
    intuition: &'a Library,
    window: NonNull<t::Window>,
    /// The copy the window's `Title` points to, or NULL.
    title: Cell<*mut u8>,
    /// The copy the window's `ScreenTitle` points to, or NULL.
    screen_title: Cell<*mut u8>,
}

impl<'a> Window<'a> {
    /// Wraps a window obtained elsewhere, which this value then owns.
    ///
    /// # Safety
    /// `window` must be a window this task opened and nothing else closes,
    /// with no menu strip, with a `UserPort` that is NULL or the one
    /// Intuition made for it, no message from that port still unreplied, and
    /// title strings and a screen that live for `'a`. The guard does not
    /// free the titles the window has now.
    pub unsafe fn from_raw(intuition: &'a Library, window: NonNull<t::Window>) -> Self {
        Self { intuition, window, title: Cell::new(core::ptr::null_mut()), screen_title: Cell::new(core::ptr::null_mut()) }
    }

    /// The window, for raw vector calls.
    pub fn as_raw(&self) -> NonNull<t::Window> { self.window }

    /// Gives up the window without closing it. The copies of its titles are
    /// never freed, so the window stays valid for as long as it is open.
    pub fn into_raw(self) -> NonNull<t::Window> {
        let window = self.window;
        core::mem::forget(self);
        window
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
    pub fn get_msg(&self) -> Option<IntuiMessage<'_>> {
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
}

impl Drop for Window<'_> {
    fn drop(&mut self) {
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
    /// dual-playfield display mode (`OSERR_UNKNOWNMODE`), and, before V39, a
    /// depth that is not 1 to 8 (`OSERR_TOODEEP`).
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
        let twice = tags.iter().filter(|tag| tag.ti_Tag == t::SA_Title).count() > 1;
        // SAFETY: only `ScreenTag::Title` makes this tag, from a string borrowed past this call.
        let title = unsafe { own_title(&mut list, t::SA_Title) }.map_err(|()| if twice { 0 } else { t::OSERR_NOMEM })?;
        let own = [t::TagItem { ti_Tag: t::SA_ErrorCode, ti_Data: &raw mut error as u32 }, t::TagItem { ti_Tag: t::TAG_MORE, ti_Data: list.as_ptr() as u32 }];
        // SAFETY: the list is terminated and lives through the call; its
        // only pointers are a writable ULONG, a static pen array and a
        // title the guard keeps until the screen has closed.
        match NonNull::new(unsafe { OpenScreenTagList(self.as_raw(), core::ptr::null(), own.as_ptr()) }) {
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
            Some(window) => Some(Window { intuition: self, window, title: Cell::new(title), screen_title: Cell::new(screen_title) }),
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
    pub fn RefreshWindowFrame(&self, window: &Window<'_>) {
        // SAFETY: the window is open and this is not between BeginRefresh and
        // EndRefresh, which no safe method calls.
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
