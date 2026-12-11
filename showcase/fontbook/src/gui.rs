//! The window: a list of font families, three tabs, the controls for size,
//! style and sample text, and the page the chosen tab draws. All of it is
//! ReAction objects from `boopsi.rs`; this module decides what they do.

use crate::boopsi::{self, Child, Classes, Event, Value};
use crate::fonts::{self, FSF_BOLD, FSF_ITALIC, FSF_UNDERLINED, Family, Snapshot};
use crate::render::{self, Look, Tab, View};
use crate::sys::{self, Libs};
use amiga_sys::gadtools::{MenuItem, MenuTag, Menus, NewMenu, VisualInfo};
use amiga_sys::intuition::{Attr, BoxAttr, EasyStruct, FULLMENUNUM, Handle, Labels, Method, Object, ObjectTag, Orientation, Screen, StringAttr};
use amiga_sys::types as t;
use amiga_sys::wb::{AppIcon, AppPort};
use std::ffi::CStr;

pub const GID_LIST: u16 = 1;
pub const GID_TABS: u16 = 2;
pub const GID_SIZES: u16 = 3;
pub const GID_SIZE: u16 = 4;
pub const GID_SLIDER: u16 = 5;
pub const GID_BOLD: u16 = 6;
pub const GID_ITALIC: u16 = 7;
pub const GID_UNDERLINE: u16 = 8;
pub const GID_TEXT: u16 = 9;
pub const GID_PREVIEW: u16 = 10;
pub const GID_FILE: u16 = 11;
pub const GID_EXPORT: u16 = 12;
pub const GID_PRINT: u16 = 13;

/// The menu commands: the `nm_UserData` of each item, which a pick is known by.
pub mod command {
    pub const SAVE_AS: u32 = 1;
    pub const PRINT: u32 = 2;
    pub const ABOUT: u32 = 3;
    pub const QUIT: u32 = 4;
    pub const ICONIFY: u32 = 5;
    pub const SAVE_SETTINGS: u32 = 6;
    /// Specimen; the next two are Character Map and Details.
    pub const TAB: u32 = 10;
    /// Bold; the next two are Italic and Underline.
    pub const STYLE: u32 = 20;
    /// Sort by the first column; the next three are the other columns.
    pub const SORT: u32 = 30;
    pub const REVERSED: u32 = 40;
    /// How many items have a command.
    pub const COUNT: usize = 17;
}
use command::*;

const TITLE: u8 = t::NM_TITLE as u8;
const ITEM: u8 = t::NM_ITEM as u8;
const SUB: u8 = t::NM_SUB as u8;
const CHECKED: u16 = t::CHECKED as u16;
const ENABLED: u16 = t::ITEMENABLED as u16;
/// One of several: checking it unchecks the items of its `nm_MutualExclude`.
const ONE_OF: u16 = t::CHECKIT as u16;
const TOGGLE: u16 = (t::CHECKIT | t::MENUTOGGLE) as u16;

/// The menus, in the Style Guide's order: Project, the program's own, Settings.
static MENU: [NewMenu<'static>; 29] = [
    NewMenu::new(TITLE, c"Project", None, 0, 0, 0),
    NewMenu::new(ITEM, c"Save As...", Some(c"A"), 0, 0, SAVE_AS),
    NewMenu::barlabel(ITEM),
    NewMenu::new(ITEM, c"Print", Some(c"P"), 0, 0, PRINT),
    NewMenu::barlabel(ITEM),
    NewMenu::new(ITEM, c"About...", None, 0, 0, ABOUT),
    NewMenu::barlabel(ITEM),
    NewMenu::new(ITEM, c"Quit Fontbook...", Some(c"Q"), 0, 0, QUIT),
    NewMenu::new(TITLE, c"View", None, 0, 0, 0),
    NewMenu::new(ITEM, c"Specimen", Some(c"1"), ONE_OF | CHECKED, 0b110, TAB),
    NewMenu::new(ITEM, c"Character Map", Some(c"2"), ONE_OF, 0b101, TAB + 1),
    NewMenu::new(ITEM, c"Details", Some(c"3"), ONE_OF, 0b011, TAB + 2),
    NewMenu::barlabel(ITEM),
    NewMenu::new(ITEM, c"Bold", None, TOGGLE, 0, STYLE),
    NewMenu::new(ITEM, c"Italic", None, TOGGLE, 0, STYLE + 1),
    NewMenu::new(ITEM, c"Underline", None, TOGGLE, 0, STYLE + 2),
    NewMenu::barlabel(ITEM),
    NewMenu::new(ITEM, c"Sort By", None, 0, 0, 0),
    NewMenu::new(SUB, c"Family", None, ONE_OF | CHECKED, 0b1110, SORT),
    NewMenu::new(SUB, c"Sizes", None, ONE_OF, 0b1101, SORT + 1),
    NewMenu::new(SUB, c"Kind", None, ONE_OF, 0b1011, SORT + 2),
    NewMenu::new(SUB, c"Style", None, ONE_OF, 0b0111, SORT + 3),
    NewMenu::barlabel(SUB),
    NewMenu::new(SUB, c"Reversed", None, TOGGLE, 0, REVERSED),
    NewMenu::barlabel(ITEM),
    NewMenu::new(ITEM, c"Iconify", Some(c"I"), 0, 0, ICONIFY),
    NewMenu::new(TITLE, c"Settings", None, 0, 0, 0),
    NewMenu::new(ITEM, c"Save Settings", None, 0, 0, SAVE_SETTINGS),
    NewMenu::END,
];

/// What About... shows: the name and the version.
pub const ABOUT_TEXT: &CStr = match CStr::from_bytes_with_nul(concat!("Fontbook ", env!("CARGO_PKG_VERSION"), "\nA font browser and specimen printer.\nWritten in Rust with the Novus toolchain.\0").as_bytes()) {
    Ok(text) => text,
    Err(_) => panic!("the About text has a NUL inside"),
};

const PREFS: &CStr = c"fontbook.prefs";

/// Why there is no window.
pub enum Unavailable {
    /// A ReAction class is missing: the system is older than AmigaOS 3.2.
    Classes(amiga_sys::OpenError),
    Failed(String),
}

/// The text of the saved window position, from `ENV:fontbook.prefs`.
pub fn saved_prefs(libs: &Libs) -> Option<String> {
    let mut buffer = [0u8; 80];
    let length = amiga_sys::dos::without_requesters(|| libs.dos.GetVar(PREFS, &mut buffer, t::GVF_GLOBAL_ONLY)).ok()?;
    Some(fonts::latin1(&buffer[..length]))
}

/// Saves the text to `ENV:` and `ENVARC:`, or to `ENV:` alone if there is
/// no `ENVARC:`; `None` deletes it.
pub fn save_prefs(libs: &Libs, text: Option<&str>) -> Result<(), String> {
    amiga_sys::dos::without_requesters(|| match text {
        Some(text) => {
            let save = |flags| libs.dos.SetVar(PREFS, text.as_bytes(), flags);
            save(t::GVF_GLOBAL_ONLY | t::GVF_SAVE_VAR).or_else(|_| save(t::GVF_GLOBAL_ONLY))
        }
        None => libs.dos.DeleteVar(PREFS, t::GVF_GLOBAL_ONLY | t::GVF_SAVE_VAR).or_else(|_| libs.dos.DeleteVar(PREFS, t::GVF_GLOBAL_ONLY)),
    })
    .map_err(|error| format!("cannot save the window position: {error}"))
}

/// Where the window was last snapshot: the preferences file, or failing
/// that the `LEFT`, `TOP`, `WIDTH` and `HEIGHT` tool types of the program's icon.
pub fn saved_snapshot(libs: &Libs) -> Option<Snapshot> {
    saved_prefs(libs).and_then(|text| Snapshot::parse(&text)).or_else(|| {
        let icon = libs.icon.as_ref()?;
        let object = icon.GetDiskObject(c"PROGDIR:fontbook")?;
        let field = |name: &CStr| Some(format!("{}={}", name.to_str().ok()?, icon.FindToolType(&object, name)?.to_str().ok()?));
        Snapshot::parse(&[field(c"LEFT")?, field(c"TOP")?, field(c"WIDTH")?, field(c"HEIGHT")?].join(" "))
    })
}

/// Builds the gadgets and the menus, runs `run` with them, and frees everything.
pub fn with_gui<R>(libs: &Libs, families: &[Family], run: impl FnOnce(&mut App<'_>) -> R) -> Result<R, Unavailable> {
    let failed = |what: &str| Unavailable::Failed(what.into());
    let classes = Classes::open(&libs.intuition).map_err(Unavailable::Classes)?;
    let gadtools = amiga_sys::Gadtools::open(39).map_err(|error| Unavailable::Failed(error.to_string()))?;
    let screen = libs.intuition.LockPubScreen(None).ok_or_else(|| failed("there is no public screen to open on"))?;
    // Where Workbench says that the icon of the hidden window was double-clicked.
    let port = libs.exec.CreateMsgPort().and_then(AppPort::new).ok_or_else(|| failed("no memory for a message port"))?;
    let visual = gadtools.GetVisualInfoA(&screen).ok_or_else(|| failed("no memory for the menus"))?;
    let menus = gadtools.CreateMenusA(&MENU, &[]).map_err(|code| Unavailable::Failed(format!("cannot create the menus: GadTools error {code}")))?;
    // The last made goes first: the window object closes its window, freeing the strip, and disposes of its gadgets before the rest goes.
    let mut app = App::build(libs, &classes, &screen, &gadtools, &visual, &port, menus, families).ok_or_else(|| failed("cannot create the window and its gadgets"))?;
    Ok(run(&mut app))
}

pub const CANNOT_OPEN: &str = "cannot open the window: the screen may be too small for it";
const NO_MENUS: &str = "the menus are gone";
const CANNOT_ATTACH: &str = "cannot attach the menus to the window";

/// What the event loop does after an event.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Flow {
    Stay,
    Quit,
    Iconify,
}

/// The program: the window object, the handles of the gadgets it owns, the
/// menus and what they show. The gadgets are ReAction objects from
/// `boopsi.rs`; this type decides what they and the menu items do. The
/// menus are the open window's strip, which the window's guard owns; while
/// the window is closed they wait in `menus`.
pub struct App<'t> {
    libs: &'t Libs,
    classes: &'t Classes<'t>,
    screen: &'t Screen<'t>,
    gadtools: &'t amiga_sys::Gadtools,
    visual: &'t VisualInfo<'t>,
    port: &'t AppPort<'t>,
    pub window: Object<'t>,
    menus: Option<Menus<'t>>,
    list: Handle,
    tabs: Handle,
    sizes: Handle,
    size: Handle,
    slider: Handle,
    styles: [(Handle, u8); 3],
    text: Handle,
    preview: Handle,
    file: Handle,
    families: &'t [Family],
    look: Look,
    /// Each command and the menu number of its item, read from the menus themselves.
    numbers: Vec<(u32, u16)>,
    /// The column the list is sorted by, and whether in reverse.
    sort: (u32, bool),
    pub view: View,
    /// What last went wrong, for the user and for the self-test.
    pub fault: Option<String>,
    /// Nobody is there to answer a requester: About... prints its text and
    /// Save As... takes the file name as it stands.
    pub unattended: bool,
}

/// Each command of `menus` with the menu number of its item.
fn numbers(libs: &Libs, menus: &Menus<'_>) -> Vec<(u32, u16)> {
    let mut found = Vec::new();
    let mut note = |number: u16| libs.intuition.ItemAddress(menus, number).map(|item| found.extend((item.user_data() != 0).then_some((item.user_data(), number)))).is_some();
    for menu in 0..31 {
        for item in 0..63 {
            if !note(FULLMENUNUM(menu, item, t::NOSUB as u16)) {
                break;
            }
            (0..31).all(|sub| note(FULLMENUNUM(menu, item, sub)));
        }
    }
    found
}

/// Gives every item of detached menus the `ITEMENABLED` and `CHECKED` flags of `wanted`.
fn mark(menus: &mut Menus<'_>, wanted: &[(u16, bool, bool)]) {
    for &(number, enabled, checked) in wanted {
        if let Some(mut item) = menus.item_mut(number) {
            item.set_enabled(enabled);
            item.set_checked(checked);
        }
    }
}

impl<'t> App<'t> {
    #[allow(clippy::too_many_arguments)]
    fn build(libs: &'t Libs, classes: &'t Classes<'t>, screen: &'t Screen<'t>, gadtools: &'t amiga_sys::Gadtools, visual: &'t VisualInfo<'t>, port: &'t AppPort<'t>, menus: Menus<'t>, families: &'t [Family]) -> Option<Self> {
        let view = View::new(families.first().cloned());
        let rows: Vec<Vec<String>> = families.iter().map(|family| vec![family.name.clone(), family.sizes_text(), family.kind_text().into(), fonts::style_text(family.style)]).collect();
        let list = classes.listbrowser(GID_LIST, &[(c"Family", 36), (c"Sizes", 34), (c"Kind", 12), (c"Style", 18)], &rows)?;
        let tabs = classes.clicktab(GID_TABS, &Tab::NAMES)?;
        let sizes = classes.chooser(GID_SIZES, &[], 0)?;
        let size = classes.integer(GID_SIZE, view.size as i32, 4, sys::MAX_SIZE as i32)?;
        let slider = classes.slider(GID_SLIDER, view.size.min(100) as i16, 4, 100)?;
        let styles = [
            classes.checkbox(GID_BOLD, c"Bold", false)?,
            classes.checkbox(GID_ITALIC, c"Italic", false)?,
            classes.checkbox(GID_UNDERLINE, c"Underline", false)?,
        ];
        // ponytail: one line of sample text; 79 characters and its NUL fill the specimen's width at any size.
        let text = classes.string(GID_TEXT, &view.text, 80)?;
        let preview = classes.space(GID_PREVIEW, 160, 48)?;
        let file = classes.getfile(GID_FILE, c"Export specimen as", "RAM:specimen.iff")?;
        let (export, print) = (classes.button(GID_EXPORT, c"Export")?, classes.button(GID_PRINT, c"Print list")?);
        // The gadgets move into their groups, and the groups into the window: their handles are kept.
        let handles = (list.handle(), tabs.handle(), sizes.handle(), size.handle(), slider.handle(), styles.each_ref().map(Object::handle), text.handle(), preview.handle(), file.handle());
        let [bold, italic, underline] = styles;
        let controls = classes.group(Orientation::Horizontal, vec![
            Child::of(sizes).label(c"Size").weight(20, 0),
            Child::of(size).weight(15, 0),
            Child::of(slider).weight(35, 0),
            Child::of(bold).weight(0, 0),
            Child::of(italic).weight(0, 0),
            Child::of(underline).weight(0, 0),
        ])?;
        let output = classes.group(Orientation::Horizontal, vec![Child::of(text).label(c"Text").weight(50, 0), Child::of(file).label(c"File").weight(50, 0), Child::of(export).weight(0, 0), Child::of(print).weight(0, 0)])?;
        let root = classes.group(Orientation::Vertical, vec![
            Child::of(list).weight(100, 40),
            classes.separator()?,
            Child::of(tabs).weight(100, 0),
            Child::of(controls).weight(100, 0),
            Child::of(output).weight(100, 0),
            Child::of(preview).weight(100, 100),
        ])?;
        let window = classes.window(libs, c"Fontbook", screen, saved_snapshot(libs), root)?;
        let (look, numbers) = (Look::of(libs, screen), numbers(libs, &menus));
        let (list, tabs, sizes, size, slider, [bold, italic, underline], text, preview, file) = handles;
        let styles = [(bold, FSF_BOLD), (italic, FSF_ITALIC), (underline, FSF_UNDERLINED)];
        let mut app = Self { libs, classes, screen, gadtools, visual, port, window, menus: Some(menus), list, tabs, sizes, size, slider, styles, text, preview, file, families, look, numbers, sort: (0, false), view, fault: None, unattended: false };
        app.select_family(0);
        Some(app)
    }

    /// Opens the window and waits for the user until Quit, the close gadget
    /// or Ctrl-C. Iconify closes the window behind an icon on the Workbench
    /// and opens it again when that is double-clicked.
    pub fn run(&mut self) -> Result<(), String> {
        loop {
            self.open()?;
            self.refresh();
            let icon = self.events();
            // The strip is cleared, then the window closed; the icon stands for it.
            self.close();
            let Some(icon) = icon? else { return Ok(()) };
            loop {
                if self.libs.exec.Wait(self.port.signal_mask() | t::SIGBREAKF_CTRL_C) & t::SIGBREAKF_CTRL_C != 0 {
                    return Ok(());
                }
                if self.activated() {
                    break;
                }
            }
            drop(icon);
            // What Workbench sent before the icon went is answered, so that it does not bring the next one back.
            self.activated();
        }
    }

    /// True if the icon was double-clicked, or something dropped on it,
    /// since the last call; every message is replied.
    fn activated(&self) -> bool {
        let mut any = false;
        while self.port.get_msg().is_some() {
            any = true;
        }
        any
    }

    /// Puts an icon on the Workbench backdrop for the hidden window.
    pub fn app_icon(&self) -> Result<AppIcon<'t>, String> {
        sys::app_icon(self.libs, self.port, c"Fontbook")
    }

    /// The signals to wait for before calling [`App::next_event`].
    fn signal_mask(&self) -> u32 {
        self.libs.intuition.GetAttr(Attr::WINDOW_SigMask, &self.window, self.window.handle()).unwrap_or(0)
    }

    /// The next thing the user did (`WM_HANDLEINPUT`), or `None` when there
    /// is nothing more to handle.
    pub fn next_event(&mut self) -> Option<Event> {
        self.window.WM_HANDLEINPUT().map(Event::of)
    }

    /// Handles what the user does in the open window until it is to close:
    /// for good, or behind the icon this gives.
    fn events(&mut self) -> Result<Option<AppIcon<'t>>, String> {
        loop {
            if self.libs.exec.Wait(self.signal_mask() | t::SIGBREAKF_CTRL_C) & t::SIGBREAKF_CTRL_C != 0 {
                return Ok(None);
            }
            while let Some(event) = self.next_event() {
                let flow = self.handle(event);
                self.settle()?;
                match flow {
                    Flow::Stay => {}
                    Flow::Quit => return Ok(None),
                    Flow::Iconify => match self.app_icon() {
                        Ok(icon) => return Ok(Some(icon)),
                        Err(fault) => self.report(Err(fault)),
                    },
                }
            }
        }
    }

    /// Opens the window and makes the menus its strip (`SetMenuStrip`), with
    /// every item's flags as the program's state wants them.
    pub fn open(&mut self) -> Result<(), String> {
        let wanted = self.wanted();
        // window.class decides what the window is opened with: lay out for the menus it has.
        let new_look = self.window.WM_OPEN().ok_or(CANNOT_OPEN)?.flags() & t::WFLG_NEWLOOKMENUS != 0;
        let mut menus = self.menus.take().ok_or(NO_MENUS)?;
        let laid_out = self.gadtools.LayoutMenusA(&mut menus, self.visual, &[MenuTag::GTMN_NewLookMenus(new_look)]);
        mark(&mut menus, &wanted);
        let attached = if laid_out { self.window.SetMenuStrip(menus) } else { Err(menus) };
        attached.map_err(|menus| {
            self.menus = Some(menus);
            if laid_out { CANNOT_ATTACH } else { "cannot lay out the menus" }.into()
        })
    }

    /// Takes the menus back from the window (`ClearMenuStrip`) and closes
    /// it; the gadgets stay for the next time it opens.
    pub fn close(&mut self) {
        if let Some(menus) = self.window.ClearMenuStrip() {
            self.menus = Some(menus);
        }
        if self.window.window().is_some() {
            let top = self.window.handle();
            self.window.DoMethodA(top, Method::WM_CLOSE);
        }
    }

    /// Changes the menus while they are no window's strip, the C way:
    /// `ClearMenuStrip`, the change, `ResetMenuStrip`.
    pub fn with_menus<R>(&mut self, change: impl FnOnce(&mut Menus<'t>) -> R) -> Result<R, String> {
        if self.window.window().is_none() {
            return self.menus.as_mut().map(change).ok_or_else(|| NO_MENUS.into());
        }
        let mut menus = self.window.ClearMenuStrip().ok_or(NO_MENUS)?;
        let result = change(&mut menus);
        self.window.ResetMenuStrip(menus).map(|()| result).map_err(|menus| {
            self.menus = Some(menus);
            CANNOT_ATTACH.into()
        })
    }

    /// The item a menu number selects in the window's strip (`ItemAddress`).
    pub fn item(&self, number: u16) -> Option<MenuItem<'_>> {
        self.libs.intuition.ItemAddress(self.window.window()?.menu_strip()?, number)
    }

    /// The menu number of a command's item.
    pub fn number(&self, command: u32) -> Option<u16> {
        self.numbers.iter().find(|(known, _)| *known == command).map(|(_, number)| *number)
    }

    /// How many items have a command.
    pub fn commands(&self) -> usize {
        self.numbers.len()
    }

    /// True if a command can be used now; its item is ghosted otherwise.
    pub fn enabled(&self, command: u32) -> bool {
        match command {
            SAVE_AS => self.view.family.is_some() && self.libs.iffparse.is_some(),
            PRINT => self.view.family.is_some(),
            ICONIFY => self.libs.workbench.is_some() && self.libs.icon.is_some(),
            _ => true,
        }
    }

    /// True if a command's item is to have its checkmark now.
    fn checked(&self, command: u32) -> bool {
        match command {
            TAB..=12 => self.view.tab as u32 == command - TAB,
            STYLE..=22 => self.view.style & self.styles[(command - STYLE) as usize].1 != 0,
            SORT..=33 => self.sort.0 == command - SORT,
            REVERSED => self.sort.1,
            _ => false,
        }
    }

    /// Every item's menu number, and whether the program's state wants it
    /// selectable and checked.
    fn wanted(&self) -> Vec<(u16, bool, bool)> {
        self.numbers.iter().map(|&(command, number)| (number, self.enabled(command), self.checked(command))).collect()
    }

    /// True if every item of the window's strip has the `ITEMENABLED` and
    /// `CHECKED` flags the program's state wants.
    pub fn in_step(&self) -> bool {
        self.wanted().into_iter().all(|(number, enabled, checked)| self.item(number).is_some_and(|item| (item.flags() & ENABLED != 0, item.flags() & CHECKED != 0) == (enabled, checked)))
    }

    /// Brings the strip in step after the program's state has changed:
    /// items are ghosted and unghosted where they are (`OffMenu`, `OnMenu`),
    /// and if a checkmark is wrong the strip is cleared, marked and reset.
    pub fn settle(&mut self) -> Result<(), String> {
        let (intuition, wanted) = (&self.libs.intuition, self.wanted());
        let Some(window) = self.window.window() else { return Ok(()) };
        let mut stale = false;
        for &(number, enabled, checked) in &wanted {
            let Some(flags) = window.menu_strip().and_then(|menus| intuition.ItemAddress(menus, number)).map(|item| item.flags()) else { continue };
            if (flags & ENABLED != 0) != enabled {
                if enabled { intuition.OnMenu(window, number) } else { intuition.OffMenu(window, number) };
            }
            stale |= (flags & CHECKED != 0) != checked;
        }
        if stale { self.with_menus(|menus| mark(menus, &wanted)) } else { Ok(()) }
    }

    /// Acts on one event and says what the event loop is to do next.
    pub fn handle(&mut self, event: Event) -> Flow {
        match event {
            Event::Close => return Flow::Quit,
            Event::Iconify => return Flow::Iconify,
            Event::Menu(code) => return self.pick(code),
            Event::Gadget(id, _) => {
                let done = self.gadget(id);
                self.report(done);
            }
            Event::Press => self.pressed(),
            Event::Resized => self.refresh(),
            Event::Other => {}
        }
        Flow::Stay
    }

    /// Tells the user of a fault: a beep, and the text in the shell.
    pub fn report(&mut self, done: Result<(), String>) {
        if let Err(fault) = done {
            self.libs.intuition.DisplayBeep(self.screen);
            eprintln!("fontbook: {fault}");
            self.fault = Some(fault);
        }
    }

    /// A menu pick: runs the command of every item the user picked in one
    /// go, following `NextSelect` from the first. Quit ends the chain.
    pub fn pick(&mut self, mut code: u16) -> Flow {
        let mut flow = Flow::Stay;
        // Read before the command runs: a requester lets the user pick again.
        while let Some((command, next)) = self.item(code).map(|item| (item.user_data(), item.next_select())) {
            code = next;
            match self.command(command) {
                Flow::Stay => {}
                Flow::Quit => return Flow::Quit,
                Flow::Iconify => flow = Flow::Iconify,
            }
        }
        flow
    }

    /// Runs one menu command, unless it cannot be used now.
    fn command(&mut self, command: u32) -> Flow {
        if !self.enabled(command) {
            return Flow::Stay;
        }
        let done = match command {
            SAVE_AS => self.save_as(),
            PRINT => self.print_list(),
            ABOUT => self.about(),
            QUIT => return Flow::Quit,
            ICONIFY => return Flow::Iconify,
            SAVE_SETTINGS => self.snapshot(),
            // The gadget is set as the user would set it, and acted on the same way.
            TAB..=12 => {
                self.set(self.tabs, Value::Tab, command - TAB);
                self.gadget(GID_TABS)
            }
            STYLE..=22 => {
                let (gadget, bit) = self.styles[(command - STYLE) as usize];
                self.set(gadget, Value::Checked, (self.view.style & bit == 0) as u32);
                self.gadget(GID_BOLD)
            }
            SORT..=33 => self.sort_by(command - SORT, self.sort.1),
            REVERSED => self.sort_by(self.sort.0, !self.sort.1),
            _ => Ok(()),
        };
        self.report(done);
        Flow::Stay
    }

    /// The gadget with an ID and the attribute that holds its value.
    fn target(&self, id: u16) -> Option<(Handle, Value)> {
        match id {
            GID_LIST => Some((self.list, Value::Row)),
            GID_TABS => Some((self.tabs, Value::Tab)),
            GID_SIZES => Some((self.sizes, Value::Choice)),
            GID_SIZE => Some((self.size, Value::Number)),
            GID_SLIDER => Some((self.slider, Value::Level)),
            GID_BOLD | GID_ITALIC | GID_UNDERLINE => Some((self.styles[(id - GID_BOLD) as usize].0, Value::Checked)),
            _ => None,
        }
    }

    /// Sets what a gadget shows, in the window if that is open. A value the
    /// gadget cannot show is refused, and nothing changes.
    fn set(&mut self, gadget: Handle, which: Value, value: u32) {
        self.libs.intuition.SetGadgetAttrsA(&mut self.window, gadget, [which.tag(value)]);
    }

    /// The value a gadget holds; 0 if it has none.
    fn value(&self, gadget: Handle, which: Value) -> u32 {
        self.libs.intuition.GetAttr(which.attr(), &self.window, gadget).unwrap_or(0)
    }

    /// The text of the string gadget or the file name of the getfile gadget.
    fn text_of(&self, gadget: Handle, attr: StringAttr) -> String {
        let mut buffer = vec![0u8; 512];
        self.window.GetAttrString(attr, gadget, &mut buffer).map_or_else(String::new, |text| fonts::latin1(text.to_bytes()))
    }

    /// The user data of the row at `position` in the list's present order:
    /// the index in `families` it was made from.
    fn row_data(&self, position: u32) -> Option<usize> {
        match self.window.labels(self.list)? {
            Labels::ListBrowser(rows) => rows.user_data(position as usize).map(|index| index as usize),
            _ => None,
        }
    }

    /// The column whose title was clicked, if that is what the listbrowser last reported.
    fn title_clicked(&self) -> Option<u32> {
        let intuition = &self.libs.intuition;
        intuition.GetAttr(Attr::LISTBROWSER_RelEvent, &self.window, self.list).filter(|event| event & t::LBRE_TITLECLICK != 0)?;
        intuition.GetAttr(Attr::LISTBROWSER_RelColumn, &self.window, self.list)
    }

    /// The inside of the page's space gadget, relative to the window: left,
    /// top, width, height. `None` before the window has been laid out.
    fn area(&self) -> Option<(i16, i16, i16, i16)> {
        let area = self.window.GetAttrBox(BoxAttr::SPACE_AreaBox, self.preview)?;
        (area.Width > 0 && area.Height > 0).then_some((area.Left, area.Top, area.Width, area.Height))
    }

    /// Sets a gadget as the user would and handles its release.
    pub fn drive(&mut self, id: u16, value: u32) {
        if let Some((gadget, which)) = self.target(id) {
            self.set(gadget, which, value);
        }
        self.handle(Event::Gadget(id, value as u16));
    }

    /// The value a gadget shows now.
    pub fn shown(&self, id: u16) -> Option<u32> {
        self.target(id).map(|(gadget, which)| self.value(gadget, which))
    }

    /// A gadget was released: read it and act.
    fn gadget(&mut self, id: u16) -> Result<(), String> {
        match id {
            // A click on a column title sorts by it, and again in reverse.
            GID_LIST if self.title_clicked().is_some() => {
                let column = self.title_clicked().unwrap_or(0);
                return self.sort_by(column, self.sort.0 == column && !self.sort.1);
            }
            GID_LIST => match Some(self.value(self.list, Value::Row)).filter(|&row| row != !0).and_then(|row| self.row_data(row)) {
                Some(index) => self.select_family(index),
                None => self.view.family = None,
            },
            GID_TABS => self.view.tab = Tab::from_number(self.value(self.tabs, Value::Tab)),
            GID_SIZES => {
                let choice = self.value(self.sizes, Value::Choice) as usize;
                if let Some(size) = self.view.family.as_ref().and_then(|family| family.sizes.get(choice).copied()) {
                    self.set_size(size);
                }
            }
            GID_SIZE => self.set_size(self.value(self.size, Value::Number) as u16),
            GID_SLIDER => self.set_size(self.value(self.slider, Value::Level) as u16),
            GID_BOLD | GID_ITALIC | GID_UNDERLINE => self.view.style = self.styles.iter().filter(|(gadget, _)| self.value(*gadget, Value::Checked) != 0).fold(0, |style, (_, bit)| style | bit),
            GID_TEXT => self.view.text = self.text_of(self.text, StringAttr::STRINGA_TextVal),
            GID_FILE => {
                self.request_file();
                return Ok(());
            }
            GID_EXPORT => return self.export(),
            GID_PRINT => return self.print_list(),
            _ => return Ok(()),
        }
        self.refresh();
        Ok(())
    }

    /// Shows a family: its sizes in the chooser, and its page.
    fn select_family(&mut self, index: usize) {
        let Some(family) = self.families.get(index) else { return };
        // A bitmap font is shown at a size it has; an outline at the size chosen before.
        let size = if family.is_outline() { self.view.size } else { family.nearest_size(self.view.size) };
        let choices: Vec<String> = family.sizes.iter().map(u16::to_string).collect();
        self.view.family = Some(family.clone());
        // The chooser frees the list it had once it has the new one.
        if let Some(list) = self.classes.choices(&choices) {
            self.libs.intuition.SetGadgetAttrsA(&mut self.window, self.sizes, [ObjectTag::CHOOSER_Labels(list)]);
        }
        self.set_size(size);
    }

    /// Makes `size` the size shown, in the view and in the three gadgets that show it.
    fn set_size(&mut self, size: u16) {
        let size = size.clamp(4, sys::MAX_SIZE);
        self.view.size = size;
        self.set(self.size, Value::Number, size as u32);
        self.set(self.slider, Value::Level, size.min(100) as u32);
        if let Some(position) = self.view.family.as_ref().and_then(|family| family.sizes.iter().position(|&listed| listed == size)) {
            self.set(self.sizes, Value::Choice, position as u32);
        }
    }

    /// The left button went down in the window, outside every gadget: on the
    /// page that is a click there.
    fn pressed(&mut self) {
        if let (Some((left, top, ..)), Some(window)) = (self.area(), self.window.window()) {
            self.click(window.mouse_x() - left, window.mouse_y() - top);
        }
    }

    /// A click at a point of the page: on the character map it picks a character.
    pub fn click(&mut self, x: i16, y: i16) {
        let Some((_, _, width, height)) = self.area() else { return };
        if let (Tab::CharMap, Some(code)) = (self.view.tab, render::map_cell_at(width as u16, height as u16, x, y)) {
            self.view.glyph = code;
            self.refresh();
        }
    }

    /// Where the cell of a character is on the page, for the self-test's click.
    pub fn cell_centre(&self, code: u8) -> Option<(i16, i16)> {
        let (_, _, width, height) = self.area()?;
        let (left, top, cell_width, cell_height) = render::map_grid(width as u16, height as u16);
        Some((left + (code % 16) as i16 * cell_width + cell_width / 2, top + (code / 16) as i16 * cell_height + cell_height / 2))
    }

    /// Draws the page for the view and copies it into the window.
    pub fn refresh(&mut self) {
        let Some((left, top, width, height)) = self.area() else { return };
        let page = render::page(self.libs, &self.view, width as u16, height as u16, &self.look);
        self.fault = page.as_ref().err().cloned();
        let page = match page {
            Ok(page) => Some(page),
            Err(fault) => render::message_page(self.libs, &fault, width as u16, height as u16, &self.look),
        };
        if let (Some(page), Some(window)) = (page, self.window.window()) {
            self.libs.gfx.BltBitMapRastPort(&page.bitmap, 0, 0, &window.rport(&self.libs.gfx), left, top, width, height, 0xC0);
        }
    }

    /// How many of the page's pixels in the window, sampled every third each
    /// way, are not the background: what a user would see of it.
    pub fn ink_in_window(&self) -> usize {
        let (Some((left, top, width, height)), Some(window)) = (self.area(), self.window.window()) else { return 0 };
        let (gfx, background) = (&self.libs.gfx, self.look.pens.background as u32);
        let port = window.rport(gfx);
        (0..height).step_by(3).map(|y| (0..width).step_by(3).filter(|&x| gfx.ReadPixel(&port, left + x, top + y).is_some_and(|pen| pen != background)).count()).sum()
    }

    pub fn set_text(&mut self, text: &str) {
        self.libs.intuition.SetGadgetAttrsA(&mut self.window, self.text, [ObjectTag::STRINGA_TextVal(&boopsi::c_string(text))]);
        self.handle(Event::Gadget(GID_TEXT, 0));
    }

    pub fn set_export_path(&mut self, path: &str) {
        self.libs.intuition.SetGadgetAttrsA(&mut self.window, self.file, [ObjectTag::GETFILE_FullFile(&boopsi::c_string(path))]);
    }

    /// The row a family has in the list as it is sorted now.
    pub fn row_of(&self, family: usize) -> Option<u32> {
        (0..).map_while(|row| Some((row, self.row_data(row)?))).find(|&(_, index)| index == family).map(|(row, _)| row)
    }

    /// The family the list shows first as it is sorted now.
    pub fn first_row(&self) -> Option<usize> {
        self.row_data(0)
    }

    /// Sorts the list by a column (`LBM_SORT`), as the Sort By items and a
    /// click on a column title do.
    fn sort_by(&mut self, column: u32, reverse: bool) -> Result<(), String> {
        if let Some(v39) = self.libs.intuition.v39() {
            v39.DoGadgetMethodA(&mut self.window, self.list, Method::LBM_SORT { lbs_Column: column as u16, reverse });
        }
        self.sort = (column, reverse);
        Ok(())
    }

    pub fn depth(&self) -> u8 {
        self.look.depth
    }

    /// Opens the File gadget's requester; true if the user chose a file.
    fn request_file(&mut self) -> bool {
        self.window.DoMethodA(self.file, Method::GFILE_REQUEST).is_some_and(|chosen| chosen != 0)
    }

    /// Save As...: asks for a file name and exports the specimen to it.
    fn save_as(&mut self) -> Result<(), String> {
        if !self.unattended && !self.request_file() {
            return Ok(());
        }
        self.export()
    }

    fn export(&mut self) -> Result<(), String> {
        let path = self.text_of(self.file, StringAttr::GETFILE_FullFile);
        if path.is_empty() {
            return Err("choose a file to export to first".into());
        }
        render::export(self.libs, &self.view, &path, &self.look)?;
        println!("Specimen written to {path}");
        Ok(())
    }

    /// Writes the catalogue beside the export file, as `name.txt`.
    fn print_list(&mut self) -> Result<(), String> {
        let path = self.list_path();
        render::write_catalogue(self.libs, self.families, Some(&path))?;
        println!("Font list written to {path}");
        Ok(())
    }

    pub fn list_path(&self) -> String {
        let export = self.text_of(self.file, StringAttr::GETFILE_FullFile);
        let stem = export.rsplit_once('.').filter(|(_, extension)| !extension.contains(['/', ':'])).map_or(export.as_str(), |(stem, _)| stem);
        format!("{}.txt", if stem.is_empty() { "RAM:fontbook" } else { stem })
    }

    /// About...: the program's name and version in a requester.
    fn about(&mut self) -> Result<(), String> {
        if self.unattended {
            println!("{}", ABOUT_TEXT.to_string_lossy());
            return Ok(());
        }
        let text = EasyStruct { title: Some(c"About Fontbook"), text: ABOUT_TEXT, gadgets: c"OK" };
        self.libs.intuition.EasyRequestArgs(self.window.window(), &text, None).map(drop).map_err(|error| error.to_string())
    }

    /// Save Settings: saves where the window is now.
    fn snapshot(&mut self) -> Result<(), String> {
        save_prefs(self.libs, Some(&self.window_box().ok_or("the window is closed")?.format()))
    }

    /// Where the open window is now: its left and top edge and its inner size.
    pub fn window_box(&self) -> Option<Snapshot> {
        let window = self.window.window()?;
        Some(Snapshot { left: window.left_edge(), top: window.top_edge(), width: window.inner_width().max(0) as u16, height: window.inner_height().max(0) as u16 })
    }
}
