
# ReAction window lifecycle

[`Reaction::open`] reports the first missing class library. A bare Kickstart
boot without an AmigaOS installation may not provide ReAction classes.
Create children, add them to a layout group, then transfer that layout into
the window. [`Reaction::add_child`] and [`Reaction::new_window`] consume their
children. The window disposes its entire adopted tree on drop; the `Reaction`
context must outlive it.

For a window that fits the current Workbench display, call
[`Reaction::lock_public_screen`]. Read width and height from the guard and
pass its pointer through `WA_PubScreen`. Drop the window before the guard;
the guard unlocks the screen on drop. For example:

```rust,no_run
use amiga_core::reaction::{tag, Reaction};
use amiga_sys::types as t;

fn fitted_window() -> Option<()> {
    let reaction = Reaction::open().ok()?;
    let screen = reaction.lock_public_screen()?;
    let layout = reaction.group(true)?;
    let tags = [
        tag(t::WA_PubScreen, screen.as_ptr() as u32),
        tag(t::WA_InnerWidth, screen.width().saturating_sub(24).min(648)),
        tag(t::WA_InnerHeight, if screen.height() >= 400 { 256 } else if screen.height() >= 256 { 196 } else { 160 }),
        tag(t::WA_SizeGadget, 1),
        tag(t::TAG_DONE, 0),
    ];
    // SAFETY: screen remains locked until window is disposed.
    let window = unsafe { reaction.new_window(layout, &tags) }?;
    drop(window);
    drop(screen);
    Some(())
}
```

## Example: button and close gadget

```rust,no_run
use amiga_core::reaction::{tag, Reaction};
use amiga_sys::{exec, exec_base, types as t};

fn run() -> Option<()> {
    let reaction = Reaction::open().ok()?;
    let layout = reaction.group(true)?;
    let button = reaction.button(1, c"Close")?;
    if !reaction.add_child(&layout, button) { return None; }

    let tags = [
        tag(t::WA_Title, c"ReAction example".as_ptr() as u32),
        tag(t::WA_InnerWidth, 240),
        tag(t::WA_InnerHeight, 100),
        tag(t::WA_CloseGadget, 1),
        tag(t::WA_DragBar, 1),
        tag(t::WA_IDCMP, t::IDCMP_CLOSEWINDOW),
        tag(t::TAG_DONE, 0),
    ];
    // SAFETY: title has static storage; the window adopts layout.
    let window = unsafe { reaction.new_window(layout, &tags) }?;
    // SAFETY: WM_OPEN requires only its method ID.
    if unsafe { window.method(&mut [t::WM_OPEN]) } == 0 { return None; }
    let signal = reaction.get(&window, t::WINDOW_SigMask)?;

    'events: loop {
        // SAFETY: signal belongs to this open window.
        let received = unsafe { exec::Wait(exec_base(), signal | t::SIGBREAKF_CTRL_C) };
        if received & t::SIGBREAKF_CTRL_C != 0 { break; }
        let mut code = 0u32;
        loop {
            // SAFETY: WM_HANDLEINPUT writes through this live code pointer.
            let event = unsafe {
                window.method(&mut [t::WM_HANDLEINPUT, (&mut code as *mut u32) as u32])
            };
            if event == t::WMHI_LASTMSG { break; }
            if event & t::WMHI_CLASSMASK == t::WMHI_CLOSEWINDOW ||
                (event & t::WMHI_CLASSMASK == t::WMHI_GADGETUP &&
                 event & t::WMHI_GADGETMASK == 1) { break 'events; }
        }
    }
    Some(())
}

fn main() { let _ = run(); }
```

Keep raw gadget pointers only while the adopting window remains alive.
[`Reaction::chooser`], [`Reaction::click_tabs`], [`Reaction::radio_buttons`],
and [`Reaction::list_browser`] copy labels or own class nodes until disposal.
Use [`Reaction::get`] for supported attributes and `get_raw` only when caller
can prove pointer still belongs to a live object. The workspace's
`reactioncheck` program exercises all four gadgets on FS-UAE and Miggy1200.

## Build forms and keep gadget state

`button`, `string`, `checkbox`, and `text` need static `CStr` text
because ReAction may retain those pointers. Choice helpers copy their
labels into the owned object. A group takes children through `add_child` or
`field`; the latter also creates a native layout label. Both consume the
child, so save `raw()` before adoption only when later raw gadget access is
needed. That pointer becomes invalid when its parent window is disposed.

```rust,no_run
use amiga_core::reaction::Reaction;

fn form() -> Option<()> {
    let reaction = Reaction::open().ok()?;
    let group = reaction.group(true)?;
    let name = reaction.string(10, 64, c"")?;
    let name_ptr = name.raw();
    reaction.field(&group, name, c"Name")?;
    let choice = reaction.chooser(11, &[c"One", c"Two"], 0)?;
    reaction.field(&group, choice, c"Mode")?;
    reaction.add_child(&group, reaction.button(12, c"Save")?).then_some(())?;
    // name_ptr is usable only while group (or its adopting window) lives.
    let _ = name_ptr;
    Some(())
}
```

Each gadget's `GA_ID` becomes its release ID in `WMHI_GADGETUP`. Query an
unadopted object with [`Reaction::get`]. After adoption, a saved raw pointer
requires unsafe [`Reaction::get_raw`] and proof that its owning window is still
live. `Reaction::get_many` keeps per-attribute `None` values: an unsupported
attribute differs from a supported attribute whose value is zero.

## Switch application sections

[`Flow`] works without AmigaOS. Implement [`Sections`] to keep page creation,
leaving, and cleanup together. A pending close takes priority over a section
change; a busy section returns [`Step::Wait`] and keeps the request queued.
If `enter` fails, `Flow` calls `cleanup` and retries the old section.

```rust,no_run
use amiga_core::reaction::{Flow, Sections, Step};

struct Pages;
impl Sections for Pages {
    fn ready(&self, _: usize) -> bool { true }
    fn leave(&mut self, _: usize, _: Option<usize>) -> bool { true }
    fn enter(&mut self, _: usize) -> bool { true }
    fn cleanup(&mut self, _: usize) {}
}

let mut pages = Pages;
let mut flow = Flow::start(0, 2, &mut pages).unwrap();
flow.request_section(1);
assert_eq!(flow.step(&mut pages), Step::Changed);
assert_eq!(flow.active(), Some(1));
flow.request_close();
assert_eq!(flow.step(&mut pages), Step::Closed);
```

`Reaction::new_object` and `new_window` are unsafe because arbitrary NDK tags
can carry retained pointers. Typed constructors keep their text and node
storage alive; use those when they cover the gadget you need.
