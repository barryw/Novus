//! Safe, Rust-native AmigaOS API built on the raw [`sys`] bindings.
//!
//! Libraries and windows close themselves when dropped. Every wrapper exposes
//! `raw()` so code can drop to the NDK for anything not wrapped yet.
//!
//! This crate contains no unsafe code; the native implementations live in
//! `amiga-core`. The portable parts, such as [`layout`] and [`FileOps`], also
//! build on the host for unit tests.
#![cfg_attr(all(target_arch = "m68k", any(feature = "std", feature = "compact")), doc = include_str!("guide.md"))]

#![cfg_attr(not(feature = "std"), no_std)]
#![deny(missing_docs)]
#![forbid(unsafe_code)]

#[cfg(all(not(feature = "std"), not(feature = "compact"), not(feature = "resident")))]
compile_error!("amiga without std requires the compact or resident feature");

pub mod layout;
pub mod math;

#[cfg(target_arch = "m68k")]
pub use amiga_sys as sys;
#[cfg(all(feature = "std", target_arch = "m68k"))]
#[doc(inline)]
pub use amiga_core::mem;
#[cfg(all(target_arch = "m68k", any(feature = "std", feature = "compact")))]
#[doc(inline)]
pub use amiga_core::hardware;

#[doc(inline)]
#[cfg(target_arch = "m68k")]
pub use amiga_core::{MemoryBlock, MemoryClass, VolatileWords};

#[doc(inline)]
pub use amiga_core::miggy_profile;

#[doc(inline)]
pub use amiga_core::display_planar::{PlanarPlane, PlanarSource};

#[doc(inline)]
pub use amiga_core::{Chip, chip};

/// Pictures, sprites, and Copper lists checked at compile time, and a screen
/// that shows them alongside Intuition.
///
/// [`include_ilbm!`](game::include_ilbm) decodes an IFF picture into a
/// [`Picture`](game::Picture), [`sprite!`](game::sprite) turns ASCII art
/// into a [`Sprite`](game::Sprite), and [`copper!`](game::copper) checks a
/// [`CopperList`](game::CopperList). Their image data is in chip RAM, so
/// [`Screen`](game::Screen) shows it as it is.
///
/// ```ignore
/// use amiga::game::{CopperList, Event, Picture, Screen, Sprite, copper, include_ilbm, sprite};
///
/// static TITLE: Picture = include_ilbm!("title.iff");
/// static POINTER: Sprite = sprite! { "1...", "21..", "221.", "2221" };
/// static SKY: CopperList = copper! { WAIT 0, 0; MOVE COLOR00, 0x003; WAIT 100, 0; MOVE COLOR00, 0x36A };
///
/// let screen = Screen::open(&TITLE)?;
/// screen.set_pointer(&POINTER, 0, 0);
/// screen.set_copper(&SKY)?;
/// while screen.wait_event() != Event::CloseRequested {}
/// ```
pub mod game {
    pub use amiga_core::game::{CopperList, CopperOp, Picture, Sprite, copper_may_write};
    #[cfg(all(target_arch = "m68k", any(feature = "std", feature = "compact")))]
    pub use amiga_core::game::{HardwareSprite, Screen};
    #[cfg(all(target_arch = "m68k", any(feature = "std", feature = "compact")))]
    pub use amiga_core::display::{AmigaError, Event};
    pub use amiga_macros::{copper, include_ilbm, sprite};
}

pub use amiga_core::ScreenModePreference;

/// Shell arguments and icon tool types read into a struct.
///
/// `ReadArgs` and `ToolTypes` are each a derive and a trait: importing one
/// brings both.
///
/// ```rust
/// use amiga::args::{ReadArgs, ToolTypes};
///
/// #[derive(ReadArgs, ToolTypes)]
/// #[arg(help = "Copies FROM to TO")]
/// struct Options {
///     #[arg(required)]
///     from: Vec<String>,
///     to: String,
///     #[arg(alias = "BUF", keyword, default = 4096)]
///     buffer: i32,
///     quiet: bool,
/// }
///
/// assert_eq!(Options::template(), "FROM/A/M,TO/A,BUF=BUFFER/N/K,QUIET/S");
/// // What `--workbench` writes into the program's icon:
/// assert_eq!(Options::default_tool_types(), ["BUFFER=4096", "QUIET=NO"]);
/// // On the Amiga, `Copy a b RAM: QUIET` from a Shell, or the icon from Workbench:
/// // let options: Options = amiga::args::from_shell_or_icon()?;
/// ```
pub mod args {
    pub use amiga_core::args::*;
    pub use amiga_macros::{ReadArgs, ToolTypes};
}

/// Tracked TCP and UDP sockets over `bsdsocket.library`.
#[cfg(target_arch = "m68k")]
pub mod net {
    pub use amiga_core::bsdsocket::{Ipv4Status, SocketError, SocketLibrary, TcpStream, UdpSocket};
}

/// Owned `icon.library` objects and reviewed metadata operations.
#[cfg(target_arch = "m68k")]
pub mod icon {
    pub use amiga_sys::Icon;
    pub use amiga_sys::icon::{DiskObject, IconType};
}

/// Owned Commodities broker with automatic registration and port cleanup.
#[cfg(target_arch = "m68k")]
pub mod commodities {
    pub use amiga_core::commodities::{Broker, BrokerError, Event};
}

/// Declarative Exec shared libraries: see [`amiga_library`](prelude::amiga_library).
///
/// Build with `default-features = false, features = ["resident"]`. The build
/// drops `NAME.library` for `LIBS:` and a `NAME-dev` directory with the `.fd`,
/// `.sfd`, C headers, raw Rust client bindings, and LVO lock.
///
/// # Changing a published library
///
/// Clients compile each function's offset (LVO) into their code. Function N
/// sits at LVO -30 - 6N, after Open, Close, Expunge, and a reserved vector at
/// -6 to -24. Once anyone may use a version:
///
/// - Add functions only at the end, and raise `version` so clients can ask
///   `OpenLibrary` for the version that has them.
/// - Never reorder, remove, or insert functions, and never change a published
///   function's arguments, registers, or result. A changed function is a new
///   function at the end. To retire one, keep its slot as a stub that returns
///   an error, marked `#[export(private)]`.
/// - A public base structure only grows at the end.
///
/// The LVO lock enforces this. Copy `NAME-dev/NAME.lvo` from a build into the
/// project directory when you publish; from then on the macro refuses any
/// change to a locked function with a compile error. After adding functions,
/// copy the new lock over the old one. A deliberate break needs a new library
/// name, never an edited lock.
pub mod library {
    /// Imports for defining a resident shared library.
    pub mod prelude {
        pub use amiga_macros::amiga_library;
    }
    #[cfg(all(target_arch = "m68k", feature = "resident"))]
    #[doc(hidden)]
    pub use amiga_core::resident::{LibraryHandle, call_export, call_export_or, close_opener, open_opener, with_opener};
}
/// Declarative Exec devices: see [`amiga_device`](prelude::amiga_device).
///
/// Build with `default-features = false, features = ["resident"]`; the build
/// drops `NAME.device` for `DEVS:`. Command numbers never change meaning
/// once a device is published.
pub mod device {
    /// Imports for defining a resident device, and `IOERR_*` results.
    pub mod prelude {
        pub use amiga_macros::amiga_device;
        #[cfg(all(target_arch = "m68k", feature = "resident"))]
        pub use super::Request;
        pub use super::{
            IOERR_ABORTED, IOERR_BADADDRESS, IOERR_BADLENGTH, IOERR_NOCMD, IOERR_OPENFAIL, IOERR_SELFTEST,
            IOERR_UNITBUSY,
        };
    }
    #[cfg(all(target_arch = "m68k", feature = "resident"))]
    pub use amiga_core::resident::{TrackdiskMedia, DriveGeometry, ScsiAutoSense, ScsiCommand, ScsiCompletion, ScsiData, ScsiOutput, DmaWorker, MiggyCdMedia, MiggySdBus, MiggySdBusError, MiggySdDma, MiggySdDmaError};
    /// Trackdisk reports that the medium changed.
    #[cfg(target_arch = "m68k")]
    pub const TDERR_DISK_CHANGED: i8 = amiga_sys::types::TDERR_DiskChanged as i8;
    /// Trackdisk reports a write-protected medium.
    #[cfg(target_arch = "m68k")]
    pub const TDERR_WRITE_PROTECTED: i8 = amiga_sys::types::TDERR_WriteProt as i8;
    /// Device or unit could not be opened.
    pub const IOERR_OPENFAIL: i8 = -1;
    /// Request was aborted.
    pub const IOERR_ABORTED: i8 = -2;
    /// Command is not supported.
    pub const IOERR_NOCMD: i8 = -3;
    /// Length or request size is not valid.
    pub const IOERR_BADLENGTH: i8 = -4;
    /// Address is not valid.
    pub const IOERR_BADADDRESS: i8 = -5;
    /// Unit is open by another client.
    pub const IOERR_UNITBUSY: i8 = -6;
    /// Hardware failed its self-test.
    pub const IOERR_SELFTEST: i8 = -7;
    #[cfg(all(target_arch = "m68k", feature = "resident"))]
    #[doc(hidden)]
    pub use amiga_core::resident::{
        DeviceDefinition, DeviceHandle, Outcome, Request, RequestHandle, device_abort_io, device_begin_io,
        device_close, device_open, device_open_with,
    };
}
/// Declarative BOOPSI classes (feature `resident`).
#[cfg(all(target_arch = "m68k", feature = "resident"))]
pub mod class {
    /// Imports for defining a BOOPSI class.
    pub mod prelude {
        pub use amiga_macros::amiga_class;
        pub use amiga_core::resident::class::{
            Active, AttrValue, Class, Draw, Event, Gadget, HitTest, Image, Inactive, Input, Message, Pen,
        };
    }
    #[doc(hidden)]
    pub use amiga_core::resident::class as __private;
}
/// Declarative picture datatypes (feature `resident`).
#[cfg(all(target_arch = "m68k", feature = "resident"))]
pub mod datatype {
    /// Imports for defining a picture datatype.
    pub mod prelude {
        pub use amiga_macros::amiga_datatype;
        pub use amiga_core::resident::datatype::{Error, File, Format, Picture};
    }
    #[doc(hidden)]
    pub use amiga_core::resident::datatype as __private;
}
/// DOS handlers: filesystems and stream devices as a [`handler::FileSystem`]
/// impl marked `#[amiga_handler]`.
pub mod handler {
    pub use amiga_core::handler::*;
    /// Imports for writing a DOS handler.
    pub mod prelude {
        pub use super::{Date, Entry, Error, FileSystem, Info, OpenMode};
        pub use amiga_macros::amiga_handler;
    }
}
/// ARexx host ports: commands as methods of an `impl` marked `#[arexx_host]`.
pub mod arexx {
    pub use amiga_core::arexx::*;
    /// Imports for writing an ARexx host.
    pub mod prelude {
        #[cfg(target_arch = "m68k")]
        pub use super::{Host, Rexx};
        pub use super::RexxError;
        pub use amiga_macros::arexx_host;
    }
}
#[cfg(target_arch = "m68k")]
pub use amiga_core::{DeviceRegistration, DeviceTask, HandlerStop, HandlerStopError, Dos, DosWriter, FileError, FormatError, InstanceError, InstancePorts, NamedSemaphore, SecretInputError, SemaphoreError, VolumeFlushError, Work, Worker, WorkerError, RETURN_ERROR, RETURN_FAIL, RETURN_OK, RETURN_WARN, forward_instance, is_device_resident, public_port_exists, public_ports_present, started_from_workbench, stop_public_instance};
#[cfg(target_arch = "m68k")]
pub use amiga_core::File as DosFile;

/// Safe control and copied TX attachment to Miggy1200's native netdev v1 device.
#[cfg(target_arch = "m68k")]
pub mod netdev {
    pub use amiga_core::netdev::{Capabilities, Error, Link, NetDevControl, NetDevTx, Stats, TxCompletion};
}

/// Owned Miggy1200 SANA-II control requests for queries, counters, and self-tests.
#[cfg(target_arch = "m68k")]
pub mod sana2 {
    pub use amiga_core::sana2::{DeviceQuery, Error, GlobalStats, Sana2Control, UnloadStatus, unload_miggy1200};
}

/// Owned, safe `input.device` event requests.
#[cfg(target_arch = "m68k")]
pub mod input {
    pub use amiga_sys::Exec;
    pub use amiga_sys::input::{RawKey, Unit};
}
/// Owned timer.device requests and E-Clock readings.
#[cfg(target_arch = "m68k")]
pub mod timer {
    pub use amiga_sys::Exec;
    pub use amiga_sys::timer::Unit;
    pub use amiga_sys::types::EClockVal;
}
pub use amiga_core::{parse_command_bytes, parse_command_line, parse_decimal_u32};
pub use amiga_core::fileops::FileOps;
#[cfg(target_arch = "m68k")]
pub use amiga_core::fileops::DosFiles;
#[cfg(target_arch = "m68k")]
pub use amiga_core::reaction::{Flow, Object, PublicScreen, Reaction, Sections, Step, tag};
#[cfg(all(target_arch = "m68k", any(feature = "std", feature = "compact")))]
#[doc(inline)]
pub use amiga_core::display::{AmigaError, Canvas, Event, Exec, Graphics, Intuition, MemorySnapshot, P96Mode, P96ModeError, Picasso96, PackedFormat, PrivateBitmap, LockedRows, PreparedText, PrivatePixels, PublicScreenLock, ScreenIcon, ScreenWindow, IconLayoutError, PublicWindowInfo, ResidentDetails, ResidentIdTooLong, ResidentInfo, TaskInfo, TemporaryScreen, Window, WindowBuilder, WorkbenchIdentity, WorkbenchPreferences};
#[cfg(all(target_arch = "m68k", any(feature = "std", feature = "compact")))]
pub use amiga_core::hardware::{Miggy1200NetworkSnapshot, Miggy1200NetworkTransport, Miggy1200RtgStatus, RtgFillError, Miggy1200WheelCounter};

/// Initializes compact runtime; standard Amiga programs initialize at startup.
pub fn init() {
    #[cfg(all(feature = "compact", target_arch = "m68k"))]
    amiga_core::runtime::init();
}

/// Defines a compact `no_std` CLI entry point without unsafe application code.
/// Use with `#![no_std]` and `#![no_main]`; the expression returns DOS status.
#[cfg(feature = "compact")]
#[macro_export]
macro_rules! compact_main {
    ($body:expr) => {
        #[cfg(target_arch = "m68k")]
        #[unsafe(no_mangle)]
        pub extern "C" fn main() -> i32 {
            $crate::init();
            $body
        }
    };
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
        $crate::retain_static(&VERSION_COOKIE);
    }};
}
#[doc(hidden)]
pub use amiga_core::retain_static;

/// Common safe API types for application imports.
pub mod prelude {
    #[cfg(all(feature = "std", target_arch = "m68k"))]
    #[doc(no_inline)]
    pub use crate::mem::Memory;
    pub use crate::FileOps;
    pub use crate::args::{ReadArgs, ToolTypes};
    #[cfg(target_arch = "m68k")]
    pub use crate::{Dos, DosWriter, Reaction};
    // Rustdoc shows these as links, as before they moved to amiga-core.
    #[cfg(all(target_arch = "m68k", any(feature = "std", feature = "compact")))]
    #[doc(no_inline)]
    pub use crate::{AmigaError, Canvas, Event, Exec, Graphics, Intuition, Window, WindowBuilder, WorkbenchIdentity, WorkbenchPreferences};
    #[cfg(all(target_arch = "m68k", any(feature = "std", feature = "compact")))]
    #[doc(no_inline)]
    pub use crate::hardware::{Chipset, CpuClass, FpuClass};
    #[cfg(target_arch = "m68k")]
    pub use crate::DosFiles;
}
