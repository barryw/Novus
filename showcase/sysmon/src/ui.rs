//! The window: GadTools gadgets and menus, the timer that drives updates,
//! the file requester, and drawing.
//!
//! This is the second of the program's two modules with `unsafe` code.
//! `amiga-sys` has no safe method for any GadTools vector, for menus, or
//! for device I/O, so each object those make is owned here by a small
//! guard that releases it, and `Ui` closes the window before any of them
//! goes. What the rest of the program sees is safe: events, rows of text,
//! and drawing calls in window coordinates.

use crate::fmt::to_latin1;
use crate::layout::{self, Command, Entry, Layout, Metrics, Part};
use crate::model::{self, MemTotals, Page};
use crate::sys::System;
use amiga_layout::{Rect, Size};
use amiga_sys::asl::RequestType;
use amiga_sys::graphics::{RastPort, TextFont};
use amiga_sys::intuition::{EasyStruct, Screen, Window, WindowTag};
use amiga_sys::types as t;
use amiga_sys::{Asl, Exec, Gadtools, Graphics, Intuition, Tags, exec};
use std::ffi::{CStr, CString, c_char, c_void};
use std::mem::ManuallyDrop;
use std::ptr::{NonNull, null, null_mut};

const ID_CYCLE: u16 = 1;
const ID_LIST: u16 = 2;
const ID_UPDATE: u16 = 3;

const UPDATE_LABEL: &CStr = c"Update";
/// The graph's legends, in the pens of the two curves.
pub const LEGENDS: [&str; 2] = ["Free: chip", "fast (top = all free)"];
/// What a GadTools gadget needs around its label: a button its bevel and
/// some air, a cycle gadget also its arrow and the bar next to it.
const BUTTON_FRAME: Size = Size { w: 24, h: 6 };
const CYCLE_FRAME: Size = Size { w: 44, h: 6 };
/// Rows of the list the window opens with beyond the fewest it can show.
const OPENING_ROWS: i16 = 6;
/// `NM_BARLABEL` of libraries/gadtools.h, `((STRPTR)-1)`: a separator bar.
const BAR_LABEL: t::CONST_STRPTR = usize::MAX as t::CONST_STRPTR;
const NO_REQUESTER: *mut t::Requester = null_mut();

/// What the user, the timer or the system asked for.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Event {
    Close,
    /// Ctrl-C.
    Break,
    Resized,
    /// The window's own drawing must be done again.
    Redraw,
    Command(Command),
    /// The cycle gadget chose the page with this index.
    Page(usize),
    /// The Update button.
    Update,
    /// The update interval is over.
    Tick,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Pen {
    Text,
    Background,
    Shine,
    Fill,
    Highlight,
}

/// The libraries only the window needs.
pub struct UiLibs {
    pub intuition: Intuition,
    gadtools: Gadtools,
    asl: Option<Asl>,
}

impl UiLibs {
    pub fn open() -> Result<UiLibs, amiga_sys::OpenError> {
        // The V38 requester tags are used, so an older asl.library counts as none.
        Ok(UiLibs { intuition: Intuition::open(37)?, gadtools: Gadtools::open(37)?, asl: Asl::open(38).ok() })
    }

    pub fn has_requester(&self) -> bool {
        self.asl.is_some()
    }

    /// True if a file requester can be allocated now; it is freed again.
    pub fn requester_ready(&self) -> bool {
        self.asl.as_ref().is_some_and(|asl| asl.AllocAslRequest(RequestType::File).is_some())
    }
}

// ---- Guards for what GadTools and the timer make ----

struct VisualInfo<'a> {
    gadtools: &'a Gadtools,
    info: NonNull<c_void>,
}

impl Drop for VisualInfo<'_> {
    fn drop(&mut self) {
        // SAFETY: GetVisualInfoA returned it; `Ui` has closed the window that used it and
        // still holds the screen's lock.
        unsafe { self.gadtools.FreeVisualInfo(self.info.as_ptr()) };
    }
}

struct MenuStrip<'a> {
    gadtools: &'a Gadtools,
    menu: NonNull<t::Menu>,
}

impl Drop for MenuStrip<'_> {
    fn drop(&mut self) {
        // SAFETY: CreateMenusA returned it, once; `Ui` has cleared it from the window.
        unsafe { self.gadtools.FreeMenus(self.menu) };
    }
}

/// A GadTools gadget list. The context pointer GadTools was given stays
/// where it is, in a box, until the list is freed.
struct Gadgets<'a> {
    gadtools: &'a Gadtools,
    head: Box<*mut t::Gadget>,
    cycle: *mut t::Gadget,
    list: *mut t::Gadget,
    update: *mut t::Gadget,
}

/// What the gadgets in the window are seen to be, for the self-test: their
/// boxes as Intuition has them, the page the cycle gadget shows and the
/// list's top row (both `None` before GadTools V39, which cannot be asked),
/// and how many rows the list holds.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Shown {
    pub cycle: Rect,
    pub list: Rect,
    pub update: Rect,
    pub page: Option<usize>,
    pub top: Option<u32>,
    pub rows: usize,
}

impl Drop for Gadgets<'_> {
    fn drop(&mut self) {
        // SAFETY: the head is NULL or what CreateContext stored; `Ui` has taken the gadgets
        // out of the window, or closed it.
        unsafe { self.gadtools.FreeGadgets(*self.head) };
    }
}

/// The rows of the list view as the Exec list GadTools wants: nodes whose
/// names are the rows. GadTools keeps the list's address, so the header is
/// boxed and the nodes are not touched while the list is attached.
struct Labels {
    list: Box<t::List>,
    nodes: Vec<t::Node>,
    texts: Vec<CString>,
}

impl Labels {
    fn new() -> Labels {
        let empty = t::List { lh_Head: null_mut(), lh_Tail: null_mut(), lh_TailPred: null_mut(), lh_Type: 0, l_pad: 0 };
        let mut labels = Labels { list: Box::new(empty), nodes: Vec::new(), texts: Vec::new() };
        labels.set(&[], 0);
        labels
    }

    /// Links one node for each row, cut to `columns` characters.
    fn set(&mut self, rows: &[String], columns: usize) {
        self.texts = rows
            .iter()
            .map(|row| {
                let mut bytes = to_latin1(row);
                bytes.truncate(columns);
                bytes.retain(|byte| *byte != 0);
                CString::new(bytes).unwrap_or_default()
            })
            .collect();
        let blank = t::Node { ln_Succ: null_mut(), ln_Pred: null_mut(), ln_Type: 0, ln_Pri: 0, ln_Name: null_mut() };
        self.nodes = vec![blank; rows.len()];
        // The list's two ends, as nodes see them: an Exec list header is two overlapping nodes.
        let head = (&raw mut self.list.lh_Head).cast::<t::Node>();
        let tail = (&raw mut self.list.lh_Tail).cast::<t::Node>();
        let first = self.nodes.as_mut_ptr();
        let count = self.nodes.len();
        for (index, text) in self.texts.iter().enumerate() {
            self.nodes[index] = t::Node {
                ln_Succ: if index + 1 < count { first.wrapping_add(index + 1) } else { tail },
                ln_Pred: if index > 0 { first.wrapping_add(index - 1) } else { head },
                ln_Type: 0,
                ln_Pri: 0,
                ln_Name: text.as_ptr().cast_mut(),
            };
        }
        self.list.lh_Head = if count > 0 { first } else { tail };
        self.list.lh_Tail = null_mut();
        self.list.lh_TailPred = if count > 0 { first.wrapping_add(count - 1) } else { head };
    }
}

/// A `timer.device` request that signals when the update interval is over.
struct Ticker<'a> {
    exec: &'a Exec,
    request: NonNull<t::timerequest>,
    pending: bool,
    // Dropped after `Drop::drop` has deleted the request that replies to it.
    port: exec::MsgPort<'a>,
}

impl<'a> Ticker<'a> {
    fn open(exec: &'a Exec) -> Option<Ticker<'a>> {
        let port = exec.CreateMsgPort()?;
        // SAFETY: the port lives as long as the request (see the field order), and the size
        // is that of timer.device's request.
        let request = unsafe { exec.CreateIORequest(port.as_raw(), size_of::<t::timerequest>() as u32) }?.cast::<t::timerequest>();
        // SAFETY: the name has the device's own letter case, and the request is new, unused
        // and of the device's size. A failed open leaves it to be deleted only.
        unsafe {
            if exec.OpenDevice(c"timer.device", t::UNIT_VBLANK, request.cast::<t::IORequest>(), 0) != 0 {
                exec.DeleteIORequest(request.as_ptr().cast());
                return None;
            }
        }
        Some(Ticker { exec, request, pending: false, port })
    }

    fn signal_mask(&self) -> u32 {
        self.port.signal_mask()
    }

    /// Asks for one signal `micros` microseconds from now, in place of any
    /// still on its way.
    fn start(&mut self, micros: u32) {
        self.stop();
        // SAFETY: the device is open and the request is idle, `stop` saw to that; it stays
        // allocated and untouched until `take` or `stop` has it back.
        unsafe {
            let request = self.request.as_ptr();
            (*request).tr_node.io_Command = t::TR_ADDREQUEST as u16;
            (*request).tr_time = t::timeval { tv_secs: micros / 1_000_000, tv_micro: micros % 1_000_000 };
            self.exec.SendIO(request.cast::<t::IORequest>());
        }
        self.pending = true;
    }

    fn stop(&mut self) {
        if self.pending {
            // SAFETY: the request was started and not taken back; WaitIO takes it off the port,
            // which signals this task, whether the device aborted it or it had completed.
            unsafe {
                self.exec.AbortIO(self.request.cast::<t::IORequest>());
                self.exec.WaitIO(self.request.cast::<t::IORequest>());
            }
            self.pending = false;
        }
    }

    /// True once when the interval is over.
    fn take(&mut self) -> bool {
        // Only the request is ever sent to this port: a message is the request, come back.
        let arrived = self.pending && self.exec.GetMsg(&self.port).is_some();
        self.pending &= !arrived;
        arrived
    }
}

impl Drop for Ticker<'_> {
    fn drop(&mut self) {
        self.stop();
        // SAFETY: OpenDevice succeeded on this request, it is not in progress, and it is
        // deleted once, before its reply port.
        unsafe {
            self.exec.CloseDevice(self.request.cast::<t::IORequest>());
            self.exec.DeleteIORequest(self.request.as_ptr().cast());
        }
    }
}

// ---- Fonts ----

/// A font's name and size, kept for as long as a `TextAttr` points to it.
struct FontSpec {
    name: CString,
    size: u16,
    style: u8,
    flags: u8,
}

impl FontSpec {
    fn topaz() -> FontSpec {
        FontSpec { name: c"topaz.font".into(), size: 8, style: 0, flags: 0 }
    }

    fn attr(&self) -> Box<t::TextAttr> {
        Box::new(t::TextAttr { ta_Name: self.name.as_ptr().cast_mut().cast(), ta_YSize: self.size, ta_Style: self.style, ta_Flags: self.flags })
    }
}

/// The font the screen was opened with, which labels its gadgets.
fn screen_font(screen: &Screen<'_>) -> FontSpec {
    // SAFETY: the screen is locked; its `Font` is NULL or a TextAttr with a C string name that
    // lives as long as the screen.
    unsafe {
        let attr = (*screen.as_raw().as_ptr()).Font;
        if attr.is_null() || (*attr).ta_Name.is_null() {
            return FontSpec::topaz();
        }
        let name = CStr::from_ptr((*attr).ta_Name.cast()).to_owned();
        FontSpec { name, size: (*attr).ta_YSize, style: (*attr).ta_Style, flags: (*attr).ta_Flags }
    }
}

/// The system's default font, which is fixed-width: the rows are columns.
fn default_font(system: &System) -> FontSpec {
    let mut name = [0u8; 64];
    let mut size = 0;
    {
        let _forbidden = system.exec.Forbid();
        // SAFETY: graphics.library is open; `DefaultFont` is an open font whose node name is a
        // C string, and neither can be replaced while task switching is forbidden.
        unsafe {
            let font = (*system.gfx.as_raw()).DefaultFont;
            if !font.is_null() && !(*font).tf_Message.mn_Node.ln_Name.is_null() {
                let text = CStr::from_ptr((*font).tf_Message.mn_Node.ln_Name).to_bytes();
                if text.len() < name.len() {
                    name[..text.len()].copy_from_slice(text);
                    size = (*font).tf_YSize;
                }
            }
        }
    }
    match CStr::from_bytes_until_nul(&name) {
        Ok(text) if size > 0 => FontSpec { name: text.to_owned(), size, style: 0, flags: 0 },
        _ => FontSpec::topaz(),
    }
}

/// The widest of `texts` in `font`, in pixels, measured in a RastPort of
/// the program's own.
fn text_width(gfx: &Graphics, font: &TextFont<'_>, texts: &[&[u8]]) -> Option<i16> {
    let bitmap = gfx.InitBitMap(1, 16, 16)?;
    let rp = gfx.InitRastPort(&bitmap)?;
    if !gfx.SetFont(&rp, font) {
        return None;
    }
    texts.iter().map(|text| gfx.TextLength(&rp, text)).try_fold(0, |widest, width| Some(widest.max(width?)))
}

// ---- The window ----

pub struct Ui<'a> {
    system: &'a System,
    libs: &'a UiLibs,
    screen: &'a Screen<'a>,
    // The window and the guard for its RastPort go first, in `Drop::drop`.
    rp: ManuallyDrop<RastPort<'a>>,
    window: ManuallyDrop<Window<'a>>,
    gadgets: Gadgets<'a>,
    menus: Option<MenuStrip<'a>>,
    visual: VisualInfo<'a>,
    ticker: Ticker<'a>,
    labels: Labels,
    /// The cycle gadget's choices, NULL-terminated; the strings are static.
    cycle_labels: Vec<*const c_char>,
    label_attr: Box<t::TextAttr>,
    fixed_attr: Box<t::TextAttr>,
    // What the two TextAttrs point to, and the font the window's RastPort uses.
    _label_font: FontSpec,
    _fixed_spec: FontSpec,
    _fixed_font: TextFont<'a>,
    fonts: String,
    pens: [u8; 5],
    metrics: Metrics,
    /// True if the window's smallest size shows every page's text whole.
    whole: bool,
    layout: Layout,
    /// The inner area the layout was made for.
    placed_in: Rect,
    graph: bool,
    page: usize,
}

impl<'a> Ui<'a> {
    pub fn open(system: &'a System, libs: &'a UiLibs, screen: &'a Screen<'a>) -> Result<Ui<'a>, String> {
        let gfx = &system.gfx;
        let label_font = screen_font(screen);
        let mut fixed_spec = default_font(system);
        let fixed_width = |font: &TextFont<'_>| {
            let narrow = text_width(gfx, font, &[b"iiii"]);
            narrow.is_some() && narrow == text_width(gfx, font, &[b"WWWW"])
        };
        let fixed_font = match gfx.OpenFont(&fixed_spec.name, fixed_spec.size, 0, 0).filter(|font| fixed_width(font)) {
            Some(font) => font,
            None => {
                fixed_spec = FontSpec::topaz();
                gfx.OpenFont(&fixed_spec.name, fixed_spec.size, 0, 0).ok_or("cannot open topaz.font")?
            }
        };
        let extent = gfx.FontExtent(&fixed_font);
        let (cell, baseline) = (Size { w: extent.te_Width as i16, h: extent.te_Height as i16 }, -extent.te_Extent.MinY);
        if cell.w < 1 || cell.h < 1 {
            return Err("the system font has no size".into());
        }
        // Gadget labels are measured in the screen's font, which GadTools draws them in.
        let label = gfx.OpenFont(&label_font.name, label_font.size, label_font.style, label_font.flags);
        let label_h = label.as_ref().map_or(label_font.size as i16, |font| gfx.FontExtent(font).te_Height as i16);
        let labelled = |texts: &[&[u8]], frame: Size| {
            let width = label.as_ref().and_then(|font| text_width(gfx, font, texts)).unwrap_or_else(|| {
                // The screen's font could not be opened again: assume square characters.
                texts.iter().map(|text| text.len()).max().unwrap_or(0) as i16 * label_font.size as i16
            });
            Size { w: width + frame.w, h: label_h + frame.h }
        };
        let pages: Vec<&[u8]> = Page::ALL.iter().map(|page| page.label().to_bytes()).collect();
        // Everything else is text in the fixed-width font.
        let fixed = |text: &str| {
            let bytes = to_latin1(text);
            text_width(gfx, &fixed_font, &[&bytes]).unwrap_or(bytes.len() as i16 * cell.w)
        };
        // The widest line of any page as the system is now, the widest first column, and a
        // status line with every number as large as it gets.
        let tables: Vec<_> = Page::ALL.iter().map(|&page| system.gather(page).table(&system.grouping)).collect();
        let longest = |texts: Vec<String>| texts.into_iter().max_by_key(|text| text.chars().count()).unwrap_or_default();
        let widest = longest(tables.iter().flat_map(|table| std::iter::once(table.header()).chain(table.lines())).collect());
        let first = longest(tables.iter().map(|table| table.first_column().to_string()).collect());
        let totals = system.mem_totals();
        let all_free = MemTotals { chip_free: totals.chip_total, fast_free: totals.fast_total, ..totals };
        let change = model::change_text(&system.grouping, totals.chip_total as u64 + totals.fast_total as u64, 0, 99_900_000);
        let status = model::status_fields(&system.grouping, system.clock().uptime, &all_free, &change, 1);
        let measured = |text_w: i16, status_w: i16| Metrics {
            cell,
            baseline,
            cycle: labelled(&pages, CYCLE_FRAME),
            button: labelled(&[UPDATE_LABEL.to_bytes()], BUTTON_FRAME),
            text_w,
            status_w,
            legend: LEGENDS.map(fixed),
        };
        // The smallest window shows every text whole. A screen too narrow for that gets a
        // window whose smallest size shows the first column and the first status field, and
        // drops the columns and fields that do not fit at its present size.
        let whole = measured(fixed(&widest), fixed(&status.join("  ")));
        let narrow = measured(fixed(&first), status.first().map_or(0, |field| fixed(field)));

        let pens = {
            let info = libs.intuition.GetScreenDrawInfo(screen).ok_or("no DrawInfo for the screen")?;
            let pen = |index: u32, fallback: u8| info.pen(index as usize).map_or(fallback, |pen| pen as u8);
            [pen(t::TEXTPEN, 1), pen(t::BACKGROUNDPEN, 0), pen(t::SHINEPEN, 2), pen(t::FILLPEN, 3), pen(t::HIGHLIGHTTEXTPEN, 2)]
        };
        // SAFETY: the screen is a public screen whose lock the caller holds for 'a, longer
        // than this structure lives.
        let info = unsafe { libs.gadtools.GetVisualInfoA(screen.as_raw(), None) }.ok_or("no VisualInfo for the screen")?;
        let visual = VisualInfo { gadtools: &libs.gadtools, info };
        let ticker = Ticker::open(&system.exec).ok_or("cannot open timer.device")?;

        let wanted = whole.min_inner();
        let window = libs
            .intuition
            .OpenWindowTagList(&[
                WindowTag::Screen(screen),
                WindowTag::Title(c"sysmon"),
                WindowTag::ScreenTitle(c"sysmon: system monitor"),
                WindowTag::Left(12),
                WindowTag::Top(label_h + 6),
                // As wide as the text; AutoAdjust makes it fit the screen.
                WindowTag::InnerWidth(wanted.w as u16),
                WindowTag::InnerHeight((wanted.h + OPENING_ROWS * cell.h) as u16),
                WindowTag::AutoAdjust(true),
                WindowTag::SizeGadget(true),
                WindowTag::SizeBBottom(true),
                WindowTag::DragBar(true),
                WindowTag::DepthGadget(true),
                WindowTag::CloseGadget(true),
                WindowTag::Activate(true),
                WindowTag::SmartRefresh(true),
                WindowTag::IDCMP(
                    t::IDCMP_CLOSEWINDOW | t::IDCMP_NEWSIZE | t::IDCMP_REFRESHWINDOW | t::IDCMP_MENUPICK | t::CYCLEIDCMP | t::LISTVIEWIDCMP | t::BUTTONIDCMP,
                ),
            ])
            .ok_or("cannot open the window")?;
        // SAFETY: the window's RastPort is initialised and layered, belongs to the open window,
        // and has this one guard, which `Drop::drop` drops before the window closes.
        let rp = unsafe { RastPort::from_raw(gfx, window.rast_port()) };
        // SAFETY: the RastPort is the open window's; the font stays open until after the
        // window has closed (`_fixed_font` is dropped after `Drop::drop` ran).
        unsafe { amiga_sys::graphics::SetFont(gfx.as_raw(), rp.as_raw().as_ptr(), fixed_font.as_raw().as_ptr()) };

        let mut ui = Ui {
            system,
            libs,
            screen,
            rp: ManuallyDrop::new(rp),
            window: ManuallyDrop::new(window),
            gadgets: Gadgets { gadtools: &libs.gadtools, head: Box::new(null_mut()), cycle: null_mut(), list: null_mut(), update: null_mut() },
            menus: None,
            visual,
            ticker,
            labels: Labels::new(),
            cycle_labels: Page::ALL.iter().map(|page| page.label().as_ptr()).chain([null()]).collect(),
            fonts: format!(
                "labels in {} {}, rows in {} {}",
                label_font.name.to_string_lossy(),
                label_font.size,
                fixed_spec.name.to_string_lossy(),
                fixed_spec.size
            ),
            label_attr: label_font.attr(),
            fixed_attr: fixed_spec.attr(),
            _label_font: label_font,
            _fixed_spec: fixed_spec,
            _fixed_font: fixed_font,
            pens,
            metrics: whole,
            whole: true,
            layout: Layout::default(),
            placed_in: Rect::default(),
            graph: false,
            page: 0,
        };
        // From here on dropping `ui` releases everything, in order.
        let inner = ui.inner();
        if inner.w < wanted.w {
            (ui.metrics, ui.whole) = (narrow, false);
        }
        let min = ui.metrics.min_inner();
        if inner.w < min.w || inner.h < min.h {
            return Err(format!("the screen is too small: the window needs {} by {} pixels inside its border", min.w, min.h));
        }
        let min = ui.min_size();
        libs.intuition.WindowLimits(&ui.window, min.w as u16, min.h as u16, !0, !0);
        ui.create_menus()?;
        if !ui.create_gadgets() {
            return Err("cannot create the gadgets".into());
        }
        Ok(ui)
    }

    fn raw_window(&self) -> *mut t::Window {
        self.window.as_raw().as_ptr()
    }

    /// The window's area inside its border.
    pub fn inner(&self) -> Rect {
        // SAFETY: the window is open; its four border sizes are read.
        let (left, top, right, bottom) = unsafe {
            let window = self.raw_window();
            ((*window).BorderLeft as i16, (*window).BorderTop as i16, (*window).BorderRight as i16, (*window).BorderBottom as i16)
        };
        Rect { x: left, y: top, w: self.window.width() - left - right, h: self.window.height() - top - bottom }
    }

    /// The smallest size of the window, border included: the layout's.
    pub fn min_size(&self) -> Size {
        let (inner, min) = (self.inner(), self.metrics.min_inner());
        Size { w: min.w + self.window.width() - inner.w, h: min.h + self.window.height() - inner.h }
    }

    /// True if the window's smallest size shows every page's text whole;
    /// false on a screen too narrow for that.
    pub fn shows_all_at_least(&self) -> bool {
        self.whole
    }

    fn create_menus(&mut self) -> Result<(), String> {
        let item = |kind: u32, label: t::CONST_STRPTR, key: Option<&CStr>, flags: u32, exclude: i32| t::NewMenu {
            nm_Type: kind as u8,
            nm_Label: label,
            nm_CommKey: key.map_or(null(), |key| key.as_ptr().cast()),
            nm_Flags: flags as u16,
            nm_MutualExclude: exclude,
            nm_UserData: null_mut(),
        };
        let mut sub = 0;
        let mut new_menus: Vec<t::NewMenu> = layout::MENUS
            .iter()
            .map(|entry| match *entry {
                Entry::Title(label) => item(t::NM_TITLE, label.as_ptr().cast(), None, 0, 0),
                Entry::Item(label, key, _) => {
                    sub = 0;
                    item(t::NM_ITEM, label.as_ptr().cast(), key, 0, 0)
                }
                Entry::Bar => item(t::NM_ITEM, BAR_LABEL, None, 0, 0),
                Entry::Sub(label, key, command) => {
                    // The rates exclude each other: each clears the checkmarks of the rest.
                    sub += 1;
                    let checked = if command == Command::Rate(layout::DEFAULT_RATE) { t::CHECKED } else { 0 };
                    item(t::NM_SUB, label.as_ptr().cast(), Some(key), t::CHECKIT | checked, !(1 << (sub - 1)))
                }
            })
            .collect();
        new_menus.push(item(t::NM_END, null(), None, 0, 0));
        let libs = self.libs;
        let gadtools = &libs.gadtools;
        // SAFETY: the array ends with NM_END and its strings are static. The menus are laid
        // out with the screen's VisualInfo before they are attached; the strip stays valid
        // and unchanged until `Drop::drop` clears it from the window, which is still open.
        unsafe {
            let menu = gadtools.CreateMenusA(new_menus.as_ptr(), None::<NonNull<t::TagItem>>).ok_or("cannot create the menus")?;
            let strip = MenuStrip { gadtools, menu };
            if !gadtools.LayoutMenusA(menu, self.visual.info.as_ptr(), None) || !libs.intuition.SetMenuStrip(self.raw_window(), menu) {
                return Err("cannot lay out the menus".into());
            }
            self.menus = Some(strip);
        }
        Ok(())
    }

    /// Creates the gadgets for the window's present size and shows them.
    /// The window must have none of them. False if GadTools could not.
    fn create_gadgets(&mut self) -> bool {
        self.placed_in = self.inner();
        self.layout = Layout::new(&self.metrics, self.graph, self.placed_in);
        let libs = self.libs;
        let gadtools = &libs.gadtools;
        let new_gadget = |area: Rect, id: u16, text: Option<&CStr>, attr: &t::TextAttr| t::NewGadget {
            ng_LeftEdge: area.x,
            ng_TopEdge: area.y,
            ng_Width: area.w,
            ng_Height: area.h,
            ng_GadgetText: text.map_or(null(), |text| text.as_ptr().cast()),
            ng_TextAttr: attr,
            ng_GadgetID: id,
            ng_Flags: if text.is_some() { t::PLACETEXT_IN } else { 0 },
            ng_VisualInfo: self.visual.info.as_ptr(),
            ng_UserData: null_mut(),
        };
        let mut cycle = new_gadget(self.layout.rect(Part::Cycle), ID_CYCLE, None, &self.label_attr);
        let mut list = new_gadget(self.layout.rect(Part::List), ID_LIST, None, &self.fixed_attr);
        let mut update = new_gadget(self.layout.rect(Part::Update), ID_UPDATE, Some(UPDATE_LABEL), &self.label_attr);
        self.labels.set(&[], 0);
        // SAFETY: the context pointer is NULL (the old list was freed) and stays boxed until
        // FreeGadgets. Each gadget is created after the one before it, and a failure makes
        // every later call fail too. The NewGadgets, their VisualInfo and TextAttrs are valid;
        // the cycle labels (static strings), the list's labels and the fonts' names live as
        // long as `self`, longer than the gadgets. The list is then added to the open window.
        unsafe {
            let context = gadtools.CreateContext(&mut *self.gadgets.head);
            let cycle_tags = Tags::new().tag(t::GTCY_Labels, self.cycle_labels.as_ptr()).tag(t::GTCY_Active, self.page as u16);
            let cycle = gadtools.CreateGadgetA(t::CYCLE_KIND, context, &mut cycle, &cycle_tags);
            let list_tags = Tags::new().tag(t::GTLV_Labels, &raw mut *self.labels.list).tag(t::GTLV_ReadOnly, true).tag(t::GTLV_ScrollWidth, layout::LIST_SCROLLER as u16);
            let list = gadtools.CreateGadgetA(t::LISTVIEW_KIND, cycle, &mut list, &list_tags);
            let update = gadtools.CreateGadgetA(t::BUTTON_KIND, list, &mut update, None);
            let (Some(cycle), Some(list), Some(update)) = (cycle, list, update) else {
                gadtools.FreeGadgets(*self.gadgets.head);
                *self.gadgets.head = null_mut();
                return false;
            };
            self.gadgets.cycle = cycle.as_ptr();
            self.gadgets.list = list.as_ptr();
            self.gadgets.update = update.as_ptr();
            let intuition = &libs.intuition;
            intuition.AddGList(self.raw_window(), *self.gadgets.head, u16::MAX, -1, NO_REQUESTER);
            intuition.RefreshGList(*self.gadgets.head, self.raw_window(), NO_REQUESTER, -1);
            gadtools.GT_RefreshWindow(self.raw_window(), NO_REQUESTER);
        }
        true
    }

    /// Takes the gadgets out of the window and frees them.
    fn remove_gadgets(&mut self) {
        if !self.gadgets.head.is_null() {
            // SAFETY: the list was added to this open window by `create_gadgets`, at the end of
            // the window's gadgets, so it and everything after it is ours; once removed, no
            // window has the gadgets and they are freed, once.
            unsafe {
                self.libs.intuition.RemoveGList(self.raw_window(), *self.gadgets.head, -1);
                self.libs.gadtools.FreeGadgets(*self.gadgets.head);
            }
            *self.gadgets.head = null_mut();
            self.gadgets.cycle = null_mut();
            self.gadgets.list = null_mut();
            self.gadgets.update = null_mut();
        }
    }

    /// Lays the window out again for its present size, with or without the
    /// graph: the gadgets are taken out and freed, the inner area cleared,
    /// and new gadgets made where the layout now puts them. The cycle gadget
    /// shows its page again; the list is empty and all drawing gone, until
    /// the caller gives the rows back with `set_rows`. False if the gadgets
    /// could not be made again; the window is then of no use.
    pub fn relayout(&mut self, graph: bool) -> bool {
        self.graph = graph;
        self.remove_gadgets();
        let inner = self.inner();
        self.system.gfx.EraseRect(&self.rp, inner.x, inner.y, inner.right(), inner.bottom());
        self.libs.intuition.RefreshWindowFrame(&self.window);
        self.create_gadgets()
    }

    pub fn layout(&self) -> &Layout {
        &self.layout
    }

    /// True if the window's inner area is no longer the one the layout was
    /// made for. Intuition also sends a size event for a size it refused.
    pub fn outgrown(&self) -> bool {
        self.placed_in != self.inner()
    }

    /// How many characters the titles and the rows have room for.
    pub fn columns(&self) -> usize {
        self.layout.columns(&self.metrics)
    }

    /// How many characters the status line has room for.
    pub fn status_columns(&self) -> usize {
        (self.layout.rect(Part::Status).w / self.metrics.cell.w).max(0) as usize
    }

    /// The two fonts in use, for the self-test's report.
    pub fn fonts(&self) -> &str {
        &self.fonts
    }

    pub fn metrics(&self) -> &Metrics {
        &self.metrics
    }

    pub fn window(&self) -> &Window<'a> {
        &self.window
    }

    // ---- Gadgets ----

    /// One attribute of a gadget, where GadTools can be asked (V39).
    fn attribute(&self, gadget: *mut t::Gadget, tag: u32) -> Option<u32> {
        let v39 = self.libs.gadtools.v39()?;
        let mut value = 0u32;
        if gadget.is_null() {
            return None;
        }
        // SAFETY: the gadget is a GadTools gadget of this open window, and the tag one its
        // kind can report; the value is stored in a ULONG. Not between GT_BeginRefresh and
        // GT_EndRefresh: `events` ends every refresh it begins.
        let read = unsafe { v39.GT_GetGadgetAttrsA(gadget, self.raw_window(), NO_REQUESTER, &Tags::new().tag(tag, &mut value)) };
        (read == 1).then_some(value)
    }

    /// The row at the top of the list view; `None` before V39.
    pub fn list_top(&self) -> Option<u32> {
        self.attribute(self.gadgets.list, t::GTLV_Top)
    }

    /// Shows `rows` in the list view, cut to the characters it has room
    /// for, with row `top` first, or the first row for `None`.
    pub fn set_rows(&mut self, rows: &[String], top: Option<u32>) {
        if self.gadgets.list.is_null() {
            return;
        }
        let libs = self.libs;
        let gadtools = &libs.gadtools;
        let (list, window) = (self.gadgets.list, self.raw_window());
        // SAFETY: the gadget is a list view of this open window. Its labels are detached
        // (~0) while the nodes are rebuilt and attached again afterwards; the list lives as
        // long as `self`. This is not between GT_BeginRefresh and GT_EndRefresh: `events`
        // ends every refresh it begins.
        unsafe {
            gadtools.GT_SetGadgetAttrsA(list, window, NO_REQUESTER, &Tags::new().tag(t::GTLV_Labels, !0u32));
            self.labels.set(rows, self.columns());
            let tags = Tags::new().tag(t::GTLV_Labels, &raw mut *self.labels.list).tag(t::GTLV_Top, top.unwrap_or(0));
            gadtools.GT_SetGadgetAttrsA(list, window, NO_REQUESTER, &tags);
        }
    }

    /// Scrolls the list view so that row `top` is its first.
    pub fn scroll_list(&mut self, top: u32) {
        if !self.gadgets.list.is_null() {
            // SAFETY: the gadget is the list view of this open window, outside any refresh.
            unsafe { self.libs.gadtools.GT_SetGadgetAttrsA(self.gadgets.list, self.raw_window(), NO_REQUESTER, &Tags::new().tag(t::GTLV_Top, top)) };
        }
    }

    /// What the gadgets are seen to be; `None` while the window has none.
    pub fn shown(&self) -> Option<Shown> {
        let gadgets = &self.gadgets;
        if gadgets.cycle.is_null() || gadgets.list.is_null() || gadgets.update.is_null() {
            return None;
        }
        // SAFETY: the three gadgets are in this open window and live until `remove_gadgets`.
        let bounds = |gadget: *mut t::Gadget| unsafe { Rect { x: (*gadget).LeftEdge, y: (*gadget).TopEdge, w: (*gadget).Width, h: (*gadget).Height } };
        Some(Shown {
            cycle: bounds(gadgets.cycle),
            list: bounds(gadgets.list),
            update: bounds(gadgets.update),
            page: self.attribute(gadgets.cycle, t::GTCY_Active).map(|page| page as usize),
            top: self.list_top(),
            rows: self.labels.texts.len(),
        })
    }

    /// Makes the cycle gadget show the page with this index.
    pub fn set_page(&mut self, index: usize) {
        self.page = index;
        if !self.gadgets.cycle.is_null() {
            // SAFETY: the gadget is the cycle gadget of this open window, outside any refresh.
            unsafe {
                let tags = Tags::new().tag(t::GTCY_Active, index as u16);
                self.libs.gadtools.GT_SetGadgetAttrsA(self.gadgets.cycle, self.raw_window(), NO_REQUESTER, &tags);
            }
        }
    }

    // ---- Events ----

    /// Asks for an `Event::Tick` after `micros` microseconds; zero for none.
    pub fn set_interval(&mut self, micros: u32) {
        if micros == 0 { self.ticker.stop() } else { self.ticker.start(micros) }
    }

    /// Waits until something happens and returns all of it.
    pub fn wait(&mut self) -> Vec<Event> {
        let signals = self.system.exec.Wait(self.window.signal_mask() | self.ticker.signal_mask() | t::SIGBREAKF_CTRL_C);
        let mut events = Vec::new();
        if signals & t::SIGBREAKF_CTRL_C != 0 {
            events.push(Event::Break);
        }
        if self.ticker.take() {
            events.push(Event::Tick);
        }
        self.events(&mut events);
        events
    }

    /// Takes what Intuition has sent to the window, without waiting.
    pub fn events(&mut self, events: &mut Vec<Event>) {
        let Some(port) = self.window.user_port() else { return };
        let libs = self.libs;
        let gadtools = &libs.gadtools;
        loop {
            // SAFETY: the port is the UserPort of this open window, which has GadTools gadgets.
            // The message is GadTools' copy: read, then given back with GT_ReplyIMsg, once.
            // A gadget event's IAddress is one of this window's gadgets, alive until
            // `remove_gadgets`, which is not called in this loop.
            let (class, code, id) = unsafe {
                let Some(message) = gadtools.GT_GetIMsg(port) else { break };
                let (class, code, address) = (message.as_ref().Class, message.as_ref().Code, message.as_ref().IAddress);
                let id = if class == t::IDCMP_GADGETUP { (*address.cast::<t::Gadget>()).GadgetID } else { 0 };
                gadtools.GT_ReplyIMsg(message);
                (class, code, id)
            };
            let event = match (class, id) {
                (t::IDCMP_CLOSEWINDOW, _) => Event::Close,
                (t::IDCMP_NEWSIZE, _) => Event::Resized,
                (t::IDCMP_REFRESHWINDOW, _) => {
                    // SAFETY: the window is open and was told to refresh; the pair brackets
                    // nothing, and GadTools redraws its gadgets itself.
                    unsafe {
                        gadtools.GT_BeginRefresh(self.raw_window());
                        gadtools.GT_EndRefresh(self.raw_window(), true);
                    }
                    Event::Redraw
                }
                (t::IDCMP_MENUPICK, _) => {
                    self.menu_events(code, events);
                    continue;
                }
                (t::IDCMP_GADGETUP, ID_CYCLE) => {
                    self.page = code as usize;
                    Event::Page(code as usize)
                }
                (t::IDCMP_GADGETUP, ID_UPDATE) => Event::Update,
                _ => continue,
            };
            if !events.contains(&event) {
                events.push(event);
            }
        }
    }

    /// The commands of a menu selection, which is a chain when the user
    /// picked several items in one go.
    fn menu_events(&self, mut code: u16, events: &mut Vec<Event>) {
        let Some(strip) = &self.menus else { return };
        while code != layout::MENU_NULL {
            events.extend(layout::command(code).map(Event::Command));
            // SAFETY: the strip is this window's, and the number came from Intuition for it;
            // the item found is part of the strip, which lives until `Drop::drop`.
            code = unsafe { self.libs.intuition.ItemAddress(strip.menu, code).map_or(layout::MENU_NULL, |item| item.as_ref().NextSelect) };
        }
    }

    // ---- Requesters ----

    /// Asks for the name of a file to save to. `None` if the user cancelled
    /// or there is no `asl.library`.
    pub fn ask_save_name(&self, drawer: &CStr, file: &CStr) -> Option<CString> {
        let asl = self.libs.asl.as_ref()?;
        let request = asl.AllocAslRequest(RequestType::File)?;
        let tags = Tags::new()
            .tag(t::ASLFR_Window, self.window.as_raw())
            .tag(t::ASLFR_PrivateIDCMP, true)
            .tag(t::ASLFR_SleepWindow, true)
            .tag(t::ASLFR_TitleText, c"Save snapshot as text")
            .tag(t::ASLFR_InitialDrawer, drawer)
            .tag(t::ASLFR_InitialFile, file)
            .tag(t::ASLFR_DoSaveMode, true);
        let mut path = [0u8; 512];
        // SAFETY: the program is a process; the requester is live and used by this call alone;
        // the tags are file requester tags of asl V38, which `UiLibs` asked for; the window
        // stays open; the strings outlive the requester, which is freed when this function
        // returns. On success `fr_Drawer` and `fr_File` are C strings valid until then.
        unsafe {
            if !asl.AslRequest(request.as_raw().as_ptr(), &tags) {
                return None;
            }
            let chosen = request.as_raw().cast::<t::FileRequester>().as_ref();
            if chosen.fr_Drawer.is_null() || chosen.fr_File.is_null() {
                return None;
            }
            let drawer = CStr::from_ptr(chosen.fr_Drawer.cast()).to_bytes();
            let file = CStr::from_ptr(chosen.fr_File.cast());
            if file.is_empty() || drawer.len() >= path.len() {
                return None;
            }
            path[..drawer.len()].copy_from_slice(drawer);
            self.system.dos.AddPart(&mut path, file).then_some(())?;
        }
        Some(CStr::from_bytes_until_nul(&path).ok()?.to_owned())
    }

    /// Shows a requester with one gadget and waits for it.
    pub fn inform(&self, title: &CStr, text: &CStr) {
        let request = EasyStruct { title: Some(title), text, gadgets: c"OK" };
        if self.libs.intuition.EasyRequestArgs(&*self.window, &request, None).is_err() {
            self.libs.intuition.DisplayBeep(self.screen);
        }
    }

    // ---- Drawing, in window coordinates ----

    fn pen(&self, pen: Pen) -> u8 {
        self.pens[pen as usize]
    }

    pub fn fill(&self, area: Rect, pen: Pen) {
        let gfx = &self.system.gfx;
        gfx.SetAPen(&self.rp, self.pen(pen));
        gfx.SetDrMd(&self.rp, t::JAM1 as u8);
        gfx.RectFill(&self.rp, area.x, area.y, area.right(), area.bottom());
    }

    /// Replaces a line of text: clears `area`, then writes as much of
    /// `text` as fits in it.
    pub fn text(&self, area: Rect, text: &str, pen: Pen) {
        let gfx = &self.system.gfx;
        self.fill(area, Pen::Background);
        let mut bytes = to_latin1(text);
        bytes.truncate((area.w / self.metrics.cell.w).max(0) as usize);
        gfx.SetAPen(&self.rp, self.pen(pen));
        gfx.Move(&self.rp, area.x, area.y + self.metrics.baseline);
        gfx.Text(&self.rp, &bytes);
    }

    pub fn line(&self, from: (i16, i16), to: (i16, i16), pen: Pen) {
        let gfx = &self.system.gfx;
        gfx.SetAPen(&self.rp, self.pen(pen));
        gfx.SetDrMd(&self.rp, t::JAM1 as u8);
        gfx.Move(&self.rp, from.0, from.1);
        gfx.Draw(&self.rp, to.0, to.1);
    }

    /// Moves the pixels of `area` left by `dx` and clears what that vacates.
    pub fn scroll_left(&self, area: Rect, dx: i16) {
        let gfx = &self.system.gfx;
        gfx.SetBPen(&self.rp, self.pen(Pen::Background));
        gfx.ScrollRaster(&self.rp, dx, 0, area.x, area.y, area.right(), area.bottom());
    }

    /// Draws a recessed frame, as GadTools draws them, around `area`.
    pub fn frame(&self, area: Rect) {
        let tags = Tags::new().tag(t::GT_VisualInfo, self.visual.info).tag(t::GTBB_Recessed, true);
        // SAFETY: the RastPort is the open window's and may be drawn into now; the tags name
        // the VisualInfo of the window's screen.
        unsafe { self.libs.gadtools.DrawBevelBoxA(self.rp.as_raw(), area.x, area.y, area.w, area.h, &tags) };
    }

    /// The pen number of a pixel, for the self-test.
    pub fn pixel(&self, x: i16, y: i16) -> Option<u32> {
        self.system.gfx.ReadPixel(&self.rp, x, y)
    }

    pub fn pen_number(&self, pen: Pen) -> u32 {
        self.pen(pen).into()
    }
}

impl Drop for Ui<'_> {
    fn drop(&mut self) {
        // SAFETY: the window is open. Its menu strip is cleared and its GadTools gadgets are
        // taken out before it closes; the RastPort's guard goes before the RastPort; neither
        // field is used again. The fields dropped after this free the gadgets, the menus and
        // the VisualInfo, close the font and stop the timer, in that order.
        unsafe {
            self.libs.intuition.ClearMenuStrip(self.raw_window());
            if !self.gadgets.head.is_null() {
                self.libs.intuition.RemoveGList(self.raw_window(), *self.gadgets.head, -1);
            }
            ManuallyDrop::drop(&mut self.rp);
            ManuallyDrop::drop(&mut self.window);
        }
    }
}
