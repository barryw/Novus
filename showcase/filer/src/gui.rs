//! The two-pane window: what it shows and what each button, menu item, key
//! and click does. The same handlers serve the user and the unattended test,
//! which answers the requesters from a [`Script`].
//!
//! The window, its menus and what its gadgets show belong to a [`Stage`].
//! The gadgets themselves and the menu strip are guards of `amiga-sys` that
//! borrow the window, so they live in [`Stage::session`], shaped like the C
//! event loop: a gadget list for each size of the window, a strip for each
//! change of a checkmark, and inside both a [`Gui`] that handles events.

use crate::engine::{Engine, OpError};
use crate::entry::{Entry, SortKey};
use crate::gt::{self, Env, Event, Faces, Fonts, Gadget, Kind, Panel, Spec, View};
use crate::layout::{self, BUTTONS, Command, ID_BUTTON, ID_CANCEL, ID_DETAIL, ID_FIELD, ID_LINE, ID_LIST, ID_OK, ID_PATH, ID_STATUS, ID_VOLUME, MAX_VOLUMES, Measure};
use crate::sys::{self, AppWindow, Libs, Notify};
use crate::text::{self, fit, join, parse_protection, protection_text, size_text, status_text, to_cstring};
use amiga_layout::Size;
use amiga_sys::exec::MsgPort;
use amiga_sys::gadtools::{MenuTag, Menus, NewMenu};
use amiga_sys::intuition::{FULLMENUNUM, MenuStrip, Window};
use amiga_sys::types as t;
use std::collections::VecDeque;
use std::ffi::CStr;

const ITEM: u8 = t::NM_ITEM as u8;
const CHECKED: u16 = t::CHECKED as u16;
const ENABLED: u16 = t::ITEMENABLED as u16;
const NO_MEMORY: &str = "there is no memory for the gadgets";

const fn title(label: &'static CStr) -> NewMenu<'static> {
    NewMenu::new(t::NM_TITLE as u8, label, None, 0, 0, 0)
}

/// An item with its Right-Amiga key; it carries its command's code.
const fn item(label: &'static CStr, key: &'static CStr, command: Command) -> NewMenu<'static> {
    NewMenu::new(ITEM, label, Some(key), 0, 0, command.code())
}

const BAR: NewMenu<'static> = NewMenu::barlabel(ITEM);

/// The menus, in the order of the Amiga User Interface Style Guide: Project
/// first, Settings last, the program's own between. The guide's letters
/// (N O S A P Q X C V Z) are used for nothing but what it gives them to.
pub const MENU: [NewMenu<'static>; 33] = [
    title(c"Project"),
    item(c"About...", c"?", Command::About),
    BAR,
    item(c"Quit Filer...", c"Q", Command::Quit),
    title(c"Files"),
    item(c"Copy", c"Y", Command::Copy),
    item(c"Move", c"M", Command::Move),
    item(c"Rename...", c"E", Command::Rename),
    item(c"Delete...", c"D", Command::Delete),
    BAR,
    item(c"MakeDir...", c"K", Command::MakeDir),
    BAR,
    item(c"Protect...", c"B", Command::Protect),
    item(c"Comment...", c"G", Command::Comment),
    item(c"Info...", c"I", Command::Info),
    title(c"Select"),
    item(c"All", c"H", Command::All),
    item(c"None", c"J", Command::Clear),
    BAR,
    item(c"Pattern...", c"W", Command::Select),
    title(c"Panes"),
    item(c"Parent", c"U", Command::Parent),
    item(c"Root", c"R", Command::Root),
    item(c"Choose Directory...", c"L", Command::Choose),
    BAR,
    item(c"Other Pane", c"T", Command::OtherPane),
    BAR,
    item(c"Refresh", c"F", Command::Refresh),
    title(c"Settings"),
    NewMenu::new(ITEM, c"Show Icons?", None, (t::CHECKIT | t::MENUTOGGLE | t::CHECKED) as u16, 0, Command::Icons.code()),
    BAR,
    NewMenu::new(ITEM, c"Save Settings", None, 0, 0, Command::Save.code()),
    NewMenu::END,
];

/// Where the window opens and what the panes show first: from the
/// program's tool types when started from Workbench.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settings {
    pub left: i16,
    pub top: i16,
    pub dirs: [String; 2],
    /// False to leave `.info` files out of the lists.
    pub icons: bool,
    /// The program whose icon holds the settings, if it has one.
    pub icon: Option<String>,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings { left: 0, top: 11, dirs: ["SYS:".to_string(), "RAM:".to_string()], icons: true, icon: None }
    }
}

/// The user's part in an unattended run: what is typed into each requester
/// in turn, and a record of every message shown.
#[derive(Default)]
pub struct Script {
    pub answers: VecDeque<String>,
    pub shown: Vec<String>,
    /// Press Cancel in the progress window after this many objects.
    pub cancel_after: Option<usize>,
    /// For each requester and operation: whether the menus were ghosted
    /// while it had the program.
    pub ghosted: Vec<bool>,
}

/// The ports the window listens at besides its own: created before the
/// window and deleted after it.
pub struct Ports<'a> {
    pub notify: MsgPort<'a>,
    pub app: MsgPort<'a>,
}

#[derive(Default)]
pub struct Pane<'a> {
    pub dir: String,
    pub entries: Vec<Entry>,
    /// The entry clicked last, shown in full below the lists.
    cursor: Option<usize>,
    clicked: Option<(usize, (u32, u32))>,
    notify: Option<Notify<'a>>,
    /// How often the directory was read again.
    pub reloads: u32,
}

/// The window that shows an operation's progress and can cancel it.
struct Progress<'p, 's, 'a> {
    form: Option<&'p mut View<'s, 'a>>,
    fonts: &'a dyn Measure,
    engine: Engine<'a>,
    steps: usize,
    cancel_after: Option<usize>,
    interrupted: bool,
}

impl Progress<'_, '_, '_> {
    /// Shows the object being worked on; false once the user cancelled.
    fn step(&mut self, path: &str) -> bool {
        self.steps += 1;
        if self.cancel_after.is_some_and(|limit| self.steps > limit) {
            return false;
        }
        if let Some(form) = &mut self.form {
            put(form, self.fonts, ID_FIELD, path, true);
            while let Some(event) = form.poll() {
                if matches!(event, Event::Close | Event::Gadget { id: ID_CANCEL, .. }) {
                    return false;
                }
            }
        }
        self.interrupted = self.engine.interrupted();
        !self.interrupted
    }
}

/// What the program knows and shows, whatever gadgets are in the window.
pub struct State<'a> {
    engine: Engine<'a>,
    env: Env<'a>,
    ports: &'a Ports<'a>,
    /// The menu number of each command's item.
    numbers: Vec<(Command, u16)>,
    /// The directories to show when the first gadgets are there.
    start: Option<[String; 2]>,
    /// Characters of an entry's name a list row shows at the lists' width.
    name_width: usize,
    pub panes: [Pane<'a>; 2],
    pub active: usize,
    pub volumes: Vec<String>,
    /// True if Workbench took the window as an AppWindow.
    pub app_window: bool,
    pub script: Option<Script>,
    /// True if the lists show `.info` files: the checkmark of "Show Icons?".
    pub show_icons: bool,
    /// The program whose icon "Save Settings" writes.
    icon: Option<String>,
    /// How often the gadgets were made again for a new size.
    pub rebuilds: u32,
    /// True while a requester or an operation has the program.
    busy: bool,
    /// True once the window has another size than its gadgets were made for.
    resized: bool,
    quit: bool,
}

impl State<'_> {
    pub fn number(&self, command: Command) -> Option<u16> {
        self.numbers.iter().find(|entry| entry.0 == command).map(|entry| entry.1)
    }

    /// Gives the toggle item the checkmark the program's state asks for:
    /// what C does between `ClearMenuStrip` and `ResetMenuStrip`.
    fn mark(&self, menus: &mut Menus<'_>) {
        if let Some(mut item) = self.number(Command::Icons).and_then(|number| menus.item_mut(number)) {
            let flags = item.flags();
            item.set_flags(if self.show_icons { flags | CHECKED } else { flags & !CHECKED });
        }
    }
}

/// What decides which commands can be used now.
#[derive(Clone, Copy)]
struct Facts {
    busy: bool,
    /// The active pane has entries, selected entries, an entry a command
    /// would work on, and a parent directory.
    entries: bool,
    marked: bool,
    chosen: bool,
    below_root: bool,
    asl: bool,
    icon: bool,
}

impl Facts {
    fn allows(self, command: Command) -> bool {
        use Command::*;
        !self.busy
            && match command {
                Copy | Move | Rename | Delete | Protect | Comment | Info => self.chosen,
                Clear => self.marked,
                All | Select => self.entries,
                Parent | Root => self.below_root,
                Choose => self.asl,
                Save => self.icon,
                MakeDir | Refresh | OtherPane | About | Quit | Icons => true,
            }
    }
}

/// What ends a turn of [`Stage::session`].
pub enum Flow<R> {
    /// The session is over, with this result.
    Done(R),
    /// The window has a new size: the gadgets are to be made again.
    Rebuild,
    /// A checkmark no longer says what the program does: the strip is to be
    /// cleared, the item changed and the strip put back.
    Remenu,
}

/// The window with its gadgets and its menu strip in place.
pub struct Gui<'g, 's, 'a> {
    pub state: &'g mut State<'a>,
    pub view: &'g mut View<'s, 'a>,
    pub menus: &'g Menus<'a>,
    strip: &'g MenuStrip<'g>,
}

/// Shows `text` in a text line, cut to the room the line has: at its end,
/// or with `keep_end` at its start.
fn put(form: &mut View<'_, '_>, fonts: &dyn Measure, id: u16, text: &str, keep_end: bool) {
    let room = form.rect(id).map_or(0, layout::room);
    form.set_text(id, &fit(text, room, keep_end, |text| fonts.width(text)));
}

fn gadget(id: u16, kind: Kind, text: &str) -> Gadget {
    Gadget { id, kind, text: text.to_string() }
}

fn button(id: u16, text: &str) -> Gadget {
    gadget(id, Kind::Button { keyed: true }, text)
}

impl<'a> Gui<'_, '_, 'a> {
    /// New gadgets are in the window: the first ones get the start
    /// directories, later ones the list rows and text lines for their widths.
    fn arrive(&mut self) {
        self.state.resized = false;
        let name_width = self.view.rect(ID_LIST).map_or(0, |list| layout::name_width(list, self.state.env.fonts.cell()));
        let changed = std::mem::replace(&mut self.state.name_width, name_width) != name_width;
        if let Some(dirs) = self.state.start.take() {
            for (pane, dir) in dirs.iter().enumerate() {
                // A start directory that cannot be read is reported; RAM: always can.
                if !self.set_dir(pane, dir) {
                    self.set_dir(pane, "RAM:");
                }
            }
            return;
        }
        if changed {
            for pane in 0..2 {
                let rows = self.rows(pane);
                self.view.set_list(ID_LIST + pane as u16, &rows, true);
            }
        }
        self.show_status();
    }

    fn put(&mut self, id: u16, text: &str) {
        put(self.view, self.state.env.fonts, id, text, false);
    }

    fn rows(&self, pane: usize) -> Vec<String> {
        self.state.panes[pane].entries.iter().map(|entry| entry.row(self.state.name_width, &self.state.engine.date_text(entry.stamp)[2..10])).collect()
    }

    fn facts(&self) -> Facts {
        let (state, libs) = (&*self.state, self.libs());
        let pane = &state.panes[state.active];
        Facts {
            busy: state.busy,
            entries: !pane.entries.is_empty(),
            marked: pane.entries.iter().any(|entry| entry.selected),
            chosen: !self.selection().is_empty(),
            below_root: text::parent(&pane.dir).is_some(),
            asl: libs.asl.is_some(),
            icon: libs.icon.is_some() && state.icon.is_some(),
        }
    }

    /// The `Flags` of a command's menu item: `ITEMENABLED`, `CHECKED`.
    pub fn flags(&self, command: Command) -> Option<u16> {
        let number = self.state.number(command)?;
        self.libs().intuition.ItemAddress(self.menus, number).map(|item| item.flags())
    }

    /// Ghosts the menu items that cannot be used now and brings back those
    /// that can (`OffMenu`, `OnMenu`). Called whenever the state may have
    /// changed; only the items whose state did change are touched.
    fn ghost(&self) {
        let (intuition, facts) = (&self.libs().intuition, self.facts());
        for &(command, number) in &self.state.numbers {
            match (self.flags(command).is_some_and(|flags| flags & ENABLED != 0), facts.allows(command)) {
                (false, true) => drop(intuition.OnMenu(self.strip, number)),
                (true, false) => drop(intuition.OffMenu(self.strip, number)),
                _ => {}
            }
        }
    }

    /// Runs something that keeps the program from its window, with every
    /// menu item ghosted meanwhile.
    fn busy<R>(&mut self, work: impl FnOnce(&mut Self) -> R) -> R {
        let was = std::mem::replace(&mut self.state.busy, true);
        self.ghost();
        let ghosted = self.flags(Command::MakeDir).is_some_and(|flags| flags & ENABLED == 0);
        if let Some(script) = &mut self.state.script {
            script.ghosted.push(ghosted);
        }
        let result = work(self);
        self.state.busy = was;
        self.ghost();
        result
    }

    /// What the session has to do before more events are handled, if anything.
    pub fn turn<R>(&self) -> Option<Flow<R>> {
        if self.state.resized {
            return Some(Flow::Rebuild);
        }
        let checked = self.flags(Command::Icons).is_some_and(|flags| flags & CHECKED != 0);
        (checked != self.state.show_icons).then_some(Flow::Remenu)
    }

    /// Handles events until the user quits or presses Ctrl-C, or the
    /// session has to make the gadgets or the strip again.
    pub fn run(&mut self) -> Flow<()> {
        let exec = &self.libs().exec;
        let signals = self.view.signal_mask() | self.state.ports.notify.signal_mask() | self.state.ports.app.signal_mask() | t::SIGBREAKF_CTRL_C;
        while exec.Wait(signals) & t::SIGBREAKF_CTRL_C == 0 && self.pump() {
            if let Some(turn) = self.turn() {
                return turn;
            }
        }
        Flow::Done(())
    }

    /// Handles everything that is waiting: window events, notifications
    /// from the filing systems, icons dropped. False once it is time to quit.
    pub fn pump(&mut self) -> bool {
        let (libs, ports) = (self.libs(), self.state.ports);
        while let Some(event) = self.view.poll() {
            if !self.handle(event) {
                return false;
            }
            if self.state.resized {
                // The gadgets are of another size: the rest waits for the
                // new ones, and the next `Wait` must not wait for it.
                libs.exec.SetSignal(self.view.signal_mask(), self.view.signal_mask());
                return true;
            }
        }
        let mut changed = sys::notifications(&libs.exec, &ports.notify);
        changed.sort_unstable();
        changed.dedup();
        for pane in changed.into_iter().filter(|&pane| pane < 2) {
            self.reload(pane as usize);
        }
        for dropped in sys::drops(&libs.exec, &libs.dos, &ports.app) {
            let pane = usize::from(self.view.rect(ID_PATH + 1).is_some_and(|right| dropped.x >= right.x));
            // A file's icon shows the directory the file is in.
            let is_dir = self.state.engine.stat(&dropped.path).is_ok_and(|entry| entry.dir);
            let dir = if is_dir { &dropped.path } else { text::parent(&dropped.path).unwrap_or(&dropped.path) };
            self.set_dir(pane, dir);
        }
        self.ghost();
        !self.state.quit
    }

    /// Acts on one event and brings the menus up to date; false to quit.
    pub fn handle(&mut self, event: Event) -> bool {
        let go = self.act(event);
        self.ghost();
        go
    }

    fn act(&mut self, event: Event) -> bool {
        match event {
            Event::Close => return false,
            Event::Resized => self.state.resized = !self.view.settled(),
            Event::Key(key) => return layout::for_key(key).is_none_or(|command| self.command(command)),
            Event::Menu(first) => {
                // Every item the user picked before letting go of the menu
                // button, in the order picked: each names the next.
                let intuition = &self.libs().intuition;
                let (mut picked, mut number) = (Vec::new(), first);
                // ponytail: 64 picks at most, in case a chain ever runs in a ring.
                while let Some(item) = intuition.ItemAddress(self.menus, number).filter(|_| picked.len() < 64) {
                    picked.push(item.user_data());
                    number = item.next_select();
                }
                return picked.into_iter().all(|code| Command::from_code(code).is_none_or(|command| self.command(command)));
            }
            Event::Gadget { id, code, time } => match id {
                ID_PATH | 2 => {
                    self.activate(usize::from(id - ID_PATH));
                    let path = self.view.string(id);
                    self.set_dir(self.state.active, &path);
                }
                ID_LIST | 4 => self.click(usize::from(id - ID_LIST), usize::from(code), time),
                id if id >= ID_BUTTON => return BUTTONS.get(usize::from(id - ID_BUTTON)).is_none_or(|entry| self.command(entry.0)),
                id if id >= ID_VOLUME => {
                    if let Some(volume) = self.state.volumes.get(usize::from(id - ID_VOLUME)).cloned() {
                        self.set_dir(self.state.active, &volume);
                    }
                }
                _ => {}
            },
        }
        true
    }

    /// Runs a command on the active pane, if it can be used now: a ghosted
    /// menu item's button and key do nothing either. False to quit.
    pub fn command(&mut self, command: Command) -> bool {
        if !self.facts().allows(command) {
            return true;
        }
        let engine = self.state.engine;
        let active = self.state.active;
        let dir = self.state.panes[active].dir.clone();
        let chosen = self.selection();
        let first = chosen.first().and_then(|name| self.state.panes[active].entries.iter().find(|entry| &entry.name == name)).cloned();
        let mut result = Ok(());
        match command {
            Command::Quit => return self.confirm("Quit Filer?", c"Quit|Cancel") != 1,
            Command::OtherPane => self.activate(1 - active),
            Command::Parent => {
                if let Some(parent) = text::parent(&dir) {
                    self.set_dir(active, parent);
                }
            }
            Command::Root => {
                if let Some(root) = text::root(&dir) {
                    self.set_dir(active, root);
                }
            }
            Command::Refresh => {}
            // The lists are read again below, with or without the icons.
            Command::Icons => self.state.show_icons = !self.state.show_icons,
            Command::Save => result = self.save(),
            Command::All | Command::Clear => {
                self.state.panes[active].entries.iter_mut().for_each(|entry| entry.selected = command == Command::All);
                self.show(active, true);
                return true;
            }
            Command::Select => {
                let Some(pattern) = self.ask("Select by pattern", "#?") else { return true };
                let pane = &mut self.state.panes[active];
                let names: Vec<&str> = pane.entries.iter().map(|entry| entry.name.as_str()).collect();
                match engine.matches(&pattern, &names) {
                    Ok(matched) => pane.entries.iter_mut().zip(matched).for_each(|(entry, matched)| entry.selected = matched),
                    Err(error) => result = Err(error),
                }
            }
            Command::MakeDir => {
                let Some(name) = self.ask("Name of the new directory", "") else { return true };
                result = engine.make_dir(&join(&dir, &name));
            }
            Command::Rename => {
                let Some(entry) = first else { return true };
                let Some(name) = self.ask("New name", &entry.name) else { return true };
                let path = join(&dir, &entry.name);
                result = engine.rename(&path, &name);
                let icon = format!("{path}.info");
                if result.is_ok() && !text::is_icon(&entry.name) && engine.exists(&icon) {
                    result = engine.rename(&icon, &format!("{name}.info"));
                }
            }
            Command::Protect => {
                let Some(entry) = first else { return true };
                let now = protection_text(entry.protection).replace('-', "");
                let Some(bits) = self.ask("Protection: hsparwed, or +s-d to change", &now) else { return true };
                for name in &chosen {
                    let Some(old) = self.state.panes[active].entries.iter().find(|entry| &entry.name == name).map(|entry| entry.protection) else { continue };
                    result = match parse_protection(&bits, old) {
                        Some(new) => result.and(engine.protect(&join(&dir, name), new)),
                        None => Err(OpError::Invalid(format!("{bits} is not a set of protection bits"))),
                    };
                }
            }
            Command::Comment => {
                let Some(entry) = first else { return true };
                let Some(comment) = self.ask("Comment", &entry.comment) else { return true };
                result = chosen.iter().try_for_each(|name| engine.comment(&join(&dir, name), &comment));
            }
            Command::Info => {
                if let Some(entry) = first {
                    result = self.info(&join(&dir, &entry.name));
                }
                return self.report(result);
            }
            Command::Copy | Command::Move => result = self.transfer(&dir, chosen, command == Command::Move),
            Command::Delete => {
                let names = engine.with_icons(&dir, &chosen);
                if names.is_empty() || self.confirm(&format!("Delete {} objects from\n{dir}\nand everything in them?", names.len()), c"Delete|Cancel") != 1 {
                    return true;
                }
                result = self.with_progress(c"Deleting", |_, progress| names.iter().try_for_each(|name| engine.delete(&join(&dir, name), true, false, &mut |path| progress.step(path)).map(drop)));
            }
            Command::Choose => {
                let picked = match (&engine.libs.asl, &mut self.state.script) {
                    (_, Some(script)) => script.answers.pop_front(),
                    (Some(asl), None) => self.busy(|gui| sys::choose_dir(asl, gui.view.window(), &dir)),
                    (None, None) => None,
                };
                if let Some(picked) = picked {
                    self.set_dir(active, &picked);
                }
            }
            Command::About => self.alert(concat!("Filer ", env!("CARGO_PKG_VERSION"), "\nA two-pane directory utility.\nWritten in Rust with the Novus toolchain\nand its amiga-sys crate.")),
        }
        // Whatever happened, show what is on the disk now.
        self.volumes_changed();
        self.reload(0);
        self.reload(1);
        self.report(result)
    }

    /// Writes where the window is, what the panes show and whether icons
    /// are listed into the tool types of the program's icon; its other tool
    /// types stay.
    fn save(&mut self) -> Result<(), OpError> {
        let (Some(icon), Some(program)) = (&self.libs().icon, self.state.icon.clone()) else { return Ok(()) };
        let (window, state) = (self.view.window(), &*self.state);
        let old = sys::icon_info(icon, &program).map_or(Vec::new(), |info| info.tool_types);
        let set = [
            ("LEFT", window.left_edge().to_string()),
            ("TOP", window.top_edge().to_string()),
            ("LEFTDIR", state.panes[0].dir.clone()),
            ("RIGHTDIR", state.panes[1].dir.clone()),
            ("ICONS", if state.show_icons { "YES" } else { "NO" }.to_string()),
        ];
        let all = text::tool_types(&old, &set);
        let all: Vec<&str> = all.iter().map(String::as_str).collect();
        sys::write_icon(icon, &program, None, &all).map_err(|error| OpError::Dos { doing: "save the settings in the icon of", path: program, code: error.code })
    }

    /// Shows an error to the user. Returns true: an error does not quit.
    fn report(&mut self, result: Result<(), OpError>) -> bool {
        if let Err(error) = result {
            let message = self.state.engine.describe(&error);
            self.alert(&message);
        }
        true
    }

    /// Copies or moves the chosen entries of `dir` to the other pane's directory.
    fn transfer(&mut self, dir: &str, chosen: Vec<String>, moving: bool) -> Result<(), OpError> {
        let engine = self.state.engine;
        let target = self.state.panes[1 - self.state.active].dir.clone();
        if target.eq_ignore_ascii_case(dir) {
            self.alert("Both panes show the same directory.");
            return Ok(());
        }
        self.with_progress(if moving { c"Moving" } else { c"Copying" }, |gui, progress| {
            let mut result = Ok(());
            for name in engine.with_icons(dir, &chosen) {
                let (from, to) = (join(dir, &name), join(&target, &name));
                if engine.exists(&to) {
                    match gui.confirm(&format!("{to}\nis there already. Replace it?"), c"Replace|Skip|Cancel") {
                        1 => {}
                        2 => continue,
                        _ => break,
                    }
                    if moving {
                        result = engine.delete(&to, true, false, &mut |path| progress.step(path)).map(drop);
                    }
                }
                let mut step = |path: &str| progress.step(path);
                result = result.and_then(|()| (if moving { engine.move_to(&from, &to, &mut step) } else { engine.copy(&from, &to, true, &mut step) }).map(drop));
                if result.is_err() {
                    break;
                }
            }
            result
        })
    }

    /// The names the next command works on: the selected entries, or the
    /// one clicked last if none is selected.
    fn selection(&self) -> Vec<String> {
        let pane = &self.state.panes[self.state.active];
        let selected: Vec<String> = pane.entries.iter().filter(|entry| entry.selected).map(|entry| entry.name.clone()).collect();
        if selected.is_empty() { pane.cursor.and_then(|cursor| pane.entries.get(cursor)).map(|entry| entry.name.clone()).into_iter().collect() } else { selected }
    }

    fn activate(&mut self, pane: usize) {
        if self.state.active != pane {
            self.state.active = pane;
            self.show_status();
        }
    }

    /// A click on a list row selects or deselects it; a double click enters
    /// a directory or shows a file's information.
    fn click(&mut self, pane: usize, index: usize, time: (u32, u32)) {
        self.activate(pane);
        let Some(entry) = self.state.panes[pane].entries.get(index).cloned() else { return };
        let double = self.state.panes[pane].clicked.take().is_some_and(|(last, at)| last == index && self.libs().intuition.DoubleClick(at.0, at.1, time.0, time.1));
        if double {
            let path = join(&self.state.panes[pane].dir, &entry.name);
            if entry.dir {
                self.set_dir(pane, &path);
            } else {
                let result = self.info(&path);
                self.report(result);
            }
            return;
        }
        let state = &mut self.state.panes[pane];
        state.entries[index].selected = !entry.selected;
        state.cursor = Some(index);
        state.clicked = Some((index, time));
        self.show(pane, true);
    }

    /// Reads a directory for a pane: without the `.info` files if they are
    /// not to be shown.
    fn read(&self, dir: &str) -> Result<Vec<Entry>, OpError> {
        let mut entries = self.state.engine.read_dir(dir, SortKey::Name)?;
        entries.retain(|entry| self.state.show_icons || !text::is_icon(&entry.name));
        Ok(entries)
    }

    /// Makes `path` the directory of a pane, if it can be read; otherwise
    /// says why and leaves the pane as it was.
    pub fn set_dir(&mut self, pane: usize, path: &str) -> bool {
        let (engine, ports) = (self.state.engine, self.state.ports);
        match engine.full_path(path).and_then(|full| self.read(&full).map(|entries| (full, entries))) {
            Ok((full, entries)) => {
                // The old request is ended before the new one starts.
                self.state.panes[pane].notify = None;
                let notify = Notify::start(&engine.libs.dos, &ports.notify, &full, pane as u32);
                self.state.panes[pane] = Pane { dir: full, entries, notify, reloads: self.state.panes[pane].reloads, ..Pane::default() };
                self.show(pane, false);
                true
            }
            Err(error) => {
                self.view.set_string(ID_PATH + pane as u16, &self.state.panes[pane].dir);
                self.report(Err(error));
                false
            }
        }
    }

    /// Reads a pane's directory again, keeping the selection by name. A
    /// directory that is gone is replaced by its nearest surviving parent.
    pub fn reload(&mut self, pane: usize) {
        self.state.panes[pane].reloads += 1;
        let mut dir = self.state.panes[pane].dir.clone();
        match self.read(&dir) {
            Ok(mut entries) => {
                let state = &mut self.state.panes[pane];
                let cursor = state.cursor.and_then(|cursor| state.entries.get(cursor)).map(|entry| entry.name.clone());
                for entry in &mut entries {
                    entry.selected = state.entries.iter().any(|old| old.selected && old.name == entry.name);
                }
                state.cursor = cursor.and_then(|name| entries.iter().position(|entry| entry.name == name));
                state.entries = entries;
                self.show(pane, true);
            }
            Err(_) => {
                while let Some(parent) = text::parent(&dir).map(str::to_string) {
                    dir = parent;
                    if self.state.engine.exists(&dir) {
                        break;
                    }
                }
                self.state.panes[pane].dir.clear();
                if !self.set_dir(pane, &dir) {
                    self.set_dir(pane, "RAM:");
                }
            }
        }
    }

    /// Looks for volumes that came or went. The buttons are made with the
    /// window, so a change is only reported in the detail line.
    fn volumes_changed(&mut self) {
        let mut now = sys::volumes(&self.libs().dos);
        now.truncate(MAX_VOLUMES);
        if now != self.state.volumes {
            self.put(ID_DETAIL, layout::VOLUMES_CHANGED);
        }
    }

    fn show(&mut self, pane: usize, keep_place: bool) {
        self.view.set_string(ID_PATH + pane as u16, &self.state.panes[pane].dir);
        let rows = self.rows(pane);
        self.view.set_list(ID_LIST + pane as u16, &rows, keep_place);
        self.show_status();
    }

    fn show_status(&mut self) {
        let fonts = self.state.env.fonts;
        for pane in 0..2 {
            let state = &self.state.panes[pane];
            let selected = state.entries.iter().filter(|entry| entry.selected).count();
            let free = self.state.engine.space(&state.dir).ok().map(|(free, _)| free);
            // In full if the line is wide enough, or else in short.
            let [full, short] = status_text(pane == self.state.active, selected, state.entries.len(), free);
            let room = self.view.rect(ID_STATUS + pane as u16).map_or(0, layout::room);
            self.put(ID_STATUS + pane as u16, if fonts.width(&full) <= room { &full } else { &short });
        }
        let state = &self.state.panes[self.state.active];
        let detail = state.cursor.and_then(|cursor| state.entries.get(cursor)).map_or(String::new(), |entry| {
            let size = if entry.dir { "<dir>".to_string() } else { size_text(entry.size) };
            format!("{}  {size}  {}  {}  {}", entry.name, self.state.engine.date_text(entry.stamp), protection_text(entry.protection), entry.comment)
        });
        self.put(ID_DETAIL, &detail);
    }

    pub fn fonts(&self) -> &'a dyn Measure {
        self.state.env.fonts
    }

    pub fn screen_size(&self) -> Size {
        let screen = self.state.env.screen;
        Size { w: screen.width(), h: screen.height() }
    }

    pub fn libs(&self) -> &'a Libs {
        self.state.engine.libs
    }

    /// True while a pane's directory is watched with `StartNotify`.
    pub fn watching(&self, pane: usize) -> bool {
        self.state.panes[pane].notify.is_some()
    }

    /// The port AppMessages arrive at.
    pub fn app_port(&self) -> &'a MsgPort<'a> {
        &self.state.ports.app
    }

    /// A small window of the same screen, placed over the main one, as
    /// large as its layout needs.
    fn dialog_spec<'t>(&self, title: &'t CStr) -> Spec<'t> {
        let window = self.view.window();
        Spec { title, left: window.left_edge() + 40, top: window.top_edge() + 24, size: None, menus: false }
    }

    /// Waits on a dialog until `done` returns something for an event; `None`
    /// if the dialog is closed or Ctrl-C pressed, which also quits the program.
    fn modal<R>(&mut self, form: &mut View<'_, 'a>, mut done: impl FnMut(&View<'_, 'a>, Event) -> Option<R>) -> Option<R> {
        loop {
            if self.libs().exec.Wait(form.signal_mask() | t::SIGBREAKF_CTRL_C) & t::SIGBREAKF_CTRL_C != 0 {
                self.state.quit = true;
                return None;
            }
            while let Some(event) = form.poll() {
                if event == Event::Close {
                    return None;
                }
                if let Some(result) = done(form, event) {
                    return Some(result);
                }
            }
        }
    }

    /// Asks for a line of text in a requester window. `None` if cancelled.
    fn ask(&mut self, title: &str, initial: &str) -> Option<String> {
        let gadgets = vec![gadget(ID_FIELD, Kind::Entry(255), initial), button(ID_OK, "_OK"), button(ID_CANCEL, "_Cancel")];
        let (env, title) = (self.state.env, to_cstring(title));
        let spec = self.dialog_spec(&title);
        self.busy(|gui| {
            gt::dialog(env, &spec, gadgets, layout::ask(env.fonts), |form| {
                let form = form?;
                if let Some(script) = &mut gui.state.script {
                    // The answer goes through the real gadget.
                    let answer = script.answers.pop_front()?;
                    form.set_string(ID_FIELD, &answer);
                    while form.poll().is_some() {}
                    return Some(form.string(ID_FIELD));
                }
                gui.modal(form, |form, event| match event {
                    Event::Gadget { id: ID_FIELD | ID_OK, .. } | Event::Key(b'o' | b'\r') => Some(Some(form.string(ID_FIELD))),
                    Event::Gadget { id: ID_CANCEL, .. } | Event::Key(b'c' | 0x1B) => Some(None),
                    _ => None,
                })?
            })
        })
    }

    /// Shows a requester and returns the gadget chosen, 0 for the rightmost.
    fn confirm(&mut self, message: &str, gadgets: &CStr) -> i32 {
        let scripted = self.state.script.as_mut().map(|script| {
            script.shown.push(message.to_string());
            script.answers.pop_front().and_then(|answer| answer.parse().ok()).unwrap_or(0)
        });
        self.busy(|gui| gt::request(&gui.libs().intuition, Some(gui.view.window()), c"Filer", message, gadgets, scripted))
    }

    fn alert(&mut self, message: &str) {
        // The scripted answer queue is for questions; an alert takes none.
        if let Some(script) = &mut self.state.script {
            script.answers.push_front("0".to_string());
        }
        self.confirm(message, c"OK");
    }

    /// Runs an operation with its progress window open, which can cancel
    /// it. An operation still runs if the window could not be opened.
    fn with_progress<R>(&mut self, title: &CStr, work: impl FnOnce(&mut Self, &mut Progress<'_, '_, 'a>) -> R) -> R {
        let gadgets = vec![gadget(ID_FIELD, Kind::Text, ""), button(ID_CANCEL, "_Cancel")];
        let (env, spec) = (self.state.env, self.dialog_spec(title));
        self.busy(|gui| {
            gt::dialog(env, &spec, gadgets, layout::progress(env.fonts), |form| {
                let cancel_after = gui.state.script.as_ref().and_then(|script| script.cancel_after);
                let mut progress = Progress { form, fonts: env.fonts, engine: gui.state.engine, steps: 0, cancel_after, interrupted: false };
                let result = work(gui, &mut progress);
                gui.state.quit |= progress.interrupted;
                result
            })
        })
    }

    /// The Info window: what DOS says about an object and what its icon holds.
    fn info(&mut self, path: &str) -> Result<(), OpError> {
        let info = self.state.engine.info(path)?;
        let entry = &info.entry;
        let size = if entry.dir { "directory".to_string() } else { format!("{} bytes", entry.size) };
        let mut lines = vec![info.path.clone(), format!("{size}, {}", protection_text(entry.protection)), info.date.clone(), format!("Comment: {}", entry.comment)];
        let tool_types = match &info.icon {
            Some(icon) => {
                lines.push(format!("Icon: {}, default tool: {}", icon.kind, if icon.default_tool.is_empty() { "none" } else { &icon.default_tool }));
                icon.tool_types.clone()
            }
            None => {
                lines.push("No icon".to_string());
                Vec::new()
            }
        };
        let mut gadgets: Vec<Gadget> = (0..lines.len() as u16).map(|index| gadget(ID_LINE + index, Kind::Text, "")).collect();
        gadgets.extend([gadget(ID_FIELD, Kind::List, ""), button(ID_OK, "_OK")]);
        let (env, spec) = (self.state.env, self.dialog_spec(c"Information"));
        self.busy(|gui| {
            gt::dialog(env, &spec, gadgets, layout::info(env.fonts, lines.len() as u16), |form| {
                let Some(form) = form else { return };
                for (index, line) in lines.iter().enumerate() {
                    put(form, env.fonts, ID_LINE + index as u16, line, false);
                }
                form.set_list(ID_FIELD, &tool_types, false);
                if let Some(script) = &mut gui.state.script {
                    script.shown.extend(lines.into_iter().chain(tool_types));
                    while form.poll().is_some() {}
                    return;
                }
                gui.modal(form, |_, event| matches!(event, Event::Gadget { id: ID_OK, .. } | Event::Key(b'o' | b'\r' | 0x1B)).then_some(()));
            })
        });
        Ok(())
    }
}

/// The main window, its menus and everything that outlives the gadgets in
/// it; [`Stage::session`] puts gadgets and menu strip in place.
pub struct Stage<'a> {
    env: Env<'a>,
    window: &'a Window<'a>,
    menus: Menus<'a>,
    panel: Panel,
    state: State<'a>,
    /// True once `SetMenuStrip` took the menus: `ResetMenuStrip` does from then on.
    strip_set: bool,
}

impl<'a> Stage<'a> {
    /// Runs the program's window the way a C event loop does, with the
    /// guards of `amiga-sys` as its local variables: a gadget list made for
    /// the size the window has and added to it, the menu strip attached,
    /// and then `body`, which handles events. When `body` returns
    /// [`Flow::Remenu`] the strip is cleared, the checkmark changed and the
    /// strip put back (`ClearMenuStrip`, `ResetMenuStrip`); for
    /// [`Flow::Rebuild`] the gadgets leave the window and are freed, the
    /// window is cleared, and a new list is made for the new size
    /// (`RemoveGList`, `FreeGadgets`, `CreateGadgetA`, `AddGList`). `body`
    /// is then called again. Its result ends the session.
    pub fn session<R>(&mut self, mut body: impl FnMut(&mut Gui<'_, '_, 'a>) -> Flow<R>) -> Result<R, String> {
        let Stage { env, window, menus, panel, state, strip_set } = self;
        let (env, window, intuition) = (*env, *window, env.intuition);
        loop {
            if panel.builds() > 0 {
                gt::erase(env, window);
            }
            let list = env.gadtools.CreateContext().ok_or(NO_MEMORY)?;
            let mut view = View::attach(env, window, &list, panel).ok_or(NO_MEMORY)?;
            let mut fresh = true;
            let flow = loop {
                state.mark(menus);
                let strip = if *strip_set { intuition.ResetMenuStrip(window, menus) } else { intuition.SetMenuStrip(window, menus) }.ok_or("the menus cannot be attached to the window")?;
                *strip_set = true;
                let mut gui = Gui { state: &mut *state, view: &mut view, menus: &*menus, strip: &strip };
                if std::mem::take(&mut fresh) {
                    gui.arrive();
                }
                gui.ghost();
                match body(&mut gui) {
                    Flow::Remenu => continue,
                    flow => break flow,
                }
            };
            drop(view);
            match flow {
                Flow::Done(result) => return Ok(result),
                _ => state.rebuilds += 1,
            }
        }
    }

    /// A session for something done once.
    pub fn with<R>(&mut self, once: impl FnOnce(&mut Gui<'_, '_, 'a>) -> R) -> Result<R, String> {
        let mut once = Some(once);
        self.session(|gui| Flow::Done(once.take().map(|once| once(gui))))?.ok_or_else(|| "the session ended twice".to_string())
    }
}

/// The menu number of each command's item, found the way a pick is: every
/// item of the menus by its number (`ItemAddress`), which carries its
/// command's code.
fn numbers(libs: &Libs, menus: &Menus<'_>) -> Vec<(Command, u16)> {
    let item = |number| libs.intuition.ItemAddress(menus, number).map(|item| Command::from_code(item.user_data()));
    let mut numbers = Vec::new();
    for menu in 0..31 {
        let all = (0..63).map(|item| FULLMENUNUM(menu, item, t::NOSUB as u16));
        numbers.extend(all.map_while(|number| Some((item(number)?, number))).filter_map(|(command, number)| Some((command?, number))));
    }
    numbers
}

/// Opens the window on the default public screen with its menus, runs
/// `body` with it and closes everything again, in the reverse order of
/// opening.
pub fn with_gui<R>(libs: &Libs, settings: &Settings, script: Option<Script>, body: impl FnOnce(&mut Stage<'_>) -> R) -> Result<R, String> {
    let screen = libs.intuition.LockPubScreen(None).ok_or("there is no public screen to open on")?;
    let visual = libs.gadtools.GetVisualInfoA(&screen).ok_or(NO_MEMORY)?;
    let port = || libs.exec.CreateMsgPort().ok_or("no free signal for a message port");
    let ports = Ports { notify: port()?, app: port()? };
    let faces = Faces::open(&libs.graphics, &screen).ok_or("the screen's fonts cannot be opened")?;
    let bitmap = libs.graphics.InitBitMap(1, 16, 1).ok_or("no memory to measure text")?;
    let fonts = Fonts::new(&faces, &bitmap).ok_or("no memory to measure text")?;
    let env = Env { intuition: &libs.intuition, gadtools: &libs.gadtools, screen: &screen, visual: &visual, faces: &faces, fonts: &fonts };

    let mut volumes = sys::volumes(&libs.dos);
    volumes.truncate(MAX_VOLUMES);
    let mut gadgets = Vec::new();
    for pane in 0..2 {
        gadgets.extend([gadget(ID_PATH + pane, Kind::Entry(255), ""), gadget(ID_LIST + pane, Kind::List, ""), gadget(ID_STATUS + pane, Kind::Text, "")]);
    }
    gadgets.push(gadget(ID_DETAIL, Kind::Text, ""));
    gadgets.extend(volumes.iter().enumerate().map(|(index, volume)| gadget(ID_VOLUME + index as u16, Kind::Button { keyed: false }, volume.trim_end_matches(':'))));
    gadgets.extend(BUTTONS.iter().enumerate().map(|(index, entry)| button(ID_BUTTON + index as u16, entry.1)));
    let panel = Panel::new(gadgets, layout::main(&fonts, volumes.len()));
    // As large as the screen leaves room for below and right of the
    // window's corner; the user sizes it from there.
    let size = Size { w: screen.width() - settings.left, h: screen.height() - settings.top };
    let window = gt::open(env, &Spec { title: c"Filer", left: settings.left, top: settings.top, size: Some(size), menus: true }, panel.min())?;
    let app = libs.workbench.as_ref().and_then(|workbench| AppWindow::add(workbench, &libs.exec, &libs.dos, &window, &ports.app));

    // The menus, the C way: a NewMenu array, CreateMenusA, LayoutMenusA;
    // the session attaches them with SetMenuStrip.
    let array = MENU;
    let mut menus = libs.gadtools.CreateMenusA(&array, &[]).map_err(|code| format!("the menus cannot be made (GadTools error {code})"))?;
    if !libs.gadtools.LayoutMenusA(&mut menus, &visual, &[MenuTag::GTMN_NewLookMenus(true)]) {
        return Err("the menus cannot be laid out".to_string());
    }
    let state = State {
        engine: Engine { libs },
        env,
        ports: &ports,
        numbers: numbers(libs, &menus),
        start: Some(settings.dirs.clone()),
        name_width: 0,
        panes: Default::default(),
        active: 0,
        volumes,
        app_window: app.is_some(),
        script,
        show_icons: settings.icons,
        icon: settings.icon.clone(),
        rebuilds: 0,
        busy: false,
        resized: false,
        quit: false,
    };
    let mut stage = Stage { env, window: &window, menus, panel, state, strip_set: false };
    Ok(body(&mut stage))
}

/// The settings in the tool types of the icon of `program`: `LEFT` and `TOP`
/// place the window, `LEFTDIR` and `RIGHTDIR` name the start directories,
/// `ICONS=NO` leaves the `.info` files out of the lists.
pub fn settings_from_icon(libs: &Libs, program: &str) -> Settings {
    let mut settings = Settings::default();
    let Some((icon, object)) = libs.icon.as_ref().and_then(|icon| Some((icon, icon.GetDiskObject(&*to_cstring(program))?))) else { return settings };
    let value = |name: &CStr| icon.FindToolType(&object, name).map(|value| text::latin1(value.to_bytes()));
    let number = |name: &CStr, default: i16| value(name).and_then(|value| value.trim().parse().ok()).unwrap_or(default);
    (settings.left, settings.top) = (number(c"LEFT", settings.left), number(c"TOP", settings.top));
    for (dir, name) in settings.dirs.iter_mut().zip([c"LEFTDIR", c"RIGHTDIR"]) {
        *dir = value(name).filter(|value| !value.is_empty()).unwrap_or(dir.clone());
    }
    settings.icons = !value(c"ICONS").is_some_and(|value| value.trim().eq_ignore_ascii_case("NO"));
    settings.icon = Some(program.to_string());
    settings
}
