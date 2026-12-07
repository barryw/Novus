//! The window: a list of font families, three tabs, the controls for size,
//! style and sample text, and the page the chosen tab draws. All of it is
//! ReAction objects from `boopsi.rs`; this module decides what they do.

use crate::boopsi::{Child, Classes, Event, Obj, Toolkit, Value, WindowObject};
use crate::fonts::{self, FSF_BOLD, FSF_ITALIC, FSF_UNDERLINED, Family, Snapshot};
use crate::render::{self, Look, Tab, View};
use crate::sys::{self, AppIcon, Libs};
use amiga_sys::gadtools::{MenuItem, MenuTag, Menus, NewMenu, VisualInfo};
use amiga_sys::intuition::{EasyStruct, FULLMENUNUM, MenuStrip, Screen, Window};
use amiga_sys::types as t;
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
const MENU: [NewMenu<'static>; 29] = [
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
    let length = sys::without_requesters(libs, || libs.dos.GetVar(PREFS, &mut buffer, t::GVF_GLOBAL_ONLY)).ok()?;
    Some(fonts::latin1(&buffer[..length]))
}

/// Saves the text to `ENV:` and `ENVARC:`, or to `ENV:` alone if there is
/// no `ENVARC:`; `None` deletes it.
pub fn save_prefs(libs: &Libs, text: Option<&str>) -> Result<(), String> {
    sys::without_requesters(libs, || match text {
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
    let classes = Classes::open().map_err(Unavailable::Classes)?;
    let gadtools = amiga_sys::Gadtools::open(39).map_err(|error| Unavailable::Failed(error.to_string()))?;
    let screen = libs.intuition.LockPubScreen(None).ok_or_else(|| failed("there is no public screen to open on"))?;
    let port = libs.exec.CreateMsgPort().ok_or_else(|| failed("no memory for a message port"))?;
    // The menus are freed before the toolkit disposes of the window object.
    let toolkit = Toolkit::new(libs, &classes, &screen);
    let visual = gadtools.GetVisualInfoA(&screen).ok_or_else(|| failed("no memory for the menus"))?;
    let menus = gadtools.CreateMenusA(&MENU, &[]).map_err(|code| Unavailable::Failed(format!("cannot create the menus: GadTools error {code}")))?;
    let gui = Gui::build(libs, &toolkit, &screen, &gadtools, &visual, &menus, families).ok_or_else(|| failed("cannot create the window's gadgets"))?;
    let window = toolkit.window(c"Fontbook", saved_snapshot(libs), &port, gui.root).ok_or_else(|| failed("cannot create the window"))?;
    Ok(run(&mut App { gui, window, menus }))
}

/// The program's three parts, apart so that each can be borrowed by itself:
/// the open window ([`Shown`]) borrows `window`, the attached strip
/// ([`Bar`]) borrows that and `menus`, and `gui` acts on both.
pub struct App<'t> {
    pub gui: Gui<'t>,
    pub window: WindowObject<'t, 't>,
    pub menus: Menus<'t>,
}

/// Brings the menus in step after the program's state has changed: ghosting
/// through the attached strip, and if a checkmark is wrong the C sequence of
/// `ClearMenuStrip`, new flags and `ResetMenuStrip`. The strip borrows the
/// menus, so it is the caller's variable that is dropped and made again.
macro_rules! settle {
    ($gui:expr, $window:expr, $menus:expr, $bar:ident) => {
        if $gui.follow(&$bar) {
            drop($bar);
            // The new strip may only ever be dropped, which clears it.
            #[allow(unused_assignments)]
            {
                $bar = $gui.attach($window, $menus, true)?;
            }
        }
    };
}
pub(crate) use settle;

impl App<'_> {
    /// Opens the window and waits for the user until Quit, the close gadget
    /// or Ctrl-C. Iconify closes the window behind an icon on the Workbench
    /// and opens it again when that is double-clicked.
    pub fn run(&mut self) -> Result<(), String> {
        let Self { gui, window, menus } = self;
        loop {
            let shown = window.open().ok_or(CANNOT_OPEN)?;
            let mut bar = gui.attach(&shown, menus, false)?;
            gui.refresh(&bar);
            let icon = 'open: loop {
                if gui.libs.exec.Wait(shown.signal_mask() | t::SIGBREAKF_CTRL_C) & t::SIGBREAKF_CTRL_C != 0 {
                    return Ok(());
                }
                while let Some(event) = shown.next_event() {
                    let flow = gui.handle(event, &bar);
                    settle!(gui, &shown, &mut *menus, bar);
                    match flow {
                        Flow::Stay => {}
                        Flow::Quit => return Ok(()),
                        Flow::Iconify => match AppIcon::add(gui.libs, "Fontbook") {
                            Ok(icon) => break 'open icon,
                            Err(fault) => gui.report(Err(fault)),
                        },
                    }
                }
            };
            // The strip is cleared, then the window closed; the icon stands for it.
            drop(bar);
            drop(shown);
            loop {
                if gui.libs.exec.Wait(icon.signal_mask() | t::SIGBREAKF_CTRL_C) & t::SIGBREAKF_CTRL_C != 0 {
                    return Ok(());
                }
                if icon.activated() {
                    break;
                }
            }
        }
    }
}

pub const CANNOT_OPEN: &str = "cannot open the window: the screen may be too small for it";

/// The menu strip while it is attached to the open window. Dropping it
/// clears the strip (`ClearMenuStrip`).
pub struct Bar<'w, 't> {
    intuition: &'w amiga_sys::Intuition,
    window: &'w Window<'w>,
    menus: &'w Menus<'t>,
    strip: MenuStrip<'w>,
}

impl<'w> Bar<'w, '_> {
    pub fn window(&self) -> &'w Window<'w> {
        self.window
    }

    /// The item a menu number selects (`ItemAddress`).
    pub fn item(&self, number: u16) -> Option<MenuItem<'_>> {
        self.intuition.ItemAddress(self.menus, number)
    }

    /// Makes an item selectable (`OnMenu`) or ghosts it (`OffMenu`).
    fn enable(&self, number: u16, on: bool) -> bool {
        if on { self.intuition.OnMenu(&self.strip, number) } else { self.intuition.OffMenu(&self.strip, number) }
    }
}

/// What the event loop does after an event.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Flow {
    Stay,
    Quit,
    Iconify,
}

/// The gadgets and what they show. All of it is ReAction objects from
/// `boopsi.rs`; this type decides what they and the menu items do.
pub struct Gui<'t> {
    libs: &'t Libs,
    toolkit: &'t Toolkit<'t>,
    screen: &'t Screen<'t>,
    gadtools: &'t amiga_sys::Gadtools,
    visual: &'t VisualInfo<'t>,
    /// The layout group the window shows.
    root: Obj<'t>,
    list: Obj<'t>,
    tabs: Obj<'t>,
    sizes: Obj<'t>,
    size: Obj<'t>,
    slider: Obj<'t>,
    styles: [(Obj<'t>, u8); 3],
    text: Obj<'t>,
    preview: Obj<'t>,
    file: Obj<'t>,
    families: &'t [Family],
    look: Look,
    /// Each command and the menu number of its item, read from the menus themselves.
    numbers: Vec<(u32, u16)>,
    /// `LayoutMenusA` is done, for the kind of menus the window has.
    laid_out: bool,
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

impl<'t> Gui<'t> {
    #[allow(clippy::too_many_arguments)]
    fn build(libs: &'t Libs, toolkit: &'t Toolkit<'t>, screen: &'t Screen<'t>, gadtools: &'t amiga_sys::Gadtools, visual: &'t VisualInfo<'t>, menus: &Menus<'_>, families: &'t [Family]) -> Option<Self> {
        let view = View::new(families.first().cloned());
        let rows: Vec<Vec<String>> = families.iter().map(|family| vec![family.name.clone(), family.sizes_text(), family.kind_text().into(), fonts::style_text(family.style)]).collect();
        let list = toolkit.listbrowser(GID_LIST, &[(c"Family", 36), (c"Sizes", 34), (c"Kind", 12), (c"Style", 18)], &rows)?;
        let tabs = toolkit.clicktab(GID_TABS, &Tab::NAMES)?;
        let sizes = toolkit.chooser(GID_SIZES, &[], 0)?;
        let size = toolkit.integer(GID_SIZE, view.size as i32, 4, sys::MAX_SIZE as i32)?;
        let slider = toolkit.slider(GID_SLIDER, view.size as i32, 4, 100)?;
        let styles = [
            (toolkit.checkbox(GID_BOLD, c"Bold", false)?, FSF_BOLD),
            (toolkit.checkbox(GID_ITALIC, c"Italic", false)?, FSF_ITALIC),
            (toolkit.checkbox(GID_UNDERLINE, c"Underline", false)?, FSF_UNDERLINED),
        ];
        let text = toolkit.string(GID_TEXT, &view.text, 80)?;
        let preview = toolkit.space(GID_PREVIEW, 160, 48)?;
        let file = toolkit.getfile(GID_FILE, c"Export specimen as", "RAM:specimen.iff")?;
        let (export, print) = (toolkit.button(GID_EXPORT, c"Export")?, toolkit.button(GID_PRINT, c"Print list")?);
        let controls = toolkit.group(false, &[
            Child::of(sizes).label(c"Size").weight(20, 0),
            Child::of(size).weight(15, 0),
            Child::of(slider).weight(35, 0),
            Child::of(styles[0].0).weight(0, 0),
            Child::of(styles[1].0).weight(0, 0),
            Child::of(styles[2].0).weight(0, 0),
        ])?;
        let output = toolkit.group(false, &[Child::of(text).label(c"Text").weight(50, 0), Child::of(file).label(c"File").weight(50, 0), Child::of(export).weight(0, 0), Child::of(print).weight(0, 0)])?;
        let root = toolkit.group(true, &[
            Child::of(list).weight(100, 40),
            toolkit.separator()?,
            Child::of(tabs).weight(100, 0),
            Child::of(controls).weight(100, 0),
            Child::of(output).weight(100, 0),
            Child::of(preview).weight(100, 100),
        ])?;
        let (look, numbers) = (Look::of(libs, screen), numbers(libs, menus));
        let mut gui = Self { libs, toolkit, screen, gadtools, visual, root, list, tabs, sizes, size, slider, styles, text, preview, file, families, look, numbers, laid_out: false, sort: (0, false), view, fault: None, unattended: false };
        gui.select_family(0, None);
        Some(gui)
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

    /// The `ITEMENABLED` and `CHECKED` flags a command's item should have now.
    pub fn flags(&self, command: u32) -> u16 {
        let checked = match command {
            TAB..=12 => self.view.tab as u32 == command - TAB,
            STYLE..=22 => self.view.style & self.styles[(command - STYLE) as usize].1 != 0,
            SORT..=33 => self.sort.0 == command - SORT,
            REVERSED => self.sort.1,
            _ => false,
        };
        (if self.enabled(command) { ENABLED } else { 0 }) | if checked { CHECKED } else { 0 }
    }

    /// Makes the menus the strip of the open window, with every item's
    /// flags as the program's state wants them: `SetMenuStrip` for a window
    /// that has just opened, `ResetMenuStrip` with `again` for the same
    /// window after its strip was cleared to change checkmarks.
    pub fn attach<'w>(&mut self, window: &'w Window<'_>, menus: &'w mut Menus<'t>, again: bool) -> Result<Bar<'w, 't>, String> {
        if !self.laid_out {
            // window.class decides what the window is opened with: lay out for the menus it has.
            let new_look = window.flags() & t::WFLG_NEWLOOKMENUS != 0;
            if !self.gadtools.LayoutMenusA(menus, self.visual, &[MenuTag::GTMN_NewLookMenus(new_look)]) {
                return Err("cannot lay out the menus".into());
            }
            self.laid_out = true;
        }
        for &(command, number) in &self.numbers {
            if let Some(mut item) = menus.item_mut(number) {
                item.set_flags(self.flags(command));
            }
        }
        let (intuition, menus): (&'t amiga_sys::Intuition, &'w Menus<'t>) = (&self.libs.intuition, menus);
        let strip = if again { intuition.ResetMenuStrip(window, menus) } else { intuition.SetMenuStrip(window, menus) };
        Ok(Bar { intuition, window, menus, strip: strip.ok_or("cannot attach the menus to the window")? })
    }

    /// Ghosts and unghosts the items of the attached strip as the state
    /// wants (`OffMenu`, `OnMenu`). True if a checkmark is wrong too: that
    /// needs the strip cleared, which [`settle`] does.
    pub fn follow(&self, bar: &Bar<'_, '_>) -> bool {
        let mut stale = false;
        for &(command, number) in &self.numbers {
            let Some(item) = bar.item(number) else { continue };
            let differs = item.flags() ^ self.flags(command);
            if differs & ENABLED != 0 {
                bar.enable(number, self.enabled(command));
            }
            stale |= differs & CHECKED != 0;
        }
        stale
    }

    /// Acts on one event and says what the event loop is to do next.
    pub fn handle(&mut self, event: Event, bar: &Bar<'_, '_>) -> Flow {
        match event {
            Event::Close => return Flow::Quit,
            Event::Iconify => return Flow::Iconify,
            Event::Menu(code) => return self.pick(code, bar),
            Event::Gadget(id, _) => {
                let done = self.gadget(id, bar);
                self.report(done);
            }
            Event::Resized => self.refresh(bar),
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
    pub fn pick(&mut self, mut code: u16, bar: &Bar<'_, '_>) -> Flow {
        let mut flow = Flow::Stay;
        while let Some(item) = bar.item(code) {
            let command = item.user_data();
            // Read before the command runs: a requester lets the user pick again.
            code = item.next_select();
            match self.command(command, bar) {
                Flow::Stay => {}
                Flow::Quit => return Flow::Quit,
                Flow::Iconify => flow = Flow::Iconify,
            }
        }
        flow
    }

    /// Runs one menu command, unless it cannot be used now.
    fn command(&mut self, command: u32, bar: &Bar<'_, '_>) -> Flow {
        if !self.enabled(command) {
            return Flow::Stay;
        }
        let (toolkit, window) = (self.toolkit, Some(bar.window()));
        let done = match command {
            SAVE_AS => self.save_as(bar),
            PRINT => self.print_list(),
            ABOUT => self.about(bar),
            QUIT => return Flow::Quit,
            ICONIFY => return Flow::Iconify,
            SAVE_SETTINGS => self.snapshot(bar),
            // The gadget is set as the user would set it, and acted on the same way.
            TAB..=12 => {
                toolkit.set_value(self.tabs, window, Value::Tab, command - TAB);
                self.gadget(GID_TABS, bar)
            }
            STYLE..=22 => {
                let (gadget, bit) = self.styles[(command - STYLE) as usize];
                toolkit.set_value(gadget, window, Value::Checked, (self.view.style & bit == 0) as u32);
                self.gadget(GID_BOLD, bar)
            }
            SORT..=33 => self.sort_by(command - SORT, self.sort.1, bar),
            REVERSED => self.sort_by(self.sort.0, !self.sort.1, bar),
            _ => Ok(()),
        };
        self.report(done);
        Flow::Stay
    }

    /// The gadget with an ID and the attribute that holds its value.
    fn target(&self, id: u16) -> Option<(Obj<'t>, Value)> {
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

    /// Sets a gadget as the user would and handles its release.
    pub fn drive(&mut self, id: u16, value: u32, bar: &Bar<'_, '_>) {
        if let Some((gadget, which)) = self.target(id) {
            self.toolkit.set_value(gadget, Some(bar.window()), which, value);
        }
        self.handle(Event::Gadget(id, value as u16), bar);
    }

    /// The value a gadget shows now.
    pub fn shown(&self, id: u16) -> Option<u32> {
        self.target(id).map(|(gadget, which)| self.toolkit.value(gadget, which))
    }

    /// A gadget was released: read it and act.
    fn gadget(&mut self, id: u16, bar: &Bar<'_, '_>) -> Result<(), String> {
        let (toolkit, window) = (self.toolkit, bar.window());
        match id {
            // A click on a column title sorts by it, and again in reverse.
            GID_LIST if toolkit.title_clicked(self.list).is_some() => {
                let column = toolkit.title_clicked(self.list).unwrap_or(0);
                return self.sort_by(column, self.sort.0 == column && !self.sort.1, bar);
            }
            GID_LIST => match toolkit.selected_row(self.list) {
                Some(index) => self.select_family(index, Some(window)),
                None => self.view.family = None,
            },
            GID_TABS => self.view.tab = Tab::from_number(toolkit.value(self.tabs, Value::Tab)),
            GID_SIZES => {
                let choice = toolkit.value(self.sizes, Value::Choice) as usize;
                if let Some(size) = self.view.family.as_ref().and_then(|family| family.sizes.get(choice).copied()) {
                    self.set_size(size, Some(window));
                }
            }
            GID_SIZE => self.set_size(toolkit.value(self.size, Value::Number) as u16, Some(window)),
            GID_SLIDER => self.set_size(toolkit.value(self.slider, Value::Level) as u16, Some(window)),
            GID_BOLD | GID_ITALIC | GID_UNDERLINE => self.view.style = self.styles.iter().filter(|(gadget, _)| toolkit.value(*gadget, Value::Checked) != 0).fold(0, |style, (_, bit)| style | bit),
            GID_TEXT => self.view.text = toolkit.text(self.text),
            GID_PREVIEW => {
                if let Some((left, top, ..)) = toolkit.area(self.preview) {
                    self.click(window.mouse_x() - left, window.mouse_y() - top, bar);
                }
                return Ok(());
            }
            GID_FILE => {
                toolkit.request_file(self.file, window);
                return Ok(());
            }
            GID_EXPORT => return self.export(),
            GID_PRINT => return self.print_list(),
            _ => return Ok(()),
        }
        self.refresh(bar);
        Ok(())
    }

    /// Shows a family: its sizes in the chooser, and its page.
    fn select_family(&mut self, index: usize, window: Option<&Window<'_>>) {
        let Some(family) = self.families.get(index) else { return };
        // A bitmap font is shown at a size it has; an outline at the size chosen before.
        let size = if family.is_outline() { self.view.size } else { family.nearest_size(self.view.size) };
        let choices: Vec<String> = family.sizes.iter().map(u16::to_string).collect();
        self.view.family = Some(family.clone());
        self.toolkit.set_choices(self.sizes, window, &choices, 0);
        self.set_size(size, window);
    }

    /// Makes `size` the size shown, in the view and in the three gadgets that show it.
    fn set_size(&mut self, size: u16, window: Option<&Window<'_>>) {
        let size = size.clamp(4, sys::MAX_SIZE);
        self.view.size = size;
        self.toolkit.set_value(self.size, window, Value::Number, size as u32);
        self.toolkit.set_value(self.slider, window, Value::Level, size.min(100) as u32);
        if let Some(position) = self.view.family.as_ref().and_then(|family| family.sizes.iter().position(|&listed| listed == size)) {
            self.toolkit.set_value(self.sizes, window, Value::Choice, position as u32);
        }
    }

    /// A click at a point of the page: on the character map it picks a character.
    pub fn click(&mut self, x: i16, y: i16, bar: &Bar<'_, '_>) {
        let Some((_, _, width, height)) = self.toolkit.area(self.preview) else { return };
        if let (Tab::CharMap, Some(code)) = (self.view.tab, render::map_cell_at(width as u16, height as u16, x, y)) {
            self.view.glyph = code;
            self.refresh(bar);
        }
    }

    /// Where the cell of a character is on the page, for the self-test's click.
    pub fn cell_centre(&self, code: u8) -> Option<(i16, i16)> {
        let (_, _, width, height) = self.toolkit.area(self.preview)?;
        let (left, top, cell_width, cell_height) = render::map_grid(width as u16, height as u16);
        Some((left + (code % 16) as i16 * cell_width + cell_width / 2, top + (code / 16) as i16 * cell_height + cell_height / 2))
    }

    /// Draws the page for the view and copies it into the window.
    pub fn refresh(&mut self, bar: &Bar<'_, '_>) {
        let Some((left, top, width, height)) = self.toolkit.area(self.preview) else { return };
        let page = render::page(self.libs, &self.view, width as u16, height as u16, &self.look);
        self.fault = page.as_ref().err().cloned();
        let page = match page {
            Ok(page) => Some(page),
            Err(fault) => render::message_page(self.libs, &fault, width as u16, height as u16, &self.look),
        };
        if let Some(page) = page {
            sys::with_rast_port(self.libs, bar.window(), |port| self.libs.gfx.BltBitMapRastPort(&page.bitmap, 0, 0, port, left, top, width, height, 0xC0));
        }
    }

    /// How many of the page's pixels in the window, sampled every third each
    /// way, are not the background: what a user would see of it.
    pub fn ink_in_window(&self, bar: &Bar<'_, '_>) -> usize {
        let Some((left, top, width, height)) = self.toolkit.area(self.preview) else { return 0 };
        let background = self.look.pens.background as u32;
        let gfx = &self.libs.gfx;
        sys::with_rast_port(self.libs, bar.window(), |port| (0..height).step_by(3).map(|y| (0..width).step_by(3).filter(|&x| gfx.ReadPixel(port, left + x, top + y).is_some_and(|pen| pen != background)).count()).sum())
    }

    pub fn set_text(&mut self, text: &str, bar: &Bar<'_, '_>) {
        self.toolkit.set_text(self.text, Some(bar.window()), text);
        self.handle(Event::Gadget(GID_TEXT, 0), bar);
    }

    pub fn set_export_path(&mut self, path: &str, bar: &Bar<'_, '_>) {
        self.toolkit.set_path(self.file, Some(bar.window()), path);
    }

    /// The row a family has in the list as it is sorted now.
    pub fn row_of(&self, family: usize) -> Option<u32> {
        self.toolkit.row_position(self.list, family)
    }

    /// The family the list shows first as it is sorted now.
    pub fn first_row(&self) -> Option<usize> {
        self.toolkit.first_row(self.list)
    }

    /// Sorts the list by a column (`LBM_SORT`), as the Sort By items and a
    /// click on a column title do.
    fn sort_by(&mut self, column: u32, reverse: bool, bar: &Bar<'_, '_>) -> Result<(), String> {
        self.toolkit.sort(self.list, Some(bar.window()), column, reverse);
        self.sort = (column, reverse);
        Ok(())
    }

    pub fn depth(&self) -> u8 {
        self.look.depth
    }

    /// Save As...: asks for a file name and exports the specimen to it.
    fn save_as(&mut self, bar: &Bar<'_, '_>) -> Result<(), String> {
        if !self.unattended && !self.toolkit.request_file(self.file, bar.window()) {
            return Ok(());
        }
        self.export()
    }

    fn export(&mut self) -> Result<(), String> {
        let path = self.toolkit.path(self.file);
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
        let export = self.toolkit.path(self.file);
        let stem = export.rsplit_once('.').filter(|(_, extension)| !extension.contains(['/', ':'])).map_or(export.as_str(), |(stem, _)| stem);
        format!("{}.txt", if stem.is_empty() { "RAM:fontbook" } else { stem })
    }

    /// About...: the program's name and version in a requester.
    fn about(&mut self, bar: &Bar<'_, '_>) -> Result<(), String> {
        if self.unattended {
            println!("{}", ABOUT_TEXT.to_string_lossy());
            return Ok(());
        }
        let text = EasyStruct { title: Some(c"About Fontbook"), text: ABOUT_TEXT, gadgets: c"OK" };
        self.libs.intuition.EasyRequestArgs(bar.window(), &text, None).map(drop).map_err(|error| error.to_string())
    }

    /// Save Settings: saves where the window is now.
    fn snapshot(&mut self, bar: &Bar<'_, '_>) -> Result<(), String> {
        save_prefs(self.libs, Some(&self.window_box(bar).format()))
    }

    /// Where the window is now: its left and top edge and its inner size.
    pub fn window_box(&self, bar: &Bar<'_, '_>) -> Snapshot {
        let window = bar.window();
        Snapshot { left: window.left_edge(), top: window.top_edge(), width: window.inner_width().max(0) as u16, height: window.inner_height().max(0) as u16 }
    }
}
