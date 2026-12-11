//@ pass
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Icon, Intuition, Workbench};
use amiga_sys::dos::{Access, Lock};
use amiga_sys::icon::{DiskObject, IconType};
use amiga_sys::intuition::{Window, WindowTag};
use amiga_sys::wb::{AppIcon, AppMenuItem, AppMessage, AppPort, AppWindow, Update, WBArg};
use core::ffi::CStr;
use core::ptr::NonNull;

/// One struct owns the window and what Workbench was given, and changes them through `&mut self`.
struct App<'a> {
    exec: &'a Exec,
    dos: &'a Dos,
    intuition: &'a Intuition,
    workbench: &'a Workbench,
    port: &'a AppPort<'a>,
    window: Window<'a>,
    icon: Option<AppIcon<'a>>,
    item: Option<AppMenuItem<'a>>,
}

impl<'a> App<'a> {
    fn open(exec: &'a Exec, dos: &'a Dos, intuition: &'a Intuition, workbench: &'a Workbench, port: &'a AppPort<'a>) -> Option<Self> {
        let mut window = intuition.OpenWindowTagList(&[WindowTag::Title(c"app")])?;
        let app: Option<NonNull<t::AppWindow>> = workbench.AddAppWindowA(1, 2, &mut window, port);
        Some(Self { exec, dos, intuition, workbench, port, window, icon: None, item: None })
    }

    fn iconify(&mut self, image: DiskObject<'a>) -> Result<(), DiskObject<'a>> {
        self.icon = Some(self.workbench.AddAppIconA(3, 4, c"app", self.port, image)?);
        self.item = self.workbench.AddAppMenuItemA(5, 6, c"Show app", self.port);
        Ok(())
    }

    fn events(&mut self) -> usize {
        let mut dropped = 0;
        self.exec.Wait(self.window.signal_mask() | self.port.signal_mask());
        while let Some(message) = self.port.get_msg() {
            let message: AppMessage<'_> = message;
            let raw: NonNull<t::AppMessage> = message.as_raw();
            let numbers: (u16, u32, u32, usize, u16, u16, i16, i16, u32, u32) = (
                message.am_Type(), message.am_UserData(), message.am_ID(), message.am_NumArgs(), message.am_Version(),
                message.am_Class(), message.am_MouseX(), message.am_MouseY(), message.am_Seconds(), message.am_Micros(),
            );
            for argument in message.am_ArgList(self.dos) {
                let argument: WBArg<'_> = argument;
                let name: &CStr = argument.wa_Name();
                if let Some(lock) = argument.wa_Lock() {
                    let lock: &Lock<'_> = lock;
                    let mut buffer = [0u8; 64];
                    let _ = self.dos.NameFromLock(lock, &mut buffer);
                    let own: Option<Lock<'a>> = self.dos.DupLock(lock).ok();
                    dropped += 1;
                }
            }
            // The window is changed while it is an AppWindow and a message is held.
            self.intuition.ModifyIDCMP(&mut self.window, t::IDCMP_CLOSEWINDOW);
            message.reply();
        }
        dropped
    }

    fn close(mut self) {
        let listed: Option<&AppWindow<'a>> = self.window.app_window();
        let raw: Option<NonNull<t::AppWindow>> = listed.map(|app| app.as_raw());
        let removed: bool = self.workbench.RemoveAppWindow(&mut self.window);
        if let Some(icon) = self.icon.take() {
            let raw: NonNull<t::AppIcon> = icon.as_raw();
            let removed: bool = self.workbench.RemoveAppIcon(icon);
        }
        if let Some(item) = self.item.take() {
            let raw: NonNull<t::AppMenuItem> = item.as_raw();
            let removed: bool = self.workbench.RemoveAppMenuItem(item);
        }
    }
}

fn check(exec: &Exec, dos: &Dos, intuition: &Intuition, workbench: &Workbench, icon: &Icon) {
    let drawer = dos.Lock(c"RAM:", Access::Read).unwrap();
    workbench.UpdateWorkbench(c"file", &drawer, Update::Added);
    workbench.UpdateWorkbench(c"file", &drawer, Update::Removed);
    // The port first: the window and the icons borrow it.
    let port = exec.CreateMsgPort().and_then(AppPort::new).unwrap();
    let raw: NonNull<t::MsgPort> = port.as_raw();
    let mask: u32 = port.signal_mask();
    let mut app = App::open(exec, dos, intuition, workbench, &port).unwrap();
    let image = icon.GetDefDiskObject(IconType::Tool).unwrap();
    if let Err(image) = app.iconify(image) {
        icon.FreeDiskObject(image);
    }
    app.events();
    app.close();
    // A window dropped with its AppWindow, and icons and items dropped: all removed before the port goes.
    let mut window = intuition.OpenWindowTagList(&[]).unwrap();
    workbench.AddAppWindowA(0, 0, &mut window, &port);
    let item = workbench.AddAppMenuItemA(0, 0, c"item", &port);
    drop(window);
    drop(item);
    drop(port);
    // SAFETY: compile-only.
    let kept: NonNull<t::MsgPort> = unsafe { exec.CreateMsgPort().and_then(AppPort::new).unwrap().into_raw() };
}
fn main() {}
