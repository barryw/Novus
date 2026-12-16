
# Calling the raw NDK

Use `amiga` for owned libraries, windows, files, and ReAction objects. This
crate mirrors the NDK when a higher-level wrapper does not cover a call.
Vectors live in library modules, such as [`intuition`], and are also reexported
at crate root. Generated types and constants live in [`types`]. Every vector
is `unsafe`: caller must keep the library open, respect NDK pointer lifetimes,
and dispose returned resources with the matching NDK function.

When the NDK has `devices/sana2.h` in `Include_H` or its bundled
`SANA+RoadshowTCP-IP/include` tree, [`types`] also contains SANA-II requests,
query structures, and commands. These declarations are absent when neither
header is installed.

## Library handles

Each library has a handle type, such as [`Dos`] or [`Intuition`](struct@Intuition), whose
methods are the library's vectors under their NDK names and in the NDK's
argument order. A handle is opened at a version, never older than 37
(AmigaOS 2.04), and closes the library when dropped.

```rust,no_run
use amiga_sys::intuition::WindowTag;
use amiga_sys::types as t;
use amiga_sys::{Intuition, OpenError, Tags, Utility};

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
    let utility = Utility::open(37)?;
    // SAFETY: the list ends with TAG_DONE, and the copy is freed once.
    unsafe {
        if let Some(copy) = utility.CloneTagItems(&tags) {
            utility.FreeTagItems(copy);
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
that takes no version ([`Timer`], [`Console`], [`Input`](struct@Input)); for any other
device, wrap the `io_Device` of a request opened with `OpenDevice` with
`from_raw`. Requests to a device are under "Device I/O" below.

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
| the DOS list is read only while it is locked | `LockDosList` returns a [`dos::DosListLock`]; a [`dos::DosEntry`] borrows it and gives copies of what the list holds | uses an entry after the list is unlocked |
| `AssignLock` and `AssignAdd` keep the lock only if they succeed | the [`dos::Lock`](struct@dos::Lock) moves in and comes back with the error | uses a lock an assign has taken |
| a `NotifyRequest`, its name and its port or signal stay until `EndNotify`, and every `NotifyMessage` is replied | [`dos::Notify`] owns them all and replies | uses a request after ending it, or moves it to another task |
| an `ExAll` scan keeps its lock, buffer and `ExAllControl` until it ends, and is ended if it is left | [`dos::ExAllControl`] owns them and borrows the lock; the entries borrow the scan | unlocks the directory during a scan, or keeps an entry across the next `ExAll` |
| `MatchEnd` after every `MatchFirst`, with the `AnchorPath` where it was | [`dos::AnchorPath`] | keeps `ap_Info` across `MatchNext` |
| a window must be closed before its screen, and its title kept | [`intuition::Window`] borrows its [`intuition::Screen`] and owns copies of its titles | closes the screen first |
| a message must be replied before the port goes | [`intuition::IntuiMessage`] replies when dropped and borrows the window | closes the window or changes its IDCMP flags while holding one |
| a tag's value has the type the tag wants | [`intuition::WindowTag`], [`intuition::ScreenTag`] | gives a tag a value of another type, or a screen tag to a window |
| GadTools gadgets must leave their window before they are freed, and their `VisualInfo` freed after them | `AddGList` moves the [`gadtools::GadgetList`] into the [`intuition::Window`], which owns it until `RemoveGList` gives it back; the list borrows its [`gadtools::VisualInfo`] | frees a list that is in a window, uses it after it was added, or frees the `VisualInfo` first |
| menus are changed only while detached, and freed after the strip is cleared | `SetMenuStrip` moves the [`gadtools::Menus`] into the [`intuition::Window`]; `ClearMenuStrip` gives them back, [`intuition::Window::menu_strip`] reads them meanwhile | changes or frees attached menus |
| a window's messages pass through GadTools while it has GadTools gadgets, and a refresh is bracketed | `GT_GetIMsg` takes the window and serves it with or without a list; `GT_BeginRefresh` borrows the window exclusively | holds a message across `RemoveGList`, `ClearMenuStrip` or `CloseWindow`, or calls anything but drawing during a refresh |
| an I/O request is the device's from `SendIO` until `WaitIO`, its reply port must outlive it, and the device is closed before it is deleted | `CreateIORequest` moves the [`exec::MsgPort`] into the [`exec::IORequest`]; `OpenDevice` turns that into an [`exec::DeviceRequest`], which aborts and waits for a command in progress before it closes | starts a request that is not open, uses one after `CloseDevice`, deletes or reads the port under a request, writes a request's fields |
| a device command and its fields fit the device and the unit | [`exec::Unit`] names device, unit and request type, and has the commands as values: [`timer::Unit`], [`timer::Command`] | opens `timer.device` with an `IOStdReq`, or gives `DoIO` a bare command number |
| a commodity object is deleted once, with or after what it is attached to, and what it points to (port, events, signal, expression) outlives it | [`commodities::CxObj`] and [`commodities::Broker`] own their object, everything attached and what those point to; `AttachCxObj` moves the object into its head and returns a [`commodities::Attached`] handle that the owner checks | uses an object after attaching or deleting it, deletes it twice, attaches a broker, sends to a port that is no broker's |
| a commodity message is replied, before its port goes | [`commodities::CxMsg`] replies when dropped and borrows the broker | deletes the broker while holding a message, or reads its event after the reply |
| an ARexx message and each argument string is freed once, and not while it is on its way | [`rexxsyslib::RexxMsg`] owns its argument strings; [`rexxsyslib::Port::PutMsg`] takes it and [`rexxsyslib::Arrived::Reply`] gives it back | touches a message that was sent, or an argument string that was put in one |
| an ARexx command is replied, once, before the port goes; a result string only if `RXFF_RESULT` asks for it | [`rexxsyslib::Command`] replies when dropped or by `reply`, and borrows its [`rexxsyslib::Port`], which waits for its own messages and drains the rest when dropped | reads a command after replying, or removes the port while holding one |
| a BOOPSI object is disposed of once, by its owner | [`intuition::Object`] disposes when dropped; a tag that gives an object to another (`LAYOUT_AddChild`, `WINDOW_Layout`, ...) takes it by value | disposes of a child its parent owns, uses it after giving it away, or forgets it |
| a tag is for one class and has one type of value | [`intuition::ObjectTag`], [`intuition::Attr`], [`intuition::Method`] | gives a tag a value of another type (a tag of another class is refused when the program runs) |
| a window.class window is closed by its object | [`intuition::Object::WM_OPEN`] lends the [`intuition::Window`] | keeps the window past `WM_CLOSE`, `WM_ICONIFY` or the object's disposal |
| a label list is detached before it is changed or freed | the gadget's [`intuition::Object`] owns the list; `take_labels` detaches it and gives it back | changes or frees a list a gadget shows |
| `BuildEasyRequestArgs` may return 0 or 1 for a window | [`intuition::SysRequest`] holds the window or the answer | passes 0 or 1 to `SysReqHandler`, or uses a requester after `FreeSysRequest` |
| a font is closed only after every RastPort has stopped using it | [`intuition::Window::rport`] is a guard that gives the window its own font back when dropped; [`intuition::Window::set_font`] moves a font into the window, which closes it after itself | closes a font a window's RastPort guard still has, or uses a font the window took |
| a public screen's display belongs to other programs | [`intuition::Screen::rport`] and [`intuition::Screen::bitmap`] of a locked public screen only read; the drawing methods refuse them when the program runs; [`intuition::Screen::color_map`] lends the colour map for `GetRGB32`, `FindColor` and `ObtainPen` | closes or unlocks the screen while holding any of them |
| a colour table names only registers the colour map has, and ends with a terminator | [`intuition::ScreenTag::Colors`] and [`intuition::ScreenTag::Colors32`] take slices, check them against the depth and build the table | gives 32-bit colours where `ColorSpec`s are wanted, or a table that is gone before the screen opens |
| a clipboard is closed after the IFF context that uses it, by the task that opened it, and nothing else does I/O on it meanwhile | `InitIFFasClip` moves the [`iffparse::ClipboardHandle`] into the [`iffparse::Handle`], whose drop runs `CloseIFF`, `CloseClipboard`, `FreeIFF` | uses or closes a clipboard a handle has, gives it to two handles, or sends it to another task |
| a requester's tags stay in effect, with the strings and the window they point to | [`asl::FileTag`], [`asl::FontTag`], [`asl::ScreenModeTag`]; the [`asl::Request`] keeps copies of the texts, and a window must be given again in each request | gives a tag of one kind of requester among those of another, a raw `TagItem`, or closes the window a tag holds |
| a requester's results are valid until the next request or the free | the `fr_`, `fo_` and `sm_` methods of [`asl::Request`] borrow it | keeps a file name across the next `AslRequest` or past `FreeAslRequest` |
| an AppWindow is removed before its window closes, and its port outlives both | `AddAppWindowA` moves the AppWindow into the [`intuition::Window`], which removes it before it closes and borrows the [`wb::AppPort`] | deletes the port under an AppWindow, AppIcon or AppMenuItem, or uses one after its `RemoveApp...` call |
| an `AppMessage` is replied, its locks and names are Workbench's until then, and the port is looked at once more before it goes | [`wb::AppMessage`] replies when dropped and lends its [`wb::WBArg`]s; a dropped [`wb::AppPort`] replies what is left | uses an argument after the reply, or releases Workbench's lock |
| a window's pointer sprite is chip memory that lasts until `ClearPointer`, the next `SetPointer` or `CloseWindow`; a screen's `SA_Font` is in memory | [`Intuition::SetPointer`] copies the image into chip memory the [`intuition::Window`] frees after it; [`intuition::ScreenTag::Topaz8`] and `Topaz9` name the ROM font | frees or changes the sprite while the window shows it, or names a disk font Intuition cannot load |
| `pr_WindowPtr` names an open window, or -1, while DOS may put up a requester | [`dos::requesters_on`] borrows the window and [`dos::without_requesters`] sets -1, each for one call, and both put the old value back, also when the program ends inside the call | closes the window while DOS may still use it for a requester |
| tool types of the program's own are put in for `PutDiskObject` and taken out before `FreeDiskObject` | [`icon::DiskObject::set_do_ToolTypes`] and `set_do_DefaultTool` keep their copies in the guard, which puts the icon's own back | changes the tool types while holding one of them |

They also check, when the program runs, what no type can: DOS vectors return
[`dos::Error::NOT_A_PROCESS`] or `None` when called from a plain Exec task,
`Delay(0)` and `Wait(0)` return at once, and `AllocVec(0)` is `None`.
`into_raw` takes a handle or memory out of its guard for the raw vectors.

The safe methods also work around defects in the libraries themselves, such
as Kickstart 3.1's `IEEESPMul`, which crashes on a machine without FPU, or
`EndNotify`, which crashes on 3.2 after a failed `StartNotify`. Each is listed,
with what was observed and what the method does instead, in
`toolchain/OS_DEFECTS.md`. The raw vectors keep the defects.

### Workbench and icons

A program that takes dropped icons makes its port first, then the window:

```rust,no_run
use amiga_sys::intuition::WindowTag;
use amiga_sys::wb::AppPort;
use amiga_sys::{Dos, Exec, Icon, Intuition, Workbench};

fn run(exec: &Exec, dos: &Dos, intuition: &Intuition, workbench: &Workbench, icon: &Icon) -> Option<()> {
    let port = AppPort::new(exec.CreateMsgPort()?)?;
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

### Device I/O

`CreateMsgPort`, `CreateIORequest`, `OpenDevice`, then `DoIO` or `SendIO`,
`CheckIO`, `WaitIO` and `AbortIO`, then `CloseDevice`, `DeleteIORequest` and
`DeleteMsgPort`: the steps are those of C, and each value owns the one
before. The request owns its reply port, and the open request owns the
request, so one field of a struct holds all three and dropping it undoes
them in order.

```rust,no_run
use amiga_sys::exec::DeviceRequest;
use amiga_sys::timer::{Command, Unit};
use amiga_sys::types as t;
use amiga_sys::Exec;

/// Signals every `micros` microseconds.
struct Ticker<'a> {
    exec: &'a Exec,
    request: DeviceRequest<'a, Unit>,
    micros: u32,
}

impl<'a> Ticker<'a> {
    fn open(exec: &'a Exec, micros: u32) -> Option<Ticker<'a>> {
        let request = exec.CreateIORequest(exec.CreateMsgPort()?)?;
        let mut ticker = Ticker { exec, request: exec.OpenDevice(Unit::VBlank, request).ok()?, micros };
        ticker.start();
        Some(ticker)
    }

    fn start(&mut self) {
        let time = t::timeval { tv_secs: self.micros / 1_000_000, tv_micro: self.micros % 1_000_000 };
        self.exec.SendIO(&mut self.request, Command::AddRequest(time));
    }

    /// Waits for the timer or one of `others`; true when it was the timer.
    fn wait(&mut self, others: u32) -> bool {
        self.exec.Wait(self.request.signal_mask() | others);
        let ticked = self.exec.CheckIO(&self.request) && self.exec.WaitIO(&mut self.request) == Some(0);
        if ticked {
            self.start();
        }
        ticked
    }
}
```

What the open request checks when the program runs: a command is refused
(`DoIO` gives `None`, `SendIO` false) while the request is in progress and
when the unit does not take it with these values; `CheckIO` is false,
`WaitIO` is `None` and `AbortIO` does nothing for a request that is not in
progress; [`exec::DeviceRequest::read`] is `None` while it is. A request
dropped or closed in progress is aborted and waited for first, so the
device never holds a request that has been freed.

A command is a value of the unit's [`exec::Unit::Command`], written into the
request by the unit: only commands that name no memory outside the request
and harm no other program are values. `timer.device` has `TR_ADDREQUEST`
and `TR_GETSYSTIME` on all five units; `TR_SETSYSTIME`, the commands of
every other device, and several requests on one reply port go through the
module functions with [`exec::DeviceRequest::as_raw`], or through an
`unsafe impl` of [`exec::Unit`] for the device. The device's vectors are
reached through the open request: [`exec::DeviceRequest::device`] for the
timer.

The `AddGList`, `RemoveGList` and `RefreshGList` methods take GadTools lists
only. Gadgets of another making (a program's own `Gadget` structures, BOOPSI
gadgets outside a layout) go through the module functions of the same names,
with `intuition.as_raw()` and `window.as_raw()`. A window that someone else
closes gets a guard from the unsafe [`intuition::Window::borrow_raw`]; every
window method then works on it. A window.class object does this itself.
### BOOPSI objects and ReAction

[`Intuition::NewObjectA`] makes an object of a [`intuition::Class`]: a class
of Intuition's own by name ([`intuition::Class::public`]), or a ReAction class
from the `..._GetClass` method of its library handle, which the object keeps
borrowed. The tags are [`intuition::ObjectTag`] values named as in the NDK
headers. An object given to another moves into it; keep its
[`intuition::Handle`] to set and read its attributes through the object at
the top, which checks that the handle is one of its own. Texts are copied,
so a tag list can be built from strings that do not outlive the call.

```rust,no_run
use amiga_sys::intuition::{Attr, Method, ObjectTag, WindowTag};
use amiga_sys::types as t;

fn pick() -> Result<Option<u32>, Box<dyn core::error::Error>> {
    let exec = amiga_sys::Exec::open(39)?;
    let intuition = amiga_sys::Intuition::open(39)?;
    let (windows, layouts, choosers) = (amiga_sys::Window::open(44)?, amiga_sys::Layout::open(44)?, amiga_sys::Chooser::open(44)?);
    let mut labels = choosers.NewList().ok_or("no list")?;
    for text in [c"Coffee", c"Tea"] {
        labels.AddTail(choosers.AllocChooserNodeA(text).ok_or("no node")?).map_err(|_| "not added")?;
    }
    let chooser = intuition.NewObjectA(choosers.CHOOSER_GetClass().ok_or("no class")?, [
        ObjectTag::GA_ID(1), ObjectTag::GA_RelVerify(true), ObjectTag::CHOOSER_PopUp(true), ObjectTag::CHOOSER_Labels(labels),
    ]).ok_or("no chooser")?;
    let choice = chooser.handle();
    let group = intuition.NewObjectA(layouts.LAYOUT_GetClass().ok_or("no class")?, [ObjectTag::LAYOUT_AddChild(chooser)]).ok_or("no group")?;
    let mut window = intuition.NewObjectA(windows.WINDOW_GetClass().ok_or("no class")?, [
        ObjectTag::WA(WindowTag::Title(c"Drink")), ObjectTag::WA(WindowTag::CloseGadget(true)), ObjectTag::WA(WindowTag::DragBar(true)),
        ObjectTag::WA(WindowTag::IDCMP(t::IDCMP_CLOSEWINDOW | t::IDCMP_GADGETUP)), ObjectTag::WINDOW_Layout(group),
    ]).ok_or("no window object")?;
    let top = window.handle();
    window.WM_OPEN().ok_or("no window")?;
    let picked = 'events: loop {
        exec.Wait(intuition.GetAttr(Attr::WINDOW_SigMask, &window, top).ok_or("no signals")?);
        while let Some((result, _code)) = window.WM_HANDLEINPUT() {
            match result & t::WMHI_CLASSMASK {
                t::WMHI_CLOSEWINDOW => break 'events None,
                t::WMHI_GADGETUP => break 'events intuition.GetAttr(Attr::CHOOSER_Selected, &window, choice),
                _ => {}
            }
        }
    };
    window.DoMethodA(top, Method::WM_CLOSE);
    // Dropping `window` disposes of the group, the chooser and its labels.
    Ok(picked)
}
```

What the typed calls refuse when the program runs, returning `None` with
nothing sent to the object: a tag or method of another class than the
object's; a handle that is not one of the object's; a tag that is only for
`NewObjectA`, or for a closed window, at another time; a row, choice, tab,
page or column the gadget does not have; a number or text too long for the
gadget's buffer; more than 48 tags. [`intuition::ObjectTag::raw`] is the way
past the typed tags, [`intuition::Object::as_raw`] and the module functions
the way past the methods.

The window of a window.class object is lent as `&Window`: the menu calls go
through [`intuition::Object::SetMenuStrip`], and what would change the
window's port or gadget list (`ModifyIDCMP`, `AddGList`) cannot be called.
`WINDOW_AppPort` takes the message port by value; wait for its signal too.
The NDK 3.2 headers mark `LM_ADDCHILD` and the other `LM_` methods as
AmigaOS 4 only and have no `WM_UNICONIFY`: add a child with the `LAYOUT_AddChild` tag through
`SetGadgetAttrsA` (layout.gadget 47), and bring an iconified window back
with `WM_OPEN`.

[`Intuition::BuildEasyRequestArgs`] shows a requester that
[`Intuition::SysReqHandler`] is asked about while the program goes on; like
`EasyRequestArgs` it takes finished text, with `%` written `%%`.


A C macro or amiga.lib function that is no vector of its library cannot be
a method of the handle, so it is a module function that takes the handle
first, under its C name: [`commodities::CxFilter`], [`commodities::CxSender`],
[`commodities::CxTranslate`], [`commodities::CxSignal`],
[`commodities::InvertString`], [`commodities::FreeIEvents`]. A custom
commodity object runs its function in the input handler's task, which no
signature can vouch for: [`commodities::CxCustom`] is `unsafe`. `ParseIX`
answers 0 for a description that names no key (`"alt ,"`); the method
returns [`commodities::IxError::NoKey`] for it. `IsRexxMsg` is true only for
a message an ARexx program sent, not for every `RexxMsg`:
[`rexxsyslib::Port::GetMsg`] goes by the message's length instead.

### The DOS list, notification and `ExAll`

```rust,no_run
use amiga_sys::Dos;
use amiga_sys::dos::{Access, Error, ExAllControl, ExAllType, NotifyBy};
use amiga_sys::types::{LDF_READ, LDF_VOLUMES};

fn volumes_and_files(dos: &Dos) -> Result<usize, Error> {
    // Names are copied out while the list is locked. Nothing that waits for a
    // handler (Lock, Info, NameFromLock, a requester) may be called until it
    // is unlocked: the handler may be waiting for the list.
    let mut names = [[0u8; 32]; 16];
    let mut count = 0;
    if let Some(list) = dos.LockDosList(LDF_VOLUMES | LDF_READ) {
        for volume in list.entries(LDF_VOLUMES).filter(|volume| volume.task().is_some()).take(16) {
            volume.name(&mut names[count]);
            count += 1;
        }
    }
    // Told by a signal when RAM: changes, until `notify` is dropped.
    let notify = dos.StartNotify(c"RAM:", NotifyBy::Signal, 0, 0)?;
    let _mask = notify.signal_mask();
    // A directory read many entries to a packet.
    let directory = dos.Lock(c"RAM:", Access::Read)?;
    let mut control = ExAllControl::new(dos, &directory, 4096, ExAllType::Type, None)?;
    let mut files = 0;
    while let Some(entries) = dos.ExAll(&mut control)? {
        files += entries.filter(|entry| entry.entry_type().is_some_and(|kind| kind < 0)).count();
    }
    Ok(files + count)
}
```

What these refuse when the program runs, each with an AmigaDOS error:

- An assign call (`AssignLock`, `AssignLate`, `AssignPath`, `AssignAdd`,
  `RemAssignList`) while the program holds a [`dos::DosListLock`]:
  `ERROR_OBJECT_IN_USE`. It would wait for its own lock, or free an entry
  that is being read. An assign's name is 1 to 30 bytes without a colon.
- `StartNotify` for a name on a device that is not a filing system (`CON:`,
  `NIL:`, a device that does not exist): `ERROR_ACTION_NOT_KNOWN`, the error
  of a filing system without notification. Always be ready for it: the
  Autodoc says not to depend on notification.
- [`dos::ExAllControl::new`] with `dos.library` V40 to V46 (AmigaOS 3.1 to
  3.9): `ERROR_ACTION_NOT_KNOWN`. The Autodoc of `ExAll` reports that the
  V40 filing system can crash from it on a disk error, mended only by a
  SetPatch a program cannot ask for. Read the directory with `Examine` and
  `ExNext` instead, which every version does. Also refused: a buffer under
  512 bytes, and a lock that is not on a directory.
- `ExAllType::Owner` is `ERROR_BAD_NUMBER` from V37 and from any filing
  system that keeps no owner: scan again with `ExAllType::Comment`.

Leaving a scan early is `ExAllEnd` from V47. V37 has none, and that of V39
damages the list of free memory on Kickstart 3.0 when the filing system
cannot end a scan: there the guard reads the directory to its end. A handler without `ExAll` is read by DOS
itself with `Examine` and `ExNext`, with the same results.

[`dos::Notify`] makes its own message port or signal: one request, one
signal bit. A program that must watch more objects than it has signal bits
(16) shares a port between requests with the raw `StartNotify`.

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

### The clipboard

iffparse.library reads and writes clipboard.device through a
`ClipboardHandle`. `OpenClipboard` returns a guard for one, and
`InitIFFasClip` moves it into an IFF handle, which from then on is used
exactly as one on a file. What was written reaches the clipboard at
`CloseIFF`, or when the handle is dropped. Text is a `FORM FTXT` with one
`CHRS` chunk; a picture is the `FORM ILBM` a file would hold.

```rust,no_run
use amiga_sys::Iffparse;
use amiga_sys::iffparse::{Control, Error, Mode};
use amiga_sys::types::PRIMARY_CLIP;

const FORM: u32 = u32::from_be_bytes(*b"FORM");
const FTXT: u32 = u32::from_be_bytes(*b"FTXT");
const CHRS: u32 = u32::from_be_bytes(*b"CHRS");

/// Edit > Copy.
fn copy(iffparse: &Iffparse, text: &[u8]) -> Result<(), Error> {
    // `None` without clipboard.device and before iffparse.library V39.
    let clipboard = iffparse.OpenClipboard(PRIMARY_CLIP as u8).ok_or(Error::NOHOOK)?;
    let mut iff = iffparse.AllocIFF().ok_or(Error::NOMEM)?;
    iffparse.InitIFFasClip(&mut iff, clipboard)?;
    iffparse.OpenIFF(&mut iff, Mode::Write)?;
    iffparse.PushChunk(&mut iff, FTXT, FORM, None)?;
    iffparse.PushChunk(&mut iff, 0, CHRS, None)?;
    iffparse.WriteChunkBytes(&iff, text)?;
    iffparse.PopChunk(&mut iff)?;
    iffparse.PopChunk(&mut iff)
    // Dropped here: CloseIFF posts the clip, CloseClipboard, FreeIFF.
}

/// Edit > Paste: the first `CHRS` chunk of the clip, if it is text.
fn paste(iffparse: &Iffparse, text: &mut [u8]) -> Result<usize, Error> {
    let clipboard = iffparse.OpenClipboard(PRIMARY_CLIP as u8).ok_or(Error::NOHOOK)?;
    let mut iff = iffparse.AllocIFF().ok_or(Error::NOMEM)?;
    iffparse.InitIFFasClip(&mut iff, clipboard)?;
    iffparse.OpenIFF(&mut iff, Mode::Read)?;
    iffparse.StopChunk(&mut iff, FTXT, CHRS)?;
    iffparse.ParseIFF(&mut iff, Control::Scan)?;
    iffparse.ReadChunkBytes(&iff, text)
}
```

The device is loaded from `DEVS:`; `OpenClipboard` is `None` where it is
missing. The unit is a `u8`. A handle keeps its clipboard until it is dropped
or given another stream; [`iffparse::Handle::clipboard`] lends it for raw
clipboard.device I/O.

### ASL requesters
`AslRequest` takes the guard `AllocAslRequest` returned and a slice of typed
tags: [`asl::FileTag`], [`asl::FontTag`] or [`asl::ScreenModeTag`], whose
constructors are the `ASLFR_`, `ASLFO_` and `ASLSM_` tags. It returns
`Ok(true)` when the user chose, and the choice is then read with the methods
named after the requester's fields.

```rust,no_run
use amiga_sys::asl::{FileTag, Refused, RequestType};
use amiga_sys::intuition::Window;
use amiga_sys::Asl;
use std::ffi::CString;

fn save_as(asl: &Asl, window: &Window<'_>) -> Result<Option<(CString, CString)>, Refused> {
    let Some(mut request) = asl.AllocAslRequest(RequestType::File) else { return Ok(None) };
    if !asl.AslRequest(&mut request, &[
        FileTag::Window(window), FileTag::SleepWindow(true), FileTag::TitleText(c"Save as"),
        FileTag::InitialDrawer(c"RAM:"), FileTag::DoSaveMode(true),
    ])? {
        return Ok(None);
    }
    let drawer = request.fr_Drawer().unwrap_or(c"").to_owned();
    Ok(request.fr_File().map(|file| (drawer, file.to_owned())))
}
```

With `FileTag::DoMultiSelect(true)` the files are `request.fr_ArgList()`:
each has a `wa_Name` and, through `wa_Lock(&dos)`, a lock of the program's
own on its directory.

What the method does that the raw vector leaves to the caller:

- Texts are copied, and the copies live until the requester is freed, since
  a requester keeps what its tags pointed to. A requester used again and
  again with new texts grows by each until then.
- A window is borrowed for the call. Because the requester still points to
  it afterwards, a later request on the same requester must give a window
  again, or is refused with [`asl::Refused::WindowNotGiven`].
- A parent window that is simple refresh, or has no IDCMP port to share,
  gets `PrivateIDCMP`; `SleepWindow` is passed on only with a window.
- A tag the open asl.library is too old for is left out. Version 37 has no
  boolean tags: `DoSaveMode`, `DoMultiSelect`, `DoPatterns`, `DrawersOnly`,
  `FilterDrawers`, `PrivateIDCMP` and the font requester's `Do...` tags and
  `FixedWidthOnly` are given to it as the bits of `ASLFR_Flags1`,
  `ASLFR_Flags2` and `ASLFO_Flags`. It has no screen mode requester.
- Sizes that are not 1 to 32767, a font height of zero and a sample text
  over 80 characters are refused with [`asl::Refused::BadValue`].

Hooks, callbacks, parsed patterns, fonts, locales, screens, the sort tags and
`AbortAslRequest` are for the raw vectors, with `request.as_raw()`. The
requester cannot be shown without a user: no tag makes it answer itself.


### Text, fonts and a screen's pixels

Text is measured on a RastPort that has no bitmap: `InitRastPort(None)`,
then `SetFont`, as in C. Such a RastPort measures (`TextLength`,
`TextExtent`, `TextFit`) and refuses to draw. A font from
`diskfont.library` becomes a font the graphics methods take with
[`diskfont::Font::into_text_font`]. The system's default font and the font
of a screen's RastPort are read as a [`graphics::FontAttr`], a name and
size copied while no other task runs, to open with `OpenFont`; the name
needs no buffer.

```rust,no_run
use amiga_sys::graphics::FontAttr;
use amiga_sys::intuition::{ScreenTag, WindowTag};
use amiga_sys::{Graphics, Intuition};

fn show(intuition: &Intuition, gfx: &Graphics) -> Option<()> {
    // How wide is the text in the system's default font? No bitmap is needed to know.
    let attr = FontAttr::default_font(gfx)?;
    let font = gfx.OpenFont(attr.ta_Name(), attr.ta_YSize, attr.ta_Style, attr.ta_Flags)?;
    let wide = {
        let ruler = gfx.InitRastPort(None)?;
        gfx.SetFont(&ruler, &font);
        gfx.TextLength(&ruler, b"Hello")?
    };
    // A screen with its own palette, and a window that keeps the font.
    let colours = [[0u32; 3], [!0, !0, !0], [!0, 0, 0], [0, 0, !0]];
    let screen = intuition.OpenScreenTagList(&[ScreenTag::Depth(2), ScreenTag::Colors32(&colours), ScreenTag::Pens(&[1, 0, 1, 1, 1, 3, 1, 0, 2])]).ok()?;
    let mut window = intuition.OpenWindowTagList(&[
        WindowTag::Screen(&screen), WindowTag::InnerWidth(wide as u16 + 20), WindowTag::InnerHeight(40),
        WindowTag::MaxWidth(WindowTag::NO_LIMIT), WindowTag::MaxHeight(WindowTag::NO_LIMIT),
    ])?;
    window.set_font(font);
    let rp = window.rport(gfx);
    gfx.Move(&rp, 20, 30);
    gfx.Text(&rp, b"Hello");
    // What the screen shows, title bar included, through a RastPort of the program's own.
    let pixels = screen.rport(gfx)?;
    let _pen = gfx.ReadPixel(&pixels, 0, 0)?;
    Some(())
}
```

[`intuition::Screen::rport`] is not the screen's own RastPort, which
Intuition draws through, but one of the guard's on the same bitmap, without
a layer. What it reads is what the bitmap holds at that moment: the Autodocs
ask for `LockLayerInfo` only around operations on the screen's layers, and
a lock that keeps windows from moving meanwhile stops Intuition for
everyone, so it stays with the raw layers.library vectors.

Whether the user is typing in a GadTools string gadget
([`gadtools::Gadget::is_active`]) is a reading of a flag Intuition changes
from its own task: it is out of date as soon as it is read, and nothing
unsafe may depend on it. The texts a gadget shows are copied out with
[`gadtools::Gadget::string_into`] and [`gadtools::Gadget::label`], a menu
item's label and pen read with [`gadtools::MenuItem::text`] and
[`gadtools::MenuItem::text_pen`].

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

The functions of `alib`, `debug` and `ddebug` are `amiga.lib`, `debug.lib`
and `ddebug.lib` written anew in this crate, in Rust where the C stack ABI
allows and in assembly where registers or C varargs need it. Each is also
exported under its C name, so C built with clang links against them. They
open the libraries they need rather than use a program's global bases. Where
NDK 3.2R4's library and its Autodoc differ, the function follows the Autodoc
and its page says so.
