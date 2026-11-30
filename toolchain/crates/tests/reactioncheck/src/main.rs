#![no_std]
#![no_main]

use amiga_reaction::{tag, Reaction};
use amiga_runtime as _;
use amiga_sys::{exec, exec_base, types as t};

#[unsafe(no_mangle)]
pub extern "C" fn main() -> i32 {
    amiga_runtime::init();
    let Some(dos) = amiga_core::Dos::startup() else { return 20; };
    dos.print(b"start\n");
    let reaction = match Reaction::open() {
        Ok(value) => value,
        Err(name) => {
            dos.print(b"missing ReAction class: ");
            dos.print(name.to_bytes());
            dos.print(b"\n");
            return 20;
        }
    };
    dos.print(b"classes opened\n");
    if dos.args().starts_with(b"gui") {
        return gui(&dos, &reaction);
    }
    let labels = [c"First", c"Second"];
    let chooser = reaction.chooser(1, &labels, 0);
    dos.print(b"chooser made\n");
    let tabs = reaction.click_tabs(2, &labels, 0);
    dos.print(b"tabs made\n");
    let radio = reaction.radio_buttons(3, &labels, 1);
    dos.print(b"radio made\n");
    let browser = reaction.list_browser(4, &labels, 0);
    dos.print(b"browser made\n");
    if chooser.is_none() || tabs.is_none() || radio.is_none() || browser.is_none() {
        dos.print(b"ReAction object creation failed\n");
        return 10;
    }
    if reaction.click_tabs(5, &labels, 2).is_some()
        || reaction.radio_buttons(6, &labels, 2).is_some()
        || reaction.list_browser(7, &labels, 2).is_some()
    {
        dos.print(b"ReAction accepted invalid selection\n");
        return 10;
    }
    let _ = reaction.get_many(tabs.as_ref().unwrap(), &[t::CLICKTAB_Current]);
    let mut tags = [tag(t::LAYOUT_RelCode, 42), tag(t::TAG_DONE, 0)];
    // SAFETY: IntuiMessage is a plain C struct; tag chain remains live through call.
    let mut message: t::IntuiMessage = unsafe { core::mem::zeroed() };
    message.Class = t::IDCMP_IDCMPUPDATE;
    message.Code = 7;
    message.IAddress = tags.as_mut_ptr().cast();
    // SAFETY: IAddress points to the live, terminated tag list above.
    if unsafe { reaction.message_code(&message) } != 42 { return 10; }
    drop(browser);
    drop(radio);
    drop(tabs);
    drop(chooser);
    dos.print(b"reactioncheck ok\n");
    0
}

fn gui(dos: &amiga_core::Dos, reaction: &Reaction) -> i32 {
    let labels = [c"First", c"Second"];
    let Some(root) = reaction.group(false) else { return 10; };
    let Some(right) = reaction.group(true) else { return 10; };
    let Some(browser) = reaction.list_browser(4, &labels, 0) else { return 10; };
    let Some(tabs) = reaction.click_tabs(1, &labels, 0) else { return 10; };
    let Some(radio) = reaction.radio_buttons(2, &labels, 0) else { return 10; };
    let Some(chooser) = reaction.chooser(3, &labels, 0) else { return 10; };
    let Some(done) = reaction.button(5, c"Done") else { return 10; };
    let browser_ptr = browser.raw();
    let tabs_ptr = tabs.raw();
    let radio_ptr = radio.raw();
    let chooser_ptr = chooser.raw();
    if !reaction.add_child_weighted(&right, tabs, 100, 0)
        || !reaction.add_child_weighted(&right, radio, 100, 0)
        || !reaction.add_child_weighted(&right, chooser, 100, 0)
        || !reaction.add_child_weighted(&right, done, 100, 0)
        || !reaction.add_child_weighted(&root, browser, 45, 100)
        || !reaction.add_child_weighted(&root, right, 100, 100)
    {
        return 10;
    }
    let tags = [
        tag(t::WA_Title, c"ReAction Rust gadget test".as_ptr() as u32),
        tag(t::WA_InnerWidth, 420),
        tag(t::WA_InnerHeight, 150),
        tag(t::WA_CloseGadget, 1),
        tag(t::WA_DragBar, 1),
        tag(t::WA_Activate, 1),
        tag(t::WA_IDCMP, t::IDCMP_CLOSEWINDOW),
        tag(t::TAG_DONE, 0),
    ];
    // SAFETY: title has static storage and the layout is owned by the new window.
    let Some(window) = (unsafe { reaction.new_window(root, &tags) }) else { return 10; };
    // SAFETY: WM_OPEN needs only its method ID.
    if unsafe { window.method(&mut [t::WM_OPEN]) } == 0 { return 10; }
    dos.print(b"reactiongui ready\n");
    let Some(signal) = reaction.get(&window, t::WINDOW_SigMask) else { return 10; };
    let mut seen = 0u8;
    let mut closing = false;
    loop {
        // SAFETY: signal mask belongs to the open window.
        let received = unsafe { exec::Wait(exec_base(), signal | t::SIGBREAKF_CTRL_C) };
        if received & t::SIGBREAKF_CTRL_C != 0 { break; }
        let mut code = 0u32;
        loop {
            // SAFETY: WM_HANDLEINPUT takes writable code storage.
            let event = unsafe { window.method(&mut [t::WM_HANDLEINPUT, (&mut code as *mut u32) as u32]) };
            if event == t::WMHI_LASTMSG { break; }
            if event & t::WMHI_CLASSMASK == t::WMHI_CLOSEWINDOW {
                closing = true;
                break;
            }
            if event & t::WMHI_CLASSMASK != t::WMHI_GADGETUP { continue; }
            let (ptr, attr, bit, line) = match event & t::WMHI_GADGETMASK {
                1 => (tabs_ptr, t::CLICKTAB_Current, 1, b"PASS tabs\n".as_slice()),
                2 => (radio_ptr, t::RADIOBUTTON_Selected, 2, b"PASS radio\n".as_slice()),
                3 => (chooser_ptr, t::CHOOSER_Selected, 4, b"PASS chooser\n".as_slice()),
                4 => (browser_ptr, t::LISTBROWSER_Selected, 8, b"PASS browser\n".as_slice()),
                5 => { closing = true; break; }
                _ => continue,
            };
            // SAFETY: gadget remains owned by the live window.
            if unsafe { reaction.get_raw(ptr, attr) } == Some(1) {
                if seen & bit == 0 { dos.print(line); }
                seen |= bit;
            }
        }
        if closing || seen == 15 { break; }
    }
    if seen == 15 {
        dos.print(b"reactiongui ok\n");
        0
    } else {
        dos.print(b"reactiongui incomplete\n");
        10
    }
}
