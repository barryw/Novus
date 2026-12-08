//! The libraries the program uses, and its DOS, icon, Workbench and ASL
//! calls. What is still `unsafe` reads the strings `ReadArgs` stored, and
//! sends the self-test's AppMessage as Workbench would.

use crate::entry::{Entry, Stamp};
use crate::text::{join, latin1, to_cstring};
use amiga_sys::asl::{FileTag, RequestType};
use amiga_sys::dos::{Access, Args, Error, ExAllControl, ExAllType, Lock};
use amiga_sys::exec::MsgPort;
use amiga_sys::icon::IconType;
use amiga_sys::intuition::Window;
use amiga_sys::types as t;
use amiga_sys::wb::AppPort;
use amiga_sys::{Asl, Dos, Exec, Gadtools, Graphics, Icon, Intuition, OpenError, Utility, Workbench};
use std::ffi::{CStr, CString};

/// Every library of the program, opened once. The first six are in the
/// Kickstart 2.04 ROM; the others may be missing and the program does
/// without them.
pub struct Libs {
    pub exec: Exec,
    pub dos: Dos,
    pub intuition: Intuition,
    pub graphics: Graphics,
    pub gadtools: Gadtools,
    pub utility: Utility,
    pub icon: Option<Icon>,
    pub workbench: Option<Workbench>,
    pub asl: Option<Asl>,
}

impl Libs {
    pub fn open() -> Result<Libs, OpenError> {
        Ok(Libs {
            exec: Exec::open(37)?,
            dos: Dos::open(37)?,
            intuition: Intuition::open(37)?,
            graphics: Graphics::open(37)?,
            gadtools: Gadtools::open(37)?,
            utility: Utility::open(37)?,
            icon: Icon::open(37).ok(),
            workbench: Workbench::open(37).ok(),
            asl: Asl::open(37).ok(),
        })
    }
}

pub fn error(code: u32) -> Error {
    Error { code: code as i32 }
}

/// True for the entry types that are directories: positive, but not a soft link.
pub fn is_dir(entry_type: i32) -> bool {
    entry_type > 0 && entry_type != t::ST_SOFTLINK as i32
}

/// The names of the mounted volumes, each with its colon, from the DOS list.
pub fn volumes(dos: &Dos) -> Vec<String> {
    // Copied out first: nothing is allocated while the list is locked.
    let mut names = [[0u8; 32]; 16];
    let mut count = 0;
    if let Some(list) = dos.LockDosList(t::LDF_VOLUMES | t::LDF_READ) {
        // A volume with no handler is not in a drive.
        for volume in list.entries(t::LDF_VOLUMES).filter(|volume| volume.task().is_some()).take(names.len()) {
            volume.name(&mut names[count][..31]);
            count += 1;
        }
    }
    names[..count].iter().map(|name| format!("{}:", latin1(name))).collect()
}

/// Reads a whole directory with `ExAll`, which fetches many entries for one
/// packet. Only for dos.library V39 and later: the V37 one is unreliable.
/// `ERROR_ACTION_NOT_KNOWN` from V40 to V46, where `amiga-sys` refuses it.
pub fn exall(dos: &Dos, lock: &Lock<'_>) -> Result<Vec<Entry>, Error> {
    let mut control = ExAllControl::new(dos, lock, 4096, ExAllType::Comment, None)?;
    let mut entries = Vec::new();
    while let Some(read) = dos.ExAll(&mut control)? {
        entries.extend(read.map(|entry| Entry {
            name: latin1(entry.name().to_bytes()),
            dir: is_dir(entry.entry_type().unwrap_or(0)),
            size: entry.size().unwrap_or(0),
            protection: entry.protection().unwrap_or(0),
            stamp: entry.date().map_or(Stamp::default(), |date| Stamp { days: date.ds_Days, minute: date.ds_Minute, tick: date.ds_Tick }),
            comment: entry.comment().map_or(String::new(), |comment| latin1(comment.to_bytes())),
            selected: false,
        }));
    }
    Ok(entries)
}

/// The full path of what a lock is on.
pub fn name_of(dos: &Dos, lock: &Lock<'_>) -> Result<String, Error> {
    let mut buffer = [0u8; 512];
    dos.NameFromLock(lock, &mut buffer).map(|name| latin1(name.to_bytes()))
}

/// An icon dropped on an AppWindow: where in the window, and what.
pub struct Dropped {
    pub x: i16,
    pub path: String,
}

/// Takes the messages Workbench left at an AppWindow's port, replies to them
/// and returns the first object of each.
pub fn drops(dos: &Dos, port: &AppPort<'_>) -> Vec<Dropped> {
    let mut dropped = Vec::new();
    while let Some(message) = port.get_msg() {
        let Some(argument) = message.am_ArgList(dos).next().filter(|_| message.am_Type() == t::AMTYPE_APPWINDOW as u16) else { continue };
        // The lock is Workbench's, on the directory the object is in.
        if let Some(Ok(directory)) = argument.wa_Lock().map(|lock| name_of(dos, lock)) {
            dropped.push(Dropped { x: message.am_MouseX(), path: join(&directory, &latin1(argument.wa_Name().to_bytes())) });
        }
        // Replied here, when `message` is dropped.
    }
    dropped
}

/// An AppMessage made here and sent as Workbench would send it, so that the
/// drop handler can be tested without a user.
pub struct FakeDrop<'a> {
    exec: &'a Exec,
    reply: MsgPort<'a>,
    _message: Box<t::AppMessage>,
    _argument: Box<t::WBArg>,
    _lock: Lock<'a>,
}

impl<'a> FakeDrop<'a> {
    /// Drops the directory `path` at `x` in the window whose port is `port`.
    pub fn send(exec: &'a Exec, dos: &'a Dos, port: &AppPort<'_>, path: &str, x: i16) -> Option<FakeDrop<'a>> {
        let lock = dos.Lock(&to_cstring(path), Access::Read).ok()?;
        let reply = exec.CreateMsgPort()?;
        let mut argument = Box::new(t::WBArg { wa_Lock: lock.as_raw(), wa_Name: c"".as_ptr().cast_mut().cast() });
        // SAFETY: an AppMessage is plain data for which all zeroes is valid.
        let mut message: Box<t::AppMessage> = Box::new(unsafe { core::mem::zeroed() });
        message.am_Message.mn_ReplyPort = reply.as_raw().as_ptr();
        message.am_Message.mn_Length = size_of::<t::AppMessage>() as u16;
        message.am_Type = t::AMTYPE_APPWINDOW as u16;
        message.am_NumArgs = 1;
        message.am_ArgList = &mut *argument;
        message.am_MouseX = x;
        // L1 gap by design: only Workbench sends to an AppPort; this
        // impersonates it. SAFETY: the port is a live one of this task; the
        // message is a complete AppMessage in no queue, with one argument
        // whose lock is valid and whose name is a string, and it, its
        // argument, lock and reply port are kept by the result until the
        // reply has come back.
        unsafe { exec.PutMsg(port.as_raw(), &mut message.am_Message) };
        Some(FakeDrop { exec, reply, _message: message, _argument: argument, _lock: lock })
    }

    /// True if the message was replied. If it was not it still belongs to
    /// the receiver, so it and its reply port are left allocated.
    pub fn replied(self) -> bool {
        if self.exec.GetMsg(&self.reply).is_some() {
            return true;
        }
        core::mem::forget(self);
        false
    }
}

/// What an icon file says about its object.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct IconInfo {
    pub kind: &'static str,
    pub default_tool: String,
    pub tool_types: Vec<String>,
}

/// Reads the icon of `path`, given without `.info`.
pub fn icon_info(icon: &Icon, path: &str) -> Option<IconInfo> {
    let object = icon.GetDiskObject(&*to_cstring(path))?;
    let text = |text: &CStr| latin1(text.to_bytes());
    let kind = ["?", "Disk", "Drawer", "Tool", "Project", "Trashcan", "Device", "Kick", "AppIcon"].get(usize::from(object.do_Type())).copied().unwrap_or("?");
    Some(IconInfo { kind, default_tool: object.do_DefaultTool().map_or(String::new(), text), tool_types: object.do_ToolTypes().map(text).collect() })
}

/// Writes the icon of `path` with these tool types and, if one is given,
/// this default tool: the icon the object has, or else the system's default
/// project icon.
pub fn write_icon(icon: &Icon, path: &str, default_tool: Option<&str>, tool_types: &[&str]) -> Result<(), Error> {
    let name = to_cstring(path);
    let mut object = icon.GetDiskObject(&*name).or_else(|| icon.GetDefDiskObject(IconType::Project)).ok_or(error(t::ERROR_OBJECT_NOT_FOUND))?;
    let types: Vec<CString> = tool_types.iter().map(|text| to_cstring(text)).collect();
    let types: Vec<&CStr> = types.iter().map(CString::as_c_str).collect();
    // The icon keeps copies until it is freed, with its own strings put back.
    let set = object.set_do_ToolTypes(&types) && default_tool.is_none_or(|tool| object.set_do_DefaultTool(&*to_cstring(tool)));
    if !set {
        return Err(error(t::ERROR_NO_FREE_STORE));
    }
    icon.PutDiskObject(&name, &object)
}

/// Asks the user for a directory with the ASL file requester.
pub fn choose_dir(asl: &Asl, window: &Window<'_>, initial: &str) -> Option<String> {
    let mut request = asl.AllocAslRequest(RequestType::File)?;
    let initial = to_cstring(initial);
    let tags = [FileTag::Window(window), FileTag::TitleText(c"Choose a directory"), FileTag::InitialDrawer(&initial), FileTag::SleepWindow(true), FileTag::DrawersOnly(true)];
    asl.AslRequest(&mut request, &tags).ok().filter(|&chosen| chosen)?;
    Some(request.fr_Drawer().map_or(String::new(), |drawer| latin1(drawer.to_bytes())))
}

/// True when the program was started from Workbench: the process has no CLI,
/// which `GetCurrentDirName` reports as `ERROR_OBJECT_WRONG_TYPE`.
pub fn from_workbench(dos: &Dos) -> bool {
    dos.GetCurrentDirName(&mut [0u8; 8]) == Err(error(t::ERROR_OBJECT_WRONG_TYPE))
}

/// The process's arguments parsed by `ReadArgs`, read by option number with
/// the type the template gives that option.
pub struct Parsed<'a> {
    _args: Args<'a>,
    template: &'static CStr,
    values: [i32; 8],
}

impl<'a> Parsed<'a> {
    pub fn read(dos: &'a Dos, template: &'static CStr) -> Result<Parsed<'a>, Error> {
        let mut values = [0; 8];
        let args = dos.ReadArgs(template, &mut values)?;
        Ok(Parsed { _args: args, template, values })
    }

    /// The modifiers of option `index` in the template, upper case.
    fn modifiers(&self, index: usize) -> Option<String> {
        let option = self.template.to_str().ok()?.split(',').nth(index)?;
        Some(option.split('/').skip(1).collect::<String>().to_ascii_uppercase())
    }

    /// A `/S` switch.
    pub fn switch(&self, index: usize) -> bool {
        self.modifiers(index).is_some_and(|m| m.contains('S')) && self.values[index] != 0
    }

    /// A string option; `None` if it was not given.
    pub fn text(&self, index: usize) -> Option<String> {
        if !self.modifiers(index)?.chars().all(|m| matches!(m, 'A' | 'K' | 'F')) || self.values[index] == 0 {
            return None;
        }
        // SAFETY: for an option with none of /S, /T, /N and /M ReadArgs stored
        // zero, ruled out above, or a pointer to a string that lives as long as `_args`.
        Some(latin1(unsafe { CStr::from_ptr(self.values[index] as *const _) }.to_bytes()))
    }

    /// The strings of a `/M` option.
    pub fn many(&self, index: usize) -> Vec<String> {
        let mut strings = Vec::new();
        if self.modifiers(index).is_some_and(|m| m.contains('M') && !m.contains('N')) && self.values[index] != 0 {
            // SAFETY: for a /M option ReadArgs stored zero or a pointer to a
            // NULL-terminated array of strings that live as long as `_args`.
            unsafe {
                let mut next = self.values[index] as *const *const core::ffi::c_char;
                while !(*next).is_null() {
                    strings.push(latin1(CStr::from_ptr(*next).to_bytes()));
                    next = next.add(1);
                }
            }
        }
        strings
    }
}
