//! intuition.library: the reviewed screen, window, message and requester
//! methods, on a screen of the check's own that opens behind the others.

use crate::Check;
use amiga_sys::intuition::{BadFormat, EasyStruct, Overscan, ScreenTag, Title, WindowTag};
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Intuition};
use std::ffi::CStr;

/// Waits up to five seconds for the window to have this left, top, width and
/// height, replying every message that arrives. True when it got there and a
/// message of `class` was among them.
fn settled(dos: &Dos, window: &amiga_sys::intuition::Window<'_>, class: u32, place: (i16, i16, i16, i16)) -> bool {
    let mut told = false;
    for _ in 0..125 {
        while let Some(message) = window.get_msg() {
            told |= message.class() == class;
        }
        if told && (window.left_edge(), window.top_edge(), window.width(), window.height()) == place {
            return true;
        }
        dos.Delay(2);
    }
    false
}

pub fn check() -> Check {
    let Ok(intuition) = Intuition::open(37) else {
        println!("skipped");
        return Ok(());
    };
    let failed = |error: amiga_sys::OpenError| error.to_string();
    let exec = Exec::open(37).map_err(failed)?;
    let dos = Dos::open(37).map_err(failed)?;
    let task = exec.FindTask(None).ok_or("no task")?;
    // SAFETY: the calling task's own structure; one field is read.
    let signals = || unsafe { (*task.as_ptr()).tc_SigAlloc };
    // SAFETY: IntuitionBase is read under its lock, and nothing else is called while it is held.
    let screen_listed = |screen: std::ptr::NonNull<t::Screen>| unsafe {
        let lock = intuition.LockIBase();
        let mut listed = (*intuition.as_raw()).FirstScreen;
        while !listed.is_null() && listed != screen.as_ptr() {
            listed = (*listed).NextScreen;
        }
        intuition.UnlockIBase(lock);
        !listed.is_null()
    };

    // Vectors marked safe.
    ensure!(intuition.DoubleClick(10, 0, 10, 0) && !intuition.DoubleClick(10, 0, 110, 0));
    ensure!(intuition.ViewAddress().is_some());
    ensure!(intuition.OpenWorkBench() != 0);
    ensure!(intuition.WBenchToBack() && intuition.WBenchToFront());
    let (rethought, remade) = (intuition.RethinkDisplay(), intuition.RemakeDisplay());
    ensure!(intuition.version() < 39 || (rethought == 0 && remade == 0));

    // Time and preferences.
    let (seconds, micros) = intuition.CurrentTime();
    ensure!(micros < 1_000_000);
    dos.Delay(60);
    let later = intuition.CurrentTime();
    ensure!(later > (seconds, micros) && later.0 - seconds < 10);
    let (defaults, current) = (intuition.GetDefPrefs(), intuition.GetPrefs());
    ensure!(defaults.FontHeight == 8 || defaults.FontHeight == 9);
    ensure!(defaults.DoubleClick.tv_micro < 1_000_000 && current.DoubleClick.tv_micro < 1_000_000);
    ensure!(defaults.PointerMatrix == intuition.GetDefPrefs().PointerMatrix);

    // Overscan regions: the text region starts at 0,0 and lies inside the maximum.
    let text = intuition.QueryOverscan(t::LORES_KEY, Overscan::Text).ok_or("no text overscan")?;
    ensure!(text.MinX == 0 && text.MinY == 0 && text.MaxX > 0 && text.MaxY > 0);
    for region in [Overscan::Standard, Overscan::Max, Overscan::Video] {
        let wider = intuition.QueryOverscan(t::LORES_KEY, region).ok_or("no overscan")?;
        ensure!(wider.MaxX - wider.MinX >= text.MaxX && wider.MaxY - wider.MinY >= text.MaxY);
    }
    println!("ndk: intuition: overscan of an unknown mode: {}", intuition.QueryOverscan(t::INVALID_ID as u32, Overscan::Text).is_some());

    // A public screen lock counts as a visitor until it is dropped.
    let workbench = intuition.LockPubScreen(c"Workbench").ok_or("LockPubScreen failed")?;
    // SAFETY: the public screen list is read under its lock and nothing else is called meanwhile.
    let visitors = |screen: std::ptr::NonNull<t::Screen>| unsafe {
        let list = intuition.LockPubScreenList().ok_or("LockPubScreenList failed")?;
        let mut node = (*list.as_ptr()).lh_Head.cast::<t::PubScreenNode>();
        let mut count = None;
        while !(*node).psn_Node.ln_Succ.is_null() {
            if (*node).psn_Screen == screen.as_ptr() {
                count = Some((*node).psn_VisitorCount);
            }
            node = (*node).psn_Node.ln_Succ.cast();
        }
        intuition.UnlockPubScreenList();
        count.ok_or("screen not in the public screen list")
    };
    let raw_workbench = workbench.as_raw();
    let held = visitors(raw_workbench)?;
    ensure!(workbench.width() >= 320 && workbench.height() >= 200);
    ensure!(intuition.LockPubScreen(c"no such screen").is_none());
    {
        let default = intuition.LockPubScreen(None).ok_or("LockPubScreen(NULL) failed")?;
        ensure!(default.as_raw() == raw_workbench && visitors(raw_workbench)? == held + 1);
        intuition.UnlockPubScreen(default);
        ensure!(visitors(raw_workbench)? == held);
    }
    drop(workbench);
    ensure!(visitors(raw_workbench)? == held - 1);

    // Screens that cannot be opened say why; odd sizes and depths fail or open, and close.
    println!("ndk: intuition: screens");
    let unknown = intuition.OpenScreenTagList(&[ScreenTag::DisplayID(t::INVALID_ID as u32), ScreenTag::Behind(true)]).err().ok_or("unknown mode opened")?;
    println!("ndk: intuition: unknown mode refused with {unknown}");
    ensure!(unknown == t::OSERR_UNKNOWNMODE || unknown == t::OSERR_NOMONITOR);
    for depth in 0..=9 {
        match intuition.OpenScreenTagList(&[ScreenTag::Depth(depth), ScreenTag::DisplayID(t::HIRES_KEY), ScreenTag::Behind(true)]) {
            Ok(screen) => {
                let raw = screen.as_raw();
                // SAFETY: the screen is open; its bitmap's depth is read. Kickstart 3.0 opens depth 0 with its default.
                ensure!(depth == 0 || unsafe { (*raw.as_ptr()).BitMap.Depth } == depth);
                ensure!(intuition.CloseScreen(screen).is_ok() && !screen_listed(raw));
            }
            Err(code) => println!("ndk: intuition: depth {depth} refused with {code}"),
        }
    }
    for odd in [
        [ScreenTag::Depth(0), ScreenTag::Behind(true)],
        [ScreenTag::Depth(255), ScreenTag::Behind(true)],
        [ScreenTag::Width(0), ScreenTag::Height(0)],
        [ScreenTag::Width(i16::MAX), ScreenTag::Height(i16::MAX)],
        [ScreenTag::Width(-2), ScreenTag::Height(-2)],
        [ScreenTag::Left(i16::MIN), ScreenTag::Top(i16::MAX)],
    ] {
        let tags = [odd[0], odd[1], ScreenTag::Behind(true), ScreenTag::Quiet(true)];
        match intuition.OpenScreenTagList(&tags) {
            Ok(screen) => {
                let raw = screen.as_raw();
                ensure!(intuition.CloseScreen(screen).is_ok() && !screen_listed(raw));
            }
            Err(code) => println!("ndk: intuition: odd screen refused with {code}"),
        }
    }

    let title = c"novus ndk check";
    let signals_before = signals();
    let screen = intuition.OpenScreenTagList(&[
        ScreenTag::Title(title), ScreenTag::Depth(2), ScreenTag::DefaultPens(), ScreenTag::Behind(true),
        ScreenTag::DisplayID(t::HIRES_KEY), ScreenTag::Overscan(Overscan::Text), ScreenTag::ShowTitle(true),
        ScreenTag::AutoScroll(false), ScreenTag::FullPalette(false), ScreenTag::WorkbenchFont(false), ScreenTag::Quiet(false),
        ScreenTag::Width(t::STDSCREENWIDTH as i16), ScreenTag::Height(t::STDSCREENHEIGHT as i16),
    ]).map_err(|code| format!("OpenScreenTagList failed: {code}"))?;
    let raw_screen = screen.as_raw();
    ensure!(screen_listed(raw_screen));
    let hires = intuition.QueryOverscan(t::HIRES_KEY, Overscan::Text).ok_or("no hires overscan")?;
    ensure!(screen.width() == hires.MaxX + 1 && screen.height() == hires.MaxY + 1);
    // SAFETY: the screen is open; its fields are read.
    unsafe {
        let opened = raw_screen.as_ptr();
        ensure!(CStr::from_ptr((*opened).DefaultTitle.cast()) == title && (*opened).FirstWindow.is_null());
        ensure!(screen.rast_port().as_ptr() == &raw mut (*opened).RastPort);
        ensure!(screen.view_port().as_ptr() == &raw mut (*opened).ViewPort);
        ensure!(screen.layer_info().as_ptr() == &raw mut (*opened).LayerInfo);
        ensure!((*opened).Flags as u32 & t::SCREENTYPE == t::CUSTOMSCREEN);
    }
    {
        let info = intuition.GetScreenDrawInfo(&screen).ok_or("GetScreenDrawInfo failed")?;
        ensure!(info.version() >= 1 && info.depth() == 2);
        ensure!(info.pen(t::DETAILPEN as usize).is_some() && info.pen(t::SHADOWPEN as usize).is_some() && info.pen(10_000).is_none());
        // SAFETY: the structure is valid while the guard lives.
        ensure!(unsafe { (*info.as_raw().as_ptr()).dri_NumPens } >= 9);
        intuition.FreeScreenDrawInfo(info);
        ensure!(intuition.GetScreenDrawInfo(&screen).is_some());
    }
    intuition.ShowTitle(&screen, false);
    intuition.ShowTitle(&screen, true);
    intuition.MoveScreen(&screen, 0, 20);
    ensure!(screen.top_edge() == 20 && screen.left_edge() == 0);
    intuition.MoveScreen(&screen, i16::MIN, i16::MIN);
    ensure!(screen.top_edge() == 0);
    intuition.DisplayBeep(&screen);
    intuition.DisplayBeep(None);
    intuition.ScreenToFront(&screen);
    intuition.ScreenToBack(&screen);

    // Windows: what cannot open is refused.
    println!("ndk: intuition: windows");
    ensure!(intuition.OpenWindowTagList(&[WindowTag::PubScreenName(c"no such screen")]).is_none());
    ensure!(intuition.OpenWindowTagList(&[WindowTag::Screen(&screen), WindowTag::Width(30_000), WindowTag::Height(30_000), WindowTag::AutoAdjust(false)]).is_none());
    for odd in [
        [WindowTag::Width(0), WindowTag::Height(0)],
        [WindowTag::Width(u16::MAX), WindowTag::Height(u16::MAX)],
        [WindowTag::InnerWidth(u16::MAX), WindowTag::InnerHeight(0)],
        [WindowTag::Left(i16::MIN), WindowTag::Top(i16::MAX)],
        [WindowTag::MinWidth(u16::MAX), WindowTag::MaxHeight(1)],
        [WindowTag::MouseQueue(0), WindowTag::RptQueue(u16::MAX)],
        [WindowTag::Width(1), WindowTag::Height(1)],
        [WindowTag::Width(0), WindowTag::InnerHeight(10)],
        [WindowTag::InnerWidth(0), WindowTag::InnerHeight(0)],
    ] {
        for adjust in [false, true] {
            let opened = intuition.OpenWindowTagList(&[WindowTag::Screen(&screen), odd[0], odd[1], WindowTag::AutoAdjust(adjust)]);
            // SAFETY: the screen is open; its window list is read.
            ensure!(opened.is_some() != unsafe { (*raw_screen.as_ptr()).FirstWindow.is_null() });
            drop(opened);
            // SAFETY: as above.
            ensure!(unsafe { (*raw_screen.as_ptr()).FirstWindow.is_null() });
        }
    }
    {
        // With no tags, and as a visitor by name with a fallback: on the default public screen.
        let plain = intuition.OpenWindowTagList(&[]).ok_or("plain window failed")?;
        ensure!(plain.screen() == raw_workbench && plain.user_port().is_none() && plain.signal_mask() == 0 && plain.get_msg().is_none());
        let visitor = intuition.OpenWindowTagList(&[WindowTag::PubScreenName(c"no such screen"), WindowTag::PubScreenFallBack(true), WindowTag::Width(100), WindowTag::Height(40)]);
        ensure!(visitor.ok_or("fallback window failed")?.screen() == raw_workbench);
        let named = intuition.OpenWindowTagList(&[WindowTag::PubScreenName(c"Workbench"), WindowTag::Width(100), WindowTag::Height(40)]).ok_or("named window failed")?;
        ensure!(visitors(raw_workbench)? == held + 1);
        drop(named);
        drop(plain);
    }
    ensure!(visitors(raw_workbench)? == held - 1 && signals() == signals_before);

    // A screen with a window on it does not close, and the guard comes back.
    // Only a window taken out of its guard can be open then; it is the caller's to close.
    let kept = intuition.OpenWindowTagList(&[WindowTag::Screen(&screen), WindowTag::Width(100), WindowTag::Height(40)]).ok_or("window failed")?.into_raw();
    let Err(screen) = intuition.CloseScreen(screen) else {
        return Err("a screen with a window closed".into());
    };
    ensure!(screen.as_raw() == raw_screen && screen_listed(raw_screen));
    // SAFETY: into_raw gave up the open window, which is closed here once.
    unsafe { amiga_sys::intuition::CloseWindow(intuition.as_raw(), kept.as_ptr()) };

    // A window on the check's screen, its list of tags longer than one chunk.
    let zoom = [10, 10, 120, 50];
    let screen_title = c"novus ndk check: active";
    let mut window = intuition.OpenWindowTagList(&[
        WindowTag::Screen(&screen), WindowTag::Title(title), WindowTag::ScreenTitle(screen_title), WindowTag::Zoom(&zoom),
        WindowTag::Left(40), WindowTag::Top(30), WindowTag::MinWidth(100), WindowTag::MinHeight(40),
        WindowTag::MaxWidth(!0), WindowTag::MaxHeight(!0), WindowTag::SizeGadget(true), WindowTag::SizeBRight(true),
        WindowTag::SizeBBottom(false), WindowTag::DragBar(true), WindowTag::DepthGadget(true), WindowTag::CloseGadget(true),
        WindowTag::Backdrop(false), WindowTag::Borderless(false), WindowTag::Activate(false), WindowTag::RMBTrap(true),
        WindowTag::ReportMouse(false), WindowTag::GimmeZeroZero(false), WindowTag::SmartRefresh(true), WindowTag::NoCareRefresh(true),
        WindowTag::MenuHelp(false), WindowTag::AutoAdjust(false), WindowTag::MouseQueue(4), WindowTag::RptQueue(2),
        WindowTag::PubScreenFallBack(false), WindowTag::IDCMP(t::IDCMP_CHANGEWINDOW | t::IDCMP_LONELYMESSAGE),
        WindowTag::Width(300), WindowTag::Height(80),
    ]).ok_or("OpenWindowTagList failed")?;
    let raw_window = window.as_raw();
    ensure!(signals() != signals_before);
    ensure!((window.left_edge(), window.top_edge(), window.width(), window.height()) == (40, 30, 300, 80));
    ensure!(window.screen() == raw_screen && window.view_port() == screen.view_port() && intuition.ViewPortAddress(&window) == screen.view_port());
    ensure!(window.idcmp_flags() == t::IDCMP_CHANGEWINDOW && window.user_port().is_some() && window.signal_mask() & signals() != 0);
    let wanted = t::WFLG_SIZEGADGET | t::WFLG_DRAGBAR | t::WFLG_DEPTHGADGET | t::WFLG_CLOSEGADGET | t::WFLG_RMBTRAP | t::WFLG_NOCAREREFRESH;
    ensure!(window.flags() & (wanted | t::WFLG_BACKDROP | t::WFLG_BORDERLESS | t::WFLG_REPORTMOUSE | t::WFLG_GIMMEZEROZERO) == wanted);
    // SAFETY: the window is open; its fields are read.
    let titles = || unsafe { ((*raw_window.as_ptr()).Title.cast_const(), (*raw_window.as_ptr()).ScreenTitle.cast_const()) };
    ensure!(titles() == (title.as_ptr().cast(), screen_title.as_ptr().cast()));
    // SAFETY: as above.
    ensure!(unsafe { (*raw_window.as_ptr()).RPort } == window.rast_port().as_ptr() && unsafe { (*raw_screen.as_ptr()).FirstWindow } == raw_window.as_ptr());

    let other = c"another title";
    intuition.SetWindowTitles(&window, Title::Text(other), Title::Keep);
    ensure!(titles() == (other.as_ptr().cast(), screen_title.as_ptr().cast()));
    intuition.SetWindowTitles(&window, Title::Keep, Title::Blank);
    ensure!(titles() == (other.as_ptr().cast(), std::ptr::null()));
    intuition.SetWindowTitles(&window, Title::Blank, Title::Text(title));
    ensure!(titles() == (std::ptr::null(), title.as_ptr().cast()));

    // Limits: out of range is refused, the rest still set; !0 is "no limit".
    ensure!(intuition.WindowLimits(&window, 50, 30, 400, 200));
    ensure!(!intuition.WindowLimits(&window, 301, 0, 0, 100));
    ensure!(intuition.WindowLimits(&window, 0, 0, !0, !0));
    // SAFETY: the window is open; its fields are read.
    ensure!(unsafe { ((*raw_window.as_ptr()).MinWidth, (*raw_window.as_ptr()).MaxWidth, (*raw_window.as_ptr()).MaxHeight) } == (50, !0, !0));
    ensure!(intuition.SetMouseQueue(&window, 9) == Some(4) && intuition.SetMouseQueue(&window, u16::MAX) == Some(9));
    intuition.ReportMouse(true, &window);
    ensure!(window.flags() & t::WFLG_REPORTMOUSE != 0);
    intuition.ReportMouse(false, &window);
    ensure!(window.flags() & t::WFLG_REPORTMOUSE == 0);
    intuition.ClearPointer(&window);
    if let Some(v39) = intuition.v39() {
        v39.SetWindowPointerA(&window, true, true);
        v39.SetWindowPointerA(&window, true, false);
        v39.SetWindowPointerA(&window, false, false);
        v39.HelpControl(&window, true);
        v39.HelpControl(&window, false);
    } else {
        println!("ndk: intuition: V39 methods skipped");
    }

    // Deferred changes arrive as messages; each is replied by its drop.
    println!("ndk: intuition: messages");
    intuition.ChangeWindowBox(&window, 20, 15, 200, 60);
    ensure!(settled(&dos, &window, t::IDCMP_CHANGEWINDOW, (20, 15, 200, 60)));
    intuition.MoveWindow(&window, 5, -5);
    ensure!(settled(&dos, &window, t::IDCMP_CHANGEWINDOW, (25, 10, 200, 60)));
    intuition.SizeWindow(&window, 10, 10);
    ensure!(settled(&dos, &window, t::IDCMP_CHANGEWINDOW, (25, 10, 210, 70)));
    intuition.ZipWindow(&window);
    ensure!(settled(&dos, &window, t::IDCMP_CHANGEWINDOW, (10, 10, 120, 50)));
    // Out of range: limited or dropped, never applied as given.
    intuition.ChangeWindowBox(&window, i16::MIN, i16::MAX, i16::MAX, i16::MIN);
    intuition.MoveWindow(&window, i16::MAX, i16::MAX);
    intuition.SizeWindow(&window, i16::MIN, i16::MIN);
    intuition.WindowToBack(&window);
    intuition.WindowToFront(&window);
    intuition.RefreshWindowFrame(&window);
    dos.Delay(25);
    while window.get_msg().is_some() {}
    ensure!(window.left_edge() >= 0 && window.top_edge() >= 0 && window.left_edge() + window.width() <= screen.width() && window.top_edge() + window.height() <= screen.height());
    ensure!(window.width() >= 50 && window.height() >= 30);

    // A message holds what Intuition sent, and the port goes and comes with the flags.
    intuition.ChangeWindowBox(&window, 30, 30, 150, 60);
    let mut held_message = None;
    for _ in 0..125 {
        held_message = window.get_msg();
        if held_message.is_some() && (window.left_edge(), window.width()) == (30, 150) {
            break;
        }
        held_message = None;
        dos.Delay(2);
    }
    let held_message = held_message.ok_or("no IDCMP_CHANGEWINDOW message")?;
    ensure!(held_message.class() == t::IDCMP_CHANGEWINDOW && held_message.micros() < 1_000_000 && held_message.seconds() >= later.0);
    // SAFETY: the message is not yet replied; its fields are read.
    ensure!(unsafe { (*held_message.as_raw().as_ptr()).IDCMPWindow } == raw_window.as_ptr());
    let _ = (held_message.code(), held_message.qualifier(), held_message.address(), held_message.mouse_x(), held_message.mouse_y());
    held_message.reply();
    let port_signal = window.signal_mask();
    ensure!(intuition.ModifyIDCMP(&mut window, 0));
    ensure!(window.user_port().is_none() && window.signal_mask() == 0 && window.get_msg().is_none() && signals() == signals_before);
    ensure!(intuition.ModifyIDCMP(&mut window, t::IDCMP_NEWSIZE | t::IDCMP_LONELYMESSAGE | t::IDCMP_WBENCHMESSAGE));
    ensure!(window.idcmp_flags() == t::IDCMP_NEWSIZE && window.signal_mask() != 0 && port_signal != 0);
    intuition.SizeWindow(&window, 4, 4);
    ensure!(settled(&dos, &window, t::IDCMP_NEWSIZE, (30, 30, 154, 64)));

    // Requesters: texts that would read arguments are refused before Intuition sees them.
    println!("ndk: intuition: requester");
    let easy = |text, gadgets| EasyStruct { title: None, text, gadgets };
    for refused in [easy(c"%s", c"OK"), easy(c"100%", c"OK"), easy(c"fine", c"%ld|OK"), easy(c"fine", c""), easy(c"fine", c"Yes\nNo"), easy(c"%%%", c"OK")] {
        ensure!(intuition.EasyRequestArgs(&window, &refused, None) == Err(BadFormat));
    }
    ensure!(BadFormat.to_string() == "requester text has a lone % or no gadget");
    // A real one, ended by Intuition's own timer event instead of a user.
    intuition.ScreenToFront(&screen);
    let mut ended_by = t::IDCMP_INTUITICKS | t::IDCMP_LONELYMESSAGE;
    let long = c"A requester with 100%% of its text given, and a second line\nthat is rather longer than the first one, to make the requester wide";
    let answer = intuition.EasyRequestArgs(&window, &EasyStruct { title: Some(c"novus ndk check"), text: long, gadgets: c"Retry|100%%|Cancel" }, &mut ended_by);
    ensure!(answer == Ok(-1) && ended_by == t::IDCMP_INTUITICKS);
    let mut ended_by = t::IDCMP_INTUITICKS;
    ensure!(intuition.EasyRequestArgs(None, &easy(c"On the default public screen", c"OK"), &mut ended_by) == Ok(-1));
    intuition.ScreenToBack(&screen);

    // Closing gives everything back: the window's signal, the screen's entry.
    intuition.CloseWindow(window);
    // SAFETY: the screen is open; its window list is read.
    ensure!(signals() == signals_before && unsafe { (*raw_screen.as_ptr()).FirstWindow.is_null() });
    ensure!(intuition.CloseScreen(screen).is_ok() && !screen_listed(raw_screen));
    // A dropped screen is closed too.
    let dropped = intuition.OpenScreenTagList(&[ScreenTag::Behind(true)]).map_err(|code| format!("default screen failed: {code}"))?;
    let raw_dropped = dropped.as_raw();
    ensure!(screen_listed(raw_dropped));
    drop(dropped);
    ensure!(!screen_listed(raw_dropped) && visitors(raw_workbench)? == held - 1);
    Ok(())
}
