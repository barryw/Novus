//! The parts of AmigaOS behind types of this program's own: the commodities
//! broker with its hotkeys and its tap, ARexx messages, a background shell
//! command, the search for a window by title, the shell's arguments and the
//! file requester. The unsafe code of the program is here, where
//! `amiga-sys` has no safe form: the shell command, the window search, the
//! process's CLI, the arguments `ReadArgs` points to and the catalog.

use crate::config::from_latin1;
use crate::keys::{KEY_UP, Stroke};
use amiga_sys::asl::{FileTag, RequestType};
use amiga_sys::commodities::{self, Attached, BrokerError, CxFilter, CxObj, CxSender, CxTranslate, IEvents, NewBroker};
use amiga_sys::dos::{self, OpenMode};
use amiga_sys::intuition::Window;
use amiga_sys::locale::Catalog;
use amiga_sys::rexxsyslib::{Port, RexxMsg};
use amiga_sys::types as t;
use amiga_sys::{Asl, Commodities, Dos, Exec, Intuition, Locale, Rexxsyslib, Tags, intuition};
use std::ffi::{CStr, CString};
use std::ptr::null_mut;

// ---------------------------------------------------------------- commodities

const ID_POPKEY: i32 = 1;
const ID_TAP: i32 = 2;
const ID_FIRST_HOTKEY: i32 = 16;

/// What arrived at the broker's port.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CxEvent {
    /// The hotkey that shows the settings window was pressed.
    PopKey,
    /// The hotkey added as number this (from 0) was pressed.
    Hotkey(usize),
    /// A key went down while the tap was on.
    Tap { code: u16, qualifier: u16 },
    /// A `CXCMD_` command from Exchange or from commodities itself.
    Command(u32),
}

/// Why a hotkey could not be added.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HotkeyError {
    /// Commodities cannot parse the description.
    BadDescription,
    NoMemory,
}

/// A filter for `description` (`None`: matches nothing yet) with a sender
/// of `id` and a translator attached, as `amiga.lib`'s `HotKey()` builds
/// it: a matching input event is reported to the port and goes no further.
fn chain<'l>(cx: &'l Commodities, broker: &commodities::Broker<'l>, description: Option<&CStr>, id: i32) -> Option<CxObj<'l>> {
    let filter = CxFilter(cx, description)?;
    cx.AttachCxObj(&filter, CxSender(cx, broker, id)?);
    cx.AttachCxObj(&filter, CxTranslate(cx, None)?);
    Some(filter)
}

/// This program's commodities broker, with the tap, the pop key and the
/// hotkeys attached to it. Dropping it deletes them all, and the port.
pub struct Broker<'l> {
    cx: &'l Commodities,
    broker: commodities::Broker<'l>,
    /// A filter for every key press, first in the broker's list and switched
    /// off until [`Broker::set_tap`].
    tap: Attached,
    popkey: Option<Attached>,
    hotkeys: Vec<Attached>,
}

impl<'l> Broker<'l> {
    /// Creates the broker, switched off. It is unique: where one of this
    /// name exists, that one receives `CXCMD_UNIQUE` and this call fails
    /// with [`BrokerError::Dup`].
    pub fn new(cx: &'l Commodities, exec: &'l Exec, name: &CStr, title: &CStr, description: &CStr, priority: i8) -> Result<Self, BrokerError> {
        let broker = cx.CxBroker(NewBroker {
            nb_Name: name,
            nb_Title: title,
            nb_Descr: description,
            nb_Unique: (t::NBU_UNIQUE | t::NBU_NOTIFY) as i16,
            nb_Flags: t::COF_SHOW_HIDE as i16,
            nb_Pri: priority,
            nb_Port: Some(exec.CreateMsgPort().ok_or(BrokerError::SysErr)?),
        })?;
        let tap = chain(cx, &broker, None, ID_TAP).ok_or(BrokerError::SysErr)?;
        // Only the key-up bit is compared: any key going down matches.
        cx.SetFilterIX(&tap, &t::IX { ix_Class: t::IECLASS_RAWKEY as u8, ix_CodeMask: KEY_UP, ..blank_ix() });
        cx.ActivateCxObj(&tap, false);
        let tap = cx.AttachCxObj(&broker, tap);
        Ok(Self { cx, broker, tap, popkey: None, hotkeys: Vec::new() })
    }

    fn hotkey(&self, description: &CStr, id: i32) -> Result<Attached, HotkeyError> {
        let filter = chain(self.cx, &self.broker, Some(description), id).ok_or(HotkeyError::NoMemory)?;
        // A description commodities cannot read leaves a filter that
        // matches nothing; it is deleted here.
        if self.cx.CxObjError(&filter) != 0 {
            return Err(HotkeyError::BadDescription);
        }
        Ok(self.cx.AttachCxObj(&self.broker, filter))
    }

    /// Adds a hotkey, reported as [`CxEvent::Hotkey`] with its position
    /// among those added since the last [`Broker::clear_hotkeys`].
    pub fn add_hotkey(&mut self, description: &CStr) -> Result<(), HotkeyError> {
        let hotkey = self.hotkey(description, ID_FIRST_HOTKEY + self.hotkeys.len() as i32)?;
        self.hotkeys.push(hotkey);
        Ok(())
    }

    /// Removes every hotkey added with [`Broker::add_hotkey`].
    pub fn clear_hotkeys(&mut self) {
        for hotkey in std::mem::take(&mut self.hotkeys) {
            drop(self.cx.RemoveCxObj(&mut self.broker, hotkey));
        }
    }

    /// Sets the hotkey reported as [`CxEvent::PopKey`].
    pub fn set_popkey(&mut self, description: &CStr) -> Result<(), HotkeyError> {
        let hotkey = self.hotkey(description, ID_POPKEY)?;
        if let Some(old) = self.popkey.replace(hotkey) {
            drop(self.cx.RemoveCxObj(&mut self.broker, old));
        }
        Ok(())
    }

    /// Switches the broker, and so every hotkey, on or off.
    pub fn set_active(&self, active: bool) {
        self.cx.ActivateCxObj(&self.broker, active);
    }

    /// Switches the tap on or off. While it is on every key press in the
    /// system is reported as [`CxEvent::Tap`] and reaches nothing else.
    pub fn set_tap(&self, on: bool) {
        if let Some(tap) = self.broker.attached(self.tap) {
            self.cx.ActivateCxObj(tap, on);
        }
    }

    /// The signal that says something arrived, as a mask for `Wait`.
    pub fn signal_mask(&self) -> u32 {
        self.broker.signal_mask()
    }

    /// Takes the next message from the port and replies to it.
    pub fn next_event(&self) -> Option<CxEvent> {
        loop {
            let message = self.broker.GetMsg()?;
            let event = match (self.cx.CxMsgType(&message), self.cx.CxMsgID(&message)) {
                (t::CXM_COMMAND, id) => Some(CxEvent::Command(id as u32)),
                (t::CXM_IEVENT, ID_POPKEY) => Some(CxEvent::PopKey),
                (t::CXM_IEVENT, ID_TAP) => self.cx.CxMsgData(&message).map(|event| CxEvent::Tap { code: event.ie_Code, qualifier: event.ie_Qualifier }),
                (t::CXM_IEVENT, id) if id >= ID_FIRST_HOTKEY => Some(CxEvent::Hotkey((id - ID_FIRST_HOTKEY) as usize)),
                _ => None,
            };
            if event.is_some() {
                return event;
            }
        }
    }

    /// Puts key presses, each followed by its release, in the input stream
    /// of the whole system, in order. Without memory nothing is put there.
    pub fn inject(&self, strokes: &[Stroke]) {
        let events: Vec<t::InputEvent> = strokes.iter().flat_map(|&stroke| [input_event(stroke, false), input_event(stroke, true)]).collect();
        if let Some(chain) = IEvents::new(self.cx, &events) {
            self.cx.AddIEvents(&chain);
        }
    }
}

fn input_event(stroke: Stroke, up: bool) -> t::InputEvent {
    let [code1, qualifier1, code2, qualifier2] = stroke.dead;
    t::InputEvent {
        ie_NextEvent: null_mut(),
        ie_Class: t::IECLASS_RAWKEY as u8,
        ie_SubClass: 0,
        ie_Code: stroke.code | if up { KEY_UP } else { 0 },
        ie_Qualifier: stroke.qualifier,
        ie_position: t::InputEvent__bindgen_ty_1 {
            ie_dead: t::InputEvent__bindgen_ty_1__bindgen_ty_2 { ie_prev1DownCode: code1, ie_prev1DownQual: qualifier1, ie_prev2DownCode: code2, ie_prev2DownQual: qualifier2 },
        },
        ie_TimeStamp: t::timeval { tv_secs: 0, tv_micro: 0 },
    }
}

/// An input expression with its version set, for `ParseIX` to fill.
pub fn blank_ix() -> t::IX {
    t::IX { ix_Version: t::IX_VERSION as u8, ix_Class: 0, ix_Code: 0, ix_CodeMask: 0, ix_Qualifier: 0, ix_QualMask: 0, ix_QualSame: 0 }
}

/// True if pressing the key matches the input expression (`MatchIX`).
pub fn matches(cx: &Commodities, ix: &t::IX, stroke: Stroke) -> bool {
    let event = input_event(stroke, false);
    match cx.v38() {
        Some(v38) => v38.MatchIX(&event, &t::IX { ix_Version: t::IX_VERSION as u8, ..*ix }),
        // Version 37 has no MatchIX: the same key, and no qualifier held
        // that the expression does not name.
        None => event.ie_Code & ix.ix_CodeMask == ix.ix_Code && stroke.qualifier & ix.ix_QualMask & !ix.ix_Qualifier == 0,
    }
}

// ---------------------------------------------------------------------- ARexx

/// The reply to an ARexx command this program sent.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RexxOutcome {
    /// The return code: 0 for success.
    pub rc: i32,
    /// The secondary result of a failed command.
    pub secondary: i32,
    /// The result string of a successful command, if it gave one.
    pub result: Option<Vec<u8>>,
}

/// Why an ARexx command was not sent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SendError {
    /// There is no public port of that name.
    NoPort,
    NoMemory,
}

/// Sends a command from `port` to the public port `target`, asking for a
/// result string. The reply comes back to `port`: see [`outcome`].
pub fn send<'l>(rexx: &'l Rexxsyslib, port: &Port<'l>, target: &CStr, command: &[u8]) -> Result<(), SendError> {
    let mut message = rexx.CreateRexxMsg(port, None, None).ok_or(SendError::NoMemory)?;
    message.set_action(t::RXCOMM | t::RXFF_RESULT);
    message.set_arg(0, Some(rexx.CreateArgstring(command).ok_or(SendError::NoMemory)?));
    port.PutMsg(target, message).map_err(|_| SendError::NoPort)
}

/// What the reply to a command [`send`] sent says.
pub fn outcome(mut reply: RexxMsg<'_>) -> RexxOutcome {
    let (rc, secondary) = (reply.result1(), reply.result2());
    let result = reply.result().map(|result| result.as_bytes().to_vec());
    RexxOutcome { rc, secondary: if rc == 0 { 0 } else { secondary }, result }
}

// ------------------------------------------------------------ dos, intuition

/// Starts a shell command in the background, with no input and its output
/// discarded, and returns at once.
pub fn run_detached(dos: &Dos, command: &CStr) -> Result<(), dos::Error> {
    let input = dos.Open(c"NIL:", OpenMode::Old)?;
    let output = dos.Open(c"NIL:", OpenMode::New)?;
    let tags = Tags::new().tag(t::SYS_Input, input.as_raw()).tag(t::SYS_Output, output.as_raw()).tag(t::SYS_Asynch, true).tag(t::SYS_UserShell, true);
    // L1 gap: `SystemTagList` has only the raw form.
    // SAFETY: the caller is the program's main process, which has more than
    // 800 bytes of stack free. The command is NUL-terminated; the tags are
    // SYS_ tags that end with TAG_DONE and point to nothing; input and
    // output are two different open handles.
    if unsafe { dos.SystemTagList(command, &tags) } != -1 {
        // SAFETY: the asynchronous shell closes both when it ends.
        let _ = unsafe { (input.into_raw(), output.into_raw()) };
        return Ok(());
    }
    let error = dos::Error { code: dos.IoErr() };
    // No shell was made, so the guards close the handles; except that
    // before V47 the failed call may have closed the input already, so
    // there it is left alone.
    if dos.version() < 47 {
        // SAFETY: the failed call may have closed it; it is never closed here.
        let _ = unsafe { input.into_raw() };
    }
    Err(error)
}

/// Brings the first window whose title starts with `title` (letter case
/// aside) to the front, with its screen, and activates it. False if there
/// is no such window.
pub fn pop_window(exec: &Exec, intuition: &Intuition, title: &[u8]) -> bool {
    // No other task runs from the search to the last call: the window's
    // owner cannot close it in between.
    let _forbidden = exec.Forbid();
    let found = {
        // SAFETY: the lock is held for this block only, in which nothing is
        // called and nothing waits. While it is held the lists of screens
        // and windows in IntuitionBase do not change, and a window's title
        // is NULL or a NUL-terminated string.
        unsafe {
            let Some(_lock) = intuition.LockIBase() else { return false };
            let mut found = None;
            let mut screen = (*intuition.as_raw()).FirstScreen;
            while found.is_none() && !screen.is_null() {
                let mut window = (*screen).FirstWindow;
                while found.is_none() && !window.is_null() {
                    let name = (*window).Title;
                    if !name.is_null() && CStr::from_ptr(name.cast()).to_bytes().get(..title.len()).is_some_and(|start| start.eq_ignore_ascii_case(title)) {
                        found = Some((screen, window));
                    }
                    window = (*window).NextWindow;
                }
                screen = (*screen).NextScreen;
            }
            found
        }
    };
    let Some((screen, window)) = found else { return false };
    // SAFETY: the window was in Intuition's list a moment ago and its owner
    // has not run since, so it and its screen are open. The first two calls
    // only queue a request for Intuition; ScreenToFront comes last because
    // it may wait, which lets other tasks run.
    unsafe {
        intuition::WindowToFront(intuition.as_raw(), window);
        intuition::ActivateWindow(intuition.as_raw(), window);
        intuition::ScreenToFront(intuition.as_raw(), screen);
    }
    true
}

/// True if the program was started from Workbench and not from a shell.
pub fn started_from_workbench(exec: &Exec) -> bool {
    if !amiga_sys::in_process() {
        return false;
    }
    // SAFETY: the calling task is a process, so its Task is the start of a
    // Process structure, which lives as long as the program runs.
    exec.FindTask(None).is_some_and(|task| unsafe { (*task.cast::<t::Process>().as_ptr()).pr_CLI.is_null() })
}

/// The arguments of the shell command line.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ShellArgs {
    pub priority: Option<i32>,
    pub popkey: Option<String>,
    pub popup: Option<String>,
    pub config: Option<String>,
    pub selftest: bool,
}

/// The template `ReadArgs` parses the command line by.
pub const TEMPLATE: &CStr = c"CX_PRIORITY/N/K,CX_POPKEY/K,CX_POPUP/K,CONFIG/K,SELFTEST/S";

/// Parses the command line (`ReadArgs`).
pub fn shell_args(dos: &Dos) -> Result<ShellArgs, dos::Error> {
    let mut array = [0i32; 5];
    let parsed = dos.ReadArgs(TEMPLATE, &mut array)?;
    // SAFETY: for each option given ReadArgs stored a pointer to a
    // NUL-terminated string, or for /N to a LONG, that lives until `parsed`
    // is dropped at the end of this function; the entry of an option not
    // given is still zero.
    let text = |value: i32| (value != 0).then(|| from_latin1(unsafe { CStr::from_ptr(value as *const core::ffi::c_char) }.to_bytes()));
    let args = ShellArgs {
        // SAFETY: as above.
        priority: (array[0] != 0).then(|| unsafe { *(array[0] as *const i32) }),
        popkey: text(array[1]),
        popup: text(array[2]),
        config: text(array[3]),
        selftest: array[4] != 0,
    };
    drop(parsed);
    Ok(args)
}

/// Asks the user for a file with the ASL file requester (V38), on the
/// screen of `window`, which sleeps meanwhile. `None` if the user cancels
/// or names no file, and without memory.
pub fn ask_file(asl: &Asl, window: &Window<'_>, title: &CStr, save: bool, initial: &CStr) -> Option<String> {
    let mut request = asl.AllocAslRequest(RequestType::File)?;
    // The requester starts in the directory and with the name of `initial`.
    let bytes = initial.to_bytes();
    let split = bytes.iter().rposition(|&byte| byte == b'/' || byte == b':').map_or(0, |at| at + 1);
    let drawer = CString::new(&bytes[..split]).ok()?;
    let file = CString::new(&bytes[split..]).ok()?;
    let tags = [
        FileTag::Window(window),
        FileTag::SleepWindow(true),
        FileTag::PrivateIDCMP(true),
        FileTag::TitleText(title),
        FileTag::InitialDrawer(&drawer),
        FileTag::InitialFile(&file),
        FileTag::DoSaveMode(save),
        FileTag::RejectIcons(true),
    ];
    match asl.AslRequest(&mut request, &tags) {
        Ok(true) => {}
        Ok(false) => return None,
        Err(refused) => {
            eprintln!("hotkeys: the file requester refused its tags: {refused:?}");
            return None;
        }
    }
    let text = |text: Option<&CStr>| text.map_or_else(String::new, |text| from_latin1(text.to_bytes()));
    let (drawer, file) = (text(request.fr_Drawer()), text(request.fr_File()));
    if file.is_empty() {
        return None;
    }
    // What AddPart does: a separator unless the directory ends with one.
    Some(if drawer.is_empty() || drawer.ends_with([':', '/']) { format!("{drawer}{file}") } else { format!("{drawer}/{file}") })
}

/// Opens this program's catalog of translated strings, if the user's
/// language has one. `None` means the built-in English strings are used.
pub fn open_catalog(locale: &Locale) -> Option<Catalog<'_>> {
    // SAFETY: the condition is on the installation, not on this call: a file
    // installed as `hotkeys.catalog` must be a catalog compiled from this
    // program's `hotkeys.cd`.
    unsafe { locale.OpenCatalogA(None, c"hotkeys.catalog", Some(c"english"), None, 0) }
}
