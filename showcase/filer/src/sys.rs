//! The libraries the program uses, and the DOS, Exec, icon and ASL calls that
//! `amiga-sys` offers only as `unsafe` methods, each behind a safe function
//! (but `AppWindow::add`, whose caller keeps the window open). `gt` has one
//! more `unsafe` block, for the requester that does not wait.

use crate::entry::{Entry, Stamp};
use crate::text::{join, latin1, to_cstring};
use amiga_sys::asl::RequestType;
use amiga_sys::dos::{Access, Args, DosObjectType, Error, Lock};
use amiga_sys::exec::MsgPort;
use amiga_sys::icon::IconType;
use amiga_sys::intuition::Window;
use amiga_sys::types as t;
use amiga_sys::{Asl, Dos, Exec, Gadtools, Graphics, Icon, Intuition, OpenError, Tags, Utility, Workbench};
use std::ffi::{CStr, CString};
use std::marker::PhantomData;
use std::mem::ManuallyDrop;
use std::ptr::NonNull;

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

/// The text of a NUL-terminated Latin-1 string, empty for NULL.
///
/// # Safety
/// `text` must be NULL or point to a NUL-terminated string.
unsafe fn text_at(text: *const u8) -> String {
    if text.is_null() {
        return String::new();
    }
    // SAFETY: the caller's promise.
    latin1(unsafe { CStr::from_ptr(text.cast()) }.to_bytes())
}

/// True for the entry types that are directories: positive, but not a soft link.
pub fn is_dir(entry_type: i32) -> bool {
    entry_type > 0 && entry_type != t::ST_SOFTLINK as i32
}

/// The names of the mounted volumes, each with its colon, from the DOS list.
pub fn volumes(dos: &Dos) -> Vec<String> {
    const FLAGS: u32 = t::LDF_VOLUMES | t::LDF_READ;
    // Copied out first: nothing is allocated while the list is locked.
    let mut names = [[0u8; 32]; 16];
    let mut count = 0;
    // SAFETY: the list is locked for reading volumes and unlocked with the
    // same flags; entries are only read between the two, and a volume's
    // `dol_Name` is a BSTR: a length byte and that many characters.
    unsafe {
        let Some(mut entry) = dos.LockDosList(FLAGS) else { return Vec::new() };
        while let Some(next) = dos.NextDosEntry(entry, t::LDF_VOLUMES) {
            entry = next;
            let name = next.as_ref().dol_Name.to_ptr();
            // A volume with no handler is not in a drive.
            if !next.as_ref().dol_Task.is_null() && !name.is_null() && count < names.len() {
                let length = usize::from(*name).min(31);
                core::ptr::copy_nonoverlapping(name.add(1), names[count].as_mut_ptr(), length);
                count += 1;
            }
        }
        dos.UnLockDosList(FLAGS);
    }
    names[..count].iter().map(|name| format!("{}:", latin1(name))).collect()
}

/// Reads a whole directory with `ExAll`, which fetches many entries for one
/// packet. Only for dos.library V39 and later: the V37 one is unreliable.
pub fn exall(dos: &Dos, lock: &Lock<'_>) -> Result<Vec<Entry>, Error> {
    const SIZE: usize = 4096;
    let control = dos.AllocDosObject(DosObjectType::ExAllControl).ok_or(error(t::ERROR_NO_FREE_STORE))?;
    let control = control.as_raw().cast::<t::ExAllControl>();
    let mut buffer = vec![0u32; SIZE / 4];
    let mut entries = Vec::new();
    loop {
        // SAFETY: the caller is a process; the lock is held; the buffer is
        // longword aligned and SIZE bytes; the control block is a fresh one
        // from AllocDosObject with no pattern or hook, unchanged between
        // calls; and the call is repeated until it returns zero.
        let more = unsafe { dos.ExAll(lock.as_raw(), buffer.as_mut_ptr().cast::<t::ExAllData>(), SIZE as i32, t::ED_COMMENT as i32, control) } != 0;
        let code = dos.IoErr();
        if !more && code != t::ERROR_NO_MORE_ENTRIES as i32 {
            return Err(Error { code });
        }
        let mut data = buffer.as_ptr().cast::<t::ExAllData>();
        // SAFETY: ExAll put `eac_Entries` linked entries into the buffer, each
        // filled up to `ed_Comment` with strings that lie in the buffer too.
        // Fields are read one by one: the last entry may end before a whole
        // `ExAllData` does.
        unsafe {
            for _ in 0..control.as_ref().eac_Entries {
                if data.is_null() {
                    break;
                }
                entries.push(Entry {
                    name: text_at((*data).ed_Name),
                    dir: is_dir((*data).ed_Type),
                    size: (*data).ed_Size,
                    protection: (*data).ed_Prot,
                    stamp: Stamp { days: (*data).ed_Days as i32, minute: (*data).ed_Mins as i32, tick: (*data).ed_Ticks as i32 },
                    comment: text_at((*data).ed_Comment),
                    selected: false,
                });
                data = (*data).ed_Next;
            }
        }
        if !more {
            return Ok(entries);
        }
    }
}

/// A request to be told when a file or directory changes: a message at
/// `port` each time. Ended when dropped.
pub struct Notify<'a> {
    dos: &'a Dos,
    request: Box<t::NotifyRequest>,
    _name: CString,
    _port: PhantomData<&'a MsgPort<'a>>,
}

impl<'a> Notify<'a> {
    /// `None` when the filing system does not do notification. `id` comes
    /// back from [`notifications`].
    pub fn start(dos: &'a Dos, port: &'a MsgPort<'a>, path: &str, id: u32) -> Option<Notify<'a>> {
        let name = to_cstring(path);
        // SAFETY: a NotifyRequest is plain data for which all zeroes is valid.
        let mut request: Box<t::NotifyRequest> = Box::new(unsafe { core::mem::zeroed() });
        request.nr_Name = name.as_ptr().cast_mut().cast();
        request.nr_UserData = id;
        request.nr_Flags = t::NRF_SEND_MESSAGE;
        request.nr_stuff.nr_Msg.nr_Port = port.as_raw().as_ptr();
        // SAFETY: the caller is a process; the request names a path and a
        // port, is zero elsewhere, and it, the path and the port (borrowed
        // for 'a) stay where they are until EndNotify in `drop`.
        unsafe { dos.StartNotify(&mut *request) }.then_some(Notify { dos, request, _name: name, _port: PhantomData })
    }
}

impl Drop for Notify<'_> {
    fn drop(&mut self) {
        // SAFETY: StartNotify took this request and it is as that call left
        // it; this process owns the port.
        unsafe { self.dos.EndNotify(&mut *self.request) };
    }
}

/// Takes the notification messages waiting at `port`, replies to them and
/// returns the `id` of each request. Only [`Notify`] may use the port.
pub fn notifications(exec: &Exec, port: &MsgPort<'_>) -> Vec<u32> {
    let mut ids = Vec::new();
    while let Some(message) = exec.GetMsg(port) {
        // SAFETY: only DOS sends to this port, and it sends NotifyMessages
        // whose request is one of ours, alive until its EndNotify. The
        // message is replied once and not touched again.
        unsafe {
            ids.push((*message.cast::<t::NotifyMessage>().as_ref().nm_NReq).nr_UserData);
            exec.ReplyMsg(message);
        }
    }
    ids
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
/// and returns the first object of each. Only AppWindows may use the port.
pub fn drops(exec: &Exec, dos: &Dos, port: &MsgPort<'_>) -> Vec<Dropped> {
    let mut dropped = Vec::new();
    while let Some(message) = exec.GetMsg(port) {
        // SAFETY: only Workbench (or `FakeDrop`) sends to this port, and it
        // sends AppMessages with `am_NumArgs` WBArgs whose locks and names
        // are valid until the reply. The lock stays Workbench's: it is
        // borrowed in a guard that is never dropped.
        unsafe {
            let app = message.cast::<t::AppMessage>().as_ref();
            if app.am_Type == t::AMTYPE_APPWINDOW as u16 && app.am_NumArgs > 0 && !app.am_ArgList.is_null() && !(*app.am_ArgList).wa_Lock.is_null() {
                let lock = ManuallyDrop::new(Lock::from_raw(dos, (*app.am_ArgList).wa_Lock));
                if let Ok(directory) = name_of(dos, &lock) {
                    dropped.push(Dropped { x: app.am_MouseX, path: join(&directory, &text_at((*app.am_ArgList).wa_Name)) });
                }
            }
            exec.ReplyMsg(message);
        }
    }
    dropped
}

/// A window Workbench sends AppMessages for: icons dropped on it arrive at
/// the port. When dropped, Workbench stops sending and what still waits at
/// the port is replied.
pub struct AppWindow<'w> {
    workbench: &'w Workbench,
    exec: &'w Exec,
    dos: &'w Dos,
    port: &'w MsgPort<'w>,
    app: NonNull<t::AppWindow>,
}

impl<'w> AppWindow<'w> {
    /// `None` if Workbench is not running.
    ///
    /// # Safety
    /// The window must stay open until the result is dropped. Its guard is
    /// not borrowed, so that its owner can still change its gadgets and menus.
    pub unsafe fn add(workbench: &'w Workbench, exec: &'w Exec, dos: &'w Dos, window: &Window<'_>, port: &'w MsgPort<'w>) -> Option<AppWindow<'w>> {
        // SAFETY: the window stays open as long as the result (the
        // caller's), the port is borrowed as long, and `drop` removes the
        // AppWindow and replies every message that arrived; no tags.
        let app = unsafe { workbench.AddAppWindowA(0, 0, window.as_raw(), port.as_raw(), None) }?;
        Some(AppWindow { workbench, exec, dos, port, app })
    }
}

impl Drop for AppWindow<'_> {
    fn drop(&mut self) {
        // SAFETY: AddAppWindowA returned it and it is removed once, while
        // the window is still open.
        unsafe { self.workbench.RemoveAppWindow(self.app) };
        // Workbench has stopped sending; its last messages are answered.
        drops(self.exec, self.dos, self.port);
    }
}

/// Makes `next` the menu number that follows `item` in a multiple selection,
/// as Intuition does when the user picks several items in one go: for the
/// unattended test, which has no user to pick them.
pub fn chain(item: &amiga_sys::gadtools::MenuItem<'_>, next: u16) {
    // L1 gap: only Intuition writes `NextSelect`; a test of the chain has
    // to write it too.
    // SAFETY: the item belongs to menus that are borrowed and alive; one
    // word of it is written, which Intuition itself writes only while the
    // user has the menus down, and no user is there in the test.
    unsafe { (*item.as_raw().as_ptr()).NextSelect = next };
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
    pub fn send(exec: &'a Exec, dos: &'a Dos, port: &MsgPort<'_>, path: &str, x: i16) -> Option<FakeDrop<'a>> {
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
        // SAFETY: the port is a live one of this task; the message is in no
        // queue, starts with a Message, and it, its argument, lock and reply
        // port are kept by the result until the reply has come back.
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
    // SAFETY: icon.library made this DiskObject and it is alive: its default
    // tool is NULL or a string, its tool types NULL or a NULL-terminated
    // array of strings.
    unsafe {
        let object = object.as_raw().as_ref();
        let mut tool_types = Vec::new();
        let mut next = object.do_ToolTypes;
        while !next.is_null() && !(*next).is_null() {
            tool_types.push(text_at(*next));
            next = next.add(1);
        }
        let kind = ["?", "Disk", "Drawer", "Tool", "Project", "Trashcan", "Device", "Kick", "AppIcon"].get(usize::from(object.do_Type)).copied().unwrap_or("?");
        Some(IconInfo { kind, default_tool: text_at(object.do_DefaultTool), tool_types })
    }
}

/// Writes the icon of `path` with these tool types and, if one is given,
/// this default tool: the icon the object has, or else the system's default
/// project icon.
pub fn write_icon(icon: &Icon, path: &str, default_tool: Option<&str>, tool_types: &[&str]) -> Result<(), Error> {
    let name = to_cstring(path);
    let object = icon.GetDiskObject(&*name).or_else(|| icon.GetDefDiskObject(IconType::Project)).ok_or(error(t::ERROR_OBJECT_NOT_FOUND))?;
    let tool = default_tool.map(to_cstring);
    let types: Vec<CString> = tool_types.iter().map(|text| to_cstring(text)).collect();
    let mut pointers: Vec<t::STRPTR> = types.iter().map(|text| text.as_ptr().cast_mut().cast()).collect();
    pointers.push(core::ptr::null_mut());
    let raw = object.as_raw().as_ptr();
    // SAFETY: the icon is alive and only this function uses it. PutDiskObject
    // reads the strings put in, which outlive the call, and the icon gets its
    // own pointers back before icon.library frees it.
    unsafe {
        let saved = ((*raw).do_DefaultTool, (*raw).do_ToolTypes);
        if let Some(tool) = &tool {
            (*raw).do_DefaultTool = tool.as_ptr().cast_mut().cast();
        }
        (*raw).do_ToolTypes = pointers.as_mut_ptr();
        let written = icon.PutDiskObject(&name, &object);
        ((*raw).do_DefaultTool, (*raw).do_ToolTypes) = saved;
        written
    }
}

/// Asks the user for a directory with the ASL file requester.
pub fn choose_dir(asl: &Asl, window: &Window<'_>, initial: &str) -> Option<String> {
    let request = asl.AllocAslRequest(RequestType::File)?;
    let initial = to_cstring(initial);
    let tags = Tags::new()
        .tag(t::ASLFR_Window, window.as_raw())
        .tag(t::ASLFR_TitleText, c"Choose a directory")
        .tag(t::ASLFR_InitialDrawer, &*initial)
        .tag(t::ASLFR_SleepWindow, true)
        .tag(t::ASLFR_DrawersOnly, true);
    // SAFETY: the caller is a process; the requester is a live file requester
    // used by this call alone; the tags are file requester tags whose window
    // and strings outlive the requester, which is freed when this returns;
    // the window is smart refresh with its own port. On success `fr_Drawer`
    // is a string valid until the requester is freed.
    unsafe {
        if !asl.AslRequest(request.as_raw().as_ptr(), &tags) {
            return None;
        }
        Some(text_at(request.as_raw().cast::<t::FileRequester>().as_ref().fr_Drawer))
    }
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
        // zero or a pointer to a string that lives as long as `_args`.
        Some(unsafe { text_at(self.values[index] as *const u8) })
    }

    /// The strings of a `/M` option.
    pub fn many(&self, index: usize) -> Vec<String> {
        let mut strings = Vec::new();
        if self.modifiers(index).is_some_and(|m| m.contains('M') && !m.contains('N')) && self.values[index] != 0 {
            // SAFETY: for a /M option ReadArgs stored zero or a pointer to a
            // NULL-terminated array of strings that live as long as `_args`.
            unsafe {
                let mut next = self.values[index] as *const *const u8;
                while !(*next).is_null() {
                    strings.push(text_at(*next));
                    next = next.add(1);
                }
            }
        }
        strings
    }
}
