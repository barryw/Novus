//! Opens the boopsi-stub image class from its file, makes objects by public
//! class ID, gets and sets attributes, draws into an off-screen bitmap and
//! reads the pixels back, calls its method, and checks that creating and
//! disposing objects leaves free memory unchanged.

use amiga_core::Library;
use amiga_sys::{alib, exec, exec_base, graphics, intuition, types as t};
use std::ffi::CString;

const FILL_PEN: u32 = 0x8550_0001;
const DRAWS: u32 = 0x8550_0002;
const ADD: u32 = 0x8550_0101;
const WIDTH: i16 = 32;
const HEIGHT: i16 = 16;
const DEPTH: usize = 2;

struct Probe {
    intuition: intuition::Base,
    graphics: graphics::Base,
    id: CString,
}

impl Probe {
    fn new_object(&self, tags: &[(u32, u32)]) -> Result<t::APTR, String> {
        let mut list: Vec<t::TagItem> =
            tags.iter().map(|&(tag, data)| t::TagItem { ti_Tag: tag, ti_Data: data }).collect();
        list.push(t::TagItem { ti_Tag: t::TAG_DONE, ti_Data: 0 });
        let object = unsafe {
            intuition::NewObjectA(self.intuition, core::ptr::null_mut(), self.id.as_ptr().cast(), list.as_ptr())
        };
        if object.is_null() { Err("NewObjectA by class ID failed".into()) } else { Ok(object) }
    }

    fn get(&self, object: t::APTR, tag: u32) -> Result<u32, String> {
        let mut value = 0xdead_beef;
        if unsafe { intuition::GetAttr(self.intuition, tag, object, &mut value) } == 0 {
            return Err(format!("GetAttr {tag:#x} unsupported"));
        }
        Ok(value)
    }

    fn set(&self, object: t::APTR, tag: u32, data: u32) -> u32 {
        let list = [t::TagItem { ti_Tag: tag, ti_Data: data }, t::TagItem { ti_Tag: t::TAG_DONE, ti_Data: 0 }];
        unsafe { intuition::SetAttrsA(self.intuition, object, list.as_ptr()) }
    }

    fn dispose(&self, object: t::APTR) {
        unsafe { intuition::DisposeObject(self.intuition, object) };
    }
}

/// A cleared two-plane bitmap with a layerless RastPort.
struct Canvas {
    graphics: graphics::Base,
    bitmap: Box<t::BitMap>,
    rastport: Box<t::RastPort>,
}

impl Canvas {
    fn new(graphics: graphics::Base) -> Result<Self, String> {
        let mut canvas = Canvas {
            graphics,
            bitmap: Box::new(unsafe { core::mem::zeroed() }),
            rastport: Box::new(unsafe { core::mem::zeroed() }),
        };
        unsafe {
            graphics::InitBitMap(graphics, &mut *canvas.bitmap, DEPTH as i8, WIDTH, HEIGHT);
            for plane in 0..DEPTH {
                let raster = graphics::AllocRaster(graphics, WIDTH as u16, HEIGHT as u16);
                if raster.is_null() {
                    return Err("AllocRaster failed".into());
                }
                canvas.bitmap.Planes[plane] = raster;
            }
            graphics::InitRastPort(graphics, &mut *canvas.rastport);
            canvas.rastport.BitMap = &mut *canvas.bitmap;
            graphics::SetRast(graphics, &mut *canvas.rastport, 0);
        }
        Ok(canvas)
    }

    fn pixel(&mut self, x: i16, y: i16) -> u32 {
        unsafe { graphics::ReadPixel(self.graphics, &mut *self.rastport, x, y) }
    }

    fn expect(&mut self, points: &[(i16, i16, u32)], when: &str) -> Result<(), String> {
        for &(x, y, pen) in points {
            let found = self.pixel(x, y);
            if found != pen {
                return Err(format!("{when}: pixel ({x},{y}) is {found}, expected {pen}"));
            }
        }
        Ok(())
    }
}

impl Drop for Canvas {
    fn drop(&mut self) {
        for plane in 0..DEPTH {
            let raster = self.bitmap.Planes[plane];
            if !raster.is_null() {
                unsafe { graphics::FreeRaster(self.graphics, raster, WIDTH as u16, HEIGHT as u16) };
            }
        }
    }
}

fn check(probe: &Probe) -> Result<(), String> {
    let object = probe.new_object(&[(t::IA_Width, 16), (t::IA_Height, 8), (FILL_PEN, 3)])?;
    let result = exercise(probe, object);
    probe.dispose(object);
    result?;

    // Each cycle makes, sets, draws, and disposes an object; free memory
    // must not move after a warm-up cycle.
    let cycle = || -> Result<(), String> {
        let object = probe.new_object(&[(t::IA_Width, 8), (t::IA_Height, 4)])?;
        probe.set(object, FILL_PEN, 1);
        let mut canvas = Canvas::new(probe.graphics)?;
        unsafe { intuition::DrawImage(probe.intuition, &mut *canvas.rastport, object.cast(), 1, 1) };
        probe.dispose(object);
        Ok(())
    };
    cycle()?;
    let before = unsafe { exec::AvailMem(exec_base(), t::MEMF_ANY) };
    for _ in 0..100 {
        cycle()?;
    }
    let after = unsafe { exec::AvailMem(exec_base(), t::MEMF_ANY) };
    if before != after {
        return Err(format!("free memory moved from {before} to {after} over 100 objects"));
    }
    println!("memory steady at {after} bytes over 100 objects");
    Ok(())
}

fn exercise(probe: &Probe, object: t::APTR) -> Result<(), String> {
    let expect = |tag: u32, value: u32, name: &str| -> Result<(), String> {
        let found = probe.get(object, tag)?;
        if found == value { Ok(()) } else { Err(format!("{name} is {found}, expected {value}")) }
    };
    expect(FILL_PEN, 3, "initial fill pen")?;
    expect(DRAWS, 0, "initial draw count")?;
    expect(t::IA_Width, 16, "superclass width")?;
    if probe.get(object, 0x8550_0099).is_ok() {
        return Err("unknown attribute answered".into());
    }

    let mut canvas = Canvas::new(probe.graphics)?;
    unsafe { intuition::DrawImage(probe.intuition, &mut *canvas.rastport, object.cast(), 4, 2) };
    // Fill pen 3 inside; default SHINEPEN 2 outline; nothing outside the box.
    canvas.expect(
        &[(9, 5, 3), (18, 8, 3), (4, 2, 2), (19, 2, 2), (4, 9, 2), (19, 9, 2), (3, 2, 0), (20, 5, 0), (9, 10, 0), (9, 1, 0)],
        "normal draw",
    )?;

    // imageclass answers OM_SET with nonzero for any tag, so read the values back.
    probe.set(object, FILL_PEN, 1);
    expect(FILL_PEN, 1, "set fill pen")?;
    probe.set(object, DRAWS, 9);
    expect(DRAWS, 1, "draw count after setting the get-only attribute")?;
    unsafe {
        intuition::DrawImageState(
            probe.intuition,
            &mut *canvas.rastport,
            object.cast(),
            4,
            2,
            t::IDS_SELECTED,
            core::ptr::null_mut(),
        )
    };
    // Selected: default SHADOWPEN 1 outline around fill pen 1.
    canvas.expect(&[(9, 5, 1), (4, 2, 1), (19, 9, 1), (3, 2, 0)], "selected draw")?;
    expect(DRAWS, 2, "draw count")?;

    let mut add = [ADD, 5];
    let sum = unsafe { alib::DoMethodA(object.cast(), add.as_mut_ptr().cast()) };
    if sum != 7 {
        return Err(format!("method returned {sum}, expected 7"));
    }
    let mut unknown = [0x8550_0199u32];
    let forwarded = unsafe { alib::DoMethodA(object.cast(), unknown.as_mut_ptr().cast()) };
    if forwarded != 0 {
        return Err(format!("unknown method returned {forwarded}"));
    }
    println!("attributes, drawing, and methods as expected");
    Ok(())
}

const LEVEL: u32 = 0x8556_0001;
const PRESSES: u32 = 0x8556_0002;
const RENDERS: u32 = 0x8556_0003;

/// The class-macro-smoke gadget in a Workbench window: render, redraw on
/// SetGadgetAttrs, then the hit test and input handlers called directly.
fn check_gadget(probe: &Probe) -> Result<(), String> {
    let tags = [
        t::TagItem { ti_Tag: t::WA_Left, ti_Data: 0 },
        t::TagItem { ti_Tag: t::WA_Top, ti_Data: 0 },
        t::TagItem { ti_Tag: t::WA_InnerWidth, ti_Data: 120 },
        t::TagItem { ti_Tag: t::WA_InnerHeight, ti_Data: 60 },
        t::TagItem { ti_Tag: t::WA_Title, ti_Data: c"classprobe".as_ptr() as u32 },
        t::TagItem { ti_Tag: t::WA_DragBar, ti_Data: 1 },
        t::TagItem { ti_Tag: t::TAG_DONE, ti_Data: 0 },
    ];
    let window = unsafe { intuition::OpenWindowTagList(probe.intuition, core::ptr::null(), tags.as_ptr()) };
    if window.is_null() {
        return Err("OpenWindowTagList failed".into());
    }
    let result = gadget_in(probe, window);
    unsafe { intuition::CloseWindow(probe.intuition, window) };
    result?;
    // Objects outside a window: free memory must not move after a warm-up.
    let cycle = || -> Result<(), String> {
        let object = probe.new_object(&[(t::GA_Width, 10), (t::GA_Height, 10), (LEVEL, 2)])?;
        probe.dispose(object);
        Ok(())
    };
    cycle()?;
    let before = unsafe { exec::AvailMem(exec_base(), t::MEMF_ANY) };
    for _ in 0..100 {
        cycle()?;
    }
    let after = unsafe { exec::AvailMem(exec_base(), t::MEMF_ANY) };
    if before != after {
        return Err(format!("free memory moved from {before} to {after} over 100 gadgets"));
    }
    println!("memory steady at {after} bytes over 100 gadgets");
    Ok(())
}

fn gadget_in(probe: &Probe, window: *mut t::Window) -> Result<(), String> {
    let (left, top) = unsafe { (i16::from((*window).BorderLeft) + 10, i16::from((*window).BorderTop) + 10) };
    let gadget = probe.new_object(&[
        (t::GA_Left, left as u32),
        (t::GA_Top, top as u32),
        (t::GA_Width, 40),
        (t::GA_Height, 20),
        (t::GA_ID, 7),
        (t::GA_RelVerify, 1),
        (LEVEL, 3),
    ])? as *mut t::Gadget;
    let screen = unsafe { (*window).WScreen };
    let info = unsafe { intuition::GetScreenDrawInfo(probe.intuition, screen) };
    if info.is_null() {
        probe.dispose(gadget.cast());
        return Err("GetScreenDrawInfo failed".into());
    }
    let shine = unsafe { u32::from(*(*info).dri_Pens.add(t::SHINEPEN as usize)) };
    unsafe { intuition::FreeScreenDrawInfo(probe.intuition, screen, info) };
    unsafe {
        intuition::AddGList(probe.intuition, window, gadget, u16::MAX, 1, core::ptr::null_mut());
        intuition::RefreshGList(probe.intuition, gadget, window, core::ptr::null_mut(), 1);
    }
    let result = gadget_checks(probe, window, gadget, left, top, shine);
    unsafe {
        intuition::RemoveGList(probe.intuition, window, gadget, 1);
    }
    probe.dispose(gadget.cast());
    result
}

fn gadget_checks(
    probe: &Probe,
    window: *mut t::Window,
    gadget: *mut t::Gadget,
    left: i16,
    top: i16,
    shine: u32,
) -> Result<(), String> {
    let rastport = unsafe { (*window).RPort };
    let pixel = |x: i16, y: i16| unsafe { graphics::ReadPixel(probe.graphics, rastport, left + x, top + y) };
    let expect = |points: &[(i16, i16, u32)], when: &str| -> Result<(), String> {
        for &(x, y, pen) in points {
            let found = pixel(x, y);
            if found != pen {
                return Err(format!("{when}: gadget pixel ({x},{y}) is {found}, expected {pen}"));
            }
        }
        Ok(())
    };
    expect(&[(5, 5, 3), (38, 18, 3), (0, 0, shine), (39, 19, shine)], "render")?;
    let renders = probe.get(gadget.cast(), RENDERS)?;
    if renders == 0 {
        return Err("render count is zero after RefreshGList".into());
    }

    // OM_SET with a GadgetInfo redraws through ObtainGIRPort.
    let level = [t::TagItem { ti_Tag: LEVEL, ti_Data: 2 }, t::TagItem { ti_Tag: t::TAG_DONE, ti_Data: 0 }];
    unsafe { intuition::SetGadgetAttrsA(probe.intuition, gadget, window, core::ptr::null_mut(), level.as_ptr()) };
    expect(&[(5, 5, 2), (0, 0, shine)], "redraw after SetGadgetAttrs")?;
    if probe.get(gadget.cast(), RENDERS)? != renders + 1 {
        return Err("SetGadgetAttrs did not render once".into());
    }

    let mut hit: t::gpHitTest = unsafe { core::mem::zeroed() };
    hit.MethodID = t::GM_HITTEST;
    hit.gpht_Mouse.X = 5;
    hit.gpht_Mouse.Y = 5;
    let inside = unsafe { alib::DoMethodA(gadget.cast(), (&mut hit as *mut t::gpHitTest).cast()) };
    hit.gpht_Mouse.X = 30;
    let right_half = unsafe { alib::DoMethodA(gadget.cast(), (&mut hit as *mut t::gpHitTest).cast()) };
    if inside != t::GMR_GADGETHIT || right_half != 0 {
        return Err(format!("hit test answered {inside} and {right_half}"));
    }

    let termination = Box::into_raw(Box::new(-1i32));
    let mut event: Box<t::InputEvent> = Box::new(unsafe { core::mem::zeroed() });
    event.ie_Class = t::IECLASS_RAWMOUSE as u8;
    let event = Box::into_raw(event);
    let mut input: t::gpInput = unsafe { core::mem::zeroed() };
    input.MethodID = t::GM_GOACTIVE;
    input.gpi_IEvent = event;
    input.gpi_Termination = termination;
    let call = |input: &mut t::gpInput| unsafe { alib::DoMethodA(gadget.cast(), (input as *mut t::gpInput).cast()) };
    let activated = call(&mut input);
    input.MethodID = t::GM_HANDLEINPUT;
    let moved = call(&mut input);
    unsafe { (*event).ie_Code = t::SELECTUP as u16 };
    let released = call(&mut input);
    let (termination, _) = unsafe { (*Box::from_raw(termination), Box::from_raw(event)) };
    if (activated, moved, released) != (t::GMR_MEACTIVE, t::GMR_MEACTIVE, t::GMR_NOREUSE | t::GMR_VERIFY) {
        return Err(format!("input handlers answered {activated}, {moved}, {released}"));
    }
    if termination != 1 || probe.get(gadget.cast(), PRESSES)? != 1 {
        return Err(format!("termination {termination} after one press"));
    }
    let mut inactive: t::gpGoInactive = unsafe { core::mem::zeroed() };
    inactive.MethodID = t::GM_GOINACTIVE;
    inactive.gpgi_Abort = 1;
    unsafe { alib::DoMethodA(gadget.cast(), (&mut inactive as *mut t::gpGoInactive).cast()) };
    println!("gadget render, redraw, hit test, and input as expected");
    Ok(())
}

fn main() {
    let args: Vec<_> = std::env::args().collect();
    let (path, id, gadget) = match args.as_slice() {
        [_, path, id] => (path, id, false),
        [_, path, id, mode] if mode == "gadget" => (path, id, true),
        _ => {
            println!("FAIL classprobe arguments: <class-file> <class-id> [gadget]");
            return;
        }
    };
    let (Ok(path), Ok(id)) = (CString::new(path.as_str()), CString::new(id.as_str())) else {
        println!("FAIL classprobe arguments");
        return;
    };
    let Some(class) = Library::open(&path, 1) else {
        println!("FAIL class: cannot open class library");
        return;
    };
    let intuition = unsafe { exec::OpenLibrary(exec_base(), c"intuition.library".as_ptr().cast(), 37) };
    let graphics = unsafe { exec::OpenLibrary(exec_base(), c"graphics.library".as_ptr().cast(), 37) };
    let result = if intuition.is_null() || graphics.is_null() {
        Err("system libraries unavailable".into())
    } else {
        let probe = Probe { intuition: intuition.cast(), graphics: graphics.cast(), id };
        if gadget { check_gadget(&probe) } else { check(&probe) }
    };
    unsafe {
        if !graphics.is_null() {
            exec::CloseLibrary(exec_base(), graphics);
        }
        if !intuition.is_null() {
            exec::CloseLibrary(exec_base(), intuition);
        }
    }
    drop(class);
    match result {
        Ok(()) => println!("PASS class library and dispatcher"),
        Err(error) => println!("FAIL class: {error}"),
    }
}
