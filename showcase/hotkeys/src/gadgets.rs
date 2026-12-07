//! The settings window: a GadTools list of bindings, two string gadgets and
//! a row of buttons. `gadtools.library` has no safe methods in `amiga-sys`,
//! so its calls live here, behind [`Panel`]; the window itself and its
//! messages are the SDK's safe guards.

use crate::config::{c_string, from_latin1};
use amiga_sys::intuition::{Screen, Window, WindowTag};
use amiga_sys::types as t;
use amiga_sys::{Gadtools, Intuition, Tags, intuition};
use std::ffi::{CStr, CString, c_void};
use std::ptr::{NonNull, null_mut};

/// The gadgets, by the number GadTools reports them with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u16)]
pub enum Control {
    List = 1,
    Hotkey,
    Capture,
    Action,
    Add,
    Remove,
    Test,
    Save,
    Help,
    Status,
}

const CONTROLS: [Control; 10] =
    [Control::List, Control::Hotkey, Control::Capture, Control::Action, Control::Add, Control::Remove, Control::Test, Control::Save, Control::Help, Control::Status];

/// What the user did in the window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PanelEvent {
    /// The close gadget.
    Close,
    /// A gadget was used; for the list, with the number of the line chosen.
    Used(Control, u16),
}

/// The texts of the window, which must live as long as it does.
#[derive(Clone, Copy)]
pub struct PanelText<'s> {
    pub title: &'s CStr,
    pub hotkey: &'s CStr,
    pub action: &'s CStr,
    pub capture: &'s CStr,
    pub add: &'s CStr,
    pub remove: &'s CStr,
    pub test: &'s CStr,
    pub save: &'s CStr,
    pub help: &'s CStr,
}

/// Why the window did not open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PanelError {
    NoVisualInfo,
    NoWindow,
    NoGadgets,
}

/// An Exec list of named nodes, as a listview shows it. The nodes point to
/// each other and to the header, so nothing here moves once it is built.
struct Rows {
    header: Box<t::List>,
    _nodes: Vec<t::Node>,
    _names: Vec<CString>,
}

impl Rows {
    fn new(items: &[String]) -> Self {
        let names: Vec<CString> = items.iter().map(|item| c_string(item)).collect();
        let mut header = Box::new(t::List { lh_Head: null_mut(), lh_Tail: null_mut(), lh_TailPred: null_mut(), lh_Type: 0, l_pad: 0 });
        // A list's header is two overlapping nodes: one before the first
        // node, at lh_Head, and one after the last, at lh_Tail.
        let before = (&raw mut header.lh_Head).cast::<t::Node>();
        let after = (&raw mut header.lh_Tail).cast::<t::Node>();
        let mut nodes: Vec<t::Node> =
            names.iter().map(|name| t::Node { ln_Succ: after, ln_Pred: before, ln_Type: 0, ln_Pri: 0, ln_Name: name.as_ptr().cast_mut() }).collect();
        let first = nodes.as_mut_ptr();
        for index in 1..nodes.len() {
            nodes[index - 1].ln_Succ = first.wrapping_add(index);
            nodes[index].ln_Pred = first.wrapping_add(index - 1);
        }
        header.lh_Head = if nodes.is_empty() { after } else { first };
        header.lh_TailPred = if nodes.is_empty() { before } else { first.wrapping_add(nodes.len() - 1) };
        Self { header, _nodes: nodes, _names: names }
    }

    fn as_ptr(&self) -> *const t::List {
        &raw const *self.header
    }
}

const NO_REQUESTER: Option<NonNull<t::Requester>> = None;
const INNER_WIDTH: u16 = 500;
const INNER_HEIGHT: u16 = 162;

/// The open settings window with its gadgets, closed when dropped.
pub struct Panel<'s> {
    intuition: &'s Intuition,
    gadtools: &'s Gadtools,
    window: Option<Window<'s>>,
    visual: NonNull<c_void>,
    /// The head of the gadget list, where `CreateContext` put it.
    context: Box<*mut t::Gadget>,
    /// The gadgets in the order of [`CONTROLS`]; empty until all are made.
    gadgets: Vec<NonNull<t::Gadget>>,
    /// Whether the window has the gadgets.
    attached: bool,
    _font: Box<t::TextAttr>,
    rows: Rows,
    status: CString,
}

impl<'s> Panel<'s> {
    /// Opens the window on a locked public screen, showing `items`.
    pub fn open(intuition: &'s Intuition, gadtools: &'s Gadtools, screen: &'s Screen<'_>, text: &PanelText<'s>, items: &[String]) -> Result<Self, PanelError> {
        // SAFETY: the screen is a public screen whose lock outlives this
        // value, so it is open until `drop` has freed the visual info.
        let visual = unsafe { gadtools.GetVisualInfoA(screen.as_raw(), None::<&Tags>) }.ok_or(PanelError::NoVisualInfo)?;
        // ponytail: a fixed layout in the ROM font; lay out by the screen's
        // font when someone runs this on a screen where topaz 8 is too small.
        let font = Box::new(t::TextAttr { ta_Name: c"topaz.font".as_ptr().cast_mut().cast(), ta_YSize: 8, ta_Style: 0, ta_Flags: 0 });
        let mut panel = Self {
            intuition,
            gadtools,
            window: None,
            visual,
            context: Box::new(null_mut()),
            gadgets: Vec::new(),
            attached: false,
            _font: font,
            rows: Rows::new(items),
            status: CString::default(),
        };
        let idcmp = t::IDCMP_CLOSEWINDOW | t::IDCMP_REFRESHWINDOW | t::LISTVIEWIDCMP | t::STRINGIDCMP | t::BUTTONIDCMP;
        let window = intuition
            .OpenWindowTagList(&[
                WindowTag::Screen(screen),
                WindowTag::Title(text.title),
                WindowTag::Left(60),
                WindowTag::Top(30),
                WindowTag::InnerWidth(INNER_WIDTH),
                WindowTag::InnerHeight(INNER_HEIGHT),
                WindowTag::DragBar(true),
                WindowTag::DepthGadget(true),
                WindowTag::CloseGadget(true),
                WindowTag::Activate(true),
                WindowTag::IDCMP(idcmp),
            ])
            .ok_or(PanelError::NoWindow)?;
        // SAFETY: the window is open; its border sizes do not change.
        let (left, top) = unsafe { (i16::from((*window.as_raw().as_ptr()).BorderLeft), i16::from((*window.as_raw().as_ptr()).BorderTop)) };
        panel.window = Some(window);

        // SAFETY: the pointer the context is stored through is NULL and
        // lives in a box that stays put until FreeGadgets in `drop`.
        let mut previous = unsafe { gadtools.CreateContext(&mut *panel.context) };
        let mut gadgets = Vec::new();
        let mut make = |kind: u32, control: Control, x: i16, y: i16, width: i16, height: i16, label: Option<&'s CStr>, tags: &Tags| {
            let mut new = t::NewGadget {
                ng_LeftEdge: left + x,
                ng_TopEdge: top + y,
                ng_Width: width,
                ng_Height: height,
                ng_GadgetText: label.map_or(core::ptr::null(), |label| label.as_ptr().cast()),
                ng_TextAttr: &raw const *panel._font,
                ng_GadgetID: control as u16,
                ng_Flags: if kind == t::BUTTON_KIND { t::PLACETEXT_IN } else { t::PLACETEXT_LEFT },
                ng_VisualInfo: visual.as_ptr(),
                ng_UserData: null_mut(),
            };
            // SAFETY: `previous` is the context or the gadget made before
            // (or NULL, and then the call fails). The NewGadget is valid for
            // the call; its visual info is not freed before the gadgets are;
            // its font, in a box of the panel, and its label, borrowed for
            // `'s`, both outlive the gadgets. The tags are those of the kind,
            // and what they point to (the list, the status text) is the
            // panel's and replaced only through GT_SetGadgetAttrsA.
            previous = unsafe { gadtools.CreateGadgetA(kind, previous, &mut new, tags) };
            gadgets.extend(previous);
        };
        let none = Tags::new();
        make(t::LISTVIEW_KIND, Control::List, 8, 4, 484, 76, None, &Tags::new().tag(t::GTLV_Labels, panel.rows.as_ptr()).tag(t::GTLV_ShowSelected, 0u32));
        make(t::STRING_KIND, Control::Hotkey, 72, 86, 322, 14, Some(text.hotkey), &Tags::new().tag(t::GTST_MaxChars, 127u32));
        make(t::BUTTON_KIND, Control::Capture, 400, 86, 92, 14, Some(text.capture), &none);
        make(t::STRING_KIND, Control::Action, 72, 104, 420, 14, Some(text.action), &Tags::new().tag(t::GTST_MaxChars, 255u32));
        for (index, (control, label)) in [(Control::Add, text.add), (Control::Remove, text.remove), (Control::Test, text.test), (Control::Save, text.save), (Control::Help, text.help)].into_iter().enumerate() {
            make(t::BUTTON_KIND, control, 8 + 98 * index as i16, 124, 92, 14, Some(label), &none);
        }
        make(t::TEXT_KIND, Control::Status, 8, 144, 484, 14, None, &Tags::new().tag(t::GTTX_Text, panel.status.as_ptr()).tag(t::GTTX_Border, true));
        if gadgets.len() != CONTROLS.len() {
            return Err(PanelError::NoGadgets);
        }
        panel.gadgets = gadgets;
        let window = panel.raw_window();
        // SAFETY: the window is open and the list from CreateContext is
        // complete, ends with NULL and is in no other window. The gadgets
        // stay valid until `drop` has taken them out of the window again.
        unsafe {
            intuition.AddGList(window, *panel.context, u16::MAX, -1, NO_REQUESTER);
            intuition.RefreshGList(*panel.context, window, NO_REQUESTER, -1);
            gadtools.GT_RefreshWindow(window, NO_REQUESTER);
        }
        panel.attached = true;
        Ok(panel)
    }

    fn raw_window(&self) -> Option<NonNull<t::Window>> {
        self.window.as_ref().map(Window::as_raw)
    }

    fn gadget(&self, control: Control) -> NonNull<t::Gadget> {
        self.gadgets[control as usize - 1]
    }

    /// Changes attributes of one gadget and redraws it.
    fn set(&self, control: Control, tags: &Tags) {
        // SAFETY: the gadget is one of this window's GadTools gadgets, the
        // window is open and no refresh is in progress. What the callers'
        // tags point to is copied (GTST_String) or kept by the panel
        // (GTLV_Labels, GTTX_Text) until it is replaced the same way.
        unsafe { self.gadtools.GT_SetGadgetAttrsA(self.gadget(control), self.raw_window(), NO_REQUESTER, tags) };
    }

    /// The signal that says a message arrived, as a mask for `Wait`.
    pub fn signal_mask(&self) -> u32 {
        self.window.as_ref().map_or(0, Window::signal_mask)
    }

    /// True while the window is the active one.
    pub fn is_active(&self) -> bool {
        self.window.as_ref().is_some_and(|window| window.flags() & t::WFLG_WINDOWACTIVE != 0)
    }

    /// Takes the next thing the user did from the window's port. Refreshes
    /// and the events GadTools uses itself are dealt with here.
    pub fn next_event(&mut self) -> Option<PanelEvent> {
        loop {
            let window = self.window.as_ref()?;
            let message = window.get_msg()?;
            // SAFETY: the message comes from the port of a window with
            // GadTools gadgets and is replied only when `message` is dropped,
            // after GT_PostFilterIMsg. A NULL result needs just that reply.
            let Some(filtered) = (unsafe { self.gadtools.GT_FilterIMsg(message.as_raw()) }) else { continue };
            // SAFETY: the filtered message is valid until it is given back
            // below. The address of a gadget event is one of our gadgets.
            let (class, code, control) = unsafe {
                let raw = filtered.as_ptr();
                let (class, code) = ((*raw).Class, (*raw).Code);
                let control = if class == t::IDCMP_GADGETUP { (*(*raw).IAddress.cast::<t::Gadget>()).GadgetID } else { 0 };
                // The result is `message` again, which its guard replies to.
                let _ = self.gadtools.GT_PostFilterIMsg(filtered);
                (class, code, control)
            };
            drop(message);
            match class {
                t::IDCMP_CLOSEWINDOW => return Some(PanelEvent::Close),
                // SAFETY: the open window was told to refresh; the two calls
                // are a pair with nothing in between.
                t::IDCMP_REFRESHWINDOW => unsafe {
                    self.gadtools.GT_BeginRefresh(window.as_raw());
                    self.gadtools.GT_EndRefresh(window.as_raw(), true);
                },
                t::IDCMP_GADGETUP => {
                    if let Some(&control) = CONTROLS.iter().find(|&&known| known as u16 == control) {
                        return Some(PanelEvent::Used(control, code));
                    }
                }
                _ => {}
            }
        }
    }

    /// Shows other lines in the list, with one of them selected.
    pub fn set_rows(&mut self, items: &[String], selected: Option<usize>) {
        let rows = Rows::new(items);
        // The list is taken away before it is changed: GadTools reads it
        // from Intuition's task.
        self.set(Control::List, &Tags::new().tag(t::GTLV_Labels, !0u32));
        self.set(Control::List, &Tags::new().tag(t::GTLV_Labels, rows.as_ptr()).tag(t::GTLV_Selected, selected.map_or(!0, |line| line as u32)));
        self.rows = rows;
    }

    /// What a string gadget holds.
    pub fn text(&self, control: Control) -> String {
        assert!(matches!(control, Control::Hotkey | Control::Action));
        // SAFETY: the special info of a GadTools string gadget is its
        // StringInfo, whose buffer always holds a NUL-terminated string.
        from_latin1(unsafe { CStr::from_ptr((*(*self.gadget(control).as_ptr()).SpecialInfo.cast::<t::StringInfo>()).Buffer.cast()) }.to_bytes())
    }

    /// Puts text in a string gadget.
    pub fn set_text(&self, control: Control, text: &str) {
        assert!(matches!(control, Control::Hotkey | Control::Action));
        let text = c_string(text);
        self.set(control, &Tags::new().tag(t::GTST_String, text.as_c_str()));
    }

    /// Gives a string gadget the keyboard. False if Intuition will not, as
    /// when the window is not the active one.
    pub fn activate(&self, control: Control) -> bool {
        assert!(matches!(control, Control::Hotkey | Control::Action));
        // SAFETY: the gadget is an enabled string gadget in the list of the
        // open window (or the window is NULL, which fails), in no requester.
        unsafe { self.intuition.ActivateGadget(self.gadget(control), self.raw_window(), NO_REQUESTER) }
    }

    /// Shows a line of text at the bottom of the window.
    pub fn set_status(&mut self, text: &str) {
        let text = c_string(text);
        self.set(Control::Status, &Tags::new().tag(t::GTTX_Text, text.as_ptr()));
        self.status = text;
    }

    /// Brings the window and its screen to the front and activates it.
    pub fn to_front(&self) {
        let Some(window) = &self.window else { return };
        self.intuition.WindowToFront(window);
        // SAFETY: the window is open, and so is the screen it is on.
        unsafe {
            self.intuition.ActivateWindow(window.as_raw());
            intuition::ScreenToFront(self.intuition.as_raw(), window.screen().as_ptr());
        }
    }
}

impl Drop for Panel<'_> {
    fn drop(&mut self) {
        if let Some(window) = self.window.take() {
            if self.attached {
                // SAFETY: the window is open and has the gadgets from the
                // context to the end of its list.
                unsafe { self.intuition.RemoveGList(window.as_raw(), *self.context, -1) };
            }
            drop(window);
        }
        // SAFETY: the list head is NULL or from CreateContext, the window
        // that had the gadgets is closed, and neither they nor the visual
        // info, whose screen is still locked, are used again.
        unsafe {
            self.gadtools.FreeGadgets(*self.context);
            self.gadtools.FreeVisualInfo(self.visual.as_ptr());
        }
    }
}
