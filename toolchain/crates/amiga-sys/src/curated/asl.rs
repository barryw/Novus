// Reviewed methods of the asl.library handle. Each replaces the method
// ndkgen would generate for the vector of the same name; the raw vector stays.
// Reviewed against the NDK 3.2 asl.doc Autodocs.

use core::ffi::CStr;
use core::marker::PhantomData;
use core::ptr::NonNull;

/// The most tags one [`Library::AslRequest`] takes.
const MAX_TAGS: usize = 48;

/// Tags as offsets from `ASL_TB`, where the three kinds of requester share a number.
const PRIVATE_IDCMP: u32 = t::ASLFR_PrivateIDCMP - t::ASL_TB;
const SLEEP_WINDOW: u32 = t::ASLFR_SleepWindow - t::ASL_TB;
const INITIAL_WIDTH: u32 = t::ASLFR_InitialWidth - t::ASL_TB;
const INITIAL_HEIGHT: u32 = t::ASLFR_InitialHeight - t::ASL_TB;
const POSITIVE_TEXT: u32 = t::ASLFR_PositiveText - t::ASL_TB;
const NEGATIVE_TEXT: u32 = t::ASLFR_NegativeText - t::ASL_TB;

/// The type of a typed tag: implemented by [`FileTag`], [`FontTag`] and
/// [`ScreenModeTag`] and by nothing else.
pub trait RequestTag: sealed::Tag {}

mod sealed {
    /// A `repr(transparent)` wrapper of a `TagItem` whose data, where it is
    /// a pointer, is valid for the wrapper's lifetime: a NUL-terminated
    /// string for the text tags, an open window of this task for the window tag.
    pub unsafe trait Tag {
        /// The kind of requester the tags are for.
        const KIND: super::RequestType;
    }
}

/// Defines a tag type with the tags all three kinds of requester have.
macro_rules! request_tag {
    ($(#[$doc:meta])* $type:ident, $kind:ident, $prefix:literal) => {
        $(#[$doc])*
        #[derive(Clone, Copy)]
        #[repr(transparent)]
        pub struct $type<'c>(t::TagItem, PhantomData<&'c ()>);

        // SAFETY: transparent over TagItem; the constructors keep the rule on pointers.
        unsafe impl sealed::Tag for $type<'_> {
            const KIND: RequestType = RequestType::$kind;
        }
        impl RequestTag for $type<'_> {}

        impl<'c> $type<'c> {
            fn new(tag: t::Tag, data: u32) -> Self { Self(t::TagItem { ti_Tag: tag, ti_Data: data }, PhantomData) }

            #[doc = concat!("`", $prefix, "_Window`: the parent window; the requester opens on its screen. It must be given again in every later request on the same requester, which otherwise would still point to it: a request without it is refused. A window that is simple refresh or has no IDCMP port gets `", $prefix, "_PrivateIDCMP`, which the Autodoc demands for the first and does not define the lack of for the second.")]
            pub fn Window(window: &'c crate::intuition::Window<'_>) -> Self {
                Self::new(t::ASLFR_Window, window.as_raw().as_ptr() as u32)
            }

            #[doc = concat!("`", $prefix, "_TitleText`: the title of the requester's window.")]
            pub fn TitleText(text: &'c CStr) -> Self { Self::new(t::ASLFR_TitleText, text.as_ptr() as u32) }

            #[doc = concat!("`", $prefix, "_PositiveText`: the label of the positive gadget, \"OK\" by default. Before V38, which allows 6 characters, a longer one is left out.")]
            pub fn PositiveText(text: &'c CStr) -> Self { Self::new(t::ASLFR_PositiveText, text.as_ptr() as u32) }

            #[doc = concat!("`", $prefix, "_NegativeText`: the label of the negative gadget, \"Cancel\" by default. Before V38, which allows 6 characters, a longer one is left out.")]
            pub fn NegativeText(text: &'c CStr) -> Self { Self::new(t::ASLFR_NegativeText, text.as_ptr() as u32) }

            #[doc = concat!("`", $prefix, "_PubScreenName`: the public screen to open on, in place of the window's. V38.")]
            pub fn PubScreenName(name: &'c CStr) -> Self { Self::new(t::ASLFR_PubScreenName, name.as_ptr() as u32) }

            #[doc = concat!("`", $prefix, "_InitialLeftEdge`: the suggested left edge of the requester.")]
            pub fn InitialLeftEdge(value: i16) -> Self { Self::new(t::ASLFR_InitialLeftEdge, value as u32) }

            #[doc = concat!("`", $prefix, "_InitialTopEdge`: the suggested top edge of the requester.")]
            pub fn InitialTopEdge(value: i16) -> Self { Self::new(t::ASLFR_InitialTopEdge, value as u32) }

            #[doc = concat!("`", $prefix, "_InitialWidth`: the suggested width of the requester, 1 to 32767; any other is refused. V38 for a font requester.")]
            pub fn InitialWidth(value: u16) -> Self { Self::new(t::ASLFR_InitialWidth, value as u32) }

            #[doc = concat!("`", $prefix, "_InitialHeight`: the suggested height of the requester, 1 to 32767; any other is refused. V38 for a font requester.")]
            pub fn InitialHeight(value: u16) -> Self { Self::new(t::ASLFR_InitialHeight, value as u32) }

            #[doc = concat!("`", $prefix, "_PrivateIDCMP`: the requester gets an IDCMP port of its own and does not share the parent window's, whose messages a sharing requester swallows. Before V38 this is the `PRIVATEIDCMP` flag.")]
            pub fn PrivateIDCMP(value: bool) -> Self { Self::new(t::ASLFR_PrivateIDCMP, value as u32) }

            #[doc = concat!("`", $prefix, "_SleepWindow`: the parent window shows a busy pointer and takes no input meanwhile. Only passed on as true in a request that also gives the window. V38.")]
            pub fn SleepWindow(value: bool) -> Self { Self::new(t::ASLFR_SleepWindow, value as u32) }

            #[doc = concat!("`", $prefix, "_PopToFront`: bring the requester's screen to the front while it is open; true when not given. V44.")]
            pub fn PopToFront(value: bool) -> Self { Self::new(t::ASLFR_PopToFront, value as u32) }

            #[doc = concat!("`", $prefix, "_Activate`: open the requester's window active; true when not given. V45.")]
            pub fn Activate(value: bool) -> Self { Self::new(t::ASLFR_Activate, value as u32) }
        }
    };
}

/// Defines the constructors of a typed tag that take one plain value.
macro_rules! value_tags {
    ($type:ty: $($(#[$doc:meta])* $name:ident($value:ty) = $tag:ident;)*) => {
        impl $type {$(
            $(#[$doc])*
            pub fn $name(value: $value) -> Self { Self::new(t::$tag, value as u32) }
        )*}
    };
}

request_tag! {
    /// One option of a file requester, for [`Library::AslRequest`]: the
    /// `ASLFR_` tag of the same name with a value that cannot be wrong for it.
    ///
    /// Texts are borrowed for the call only: the requester gets copies, which
    /// live until it is freed. A tag stays in effect for later requests on
    /// the same requester until it is given again. A tag that the open
    /// asl.library is too old for (the version is in each description) is
    /// left out, since the Autodoc does not say what an older library does
    /// with it; before V38 the options that have a bit in `ASLFR_Flags1` or
    /// `ASLFR_Flags2` are given that way.
    ///
    /// The tags that take hooks, callbacks, parsed patterns, fonts, locales
    /// and screens, the `Flags` tags and the sort tags are left to the raw
    /// vector.
    FileTag, File, "ASLFR"
}

impl<'c> FileTag<'c> {
    /// `ASLFR_InitialFile`: the initial contents of the File gadget.
    pub fn InitialFile(text: &'c CStr) -> Self { Self::new(t::ASLFR_InitialFile, text.as_ptr() as u32) }

    /// `ASLFR_InitialDrawer`: the initial contents of the Drawer gadget.
    pub fn InitialDrawer(text: &'c CStr) -> Self { Self::new(t::ASLFR_InitialDrawer, text.as_ptr() as u32) }

    /// `ASLFR_InitialPattern`: the initial contents of the Pattern gadget, `#?` by default.
    pub fn InitialPattern(text: &'c CStr) -> Self { Self::new(t::ASLFR_InitialPattern, text.as_ptr() as u32) }
}

value_tags! { FileTag<'_>:
    /// `ASLFR_DoSaveMode`: the requester is for saving. Before V38 the `FRF_DOSAVEMODE` flag.
    DoSaveMode(bool) = ASLFR_DoSaveMode;
    /// `ASLFR_DoMultiSelect`: the user may select several files, read with
    /// [`Request::fr_ArgList`]; excludes save mode. Before V38 the `FRF_DOMULTISELECT` flag.
    DoMultiSelect(bool) = ASLFR_DoMultiSelect;
    /// `ASLFR_DoPatterns`: show a Pattern gadget. Before V38 the `FRF_DOPATTERNS` flag.
    DoPatterns(bool) = ASLFR_DoPatterns;
    /// `ASLFR_DrawersOnly`: show drawers only and no File gadget, to choose
    /// a directory. Before V38 the `FRF_DRAWERSONLY` flag.
    DrawersOnly(bool) = ASLFR_DrawersOnly;
    /// `ASLFR_FilterDrawers`: the patterns apply to drawer names too. Before
    /// V38 the `FRF_FILTERDRAWERS` flag.
    FilterDrawers(bool) = ASLFR_FilterDrawers;
    /// `ASLFR_RejectIcons`: do not list `.info` files. V38.
    RejectIcons(bool) = ASLFR_RejectIcons;
    /// `ASLFR_InitialShowVolumes`: open with the list of volumes. V44.
    InitialShowVolumes(bool) = ASLFR_InitialShowVolumes;
}

request_tag! {
    /// One option of a font requester, for [`Library::AslRequest`]: the
    /// `ASLFO_` tag of the same name with a value that cannot be wrong for
    /// it. Texts, versions and the tags left to the raw vector are as for
    /// [`FileTag`]; before V38 the options that have a bit in `ASLFO_Flags`
    /// are given that way.
    FontTag, Font, "ASLFO"
}

impl<'c> FontTag<'c> {
    /// `ASLFO_InitialName`: the initial contents of the Name gadget, such as `topaz.font`.
    pub fn InitialName(text: &'c CStr) -> Self { Self::new(t::ASLFO_InitialName, text.as_ptr() as u32) }

    /// `ASLFO_SampleText`: the text shown in the sample area. The Autodoc
    /// allows 80 characters: a request with a longer one is refused. V45.
    pub fn SampleText(text: &'c CStr) -> Self { Self::new(t::ASLFO_SampleText, text.as_ptr() as u32) }
}

value_tags! { FontTag<'_>:
    /// `ASLFO_InitialSize`: the initial contents of the Size gadget, 8 by
    /// default. Zero is refused.
    InitialSize(u16) = ASLFO_InitialSize;
    /// `ASLFO_InitialStyle`: the initial `FSF_` style flags.
    InitialStyle(u8) = ASLFO_InitialStyle;
    /// `ASLFO_InitialFlags`: the initial `FPF_` flags, `FPF_ROMFONT` by default.
    InitialFlags(u8) = ASLFO_InitialFlags;
    /// `ASLFO_InitialFrontPen`: the initial front pen, 1 by default.
    InitialFrontPen(u8) = ASLFO_InitialFrontPen;
    /// `ASLFO_InitialBackPen`: the initial back pen, 0 by default.
    InitialBackPen(u8) = ASLFO_InitialBackPen;
    /// `ASLFO_InitialDrawMode`: the initial draw mode, `JAM1` by default. V38.
    InitialDrawMode(u8) = ASLFO_InitialDrawMode;
    /// `ASLFO_DoFrontPen`: show the front colour gadget. Before V38 the `FOF_DOFRONTPEN` flag.
    DoFrontPen(bool) = ASLFO_DoFrontPen;
    /// `ASLFO_DoBackPen`: show the back colour gadget. Before V38 the `FOF_DOBACKPEN` flag.
    DoBackPen(bool) = ASLFO_DoBackPen;
    /// `ASLFO_DoStyle`: show the style checkboxes. Before V38 the `FOF_DOSTYLE` flag.
    DoStyle(bool) = ASLFO_DoStyle;
    /// `ASLFO_DoDrawMode`: show the draw mode gadget. Before V38 the `FOF_DODRAWMODE` flag.
    DoDrawMode(bool) = ASLFO_DoDrawMode;
    /// `ASLFO_FixedWidthOnly`: list fixed-width fonts only. Before V38 the `FOF_FIXEDWIDTHONLY` flag.
    FixedWidthOnly(bool) = ASLFO_FixedWidthOnly;
    /// `ASLFO_MinHeight`: the smallest font height offered, 5 by default. Zero is refused.
    MinHeight(u16) = ASLFO_MinHeight;
    /// `ASLFO_MaxHeight`: the largest font height offered, 24 by default. Zero is refused.
    MaxHeight(u16) = ASLFO_MaxHeight;
    /// `ASLFO_MaxFrontPen`: how many pens the front colour gadget offers. V40.
    MaxFrontPen(u8) = ASLFO_MaxFrontPen;
    /// `ASLFO_MaxBackPen`: how many pens the back colour gadget offers. V40.
    MaxBackPen(u8) = ASLFO_MaxBackPen;
}

request_tag! {
    /// One option of a screen mode requester, for [`Library::AslRequest`]:
    /// the `ASLSM_` tag of the same name with a value that cannot be wrong
    /// for it. Texts, versions and the tags left to the raw vector are as
    /// for [`FileTag`]; the requester itself needs V38.
    ScreenModeTag, ScreenMode, "ASLSM"
}

impl ScreenModeTag<'_> {
    /// `ASLSM_InitialOverscanType`: the initial overscan region, `OSCAN_TEXT` by default.
    pub fn InitialOverscanType(region: crate::intuition::Overscan) -> Self { Self::new(t::ASLSM_InitialOverscanType, region as u32) }
}

value_tags! { ScreenModeTag<'_>:
    /// `ASLSM_InitialDisplayID`: the mode selected at first, `LORES_KEY` by default.
    InitialDisplayID(u32) = ASLSM_InitialDisplayID;
    /// `ASLSM_InitialDisplayWidth`: the initial contents of the Width gadget, 640 by default.
    InitialDisplayWidth(u32) = ASLSM_InitialDisplayWidth;
    /// `ASLSM_InitialDisplayHeight`: the initial contents of the Height gadget, 200 by default.
    InitialDisplayHeight(u32) = ASLSM_InitialDisplayHeight;
    /// `ASLSM_InitialDisplayDepth`: the initial setting of the Colors gadget, 2 by default.
    InitialDisplayDepth(u16) = ASLSM_InitialDisplayDepth;
    /// `ASLSM_InitialAutoScroll`: the initial setting of the AutoScroll gadget, true by default.
    InitialAutoScroll(bool) = ASLSM_InitialAutoScroll;
    /// `ASLSM_InitialInfoOpened`: open the mode properties window as well.
    InitialInfoOpened(bool) = ASLSM_InitialInfoOpened;
    /// `ASLSM_InitialInfoLeftEdge`: the left edge of the properties window.
    InitialInfoLeftEdge(i16) = ASLSM_InitialInfoLeftEdge;
    /// `ASLSM_InitialInfoTopEdge`: the top edge of the properties window.
    InitialInfoTopEdge(i16) = ASLSM_InitialInfoTopEdge;
    /// `ASLSM_DoWidth`: show the Width gadget.
    DoWidth(bool) = ASLSM_DoWidth;
    /// `ASLSM_DoHeight`: show the Height gadget.
    DoHeight(bool) = ASLSM_DoHeight;
    /// `ASLSM_DoDepth`: show the Colors gadget.
    DoDepth(bool) = ASLSM_DoDepth;
    /// `ASLSM_DoOverscanType`: show the Overscan Type gadget.
    DoOverscanType(bool) = ASLSM_DoOverscanType;
    /// `ASLSM_DoAutoScroll`: show the AutoScroll gadget.
    DoAutoScroll(bool) = ASLSM_DoAutoScroll;
    /// `ASLSM_PropertyFlags`: the `DIPF_` properties a mode must have, among
    /// those of [`ScreenModeTag::PropertyMask`]; `DIPF_IS_WB` by default.
    PropertyFlags(u32) = ASLSM_PropertyFlags;
    /// `ASLSM_PropertyMask`: the `DIPF_` properties that are looked at; `DIPF_IS_WB` by default.
    PropertyMask(u32) = ASLSM_PropertyMask;
    /// `ASLSM_MinWidth`: the least display width offered, 16 by default.
    MinWidth(u32) = ASLSM_MinWidth;
    /// `ASLSM_MaxWidth`: the greatest display width offered, 16368 by default.
    MaxWidth(u32) = ASLSM_MaxWidth;
    /// `ASLSM_MinHeight`: the least display height offered, 16 by default.
    MinHeight(u32) = ASLSM_MinHeight;
    /// `ASLSM_MaxHeight`: the greatest display height offered, 16384 by default.
    MaxHeight(u32) = ASLSM_MaxHeight;
    /// `ASLSM_MinDepth`: the least depth offered, 1 by default.
    MinDepth(u16) = ASLSM_MinDepth;
    /// `ASLSM_MaxDepth`: the greatest depth offered, 24 by default.
    MaxDepth(u16) = ASLSM_MaxDepth;
}

/// Why [`Library::AslRequest`] did not show the requester. The library was
/// not called and the requester is as it was.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Refused {
    /// The tags are those of another kind of requester.
    WrongType,
    /// More than 48 tags.
    TooManyTags,
    /// A tag has a value its description rules out.
    BadValue,
    /// The requester was given a window in an earlier request and still
    /// points to it: give the window again.
    WindowNotGiven,
    /// No memory for the copy of a text.
    NoMemory,
}

impl core::fmt::Display for Refused {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(match self {
            Refused::WrongType => "tags of another kind of ASL requester",
            Refused::TooManyTags => "too many ASL tags",
            Refused::BadValue => "an ASL tag with a value that is not allowed",
            Refused::WindowNotGiven => "the ASL requester's window was not given again",
            Refused::NoMemory => "no memory for an ASL requester's text",
        })
    }
}

impl core::error::Error for Refused {}

/// The asl.library version that defines a tag, given as its offset from
/// `ASL_TB`, for a kind of requester.
fn since(kind: RequestType, offset: u32) -> u16 {
    match offset {
        INITIAL_WIDTH | INITIAL_HEIGHT if kind == RequestType::Font => 38,
        0..=22 => 36,
        64..=67 => 40,
        124..=131 => 44,
        132 | 133 => 45,
        134..=138 => 46,
        139.. => 47,
        _ => 38,
    }
}

/// The bit a boolean V38 tag has in the pre-V38 flags: in `ASLFR_Flags1` or
/// `ASLFO_Flags` (word 0), or in `ASLFR_Flags2` (word 1).
fn flag(kind: RequestType, tag: t::Tag) -> Option<(usize, t::ULONG)> {
    Some(match (kind, tag) {
        (RequestType::File, t::ASLFR_DoSaveMode) => (0, t::FRF_DOSAVEMODE),
        (RequestType::File, t::ASLFR_DoMultiSelect) => (0, t::FRF_DOMULTISELECT),
        (RequestType::File, t::ASLFR_DoPatterns) => (0, t::FRF_DOPATTERNS),
        (RequestType::File, t::ASLFR_DrawersOnly) => (1, t::FRF_DRAWERSONLY),
        (RequestType::File, t::ASLFR_FilterDrawers) => (1, t::FRF_FILTERDRAWERS),
        (RequestType::Font, t::ASLFO_DoFrontPen) => (0, t::FOF_DOFRONTPEN),
        (RequestType::Font, t::ASLFO_DoBackPen) => (0, t::FOF_DOBACKPEN),
        (RequestType::Font, t::ASLFO_DoStyle) => (0, t::FOF_DOSTYLE),
        (RequestType::Font, t::ASLFO_DoDrawMode) => (0, t::FOF_DODRAWMODE),
        (RequestType::Font, t::ASLFO_FixedWidthOnly) => (0, t::FOF_FIXEDWIDTHONLY),
        _ => return None,
    })
}

/// True for the tags whose data is a text.
fn is_text(kind: RequestType, tag: t::Tag) -> bool {
    matches!(tag, t::ASLFR_TitleText | t::ASLFR_PositiveText | t::ASLFR_NegativeText | t::ASLFR_PubScreenName)
        || (kind == RequestType::File && matches!(tag, t::ASLFR_InitialFile | t::ASLFR_InitialDrawer | t::ASLFR_InitialPattern))
        || (kind == RequestType::Font && matches!(tag, t::ASLFO_InitialName | t::ASLFO_SampleText))
}

/// The kind of requester [`Library::AllocAslRequest`] allocates.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u32)]
pub enum RequestType {
    /// `ASL_FileRequest`: the requester is a `FileRequester`.
    File = t::ASL_FileRequest,
    /// `ASL_FontRequest`: the requester is a `FontRequester`.
    Font = t::ASL_FontRequest,
    /// `ASL_ScreenModeRequest`: the requester is a `ScreenModeRequester`.
    /// Needs asl.library V38.
    ScreenMode = t::ASL_ScreenModeRequest,
}

/// A requester from [`Library::AllocAslRequest`], freed when dropped, or
/// when the program ends if it is forgotten (see [`crate::exit`]).
/// [`Library::AslRequest`] shows it; the methods named after the fields of
/// `FileRequester`, `FontRequester` and `ScreenModeRequester` then read what
/// the user chose. They borrow the requester, so what they return ends
/// before the next request on it and before it is freed.
///
/// The guard owns the copies of the texts given in tags, and frees them
/// after the requester.
pub struct Request<'a> {
    asl: &'a Library,
    requester: NonNull<core::ffi::c_void>,
    kind: RequestType,
    /// The last `AslRequest` returned true: the strings and the argument list are valid.
    chosen: bool,
    /// A request gave the requester a window, to which it still points.
    window: bool,
    /// The last `PrivateIDCMP` and `SleepWindow` asked for.
    private: bool,
    sleep: bool,
    /// The options that are flag bits before V38, as `flag` numbers them.
    flags: [t::ULONG; 2],
    held: crate::exit::Tracked<HeldRequest>,
}

/// A requester to free and the copies of its texts, listed by [`crate::exit`].
struct HeldRequest {
    asl: Base,
    /// The requester, or NULL once [`Request::into_raw`] gave it up.
    requester: *mut core::ffi::c_void,
    /// The copies of texts: blocks from `AllocVec` that start with the
    /// pointer to the next block, followed by the NUL-terminated text.
    copies: *mut u8,
}

impl Drop for HeldRequest {
    fn drop(&mut self) {
        // SAFETY: AllocAslRequest returned the requester, nothing else frees
        // it, and no AslRequest is running on it: that call borrows its guard,
        // and at exit no other task runs. Any task may free a requester.
        unsafe {
            if !self.requester.is_null() {
                FreeAslRequest(self.asl, self.requester);
            }
        }
        while !self.copies.is_null() {
            // SAFETY: a block of `copies` starts with the next block and came
            // from AllocVec; the requester that pointed into it is gone.
            unsafe {
                let next = self.copies.cast::<*mut u8>().read();
                crate::exec::FreeVec(crate::exec_base(), self.copies.cast());
                self.copies = next;
            }
        }
    }
}

/// The size of the link that starts a block of [`HeldRequest::copies`].
const LINK: usize = core::mem::size_of::<*mut u8>();

impl<'a> Request<'a> {
    /// Takes over a requester obtained elsewhere. With no memory to list it,
    /// the requester is freed and the result is `None`.
    ///
    /// # Safety
    /// `requester` must come from `AllocAslRequest` of this library with the
    /// type `kind`, called by this task, and nothing else may free it.
    /// Every string, window, screen, hook, callback and other pointer it was
    /// given in tags must stay valid for as long as this value lives.
    pub unsafe fn from_raw(asl: &'a Library, requester: NonNull<core::ffi::c_void>, kind: RequestType) -> Option<Self> {
        let state = HeldRequest { asl: asl.as_raw(), requester: requester.as_ptr(), copies: core::ptr::null_mut() };
        // SAFETY: the value borrows `asl`; an unlisted state frees the requester when dropped.
        let held = unsafe { crate::exit::Tracked::with_parent(state, asl.parent()) }.ok()?;
        Some(Self { asl, requester, kind, chosen: false, window: false, private: false, sleep: false, flags: [0; 2], held })
    }

    /// The requester, for raw vector calls: a `FileRequester`,
    /// `FontRequester` or `ScreenModeRequester` according to [`Request::kind`].
    pub fn as_raw(&self) -> NonNull<core::ffi::c_void> { self.requester }

    /// The kind of requester this is.
    pub fn kind(&self) -> RequestType { self.kind }

    /// Gives up the requester without freeing it.
    ///
    /// # Safety
    /// Something must free the requester: nothing does at exit. The copies
    /// of the texts it was given are freed when the program ends or this
    /// library handle is dropped, whichever is first: the requester must be
    /// freed before then.
    pub unsafe fn into_raw(self) -> NonNull<core::ffi::c_void> {
        let this = core::mem::ManuallyDrop::new(self);
        // SAFETY: `this` is never dropped, so its state is moved out once.
        let mut held = unsafe { core::ptr::read(&this.held) };
        if held.copies.is_null() {
            core::mem::forget(held.into_inner());
        } else {
            // The copies stay listed, as if their owner were forgotten: the
            // requester still points to them, and nothing else could free them.
            held.requester = core::ptr::null_mut();
            core::mem::forget(held);
        }
        this.requester
    }

    /// A copy of `text` that lives until the requester is freed: an earlier
    /// copy of the same text, or a new one. `None` without memory.
    // ponytail: copies are kept until the drop, because the Autodoc does not
    // say when a requester lets go of a string; a requester reused with ever
    // new texts grows by each. Free replaced copies if ASL's rule is known.
    fn keep(&mut self, text: &CStr) -> Option<*const u8> {
        let mut block = self.held.copies;
        while !block.is_null() {
            // SAFETY: a block of `copies` is a link and a NUL-terminated text.
            unsafe {
                if CStr::from_ptr(block.add(LINK).cast()) == text {
                    return Some(block.add(LINK));
                }
                block = block.cast::<*mut u8>().read();
            }
        }
        let bytes = text.to_bytes_with_nul();
        // SAFETY: AllocVec takes any size and these requirements.
        let block = unsafe { crate::exec::AllocVec(crate::exec_base(), (LINK + bytes.len()) as t::ULONG, t::MEMF_PUBLIC) }.cast::<u8>();
        if block.is_null() {
            return None;
        }
        // SAFETY: the block is new, aligned for a pointer, and has room for both.
        unsafe {
            block.cast::<*mut u8>().write(self.held.copies);
            block.add(LINK).copy_from_nonoverlapping(bytes.as_ptr(), bytes.len());
        }
        self.held.copies = block;
        // SAFETY: within the block.
        Some(unsafe { block.add(LINK) })
    }

    /// A string field of a requester of `kind`, once the user has chosen.
    fn text(&self, kind: RequestType, field: impl FnOnce() -> *const u8) -> Option<&CStr> {
        if self.kind != kind || !self.chosen {
            return None;
        }
        let text = field();
        // SAFETY: after a successful request the requester's strings are
        // NUL-terminated and valid until the next request or the free, both
        // of which need the requester mutably or by value.
        (!text.is_null()).then(|| unsafe { CStr::from_ptr(text.cast()) })
    }

    /// The requester as a `FileRequester`. Its public fields exist in every version.
    fn fr(&self) -> *const t::FileRequester { self.requester.as_ptr().cast() }

    /// `fr_File`: the contents of the File gadget. `None` unless this is a
    /// file requester and the last [`Library::AslRequest`] returned true.
    pub fn fr_File(&self) -> Option<&CStr> {
        // SAFETY: the requester is a live FileRequester when the closure runs.
        self.text(RequestType::File, || unsafe { (*self.fr()).fr_File })
    }

    /// `fr_Drawer`: the contents of the Drawer gadget; `None` as for [`Request::fr_File`].
    pub fn fr_Drawer(&self) -> Option<&CStr> {
        // SAFETY: the requester is a live FileRequester when the closure runs.
        self.text(RequestType::File, || unsafe { (*self.fr()).fr_Drawer })
    }

    /// `fr_Pattern`: the contents of the Pattern gadget; `None` as for
    /// [`Request::fr_File`], and when the requester has no such gadget.
    pub fn fr_Pattern(&self) -> Option<&CStr> {
        // SAFETY: the requester is a live FileRequester when the closure runs.
        self.text(RequestType::File, || unsafe { (*self.fr()).fr_Pattern })
    }

    /// `fr_ArgList`, `fr_NumArgs` long: the files selected in a requester
    /// with [`FileTag::DoMultiSelect`]. Empty unless this is a file requester
    /// and the last [`Library::AslRequest`] returned true.
    pub fn fr_ArgList(&self) -> ArgList<'_> {
        let mut list = ArgList { next: core::ptr::null(), left: 0, request: PhantomData };
        if self.kind == RequestType::File && self.chosen {
            // SAFETY: the requester is a live FileRequester.
            let (first, count) = unsafe { ((*self.fr()).fr_ArgList, (*self.fr()).fr_NumArgs) };
            if !first.is_null() && count > 0 {
                list.next = first;
                list.left = count as usize;
            }
        }
        list
    }

    /// `fo_Attr`: the font chosen. `None` unless this is a font requester,
    /// the last [`Library::AslRequest`] returned true, and it has a name.
    pub fn fo_Attr(&self) -> Option<crate::intuition::TextAttr<'_>> {
        let font = self.requester.as_ptr().cast::<t::FontRequester>();
        // SAFETY: the requester is a live FontRequester when the closure
        // runs; `fo_Attr` is in every version of it.
        let ta_Name = self.text(RequestType::Font, || unsafe { (*font).fo_Attr.ta_Name })?;
        // SAFETY: as above.
        let attr = unsafe { (*font).fo_Attr };
        Some(crate::intuition::TextAttr { ta_Name, ta_YSize: attr.ta_YSize, ta_Style: attr.ta_Style, ta_Flags: attr.ta_Flags })
    }
}

/// Defines the methods that read a number from the requester's structure.
macro_rules! fields {
    ($($(#[$doc:meta])* $name:ident: $type:ty = $kind:ident, $structure:ident, $version:literal;)*) => {
        impl Request<'_> {$(
            $(#[$doc])*
            pub fn $name(&self) -> Option<$type> {
                // SAFETY: the requester is live and of this kind, and this
                // version of the library has the field.
                (self.kind == RequestType::$kind && self.asl.version() >= $version).then(|| unsafe { (*self.requester.as_ptr().cast::<t::$structure>()).$name })
            }
        )*}
    };
}

// The numbers can be read at any time: before a request they are what the
// requester starts with. `None` for another kind of requester, and before
// the library version given. The NDK 3.2 header gives no version for the
// position and size of the font requester, and its tags for the size are
// V38: all four are read from V38 on.
fields! {
    /// `fr_LeftEdge`: the left edge of the file requester when it closed.
    fr_LeftEdge: t::WORD = File, FileRequester, 36;
    /// `fr_TopEdge`: the top edge of the file requester when it closed.
    fr_TopEdge: t::WORD = File, FileRequester, 36;
    /// `fr_Width`: the width of the file requester when it closed.
    fr_Width: t::WORD = File, FileRequester, 36;
    /// `fr_Height`: the height of the file requester when it closed.
    fr_Height: t::WORD = File, FileRequester, 36;
    /// `fr_NumArgs`: the number of files selected with multi-select.
    fr_NumArgs: t::LONG = File, FileRequester, 36;
    /// `fo_FrontPen`: the front pen chosen.
    fo_FrontPen: t::UBYTE = Font, FontRequester, 36;
    /// `fo_BackPen`: the back pen chosen.
    fo_BackPen: t::UBYTE = Font, FontRequester, 36;
    /// `fo_DrawMode`: the draw mode chosen.
    fo_DrawMode: t::UBYTE = Font, FontRequester, 36;
    /// `fo_LeftEdge`: the left edge of the font requester when it closed. V38.
    fo_LeftEdge: t::WORD = Font, FontRequester, 38;
    /// `fo_TopEdge`: the top edge of the font requester when it closed. V38.
    fo_TopEdge: t::WORD = Font, FontRequester, 38;
    /// `fo_Width`: the width of the font requester when it closed. V38.
    fo_Width: t::WORD = Font, FontRequester, 38;
    /// `fo_Height`: the height of the font requester when it closed. V38.
    fo_Height: t::WORD = Font, FontRequester, 38;
    /// `sm_DisplayID`: the display mode chosen.
    sm_DisplayID: t::ULONG = ScreenMode, ScreenModeRequester, 38;
    /// `sm_DisplayWidth`: the width of the display in pixels.
    sm_DisplayWidth: t::ULONG = ScreenMode, ScreenModeRequester, 38;
    /// `sm_DisplayHeight`: the height of the display in pixels.
    sm_DisplayHeight: t::ULONG = ScreenMode, ScreenModeRequester, 38;
    /// `sm_DisplayDepth`: the number of bitplanes of the display.
    sm_DisplayDepth: t::UWORD = ScreenMode, ScreenModeRequester, 38;
    /// `sm_OverscanType`: the overscan region, an `OSCAN_` value.
    sm_OverscanType: t::UWORD = ScreenMode, ScreenModeRequester, 38;
    /// `sm_AutoScroll`: non-zero when the display should scroll by itself.
    sm_AutoScroll: t::BOOL = ScreenMode, ScreenModeRequester, 38;
    /// `sm_BitMapWidth`: the width for a bitmap of the program's own.
    sm_BitMapWidth: t::ULONG = ScreenMode, ScreenModeRequester, 38;
    /// `sm_BitMapHeight`: the height for a bitmap of the program's own.
    sm_BitMapHeight: t::ULONG = ScreenMode, ScreenModeRequester, 38;
    /// `sm_LeftEdge`: the left edge of the screen mode requester when it closed.
    sm_LeftEdge: t::WORD = ScreenMode, ScreenModeRequester, 38;
    /// `sm_TopEdge`: the top edge of the screen mode requester when it closed.
    sm_TopEdge: t::WORD = ScreenMode, ScreenModeRequester, 38;
    /// `sm_Width`: the width of the screen mode requester when it closed.
    sm_Width: t::WORD = ScreenMode, ScreenModeRequester, 38;
    /// `sm_Height`: the height of the screen mode requester when it closed.
    sm_Height: t::WORD = ScreenMode, ScreenModeRequester, 38;
    /// `sm_InfoOpened`: non-zero when the properties window was open at the end.
    sm_InfoOpened: t::BOOL = ScreenMode, ScreenModeRequester, 38;
    /// `sm_InfoLeftEdge`: the last left edge of the properties window.
    sm_InfoLeftEdge: t::WORD = ScreenMode, ScreenModeRequester, 38;
    /// `sm_InfoTopEdge`: the last top edge of the properties window.
    sm_InfoTopEdge: t::WORD = ScreenMode, ScreenModeRequester, 38;
    /// `sm_InfoWidth`: the last width of the properties window.
    sm_InfoWidth: t::WORD = ScreenMode, ScreenModeRequester, 38;
    /// `sm_InfoHeight`: the last height of the properties window.
    sm_InfoHeight: t::WORD = ScreenMode, ScreenModeRequester, 38;
}

/// The files of a multi-select file requester, from [`Request::fr_ArgList`].
pub struct ArgList<'r> {
    next: *const t::WBArg,
    left: usize,
    request: PhantomData<&'r ()>,
}

impl<'r> Iterator for ArgList<'r> {
    type Item = Arg<'r>;

    fn next(&mut self) -> Option<Arg<'r>> {
        while self.left > 0 {
            // SAFETY: `fr_ArgList` has `fr_NumArgs` entries, of which `left`
            // remain, valid while the requester is borrowed for 'r.
            let arg = unsafe { self.next.read() };
            // SAFETY: within the array or one past it.
            self.next = unsafe { self.next.add(1) };
            self.left -= 1;
            if !arg.wa_Name.is_null() {
                // SAFETY: a NUL-terminated string of the requester's, as above.
                return Some(Arg { wa_Lock: arg.wa_Lock, wa_Name: unsafe { CStr::from_ptr(arg.wa_Name.cast()) } });
            }
        }
        None
    }
}

/// One selected file: a `WBArg` of the requester's.
#[derive(Clone, Copy)]
pub struct Arg<'r> {
    wa_Lock: t::BPTR,
    /// `wa_Name`: the file's name, relative to the lock.
    pub wa_Name: &'r CStr,
}

impl Arg<'_> {
    /// A lock of the program's own on the directory of the file: a
    /// `DupLock` of `wa_Lock`, which belongs to the requester. `None` when
    /// the entry has no lock, it cannot be duplicated, or there is no memory
    /// for the result.
    pub fn wa_Lock<'d>(&self, dos: &'d crate::dos::Library) -> Option<crate::dos::Lock<'d>> {
        if self.wa_Lock.0 == 0 {
            return None;
        }
        // SAFETY: the requester's lock is valid while this value lives, and
        // the caller is the process the requester belongs to.
        let lock = unsafe { crate::dos::DupLock(dos.as_raw(), self.wa_Lock) };
        // SAFETY: DupLock returned a lock nothing else releases.
        if lock.0 == 0 { None } else { unsafe { crate::dos::Lock::from_raw(dos, lock) }.ok() }
    }
}

// Nothing to give back here: the listed state does that. The impl makes the
// compiler keep what this value borrows alive until it is dropped, so the
// library handle cannot be dropped first and free the state under it.
impl Drop for Request<'_> {
    fn drop(&mut self) {}
}

impl Library {
    /// Allocates a requester with default options (`AllocAslRequest` with no
    /// tags). `None` when there is no memory, when the caller is not a
    /// process, and for a screen mode requester before asl.library V38.
    /// Options are given as tags to [`Library::AslRequest`]. The requester
    /// is freed when dropped, or when the program ends if it is forgotten.
    pub fn AllocAslRequest(&self, reqType: RequestType) -> Option<Request<'_>> {
        if !crate::in_process() || (reqType == RequestType::ScreenMode && self.version() < 38) {
            return None;
        }
        // SAFETY: the type is one this library version defines and a NULL tag list is allowed.
        let requester = core::ptr::NonNull::new(unsafe { AllocAslRequest(self.as_raw(), reqType as t::ULONG, core::ptr::null()) })?;
        // SAFETY: the library just allocated it for this task, with no tags.
        unsafe { Request::from_raw(self, requester, reqType) }
    }

    /// Shows a requester and waits for the user (`AslRequest`). `Ok(true)`
    /// when the user chose: the requester's fields then hold the choice.
    /// `Ok(false)` when the user cancelled or the requester could not open;
    /// from V38 the dos handle's `IoErr` is zero for a cancel.
    ///
    /// `tagList` holds [`FileTag`], [`FontTag`] or [`ScreenModeTag`] values,
    /// which must be the kind of the requester. Tags stay in effect for
    /// later requests on the same requester. The call is refused, with the
    /// reason, for tags of another kind, more than 48 tags, a value a tag
    /// rules out, a requester that has had a window which is not given
    /// again, and without memory for the copies of texts. Tags of a later
    /// asl.library than the open one are left out, and V37 gets the options
    /// it has flag bits for as flags: see [`FileTag`].
    ///
    /// The requester is modal: the call returns when the user has answered.
    /// A parent window given with the `Window` tag is borrowed meanwhile; if
    /// it shares its port with the requester its messages are lost.
    ///
    /// ```no_run
    /// use amiga_sys::asl::{FileTag, RequestType};
    /// let asl = amiga_sys::Asl::open(37)?;
    /// let intuition = amiga_sys::Intuition::open(37)?;
    /// let window = intuition.OpenWindowTagList(&[]).ok_or("no window")?;
    /// let mut request = asl.AllocAslRequest(RequestType::File).ok_or("no requester")?;
    /// if asl.AslRequest(&mut request, &[
    ///     FileTag::Window(&window), FileTag::SleepWindow(true), FileTag::TitleText(c"Save as"),
    ///     FileTag::InitialDrawer(c"RAM:"), FileTag::InitialFile(c"notes.txt"), FileTag::DoSaveMode(true),
    /// ])? {
    ///     let drawer = request.fr_Drawer().unwrap_or(c"");
    ///     let file = request.fr_File().unwrap_or(c"");
    /// }
    /// # Ok::<(), Box<dyn core::error::Error>>(())
    /// ```
    pub fn AslRequest<T: RequestTag>(&self, requester: &mut Request<'_>, tagList: &[T]) -> Result<bool, Refused> {
        let kind = requester.kind;
        if T::KIND != kind {
            return Err(Refused::WrongType);
        }
        if tagList.len() > MAX_TAGS {
            return Err(Refused::TooManyTags);
        }
        // SAFETY: a `sealed::Tag` type is a transparent TagItem.
        let tags = unsafe { core::slice::from_raw_parts(tagList.as_ptr().cast::<t::TagItem>(), tagList.len()) };
        let refused = |tag: &t::TagItem| match (kind, tag.ti_Tag) {
            (_, t::ASLFR_InitialWidth | t::ASLFR_InitialHeight) => !(1..=0x7FFF).contains(&tag.ti_Data),
            (RequestType::Font, t::ASLFO_InitialSize | t::ASLFO_MinHeight | t::ASLFO_MaxHeight) => tag.ti_Data == 0,
            // SAFETY: only `FontTag::SampleText` makes this tag, from a string borrowed past this call.
            (RequestType::Font, t::ASLFO_SampleText) => unsafe { CStr::from_ptr(tag.ti_Data as *const core::ffi::c_char) }.to_bytes().len() > 80,
            _ => false,
        };
        if tags.iter().any(refused) {
            return Err(Refused::BadValue);
        }
        // The window the requester will use: the last one given, as far as
        // the checks below go, and whichever ASL takes is open.
        let window = tags.iter().rev().find(|tag| tag.ti_Tag == t::ASLFR_Window).map(|tag| tag.ti_Data as *mut t::Window);
        if requester.window && window.is_none() {
            return Err(Refused::WindowNotGiven);
        }
        let version = self.version();
        let (mut private, mut sleep, mut flags) = (requester.private, requester.sleep, requester.flags);
        // Room for every tag given, the four added below, and `TAG_DONE`.
        let mut list = [t::TagItem { ti_Tag: t::TAG_DONE, ti_Data: 0 }; MAX_TAGS + 5];
        let mut count = 0;
        let mut push = |tag: t::Tag, data: t::ULONG| {
            list[count] = t::TagItem { ti_Tag: tag, ti_Data: data };
            count += 1;
        };
        for tag in tags {
            let offset = tag.ti_Tag - t::ASL_TB;
            if let Some((word, bit)) = flag(kind, tag.ti_Tag) {
                flags[word] = if tag.ti_Data != 0 { flags[word] | bit } else { flags[word] & !bit };
            }
            if offset == PRIVATE_IDCMP {
                private = tag.ti_Data != 0;
            } else if offset == SLEEP_WINDOW {
                sleep = tag.ti_Data != 0;
            } else if since(kind, offset) > version {
                // Left out: this library does not define the tag.
            } else if is_text(kind, tag.ti_Tag) {
                // SAFETY: only the text constructors make these tags, from
                // strings borrowed past this call.
                let text = unsafe { CStr::from_ptr(tag.ti_Data as *const core::ffi::c_char) };
                if version < 38 && matches!(offset, POSITIVE_TEXT | NEGATIVE_TEXT) && text.to_bytes().len() > 6 {
                    continue;
                }
                push(tag.ti_Tag, requester.keep(text).ok_or(Refused::NoMemory)? as t::ULONG);
            } else {
                push(tag.ti_Tag, tag.ti_Data);
            }
        }
        // A requester that shares the port of its parent window needs that
        // window to have one, and loses a simple refresh window its refresh events.
        // SAFETY: only the `Window` constructors make the tag, from a guard
        // of an open window that is borrowed past this call.
        let own_port = private || window.is_some_and(|window| unsafe { (*window).UserPort.is_null() || (*window).Flags & t::WFLG_SIMPLE_REFRESH != 0 });
        if version >= 38 {
            push(t::ASLFR_PrivateIDCMP, own_port as t::ULONG);
            push(t::ASLFR_SleepWindow, (sleep && window.is_some()) as t::ULONG);
        } else {
            // The V37 library has these options as flag bits only.
            let port = if kind == RequestType::Font { t::FOF_PRIVATEIDCMP } else { t::FRF_PRIVATEIDCMP };
            push(t::ASLFR_Flags1, flags[0] | if own_port { port } else { 0 });
            if kind == RequestType::File {
                push(t::ASLFR_Flags2, flags[1]);
            }
        }
        requester.private = private;
        requester.sleep = sleep;
        requester.flags = flags;
        requester.window |= window.is_some();
        requester.chosen = false;
        // SAFETY: the requester is live, of the kind of the tags, used by
        // this call alone, and belongs to this process. The list is
        // terminated and holds tags this library version defines for the
        // kind: numbers, texts the guard keeps until the requester is freed,
        // and a window that is open and borrowed until the call returns,
        // given anew in each request. No hook or callback is set.
        requester.chosen = unsafe { AslRequest(self.as_raw(), requester.requester.as_ptr(), list.as_ptr()) } != 0;
        Ok(requester.chosen)
    }

    /// Frees a requester (`FreeAslRequest`), as dropping it does.
    pub fn FreeAslRequest(&self, requester: Request<'_>) {
        drop(requester);
    }
}
