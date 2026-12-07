//! The two-pane window: what it shows and what each button, menu item, key
//! and click does. The same handlers serve the user and the unattended test,
//! which answers the requesters from a [`Script`].

use crate::engine::{Engine, OpError};
use crate::entry::{Entry, SortKey};
use crate::gt::{self, Event, Form, Gadget, Kind, MenuSpec, Spec, Visual};
use crate::layout::{self, BUTTONS, Command, ID_BUTTON, ID_DETAIL, ID_LIST, ID_PATH, ID_STATUS, ID_VOLUME, Layout, MAX_VOLUMES, Rect};
use crate::sys::{self, Libs, Notify};
use crate::text::{self, join, parse_protection, protection_text, size_text, to_cstring};
use amiga_sys::exec::MsgPort;
use amiga_sys::intuition::Screen;
use amiga_sys::types as t;
use std::collections::VecDeque;
use std::ffi::CStr;

static MENUS: [MenuSpec; 4] = [
    MenuSpec { title: c"Project", items: &[(c"Choose directory...", c"L"), (c"Refresh", c"F"), (c"About...", c"?"), (c"Quit", c"Q")] },
    MenuSpec {
        title: c"Entries",
        items: &[(c"Copy", c"C"), (c"Move", c"M"), (c"Rename...", c"N"), (c"Delete...", c"D"), (c"Make directory...", c"K"), (c"Protect...", c"P"), (c"Comment...", c"O"), (c"Information...", c"I")],
    },
    MenuSpec { title: c"Select", items: &[(c"Pattern...", c"S"), (c"All", c"A"), (c"None", c"Z")] },
    MenuSpec { title: c"Go", items: &[(c"Parent", c"U"), (c"Root", c"R"), (c"Other pane", c"T")] },
];

/// The command of each menu item, in the order of [`MENUS`].
const MENU_COMMANDS: [&[Command]; 4] = [
    &[Command::Choose, Command::Refresh, Command::About, Command::Quit],
    &[Command::Copy, Command::Move, Command::Rename, Command::Delete, Command::MakeDir, Command::Protect, Command::Comment, Command::Info],
    &[Command::Select, Command::All, Command::Clear],
    &[Command::Parent, Command::Root, Command::OtherPane],
];

/// Where the window opens and what the panes show first: from the
/// program's tool types when started from Workbench.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settings {
    pub left: i16,
    pub top: i16,
    pub dirs: [String; 2],
}

impl Default for Settings {
    fn default() -> Settings {
        Settings { left: 0, top: 11, dirs: ["SYS:".to_string(), "RAM:".to_string()] }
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
struct Progress<'a> {
    form: Option<Form<'a>>,
    engine: Engine<'a>,
    steps: usize,
    cancel_after: Option<usize>,
    interrupted: bool,
}

impl Progress<'_> {
    /// Shows the object being worked on; false once the user cancelled.
    fn step(&mut self, path: &str) -> bool {
        self.steps += 1;
        if self.cancel_after.is_some_and(|limit| self.steps > limit) {
            return false;
        }
        if let Some(form) = &mut self.form {
            let tail: String = path.chars().skip(path.chars().count().saturating_sub(44)).collect();
            form.set_text(1, &tail);
            while let Some(event) = form.poll() {
                if matches!(event, Event::Close | Event::Gadget { id: 2, .. }) {
                    return false;
                }
            }
        }
        self.interrupted = self.engine.interrupted();
        !self.interrupted
    }
}

pub struct Gui<'a> {
    engine: Engine<'a>,
    screen: &'a Screen<'a>,
    visual: &'a Visual<'a>,
    ports: &'a Ports<'a>,
    form: Form<'a>,
    layout: Layout,
    pub panes: [Pane<'a>; 2],
    pub active: usize,
    pub volumes: Vec<String>,
    /// True if Workbench took the window as an AppWindow.
    pub app_window: bool,
    pub script: Option<Script>,
    quit: bool,
}

fn button(id: u16, rect: Rect, text: &str, keyed: bool) -> Gadget {
    Gadget { id, kind: Kind::Button { keyed }, rect, text: text.to_string() }
}

impl<'a> Gui<'a> {
    pub fn open(libs: &'a Libs, screen: &'a Screen<'a>, visual: &'a Visual<'a>, ports: &'a Ports<'a>, settings: &Settings, script: Option<Script>) -> Result<Gui<'a>, String> {
        let mut volumes = sys::volumes(&libs.dos);
        volumes.truncate(MAX_VOLUMES);
        let layout = layout::layout(screen.width(), screen.height(), volumes.len());
        let mut gadgets = Vec::new();
        for pane in 0..2 {
            let id = pane as u16;
            gadgets.push(Gadget { id: ID_PATH + id, kind: Kind::Entry(255), rect: layout.path[pane], text: String::new() });
            gadgets.push(Gadget { id: ID_LIST + id, kind: Kind::List, rect: layout.list[pane], text: String::new() });
            gadgets.push(Gadget { id: ID_STATUS + id, kind: Kind::Text, rect: layout.status[pane], text: String::new() });
        }
        gadgets.push(Gadget { id: ID_DETAIL, kind: Kind::Text, rect: layout.detail, text: String::new() });
        for (index, (volume, rect)) in volumes.iter().zip(&layout.volumes).enumerate() {
            let label: String = volume.trim_end_matches(':').chars().take((rect.w as usize / 8).saturating_sub(1)).collect();
            gadgets.push(button(ID_VOLUME + index as u16, *rect, &label, false));
        }
        for (index, (entry, rect)) in BUTTONS.iter().zip(&layout.buttons).enumerate() {
            gadgets.push(button(ID_BUTTON + index as u16, *rect, entry.1, true));
        }
        let spec = Spec { title: c"Filer", left: settings.left, top: settings.top, width: layout.width, height: layout.height, gadgets, menus: &MENUS };
        let mut form = Form::open(&libs.intuition, &libs.gadtools, screen, visual, spec).ok_or("cannot open the window: the screen is too small or memory is short")?;
        let app_window = libs.workbench.as_ref().is_some_and(|workbench| form.add_app_window(workbench, &ports.app));
        let mut gui = Gui { engine: Engine { libs }, screen, visual, ports, form, layout, panes: Default::default(), active: 0, volumes, app_window, script, quit: false };
        for pane in 0..2 {
            // A start directory that cannot be read is reported; RAM: always can.
            if !gui.set_dir(pane, &settings.dirs[pane]) {
                gui.set_dir(pane, "RAM:");
            }
        }
        Ok(gui)
    }

    /// Handles events until the user quits or presses Ctrl-C.
    pub fn run(&mut self) {
        let exec = &self.engine.libs.exec;
        let signals = self.form.signal_mask() | self.ports.notify.signal_mask() | self.ports.app.signal_mask() | t::SIGBREAKF_CTRL_C;
        while exec.Wait(signals) & t::SIGBREAKF_CTRL_C == 0 && self.pump() {}
    }

    /// Handles everything that is waiting: window events, notifications
    /// from the filing systems, icons dropped. False once it is time to quit.
    pub fn pump(&mut self) -> bool {
        let libs = self.engine.libs;
        while let Some(event) = self.form.poll() {
            if !self.handle(event) {
                return false;
            }
        }
        let mut changed = sys::notifications(&libs.exec, &self.ports.notify);
        changed.sort_unstable();
        changed.dedup();
        for pane in changed.into_iter().filter(|&pane| pane < 2) {
            self.reload(pane as usize);
        }
        for dropped in sys::drops(&libs.exec, &libs.dos, &self.ports.app) {
            let pane = usize::from(dropped.x >= self.form.window().width() / 2);
            // A file's icon shows the directory the file is in.
            let is_dir = self.engine.stat(&dropped.path).is_ok_and(|entry| entry.dir);
            let dir = if is_dir { &dropped.path } else { text::parent(&dropped.path).unwrap_or(&dropped.path) };
            self.set_dir(pane, dir);
        }
        !self.quit
    }

    /// Acts on one event; false to quit.
    pub fn handle(&mut self, event: Event) -> bool {
        match event {
            Event::Close => return false,
            Event::Key(key) => return layout::for_key(key).is_none_or(|command| self.command(command)),
            Event::Menu { menu, item } => return MENU_COMMANDS.get(menu).and_then(|items| items.get(item)).is_none_or(|&command| self.command(command)),
            Event::Gadget { id, code, time } => match id {
                ID_PATH | 2 => {
                    self.activate(usize::from(id - ID_PATH));
                    let path = self.form.string(id);
                    self.set_dir(self.active, &path);
                }
                ID_LIST | 4 => self.click(usize::from(id - ID_LIST), usize::from(code), time),
                id if id >= ID_BUTTON => return BUTTONS.get(usize::from(id - ID_BUTTON)).is_none_or(|entry| self.command(entry.0)),
                id if id >= ID_VOLUME => {
                    if let Some(volume) = self.volumes.get(usize::from(id - ID_VOLUME)).cloned() {
                        self.set_dir(self.active, &volume);
                    }
                }
                _ => {}
            },
        }
        true
    }

    /// Runs a command on the active pane; false to quit.
    pub fn command(&mut self, command: Command) -> bool {
        let engine = self.engine;
        let dir = self.panes[self.active].dir.clone();
        let chosen = self.selection();
        let first = chosen.first().and_then(|name| self.panes[self.active].entries.iter().find(|entry| &entry.name == name)).cloned();
        let mut result = Ok(());
        match command {
            Command::Quit => return false,
            Command::OtherPane => self.activate(1 - self.active),
            Command::Parent => {
                if let Some(parent) = text::parent(&dir) {
                    self.set_dir(self.active, parent);
                }
            }
            Command::Root => {
                if let Some(root) = text::root(&dir) {
                    self.set_dir(self.active, root);
                }
            }
            Command::Refresh => {}
            Command::All | Command::Clear => {
                self.panes[self.active].entries.iter_mut().for_each(|entry| entry.selected = command == Command::All);
                self.show(self.active, true);
                return true;
            }
            Command::Select => {
                let Some(pattern) = self.ask("Select by pattern", "#?") else { return true };
                let pane = &mut self.panes[self.active];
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
                    let Some(old) = self.panes[self.active].entries.iter().find(|entry| &entry.name == name).map(|entry| entry.protection) else { continue };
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
                let mut progress = self.progress(c"Deleting");
                result = names.iter().try_for_each(|name| engine.delete(&join(&dir, name), true, false, &mut |path| progress.step(path)).map(drop));
                self.quit |= progress.interrupted;
            }
            Command::Choose => {
                let libs = engine.libs;
                let picked = match (&libs.asl, &mut self.script) {
                    (_, Some(script)) => script.answers.pop_front(),
                    (Some(asl), None) => sys::choose_dir(asl, self.form.window(), &dir),
                    (None, None) => {
                        self.alert("asl.library is not installed:\ntype the directory into the path field instead.");
                        None
                    }
                };
                if let Some(picked) = picked {
                    self.set_dir(self.active, &picked);
                }
            }
            Command::About => self.alert("Filer, a two-pane directory utility.\nWritten in Rust with the Novus toolchain\nand its amiga-sys crate."),
        }
        // Whatever happened, show what is on the disk now.
        self.volumes_changed();
        self.reload(0);
        self.reload(1);
        self.report(result)
    }

    /// Shows an error to the user. Returns true: an error does not quit.
    fn report(&mut self, result: Result<(), OpError>) -> bool {
        if let Err(error) = result {
            let message = self.engine.describe(&error);
            self.alert(&message);
        }
        true
    }

    /// Copies or moves the chosen entries of `dir` to the other pane's directory.
    fn transfer(&mut self, dir: &str, chosen: Vec<String>, moving: bool) -> Result<(), OpError> {
        let engine = self.engine;
        let target = self.panes[1 - self.active].dir.clone();
        if target.eq_ignore_ascii_case(dir) {
            self.alert("Both panes show the same directory.");
            return Ok(());
        }
        let mut progress = self.progress(if moving { c"Moving" } else { c"Copying" });
        let mut result = Ok(());
        for name in engine.with_icons(dir, &chosen) {
            let (from, to) = (join(dir, &name), join(&target, &name));
            if engine.exists(&to) {
                match self.confirm(&format!("{to}\nis there already. Replace it?"), c"Replace|Skip|Cancel") {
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
        self.quit |= progress.interrupted;
        result
    }

    /// The names the next command works on: the selected entries, or the
    /// one clicked last if none is selected.
    fn selection(&self) -> Vec<String> {
        let pane = &self.panes[self.active];
        let selected: Vec<String> = pane.entries.iter().filter(|entry| entry.selected).map(|entry| entry.name.clone()).collect();
        if selected.is_empty() { pane.cursor.and_then(|cursor| pane.entries.get(cursor)).map(|entry| entry.name.clone()).into_iter().collect() } else { selected }
    }

    fn activate(&mut self, pane: usize) {
        if self.active != pane {
            self.active = pane;
            self.show_status();
        }
    }

    /// A click on a list row selects or deselects it; a double click enters
    /// a directory or shows a file's information.
    fn click(&mut self, pane: usize, index: usize, time: (u32, u32)) {
        self.activate(pane);
        let Some(entry) = self.panes[pane].entries.get(index).cloned() else { return };
        let double = self.panes[pane].clicked.take().is_some_and(|(last, at)| last == index && self.engine.libs.intuition.DoubleClick(at.0, at.1, time.0, time.1));
        if double {
            let path = join(&self.panes[pane].dir, &entry.name);
            if entry.dir {
                self.set_dir(pane, &path);
            } else {
                let result = self.info(&path);
                self.report(result);
            }
            return;
        }
        let state = &mut self.panes[pane];
        state.entries[index].selected = !entry.selected;
        state.cursor = Some(index);
        state.clicked = Some((index, time));
        self.show(pane, true);
    }

    /// Makes `path` the directory of a pane, if it can be read; otherwise
    /// says why and leaves the pane as it was.
    pub fn set_dir(&mut self, pane: usize, path: &str) -> bool {
        let engine = self.engine;
        match engine.full_path(path).and_then(|full| engine.read_dir(&full, SortKey::Name).map(|entries| (full, entries))) {
            Ok((full, entries)) => {
                // The old request is ended before the new one starts.
                self.panes[pane].notify = None;
                let notify = Notify::start(&engine.libs.dos, &self.ports.notify, &full, pane as u32);
                self.panes[pane] = Pane { dir: full, entries, notify, reloads: self.panes[pane].reloads, ..Pane::default() };
                self.show(pane, false);
                true
            }
            Err(error) => {
                self.form.set_string(ID_PATH + pane as u16, &self.panes[pane].dir);
                self.report(Err(error));
                false
            }
        }
    }

    /// Reads a pane's directory again, keeping the selection by name. A
    /// directory that is gone is replaced by its nearest surviving parent.
    pub fn reload(&mut self, pane: usize) {
        let state = &mut self.panes[pane];
        state.reloads += 1;
        match self.engine.read_dir(&state.dir, SortKey::Name) {
            Ok(mut entries) => {
                let cursor = state.cursor.and_then(|cursor| state.entries.get(cursor)).map(|entry| entry.name.clone());
                for entry in &mut entries {
                    entry.selected = state.entries.iter().any(|old| old.selected && old.name == entry.name);
                }
                state.cursor = cursor.and_then(|name| entries.iter().position(|entry| entry.name == name));
                state.entries = entries;
                self.show(pane, true);
            }
            Err(_) => {
                let mut dir = state.dir.clone();
                while let Some(parent) = text::parent(&dir).map(str::to_string) {
                    dir = parent;
                    if self.engine.exists(&dir) {
                        break;
                    }
                }
                state.dir.clear();
                if !self.set_dir(pane, &dir) {
                    self.set_dir(pane, "RAM:");
                }
            }
        }
    }

    /// Looks for volumes that came or went. The buttons are made with the
    /// window, so a change is only reported in the detail line.
    fn volumes_changed(&mut self) {
        let mut now = sys::volumes(&self.engine.libs.dos);
        now.truncate(MAX_VOLUMES);
        if now != self.volumes {
            self.form.set_text(ID_DETAIL, "The mounted volumes changed: start Filer again to get their buttons.");
        }
    }

    fn show(&mut self, pane: usize, keep_place: bool) {
        let state = &self.panes[pane];
        let rows: Vec<String> = state.entries.iter().map(|entry| entry.row(self.layout.name_width, &self.engine.date_text(entry.stamp)[2..10])).collect();
        self.form.set_string(ID_PATH + pane as u16, &state.dir);
        self.form.set_list(ID_LIST + pane as u16, &rows, keep_place);
        self.show_status();
    }

    fn show_status(&mut self) {
        for pane in 0..2 {
            let state = &self.panes[pane];
            let selected = state.entries.iter().filter(|entry| entry.selected).count();
            let free = self.engine.space(&state.dir).map_or(String::new(), |(free, _)| format!(", {}K free", free / 1024));
            let mark = if pane == self.active { '\u{bb}' } else { ' ' };
            self.form.set_text(ID_STATUS + pane as u16, &format!("{mark} {} entries, {selected} selected{free}", state.entries.len()));
        }
        let state = &self.panes[self.active];
        let detail = state.cursor.and_then(|cursor| state.entries.get(cursor)).map_or(String::new(), |entry| {
            let size = if entry.dir { "<dir>".to_string() } else { size_text(entry.size) };
            format!("{}  {size}  {}  {}  {}", entry.name, self.engine.date_text(entry.stamp), protection_text(entry.protection), entry.comment)
        });
        self.form.set_text(ID_DETAIL, &detail);
    }

    pub fn libs(&self) -> &'a Libs {
        self.engine.libs
    }

    /// True while a pane's directory is watched with `StartNotify`.
    pub fn watching(&self, pane: usize) -> bool {
        self.panes[pane].notify.is_some()
    }

    /// The port AppMessages arrive at, and the window's width.
    pub fn app_port(&self) -> (&'a MsgPort<'a>, i16) {
        (&self.ports.app, self.form.window().width())
    }

    /// A small window of the same screen, placed over the main one.
    fn dialog(&self, title: &CStr, width: i16, height: i16, gadgets: Vec<Gadget>) -> Option<Form<'a>> {
        let (libs, window) = (self.engine.libs, self.form.window());
        let spec = Spec { title, left: window.left_edge() + 40, top: window.top_edge() + 24, width, height, gadgets, menus: &[] };
        Form::open(&libs.intuition, &libs.gadtools, self.screen, self.visual, spec)
    }

    /// Waits on a dialog until `done` returns something for an event; `None`
    /// if the dialog is closed or Ctrl-C pressed, which also quits the program.
    fn modal<R>(&mut self, form: &mut Form<'a>, mut done: impl FnMut(&Form<'a>, Event) -> Option<R>) -> Option<R> {
        loop {
            if self.engine.libs.exec.Wait(form.signal_mask() | t::SIGBREAKF_CTRL_C) & t::SIGBREAKF_CTRL_C != 0 {
                self.quit = true;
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
        let gadgets = vec![
            Gadget { id: 1, kind: Kind::Entry(255), rect: Rect { x: 4, y: 4, w: 332, h: 12 }, text: initial.to_string() },
            button(2, Rect { x: 4, y: 20, w: 80, h: 12 }, "_OK", true),
            button(3, Rect { x: 256, y: 20, w: 80, h: 12 }, "_Cancel", true),
        ];
        let mut form = self.dialog(&to_cstring(title), 340, 36, gadgets)?;
        if let Some(script) = &mut self.script {
            // The answer goes through the real gadget.
            let answer = script.answers.pop_front()?;
            form.set_string(1, &answer);
            while form.poll().is_some() {}
            return Some(form.string(1));
        }
        self.modal(&mut form, |form, event| match event {
            Event::Gadget { id: 1 | 2, .. } | Event::Key(b'o' | b'\r') => Some(Some(form.string(1))),
            Event::Gadget { id: 3, .. } | Event::Key(b'c' | 0x1B) => Some(None),
            _ => None,
        })?
    }

    /// Shows a requester and returns the gadget chosen, 0 for the rightmost.
    fn confirm(&mut self, message: &str, gadgets: &CStr) -> i32 {
        let scripted = self.script.as_mut().map(|script| {
            script.shown.push(message.to_string());
            script.answers.pop_front().and_then(|answer| answer.parse().ok()).unwrap_or(0)
        });
        gt::request(&self.engine.libs.intuition, Some(self.form.window()), c"Filer", message, gadgets, scripted)
    }

    fn alert(&mut self, message: &str) {
        // The scripted answer queue is for questions; an alert takes none.
        if let Some(script) = &mut self.script {
            script.answers.push_front("0".to_string());
        }
        self.confirm(message, c"OK");
    }

    fn progress(&mut self, title: &CStr) -> Progress<'a> {
        let gadgets = vec![
            Gadget { id: 1, kind: Kind::Text, rect: Rect { x: 4, y: 4, w: 372, h: 12 }, text: String::new() },
            button(2, Rect { x: 150, y: 20, w: 80, h: 12 }, "_Cancel", true),
        ];
        let form = self.dialog(title, 380, 36, gadgets);
        // An operation still runs if its window could not be opened.
        Progress { form, engine: self.engine, steps: 0, cancel_after: self.script.as_ref().and_then(|script| script.cancel_after), interrupted: false }
    }

    /// The Info window: what DOS says about an object and what its icon holds.
    fn info(&mut self, path: &str) -> Result<(), OpError> {
        let info = self.engine.info(path)?;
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
        let text = |index: usize, text: &String| Gadget { id: 10 + index as u16, kind: Kind::Text, rect: Rect { x: 4, y: 4 + 14 * index as i16, w: 412, h: 12 }, text: text.clone() };
        let mut gadgets: Vec<Gadget> = lines.iter().enumerate().map(|(index, line)| text(index, line)).collect();
        gadgets.push(Gadget { id: 1, kind: Kind::List, rect: Rect { x: 4, y: 76, w: 412, h: 44 }, text: String::new() });
        gadgets.push(button(2, Rect { x: 170, y: 124, w: 80, h: 12 }, "_OK", true));
        let Some(mut form) = self.dialog(c"Information", 420, 140, gadgets) else { return Ok(()) };
        form.set_list(1, &tool_types, false);
        if let Some(script) = &mut self.script {
            script.shown.extend(lines.into_iter().chain(tool_types));
            while form.poll().is_some() {}
            return Ok(());
        }
        self.modal(&mut form, |_, event| matches!(event, Event::Gadget { id: 2, .. } | Event::Key(b'o' | b'\r' | 0x1B)).then_some(()));
        Ok(())
    }
}

impl Drop for Gui<'_> {
    fn drop(&mut self) {
        // Workbench must stop sending before its last messages are answered.
        self.form.remove_app_window();
        let libs = self.engine.libs;
        sys::drops(&libs.exec, &libs.dos, &self.ports.app);
    }
}

/// Opens the window on the default public screen, runs `body` with it and
/// closes everything again, in the reverse order of opening.
pub fn with_gui<R>(libs: &Libs, settings: &Settings, script: Option<Script>, body: impl FnOnce(&mut Gui<'_>) -> R) -> Result<R, String> {
    let screen = libs.intuition.LockPubScreen(None).ok_or("there is no public screen to open on")?;
    let visual = Visual::new(&libs.gadtools, &screen).ok_or("no memory for the gadgets")?;
    let port = || libs.exec.CreateMsgPort().ok_or("no free signal for a message port");
    let ports = Ports { notify: port()?, app: port()? };
    let mut gui = Gui::open(libs, &screen, &visual, &ports, settings, script)?;
    Ok(body(&mut gui))
}

/// The settings in the tool types of the icon of `program`: `LEFT` and `TOP`
/// place the window, `LEFTDIR` and `RIGHTDIR` name the start directories.
pub fn settings_from_icon(libs: &Libs, program: &str) -> Settings {
    let mut settings = Settings::default();
    let Some((icon, object)) = libs.icon.as_ref().and_then(|icon| Some((icon, icon.GetDiskObject(&*to_cstring(program))?))) else { return settings };
    let value = |name: &CStr| icon.FindToolType(&object, name).map(|value| text::latin1(value.to_bytes()));
    let number = |name: &CStr, default: i16| value(name).and_then(|value| value.trim().parse().ok()).unwrap_or(default);
    (settings.left, settings.top) = (number(c"LEFT", settings.left), number(c"TOP", settings.top));
    for (dir, name) in settings.dirs.iter_mut().zip([c"LEFTDIR", c"RIGHTDIR"]) {
        *dir = value(name).filter(|value| !value.is_empty()).unwrap_or(dir.clone());
    }
    settings
}
