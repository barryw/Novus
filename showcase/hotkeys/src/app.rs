//! The running commodity: its bindings, what they do, the ARexx commands,
//! the settings window's behaviour and the one event loop. No unsafe code:
//! the system is reached through `amiga-sys` and through `os` and `gadgets`.

use crate::command::{self, Command, Failure, Reply};
use crate::config::{self, Action, Binding, c_string, from_latin1, to_latin1};
use crate::gadgets::{Control, Panel, PanelError, PanelEvent, PanelText};
use crate::keys::{self, Stroke};
use crate::options::Options;
use crate::os::{self, Broker, BrokerError, CxEvent, HostError, RexxClient, RexxHost, RexxOutcome, SendError};
use crate::strings::{Msg, Strings};
use amiga_sys::amigaguide::{AmigaGuide, NewAmigaGuide};
use amiga_sys::dos::Access;
use amiga_sys::intuition::Screen;
use amiga_sys::types as t;
use amiga_sys::{Amigaguide, Commodities, Dos, Exec, Gadtools, Graphics, Icon, Intuition, Keymap, Locale, OpenError, Rexxsyslib, Utility};
use std::ffi::CStr;
use std::fmt;

pub const BROKER_NAME: &CStr = c"hotkeys";
pub const PORT_NAME: &CStr = c"HOTKEYS";
pub const VERSION: &str = "hotkeys 1.0";
const GUIDE: &CStr = c"PROGDIR:hotkeys.guide";
const RAWKEY_RETURN: u16 = 0x44;

/// Every library the program uses. Those of the ROM are required; the disk
/// libraries are looked for, and the program says which one it misses.
pub struct Libs {
    pub exec: Exec,
    pub dos: Dos,
    pub intuition: Intuition,
    pub gadtools: Gadtools,
    pub graphics: Graphics,
    pub keymap: Keymap,
    pub utility: Utility,
    pub commodities: Option<Commodities>,
    pub rexx: Option<Rexxsyslib>,
    pub icon: Option<Icon>,
    pub locale: Option<Locale>,
    pub guide: Option<Amigaguide>,
}

impl Libs {
    pub fn open() -> Result<Self, OpenError> {
        Ok(Self {
            exec: Exec::open(37)?,
            dos: Dos::open(37)?,
            intuition: Intuition::open(37)?,
            gadtools: Gadtools::open(37)?,
            graphics: Graphics::open(37)?,
            keymap: Keymap::open(37)?,
            utility: Utility::open(37)?,
            commodities: Commodities::open(37).ok(),
            rexx: Rexxsyslib::open(37).ok(),
            icon: Icon::open(37).ok(),
            locale: Locale::open(38).ok(),
            guide: Amigaguide::open(37).ok(),
        })
    }
}

/// The key presses that type `text` with the current key map.
pub fn strokes(keymap: &Keymap, text: &str) -> Result<Vec<Stroke>, String> {
    to_latin1(text)
        .into_iter()
        .map(|byte| {
            if byte == b'\n' {
                return Ok(Stroke::plain(RAWKEY_RETURN, 0));
            }
            let mut pairs = [0u8; 8];
            let count = keymap.MapANSI(&[byte], &mut pairs, None).map_err(|error| format!("cannot type {:?}: {error}", char::from(byte)))?;
            Stroke::from_pairs(&pairs[..count * 2]).ok_or_else(|| format!("cannot type {:?}", char::from(byte)))
        })
        .collect()
}

/// What a key types when pressed with these qualifiers, by the current key
/// map.
pub fn typed(keymap: &Keymap, code: u16, qualifier: u16) -> Option<Vec<u8>> {
    let event = t::InputEvent {
        ie_NextEvent: core::ptr::null_mut(),
        ie_Class: t::IECLASS_RAWKEY as u8,
        ie_SubClass: 0,
        ie_Code: code,
        ie_Qualifier: qualifier,
        ie_position: t::InputEvent__bindgen_ty_1 { ie_addr: core::ptr::null_mut() },
        ie_TimeStamp: t::timeval { tv_secs: 0, tv_micro: 0 },
    };
    let mut buffer = [0u8; 16];
    let length = keymap.MapRawKey(&event, &mut buffer, None).ok()?;
    Some(buffer[..length].to_vec())
}

/// The settings window's texts.
pub fn panel_text<'s>(strings: &'s Strings<'_>) -> PanelText<'s> {
    PanelText {
        title: strings.get(Msg::WindowTitle),
        hotkey: strings.get(Msg::Hotkey),
        action: strings.get(Msg::Action),
        capture: strings.get(Msg::Capture),
        add: strings.get(Msg::Add),
        remove: strings.get(Msg::Remove),
        test: strings.get(Msg::Test),
        save: strings.get(Msg::Save),
        help: strings.get(Msg::Help),
        statuses: [Msg::PressKey, Msg::KeyHasNoName, Msg::Added, Msg::Removed, Msg::BadHotkey, Msg::SelectFirst, Msg::NoHelp, Msg::HelpOpened, Msg::Enabled, Msg::Disabled].map(|msg| strings.get(msg)),
    }
}

/// Why the commodity did not start.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StartError {
    /// A library the program cannot do without is not installed.
    Missing(&'static str),
    /// Another copy runs; it has been told to show its window.
    Running,
    /// Something else owns the public port `HOTKEYS`.
    PortExists,
    NoMemory,
    Commodities(i32),
}

impl fmt::Display for StartError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Missing(library) => write!(f, "{library} version 37 or later is not installed"),
            Self::Running => f.write_str("already running"),
            Self::PortExists => f.write_str("another program owns the message port HOTKEYS"),
            Self::NoMemory => f.write_str("not enough memory"),
            Self::Commodities(code) => write!(f, "commodities.library refused the broker (error {code})"),
        }
    }
}

/// What the event loop is to do next.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Flow {
    Quit,
    /// Open the settings window.
    Show,
    /// Close the settings window.
    Hide,
}

/// The ARexx side: the public port `HOTKEYS` and the port replies come
/// back to. Dropped in this order: the reply port waits for what is owed.
struct Arexx<'l> {
    host: RexxHost<'l>,
    client: RexxClient<'l>,
}

const NO_AREXX: &str = "no ARexx: rexxsyslib.library version 37 or later is not installed";

pub struct App<'l> {
    pub libs: &'l Libs,
    cx: &'l Commodities,
    strings: &'l Strings<'l>,
    pub options: Options,
    pub broker: Broker<'l>,
    /// `None` where the ARexx library is missing: the hotkeys work without.
    arexx: Option<Arexx<'l>>,
    guide: Option<AmigaGuide<'l>>,
    pub bindings: Vec<Binding>,
    pub enabled: bool,
    /// The line chosen in the settings window's list.
    selected: Option<usize>,
    /// True while the next key press is wanted for the hotkey gadget.
    capturing: bool,
    /// True when the window's list no longer shows the bindings.
    stale: bool,
    /// The last thing that happened, as the window's status line shows it.
    pub status: String,
    /// The last reply to an ARexx command this program sent.
    pub last_reply: Option<RexxOutcome>,
}

impl<'l> App<'l> {
    /// Creates the broker and the ARexx port, loads the bindings and
    /// switches the hotkeys on.
    pub fn start(libs: &'l Libs, strings: &'l Strings<'l>, options: Options) -> Result<Self, StartError> {
        if libs.rexx.is_none() {
            eprintln!("hotkeys: {NO_AREXX}");
        }
        Self::start_with(libs, strings, options, libs.rexx.as_ref())
    }

    /// Starts with the ARexx library given, or without ARexx.
    pub fn start_with(libs: &'l Libs, strings: &'l Strings<'l>, options: Options, rexx: Option<&'l Rexxsyslib>) -> Result<Self, StartError> {
        let cx = libs.commodities.as_ref().ok_or(StartError::Missing("commodities.library"))?;
        let broker = Broker::new(cx, &libs.exec, BROKER_NAME, strings.get(Msg::BrokerTitle), strings.get(Msg::BrokerDescription), options.priority).map_err(|error| match error {
            BrokerError::Running => StartError::Running,
            BrokerError::NoPort | BrokerError::NoMemory => StartError::NoMemory,
            BrokerError::System(code) => StartError::Commodities(code),
        })?;
        let arexx = match rexx {
            Some(rexx) => Some(Arexx {
                host: RexxHost::new(rexx, &libs.exec, PORT_NAME).map_err(|error| match error {
                    HostError::PortExists => StartError::PortExists,
                    HostError::NoPort => StartError::NoMemory,
                })?,
                client: RexxClient::new(rexx, &libs.exec).ok_or(StartError::NoMemory)?,
            }),
            None => None,
        };
        let mut app = Self {
            libs,
            cx,
            strings,
            options,
            broker,
            arexx,
            guide: None,
            bindings: Vec::new(),
            enabled: true,
            selected: None,
            capturing: false,
            stale: false,
            status: String::new(),
            last_reply: None,
        };
        if app.broker.set_popkey(&c_string(&app.options.popkey)).is_err() {
            eprintln!("hotkeys: CX_POPKEY \"{}\": {}", app.options.popkey, strings.text(Msg::BadHotkey));
        }
        app.load();
        app.broker.set_active(true);
        Ok(app)
    }

    /// Reads the configuration file. A file that is not there means no
    /// bindings yet; lines that cannot be used are reported and left out.
    fn load(&mut self) {
        let path = self.options.config.clone();
        let text = match std::fs::read(&path) {
            Ok(bytes) => from_latin1(&bytes),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return,
            Err(error) => return eprintln!("hotkeys: cannot read {path}: {error}"),
        };
        let (bindings, errors) = config::parse(&text);
        for (line, error) in errors {
            eprintln!("hotkeys: {path} line {line}: {error}");
        }
        for binding in bindings {
            if self.add_binding(&binding.keys, binding.action).is_err() {
                eprintln!("hotkeys: {path}: \"{}\": {}", binding.keys, self.strings.text(Msg::BadHotkey));
            }
        }
    }

    /// Writes the configuration file.
    pub fn save(&self) -> std::io::Result<()> {
        // dos.library has the time, utility.library the calendar.
        let stamp = self.libs.dos.DateStamp();
        let seconds = stamp.ds_Days as u32 * 86400 + stamp.ds_Minute as u32 * 60 + stamp.ds_Tick as u32 / t::TICKS_PER_SECOND;
        let mut date = t::ClockData { sec: 0, min: 0, hour: 0, mday: 0, month: 0, year: 0, wday: 0 };
        self.libs.utility.Amiga2Date(seconds, &mut date);
        let header = format!("{VERSION}, saved {}-{:02}-{:02} {:02}:{:02}", date.year, date.month, date.mday, date.hour, date.min);
        std::fs::write(&self.options.config, to_latin1(&config::format(&self.bindings, &header)))
    }

    /// Adds a binding and its hotkey.
    pub fn add_binding(&mut self, keys: &str, action: Action) -> Result<(), Failure> {
        let keys = keys.trim();
        let description = c_string(keys);
        // ParseIX says whether the description can be read; the filter made
        // from it must then report no error either.
        let mut ix = os::blank_ix();
        if keys.is_empty() || self.cx.ParseIX(&description, &mut ix).is_err() || self.broker.add_hotkey(&description).is_err() {
            return Err(Failure::BadHotkey);
        }
        self.bindings.push(Binding { keys: keys.to_string(), action });
        self.stale = true;
        Ok(())
    }

    /// Removes a binding. The hotkeys after it are numbered anew.
    pub fn remove_binding(&mut self, index: usize) -> Result<(), Failure> {
        if index >= self.bindings.len() {
            return Err(Failure::NoSuchBinding);
        }
        self.bindings.remove(index);
        self.broker.clear_hotkeys();
        for binding in &self.bindings {
            // Each was accepted before; only a lack of memory can fail here.
            if self.broker.add_hotkey(&c_string(&binding.keys)).is_err() {
                eprintln!("hotkeys: cannot restore the hotkey \"{}\"", binding.keys);
            }
        }
        self.selected = None;
        self.stale = true;
        Ok(())
    }

    pub fn set_enabled(&mut self, enabled: bool) {
        self.enabled = enabled;
        self.broker.set_active(enabled);
        self.status = self.strings.text(if enabled { Msg::Enabled } else { Msg::Disabled });
    }

    /// The hotkey description of a key press, checked with commodities:
    /// `None` unless `ParseIX` reads it back as that very key.
    pub fn describe_key(&self, code: u16, qualifier: u16) -> Option<String> {
        let qualifier = qualifier & (keys::SHIFT | keys::CONTROL | keys::ALT | keys::LCOMMAND | keys::RCOMMAND | keys::NUMERICPAD);
        let typed = typed(&self.libs.keymap, code, qualifier & keys::NUMERICPAD).filter(|typed| typed.len() == 1).map(|typed| typed[0]);
        let description = keys::describe(code, qualifier, typed)?;
        let mut ix = os::blank_ix();
        self.cx.ParseIX(&c_string(&description), &mut ix).ok()?;
        os::matches(self.cx, &ix, Stroke::plain(code, qualifier)).then_some(description)
    }

    /// Does what a binding says. The result is a line for the user.
    pub fn perform(&mut self, action: &Action) -> Result<String, String> {
        let libs = self.libs;
        match action {
            Action::Run(command) => os::run_detached(&libs.dos, &c_string(command)).map_err(|error| format!("{command}: {error}"))?,
            Action::Insert(text) => self.broker.inject(&strokes(&libs.keymap, text)?),
            Action::Window(title) => {
                if !os::pop_window(&libs.exec, &libs.intuition, &to_latin1(title)) {
                    return Err(format!("no window \"{title}\""));
                }
            }
            Action::Screen(name) => {
                let screen = libs.intuition.LockPubScreen(c_string(name).as_c_str()).ok_or_else(|| format!("no public screen \"{name}\""))?;
                libs.intuition.ScreenToFront(&screen);
            }
            Action::Rexx { port, command } => {
                let arexx = self.arexx.as_ref().ok_or(NO_AREXX)?;
                arexx.client.send(&c_string(port), &to_latin1(command)).map_err(|error| match error {
                    SendError::NoPort => format!("no ARexx port \"{port}\""),
                    SendError::NoMemory => "not enough memory".to_string(),
                })?
            }
        }
        Ok(format!("{}: {action}", self.strings.text(Msg::Done)))
    }

    /// Performs an action and keeps the outcome as the status line.
    fn perform_and_tell(&mut self, action: &Action) -> bool {
        let result = self.perform(action);
        let done = result.is_ok();
        self.status = result.unwrap_or_else(|error| format!("{}: {error}", self.strings.text(Msg::Failed)));
        done
    }

    /// Runs one command of the ARexx port.
    pub fn execute(&mut self, line: &str) -> (Reply, Option<Flow>) {
        let binding = |app: &Self, number: usize| if number <= app.bindings.len() { Ok(number - 1) } else { Err(Failure::NoSuchBinding) };
        let reply = match command::parse(line) {
            Err(failure) => Err(failure),
            Ok(Command::List) => Ok(Some(self.bindings.iter().enumerate().map(|(index, binding)| format!("{} {binding}", index + 1)).collect::<Vec<_>>().join("\n"))),
            Ok(Command::Add { keys, action }) => Action::parse(&action).map_err(|_| Failure::BadAction).and_then(|action| self.add_binding(&keys, action)).map(|()| None),
            Ok(Command::Remove(number)) => binding(self, number).and_then(|index| self.remove_binding(index)).map(|()| None),
            Ok(Command::Trigger(number)) => binding(self, number).and_then(|index| {
                let action = self.bindings[index].action.clone();
                if self.perform_and_tell(&action) { Ok(None) } else { Err(Failure::ActionFailed) }
            }),
            Ok(Command::Enable) => {
                self.set_enabled(true);
                Ok(None)
            }
            Ok(Command::Disable) => {
                self.set_enabled(false);
                Ok(None)
            }
            Ok(Command::Save) => self.save().map(|()| None).map_err(|_| Failure::CannotSave),
            Ok(Command::Version) => Ok(Some(VERSION.to_string())),
            Ok(Command::Quit) => return (Ok(None), Some(Flow::Quit)),
        };
        (reply, None)
    }

    /// The bindings as the window's list shows them.
    pub fn rows(&self) -> Vec<String> {
        self.bindings.iter().map(Binding::to_string).collect()
    }

    /// Opens the settings window on a locked public screen.
    pub fn open_panel<'s>(&self, screen: &'s Screen<'_>) -> Result<Panel<'s>, PanelError>
    where
        'l: 's,
    {
        let libs = self.libs;
        Panel::open(&libs.intuition, &libs.gadtools, &libs.graphics, screen, &panel_text(self.strings), None, &self.rows())
    }

    /// Stops waiting for a key press for the hotkey gadget. While the tap
    /// is on no key reaches anything else, so this is called whenever the
    /// window goes away.
    pub fn stop_capture(&mut self) {
        self.capturing = false;
        self.broker.set_tap(false);
    }

    /// Opens the online help, if the guide and its library are there.
    pub fn show_help(&mut self) -> bool {
        let libs = self.libs;
        if self.guide.is_none()
            && let Some(library) = &libs.guide
            && libs.dos.Lock(GUIDE, Access::Read).is_ok()
        {
            self.guide = library.OpenAmigaGuideAsyncA(&NewAmigaGuide { name: GUIDE, pub_screen: None, context: &[c"MAIN"] });
        }
        self.status = self.strings.text(if self.guide.is_some() { Msg::HelpOpened } else { Msg::NoHelp });
        self.guide.is_some()
    }

    /// True while the help is open or opening.
    pub fn help_open(&self) -> bool {
        self.guide.is_some()
    }

    pub fn close_help(&mut self) {
        self.guide = None;
    }

    /// Answers the help viewer's messages. True once it has shown the guide.
    pub fn poll_help(&mut self) -> bool {
        let (Some(library), Some(guide)) = (&self.libs.guide, &self.guide) else { return false };
        let (mut shown, mut gone) = (false, false);
        while let Some(message) = library.GetAmigaGuideMsg(guide) {
            match message.kind() {
                t::ActiveToolID => shown = true,
                t::ShutdownMsgID => gone = true,
                t::ToolStatusID if message.primary() != 0 => gone = true,
                _ => {}
            }
        }
        if shown {
            library.SetAmigaGuideContextA(guide, 0);
            library.SendAmigaGuideContextA(guide);
        }
        if gone {
            self.guide = None;
        }
        shown && !gone
    }

    /// What the user did in the settings window.
    pub fn panel_event(&mut self, panel: &mut Panel<'_>, event: PanelEvent) -> Option<Flow> {
        let strings = self.strings;
        match event {
            PanelEvent::Close => return Some(Flow::Hide),
            PanelEvent::Used(Control::List, line) => {
                if let Some(binding) = self.bindings.get(usize::from(line)) {
                    self.selected = Some(line.into());
                    panel.set_text(Control::Hotkey, &binding.keys);
                    panel.set_text(Control::Action, &binding.action.to_string());
                }
                return None;
            }
            PanelEvent::Used(Control::Capture, _) => {
                self.capturing = true;
                self.broker.set_tap(true);
                self.status = strings.text(Msg::PressKey);
            }
            PanelEvent::Used(Control::Add, _) => {
                self.status = match Action::parse(&panel.text(Control::Action)) {
                    Err(error) => format!("{}: {error}", strings.text(Msg::BadAction)),
                    Ok(action) => match self.add_binding(&panel.text(Control::Hotkey), action) {
                        Ok(()) => strings.text(Msg::Added),
                        Err(_) => strings.text(Msg::BadHotkey),
                    },
                };
            }
            PanelEvent::Used(Control::Remove, _) => {
                let removed = self.selected.is_some_and(|index| self.remove_binding(index).is_ok());
                self.status = strings.text(if removed { Msg::Removed } else { Msg::SelectFirst });
            }
            PanelEvent::Used(Control::Test, _) => match Action::parse(&panel.text(Control::Action)) {
                Ok(action) => drop(self.perform_and_tell(&action)),
                Err(error) => self.status = format!("{}: {error}", strings.text(Msg::BadAction)),
            },
            PanelEvent::Used(Control::Save, _) => {
                self.status = match self.save() {
                    Ok(()) => format!("{} {}", strings.text(Msg::Saved), self.options.config),
                    Err(error) => format!("{} {}: {error}", strings.text(Msg::CannotSave), self.options.config),
                };
            }
            PanelEvent::Used(Control::Help, _) => drop(self.show_help()),
            PanelEvent::Used(Control::Hotkey | Control::Action | Control::Status, _) => return None,
        }
        panel.set_status(&self.status);
        None
    }

    /// What arrived at the broker's port.
    pub fn cx_event(&mut self, event: CxEvent, panel: Option<&mut Panel<'_>>) -> Option<Flow> {
        match event {
            CxEvent::PopKey | CxEvent::Command(t::CXCMD_APPEAR | t::CXCMD_UNIQUE) => match panel {
                Some(panel) => panel.to_front(),
                None => return Some(Flow::Show),
            },
            CxEvent::Command(t::CXCMD_DISAPPEAR) => return panel.map(|_| Flow::Hide),
            CxEvent::Command(t::CXCMD_KILL) => return Some(Flow::Quit),
            CxEvent::Command(t::CXCMD_DISABLE) => self.set_enabled(false),
            CxEvent::Command(t::CXCMD_ENABLE) => self.set_enabled(true),
            CxEvent::Command(_) => {}
            CxEvent::Hotkey(index) => {
                if let Some(action) = self.bindings.get(index).map(|binding| binding.action.clone()) {
                    self.perform_and_tell(&action);
                }
            }
            CxEvent::Tap { code, qualifier } => {
                if self.capturing && !keys::is_qualifier_key(code) {
                    self.stop_capture();
                    let description = self.describe_key(code, qualifier);
                    self.status = if description.is_some() { String::new() } else { self.strings.text(Msg::KeyHasNoName) };
                    if let (Some(panel), Some(description)) = (panel, description) {
                        panel.set_text(Control::Hotkey, &description);
                        // The action is what the user types next.
                        panel.activate(Control::Action);
                    }
                }
            }
        }
        None
    }

    /// Deals with everything that has arrived at the broker's port, the
    /// ARexx ports, the window and the help viewer, without waiting.
    pub fn poll(&mut self, mut panel: Option<&mut Panel<'_>>) -> Option<Flow> {
        let mut flow = None;
        let before = self.status.clone();
        while let Some(event) = self.broker.next_event() {
            flow = flow.or(self.cx_event(event, panel.as_deref_mut()));
        }
        while let Some(request) = self.arexx.as_ref().and_then(|arexx| arexx.host.next_request()) {
            let (reply, next) = match request.command() {
                Some(line) => self.execute(&from_latin1(&line)),
                None => (Err(Failure::UnknownCommand), None),
            };
            match reply {
                Ok(result) => request.reply(t::RC_OK as i32, 0, result.as_deref().map(to_latin1).as_deref()),
                Err(failure) => request.reply(t::RC_ERROR as i32, failure as i32, None),
            }
            flow = flow.or(next);
        }
        while let Some(outcome) = self.arexx.as_ref().and_then(|arexx| arexx.client.next_reply()) {
            self.status = match &outcome.result {
                Some(result) => format!("ARexx: {}", from_latin1(result)),
                None => format!("ARexx: rc {} ({})", outcome.rc, outcome.secondary),
            };
            self.last_reply = Some(outcome);
        }
        self.poll_help();
        if let Some(panel) = panel {
            while let Some(event) = panel.next_event() {
                flow = flow.or(self.panel_event(panel, event));
            }
            if std::mem::take(&mut self.stale) {
                panel.set_rows(&self.rows(), self.selected);
            }
            if self.status != before {
                panel.set_status(&self.status);
            }
        }
        flow
    }

    /// The one event loop: waits on the broker's port, both ARexx ports,
    /// the window, the help viewer and Ctrl-C until there is a reason to
    /// stop or to open or close the window.
    fn serve(&mut self, mut panel: Option<&mut Panel<'_>>) -> Flow {
        loop {
            if let Some(flow) = self.poll(panel.as_deref_mut()) {
                return flow;
            }
            let help = match (&self.libs.guide, &self.guide) {
                (Some(library), Some(guide)) => library.AmigaGuideSignal(guide),
                _ => 0,
            };
            let window = panel.as_ref().map_or(0, |panel| panel.signal_mask());
            let arexx = self.arexx.as_ref().map_or(0, |arexx| arexx.host.signal_mask() | arexx.client.signal_mask());
            let signals = self.broker.signal_mask() | arexx | window | help | t::SIGBREAKF_CTRL_C;
            if self.libs.exec.Wait(signals) & t::SIGBREAKF_CTRL_C != 0 {
                return Flow::Quit;
            }
        }
    }

    /// Serves with the settings window open.
    fn serve_shown(&mut self) -> Flow {
        let libs = self.libs;
        let Some(screen) = libs.intuition.LockPubScreen(None) else {
            eprintln!("hotkeys: no public screen for the settings window");
            return Flow::Hide;
        };
        match self.open_panel(&screen) {
            Ok(mut panel) => self.serve(Some(&mut panel)),
            Err(error) => {
                eprintln!("hotkeys: cannot open the settings window ({error:?})");
                Flow::Hide
            }
        }
    }

    /// Runs until told to quit.
    pub fn run(&mut self) {
        let mut shown = self.options.popup;
        loop {
            let flow = if shown { self.serve_shown() } else { self.serve(None) };
            self.stop_capture();
            match flow {
                Flow::Quit => return,
                Flow::Show => shown = true,
                Flow::Hide => shown = false,
            }
        }
    }

    /// How many ARexx commands this program sent are still unanswered.
    pub fn pending_replies(&self) -> usize {
        self.arexx.as_ref().map_or(0, |arexx| arexx.client.pending())
    }
}
