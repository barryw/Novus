//! The settings window: a GadTools list of bindings, two string gadgets, a
//! row of buttons and a status line, placed by the tree in `layout` from
//! texts measured here, and the menu strip of `menus`.
//!
//! GadTools is used as C uses it, through the guards of `amiga-sys`. A guard
//! borrows what it is attached to, so a gadget list and the gadgets it has in
//! the window cannot be fields of one value, and neither can the menus and
//! their strip. [`Shell`] therefore owns what lasts as long as the window
//! (the window, the menus, what the gadgets hold), and [`Shell::drive`] is
//! the C event loop's outer half: it makes a gadget list for the window's
//! size, attaches the strip, and hands a [`Panel`] to the caller until the
//! window's size or a checkmark has to change.

use crate::config::{c_string, from_latin1};
pub use crate::layout::Control;
use crate::layout::{self, CONTROLS, Measured, Slot};
pub use crate::menus::{Command, MenuState};
use crate::menus::{BAR, Entry, TITLES};
use amiga_layout::{Rect, Size};
use amiga_sys::gadtools::{Gadget, GadgetList, GadgetTag, GetTag, Kind, MenuTag, Menus, NewGadget, NewMenu, VisualInfo};
use amiga_sys::graphics::RastPort;
use amiga_sys::intuition::{FULLMENUNUM, MenuStrip, Screen, TextAttr, Window, WindowGadgets, WindowTag};
use amiga_sys::types as t;
use amiga_sys::{Gadtools, Graphics, Intuition};
use std::collections::VecDeque;
use std::ffi::{CStr, CString};

const CHECKED: u16 = t::CHECKED as u16;
const ENABLED: u16 = t::ITEMENABLED as u16;

/// What the user did in the window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PanelEvent {
    /// The close gadget.
    Close,
    /// A gadget was used; for the list, with the number of the line chosen.
    Used(Control, u16),
    /// A menu item was picked.
    Menu(Command),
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
    /// The menus' titles, left to right.
    pub menus: [&'s CStr; TITLES],
    /// The menu items' labels, in the order of [`Command::ALL`].
    pub items: [&'s CStr; Command::ALL.len()],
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

/// The `NewMenu` array of the window's menus, as `CreateMenusA` takes it.
pub fn menu_array<'s>(text: &PanelText<'s>) -> Vec<NewMenu<'s>> {
    let label = |command: Command| text.items[command as usize - 1];
    let mut array: Vec<NewMenu<'s>> = BAR
        .iter()
        .map(|entry| match *entry {
            Entry::Title(title) => NewMenu::new(t::NM_TITLE as u8, text.menus[title], None, 0, 0, 0),
            Entry::Item(command, key) => NewMenu::new(t::NM_ITEM as u8, label(command), key, 0, 0, command as u32),
            Entry::Toggle(command) => NewMenu::new(t::NM_ITEM as u8, label(command), None, (t::CHECKIT | t::MENUTOGGLE) as u16, 0, command as u32),
            Entry::Bar => NewMenu::barlabel(t::NM_ITEM as u8),
        })
        .collect();
    array.push(NewMenu::END);
    array
}

/// The menu number of a command's item.
pub fn menu_number(command: Command) -> u16 {
    let (menu, item) = command.place();
    FULLMENUNUM(menu, item, t::NOSUB as u16)
}

/// Why the window did not open, or could not go on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PanelError {
    NoScreen,
    /// The gadgets' font is not in memory, or there is no memory to measure with.
    NoFont,
    NoVisualInfo,
    NoMenus,
    /// The screen has no room for the window at its smallest.
    TooSmall,
    NoWindow,
    NoGadgets,
}

/// What a string gadget and a line of the list show whole at least.
const FIELD: &[u8] = b"ctrl alt shift f10";

/// Opens the font GadTools opens for `font` and calls `measure` with its
/// height and with a function that gives the pixel width of a text in it.
/// `None` if the font is not in memory or there is no memory.
fn with_ruler<R>(graphics: &Graphics, font: TextAttr<'_>, measure: impl FnOnce(i16, &dyn Fn(&[u8]) -> i16) -> R) -> Option<R> {
    let font = graphics.OpenFont(font.ta_Name, font.ta_YSize, font.ta_Style, font.ta_Flags)?;
    let bitmap = graphics.InitBitMap(1, 16, 1)?;
    let port = graphics.InitRastPort(&bitmap)?;
    if !graphics.SetFont(&port, &font) {
        return None;
    }
    let line = graphics.TextExtent(&port, b"A")?.te_Height as i16;
    // A text too long to measure is wider than anything.
    Some(measure(line, &|text| graphics.TextLength(&port, text).unwrap_or(i16::MAX)))
}

/// The window and what does not change while it is open.
pub struct Frame<'v> {
    intuition: &'v Intuition,
    gadtools: &'v Gadtools,
    graphics: &'v Graphics,
    screen: &'v Screen<'v>,
    visual: &'v VisualInfo<'v>,
    window: Window<'v>,
    text: PanelText<'v>,
    /// The font of every gadget: the screen's, or the one asked for.
    font: TextAttr<'v>,
    measured: Measured,
}

impl<'v> Frame<'v> {
    /// The window, for requesters that belong to it.
    pub fn window(&self) -> &Window<'v> {
        &self.window
    }

    /// The area inside the window's borders now.
    pub fn inner(&self) -> Rect {
        let window = &self.window;
        Rect { x: window.border_left().into(), y: window.border_top().into(), w: window.inner_width(), h: window.inner_height() }
    }

    /// What the borders add to the inner area.
    fn border(&self) -> Size {
        Size { w: self.window.width() - self.window.inner_width(), h: self.window.height() - self.window.inner_height() }
    }

    /// The smallest inner area the gadgets fit in.
    pub fn min_size(&self) -> Size {
        layout::min(&self.measured)
    }

    /// The height of the gadgets' font.
    pub fn font_height(&self) -> i16 {
        self.measured.line
    }

    /// Where the tree puts every leaf in the inner area as it is now, or
    /// what is wrong with that.
    pub fn placed(&self) -> Result<Vec<(Slot, Rect)>, String> {
        layout::verify(&self.measured, self.inner())
    }

    /// Asks Intuition for another inner size, with the window at the top
    /// left of its screen, where there is most room. The gadgets are placed
    /// again when the window says it has the size.
    pub fn resize(&self, inner: Size) {
        let border = self.border();
        self.intuition.ChangeWindowBox(&self.window, 0, 0, inner.w + border.w, inner.h + border.h);
    }

    /// The largest inner size the window's borders leave on the screen.
    pub fn room(&self) -> Size {
        let border = self.border();
        Size { w: self.screen.width() - border.w, h: self.screen.height() - border.h }
    }

    /// The signal that says a message arrived, as a mask for `Wait`.
    pub fn signal_mask(&self) -> u32 {
        self.window.signal_mask()
    }

    /// True while the window is the active one.
    pub fn is_active(&self) -> bool {
        self.window.flags() & t::WFLG_WINDOWACTIVE != 0
    }

    /// Brings the window and its screen to the front and activates it.
    pub fn to_front(&self) {
        self.intuition.WindowToFront(&self.window);
        self.intuition.ScreenToFront(self.screen);
        // L1 gap: `ActivateWindow` has no safe method that takes a `Window`.
        // SAFETY: the window is open: the guard is alive.
        unsafe { self.intuition.ActivateWindow(self.window.as_raw()) };
    }

    /// As much of `status` as fits a text display `width` wide. GadTools
    /// before V39 does not clip what such a gadget shows.
    fn fitted(&self, status: &str, width: i16) -> CString {
        let mut bytes = c_string(status).into_bytes();
        let room = width - layout::TEXT.w;
        let fits = with_ruler(self.graphics, self.font, |_, measure| {
            let mut length = bytes.len();
            while length > 0 && measure(&bytes[..length]) > room {
                length -= 1;
            }
            length
        });
        bytes.truncate(fits.unwrap_or(0));
        CString::new(bytes).unwrap_or_default()
    }

    /// Makes the gadgets for the inner area as it is now, at the end of an
    /// empty list, with what `kept` says they hold. `None` without memory.
    fn build<'l>(&self, list: &'l GadgetList<'v>, kept: &mut Kept) -> Option<[Gadget<'l>; CONTROLS.len()]> {
        let area = self.inner();
        let rects = layout::tree(&self.measured).rects(area);
        kept.status_width = layout::rect_of(&rects, Slot::Gadget(Control::Status)).map_or(0, |rect| rect.w);
        kept.shown = self.fitted(&kept.status, kept.status_width);
        let (hotkey, action) = (c_string(&kept.strings[0]), c_string(&kept.strings[1]));
        let rows: Vec<&CStr> = kept.rows.iter().map(CString::as_c_str).collect();
        let selected = kept.selected.filter(|&line| line < rows.len()).map(|line| line as u16);
        let mut gadgets = Vec::new();
        for control in CONTROLS {
            let rect = layout::rect_of(&rects, Slot::Gadget(control))?;
            let mut tags = Vec::new();
            let kind = match control {
                Control::List => {
                    tags.extend([GadgetTag::GTLV_Labels(&rows), GadgetTag::GTLV_ShowSelected()]);
                    // ponytail: the selected line is kept, and from V39 kept
                    // in view; how far the list was scrolled is not.
                    if let Some(line) = selected {
                        tags.extend([GadgetTag::GTLV_Selected(Some(line)), GadgetTag::GTLV_MakeVisible(line)]);
                    }
                    Kind::ListView
                }
                Control::Hotkey => {
                    tags.extend([GadgetTag::GTST_MaxChars(127), GadgetTag::GTST_String(&hotkey)]);
                    Kind::String
                }
                Control::Action => {
                    tags.extend([GadgetTag::GTST_MaxChars(255), GadgetTag::GTST_String(&action)]);
                    Kind::String
                }
                Control::Status => {
                    tags.extend([GadgetTag::GTTX_Text(&kept.shown), GadgetTag::GTTX_Border(true)]);
                    Kind::Text
                }
                _ => Kind::Button,
            };
            let new = NewGadget {
                ng_LeftEdge: rect.x,
                ng_TopEdge: rect.y,
                ng_Width: rect.w,
                ng_Height: rect.h,
                ng_GadgetText: self.text.label(control),
                ng_TextAttr: self.font,
                ng_GadgetID: control as u16,
                ng_Flags: if kind == Kind::Button { t::PLACETEXT_IN } else { t::PLACETEXT_LEFT },
                ng_VisualInfo: self.visual,
                ng_UserData: 0,
            };
            gadgets.push(self.gadtools.CreateGadgetA(kind, list, &new, &tags)?);
        }
        kept.built = area;
        gadgets.try_into().ok()
    }

    /// The window has no gadgets: answers what is at its port, which may
    /// name a gadget that is freed, and clears what the gadgets drew.
    fn clear(&self, menus: &Menus<'_>, kept: &mut Kept) {
        while let Some(message) = self.window.get_msg() {
            match message.class() {
                t::IDCMP_CLOSEWINDOW => kept.queue.push_back(PanelEvent::Close),
                t::IDCMP_MENUPICK => picked(self.intuition, menus, message.code(), &mut kept.queue),
                _ => {}
            }
        }
        let area = self.inner();
        // L1 gap: there is no safe `RastPort` of a `Window`.
        // SAFETY: the RastPort is the open window's: it has a layer, a
        // bitmap and the font Intuition gave it, none of which goes before
        // the window does, and no pattern or area structures. This is its
        // only guard.
        let port = unsafe { RastPort::from_raw(self.graphics, self.window.rast_port()) };
        self.graphics.EraseRect(&port, area.x, area.y, area.right(), area.bottom());
    }
}

/// Puts the commands of a menu pick in `queue`: the item `code` names and
/// every item the user picked after it in the same go (`NextSelect`). A
/// ghosted item is not a command.
fn picked(intuition: &Intuition, menus: &Menus<'_>, mut code: u16, queue: &mut VecDeque<PanelEvent>) {
    // No chain is longer than the strip has items.
    for _ in 0..BAR.len() {
        let Some(item) = intuition.ItemAddress(menus, code) else { return };
        if let Some(command) = Command::from_id(item.user_data()).filter(|_| item.flags() & ENABLED != 0) {
            queue.push_back(PanelEvent::Menu(command));
        }
        code = item.next_select();
    }
}

/// What the window keeps while its gadgets are made anew.
struct Kept {
    rows: Vec<CString>,
    selected: Option<usize>,
    /// What the two string gadgets held when they were last freed.
    strings: [String; 2],
    /// The status line, and as much of it as its gadget is wide enough for.
    status: String,
    shown: CString,
    status_width: i16,
    /// The inner area the gadgets were last placed in.
    built: Rect,
    /// How many times the gadgets were made.
    builds: u32,
    /// Which menu items are ghosted and checked.
    menu: MenuState,
    /// What the user did that nobody has been told yet.
    queue: VecDeque<PanelEvent>,
}

/// Why a [`Panel`] has to go before its user can go on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stop {
    /// The window has another size: the gadgets are made again.
    Resize,
    /// A checkmark is not what it should be: the strip is taken off the
    /// window, changed and put back.
    Recheck,
}

/// The settings window with its menus, closed when dropped.
pub struct Shell<'v> {
    frame: Frame<'v>,
    menus: Menus<'v>,
    kept: Kept,
}

impl<'v> std::ops::Deref for Shell<'v> {
    type Target = Frame<'v>;

    fn deref(&self) -> &Frame<'v> {
        &self.frame
    }
}

/// Opens the settings window on the default public screen, showing `items`,
/// and calls `scope` with it. The gadgets use the screen's font, or the font
/// in memory named by `face`.
pub fn with_shell<R>(intuition: &Intuition, gadtools: &Gadtools, graphics: &Graphics, text: &PanelText<'_>, face: Option<(&CStr, u16)>, items: &[String], scope: impl FnOnce(&mut Shell<'_>) -> R) -> Result<R, PanelError> {
    // In the order C makes them, and each freed before what it was made from.
    let screen = intuition.LockPubScreen(None).ok_or(PanelError::NoScreen)?;
    let visual = gadtools.GetVisualInfoA(&screen).ok_or(PanelError::NoVisualInfo)?;
    let bar = menu_array(text);
    let mut shell = Shell::open(intuition, gadtools, graphics, &screen, &visual, &bar, text, face, items)?;
    Ok(scope(&mut shell))
}

impl<'v> Shell<'v> {
    /// Opens the window on a locked public screen and makes its menus.
    #[allow(clippy::too_many_arguments)]
    pub fn open(intuition: &'v Intuition, gadtools: &'v Gadtools, graphics: &'v Graphics, screen: &'v Screen<'v>, visual: &'v VisualInfo<'v>, bar: &'v [NewMenu<'v>], text: &PanelText<'v>, face: Option<(&'v CStr, u16)>, items: &[String]) -> Result<Self, PanelError> {
        let font = match face {
            Some((name, size)) => TextAttr { ta_Name: name, ta_YSize: size, ta_Style: 0, ta_Flags: 0 },
            None => screen.font().ok_or(PanelError::NoFont)?,
        };
        let measured = with_ruler(graphics, font, |line, width| {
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
        .ok_or(PanelError::NoFont)?;
        let (least, opening) = (layout::min(&measured), layout::opening(&measured));
        if least.w > 4096 || opening.h > 4096 {
            return Err(PanelError::TooSmall);
        }
        let mut menus = gadtools.CreateMenusA(bar, &[]).map_err(|_| PanelError::NoMenus)?;
        if !gadtools.LayoutMenusA(&mut menus, visual, &[MenuTag::GTMN_NewLookMenus(true)]) {
            return Err(PanelError::NoMenus);
        }
        let idcmp = t::IDCMP_CLOSEWINDOW | t::IDCMP_REFRESHWINDOW | t::IDCMP_NEWSIZE | t::IDCMP_MENUPICK | t::LISTVIEWIDCMP | t::STRINGIDCMP | t::BUTTONIDCMP;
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
                WindowTag::NewLookMenus(true),
                WindowTag::IDCMP(idcmp),
            ])
            .ok_or(PanelError::NoWindow)?;
        let frame = Frame { intuition, gadtools, graphics, screen, visual, window, text: *text, font, measured };
        // The borders are known only now, so the limits are set here and
        // not with WA_MinWidth and WA_MinHeight. A screen too small for the
        // window gave it less than it asked for.
        let (inner, border) = (frame.inner(), frame.border());
        if inner.w < least.w || inner.h < least.h || !intuition.WindowLimits(&frame.window, (least.w + border.w) as u16, (least.h + border.h) as u16, !0, !0) {
            return Err(PanelError::TooSmall);
        }
        let kept = Kept {
            rows: items.iter().map(|item| c_string(item)).collect(),
            selected: None,
            strings: [String::new(), String::new()],
            status: String::new(),
            shown: CString::default(),
            status_width: 0,
            built: Rect::default(),
            builds: 0,
            menu: MenuState::default(),
            queue: VecDeque::new(),
        };
        Ok(Self { frame, menus, kept })
    }

    /// The inner area the gadgets were last placed in.
    pub fn built(&self) -> Rect {
        self.kept.built
    }

    /// How many times the gadgets were made.
    pub fn builds(&self) -> u32 {
        self.kept.builds
    }

    /// Says which menu items are ghosted and checked when the strip is next
    /// attached; [`Panel::set_menu`] changes them while it is.
    pub fn set_menu(&mut self, state: MenuState) {
        self.kept.menu = state;
    }

    /// Gives every toggle the checkmark `state` says, as C does it between
    /// `ClearMenuStrip` and `ResetMenuStrip`. False if an item is missing.
    fn check(menus: &mut Menus<'v>, state: MenuState) -> bool {
        Command::ALL.into_iter().filter(|command| command.is_toggle()).all(|command| {
            menus.item_mut(menu_number(command)).is_some_and(|mut item| {
                let flags = item.flags();
                item.set_flags(if state.checked & command.bit() != 0 { flags | CHECKED } else { flags & !CHECKED });
                true
            })
        })
    }

    /// Puts the gadgets and the menu strip in the window and calls `user`
    /// with them, again and again, until it has a result; then takes them
    /// out again. Between two calls the gadgets are made anew if the window
    /// has another size, and the strip is taken off and put back if a
    /// checkmark has to change: `user` returns `None` to let that happen.
    pub fn drive<R>(&mut self, mut user: impl FnMut(&mut Panel<'_, '_, 'v>) -> Option<R>) -> Result<R, PanelError> {
        let Self { frame, menus, kept } = self;
        let frame: &Frame<'v> = frame;
        let (intuition, gadtools): (&'v Intuition, &'v Gadtools) = (frame.intuition, frame.gadtools);
        loop {
            // One set of gadgets, for the size the window has now.
            if kept.builds > 0 {
                frame.clear(menus, kept);
            }
            let list = gadtools.CreateContext().ok_or(PanelError::NoGadgets)?;
            let handles = frame.build(&list, kept).ok_or(PanelError::NoGadgets)?;
            let mut gadgets = intuition.AddGList(&frame.window, &list, !0).ok_or(PanelError::NoGadgets)?;
            intuition.RefreshGList(&gadgets);
            gadtools.GT_RefreshWindow(&gadgets);
            if kept.builds > 0 {
                // The old gadgets may have been drawn over a border that moved in.
                intuition.RefreshWindowFrame(&frame.window);
                // All of the window was drawn just now; this forgets the
                // damage whose refresh message was answered unread.
                drop(gadtools.GT_BeginRefresh(&mut gadgets));
            }
            kept.builds += 1;
            let result = loop {
                // One attachment of the menus, with their checkmarks set before.
                if !Self::check(menus, kept.menu) {
                    return Err(PanelError::NoMenus);
                }
                let strip = intuition.ResetMenuStrip(&frame.window, menus).or_else(|| intuition.SetMenuStrip(&frame.window, menus)).ok_or(PanelError::NoMenus)?;
                let mut panel = Panel { frame, gadgets: &mut gadgets, handles: &handles, strip, menus, kept, stop: None };
                panel.set_menu(panel.kept.menu);
                let (result, stop) = loop {
                    if let Some(result) = user(&mut panel) {
                        break (Some(result), None);
                    }
                    if panel.stop.is_some() {
                        break (None, panel.stop);
                    }
                };
                panel.kept.strings = [panel.text(Control::Hotkey), panel.text(Control::Action)];
                intuition.ClearMenuStrip(panel.strip);
                if result.is_some() || stop == Some(Stop::Resize) {
                    break result;
                }
            };
            intuition.RemoveGList(gadgets);
            gadtools.FreeGadgets(list);
            if let Some(result) = result {
                return Ok(result);
            }
        }
    }
}

/// The settings window with its gadgets and its menu strip attached: what
/// [`Shell::drive`] hands to its caller.
pub struct Panel<'e, 'g, 'v> {
    frame: &'e Frame<'v>,
    /// The gadget list in the window, which outlives the strip's attachment.
    gadgets: &'e mut WindowGadgets<'g>,
    /// The gadgets in the order of [`CONTROLS`].
    handles: &'e [Gadget<'g>; CONTROLS.len()],
    strip: MenuStrip<'e>,
    menus: &'e Menus<'v>,
    kept: &'e mut Kept,
    stop: Option<Stop>,
}

impl<'v> Panel<'_, '_, 'v> {
    /// The window.
    pub fn frame(&self) -> &Frame<'v> {
        self.frame
    }

    /// True when the caller of [`Shell::drive`] must return `None` before
    /// it waits: the gadgets or the strip are about to be replaced.
    pub fn stopping(&self) -> bool {
        self.stop.is_some()
    }

    fn gadget(&self, control: Control) -> &Gadget<'_> {
        &self.handles[control as usize - 1]
    }

    /// Where a gadget is in the window, as the gadget itself says.
    pub fn gadget_box(&self, control: Control) -> Rect {
        let gadget = self.gadget(control);
        Rect { x: gadget.left_edge(), y: gadget.top_edge(), w: gadget.width(), h: gadget.height() }
    }

    /// Changes attributes of one gadget and redraws it.
    fn set(&self, control: Control, tags: &[GadgetTag<'_>]) -> bool {
        self.frame.gadtools.GT_SetGadgetAttrsA(self.gadget(control), self.gadgets, tags)
    }

    /// A menu pick with this menu number arrived: its commands are the next
    /// events.
    pub fn pick(&mut self, code: u16) {
        picked(self.frame.intuition, self.menus, code, &mut self.kept.queue);
    }

    /// Takes the next thing the user did from the window's port. Refreshes
    /// and the events GadTools uses itself are dealt with here.
    pub fn next_event(&mut self) -> Option<PanelEvent> {
        loop {
            if let Some(event) = self.kept.queue.pop_front() {
                return Some(event);
            }
            if self.stop == Some(Stop::Resize) {
                // The gadgets are about to be freed: what is at the port is
                // answered when they are.
                return None;
            }
            let (class, code, id) = {
                let message = self.frame.gadtools.GT_GetIMsg(self.gadgets)?;
                (message.class(), message.code(), message.gadget().map(|gadget| gadget.gadget_id()))
            };
            match class {
                t::IDCMP_CLOSEWINDOW => return Some(PanelEvent::Close),
                t::IDCMP_REFRESHWINDOW => drop(self.frame.gadtools.GT_BeginRefresh(self.gadgets)),
                t::IDCMP_NEWSIZE if self.frame.inner() != self.kept.built => self.stop = Some(Stop::Resize),
                t::IDCMP_MENUPICK => self.pick(code),
                t::IDCMP_GADGETUP => {
                    if let Some(&control) = CONTROLS.iter().find(|&&known| Some(known as u16) == id) {
                        if control == Control::List {
                            self.kept.selected = Some(code.into());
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
        let rows: Vec<CString> = items.iter().map(|item| c_string(item)).collect();
        let refs: Vec<&CStr> = rows.iter().map(CString::as_c_str).collect();
        let selected = selected.filter(|&line| line < rows.len());
        let mut tags = vec![GadgetTag::GTLV_Labels(&refs)];
        match selected {
            Some(line) => tags.push(GadgetTag::GTLV_Selected(Some(line as u16))),
            // Before V39 a list cannot be told to select nothing.
            None if self.frame.gadtools.v39().is_some() => tags.push(GadgetTag::GTLV_Selected(None)),
            None => {}
        }
        self.set(Control::List, &tags);
        drop(refs);
        self.kept.rows = rows;
        self.kept.selected = selected;
    }

    /// The line selected in the list, as the panel was last told.
    pub fn selected(&self) -> Option<usize> {
        self.kept.selected
    }

    /// The line the list gadget has selected, as the gadget itself says.
    /// `None` before V39, where a gadget cannot be asked.
    pub fn list_state(&self) -> Option<Option<usize>> {
        let v39 = self.frame.gadtools.v39()?;
        let mut line = 0;
        (v39.GT_GetGadgetAttrsA(self.gadget(Control::List), self.gadgets, &mut [GetTag::GTLV_Selected(&mut line)]) == 1).then(|| (line as u16 != u16::MAX).then_some((line as u16).into()))
    }

    /// What a string gadget holds.
    pub fn text(&self, control: Control) -> String {
        assert!(matches!(control, Control::Hotkey | Control::Action));
        let mut buffer = [0; 257];
        self.gadget(control).string(&mut buffer).map_or_else(String::new, |text| from_latin1(text.to_bytes()))
    }

    /// Puts text in a string gadget.
    pub fn set_text(&self, control: Control, text: &str) {
        assert!(matches!(control, Control::Hotkey | Control::Action));
        self.set(control, &[GadgetTag::GTST_String(&c_string(text))]);
    }

    /// Gives a string gadget the keyboard. False if Intuition will not, as
    /// when the window is not the active one.
    pub fn activate(&self, control: Control) -> bool {
        assert!(matches!(control, Control::Hotkey | Control::Action));
        // L1 gap: `ActivateGadget` has no safe method that takes a `Gadget`
        // and the `WindowGadgets` it is in.
        // SAFETY: the gadget is an enabled string gadget of the list that
        // `self.gadgets` keeps in the open window, in no requester.
        unsafe { self.frame.intuition.ActivateGadget(self.gadget(control).as_raw(), self.frame.window.as_raw(), None::<std::ptr::NonNull<t::Requester>>) }
    }

    /// Shows a line of text at the bottom of the window: all of it that the
    /// window is wide enough for.
    pub fn set_status(&mut self, text: &str) {
        self.kept.status = text.to_string();
        self.kept.shown = self.frame.fitted(text, self.kept.status_width);
        self.set(Control::Status, &[GadgetTag::GTTX_Text(&self.kept.shown)]);
    }

    /// The status line as the window shows it now.
    pub fn status_shown(&self) -> String {
        from_latin1(self.kept.shown.to_bytes())
    }

    /// The inner area the gadgets are placed in.
    pub fn built(&self) -> Rect {
        self.kept.built
    }

    /// The command of the item a menu number names, as the item itself says.
    pub fn command_at(&self, number: u16) -> Option<Command> {
        Command::from_id(self.frame.intuition.ItemAddress(self.menus, number)?.user_data())
    }

    /// True if the window's menu strip is these menus, as the window itself
    /// says. For the self-test.
    pub fn strip_attached(&self) -> bool {
        // L1 gap: a `Window` does not say which menus are its strip.
        // SAFETY: the window is open; one pointer is read and only compared.
        unsafe { (*self.frame.window.as_raw().as_ptr()).MenuStrip == self.menus.as_raw().as_ptr() }
    }

    /// Makes `next` the item picked after `first` in the same go, as
    /// Intuition does when the user picks several; `None` ends the chain.
    /// For the self-test: only a user at the mouse makes a real one.
    pub fn chain(&self, first: Command, next: Option<Command>) {
        let Some(item) = self.frame.intuition.ItemAddress(self.menus, menu_number(first)) else { return };
        // L1 gap: nothing but the user links menu items.
        // SAFETY: the item is alive: its menus are borrowed. Intuition
        // writes this word only while the user picks from the menus, which
        // nobody does while the self-test runs, and the program reads it
        // only in `picked`, on this task.
        unsafe { (*item.as_raw().as_ptr()).NextSelect = next.map_or(t::MENUNULL as u16, menu_number) };
    }

    /// The `Flags` of a command's menu item as Intuition has them now.
    pub fn item_flags(&self, command: Command) -> Option<u16> {
        self.frame.intuition.ItemAddress(self.menus, menu_number(command)).map(|item| item.flags())
    }

    /// Says which menu items can be used now and which toggles are on. An
    /// item that changes is ghosted or made available at once (`OffMenu`,
    /// `OnMenu`). A checkmark can only change while the strip is off the
    /// window, so for that the panel stops: see [`Panel::stopping`].
    pub fn set_menu(&mut self, state: MenuState) {
        self.kept.menu = state;
        for command in Command::ALL {
            let (Some(flags), bit, number) = (self.item_flags(command), command.bit(), menu_number(command)) else { continue };
            let wanted = state.off & bit == 0;
            if (flags & ENABLED != 0) != wanted {
                let intuition = self.frame.intuition;
                let _ = if wanted { intuition.OnMenu(&self.strip, number) } else { intuition.OffMenu(&self.strip, number) };
            }
            if command.is_toggle() && (flags & CHECKED != 0) != (state.checked & bit != 0) && self.stop.is_none() {
                self.stop = Some(Stop::Recheck);
            }
        }
    }
}
