//! What the user does with a picture on show: the menu commands and their
//! requesters, the event loop, and the way from one picture to the next.

use crate::display::{self, Attached, Event, Shown, Stage};
use crate::ilbm::{Header, Picture, Report};
use crate::menu::Command;
use crate::sys::Sys;
use crate::{chip, datatype, iff, legible};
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
fn about(stage: &Stage<'_>, current: Option<&Opened>) -> String {
    let program = concat!("iffview ", env!("CARGO_PKG_VERSION"), "\nIFF ILBM picture viewer and converter\nA Novus showcase: Rust on AmigaOS\n\n");
    match current {
        Some(opened) => {
            let header = &opened.picture.header;
            format!("{program}{}\n{}, {} x {} pixels, {} planes\nShown on {}", opened.name, opened.kind, header.width, header.height, header.planes, stage.mode.name)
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
/// if that has the colours for it, and otherwise on the default public
/// screen, brought to the front for as long as it takes. Afterwards the
/// picture's window is the active one again, so that the menus are its.
fn readable<R>(stage: &Stage<'_>, body: impl FnOnce(Option<&Window<'_>>) -> R) -> R {
    let intuition = stage.sys.intuition;
    let result = if stage.pens.readable {
        body(Some(stage.window()))
    } else {
        let public = intuition.LockPubScreen(None);
        if let Some(public) = &public {
            intuition.ScreenToFront(public);
        }
        let result = body(None);
        intuition.ScreenToFront(stage.screen());
        result
    };
    chip::activate(intuition, stage.window());
    result
}

impl Ui {
    /// Shows a message and waits until the user has read it.
    pub fn tell(&mut self, stage: &Stage<'_>, text: &str) {
        let body = legible::requester_text(text);
        let easy = EasyStruct { title: Some(c"iffview"), text: &body, gadgets: c"OK" };
        let mut ticks = t::IDCMP_INTUITICKS;
        let ends = match self {
            Ui::User => None,
            Ui::Script { told, .. } => {
                told.push(text.to_string());
                Some(&mut ticks)
            }
        };
        if readable(stage, |window| stage.sys.intuition.EasyRequestArgs(window, &easy, ends)).is_err() {
            // The text was made to fit; this is for a reader of the shell.
            eprintln!("iffview: {text}");
        }
    }

    /// Asks for a file to open or to save to. `Ok(None)` when the user
    /// cancelled.
    fn ask_file(&mut self, stage: &Stage<'_>, save: bool) -> Result<Option<CString>, &'static str> {
        match self {
            Ui::User => readable(stage, |window| datatype::ask_file(&stage.sys, window, save)),
            Ui::Script { files, .. } => Ok(files.pop()),
        }
    }
}

/// What the event loop does next.
pub enum Flow {
    Continue,
    /// The view changed by another way than the menus: take the strip off
    /// and put it back, so that its checkmark follows.
    Recheck,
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
fn command(attached: &mut Attached<'_, '_>, context: &mut Context<'_>, command: Command, flags: u16) -> Flow {
    let (stage, sys) = (attached.stage, attached.stage.sys);
    // An item picked just before it was ghosted does nothing.
    if !attached.available(command) {
        return Flow::Continue;
    }
    // What there is to tell the user afterwards: what went wrong, or what was asked for.
    let message = match command {
        Command::Open => match context.ui.ask_file(stage, false) {
            Ok(Some(path)) => match open(&sys, &path) {
                Ok(opened) => return Flow::Replace(Box::new(opened)),
                Err(why) => Some(format!("{}:\n{why}", path.to_string_lossy())),
            },
            Ok(None) => None,
            Err(why) => Some(why.to_string()),
        },
        Command::SaveAs => match (context.ui.ask_file(stage, true), sys.iffparse) {
            (Ok(Some(path)), Some(iffparse)) => {
                let saved = stage.grab(attached.view).map_err(|error| error.to_string()).and_then(|grabbed| iff::save(&sys, iffparse, &path, &grabbed).map_err(|error| error.to_string()));
                saved.err().map(|why| format!("{}:\n{why}", path.to_string_lossy()))
            }
            (Ok(_), _) => None,
            (Err(why), _) => Some(why.to_string()),
        },
        Command::Copy => sys.iffparse.and_then(|iffparse| {
            let copied = stage.grab(attached.view).map_err(|error| error.to_string()).and_then(|grabbed| iff::copy(iffparse, &grabbed).map_err(|error| error.to_string()));
            copied.err().map(|why| format!("Clipboard:\n{why}"))
        }),
        Command::About => Some(about(stage, context.current)),
        Command::Information => Some(context.current.map_or_else(|| "No picture is loaded.".to_string(), |opened| information(&sys, opened))),
        Command::Quit => return Flow::Quit,
        Command::TopLeft => {
            attached.scroll_to((0, 0));
            None
        }
        Command::Centre => {
            attached.scroll_to(attached.view.layout.centre());
            None
        }
        Command::TitleBar => {
            // Intuition has switched the checkmark already; the screen follows it.
            attached.set_title_bar(flags & t::CHECKED as u16 != 0);
            None
        }
    };
    if let Some(message) = message {
        context.ui.tell(stage, &message);
    }
    Flow::Continue
}

/// Acts on an event. A menu selection can be of several items, each naming
/// the next (`NextSelect`): every one is carried out, until one ends the show.
pub fn handle(attached: &mut Attached<'_, '_>, context: &mut Context<'_>, event: Event) -> Flow {
    match event {
        Event::Quit => Flow::Quit,
        Event::Scroll(dx, dy) => {
            attached.scroll(dx, dy);
            Flow::Continue
        }
        Event::TitleBar if attached.available(Command::TitleBar) => {
            attached.set_title_bar(!attached.view.title_bar);
            Flow::Recheck
        }
        Event::Menu(mut number) => {
            while let Some((picked, flags, next)) = attached.item(number).map(|item| (Command::from_user_data(item.user_data()), item.flags(), item.next_select())) {
                if let Some(picked) = picked {
                    match command(attached, context, picked, flags) {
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
pub fn run(shown: &mut Shown<'_>, context: &mut Context<'_>) -> Result<Flow, display::Error> {
    let exec = shown.stage.sys.exec;
    loop {
        let flow = shown.with_strip(|attached| {
            loop {
                // Each message has gone back to Intuition before it is acted on.
                while let Some(event) = attached.next_event() {
                    match handle(attached, context, event) {
                        Flow::Continue => {}
                        flow => return flow,
                    }
                }
                if exec.Wait(attached.signal_mask() | t::SIGBREAKF_CTRL_C) & t::SIGBREAKF_CTRL_C != 0 {
                    return Flow::Break;
                }
            }
        })?;
        if !matches!(flow, Flow::Recheck) {
            return Ok(flow);
        }
    }
}

/// Shows a picture and then each one the user opens in its place, on a
/// screen of its own mode, until the user quits. A picture opened later
/// that cannot be shown leaves a screen without a picture that says why;
/// the first one must show. `drive` is what happens on each screen: the
/// event loop, or a test.
pub fn pictures(sys: Sys<'_>, first: Opened, ui: &mut Ui, mut drive: impl FnMut(&mut Shown<'_>, &mut Context<'_>) -> Result<Flow, display::Error>) -> Result<Ended, String> {
    let (mut current, mut title_bar, mut first, mut problem) = (Some(first), false, true, None::<String>);
    loop {
        let shown = display::show(sys, current.as_ref().map(|opened| &opened.picture), title_bar, |shown| {
            if let Some(problem) = problem.take() {
                ui.tell(&shown.stage, &problem);
            }
            let flow = drive(shown, &mut Context { ui: &mut *ui, current: current.as_ref() });
            title_bar = shown.view.title_bar;
            flow
        });
        let name = current.as_ref().map(|opened| opened.name.clone());
        match (shown.and_then(|flow| flow), name) {
            (Ok(Flow::Replace(opened)), _) => current = Some(*opened),
            (Ok(Flow::Break), _) => return Ok(Ended::Break),
            (Ok(Flow::Quit), _) => return Ok(Ended::Quit),
            (Ok(Flow::Continue | Flow::Recheck), _) => {}
            (Err(error), Some(name)) if !first => (current, problem) = (None, Some(format!("{name}:\n{error}"))),
            (Err(error), Some(name)) => return Err(format!("{name}: {error}")),
            (Err(error), None) => return Err(error.to_string()),
        }
        first = false;
    }
}
