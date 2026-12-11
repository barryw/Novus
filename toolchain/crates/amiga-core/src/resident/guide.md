
# Resident callback runtime

Most libraries and devices use `#[amiga_library]` and `#[amiga_device]` from
the `amiga` crate, which need no unsafe code. Their runtime lives here: per-opener
library bases, and device units with request queues served by unit tasks.
The hooks below are the full-control path.

Resident libraries and devices enter through Exec vectors, without AmigaDOS
process startup. Use a `no_std` static library, implement [`LibraryHooks`] or
[`DeviceHooks`], then invoke [`export_library!`](crate::export_library!) or [`export_device!`](crate::export_device!) once.
The macros export every callback expected by shared resident assembly. Each
lifecycle method has a default, so application source overrides only behavior
it needs. The project templates include complete commented hook examples:
[library](../../../projects/library-stub/src/lib.rs) and
[device](../../../projects/device-stub/src/lib.rs).

BOOPSI and datatype class libraries implement [`ClassHooks`] and invoke
[`export_class!`](crate::export_class!). The class pointer occupies NDK `ClassLibrary.cl_Class` slot
at offset 36 in [`ClassContext`]; shared code opens Intuition, optionally
opens the superclass library, calls `MakeClass`, installs the dispatcher,
and returns the class at LVO -30. `ClassHooks::CLASS_ID` optionally registers
a public class, as picture datatypes require. The dispatcher defaults to
[`super_method`]. Class expunge waits for `FreeClass` to succeed. Keep the
class library open while objects use its code. Starters:
[BOOPSI](../../../projects/boopsi-stub/src/lib.rs) and
[datatype](../../../projects/datatype-stub/src/lib.rs).
`IClass.cl_UserData` belongs to application hooks. An initializer can put a
library or state pointer there; `expunge` receives its saved value after
`FreeClass`, including when initialization rejects the class. Do not access
the freed class from `expunge`. Shared code owns Intuition and the optional
superclass dependency separately.

ROM resource modules implement [`RomHooks`] and invoke
[`export_rom_resource!`](crate::export_rom_resource!). Shared assembly passes a permanent resource name
from its code segment. Initializer allocates a [`RomResource`] in public RAM,
calls optional application initialization, then calls `AddResource`. The
resource stays installed until reset; a disk-based test must remove and free
it before unloading the hunk. Starter:
[ROM resource](../../../projects/rom-stub/src/lib.rs).

Library defaults accept load/open and do nothing on close/expunge. Device
defaults accept unit zero, reject other units, and report `IOERR_NOCMD` for
I/O and abort. The shared assembly handles ROMTag, base allocation, vector
table, open counts, delayed expunge, and synchronous I/O replies.

[`LibraryContext`] and [`DeviceContext`] begin with their Exec base headers,
then a segment-list word and a cleared `user_data` pointer. Hook examples
store dependency pointers there and release them during expunge. Hooks must
release partial allocations before rejecting initialization; shared code
frees the base after a `false` result. An open hook that rejects its caller
must release any resources it acquired before returning.

Callbacks must not unwind into Exec. With the `alloc` feature this runtime's
global allocator takes memory from Exec (`MEMF_PUBLIC`); never allocate in
code that may run in an interrupt. A callback that panics fails only its call,
with the interface's failure value: `OpenLibrary` and `OpenDevice` fail, a
request ends with `IOERR_ABORTED`, a function or class method returns 0
(`GMR_NOREUSE` for `GM_GOACTIVE` and `GM_HANDLEINPUT`), and a `Forbid` or
`Disable` taken during the call is given back. Nothing is unwound: what the
call held when it panicked stays held. The resident is then broken: it opens
no more, starts no new work, and still closes, disposes, and expunges. A
panic is caught only on the task's own stack (`tc_SPLower` to `tc_SPUpper`,
which `StackSwap` keeps current) or the supervisor stack; on any other stack
the task waits for ever. Keep
hooks bounded, infallible, and synchronized across callers. The standard
`amiga` executable runtime and its `std` APIs are for DOS processes, not
resident vectors.
