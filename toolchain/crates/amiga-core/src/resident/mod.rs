//! Runtime support for Rust code called from resident library and device vectors.
#![doc = include_str!("guide.md")]

use core::ffi::{CStr, c_void};

pub mod class;
pub mod datatype;
mod guard;
mod opener;
mod miggy_semaphore;
mod miggy_companion;
mod miggy_sd_bus;
mod miggy_sd_dma;
pub use miggy_sd_dma::{DmaWorker, MiggyCdMedia, MiggySdDma, MiggySdDmaError};
pub use miggy_sd_bus::{MiggySdBus, MiggySdBusError};
mod units;
pub use units::{TrackdiskMedia, DriveGeometry, ScsiAutoSense, ScsiCommand, ScsiCompletion, ScsiData, ScsiOutput};
#[doc(hidden)]
pub use guard::{broken, catch};
#[doc(hidden)]
pub use opener::{LibraryHandle, close_opener, open_opener, with_opener};
#[doc(hidden)]
pub use units::{
    DeviceDefinition, DeviceHandle, Outcome, Request, RequestHandle, device_abort_io, device_begin_io,
    device_close, device_open, device_open_with,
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
    /// Return `false` to reject loading; the base is then freed. A panic
    /// rejects it too.
    fn initialize(_base: *mut LibraryContext) -> bool {
        true
    }

    /// Called before each successful `OpenLibrary`. Return `false` to reject
    /// it. Not called once a hook has panicked: every later open fails.
    fn open(_base: *mut LibraryContext) -> bool {
        true
    }

    /// Called for each `CloseLibrary`, before Exec decrements the open count.
    fn close(_base: *mut LibraryContext) {}

    /// Called once when an unopened library is removed from Exec's list.
    fn expunge(_base: *mut LibraryContext) {}

    /// Example custom vector at LVO -30. Replace its behavior in the project.
    /// Returns 0 without being called once a hook has panicked.
    fn value(_base: *mut LibraryContext) -> u32 {
        0
    }
}

/// Runs a legacy library function for its caller: 0 when it panics or the
/// library is broken.
#[doc(hidden)]
pub fn call_export(call: impl FnOnce() -> u32) -> u32 {
    call_export_or(0, call)
}

/// Runs a library function for its caller: `failure` when it panics or the
/// library is broken.
#[doc(hidden)]
pub fn call_export_or(failure: u32, call: impl FnOnce() -> u32) -> u32 {
    if broken() {
        return failure;
    }
    catch(call).unwrap_or(failure)
}

/// Exports shared-library callbacks with default lifecycle behavior.
///
/// Call once in a resident library crate after implementing [`LibraryHooks`].
/// The generated symbols match `crates/resident/library-llvm.s`: open returns
/// the base handed to the opener (null rejects), and close returns the base
/// whose open count drops. Each hook runs through [`catch`]: a panic fails
/// that call, and the library then refuses opens and returns 0 from `value`,
/// while close and expunge still run.
#[macro_export]
macro_rules! export_library {
    ($type:ty) => {
        #[unsafe(no_mangle)]
        extern "C" fn rust_library_init(base: *mut $crate::resident::LibraryContext) -> i32 {
            let accepted = $crate::resident::catch(|| <$type as $crate::resident::LibraryHooks>::initialize(base));
            i32::from(accepted == ::core::option::Option::Some(true))
        }
        #[unsafe(no_mangle)]
        extern "C" fn rust_library_open(
            base: *mut $crate::resident::LibraryContext,
        ) -> *mut $crate::resident::LibraryContext {
            let accepted = !$crate::resident::broken()
                && $crate::resident::catch(|| <$type as $crate::resident::LibraryHooks>::open(base))
                    == ::core::option::Option::Some(true);
            if accepted { base } else { ::core::ptr::null_mut() }
        }
        #[unsafe(no_mangle)]
        extern "C" fn rust_library_close(
            base: *mut $crate::resident::LibraryContext,
        ) -> *mut $crate::resident::LibraryContext {
            $crate::resident::catch(|| <$type as $crate::resident::LibraryHooks>::close(base));
            base
        }
        #[unsafe(no_mangle)]
        extern "C" fn rust_library_expunge(base: *mut $crate::resident::LibraryContext) {
            $crate::resident::catch(|| <$type as $crate::resident::LibraryHooks>::expunge(base));
        }
        #[unsafe(no_mangle)]
        extern "C" fn rust_library_value(base: *mut $crate::resident::LibraryContext) -> u32 {
            $crate::resident::call_export(|| <$type as $crate::resident::LibraryHooks>::value(base))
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

    /// Bytes of instance data `MakeClass` reserves in each object.
    const INSTANCE_SIZE: u16 = 0;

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

    /// Runs [`Self::dispatch`] in the hook entry's caught call, noting in
    /// `undo` what [`Self::dispatch_failed`] gives back after a panic.
    /// Shared code overrides it; do not implement it.
    ///
    /// # Safety
    /// As for [`Self::dispatch`].
    #[doc(hidden)]
    unsafe fn dispatch_noting(
        class: *mut amiga_sys::types::IClass,
        object: amiga_sys::types::APTR,
        message: amiga_sys::types::Msg,
        _undo: &class::Undo,
    ) -> u32 {
        // SAFETY: forwarded unchanged.
        unsafe { Self::dispatch(class, object, message) }
    }

    /// Ends a method that panicked and returns its failure value: 0, or
    /// `GMR_NOREUSE` for the input methods, which would otherwise keep a
    /// gadget active with 0. Shared code overrides it; do not implement it.
    ///
    /// # Safety
    /// As for [`Self::dispatch`], with the `undo` the method noted in.
    #[doc(hidden)]
    unsafe fn dispatch_failed(
        _class: *mut amiga_sys::types::IClass,
        _object: amiga_sys::types::APTR,
        message: amiga_sys::types::Msg,
        _undo: &class::Undo,
    ) -> u32 {
        // SAFETY: Intuition passes a live message, or null.
        class::failed(if message.is_null() { 0 } else { unsafe { (*message).MethodID } })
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
/// `#[amiga_class]` and `#[amiga_datatype]` reach the same [`class`] entry
/// points without this macro.
#[macro_export]
macro_rules! export_class {
    ($type:ty) => {
        #[unsafe(no_mangle)]
        extern "C" fn rust_library_init(base: *mut $crate::resident::ClassContext) -> i32 {
            unsafe { $crate::resident::class::init::<$type>(base) }
        }

        #[unsafe(no_mangle)]
        extern "C" fn rust_library_open(base: *mut $crate::resident::ClassContext) -> i32 {
            unsafe { $crate::resident::class::open::<$type>(base) }
        }

        #[unsafe(no_mangle)]
        extern "C" fn rust_library_close(base: *mut $crate::resident::ClassContext) {
            unsafe { $crate::resident::class::close::<$type>(base) }
        }

        #[unsafe(no_mangle)]
        extern "C" fn rust_library_expunge(base: *mut $crate::resident::ClassContext) -> i32 {
            unsafe { $crate::resident::class::expunge::<$type>(base) }
        }

        #[unsafe(no_mangle)]
        extern "C" fn rust_library_value(base: *mut $crate::resident::ClassContext) -> u32 {
            unsafe { $crate::resident::class::value::<$type>(base) }
        }

        #[unsafe(no_mangle)]
        extern "C" fn rust_class_dispatch(
            class: *mut amiga_sys::types::IClass,
            object: amiga_sys::types::APTR,
            message: amiga_sys::types::Msg,
            undo: *const $crate::resident::class::Undo,
        ) -> u32 {
            unsafe { $crate::resident::class::dispatch_hook::<$type>(class, object, message, undo) }
        }

        #[unsafe(no_mangle)]
        extern "C" fn rust_class_failed(
            class: *mut amiga_sys::types::IClass,
            object: amiga_sys::types::APTR,
            message: amiga_sys::types::Msg,
            undo: *const $crate::resident::class::Undo,
        ) -> u32 {
            unsafe { $crate::resident::class::failed_hook::<$type>(class, object, message, undo) }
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
/// fields; return `false`, or panic, to prevent registration. See the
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
            }
            // A panic in the hook rejects the resident as `false` does.
            let accepted = $crate::resident::catch(|| {
                // SAFETY: the resource was allocated above and nothing else
                // can see it until AddResource.
                <$type as $crate::resident::RomHooks>::initialize(unsafe { &mut *resource })
            });
            // SAFETY: the resource is this call's; a rejected one is freed
            // before anyone could find it.
            unsafe {
                if accepted != ::core::option::Option::Some(true) {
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
    /// Return `false` to reject loading; the base is then freed. A panic
    /// rejects it too.
    fn initialize(_base: *mut DeviceContext) -> bool {
        true
    }

    /// Called before a successful `OpenDevice`. Return an `IOERR_*` code on failure.
    /// Default accepts only unit zero. Not called once a hook has panicked:
    /// every later open fails with `IOERR_OPENFAIL`.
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
    /// replies unless `IOF_QUICK` was set. A request whose hook panics, and
    /// every request after that, ends with `IOERR_ABORTED`.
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
/// The generated symbols match `crates/resident/device.s`. Each hook runs
/// through [`catch`]: a panic fails that call, and the device then refuses
/// opens and ends every request with `IOERR_ABORTED`, while close and expunge
/// still run.
#[macro_export]
macro_rules! export_device {
    ($type:ty) => {
        #[unsafe(no_mangle)]
        extern "C" fn rust_device_init(base: *mut $crate::resident::DeviceContext) -> i32 {
            let accepted = $crate::resident::catch(|| <$type as $crate::resident::DeviceHooks>::initialize(base));
            i32::from(accepted == ::core::option::Option::Some(true))
        }
        #[unsafe(no_mangle)]
        extern "C" fn rust_device_open(
            base: *mut $crate::resident::DeviceContext,
            request: *mut $crate::resident::IORequest,
            unit: u32,
            flags: u32,
        ) -> i32 {
            let failed = amiga_sys::types::IOERR_OPENFAIL;
            if $crate::resident::broken() {
                return failed;
            }
            $crate::resident::catch(|| <$type as $crate::resident::DeviceHooks>::open(base, request, unit, flags) as i32)
                .unwrap_or(failed)
        }
        #[unsafe(no_mangle)]
        extern "C" fn rust_device_close(
            base: *mut $crate::resident::DeviceContext,
            request: *mut $crate::resident::IORequest,
        ) {
            $crate::resident::catch(|| <$type as $crate::resident::DeviceHooks>::close(base, request));
        }
        #[unsafe(no_mangle)]
        extern "C" fn rust_device_expunge(base: *mut $crate::resident::DeviceContext) {
            $crate::resident::catch(|| <$type as $crate::resident::DeviceHooks>::expunge(base));
        }
        #[unsafe(no_mangle)]
        extern "C" fn rust_device_begin_io(request: *mut $crate::resident::IORequest) -> i32 {
            let aborted = amiga_sys::types::IOERR_ABORTED;
            if $crate::resident::broken() {
                return aborted;
            }
            $crate::resident::catch(|| <$type as $crate::resident::DeviceHooks>::begin_io(request) as i32)
                .unwrap_or(aborted)
        }
        #[unsafe(no_mangle)]
        extern "C" fn rust_device_abort_io(request: *mut $crate::resident::IORequest) -> i32 {
            let refused = amiga_sys::types::IOERR_NOCMD;
            if $crate::resident::broken() {
                return refused;
            }
            $crate::resident::catch(|| <$type as $crate::resident::DeviceHooks>::abort_io(request) as i32)
                .unwrap_or(refused)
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
