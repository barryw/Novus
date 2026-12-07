//! GadTools windows through the safe methods of `amiga-sys`, shaped the way
//! C does it: a window, a gadget list made for the size it has, the list
//! added to the window, and messages taken with `GT_GetIMsg`. The guards of
//! `amiga-sys` borrow one another (the list borrows the `VisualInfo`, the
//! gadgets in the window borrow the window and the list), so a [`View`]
//! lives in the scope that made its list and cannot outlive it. What a
//! window shows is kept in a [`Panel`], which outlives the gadgets: when the
//! window gets a new size the view is dropped, the list freed, and another
//! list made from the same panel.

use crate::layout::{self, Measure};
use crate::text::{fit, latin1, request_text, to_cstring};
use amiga_layout::{Node, Rect, Size};
use amiga_sys::gadtools::{Gadget as Made, GadgetList, GadgetTag, GetTag, Kind as GtKind, NewGadget, VisualInfo};
use amiga_sys::graphics::{BitMap, RastPort, TextFont};
use amiga_sys::intuition::{EasyStruct, Screen, TextAttr, Window, WindowGadgets, WindowTag};
use amiga_sys::types as t;
use amiga_sys::{Gadtools, Graphics, Intuition};
use std::collections::VecDeque;
use std::ffi::{CStr, CString};
use std::ptr::NonNull;

/// An open font, and what names it to GadTools.
struct Face<'a> {
    font: TextFont<'a>,
    name: CString,
    size: u16,
    style: u8,
    flags: u8,
}

impl<'a> Face<'a> {
    fn open(gfx: &'a Graphics, name: CString, size: u16, style: u8, flags: u8) -> Option<Face<'a>> {
        let font = gfx.OpenFont(&name, size, style, flags)?;
        Some(Face { font, name, size, style, flags })
    }

    /// The font stays open as long as this value, so `OpenFont` finds it.
    fn attr(&self) -> TextAttr<'_> {
        TextAttr { ta_Name: &self.name, ta_YSize: self.size, ta_Style: self.style, ta_Flags: self.flags }
    }
}

/// The fonts the gadgets of a screen are drawn with: the screen's font for
/// buttons, text lines and string gadgets, and for the lists, whose rows are
/// columns of characters, the fixed-width font the screen gives its windows.
pub struct Faces<'a> {
    gfx: &'a Graphics,
    text: Face<'a>,
    list: Face<'a>,
}

impl<'a> Faces<'a> {
    pub fn open(gfx: &'a Graphics, screen: &Screen<'_>) -> Option<Faces<'a>> {
        type Described = Option<(CString, u16, u8, u8)>;
        let text: Described = screen.font().map(|attr| (attr.ta_Name.to_owned(), attr.ta_YSize, attr.ta_Style, attr.ta_Flags));
        // L1 gap: `Screen::font` is the screen's `TextAttr`; the font of its
        // RastPort, which its windows start with, has no accessor.
        // SAFETY: the screen is locked or open, so its RastPort is valid. The
        // font of that RastPort is NULL or a font the screen keeps open, whose
        // name is NULL or a NUL-terminated string. All of it is copied before
        // this returns.
        let list: Described = unsafe {
            let font = screen.rast_port().as_ref().Font.as_ref().filter(|font| !font.tf_Message.mn_Node.ln_Name.is_null() && u32::from(font.tf_Flags) & t::FPF_PROPORTIONAL == 0);
            font.map(|font| (CStr::from_ptr(font.tf_Message.mn_Node.ln_Name.cast()).to_owned(), font.tf_YSize, font.tf_Style, font.tf_Flags & !(t::FPF_REMOVED as u8)))
        };
        // The ROM font is always there, and has a fixed width.
        let open = |described: Described| described.and_then(|(name, size, style, flags)| Face::open(gfx, name, size, style, flags)).or_else(|| Face::open(gfx, c"topaz.font".to_owned(), 8, 0, t::FPF_ROMFONT as u8));
        Some(Faces { gfx, text: open(text)?, list: open(list)? })
    }
}

/// Measures text in the fonts of [`Faces`], for the layout.
pub struct Fonts<'a> {
    gfx: &'a Graphics,
    /// A RastPort that is never drawn into: it holds the text font for `TextLength`.
    text: RastPort<'a>,
    height: i16,
    cell: Size,
}

impl<'a> Fonts<'a> {
    /// `bitmap` is any bitmap: the RastPort needs one.
    pub fn new(faces: &'a Faces<'a>, bitmap: &'a BitMap<'a>) -> Option<Fonts<'a>> {
        let gfx = faces.gfx;
        let port = |face: &'a Face<'a>| gfx.InitRastPort(bitmap).filter(|port| gfx.SetFont(port, &face.font));
        let (text, list) = (port(&faces.text)?, port(&faces.list)?);
        let cell = Size { w: gfx.TextLength(&list, b"0")?, h: gfx.FontExtent(&faces.list.font).te_Height as i16 };
        Some(Fonts { gfx, text, height: gfx.FontExtent(&faces.text.font).te_Height as i16, cell })
    }
}

impl Measure for Fonts<'_> {
    fn width(&self, text: &str) -> i16 {
        // A text too long to measure is too long for any gadget.
        self.gfx.TextLength(&self.text, to_cstring(text).as_bytes()).unwrap_or(i16::MAX)
    }

    fn height(&self) -> i16 {
        self.height
    }

    fn cell(&self) -> Size {
        self.cell
    }
}

/// What every window of the program is made with: the libraries, the
/// screen and its drawing information, and the fonts.
#[derive(Clone, Copy)]
pub struct Env<'a> {
    pub intuition: &'a Intuition,
    pub gadtools: &'a Gadtools,
    pub screen: &'a Screen<'a>,
    pub visual: &'a VisualInfo<'a>,
    pub faces: &'a Faces<'a>,
    pub fonts: &'a dyn Measure,
}

pub enum Kind {
    /// With `keyed`, a `_` in the label underlines the next character.
    /// Without, the label is cut to the width the layout gives the button.
    Button { keyed: bool },
    /// A read-only line of text in a recessed box.
    Text,
    /// A string gadget holding up to this many characters, 255 at most.
    Entry(u16),
    List,
}

/// A gadget to make; the leaf of the layout tree with its `id` places it.
pub struct Gadget {
    pub id: u16,
    pub kind: Kind,
    /// A button's label (`_` before its key) or the first text shown.
    pub text: String,
}

/// The window to open for a [`Panel`].
pub struct Spec<'t> {
    pub title: &'t CStr,
    pub left: i16,
    pub top: i16,
    /// The size a window that can be resized opens with, borders included;
    /// `None` for a window fixed at the smallest size its layout fits in.
    pub size: Option<Size>,
    /// True for a window that gets a menu strip.
    pub menus: bool,
}

/// Something the user did in a window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    Close,
    /// A button was pressed, a string entered, or line `code` of a list clicked at `time`.
    Gadget { id: u16, code: u16, time: (u32, u32) },
    /// The menu number of the first item picked; its `NextSelect` names the next.
    Menu(u16),
    Key(u8),
    /// The window has a new size: the gadgets must be made again.
    Resized,
}

/// One gadget of a panel: what it is and what it shows.
struct Item {
    id: u16,
    kind: Kind,
    /// A button's label as it was given.
    label: String,
    /// A button's label as shown, a text gadget's text, or what a string
    /// gadget held when its view was dropped.
    text: CString,
    /// A list's rows, and its first visible row when its view was dropped.
    rows: Vec<CString>,
    top: u16,
    /// Where the layout put it and the box GadTools gave it, once made.
    rect: Option<(Rect, Rect)>,
}

/// The gadgets of a window and what they show, kept while GadTools gadget
/// lists for them come and go.
pub struct Panel {
    items: Vec<Item>,
    tree: Node<u16>,
    /// The inner area the gadgets were last placed in.
    placed: Rect,
    /// How often the gadgets were made.
    builds: u32,
    pending: VecDeque<Event>,
}

impl Panel {
    /// `tree` says where the gadgets go inside the window's borders.
    pub fn new(gadgets: Vec<Gadget>, tree: Node<u16>) -> Panel {
        let item = |gadget: Gadget| Item { id: gadget.id, kind: gadget.kind, text: to_cstring(&gadget.text), label: gadget.text, rows: Vec::new(), top: 0, rect: None };
        Panel { items: gadgets.into_iter().map(item).collect(), tree, placed: Rect::default(), builds: 0, pending: VecDeque::new() }
    }

    /// The smallest inner area the layout fits in.
    pub fn min(&self) -> Size {
        self.tree.min()
    }

    pub fn builds(&self) -> u32 {
        self.builds
    }
}

const IDCMP: u32 =
    t::IDCMP_CLOSEWINDOW | t::IDCMP_REFRESHWINDOW | t::IDCMP_NEWSIZE | t::IDCMP_MENUPICK | t::IDCMP_VANILLAKEY | t::BUTTONIDCMP | t::STRINGIDCMP | t::LISTVIEWIDCMP;

/// A window's area inside its borders, in the window's coordinates.
pub fn inner(window: &Window<'_>) -> Rect {
    Rect { x: i16::from(window.border_left()), y: i16::from(window.border_top()), w: window.inner_width(), h: window.inner_height() }
}

/// Opens a window on the screen for a layout whose smallest inner area is
/// `min`. Says why if it cannot be opened or the screen has no room.
pub fn open<'a>(env: Env<'a>, spec: &Spec<'_>, min: Size) -> Result<Window<'a>, String> {
    let mut tags = vec![
        WindowTag::Screen(env.screen),
        WindowTag::Title(spec.title),
        WindowTag::Left(spec.left),
        WindowTag::Top(spec.top),
        WindowTag::IDCMP(IDCMP),
        WindowTag::DragBar(true),
        WindowTag::DepthGadget(true),
        WindowTag::CloseGadget(true),
        WindowTag::Activate(true),
        WindowTag::SmartRefresh(true),
    ];
    if spec.menus {
        tags.push(WindowTag::NewLookMenus(true));
    }
    match spec.size {
        // The size gadget goes into the bottom border: the right one
        // would take 14 pixels more of the width, which the panes need.
        Some(size) => tags.extend([
            WindowTag::Width(size.w.max(1) as u16),
            WindowTag::Height(size.h.max(1) as u16),
            WindowTag::SizeGadget(true),
            WindowTag::SizeBBottom(true),
            WindowTag::MaxWidth(!0),
            WindowTag::MaxHeight(!0),
        ]),
        None => tags.extend([WindowTag::InnerWidth(min.w.max(1) as u16), WindowTag::InnerHeight(min.h.max(1) as u16)]),
    }
    let window = env.intuition.OpenWindowTagList(&tags).ok_or("the window cannot be opened")?;
    // Intuition may have opened the window smaller to fit the screen.
    let area = inner(&window);
    if area.w < min.w || area.h < min.h {
        return Err(format!("the window needs {} by {} pixels inside its borders and the screen has room for {} by {}", min.w, min.h, area.w, area.h));
    }
    if spec.size.is_some() {
        // Only now are the borders known, which the limits include.
        env.intuition.WindowLimits(&window, (min.w + window.width() - area.w) as u16, (min.h + window.height() - area.h) as u16, 0, 0);
    }
    Ok(window)
}

/// Clears what the gadgets of another size drew in a window that has none
/// now. What they drew where a smaller window has its border is redrawn
/// with the frame.
pub fn erase(env: Env<'_>, window: &Window<'_>) {
    let area = inner(window);
    // L1 gap: a window's RastPort has no safe guard for the drawing methods.
    // SAFETY: the window's own RastPort, with its layer, bitmap and font,
    // valid while the window is open; this is its only guard and is dropped
    // at once, and GadTools draws nothing meanwhile: the window has no
    // gadgets of its own.
    let port = unsafe { RastPort::from_raw(env.faces.gfx, window.rast_port()) };
    env.faces.gfx.EraseRect(&port, area.x, area.y, area.right(), area.bottom());
    drop(port);
    env.intuition.RefreshWindowFrame(window);
}

/// Places the panel's layout in the window's inner area and creates a gadget
/// for each leaf in `list`. `None` if GadTools cannot make one.
fn build<'l, 'a>(env: Env<'a>, window: &Window<'_>, list: &'l GadgetList<'a>, panel: &mut Panel) -> Option<Vec<(u16, Made<'l>)>> {
    let area = inner(window);
    let rects = panel.tree.rects(area);
    let mut made = Vec::with_capacity(panel.items.len());
    for item in &mut panel.items {
        item.rect = None;
        let Some(rect) = rects.iter().find(|rect| rect.0 == item.id).map(|rect| rect.1) else { continue };
        let (labelled, face) = (matches!(item.kind, Kind::Button { .. }), if matches!(item.kind, Kind::List) { &env.faces.list } else { &env.faces.text });
        if let Kind::Button { keyed: false } = item.kind {
            item.text = to_cstring(&fit(&item.label, layout::room(rect), false, |text| env.fonts.width(text)));
        }
        // GadTools is given copies of the label, the font's name and what the tags point to.
        let new = NewGadget {
            ng_LeftEdge: rect.x,
            ng_TopEdge: rect.y,
            ng_Width: rect.w,
            ng_Height: rect.h,
            ng_GadgetText: labelled.then_some(&*item.text),
            ng_TextAttr: face.attr(),
            ng_GadgetID: item.id,
            ng_Flags: if labelled { t::PLACETEXT_IN } else { 0 },
            ng_VisualInfo: env.visual,
            ng_UserData: 0,
        };
        let rows: Vec<&CStr> = item.rows.iter().map(|row| row.as_c_str()).collect();
        let gadget = match item.kind {
            Kind::Button { keyed: true } => env.gadtools.CreateGadgetA(GtKind::Button, list, &new, &[GadgetTag::GT_Underscore(b'_')]),
            Kind::Button { keyed: false } => env.gadtools.CreateGadgetA(GtKind::Button, list, &new, &[]),
            Kind::Text => env.gadtools.CreateGadgetA(GtKind::Text, list, &new, &[GadgetTag::GTTX_Text(&item.text), GadgetTag::GTTX_Border(true)]),
            Kind::Entry(max) => env.gadtools.CreateGadgetA(GtKind::String, list, &new, &[GadgetTag::GTST_String(&item.text), GadgetTag::GTST_MaxChars(max)]),
            Kind::List => env.gadtools.CreateGadgetA(GtKind::ListView, list, &new, &[GadgetTag::GTLV_Labels(&rows), GadgetTag::GTLV_Top(item.top)]),
        }?;
        item.rect = Some((rect, Rect { x: gadget.left_edge(), y: gadget.top_edge(), w: gadget.width(), h: gadget.height() }));
        made.push((item.id, gadget));
    }
    (panel.placed, panel.builds) = (area, panel.builds + 1);
    Some(made)
}

/// The gadgets of a [`Panel`] in a window, made for the size the window has.
/// When it is dropped the panel takes back what the user typed and where
/// the lists are scrolled to, and the gadgets leave the window.
pub struct View<'s, 'a> {
    env: Env<'a>,
    window: &'s Window<'a>,
    gadgets: WindowGadgets<'s>,
    made: Vec<(u16, Made<'s>)>,
    panel: &'s mut Panel,
}

impl<'s, 'a> View<'s, 'a> {
    /// Makes the panel's gadgets in `list`, which must be new, adds them to
    /// the window and draws them, as the GadTools Autodocs ask
    /// (`CreateGadgetA`, `AddGList`, `RefreshGList`, `GT_RefreshWindow`).
    /// `None` if memory is short.
    pub fn attach(env: Env<'a>, window: &'s Window<'a>, list: &'s GadgetList<'a>, panel: &'s mut Panel) -> Option<View<'s, 'a>> {
        let made = build(env, window, list, panel)?;
        let gadgets = env.intuition.AddGList(window, list, !0)?;
        env.intuition.RefreshGList(&gadgets);
        env.gadtools.GT_RefreshWindow(&gadgets);
        Some(View { env, window, gadgets, made, panel })
    }

    pub fn window(&self) -> &'s Window<'a> {
        self.window
    }

    /// The window's area inside its borders.
    pub fn inner(&self) -> Rect {
        inner(self.window)
    }

    /// The smallest size the layout gives each gadget.
    pub fn mins(&self) -> Vec<(u16, Size)> {
        let mut mins = Vec::new();
        self.panel.tree.leaves(&mut |&id, min| mins.push((id, min)));
        mins
    }

    /// The smallest size of the window, borders included, that its layout fits in.
    pub fn min_size(&self) -> Size {
        let (min, area) = (self.panel.min(), self.inner());
        Size { w: min.w + self.window.width() - area.w, h: min.h + self.window.height() - area.h }
    }

    /// Where the layout put a gadget, in the window's coordinates.
    pub fn rect(&self, id: u16) -> Option<Rect> {
        self.panel.items.iter().find(|item| item.id == id).and_then(|item| item.rect).map(|rect| rect.0)
    }

    /// The box of the GadTools gadget itself: for a string gadget the text
    /// inside its frame.
    pub fn gadget_box(&self, id: u16) -> Option<Rect> {
        self.panel.items.iter().find(|item| item.id == id).and_then(|item| item.rect).map(|rect| rect.1)
    }

    /// True if the gadgets are where the layout puts them for the size the
    /// window has now.
    pub fn settled(&self) -> bool {
        self.inner() == self.panel.placed
    }

    /// How often the panel's gadgets were made.
    pub fn builds(&self) -> u32 {
        self.panel.builds
    }

    /// The buttons and text lines whose text is wider than the room their
    /// rectangle has for it.
    pub fn too_narrow(&self, fonts: &dyn Measure) -> Vec<u16> {
        let narrow = |item: &&Item| {
            let (text, room) = (latin1(item.text.as_bytes()), item.rect.map_or(0, |rect| layout::room(rect.0)));
            match item.kind {
                Kind::Button { keyed: true } => fonts.width(&text.replace('_', "")) > room,
                Kind::Button { keyed: false } | Kind::Text => fonts.width(&text) > room,
                Kind::Entry(_) | Kind::List => false,
            }
        };
        self.panel.items.iter().filter(narrow).map(|item| item.id).collect()
    }

    /// The signal that says an event may be waiting.
    pub fn signal_mask(&self) -> u32 {
        self.window.signal_mask()
    }

    fn gadget(&self, id: u16) -> Option<Made<'s>> {
        self.made.iter().find(|made| made.0 == id).map(|made| made.1)
    }

    /// Changes attributes of a gadget and redraws it. GadTools gets copies
    /// of what the tags point to.
    fn set(&self, id: u16, tags: &[GadgetTag<'_>]) -> bool {
        self.gadget(id).is_some_and(|gadget| self.env.gadtools.GT_SetGadgetAttrsA(&gadget, &self.gadgets, tags))
    }

    /// Shows `text` in a text gadget.
    pub fn set_text(&mut self, id: u16, text: &str) {
        let Some(slot) = self.panel.items.iter().position(|item| item.id == id && matches!(item.kind, Kind::Text)) else { return };
        let text = to_cstring(text);
        self.set(id, &[GadgetTag::GTTX_Text(&text)]);
        self.panel.items[slot].text = text;
    }

    /// Puts `text` into a string gadget.
    pub fn set_string(&self, id: u16, text: &str) {
        self.set(id, &[GadgetTag::GTST_String(&to_cstring(text))]);
    }

    /// What a string gadget holds.
    pub fn string(&self, id: u16) -> String {
        let mut buffer = [0u8; 256];
        let Some(gadget) = self.gadget(id) else { return String::new() };
        gadget.string(&mut buffer).map_or_else(String::new, |text| latin1(text.to_bytes()))
    }

    /// Replaces the rows of a listview. With `keep_place` the list stays
    /// scrolled where it was (GadTools V39; V37 cannot tell where that is).
    pub fn set_list(&mut self, id: u16, rows: &[String], keep_place: bool) {
        let Some(slot) = self.panel.items.iter().position(|item| item.id == id && matches!(item.kind, Kind::List)) else { return };
        let top = if keep_place { self.top(id).unwrap_or(0) } else { 0 };
        // ponytail: a listview takes 32766 rows; a longer directory is cut
        // there. Read it in parts if anyone keeps that many files in one.
        let rows: Vec<CString> = rows.iter().take(0x7FFE).map(|row| to_cstring(row)).collect();
        let refs: Vec<&CStr> = rows.iter().map(|row| row.as_c_str()).collect();
        self.set(id, &[GadgetTag::GTLV_Labels(&refs), GadgetTag::GTLV_Top(top)]);
        drop(refs);
        self.panel.items[slot].rows = rows;
    }

    /// How many rows a listview was given.
    pub fn rows(&self, id: u16) -> usize {
        self.panel.items.iter().find(|item| item.id == id).map_or(0, |item| item.rows.len())
    }

    /// The first visible row of a listview. `None` before GadTools V39,
    /// which cannot tell.
    pub fn top(&self, id: u16) -> Option<u16> {
        let (gadget, v39, mut top) = (self.gadget(id)?, self.env.gadtools.v39()?, 0u32);
        let read = v39.GT_GetGadgetAttrsA(&gadget, &self.gadgets, &mut [GetTag::GTLV_Top(&mut top)]);
        (read == 1).then_some(top as u16)
    }

    /// Scrolls a listview so that row `top` is its first.
    pub fn scroll(&self, id: u16, top: u16) {
        self.set(id, &[GadgetTag::GTLV_Top(top)]);
    }

    /// The next event, if one is waiting. Never waits.
    pub fn poll(&mut self) -> Option<Event> {
        loop {
            if let Some(event) = self.panel.pending.pop_front() {
                return Some(event);
            }
            let message = self.env.gadtools.GT_GetIMsg(&self.gadgets)?;
            let (class, code, time) = (message.class(), message.code(), (message.seconds(), message.micros()));
            let id = message.gadget().map(|gadget| gadget.gadget_id());
            self.env.gadtools.GT_ReplyIMsg(message);
            match (class, id) {
                (t::IDCMP_CLOSEWINDOW, _) => self.panel.pending.push_back(Event::Close),
                (t::IDCMP_NEWSIZE, _) => self.panel.pending.push_back(Event::Resized),
                (t::IDCMP_VANILLAKEY, _) => self.panel.pending.push_back(Event::Key(code as u8)),
                (t::IDCMP_MENUPICK, _) => self.panel.pending.push_back(Event::Menu(code)),
                (t::IDCMP_GADGETUP, Some(id)) => self.panel.pending.push_back(Event::Gadget { id, code, time }),
                // Nothing of the program's own to draw: the gadgets are GadTools'.
                (t::IDCMP_REFRESHWINDOW, _) => drop(self.env.gadtools.GT_BeginRefresh(&mut self.gadgets)),
                _ => {}
            }
        }
    }
}

impl Drop for View<'_, '_> {
    fn drop(&mut self) {
        for slot in 0..self.panel.items.len() {
            let id = self.panel.items[slot].id;
            match self.panel.items[slot].kind {
                Kind::Entry(_) => self.panel.items[slot].text = to_cstring(&self.string(id)),
                Kind::List => self.panel.items[slot].top = self.top(id).unwrap_or(0),
                _ => {}
            }
        }
    }
}

/// Opens a window of fixed size for `gadgets`, runs `body` with its view and
/// closes it again. `body` gets `None` if the window or its gadgets cannot
/// be made.
pub fn dialog<'a, R>(env: Env<'a>, spec: &Spec<'_>, gadgets: Vec<Gadget>, tree: Node<u16>, body: impl FnOnce(Option<&mut View<'_, 'a>>) -> R) -> R {
    let mut panel = Panel::new(gadgets, tree);
    let Ok(window) = open(env, spec, panel.min()) else { return body(None) };
    let Some(list) = env.gadtools.CreateContext() else { return body(None) };
    let result = match View::attach(env, &window, &list, &mut panel) {
        Some(mut view) => body(Some(&mut view)),
        None => body(None),
    };
    result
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
