
# Calling the raw NDK

Use `amiga` for owned libraries, windows, files, and ReAction objects. This
crate mirrors the NDK when a higher-level wrapper does not cover a call.
Vectors live in library modules, such as [`intuition`], and are also reexported
at crate root. Generated types and constants live in [`types`]. Every vector
is `unsafe`: caller must keep the library open, respect NDK pointer lifetimes,
and dispose returned resources with the matching NDK function.

## Library handles

Each library has a handle type, such as [`Dos`] or [`Intuition`](struct@Intuition), whose
methods are the library's vectors under their NDK names and in the NDK's
argument order. A handle is opened at a version, never older than 37
(AmigaOS 2.04), and closes the library when dropped.

```rust,no_run
use amiga_sys::intuition::WindowTag;
use amiga_sys::types as t;
use amiga_sys::{Intuition, OpenError, Tags};

fn show(title: &core::ffi::CStr) -> Result<(), OpenError> {
    let intuition = Intuition::open(37)?;
    // A reviewed method: the window closes when dropped.
    let Some(window) = intuition.OpenWindowTagList(&[WindowTag::Title(title), WindowTag::Width(320), WindowTag::CloseGadget(true)]) else {
        return Ok(());
    };
    if let Some(v39) = intuition.v39() {
        // The busy pointer exists from V39 on.
        v39.SetWindowPointerA(&window, true, false);
    }
    let tags = Tags::new()
        .tag(t::GA_Text, title)
        .tag(t::GA_Width, 320u32)
        .tag(t::GA_Immediate, true);
    // SAFETY: a public class by name; the tag list and its text outlive the
    // object, which is in no window and disposed of once.
    unsafe {
        if let Some(button) = intuition.NewObjectA(None, c"frbuttonclass", &tags) {
            intuition.DisposeObject(button.as_ptr());
        }
    }
    intuition.CloseWindow(window);
    Ok(())
}
```

What the method signatures check when a program is compiled:

| NDK | Method takes or returns | A program that does this does not compile |
| --- | --- | --- |
| library base | the handle | calls a vector of another library, or after the library is closed |
| vector added after V37 | method of a level: `v39()`, `v40()`, ... | calls it without checking the version |
| pointer result | `Option<NonNull<T>>` | uses the result without handling NULL |
| `struct T *` argument | `NonNull<T>`, `&mut T`, a raw pointer or `None` | passes a pointer to another type |
| `CONST struct T *` argument | the same, and `&T` | passes a pointer to another type |
| `CONST_STRPTR` argument | `&CStr` or `None` | passes a string with no NUL terminator |
| `CONST struct TagItem *` argument | [`Tags`] or `None` | passes a list with no `TAG_DONE`, or one whose values are gone |
| `BPTR`, `BSTR` | their own types | mixes them with numbers or pointers |
| `BOOL` | `bool` | compares it with a number |

A [`Tags`] list holds 16 tags on the stack and always ends with `TAG_DONE`;
`more` continues a longer list in another one. The C-variadic forms such as
`OpenWindowTags` are not methods: use the array form with [`Tags`].

Most methods are still `unsafe`. The types cannot say whether an argument may
be NULL, how long the system keeps a pointer, or what must be freed; the
Autodoc for each vector does. Resources and three devices have an `open()`
that takes no version ([`Timer`], [`Console`], [`Input`]); for any other
device, wrap the `io_Device` of a request opened with `OpenDevice` with
`from_raw`.

### Reviewed methods

A vector whose rules have been read from its Autodoc and written into its
signature is a safe method. These live in `src/curated/`, one file per
library, and replace the generated method of the same name; the generator
rejects one that names no vector of its library or sits at the wrong version
level.

Every vector of every NDK 3.2 library has been read against its Autodoc and
has one of three verdicts, and the build fails for a library or vector
without one:

- a reviewed method in `src/curated/<library>.rs`: safe, with guards for what
  must be released and checks for what the types cannot say;
- `safe` in `src/curated/<library>.review`: the generated method is a safe
  `fn`, because no argument value can do harm;
- a contract in the same table: the method stays `unsafe` and the contract is
  its `# Safety` section.

A safe method refuses what the NDK does not cover rather than pass it on; the
raw vector of the same name, in the library's module, is always there for
the caller who knows better.

```rust,no_run
use amiga_sys::Dos;
use amiga_sys::dos::{Error, OpenMode};

fn copy_start(dos: &Dos) -> Result<usize, Error> {
    let from = dos.Open(c"S:Startup-Sequence", OpenMode::Old)?;
    let to = dos.Open(c"RAM:start", OpenMode::New)?;
    let mut buffer = [0u8; 256];
    let read = dos.Read(&from, &mut buffer)?;
    dos.Write(&to, &buffer[..read])?;
    // Close reports a failed write of buffered data; `from` closes when dropped.
    dos.Close(to)?;
    Ok(read)
}
```

| Rule in the Autodoc | In the reviewed method | A program that does this does not compile |
| --- | --- | --- |
| a file must be closed, once | [`dos::File`] closes when dropped; `Close` consumes it | uses a file after closing it, or after its library is closed |
| a lock must be released, once | [`dos::Lock`](struct@dos::Lock), the same way | passes a lock where a file is wanted |
| buffer and length | a slice | reads into a buffer it may not write |
| mode constants | [`dos::OpenMode`], [`dos::Access`], [`dos::SeekFrom`], [`dos::ConsoleMode`] | passes a lock mode to `Open`, or a bare number |
| failure is zero or -1, reason in `IoErr` | `Result<_, dos::Error>` carrying the code | ignores the failure (a warning; an error under `deny(unused_must_use)`) |
| memory must be freed, once | [`exec::Allocation`] frees when dropped | uses memory after freeing it |
| a window must be closed before its screen, and its title kept | [`intuition::Window`] borrows its [`intuition::Screen`] and owns copies of its titles | closes the screen first |
| a message must be replied before the port goes | [`intuition::IntuiMessage`] replies when dropped and borrows the window | closes the window or changes its IDCMP flags while holding one |
| a tag's value has the type the tag wants | [`intuition::WindowTag`], [`intuition::ScreenTag`] | gives a tag a value of another type, or a screen tag to a window |
| GadTools gadgets must leave their window before they are freed, and their `VisualInfo` freed after them | `AddGList` moves the [`gadtools::GadgetList`] into the [`intuition::Window`], which owns it until `RemoveGList` gives it back; the list borrows its [`gadtools::VisualInfo`] | frees a list that is in a window, uses it after it was added, or frees the `VisualInfo` first |
| menus are changed only while detached, and freed after the strip is cleared | `SetMenuStrip` moves the [`gadtools::Menus`] into the [`intuition::Window`]; `ClearMenuStrip` gives them back, [`intuition::Window::menu_strip`] reads them meanwhile | changes or frees attached menus |
| a window's messages pass through GadTools while it has GadTools gadgets, and a refresh is bracketed | `GT_GetIMsg` takes the window and serves it with or without a list; `GT_BeginRefresh` borrows the window exclusively | holds a message across `RemoveGList`, `ClearMenuStrip` or `CloseWindow`, or calls anything but drawing during a refresh |
| a font is closed only after every RastPort has stopped using it | [`intuition::Window::rport`] is a guard that gives the window its own font back when dropped | closes a font a window's RastPort guard still has |
| an AppWindow is removed before its window closes, and its port outlives both | `AddAppWindowA` moves the AppWindow into the [`intuition::Window`], which removes it before it closes and borrows the [`wb::AppPort`] | deletes the port under an AppWindow, AppIcon or AppMenuItem, or uses one after its `RemoveApp...` call |
| an `AppMessage` is replied, its locks and names are Workbench's until then, and the port is looked at once more before it goes | [`wb::AppMessage`] replies when dropped and lends its [`wb::WBArg`]s; a dropped [`wb::AppPort`] replies what is left | uses an argument after the reply, or releases Workbench's lock |
| tool types of the program's own are put in for `PutDiskObject` and taken out before `FreeDiskObject` | [`icon::DiskObject::set_do_ToolTypes`] and `set_do_DefaultTool` keep their copies in the guard, which puts the icon's own back | changes the tool types while holding one of them |

They also check, when the program runs, what no type can: DOS vectors return
[`dos::Error::NOT_A_PROCESS`] or `None` when called from a plain Exec task,
`Delay(0)` and `Wait(0)` return at once, and `AllocVec(0)` is `None`.
`into_raw` takes a handle or memory out of its guard for the raw vectors.

### Workbench and icons

A program that takes dropped icons makes its port first, then the window:

```rust,no_run
use amiga_sys::intuition::WindowTag;
use amiga_sys::wb::AppPort;
use amiga_sys::{Dos, Exec, Icon, Intuition, Workbench};

fn run(exec: &Exec, dos: &Dos, intuition: &Intuition, workbench: &Workbench, icon: &Icon) -> Option<()> {
    let port = AppPort::new(exec.CreateMsgPort()?);
    let mut window = intuition.OpenWindowTagList(&[WindowTag::Title(c"Drop a project here")])?;
    // NULL from AddAppWindow: Workbench is not running. The program goes on without drops.
    let listed = workbench.AddAppWindowA(0, 0, &mut window, &port).is_some();
    exec.Wait(port.signal_mask() | amiga_sys::types::SIGBREAKF_CTRL_C);
    while let Some(message) = port.get_msg() {
        for argument in message.am_ArgList(dos) {
            // Inside the drawer the icon was dropped from, read its icon and keep its tool types.
            let Some(drawer) = argument.wa_Lock() else { continue };
            let _ = dos.CurrentDir(drawer, || {
                let Some(mut object) = icon.GetDiskObjectNew(argument.wa_Name()) else { return };
                let mut entries: Vec<std::ffi::CString> = object.do_ToolTypes().filter(|entry| !entry.to_bytes().starts_with(b"SEEN")).map(Into::into).collect();
                entries.push(c"SEEN".into());
                let entries: Vec<&core::ffi::CStr> = entries.iter().map(|entry| entry.as_c_str()).collect();
                if object.set_do_ToolTypes(&entries) {
                    let _ = icon.PutDiskObject(argument.wa_Name(), &object);
                }
            });
        }
        // Replied here, when `message` is dropped; its locks and names end with it.
    }
    // The window removes its AppWindow and closes, then the port replies what is left and is deleted.
    Some(())
}
```

`AddAppWindowA`, `AddAppIconA` and `AddAppMenuItemA` take no tags (before
workbench.library V44 the tag list must be NULL) and `AddAppIconA` no lock;
the raw vectors take both. An [`wb::AppPort`] serves Workbench alone: a port
that other messages arrive at stays an [`exec::MsgPort`] and its messages
are read through the raw vectors. A window has one AppWindow; its pointer,
for `AddAppWindowDropZoneA`, is `window.app_window()?.as_raw()`.
[`icon::DiskObject`] reads `do_Type`, `do_DefaultTool`, `do_ToolTypes`,
`do_CurrentX`, `do_CurrentY` and `do_StackSize` and sets all but `do_Type`;
the other fields are reached through `as_raw`.

The module functions that take the base as first argument and raw pointers
throughout, such as [`intuition::OpenWindowTagList`], remain for whatever
the methods rule out. The examples below use them.

The `AddGList`, `RemoveGList` and `RefreshGList` methods take GadTools lists
only. Gadgets of another making (BOOPSI objects, a program's own `Gadget`
structures) go through the module functions of the same names, with
`intuition.as_raw()` and `window.as_raw()`. A window that someone else closes,
such as a window.class object's, gets a guard from the unsafe
[`intuition::Window::borrow_raw`]; every window method then works on it.

Checks: `tools/ndkgen` tests the generator's rules; `smoke/test-ndk-typecheck.py`
compiles the programs in `typecheck/`, each of which must or must not
compile, then compiles every example in this documentation;
`stdcheck --novus-check ndk` calls the handles on a running system.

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
    if file.is_null() { return None; }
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
