//! What the user does with a picture on show: the menu commands and their
//! requesters, the event loop, and the way from one picture to the next.

use crate::display::{self, Event, Shown};
use crate::ilbm::{Header, Picture, Report};
use crate::menu::Command;
use crate::sys::Sys;
use crate::{datatype, iff, legible};
use amiga_sys::dos::Access;
use amiga_sys::intuition::{EasyStruct, Window};
use amiga_sys::types as t;
use std::ffi::{CStr, CString};

/// A picture and where it came from.
pub struct Opened {
    pub picture: Picture,
    /// The file's name, as the user gave it.
    pub name: String,
    pub kind: String,
    pub header: Header,
    pub file_size: Option<u32>,
    pub body_size: Option<usize>,
}

/// Reads a picture: as an ILBM with iffparse.library, and when the file
/// is none, with whatever data type the system has for it.
pub fn open(sys: &Sys<'_>, path: &CStr) -> Result<Opened, String> {
    let name = path.to_string_lossy().into_owned();
    // A missing file is reported as such, whichever library would have read it.
    drop(sys.dos.Lock(path, Access::Read).map_err(|error| sys.fault(error.code))?);
    if let Some(iffparse) = sys.iffparse {
        match iff::load(sys, iffparse, path) {
            Ok(loaded) => {
                return Ok(Opened { picture: loaded.picture, name, kind: "IFF ILBM".to_string(), header: loaded.header, file_size: Some(loaded.file_size), body_size: Some(loaded.body_size) });
            }
            Err(iff::Error::NotIlbm) => {}
            Err(error) => return Err(error.to_string()),
        }
    }
    match datatype::load(sys, path) {
        Ok(loaded) => Ok(Opened { header: loaded.picture.header, name, kind: format!("{} picture, read by its data type", loaded.kind), picture: loaded.picture, file_size: None, body_size: None }),
        Err(datatype::Error::NoLibrary) if sys.iffparse.is_none() => Err("neither iffparse.library nor datatypes.library 39 is available to read pictures".to_string()),
        Err(error) => Err(error.to_string()),
    }
}

/// What `--info` prints and `Information...` shows: what the file holds and
/// the display mode chosen for it.
pub fn information(sys: &Sys<'_>, opened: &Opened) -> String {
    let report = Report { name: &opened.name, kind: &opened.kind, file_size: opened.file_size, header: opened.header, picture: &opened.picture, body_size: opened.body_size };
    match display::choose_mode(sys, &opened.picture) {
        Ok(mode) => format!("{report}\n  Display      {}, chosen from {}", mode.name, mode.source),
        Err(error) => format!("{report}\n  Display      none: {error}"),
    }
}

/// What `About...` shows: the program, its version, and the picture.
fn about(shown: &Shown<'_>, current: Option<&Opened>) -> String {
    let program = concat!("iffview ", env!("CARGO_PKG_VERSION"), "\nIFF ILBM picture viewer and converter\nA Novus showcase: Rust on AmigaOS\n\n");
    match current {
        Some(opened) => {
            let header = &opened.picture.header;
            format!("{program}{}\n{}, {} x {} pixels, {} planes\nShown on {}", opened.name, opened.kind, header.width, header.height, header.planes, shown.mode.name)
        }
        None => format!("{program}No picture is loaded."),
    }
}

/// Who answers the program's requesters.
pub enum Ui {
    /// The user, through ASL's and Intuition's requesters.
    User,
    /// A test: file names are taken from the list, last first, and a
    /// message is shown in a real requester that ends at Intuition's next
    /// timer tick. `told` collects the messages.
    Script { files: Vec<CString>, told: Vec<String> },
}

/// Runs `body` where its requester can be read: on the picture's own screen
/// if its pens leave a text readable there and the requester `fits`, and
/// otherwise on the default public screen, brought to the front for as long
/// as it takes. Afterwards the picture's window is the active one again, so
/// that the menus are its.
fn readable<R>(shown: &Shown<'_>, fits: bool, body: impl FnOnce(Option<&Window<'_>>) -> R) -> R {
    let intuition = shown.sys.intuition;
    let result = if shown.pens.readable && fits {
        body(Some(shown.window()))
    } else {
        let public = intuition.LockPubScreen(None);
        if let Some(public) = &public {
            intuition.ScreenToFront(public);
        }
        let result = body(None);
        intuition.ScreenToFront(shown.screen());
        result
    };
    // Once for each requester the user has answered; Intuition does it a moment later.
    intuition.ActivateWindow(shown.window());
    result
}

impl Ui {
    /// Shows a message and waits until the user has read it. A text too wide
    /// for the picture's screen is broken into shorter lines; one that cannot
    /// be, or cannot be read there, is shown whole on the default public screen.
    pub fn tell(&mut self, shown: &Shown<'_>, text: &str) {
        let fitted = shown.pens.readable.then(|| shown.fit(text)).flatten();
        let body = legible::requester_text(fitted.as_deref().unwrap_or(text));
        let easy = EasyStruct { title: Some(c"iffview"), text: &body, gadgets: c"OK" };
        let mut ticks = t::IDCMP_INTUITICKS;
        let ends = match self {
            Ui::User => None,
            Ui::Script { told, .. } => {
                told.push(text.to_string());
                Some(&mut ticks)
            }
        };
        if readable(shown, fitted.is_some(), |window| shown.sys.intuition.EasyRequestArgs(window, &easy, ends)).is_err() {
            // The text was made to fit; this is for a reader of the shell.
            eprintln!("iffview: {text}");
        }
    }

    /// Asks for a file to open or to save to. `Ok(None)` when the user
    /// cancelled.
    fn ask_file(&mut self, shown: &Shown<'_>, save: bool) -> Result<Option<CString>, String> {
        match self {
            Ui::User => readable(shown, true, |window| datatype::ask_file(&shown.sys, window, save)),
            Ui::Script { files, .. } => Ok(files.pop()),
        }
    }
}

/// What the event loop does next.
pub enum Flow {
    Continue,
    Quit,
    /// Ctrl-C.
    Break,
    /// Close this screen and show this picture.
    Replace(Box<Opened>),
}

/// Why the show ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ended {
    /// The Quit item, a click, Esc, Q or the close gadget.
    Quit,
    /// Ctrl-C.
    Break,
}

/// What the commands work with besides the screen.
pub struct Context<'c> {
    pub ui: &'c mut Ui,
    /// The picture on the screen, if there is one.
    pub current: Option<&'c Opened>,
}

/// Carries out a menu command. `flags` are those of its item, where
/// Intuition keeps the checkmark the user set.
fn command(shown: &mut Shown<'_>, context: &mut Context<'_>, command: Command, flags: u16) -> Flow {
    let sys = shown.sys;
    // An item picked just before it was ghosted does nothing.
    if !shown.available(command) {
        return Flow::Continue;
    }
    let grab = |shown: &Shown<'_>| shown.grab().map_err(|error| error.to_string());
    // What there is to tell the user afterwards: what went wrong, or what was asked for.
    let message = match command {
        Command::Open => match context.ui.ask_file(shown, false) {
            Ok(Some(path)) => match open(&sys, &path) {
                Ok(opened) => return Flow::Replace(Box::new(opened)),
                Err(why) => Some(format!("{}:\n{why}", path.to_string_lossy())),
            },
            Ok(None) => None,
            Err(why) => Some(why),
        },
        Command::SaveAs => match (context.ui.ask_file(shown, true), sys.iffparse) {
            (Ok(Some(path)), Some(iffparse)) => {
                let saved = grab(shown).and_then(|grabbed| iff::save(&sys, iffparse, &path, &grabbed).map_err(|error| error.to_string()));
                saved.err().map(|why| format!("{}:\n{why}", path.to_string_lossy()))
            }
            (Ok(_), _) => None,
            (Err(why), _) => Some(why),
        },
        Command::Copy => sys.iffparse.and_then(|iffparse| {
            let copied = grab(shown).and_then(|grabbed| iff::copy(iffparse, &grabbed).map_err(|error| error.to_string()));
            copied.err().map(|why| format!("Clipboard:\n{why}"))
        }),
        Command::About => Some(about(shown, context.current)),
        Command::Information => Some(context.current.map_or_else(|| "No picture is loaded.".to_string(), |opened| information(&sys, opened))),
        Command::Quit => return Flow::Quit,
        Command::TopLeft => {
            shown.scroll_to((0, 0));
            None
        }
        Command::Centre => {
            shown.scroll_to(shown.layout.centre());
            None
        }
        Command::TitleBar => {
            // Intuition has switched the checkmark already; the screen follows it.
            shown.set_title_bar(flags & t::CHECKED as u16 != 0);
            None
        }
    };
    if let Some(message) = message {
        context.ui.tell(shown, &message);
    }
    Flow::Continue
}

/// Acts on an event. A menu selection can be of several items, each naming
/// the next (`NextSelect`): every one is carried out, until one ends the show.
pub fn handle(shown: &mut Shown<'_>, context: &mut Context<'_>, event: Event) -> Flow {
    match event {
        Event::Quit => Flow::Quit,
        Event::Scroll(dx, dy) => {
            shown.scroll(dx, dy);
            Flow::Continue
        }
        Event::TitleBar if shown.available(Command::TitleBar) => {
            // The menus know nothing of the key: the checkmark is made to follow.
            shown.set_title_bar(!shown.title_bar);
            Flow::Continue
        }
        Event::Menu(mut number) => {
            while let Some((picked, flags, next)) = shown.item(number).map(|item| (Command::from_user_data(item.user_data()), item.flags(), item.next_select())) {
                if let Some(picked) = picked {
                    match command(shown, context, picked, flags) {
                        Flow::Continue => {}
                        flow => return flow,
                    }
                }
                number = next;
            }
            Flow::Continue
        }
        Event::TitleBar | Event::Ignore => Flow::Continue,
    }
}

/// Waits for the user and acts on what they do, until something ends the
/// show or replaces the picture.
pub fn run(shown: &mut Shown<'_>, context: &mut Context<'_>) -> Flow {
    loop {
        // Each message has gone back to Intuition before it is acted on.
        while let Some(event) = shown.next_event() {
            match handle(shown, context, event) {
                Flow::Continue => {}
                flow => return flow,
            }
        }
        if shown.sys.exec.Wait(shown.signal_mask() | t::SIGBREAKF_CTRL_C) & t::SIGBREAKF_CTRL_C != 0 {
            return Flow::Break;
        }
    }
}

/// Shows a picture and then each one the user opens in its place, on a
/// screen of its own mode, until the user quits. A picture opened later
/// that cannot be shown leaves a screen without a picture that says why;
/// the first one must show. `drive` is what happens on each screen: the
/// event loop, or a test.
pub fn pictures(sys: Sys<'_>, first: Opened, ui: &mut Ui, mut drive: impl FnMut(&mut Shown<'_>, &mut Context<'_>) -> Flow) -> Result<Ended, String> {
    let (mut current, mut title_bar, mut first, mut problem) = (Some(first), false, true, None::<String>);
    loop {
        let shown = display::show(sys, current.as_ref().map(|opened| &opened.picture), title_bar, |shown| {
            if let Some(problem) = problem.take() {
                ui.tell(shown, &problem);
            }
            let flow = drive(shown, &mut Context { ui: &mut *ui, current: current.as_ref() });
            title_bar = shown.title_bar;
            flow
        });
        let name = current.as_ref().map(|opened| opened.name.clone());
        match (shown, name) {
            (Ok(Flow::Replace(opened)), _) => current = Some(*opened),
            (Ok(Flow::Break), _) => return Ok(Ended::Break),
            (Ok(Flow::Quit), _) => return Ok(Ended::Quit),
            (Ok(Flow::Continue), _) => {}
            (Err(error), Some(name)) if !first => (current, problem) = (None, Some(format!("{name}:\n{error}"))),
            (Err(error), Some(name)) => return Err(format!("{name}: {error}")),
            (Err(error), None) => return Err(error.to_string()),
        }
        first = false;
    }
}
