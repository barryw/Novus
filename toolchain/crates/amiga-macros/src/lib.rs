use proc_macro::TokenStream;

mod readargs;
mod tooltypes;

/// Implements `amiga::args::ReadArgs` for a struct: an AmigaDOS `ReadArgs`
/// template with an option per field.
///
/// | Field | Option |
/// | --- | --- |
/// | `String`, `i32` | `NAME/A`, `NAME/A/N`; with `default`, optional |
/// | `Option<String>`, `Option<i32>` | `NAME`, `NAME/N` |
/// | `bool` | `NAME/S`; with `toggle`, `NAME/T` |
/// | `Vec<String>`, `Vec<i32>` | `NAME/M`, `NAME/M/N` (one per struct) |
///
/// The keyword is the field name in capitals. `#[arg(...)]` on a field takes
/// `name = "TO"`, `alias = "T"` (`T=TO`), `required` (`/A`), `keyword`
/// (`/K`), `rest` (`/F`), `toggle` (`/T`), and `default = literal`; on the
/// struct, `help = "..."` is the text a second `?` shows. A template
/// `ReadArgs` cannot take is a compile error.
#[proc_macro_derive(ReadArgs, attributes(arg))]
pub fn derive_read_args(input: TokenStream) -> TokenStream {
    readargs::expand(input.into()).unwrap_or_else(syn::Error::into_compile_error).into()
}

/// Implements `amiga::args::ToolTypes` for a struct: a tool type per field,
/// with the same `#[arg(name = ..., default = ...)]` as `ReadArgs`.
///
/// Field types are those of `ReadArgs`. A `bool` is on for the name alone
/// and for `YES`, off for `NO`; a `Vec` is a `|` list. The Workbench build
/// writes each default, and `NAME=NO` for a `bool` without one, into the
/// program's icon. A plain `String` or `i32` without a default must be
/// there.
#[proc_macro_derive(ToolTypes, attributes(arg))]
pub fn derive_tool_types(input: TokenStream) -> TokenStream {
    tooltypes::expand(input.into()).unwrap_or_else(syn::Error::into_compile_error).into()
}

mod device;
mod interface;
mod library;

/// Defines an Exec shared library from a module of safe Rust functions.
///
/// ```rust,ignore
/// #[amiga_library(name = "counter.library", version = 1, revision = 0, per_opener = State)]
/// mod counter {
///     #[derive(Default)]
///     pub struct State { total: i32 }
///
///     #[export(d0)]                 // LVO -30: LONG Add(LONG value)(d0)
///     pub fn add(state: &mut State, value: i32) -> i32 { state.total += value; state.total }
///
///     #[export(a0, d1)]             // LVO -36: ULONG Mix(ULONG a, UWORD b)(a0,d1)
///     pub fn mix(a: u32, b: u16) -> u32 { a ^ u32::from(b) }
///
///     #[export(private)]            // LVO -42: a retired slot
///     pub fn retired() -> i32 { -1 }
/// }
/// ```
///
/// Each `#[export]` function becomes an Exec vector in declaration order.
/// Arguments are `i8`, `u8`, `i16`, `u16`, `i32`, or `u32`; the result is one
/// of those or nothing. Name each argument's register in `#[export(...)]`
/// from `d0`-`d7` and `a0`-`a5`; without names, arguments take `d0`, `d1`, and
/// so on. The result returns in `d0`. `private` keeps a function out of the C
/// headers and marks it private in the `.fd`.
///
/// `per_opener = State` gives every `OpenLibrary` its own base with a fresh
/// `State::default()`, dropped by `CloseLibrary`. An export whose first
/// parameter is `&mut State` or `&State` gets the caller's state. Without it,
/// all openers share one base. `State::default` and `Drop` run under `Forbid`
/// in the opener's task: they must not wait or panic.
///
/// C names are the function names in `CamelCase`. The build writes the
/// library and a `NAME-dev` directory with `FD/NAME_lib.fd`,
/// `SFD/NAME_lib.sfd`, `Include_H/clib`, `Include_H/proto`, `Include_H/inline`
/// (GCC and Clang, and vbcc `_protos.h`), and the `NAME.lvo` lock.
///
/// # Changing a published library
///
/// Each function's LVO is its position: -30, -36, ... after the four standard
/// vectors (Open, Close, Expunge, reserved) at -6 to -24. Clients compile those
/// offsets in.
///
/// - Add new functions only at the end, and raise `version` so clients can
///   `OpenLibrary(name, N)` for the version that has them.
/// - Never reorder, remove, or insert in the middle, and never change a
///   published function's arguments, registers, or result. A changed function
///   is a new function at the end. To retire one, keep its slot: a stub that
///   returns an error, marked `#[export(private)]`.
/// - A public base structure only grows at the end.
///
/// The LVO lock enforces this. When you publish, copy `NAME-dev/NAME.lvo`
/// from the build into the project directory beside `Cargo.toml`. From then
/// on, a moved, removed, inserted, or changed locked function is a compile
/// error naming the function and the fix. After adding functions at the end,
/// copy the new lock over the old one. A deliberate break needs a new library
/// name; never edit the lock to allow one.
#[proc_macro_attribute]
pub fn amiga_library(args: TokenStream, input: TokenStream) -> TokenStream {
    match library::expand(args.into(), input.into()) {
        Ok(tokens) => tokens.into(),
        Err(error) => error.to_compile_error().into(),
    }
}

/// Defines an Exec device from a module of safe command handlers.
///
/// ```rust,ignore
/// #[amiga_device(name = "ramdisk.device", version = 1, revision = 0, unit = Disk, units = 2)]
/// mod ramdisk {
///     use amiga::device::prelude::*;
///
///     #[derive(Default)]
///     pub struct Disk { bytes: [u8; 32] }
///
///     #[command(CMD_READ)]
///     pub fn read(disk: &mut Disk, offset: u32, data: &mut [u8]) -> Result<u32, i8> {
///         let bytes = disk.bytes.get(offset as usize..).and_then(|rest| rest.get(..data.len()));
///         data.copy_from_slice(bytes.ok_or(IOERR_BADLENGTH)?);
///         Ok(data.len() as u32)
///     }
///
///     #[command(20, quick)]
///     pub fn size(disk: &Disk) -> Result<u32, i8> { Ok(disk.bytes.len() as u32) }
/// }
/// ```
///
/// Options: `unit = Type` is the state of one unit, made by `Default` on the
/// unit's first `OpenDevice` and dropped on its last `CloseDevice`; `units = N`
/// accepts unit numbers 0 to N-1 (default 1); `exclusive` lets a unit have one
/// opener at a time (others get `IOERR_UNITBUSY`); `device_type = N` is the
/// `NSDEVTYPE_*` value (default 0); `stack = N` sizes each unit task's stack
/// (default 4096).
///
/// `#[command(N)]` takes a number or `CMD_RESET`, `CMD_READ`, `CMD_WRITE`,
/// `CMD_UPDATE`, or `CMD_CLEAR`. A handler's parameters are, each optional
/// and in this order: the unit (`&mut Unit` or `&Unit`), `io_Offset` as `u32`,
/// and `io_Data` as `&[u8]` or `&mut [u8]` of `io_Length` bytes. It returns
/// an `i8` error, `Result<(), i8>`, or `Result<u32, i8>` whose `Ok` sets
/// `io_Actual`. Payload handlers need an `IOStdReq`.
///
/// Each unit has an Exec task that runs its queued commands in order and
/// replies. `quick` commands run at once inside `BeginIO` when the unit is idle
/// and the caller set `IOF_QUICK`, and are queued otherwise. A quick handler
/// may run in the caller's task or an interrupt: it must not wait, allocate, or
/// call DOS. Queued handlers run on the unit task, which is not a DOS process.
/// A unit runs one handler at a time.
///
/// The runtime handles `CMD_STOP`, `CMD_START`, `CMD_FLUSH`, and
/// `NSCMD_DEVICEQUERY`, and `AbortIO` replies a queued request with
/// `IOERR_ABORTED`. `CMD_RESET` first restarts the unit and aborts its queue,
/// then runs its handler if there is one. Other commands get `IOERR_NOCMD`.
/// Once a device is published, a command number never changes meaning.
#[proc_macro_attribute]
pub fn amiga_device(args: TokenStream, input: TokenStream) -> TokenStream {
    match device::expand_device(args.into(), input.into()) {
        Ok(tokens) => tokens.into(),
        Err(error) => error.to_compile_error().into(),
    }
}

mod class;

/// Defines a BOOPSI class in safe Rust from an inline module.
///
/// Arguments: `name` (`NAME.class`, `NAME.image`, or `NAME.gadget`, the file
/// the build writes), `version`, `revision`, `superclass` (an Intuition class
/// such as `"imageclass"` or a public class file such as `"bevel.image"`), and
/// `public` to register the class ID `name`. The module holds one
/// `#[instance]` struct whose fields may carry `#[attr(TAG, isgu)]`, an
/// `impl Class`, optional `impl Image` or `impl Gadget` handlers, and
/// `#[method(ID)]` functions taking a `#[message]` struct.
#[proc_macro_attribute]
pub fn amiga_class(args: TokenStream, input: TokenStream) -> TokenStream {
    match class::expand_class(args.into(), input.into()) {
        Ok(tokens) => tokens.into(),
        Err(error) => error.to_compile_error().into(),
    }
}

/// Defines a picture datatype from its decoder function.
///
/// Arguments: `name` (`NAME.datatype`), `version`, `revision`, `magic` (the
/// bytes its files start with), and an optional AmigaDOS `pattern` for file
/// names. The function is `fn(&mut File, &mut Picture) -> Result<(), Error>`.
#[proc_macro_attribute]
pub fn amiga_datatype(args: TokenStream, input: TokenStream) -> TokenStream {
    match class::expand_datatype(args.into(), input.into()) {
        Ok(tokens) => tokens.into(),
        Err(error) => error.to_compile_error().into(),
    }
}
