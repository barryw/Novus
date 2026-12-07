//! GadTools windows behind a safe interface: a [`Form`] is a window with a
//! gadget list placed by a layout tree, an optional menu strip and an
//! optional AppWindow, all freed in the right order when it is dropped.
//! `amiga-sys` has no safe GadTools methods, so every `unsafe` block of the
//! user interface is in this file.

use crate::layout::{self, Measure};
use crate::text::{fit, latin1, request_text, to_cstring};
use amiga_layout::{Node, Rect, Size};
use amiga_sys::exec::MsgPort;
use amiga_sys::graphics::{BitMap, RastPort, TextFont};
use amiga_sys::intuition::{EasyStruct, Screen, Window, WindowTag};
use amiga_sys::types as t;
use amiga_sys::{Gadtools, Graphics, Intuition, Tags, Workbench};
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

/// An open font and the `TextAttr` that makes GadTools open the same one.
struct Face<'a> {
    font: TextFont<'a>,
    attr: Box<t::TextAttr>,
    _name: CString,
}

impl<'a> Face<'a> {
    fn open(gfx: &'a Graphics, name: CString, size: u16, style: u8, flags: u8) -> Option<Face<'a>> {
        let font = gfx.OpenFont(&name, size, style, flags)?;
        let attr = Box::new(t::TextAttr { ta_Name: name.as_ptr().cast_mut().cast(), ta_YSize: size, ta_Style: style, ta_Flags: flags });
        Some(Face { font, attr, _name: name })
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
        // SAFETY: the screen is locked or open. Its `Font` is NULL or the
        // `TextAttr` of the font it opened, and the font of its RastPort is
        // NULL or a font the screen keeps open; the name of each is NULL or
        // a NUL-terminated string. All of it is copied before this returns.
        let (text, list): (Described, Described) = unsafe {
            let screen = screen.as_raw().as_ref();
            let text = screen.Font.as_ref().filter(|attr| !attr.ta_Name.is_null());
            let list = screen.RastPort.Font.as_ref().filter(|font| !font.tf_Message.mn_Node.ln_Name.is_null() && u32::from(font.tf_Flags) & t::FPF_PROPORTIONAL == 0);
            (
                text.map(|attr| (CStr::from_ptr(attr.ta_Name.cast()).to_owned(), attr.ta_YSize, attr.ta_Style, attr.ta_Flags)),
                list.map(|font| (CStr::from_ptr(font.tf_Message.mn_Node.ln_Name.cast()).to_owned(), font.tf_YSize, font.tf_Style, font.tf_Flags & !(t::FPF_REMOVED as u8))),
            )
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

pub enum Kind {
    /// With `keyed`, a `_` in the label underlines the next character.
    /// Without, the label is cut to the width the layout gives the button.
    Button { keyed: bool },
    /// A read-only line of text in a recessed box.
    Text,
    /// A string gadget holding up to this many characters.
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

pub struct MenuSpec {
    pub title: &'static CStr,
    /// Label and command key; an empty key for none.
    pub items: &'static [(&'static CStr, &'static CStr)],
}

pub struct Spec<'t> {
    pub title: &'t CStr,
    pub left: i16,
    pub top: i16,
    /// The size a window that can be resized opens with, borders included;
    /// `None` for a window fixed at the smallest size its layout fits in.
    pub size: Option<Size>,
    pub gadgets: Vec<Gadget>,
    /// Where the gadgets go inside the window's borders.
    pub tree: Node<u16>,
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
    /// The window has a new size: [`Form::relayout`] moves the gadgets.
    Resized,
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

/// One gadget of a form: what it is, what it shows, and the GadTools
/// gadget that stands for it until the window gets its next size.
struct Item {
    id: u16,
    kind: Kind,
    /// A button's label as it was given.
    label: String,
    /// A button's label as shown, a text gadget's text (the gadget points
    /// to both), or what a string gadget holds while it is being made again.
    text: CString,
    /// A list's rows, which the gadget points to, and its first visible row.
    rows: Labels,
    top: u32,
    gadget: Option<NonNull<t::Gadget>>,
    rect: Rect,
}

/// A window on a public screen with GadTools gadgets.
pub struct Form<'a> {
    intuition: &'a Intuition,
    gadtools: &'a Gadtools,
    visual: &'a Visual<'a>,
    faces: &'a Faces<'a>,
    window: Option<Window<'a>>,
    /// Where `CreateContext` keeps the head of the gadget list.
    context: Box<*mut t::Gadget>,
    /// True while the window has the gadget list.
    attached: bool,
    items: Vec<Item>,
    tree: Node<u16>,
    /// The inner area the gadgets were last placed in.
    placed: Rect,
    /// How often the gadgets were made: once, and once for every new size.
    builds: u32,
    menu: Option<NonNull<t::Menu>>,
    app: Option<(&'a Workbench, NonNull<t::AppWindow>)>,
    _menus: Vec<t::NewMenu>,
    pending: VecDeque<Event>,
}

const IDCMP: u32 =
    t::IDCMP_CLOSEWINDOW | t::IDCMP_REFRESHWINDOW | t::IDCMP_NEWSIZE | t::IDCMP_MENUPICK | t::IDCMP_VANILLAKEY | t::BUTTONIDCMP | t::STRINGIDCMP | t::LISTVIEWIDCMP;

impl<'a> Form<'a> {
    /// Opens the window on `screen` and puts the gadgets and menus in it.
    /// Says why if any part cannot be made or the screen has no room for
    /// the layout; what was made is released.
    pub fn open(intuition: &'a Intuition, gadtools: &'a Gadtools, screen: &'a Screen<'a>, visual: &'a Visual<'a>, faces: &'a Faces<'a>, fonts: &dyn Measure, spec: Spec<'_>) -> Result<Form<'a>, String> {
        let min = spec.tree.min();
        let mut tags = vec![
            WindowTag::Screen(screen),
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
        let window = intuition.OpenWindowTagList(&tags).ok_or("the window cannot be opened")?;
        let item = |gadget: Gadget| Item { id: gadget.id, kind: gadget.kind, text: to_cstring(&gadget.text), label: gadget.text, rows: Labels::new(&[]), top: 0, gadget: None, rect: Rect::default() };
        let mut form = Form {
            intuition,
            gadtools,
            visual,
            faces,
            window: Some(window),
            context: Box::new(core::ptr::null_mut()),
            attached: false,
            items: spec.gadgets.into_iter().map(item).collect(),
            tree: spec.tree,
            placed: Rect::default(),
            builds: 0,
            menu: None,
            app: None,
            _menus: Vec::new(),
            pending: VecDeque::new(),
        };
        // Intuition may have opened the window smaller to fit the screen.
        let (inner, outer) = (form.inner(), form.min_size());
        if inner.w < min.w || inner.h < min.h {
            return Err(format!("the window needs {} by {} pixels inside its borders and the screen has room for {} by {}", min.w, min.h, inner.w, inner.h));
        }
        if spec.size.is_some() {
            // Only now are the borders known, which the limits include.
            intuition.WindowLimits(form.window(), outer.w as u16, outer.h as u16, 0, 0);
        }
        if !form.build(fonts) || !spec.menus.is_empty() && form.add_menus(spec.menus, visual).is_none() {
            return Err("there is no memory for the gadgets and menus".to_string());
        }
        Ok(form)
    }

    /// The window's area inside its borders, in the window's coordinates.
    pub fn inner(&self) -> Rect {
        let window = self.window();
        // SAFETY: the window is open; its four border sizes are read.
        let (left, top, right, bottom) = unsafe {
            let raw = window.as_raw().as_ref();
            (i16::from(raw.BorderLeft), i16::from(raw.BorderTop), i16::from(raw.BorderRight), i16::from(raw.BorderBottom))
        };
        Rect { x: left, y: top, w: window.width() - left - right, h: window.height() - top - bottom }
    }

    /// The smallest size the layout gives each gadget.
    pub fn mins(&self) -> Vec<(u16, Size)> {
        let mut mins = Vec::new();
        self.tree.leaves(&mut |&id, min| mins.push((id, min)));
        mins
    }

    /// The smallest size of the window, borders included, that its layout fits in.
    pub fn min_size(&self) -> Size {
        let (min, inner, window) = (self.tree.min(), self.inner(), self.window());
        Size { w: min.w + window.width() - inner.w, h: min.h + window.height() - inner.h }
    }

    /// Places the layout in the window's inner area and makes a gadget for
    /// each leaf. False, with no gadgets in the window, if memory is short.
    fn build(&mut self, fonts: &dyn Measure) -> bool {
        let area = self.inner();
        let rects = self.tree.rects(area);
        let raw = self.window().as_raw().as_ptr();
        // SAFETY: `context` is a boxed NULL pointer that stays in place until
        // FreeGadgets in `strip` or `drop`.
        let mut previous = unsafe { self.gadtools.CreateContext(&mut *self.context) };
        for item in &mut self.items {
            let Some(rect) = rects.iter().find(|rect| rect.0 == item.id).map(|rect| rect.1) else { continue };
            let (labelled, list) = (matches!(item.kind, Kind::Button { .. }), matches!(item.kind, Kind::List));
            if let Kind::Button { keyed: false } = item.kind {
                item.text = to_cstring(&fit(&item.label, layout::room(rect), false, |text| fonts.width(text)));
            }
            let mut new = t::NewGadget {
                ng_LeftEdge: rect.x,
                ng_TopEdge: rect.y,
                ng_Width: rect.w,
                ng_Height: rect.h,
                ng_GadgetText: if labelled { item.text.as_ptr().cast() } else { core::ptr::null() },
                ng_TextAttr: if list { &*self.faces.list.attr } else { &*self.faces.text.attr },
                ng_GadgetID: item.id,
                ng_Flags: if labelled { t::PLACETEXT_IN } else { 0 },
                ng_VisualInfo: self.visual.info.as_ptr(),
                ng_UserData: core::ptr::null_mut(),
            };
            let (kind, tags) = match item.kind {
                Kind::Button { keyed } => (t::BUTTON_KIND, if keyed { Tags::new().tag(t::GT_Underscore, u32::from(b'_')) } else { Tags::new() }),
                Kind::Text => (t::TEXT_KIND, Tags::new().tag(t::GTTX_Text, &*item.text).tag(t::GTTX_Border, true)),
                Kind::Entry(max) => (t::STRING_KIND, Tags::new().tag(t::GTST_String, &*item.text).tag(t::GTST_MaxChars, max)),
                Kind::List => (t::LISTVIEW_KIND, Tags::new().tag(t::GTLV_Labels, &*item.rows.list).tag(t::GTLV_Top, item.top)),
            };
            // SAFETY: `previous` is the context or the gadget made just
            // before, or NULL after a failure, which makes this fail too;
            // the NewGadget has a VisualInfo and a TextAttr borrowed for 'a;
            // the label, text and list the tags point to belong to the item
            // and are replaced only through `set_text` and `set_list`.
            previous = previous.and_then(|previous| unsafe { self.gadtools.CreateGadgetA(kind, previous, &mut new, &tags) });
            (item.gadget, item.rect) = (previous, rect);
        }
        if previous.is_none() {
            self.strip();
            return false;
        }
        // SAFETY: the window is open; the list is a complete GadTools list in
        // no other window, and stays valid until `strip` takes it out again
        // or the window has closed.
        unsafe {
            self.intuition.AddGList(raw, *self.context, u16::MAX, -1, None::<NonNull<t::Requester>>);
            self.intuition.RefreshGList(*self.context, raw, None::<NonNull<t::Requester>>, -1);
            self.gadtools.GT_RefreshWindow(raw, None::<NonNull<t::Requester>>);
        }
        (self.attached, self.placed, self.builds) = (true, area, self.builds + 1);
        true
    }

    /// Takes the gadgets out of the window and frees them. What a string
    /// gadget holds and where a list is scrolled to is kept in the items.
    fn strip(&mut self) {
        for index in 0..self.items.len() {
            let id = self.items[index].id;
            match self.items[index].kind {
                Kind::Entry(_) if self.attached => self.items[index].text = to_cstring(&self.string(id)),
                Kind::List if self.attached => self.items[index].top = self.list_state(id).map_or(0, |state| state.0),
                _ => {}
            }
        }
        // SAFETY: the list is the window's, if attached, and leaves it before
        // it is freed; freed once, since the pointer is set to NULL, which is
        // also what the next CreateContext needs. No gadget is used after
        // this: the items forget theirs.
        unsafe {
            if self.attached {
                self.intuition.RemoveGList(self.window().as_raw(), *self.context, -1);
            }
            self.gadtools.FreeGadgets(*self.context);
        }
        *self.context = core::ptr::null_mut();
        self.attached = false;
        self.items.iter_mut().for_each(|item| item.gadget = None);
    }

    /// After the window got a new size: places the layout in the new inner
    /// area and makes the gadgets again there, as the GadTools Autodocs ask
    /// (remove, free, clear, create, add, refresh), each with what it showed
    /// before. True if nothing had to move. False if memory is short: the
    /// window is then empty.
    pub fn relayout(&mut self, fonts: &dyn Measure) -> bool {
        let area = self.inner();
        if self.attached && area == self.placed {
            return true;
        }
        self.strip();
        let window = self.window();
        // SAFETY: the window's own RastPort, with its layer, bitmap and font,
        // valid while the window is open; this is its only guard and is
        // dropped at once, and GadTools draws nothing meanwhile: the gadgets
        // are gone.
        let port = unsafe { RastPort::from_raw(self.faces.gfx, window.rast_port()) };
        // What the gadgets drew inside the borders goes; what they drew
        // where a smaller window has its border is redrawn with the frame.
        self.faces.gfx.EraseRect(&port, area.x, area.y, area.right(), area.bottom());
        drop(port);
        self.intuition.RefreshWindowFrame(window);
        self.build(fonts)
    }

    /// Where the layout put a gadget, in the window's coordinates.
    pub fn rect(&self, id: u16) -> Option<Rect> {
        self.items.iter().find(|item| item.id == id && item.gadget.is_some()).map(|item| item.rect)
    }

    /// The box of the GadTools gadget itself: for a string gadget the text
    /// inside its frame.
    pub fn gadget_box(&self, id: u16) -> Option<Rect> {
        // SAFETY: the gadget is alive until `strip`; four words are read.
        self.gadget(id).map(|gadget| unsafe { gadget.as_ref() }).map(|gadget| Rect { x: gadget.LeftEdge, y: gadget.TopEdge, w: gadget.Width, h: gadget.Height })
    }

    /// True if the gadgets are where the layout puts them for the size the
    /// window has now.
    pub fn settled(&self) -> bool {
        self.attached && self.inner() == self.placed
    }

    /// How often the gadgets were made.
    pub fn builds(&self) -> u32 {
        self.builds
    }

    /// The buttons and text lines whose text is wider than the room their
    /// rectangle has for it.
    pub fn too_narrow(&self, fonts: &dyn Measure) -> Vec<u16> {
        let narrow = |item: &&Item| {
            let text = latin1(item.text.as_bytes());
            match item.kind {
                Kind::Button { keyed: true } => fonts.width(&text.replace('_', "")) > layout::room(item.rect),
                Kind::Button { keyed: false } | Kind::Text => fonts.width(&text) > layout::room(item.rect),
                Kind::Entry(_) | Kind::List => false,
            }
        };
        self.items.iter().filter(narrow).map(|item| item.id).collect()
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
        self.items.iter().find(|item| item.id == id).and_then(|item| item.gadget)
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
        let Some(slot) = self.items.iter().position(|item| item.id == id && matches!(item.kind, Kind::Text)) else { return };
        let text = to_cstring(text);
        if let Some(gadget) = self.items[slot].gadget {
            self.set(gadget, &Tags::new().tag(t::GTTX_Text, &*text));
        }
        // The gadget points to the new text now; the old one can go.
        self.items[slot].text = text;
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
        let Some(slot) = self.items.iter().position(|item| item.id == id && matches!(item.kind, Kind::List)) else { return };
        let top = if keep_place { self.list_state(id).map_or(0, |state| state.0) } else { 0 };
        let labels = Labels::new(rows);
        if let Some(gadget) = self.items[slot].gadget {
            // Detached first: GadTools may be reading the old list.
            self.set(gadget, &Tags::new().tag(t::GTLV_Labels, !0u32));
            self.set(gadget, &Tags::new().tag(t::GTLV_Labels, &*labels.list).tag(t::GTLV_Top, top));
        }
        self.items[slot].rows = labels;
    }

    /// The first visible row of a listview, and whether the gadget shows
    /// the rows given last. `None` before GadTools V39, which cannot tell.
    pub fn list_state(&self, id: u16) -> Option<(u32, bool)> {
        let (item, v39) = (self.items.iter().find(|item| item.id == id)?, self.gadtools.v39()?);
        let (mut top, mut labels) = (0u32, 0u32);
        // SAFETY: the gadget is this form's listview in its open window,
        // and each tag's value is a writable ULONG.
        unsafe { v39.GT_GetGadgetAttrsA(item.gadget?, self.window().as_raw(), None::<NonNull<t::Requester>>, &Tags::new().tag(t::GTLV_Top, &mut top).tag(t::GTLV_Labels, &mut labels)) };
        Some((top, labels as usize == &raw const *item.rows.list as usize))
    }

    /// Scrolls a listview so that row `top` is its first.
    pub fn scroll(&self, id: u16, top: u32) {
        if let Some(gadget) = self.gadget(id) {
            self.set(gadget, &Tags::new().tag(t::GTLV_Top, top));
        }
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
                    t::IDCMP_NEWSIZE => self.pending.push_back(Event::Resized),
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
        // SAFETY: each thing was made by `open` or `build` and is released
        // once, in the order the Autodocs ask for: the AppWindow and the menu
        // strip leave the window, the window closes, and only then are the
        // gadgets (NULL if `strip` freed them already) and menus freed.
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
