//! GadTools windows behind a safe interface: a [`Form`] is a window with a
//! gadget list, an optional menu strip and an optional AppWindow, all freed
//! in the right order when it is dropped. `amiga-sys` has no safe GadTools
//! methods, so every `unsafe` block of the user interface is in this file.

use crate::layout::Rect;
use crate::text::{latin1, request_text, to_cstring};
use amiga_sys::exec::MsgPort;
use amiga_sys::intuition::{EasyStruct, Screen, Window, WindowTag};
use amiga_sys::types as t;
use amiga_sys::{Gadtools, Intuition, Tags, Workbench};
use std::collections::VecDeque;
use std::ffi::{CStr, CString};
use std::marker::PhantomData;
use std::ptr::NonNull;

/// GadTools' drawing information for one screen, freed when dropped.
pub struct Visual<'a> {
    gadtools: &'a Gadtools,
    info: NonNull<core::ffi::c_void>,
    _screen: PhantomData<&'a Screen<'a>>,
}

impl<'a> Visual<'a> {
    pub fn new(gadtools: &'a Gadtools, screen: &'a Screen<'a>) -> Option<Visual<'a>> {
        // SAFETY: the screen guard keeps the screen open or locked for 'a,
        // which outlives this value; no tags.
        let info = unsafe { gadtools.GetVisualInfoA(screen.as_raw(), None) }?;
        Some(Visual { gadtools, info, _screen: PhantomData })
    }
}

impl Drop for Visual<'_> {
    fn drop(&mut self) {
        // SAFETY: GetVisualInfoA returned it, it is freed once, and every
        // Form made with it borrows it and so is gone already.
        unsafe { self.gadtools.FreeVisualInfo(self.info.as_ptr()) };
    }
}

pub enum Kind {
    /// With `keyed`, a `_` in the label underlines the next character.
    Button { keyed: bool },
    /// A read-only line of text in a recessed box.
    Text,
    /// A string gadget holding up to this many characters.
    Entry(u16),
    List,
}

pub struct Gadget {
    pub id: u16,
    pub kind: Kind,
    pub rect: Rect,
    /// A button's label (`_` before its key) or the first text shown.
    pub text: String,
}

pub struct MenuSpec {
    pub title: &'static CStr,
    /// Label and command key; an empty key for none.
    pub items: &'static [(&'static CStr, &'static CStr)],
}

pub struct Spec<'t> {
    pub title: &'t CStr,
    pub left: i16,
    pub top: i16,
    pub width: i16,
    pub height: i16,
    pub gadgets: Vec<Gadget>,
    pub menus: &'static [MenuSpec],
}

/// Something the user did in a [`Form`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    Close,
    /// A button was pressed, a string entered, or line `code` of a list clicked at `time`.
    Gadget { id: u16, code: u16, time: (u32, u32) },
    Menu { menu: usize, item: usize },
    Key(u8),
}

/// The exec list a listview shows. The nodes point into `names` and to each
/// other; none of the vectors grows once the list is linked.
struct Labels {
    list: Box<t::List>,
    _nodes: Vec<t::Node>,
    _names: Vec<CString>,
}

impl Labels {
    fn new(rows: &[String]) -> Labels {
        let names: Vec<CString> = rows.iter().map(|row| to_cstring(row)).collect();
        let mut list = Box::new(t::List { lh_Head: core::ptr::null_mut(), lh_Tail: core::ptr::null_mut(), lh_TailPred: core::ptr::null_mut(), lh_Type: 0, l_pad: 0 });
        let head = (&raw mut list.lh_Head).cast::<t::Node>();
        let tail = (&raw mut list.lh_Tail).cast::<t::Node>();
        let mut nodes: Vec<t::Node> = names.iter().map(|name| t::Node { ln_Succ: tail, ln_Pred: head, ln_Type: 0, ln_Pri: 0, ln_Name: name.as_ptr().cast_mut().cast() }).collect();
        let first = nodes.as_mut_ptr();
        for index in 0..nodes.len() {
            // Addresses inside the vector, which is not moved again.
            if index > 0 {
                nodes[index].ln_Pred = first.wrapping_add(index - 1);
            }
            if index + 1 < nodes.len() {
                nodes[index].ln_Succ = first.wrapping_add(index + 1);
            }
        }
        list.lh_Head = if nodes.is_empty() { tail } else { first };
        list.lh_TailPred = if nodes.is_empty() { head } else { first.wrapping_add(nodes.len() - 1) };
        Labels { list, _nodes: nodes, _names: names }
    }
}

/// A window on a public screen with GadTools gadgets.
pub struct Form<'a> {
    intuition: &'a Intuition,
    gadtools: &'a Gadtools,
    window: Option<Window<'a>>,
    /// Where `CreateContext` keeps the head of the gadget list.
    context: Box<*mut t::Gadget>,
    gadgets: Vec<(u16, NonNull<t::Gadget>)>,
    menu: Option<NonNull<t::Menu>>,
    app: Option<(&'a Workbench, NonNull<t::AppWindow>)>,
    /// Strings and lists the gadgets point to.
    labels: Vec<CString>,
    texts: Vec<(u16, CString)>,
    lists: Vec<(u16, Labels)>,
    _font: Box<t::TextAttr>,
    _menus: Vec<t::NewMenu>,
    pending: VecDeque<Event>,
}

const IDCMP: u32 = t::IDCMP_CLOSEWINDOW | t::IDCMP_REFRESHWINDOW | t::IDCMP_MENUPICK | t::IDCMP_VANILLAKEY | t::BUTTONIDCMP | t::STRINGIDCMP | t::LISTVIEWIDCMP;

impl<'a> Form<'a> {
    /// Opens the window on `screen` and puts the gadgets and menus in it.
    /// `None` if any part cannot be made; what was made is released.
    pub fn open(intuition: &'a Intuition, gadtools: &'a Gadtools, screen: &'a Screen<'a>, visual: &'a Visual<'a>, spec: Spec<'_>) -> Option<Form<'a>> {
        let window = intuition.OpenWindowTagList(&[
            WindowTag::Screen(screen),
            WindowTag::Title(spec.title),
            WindowTag::Left(spec.left),
            WindowTag::Top(spec.top),
            WindowTag::InnerWidth(spec.width.max(1) as u16),
            WindowTag::InnerHeight(spec.height.max(1) as u16),
            WindowTag::IDCMP(IDCMP),
            WindowTag::DragBar(true),
            WindowTag::DepthGadget(true),
            WindowTag::CloseGadget(true),
            WindowTag::Activate(true),
            WindowTag::SmartRefresh(true),
        ])?;
        let font = Box::new(t::TextAttr { ta_Name: c"topaz.font".as_ptr().cast_mut().cast(), ta_YSize: 8, ta_Style: 0, ta_Flags: t::FPF_ROMFONT as u8 });
        let mut form = Form {
            intuition,
            gadtools,
            window: Some(window),
            context: Box::new(core::ptr::null_mut()),
            gadgets: Vec::new(),
            menu: None,
            app: None,
            labels: Vec::new(),
            texts: Vec::new(),
            lists: Vec::new(),
            _font: font,
            _menus: Vec::new(),
            pending: VecDeque::new(),
        };
        let raw = form.window().as_raw().as_ptr();
        // SAFETY: the window is open; its border sizes are read.
        let (left, top) = unsafe { (i16::from((*raw).BorderLeft), i16::from((*raw).BorderTop)) };
        // SAFETY: `context` is a boxed NULL pointer that stays in place until
        // FreeGadgets in `drop`.
        let mut previous = unsafe { gadtools.CreateContext(&mut *form.context) }?;
        for gadget in &spec.gadgets {
            let text = to_cstring(&gadget.text);
            let labelled = matches!(gadget.kind, Kind::Button { .. });
            let mut new = t::NewGadget {
                ng_LeftEdge: left + gadget.rect.x,
                ng_TopEdge: top + gadget.rect.y,
                ng_Width: gadget.rect.w,
                ng_Height: gadget.rect.h,
                ng_GadgetText: if labelled { text.as_ptr().cast() } else { core::ptr::null() },
                ng_TextAttr: &*form._font,
                ng_GadgetID: gadget.id,
                ng_Flags: if labelled { t::PLACETEXT_IN } else { 0 },
                ng_VisualInfo: visual.info.as_ptr(),
                ng_UserData: core::ptr::null_mut(),
            };
            let empty = Labels::new(&[]);
            let (kind, tags) = match gadget.kind {
                Kind::Button { keyed } => (t::BUTTON_KIND, if keyed { Tags::new().tag(t::GT_Underscore, u32::from(b'_')) } else { Tags::new() }),
                Kind::Text => (t::TEXT_KIND, Tags::new().tag(t::GTTX_Text, &*text).tag(t::GTTX_Border, true)),
                Kind::Entry(max) => (t::STRING_KIND, Tags::new().tag(t::GTST_String, &*text).tag(t::GTST_MaxChars, max)),
                Kind::List => (t::LISTVIEW_KIND, Tags::new().tag(t::GTLV_Labels, &*empty.list)),
            };
            // SAFETY: `previous` is the context or the gadget made just
            // before; the NewGadget has a VisualInfo borrowed for 'a and a
            // TextAttr the form owns; the label, text and list the tags point
            // to are moved into the form below and live as long as the gadget.
            previous = unsafe { gadtools.CreateGadgetA(kind, previous, &mut new, &tags) }?;
            form.gadgets.push((gadget.id, previous));
            match gadget.kind {
                Kind::Text => form.texts.push((gadget.id, text)),
                Kind::List => form.lists.push((gadget.id, empty)),
                _ => form.labels.push(text),
            }
        }
        // SAFETY: the window is open; the list is a complete GadTools list in
        // no other window, and stays valid until the window has closed.
        unsafe {
            intuition.AddGList(raw, *form.context, u16::MAX, -1, None::<NonNull<t::Requester>>);
            intuition.RefreshGList(*form.context, raw, None::<NonNull<t::Requester>>, -1);
            gadtools.GT_RefreshWindow(raw, None::<NonNull<t::Requester>>);
        }
        if !spec.menus.is_empty() {
            form.add_menus(spec.menus, visual)?;
        }
        Some(form)
    }

    fn add_menus(&mut self, menus: &'static [MenuSpec], visual: &Visual<'_>) -> Option<()> {
        let entry = |kind: u32, label: &CStr, key: &CStr| t::NewMenu {
            nm_Type: kind as u8,
            nm_Label: label.as_ptr().cast(),
            nm_CommKey: if key.is_empty() { core::ptr::null() } else { key.as_ptr().cast() },
            nm_Flags: 0,
            nm_MutualExclude: 0,
            nm_UserData: core::ptr::null_mut(),
        };
        for menu in menus {
            self._menus.push(entry(t::NM_TITLE, menu.title, c""));
            self._menus.extend(menu.items.iter().map(|item| entry(t::NM_ITEM, item.0, item.1)));
        }
        self._menus.push(t::NewMenu { nm_Label: core::ptr::null(), ..entry(t::NM_END, c"", c"") });
        let window = self.window().as_raw();
        // SAFETY: the array ends with NM_END and its strings are static; the
        // menus are laid out before they are attached, attached to the open
        // window, and cleared and freed in `drop`.
        unsafe {
            let menu = self.gadtools.CreateMenusA(self._menus.as_ptr(), None::<NonNull<t::TagItem>>)?;
            self.menu = Some(menu);
            (self.gadtools.LayoutMenusA(menu, visual.info.as_ptr(), None) && self.intuition.SetMenuStrip(window, menu)).then_some(())
        }
    }

    /// Makes the window an AppWindow: icons dropped on it arrive at `port`
    /// as AppMessages. False if Workbench is not running.
    pub fn add_app_window(&mut self, workbench: &'a Workbench, port: &'a MsgPort<'a>) -> bool {
        // SAFETY: the window is open until `drop`, which removes the
        // AppWindow first; the port is borrowed for as long as the form
        // lives; no tags.
        self.app = unsafe { workbench.AddAppWindowA(0, 0, self.window().as_raw(), port.as_raw(), None) }.map(|app| (workbench, app));
        self.app.is_some()
    }

    /// Stops Workbench sending AppMessages; `drop` does it too.
    pub fn remove_app_window(&mut self) {
        if let Some((workbench, app)) = self.app.take() {
            // SAFETY: AddAppWindowA returned it and it is removed once,
            // while the window is still open.
            unsafe { workbench.RemoveAppWindow(app) };
        }
    }

    pub fn window(&self) -> &Window<'a> {
        self.window.as_ref().expect("a form has its window until it is dropped")
    }

    /// The signal that says an event may be waiting.
    pub fn signal_mask(&self) -> u32 {
        self.window().signal_mask()
    }

    fn gadget(&self, id: u16) -> Option<NonNull<t::Gadget>> {
        self.gadgets.iter().find(|gadget| gadget.0 == id).map(|gadget| gadget.1)
    }

    /// Changes one attribute of a gadget and redraws it.
    fn set(&self, gadget: NonNull<t::Gadget>, tags: &Tags<'_>) {
        // SAFETY: the gadget is one of this form's, in its open window; the
        // callers keep what the tags point to for as long as the gadget uses
        // it; this is not called while refreshing.
        unsafe { self.gadtools.GT_SetGadgetAttrsA(gadget, self.window().as_raw(), None::<NonNull<t::Requester>>, tags) };
    }

    /// Shows `text` in a text gadget.
    pub fn set_text(&mut self, id: u16, text: &str) {
        let (Some(gadget), Some(slot)) = (self.gadget(id), self.texts.iter().position(|entry| entry.0 == id)) else { return };
        let text = to_cstring(text);
        self.set(gadget, &Tags::new().tag(t::GTTX_Text, &*text));
        // The gadget points to the new text now; the old one can go.
        self.texts[slot].1 = text;
    }

    /// Puts `text` into a string gadget, which copies it.
    pub fn set_string(&self, id: u16, text: &str) {
        if let Some(gadget) = self.gadget(id) {
            self.set(gadget, &Tags::new().tag(t::GTST_String, &*to_cstring(text)));
        }
    }

    /// What a string gadget holds.
    pub fn string(&self, id: u16) -> String {
        let Some(gadget) = self.gadget(id) else { return String::new() };
        // SAFETY: the gadget is alive; if it is a string gadget its
        // SpecialInfo is a StringInfo with a NUL-terminated buffer (the
        // Autodoc's way to read one before V39).
        unsafe {
            let info = gadget.as_ref().SpecialInfo.cast::<t::StringInfo>();
            if gadget.as_ref().GadgetType & t::GTYP_GTYPEMASK as u16 != t::GTYP_STRGADGET as u16 || info.is_null() {
                return String::new();
            }
            latin1(CStr::from_ptr((*info).Buffer.cast()).to_bytes())
        }
    }

    /// Replaces the rows of a listview. With `keep_place` the list stays
    /// scrolled where it was (GadTools V39; V37 cannot tell where that is).
    pub fn set_list(&mut self, id: u16, rows: &[String], keep_place: bool) {
        let (Some(gadget), Some(slot)) = (self.gadget(id), self.lists.iter().position(|entry| entry.0 == id)) else { return };
        let mut top = 0u32;
        if let Some(v39) = self.gadtools.v39().filter(|_| keep_place) {
            // SAFETY: the gadget is this form's listview in its open window,
            // and the tag's value is a writable ULONG.
            unsafe { v39.GT_GetGadgetAttrsA(gadget, self.window().as_raw(), None::<NonNull<t::Requester>>, &Tags::new().tag(t::GTLV_Top, &mut top)) };
        }
        // Detached first: GadTools may be reading the old list.
        self.set(gadget, &Tags::new().tag(t::GTLV_Labels, !0u32));
        let labels = Labels::new(rows);
        self.set(gadget, &Tags::new().tag(t::GTLV_Labels, &*labels.list).tag(t::GTLV_Top, top));
        self.lists[slot].1 = labels;
    }

    /// The next event, if one is waiting. Never waits.
    pub fn poll(&mut self) -> Option<Event> {
        loop {
            if let Some(event) = self.pending.pop_front() {
                return Some(event);
            }
            let window = self.window().as_raw();
            let port = self.window().user_port()?;
            // SAFETY: the port is the UserPort of this open GadTools window.
            // The message is read, then given back with GT_ReplyIMsg and not
            // used again. A gadget in IAddress is one of this form's; the
            // menu strip is this form's. Refreshing is begun and ended here
            // with nothing in between.
            unsafe {
                let message = self.gadtools.GT_GetIMsg(port)?;
                let (class, code, address, time) = {
                    let m = message.as_ref();
                    (m.Class, m.Code, m.IAddress, (m.Seconds, m.Micros))
                };
                match class {
                    t::IDCMP_CLOSEWINDOW => self.pending.push_back(Event::Close),
                    t::IDCMP_VANILLAKEY => self.pending.push_back(Event::Key(code as u8)),
                    t::IDCMP_GADGETUP if !address.is_null() => {
                        self.pending.push_back(Event::Gadget { id: (*address.cast::<t::Gadget>()).GadgetID, code, time });
                    }
                    t::IDCMP_MENUPICK => {
                        let mut number = code;
                        while let (true, Some(strip)) = (u32::from(number) != t::MENUNULL, self.menu) {
                            self.pending.push_back(Event::Menu { menu: usize::from(number & 0x1F), item: usize::from(number >> 5 & 0x3F) });
                            let Some(item) = self.intuition.ItemAddress(strip, number) else { break };
                            number = item.as_ref().NextSelect;
                        }
                    }
                    _ => {}
                }
                self.gadtools.GT_ReplyIMsg(message);
                if class == t::IDCMP_REFRESHWINDOW {
                    self.gadtools.GT_BeginRefresh(window);
                    self.gadtools.GT_EndRefresh(window, true);
                }
            }
        }
    }
}

impl Drop for Form<'_> {
    fn drop(&mut self) {
        self.remove_app_window();
        // SAFETY: each thing was made by `open` and is
        // released once, in the order the Autodocs ask for: the AppWindow and
        // the menu strip leave the window, the window closes, and only then
        // are the gadgets and menus freed.
        unsafe {
            if let (Some(window), Some(_)) = (&self.window, self.menu) {
                self.intuition.ClearMenuStrip(window.as_raw());
            }
            drop(self.window.take());
            self.gadtools.FreeGadgets(*self.context);
            if let Some(menu) = self.menu.take() {
                self.gadtools.FreeMenus(menu);
            }
        }
    }
}

/// Shows a requester and returns the number of the gadget chosen: 1, 2, ...
/// from the left and 0 for the rightmost. With `scripted` the requester is
/// built and shown, handled once without waiting, and that answer returned:
/// the unattended test's stand-in for the user.
pub fn request(intuition: &Intuition, parent: Option<&Window<'_>>, title: &CStr, message: &str, gadgets: &CStr, scripted: Option<i32>) -> i32 {
    let text = to_cstring(&request_text(message));
    let Some(answer) = scripted else {
        return intuition.EasyRequestArgs(parent, &EasyStruct { title: Some(title), text: &text, gadgets }, None).unwrap_or(0);
    };
    let easy = t::EasyStruct {
        es_StructSize: size_of::<t::EasyStruct>() as u32,
        es_Flags: 0,
        es_Title: title.as_ptr().cast(),
        es_TextFormat: text.as_ptr().cast(),
        es_GadgetFormat: gadgets.as_ptr().cast(),
    };
    // SAFETY: the parent is NULL or an open window that outlives the
    // requester; the EasyStruct and its strings live until FreeSysRequest;
    // the formats take no arguments (`request_text` doubles every `%`, the
    // gadget texts are literals without one). SysReqHandler and
    // FreeSysRequest take whatever BuildEasyRequestArgs returned, also the
    // values 0 and 1 that mean no window opened.
    unsafe {
        let parent = parent.map(|window| window.as_raw());
        let requester = intuition.BuildEasyRequestArgs(parent, &easy, 0, core::ptr::null());
        intuition.SysReqHandler(requester, None::<NonNull<u32>>, false);
        intuition.FreeSysRequest(requester);
    }
    answer
}
