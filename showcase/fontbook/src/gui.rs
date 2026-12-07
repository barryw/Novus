//! The window: a list of font families, three tabs, the controls for size,
//! style and sample text, and the page the chosen tab draws. All of it is
//! ReAction objects from `boopsi.rs`; this module decides what they do.

use crate::boopsi::{Child, Classes, Event, Menu, Obj, Toolkit, Value, WindowObject};
use crate::fonts::{self, FSF_BOLD, FSF_ITALIC, FSF_UNDERLINED, Family, Snapshot};
use crate::render::{self, Look, Tab, View};
use crate::sys::{self, AppIcon, Libs};
use amiga_sys::intuition::Screen;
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

const PREFS: &CStr = c"fontbook.prefs";
const MENUS: [Menu; 12] = [
    Menu::Title(c"Project"),
    Menu::Item(c"Print list", c"P"),
    Menu::Item(c"Export specimen", c"E"),
    Menu::Bar,
    Menu::Item(c"Snapshot window", c"S"),
    Menu::Item(c"Iconify", c"I"),
    Menu::Bar,
    Menu::Item(c"Quit", c"Q"),
    Menu::Title(c"View"),
    Menu::Item(c"Specimen", c"1"),
    Menu::Item(c"Character map", c"2"),
    Menu::Item(c"Details", c"3"),
];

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

/// Builds the window, runs `run` with it, and closes everything.
pub fn with_gui<R>(libs: &Libs, families: &[Family], run: impl FnOnce(&mut Gui<'_>) -> R) -> Result<R, Unavailable> {
    let classes = Classes::open().map_err(Unavailable::Classes)?;
    let screen = libs.intuition.LockPubScreen(None).ok_or_else(|| Unavailable::Failed("there is no public screen to open on".into()))?;
    let port = libs.exec.CreateMsgPort().ok_or_else(|| Unavailable::Failed("no memory for a message port".into()))?;
    let toolkit = Toolkit::new(libs, &classes, &screen);
    let mut gui = Gui::build(libs, &toolkit, &screen, &port, families).ok_or_else(|| Unavailable::Failed("cannot create the window's gadgets".into()))?;
    Ok(run(&mut gui))
}

pub struct Gui<'t> {
    libs: &'t Libs,
    toolkit: &'t Toolkit<'t>,
    screen: &'t Screen<'t>,
    window: WindowObject<'t, 't>,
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
    icon: Option<AppIcon<'t>>,
    pub view: View,
    /// What last went wrong, for the user and for the self-test.
    pub fault: Option<String>,
}

impl<'t> Gui<'t> {
    fn build(libs: &'t Libs, toolkit: &'t Toolkit<'t>, screen: &'t Screen<'t>, port: &'t amiga_sys::exec::MsgPort<'t>, families: &'t [Family]) -> Option<Self> {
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
        let window = toolkit.window(c"Fontbook", saved_snapshot(libs), &MENUS, port, root)?;
        let look = Look::of(libs, screen);
        let mut gui = Self { libs, toolkit, screen, window, list, tabs, sizes, size, slider, styles, text, preview, file, families, look, icon: None, view, fault: None };
        gui.select_family(0);
        Some(gui)
    }

    /// Opens the window and draws the page.
    pub fn open(&mut self) -> Result<(), String> {
        if !self.window.open() {
            return Err("cannot open the window: the screen may be too small for it".into());
        }
        self.refresh();
        Ok(())
    }

    pub fn is_open(&self) -> bool {
        self.window.window().is_some()
    }

    /// Waits for the user until the window is closed or Ctrl-C arrives.
    pub fn run(&mut self) -> Result<(), String> {
        loop {
            let icon = self.icon.as_ref().map_or(0, AppIcon::signal_mask);
            let signals = self.libs.exec.Wait(self.window.signal_mask() | icon | t::SIGBREAKF_CTRL_C);
            if signals & t::SIGBREAKF_CTRL_C != 0 {
                return Ok(());
            }
            if self.icon.as_ref().is_some_and(AppIcon::activated) {
                self.uniconify()?;
            }
            if self.drain() {
                return Ok(());
            }
        }
    }

    /// Handles everything the window has waiting. True when the program should end.
    pub fn drain(&mut self) -> bool {
        while let Some(event) = self.window.next_event() {
            if self.handle(event) {
                return true;
            }
        }
        false
    }

    /// Acts on one event. True when the program should end.
    pub fn handle(&mut self, event: Event) -> bool {
        let done = match event {
            Event::Close | Event::Menu(0, 7) => return true,
            Event::Gadget(id, _) => self.gadget(id),
            Event::Menu(0, 1) => self.print_list(),
            Event::Menu(0, 2) => self.export(),
            Event::Menu(0, 4) => self.snapshot(),
            Event::Menu(0, 5) | Event::Iconify => self.iconify(),
            Event::Menu(1, item @ 1..=3) => {
                self.toolkit.set_value(self.tabs, self.window.window(), Value::Tab, item as u32 - 1);
                self.gadget(GID_TABS)
            }
            Event::Resized => Ok(self.refresh()),
            _ => Ok(()),
        };
        if let Err(fault) = done {
            self.libs.intuition.DisplayBeep(self.screen);
            eprintln!("fontbook: {fault}");
            self.fault = Some(fault);
        }
        false
    }

    /// Sets a gadget as the user would and handles its release.
    pub fn drive(&mut self, id: u16, value: u32) {
        let target = match id {
            GID_LIST => Some((self.list, Value::Row)),
            GID_TABS => Some((self.tabs, Value::Tab)),
            GID_SIZES => Some((self.sizes, Value::Choice)),
            GID_SIZE => Some((self.size, Value::Number)),
            GID_SLIDER => Some((self.slider, Value::Level)),
            GID_BOLD | GID_ITALIC | GID_UNDERLINE => Some((self.styles[(id - GID_BOLD) as usize].0, Value::Checked)),
            _ => None,
        };
        if let Some((gadget, which)) = target {
            self.toolkit.set_value(gadget, self.window.window(), which, value);
        }
        self.handle(Event::Gadget(id, value as u16));
    }

    /// A gadget was released: read it and act.
    fn gadget(&mut self, id: u16) -> Result<(), String> {
        let toolkit = self.toolkit;
        match id {
            // A click on a column title sorts the list and selects nothing.
            GID_LIST if toolkit.title_clicked(self.list).is_some() => return Ok(()),
            GID_LIST => match toolkit.selected_row(self.list) {
                Some(index) => self.select_family(index),
                None => return Ok(()),
            },
            GID_TABS => self.view.tab = Tab::from_number(toolkit.value(self.tabs, Value::Tab)),
            GID_SIZES => {
                let choice = toolkit.value(self.sizes, Value::Choice) as usize;
                if let Some(size) = self.view.family.as_ref().and_then(|family| family.sizes.get(choice).copied()) {
                    self.set_size(size);
                }
            }
            GID_SIZE => self.set_size(toolkit.value(self.size, Value::Number) as u16),
            GID_SLIDER => self.set_size(toolkit.value(self.slider, Value::Level) as u16),
            GID_BOLD | GID_ITALIC | GID_UNDERLINE => self.view.style = self.styles.iter().filter(|(gadget, _)| toolkit.value(*gadget, Value::Checked) != 0).fold(0, |style, (_, bit)| style | bit),
            GID_TEXT => self.view.text = toolkit.text(self.text),
            GID_PREVIEW => {
                if let (Some(window), Some((left, top, ..))) = (self.window.window(), toolkit.area(self.preview)) {
                    let (x, y) = window.mouse();
                    self.click(x - left, y - top);
                }
                return Ok(());
            }
            GID_FILE => {
                if let Some(window) = self.window.window() {
                    toolkit.request_file(self.file, window);
                }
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
        self.toolkit.set_choices(self.sizes, self.window.window(), &choices, 0);
        self.set_size(size);
    }

    /// Makes `size` the size shown, in the view and in the three gadgets that show it.
    fn set_size(&mut self, size: u16) {
        let size = size.clamp(4, sys::MAX_SIZE);
        let window = self.window.window();
        self.view.size = size;
        self.toolkit.set_value(self.size, window, Value::Number, size as u32);
        self.toolkit.set_value(self.slider, window, Value::Level, size.min(100) as u32);
        if let Some(position) = self.view.family.as_ref().and_then(|family| family.sizes.iter().position(|&listed| listed == size)) {
            self.toolkit.set_value(self.sizes, window, Value::Choice, position as u32);
        }
    }

    /// A click at a point of the page: on the character map it picks a character.
    pub fn click(&mut self, x: i16, y: i16) {
        let Some((_, _, width, height)) = self.toolkit.area(self.preview) else { return };
        if let (Tab::CharMap, Some(code)) = (self.view.tab, render::map_cell_at(width as u16, height as u16, x, y)) {
            self.view.glyph = code;
            self.refresh();
        }
    }

    /// Where the cell of a character is on the page, for the self-test's click.
    pub fn cell_centre(&self, code: u8) -> Option<(i16, i16)> {
        let (_, _, width, height) = self.toolkit.area(self.preview)?;
        let (left, top, cell_width, cell_height) = render::map_grid(width as u16, height as u16);
        Some((left + (code % 16) as i16 * cell_width + cell_width / 2, top + (code / 16) as i16 * cell_height + cell_height / 2))
    }

    /// Draws the page for the view and copies it into the window.
    pub fn refresh(&mut self) {
        let (Some(window), Some((left, top, width, height))) = (self.window.window(), self.toolkit.area(self.preview)) else { return };
        let page = render::page(self.libs, &self.view, width as u16, height as u16, &self.look);
        self.fault = page.as_ref().err().cloned();
        let page = match page {
            Ok(page) => Some(page),
            Err(fault) => render::message_page(self.libs, &fault, width as u16, height as u16, &self.look),
        };
        if let Some(page) = page {
            window.with_rast_port(self.libs, |port| self.libs.gfx.BltBitMapRastPort(&page.bitmap, 0, 0, port, left, top, width, height, 0xC0));
        }
    }

    /// How many of the page's pixels in the window, sampled every third each
    /// way, are not the background: what a user would see of it.
    pub fn ink_in_window(&self) -> usize {
        let (Some(window), Some((left, top, width, height))) = (self.window.window(), self.toolkit.area(self.preview)) else { return 0 };
        let background = self.look.pens.background as u32;
        let gfx = &self.libs.gfx;
        window.with_rast_port(self.libs, |port| (0..height).step_by(3).map(|y| (0..width).step_by(3).filter(|&x| gfx.ReadPixel(port, left + x, top + y).is_some_and(|pen| pen != background)).count()).sum())
    }

    pub fn set_text(&mut self, text: &str) {
        self.toolkit.set_text(self.text, self.window.window(), text);
        self.handle(Event::Gadget(GID_TEXT, 0));
    }

    pub fn set_export_path(&mut self, path: &str) {
        self.toolkit.set_path(self.file, self.window.window(), path);
    }

    /// The row a family has in the list as it is sorted now.
    pub fn row_of(&self, family: usize) -> Option<u32> {
        self.toolkit.row_position(self.list, family)
    }

    /// Sorts the list as a click on a column title does; returns the family now first.
    pub fn sort(&mut self, column: u32, reverse: bool) -> Option<usize> {
        self.toolkit.sort(self.list, self.window.window(), column, reverse);
        self.toolkit.first_row(self.list)
    }

    pub fn depth(&self) -> u8 {
        self.look.depth
    }

    /// The number the size gadget shows.
    pub fn shown_size(&self) -> u32 {
        self.toolkit.value(self.size, Value::Number)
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

    /// Saves where the window is now.
    pub fn snapshot(&mut self) -> Result<(), String> {
        let window = self.window.window().ok_or("the window is not open")?;
        save_prefs(self.libs, Some(&window.inner_box().format()))
    }

    /// Where the window is now.
    pub fn window_box(&self) -> Option<Snapshot> {
        self.window.window().map(|window| window.inner_box())
    }

    /// Hides the window and puts an icon on the Workbench in its place.
    pub fn iconify(&mut self) -> Result<(), String> {
        if self.icon.is_none() {
            self.icon = Some(AppIcon::add(self.libs, "Fontbook")?);
            self.window.close();
        }
        Ok(())
    }

    /// Takes the icon away and shows the window again.
    pub fn uniconify(&mut self) -> Result<(), String> {
        self.icon = None;
        self.open()
    }
}
