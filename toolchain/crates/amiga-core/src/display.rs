//! Exec, graphics, and Intuition handles, windows, and drawing.
//!
//! Libraries and windows close themselves when dropped. Every wrapper exposes
//! `raw()` so code can drop to the NDK for anything not wrapped yet. An open
//! window or screen is also closed at process exit if it was leaked.

use crate::{Library, hardware};
use alloc::{boxed::Box, vec::Vec};
use amiga_sys::{self as sys, exec, graphics, icon, intuition, p96, types as t};
use amiga_sys::exit::{Reserved, Tracked};
use core::ffi::CStr;
use core::fmt;
use core::marker::PhantomData;
use core::ptr::null;

mod bitmap;
pub use bitmap::{LockedRows, PackedFormat, PrivateBitmap};

const MIN_OS_VERSION: u32 = 37;

/// Display resources; each owner lists one with the exit registry.
pub(crate) enum Resource {
    Screen { base: intuition::Base, raw: *mut t::Screen },
    PublicScreen { base: intuition::Base, raw: *mut t::Screen },
    Window { base: intuition::Base, raw: *mut t::Window },
    P96Bitmap { base: p96::Base, raw: *mut t::BitMap },
    P96Lock { base: p96::Base, raw: *mut t::BitMap, key: i32 },
    Sprite { base: graphics::Base, raw: *mut t::SimpleSprite },
    /// Sound channels; closing them stops their sounds first.
    Audio(*mut crate::audio::Inner),
}

impl Drop for Resource {
    fn drop(&mut self) {
        // SAFETY: each listed state owns its resource; parent links keep the
        // library and screen open until this drop finishes.
        unsafe {
            match *self {
                Self::PublicScreen { base, raw } => intuition::UnlockPubScreen(base, null(), raw),
                Self::Window { base, raw } => {
                    sys::dos::forget_window(raw.cast());
                    intuition::CloseWindow(base, raw);
                }
                Self::Screen { base, raw } => { intuition::CloseScreen(base, raw); }
                Self::P96Bitmap { base, raw } => p96::free_bitmap(base, raw),
                Self::P96Lock { base, raw, key } => p96::unlock_bitmap(base, raw, key),
                Self::Sprite { base, raw } => {
                    crate::game::release_sprite(base, raw);
                    drop(Box::from_raw(raw));
                }
                Self::Audio(inner) => { crate::audio::release_leaked(inner); }
            }
        }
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
    /// Intuition could not open the screen: the display mode is missing, or
    /// there is not enough chip RAM.
    ScreenOpenFailed,
    /// Intuition rejected a temporary screen with this `SA_ErrorCode` value.
    ScreenOpenCode(u32),
    /// Not enough memory.
    NoMemory,
    /// Every hardware sprite is in use.
    NoFreeSprite,
}

impl fmt::Display for AmigaError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::LibraryUnavailable { name, version } => write!(f, "cannot open {name} version {version}"),
            Self::WindowOpenFailed => f.write_str("cannot open window"),
            Self::InvalidText => f.write_str("text contains a NUL character"),
            Self::ScreenOpenFailed => f.write_str("cannot open screen"),
            Self::ScreenOpenCode(code) => write!(f, "cannot open screen (Intuition error {code})"),
            Self::NoMemory => f.write_str("not enough memory"),
            Self::NoFreeSprite => f.write_str("no hardware sprite is free"),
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

/// Chip and Fast RAM totals and free bytes captured in one Exec scheduler
/// critical section. Other tasks may allocate memory after capture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MemorySnapshot {
    /// Total Chip RAM in bytes.
    pub chip_total: u32,
    /// Free Chip RAM in bytes.
    pub chip_free: u32,
    /// Total Fast RAM in bytes.
    pub fast_total: u32,
    /// Free Fast RAM in bytes.
    pub fast_free: u32,
}

/// Library metadata copied while Exec's resident list was stable.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ResidentDetails {
    /// Version and other resident fields at capture time.
    pub info: ResidentInfo,
    /// Number of ID-string bytes copied into the caller's buffer.
    pub id_len: usize,
}

/// Caller buffer cannot hold a resident's complete ID string.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ResidentIdTooLong {
    /// Minimum buffer length required at capture time.
    pub needed: usize,
}

/// Copy of an Exec library or device list entry captured while task switching was inhibited.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ResidentInfo {
    /// Address at capture time; the entry may disappear immediately afterward.
    pub address: u32,
    /// Library or device version.
    pub version: u16,
    /// Library or device revision.
    pub revision: u16,
    /// Open count at capture time.
    pub open_count: u16,
    /// Exec library/device flags at capture time.
    pub flags: u8,
}

/// Named task state captured while Exec task switching was inhibited.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TaskInfo {
    /// Scheduler priority.
    pub priority: i8,
    /// Exec task state code.
    pub state: u8,
    /// Signals currently awaited.
    pub waiting: u32,
    /// Signals received.
    pub received: u32,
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

    /// Version and revision of a library opened at `minimum_version` or newer.
    pub fn library_version(&self, name: &CStr, minimum_version: u32) -> Option<(u16, u16)> {
        Library::open(name, minimum_version).map(|library| library.version_revision())
    }

    /// Takes this task's pending Ctrl-C signal, if any.
    pub fn take_ctrl_c(&self) -> bool {
        // SAFETY: SetSignal reads and clears this task's own Ctrl-C bit.
        unsafe { sys::SetSignal(self.base, 0, t::SIGBREAKF_CTRL_C) & t::SIGBREAKF_CTRL_C != 0 }
    }

    /// Waits for any signal in `mask` and returns the signals received.
    pub fn wait_signals(&self, mask: u32) -> u32 {
        // SAFETY: ExecBase is live; Wait blocks only this task.
        unsafe { exec::Wait(self.base, mask) }
    }

    /// Reads or changes a named task's priority while keeping that task alive.
    /// Returns its priority before and after the optional change.
    pub fn task_priority(&self, name: &CStr, requested: Option<i8>) -> Option<(i8, i8)> {
        // SAFETY: Forbid keeps the named task alive through lookup, optional
        // SetTaskPri, and both priority reads. Permit balances every path.
        unsafe {
            exec::Forbid(self.base);
            let task = exec::FindTask(self.base, name.as_ptr().cast());
            let result = if task.is_null() {
                None
            } else {
                let old = (*task).tc_Node.ln_Pri;
                if let Some(priority) = requested {
                    exec::SetTaskPri(self.base, task, i32::from(priority));
                }
                Some((old, (*task).tc_Node.ln_Pri))
            };
            exec::Permit(self.base);
            result
        }
    }

    /// Snapshot a named task without returning a pointer that can expire.
    pub fn task_info(&self, name: &CStr) -> Option<TaskInfo> {
        // SAFETY: Forbid keeps the task live through lookup and field copies.
        unsafe {
            exec::Forbid(self.base);
            let task = exec::FindTask(self.base, name.as_ptr().cast());
            let result = task.as_ref().map(|task| TaskInfo {
                priority: task.tc_Node.ln_Pri,
                state: task.tc_State,
                waiting: task.tc_SigWait,
                received: task.tc_SigRecvd,
            });
            exec::Permit(self.base);
            result
        }
    }

    /// Capture Chip and Fast RAM totals and free bytes together.
    pub fn memory_snapshot(&self) -> MemorySnapshot {
        // SAFETY: Forbid/Permit bracket a short series of read-only Exec calls.
        unsafe {
            exec::Forbid(self.base);
            let snapshot = MemorySnapshot {
                chip_total: exec::AvailMem(self.base, t::MEMF_CHIP | t::MEMF_TOTAL),
                chip_free: exec::AvailMem(self.base, t::MEMF_CHIP),
                fast_total: exec::AvailMem(self.base, t::MEMF_FAST | t::MEMF_TOTAL),
                fast_free: exec::AvailMem(self.base, t::MEMF_FAST),
            };
            exec::Permit(self.base);
            snapshot
        }
    }

    /// Largest currently free block of Chip or Fast RAM.
    pub fn largest_memory_block(&self, chip: bool) -> u32 {
        let kind = if chip { t::MEMF_CHIP } else { t::MEMF_FAST };
        // SAFETY: ExecBase is live, and the flags are valid AvailMem requirements.
        unsafe { exec::AvailMem(self.base, kind | t::MEMF_LARGEST) }
    }

    /// Snapshot a named library or device without returning a dangling pointer.
    pub fn resident_info(&self, name: &CStr, device: bool) -> Option<ResidentInfo> {
        // SAFETY: Forbid stabilizes Exec's list through the lookup and field copies.
        unsafe {
            exec::Forbid(self.base);
            let list = if device { &raw mut (*self.base).DeviceList } else { &raw mut (*self.base).LibList };
            let entry = exec::FindName(self.base, list, name.as_ptr().cast()).cast::<t::Library>();
            let result = entry.as_ref().map(|entry| ResidentInfo {
                address: entry as *const t::Library as u32,
                version: entry.lib_Version,
                revision: entry.lib_Revision,
                open_count: entry.lib_OpenCnt,
                flags: entry.lib_Flags,
            });
            exec::Permit(self.base);
            result
        }
    }

    /// Copies a resident's version and Latin-1 ID string without leaving a
    /// pointer into Exec's list. Returns an error if `id` cannot hold the full ID.
    pub fn resident_details(
        &self,
        name: &CStr,
        device: bool,
        id: &mut [u8],
    ) -> Result<Option<ResidentDetails>, ResidentIdTooLong> {
        // SAFETY: Forbid keeps the list entry and ID pointer live through the copy.
        unsafe {
            exec::Forbid(self.base);
            let list = if device {
                &raw mut (*self.base).DeviceList
            } else {
                &raw mut (*self.base).LibList
            };
            let entry = exec::FindName(self.base, list, name.as_ptr().cast()).cast::<t::Library>();
            let result = entry
                .as_ref()
                .map(|entry| {
                    let bytes = if entry.lib_IdString.is_null() {
                        &[][..]
                    } else {
                        CStr::from_ptr(entry.lib_IdString.cast()).to_bytes()
                    };
                    if bytes.len() > id.len() {
                        return Err(ResidentIdTooLong {
                            needed: bytes.len(),
                        });
                    }
                    id[..bytes.len()].copy_from_slice(bytes);
                    Ok(ResidentDetails {
                        info: ResidentInfo {
                            address: entry as *const t::Library as u32,
                            version: entry.lib_Version,
                            revision: entry.lib_Revision,
                            open_count: entry.lib_OpenCnt,
                            flags: entry.lib_Flags,
                        },
                        id_len: bytes.len(),
                    })
                })
                .transpose();
            exec::Permit(self.base);
            result
        }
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

    /// Wait for graphics.library to finish pending blits before releasing a screen.
    pub fn wait_blit(&self) {
        // SAFETY: graphics.library stays open for this call.
        unsafe { graphics::WaitBlit(self.base) };
    }

    /// Wait until the next display frame, yielding the current task.
    pub fn wait_frame(&self) {
        // SAFETY: graphics.library stays open for this call.
        unsafe { graphics::WaitTOF(self.base) };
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

/// One Picasso96 mode found in graphics.library's display database.
#[derive(Clone, Copy, Debug)]
pub struct P96Mode<'a> {
    /// Display ID accepted by graphics.library.
    pub id: u32,
    /// Board name owned by Picasso96; valid only during the visitor call.
    pub board_name: &'a CStr,
    /// Picasso96 RGB format number.
    pub rgb_format: u32,
    /// Bytes returned by GetDisplayInfoData.
    pub dimensions_bytes: u32,
    /// Maximum bitplane depth.
    pub max_depth: u16,
    /// Nominal width in pixels; meaningful only when `dimensions_complete`.
    pub width: i32,
    /// Nominal height in pixels; meaningful only when `dimensions_complete`.
    pub height: i32,
    /// Whether the complete nominal rectangle was returned.
    pub dimensions_complete: bool,
}

/// Picasso96 mode inventory failed because the display database did not end
/// within its fixed walk limit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum P96ModeError {
    /// More than 4096 display IDs were returned.
    WalkLimit,
}

impl core::fmt::Display for P96ModeError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self { Self::WalkLimit => f.write_str("Picasso96 mode list exceeded 4096 entries") }
    }
}

impl core::error::Error for P96ModeError {}

/// Picasso96API.library plus graphics.library, both closed on drop.
pub struct Picasso96 {
    // Drop P96 before graphics; its expunge path may use graphics.library.
    p96: Library,
    graphics: Library,
}

impl Picasso96 {
    /// Picasso96 palette-indexed pixel format.
    pub const RGB_FORMAT_CLUT: u32 = p96::RGBFB_CLUT;
    /// Picasso96 16-bit RGB565 pixel format.
    pub const RGB_FORMAT_R5G6B5: u32 = p96::RGBFB_R5G6B5;
    /// Upper display-ID bits identifying the monitor driver.
    pub const MONITOR_ID_MASK: u32 = t::MONITOR_ID_MASK;

    /// Open graphics.library V39+ and Picasso96API.library V2+.
    pub fn open() -> Result<Self, AmigaError> {
        let graphics = Library::open(graphics::NAME, 39).ok_or(AmigaError::LibraryUnavailable {
            name: "graphics.library", version: 39,
        })?;
        let p96 = Library::open(p96::NAME, 2).ok_or(AmigaError::LibraryUnavailable {
            name: "Picasso96API.library", version: 2,
        })?;
        Ok(Self { p96, graphics })
    }

    /// Graphics and Picasso96 library version and revision pairs.
    pub fn versions(&self) -> ((u16, u16), (u16, u16)) {
        // SAFETY: both library bases stay open for this handle's lifetime.
        unsafe {
            let gfx = self.graphics.raw();
            let p96 = self.p96.raw();
            (((*gfx).lib_Version, (*gfx).lib_Revision),
             ((*p96).lib_Version, (*p96).lib_Revision))
        }
    }

    /// Borrowed Picasso96 library base address for diagnostics.
    pub fn base_address(&self) -> u32 {
        self.p96.raw() as u32
    }

    /// Visit Picasso96 modes without allocating or changing a screen.
    /// Returning `false` from `visit` stops the walk.
    pub fn visit_modes(&self, mut visit: impl for<'a> FnMut(P96Mode<'a>) -> bool) -> Result<(), P96ModeError> {
        let mut id = t::INVALID_ID as u32;
        let mut visited = 0u32;
        loop {
            // SAFETY: graphics library remains open and id came from its display database.
            id = unsafe { graphics::NextDisplayInfo(self.graphics.raw().cast(), id) };
            if id == t::INVALID_ID as u32 { return Ok(()); }
            visited += 1;
            if visited > 4096 { return Err(P96ModeError::WalkLimit); }
            // SAFETY: P96 library stays open, and id is a live display ID.
            if unsafe { p96::get_mode_id_attr(self.p96.raw(), id, p96::P96IDA_ISP96) } == 0 { continue; }
            // SAFETY: P96 returns a stable NUL-terminated name for this mode.
            let board = unsafe { p96::get_mode_id_attr(self.p96.raw(), id, p96::P96IDA_BOARDNAME) };
            if board == 0 { continue; }
            let board_name = unsafe { CStr::from_ptr(board as usize as *const i8) };
            let mut dims = core::mem::MaybeUninit::<t::DimensionInfo>::zeroed();
            // SAFETY: graphics.library writes no more than the supplied buffer size.
            let copied = unsafe { graphics::GetDisplayInfoData(self.graphics.raw().cast(),
                core::ptr::null_mut(), dims.as_mut_ptr().cast(),
                core::mem::size_of::<t::DimensionInfo>() as u32, t::DTAG_DIMS, id) };
            // SAFETY: zero initialization makes the whole record valid even on short writes.
            let dims = unsafe { dims.assume_init() };
            // SAFETY: P96 library stays open, and id is a live display ID.
            let rgb_format = unsafe { p96::get_mode_id_attr(self.p96.raw(), id, p96::P96IDA_RGBFORMAT) };
            let mode = P96Mode {
                id, board_name, rgb_format, dimensions_bytes: copied,
                max_depth: dims.MaxDepth,
                width: i32::from(dims.Nominal.MaxX) - i32::from(dims.Nominal.MinX) + 1,
                height: i32::from(dims.Nominal.MaxY) - i32::from(dims.Nominal.MinY) + 1,
                dimensions_complete: copied as usize >= core::mem::offset_of!(t::DimensionInfo, Nominal)
                    + core::mem::size_of::<t::Rectangle>(),
            };
            if !visit(mode) { return Ok(()); }
        }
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

    /// Copies geometry and font details for a named window on a public screen.
    /// No Intuition pointer escapes the screen lock or Intuition lock.
    pub fn public_window_info(&self, screen_name: &CStr, title: &CStr) -> Option<PublicWindowInfo> {
        // SAFETY: the public screen remains locked until the snapshot is complete.
        let screen = unsafe { intuition::LockPubScreen(self.base, screen_name.as_ptr().cast()) };
        if screen.is_null() {
            return None;
        }
        let held = WorkbenchScreen {
            base: self.base,
            screen,
            draw: core::ptr::null_mut(),
        };
        // SAFETY: LockIBase stabilizes Intuition’s window list and font pointers
        // while we copy them. UnlockIBase runs before the public screen unlocks.
        let result = unsafe {
            let lock = intuition::LockIBase(self.base, 0);
            let mut window = (*screen).FirstWindow;
            let mut found = None;
            while !window.is_null() {
                let current = &*window;
                if !current.Title.is_null() && current.Title.addr() != usize::MAX
                    && CStr::from_ptr(current.Title.cast()).to_bytes() == title.to_bytes()
                {
                    let port = current.RPort.as_ref();
                    if let Some(port) = port.filter(|port| !port.Font.is_null()) {
                        let mut font = [0u8; 80];
                        let name = (*port.Font).tf_Message.mn_Node.ln_Name;
                        if !name.is_null() {
                            let bytes = CStr::from_ptr(name.cast()).to_bytes();
                            let length = bytes.len().min(font.len() - 1);
                            font[..length].copy_from_slice(&bytes[..length]);
                        }
                        let width = current.Width as u16;
                        let height = current.Height as u16;
                        found = Some(PublicWindowInfo {
                            left: current.LeftEdge,
                            top: current.TopEdge,
                            width,
                            height,
                            inner_width: width.saturating_sub(
                                current.BorderLeft.max(0) as u16
                                    + current.BorderRight.max(0) as u16,
                            ),
                            inner_height: height.saturating_sub(
                                current.BorderTop.max(0) as u16
                                    + current.BorderBottom.max(0) as u16,
                            ),
                            font_width: port.TxWidth as u16,
                            font_height: port.TxHeight as u16,
                            font,
                        });
                    }
                    break;
                }
                window = current.NextWindow;
            }
            intuition::UnlockIBase(self.base, lock);
            found
        };
        drop(held);
        result
    }

    /// Captures the active Workbench screen without changing preferences.
    pub fn workbench_identity(&self, picasso: &Picasso96) -> Result<WorkbenchIdentity, AmigaError> {
        // SAFETY: Intuition handle remains open through the version check.
        if unsafe { (*self.base).LibNode.lib_Version } < 39 {
            return Err(AmigaError::LibraryUnavailable { name: "intuition.library", version: 39 });
        }
        // SAFETY: the public screen stays locked through every field and bitmap query.
        unsafe {
            let screen = intuition::LockPubScreen(self.base, c"Workbench".as_ptr().cast());
            if screen.is_null() { return Err(AmigaError::ScreenOpenFailed); }
            let held = WorkbenchScreen { base: self.base, screen, draw: core::ptr::null_mut() };
            let screen = &*screen;
            let bitmap = screen.RastPort.BitMap;
            if bitmap.is_null() { return Err(AmigaError::ScreenOpenFailed); }
            let graphics = picasso.graphics.raw().cast();
            let p96 = picasso.p96.raw();
            let rtg = p96::get_bitmap_attr(p96, bitmap, p96::P96BMA_ISP96);
            let identity = WorkbenchIdentity {
                display_id: graphics::GetVPModeID(graphics, &screen.ViewPort) as u32,
                rtg,
                width: screen.Width as u16,
                height: screen.Height as u16,
                depth: graphics::GetBitMapAttr(graphics, bitmap, t::BMA_DEPTH),
                format: if rtg == 0 { 0 } else { p96::get_bitmap_attr(p96, bitmap, p96::P96BMA_RGBFORMAT) },
                onboard: if rtg == 0 { 0 } else { p96::get_bitmap_attr(p96, bitmap, p96::P96BMA_ISONBOARD) },
            };
            drop(held);
            Ok(identity)
        }
    }

    /// Locks a named public screen until this guard drops.
    pub fn lock_public_screen(&self, name: &CStr) -> Option<PublicScreenLock<'_, 'e>> {
        let node = Reserved::<Resource>::new()?;
        // SAFETY: name is NUL-terminated and the lock stays held in the guard.
        let raw = unsafe { intuition::LockPubScreen(self.base, name.as_ptr().cast()) };
        if raw.is_null() {
            return None;
        }
        // SAFETY: tracking unlocks the screen before intuition.library closes.
        let held = unsafe {
            node.list(Resource::PublicScreen { base: self.base, raw }, self._library.parent())
        };
        Some(PublicScreenLock { _intuition: self, _held: held, raw })
    }

    /// Open a quiet private screen for a known display ID. The screen closes on drop.
    pub fn temporary_screen(
        &self,
        display_id: u32,
        width: u16,
        height: u16,
        depth: u8,
    ) -> Result<TemporaryScreen<'_, 'e>, AmigaError> {
        self.temporary_screen_inner(display_id, width, height, depth, None)
    }

    /// Open a private screen with initial 32-bit RGB colors, as `SA_Colors32`.
    /// Colors are copied during the opening call; the caller may then release them.
    pub fn temporary_screen_with_palette(
        &self,
        display_id: u32,
        width: u16,
        height: u16,
        depth: u8,
        colors: &[[u32; 3]],
    ) -> Result<TemporaryScreen<'_, 'e>, AmigaError> {
        self.temporary_screen_inner(display_id, width, height, depth, Some(colors))
    }

    fn temporary_screen_inner(
        &self,
        display_id: u32,
        width: u16,
        height: u16,
        depth: u8,
        colors: Option<&[[u32; 3]]>,
    ) -> Result<TemporaryScreen<'_, 'e>, AmigaError> {
        if width == 0 || height == 0 || depth == 0 || display_id == t::INVALID_ID as u32 {
            return Err(AmigaError::ScreenOpenFailed);
        }
        // SAFETY: this library base stays open for the screen's lifetime.
        if unsafe { (*self.base).LibNode.lib_Version } < 39 {
            return Err(AmigaError::LibraryUnavailable {
                name: "intuition.library",
                version: 39,
            });
        }
        let node = Reserved::<Resource>::new().ok_or(AmigaError::NoMemory)?;
        let tag = |id, value| t::TagItem {
            ti_Tag: id,
            ti_Data: value,
        };
        let mut palette = Vec::new();
        if let Some(colors) = colors {
            let register_count = (1usize << depth.min(8)).max(32);
            if colors.len() > register_count || colors.len() > 256 {
                return Err(AmigaError::ScreenOpenFailed);
            }
            if !colors.is_empty() {
                palette.try_reserve_exact(colors.len() * 3 + 2).map_err(|_| AmigaError::NoMemory)?;
                palette.push((colors.len() as u32) << 16);
                for color in colors {
                    palette.extend_from_slice(color);
                }
                palette.push(0);
            }
        }
        let mut error = 0u32;
        let tags = [
            tag(t::SA_DisplayID, display_id),
            tag(t::SA_Width, u32::from(width)),
            tag(t::SA_Height, u32::from(height)),
            tag(t::SA_Depth, u32::from(depth)),
            tag(t::SA_Type, t::CUSTOMSCREEN),
            tag(t::SA_Quiet, 1),
            tag(if palette.is_empty() { t::TAG_IGNORE } else { t::SA_Colors32 }, palette.as_ptr() as u32),
            tag(t::SA_ErrorCode, &raw mut error as u32),
            tag(t::TAG_DONE, 0),
        ];
        // SAFETY: tags are terminated; error points to writable storage valid
        // through the call. Tracking closes the screen before intuition.library.
        let raw = unsafe { sys::OpenScreenTagList(self.base, null(), tags.as_ptr()) };
        if raw.is_null() {
            return Err(AmigaError::ScreenOpenCode(error));
        }
        let held = unsafe {
            node.list(
                Resource::Screen {
                    base: self.base,
                    raw,
                },
                self._library.parent(),
            )
        };
        Ok(TemporaryScreen {
            _intuition: self,
            _held: held,
            raw,
            display_id,
            depth,
        })
    }

    /// Captures Workbench screen mode and UI palette without changing preferences.
    /// Requires graphics.library and intuition.library version 39 or newer.
    pub fn workbench_preferences(&self, graphics: &Graphics<'_>) -> Result<WorkbenchPreferences, AmigaError> {
        for (name, base) in [("intuition.library", self.base.cast::<t::Library>()),
            ("graphics.library", graphics.base.cast::<t::Library>())] {
            // SAFETY: both library handles stay open for this call.
            if unsafe { (*base).lib_Version } < 39 {
                return Err(AmigaError::LibraryUnavailable { name, version: 39 });
            }
        }
        // SAFETY: Workbench name is static; the screen remains locked until guard drop.
        let screen = unsafe { intuition::LockPubScreen(self.base, c"Workbench".as_ptr().cast()) };
        if screen.is_null() { return Err(AmigaError::ScreenOpenFailed); }
        let mut held = WorkbenchScreen { base: self.base, screen, draw: core::ptr::null_mut() };
        // SAFETY: screen is locked and valid; the draw info is released by the guard.
        held.draw = unsafe { intuition::GetScreenDrawInfo(self.base, screen) };
        if held.draw.is_null() { return Err(AmigaError::NoMemory); }
        // SAFETY: both pointers belong to Intuition while the screen is locked.
        let (screen, draw) = unsafe { (&*screen, &*held.draw) };
        let count = draw.dri_NumPens as usize;
        if count > 32 || (count > 0 && draw.dri_Pens.is_null()) || screen.ViewPort.ColorMap.is_null()
            || screen.RastPort.BitMap.is_null() {
            return Err(AmigaError::ScreenOpenFailed);
        }
        let mut mode: t::ScreenModePrefs = unsafe { core::mem::zeroed() };
        // SAFETY: ViewPort and bitmap belong to the locked screen.
        mode.smp_DisplayID = unsafe { graphics::GetVPModeID(graphics.base, &screen.ViewPort) } as u32;
        mode.smp_Width = screen.Width as u16;
        mode.smp_Height = screen.Height as u16;
        mode.smp_Depth = unsafe { graphics::GetBitMapAttr(graphics.base, screen.RastPort.BitMap, t::BMA_DEPTH) } as u16;
        let format = Library::open(p96::NAME, 2).map_or(0, |library| {
            // SAFETY: screen is locked and the optional P96 library remains open for both queries.
            unsafe {
                if p96::get_bitmap_attr(library.raw(), screen.RastPort.BitMap, p96::P96BMA_ISP96) == 0 { 0 }
                else { p96::get_bitmap_attr(library.raw(), screen.RastPort.BitMap, p96::P96BMA_RGBFORMAT) }
            }
        });
        let color_count = 1u32 << mode.smp_Depth.min(8);
        let mut palette: t::PalettePrefs = unsafe { core::mem::zeroed() };
        for i in 0..32 {
            palette.pap_4ColorPens[i] = 0xffff;
            palette.pap_8ColorPens[i] = 0xffff;
            palette.pap_Colors[i].ColorIndex = -1;
        }
        let mut indices = [0u16; 32];
        let mut used = 0usize;
        for i in 0..count {
            // SAFETY: dri_NumPens bounds the array supplied by GetScreenDrawInfo.
            let pen = unsafe { *draw.dri_Pens.add(i) };
            palette.pap_4ColorPens[i] = pen;
            palette.pap_8ColorPens[i] = pen;
            if u32::from(pen) < color_count && !indices[..used].contains(&pen) {
                indices[used] = pen;
                used += 1;
            }
        }
        for pen in 0..8u16.min(color_count as u16) {
            if used < 31 && !indices[..used].contains(&pen) {
                indices[used] = pen;
                used += 1;
            }
        }
        for (i, &pen) in indices[..used].iter().enumerate() {
            let mut colors = [0u32; 3];
            // SAFETY: ColorMap belongs to the locked screen; colors has three ULONGs.
            unsafe { graphics::GetRGB32(graphics.base, screen.ViewPort.ColorMap, u32::from(pen), 1, colors.as_mut_ptr()) };
            palette.pap_Colors[i].ColorIndex = pen as i16;
            palette.pap_Colors[i].Red = (colors[0] >> 16) as u16;
            palette.pap_Colors[i].Green = (colors[1] >> 16) as u16;
            palette.pap_Colors[i].Blue = (colors[2] >> 16) as u16;
        }
        let mut result = WorkbenchPreferences {
            display_id: mode.smp_DisplayID,
            width: mode.smp_Width,
            height: mode.smp_Height,
            depth: mode.smp_Depth,
            format,
            pen_count: used as u8,
            screen_mode: [0; core::mem::size_of::<t::ScreenModePrefs>()],
            palette: [0; core::mem::size_of::<t::PalettePrefs>()],
        };
        // SAFETY: both zero-initialized NDK structs have no uninitialized bytes.
        unsafe {
            core::ptr::copy_nonoverlapping((&raw const mode).cast::<u8>(), result.screen_mode.as_mut_ptr(), result.screen_mode.len());
            core::ptr::copy_nonoverlapping((&raw const palette).cast::<u8>(), result.palette.as_mut_ptr(), result.palette.len());
        }
        Ok(result)
    }

    /// Starts a window builder with Latin-1 title conversion.
    ///
    /// Characters outside Latin-1 become `?`; embedded NUL returns
    /// [`AmigaError::InvalidText`] when the builder opens.
    pub fn window<'i>(&'i self, title: &str) -> WindowBuilder<'i, 'e> {
        WindowBuilder { intuition: self, title: latin1_cstring(title), width: 320, height: 200, left: None, top: None, simple_refresh: false, close_gadget: false, keyboard: false, mouse: false, screen_fallback: false }
    }
}

/// Public screen lock released on drop, including compact-runtime exit.
pub struct PublicScreenLock<'i, 'e> {
    _intuition: &'i Intuition<'e>,
    _held: Tracked<Resource>,
    raw: *mut t::Screen,
}

fn palette_color_count(screen: *mut t::Screen) -> u16 {
    // SAFETY: caller holds the screen open through this read.
    let color_map = unsafe { (*screen).ViewPort.ColorMap };
    if color_map.is_null() { 0 } else { unsafe { (*color_map).Count.min(256) } }
}

fn bitmap_depth(screen: *mut t::Screen, graphics: &Graphics<'_>) -> u32 {
    if graphics._library.version_revision().0 < 39 { return 0; }
    // SAFETY: the screen is locked or owned for this call.
    let bitmap = unsafe { (*screen).RastPort.BitMap };
    if bitmap.is_null() { return 0; }
    // SAFETY: the bitmap and the V39 graphics library are live.
    unsafe { graphics::GetBitMapAttr(graphics.base, bitmap, t::BMA_DEPTH) }
}

fn read_palette_rgb32(screen: *mut t::Screen, graphics: &Graphics<'_>, first: u16, colors: &mut [[u32; 3]]) -> bool {
    if graphics._library.version_revision().0 < 39 { return false; }
    let count = palette_color_count(screen);
    if usize::from(first).checked_add(colors.len()).is_none_or(|end| end > usize::from(count)) {
        return false;
    }
    if colors.is_empty() { return true; }
    // SAFETY: caller holds the screen open and the checked slice covers all output words.
    unsafe {
        graphics::GetRGB32(graphics.base, (*screen).ViewPort.ColorMap,
            u32::from(first), colors.len() as u32, colors.as_mut_ptr().cast());
    }
    true
}

impl PublicScreenLock<'_, '_> {
    /// Borrowed screen pointer; keep this lock alive while using it.
    pub fn as_ptr(&self) -> *mut t::Screen { self.raw }

    /// Width and height of the screen held by this lock.
    pub fn size(&self) -> (u16, u16) {
        // SAFETY: the lock keeps the screen open.
        let screen = unsafe { &*self.raw };
        (screen.Width.max(0) as u16, screen.Height.max(0) as u16)
    }

    /// Actual bitmap depth, or zero when unavailable on this graphics.library version.
    pub fn bitmap_depth(&self, graphics: &Graphics<'_>) -> u32 {
        bitmap_depth(self.raw, graphics)
    }

    /// Number of palette registers on this locked screen, capped at 256.
    pub fn palette_color_count(&self) -> u16 {
        palette_color_count(self.raw)
    }

    /// Copy consecutive 32-bit RGB palette entries while the screen is locked.
    pub fn read_palette_rgb32(&self, graphics: &Graphics<'_>, first: u16, colors: &mut [[u32; 3]]) -> bool {
        read_palette_rgb32(self.raw, graphics, first, colors)
    }

    /// Layout an owned icon on this locked public screen.
    pub fn layout_icon<'s>(
        &'s self,
        library: &icon::V44<'_>,
        object: icon::DiskObject<'_>,
    ) -> Result<ScreenIcon<'s>, IconLayoutError> {
        ScreenIcon::new(library, object, self.raw, &self._held, self._intuition.base)
    }
}

/// Private Intuition screen closed on drop, including compact-runtime exit.
pub struct TemporaryScreen<'i, 'e> {
    _intuition: &'i Intuition<'e>,
    _held: Tracked<Resource>,
    raw: *mut t::Screen,
    display_id: u32,
    depth: u8,
}

impl TemporaryScreen<'_, '_> {
    /// Actual width and height of this owned screen.
    pub fn size(&self) -> (u16, u16) {
        // SAFETY: this owner holds the screen open.
        let screen = unsafe { &*self.raw };
        (screen.Width.max(0) as u16, screen.Height.max(0) as u16)
    }

    /// Actual bitmap depth, or zero when unavailable on this graphics.library version.
    pub fn bitmap_depth(&self, graphics: &Graphics<'_>) -> u32 {
        bitmap_depth(self.raw, graphics)
    }

    /// Bring this owned screen to the front.
    pub fn to_front(&self) {
        // SAFETY: this owner keeps the screen and intuition.library open.
        unsafe { intuition::ScreenToFront(self._intuition.base, self.raw) };
    }

    /// Copy consecutive 32-bit RGB palette entries from this owned screen.
    pub fn read_palette_rgb32(&self, graphics: &Graphics<'_>, first: u16, colors: &mut [[u32; 3]]) -> bool {
        read_palette_rgb32(self.raw, graphics, first, colors)
    }

    /// Layout an owned icon on this private screen.
    pub fn layout_icon<'s>(
        &'s self,
        library: &icon::V44<'_>,
        object: icon::DiskObject<'_>,
    ) -> Result<ScreenIcon<'s>, IconLayoutError> {
        ScreenIcon::new(library, object, self.raw, &self._held, self._intuition.base)
    }

    /// Borrow pixels of a private 8-bit CLUT or 16-bit RGB565 P96 screen.
    pub fn pixels<'a>(&'a mut self, graphics: &'a Graphics<'_>, p96: &'a Picasso96) -> Option<PrivatePixels<'a>> {
        if !matches!(self.depth, 8 | 16) { return None; }
        // SAFETY: this handle owns the open screen and its RastPort.
        let screen = unsafe { &*self.raw };
        let width = u16::try_from(screen.Width).ok()?;
        let height = u16::try_from(screen.Height).ok()?;
        if width == 0 || height == 0 || screen.RastPort.BitMap.is_null() { return None; }
        // SAFETY: bitmap belongs to the live screen and graphics.library is open.
        if self.bitmap_depth(graphics) != u32::from(self.depth) { return None; }
        // SAFETY: viewport belongs to the live screen and graphics.library is open.
        if unsafe { graphics::GetVPModeID(graphics.base, &screen.ViewPort) } as u32 != self.display_id { return None; }
        // SAFETY: the owned library base remains open during inspection and drawing.
        if unsafe { (*p96.p96.raw()).lib_NegSize } < 126 { return None; }
        // SAFETY: display ID came from a live screen and P96 library stays open.
        if unsafe { p96::get_mode_id_attr(p96.p96.raw(), self.display_id, p96::P96IDA_ISP96) } == 0 { return None; }
        let format = unsafe { p96::get_mode_id_attr(p96.p96.raw(), self.display_id, p96::P96IDA_RGBFORMAT) };
        if (self.depth == 8 && format != p96::RGBFB_CLUT)
            || (self.depth == 16 && format != p96::RGBFB_R5G6B5) { return None; }
        // SAFETY: screen remains open through the mutable borrow; its embedded
        // RastPort and ViewPort have the same lifetime.
        let raw = unsafe { &raw mut (*self.raw).RastPort };
        let viewport = unsafe { &raw mut (*self.raw).ViewPort };
        Some(PrivatePixels {
            raw, viewport, width, height, depth: self.depth,
            graphics: graphics.base, p96: p96.p96.raw(), _borrow: PhantomData,
        })
    }
}

/// Pixels on an owned private P96 screen. Coordinates outside the screen are rejected.
pub struct PrivatePixels<'a> {
    raw: *mut t::RastPort,
    viewport: *mut t::ViewPort,
    width: u16,
    height: u16,
    depth: u8,
    graphics: graphics::Base,
    p96: p96::Base,
    _borrow: PhantomData<&'a mut ()>,
}

/// Validated text bytes and font extent for repeated draws on one private screen.
pub struct PreparedText<'p, 's> {
    pixels: &'p mut PrivatePixels<'s>,
    bytes: &'p [u8],
    count: u16,
    extent: t::Rectangle,
    margin: i32,
}

impl PreparedText<'_, '_> {
    /// Draw at a checked baseline using the screen's current pens and mode.
    pub fn draw_at(&mut self, x: u16, baseline: u16) -> bool {
        let (Ok(x_word), Ok(y_word)) = (i16::try_from(x), i16::try_from(baseline)) else {
            return false;
        };
        let bounds = &self.extent;
        if i32::from(x) + i32::from(bounds.MinX) - self.margin < 0
            || i32::from(baseline) + i32::from(bounds.MinY) < 0
            || i32::from(x) + i32::from(bounds.MaxX) + self.margin >= i32::from(self.pixels.width)
            || i32::from(baseline) + i32::from(bounds.MaxY) >= i32::from(self.pixels.height)
        {
            return false;
        }
        // SAFETY: bytes and screen remain borrowed; measured glyphs fit.
        unsafe {
            graphics::Move(self.pixels.graphics, self.pixels.raw, x_word, y_word);
            graphics::Text(self.pixels.graphics, self.pixels.raw, self.bytes.as_ptr(), self.count);
            graphics::WaitBlit(self.pixels.graphics);
        }
        true
    }
}

impl<'s> PrivatePixels<'s> {
    /// Test whether a P96 template draw has consumed its source when BltTemplate returns.
    ///
    /// Inverts every source byte immediately after the graphics call. A driver still
    /// reading it may draw incorrect pixels. The exclusive allocation stays live
    /// through WaitBlit. Use only with a disposable source and a private RTG screen.
    pub fn probe_template_source_reuse(&mut self, source: &mut crate::MemoryBlock,
        source_bit: u8, pitch: u16, x: u16, y: u16, width: u16, height: u16) -> bool {
        let Some(span) = crate::display_template::required_bytes(source_bit, pitch, width, height)
            else { return false; };
        if span > source.len() || x.checked_add(width).is_none_or(|end| end > self.width)
            || y.checked_add(height).is_none_or(|end| end > self.height)
        { return false; }
        let (Ok(x), Ok(y), Ok(width), Ok(height)) = (
            i16::try_from(x), i16::try_from(y), i16::try_from(width), i16::try_from(height),
        ) else { return false; };
        let len = source.len();
        let ptr = source.as_mut_ptr();
        // SAFETY: the screen owns this bitmap. Require a board bitmap before
        // passing the original Chip or Fast allocation to the P96 draw path.
        unsafe {
            let bitmap = (*self.raw).BitMap;
            if bitmap.is_null() || p96::get_bitmap_attr(self.p96, bitmap, p96::P96BMA_ISONBOARD) == 0 {
                return false;
            }
            graphics::WaitBlit(self.graphics);
            graphics::BltTemplate(self.graphics, ptr, i16::from(source_bit), pitch as i16,
                self.raw, x, y, width, height);
            // Keep these observable byte writes between dispatch and completion.
            // The driver can read any of the byte values, never freed storage.
            for index in 0..len {
                let byte = ptr.add(index);
                byte.write_volatile(!byte.read_volatile());
            }
            graphics::WaitBlit(self.graphics);
        }
        true
    }

    /// Blit eight borrowed source planes into this P96 screen using a 4-bit
    /// Amiga minterm. `PlanarSource` keeps each plane live; this waits before
    /// return so callers can immediately reuse its storage.
    pub fn blit_planar(
        &mut self,
        source: &crate::display_planar::PlanarSource<'_>,
        source_x: u16, source_y: u16,
        x: u16, y: u16, width: u16, height: u16, term: u8,
    ) -> bool {
        if term > 15 || width == 0 || height == 0
            || source_x.checked_add(width).is_none_or(|end| end > source.width)
            || source_y.checked_add(height).is_none_or(|end| end > source.height)
            || x.checked_add(width).is_none_or(|end| end > self.width)
            || y.checked_add(height).is_none_or(|end| end > self.height)
        {
            return false;
        }
        let (Ok(source_x), Ok(source_y), Ok(x), Ok(y), Ok(width), Ok(height)) = (
            i16::try_from(source_x), i16::try_from(source_y), i16::try_from(x),
            i16::try_from(y), i16::try_from(width), i16::try_from(height),
        ) else { return false; };
        // SAFETY: source plane spans and alignment were checked by PlanarSource;
        // screen stays borrowed; WaitBlit completes use of source before return.
        unsafe {
            let mut bitmap: t::BitMap = core::mem::zeroed();
            graphics::InitBitMap(self.graphics, &mut bitmap, 8,
                source.width as i16, source.height as i16);
            if bitmap.BytesPerRow != source.row_bytes { return false; }
            for (pointer, plane) in bitmap.Planes.iter_mut().zip(&source.planes) {
                *pointer = match plane {
                    crate::display_planar::PlanarPlane::Pixels(bytes) => bytes.as_ptr().cast_mut(),
                    crate::display_planar::PlanarPlane::Zero => core::ptr::null_mut(),
                    crate::display_planar::PlanarPlane::One => usize::MAX as *mut u8,
                };
            }
            graphics::WaitBlit(self.graphics);
            graphics::BltBitMapRastPort(self.graphics, &bitmap, source_x, source_y,
                self.raw, x, y, width, height, term << 4);
            graphics::WaitBlit(self.graphics);
        }
        true
    }

    /// Validate Latin-1 text and hold the font and bytes for repeated draws.
    /// Drawing state stays available through [`PreparedText::draw_at`].
    pub fn prepare_text<'p>(&'p mut self, bytes: &'p [u8]) -> Option<PreparedText<'p, 's>> {
        let count = i16::try_from(bytes.len()).ok().filter(|&count| count != 0)?;
        // TextExtent uses signed 16-bit pixel arithmetic. Bound its worst
        // possible advance before asking graphics.library to measure text.
        let font = unsafe { (*self.raw).Font };
        if font.is_null() {
            return None;
        }
        let mut largest = t::TextExtent {
            te_Width: 0,
            te_Height: 0,
            te_Extent: t::Rectangle { MinX: 0, MinY: 0, MaxX: 0, MaxY: 0 },
        };
        // SAFETY: this RastPort and its font belong to the borrowed screen.
        unsafe { graphics::FontExtent(self.graphics, font, &mut largest) };
        let cell = (i64::from(largest.te_Extent.MaxX) - i64::from(largest.te_Extent.MinX)).abs() + 1;
        let advance = cell.max(i64::from(largest.te_Width).abs())
            + i64::from(unsafe { (*self.raw).TxSpacing }).abs()
            + i64::from(unsafe { (*font).tf_BoldSmear });
        if bytes.len() as i64 * advance + cell + i64::from(unsafe { (*font).tf_YSize })
            > i64::from(i16::MAX)
        {
            return None;
        }
        let mut extent = t::TextExtent {
            te_Width: 0,
            te_Height: 0,
            te_Extent: t::Rectangle { MinX: 0, MinY: 0, MaxX: 0, MaxY: 0 },
        };
        // SAFETY: the screen owns this RastPort and bytes stays borrowed.
        unsafe {
            graphics::TextExtent(self.graphics, self.raw, bytes.as_ptr(), count, &mut extent);
        }
        let margin = if unsafe { (*self.graphics).LibNode.lib_Version } < 47
            && (unsafe { (*font).tf_Flags } as u32 & t::FPF_PROPORTIONAL != 0
                || !unsafe { (*font).tf_CharSpace }.is_null()
                || !unsafe { (*font).tf_CharKern }.is_null())
        { 1 } else { 0 };
        Some(PreparedText { pixels: self, bytes, count: count as u16,
            extent: extent.te_Extent, margin })
    }

    /// Read a CLUT8 pen index through graphics.library `ReadPixel`.
    ///
    /// Use this when comparing indexed pens. Picasso96 `read_pixel` returns
    /// its own encoded value, which need not equal the pen index.
    pub fn read_pen(&self, x: u16, y: u16) -> Option<u8> {
        if self.depth != 8 || x >= self.width || y >= self.height { return None; }
        let (x, y) = (i16::try_from(x).ok()?, i16::try_from(y).ok()?);
        // SAFETY: the RastPort belongs to this live screen and coordinates fit.
        unsafe { graphics::WaitBlit(self.graphics) };
        u8::try_from(unsafe { graphics::ReadPixel(self.graphics, self.raw, x, y) }).ok()
    }

    fn array_region(&self, x: u16, y: u16, width: u16, height: u16, count: usize, bytes: usize) -> Option<i16> {
        if width == 0 || height == 0 || usize::from(self.depth) != bytes * 8 {
            return None;
        }
        if x.checked_add(width)? > self.width || y.checked_add(height)? > self.height {
            return None;
        }
        if usize::from(width).checked_mul(usize::from(height))? != count {
            return None;
        }
        i16::try_from(usize::from(width).checked_mul(bytes)?).ok()
    }

    fn write_array<T>(&mut self, x: u16, y: u16, width: u16, height: u16, pixels: &[T]) -> bool {
        let Some(pitch) = self.array_region(x, y, width, height, pixels.len(), core::mem::size_of::<T>()) else {
            return false;
        };
        let render = p96::RenderInfo {
            memory: pixels.as_ptr().cast_mut().cast::<core::ffi::c_void>(),
            bytes_per_row: pitch,
            pad: 0,
            rgb_format: if self.depth == 8 { p96::RGBFB_CLUT } else { p96::RGBFB_R5G6B5 },
        };
        // SAFETY: array_region checks complete source and destination extents.
        // WaitBlit keeps caller storage borrowed until P96 finishes reading it.
        unsafe {
            graphics::WaitBlit(self.graphics);
            p96::write_pixel_array(self.p96, &render, 0, 0, self.raw, x, y, width, height);
            graphics::WaitBlit(self.graphics);
        }
        true
    }

    fn read_array<T>(&mut self, x: u16, y: u16, width: u16, height: u16, pixels: &mut [T]) -> bool {
        let Some(pitch) = self.array_region(x, y, width, height, pixels.len(), core::mem::size_of::<T>()) else {
            return false;
        };
        let mut render = p96::RenderInfo {
            memory: pixels.as_mut_ptr().cast::<core::ffi::c_void>(),
            bytes_per_row: pitch,
            pad: 0,
            rgb_format: if self.depth == 8 { p96::RGBFB_CLUT } else { p96::RGBFB_R5G6B5 },
        };
        // SAFETY: array_region checks complete source and destination extents.
        // WaitBlit completes prior draws and this transfer before pixels return.
        unsafe {
            graphics::WaitBlit(self.graphics);
            p96::read_pixel_array(self.p96, &mut render, 0, 0, self.raw, x, y, width, height);
            graphics::WaitBlit(self.graphics);
        }
        true
    }

    /// Upload tightly packed CLUT8 pixels into a rectangle on an 8-bit P96 screen.
    pub fn write_indexed_pixels(&mut self, x: u16, y: u16, width: u16, height: u16, pixels: &[u8]) -> bool {
        self.write_array(x, y, width, height, pixels)
    }

    /// Read tightly packed CLUT8 pixels from a rectangle on an 8-bit P96 screen.
    pub fn read_indexed_pixels(&mut self, x: u16, y: u16, width: u16, height: u16, pixels: &mut [u8]) -> bool {
        self.read_array(x, y, width, height, pixels)
    }

    /// Upload tightly packed native-endian RGB565 pixels to a 16-bit P96 screen.
    pub fn write_rgb565_pixels(&mut self, x: u16, y: u16, width: u16, height: u16, pixels: &[u16]) -> bool {
        self.write_array(x, y, width, height, pixels)
    }

    /// Read tightly packed native-endian RGB565 pixels from a 16-bit P96 screen.
    pub fn read_rgb565_pixels(&mut self, x: u16, y: u16, width: u16, height: u16, pixels: &mut [u16]) -> bool {
        self.read_array(x, y, width, height, pixels)
    }

    /// Set foreground and background pens for graphics.library drawing.
    pub fn set_pens(&mut self, foreground: u8, background: u8) {
        // SAFETY: the RastPort belongs to the borrowed screen.
        unsafe {
            graphics::SetAPen(self.graphics, self.raw, foreground);
            graphics::SetBPen(self.graphics, self.raw, background);
        }
    }

    /// Select a standard graphics.library drawing mode and optional inverse video.
    pub fn set_draw_mode(&mut self, mode: u8) -> bool {
        if !matches!(mode, 0 | 1 | 2 | 4 | 5 | 6) {
            return false;
        }
        // SAFETY: mode is one documented JAM1/JAM2/COMPLEMENT combination.
        unsafe { graphics::SetDrMd(self.graphics, self.raw, mode) };
        true
    }

    /// Set the RastPort write mask for subsequent graphics.library drawing.
    pub fn set_write_mask(&mut self, mask: u8) {
        // SAFETY: the RastPort belongs to the borrowed screen.
        unsafe { (*self.raw).Mask = mask };
    }

    /// Set an area pattern stored in chip RAM; `size` selects `2^size` rows.
    pub fn set_area_pattern<const N: usize>(&mut self, pattern: &'static crate::Chip<[u16; N]>, size: u8) -> bool {
        if usize::from(size) >= usize::BITS as usize || (1usize << size) > N || size > i8::MAX as u8 {
            return false;
        }
        // SAFETY: Chip storage is static and the screen's RastPort stays live.
        unsafe {
            (*self.raw).AreaPtrn = pattern.as_ptr().cast::<u16>();
            (*self.raw).AreaPtSz = size as i8;
        }
        true
    }

    /// Disable the RastPort's area pattern.
    pub fn clear_area_pattern(&mut self) {
        // SAFETY: the RastPort belongs to the borrowed screen.
        unsafe {
            (*self.raw).AreaPtrn = core::ptr::null_mut();
            (*self.raw).AreaPtSz = 0;
        }
    }

    /// Set the 16-bit line pattern with graphics.library's first-dot phase.
    pub fn set_line_pattern(&mut self, pattern: u16) {
        // SAFETY: these are the NDK SetDrPt macro's three RastPort updates.
        unsafe {
            (*self.raw).LinePtrn = pattern;
            (*self.raw).Flags |= t::FRST_DOT as u16;
            (*self.raw).linpatcnt = 15;
        }
    }

    /// Fill a rectangle with the RastPort's current graphics.library drawing state.
    pub fn fill_graphics_rect(&mut self, x: u16, y: u16, width: u16, height: u16) -> bool {
        if width == 0 || height == 0 { return false; }
        let Some(right) = x.checked_add(width).and_then(|end| end.checked_sub(1)) else {
            return false;
        };
        let Some(bottom) = y.checked_add(height).and_then(|end| end.checked_sub(1)) else {
            return false;
        };
        if right >= self.width || bottom >= self.height {
            return false;
        }
        let (Ok(x), Ok(y), Ok(right), Ok(bottom)) = (
            i16::try_from(x), i16::try_from(y), i16::try_from(right), i16::try_from(bottom),
        ) else {
            return false;
        };
        // SAFETY: inclusive rectangle is inside the borrowed screen.
        unsafe { graphics::RectFill(self.graphics, self.raw, x, y, right, bottom) };
        true
    }

    /// Move the RastPort cursor inside the screen without drawing.
    pub fn move_to(&mut self, x: u16, y: u16) -> bool {
        if x >= self.width || y >= self.height {
            return false;
        }
        let (Ok(x), Ok(y)) = (i16::try_from(x), i16::try_from(y)) else {
            return false;
        };
        // SAFETY: the RastPort belongs to the borrowed screen.
        unsafe { graphics::Move(self.graphics, self.raw, x, y) };
        true
    }

    /// Draw from the current cursor to one screen coordinate.
    pub fn draw_to(&mut self, x: u16, y: u16) -> bool {
        if x >= self.width || y >= self.height {
            return false;
        }
        let (Ok(x), Ok(y)) = (i16::try_from(x), i16::try_from(y)) else {
            return false;
        };
        // SAFETY: the RastPort belongs to the borrowed screen.
        unsafe { graphics::Draw(self.graphics, self.raw, x, y) };
        true
    }

    /// Finish pending graphics operations before measuring or reading pixels.
    pub fn wait_blit(&self) {
        // SAFETY: graphics.library remains open through this borrowed screen.
        unsafe { graphics::WaitBlit(self.graphics) };
    }

    /// Set one CLUT color with full 32-bit graphics.library channels.
    pub fn set_rgb32(&mut self, index: u16, red: u32, green: u32, blue: u32) -> bool {
        if index >= 256 { return false; }
        // SAFETY: viewport belongs to the borrowed screen throughout this call.
        let color_map = unsafe { (*self.viewport).ColorMap };
        if color_map.is_null() || index >= unsafe { (*color_map).Count } { return false; }
        // SAFETY: viewport belongs to the borrowed screen and index fits its CLUT.
        unsafe { graphics::SetRGB32(self.graphics, self.viewport, u32::from(index), red, green, blue) };
        true
    }

    /// Write one pixel; CLUT color is a pen index, RGB565 color uses P96 encoding.
    pub fn write_pixel(&mut self, x: u16, y: u16, color: u32) -> bool {
        if x >= self.width || y >= self.height || (self.depth == 8 && color > 255) { return false; }
        // SAFETY: coordinates are in bounds and both library bases remain open.
        unsafe {
            if self.depth == 8 {
                let (Ok(x_word), Ok(y_word)) = (i16::try_from(x), i16::try_from(y)) else { return false; };
                graphics::SetAPen(self.graphics, self.raw, color as u8);
                graphics::WritePixel(self.graphics, self.raw, x_word, y_word);
            } else {
                p96::write_pixel(self.p96, self.raw, x, y, color);
            }
        }
        true
    }

    /// Read one pixel using Picasso96API.library.
    pub fn read_pixel(&self, x: u16, y: u16) -> Option<u32> {
        if x >= self.width || y >= self.height { return None; }
        // SAFETY: coordinates are in bounds and P96 library stays open.
        Some(unsafe { p96::read_pixel(self.p96, self.raw, x, y) })
    }

    /// Fill rectangle from `(x, y)` with width and height in pixels.
    pub fn fill_rect(&mut self, x: u16, y: u16, width: u16, height: u16, color: u32) -> bool {
        if width == 0 || height == 0 { return false; }
        let Some(right) = x.checked_add(width).and_then(|end| end.checked_sub(1)) else { return false; };
        let Some(bottom) = y.checked_add(height).and_then(|end| end.checked_sub(1)) else { return false; };
        if right >= self.width || bottom >= self.height || (self.depth == 8 && color > 255) { return false; }
        // SAFETY: inclusive coordinates are in bounds and library bases remain open.
        unsafe {
            if self.depth == 8 {
                let (Ok(x), Ok(y), Ok(right), Ok(bottom)) =
                    (i16::try_from(x), i16::try_from(y), i16::try_from(right), i16::try_from(bottom)) else { return false; };
                graphics::SetAPen(self.graphics, self.raw, color as u8);
                graphics::RectFill(self.graphics, self.raw, x, y, right, bottom);
            } else {
                p96::rect_fill(self.p96, self.raw, x, y, right, bottom, color);
            }
        }
        true
    }
}

impl Drop for PrivatePixels<'_> {
    fn drop(&mut self) {
        // SAFETY: graphics.library is held through this borrow. Finish any
        // pending blits before the screen owner can close its bitmap.
        unsafe { graphics::WaitBlit(self.graphics) };
    }
}

/// Workbench display identity captured while its public screen was locked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WorkbenchIdentity {
    /// Active display mode ID.
    pub display_id: u32,
    /// Nonzero when the active bitmap belongs to Picasso96.
    pub rtg: u32,
    /// Active screen width.
    pub width: u16,
    /// Active screen height.
    pub height: u16,
    /// Active bitmap depth.
    pub depth: u32,
    /// Picasso96 RGB format, or zero for a native bitmap.
    pub format: u32,
    /// Nonzero when the Picasso96 bitmap is on its board.
    pub onboard: u32,
}

/// Immutable copy of an existing public-screen window's measurements.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PublicWindowInfo {
    /// Window left edge in screen coordinates.
    pub left: i16,
    /// Window top edge in screen coordinates.
    pub top: i16,
    /// Full window width in pixels.
    pub width: u16,
    /// Full window height in pixels.
    pub height: u16,
    /// Width between the left and right borders.
    pub inner_width: u16,
    /// Height between the top and bottom borders.
    pub inner_height: u16,
    /// Text cell width in pixels.
    pub font_width: u16,
    /// Text cell height in pixels.
    pub font_height: u16,
    /// NUL-terminated Latin-1 font name, matching Intuition's text encoding.
    pub font: [u8; 80],
}

/// Workbench display preferences captured while its public screen was locked.
pub struct WorkbenchPreferences {
    /// Active display mode ID.
    pub display_id: u32,
    /// Active screen width.
    pub width: u16,
    /// Active screen height.
    pub height: u16,
    /// Active bitmap depth.
    pub depth: u16,
    /// Active Picasso96 bitmap format, or zero for a native screen or absent P96 library.
    pub format: u32,
    /// Number of captured palette colors.
    pub pen_count: u8,
    /// Native ScreenModePrefs record, ready for an IFF SCRM chunk.
    pub screen_mode: [u8; core::mem::size_of::<t::ScreenModePrefs>()],
    /// Native PalettePrefs record, ready for an IFF PALT chunk.
    pub palette: [u8; core::mem::size_of::<t::PalettePrefs>()],
}

struct WorkbenchScreen {
    base: intuition::Base,
    screen: *mut t::Screen,
    draw: *mut t::DrawInfo,
}

impl Drop for WorkbenchScreen {
    fn drop(&mut self) {
        // SAFETY: guard owns both resources and drops draw info before the screen lock.
        unsafe {
            if !self.draw.is_null() { intuition::FreeScreenDrawInfo(self.base, self.screen, self.draw); }
            intuition::UnlockPubScreen(self.base, core::ptr::null(), self.screen);
        }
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

struct ScreenTarget<'s> {
    raw: *mut t::Screen,
    public: bool,
    held: &'s Tracked<Resource>,
}

/// Configures an Intuition window before opening it.
///
/// Defaults to a 320×200 window with input event classes disabled.
pub struct WindowBuilder<'i, 'e> {
    intuition: &'i Intuition<'e>,
    title: Result<Box<[u8]>, AmigaError>,
    width: u16,
    height: u16,
    left: Option<i16>,
    top: Option<i16>,
    simple_refresh: bool,
    close_gadget: bool,
    keyboard: bool,
    mouse: bool,
    screen_fallback: bool,
}

impl<'i, 'e> WindowBuilder<'i, 'e> {
    /// Opens on this private screen, keeping it alive for the window.
    pub fn open_on_temporary_screen<'s>(self, screen: &'s TemporaryScreen<'_, '_>) -> Result<ScreenWindow<'s, 'i, 'e>, AmigaError> {
        let target = ScreenTarget { raw: screen.raw, public: false, held: &screen._held };
        self.open_with_target(Some(&target)).map(|window| ScreenWindow { window, _screen: target.held })
    }

    /// Opens on this locked public screen, keeping its lock until the window closes.
    pub fn open_on_public_screen<'s>(self, screen: &'s PublicScreenLock<'_, '_>) -> Result<ScreenWindow<'s, 'i, 'e>, AmigaError> {
        let target = ScreenTarget { raw: screen.raw, public: true, held: &screen._held };
        self.open_with_target(Some(&target)).map(|window| ScreenWindow { window, _screen: target.held })
    }

    /// Sets requested window width and height in pixels.
    pub fn size(mut self, width: u16, height: u16) -> Self {
        self.width = width;
        self.height = height;
        self
    }

    /// Places the window at screen coordinates.
    pub fn position(mut self, left: i16, top: i16) -> Self {
        self.left = Some(left);
        self.top = Some(top);
        self
    }

    /// Uses Intuition's simple refresh window with no depth gadget or borderless inner area.
    pub fn simple_refresh(mut self) -> Self {
        self.simple_refresh = true;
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
        self.open_with_target(None)
    }

    fn open_with_target(self, screen_target: Option<&ScreenTarget<'_>>) -> Result<Window<'i, 'e>, AmigaError> {
        let title = self.title?;
        let window_node = Reserved::<Resource>::new().ok_or(AmigaError::NoMemory)?;
        let mut flags = if self.simple_refresh {
            t::WFLG_DRAGBAR | t::WFLG_ACTIVATE | t::WFLG_SIMPLE_REFRESH
        } else {
            t::WFLG_DRAGBAR | t::WFLG_DEPTHGADGET | t::WFLG_ACTIVATE
                | t::WFLG_SMART_REFRESH | t::WFLG_GIMMEZEROZERO
        };
        if self.close_gadget {
            flags |= t::WFLG_CLOSEGADGET;
        }

        let tag = |id: u32, data: u32| t::TagItem {
            ti_Tag: id,
            ti_Data: data,
        };
        let mut tags = [
            tag(t::WA_Title, title.as_ptr() as u32),
            tag(self.left.map_or(t::TAG_IGNORE, |_| t::WA_Left), self.left.unwrap_or_default() as u32),
            tag(self.top.map_or(t::TAG_IGNORE, |_| t::WA_Top), self.top.unwrap_or_default() as u32),
            tag(t::WA_Width, self.width as u32),
            tag(t::WA_Height, self.height as u32),
            tag(t::WA_Flags, flags),
            // A non-zero IDCMP guarantees the window has a UserPort to wait on.
            tag(
                t::WA_IDCMP,
                t::IDCMP_CLOSEWINDOW
                    | if self.keyboard {
                        t::IDCMP_VANILLAKEY
                    } else {
                        0
                    }
                    | if self.mouse { t::IDCMP_MOUSEBUTTONS } else { 0 },
            ),
            tag(t::WA_AutoAdjust, u32::from(!self.simple_refresh)),
            tag(t::TAG_DONE, 0),
            tag(t::TAG_DONE, 0),
        ];

        if let Some(target) = screen_target {
            tags[8] = tag(if target.public { t::WA_PubScreen } else { t::WA_CustomScreen }, target.raw as u32);
        }

        // SAFETY: tags are terminated, and the title is stored in the Window.
        let mut raw = unsafe { sys::OpenWindowTagList(self.intuition.base, null(), tags.as_ptr()) };
        let mut held_screen = None;
        if raw.is_null() && self.screen_fallback && screen_target.is_none() {
            let screen_node = Reserved::<Resource>::new().ok_or(AmigaError::NoMemory)?;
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
            let owned_screen = unsafe {
                sys::OpenScreenTagList(self.intuition.base, null(), screen_tags.as_ptr())
            };
            if !owned_screen.is_null() {
                // SAFETY: the screen cannot outlive intuition.library.
                held_screen = Some(unsafe {
                    screen_node.list(
                        Resource::Screen {
                            base: self.intuition.base,
                            raw: owned_screen,
                        },
                        self.intuition._library.parent(),
                    )
                });
                tags[8] = tag(t::WA_CustomScreen, owned_screen as u32);
                // SAFETY: private screen stays open through the window's lifetime.
                raw = unsafe { sys::OpenWindowTagList(self.intuition.base, null(), tags.as_ptr()) };
            }
        }
        if raw.is_null() {
            return Err(AmigaError::WindowOpenFailed);
        }
        let parent = held_screen
            .as_ref()
            .map_or_else(
                || screen_target.map_or(self.intuition._library.parent(), |target| target.held.parent()),
                Tracked::parent,
            );
        // SAFETY: the window closes before its screen or intuition.library.
        let held_window = unsafe {
            window_node.list(
                Resource::Window {
                    base: self.intuition.base,
                    raw,
                },
                parent,
            )
        };
        Ok(Window {
            intuition: self.intuition,
            raw,
            _held_window: held_window,
            _held_screen: held_screen,
            _title: title,
        })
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
    // Field order closes the window before its private screen.
    _held_window: Tracked<Resource>,
    _held_screen: Option<Tracked<Resource>>,
    // Intuition keeps this pointer for as long as the window is open.
    _title: Box<[u8]>,
}

/// Window bound to a caller-owned screen; the screen cannot close first.
pub struct ScreenWindow<'s, 'i, 'e> {
    window: Window<'i, 'e>,
    _screen: &'s Tracked<Resource>,
}

impl ScreenWindow<'_, '_, '_> {
    /// Borrows this window's drawing surface without detaching it from its screen.
    pub fn canvas<'w, 'g>(&'w mut self, graphics: &'g Graphics<'_>) -> Canvas<'w, 'g> {
        self.window.canvas(graphics)
    }
}

/// Failure to prepare an owned icon for a live screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum IconLayoutError {
    /// No tracking memory was available.
    NoMemory,
    /// icon.library V44 could not be held for this icon's lifetime.
    LibraryUnavailable,
    /// The icon did not belong to this library or its image kind could not be queried.
    PaletteQueryFailed,
    /// Intuition could not supply drawing pens for this screen.
    DrawInfoUnavailable,
    /// icon.library could not map this palette icon to the screen.
    LayoutFailed,
}

struct ScreenIconResource {
    icon_base: icon::Base,
    object: *mut t::DiskObject,
    intuition_base: intuition::Base,
    screen: *mut t::Screen,
    draw_info: *mut t::DrawInfo,
}

impl Drop for ScreenIconResource {
    fn drop(&mut self) {
        // SAFETY: this tracked state owns the icon, drawing info and a separate
        // icon.library open; its parent keeps the target screen open.
        unsafe {
            intuition::FreeScreenDrawInfo(self.intuition_base, self.screen, self.draw_info);
            icon::FreeDiskObject(self.icon_base, self.object);
            exec::CloseLibrary(sys::exec_base(), self.icon_base.cast());
        }
    }
}

/// Icon mapped to one screen. It frees its pens before that screen closes,
/// including when the owning Rust value is forgotten.
pub struct ScreenIcon<'s> {
    held: Tracked<ScreenIconResource>,
    _screen: &'s Tracked<Resource>,
}

impl<'s> ScreenIcon<'s> {
    fn new(
        library: &icon::V44<'_>,
        object: icon::DiskObject<'_>,
        screen: *mut t::Screen,
        parent: &'s Tracked<Resource>,
        intuition_base: intuition::Base,
    ) -> Result<Self, IconLayoutError> {
        let mapped = object.is_palette_mapped(library).ok_or(IconLayoutError::PaletteQueryFailed)?;
        let node = Reserved::<ScreenIconResource>::new().ok_or(IconLayoutError::NoMemory)?;
        // SAFETY: the screen remains borrowed and icon.library V44 is open.
        let icon_base = unsafe { exec::OpenLibrary(sys::exec_base(), c"icon.library".as_ptr().cast(), 44) };
        if icon_base.is_null() {
            return Err(IconLayoutError::LibraryUnavailable);
        }
        if icon_base.cast() != library.as_raw() {
            // SAFETY: this open is still ours; do not transfer an icon across bases.
            unsafe { exec::CloseLibrary(sys::exec_base(), icon_base) };
            return Err(IconLayoutError::LibraryUnavailable);
        }
        // SAFETY: the screen remains open, and this reference is closed on
        // every error path or transferred to the tracked resource below.
        let draw_info = unsafe { intuition::GetScreenDrawInfo(intuition_base, screen) };
        if draw_info.is_null() {
            unsafe { exec::CloseLibrary(sys::exec_base(), icon_base) };
            return Err(IconLayoutError::DrawInfoUnavailable);
        }
        if mapped && unsafe { icon::LayoutIconA(icon_base.cast(), object.as_raw().as_ptr(), screen, null::<t::TagItem>().cast_mut()) } == 0 {
            // SAFETY: both resources remain live and owned on this path.
            unsafe {
                intuition::FreeScreenDrawInfo(intuition_base, screen, draw_info);
                exec::CloseLibrary(sys::exec_base(), icon_base);
            }
            return Err(IconLayoutError::LayoutFailed);
        }
        // SAFETY: this method transfers the icon into an exit-tracked child
        // of the screen. The separate library reference keeps its base open.
        let raw_object = unsafe { object.into_raw() }.as_ptr();
        let state = ScreenIconResource {
            icon_base: icon_base.cast(), object: raw_object, intuition_base,
            screen, draw_info,
        };
        let held = unsafe { node.list(state, parent.parent()) };
        Ok(Self { held, _screen: parent })
    }

    /// Draws repeated icon images, then waits before returning borrowed data.
    /// Returns false if the window belongs to a different screen.
    pub fn draw_repeated(
        &self,
        graphics: &Graphics<'_>,
        window: &mut ScreenWindow<'_, '_, '_>,
        label: Option<&CStr>,
        x: i16,
        y: i16,
        selected: bool,
        frameless: bool,
        count: u16,
    ) -> bool {
        // SAFETY: Window and this icon's parent keep their respective screens open.
        let raw_window = unsafe { &*window.window.raw };
        if raw_window.WScreen != self.held.screen || raw_window.RPort.is_null() {
            return false;
        }
        let tags = [
            t::TagItem { ti_Tag: t::ICONDRAWA_DrawInfo, ti_Data: self.held.draw_info as u32 },
            t::TagItem { ti_Tag: t::ICONDRAWA_Frameless, ti_Data: u32::from(frameless) },
            t::TagItem { ti_Tag: t::TAG_DONE, ti_Data: 0 },
        ];
        let label = label.map_or(null(), CStr::as_ptr).cast();
        for _ in 0..count {
            // SAFETY: RastPort, icon and DrawInfo remain live through WaitBlit;
            // label is NUL-terminated and tags contain only borrowed pointers.
            unsafe {
                icon::DrawIconStateA(
                    self.held.icon_base, raw_window.RPort, self.held.object,
                    label, i32::from(x), i32::from(y),
                    if selected { t::IDS_SELECTED } else { t::IDS_NORMAL }, tags.as_ptr(),
                );
            }
        }
        graphics.wait_blit();
        true
    }
}

// Keep the borrowed Intuition handle alive until the tracked window closes.
impl Drop for Window<'_, '_> {
    fn drop(&mut self) {}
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

    /// Select background pen for subsequent text and drawing operations.
    pub fn set_background_pen(&mut self, pen: u8) {
        // SAFETY: Canvas borrows the open window and graphics library.
        unsafe { graphics::SetBPen(self.graphics, self.rastport, pen) };
    }

    /// Select a standard JAM1, JAM2, COMPLEMENT or inverse drawing mode.
    pub fn set_draw_mode(&mut self, mode: u8) -> bool {
        if !matches!(mode, 0 | 1 | 2 | 4 | 5 | 6) { return false; }
        // SAFETY: accepted values are documented RastPort drawing modes.
        unsafe { graphics::SetDrMd(self.graphics, self.rastport, mode) };
        true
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

    /// Repeat one layered copy, then wait once for all queued blits.
    pub fn copy_rect_repeated(&mut self, source_x: i16, source_y: i16, dest_x: i16, dest_y: i16, width: i16, height: i16, count: u16) -> bool {
        if width <= 0 || height <= 0 { return false; }
        for _ in 0..count {
            // SAFETY: Canvas holds this window's layered RastPort and graphics library.
            unsafe {
                graphics::ClipBlit(self.graphics, self.rastport, source_x, source_y,
                    self.rastport, dest_x, dest_y, width, height, 0xc0);
            }
        }
        // SAFETY: all borrowed window storage remains live until blits finish.
        unsafe { graphics::WaitBlit(self.graphics) };
        true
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
