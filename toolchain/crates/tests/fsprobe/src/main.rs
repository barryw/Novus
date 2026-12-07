//! Emulator probe for `first-app` and the safe canvas facade.
//! It draws and checks pixels, clicks the real close gadget, and records a result.

use amiga::prelude::*;
use amiga::sys::{dos, exec, graphics, intuition, types as t};
use std::ffi::CStr;
use std::mem::{size_of, zeroed};
use std::ptr::null_mut;

const TITLE: &CStr = c"My First Rust Amiga App";
const RESULT_FILE: &CStr = c"SYS:fsuae-result.txt";
const TICKS_PER_POLL: t::LONG = 10;
const MAX_POLLS: u32 = 60;
const PEN_DRAWN: u32 = 2;
const PEN_BACKGROUND: u32 = 0;
const PIXELS: [(i16, i16, u32); 11] = [
    (10, 10, PEN_DRAWN),
    (200, 100, PEN_DRAWN),
    (30, 30, PEN_DRAWN),
    (149, 30, PEN_DRAWN),
    (149, 109, PEN_DRAWN),
    (30, 109, PEN_DRAWN),
    (90, 30, PEN_DRAWN),
    (30, 70, PEN_DRAWN),
    (5, 100, PEN_BACKGROUND),
    (100, 40, PEN_BACKGROUND),
    (300, 150, PEN_BACKGROUND),
];

unsafe fn find_window(intuition_base: intuition::Base) -> *mut t::Window {
    unsafe {
        let lock = intuition::LockIBase(intuition_base, 0);
        let mut found = null_mut();
        let mut screen = (*intuition_base).FirstScreen;
        'screens: while !screen.is_null() {
            let mut window = (*screen).FirstWindow;
            while !window.is_null() {
                let title = (*window).Title;
                if !title.is_null() && CStr::from_ptr(title.cast()) == TITLE {
                    found = window;
                    break 'screens;
                }
                window = (*window).NextWindow;
            }
            screen = (*screen).NextScreen;
        }
        intuition::UnlockIBase(intuition_base, lock);
        found
    }
}

unsafe fn wait_for_window(intuition_base: intuition::Base, dos_base: dos::Base, present: bool) -> *mut t::Window {
    unsafe {
        for _ in 0..MAX_POLLS {
            let window = find_window(intuition_base);
            if window.is_null() != present {
                return window;
            }
            dos::Delay(dos_base, TICKS_PER_POLL);
        }
        find_window(intuition_base)
    }
}

unsafe fn check_pixels(graphics_base: graphics::Base, window: *mut t::Window) -> Result<(), String> {
    for (x, y, expected) in PIXELS {
        // SAFETY: the caller verified the window is open.
        let actual = unsafe { graphics::ReadPixel(graphics_base, (*window).RPort, x, y) };
        if actual != expected {
            return Err(format!("pixel ({x},{y}) is pen {actual}, expected {expected}"));
        }
    }
    Ok(())
}

unsafe fn send_event(exec_base: exec::Base, request: *mut t::IOStdReq, event: *mut t::InputEvent) -> Result<(), String> {
    unsafe {
        (*request).io_Command = t::IND_WRITEEVENT as t::UWORD;
        (*request).io_Data = event.cast();
        (*request).io_Length = size_of::<t::InputEvent>() as t::ULONG;
        match exec::DoIO(exec_base, request.cast()) {
            0 => Ok(()),
            error => Err(format!("input.device error {error}")),
        }
    }
}

unsafe fn click_close_gadget(exec_base: exec::Base, dos_base: dos::Base, window: *mut t::Window) -> Result<(), String> {
    unsafe {
        let port = exec::CreateMsgPort(exec_base);
        if port.is_null() {
            return Err(String::from("cannot create message port"));
        }
        let request = exec::CreateIORequest(exec_base, port, size_of::<t::IOStdReq>() as t::ULONG) as *mut t::IOStdReq;
        if request.is_null() {
            exec::DeleteMsgPort(exec_base, port);
            return Err(String::from("cannot create I/O request"));
        }
        if exec::OpenDevice(exec_base, c"input.device".as_ptr().cast(), 0, request.cast(), 0) != 0 {
            exec::DeleteIORequest(exec_base, request.cast());
            exec::DeleteMsgPort(exec_base, port);
            return Err(String::from("cannot open input.device"));
        }

        let mut position: t::IEPointerPixel = zeroed();
        position.iepp_Screen = (*window).WScreen;
        position.iepp_Position.X = (*window).LeftEdge + 6;
        position.iepp_Position.Y = (*window).TopEdge + 4;

        let mut pointer: t::InputEvent = zeroed();
        pointer.ie_Class = t::IECLASS_NEWPOINTERPOS as t::UBYTE;
        pointer.ie_SubClass = t::IESUBCLASS_PIXEL as t::UBYTE;
        pointer.ie_Code = t::IECODE_NOBUTTON as t::UWORD;
        pointer.ie_position.ie_addr = (&raw mut position).cast();

        let mut press: t::InputEvent = zeroed();
        press.ie_Class = t::IECLASS_RAWMOUSE as t::UBYTE;
        press.ie_Code = t::IECODE_LBUTTON as t::UWORD;
        press.ie_Qualifier = (t::IEQUALIFIER_RELATIVEMOUSE | t::IEQUALIFIER_LEFTBUTTON) as t::UWORD;

        let mut release: t::InputEvent = zeroed();
        release.ie_Class = t::IECLASS_RAWMOUSE as t::UBYTE;
        release.ie_Code = (t::IECODE_LBUTTON | t::IECODE_UP_PREFIX) as t::UWORD;
        release.ie_Qualifier = t::IEQUALIFIER_RELATIVEMOUSE as t::UWORD;

        let mut result = send_event(exec_base, request, &raw mut pointer);
        dos::Delay(dos_base, TICKS_PER_POLL);
        if result.is_ok() {
            result = send_event(exec_base, request, &raw mut press);
        }
        dos::Delay(dos_base, TICKS_PER_POLL);
        if result.is_ok() {
            result = send_event(exec_base, request, &raw mut release);
        }

        exec::CloseDevice(exec_base, request.cast());
        exec::DeleteIORequest(exec_base, request.cast());
        exec::DeleteMsgPort(exec_base, port);
        result
    }
}

unsafe fn run_probe(exec_base: exec::Base, graphics_handle: &Graphics<'_>, intuition_handle: &Intuition<'_>, dos_base: dos::Base) -> Result<(), String> {
    unsafe {
        let window = wait_for_window(intuition_handle.raw(), dos_base, true);
        if window.is_null() {
            return Err(String::from("window never opened"));
        }
        let mut test_window = intuition_handle.window("Novus graphics probe")
            .size(640, 256).open().map_err(|error| error.to_string())?;
        {
            let mut canvas = test_window.canvas(graphics_handle);
            canvas.set_pen(PEN_DRAWN as u8);
            canvas.line(10, 10, 200, 100);
            canvas.rect(30, 30, 120, 80);
        }
        check_pixels(graphics_handle.raw(), test_window.raw())?;
        drop(test_window);
        intuition::WindowToFront(intuition_handle.raw(), window);
        intuition::ActivateWindow(intuition_handle.raw(), window);
        dos::Delay(dos_base, TICKS_PER_POLL);
        click_close_gadget(exec_base, dos_base, window)?;
        if !wait_for_window(intuition_handle.raw(), dos_base, false).is_null() {
            return Err(String::from("window did not close after clicking close gadget"));
        }
        Ok(())
    }
}

fn main() -> Result<(), AmigaError> {
    let exec_handle = Exec::attach()?;
    let graphics_handle = Graphics::open(&exec_handle)?;
    let intuition_handle = Intuition::open(&exec_handle)?;
    let exec_base = exec_handle.raw();

    // SAFETY: all library bases stay open for the duration of these calls.
    unsafe {
        let library = exec::OpenLibrary(exec_base, dos::NAME.as_ptr().cast(), 37);
        if library.is_null() {
            return Err(AmigaError::LibraryUnavailable { name: "dos.library", version: 37 });
        }
        let dos_base = library as dos::Base;
        let line = match run_probe(exec_base, &graphics_handle, &intuition_handle, dos_base) {
            Ok(()) => String::from("PASS window, pixels, close gadget\n"),
            Err(reason) => format!("FAIL {reason}\n"),
        };
        let file = dos::Open(dos_base, RESULT_FILE.as_ptr().cast(), t::MODE_NEWFILE as t::LONG);
        if !file.is_null() {
            dos::Write(dos_base, file, line.as_ptr().cast(), line.len() as t::LONG);
            dos::Close(dos_base, file);
        }
        exec::CloseLibrary(exec_base, library);
    }
    Ok(())
}
