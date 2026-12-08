//! Runtime support for Rust code called from resident library and device vectors.
#![doc = include_str!("guide.md")]

use core::ffi::CStr;
use core::{ffi::c_void, panic::PanicInfo};

mod opener;
mod units;
#[doc(hidden)]
pub use opener::{LibraryHandle, close_opener, open_opener, with_opener};
#[doc(hidden)]
pub use units::{
    DeviceDefinition, DeviceHandle, Outcome, Request, RequestHandle, device_abort_io, device_begin_io,
    device_close, device_open,
};

/// Exec library base passed to resident lifecycle hooks.
pub type LibraryBase = amiga_sys::types::Library;
/// Exec device base passed to resident lifecycle hooks.
pub type DeviceBase = amiga_sys::types::Device;
/// Exec I/O request passed to device hooks.
pub type IORequest = amiga_sys::types::IORequest;

/// Resident library base with a pointer reserved for application state.
///
/// Shared assembly allocates and clears this 44-byte structure. A hook that
/// stores a resource in `user_data` must release it in `expunge`.
#[repr(C)]
pub struct LibraryContext {
    /// Standard Exec library header.
    pub header: LibraryBase,
    reserved: u16,
    segment: u32,
    /// Optional application-owned state or dependency pointer.
    pub user_data: *mut c_void,
}

/// Resident device base with a pointer reserved for application state.
///
/// Shared assembly allocates and clears this 44-byte structure. A hook that
/// stores a resource in `user_data` must release it in `expunge`.
#[repr(C)]
pub struct DeviceContext {
    /// Standard Exec device header.
    pub header: DeviceBase,
    reserved: u16,
    segment: u32,
    /// Optional application-owned state or dependency pointer.
    pub user_data: *mut c_void,
}

/// BOOPSI class library base; `class` is NDK `ClassLibrary.cl_Class`.
///
/// The application owns `IClass.cl_UserData`; Intuition and the optional
/// superclass dependency live in this base until class expunge succeeds.
#[repr(C)]
pub struct ClassContext {
    /// Standard Exec library header.
    pub header: LibraryBase,
    reserved: u16,
    /// Class pointer at NDK `ClassLibrary.cl_Class` offset 36.
    pub class: *mut amiga_sys::types::IClass,
    segment: u32,
    /// Optional superclass library kept open while class exists.
    pub dependency: *mut LibraryBase,
    /// Intuition library kept open while class exists.
    pub intuition: *mut LibraryBase,
}

#[cfg(target_arch = "m68k")]
const _: () = {
    assert!(core::mem::offset_of!(LibraryContext, user_data) == 40);
    assert!(core::mem::offset_of!(DeviceContext, user_data) == 40);
    assert!(core::mem::size_of::<LibraryContext>() == 44);
    assert!(core::mem::size_of::<DeviceContext>() == 44);
    assert!(core::mem::offset_of!(ClassContext, dependency) == 44);
    assert!(core::mem::offset_of!(ClassContext, class) == 36);
    assert!(core::mem::offset_of!(ClassContext, segment) == 40);
    assert!(core::mem::offset_of!(ClassContext, intuition) == 48);
    assert!(core::mem::size_of::<ClassContext>() == 52);
};

/// Optional callbacks for an Exec shared library.
///
/// Default lifecycle hooks accept initialization and opening, then do nothing
/// on close and expunge. Shared resident code owns Exec's open count, delayed
/// expunge, base allocation, and segment cleanup.
pub trait LibraryHooks {
    /// Called once after Exec allocates and initializes the library base.
    /// Return `false` to reject loading; the base is then freed.
    fn initialize(_base: *mut LibraryContext) -> bool {
        true
    }

    /// Called before each successful `OpenLibrary`. Return `false` to reject it.
    fn open(_base: *mut LibraryContext) -> bool {
        true
    }

    /// Called for each `CloseLibrary`, before Exec decrements the open count.
    fn close(_base: *mut LibraryContext) {}

    /// Called once when an unopened library is removed from Exec's list.
    fn expunge(_base: *mut LibraryContext) {}

    /// Example custom vector at LVO -30. Replace its behavior in the project.
    fn value(_base: *mut LibraryContext) -> u32 {
        0
    }
}

/// Exports shared-library callbacks with default lifecycle behavior.
///
/// Call once in a resident library crate after implementing [`LibraryHooks`].
/// The generated symbols match `crates/resident/library-llvm.s`: open returns
/// the base handed to the opener (null rejects), and close returns the base
/// whose open count drops.
#[macro_export]
macro_rules! export_library {
    ($type:ty) => {
        #[unsafe(no_mangle)]
        extern "C" fn rust_library_init(base: *mut $crate::resident::LibraryContext) -> i32 {
            i32::from(<$type as $crate::resident::LibraryHooks>::initialize(base))
        }
        #[unsafe(no_mangle)]
        extern "C" fn rust_library_open(
            base: *mut $crate::resident::LibraryContext,
        ) -> *mut $crate::resident::LibraryContext {
            if <$type as $crate::resident::LibraryHooks>::open(base) { base } else { core::ptr::null_mut() }
        }
        #[unsafe(no_mangle)]
        extern "C" fn rust_library_close(
            base: *mut $crate::resident::LibraryContext,
        ) -> *mut $crate::resident::LibraryContext {
            <$type as $crate::resident::LibraryHooks>::close(base);
            base
        }
        #[unsafe(no_mangle)]
        extern "C" fn rust_library_expunge(base: *mut $crate::resident::LibraryContext) {
            <$type as $crate::resident::LibraryHooks>::expunge(base)
        }
        #[unsafe(no_mangle)]
        extern "C" fn rust_library_value(base: *mut $crate::resident::LibraryContext) -> u32 {
            <$type as $crate::resident::LibraryHooks>::value(base)
        }
    };
}

/// Optional behavior of a BOOPSI class exported from a resident library.
///
/// Implement [`Self::dispatch`] for application methods and forward inherited
/// methods with [`super_method`]. [`Self::initialize`] can store owned state in
/// `IClass.cl_UserData`; [`Self::expunge`] receives its last value after
/// `FreeClass` succeeds or initialization rejects the class. Shared code keeps
/// Intuition and [`Self::DEPENDENCY`] open for the class lifetime.
///
/// Keep the class library open while any object of this class exists. Intuition
/// refuses `FreeClass` while objects or subclasses still use it. The
/// [BOOPSI starter](../../../projects/boopsi-stub/src/lib.rs) is a complete
/// `imageclass` example with optional lifecycle hooks.
pub trait ClassHooks {
    /// Public superclass ID passed to Intuition `MakeClass`.
    const SUPERCLASS: &'static CStr;

    /// Class ID to register with Intuition. DataType subclasses need a public ID.
    const CLASS_ID: Option<&'static CStr> = None;

    /// Optional library that publishes the superclass, such as `datatypes.library`.
    const DEPENDENCY: Option<&'static CStr> = None;

    /// Called after class creation. Return `false` to reject library loading.
    /// If this stores state in `cl_UserData`, [`Self::expunge`] releases it even
    /// on rejection.
    fn initialize(_class: *mut amiga_sys::types::IClass) -> bool {
        true
    }

    /// Called before each successful `OpenLibrary`. Release resources acquired
    /// by this call before returning `false`.
    fn open(_class: *mut amiga_sys::types::IClass) -> bool {
        true
    }

    /// Called before each `CloseLibrary`.
    fn close(_class: *mut amiga_sys::types::IClass) {}

    /// Called after `FreeClass` succeeds, or after rejected initialization,
    /// before Intuition closes. Receives the last `IClass.cl_UserData` value
    /// so owned state can be released. The class pointer is no longer valid.
    fn expunge(_user_data: u32) {}

    /// Handles a BOOPSI method. Default delegates to the superclass. Inspect
    /// `MethodID` before casting a packet to a method-specific structure;
    /// validate every pointer and length supplied by callers.
    ///
    /// # Safety
    /// `class`, `object`, and `message` must be the live arguments supplied
    /// by Intuition's class dispatcher.
    unsafe fn dispatch(
        class: *mut amiga_sys::types::IClass,
        object: amiga_sys::types::APTR,
        message: amiga_sys::types::Msg,
    ) -> u32 {
        unsafe { super_method(class, object, message) }
    }
}

/// Sends a method to the class superclass.
///
/// # Safety
/// Arguments must be live BOOPSI dispatcher arguments, and the class must
/// remain installed while this call runs.
pub unsafe fn super_method(
    class: *mut amiga_sys::types::IClass,
    object: amiga_sys::types::APTR,
    message: amiga_sys::types::Msg,
) -> u32 {
    unsafe { amiga_sys::alib::DoSuperMethodA(class, object.cast(), message) }
}

/// Exports BOOPSI class library callbacks and dispatcher bridge.
///
/// Invoke once after implementing [`ClassHooks`]. Pair with
/// `crates/resident/class.s`, which returns the class at LVO -30. Open the
/// output `.class` via Exec `OpenLibrary`; obtain the class from that vector.
#[macro_export]
macro_rules! export_class {
    ($type:ty) => {
        unsafe extern "C" {
            fn class_dispatch_entry() -> u32;
        }

        #[unsafe(no_mangle)]
        extern "C" fn rust_library_init(base: *mut $crate::resident::ClassContext) -> i32 {
            use amiga_sys::{exec, intuition};
            let intuition = unsafe {
                exec::OpenLibrary(
                    amiga_sys::exec_base(),
                    c"intuition.library".as_ptr().cast(),
                    37,
                )
            };
            if intuition.is_null() {
                return 0;
            }
            let dependency = if let Some(name) = <$type as $crate::resident::ClassHooks>::DEPENDENCY {
                unsafe { exec::OpenLibrary(amiga_sys::exec_base(), name.as_ptr().cast(), 37) }
            } else {
                core::ptr::null_mut()
            };
            if <$type as $crate::resident::ClassHooks>::DEPENDENCY.is_some() && dependency.is_null() {
                unsafe { exec::CloseLibrary(amiga_sys::exec_base(), intuition) };
                return 0;
            }
            let class = unsafe {
                intuition::MakeClass(
                    intuition.cast(),
                    <$type as $crate::resident::ClassHooks>::CLASS_ID
                        .map_or(core::ptr::null(), |name| name.as_ptr().cast()),
                    <$type as $crate::resident::ClassHooks>::SUPERCLASS.as_ptr().cast(),
                    core::ptr::null(),
                    0,
                    0,
                )
            };
            if class.is_null() {
                unsafe {
                    if !dependency.is_null() {
                        exec::CloseLibrary(amiga_sys::exec_base(), dependency);
                    }
                    exec::CloseLibrary(amiga_sys::exec_base(), intuition);
                }
                return 0;
            }
            unsafe {
                (*class).cl_Dispatcher.h_Entry = Some(class_dispatch_entry);
                (*class).cl_UserData = 0;
                (*base).class = class;
                (*base).dependency = dependency;
                (*base).intuition = intuition;
            }
            if !<$type as $crate::resident::ClassHooks>::initialize(class) {
                let user_data = unsafe { (*class).cl_UserData };
                unsafe {
                    intuition::FreeClass(intuition.cast(), class);
                    <$type as $crate::resident::ClassHooks>::expunge(user_data);
                    if !dependency.is_null() {
                        exec::CloseLibrary(amiga_sys::exec_base(), dependency);
                    }
                    exec::CloseLibrary(amiga_sys::exec_base(), intuition);
                }
                return 0;
            }
            if <$type as $crate::resident::ClassHooks>::CLASS_ID.is_some() {
                unsafe { intuition::AddClass(intuition.cast(), class) };
            }
            1
        }

        #[unsafe(no_mangle)]
        extern "C" fn rust_library_open(base: *mut $crate::resident::ClassContext) -> i32 {
            let class = unsafe { (*base).class };
            i32::from(<$type as $crate::resident::ClassHooks>::open(class))
        }

        #[unsafe(no_mangle)]
        extern "C" fn rust_library_close(base: *mut $crate::resident::ClassContext) {
            let class = unsafe { (*base).class };
            <$type as $crate::resident::ClassHooks>::close(class)
        }

        #[unsafe(no_mangle)]
        extern "C" fn rust_library_expunge(base: *mut $crate::resident::ClassContext) -> i32 {
            use amiga_sys::{exec, intuition, types as t};
            let class: *mut t::IClass = unsafe { (*base).class };
            let intuition = unsafe { (*base).intuition as intuition::Base };
            let user_data = unsafe { (*class).cl_UserData };
            if unsafe { intuition::FreeClass(intuition, class) } == 0 {
                if <$type as $crate::resident::ClassHooks>::CLASS_ID.is_some() {
                    unsafe { intuition::AddClass(intuition, class) };
                }
                return 0;
            }
            <$type as $crate::resident::ClassHooks>::expunge(user_data);
            unsafe {
                if !(*base).dependency.is_null() {
                    exec::CloseLibrary(amiga_sys::exec_base(), (*base).dependency);
                }
                exec::CloseLibrary(amiga_sys::exec_base(), intuition.cast());
            }
            1
        }

        #[unsafe(no_mangle)]
        extern "C" fn rust_library_value(base: *mut $crate::resident::ClassContext) -> u32 {
            unsafe { (*base).class as u32 }
        }

        #[unsafe(no_mangle)]
        extern "C" fn rust_class_dispatch(
            class: *mut amiga_sys::types::IClass,
            object: amiga_sys::types::APTR,
            message: amiga_sys::types::Msg,
        ) -> u32 {
            unsafe { <$type as $crate::resident::ClassHooks>::dispatch(class, object, message) }
        }
    };
}

/// Public Exec resource installed by a ROM resident initializer.
///
/// `OpenResource` returns a pointer to `header`; callers may cast it back to
/// this structure when they know the resource name and layout.
#[repr(C)]
pub struct RomResource {
    /// Exec resource-list node.
    pub header: amiga_sys::types::Node,
    /// Starter value exposed to clients; replace or extend for real resources.
    pub value: u32,
}

/// Behavior of an Exec resource resident.
///
/// Shared code allocates [`RomResource`] in public RAM, names it from the
/// generated ROMTag, sets `value` to 42, then calls [`Self::initialize`] before
/// publishing it through `AddResource`. Override the hook to set application
/// fields; return `false` to prevent registration. See the
/// [ROM starter](../../../projects/rom-stub/src/lib.rs) for a full hook body.
pub trait RomHooks {
    /// Called before `AddResource`. Return `false` to reject initialization.
    fn initialize(_resource: &mut RomResource) -> bool {
        true
    }
}

/// Exports initializer for a cold-start `NT_RESOURCE` ROMTag.
///
/// Invoke once after implementing [`RomHooks`]. Pair with
/// `crates/resident/rom.s`; `./build.sh --rom NAME` emits a relocatable
/// `.rommod`, not a standalone bootable ROM.
///
/// Resource memory persists until reset. A disk-loader test must call
/// `RemResource` and `FreeMem` before unloading its segment.
#[macro_export]
macro_rules! export_rom_resource {
    ($type:ty) => {
        #[unsafe(no_mangle)]
        extern "C" fn rust_rom_init(name: *const i8) -> *mut $crate::resident::RomResource {
            use amiga_sys::{exec, types as t};
            let exec_base = amiga_sys::exec_base();
            let size = core::mem::size_of::<$crate::resident::RomResource>() as u32;
            let resource =
                unsafe { exec::AllocMem(exec_base, size, t::MEMF_PUBLIC | t::MEMF_CLEAR) }
                    as *mut $crate::resident::RomResource;
            if resource.is_null() {
                return core::ptr::null_mut();
            }
            unsafe {
                (*resource).header.ln_Type = t::NT_RESOURCE as u8;
                (*resource).header.ln_Name = name.cast_mut().cast();
                (*resource).value = 42;
                if !<$type as $crate::resident::RomHooks>::initialize(&mut *resource) {
                    exec::FreeMem(exec_base, resource.cast(), size);
                    return core::ptr::null_mut();
                }
                exec::AddResource(exec_base, resource.cast());
            }
            resource
        }
    };
}

/// Optional callbacks for an Exec device.
///
/// Default lifecycle hooks accept initialization and unit zero, then do
/// nothing on close and expunge. Default I/O and abort handlers reject requests
/// with `IOERR_NOCMD`. Shared resident code owns Exec bookkeeping and replies
/// to synchronous requests after [`Self::begin_io`] returns.
pub trait DeviceHooks {
    /// Called once after Exec allocates and initializes the device base.
    /// Return `false` to reject loading; the base is then freed.
    fn initialize(_base: *mut DeviceContext) -> bool {
        true
    }

    /// Called before a successful `OpenDevice`. Return an `IOERR_*` code on failure.
    /// Default accepts only unit zero.
    fn open(_base: *mut DeviceContext, _request: *mut IORequest, unit: u32, _flags: u32) -> i8 {
        if unit == 0 {
            0
        } else {
            amiga_sys::types::IOERR_OPENFAIL as i8
        }
    }

    /// Called for each `CloseDevice`, before Exec decrements the open count.
    fn close(_base: *mut DeviceContext, _request: *mut IORequest) {}

    /// Called once when an unopened device is removed from Exec's list.
    fn expunge(_base: *mut DeviceContext) {}

    /// Handles one synchronous I/O request. Set command-specific result fields
    /// before returning an `IOERR_*` status; shared code sets `io_Error` and
    /// replies unless `IOF_QUICK` was set.
    fn begin_io(_request: *mut IORequest) -> i8 {
        amiga_sys::types::IOERR_NOCMD as i8
    }

    /// Handles `AbortIO`. Default reports that no command can be aborted.
    fn abort_io(_request: *mut IORequest) -> i8 {
        amiga_sys::types::IOERR_NOCMD as i8
    }
}

/// Exports device callbacks with default lifecycle and I/O behavior.
///
/// Call once in a resident device crate after implementing [`DeviceHooks`].
/// The generated symbols match `crates/resident/device.s`.
#[macro_export]
macro_rules! export_device {
    ($type:ty) => {
        #[unsafe(no_mangle)]
        extern "C" fn rust_device_init(base: *mut $crate::resident::DeviceContext) -> i32 {
            i32::from(<$type as $crate::resident::DeviceHooks>::initialize(base))
        }
        #[unsafe(no_mangle)]
        extern "C" fn rust_device_open(
            base: *mut $crate::resident::DeviceContext,
            request: *mut $crate::resident::IORequest,
            unit: u32,
            flags: u32,
        ) -> i32 {
            <$type as $crate::resident::DeviceHooks>::open(base, request, unit, flags) as i32
        }
        #[unsafe(no_mangle)]
        extern "C" fn rust_device_close(
            base: *mut $crate::resident::DeviceContext,
            request: *mut $crate::resident::IORequest,
        ) {
            <$type as $crate::resident::DeviceHooks>::close(base, request)
        }
        #[unsafe(no_mangle)]
        extern "C" fn rust_device_expunge(base: *mut $crate::resident::DeviceContext) {
            <$type as $crate::resident::DeviceHooks>::expunge(base)
        }
        #[unsafe(no_mangle)]
        extern "C" fn rust_device_begin_io(request: *mut $crate::resident::IORequest) -> i32 {
            <$type as $crate::resident::DeviceHooks>::begin_io(request) as i32
        }
        #[unsafe(no_mangle)]
        extern "C" fn rust_device_abort_io(request: *mut $crate::resident::IORequest) -> i32 {
            <$type as $crate::resident::DeviceHooks>::abort_io(request) as i32
        }
    };
}

/// Heap for resident code that uses `alloc`: Exec public memory, freed by size.
/// Do not allocate from an interrupt or a quick device command.
#[cfg(feature = "alloc")]
struct ExecHeap;

// SAFETY: AllocMem returns 8-byte aligned blocks; FreeMem gets the same size.
#[cfg(feature = "alloc")]
unsafe impl core::alloc::GlobalAlloc for ExecHeap {
    unsafe fn alloc(&self, layout: core::alloc::Layout) -> *mut u8 {
        if layout.align() > 8 {
            return core::ptr::null_mut();
        }
        unsafe { amiga_sys::exec::AllocMem(amiga_sys::exec_base(), layout.size() as u32, amiga_sys::types::MEMF_PUBLIC).cast() }
    }

    unsafe fn dealloc(&self, block: *mut u8, layout: core::alloc::Layout) {
        unsafe { amiga_sys::exec::FreeMem(amiga_sys::exec_base(), block.cast(), layout.size() as u32) }
    }
}

#[cfg(feature = "alloc")]
#[global_allocator]
static HEAP: ExecHeap = ExecHeap;

#[panic_handler]
fn panic(_: &PanicInfo<'_>) -> ! {
    // Resident callbacks cannot unwind into Exec. A panic stops only this task.
    loop {
        core::hint::spin_loop();
    }
}
