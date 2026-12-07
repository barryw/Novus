//! The settings window: a GadTools list of bindings, two string gadgets, a
//! row of buttons and a status line, placed by the tree in `layout` from
//! texts measured here, and placed again whenever the window is resized.
//! `gadtools.library` has no safe methods in `amiga-sys`, so its calls live
//! here, behind [`Panel`]; the window itself and its messages are the SDK's
//! safe guards.

use crate::config::{c_string, from_latin1};
pub use crate::layout::Control;
use crate::layout::{self, CONTROLS, Measured, Slot};
use amiga_layout::{Rect, Size};
use amiga_sys::graphics::RastPort;
use amiga_sys::intuition::{Screen, Window, WindowTag};
use amiga_sys::types as t;
use amiga_sys::{Gadtools, Graphics, Intuition, Tags, intuition};
use std::ffi::{CStr, CString, c_void};
use std::ptr::{NonNull, null_mut};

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
    /// The status line's fixed messages: the window is never too narrow
    /// for the longest of them.
    pub statuses: [&'s CStr; 10],
}

impl<'s> PanelText<'s> {
    /// The label GadTools writes in a button or to the left of a string gadget.
    fn label(&self, control: Control) -> Option<&'s CStr> {
        match control {
            Control::List | Control::Status => None,
            Control::Hotkey => Some(self.hotkey),
            Control::Capture => Some(self.capture),
            Control::Action => Some(self.action),
            Control::Add => Some(self.add),
            Control::Remove => Some(self.remove),
            Control::Test => Some(self.test),
            Control::Save => Some(self.save),
            Control::Help => Some(self.help),
        }
    }
}

/// Why the window did not open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PanelError {
    /// The gadgets' font is not in memory, or there is no memory to measure with.
    NoFont,
    NoVisualInfo,
    /// The screen has no room for the window at its smallest.
    TooSmall,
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
/// What a string gadget and a line of the list show whole at least.
const FIELD: &[u8] = b"ctrl alt shift f10";

/// Opens the font GadTools opens for `attr` and calls `measure` with its
/// height and with a function that gives the pixel width of a text in it.
/// `None` if the font is not in memory or there is no memory.
///
/// # Safety
/// `attr` must point to a `TextAttr` with a NUL-terminated name.
unsafe fn with_ruler<R>(graphics: &Graphics, attr: *const t::TextAttr, measure: impl FnOnce(i16, &dyn Fn(&[u8]) -> i16) -> R) -> Option<R> {
    // SAFETY: the caller's.
    let (name, size, style, flags) = unsafe { (CStr::from_ptr((*attr).ta_Name.cast()), (*attr).ta_YSize, (*attr).ta_Style, (*attr).ta_Flags) };
    let font = graphics.OpenFont(name, size, style, flags)?;
    let bitmap = graphics.InitBitMap(1, 16, 1)?;
    let port = graphics.InitRastPort(&bitmap)?;
    if !graphics.SetFont(&port, &font) {
        return None;
    }
    let line = graphics.TextExtent(&port, b"A")?.te_Height as i16;
    // A text too long to measure is wider than anything.
    Some(measure(line, &|text| graphics.TextLength(&port, text).unwrap_or(i16::MAX)))
}

/// The open settings window with its gadgets, closed when dropped.
pub struct Panel<'s> {
    intuition: &'s Intuition,
    gadtools: &'s Gadtools,
    graphics: &'s Graphics,
    window: Option<Window<'s>>,
    visual: NonNull<c_void>,
    /// The head of the gadget list, where `CreateContext` put it.
    context: Box<*mut t::Gadget>,
    /// The gadgets in the order of [`CONTROLS`]; empty until all are made.
    gadgets: Vec<NonNull<t::Gadget>>,
    /// Whether the window has the gadgets.
    attached: bool,
    /// True when the close gadget was used while the gadgets were made anew.
    closing: bool,
    text: PanelText<'s>,
    /// The font of every gadget: the screen's, or `_face`.
    font: *const t::TextAttr,
    _face: Option<Box<t::TextAttr>>,
    measured: Measured,
    /// The inner area the gadgets were last placed in.
    built: Rect,
    rows: Rows,
    selected: Option<usize>,
    /// The status line, and as much of it as its gadget is wide enough for.
    status: String,
    shown: CString,
    status_width: i16,
}

impl<'s> Panel<'s> {
    /// Opens the window on a locked public screen, showing `items`. The
    /// gadgets use the screen's font, or the font in memory named by `face`.
    pub fn open(intuition: &'s Intuition, gadtools: &'s Gadtools, graphics: &'s Graphics, screen: &'s Screen<'_>, text: &PanelText<'s>, face: Option<(&'s CStr, u16)>, items: &[String]) -> Result<Self, PanelError> {
        let face = face.map(|(name, size)| Box::new(t::TextAttr { ta_Name: name.as_ptr().cast_mut().cast(), ta_YSize: size, ta_Style: 0, ta_Flags: 0 }));
        // SAFETY: the screen is locked, so it is open and its font's
        // description stays where it is for `'s`.
        let font = face.as_ref().map_or_else(|| unsafe { (*screen.as_raw().as_ptr()).Font }.cast_const(), |face| &raw const **face);
        if font.is_null() {
            return Err(PanelError::NoFont);
        }
        // SAFETY: `font` is the screen's description of its font or the one
        // made above from a C string.
        let measured = unsafe {
            with_ruler(graphics, font, |line, width| {
                let of = |text: &CStr| width(text.to_bytes());
                Measured {
                    line,
                    hotkey_label: of(text.hotkey),
                    action_label: of(text.action),
                    capture: of(text.capture),
                    buttons: layout::BUTTONS.map(|button| text.label(button).map_or(0, of)),
                    field: width(FIELD),
                    status: text.statuses.iter().map(|status| of(status)).max().unwrap_or(0),
                }
            })
        }
        .ok_or(PanelError::NoFont)?;
        // SAFETY: the screen is a public screen whose lock outlives this
        // value, so it is open until `drop` has freed the visual info.
        let visual = unsafe { gadtools.GetVisualInfoA(screen.as_raw(), None::<&Tags>) }.ok_or(PanelError::NoVisualInfo)?;
        let mut panel = Self {
            intuition,
            gadtools,
            graphics,
            window: None,
            visual,
            context: Box::new(null_mut()),
            gadgets: Vec::new(),
            attached: false,
            closing: false,
            text: *text,
            font,
            _face: face,
            measured,
            built: Rect::default(),
            rows: Rows::new(items),
            selected: None,
            status: String::new(),
            shown: CString::default(),
            status_width: 0,
        };
        let (least, opening) = (layout::min(&measured), layout::opening(&measured));
        if least.w > 4096 || opening.h > 4096 {
            return Err(PanelError::TooSmall);
        }
        let idcmp = t::IDCMP_CLOSEWINDOW | t::IDCMP_REFRESHWINDOW | t::IDCMP_NEWSIZE | t::LISTVIEWIDCMP | t::STRINGIDCMP | t::BUTTONIDCMP;
        let window = intuition
            .OpenWindowTagList(&[
                WindowTag::Screen(screen),
                WindowTag::Title(text.title),
                WindowTag::Left(60),
                WindowTag::Top(30),
                WindowTag::InnerWidth(opening.w as u16),
                WindowTag::InnerHeight(opening.h as u16),
                WindowTag::DragBar(true),
                WindowTag::DepthGadget(true),
                WindowTag::CloseGadget(true),
                WindowTag::SizeGadget(true),
                WindowTag::SizeBBottom(true),
                WindowTag::Activate(true),
                WindowTag::IDCMP(idcmp),
            ])
            .ok_or(PanelError::NoWindow)?;
        panel.window = Some(window);
        // The borders are known only now, so the limits are set here and
        // not with WA_MinWidth and WA_MinHeight. A screen too small for the
        // window gave it less than it asked for.
        let (inner, frame) = (panel.inner(), panel.frame());
        let limited = panel.window.as_ref().is_some_and(|window| intuition.WindowLimits(window, (least.w + frame.w) as u16, (least.h + frame.h) as u16, !0, !0));
        if inner.w < least.w || inner.h < least.h || !limited {
            return Err(PanelError::TooSmall);
        }
        if !panel.build("", "") {
            return Err(PanelError::NoGadgets);
        }
        Ok(panel)
    }

    fn raw_window(&self) -> Option<NonNull<t::Window>> {
        self.window.as_ref().map(Window::as_raw)
    }

    /// The area inside the window's borders now.
    pub fn inner(&self) -> Rect {
        let Some(window) = &self.window else { return Rect::default() };
        // SAFETY: the window is open; its four border sizes are read.
        let (left, top, right, bottom) = unsafe {
            let raw = window.as_raw().as_ptr();
            (i16::from((*raw).BorderLeft), i16::from((*raw).BorderTop), i16::from((*raw).BorderRight), i16::from((*raw).BorderBottom))
        };
        Rect { x: left, y: top, w: window.width() - left - right, h: window.height() - top - bottom }
    }

    /// What the borders add to the inner area.
    fn frame(&self) -> Size {
        let inner = self.inner();
        self.window.as_ref().map_or(Size::default(), |window| Size { w: window.width() - inner.w, h: window.height() - inner.h })
    }

    /// The smallest inner area the gadgets fit in.
    pub fn min_size(&self) -> Size {
        layout::min(&self.measured)
    }

    /// The height of the gadgets' font.
    pub fn font_height(&self) -> i16 {
        self.measured.line
    }

    /// The inner area the gadgets were last placed in.
    pub fn built(&self) -> Rect {
        self.built
    }

    /// Where the tree puts every leaf in the inner area as it is now, or
    /// what is wrong with that.
    pub fn placed(&self) -> Result<Vec<(Slot, Rect)>, String> {
        layout::verify(&self.measured, self.inner())
    }

    /// Asks Intuition for another inner size, with the window at the top
    /// left of its screen, where there is most room; `next_event` then
    /// places the gadgets again.
    pub fn resize(&self, inner: Size) {
        let (Some(window), frame) = (&self.window, self.frame()) else { return };
        self.intuition.ChangeWindowBox(window, 0, 0, inner.w + frame.w, inner.h + frame.h);
    }

    /// The largest inner size the window's borders leave on the screen.
    pub fn room(&self, screen: &Screen<'_>) -> Size {
        let frame = self.frame();
        Size { w: screen.width() - frame.w, h: screen.height() - frame.h }
    }

    /// As much of the status line as fits a text display `width` wide.
    /// GadTools before V39 does not clip what such a gadget shows.
    fn fitted(&self, width: i16) -> CString {
        let mut bytes = c_string(&self.status).into_bytes();
        let room = width - layout::TEXT.w;
        // SAFETY: `font` is as checked in `open`, and stays so for `'s`.
        let fits = unsafe {
            with_ruler(self.graphics, self.font, |_, measure| {
                let mut length = bytes.len();
                while length > 0 && measure(&bytes[..length]) > room {
                    length -= 1;
                }
                length
            })
        };
        bytes.truncate(fits.unwrap_or(0));
        CString::new(bytes).unwrap_or_default()
    }

    /// Makes the gadgets for the inner area as it is now and gives them to
    /// the window. There must be none: at the start, or after `detach`.
    fn build(&mut self, hotkey: &str, action: &str) -> bool {
        let Some(window) = self.raw_window() else { return false };
        let area = self.inner();
        let rects = layout::tree(&self.measured).rects(area);
        self.status_width = layout::rect_of(&rects, Slot::Gadget(Control::Status)).map_or(0, |rect| rect.w);
        self.shown = self.fitted(self.status_width);
        let (hotkey, action) = (c_string(hotkey), c_string(action));
        // SAFETY: the pointer the context is stored through is NULL and
        // lives in a box that stays put until FreeGadgets in `detach`.
        let mut previous = unsafe { self.gadtools.CreateContext(&mut *self.context) };
        let mut gadgets = Vec::new();
        for control in CONTROLS {
            let Some(rect) = layout::rect_of(&rects, Slot::Gadget(control)) else { return false };
            let (kind, tags) = match control {
                Control::List => {
                    let tags = Tags::new().tag(t::GTLV_Labels, self.rows.as_ptr()).tag(t::GTLV_ShowSelected, 0u32);
                    // ponytail: the selected line is kept, and from V39 kept
                    // in view; how far the list was scrolled is not.
                    (t::LISTVIEW_KIND, match self.selected {
                        Some(line) => tags.tag(t::GTLV_Selected, line as u32).tag(t::GTLV_MakeVisible, line as u32),
                        None => tags,
                    })
                }
                Control::Hotkey => (t::STRING_KIND, Tags::new().tag(t::GTST_MaxChars, 127u32).tag(t::GTST_String, hotkey.as_c_str())),
                Control::Action => (t::STRING_KIND, Tags::new().tag(t::GTST_MaxChars, 255u32).tag(t::GTST_String, action.as_c_str())),
                Control::Status => (t::TEXT_KIND, Tags::new().tag(t::GTTX_Text, self.shown.as_ptr()).tag(t::GTTX_Border, true)),
                _ => (t::BUTTON_KIND, Tags::new()),
            };
            let mut new = t::NewGadget {
                ng_LeftEdge: rect.x,
                ng_TopEdge: rect.y,
                ng_Width: rect.w,
                ng_Height: rect.h,
                ng_GadgetText: self.text.label(control).map_or(core::ptr::null(), |label| label.as_ptr().cast()),
                ng_TextAttr: self.font,
                ng_GadgetID: control as u16,
                ng_Flags: if kind == t::BUTTON_KIND { t::PLACETEXT_IN } else { t::PLACETEXT_LEFT },
                ng_VisualInfo: self.visual.as_ptr(),
                ng_UserData: null_mut(),
            };
            // SAFETY: `previous` is the context or the gadget made before
            // (or NULL, and then the call fails). The NewGadget is valid for
            // the call; its visual info is not freed before the gadgets are;
            // its font, the locked screen's or in a box of the panel, and
            // its label, borrowed for `'s`, both outlive the gadgets. The
            // tags are those of the kind. The list and the status text they
            // point to are the panel's and replaced only through
            // GT_SetGadgetAttrsA; the strings are copied.
            previous = unsafe { self.gadtools.CreateGadgetA(kind, previous, &mut new, &tags) };
            gadgets.extend(previous);
        }
        if gadgets.len() != CONTROLS.len() {
            return false;
        }
        // SAFETY: the window is open and the list from CreateContext is
        // complete, ends with NULL and is in no other window. The gadgets
        // stay valid until `detach` has taken them out of the window again.
        unsafe {
            self.intuition.AddGList(window, *self.context, u16::MAX, -1, NO_REQUESTER);
            self.intuition.RefreshGList(*self.context, window, NO_REQUESTER, -1);
            self.gadtools.GT_RefreshWindow(window, NO_REQUESTER);
        }
        self.gadgets = gadgets;
        self.attached = true;
        self.built = area;
        true
    }

    /// Takes the gadgets out of the window and frees them.
    fn detach(&mut self) {
        if let (Some(window), true) = (self.raw_window(), self.attached) {
            // SAFETY: the window is open and has the gadgets from the
            // context to the end of its list.
            unsafe { self.intuition.RemoveGList(window, *self.context, -1) };
        }
        self.attached = false;
        self.gadgets.clear();
        // SAFETY: the list head is NULL or from CreateContext, no window
        // has the gadgets, and they are not used again: the pointers to
        // them are gone.
        unsafe { self.gadtools.FreeGadgets(*self.context) };
        *self.context = null_mut();
    }

    /// The window has another size: makes the gadgets again where the tree
    /// now puts them, with what they held. False without the memory for it;
    /// the window is then empty.
    fn rebuild(&mut self) -> bool {
        let kept = (self.text(Control::Hotkey), self.text(Control::Action));
        self.detach();
        if let Some(window) = &self.window {
            // What is at the port already may name a gadget that is now
            // freed, so it is answered unread; only a close is remembered.
            while let Some(message) = window.get_msg() {
                self.closing |= message.class() == t::IDCMP_CLOSEWINDOW;
            }
            let area = self.inner();
            // SAFETY: the RastPort is the open window's: it has a layer, a
            // bitmap and the font Intuition gave it, none of which goes
            // before the window does, and no pattern or area structures.
            // This is its only guard.
            let port = unsafe { RastPort::from_raw(self.graphics, window.rast_port()) };
            self.graphics.EraseRect(&port, area.x, area.y, area.right(), area.bottom());
        }
        let built = self.build(&kept.0, &kept.1);
        if let Some(window) = &self.window {
            // The old gadgets may have been drawn over a border that moved in.
            self.intuition.RefreshWindowFrame(window);
            // SAFETY: the window is open and the two calls are a pair. All
            // of it was drawn just now; this forgets the damage whose
            // refresh message was answered unread above.
            unsafe {
                self.gadtools.GT_BeginRefresh(window.as_raw());
                self.gadtools.GT_EndRefresh(window.as_raw(), true);
            }
        }
        built
    }

    fn gadget(&self, control: Control) -> Option<NonNull<t::Gadget>> {
        self.gadgets.get(control as usize - 1).copied()
    }

    /// Where a gadget is in the window, as the gadget itself says.
    pub fn gadget_box(&self, control: Control) -> Option<Rect> {
        // SAFETY: the gadget is one of this panel's and not freed.
        self.gadget(control).map(|gadget| unsafe { gadget.as_ref() }).map(|gadget| Rect { x: gadget.LeftEdge, y: gadget.TopEdge, w: gadget.Width, h: gadget.Height })
    }

    /// Changes attributes of one gadget and redraws it.
    fn set(&self, control: Control, tags: &Tags) {
        let Some(gadget) = self.gadget(control) else { return };
        // SAFETY: the gadget is one of this window's GadTools gadgets, the
        // window is open and no refresh is in progress. What the callers'
        // tags point to is copied (GTST_String) or kept by the panel
        // (GTLV_Labels, GTTX_Text) until it is replaced the same way.
        unsafe { self.gadtools.GT_SetGadgetAttrsA(gadget, self.raw_window(), NO_REQUESTER, tags) };
    }

    /// The signal that says a message arrived, as a mask for `Wait`.
    pub fn signal_mask(&self) -> u32 {
        self.window.as_ref().map_or(0, Window::signal_mask)
    }

    /// True while the window is the active one.
    pub fn is_active(&self) -> bool {
        self.window.as_ref().is_some_and(|window| window.flags() & t::WFLG_WINDOWACTIVE != 0)
    }

    /// Takes the next thing the user did from the window's port. Refreshes,
    /// resizing and the events GadTools uses itself are dealt with here.
    pub fn next_event(&mut self) -> Option<PanelEvent> {
        loop {
            if std::mem::take(&mut self.closing) {
                return Some(PanelEvent::Close);
            }
            let (class, code, control) = {
                let message = self.window.as_ref()?.get_msg()?;
                // SAFETY: the message comes from the port of a window with
                // GadTools gadgets and is replied only when `message` is dropped,
                // after GT_PostFilterIMsg. A NULL result needs just that reply.
                let Some(filtered) = (unsafe { self.gadtools.GT_FilterIMsg(message.as_raw()) }) else { continue };
                // SAFETY: the filtered message is valid until it is given back
                // below. The address of a gadget event is one of our gadgets,
                // and a live one: `rebuild` leaves no message from before it.
                unsafe {
                    let raw = filtered.as_ptr();
                    let (class, code) = ((*raw).Class, (*raw).Code);
                    let control = if class == t::IDCMP_GADGETUP { (*(*raw).IAddress.cast::<t::Gadget>()).GadgetID } else { 0 };
                    // The result is `message` again, which its guard replies to.
                    let _ = self.gadtools.GT_PostFilterIMsg(filtered);
                    (class, code, control)
                }
            };
            match class {
                t::IDCMP_CLOSEWINDOW => return Some(PanelEvent::Close),
                t::IDCMP_REFRESHWINDOW => {
                    // SAFETY: the open window was told to refresh; the two
                    // calls are a pair with nothing in between.
                    unsafe {
                        self.gadtools.GT_BeginRefresh(self.raw_window());
                        self.gadtools.GT_EndRefresh(self.raw_window(), true);
                    }
                }
                t::IDCMP_NEWSIZE => {
                    if !self.rebuild() {
                        eprintln!("hotkeys: no memory to lay the settings window out again");
                        return Some(PanelEvent::Close);
                    }
                }
                t::IDCMP_GADGETUP => {
                    if let Some(&control) = CONTROLS.iter().find(|&&known| known as u16 == control) {
                        if control == Control::List {
                            self.selected = Some(code.into());
                        }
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
        self.selected = selected;
    }

    /// The line selected in the list, as the panel was last told.
    pub fn selected(&self) -> Option<usize> {
        self.selected
    }

    /// Whether the list gadget shows the panel's lines, and the line it has
    /// selected, as the gadget itself says. `None` before V39, where a
    /// gadget cannot be asked.
    pub fn list_state(&self) -> Option<(bool, Option<usize>)> {
        let (v39, gadget) = (self.gadtools.v39()?, self.gadget(Control::List)?);
        let (mut labels, mut line) = (0u32, 0u32);
        // SAFETY: the gadget is this window's and not freed, the window is
        // open, and each tag points to a ULONG that lives through the call.
        let got = unsafe { v39.GT_GetGadgetAttrsA(gadget, self.raw_window(), NO_REQUESTER, &Tags::new().tag(t::GTLV_Labels, &mut labels).tag(t::GTLV_Selected, &mut line)) };
        (got == 2).then(|| (labels == self.rows.as_ptr() as u32, (line < 0xFFFF).then_some(line as usize)))
    }

    /// What a string gadget holds.
    pub fn text(&self, control: Control) -> String {
        assert!(matches!(control, Control::Hotkey | Control::Action));
        let Some(gadget) = self.gadget(control) else { return String::new() };
        // SAFETY: the special info of a GadTools string gadget is its
        // StringInfo, whose buffer always holds a NUL-terminated string.
        from_latin1(unsafe { CStr::from_ptr((*(*gadget.as_ptr()).SpecialInfo.cast::<t::StringInfo>()).Buffer.cast()) }.to_bytes())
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
        let Some(gadget) = self.gadget(control) else { return false };
        // SAFETY: the gadget is an enabled string gadget in the list of the
        // open window (or the window is NULL, which fails), in no requester.
        unsafe { self.intuition.ActivateGadget(gadget, self.raw_window(), NO_REQUESTER) }
    }

    /// Shows a line of text at the bottom of the window: all of it that the
    /// window is wide enough for.
    pub fn set_status(&mut self, text: &str) {
        self.status = text.to_string();
        let shown = self.fitted(self.status_width);
        self.set(Control::Status, &Tags::new().tag(t::GTTX_Text, shown.as_ptr()));
        self.shown = shown;
    }

    /// The status line as the window shows it now.
    pub fn status_shown(&self) -> String {
        from_latin1(self.shown.to_bytes())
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
        self.detach();
        self.window = None;
        // SAFETY: the gadgets made with the visual info are freed and the
        // window is closed; the screen is still locked.
        unsafe { self.gadtools.FreeVisualInfo(self.visual.as_ptr()) };
    }
}
