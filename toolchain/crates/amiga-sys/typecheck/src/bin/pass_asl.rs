//@ pass
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Asl, Bullet, Diskfont, Dos, Icon, Intuition, Workbench};
use amiga_sys::asl::{Arg, FileTag, FontTag, Refused, Request, RequestType, ScreenModeTag};
use amiga_sys::intuition::{Overscan, TextAttr, Window};
use core::ffi::CStr;
use core::ptr::NonNull;

fn guards(asl: &Asl) {
    let file: Option<Request<'_>> = asl.AllocAslRequest(RequestType::File);
    let font = asl.AllocAslRequest(RequestType::Font).unwrap();
    let mode = asl.AllocAslRequest(RequestType::ScreenMode).unwrap();
    let raw: NonNull<core::ffi::c_void> = font.as_raw();
    let kind: RequestType = font.kind();
    asl.FreeAslRequest(font);
    // SAFETY: compile-only.
    let kept = unsafe { mode.into_raw() };
    // SAFETY: compile-only.
    let again = unsafe { Request::from_raw(asl, kept, RequestType::ScreenMode) }.unwrap();
    // The raw vector stays for what the typed tags leave out.
    // SAFETY: compile-only.
    let chosen: bool = unsafe { amiga_sys::asl::AslRequest(asl.as_raw(), again.as_raw().as_ptr(), core::ptr::null()) } != 0;
    drop(again);
}

/// A requester kept in the struct of the window it opens over.
struct App<'a> {
    asl: &'a Asl,
    dos: &'a Dos,
    window: Window<'a>,
    request: Request<'a>,
    names: Vec<std::ffi::CString>,
}

impl App<'_> {
    fn save_as(&mut self, drawer: &CStr, name: &CStr) -> Result<Option<std::ffi::CString>, Refused> {
        let chosen: bool = self.asl.AslRequest(&mut self.request, &[
            FileTag::Window(&self.window), FileTag::SleepWindow(true), FileTag::PrivateIDCMP(true),
            FileTag::TitleText(c"Save as"), FileTag::PositiveText(c"Save"), FileTag::NegativeText(c"Cancel"),
            FileTag::InitialDrawer(drawer), FileTag::InitialFile(name), FileTag::InitialPattern(c"#?.txt"),
            FileTag::DoSaveMode(true), FileTag::DoPatterns(true), FileTag::RejectIcons(true),
        ])?;
        let file: Option<&CStr> = self.request.fr_File();
        let drawer: Option<&CStr> = self.request.fr_Drawer();
        let pattern: Option<&CStr> = self.request.fr_Pattern();
        let place: (Option<i16>, Option<i16>, Option<i16>, Option<i16>) = (self.request.fr_LeftEdge(), self.request.fr_TopEdge(), self.request.fr_Width(), self.request.fr_Height());
        Ok(file.filter(|_| chosen).map(CStr::to_owned))
    }

    fn open_many(&mut self) -> Result<(), Refused> {
        // Texts made for the call need not outlive it: the requester gets copies.
        let title = std::ffi::CString::new("Open").unwrap();
        if self.asl.AslRequest(&mut self.request, &[
            FileTag::Window(&self.window), FileTag::TitleText(&title), FileTag::PubScreenName(c"Workbench"),
            FileTag::DoSaveMode(false), FileTag::DoMultiSelect(true), FileTag::DrawersOnly(false), FileTag::FilterDrawers(false),
            FileTag::InitialLeftEdge(-1), FileTag::InitialTopEdge(10), FileTag::InitialWidth(320), FileTag::InitialHeight(200),
            FileTag::InitialShowVolumes(false), FileTag::PopToFront(true), FileTag::Activate(true),
        ])? {
            let count: Option<i32> = self.request.fr_NumArgs();
            for arg in self.request.fr_ArgList() {
                let arg: Arg<'_> = arg;
                let name: &CStr = arg.wa_Name;
                let lock: Option<amiga_sys::dos::Lock<'_>> = arg.wa_Lock(self.dos);
                self.names.push(name.to_owned());
            }
        }
        Ok(())
    }
}

fn font(asl: &Asl, window: &Window<'_>) -> Result<Option<u16>, Refused> {
    let mut request = asl.AllocAslRequest(RequestType::Font).unwrap();
    let tags = [
        FontTag::Window(window), FontTag::TitleText(c"Font"), FontTag::PositiveText(c"Use"), FontTag::NegativeText(c"No"),
        FontTag::PubScreenName(c"Workbench"), FontTag::SleepWindow(true), FontTag::PrivateIDCMP(false),
        FontTag::InitialLeftEdge(0), FontTag::InitialTopEdge(0), FontTag::InitialWidth(300), FontTag::InitialHeight(180),
        FontTag::InitialName(c"topaz.font"), FontTag::InitialSize(8), FontTag::InitialStyle(0), FontTag::InitialFlags(0),
        FontTag::InitialFrontPen(1), FontTag::InitialBackPen(0), FontTag::InitialDrawMode(0), FontTag::SampleText(c"Sample"),
        FontTag::DoFrontPen(true), FontTag::DoBackPen(true), FontTag::DoStyle(true), FontTag::DoDrawMode(true),
        FontTag::FixedWidthOnly(true), FontTag::MinHeight(6), FontTag::MaxHeight(40), FontTag::MaxFrontPen(4), FontTag::MaxBackPen(4),
        FontTag::PopToFront(true), FontTag::Activate(true),
    ];
    if !asl.AslRequest(&mut request, &tags)? {
        return Ok(None);
    }
    let attr: Option<TextAttr<'_>> = request.fo_Attr();
    let pens: (Option<u8>, Option<u8>, Option<u8>) = (request.fo_FrontPen(), request.fo_BackPen(), request.fo_DrawMode());
    let place: (Option<i16>, Option<i16>, Option<i16>, Option<i16>) = (request.fo_LeftEdge(), request.fo_TopEdge(), request.fo_Width(), request.fo_Height());
    Ok(attr.map(|attr| attr.ta_YSize))
}

fn mode(asl: &Asl) -> Result<Option<u32>, Refused> {
    let mut request = asl.AllocAslRequest(RequestType::ScreenMode).unwrap();
    // No window: the requester opens on the default public screen.
    let chosen = asl.AslRequest(&mut request, &[
        ScreenModeTag::TitleText(c"Screen mode"), ScreenModeTag::InitialDisplayID(t::HIRES_KEY), ScreenModeTag::InitialDisplayWidth(640),
        ScreenModeTag::InitialDisplayHeight(256), ScreenModeTag::InitialDisplayDepth(2), ScreenModeTag::InitialOverscanType(Overscan::Text),
        ScreenModeTag::InitialAutoScroll(true), ScreenModeTag::InitialInfoOpened(false), ScreenModeTag::InitialInfoLeftEdge(0),
        ScreenModeTag::InitialInfoTopEdge(0), ScreenModeTag::DoWidth(true), ScreenModeTag::DoHeight(true), ScreenModeTag::DoDepth(true),
        ScreenModeTag::DoOverscanType(true), ScreenModeTag::DoAutoScroll(true), ScreenModeTag::PropertyFlags(0), ScreenModeTag::PropertyMask(0),
        ScreenModeTag::MinWidth(320), ScreenModeTag::MaxWidth(1280), ScreenModeTag::MinHeight(200), ScreenModeTag::MaxHeight(1024),
        ScreenModeTag::MinDepth(1), ScreenModeTag::MaxDepth(8), ScreenModeTag::InitialWidth(300), ScreenModeTag::InitialHeight(180),
        ScreenModeTag::PrivateIDCMP(true), ScreenModeTag::PositiveText(c"OK"), ScreenModeTag::NegativeText(c"Cancel"),
    ])?;
    let display: (Option<u32>, Option<u32>, Option<u32>, Option<u16>, Option<u16>, Option<i16>) =
        (request.sm_DisplayID(), request.sm_DisplayWidth(), request.sm_DisplayHeight(), request.sm_DisplayDepth(), request.sm_OverscanType(), request.sm_AutoScroll());
    let bitmap: (Option<u32>, Option<u32>) = (request.sm_BitMapWidth(), request.sm_BitMapHeight());
    let place: (Option<i16>, Option<i16>, Option<i16>, Option<i16>) = (request.sm_LeftEdge(), request.sm_TopEdge(), request.sm_Width(), request.sm_Height());
    let info: (Option<i16>, Option<i16>, Option<i16>, Option<i16>, Option<i16>) =
        (request.sm_InfoOpened(), request.sm_InfoLeftEdge(), request.sm_InfoTopEdge(), request.sm_InfoWidth(), request.sm_InfoHeight());
    let refusal: String = Refused::WrongType.to_string();
    Ok(display.0.filter(|_| chosen))
}

fn main() {
    let _ = (guards as fn(_), font as fn(_, _) -> _, mode as fn(_) -> _);
}
