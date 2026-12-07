
# Calling the raw NDK

Use `amiga` for owned libraries, windows, files, and ReAction objects. This
crate mirrors the NDK when a higher-level wrapper does not cover a call.
Vectors live in library modules, such as [`intuition`], and are also reexported
at crate root. Generated types and constants live in [`types`]. Every vector
is `unsafe`: caller must keep the library open, respect NDK pointer lifetimes,
and dispose returned resources with the matching NDK function.

## Library handles

Each library also has a handle type, such as [`Dos`] or [`Intuition`], whose
methods are the library's vectors under their NDK names. A handle is opened
at a version, never older than 37 (AmigaOS 2.04), and closes the library when
dropped, so a vector cannot be called on a base that is not open or that
belongs to another library. Vectors that a later version added are methods of
a level reached through a version check: `intuition.v39()` returns `None` on
AmigaOS 2.04, so code that calls them without the check does not compile.

```rust,no_run
use amiga_sys::{Intuition, OpenError};

fn busy_pointer(window: *mut amiga_sys::types::Window) -> Result<(), OpenError> {
    let intuition = Intuition::open(37)?;
    if let Some(v39) = intuition.v39() {
        // SAFETY: window is open and a null tag list selects the default pointer.
        unsafe { v39.SetWindowPointerA(window, core::ptr::null()) };
    }
    Ok(())
}
```

Devices and resources have no `open`; wrap the base they return with
`from_raw`. The methods are still `unsafe`: their arguments are the NDK's raw
pointers. The module functions that take the base as first argument remain.

## Example: open and close an Intuition window

```rust,no_run
use amiga_sys::{exec, exec_base, intuition, types as t};

fn main() {
    let exec_base = exec_base();
    // SAFETY: name is NUL-terminated; ExecBase is supplied by AmigaOS.
    let library = unsafe {
        exec::OpenLibrary(exec_base, c"intuition.library".as_ptr().cast(), 47)
    };
    if library.is_null() { return; }

    let title = c"Raw NDK window";
    let tags = [
        t::TagItem { ti_Tag: t::WA_Title, ti_Data: title.as_ptr() as u32 },
        t::TagItem { ti_Tag: t::WA_CloseGadget, ti_Data: 1 },
        t::TagItem { ti_Tag: t::TAG_DONE, ti_Data: 0 },
    ];
    // SAFETY: library is open, tags end with TAG_DONE, title stays alive.
    let window = unsafe {
        intuition::OpenWindowTagList(library.cast(), core::ptr::null(), tags.as_ptr())
    };
    if !window.is_null() {
        // SAFETY: window belongs to this live intuition.library base.
        unsafe { intuition::CloseWindow(library.cast(), window) };
    }
    // SAFETY: all resources using library have been closed.
    unsafe { exec::CloseLibrary(exec_base, library) };
}
```

## Example: read through a borrowed DOS library base

```rust,no_run
use amiga_sys::{dos, types as t};

fn first_four(base: dos::Base) -> Option<[u8; 4]> {
    // SAFETY: path is NUL-terminated and base belongs to an open dos.library.
    let file = unsafe { dos::Open(base, c"SYS:Startup-Sequence".as_ptr().cast(), t::MODE_OLDFILE as i32) };
    if file == 0 { return None; }
    let mut bytes = [0u8; 4];
    // SAFETY: bytes has four writable bytes; file stays open through Read.
    let read = unsafe { dos::Read(base, file, bytes.as_mut_ptr().cast(), 4) };
    // SAFETY: Open returned this live file handle.
    unsafe { dos::Close(base, file) };
    (read == 4).then_some(bytes)
}
```

`Read` returns a positive byte count, zero at EOF, and `-1` for an error.
This helper treats short reads and errors alike; use `IoErr` when caller needs
the AmigaDOS failure code. `amiga_core::Dos::read_file` handles these details
and a caller-supplied size limit when raw access is unnecessary.

## Example: pair Exec allocation with its matching free call

```rust,no_run
use amiga_sys::{exec, exec_base, types as t};

fn checksum() -> Option<u32> {
    let base = exec_base();
    // SAFETY: ExecBase is supplied by AmigaOS; request 256 cleared bytes.
    let ptr = unsafe { exec::AllocVec(base, 256, t::MEMF_PUBLIC | t::MEMF_CLEAR) };
    if ptr.is_null() { return None; }
    // SAFETY: AllocVec returned a live, writable allocation of 256 bytes.
    let bytes = unsafe { core::slice::from_raw_parts_mut(ptr.cast::<u8>(), 256) };
    bytes[..4].copy_from_slice(b"MIGY");
    let sum = bytes.iter().map(|&byte| u32::from(byte)).sum();
    // SAFETY: no references to this allocation are used after FreeVec.
    unsafe { exec::FreeVec(base, ptr) };
    Some(sum)
}
```

Use [`amiga::mem::Memory`](../amiga/mem/struct.Memory.html) for owned allocations when
raw Exec allocation is unnecessary.

## Example: classify a character with the current locale

```rust,no_run
use amiga_sys::locale;

fn is_decimal_digit(base: locale::Base, character: u32) -> Option<bool> {
    // SAFETY: base belongs to an open locale.library; NULL selects current locale.
    let current = unsafe { locale::OpenLocale(base, core::ptr::null()) };
    if current.is_null() { return None; }
    // SAFETY: current remains open for this classification call.
    let result = unsafe { locale::IsDigit(base, current, character) } != 0;
    // SAFETY: no returned pointer is used after closing current.
    unsafe { locale::CloseLocale(base, current) };
    Some(result)
}
```

`IsAlNum` through `IsXDigit` share the NDK `IsXXXX` Autodoc. Pass a full
32-bit character value, as that page requires for multibyte character sets.

## Example: read a RastPort attribute

```rust,no_run
use amiga_sys::{graphics, types as t};

/// Caller keeps `base` and `rp` valid for this call.
unsafe fn foreground_pen(base: graphics::Base, rp: *mut t::RastPort) -> u32 {
    let mut pen = 0u32;
    let tags = [
        t::TagItem { ti_Tag: t::RPTAG_APen, ti_Data: (&mut pen as *mut u32) as u32 },
        t::TagItem { ti_Tag: t::TAG_DONE, ti_Data: 0 },
    ];
    // SAFETY: `rp` is live; tag points to writable u32 through the call.
    unsafe { graphics::GetRPAttrsA(base, rp, tags.as_ptr()) };
    pen
}
```

For `GetRPAttrsA`, `ti_Data` points to writable storage for each result;
it does not hold the result directly. The NDK `GetRPAttrA` page documents
that current attributes store 32-bit values.

## Example: use the modern ASL file requester

```rust,no_run
use amiga_sys::{asl, types as t};

fn choose_file(base: asl::Base) -> Option<bool> {
    // SAFETY: base belongs to an open asl.library; null tag list uses defaults.
    let requester = unsafe { asl::AllocAslRequest(base, t::ASL_FileRequest, core::ptr::null()) };
    if requester.is_null() { return None; }
    // SAFETY: requester stays allocated during AslRequest.
    let selected = unsafe { asl::AslRequest(base, requester, core::ptr::null()) } != 0;
    // SAFETY: requester came from AllocAslRequest and is no longer in use.
    unsafe { asl::FreeAslRequest(base, requester) };
    Some(selected)
}
```

The older `AllocFileRequest`/`RequestFile`/`FreeFileRequest` trio is obsolete.
`false` can mean cancellation or failure; call `dos::IoErr` if that matters.

## Example: translate English text for narrator.device

```rust,no_run
use amiga_sys::translator;

fn phonemes(base: translator::Base) -> ([u8; 128], i32) {
    let input = c"Hello, Amiga.";
    let mut output = [0u8; 128];
    // SAFETY: base is open; input is NUL-terminated; output is writable
    // for 128 bytes and remains live for the duration of the call.
    let status = unsafe {
        translator::Translate(base, input.as_ptr().cast(), input.to_bytes().len() as i32,
            output.as_mut_ptr().cast(), output.len() as i32)
    };
    (output, status)
}
```

`0` means complete translation. A negative status means output filled at a
word boundary; its negation is the input byte offset for a later call.

The target is 32-bit: pointer-valued tag data fits in `u32`. The pointed-to
data must remain valid for whatever lifetime the tag's NDK contract requires;
some tags copy data, while others retain pointers. Prefer typed `TagItem`
arrays and `*TagList` or `*A` calls. Generated SFD varargs forms take a
borrowed `&[u32]` containing target ABI words, including required terminators;
64-bit arguments occupy two words. Use `amiga::tag` when constructing one
`TagItem` from a tag and a 32-bit value.

```rust,no_run
use amiga_sys::{intuition, types as t};

fn open_with_words(base: intuition::Base) -> *mut t::Window {
    let title = c"Varargs window";
    let words = [t::WA_Title, title.as_ptr() as u32, t::TAG_DONE, 0];
    // SAFETY: base is open, title has static storage, words end with TAG_DONE.
    unsafe { intuition::OpenWindowTags(base, core::ptr::null(), &words) }
}
```

Close a non-null returned window with `intuition::CloseWindow` before closing
its library base. Tag-specific pointer lifetime rules still apply.

Raw vector pages include local NDK Autodocs when supplied, including AmigaGuide
pages and bundled trackfile source comments. Remaining public vectors and
link-library helpers carry source-attributed notes; where NDK gives no call
contract, the page says so. Generated constants show their defining C macro,
header, and nearby NDK comment when available. Some NDK declarations have no
explanatory prose; their pages retain the C declaration and Rust value without
inventing behavior. Conflicting header definitions are displayed together.
No NDK files are copied into this repository.
