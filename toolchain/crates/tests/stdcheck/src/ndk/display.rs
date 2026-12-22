//! The display stack gives back what it holds however a program ends: a
//! forgotten graphics, layers, diskfont, bullet, Intuition or GadTools owner
//! goes when the handle it was made from (or the screen it is on) is
//! dropped, each before what it was made from; and a child that holds a
//! screen with a window, gadgets, menus, a font and pens gives them all back
//! when it panics, exits, forgets them or is broken with Ctrl-C.

use crate::Check;
use amiga_sys::dos::Access;
use amiga_sys::gadtools::{Kind, NewGadget, NewMenu};
use amiga_sys::intuition::{EasyStruct, ScreenTag, WindowTag};
use amiga_sys::rexxsyslib::Port;
use amiga_sys::types as t;
use amiga_sys::wb::AppPort;
use amiga_sys::{Bullet, Diskfont, Dos, Exec, Gadtools, Graphics, Intuition, Layers, Rexxsyslib, Workbench};
use std::ffi::CStr;
use std::process::Command;
use std::ptr::NonNull;
use std::time::{Duration, Instant};
use std::{env, thread};

/// The title of the child's screen, and the name of its port.
const NAME: &CStr = c"NOVUS-DISPLAY";

/// A menu strip of one menu with one item.
static MENU: [NewMenu<'static>; 3] = [
    NewMenu::new(t::NM_TITLE as u8, c"Project", None, 0, 0, 1),
    NewMenu::new(t::NM_ITEM as u8, c"Quit", Some(c"Q"), 0, 0, 2),
    NewMenu::END,
];

/// Free memory of a kind, as a signed number for differences.
fn free(exec: &Exec, kind: u32) -> i64 { i64::from(exec.AvailMem(kind)) }

/// True if `window` is one of the windows of `screen`; `None` without
/// memory for Intuition's lock.
fn window_listed(intuition: &Intuition, screen: NonNull<t::Screen>, window: NonNull<t::Window>) -> Option<bool> {
    // SAFETY: the lists are read under Intuition's lock, and nothing else is
    // called while it is held; the screen stays open throughout.
    unsafe {
        let lock = intuition.LockIBase()?;
        let mut listed = (*screen.as_ptr()).FirstWindow;
        while !listed.is_null() && listed != window.as_ptr() {
            listed = (*listed).NextWindow;
        }
        intuition.UnlockIBase(lock);
        Some(!listed.is_null())
    }
}

/// The screen whose title is `title`, if one is open; `Err` without memory
/// for Intuition's lock.
fn screen_titled(intuition: &Intuition, title: &CStr) -> Result<Option<NonNull<t::Screen>>, String> {
    // SAFETY: as in `window_listed`; a screen's title is NULL or a NUL-terminated string.
    unsafe {
        let lock = intuition.LockIBase().ok_or("no memory for LockIBase")?;
        let mut screen = (*intuition.as_raw()).FirstScreen;
        while !screen.is_null() && ((*screen).DefaultTitle.is_null() || CStr::from_ptr((*screen).DefaultTitle.cast()) != title) {
            screen = (*screen).NextScreen;
        }
        intuition.UnlockIBase(lock);
        Ok(NonNull::new(screen))
    }
}

pub fn check() -> Check {
    let core_exec = amiga_core::display::Exec::attach().map_err(crate::text)?;
    let core_intuition = amiga_core::display::Intuition::open(&core_exec).map_err(crate::text)?;
    let core_window = core_intuition.window("novus-window-ptr").size(100, 40).open().map_err(crate::text)?;
    let process = unsafe { (*amiga_sys::exec_base()).ThisTask.cast::<t::Process>() };
    // SAFETY: this process owns pr_WindowPtr; save it before testing close.
    let previous = unsafe { core::mem::replace(&mut (*process).pr_WindowPtr, core_window.raw().cast()) };
    drop(core_window);
    // Restore even if the check fails, so no requester sees a stale pointer.
    let after_close = unsafe { core::mem::replace(&mut (*process).pr_WindowPtr, previous) };
    ensure!(after_close.is_null());

    let observer = Intuition::open(37).map_err(crate::text)?;
    let forgotten = core_intuition.window("novus-forgotten-window").size(100, 40).open().map_err(crate::text)?;
    let raw = NonNull::new(forgotten.raw()).ok_or("core window missing")?;
    // SAFETY: this open window names its screen; the public screen stays open.
    let screen = NonNull::new(unsafe { (*raw.as_ptr()).WScreen }).ok_or("core window has no screen")?;
    std::mem::forget(forgotten);
    drop(core_intuition);
    ensure!(window_listed(&observer, screen, raw) == Some(false));
    drop(observer);

    let exec = Exec::open(37).map_err(crate::text)?;
    let gfx = Graphics::open(37).map_err(crate::text)?;
    let intuition = Intuition::open(37).map_err(crate::text)?;
    let topaz = gfx.OpenFont(c"topaz.font", 8, 0, 0).ok_or("no topaz 8")?;
    // SAFETY: the font is open while `topaz` lives; one field is read.
    let accessors = || unsafe { (*topaz.as_raw().as_ptr()).tf_Accessors };

    // Graphics: planes, a bitmap, a font, a colour map, a region and a
    // RastPort, forgotten, go with the handle they came from.
    let (chip, fonts) = (free(&exec, t::MEMF_CHIP), accessors());
    let other = Graphics::open(37).map_err(crate::text)?;
    std::mem::forget(other.AllocRaster(320, 200).ok_or("AllocRaster failed")?);
    std::mem::forget(other.InitBitMap(2, 320, 200).ok_or("InitBitMap failed")?);
    std::mem::forget(other.OpenFont(c"topaz.font", 8, 0, 0).ok_or("no topaz 8")?);
    std::mem::forget(other.GetColorMap(32).ok_or("GetColorMap failed")?);
    let mut region = other.NewRegion().ok_or("NewRegion failed")?;
    ensure!(other.OrRectRegion(&mut region, &t::Rectangle { MinX: 0, MinY: 0, MaxX: 9, MaxY: 9 }));
    std::mem::forget(region);
    std::mem::forget(other.InitRastPort(None).ok_or("InitRastPort failed")?);
    let held = (free(&exec, t::MEMF_CHIP), accessors());
    drop(other);
    let after = (free(&exec, t::MEMF_CHIP), accessors());
    if chip - held.0 < 20_000 || held.1 != fonts + 1 || chip - after.0 > 2048 || after.1 != fonts {
        return Err(format!("graphics: chip {chip}, {} held, {} after; topaz accessors {fonts}, {} held, {} after", held.0, after.0, held.1, after.1));
    }

    // A forgotten pen is released before its screen goes: here a second lock
    // on the default public screen, whose colour map shares its palette.
    if let Some(v39) = gfx.v39() {
        let keep = intuition.LockPubScreen(None).ok_or("no public screen")?;
        let raw = keep.as_raw();
        // SAFETY: `keep` holds the screen open; a colour map and its palette
        // sharing, when it has them, live as long as the screen.
        let pens = || unsafe {
            let cm = (*raw.as_ptr()).ViewPort.ColorMap;
            (!cm.is_null() && !(*cm).PalExtra.is_null()).then(|| (*(*cm).PalExtra).pe_NFree)
        };
        match pens() {
            Some(before) if before > 0 => {
                let screen = intuition.LockPubScreen(None).ok_or("no public screen")?;
                let cm = screen.color_map(&gfx).ok_or("no colour map")?;
                std::mem::forget(v39.ObtainPen(&cm, None, 0, 0, 0, t::PEN_EXCLUSIVE | t::PEN_NO_SETCOLOR).ok_or("ObtainPen failed")?);
                let held = pens();
                drop(cm);
                drop(screen);
                if held != Some(before - 1) || pens() != Some(before) {
                    return Err(format!("pen: {before} free, {held:?} held, {:?} after the screen", pens()));
                }
            }
            _ => println!("ndk: display has no free pen on the public screen"),
        }
    }

    // Layers and bullet: forgotten Layer_Infos and engines go with their handle.
    if let Ok(layers) = Layers::open(37) {
        let before = free(&exec, t::MEMF_ANY);
        for _ in 0..32 {
            std::mem::forget(layers.NewLayerInfo().ok_or("NewLayerInfo failed")?);
        }
        let held = free(&exec, t::MEMF_ANY);
        drop(layers);
        let after = free(&exec, t::MEMF_ANY);
        if before - held < 2048 || before - after > 2048 {
            return Err(format!("layers: free {before}, {held} held, {after} after"));
        }
    }
    if let Ok(bullet) = Bullet::open(37) {
        let before = free(&exec, t::MEMF_ANY);
        // Each listing alone takes 40 bytes.
        for _ in 0..32 {
            std::mem::forget(bullet.OpenEngine().ok_or("OpenEngine failed")?);
        }
        let held = free(&exec, t::MEMF_ANY);
        drop(bullet);
        let after = free(&exec, t::MEMF_ANY);
        if before - held < 1024 || before - after > 2048 {
            return Err(format!("bullet: free {before}, {held} held, {after} after"));
        }
    }

    // Diskfont: a forgotten disk font and font contents go with their handle.
    if let Ok(diskfont) = Diskfont::open(37) {
        let dos = Dos::open(37).map_err(crate::text)?;
        let fonts = dos.Lock(c"FONTS:", Access::Read).ok();
        let before = accessors();
        std::mem::forget(diskfont.OpenDiskFont(c"topaz.font", 8, 0, 0).ok_or("OpenDiskFont failed")?);
        if let Some(contents) = fonts.as_ref().and_then(|fonts| diskfont.NewFontContents(fonts, c"topaz.font")) {
            std::mem::forget(contents);
        }
        let held = accessors();
        drop(diskfont);
        if held != before + 1 || accessors() != before {
            return Err(format!("diskfont: topaz accessors {before}, {held} held, {} after", accessors()));
        }
    }

    // A font a forgotten RastPort guard set in a window, and a font the
    // window keeps, are taken out of the window before they close.
    let other = Intuition::open(37).map_err(crate::text)?;
    let gfx2 = Graphics::open(37).map_err(crate::text)?;
    let mut window = other.OpenWindowTagList(&[WindowTag::Width(200), WindowTag::Height(60), WindowTag::Title(c"novus display")]).ok_or("no window")?;
    let (raw, workbench, rport) = (window.as_raw(), window.screen(), window.rast_port());
    // SAFETY: the window is open until `other` is dropped; one field is read.
    let font_of = || unsafe { (*rport.as_ptr()).Font };
    let first = font_of();
    if let Some(nine) = gfx2.OpenFont(c"topaz.font", 9, 0, 0).filter(|font| font.as_raw().as_ptr() != first) {
        let raw_nine = nine.as_raw().as_ptr();
        let rp = window.rport(&gfx2);
        ensure!(gfx2.SetFont(&rp, &nine) && font_of() == raw_nine);
        std::mem::forget(rp);
        drop(nine);
        if font_of() != first {
            return Err(format!("the font of a forgotten RastPort guard stayed set: {:?}, first {first:?}", font_of()));
        }
        window.set_font(gfx2.OpenFont(c"topaz.font", 9, 0, 0).ok_or("no topaz 9")?);
        ensure!(font_of() == raw_nine);
    } else {
        println!("ndk: display has no second font to set");
    }
    std::mem::forget(window);
    drop(gfx2);
    ensure!(font_of() == first && window_listed(&intuition, workbench, raw) == Some(true));
    // A forgotten requester and objects go with the Intuition handle too.
    let text = EasyStruct { title: None, text: c"novus display", gadgets: c"OK" };
    let request = other.BuildEasyRequestArgs(None, &text, 0).map_err(|_| "BuildEasyRequestArgs failed")?;
    let requester = request.as_raw();
    std::mem::forget(request);
    let root = amiga_sys::intuition::Class::public(c"rootclass").ok_or("no rootclass")?;
    let before = free(&exec, t::MEMF_ANY);
    for _ in 0..16 {
        std::mem::forget(other.NewObjectA(root, []).ok_or("NewObjectA failed")?);
    }
    let held = free(&exec, t::MEMF_ANY);
    drop(other);
    let after = free(&exec, t::MEMF_ANY);
    if window_listed(&intuition, workbench, raw) != Some(false) || requester.is_some_and(|requester| window_listed(&intuition, workbench, requester) != Some(false)) {
        return Err("a forgotten window or requester stayed open after its handle".into());
    }
    if before - held < 640 || before - after > 2048 {
        return Err(format!("intuition objects: free {before}, {held} held, {after} after"));
    }

    // A forgotten window's AppWindow is removed before the window closes,
    // whichever of the window's handle and the AppWindow's port goes first;
    // the port, with nothing left sending to it, is then deleted.
    if let Ok(wb) = Workbench::open(37) {
        for port_first in [false, true] {
            let other = Intuition::open(37).map_err(crate::text)?;
            let port = exec.CreateMsgPort().and_then(AppPort::new).ok_or("no port")?;
            let mut window = other.OpenWindowTagList(&[WindowTag::Width(200), WindowTag::Height(60), WindowTag::Title(c"novus display")]).ok_or("no window")?;
            let raw = window.as_raw();
            if wb.AddAppWindowA(1, 2, &mut window, &port).is_none() {
                println!("ndk: display: Workbench is not running: no AppWindow");
                break;
            }
            std::mem::forget(window);
            let signal = port.signal_mask().trailing_zeros() as i8;
            if port_first {
                drop(port);
                ensure!(window_listed(&intuition, workbench, raw) == Some(true));
                drop(other);
            } else {
                drop(other);
                ensure!(window_listed(&intuition, workbench, raw) == Some(false));
                drop(port);
            }
            if window_listed(&intuition, workbench, raw) != Some(false) || exec.AllocSignal(signal).is_none() {
                return Err(format!("AppWindow, port first {port_first}: window listed {:?}, port signal {signal} still taken", window_listed(&intuition, workbench, raw)));
            }
        }
    }

    // GadTools: menus attached to a window and forgotten go with the
    // GadTools handle, cleared from the window first; a gadget list goes
    // with its VisualInfo, and that with its screen, after the window.
    let screen = intuition.LockPubScreen(None).ok_or("no public screen")?;
    let attr = screen.rast_port_font().ok_or("no screen font")?;
    let other = Gadtools::open(37).map_err(crate::text)?;
    let before = free(&exec, t::MEMF_ANY);
    let vi = other.GetVisualInfoA(&screen).ok_or("GetVisualInfoA failed")?;
    let mut menus = other.CreateMenusA(&MENU, &[]).map_err(|code| format!("CreateMenusA: {code}"))?;
    ensure!(other.LayoutMenusA(&mut menus, &vi, &[]));
    let mut list = other.CreateContext().ok_or("CreateContext failed")?;
    let place = NewGadget { ng_LeftEdge: 20, ng_TopEdge: 30, ng_Width: 80, ng_Height: 14, ng_GadgetText: Some(c"Button"), ng_TextAttr: (&attr).into(), ng_GadgetID: 1, ng_Flags: 0, ng_VisualInfo: &vi, ng_UserData: 0 };
    other.CreateGadgetA(Kind::Button, &mut list, &place, &[]).ok_or("CreateGadgetA failed")?;
    let mut window = intuition.OpenWindowTagList(&[WindowTag::Screen(&screen), WindowTag::Width(200), WindowTag::Height(60), WindowTag::IDCMP(t::IDCMP_GADGETUP)]).ok_or("no gadget window")?;
    let raw = window.as_raw();
    intuition.AddGList(&mut window, list, !0).map_err(|_| "AddGList refused")?;
    intuition.SetMenuStrip(&mut window, menus).map_err(|_| "SetMenuStrip refused")?;
    // SAFETY: the window is open while the screen is locked; two fields are read.
    let attached = || unsafe { ((*raw.as_ptr()).MenuStrip.is_null(), (*raw.as_ptr()).FirstGadget) };
    let gadgets = attached().1;
    std::mem::forget(window);
    std::mem::forget(vi);
    drop(other);
    ensure!(attached() == (true, gadgets) && window_listed(&intuition, workbench, raw) == Some(true));
    drop(screen);
    let after = free(&exec, t::MEMF_ANY);
    if window_listed(&intuition, workbench, raw) != Some(false) || before - after > 2048 {
        return Err(format!("gadtools: window listed {:?}, free {before}, {after} after", window_listed(&intuition, workbench, raw)));
    }

    // A child that holds a screen, its window and what is attached gives
    // them all back however it ends.
    // std opens timer.device for its first Instant::now and keeps it open.
    let _ = Instant::now();
    let chip = free(&exec, t::MEMF_CHIP);
    let fonts = accessors();
    let program = env::current_exe().map_err(crate::text)?;
    for (mode, code) in [("panic", 20), ("exit", 7), ("forget", 0), ("break", 5)] {
        let mut child = Command::new(&program).args(["--novus-child-display", mode]).spawn().map_err(crate::text)?;
        let started = Instant::now();
        let port = loop {
            if let Some(port) = exec.FindPort(NAME) {
                break port;
            }
            if started.elapsed() > Duration::from_secs(20) || child.try_wait().map_err(crate::text)?.is_some() {
                let _ = child.kill();
                return Err(format!("{mode}: the child did not take hold"));
            }
            thread::sleep(Duration::from_millis(20));
        };
        let held = (screen_titled(&intuition, NAME)?.is_some(), accessors(), free(&exec, t::MEMF_CHIP));
        if !held.0 || held.1 <= fonts || chip - held.2 < 8000 {
            let _ = child.kill();
            return Err(format!("{mode}: before the end: screen {}, topaz accessors {} of {fonts}, chip {} of {chip}", held.0, held.1, held.2));
        }
        if mode == "break" {
            child.kill().map_err(crate::text)?;
        } else {
            // SAFETY: the port is the child's, which waits on Ctrl-D until
            // signalled; its task stays until it has had the signal.
            unsafe { amiga_sys::exec::Signal(amiga_sys::exec_base(), (*port.as_ptr()).mp_SigTask.cast(), t::SIGBREAKF_CTRL_D) };
        }
        let status = child.wait().map_err(crate::text)?;
        if status.code() != Some(code) {
            return Err(format!("{mode}: the child returned {:?}, not {code}", status.code()));
        }
        let after = (screen_titled(&intuition, NAME)?.is_some(), accessors(), free(&exec, t::MEMF_CHIP));
        if after.0 || after.1 != fonts || chip - after.2 > 4096 {
            return Err(format!("{mode}: after the end: screen {}, topaz accessors {} of {fonts}, chip {} of {chip}", after.0, after.1, after.2));
        }
    }
    Ok(())
}

/// `--novus-child-display MODE`: opens a screen with a window, a gadget
/// list, menus, a kept font, a pen and a DrawInfo, waits for Ctrl-D (or
/// Ctrl-C with `break`), then ends as MODE says.
pub fn hold(mode: &str) {
    let (Ok(exec), Ok(rexx), Ok(gfx), Ok(intuition), Ok(gadtools)) = (Exec::open(37), Rexxsyslib::open(36), Graphics::open(37), Intuition::open(37), Gadtools::open(37)) else {
        std::process::exit(30);
    };
    let Ok(screen) = intuition.OpenScreenTagList(&[ScreenTag::Title(NAME), ScreenTag::Depth(2), ScreenTag::Behind(true)]) else { std::process::exit(31) };
    let Some(info) = intuition.GetScreenDrawInfo(&screen) else { std::process::exit(32) };
    let Some(vi) = gadtools.GetVisualInfoA(&screen) else { std::process::exit(33) };
    let Some(attr) = screen.rast_port_font() else { std::process::exit(34) };
    let Some(mut list) = gadtools.CreateContext() else { std::process::exit(35) };
    let place = NewGadget { ng_LeftEdge: 20, ng_TopEdge: 30, ng_Width: 80, ng_Height: 14, ng_GadgetText: Some(c"Button"), ng_TextAttr: (&attr).into(), ng_GadgetID: 1, ng_Flags: 0, ng_VisualInfo: &vi, ng_UserData: 0 };
    if gadtools.CreateGadgetA(Kind::Button, &mut list, &place, &[]).is_none() {
        std::process::exit(36);
    }
    let Ok(mut menus) = gadtools.CreateMenusA(&MENU, &[]) else { std::process::exit(37) };
    if !gadtools.LayoutMenusA(&mut menus, &vi, &[]) {
        std::process::exit(38);
    }
    let Some(mut window) = intuition.OpenWindowTagList(&[WindowTag::Screen(&screen), WindowTag::Width(200), WindowTag::Height(80), WindowTag::IDCMP(t::IDCMP_GADGETUP)]) else { std::process::exit(39) };
    if intuition.AddGList(&mut window, list, !0).is_err() || intuition.SetMenuStrip(&mut window, menus).is_err() {
        std::process::exit(40);
    }
    let Some(font) = gfx.OpenFont(c"topaz.font", 8, 0, 0) else { std::process::exit(41) };
    window.set_font(font);
    let Some(cm) = screen.color_map(&gfx) else { std::process::exit(42) };
    let pen = gfx.v39().and_then(|v39| v39.ObtainBestPenA(&cm, !0, 0, 0, amiga_sys::graphics::Precision::Gui, false));
    // Chip memory the parent sees held.
    let Some(raster) = gfx.AllocRaster(320, 200) else { std::process::exit(43) };
    let Some(message_port) = exec.CreateMsgPort() else { std::process::exit(44) };
    let Ok(port) = Port::new(&rexx, message_port, Some(NAME)) else { std::process::exit(45) };
    if mode == "break" {
        // std ends the program with code 5 when a sleep sees Ctrl-C.
        loop {
            thread::sleep(Duration::from_millis(50));
        }
    }
    // SAFETY: Wait takes any signal mask.
    unsafe { amiga_sys::exec::Wait(amiga_sys::exec_base(), t::SIGBREAKF_CTRL_D) };
    match mode {
        "panic" => panic!("deliberate panic while holding a screen"),
        "exit" => std::process::exit(7),
        _ => {
            // Each before what it borrows.
            std::mem::forget(port);
            std::mem::forget(raster);
            std::mem::forget(pen);
            std::mem::forget(cm);
            std::mem::forget(window);
            std::mem::forget(vi);
            std::mem::forget(info);
            std::mem::forget(screen);
            std::mem::forget(gadtools);
            std::mem::forget(intuition);
            std::mem::forget(gfx);
            std::mem::forget(rexx);
            std::mem::forget(exec);
        }
    }
}

/// Exercise both P96 transfer formats and ensure rejected operations preserve pixels.
pub fn pixel_array_bounds() -> Check {
    use amiga::{Exec, Graphics, Intuition, Picasso96};
    amiga::chip! { static PATTERN: [u16; 1] = [0xffff]; }
    let exec = Exec::attach().map_err(|e| e.to_string())?;
    let graphics = Graphics::open(&exec).map_err(|e| e.to_string())?;
    let intuition = Intuition::open(&exec).map_err(|e| e.to_string())?;
    let p96 = Picasso96::open().map_err(|e| e.to_string())?;
    for (depth, format) in [(8, Picasso96::RGB_FORMAT_CLUT), (16, Picasso96::RGB_FORMAT_R5G6B5)] {
        let mut selected = None;
        p96.visit_modes(|m| {
            if !m.dimensions_complete || m.rgb_format != format || m.max_depth != u16::from(depth)
                || !(100..=800).contains(&m.width) || !(100..=600).contains(&m.height) {
                return true;
            }
            let (width, height) = (m.width as u16, m.height as u16);
            match intuition.temporary_screen(m.id, width, height, depth) {
                // A monitor may advertise modes that are currently unavailable.
                Err(amiga::AmigaError::ScreenOpenCode(code)) if code == t::OSERR_NOTAVAILABLE as u32 => true,
                result => { selected = Some((m.id, width, height, result)); false }
            }
        }).map_err(|e| format!("mode inventory: {e:?}"))?;
        let (id, width, height, result) = selected.ok_or_else(|| format!("no available P96 depth {depth}"))?;
        let mut screen = result.map_err(|e| e.to_string())?;
        let mut pixels = screen.pixels(&graphics, &p96).ok_or("could not borrow P96 pixels")?;
        let (x, y) = (width - 2, height - 2);
        let (mut bytes, mut words) = ([0x5a; 4], [0x37ab; 4]);
        let indexed = depth == 8;
        ensure!(pixels.write_indexed_pixels(x, y, 2, 2, &[1, 7, 3, 9]) == indexed);
        ensure!(pixels.write_rgb565_pixels(x, y, 2, 2, &[0xf800, 0x07e0, 0x001f, 0x1357]) != indexed);
        ensure!(!pixels.write_indexed_pixels(x, y, 2, 2, &bytes[..3]));
        ensure!(!pixels.write_rgb565_pixels(x, y, 2, 2, &words[..3]));
        ensure!(!pixels.read_indexed_pixels(x, height - 1, 2, 2, &mut bytes));
        ensure!(!pixels.read_rgb565_pixels(u16::MAX, y, 2, 2, &mut words));
        ensure!(bytes == [0x5a; 4] && words == [0x37ab; 4]);
        ensure!(!pixels.fill_graphics_rect(x, y, 0, 1));
        ensure!(!pixels.fill_rect(x, y, 1, 0, 0));
        ensure!(!pixels.set_area_pattern(&PATTERN, 1));
        ensure!(pixels.set_area_pattern(&PATTERN, 0));
        pixels.clear_area_pattern();
        ensure!(!pixels.set_draw_mode(3) && !pixels.move_to(width, y) && !pixels.draw_to(x, height));
        for class in [amiga::MemoryClass::Chip, amiga::MemoryClass::Fast] {
            let mut block = amiga::MemoryBlock::new(4, class).ok_or("template allocation")?;
            block.copy_from_slice(&[0x55, 0xaa, 0xb6, 0x29]);
            ensure!(!pixels.probe_template_source_reuse(&mut block, 16, 2, 0, 0, 1, 1));
            ensure!(!pixels.probe_template_source_reuse(&mut block, 0, 4, 0, 0, 1, 2));
            ensure!(!pixels.probe_template_source_reuse(&mut block, 0, 2, width, 0, 1, 1));
            ensure!(block[..] == [0x55, 0xaa, 0xb6, 0x29]);
            ensure!(pixels.probe_template_source_reuse(&mut block, 15, 2, 0, 0, 1, 1));
            ensure!(block[..] == [0xaa, 0x55, 0x49, 0xd6]);
        }
        {
            let mut text = pixels.prepare_text(b"Bounds").ok_or("could not measure text")?;
            ensure!(!text.draw_at(u16::MAX, 16) && !text.draw_at(8, height + 30));
            ensure!(text.draw_at(8, 20));
        }
        let source = amiga::PlanarSource::new(17, 1, [amiga::PlanarPlane::One; 8]).unwrap();
        ensure!(!pixels.blit_planar(&source, 16, 0, x, y, 2, 1, 12));
        ensure!(!pixels.blit_planar(&source, 0, u16::MAX, x, y, 1, 1, 12));
        ensure!(!pixels.blit_planar(&source, 0, 0, width - 1, y, 2, 1, 12));
        ensure!(!pixels.blit_planar(&source, 0, 0, x, y, 0, 1, 12));
        ensure!(!pixels.blit_planar(&source, 0, 0, x, y, 1, 1, 16));
        // Minterm 10 preserves destination at the last valid source and screen pixel.
        ensure!(pixels.blit_planar(&source, 16, 0, width - 1, height - 1, 1, 1, 10));
        ensure!(pixels.read_indexed_pixels(x, y, 2, 2, &mut bytes) == indexed);
        ensure!(pixels.read_rgb565_pixels(x, y, 2, 2, &mut words) != indexed);
        if indexed { ensure!(bytes == [1, 7, 3, 9]); } else { ensure!(words == [0xf800, 0x07e0, 0x001f, 0x1357]); }
        println!("pixel-array depth={depth} mode={id:08x} {width}x{height} PASS");
    }
    Ok(())
}
