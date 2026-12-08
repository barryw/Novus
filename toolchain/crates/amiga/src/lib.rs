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

#[cfg(target_arch = "m68k")]
pub use amiga_sys as sys;
#[cfg(all(feature = "std", target_arch = "m68k"))]
#[doc(inline)]
pub use amiga_core::mem;
#[cfg(all(target_arch = "m68k", any(feature = "std", feature = "compact")))]
#[doc(inline)]
pub use amiga_core::hardware;

/// Declarative Exec shared libraries.
pub mod library {
    /// Imports for defining a resident shared library.
    pub mod prelude {
        pub use amiga_macros::amiga_library;
    }
}
/// Declarative Exec devices.
pub mod device {
    /// Imports for defining a resident device.
    pub mod prelude {
        pub use amiga_macros::amiga_device;
    }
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
#[cfg(target_arch = "m68k")]
pub use amiga_core::{DeviceRegistration, DeviceTask, Dos, DosWriter, FileError, FormatError, InstanceError, InstancePorts, NamedSemaphore, SemaphoreError, Work, Worker, WorkerError, RETURN_ERROR, RETURN_FAIL, RETURN_OK, RETURN_WARN, forward_instance, is_device_resident, public_port_exists, started_from_workbench};
pub use amiga_core::{parse_command_line, parse_decimal_u32};
pub use amiga_core::fileops::FileOps;
#[cfg(target_arch = "m68k")]
pub use amiga_core::fileops::DosFiles;
#[cfg(target_arch = "m68k")]
pub use amiga_core::reaction::{Flow, Object, PublicScreen, Reaction, Sections, Step, tag};
#[cfg(all(target_arch = "m68k", any(feature = "std", feature = "compact")))]
#[doc(inline)]
pub use amiga_core::display::{AmigaError, Canvas, Event, Exec, Graphics, Intuition, Window, WindowBuilder};

/// Initializes compact runtime; standard Amiga programs initialize at startup.
pub fn init() {
    #[cfg(all(feature = "compact", target_arch = "m68k"))]
    amiga_core::runtime::init();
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
    #[cfg(target_arch = "m68k")]
    pub use crate::{Dos, DosWriter, Reaction};
    // Rustdoc shows these as links, as before they moved to amiga-core.
    #[cfg(all(target_arch = "m68k", any(feature = "std", feature = "compact")))]
    #[doc(no_inline)]
    pub use crate::{AmigaError, Canvas, Event, Exec, Graphics, Intuition, Window, WindowBuilder};
    #[cfg(all(target_arch = "m68k", any(feature = "std", feature = "compact")))]
    #[doc(no_inline)]
    pub use crate::hardware::{Chipset, CpuClass, FpuClass};
    #[cfg(target_arch = "m68k")]
    pub use crate::DosFiles;
}
