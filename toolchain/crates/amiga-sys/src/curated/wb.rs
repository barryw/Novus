// Reviewed methods of the workbench.library handle. Each replaces the method
// ndkgen would generate for the vector of the same name; the raw vector stays.
// Reviewed against the NDK 3.2 wb.doc Autodocs.
//
// The shape is the C one: Exec's `CreateMsgPort`, `AddAppWindowA`,
// `AddAppIconA` and `AddAppMenuItemA` with that port, `GetMsg` and `ReplyMsg`
// for the `AppMessage`s, the `RemoveApp...` calls, a last look at the port,
// `DeleteMsgPort`. Guards carry the order of teardown.

use core::cell::Cell;
use core::ffi::CStr;
use core::marker::PhantomData;
use core::mem::ManuallyDrop;
use core::ptr::NonNull;
use crate::intuition::Window;

/// What happened to the object [`Library::UpdateWorkbench`] reports.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(i32)]
pub enum Update {
    /// `UPDATEWB_ObjectRemoved`: the object was deleted.
    Removed = t::UPDATEWB_ObjectRemoved as i32,
    /// `UPDATEWB_ObjectAdded`: the object is new or has changed.
    Added = t::UPDATEWB_ObjectAdded as i32,
}

/// The longest object name [`Library::UpdateWorkbench`] passes on. Workbench
/// appends `.info` to it, in a buffer whose size the NDK does not give. The
/// name is that of an entry of a directory, and AmigaDOS reports such a name
/// in the 108 bytes of `fib_FileName`, so an icon file's name has at most
/// 107 characters.
pub const MAX_NAME: usize = 107 - ".info".len();

/// A NUL-terminated copy of `text` in Exec memory, for Workbench to keep the
/// pointer of; NULL without memory.
fn copy_text(text: &CStr) -> *mut u8 {
    let bytes = text.to_bytes_with_nul();
    // SAFETY: AllocVec takes any size and these requirements.
    let copy = unsafe { crate::exec::AllocVec(crate::exec_base(), bytes.len() as t::ULONG, t::MEMF_PUBLIC) }.cast::<u8>();
    if !copy.is_null() {
        // SAFETY: the block is new and has room for these bytes.
        unsafe { copy.copy_from_nonoverlapping(bytes.as_ptr(), bytes.len()) };
    }
    copy
}

/// The message port Workbench sends `AppMessage`s to: a port from Exec's
/// `CreateMsgPort` that from here on serves AppWindows, AppIcons and
/// AppMenuItems only, so that every message at it is an `AppMessage`.
///
/// Whatever is added with the port keeps it borrowed: make the port before
/// the window and before the icons and menu items. When it is dropped the
/// messages still waiting are replied and the port is deleted
/// (`DeleteMsgPort`). Should a guard that was added with it have been
/// forgotten (`core::mem::forget`), Workbench can still send to the port,
/// and the port is then left as it is, for good.
///
/// Unsafe code that sends to the port itself, through [`AppPort::as_raw`]
/// or a pointer it had before the port was wrapped, must send only
/// complete `AppMessage` structures whose `am_ArgList` has `am_NumArgs`
/// entries, each lock zero or valid and each name NULL or a NUL-terminated
/// string, all valid until the reply.
pub struct AppPort<'a> {
    port: ManuallyDrop<crate::exec::MsgPort<'a>>,
    /// How many AppWindows, AppIcons and AppMenuItems send to the port.
    users: Cell<usize>,
}

impl<'a> AppPort<'a> {
    /// Makes a port for `AppMessage`s of a port nothing has been sent to.
    ///
    /// ```no_run
    /// use amiga_sys::intuition::WindowTag;
    /// use amiga_sys::types::{AMTYPE_APPWINDOW, IDCMP_CLOSEWINDOW};
    /// use amiga_sys::wb::AppPort;
    /// let exec = amiga_sys::Exec::open(37)?;
    /// let dos = amiga_sys::Dos::open(37)?;
    /// let intuition = amiga_sys::Intuition::open(37)?;
    /// let workbench = amiga_sys::Workbench::open(37)?;
    /// let port = AppPort::new(exec.CreateMsgPort().ok_or("no port")?);
    /// let mut window = intuition.OpenWindowTagList(&[WindowTag::Title(c"Drop icons here"), WindowTag::CloseGadget(true), WindowTag::IDCMP(IDCMP_CLOSEWINDOW)]).ok_or("no window")?;
    /// if workbench.AddAppWindowA(1, 0, &mut window, &port).is_none() {
    ///     println!("Workbench is not running");
    /// }
    /// loop {
    ///     exec.Wait(window.signal_mask() | port.signal_mask());
    ///     while let Some(message) = port.get_msg() {
    ///         if message.am_Type() == AMTYPE_APPWINDOW as u16 && message.am_ID() == 1 {
    ///             for argument in message.am_ArgList(&dos) {
    ///                 let mut buffer = [0u8; 256];
    ///                 if let Some(Ok(drawer)) = argument.wa_Lock().map(|lock| dos.NameFromLock(lock, &mut buffer)) {
    ///                     println!("{drawer:?} {:?} at {}, {}", argument.wa_Name(), message.am_MouseX(), message.am_MouseY());
    ///                 }
    ///             }
    ///         }
    ///     }
    ///     if window.get_msg().is_some() {
    ///         // The window removes its AppWindow and closes; then the port goes.
    ///         return Ok(());
    ///     }
    /// }
    /// # Ok::<(), Box<dyn core::error::Error>>(())
    /// ```
    pub fn new(port: crate::exec::MsgPort<'a>) -> Self { Self { port: ManuallyDrop::new(port), users: Cell::new(0) } }

    /// The port, for raw vector calls. See the type for what may be sent to it.
    pub fn as_raw(&self) -> NonNull<t::MsgPort> { self.port.as_raw() }

    /// The port's signal as a mask, for Exec's `Wait`.
    pub fn signal_mask(&self) -> t::ULONG { self.port.signal_mask() }

    /// Takes the next `AppMessage` off the port (Exec's `GetMsg`), or
    /// `None` if there is none; it never waits. The message is replied when
    /// dropped. Messages for an AppWindow, AppIcon or AppMenuItem that has
    /// been removed since can still be waiting.
    pub fn get_msg(&self) -> Option<AppMessage<'_>> {
        // SAFETY: the port is valid while its guard exists, and only AppMessages are sent to it.
        let message = NonNull::new(unsafe { crate::exec::GetMsg(crate::exec_base(), self.as_raw().as_ptr()) })?;
        Some(AppMessage { message: message.cast(), port: PhantomData })
    }

    /// Gives up the port without deleting it. Its messages are still to be
    /// replied, and it must outlive whatever was added with it.
    ///
    /// # Safety
    /// Something must delete the port: nothing does at exit.
    pub unsafe fn into_raw(self) -> NonNull<t::MsgPort> {
        let mut this = ManuallyDrop::new(self);
        // SAFETY: `this` is never dropped, so the port is taken once; the
        // caller deletes it.
        unsafe { ManuallyDrop::take(&mut this.port).into_raw() }
    }

    /// Counts one more, or with `false` one less, of what sends to the port.
    fn used(&self, more: bool) {
        self.users.set(if more { self.users.get() + 1 } else { self.users.get() - 1 });
    }
}

impl Drop for AppPort<'_> {
    fn drop(&mut self) {
        if self.users.get() == 0 {
            // Nothing sends to the port any more; what came in before is answered.
            while self.get_msg().is_some() {}
            // SAFETY: the port is not used again, and no message is left at it.
            unsafe { ManuallyDrop::drop(&mut self.port) };
        } else {
            // Workbench may still send to the port, so it is kept for good,
            // and not deleted at exit either.
            // SAFETY: the port is taken once and never deleted.
            unsafe { ManuallyDrop::take(&mut self.port).into_raw() };
        }
    }
}

/// An `AppMessage` from [`AppPort::get_msg`], replied when dropped. It is
/// Workbench's, and so are the locks and names of its arguments: they are
/// borrowed from the message and gone with the reply. Copy what is to last,
/// with DOS's `DupLock` and `NameFromLock`.
pub struct AppMessage<'p> {
    message: NonNull<t::AppMessage>,
    port: PhantomData<&'p ()>,
}

impl AppMessage<'_> {
    /// The message, for raw vector calls. It is Workbench's: read it only.
    pub fn as_raw(&self) -> NonNull<t::AppMessage> { self.message }

    fn read(&self) -> &t::AppMessage {
        // SAFETY: the message is the program's to read until it is replied.
        unsafe { self.message.as_ref() }
    }

    /// `am_Type`: what the message is about, `AMTYPE_APPWINDOW`,
    /// `AMTYPE_APPICON`, `AMTYPE_APPMENUITEM` or `AMTYPE_APPWINDOWZONE`.
    pub fn am_Type(&self) -> t::UWORD { self.read().am_Type }

    /// `am_UserData`: the `userdata` given when the window, icon or menu item was added.
    pub fn am_UserData(&self) -> t::ULONG { self.read().am_UserData }

    /// `am_ID`: the `id` given when the window, icon or menu item was added.
    pub fn am_ID(&self) -> t::ULONG { self.read().am_ID }

    /// `am_NumArgs`: how many arguments [`AppMessage::am_ArgList`] gives.
    /// None for a menu item and for a double-click on an AppIcon.
    pub fn am_NumArgs(&self) -> usize {
        let message = self.read();
        if message.am_ArgList.is_null() { 0 } else { message.am_NumArgs.max(0) as usize }
    }

    /// `am_ArgList`: the icons that were dropped, each a lock on a
    /// directory and a name in it. The locks stay Workbench's; `dos` is the
    /// library they are used with.
    pub fn am_ArgList<'m>(&'m self, dos: &'m crate::dos::Library) -> impl Iterator<Item = WBArg<'m>> + 'm {
        let list = self.read().am_ArgList;
        (0..self.am_NumArgs()).map(move |index| {
            // SAFETY: `am_ArgList` has `am_NumArgs` entries, valid until
            // the reply, which the borrow of the message precedes. A lock
            // that is not zero is a valid one, and it is only borrowed.
            unsafe {
                let argument = list.add(index).read();
                let lock = (!argument.wa_Lock.is_null()).then(|| crate::dos::Lock::borrowed(dos, argument.wa_Lock));
                let name = if argument.wa_Name.is_null() { c"" } else { CStr::from_ptr(argument.wa_Name.cast()) };
                WBArg { lock, name }
            }
        })
    }

    /// `am_Version`: `AM_VERSION` or more.
    pub fn am_Version(&self) -> t::UWORD { self.read().am_Version }

    /// `am_Class`: from workbench.library V44, for an AppIcon, the menu
    /// item used on it or its change of selection, `AMCLASSICON_Open` to
    /// `AMCLASSICON_EjectDisk`.
    pub fn am_Class(&self) -> t::UWORD { self.read().am_Class }

    /// `am_MouseX`: where the pointer was, relative to the AppWindow.
    pub fn am_MouseX(&self) -> t::WORD { self.read().am_MouseX }

    /// `am_MouseY`: where the pointer was, relative to the AppWindow.
    pub fn am_MouseY(&self) -> t::WORD { self.read().am_MouseY }

    /// `am_Seconds`: the system time of the event.
    pub fn am_Seconds(&self) -> t::ULONG { self.read().am_Seconds }

    /// `am_Micros`: the microseconds of [`AppMessage::am_Seconds`].
    pub fn am_Micros(&self) -> t::ULONG { self.read().am_Micros }

    /// Sends the message back (Exec's `ReplyMsg`), as dropping it does.
    pub fn reply(self) {}
}

impl Drop for AppMessage<'_> {
    fn drop(&mut self) {
        // SAFETY: GetMsg returned this message and it is replied once.
        unsafe { crate::exec::ReplyMsg(crate::exec_base(), self.message.as_ptr().cast()) };
    }
}

/// One argument of an [`AppMessage`]: the NDK's `WBArg` with a lock and a
/// name that cannot outlive the message.
pub struct WBArg<'m> {
    lock: Option<crate::dos::Lock<'m>>,
    name: &'m CStr,
}

impl<'m> WBArg<'m> {
    /// `wa_Lock`: a lock on the directory the object is in, or on the
    /// object itself when the name is empty. It is Workbench's and is not
    /// released here. `None` when the argument has none.
    pub fn wa_Lock(&self) -> Option<&crate::dos::Lock<'m>> { self.lock.as_ref() }

    /// `wa_Name`: the object's name, relative to the lock.
    pub fn wa_Name(&self) -> &'m CStr { self.name }
}

/// A window's entry in Workbench's list of AppWindows, from
/// [`Library::AddAppWindowA`]. It lives in its window:
/// [`Window::app_window`] reads it, and [`Library::RemoveAppWindow`] or
/// closing the window removes it.
pub struct AppWindow<'p> {
    workbench: &'p Library,
    port: &'p AppPort<'p>,
    app: NonNull<t::AppWindow>,
}

impl AppWindow<'_> {
    /// The AppWindow, for raw vector calls such as `AddAppWindowDropZoneA`.
    /// It must not be removed through them.
    pub fn as_raw(&self) -> NonNull<t::AppWindow> { self.app }

    /// `RemoveAppWindow`; true if Workbench removed it, after which this value must go unused.
    pub(crate) fn remove(&self) -> bool {
        // SAFETY: AddAppWindowA returned it, it has not been removed, and its window is still open.
        let removed = unsafe { RemoveAppWindow(self.workbench.as_raw(), self.app.as_ptr()) } != 0;
        if removed {
            self.port.used(false);
        }
        removed
    }
}

/// An icon on the Workbench backdrop from [`Library::AddAppIconA`], removed
/// when dropped (`RemoveAppIcon`). It owns the `DiskObject` it shows and a
/// copy of its name, and frees them after the icon is removed.
pub struct AppIcon<'p> {
    workbench: &'p Library,
    port: &'p AppPort<'p>,
    icon: NonNull<t::AppIcon>,
    diskobj: ManuallyDrop<crate::icon::DiskObject<'p>>,
    /// The `do_Type` the `DiskObject` had before it was cleared for Workbench.
    do_type: t::UBYTE,
    text: *mut u8,
}

impl AppIcon<'_> {
    /// The AppIcon, for raw vector calls such as `WorkbenchControlA` with
    /// `WBCTRLA_RedrawAppIcon`. It must not be removed through them.
    pub fn as_raw(&self) -> NonNull<t::AppIcon> { self.icon }

    /// `RemoveAppIcon`, then frees what Workbench was shown; false if Workbench did not remove it.
    fn remove(&mut self) -> bool {
        // SAFETY: AddAppIconA returned it and it is removed once.
        let removed = unsafe { RemoveAppIcon(self.workbench.as_raw(), self.icon.as_ptr()) } != 0;
        if removed {
            self.port.used(false);
            // SAFETY: Workbench has let go of the image and the name. The
            // icon gets its type back and is freed, once: this value is not used again.
            unsafe {
                (*self.diskobj.as_raw().as_ptr()).do_Type = self.do_type;
                ManuallyDrop::drop(&mut self.diskobj);
                crate::exec::FreeVec(crate::exec_base(), self.text.cast());
            }
        }
        removed
    }
}

impl Drop for AppIcon<'_> {
    fn drop(&mut self) {
        // An icon Workbench does not remove keeps its image, its name and its port.
        self.remove();
    }
}

/// An item of Workbench's Tools menu from [`Library::AddAppMenuItemA`],
/// removed when dropped (`RemoveAppMenuItem`). It owns a copy of its text.
pub struct AppMenuItem<'p> {
    workbench: &'p Library,
    port: &'p AppPort<'p>,
    item: NonNull<t::AppMenuItem>,
    text: *mut u8,
}

impl AppMenuItem<'_> {
    /// The AppMenuItem, for raw vector calls. It must not be removed through them.
    pub fn as_raw(&self) -> NonNull<t::AppMenuItem> { self.item }

    /// `RemoveAppMenuItem`, then frees the text; false if Workbench did not remove it.
    fn remove(&mut self) -> bool {
        // SAFETY: AddAppMenuItemA returned it and it is removed once.
        let removed = unsafe { RemoveAppMenuItem(self.workbench.as_raw(), self.item.as_ptr()) } != 0;
        if removed {
            self.port.used(false);
            // SAFETY: Workbench has let go of the text, which AllocVec made.
            unsafe { crate::exec::FreeVec(crate::exec_base(), self.text.cast()) };
        }
        removed
    }
}

impl Drop for AppMenuItem<'_> {
    fn drop(&mut self) {
        // An item Workbench does not remove keeps its text and its port.
        self.remove();
    }
}

impl Library {
    /// Tells Workbench that the object `name`, given without `.info`, in
    /// the directory `lock` was added, changed or removed, so that it redraws
    /// the icon (`UpdateWorkbench`). Does nothing when the caller is not a
    /// process or the name is longer than [`MAX_NAME`].
    ///
    /// ```no_run
    /// use amiga_sys::dos::Access;
    /// use amiga_sys::wb::Update;
    /// let dos = amiga_sys::Dos::open(37)?;
    /// let workbench = amiga_sys::Workbench::open(37)?;
    /// let drawer = dos.Lock(c"RAM:", Access::Read)?;
    /// workbench.UpdateWorkbench(c"Notes", &drawer, Update::Added);
    /// # Ok::<(), Box<dyn core::error::Error>>(())
    /// ```
    pub fn UpdateWorkbench(&self, name: &core::ffi::CStr, lock: &crate::dos::Lock<'_>, action: Update) {
        if crate::in_process() && name.to_bytes().len() <= MAX_NAME {
            // SAFETY: the name is NUL-terminated and no longer than a file name, the lock is held for the call and the action is a defined one.
            unsafe { UpdateWorkbench(self.as_raw(), name.as_ptr().cast(), lock.as_raw(), action as t::LONG) };
        }
    }

    /// Adds a window to Workbench's list of AppWindows (`AddAppWindowA`
    /// with no tags): icons dropped on it arrive at `msgport` as
    /// `AMTYPE_APPWINDOW` messages with this `id` and `userdata`. The window
    /// owns the AppWindow from here on, as it owns its gadget list and its
    /// menus: [`Library::RemoveAppWindow`] removes it, and so does closing
    /// or dropping the window, before it closes. The port stays borrowed
    /// for as long as the window lives.
    ///
    /// `None` when Workbench is not running or out of memory, and, with
    /// Workbench not asked, when the window has an AppWindow already. The
    /// result is the AppWindow for the raw vectors (drop zones, from V44);
    /// [`Window::app_window`] gives it again.
    pub fn AddAppWindowA<'w>(&'w self, id: t::ULONG, userdata: t::ULONG, window: &mut Window<'w>, msgport: &'w AppPort<'_>) -> Option<NonNull<t::AppWindow>> {
        if window.app_window().is_some() {
            return None;
        }
        // SAFETY: the window is open and removes the AppWindow before it
        // closes; the port outlives the window and replies every message
        // before it is deleted; there are no tags, as every version accepts.
        let app = NonNull::new(unsafe { AddAppWindowA(self.as_raw(), id, userdata, window.as_raw().as_ptr(), msgport.as_raw().as_ptr(), core::ptr::null()) })?;
        msgport.used(true);
        window.set_app_window(AppWindow { workbench: self, port: msgport, app });
        Some(app)
    }

    /// Takes a window off Workbench's list of AppWindows
    /// (`RemoveAppWindow`), with its drop zones. Messages for it can still
    /// be waiting at the port. False for a window that has no AppWindow,
    /// and when Workbench reports that it could not remove it: the window
    /// then keeps it, and is left open when it is dropped.
    pub fn RemoveAppWindow(&self, window: &mut Window<'_>) -> bool {
        window.remove_app_window() == Some(true)
    }

    /// Puts an icon on the Workbench backdrop (`AddAppIconA` with no lock
    /// and no tags), named `text`: a double-click on it and icons dropped
    /// on it arrive at `msgport` as `AMTYPE_APPICON` messages with this `id`
    /// and `userdata`. The result owns the `DiskObject`, whose image
    /// Workbench shows, and a copy of the text, and removes the icon when
    /// dropped. The icon appears at `do_CurrentX` and `do_CurrentY`; set
    /// them to `NO_ICON_POSITION` for Workbench to choose. Its `do_Type` is
    /// zero, as the Autodoc asks, for as long as it is shown.
    ///
    /// `Err` with the `DiskObject` when Workbench is not running or out of
    /// memory, and, with Workbench not asked, for a `DiskObject` without an
    /// image (such as the empty one `GetDiskObject(None)` gives) or with an
    /// image larger than its hit box.
    ///
    /// ```no_run
    /// use amiga_sys::icon::IconType;
    /// use amiga_sys::types::{AMTYPE_APPICON, NO_ICON_POSITION, SIGBREAKF_CTRL_C};
    /// use amiga_sys::wb::AppPort;
    /// let exec = amiga_sys::Exec::open(37)?;
    /// let icon = amiga_sys::Icon::open(37)?;
    /// let workbench = amiga_sys::Workbench::open(37)?;
    /// let port = AppPort::new(exec.CreateMsgPort().ok_or("no port")?);
    /// let mut image = icon.GetDiskObject(c"PROGDIR:tool").or_else(|| icon.GetDefDiskObject(IconType::Tool)).ok_or("no icon")?;
    /// image.set_do_CurrentX(NO_ICON_POSITION as i32);
    /// image.set_do_CurrentY(NO_ICON_POSITION as i32);
    /// let app_icon = workbench.AddAppIconA(0, 0, c"Tool", &port, image).map_err(|_| "Workbench is not running")?;
    /// let quit = workbench.AddAppMenuItemA(1, 0, c"Quit Tool", &port).ok_or("no menu item")?;
    /// 'events: loop {
    ///     if exec.Wait(port.signal_mask() | SIGBREAKF_CTRL_C) & SIGBREAKF_CTRL_C != 0 {
    ///         break;
    ///     }
    ///     while let Some(message) = port.get_msg() {
    ///         if message.am_Type() == AMTYPE_APPICON as u16 && message.am_NumArgs() == 0 {
    ///             // A double-click.
    ///         } else if message.am_ID() == 1 {
    ///             break 'events;
    ///         }
    ///     }
    /// }
    /// workbench.RemoveAppMenuItem(quit);
    /// workbench.RemoveAppIcon(app_icon);
    /// # Ok::<(), Box<dyn core::error::Error>>(())
    /// ```
    pub fn AddAppIconA<'p>(&'p self, id: t::ULONG, userdata: t::ULONG, text: &CStr, msgport: &'p AppPort<'_>, diskobj: crate::icon::DiskObject<'p>) -> Result<AppIcon<'p>, crate::icon::DiskObject<'p>> {
        let object = diskobj.as_raw().as_ptr();
        // SAFETY: the icon is alive; an image it points to is icon.library's and as long-lived.
        let shown = unsafe {
            let gadget = &(*object).do_Gadget;
            let image = gadget.GadgetRender.cast::<t::Image>();
            !image.is_null() && (1..=gadget.Width).contains(&(*image).Width) && (1..=gadget.Height).contains(&(*image).Height)
        };
        let text = if shown { copy_text(text) } else { core::ptr::null_mut() };
        if text.is_null() {
            return Err(diskobj);
        }
        // SAFETY: the icon is alive and this value's alone; its type is put back when Workbench is done with it.
        let do_type = unsafe { core::mem::replace(&mut (*object).do_Type, 0) };
        // SAFETY: the name is a NUL-terminated copy and the icon one that
        // icon.library made, with an image no larger than its hit box; the
        // result keeps both until the icon is removed. The port outlives the
        // result and replies every message before it is deleted. The lock
        // is zero and there are no tags, as every version accepts.
        match NonNull::new(unsafe { AddAppIconA(self.as_raw(), id, userdata, text.cast(), msgport.as_raw().as_ptr(), t::BPTR::NULL, object, core::ptr::null()) }) {
            Some(icon) => {
                msgport.used(true);
                Ok(AppIcon { workbench: self, port: msgport, icon, diskobj: ManuallyDrop::new(diskobj), do_type, text })
            }
            None => {
                // SAFETY: Workbench took neither; the icon is alive and the copy AllocVec's.
                unsafe {
                    (*object).do_Type = do_type;
                    crate::exec::FreeVec(crate::exec_base(), text.cast());
                }
                Err(diskobj)
            }
        }
    }

    /// Takes an icon off the Workbench backdrop (`RemoveAppIcon`), as
    /// dropping it does, and frees its `DiskObject`. Messages for it can
    /// still be waiting at the port. False when Workbench reports that it
    /// could not remove it: the icon's image, its name and its port are
    /// then left as they are, for good.
    pub fn RemoveAppIcon(&self, appIcon: AppIcon<'_>) -> bool {
        ManuallyDrop::new(appIcon).remove()
    }

    /// Adds an item to Workbench's Tools menu (`AddAppMenuItemA` with no
    /// tags): choosing it sends an `AMTYPE_APPMENUITEM` message with this
    /// `id` and `userdata` to `msgport`. The result owns a copy of the text
    /// and removes the item when dropped. From workbench.library V44 a text
    /// of only `-`, `_` or `~` characters makes a separator bar. `None`
    /// when Workbench is not running, out of memory, or (from V44) has 63
    /// items in the menu already.
    pub fn AddAppMenuItemA<'p>(&'p self, id: t::ULONG, userdata: t::ULONG, text: &CStr, msgport: &'p AppPort<'_>) -> Option<AppMenuItem<'p>> {
        let text = NonNull::new(copy_text(text))?;
        // SAFETY: the text is a NUL-terminated copy the result keeps until
        // the item is removed; the port outlives the result and replies
        // every message before it is deleted; there are no tags, as every
        // version accepts.
        match NonNull::new(unsafe { AddAppMenuItemA(self.as_raw(), id, userdata, text.as_ptr().cast(), msgport.as_raw().as_ptr(), core::ptr::null()) }) {
            Some(item) => {
                msgport.used(true);
                Some(AppMenuItem { workbench: self, port: msgport, item, text: text.as_ptr() })
            }
            None => {
                // SAFETY: Workbench did not take the copy, which AllocVec made.
                unsafe { crate::exec::FreeVec(crate::exec_base(), text.as_ptr().cast()) };
                None
            }
        }
    }

    /// Takes an item off Workbench's Tools menu (`RemoveAppMenuItem`), as
    /// dropping it does. Messages for it can still be waiting at the port.
    /// False when Workbench reports that it could not remove it: its text
    /// and its port are then left as they are, for good.
    pub fn RemoveAppMenuItem(&self, appMenuItem: AppMenuItem<'_>) -> bool {
        ManuallyDrop::new(appMenuItem).remove()
    }
}
