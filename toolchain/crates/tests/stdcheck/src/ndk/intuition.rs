//! intuition.library: the reviewed screen, window, message and requester
//! methods, on a screen of the check's own that opens behind the others.

use crate::Check;
use amiga_sys::intuition::{Attr, BadFormat, Class, ClassKind, EasyStruct, Method, Object, ObjectTag, Overscan, Position, Screen, ScreenTag, Title, Window, WindowTag};
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Graphics, Intuition};
use std::ffi::{CStr, CString};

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

/// The text at a title pointer of an open window or screen.
///
/// # Safety
/// `title` must be NULL or a NUL-terminated string that lives for `'a`.
unsafe fn title_text<'a>(title: *const u8) -> Option<&'a CStr> {
    // SAFETY: the caller's promise.
    (!title.is_null()).then(|| unsafe { CStr::from_ptr(title.cast()) })
}

/// Overwrites a string's bytes, then frees it: what a title borrowed past
/// its life would read.
fn spoil(title: CString) {
    let mut bytes = title.into_bytes_with_nul();
    bytes.fill(b'#');
    std::hint::black_box(&mut bytes);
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
        let Some(lock) = intuition.LockIBase() else { return None };
        let mut listed = (*intuition.as_raw()).FirstScreen;
        while !listed.is_null() && listed != screen.as_ptr() {
            listed = (*listed).NextScreen;
        }
        intuition.UnlockIBase(lock);
        Some(!listed.is_null())
    };

    // Vectors marked safe.
    ensure!(intuition.DoubleClick(10, 0, 10, 0) && !intuition.DoubleClick(10, 0, 110, 0));
    // The convention keeps D2 and D3 across a call. On the Miggy1200 DoubleClick
    // returned with D2 changed, so every generated vector now treats its argument
    // registers as changed; this reports what the running release does.
    let (d2, d3): (u32, u32);
    // SAFETY: DoubleClick only compares its four arguments.
    unsafe {
        core::arch::asm!(
            "move.l %a6, -(%sp)", "move.l {base}, %a6", "jsr (-102, %a6)", "move.l (%sp)+, %a6",
            base = in(reg) intuition.as_raw() as u32,
            inlateout("d0") 1_000u32 => _, inlateout("d1") 900_000u32 => _,
            inlateout("d2") 1_001u32 => d2, inlateout("d3") 300_000u32 => d3,
            lateout("a0") _, lateout("a1") _,
        );
    }
    println!("ndk: intuition {}: DoubleClick returns D2 {d2} (given 1001), D3 {d3} (given 300000)", intuition.version());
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
                ensure!(intuition.CloseScreen(screen).is_ok() && screen_listed(raw) == Some(false));
            }
            Err(code) => println!("ndk: intuition: depth {depth} refused with {code}"),
        }
    }
    // Dual-playfield modes, which Intuition does not support, are refused by the method.
    for dual in [t::LORESDPF_KEY, t::HIRESDPF2_KEY, t::LORES_KEY | t::PFBA, t::VGAPRODUCTDPF_KEY] {
        ensure!(intuition.OpenScreenTagList(&[ScreenTag::DisplayID(dual), ScreenTag::Behind(true)]).err() == Some(t::OSERR_UNKNOWNMODE));
    }
    // Hold-and-modify and extra-half-brite at every depth: open or refused, and closed.
    for (name, mode) in [("HAM", t::HAM_KEY), ("EHB", t::EXTRAHALFBRITE_KEY)] {
        let mut results = String::new();
        for depth in 1..=8 {
            match intuition.OpenScreenTagList(&[ScreenTag::Depth(depth), ScreenTag::DisplayID(mode), ScreenTag::Behind(true)]) {
                Ok(screen) => {
                    let raw = screen.as_raw();
                    // SAFETY: the screen is open; its bitmap's depth is read.
                    ensure!(unsafe { (*raw.as_ptr()).BitMap.Depth } == depth);
                    dos.Delay(2);
                    ensure!(intuition.CloseScreen(screen).is_ok() && screen_listed(raw) == Some(false));
                    results += " open";
                }
                Err(code) => results += &format!(" {code}"),
            }
        }
        println!("ndk: intuition: {name} at depths 1 to 8:{results}");
    }
    // A list of 64 tags is taken, one of 65 refused; so is a title given twice.
    ensure!(intuition.OpenScreenTagList(&[ScreenTag::Behind(true); 65]).err() == Some(0));
    ensure!(intuition.OpenScreenTagList(&[ScreenTag::Behind(true), ScreenTag::Title(c"one"), ScreenTag::Title(c"two")]).err() == Some(0));
    {
        let full = intuition.OpenScreenTagList(&[ScreenTag::Behind(true); 64]).map_err(|code| format!("64 tags refused: {code}"))?;
        let raw = full.as_raw();
        ensure!(intuition.CloseScreen(full).is_ok() && screen_listed(raw) == Some(false));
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
                ensure!(intuition.CloseScreen(screen).is_ok() && screen_listed(raw) == Some(false));
            }
            Err(code) => println!("ndk: intuition: odd screen refused with {code}"),
        }
    }

    let title = c"novus ndk check";
    let signals_before = signals();
    // The screen keeps a copy of its title: the text given is gone once it is open.
    let given = title.to_owned();
    let screen = intuition.OpenScreenTagList(&[
        ScreenTag::Title(&given), ScreenTag::Depth(2), ScreenTag::DefaultPens(), ScreenTag::Behind(true),
        ScreenTag::DisplayID(t::HIRES_KEY), ScreenTag::Overscan(Overscan::Text), ScreenTag::ShowTitle(true),
        ScreenTag::AutoScroll(false), ScreenTag::FullPalette(false), ScreenTag::WorkbenchFont(false), ScreenTag::Quiet(false),
        ScreenTag::Width(t::STDSCREENWIDTH as i16), ScreenTag::Height(t::STDSCREENHEIGHT as i16),
    ]).map_err(|code| format!("OpenScreenTagList failed: {code}"))?;
    let given_at = given.as_ptr();
    spoil(given);
    let raw_screen = screen.as_raw();
    ensure!(screen_listed(raw_screen) == Some(true));
    // SAFETY: the screen is open; one field is read.
    ensure!(unsafe { (*raw_screen.as_ptr()).DefaultTitle }.cast_const().cast() != given_at);
    // Topaz from ROM as the screen's font, whatever the user prefers.
    for (font, height) in [(ScreenTag::Topaz8(), 8), (ScreenTag::Topaz9(), 9)] {
        let topaz = intuition.OpenScreenTagList(&[font, ScreenTag::Behind(true), ScreenTag::Quiet(true)]).map_err(|code| format!("screen with topaz {height} failed: {code}"))?;
        // SAFETY: the screen is open; its font attribute and RastPort font are read.
        let (name, attr, opened) = unsafe {
            let raw = topaz.as_raw().as_ptr();
            (CStr::from_ptr((*(*raw).Font).ta_Name.cast()).to_owned(), (*(*raw).Font).ta_YSize, (*(*raw).RastPort.Font).tf_YSize)
        };
        println!("ndk: intuition: SA_Font topaz {height}: {name:?} {attr}, RastPort font {opened} high");
        ensure!(name.as_c_str() == c"topaz.font" && attr == height && opened == height);
    }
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
    // Pens: a screen opened with given pens reports them back; a pen its depth has no colour for is refused.
    {
        let wanted: [u16; 13] = [1, 2, 1, 2, 1, 3, 1, 0, 2, 3, 1, 2, 3];
        let penned = intuition.OpenScreenTagList(&[ScreenTag::Depth(2), ScreenTag::Pens(&wanted), ScreenTag::DetailPen(1), ScreenTag::BlockPen(2), ScreenTag::Behind(true), ScreenTag::DisplayID(t::HIRES_KEY)])
            .map_err(|code| format!("OpenScreenTagList with pens failed: {code}"))?;
        // SAFETY: the screen is open; two fields are read.
        ensure!(unsafe { ((*penned.as_raw().as_ptr()).DetailPen, (*penned.as_raw().as_ptr()).BlockPen) } == (1, 2));
        {
            let info = intuition.GetScreenDrawInfo(&penned).ok_or("GetScreenDrawInfo failed")?;
            // SAFETY: the structure is valid while the guard lives.
            let count = usize::from(unsafe { (*info.as_raw().as_ptr()).dri_NumPens });
            let known = if intuition.version() >= 47 { 13 } else if intuition.version() >= 39 { 12 } else { 9 };
            println!("ndk: intuition: DrawInfo version {} with {count} pens", info.version());
            ensure!(count >= known && (0..known).all(|index| info.pen(index) == Some(wanted[index])) && info.pen(count).is_none());
        }
        let on_it = |detail: u8, block: u8| intuition.OpenWindowTagList(&[WindowTag::Screen(&penned), WindowTag::Width(100), WindowTag::Height(40), WindowTag::DetailPen(detail), WindowTag::BlockPen(block)]);
        let window = on_it(3, 2).ok_or("no window with pens")?;
        // SAFETY: the window is open; two fields are read.
        ensure!(unsafe { ((*window.as_raw().as_ptr()).DetailPen, (*window.as_raw().as_ptr()).BlockPen) } == (3, 2));
        ensure!(on_it(4, 2).is_none() && on_it(1, 255).is_none());
        // Without the screen named its depth is not known.
        ensure!(intuition.OpenWindowTagList(&[WindowTag::Width(100), WindowTag::Height(40), WindowTag::DetailPen(0)]).is_none());
    }
    let refused = |tags: &[ScreenTag<'_>]| intuition.OpenScreenTagList(tags).err() == Some(0);
    ensure!(refused(&[ScreenTag::Depth(2), ScreenTag::Pens(&[1, 4])]) && refused(&[ScreenTag::Pens(&[2])]) && refused(&[ScreenTag::Depth(2), ScreenTag::Pens(&[!0])]));
    ensure!(refused(&[ScreenTag::Depth(2), ScreenTag::Pens(&[1]), ScreenTag::Pens(&[1])]) && refused(&[ScreenTag::Depth(2), ScreenTag::DetailPen(4)]) && refused(&[ScreenTag::BlockPen(2)]));
    {
        // No pens given: the new look with the default pens, as `DefaultPens`.
        let plain = intuition.OpenScreenTagList(&[ScreenTag::Depth(2), ScreenTag::Pens(&[]), ScreenTag::Behind(true)]).map_err(|code| format!("OpenScreenTagList with no pens failed: {code}"))?;
        let default = intuition.GetScreenDrawInfo(&screen).ok_or("GetScreenDrawInfo failed")?;
        let info = intuition.GetScreenDrawInfo(&plain).ok_or("GetScreenDrawInfo failed")?;
        ensure!((0..9).all(|index| info.pen(index).is_some() && info.pen(index) == default.pen(index)));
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
        [WindowTag::Zoom(&[0, 0, 0, 40]), WindowTag::Width(100)],
        [WindowTag::Zoom(&[0, 0, 100, 0]), WindowTag::Width(100)],
        [WindowTag::Zoom(&[0, 0, -1, 40]), WindowTag::Height(40)],
        [WindowTag::Zoom(&[!0, !0, 100, i16::MIN]), WindowTag::Height(40)],
        [WindowTag::Title(c"one"), WindowTag::Title(c"two")],
        [WindowTag::ScreenTitle(c"one"), WindowTag::ScreenTitle(c"two")],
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
        // A list of 64 tags is taken, one of 65 refused.
        let mut tags = [WindowTag::Height(40); 65];
        tags[0] = WindowTag::Screen(&screen);
        ensure!(intuition.OpenWindowTagList(&tags).is_none());
        // SAFETY: the screen is open; its window list is read.
        ensure!(intuition.OpenWindowTagList(&tags[..64]).is_some() && unsafe { (*raw_screen.as_ptr()).FirstWindow.is_null() });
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
    // Its title is a copy that stays with it (and is never freed), not the text given.
    let given = c"given up".to_owned();
    // SAFETY: the window is closed below, through the raw vector.
    let kept = unsafe { intuition.OpenWindowTagList(&[WindowTag::Screen(&screen), WindowTag::Title(&given), WindowTag::Width(100), WindowTag::Height(40)]).ok_or("window failed")?.into_raw() };
    spoil(given);
    // SAFETY: the window is open; its title is read.
    ensure!(unsafe { title_text((*kept.as_ptr()).Title) } == Some(c"given up"));
    let Err(screen) = intuition.CloseScreen(screen) else {
        return Err("a screen with a window closed".into());
    };
    ensure!(screen.as_raw() == raw_screen && screen_listed(raw_screen) == Some(true));
    // SAFETY: into_raw gave up the open window, which is closed here once.
    unsafe { amiga_sys::intuition::CloseWindow(intuition.as_raw(), kept.as_ptr()) };

    // Titles are copies the window owns: the texts given are gone once it is open,
    // a new title replaces the copy, and closing gives the memory back.
    println!("ndk: intuition: titles");
    let long = || CString::new("t".repeat(400)).map_err(|error| error.to_string());
    let mut closed_with = [0; 2];
    for free in &mut closed_with {
        let (window_title, active_title) = (long()?, c"run-time screen title".to_owned());
        let window = intuition.OpenWindowTagList(&[
            WindowTag::Screen(&screen), WindowTag::Title(&window_title), WindowTag::ScreenTitle(&active_title),
            WindowTag::Width(200), WindowTag::Height(40), WindowTag::Activate(true),
        ]).ok_or("titled window failed")?;
        let raw = window.as_raw().as_ptr();
        let given_at = (window_title.as_ptr(), active_title.as_ptr());
        spoil(window_title);
        spoil(active_title);
        // SAFETY: the window and its screen are open; their titles are read.
        let titles = || unsafe { (title_text((*raw).Title), title_text((*raw).ScreenTitle)) };
        let shown = || unsafe { (*raw_screen.as_ptr()).Title.cast_const() };
        let copies = || unsafe { ((*raw).Title.cast_const(), (*raw).ScreenTitle.cast_const()) };
        ensure!(titles() == (Some(long()?.as_c_str()), Some(c"run-time screen title")));
        ensure!(copies().0.cast() != given_at.0 && copies().1.cast() != given_at.1);
        // Once the window is active its screen shows the window's screen title.
        let mut active = false;
        for _ in 0..50 {
            active = shown() == copies().1;
            if active {
                break;
            }
            dos.Delay(2);
        }
        ensure!(active);
        let first = copies();
        let (window_title, active_title) = (c"second window title".to_owned(), long()?);
        ensure!(intuition.SetWindowTitles(&window, Title::Text(&window_title), Title::Text(&active_title)));
        spoil(window_title);
        spoil(active_title);
        ensure!(titles() == (Some(c"second window title"), Some(long()?.as_c_str())));
        // The copies before are freed: nothing may still point to them.
        ensure!(copies().0 != first.0 && copies().1 != first.1 && shown() == copies().1);
        ensure!(intuition.SetWindowTitles(&window, Title::Keep, Title::Keep));
        ensure!(titles() == (Some(c"second window title"), Some(long()?.as_c_str())));
        let (last, open_with) = (copies().1, exec.AvailMem(t::MEMF_ANY));
        intuition.CloseWindow(window);
        // SAFETY: the screen is open; its titles are read.
        ensure!(shown() != last && unsafe { (*raw_screen.as_ptr()).Title == (*raw_screen.as_ptr()).DefaultTitle });
        *free = exec.AvailMem(t::MEMF_ANY);
        ensure!(*free >= open_with + 400);
    }
    println!("ndk: intuition: free after each titled window: {closed_with:?}");
    ensure!(closed_with[0].abs_diff(closed_with[1]) < 400);

    // A window on the check's screen, with every kind of tag. Its zoom box is copied too.
    let mut zoom = [10, 10, 120, 50];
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
    zoom.fill(0);
    let raw_window = window.as_raw();
    ensure!(signals() != signals_before);
    ensure!((window.left_edge(), window.top_edge(), window.width(), window.height()) == (40, 30, 300, 80));
    ensure!(window.screen() == raw_screen && window.view_port() == screen.view_port() && intuition.ViewPortAddress(&window) == screen.view_port());
    ensure!(window.idcmp_flags() == t::IDCMP_CHANGEWINDOW && window.user_port().is_some() && window.signal_mask() & signals() != 0);
    let wanted = t::WFLG_SIZEGADGET | t::WFLG_DRAGBAR | t::WFLG_DEPTHGADGET | t::WFLG_CLOSEGADGET | t::WFLG_RMBTRAP | t::WFLG_NOCAREREFRESH;
    ensure!(window.flags() & (wanted | t::WFLG_BACKDROP | t::WFLG_BORDERLESS | t::WFLG_REPORTMOUSE | t::WFLG_GIMMEZEROZERO) == wanted);
    // SAFETY: the window is open; its fields are read.
    let titles = || unsafe { (title_text((*raw_window.as_ptr()).Title), title_text((*raw_window.as_ptr()).ScreenTitle)) };
    ensure!(titles() == (Some(title), Some(screen_title)));
    // SAFETY: as above.
    ensure!(unsafe { (*raw_window.as_ptr()).RPort } == window.rast_port().as_ptr() && unsafe { (*raw_screen.as_ptr()).FirstWindow } == raw_window.as_ptr());

    let other = c"another title";
    ensure!(intuition.SetWindowTitles(&window, Title::Text(other), Title::Keep));
    ensure!(titles() == (Some(other), Some(screen_title)));
    ensure!(intuition.SetWindowTitles(&window, Title::Keep, Title::Blank));
    ensure!(titles() == (Some(other), None));
    ensure!(intuition.SetWindowTitles(&window, Title::Blank, Title::Text(title)));
    ensure!(titles() == (None, Some(title)));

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
    // A pointer of the window's own: refused without lines or with a width
    // out of range. The chip memory copy is freed by the next change.
    ensure!(!intuition.SetPointer(&window, &[], 16, 0, 0) && !intuition.SetPointer(&window, &[[0, 0]], 0, 0, 0) && !intuition.SetPointer(&window, &[[0, 0]], 17, 0, 0));
    let chip = || exec.AvailMem(t::MEMF_CHIP);
    let before = chip();
    for _ in 0..100 {
        ensure!(intuition.SetPointer(&window, &[[0, 0]], 16, 0, 0));
        ensure!(intuition.SetPointer(&window, &[[0x8000, 0], [0xC000, 0x4000], [0xE000, 0]], 3, -1, -1));
        intuition.ClearPointer(&window);
    }
    println!("ndk: intuition: {} bytes of chip memory fewer after 100 rounds of pointers", before.wrapping_sub(chip()) as i32);
    ensure!(chip() + 1000 > before);
    // The window closes with a pointer of its own.
    ensure!(intuition.SetPointer(&window, &[[0, 0]], 16, 0, 0));
    // DOS requesters go to the window's screen, or nowhere, while asked;
    // the process's setting comes back, also from nested calls.
    // SAFETY: the calling task is a process; its own field is read.
    let requester_window = || unsafe { (*task.as_ptr().cast::<t::Process>()).pr_WindowPtr };
    let own = requester_window();
    let (on, off, nested) = amiga_sys::dos::requesters_on(&mut window, |_| {
        (requester_window(), amiga_sys::dos::without_requesters(requester_window), requester_window())
    });
    ensure!(on == raw_window.as_ptr().cast() && off == usize::MAX as t::APTR && nested == on && requester_window() == own);
    // A window closed while it has them, here by another put in its place,
    // takes them back: they never point at a closed window.
    let on_screen = || intuition.OpenWindowTagList(&[WindowTag::Screen(&screen), WindowTag::Width(100), WindowTag::Height(40)]);
    let (mut first, second) = (on_screen().ok_or("first window failed")?, on_screen().ok_or("second window failed")?);
    let (closed, after) = amiga_sys::dos::requesters_on(&mut first, |first| {
        let closed = std::mem::replace(first, second);
        let raw: t::APTR = closed.as_raw().as_ptr().cast();
        drop(closed);
        (raw, requester_window())
    });
    drop(first);
    ensure!(after != closed && after.is_null() && requester_window() == own);
    // Without requesters a volume that is not there is an error at once.
    let missing = amiga_sys::dos::without_requesters(|| dos.Lock(c"NovusNoSuchVolume:", amiga_sys::dos::Access::Read).err());
    println!("ndk: intuition: without requesters, Lock of a missing volume: {missing:?}");
    ensure!(missing.is_some_and(|error| error.code == t::ERROR_DEVICE_NOT_MOUNTED as i32) && requester_window() == own);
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
    // So are texts beyond what fits a 640 by 200 screen: the title given or the window's,
    // a line, the lines, the gadget row, the gadgets. One byte less each is within the bounds.
    let (title_61, line_71, lines_13) = (CString::new("t".repeat(61)).unwrap(), CString::new(format!("short\n{}", "l".repeat(71))).unwrap(), CString::new("\n".repeat(12)).unwrap());
    let (row_49, gadgets_7) = (CString::new("g".repeat(49)).unwrap(), c"1|2|3|4|5|6|7");
    for refused in [
        EasyStruct { title: Some(&title_61), text: c"fine", gadgets: c"OK" },
        easy(&line_71, c"OK"), easy(&lines_13, c"OK"), easy(c"fine", &row_49), easy(c"fine", gadgets_7),
    ] {
        ensure!(intuition.EasyRequestArgs(&window, &refused, None) == Err(BadFormat));
        ensure!(intuition.EasyRequestArgs(None, &refused, None) == Err(BadFormat));
    }
    ensure!(intuition.SetWindowTitles(&window, Title::Text(&title_61), Title::Keep));
    ensure!(intuition.EasyRequestArgs(&window, &easy(c"fine", c"OK"), None) == Err(BadFormat));
    ensure!(intuition.SetWindowTitles(&window, Title::Blank, Title::Keep));
    ensure!(BadFormat.to_string() == "requester text has a lone %, no gadget, or is too long");
    // A real one, ended by Intuition's own timer event instead of a user.
    intuition.ScreenToFront(&screen);
    let mut ended_by = t::IDCMP_INTUITICKS | t::IDCMP_LONELYMESSAGE;
    let long = c"A requester with 100%% of its text given, and a second line\nthat is rather longer than the first one, to make the requester wide";
    let answer = intuition.EasyRequestArgs(&window, &EasyStruct { title: Some(c"novus ndk check"), text: long, gadgets: c"Retry|100%%|Cancel" }, &mut ended_by);
    ensure!(answer == Ok(-1) && ended_by == t::IDCMP_INTUITICKS);
    let mut ended_by = t::IDCMP_INTUITICKS;
    ensure!(intuition.EasyRequestArgs(None, &easy(c"On the default public screen", c"OK"), &mut ended_by) == Ok(-1));

    // A requester the program handles itself. Intuition's timer event ends
    // it as it did the one above; until then there is no answer.
    println!("ndk: intuition: requester guard");
    ensure!(intuition.BuildEasyRequestArgs(&window, &easy(c"%s", c"OK"), 0).is_err());
    ensure!(intuition.BuildEasyRequestArgs(None, &easy(c"fine", gadgets_7), 0).is_err());
    let mut waited = false;
    super::reaction::steady(&dos, 6, || {
        waited = !waited;
        let text = EasyStruct { title: Some(c"novus ndk check"), text: c"A requester that is not waited for", gadgets: c"Stop|Go on" };
        let request = if waited { intuition.BuildEasyRequestArgs(&window, &text, t::IDCMP_INTUITICKS | t::IDCMP_LONELYMESSAGE) } else { intuition.BuildEasyRequestArgs(None, &text, t::IDCMP_INTUITICKS) };
        let request = request.map_err(|error| error.to_string())?;
        let mut ended_by = 0;
        if let Some(answer) = request.answer() {
            // Intuition could not show it: the answer stands in, and no vector is called with it.
            println!("  requester not shown, answer {answer}");
            ensure!((answer == 0 || answer == 1) && request.as_raw().is_none() && request.signal_mask() == 0);
            ensure!(intuition.SysReqHandler(&request, None, false) == Some(answer));
        } else {
            ensure!(request.as_raw().is_some() && request.signal_mask() != 0);
            let mut answer = if waited { intuition.SysReqHandler(&request, &mut ended_by, true) } else { None };
            for _ in 0..250 {
                if answer.is_some() {
                    break;
                }
                dos.Delay(1);
                answer = intuition.SysReqHandler(&request, &mut ended_by, false);
            }
            ensure!(answer == Some(-1) && ended_by == t::IDCMP_INTUITICKS);
        }
        intuition.FreeSysRequest(request);
        Ok(())
    })?;
    intuition.ScreenToBack(&screen);

    // BOOPSI: the classes in Intuition's ROM by name, each made with no
    // attribute and disposed of, with memory given back.
    println!("ndk: intuition: boopsi");
    const ROM: [&CStr; 9] = [c"rootclass", c"icclass", c"modelclass", c"gadgetclass", c"buttongclass", c"frbuttonclass", c"strgclass", c"propgclass", c"groupgclass"];
    ensure!(Class::public(c"window.class").is_none() && Class::public(c"sysiclass").is_none() && Class::public(c"").is_none());
    super::reaction::steady(&dos, 20, || {
        for name in ROM {
            let class = Class::public(name).ok_or("a ROM class is not offered")?;
            ensure!(class.as_raw().is_none());
            let object = intuition.NewObjectA(class, []).ok_or_else(|| format!("NewObjectA {name:?}"))?;
            ensure!(object.kind() == class.kind() && object.handle().as_raw() == object.as_raw() && object.window().is_none());
            intuition.DisposeObject(object);
        }
        // Typed tags on a gadget class: the object is a `struct Gadget`.
        let button = Class::public(c"buttongclass").ok_or("no buttongclass")?;
        let mut gadget = intuition.NewObjectA(button, [ObjectTag::GA_ID(7), ObjectTag::GA_RelVerify(true), ObjectTag::GA_Text(&CString::new("copied").unwrap())]).ok_or("no gadget")?;
        let handle = gadget.handle();
        // SAFETY: an object of a gadget class starts with its `struct Gadget`, read here.
        let id = |gadget: &Object<'_>| unsafe { (*gadget.as_raw().cast::<t::Gadget>().as_ptr()).GadgetID };
        ensure!(handle.kind() == ClassKind::RomGadget && id(&gadget) == 7);
        ensure!(intuition.SetAttrsA(&mut gadget, handle, [ObjectTag::GA_ID(9)]).is_some() && id(&gadget) == 9);
        ensure!(intuition.SetGadgetAttrsA(&mut gadget, handle, [ObjectTag::GA_Text(c"another"), ObjectTag::GA_Disabled(true)]).is_some());
        let read = intuition.GetAttr(Attr::GA_ID, &gadget, handle);
        ensure!(read.is_none() || read == Some(9));
        // Refused, with nothing sent: a tag of another class, alone or after
        // one of this class; a method of another class; too many tags.
        ensure!(intuition.SetAttrsA(&mut gadget, handle, [ObjectTag::WINDOW_Position(Position::TopLeft)]).is_none());
        ensure!(intuition.SetAttrsA(&mut gadget, handle, [ObjectTag::GA_ID(1), ObjectTag::STRINGA_TextVal(c"x")]).is_none() && id(&gadget) == 9);
        ensure!(intuition.GetAttr(Attr::WINDOW_SigMask, &gadget, handle).is_none());
        ensure!(gadget.WM_OPEN().is_none() && gadget.WM_HANDLEINPUT().is_none() && gadget.DoMethodA(handle, Method::WM_CLOSE).is_none());
        ensure!(intuition.NewObjectA(button, (0..49).map(|_| ObjectTag::GA_ID(1))).is_none());
        ensure!(intuition.NewObjectA(button, (0..48).map(|_| ObjectTag::GA_ID(1))).is_some());
        let root = Class::public(c"rootclass").ok_or("no rootclass")?;
        ensure!(intuition.NewObjectA(root, [ObjectTag::GA_ID(1)]).is_none());
        // A handle is good only with the object that owns what it names.
        let other = intuition.NewObjectA(root, []).ok_or("no object")?;
        let stale = other.handle();
        ensure!(intuition.SetAttrsA(&mut gadget, stale, [ObjectTag::GA_ID(1)]).is_none() && intuition.GetAttr(Attr::GA_ID, &gadget, stale).is_none());
        drop(other);
        ensure!(intuition.SetAttrsA(&mut gadget, stale, [ObjectTag::GA_ID(1)]).is_none() && id(&gadget) == 9);
        Ok(())
    })?;
    // Out of its guard and back: the same object, disposed of once.
    let object = intuition.NewObjectA(Class::public(c"rootclass").ok_or("no rootclass")?, []).ok_or("no object")?;
    // SAFETY: the next line takes it back.
    let raw = unsafe { object.into_raw() };
    // SAFETY: the object is this task's, owned by nothing else, and of a class in ROM.
    let object = unsafe { Object::from_raw(&intuition, raw, ClassKind::Other) }.ok_or("no memory")?;
    ensure!(object.as_raw() == raw);
    // amiga.lib's DoMethodA keeps A2, as the C ABI requires of every function:
    // it once loaded the object there without saving the caller's value.
    let (mut message, kept): ([u32; 1], u32) = ([0x7FFF_0000], 0);
    let kept = {
        let mut kept = kept;
        // SAFETY: the object is live; rootclass answers an unknown method with 0.
        unsafe {
            core::arch::asm!(
                "move.l {m},-(%sp)", "move.l {o},-(%sp)", "jsr ({f})", "addq.l #8,%sp",
                f = in(reg_addr) amiga_sys::alib::DoMethodA as *const () as u32,
                m = in(reg_data) message.as_mut_ptr() as u32,
                o = in(reg_data) raw.as_ptr() as u32,
                lateout("d0") _, lateout("d1") _, lateout("a0") _, lateout("a1") _,
                inlateout("a2") 0x5A5A_1234u32 => kept,
            );
        }
        kept
    };
    ensure!(kept == 0x5A5A_1234);
    drop(object);

    // Closing gives everything back: the window's signal, the screen's entry.
    intuition.CloseWindow(window);
    // SAFETY: the screen is open; its window list is read.
    ensure!(signals() == signals_before && unsafe { (*raw_screen.as_ptr()).FirstWindow.is_null() });
    ensure!(intuition.CloseScreen(screen).is_ok() && screen_listed(raw_screen) == Some(false));
    // A dropped screen is closed too.
    let dropped = intuition.OpenScreenTagList(&[ScreenTag::Behind(true)]).map_err(|code| format!("default screen failed: {code}"))?;
    let raw_dropped = dropped.as_raw();
    ensure!(screen_listed(raw_dropped) == Some(true));
    drop(dropped);
    ensure!(screen_listed(raw_dropped) == Some(false) && visitors(raw_workbench)? == held - 1);
    drawing(&intuition, &exec, &dos)
}

/// One colour of an open screen, as `GetRGB4` gives it.
fn colour(gfx: &Graphics, screen: &Screen<'_>, register: i32) -> u32 {
    screen.color_map(gfx).and_then(|map| gfx.GetRGB4(&map, register)).map_or(!0, u32::from)
}

/// The palette a screen opens with, the RastPort and bitmap of a screen, the
/// font a window keeps and the size limits a window opens with.
fn drawing(intuition: &Intuition, exec: &Exec, dos: &Dos) -> Check {
    let Ok(gfx) = Graphics::open(37) else {
        println!("ndk: intuition: no graphics.library, drawing skipped");
        return Ok(());
    };
    println!("ndk: intuition: colours, screen RastPorts, window fonts");
    // The colour map of a screen has a register for every colour the tags may name, in every mode and depth.
    for (name, mode) in [("hires", t::HIRES_KEY), ("lores", t::LORES_KEY), ("HAM", t::HAM_KEY), ("EHB", t::EXTRAHALFBRITE_KEY)] {
        let (mut counts, mut enough) = (String::new(), true);
        for depth in 1..=8u8 {
            let Ok(screen) = intuition.OpenScreenTagList(&[ScreenTag::Depth(depth), ScreenTag::DisplayID(mode), ScreenTag::Behind(true), ScreenTag::Quiet(true)]) else {
                counts += " -";
                continue;
            };
            // SAFETY: the screen is open; its colour map's size is read.
            let count = unsafe { (*(*screen.view_port().as_ptr()).ColorMap).Count };
            counts += &format!(" {count}");
            enough &= usize::from(count) >= if intuition.version() >= 39 { (1usize << depth).clamp(32, 256) } else { 32 };
        }
        println!("ndk: intuition: colour map registers of {name} screens at depths 1 to 8:{counts}");
        ensure!(enough);
    }
    let spec = |index: i16, red: u16, green: u16, blue: u16| t::ColorSpec { ColorIndex: index, Red: red, Green: green, Blue: blue };
    let behind = [ScreenTag::Depth(2), ScreenTag::DisplayID(t::HIRES_KEY), ScreenTag::Behind(true), ScreenTag::Quiet(true)];
    let with = |more: &[ScreenTag<'_>]| intuition.OpenScreenTagList(&[behind.as_slice(), more].concat());
    // Refused before Intuition sees them: a register the colour map has not, a tag twice, more colours than registers.
    ensure!(with(&[ScreenTag::Colors(&[spec(0, 1, 2, 3), spec(32, 1, 2, 3)])]).err() == Some(0));
    ensure!(with(&[ScreenTag::Colors(&[spec(i16::MAX, 1, 2, 3)])]).err() == Some(0));
    ensure!(with(&[ScreenTag::Colors(&[]), ScreenTag::Colors(&[])]).err() == Some(0));
    ensure!(with(&[ScreenTag::Colors32(&[[0; 3]; 33])]).err() == Some(0) && with(&[ScreenTag::Colors32(&[]), ScreenTag::Colors32(&[])]).err() == Some(0));
    let mut free = [0u32; 8];
    for round in 0..free.len() {
        {
            // Colours that are gone once the call returns; an entry with a negative index ends them; only four bits count.
            let screen = {
                let colours = vec![spec(0, 1, 2, 3), spec(3, 15, 0xF8, 0), spec(31, 4, 5, 6), spec(-1, 0, 0, 0), spec(1, 5, 5, 5)];
                let screen = with(&[ScreenTag::Colors(&colours), ScreenTag::Pens(&[1, 0, 1, 2, 1, 3, 1, 0, 2])]).map_err(|code| format!("coloured screen refused: {code}"))?;
                drop(colours);
                screen
            };
            ensure!(colour(&gfx, &screen, 0) == 0x123 && colour(&gfx, &screen, 3) == 0xF80 && colour(&gfx, &screen, 31) == 0x456 && colour(&gfx, &screen, 1) != 0x555);
            drop(screen);
            // 32-bit colours win over the others from V39 on; before, the tag is left out.
            let screen = {
                let (wide, narrow) = (vec![[!0, 0, 0], [0, !0, 0], [0x8000_0000, 0x4000_0000, 0xC000_0000]], vec![spec(0, 1, 2, 3), spec(3, 7, 7, 7)]);
                let screen = with(&[ScreenTag::Colors(&narrow), ScreenTag::Colors32(&wide)]).map_err(|code| format!("coloured screen refused: {code}"))?;
                drop((wide, narrow));
                screen
            };
            let seen = [colour(&gfx, &screen, 0), colour(&gfx, &screen, 1), colour(&gfx, &screen, 2), colour(&gfx, &screen, 3)];
            if intuition.version() >= 39 {
                ensure!(seen == [0xF00, 0x0F0, 0x84C, 0x777]);
            } else {
                ensure!(seen[0] == 0x123 && seen[3] == 0x777);
            }
            ensure!(with(&[ScreenTag::Colors32(&[[0; 3]; 32]), ScreenTag::Colors(&[]), ScreenTag::Colors32(&[])]).err() == Some(0));
            ensure!(with(&[ScreenTag::Colors32(&[[0; 3]; 32])]).is_ok() && with(&[ScreenTag::Colors32(&[]), ScreenTag::Colors(&[])]).is_ok());

            // The screen's bitmap through a RastPort of the program's own: a screen it opened is drawn into and read.
            let (wide, tall) = (screen.width(), screen.height());
            {
                let rp = screen.rport(&gfx).ok_or("no RastPort on the screen")?;
                ensure!(!rp.is_read_only() && rp.as_raw() != screen.rast_port());
                gfx.SetAPen(&rp, 3);
                ensure!(gfx.RectFill(&rp, wide - 8, tall - 4, wide - 1, tall - 1) && gfx.ReadPixel(&rp, wide - 1, tall - 1) == Some(3) && gfx.ReadPixel(&rp, wide - 9, tall - 1) != Some(3));
                ensure!(!gfx.WritePixel(&rp, wide, 0) && gfx.ReadPixel(&rp, 0, tall).is_none());
                let bitmap = screen.bitmap(&gfx).ok_or("the screen's bitmap is not a standard one")?;
                ensure!(!bitmap.is_read_only() && bitmap.depth() == 2 && bitmap.width() >= wide as u32 && bitmap.height() >= tall as u32);
                let copy = gfx.InitBitMap(2, 16, 4).ok_or("InitBitMap failed")?;
                ensure!(gfx.BltBitMap(&bitmap, wide - 16, tall - 4, &copy, 0, 0, 16, 4, 0xC0, 0xFF) == Some(2));
                let copied = gfx.InitRastPort(&copy).ok_or("InitRastPort failed")?;
                ensure!(gfx.ReadPixel(&copied, 7, 3) != Some(3) && gfx.ReadPixel(&copied, 8, 0) == Some(3) && gfx.ReadPixel(&copied, 15, 3) == Some(3));
                // And back into the screen.
                ensure!(gfx.BltBitMap(&copy, 8, 0, &bitmap, wide - 16, tall - 4, 8, 4, 0xC0, 0xFF) == Some(2) && gfx.ReadPixel(&rp, wide - 16, tall - 4) == Some(3));
            }

            // A public screen's is only read: its title bar comes out, nothing goes in.
            {
                let workbench = intuition.LockPubScreen(None).ok_or("no public screen")?;
                let rp = workbench.rport(&gfx).ok_or("no RastPort on the public screen")?;
                ensure!(rp.is_read_only());
                let (bar, across) = (i16::from(workbench.bar_height()) + 1, workbench.width().min(64));
                let pens: Vec<u32> = (0..across).filter_map(|x| gfx.ReadPixel(&rp, x, bar / 2)).collect();
                ensure!(pens.len() == across as usize);
                gfx.SetAPen(&rp, 1);
                gfx.Move(&rp, 0, 8);
                ensure!(!gfx.WritePixel(&rp, 0, 0) && !gfx.RectFill(&rp, 0, 0, 3, 3) && !gfx.Draw(&rp, 5, 5) && !gfx.Text(&rp, b"no"));
                gfx.SetRast(&rp, 1);
                let depth = match workbench.bitmap(&gfx) {
                    Some(bitmap) => {
                        ensure!(bitmap.is_read_only() && bitmap.width() >= workbench.width() as u32);
                        let own = gfx.InitBitMap(bitmap.depth() as i8, 64, 16).ok_or("InitBitMap failed")?;
                        ensure!(gfx.BltBitMap(&own, 0, 0, &bitmap, 0, 0, 16, 4, 0xC0, 0xFF).is_none());
                        ensure!(gfx.BltBitMap(&bitmap, 0, bar / 2, &own, 0, 0, across, 1, 0xC0, 0xFF) == Some(i32::from(bitmap.depth())));
                        let copied = gfx.InitRastPort(&own).ok_or("InitRastPort failed")?;
                        ensure!((0..across).all(|x| gfx.ReadPixel(&copied, x, 0) == Some(pens[x as usize])));
                        // The same row through ClipBlit and through ReadPixelArray8.
                        ensure!(gfx.ClipBlit(&rp, 0, bar / 2, &copied, 0, 8, across, 1, 0xC0) && !gfx.ClipBlit(&copied, 0, 0, &rp, 0, 0, 8, 1, 0xC0));
                        ensure!((0..across).all(|x| gfx.ReadPixel(&copied, x, 8) == Some(pens[x as usize])));
                        let scratch = gfx.InitBitMap(bitmap.depth() as i8, 64, 1).ok_or("InitBitMap failed")?;
                        let temprp = gfx.InitRastPort(&scratch).ok_or("InitRastPort failed")?;
                        let mut row = [0xEEu8; 64];
                        ensure!(gfx.ReadPixelArray8(&rp, 0, (bar / 2) as u16, across as u16 - 1, (bar / 2) as u16, &mut row, &temprp).is_some());
                        ensure!((0..across as usize).all(|x| u32::from(row[x]) == pens[x]));
                        ensure!(!gfx.BltBitMapRastPort(&own, 0, 0, &rp, 0, 0, 8, 1, 0xC0));
                        Some(bitmap.depth())
                    }
                    None => None,
                };
                // Nothing went in.
                ensure!((0..across).all(|x| gfx.ReadPixel(&rp, x, bar / 2) == Some(pens[x as usize])));
                if round == 0 {
                    println!("ndk: intuition: the public screen's title bar read through its RastPort; its bitmap is standard with depth {depth:?}");
                }
            }

            // A window keeps the font it is given: every RastPort guard draws in it.
            let raw_nine = gfx.OpenFont(c"topaz.font", 9, 0, 0).ok_or("no topaz 9")?.as_raw();
            // SAFETY: topaz 9 is in ROM and stays a font; its count of openings is read.
            let openings = || unsafe { (*raw_nine.as_ptr()).tf_Accessors };
            // Before the window is open: Intuition opens a font for each window, which may be this one.
            let closed = openings();
            let mut window = intuition.OpenWindowTagList(&[WindowTag::Screen(&screen), WindowTag::Width(200), WindowTag::Height(60)]).ok_or("no window")?;
            // SAFETY: the window is open; the font of its RastPort is read.
            let font_now = |window: &Window<'_>| unsafe { (*window.rast_port().as_ptr()).Font };
            let opened_with = font_now(&window);
            let nine = gfx.OpenFont(c"topaz.font", 9, 0, 0).ok_or("no topaz 9")?;
            let eight = gfx.OpenFont(c"topaz.font", 8, 0, 0).ok_or("no topaz 8")?;
            ensure!(nine.as_raw() == raw_nine);
            let before = openings();
            ensure!(window.font().is_none() && window.take_font().is_none() && window.set_font(nine).is_none());
            ensure!(font_now(&window) == raw_nine.as_ptr() && window.font().map(|font| font.as_raw()) == Some(raw_nine));
            {
                let rp = window.rport(&gfx);
                ensure!(gfx.TextLength(&rp, b"nine") == Some(40) && gfx.SetFont(&rp, &eight) && gfx.TextLength(&rp, b"nine") == Some(32));
            }
            // The guard's own font is gone with it; the window's stays.
            ensure!(font_now(&window) == raw_nine.as_ptr() && gfx.TextLength(&window.rport(&gfx), b"nine") == Some(40));
            let back = window.take_font().ok_or("the window kept no font")?;
            ensure!(back.as_raw() == raw_nine && font_now(&window) == opened_with && window.font().is_none() && openings() == before);
            ensure!(window.set_font(back).is_none());
            let replaced = window.set_font(gfx.OpenFont(c"topaz.font", 9, 0, 0).ok_or("no topaz 9")?).ok_or("the window kept no font")?;
            ensure!(openings() == before + 1 && replaced.as_raw() == raw_nine);
            drop(replaced);
            ensure!(openings() == before && font_now(&window) == raw_nine.as_ptr());
            // Closing the window closes the font it keeps.
            drop(window);
            ensure!(openings() == closed);
        }
        dos.Delay(5);
        free[round] = exec.AvailMem(t::MEMF_ANY);
    }
    println!("ndk: intuition: free after each round of colours, RastPorts and fonts: {free:?}");
    ensure!(free[3..].iter().all(|after| after.abs_diff(free[2]) < 1024));

    // The size limits a window opens with: none, one below its size, real ones, and no limit at all, which
    // Intuition keeps as the largest UWORD whether it is given as a word or as C's ~0.
    let screen = with(&[]).map_err(|code| format!("screen refused: {code}"))?;
    let limits = |window: std::ptr::NonNull<t::Window>| {
        // SAFETY: the window is open; its limits are read.
        unsafe { ((*window.as_ptr()).MaxWidth, (*window.as_ptr()).MaxHeight) }
    };
    for (limit, kept) in [(0, (200, 60)), (150, (200, 150)), (300, (300, 300)), (20000, (20000, 20000)), (0x8000, (0x8000, 0x8000)), (WindowTag::NO_LIMIT, (!0, !0))] {
        let window = intuition.OpenWindowTagList(&[WindowTag::Screen(&screen), WindowTag::Width(200), WindowTag::Height(60), WindowTag::MaxWidth(limit), WindowTag::MaxHeight(limit)]).ok_or("no window")?;
        if limits(window.as_raw()) != kept {
            return Err(format!("limits of {limit} are {:?}, not {kept:?}", limits(window.as_raw())));
        }
    }
    let tags = amiga_sys::Tags::new().tag(t::WA_CustomScreen, screen.as_raw().as_ptr() as u32).tag(t::WA_Width, 200u32).tag(t::WA_Height, 60u32).tag(t::WA_MaxWidth, !0u32).tag(t::WA_MaxHeight, !0u32);
    // SAFETY: a terminated tag list of values and the address of an open screen; the window is closed again.
    let as_longword = unsafe {
        let window = std::ptr::NonNull::new(amiga_sys::intuition::OpenWindowTagList(intuition.as_raw(), std::ptr::null(), tags.as_ptr())).ok_or("no window")?;
        let kept = limits(window);
        amiga_sys::intuition::CloseWindow(intuition.as_raw(), window.as_ptr());
        kept
    };
    ensure!(as_longword == (!0, !0));
    // `WindowLimits` takes the same word for no limit.
    let window = intuition.OpenWindowTagList(&[WindowTag::Screen(&screen), WindowTag::Width(200), WindowTag::Height(60)]).ok_or("no window")?;
    ensure!(limits(window.as_raw()) == (200, 60) && intuition.WindowLimits(&window, 0, 0, WindowTag::NO_LIMIT, WindowTag::NO_LIMIT) && limits(window.as_raw()) == (!0, !0));
    Ok(())
}
