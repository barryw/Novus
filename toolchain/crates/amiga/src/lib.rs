//! Safe, Rust-native AmigaOS API built on the raw [`sys`] bindings.
//!
//! Libraries and windows close themselves when dropped. Every wrapper exposes
//! `raw()` so code can drop to the NDK for anything not wrapped yet.
#![doc = include_str!("guide.md")]

#![cfg_attr(not(feature = "std"), no_std)]
#![deny(missing_docs)]
#![cfg_attr(feature = "std", feature(amigaos_ext))]

extern crate alloc;

#[cfg(all(not(feature = "std"), not(feature = "compact")))]
compile_error!("amiga without std requires the compact feature");

#[cfg(feature = "std")]
pub mod mem;
pub mod hardware;

pub use amiga_sys as sys;

/// Declarative Exec shared libraries.
pub mod library {
    /// Imports for defining a resident shared library.
    pub mod prelude {
        pub use amiga_library_macros::amiga_library;
    }
}
/// Declarative Exec devices.
pub mod device {
    /// Imports for defining a resident device.
    pub mod prelude {
        pub use amiga_library_macros::amiga_device;
    }
}
pub use amiga_core::{DeviceRegistration, DeviceTask, Dos, DosWriter, FileError, FormatError, InstanceError, InstancePorts, NamedSemaphore, SemaphoreError, Work, Worker, WorkerError, RETURN_ERROR, RETURN_FAIL, RETURN_OK, RETURN_WARN, forward_instance, is_device_resident, parse_command_line, parse_decimal_u32, public_port_exists};
use amiga_core::Library;
pub use amiga_fileops::FileOps;
#[cfg(target_arch = "m68k")]
pub use amiga_fileops::DosFiles;
pub use amiga_reaction::{Flow, Object, PublicScreen, Reaction, Sections, Step, tag};

/// Initializes compact runtime; standard Amiga programs initialize at startup.
pub fn init() {
    #[cfg(feature = "compact")]
    amiga_runtime::init();
}

/// Keeps an AmigaOS `$VER:` cookie in a program's linked image.
///
/// Call once from the program entry point. The version comes from that
/// program's `Cargo.toml`; `date` uses AmigaOS `DD.MM.YYYY` format.
/// The volatile read keeps the cookie reachable under linker garbage
/// collection and does not print anything.
///
/// ```rust,no_run
/// # fn main() {
/// amiga::version_cookie!("My Amiga tool", "26.11.2026");
/// # }
/// ```
#[macro_export]
macro_rules! version_cookie {
    ($name:literal, $date:literal) => {{
        static VERSION_COOKIE: &str = concat!(
            "\0$VER: ", $name, " ", env!("CARGO_PKG_VERSION"), " (", $date, ")\0"
        );
        // SAFETY: VERSION_COOKIE is static; volatile read retains its section.
        let _ = unsafe { core::ptr::read_volatile(&VERSION_COOKIE) };
    }};
}

use alloc::{boxed::Box, vec::Vec};
use core::ffi::CStr;
use core::fmt;
use core::marker::PhantomData;
use core::ptr::null;
use sys::{exec, graphics, intuition, types as t};

const MIN_OS_VERSION: u32 = 37;

/// Common safe API types for application imports.
pub mod prelude {
    #[cfg(feature = "std")]
    pub use crate::mem::Memory;
    pub use crate::{AmigaError, Canvas, Dos, DosWriter, Event, Exec, FileOps, Graphics, Intuition, Reaction, Window, WindowBuilder};
    pub use crate::hardware::{Chipset, CpuClass, FpuClass};
    #[cfg(target_arch = "m68k")]
    pub use crate::DosFiles;
}

unsafe extern "C" {
    static __amiga_wb_message: u32;
}

/// Returns whether Workbench started this program rather than a Shell.
pub fn started_from_workbench() -> bool {
    // SAFETY: the startup code sets this once, before any Rust code runs.
    unsafe { __amiga_wb_message != 0 }
}

/// What must be closed if the program ends without running destructors.
/// An open window left behind would send messages to a task that no longer exists.
enum Resource {
    Library(*mut t::Library),
    Screen { base: intuition::Base, raw: *mut t::Screen },
    Window { base: intuition::Base, raw: *mut t::Window },
}

// Protected by Forbid. A lock could be left held by a thread that crashed.
static mut OPEN_RESOURCES: Vec<Resource> = Vec::new();
static mut CLEANUP_REGISTERED: bool = false;

fn with_resources(update: impl FnOnce(&mut Vec<Resource>)) {
    let base = sys::exec_base();
    // SAFETY: Forbid excludes other threads, and no reference outlives this call.
    unsafe {
        exec::Forbid(base);
        if !CLEANUP_REGISTERED {
            #[cfg(feature = "std")]
            {
                CLEANUP_REGISTERED = std::os::amigaos::process::at_exit(close_leaked_resources);
            }
            #[cfg(not(feature = "std"))]
            {
                amiga_runtime::register_cleanup(close_leaked_resources);
                CLEANUP_REGISTERED = true;
            }
        }
        update(&mut *(&raw mut OPEN_RESOURCES));
        exec::Permit(base);
    }
}

fn track(resource: Resource) {
    with_resources(|resources| resources.push(resource));
}

fn untrack(is_match: impl Fn(&Resource) -> bool) {
    with_resources(|resources| {
        if let Some(index) = resources.iter().rposition(|resource| is_match(resource)) {
            resources.remove(index);
        }
    });
}

fn close_leaked_resources() {
    // SAFETY: runs once at exit, after other threads have ended. Reverse order closes
    // windows before their library.
    unsafe {
        let resources = &mut *(&raw mut OPEN_RESOURCES);
        while let Some(resource) = resources.pop() {
            match resource {
                Resource::Window { base, raw } => {
                    intuition::CloseWindow(base, raw);
                }
                Resource::Screen { base, raw } => {
                    intuition::CloseScreen(base, raw);
                }
                Resource::Library(library) => {
                    exec::CloseLibrary(sys::exec_base(), library);
                }
            }
        }
        *resources = Vec::new();
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
/// Failure to open a required library or create a window.
pub enum AmigaError {
    /// The library is missing or older than the required version.
    LibraryUnavailable {
        /// NDK library name.
        name: &'static str,
        /// Minimum required library version.
        version: u32,
    },
    /// Intuition could not open the window.
    WindowOpenFailed,
    /// Text contains an embedded NUL.
    InvalidText,
}

impl fmt::Display for AmigaError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::LibraryUnavailable { name, version } => write!(f, "cannot open {name} version {version}"),
            Self::WindowOpenFailed => f.write_str("cannot open window"),
            Self::InvalidText => f.write_str("text contains a NUL character"),
        }
    }
}

#[cfg(feature = "std")]
impl std::error::Error for AmigaError {}

/// Handle to exec.library, which is always open.
pub struct Exec {
    base: exec::Base,
    _single_task: PhantomData<*mut ()>,
}

impl Exec {
    /// Attaches to ExecBase and requires AmigaOS version 37 or newer.
    pub fn attach() -> Result<Self, AmigaError> {
        let base = sys::exec_base();
        // SAFETY: exec_base always returns a valid ExecBase.
        let version = unsafe { (*base).LibNode.lib_Version } as u32;
        if version < MIN_OS_VERSION {
            return Err(AmigaError::LibraryUnavailable { name: "exec.library", version: MIN_OS_VERSION });
        }
        Ok(Self { base, _single_task: PhantomData })
    }

    /// Returns the borrowed ExecBase pointer for raw NDK calls.
    pub fn raw(&self) -> exec::Base {
        self.base
    }

    /// Returns CPU class reported by Exec at runtime; it may be lower than the
    /// installed CPU.
    pub fn cpu_class(&self) -> hardware::CpuClass {
        // SAFETY: ExecBase lives for the operating system's lifetime.
        let flags = unsafe { (&raw const (*self.base).AttnFlags).read_volatile() };
        hardware::cpu_class(u32::from(flags))
    }

    /// Returns the installed FPU class reported by Exec at runtime.
    ///
    /// This does not change the executable's software-floating-point ABI.
    pub fn fpu_class(&self) -> hardware::FpuClass {
        // SAFETY: ExecBase lives for the operating system's lifetime.
        let flags = unsafe { (&raw const (*self.base).AttnFlags).read_volatile() };
        hardware::fpu_class(u32::from(flags))
    }

    /// Whether Exec reports an FPGA-based CPU; this does not identify Apollo 68080.
    pub fn fpga_cpu(&self) -> bool {
        // SAFETY: ExecBase lives for the operating system's lifetime.
        let flags = unsafe { (&raw const (*self.base).AttnFlags).read_volatile() };
        u32::from(flags) & t::AFF_FPGA != 0
    }

    fn open_library(&self, name: &'static CStr) -> Result<Library, AmigaError> {
        let library = Library::open(name, MIN_OS_VERSION).ok_or_else(|| {
            let name = name.to_str().unwrap_or("library");
            AmigaError::LibraryUnavailable { name, version: MIN_OS_VERSION }
        })?;
        track(Resource::Library(library.raw()));
        Ok(library)
    }
}

/// An open graphics.library.
pub struct Graphics<'e> {
    _exec: &'e Exec,
    base: graphics::Base,
    _library: Library,
}

impl<'e> Graphics<'e> {
    /// Opens `graphics.library` for the lifetime of `exec`.
    pub fn open(exec: &'e Exec) -> Result<Self, AmigaError> {
        let library = exec.open_library(graphics::NAME)?;
        Ok(Self { _exec: exec, base: library.raw().cast(), _library: library })
    }

    /// Returns the borrowed graphics library base for raw NDK calls.
    pub fn raw(&self) -> graphics::Base {
        self.base
    }

    /// Returns native custom-chip generation reported by graphics.library.
    ///
    /// RTG display modes can coexist with any native chipset.
    pub fn chipset(&self) -> hardware::Chipset {
        // SAFETY: this library base remains open for the lifetime of `self`.
        let bits = unsafe { (&raw const (*self.base).ChipRevBits0).read_volatile() };
        hardware::chipset(u32::from(bits))
    }

    /// Whether graphics.library currently lists an available non-native display mode.
    ///
    /// This checks the display database for a foreign mode or a non-native
    /// monitor ID. Custom monitor drivers can also use non-native IDs. A false
    /// result does not rule out a card whose driver has not registered modes.
    pub fn rtg_modes_available(&self) -> bool {
        let mut id = t::INVALID_ID as u32;
        loop {
            // SAFETY: this graphics.library base remains open and the previous ID came from its database.
            id = unsafe { graphics::NextDisplayInfo(self.base, id) };
            if id == t::INVALID_ID as u32 {
                return false;
            }
            let mut info = core::mem::MaybeUninit::<t::DisplayInfo>::zeroed();
            // SAFETY: graphics.library writes at most the supplied DisplayInfo size.
            let copied = unsafe {
                graphics::GetDisplayInfoData(
                    self.base,
                    core::ptr::null_mut(),
                    info.as_mut_ptr().cast(),
                    core::mem::size_of::<t::DisplayInfo>() as u32,
                    t::DTAG_DISP,
                    id,
                )
            };
            if copied as usize >= core::mem::offset_of!(t::DisplayInfo, PropertyFlags) + core::mem::size_of::<u32>() {
                // SAFETY: zero initialization makes all DisplayInfo fields valid, including any not filled by the OS.
                let info = unsafe { info.assume_init() };
                if info.NotAvailable == 0
                    && (info.PropertyFlags & t::DIPF_IS_FOREIGN != 0 || !hardware::native_monitor(id))
                {
                    return true;
                }
            }
        }
    }
}

impl Drop for Graphics<'_> {
    fn drop(&mut self) {
        untrack(|resource| matches!(resource, Resource::Library(open) if *open == self.base.cast()));
    }
}

/// An open intuition.library.
pub struct Intuition<'e> {
    exec: &'e Exec,
    base: intuition::Base,
    _library: Library,
}

impl<'e> Intuition<'e> {
    /// Opens `intuition.library` for the lifetime of `exec`.
    pub fn open(exec: &'e Exec) -> Result<Self, AmigaError> {
        let library = exec.open_library(intuition::NAME)?;
        Ok(Self { exec, base: library.raw().cast(), _library: library })
    }

    /// Returns the borrowed Intuition library base for raw NDK calls.
    pub fn raw(&self) -> intuition::Base {
        self.base
    }

    /// Starts a window builder with Latin-1 title conversion.
    ///
    /// Characters outside Latin-1 become `?`; embedded NUL returns
    /// [`AmigaError::InvalidText`] when the builder opens.
    pub fn window<'i>(&'i self, title: &str) -> WindowBuilder<'i, 'e> {
        WindowBuilder { intuition: self, title: latin1_cstring(title), width: 320, height: 200, close_gadget: false, keyboard: false, mouse: false, screen_fallback: false }
    }
}

impl Drop for Intuition<'_> {
    fn drop(&mut self) {
        untrack(|resource| matches!(resource, Resource::Library(open) if *open == self.base.cast()));
    }
}

/// AmigaOS text is Latin-1. Characters outside it become `?`.
fn latin1_cstring(text: &str) -> Result<Box<[u8]>, AmigaError> {
    let mut output = Vec::with_capacity(text.len() + 1);
    for character in text.chars() {
        match character as u32 {
            0 => return Err(AmigaError::InvalidText),
            code @ 1..=0xFF => output.push(code as u8),
            _ => output.push(b'?'),
        }
    }
    output.push(0);
    Ok(output.into_boxed_slice())
}

/// Configures an Intuition window before opening it.
///
/// Defaults to a 320×200 window with input event classes disabled.
pub struct WindowBuilder<'i, 'e> {
    intuition: &'i Intuition<'e>,
    title: Result<Box<[u8]>, AmigaError>,
    width: u16,
    height: u16,
    close_gadget: bool,
    keyboard: bool,
    mouse: bool,
    screen_fallback: bool,
}

impl<'i, 'e> WindowBuilder<'i, 'e> {
    /// Sets requested window width and height in pixels.
    pub fn size(mut self, width: u16, height: u16) -> Self {
        self.width = width;
        self.height = height;
        self
    }

    /// Enables or disables the close gadget and its close event.
    pub fn close_gadget(mut self, enabled: bool) -> Self {
        self.close_gadget = enabled;
        self
    }

    /// Enables or disables vanilla key events.
    pub fn keyboard(mut self, enabled: bool) -> Self {
        self.keyboard = enabled;
        self
    }

    /// Enables or disables mouse button events.
    pub fn mouse(mut self, enabled: bool) -> Self {
        self.mouse = enabled;
        self
    }

    /// Opens a private HiRes screen if no public screen accepts the window.
    pub fn screen_fallback(mut self, enabled: bool) -> Self {
        self.screen_fallback = enabled;
        self
    }

    /// Opens the window on a public screen, or a private screen when enabled.
    ///
    /// Returns [`AmigaError::WindowOpenFailed`] if Intuition rejects both.
    /// The returned [`Window`] closes any private screen when dropped.
    pub fn open(self) -> Result<Window<'i, 'e>, AmigaError> {
        let title = self.title?;
        let mut flags = t::WFLG_DRAGBAR
            | t::WFLG_DEPTHGADGET
            | t::WFLG_ACTIVATE
            | t::WFLG_SMART_REFRESH
            | t::WFLG_GIMMEZEROZERO;
        if self.close_gadget {
            flags |= t::WFLG_CLOSEGADGET;
        }

        let tag = |id: u32, data: u32| t::TagItem { ti_Tag: id, ti_Data: data };
        let mut tags = [
            tag(t::WA_Title, title.as_ptr() as u32),
            tag(t::WA_Width, self.width as u32),
            tag(t::WA_Height, self.height as u32),
            tag(t::WA_Flags, flags),
            // A non-zero IDCMP guarantees the window has a UserPort to wait on.
            tag(t::WA_IDCMP, t::IDCMP_CLOSEWINDOW
                | if self.keyboard { t::IDCMP_VANILLAKEY } else { 0 }
                | if self.mouse { t::IDCMP_MOUSEBUTTONS } else { 0 }),
            tag(t::WA_AutoAdjust, 1),
            tag(t::TAG_DONE, 0),
            tag(t::TAG_DONE, 0),
        ];

        // SAFETY: tags are terminated, and the title is stored in the Window.
        let mut raw = unsafe { sys::OpenWindowTagList(self.intuition.base, null(), tags.as_ptr()) };
        let mut owned_screen = core::ptr::null_mut();
        if raw.is_null() && self.screen_fallback {
            let screen_tags = [
                tag(t::SA_DisplayID, t::HIRES_KEY),
                tag(t::SA_Width, self.width.max(640) as u32),
                tag(t::SA_Height, self.height.max(256) as u32),
                tag(t::SA_Depth, 2),
                tag(t::SA_Title, title.as_ptr() as u32),
                tag(t::SA_Type, t::CUSTOMSCREEN),
                tag(t::TAG_DONE, 0),
            ];
            // SAFETY: tag array is terminated; title lives through the window.
            owned_screen = unsafe { sys::OpenScreenTagList(self.intuition.base, null(), screen_tags.as_ptr()) };
            if !owned_screen.is_null() {
                track(Resource::Screen { base: self.intuition.base, raw: owned_screen });
                tags[6] = tag(t::WA_CustomScreen, owned_screen as u32);
                // SAFETY: private screen stays open through the window's lifetime.
                raw = unsafe { sys::OpenWindowTagList(self.intuition.base, null(), tags.as_ptr()) };
            }
        }
        if raw.is_null() {
            if !owned_screen.is_null() {
                untrack(|resource| matches!(resource, Resource::Screen { raw, .. } if *raw == owned_screen));
                // SAFETY: this screen has no open window.
                unsafe { sys::CloseScreen(self.intuition.base, owned_screen) };
            }
            return Err(AmigaError::WindowOpenFailed);
        }
        track(Resource::Window { base: self.intuition.base, raw });
        Ok(Window { intuition: self.intuition, raw, owned_screen, _title: title })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
/// One Intuition input event delivered by [`Window::wait_event`].
pub enum Event {
    /// User activated the close gadget.
    CloseRequested,
    /// Vanilla key code from IDCMP.
    Key(u8),
    /// Select button pressed inside window coordinates.
    MouseDown {
        /// Horizontal position inside window borders.
        x: i16,
        /// Vertical position inside window borders.
        y: i16,
    },
}

/// An open Intuition window. Drawing coordinates start inside the borders.
pub struct Window<'i, 'e> {
    intuition: &'i Intuition<'e>,
    raw: *mut t::Window,
    owned_screen: *mut t::Screen,
    // Intuition keeps this pointer for as long as the window is open.
    _title: Box<[u8]>,
}

impl Window<'_, '_> {
    /// Returns the borrowed Intuition window pointer for raw NDK calls.
    pub fn raw(&self) -> *mut t::Window {
        self.raw
    }

    /// Borrows this window's RastPort with an open graphics library.
    pub fn canvas<'w, 'g>(&'w mut self, graphics: &'g Graphics<'_>) -> Canvas<'w, 'g> {
        // SAFETY: raw remains open while this Window exists.
        let rastport = unsafe { (*self.raw).RPort };
        Canvas { graphics: graphics.base, rastport, _borrows: PhantomData }
    }

    /// Waits for the next event. Returns `None` when the user presses Ctrl-C.
    pub fn wait_event(&mut self) -> Result<Option<Event>, AmigaError> {
        let base = self.intuition.exec.base;
        // SAFETY: WA_IDCMP guarantees a valid UserPort while the window is open.
        unsafe {
            let port = (*self.raw).UserPort;
            let window_signal = 1u32 << (*port).mp_SigBit;
            loop {
                loop {
                    let message = exec::GetMsg(base, port);
                    if message.is_null() {
                        break;
                    }
                    let class = (*message.cast::<t::IntuiMessage>()).Class;
                    let code = (*message.cast::<t::IntuiMessage>()).Code;
                    let x = (*message.cast::<t::IntuiMessage>()).MouseX - (*self.raw).BorderLeft as i16;
                    let y = (*message.cast::<t::IntuiMessage>()).MouseY - (*self.raw).BorderTop as i16;
                    exec::ReplyMsg(base, message);
                    if class == t::IDCMP_CLOSEWINDOW {
                        return Ok(Some(Event::CloseRequested));
                    }
                    if class == t::IDCMP_VANILLAKEY {
                        return Ok(Some(Event::Key(code as u8)));
                    }
                    if class == t::IDCMP_MOUSEBUTTONS && code == t::SELECTDOWN as u16 {
                        return Ok(Some(Event::MouseDown { x, y }));
                    }
                }
                if exec::Wait(base, window_signal | t::SIGBREAKF_CTRL_C) & t::SIGBREAKF_CTRL_C != 0 {
                    return Ok(None);
                }
            }
        }
    }
}

impl Drop for Window<'_, '_> {
    fn drop(&mut self) {
        let window = self.raw;
        untrack(|resource| matches!(resource, Resource::Window { raw, .. } if *raw == window));
        // SAFETY: raw was opened by OpenWindowTagList and is closed exactly once.
        unsafe { intuition::CloseWindow(self.intuition.base, self.raw) };
        if !self.owned_screen.is_null() {
            let screen = self.owned_screen;
            untrack(|resource| matches!(resource, Resource::Screen { raw, .. } if *raw == screen));
            // SAFETY: its only window is now closed.
            unsafe { intuition::CloseScreen(self.intuition.base, screen) };
        }
    }
}

/// Drawing surface for a window.
pub struct Canvas<'w, 'g> {
    graphics: graphics::Base,
    rastport: *mut t::RastPort,
    _borrows: PhantomData<(&'w mut (), &'g ())>,
}

impl Canvas<'_, '_> {
    /// Selects a pen for subsequent drawing operations.
    pub fn set_pen(&mut self, pen: u8) {
        // SAFETY: Canvas borrows the open window and graphics library.
        unsafe { graphics::SetAPen(self.graphics, self.rastport, pen) };
    }

    /// Draws a line between two points in window interior coordinates.
    pub fn line(&mut self, x0: i16, y0: i16, x1: i16, y1: i16) {
        // SAFETY: Canvas borrows the open window and graphics library.
        unsafe {
            graphics::Move(self.graphics, self.rastport, x0, y0);
            graphics::Draw(self.graphics, self.rastport, x1, y1);
        }
    }

    /// Draws up to 65,535 bytes at the given baseline position.
    ///
    /// Bytes use the active Amiga font's character encoding.
    pub fn text(&mut self, x: i16, y: i16, bytes: &[u8]) {
        let len = bytes.len().min(u16::MAX as usize);
        // SAFETY: Text reads exactly len bytes during this call.
        unsafe {
            graphics::Move(self.graphics, self.rastport, x, y);
            graphics::Text(self.graphics, self.rastport, bytes.as_ptr().cast(), len as u16);
        }
    }

    /// Fills a rectangle from `(x, y)` with width and height in pixels.
    ///
    /// Non-positive sizes are ignored.
    pub fn fill_rect(&mut self, x: i16, y: i16, width: i16, height: i16) {
        if width <= 0 || height <= 0 { return; }
        let right = (x as i32 + width as i32 - 1).min(i16::MAX as i32) as i16;
        let bottom = (y as i32 + height as i32 - 1).min(i16::MAX as i32) as i16;
        // SAFETY: Canvas borrows the open window and graphics library.
        unsafe { graphics::RectFill(self.graphics, self.rastport, x, y, right, bottom) };
    }

    /// Draws a rectangle outline at `(x, y)` with the given size.
    pub fn rect(&mut self, x: i16, y: i16, width: i16, height: i16) {
        if width <= 0 || height <= 0 {
            return;
        }
        let right = (x as i32 + width as i32 - 1).min(i16::MAX as i32) as i16;
        let bottom = (y as i32 + height as i32 - 1).min(i16::MAX as i32) as i16;
        self.line(x, y, right, y);
        self.line(right, y, right, bottom);
        self.line(right, bottom, x, bottom);
        self.line(x, bottom, x, y);
    }
}
