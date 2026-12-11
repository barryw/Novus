//! workbench.library: `UpdateWorkbench`; `AppMessage`s taken from an
//! `AppPort`, read and replied; and a window, an icon and a menu item added
//! to Workbench and removed again, where Workbench is running, or refused
//! where it is not. No user is there to drop an icon, so the messages are
//! made here and sent as Workbench sends them.

use crate::Check;
use amiga_sys::dos::{Access, Lock};
use amiga_sys::exec::MsgPort;
use amiga_sys::icon::IconType;
use amiga_sys::intuition::WindowTag;
use amiga_sys::types as t;
use amiga_sys::wb::{AppPort, Update};
use amiga_sys::{Dos, Exec, Icon, Intuition, Workbench};

fn update(workbench: &Workbench, dos: &Dos) -> Check {
    let ram = dos.Lock(c"RAM:", Access::Read).map_err(|error| error.to_string())?;
    // An object that does not exist, and odd names: nothing to redraw.
    workbench.UpdateWorkbench(c"novus-ndk-no-such-object", &ram, Update::Added);
    workbench.UpdateWorkbench(c"novus-ndk-no-such-object", &ram, Update::Removed);
    workbench.UpdateWorkbench(c"", &ram, Update::Added);
    workbench.UpdateWorkbench(c"a/b:c", &ram, Update::Removed);
    // The longest name passed on, and a longer one, which is not.
    for length in [amiga_sys::wb::MAX_NAME, amiga_sys::wb::MAX_NAME + 1, 4000] {
        let name = std::ffi::CString::new("n".repeat(length)).map_err(|error| error.to_string())?;
        workbench.UpdateWorkbench(&name, &ram, Update::Added);
    }
    // The lock is still the caller's.
    dos.UnLock(ram);
    Ok(())
}

/// An `AppMessage` as Workbench sends one, with its arguments and the port its reply comes back to.
struct Sent<'a> {
    exec: &'a Exec,
    reply: MsgPort<'a>,
    message: Box<t::AppMessage>,
    _arguments: Box<[t::WBArg; 2]>,
}

impl<'a> Sent<'a> {
    /// Sends a message about `count` arguments: `lock` with a name, and an argument with neither.
    fn send(exec: &'a Exec, port: &AppPort<'_>, lock: &Lock<'_>, count: i32, list: bool) -> Result<Self, String> {
        let reply = exec.CreateMsgPort().ok_or("no reply port")?;
        let mut arguments = Box::new([
            t::WBArg { wa_Lock: lock.as_raw(), wa_Name: c"novus-ndk-file".as_ptr().cast_mut().cast() },
            t::WBArg { wa_Lock: t::BPTR::NULL, wa_Name: std::ptr::null_mut() },
        ]);
        // SAFETY: an AppMessage is numbers and pointers, for which zero is valid.
        let mut message: Box<t::AppMessage> = Box::new(unsafe { std::mem::zeroed() });
        message.am_Message.mn_ReplyPort = reply.as_raw().as_ptr();
        message.am_Message.mn_Length = size_of::<t::AppMessage>() as u16;
        message.am_Type = t::AMTYPE_APPWINDOW as u16;
        message.am_UserData = 0xCAFE_F00D;
        message.am_ID = 7;
        message.am_NumArgs = count;
        message.am_ArgList = if list { arguments.as_mut_ptr() } else { std::ptr::null_mut() };
        message.am_Version = t::AM_VERSION as u16;
        message.am_Class = t::AMCLASSICON_Snapshot as u16;
        (message.am_MouseX, message.am_MouseY) = (-3, 40);
        (message.am_Seconds, message.am_Micros) = (11, 22);
        // SAFETY: the port is this task's and alive; the message is a complete AppMessage in no queue, and it, its
        // arguments, the lock and the reply port live in the result or its borrows until the reply has been seen.
        unsafe { exec.PutMsg(port.as_raw(), &mut message.am_Message) };
        Ok(Self { exec, reply, message, _arguments: arguments })
    }

    /// True if the message has come back, and nothing else with it.
    fn replied(&self) -> bool {
        let first = self.exec.GetMsg(&self.reply);
        first.map(|message| message.as_ptr()) == Some(std::ptr::from_ref(&self.message.am_Message).cast_mut()) && self.exec.GetMsg(&self.reply).is_none()
    }
}

/// Messages through an `AppPort`: every field, the arguments, the reply, and the last look when the port goes.
fn messages(exec: &Exec, dos: &Dos) -> Check {
    let failed = |error: amiga_sys::dos::Error| error.to_string();
    let ram = dos.Lock(c"RAM:", Access::Read).map_err(failed)?;
    let port = exec.CreateMsgPort().and_then(AppPort::new).ok_or("no port")?;
    ensure!(port.signal_mask().count_ones() == 1 && port.get_msg().is_none());
    let sent = Sent::send(exec, &port, &ram, 2, true)?;
    ensure!(exec.SetSignal(0, 0) & port.signal_mask() != 0 && !sent.replied());
    let message = port.get_msg().ok_or("the message did not arrive")?;
    ensure!(message.as_raw().as_ptr().cast_const() == &raw const *sent.message && port.get_msg().is_none());
    ensure!(message.am_Type() == t::AMTYPE_APPWINDOW as u16 && message.am_UserData() == 0xCAFE_F00D && message.am_ID() == 7);
    ensure!(message.am_Version() == t::AM_VERSION as u16 && message.am_Class() == t::AMCLASSICON_Snapshot as u16);
    ensure!((message.am_MouseX(), message.am_MouseY(), message.am_Seconds(), message.am_Micros()) == (-3, 40, 11, 22));
    ensure!(message.am_NumArgs() == 2);
    {
        let arguments: Vec<_> = message.am_ArgList(dos).collect();
        ensure!(arguments.len() == 2);
        let lock = arguments[0].wa_Lock().ok_or("the first argument has no lock")?;
        ensure!(lock.as_raw() == ram.as_raw() && dos.SameLock(lock, &ram).map_err(failed)? == t::LOCK_SAME as i32);
        let mut buffer = [0u8; 64];
        ensure!(dos.NameFromLock(lock, &mut buffer).is_ok_and(|name| name.to_bytes().ends_with(b":")));
        // A copy that outlasts the message is the program's own.
        let copy = dos.DupLock(lock).map_err(failed)?;
        ensure!(arguments[0].wa_Name() == c"novus-ndk-file");
        ensure!(arguments[1].wa_Lock().is_none() && arguments[1].wa_Name().is_empty());
        dos.UnLock(copy);
    }
    ensure!(!sent.replied());
    message.reply();
    ensure!(sent.replied());
    drop(sent);
    // A count without a list, and a negative count: no arguments.
    for (count, list) in [(5, false), (-1, true), (0, true)] {
        let sent = Sent::send(exec, &port, &ram, count, list)?;
        let message = port.get_msg().ok_or("the message did not arrive")?;
        ensure!(message.am_NumArgs() == 0 && message.am_ArgList(dos).next().is_none());
        drop(message);
        ensure!(sent.replied());
    }
    // Messages still waiting when the port goes are replied, in order; its signal is free again.
    let (first, second) = (Sent::send(exec, &port, &ram, 1, true)?, Sent::send(exec, &port, &ram, 2, true)?);
    let signal = port.signal_mask().trailing_zeros() as i8;
    ensure!(exec.AllocSignal(signal).is_none() && !first.replied() && !second.replied());
    drop(port);
    ensure!(first.replied() && second.replied() && exec.AllocSignal(signal).is_some());
    // A message forgotten is replied when its port goes.
    let port = exec.CreateMsgPort().and_then(AppPort::new).ok_or("no port")?;
    let sent = Sent::send(exec, &port, &ram, 1, true)?;
    std::mem::forget(port.get_msg().ok_or("the message did not arrive")?);
    ensure!(!sent.replied());
    drop(port);
    ensure!(sent.replied());
    drop(sent);
    // Workbench's locks were only borrowed: this one is still good, and is released once, here.
    ensure!(dos.Info(&ram).is_ok());
    dos.UnLock(ram);
    // A port given up is not deleted: the raw vector deletes it.
    // SAFETY: the raw vector below deletes the port.
    let port = unsafe { exec.CreateMsgPort().and_then(AppPort::new).ok_or("no port")?.into_raw() };
    // SAFETY: CreateMsgPort made this port, nothing was sent to it, and it is deleted once.
    unsafe { amiga_sys::exec::DeleteMsgPort(exec.as_raw(), port.as_ptr()) };
    Ok(())
}

/// A window, a menu item and an icon added with one port and removed again. True if Workbench took them.
fn objects(exec: &Exec, intuition: &Intuition, workbench: &Workbench, icon: Option<&Icon>, show: bool) -> Result<bool, String> {
    let port = exec.CreateMsgPort().and_then(AppPort::new).ok_or("no port")?;
    let mut window = intuition
        .OpenWindowTagList(&[WindowTag::Title(c"novus wb check"), WindowTag::Left(30), WindowTag::Top(20), WindowTag::Width(240), WindowTag::Height(60), WindowTag::DragBar(true)])
        .ok_or("no window")?;
    ensure!(window.app_window().is_none() && !workbench.RemoveAppWindow(&mut window));
    let added = workbench.AddAppWindowA(1, 2, &mut window, &port);
    let running = added.is_some();
    ensure!(window.app_window().map(|app| app.as_raw()) == added);
    if running {
        // One AppWindow to a window; the window can still be changed while it has it.
        ensure!(workbench.AddAppWindowA(3, 4, &mut window, &port).is_none() && window.app_window().map(|app| app.as_raw()) == added);
        ensure!(intuition.ModifyIDCMP(&mut window, t::IDCMP_CLOSEWINDOW) && intuition.ModifyIDCMP(&mut window, 0));
        ensure!(workbench.RemoveAppWindow(&mut window) && window.app_window().is_none() && !workbench.RemoveAppWindow(&mut window));
        // Added again, and left for the window to remove when it closes.
        ensure!(workbench.AddAppWindowA(5, 6, &mut window, &port).is_some() && window.app_window().is_some());
    }
    // Menu items: an ordinary one, an empty one, a bar from V44, and a text far wider than the screen.
    let long = std::ffi::CString::new("m".repeat(300)).map_err(|error| error.to_string())?;
    let items: Vec<_> = [c"novus ndk check", c"", c"---", long.as_c_str()].into_iter().map(|text| workbench.AddAppMenuItemA(7, 8, text, &port)).collect();
    ensure!(items.iter().all(|item| item.is_some() == running));
    if show {
        println!("ndk: wb: V{}, Workbench is {}running: AddAppWindowA, AddAppMenuItemA {}", workbench.version(), if running { "" } else { "not " }, if running { "succeed" } else { "return NULL" });
    }
    if let Some(icon) = icon {
        // An icon with no image is refused before Workbench sees it, and handed back.
        let empty = icon.GetDiskObject(None).ok_or("no empty DiskObject")?;
        let Err(empty) = workbench.AddAppIconA(9, 10, c"novus", &port, empty) else {
            return Err("an icon without an image was added".into());
        };
        ensure!(empty.do_Type() == 0 && empty.do_ToolTypes().next().is_none());
        match icon.GetDefDiskObject(IconType::Tool) {
            Some(mut image) => {
                if show {
                    // SAFETY: the icon is live while `image` is; its gadget and the image it points to are read.
                    let (box_, picture) = unsafe {
                        let gadget = image.as_raw().as_ref().do_Gadget;
                        (gadget, gadget.GadgetRender.cast::<t::Image>().as_ref().map(|picture| (picture.Width, picture.Height, picture.Depth)))
                    };
                    println!("ndk: wb: default tool icon: hit box {} by {}, image {picture:?}", box_.Width, box_.Height);
                }
                image.set_do_CurrentX(t::NO_ICON_POSITION as i32);
                image.set_do_CurrentY(t::NO_ICON_POSITION as i32);
                match workbench.AddAppIconA(11, 12, c"novus ndk check", &port, image) {
                    Ok(first) => {
                        ensure!(running);
                        // A second icon with a long name, removed by its drop; the first by the vector.
                        let image = icon.GetDefDiskObject(IconType::Tool).ok_or("no second icon")?;
                        let second = workbench.AddAppIconA(13, 14, &long, &port, image).map_err(|_| "no second AppIcon")?;
                        ensure!(first.as_raw() != second.as_raw());
                        ensure!(workbench.RemoveAppIcon(first));
                        drop(second);
                    }
                    Err(image) => {
                        // Handed back as it was, but for the position set above.
                        ensure!(!running && image.do_Type() == t::WBTOOL as u8 && image.do_CurrentX() == t::NO_ICON_POSITION as i32);
                    }
                }
                if show {
                    println!("ndk: wb: AddAppIconA with the default tool icon {}", if running { "succeeds" } else { "returns NULL" });
                }
            }
            None if show => println!("ndk: wb: no default tool icon to add as an AppIcon"),
            None => {}
        }
    } else if show {
        println!("ndk: wb: no icon.library: AddAppIconA not called");
    }
    let mut items = items.into_iter().flatten();
    if let Some(item) = items.next() {
        ensure!(workbench.RemoveAppMenuItem(item));
    }
    drop(items);
    if running {
        // A menu item and an icon forgotten are removed before their port
        // goes, which is then deleted as below.
        std::mem::forget(workbench.AddAppMenuItemA(15, 16, c"novus forgotten", &port).ok_or("no menu item to forget")?);
        if let Some(mut image) = icon.and_then(|icon| icon.GetDefDiskObject(IconType::Tool)) {
            image.set_do_CurrentX(t::NO_ICON_POSITION as i32);
            image.set_do_CurrentY(t::NO_ICON_POSITION as i32);
            std::mem::forget(workbench.AddAppIconA(17, 18, c"novus forgotten", &port, image).map_err(|_| "no AppIcon to forget")?);
        }
    }
    // The window removes its AppWindow and closes; nobody dropped or chose anything.
    drop(window);
    ensure!(port.get_msg().is_none());
    let signal = port.signal_mask().trailing_zeros() as i8;
    drop(port);
    // Everything was removed, so the port was deleted and its signal is free.
    ensure!(exec.AllocSignal(signal).is_some());
    Ok(running)
}

pub fn check() -> Check {
    amiga_sys::dos::without_requesters(checked)
}

fn checked() -> Check {
    let failed = |error: amiga_sys::OpenError| error.to_string();
    let exec = Exec::open(37).map_err(failed)?;
    let dos = Dos::open(37).map_err(failed)?;
    let intuition = Intuition::open(37).map_err(failed)?;
    let icon = Icon::open(37).ok();
    // The port and its messages need no workbench.library; the rest does.
    let workbench = Workbench::open(37).ok();
    let round = |show: bool| -> Result<bool, String> {
        messages(&exec, &dos)?;
        workbench.as_ref().map_or(Ok(false), |workbench| objects(&exec, &intuition, workbench, icon.as_ref(), show))
    };
    match &workbench {
        Some(workbench) => update(workbench, &dos)?,
        None => println!("ndk: wb: no workbench.library: skipped, but for the messages of an AppPort"),
    }
    // Twice to let the system load and cache what it needs, then with free memory watched.
    let running = round(true)?;
    ensure!(round(false)? == running);
    dos.Delay(10);
    let mut free = [0u32; 12];
    for free in &mut free {
        ensure!(round(false)? == running);
        dos.Delay(5);
        *free = exec.AvailMem(t::MEMF_ANY);
    }
    println!("ndk: wb: free after each round: {free:?}");
    // A leak lowers what is free from round to round; a round with more
    // free than the others is no leak (see ndk/icon.rs).
    let settled = free[3..6].iter().copied().min().unwrap_or(0);
    ensure!(free[6..].iter().all(|&after| after + 2048 >= settled));
    ensure!(free[11] + 4096 > free[0]);
    Ok(())
}
