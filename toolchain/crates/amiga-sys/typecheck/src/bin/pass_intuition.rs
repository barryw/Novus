//@ pass
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Graphics, Intuition, Tags};
use amiga_sys::intuition::{BadFormat, DrawInfo, EasyStruct, IBaseLock, IntuiMessage, Overscan, Screen, ScreenTag, Title, Window, WindowTag};
use core::ptr::NonNull;

fn screens<'a>(intuition: &'a Intuition, title: &'a core::ffi::CStr) -> Result<(), t::ULONG> {
    let screen: Screen<'_> = intuition.OpenScreenTagList(&[
        ScreenTag::Title(title), ScreenTag::Left(0), ScreenTag::Top(0), ScreenTag::Width(t::STDSCREENWIDTH as i16),
        ScreenTag::Height(t::STDSCREENHEIGHT as i16), ScreenTag::Depth(2), ScreenTag::DisplayID(t::HIRES_KEY),
        ScreenTag::Overscan(Overscan::Text), ScreenTag::DefaultPens(), ScreenTag::Pens(&[0, 1, 1, 2]), ScreenTag::DetailPen(0), ScreenTag::BlockPen(1), ScreenTag::ShowTitle(true), ScreenTag::Behind(true),
        ScreenTag::Quiet(false), ScreenTag::AutoScroll(false), ScreenTag::FullPalette(false), ScreenTag::WorkbenchFont(true),
    ])?;
    let _: (NonNull<t::Screen>, NonNull<t::RastPort>, NonNull<t::ViewPort>, NonNull<t::Layer_Info>) =
        (screen.as_raw(), screen.rast_port(), screen.view_port(), screen.layer_info());
    let _: (i16, i16, i16, i16) = (screen.left_edge(), screen.top_edge(), screen.width(), screen.height());
    intuition.ScreenToFront(&screen);
    intuition.ScreenToBack(&screen);
    intuition.MoveScreen(&screen, 0, 10);
    intuition.ShowTitle(&screen, false);
    intuition.DisplayBeep(&screen);
    intuition.DisplayBeep(None);
    if let Some(info) = intuition.GetScreenDrawInfo(&screen) {
        let _: (NonNull<t::DrawInfo>, u16, u16, Option<u16>) = (info.as_raw(), info.version(), info.depth(), info.pen(t::TEXTPEN as usize));
        intuition.FreeScreenDrawInfo(info);
    }
    // A window on the screen ends before the screen is closed.
    drop(intuition.OpenWindowTagList(&[WindowTag::Screen(&screen)]));
    match intuition.CloseScreen(screen) {
        Ok(()) => {}
        Err(still_open) => {
            // SAFETY: compile-only.
            let _: NonNull<t::Screen> = unsafe { still_open.into_raw() };
        }
    }
    // A public screen, by name or the default, unlocked by a call or a drop.
    let public = intuition.LockPubScreen(c"Workbench");
    if let Some(default) = intuition.LockPubScreen(None) {
        let _ = intuition.OpenWindowTagList(&[WindowTag::Screen(&default)]);
        intuition.UnlockPubScreen(default);
    }
    // SAFETY: compile-only.
    let _: Option<Screen<'_>> = public.and_then(|public| unsafe { Screen::from_raw(intuition, public.into_raw(), false) });
    Ok(())
}

fn windows<'a>(intuition: &'a Intuition, exec: &Exec, title: &'a core::ffi::CStr, zoom: &'a [i16; 4]) -> Option<()> {
    let mut window: Window<'_> = intuition.OpenWindowTagList(&[
        WindowTag::Title(title), WindowTag::ScreenTitle(c"static"), WindowTag::PubScreenName(c"Workbench"),
        WindowTag::PubScreenFallBack(true), WindowTag::IDCMP(t::IDCMP_CLOSEWINDOW | t::IDCMP_NEWSIZE), WindowTag::Zoom(zoom),
        WindowTag::Left(-1), WindowTag::Top(0), WindowTag::Width(320), WindowTag::Height(100), WindowTag::DetailPen(0), WindowTag::BlockPen(1),
        WindowTag::InnerWidth(300), WindowTag::InnerHeight(80), WindowTag::MinWidth(0), WindowTag::MinHeight(0),
        WindowTag::MaxWidth(!0), WindowTag::MaxHeight(!0), WindowTag::AutoAdjust(true), WindowTag::MouseQueue(5),
        WindowTag::RptQueue(3), WindowTag::SizeGadget(true), WindowTag::SizeBRight(true), WindowTag::SizeBBottom(false),
        WindowTag::DragBar(true), WindowTag::DepthGadget(true), WindowTag::CloseGadget(true), WindowTag::Backdrop(false),
        WindowTag::Borderless(false), WindowTag::Activate(true), WindowTag::RMBTrap(false), WindowTag::ReportMouse(false),
        WindowTag::GimmeZeroZero(false), WindowTag::SimpleRefresh(true), WindowTag::SmartRefresh(false),
        WindowTag::NoCareRefresh(true), WindowTag::MenuHelp(false),
    ])?;
    let _: (NonNull<t::Window>, NonNull<t::RastPort>, NonNull<t::ViewPort>, NonNull<t::Screen>, Option<NonNull<t::MsgPort>>) =
        (window.as_raw(), window.rast_port(), window.view_port(), window.screen(), window.user_port());
    let _: (i16, i16, i16, i16, u32, u32) = (window.left_edge(), window.top_edge(), window.width(), window.height(), window.flags(), window.idcmp_flags());
    let _: NonNull<t::ViewPort> = intuition.ViewPortAddress(&window);
    let _: bool = intuition.SetWindowTitles(&window, Title::Text(title), Title::Keep);
    let _: bool = intuition.SetWindowTitles(&window, Title::Blank, Title::Text(c"static"));
    intuition.MoveWindow(&window, 1, -1);
    intuition.SizeWindow(&window, -1, 1);
    intuition.ChangeWindowBox(&window, 0, 0, 100, 50);
    intuition.ZipWindow(&window);
    intuition.WindowToFront(&window);
    intuition.WindowToBack(&window);
    intuition.RefreshWindowFrame(&window);
    intuition.ReportMouse(true, &window);
    intuition.ClearPointer(&window);
    let _: bool = intuition.WindowLimits(&window, 50, 30, !0, 0);
    let _: Option<u16> = intuition.SetMouseQueue(&window, 5);
    if let Some(v39) = intuition.v39() {
        v39.SetWindowPointerA(&window, true, true);
        v39.HelpControl(&window, true);
        // A level has the older reviewed methods too.
        v39.WindowToFront(&window);
    }
    // Messages are replied by their drop, or by name; then the events may change.
    exec.Wait(window.signal_mask());
    while let Some(message) = window.get_msg() {
        let _: (u32, u16, u16, t::APTR, i16, i16, u32, u32) = (message.class(), message.code(), message.qualifier(), message.address(),
            message.mouse_x(), message.mouse_y(), message.seconds(), message.micros());
        let _: NonNull<t::IntuiMessage> = message.as_raw();
        message.reply();
    }
    let _: bool = intuition.ModifyIDCMP(&mut window, 0);
    // A requester, with and without a window and event flags.
    let text = EasyStruct { title: None, text: c"100%% done", gadgets: c"OK|Cancel" };
    let mut events = t::IDCMP_DISKINSERTED;
    let _: Result<i32, BadFormat> = intuition.EasyRequestArgs(&window, &text, &mut events);
    let _ = intuition.EasyRequestArgs(None, &EasyStruct { title: Some(title), ..text }, None);
    // SAFETY: compile-only.
    let again: Window<'_> = unsafe { Window::from_raw(intuition, window.into_raw()) }?;
    intuition.CloseWindow(again);
    Some(())
}

// Titles are copied: the texts and the zoom box may go once the call returns,
// and a window or screen may be returned from where its titles were made.
fn titles(intuition: &Intuition) -> Option<(Window<'_>, Screen<'_>)> {
    let window;
    let screen;
    {
        let title = std::ffi::CString::new("run-time").unwrap();
        let zoom = [0, 0, 100, 50];
        let tag: WindowTag<'_, '_> = WindowTag::Title(&title);
        window = intuition.OpenWindowTagList(&[tag, WindowTag::ScreenTitle(&title), WindowTag::PubScreenName(&title), WindowTag::Zoom(&zoom)])?;
        let tag: ScreenTag<'_> = ScreenTag::Title(&title);
        screen = intuition.OpenScreenTagList(&[tag]).ok()?;
    }
    {
        let title = std::ffi::CString::new("run-time").unwrap();
        intuition.SetWindowTitles(&window, Title::Text(&title), Title::Text(&title));
    }
    intuition.WindowToFront(&window);
    Some((window, screen))
}

/// The palette a screen opens with, its RastPort and bitmap, and the font a window keeps.
fn drawing<'a>(intuition: &'a Intuition, gfx: &'a Graphics, colours: &[t::ColorSpec], wide: &[[u32; 3]]) -> Option<Window<'a>> {
    let screen = intuition.OpenScreenTagList(&[ScreenTag::Depth(2), ScreenTag::Colors(colours), ScreenTag::Colors32(wide), ScreenTag::Pens(&[0, 1])]).ok()?;
    {
        let rp: amiga_sys::graphics::RastPort<'_> = screen.rport(gfx)?;
        let bitmap: amiga_sys::graphics::BitMap<'_> = screen.bitmap(gfx)?;
        let _: (bool, bool, Option<u32>) = (rp.is_read_only(), bitmap.is_read_only(), gfx.ReadPixel(&rp, 0, 0));
        let own = gfx.InitBitMap(2, 64, 16)?;
        let _: Option<i32> = gfx.BltBitMap(&bitmap, 0, 0, &own, 0, 0, 64, 16, 0xC0, 0xFF);
        let _: bool = gfx.ClipBlit(&rp, 0, 0, &gfx.InitRastPort(&own)?, 0, 0, 64, 16, 0xC0);
    }
    let attr: amiga_sys::graphics::FontAttr = screen.rast_port_font()?;
    let _: amiga_sys::intuition::TextAttr<'_> = (&attr).into();
    drop(screen);
    let mut window = intuition.OpenWindowTagList(&[WindowTag::MaxWidth(WindowTag::NO_LIMIT), WindowTag::MaxHeight(WindowTag::NO_LIMIT)])?;
    let _: bool = intuition.WindowLimits(&window, 0, 0, WindowTag::NO_LIMIT, WindowTag::NO_LIMIT);
    let before: Option<amiga_sys::graphics::TextFont<'_>> = window.set_font(gfx.OpenFont(attr.ta_Name(), attr.ta_YSize, attr.ta_Style, attr.ta_Flags)?);
    let _: Option<&amiga_sys::graphics::TextFont<'_>> = window.font();
    let _: Option<i16> = gfx.TextLength(&window.rport(gfx), b"in the window's font");
    let taken: Option<amiga_sys::graphics::TextFont<'_>> = window.take_font();
    window.set_font(taken?);
    // The window owns the font: it leaves the function with it.
    Some(window)
}

fn rest(intuition: &Intuition) {
    let _: (u32, u32) = intuition.CurrentTime();
    let _: Option<t::Rectangle> = intuition.QueryOverscan(t::HIRES_KEY, Overscan::Max);
    let _: (t::Preferences, t::Preferences) = (intuition.GetPrefs(), intuition.GetDefPrefs());
    // Vectors the review table marks safe.
    let _: (bool, bool, bool, u32) = (intuition.DoubleClick(0, 0, 0, 1), intuition.WBenchToFront(), intuition.WBenchToBack(), intuition.OpenWorkBench());
    let _: (Option<NonNull<t::View>>, i32, i32) = (intuition.ViewAddress(), intuition.RethinkDisplay(), intuition.RemakeDisplay());
    // SAFETY: compile-only.
    let lock: Option<IBaseLock<'_>> = unsafe { intuition.LockIBase() };
    if let Some(lock) = lock {
        intuition.UnlockIBase(lock);
    }
}

fn boopsi<'a>(exec: &'a Exec, intuition: &'a Intuition, windows: &'a amiga_sys::Window, layout: &'a amiga_sys::Layout, button: &'a amiga_sys::Button, chooser: &'a amiga_sys::Chooser, menus: amiga_sys::gadtools::Menus<'a>) -> Option<()> {
    use amiga_sys::intuition::{Attr, BoxAttr, Class, ClassKind, Handle, Labels, Method, Object, ObjectTag, Orientation, Position, StringAttr};
    let root: Class<'static> = Class::public(c"rootclass")?;
    let plain: Object<'_> = intuition.NewObjectA(root, [])?;
    let _: (ClassKind, NonNull<core::ffi::c_void>) = (plain.kind(), plain.as_raw());
    intuition.DisposeObject(plain);
    // Texts are copied: a tag list can be built from short-lived strings.
    let pressed: Handle;
    let press = {
        let label = std::ffi::CString::new("_Press").unwrap();
        intuition.NewObjectA(button.BUTTON_GetClass()?, vec![ObjectTag::GA_ID(1), ObjectTag::GA_RelVerify(true), ObjectTag::GA_Text(&label)])?
    };
    pressed = press.handle();
    let mut labels = chooser.NewList()?;
    labels.AddTail(chooser.AllocChooserNodeA(c"One")?).ok()?;
    let choice = intuition.NewObjectA(chooser.CHOOSER_GetClass()?, [ObjectTag::CHOOSER_PopUp(true), ObjectTag::CHOOSER_Labels(labels), ObjectTag::CHOOSER_Selected(0)])?;
    let chosen = choice.handle();
    let group = intuition.NewObjectA(layout.LAYOUT_GetClass()?, [
        ObjectTag::LAYOUT_Orientation(Orientation::Vertical),
        ObjectTag::LAYOUT_AddChild(press),
        ObjectTag::CHILD_WeightedHeight(0),
        ObjectTag::LAYOUT_AddChild(choice),
    ])?;
    let port = exec.CreateMsgPort()?;
    let mut window = intuition.NewObjectA(windows.WINDOW_GetClass()?, [
        ObjectTag::WA(WindowTag::Title(c"Title")),
        ObjectTag::WA(WindowTag::IDCMP(t::IDCMP_CLOSEWINDOW | t::IDCMP_MENUPICK)),
        ObjectTag::WINDOW_Position(Position::CenterScreen),
        ObjectTag::WINDOW_IconifyGadget(true),
        ObjectTag::WINDOW_AppPort(port),
        ObjectTag::WINDOW_Layout(group),
    ])?;
    let top = window.handle();
    let opened: &Window<'_> = window.WM_OPEN()?;
    intuition.WindowToFront(opened);
    let _: Result<(), amiga_sys::gadtools::Menus<'_>> = window.SetMenuStrip(menus);
    let mask: u32 = intuition.GetAttr(Attr::WINDOW_SigMask, &window, top)? | window.app_port()?.signal_mask();
    while let Some((result, code)) = window.WM_HANDLEINPUT() {
        let (_, _): (u32, u16) = (result & t::WMHI_CLASSMASK, code);
    }
    let _: Option<u32> = intuition.SetGadgetAttrsA(&mut window, pressed, [ObjectTag::GA_Disabled(true)]);
    let _: Option<u32> = intuition.SetAttrsA(&mut window, top, [ObjectTag::WA(WindowTag::Title(c"Other"))]);
    let _: Option<u32> = intuition.GetAttr(Attr::CHOOSER_Selected, &window, chosen);
    let mut buffer = [0u8; 32];
    let _: Option<&core::ffi::CStr> = window.GetAttrString(StringAttr::STRINGA_TextVal, pressed, &mut buffer);
    let _: Option<t::IBox> = window.GetAttrBox(BoxAttr::SPACE_AreaBox, pressed);
    if let Some(Labels::Chooser(list)) = window.labels(chosen) {
        let _: usize = list.len();
    }
    if let Some(Labels::Chooser(list)) = window.take_labels(chosen) {
        let _: Option<u32> = intuition.SetGadgetAttrsA(&mut window, chosen, [ObjectTag::CHOOSER_Labels(list)]);
    }
    let _: Option<u32> = intuition.v39()?.DoGadgetMethodA(&mut window, chosen, Method::LBM_SORT { lbs_Column: 0, reverse: false });
    let _: Option<amiga_sys::gadtools::Menus<'_>> = window.ClearMenuStrip();
    let _: Option<u32> = window.DoMethodA(top, Method::WM_ICONIFY);
    let _: Option<&Window<'_>> = window.WM_OPEN();
    let _: Option<u32> = window.DoMethodA(top, Method::WM_CLOSE);
    let _: Option<&Window<'_>> = window.window();
    // SAFETY: compile-only.
    unsafe {
        let _: Option<u32> = intuition.SetAttrsA(&mut window, top, [ObjectTag::raw(t::WINDOW_HintInfo, 0)]);
        let raw = window.into_raw();
        let again = Object::from_raw(intuition, raw, ClassKind::Window)?;
        let other = Object::from_raw(intuition, raw, ClassKind::Other)?;
        let mut again = again;
        again.adopt(other);
        let _ = Class::from_raw(NonNull::dangling()).as_raw();
    }
    Some(())
}

fn requests(intuition: &Intuition, window: &Window<'_>) -> Result<(), amiga_sys::intuition::BadFormat> {
    use amiga_sys::intuition::SysRequest;
    let text = EasyStruct { title: None, text: c"Working...", gadgets: c"Stop" };
    let request: SysRequest<'_> = intuition.BuildEasyRequestArgs(window, &text, t::IDCMP_DISKINSERTED)?;
    let (_, _, _): (Option<i32>, u32, Option<NonNull<t::Window>>) = (request.answer(), request.signal_mask(), request.as_raw());
    let mut idcmp = 0;
    let _: Option<i32> = intuition.SysReqHandler(&request, &mut idcmp, false);
    let _: Option<i32> = intuition.SysReqHandler(&request, None, true);
    intuition.FreeSysRequest(request);
    // SAFETY: compile-only; the requester is taken back below.
    if let Some(raw) = unsafe { intuition.BuildEasyRequestArgs(None, &text, 0)?.into_raw() } {
        // SAFETY: compile-only.
        drop(unsafe { SysRequest::from_raw(intuition, raw) });
    }
    Ok(())
}

fn main() {}
