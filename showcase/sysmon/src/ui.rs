//! The window: GadTools gadgets and menus, the timer that drives updates,
//! the file requester, and drawing.
//!
//! GadTools, the window's gadget list and its menu strip are driven through
//! the safe methods of `amiga-sys`, the way a C program does it, and their
//! guards carry the order of teardown. A guard borrows what it was made
//! from, so the pieces are separate values that the caller declares in the
//! order they are made: the [`Stage`] (window, `VisualInfo`, fonts, timer),
//! the `Menus` and the [`Bar`] that attaches them, the `GadgetList` and the
//! [`Gadgets`] that put it in the window. The `unsafe` left here is for what
//! `amiga-sys` has no safe method for: device I/O, the window's RastPort,
//! `GfxBase`, the file requester, and one write the self-test needs.

use crate::fmt::to_latin1;
use crate::layout::{self, Command, Entry, Layout, MenuState, Metrics, Part};
use crate::model::{self, MemTotals, Page};
use crate::sys::System;
use amiga_layout::{Rect, Size};
use amiga_sys::asl::RequestType;
use amiga_sys::gadtools::{BevelTag, Gadget, GadgetList, GadgetTag, GetTag, Kind, MenuItem, MenuTag, Menus, NewGadget, NewMenu, VisualInfo};
use amiga_sys::graphics::{RastPort, TextFont};
use amiga_sys::intuition::{EasyStruct, FULLMENUNUM, MenuStrip, Screen, TextAttr, Window, WindowGadgets, WindowTag};
use amiga_sys::types as t;
use amiga_sys::{Asl, Exec, Gadtools, Graphics, Intuition, Tags, exec};
use std::cell::Cell;
use std::ffi::{CStr, CString};
use std::ptr::NonNull;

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
const CHECKED: u16 = t::CHECKED as u16;
const ENABLED: u16 = t::ITEMENABLED as u16;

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

/// The menu number of a command's item.
pub fn menu_number(command: Command) -> Option<u16> {
    layout::place(command).map(|(menu, item, sub)| FULLMENUNUM(menu, item, sub))
}

/// The `NewMenu` array GadTools makes the menus from, as in C.
fn new_menus() -> Vec<NewMenu<'static>> {
    let entry = |spec: layout::Spec| {
        let command = spec.entry.command();
        let flags = if command.is_some_and(layout::checks) { t::CHECKIT as u16 } else { 0 };
        let exclude = command.map_or(0, layout::exclude);
        match spec.entry {
            Entry::Title(label) => NewMenu::new(t::NM_TITLE as u8, label, None, 0, 0, 0),
            Entry::Item(label, key, _) => NewMenu::new(t::NM_ITEM as u8, label, key, flags, exclude, spec.id),
            Entry::Sub(label, key, _) => NewMenu::new(t::NM_SUB as u8, label, Some(key), flags, exclude, spec.id),
            Entry::Bar => NewMenu::barlabel(t::NM_ITEM as u8),
        }
    };
    layout::specs().map(entry).chain([NewMenu::END]).collect()
}

/// The menus as the window's strip, cleared from it when dropped.
pub struct Bar<'w, 's> {
    strip: MenuStrip<'w>,
    menus: &'w Menus<'s>,
}

/// The GadTools gadgets in the window, taken out of it when dropped, with
/// the layout they were made for.
pub struct Gadgets<'w> {
    attached: WindowGadgets<'w>,
    cycle: Gadget<'w>,
    list: Gadget<'w>,
    update: Gadget<'w>,
    layout: Layout,
    /// The inner area the layout was made for.
    placed_in: Rect,
    /// How many rows the list was last given.
    rows: usize,
}

impl Gadgets<'_> {
    pub fn layout(&self) -> &Layout {
        &self.layout
    }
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

// ---- The timer ----

/// A `timer.device` request that signals when the update interval is over.
struct Ticker<'a> {
    exec: &'a Exec,
    request: NonNull<t::timerequest>,
    pending: Cell<bool>,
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
        Some(Ticker { exec, request, pending: Cell::new(false), port })
    }

    fn signal_mask(&self) -> u32 {
        self.port.signal_mask()
    }

    /// Asks for one signal `micros` microseconds from now, in place of any
    /// still on its way.
    fn start(&self, micros: u32) {
        self.stop();
        // SAFETY: the device is open and the request is idle, `stop` saw to that; it stays
        // allocated and untouched until `take` or `stop` has it back.
        unsafe {
            let request = self.request.as_ptr();
            (*request).tr_node.io_Command = t::TR_ADDREQUEST as u16;
            (*request).tr_time = t::timeval { tv_secs: micros / 1_000_000, tv_micro: micros % 1_000_000 };
            self.exec.SendIO(request.cast::<t::IORequest>());
        }
        self.pending.set(true);
    }

    fn stop(&self) {
        if self.pending.get() {
            // SAFETY: the request was started and not taken back; WaitIO takes it off the port,
            // which signals this task, whether the device aborted it or it had completed.
            unsafe {
                self.exec.AbortIO(self.request.cast::<t::IORequest>());
                self.exec.WaitIO(self.request.cast::<t::IORequest>());
            }
            self.pending.set(false);
        }
    }

    /// True once when the interval is over.
    fn take(&self) -> bool {
        // Only the request is ever sent to this port: a message is the request, come back.
        let arrived = self.pending.get() && self.exec.GetMsg(&self.port).is_some();
        self.pending.set(self.pending.get() && !arrived);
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

/// A font's name and size.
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

    fn attr(&self) -> TextAttr<'_> {
        TextAttr { ta_Name: &self.name, ta_YSize: self.size, ta_Style: self.style, ta_Flags: self.flags }
    }
}

/// The font the screen was opened with, which labels its gadgets.
fn screen_font(screen: &Screen<'_>) -> FontSpec {
    screen.font().map_or_else(FontSpec::topaz, |font| FontSpec { name: font.ta_Name.to_owned(), size: font.ta_YSize, style: font.ta_Style, flags: font.ta_Flags })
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

fn inner_of(window: &Window<'_>) -> Rect {
    Rect { x: window.border_left().into(), y: window.border_top().into(), w: window.inner_width(), h: window.inner_height() }
}

/// The open window and what it is drawn with. Menus and gadgets are made
/// from it and attached to it by the caller, who owns them.
pub struct Stage<'a> {
    system: &'a System,
    libs: &'a UiLibs,
    screen: &'a Screen<'a>,
    // Dropped in this order: the guard for the window's RastPort, the window, then what
    // the window used.
    rp: RastPort<'a>,
    window: Window<'a>,
    visual: VisualInfo<'a>,
    ticker: Ticker<'a>,
    new_menus: Vec<NewMenu<'static>>,
    // The fonts of the gadgets' labels and of the rows; the second is the window's RastPort's.
    label_font: FontSpec,
    fixed_spec: FontSpec,
    _fixed_font: TextFont<'a>,
    fonts: String,
    pens: [u8; 5],
    metrics: Metrics,
    /// True if the window's smallest size shows every page's text whole.
    whole: bool,
}

impl<'a> Stage<'a> {
    pub fn open(system: &'a System, libs: &'a UiLibs, screen: &'a Screen<'a>) -> Result<Stage<'a>, String> {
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
        let visual = libs.gadtools.GetVisualInfoA(screen).ok_or("no VisualInfo for the screen")?;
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
                WindowTag::NewLookMenus(true),
                WindowTag::IDCMP(
                    t::IDCMP_CLOSEWINDOW | t::IDCMP_NEWSIZE | t::IDCMP_REFRESHWINDOW | t::IDCMP_MENUPICK | t::CYCLEIDCMP | t::LISTVIEWIDCMP | t::BUTTONIDCMP,
                ),
            ])
            .ok_or("cannot open the window")?;
        // SAFETY: the window's RastPort is initialised and layered, belongs to the open window,
        // and has this one guard, which is dropped before the window closes (see the order of
        // the fields of `Stage`).
        let rp = unsafe { RastPort::from_raw(gfx, window.rast_port()) };
        // SAFETY: the RastPort is the open window's; the font stays open until after the
        // window has closed (`_fixed_font` is dropped after `window`).
        unsafe { amiga_sys::graphics::SetFont(gfx.as_raw(), rp.as_raw().as_ptr(), fixed_font.as_raw().as_ptr()) };

        let fonts = format!("labels in {} {}, rows in {} {}", label_font.name.to_string_lossy(), label_font.size, fixed_spec.name.to_string_lossy(), fixed_spec.size);
        let inner = inner_of(&window);
        let (metrics, whole) = if inner.w < wanted.w { (narrow, false) } else { (whole, true) };
        let stage = Stage { system, libs, screen, rp, window, visual, ticker, new_menus: new_menus(), label_font, fixed_spec, _fixed_font: fixed_font, fonts, pens, metrics, whole };
        // From here on dropping `stage` releases everything, in order.
        let min = stage.metrics.min_inner();
        if inner.w < min.w || inner.h < min.h {
            return Err(format!("the screen is too small: the window needs {} by {} pixels inside its border", min.w, min.h));
        }
        let min = stage.min_size();
        libs.intuition.WindowLimits(&stage.window, min.w as u16, min.h as u16, !0, !0);
        Ok(stage)
    }

    /// The window's area inside its border.
    pub fn inner(&self) -> Rect {
        inner_of(&self.window)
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

    // ---- Menus ----

    /// Makes the menus and lays them out for the screen, in its font. They
    /// are not yet the window's: see `attach`.
    pub fn menus(&self) -> Result<Menus<'_>, String> {
        let gadtools = &self.libs.gadtools;
        let mut menus = gadtools.CreateMenusA(&self.new_menus, &[]).map_err(|code| format!("cannot create the menus (GadTools error {code})"))?;
        if !gadtools.LayoutMenusA(&mut menus, &self.visual, &[MenuTag::GTMN_NewLookMenus(true)]) {
            return Err("cannot lay out the menus".into());
        }
        Ok(menus)
    }

    /// Gives every item the checkmark and the ghosting `state` asks for,
    /// then makes the menus the window's strip: what C does between
    /// `ClearMenuStrip` and `ResetMenuStrip`. The exclusive borrow says they
    /// are no window's strip now; drop the `Bar` that attached them first.
    pub fn attach<'w, 's: 'w>(&'s self, menus: &'w mut Menus<'s>, state: &MenuState) -> Option<Bar<'w, 's>> {
        for spec in layout::specs() {
            if let (Some(command), Some(number)) = (spec.entry.command(), spec.entry.command().and_then(menu_number)) {
                let mut item = menus.item_mut(number)?;
                let checked = if state.checked(command) == Some(true) { CHECKED } else { 0 };
                let enabled = if state.enabled(command) { ENABLED } else { 0 };
                item.set_flags(checked | enabled);
            }
        }
        let (intuition, menus): (_, &'w Menus<'s>) = (&self.libs.intuition, menus);
        // Menus that were never the window's are set; after that only flags changed.
        let strip = intuition.ResetMenuStrip(&self.window, menus).or_else(|| intuition.SetMenuStrip(&self.window, menus))?;
        Some(Bar { strip, menus })
    }

    /// The item of the strip with this menu number.
    pub fn item<'b>(&self, bar: &'b Bar<'_, '_>, number: u16) -> Option<MenuItem<'b>> {
        self.libs.intuition.ItemAddress(bar.menus, number)
    }

    fn item_flags(&self, bar: &Bar<'_, '_>, command: Command) -> Option<u16> {
        Some(self.item(bar, menu_number(command)?)?.flags())
    }

    /// True if the checkmarks in the strip are those `state` asks for. The
    /// user's picks move them too, so the strip itself is read.
    pub fn checks_match(&self, bar: &Bar<'_, '_>, state: &MenuState) -> bool {
        layout::specs().filter_map(|spec| spec.entry.command()).all(|command| match (state.checked(command), self.item_flags(bar, command)) {
            (Some(wanted), Some(flags)) => wanted == (flags & CHECKED != 0),
            (Some(_), None) => false,
            (None, _) => true,
        })
    }

    /// Ghosts the items `state` says cannot be used now and brings back
    /// those that can (`OffMenu`, `OnMenu`), where the strip differs.
    pub fn ghost(&self, bar: &Bar<'_, '_>, state: &MenuState) {
        let intuition = &self.libs.intuition;
        for command in layout::specs().filter_map(|spec| spec.entry.command()) {
            let (Some(number), Some(flags)) = (menu_number(command), self.item_flags(bar, command)) else { continue };
            match (state.enabled(command), flags & ENABLED != 0) {
                (true, false) => intuition.OnMenu(&bar.strip, number),
                (false, true) => intuition.OffMenu(&bar.strip, number),
                _ => continue,
            };
        }
    }

    /// The commands of a menu selection, which is a chain when the user
    /// picked several items in one go: `number` is the first, and each item
    /// names the next.
    pub fn picks(&self, bar: &Bar<'_, '_>, mut number: u16, events: &mut Vec<Event>) {
        while let Some(item) = self.item(bar, number) {
            events.extend(layout::command(item.user_data()).map(Event::Command));
            number = item.next_select();
        }
    }

    /// For the self-test: links the items with these menu numbers as
    /// Intuition links what the user picked in one go, and returns the
    /// number an `IDCMP_MENUPICK` would then carry. `None` if one is missing.
    pub fn link_picks(&self, bar: &Bar<'_, '_>, numbers: &[u16]) -> Option<u16> {
        for (index, &number) in numbers.iter().enumerate() {
            let item = self.item(bar, number)?;
            let next = numbers.get(index + 1).copied().unwrap_or(t::MENUNULL as u16);
            // L1 gap: nothing safe writes `NextSelect`; only Intuition sets it, when the user
            // picks items, so a chained pick cannot be staged without this write.
            // SAFETY: the item belongs to the live menus `bar` borrows, and `NextSelect` is a
            // UWORD of it. Intuition writes it only during a menu session, which needs a user
            // at the menus; the self-test runs unattended.
            unsafe { (&raw mut (*item.as_raw().as_ptr()).NextSelect).write_volatile(next) };
        }
        numbers.first().copied()
    }

    // ---- Gadgets ----

    /// Lays the window out for its present size, with or without the graph,
    /// and puts new gadgets in it where the layout has them: the C procedure
    /// of `CreateContext`, `CreateGadgetA`, `AddGList`, `RefreshGList` and
    /// `GT_RefreshWindow`. The list lives in `slot`; the one that was there,
    /// whose `Gadgets` the caller has dropped (the exclusive borrow says so),
    /// is freed and the window's inner area cleared first. The cycle gadget
    /// shows `page`; the list is empty and all drawing gone until the caller
    /// gives the rows back with `set_rows`. `None` if GadTools could not;
    /// the window is then of no use.
    pub fn dress<'w, 's: 'w>(&'s self, slot: &'w mut Option<GadgetList<'s>>, graph: bool, page: usize) -> Option<Gadgets<'w>> {
        let (gadtools, intuition) = (&self.libs.gadtools, &self.libs.intuition);
        let inner = self.inner();
        if slot.take().is_some() {
            self.system.gfx.EraseRect(&self.rp, inner.x, inner.y, inner.right(), inner.bottom());
            intuition.RefreshWindowFrame(&self.window);
        }
        let layout = Layout::new(&self.metrics, graph, inner);
        let list: &'w GadgetList<'s> = slot.insert(gadtools.CreateContext()?);
        let new_gadget = |part: Part, id: u16, text: Option<&'static CStr>, font: &'s FontSpec| {
            let area = layout.rect(part);
            NewGadget {
                ng_LeftEdge: area.x,
                ng_TopEdge: area.y,
                ng_Width: area.w,
                ng_Height: area.h,
                ng_GadgetText: text,
                ng_TextAttr: font.attr(),
                ng_GadgetID: id,
                ng_Flags: if text.is_some() { t::PLACETEXT_IN } else { 0 },
                ng_VisualInfo: &self.visual,
                ng_UserData: 0,
            }
        };
        let pages = Page::ALL.map(Page::label);
        let cycle = gadtools.CreateGadgetA(Kind::Cycle, list, &new_gadget(Part::Cycle, ID_CYCLE, None, &self.label_font), &[GadgetTag::GTCY_Labels(&pages), GadgetTag::GTCY_Active(page as u16)])?;
        let rows = gadtools.CreateGadgetA(
            Kind::ListView,
            list,
            &new_gadget(Part::List, ID_LIST, None, &self.fixed_spec),
            &[GadgetTag::GTLV_ReadOnly(true), GadgetTag::GTLV_ScrollWidth(layout::LIST_SCROLLER as u16)],
        )?;
        let update = gadtools.CreateGadgetA(Kind::Button, list, &new_gadget(Part::Update, ID_UPDATE, Some(UPDATE_LABEL), &self.label_font), &[])?;
        let attached = intuition.AddGList(&self.window, list, !0)?;
        intuition.RefreshGList(&attached);
        gadtools.GT_RefreshWindow(&attached);
        Some(Gadgets { attached, cycle, list: rows, update, layout, placed_in: inner, rows: 0 })
    }

    /// True if the window's inner area is no longer the one the gadgets
    /// were placed in. Intuition also sends a size event for a size it refused.
    pub fn outgrown(&self, gadgets: &Gadgets<'_>) -> bool {
        gadgets.placed_in != self.inner()
    }

    /// How many characters the titles and the rows have room for.
    pub fn columns(&self, gadgets: &Gadgets<'_>) -> usize {
        gadgets.layout.columns(&self.metrics)
    }

    /// How many characters the status line has room for.
    pub fn status_columns(&self, gadgets: &Gadgets<'_>) -> usize {
        (gadgets.layout.rect(Part::Status).w / self.metrics.cell.w).max(0) as usize
    }

    /// The row at the top of the list view; `None` before V39.
    pub fn list_top(&self, gadgets: &Gadgets<'_>) -> Option<u32> {
        let mut top = 0;
        (self.libs.gadtools.v39()?.GT_GetGadgetAttrsA(&gadgets.list, &gadgets.attached, &mut [GetTag::GTLV_Top(&mut top)]) == 1).then_some(top)
    }

    /// Shows `rows` in the list view, cut to the characters it has room
    /// for, with row `top` first, or the first row for `None`.
    pub fn set_rows(&self, gadgets: &mut Gadgets<'_>, rows: &[String], top: Option<u32>) {
        let columns = self.columns(gadgets);
        let texts: Vec<CString> = rows
            .iter()
            .map(|row| {
                let mut bytes = to_latin1(row);
                bytes.truncate(columns);
                bytes.retain(|byte| *byte != 0);
                CString::new(bytes).unwrap_or_default()
            })
            .collect();
        let labels: Vec<&CStr> = texts.iter().map(CString::as_c_str).collect();
        let top = top.unwrap_or(0).min(u16::MAX.into()) as u16;
        // The gadget list keeps its own copy of the rows.
        if self.libs.gadtools.GT_SetGadgetAttrsA(&gadgets.list, &gadgets.attached, &[GadgetTag::GTLV_Labels(&labels), GadgetTag::GTLV_Top(top)]) {
            gadgets.rows = rows.len();
        }
    }

    /// Scrolls the list view so that row `top` is its first.
    pub fn scroll_list(&self, gadgets: &Gadgets<'_>, top: u16) {
        self.libs.gadtools.GT_SetGadgetAttrsA(&gadgets.list, &gadgets.attached, &[GadgetTag::GTLV_Top(top)]);
    }

    /// What the gadgets are seen to be.
    pub fn shown(&self, gadgets: &Gadgets<'_>) -> Shown {
        let bounds = |gadget: &Gadget<'_>| Rect { x: gadget.left_edge(), y: gadget.top_edge(), w: gadget.width(), h: gadget.height() };
        let mut page = 0;
        let read = self.libs.gadtools.v39().map(|v39| v39.GT_GetGadgetAttrsA(&gadgets.cycle, &gadgets.attached, &mut [GetTag::GTCY_Active(&mut page)]));
        Shown {
            cycle: bounds(&gadgets.cycle),
            list: bounds(&gadgets.list),
            update: bounds(&gadgets.update),
            page: (read == Some(1)).then_some(page as usize),
            top: self.list_top(gadgets),
            rows: gadgets.rows,
        }
    }

    /// Makes the cycle gadget show the page with this index.
    pub fn set_page(&self, gadgets: &Gadgets<'_>, index: usize) {
        self.libs.gadtools.GT_SetGadgetAttrsA(&gadgets.cycle, &gadgets.attached, &[GadgetTag::GTCY_Active(index as u16)]);
    }

    // ---- Events ----

    /// Asks for an `Event::Tick` after `micros` microseconds; zero for none.
    pub fn set_interval(&self, micros: u32) {
        if micros == 0 { self.ticker.stop() } else { self.ticker.start(micros) }
    }

    /// Waits until something happens and returns all of it.
    pub fn wait(&self, bar: &Bar<'_, '_>, gadgets: &mut Gadgets<'_>) -> Vec<Event> {
        let signals = self.system.exec.Wait(self.window.signal_mask() | self.ticker.signal_mask() | t::SIGBREAKF_CTRL_C);
        let mut events = Vec::new();
        if signals & t::SIGBREAKF_CTRL_C != 0 {
            events.push(Event::Break);
        }
        if self.ticker.take() {
            events.push(Event::Tick);
        }
        self.events(bar, gadgets, &mut events);
        events
    }

    /// Takes what Intuition has sent to the window, without waiting.
    pub fn events(&self, bar: &Bar<'_, '_>, gadgets: &mut Gadgets<'_>, events: &mut Vec<Event>) {
        let gadtools = &self.libs.gadtools;
        loop {
            let Some(message) = gadtools.GT_GetIMsg(&gadgets.attached) else { break };
            let (class, code, id) = (message.class(), message.code(), message.gadget().map(|gadget| gadget.gadget_id()));
            gadtools.GT_ReplyIMsg(message);
            let event = match (class, id) {
                (t::IDCMP_CLOSEWINDOW, _) => Event::Close,
                (t::IDCMP_NEWSIZE, _) => Event::Resized,
                (t::IDCMP_REFRESHWINDOW, _) => {
                    // The pair brackets nothing: GadTools redraws its gadgets itself, and the
                    // program draws when it handles the event.
                    drop(gadtools.GT_BeginRefresh(&mut gadgets.attached));
                    Event::Redraw
                }
                (t::IDCMP_MENUPICK, _) => {
                    self.picks(bar, code, events);
                    continue;
                }
                (t::IDCMP_GADGETUP, Some(ID_CYCLE)) => Event::Page(code as usize),
                (t::IDCMP_GADGETUP, Some(ID_UPDATE)) => Event::Update,
                _ => continue,
            };
            if !events.contains(&event) {
                events.push(event);
            }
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
        if self.libs.intuition.EasyRequestArgs(&self.window, &request, None).is_err() {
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
        self.libs.gadtools.DrawBevelBoxA(&self.window, area.x, area.y, area.w, area.h, &[BevelTag::GT_VisualInfo(&self.visual), BevelTag::GTBB_Recessed()]);
    }

    /// The pen number of a pixel, for the self-test.
    pub fn pixel(&self, x: i16, y: i16) -> Option<u32> {
        self.system.gfx.ReadPixel(&self.rp, x, y)
    }

    pub fn pen_number(&self, pen: Pen) -> u32 {
        self.pen(pen).into()
    }
}
