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
/// #[amiga_library(per_opener = State)]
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
/// Arguments are `i8`, `u8`, `i16`, `u16`, `i32`, `u32`, or `*mut u8` (C `APTR`);
/// the result is an integer type or nothing. Pointer dereference still needs
/// explicit unsafe code, normally isolated in a lower-level crate. Name each
/// argument's register in `#[export(...)]`
/// from `d0`-`d7` and `a0`-`a5`; without names, arguments take `d0`, `d1`, and
/// so on. The result returns in `d0`. `private` keeps a function out of the C
/// headers and marks it private in the `.fd`.
/// Omitting `name`, `version`, or `revision` uses the Cargo package name plus
/// `.library`, version 1, and revision 0. Set any field to override its default.
/// A panicked export returns all one bits by default; set
/// `#[export(panic_value = N)]` when the API requires a specific failure code.
///
/// `per_opener = State` gives every `OpenLibrary` its own base with a fresh
/// `State::default()`, dropped by `CloseLibrary`. An export whose first
/// parameter is `&mut State` or `&State` gets the caller's state. Without it,
/// all openers share one base. `State::default` and `Drop` run under `Forbid`
/// in the opener's task: they must not wait. A panic breaks the library,
/// which then refuses every open and returns each export's failure value.
///
/// C names are the function names in `CamelCase`. The build writes the
/// library and a `NAME-dev` directory with `FD/NAME_lib.fd`,
/// `SFD/NAME_lib.sfd`, `Include_H/clib`, `Include_H/proto`, `Include_H/inline`
/// (GCC and Clang, and vbcc `_protos.h`), `Rust/NAME.rs` raw client bindings,
/// and the `NAME.lvo` lock. Wrap raw pointer calls in a safe client crate.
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
/// unit's first `OpenDevice` unless a `#[on_open]` constructor is supplied.
/// A constructor has signature `pub fn open(number: u32) -> Option<Unit>`.
/// Returning `None` rejects that open. Subsequent shared opens reuse the
/// initialized state, which drops on the last `CloseDevice`. `units = N`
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
/// Device name defaults to the Cargo package name plus `.device`, version to 1, and revision to 0.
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

mod arexx;
mod handler;

/// Makes a program a DOS handler: marks `impl FileSystem for Type` and
/// writes the process startup, packet loop, and `main`. The build also writes
/// the `DEVS:DOSDrivers` mount file from `device` (no colon; default: the
/// package name in capitals), `volume` (a filesystem; without it, a stream
/// handler), `startup`, `stack`, and `priority`. Use through
/// `amiga::handler::prelude`.
#[proc_macro_attribute]
pub fn amiga_handler(args: TokenStream, input: TokenStream) -> TokenStream {
    let package = std::env::var("CARGO_PKG_NAME").ok();
    match handler::expand(args.into(), input.into(), package) {
        Ok(tokens) => tokens.into(),
        Err(error) => error.to_compile_error().into(),
    }
}

/// Makes each method of an `impl` block an ARexx command of the public port
/// `port`, with a ReadArgs template from its arguments or `#[arexx(template
/// = "...")]`. Use through `amiga::arexx::prelude`.
#[proc_macro_attribute]
pub fn arexx_host(args: TokenStream, input: TokenStream) -> TokenStream {
    match arexx::expand(args.into(), input.into()) {
        Ok(tokens) => tokens.into(),
        Err(error) => error.to_compile_error().into(),
    }
}

mod class;
mod copper;
mod ilbm;
mod sprite;

/// Draws a sprite as rows of ASCII art: `.` is transparent and `1`, `2`, `3`
/// are the sprite's three colours. Every row has the same width, at most 16
/// pixels; narrower sprites are transparent on the right.
///
/// The result is an `amiga::game::Sprite` whose data is in chip RAM, ready
/// for `Screen::set_pointer` or `Screen::show_sprite`. Declare it `static`.
///
/// ```ignore
/// use amiga::game::{Sprite, sprite};
///
/// static ARROW: Sprite = sprite! {
///     "2.......",
///     "22......",
///     "212.....",
///     "2112....",
///     "21112...",
///     "222222..",
/// };
/// ```
#[proc_macro]
pub fn sprite(input: TokenStream) -> TokenStream {
    sprite::expand(input.into()).unwrap_or_else(syn::Error::into_compile_error).into()
}

/// Writes a Copper list for a screen, checked at compile time.
///
/// `WAIT line, x;` waits for the beam: `line` counts from the top of the
/// screen, 0 to 255, and `x` is 0 to 222; each wait is at or below the one
/// before. `MOVE register, value;` writes a register named as in the Amiga
/// Hardware Reference Manual: `COLOR00`-`COLOR31` (12-bit `$RGB`),
/// `BPLCON0`-`BPLCON4`, `BPL1MOD`, `BPL2MOD`, or a sprite's `SPRxPOS`,
/// `SPRxCTL`, `SPRxDATA`, `SPRxDATB`. Registers the Copper may not write
/// (COPCON) and registers that belong to the system are errors. An optional
/// `END;` closes the list.
///
/// The result is an `amiga::game::CopperList` for `Screen::set_copper`,
/// which merges it into the system's display.
///
/// ```ignore
/// use amiga::game::{CopperList, copper};
///
/// static SKY: CopperList = copper! {
///     WAIT 0, 0;   MOVE COLOR00, 0x004;
///     WAIT 64, 0;  MOVE COLOR00, 0x228;
///     WAIT 128, 0; MOVE COLOR00, 0x66C;
///     END;
/// };
/// ```
#[proc_macro]
pub fn copper(input: TokenStream) -> TokenStream {
    copper::expand(input.into()).unwrap_or_else(syn::Error::into_compile_error).into()
}

/// Includes an IFF ILBM picture, decoded at compile time, with the path
/// relative to the source file, as for `include_bytes!`.
///
/// The result is an `amiga::game::Picture`: planar data in chip RAM (with a
/// mask plane if the picture has a mask or a transparent colour), its
/// colours, and its display mode from `CAMG`, or from its size and depth
/// without one. Pictures of 1 to 8 planes, stored plain or with ByteRun1,
/// are supported. Declare it `static`.
///
/// ```ignore
/// use amiga::game::{Picture, Screen, include_ilbm};
///
/// static TITLE: Picture = include_ilbm!("title.iff");
///
/// let screen = Screen::open(&TITLE)?;
/// ```
#[proc_macro]
pub fn include_ilbm(input: TokenStream) -> TokenStream {
    let directory = proc_macro::Span::call_site()
        .local_file()
        .and_then(|file| file.parent().map(std::path::Path::to_path_buf))
        .or_else(|| std::env::var_os("CARGO_MANIFEST_DIR").map(Into::into))
        .unwrap_or_default();
    ilbm::expand(input.into(), &directory).unwrap_or_else(syn::Error::into_compile_error).into()
}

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
