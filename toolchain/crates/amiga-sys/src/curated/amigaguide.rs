// Reviewed methods of the amigaguide.library handle. Each replaces the method
// ndkgen would generate for the vector of the same name; the raw vector stays.
// Reviewed against the NDK 3.2 amigaguide.doc Autodocs and
// libraries/amigaguide.h.

/// What [`Library::OpenAmigaGuideAsyncA`] opens: the fields of the NDK's
/// `NewAmigaGuide` that are plain strings. Everything is copied, so nothing
/// here needs to outlive the call.
#[derive(Clone, Copy, Debug)]
pub struct NewAmigaGuide<'s> {
    /// `nag_Name`: the database file, with its path.
    pub name: &'s core::ffi::CStr,
    /// `nag_PubScreen`: the name of the open public screen to show it on, or
    /// `None` for the Workbench screen.
    pub pub_screen: Option<&'s core::ffi::CStr>,
    /// `nag_Context`: the node names [`Library::SetAmigaGuideContextA`]
    /// chooses from by index.
    pub context: &'s [&'s core::ffi::CStr],
}

/// An AmigaGuide client opened by [`Library::OpenAmigaGuideAsyncA`], closed
/// with its windows when dropped.
///
/// Dropping it waits, with no time limit, until the client's process has
/// reported `ActiveToolID` or `ToolStatusID`: the library reads the opening
/// data until then, and the NDK names no way to cancel. If the client never
/// reports, the task that drops this value never continues; no other task
/// is held up.
pub struct AmigaGuide<'a> {
    guide: &'a Library,
    handle: core::ptr::NonNull<core::ffi::c_void>,
    /// The copied `NewAmigaGuide` with its strings, from `AllocVec`; NULL
    /// for a handle wrapped by `from_raw`.
    block: *mut u8,
    contexts: t::ULONG,
    /// Whether `ActiveToolID` or `ToolStatusID` has arrived: until then the
    /// client's process reads `block`.
    started: core::cell::Cell<bool>,
    /// Whether the client has reported `ActiveToolID` and no failure since:
    /// only then are contexts and commands sent to it.
    active: core::cell::Cell<bool>,
    /// The message taken and not yet replied to, or NULL.
    unreplied: core::cell::Cell<*mut t::AmigaGuideMsg>,
    /// An open of the library of this value's own, or NULL: the client's
    /// process lives on if this value is forgotten, so the library must
    /// then stay open.
    pin: *mut t::Library,
}

impl<'a> AmigaGuide<'a> {
    /// Wraps a client opened elsewhere, which this value then owns.
    ///
    /// # Safety
    /// `handle` must be a result of the raw `OpenAmigaGuideA` or
    /// `OpenAmigaGuideAsyncA`, made by the calling task, that nothing else
    /// closes. Its `NewAmigaGuide` and everything that points to must stay
    /// valid while this value lives, and `contexts` must be the number of
    /// names in its `nag_Context` array, or zero. The client must have
    /// reported `ActiveToolID`, every message taken from it must have been
    /// replied to, and it must not be locked with `LockAmigaGuideBase` when
    /// this value is dropped. amigaguide.library must stay open until the
    /// client is closed, also if this value is forgotten.
    pub unsafe fn from_raw(guide: &'a Library, handle: core::ptr::NonNull<core::ffi::c_void>, contexts: t::ULONG) -> Self {
        Self {
            guide,
            handle,
            block: core::ptr::null_mut(),
            contexts,
            started: core::cell::Cell::new(true),
            active: core::cell::Cell::new(true),
            unreplied: core::cell::Cell::new(core::ptr::null_mut()),
            pin: core::ptr::null_mut(),
        }
    }

    /// The `AMIGAGUIDECONTEXT` handle, for raw vector calls. A lock taken
    /// with the raw `LockAmigaGuideBase` must be released, and a message
    /// taken with the raw `GetAmigaGuideMsg` replied to, before this value
    /// is dropped.
    pub fn as_raw(&self) -> core::ptr::NonNull<core::ffi::c_void> { self.handle }

    /// Takes the next message, unless one is still to be replied to, and
    /// notes what it says of the client: whether it has stopped using the
    /// `NewAmigaGuide`, and whether it runs.
    fn next(&self) -> Option<core::ptr::NonNull<t::AmigaGuideMsg>> {
        if !self.unreplied.get().is_null() {
            return None;
        }
        // SAFETY: the client is open.
        let message = core::ptr::NonNull::new(unsafe { GetAmigaGuideMsg(self.guide.as_raw(), self.handle.as_ptr()) })?;
        self.unreplied.set(message.as_ptr());
        // SAFETY: the message is the caller's until it is replied to.
        let (kind, failed) = unsafe { ((*message.as_ptr()).agm_Type, (*message.as_ptr()).agm_Pri_Ret != 0) };
        if kind == t::ActiveToolID {
            self.started.set(true);
            self.active.set(true);
        } else if kind == t::ToolStatusID {
            self.started.set(true);
            if failed {
                self.active.set(false);
            }
        }
        Some(message)
    }

    /// Replies to the message taken last, if that is still to be done.
    fn reply(&self) {
        let message = self.unreplied.replace(core::ptr::null_mut());
        if !message.is_null() {
            // SAFETY: GetAmigaGuideMsg returned the message, replied to here once.
            unsafe { ReplyAmigaGuideMsg(self.guide.as_raw(), message) };
        }
    }
}

impl Drop for AmigaGuide<'_> {
    fn drop(&mut self) {
        let base = self.guide.as_raw();
        // A message whose guard was forgotten is replied to before closing.
        self.reply();
        // The NewAmigaGuide must stay valid until ActiveToolID or
        // ToolStatusID arrives: wait for it before the copy is freed.
        while !self.started.get() {
            while self.next().is_some() {
                self.reply();
            }
            if self.started.get() {
                break;
            }
            // SAFETY: the client is open.
            let signal = unsafe { AmigaGuideSignal(base, self.handle.as_ptr()) };
            if signal == 0 {
                // Nothing to wait on: keep the copy rather than free memory in use.
                self.block = core::ptr::null_mut();
                break;
            }
            // SAFETY: Wait takes any non-zero signal mask.
            unsafe { crate::exec::Wait(crate::exec_base(), signal) };
        }
        // SAFETY: the open returned this handle to this task and nothing
        // else closes it; the copy came from AllocVec and the client, now
        // closed, no longer reads it (FreeVec accepts NULL); the open of
        // the library is this value's own or NULL, which CloseLibrary
        // accepts, and is closed once, after the client.
        unsafe {
            CloseAmigaGuide(base, self.handle.as_ptr());
            crate::exec::FreeVec(crate::exec_base(), self.block.cast());
            crate::exec::CloseLibrary(crate::exec_base(), self.pin);
        }
    }
}

/// A message from an AmigaGuide client, replied to when dropped. A message
/// that is forgotten instead is replied to when its client is closed, and
/// the client gives out no other message until then.
pub struct Message<'g> {
    client: &'g AmigaGuide<'g>,
    message: core::ptr::NonNull<t::AmigaGuideMsg>,
}

impl Message<'_> {
    /// The message, for raw access. It is the client's again once replied to.
    pub fn as_raw(&self) -> core::ptr::NonNull<t::AmigaGuideMsg> { self.message }

    /// `agm_Type`: `ActiveToolID`, `ToolStatusID`, `ToolCmdReplyID`, ...
    pub fn kind(&self) -> t::ULONG {
        // SAFETY: the message is the caller's until it is replied to.
        unsafe { (*self.message.as_ptr()).agm_Type }
    }

    /// `agm_Pri_Ret`: non-zero when a command or the client failed.
    pub fn primary(&self) -> t::ULONG {
        // SAFETY: the message is the caller's until it is replied to.
        unsafe { (*self.message.as_ptr()).agm_Pri_Ret }
    }

    /// `agm_Sec_Ret`: the reason for a failure, such as an `HTERR_` code.
    pub fn secondary(&self) -> t::ULONG {
        // SAFETY: the message is the caller's until it is replied to.
        unsafe { (*self.message.as_ptr()).agm_Sec_Ret }
    }
}

impl Drop for Message<'_> {
    fn drop(&mut self) {
        // The client holds this message as its one unreplied message.
        self.client.reply();
    }
}

impl Library {
    /// Opens an AmigaGuide database in a process of its own
    /// (`OpenAmigaGuideAsyncA`) and returns at once; the client reports
    /// through [`Library::GetAmigaGuideMsg`] when it is running
    /// (`ActiveToolID`) or has failed (`ToolStatusID`). `None` on failure,
    /// with the reason in `IoErr`, and when the caller is not a process.
    /// The client and its windows are closed when the result is dropped,
    /// which waits for one of those two messages first, without limit. The
    /// result holds an open of the library of its own, so that a client
    /// whose guard is forgotten never outlives the library.
    ///
    /// ```no_run
    /// use amiga_sys::amigaguide::NewAmigaGuide;
    /// use amiga_sys::types::ActiveToolID;
    /// let exec = amiga_sys::Exec::open(37)?;
    /// let amigaguide = amiga_sys::Amigaguide::open(40)?;
    /// let nag = NewAmigaGuide { name: c"HELP:English/sys/amigaguide.guide", pub_screen: None, context: &[c"MAIN", c"INDEX"] };
    /// let guide = amigaguide.OpenAmigaGuideAsyncA(&nag).ok_or("cannot open the guide")?;
    /// exec.Wait(amigaguide.AmigaGuideSignal(&guide));
    /// while let Some(message) = amigaguide.GetAmigaGuideMsg(&guide) {
    ///     if message.kind() == ActiveToolID {
    ///         amigaguide.SetAmigaGuideContextA(&guide, 1);
    ///         amigaguide.SendAmigaGuideContextA(&guide);
    ///     }
    /// }
    /// # Ok::<(), Box<dyn core::error::Error>>(())
    /// ```
    pub fn OpenAmigaGuideAsyncA(&self, nag: &NewAmigaGuide<'_>) -> Option<AmigaGuide<'_>> {
        if !crate::in_process() {
            return None;
        }
        // The client's process reads the structure and its strings after
        // this call returns, so they are copied into one block the result
        // owns: the structure, the context array with its NULL, the strings.
        let strings = [Some(nag.name), nag.pub_screen].into_iter().flatten().chain(nag.context.iter().copied());
        let table = size_of::<t::NewAmigaGuide>();
        let text = table + (nag.context.len() + 1) * size_of::<t::STRPTR>();
        let size = text + strings.clone().map(|string| string.to_bytes_with_nul().len()).sum::<usize>();
        // SAFETY: ExecBase is valid and NAME is NUL-terminated. The open is the result's own.
        let pin = unsafe { crate::exec::OpenLibrary(crate::exec_base(), NAME.as_ptr().cast(), 0) };
        if pin.is_null() {
            return None;
        }
        // SAFETY: AllocVec accepts any size and requirements.
        let block = unsafe { crate::exec::AllocVec(crate::exec_base(), size as t::ULONG, t::MEMF_PUBLIC | t::MEMF_CLEAR) }.cast::<u8>();
        if block.is_null() {
            // SAFETY: the open above, closed once.
            unsafe { crate::exec::CloseLibrary(crate::exec_base(), pin) };
            return None;
        }
        let mut next = text;
        let mut copy = |string: &core::ffi::CStr| {
            let bytes = string.to_bytes_with_nul();
            // SAFETY: the block has room for every string after `text`, in
            // the order they were counted.
            let copied = unsafe {
                let copied = block.add(next);
                copied.copy_from_nonoverlapping(bytes.as_ptr(), bytes.len());
                copied
            };
            next += bytes.len();
            copied
        };
        // SAFETY: the block is cleared, longword-aligned and starts with
        // room for a NewAmigaGuide followed by `context.len() + 1` pointers.
        let handle = unsafe {
            let new = block.cast::<t::NewAmigaGuide>();
            (*new).nag_Name = copy(nag.name);
            if let Some(screen) = nag.pub_screen {
                (*new).nag_PubScreen = copy(screen);
            }
            let context = block.add(table).cast::<t::STRPTR>();
            for (index, name) in nag.context.iter().enumerate() {
                context.add(index).write(copy(name));
            }
            (*new).nag_Context = context;
            OpenAmigaGuideAsyncA(self.as_raw(), new, core::ptr::null())
        };
        let Some(handle) = core::ptr::NonNull::new(handle) else {
            // SAFETY: the open failed, so nothing reads the copy; the open
            // of the library above is closed once.
            unsafe {
                crate::exec::FreeVec(crate::exec_base(), block.cast());
                crate::exec::CloseLibrary(crate::exec_base(), pin);
            }
            return None;
        };
        Some(AmigaGuide {
            guide: self,
            handle,
            block,
            contexts: nag.context.len() as t::ULONG,
            started: core::cell::Cell::new(false),
            active: core::cell::Cell::new(false),
            unreplied: core::cell::Cell::new(core::ptr::null_mut()),
            pin,
        })
    }

    /// Closes a client and its windows (`CloseAmigaGuide`), as dropping it
    /// does.
    pub fn CloseAmigaGuide(&self, cl: AmigaGuide<'_>) {
        drop(cl);
    }

    /// The signal mask to `Wait` on for messages from a client
    /// (`AmigaGuideSignal`).
    pub fn AmigaGuideSignal(&self, cl: &AmigaGuide<'_>) -> t::ULONG {
        // SAFETY: the client is open.
        unsafe { AmigaGuideSignal(self.as_raw(), cl.handle.as_ptr()) }
    }

    /// The next message from a client, if one is waiting
    /// (`GetAmigaGuideMsg`). It is replied to when the result is dropped;
    /// until then the client gives out no other message.
    pub fn GetAmigaGuideMsg<'g>(&self, cl: &'g AmigaGuide<'_>) -> Option<Message<'g>> {
        Some(Message { client: cl, message: cl.next()? })
    }

    /// Replies to a message (`ReplyAmigaGuideMsg`), as dropping it does.
    pub fn ReplyAmigaGuideMsg(&self, amsg: Message<'_>) {
        drop(amsg);
    }

    /// Chooses the node a later [`Library::SendAmigaGuideContextA`] shows,
    /// by its index in the context names the client was opened with
    /// (`SetAmigaGuideContextA`). False for an index past the last name,
    /// and while the client is not running: before its `ActiveToolID`
    /// message has been taken with [`Library::GetAmigaGuideMsg`], and after
    /// a `ToolStatusID` message that reports a failure. The Autodoc gives
    /// no rule for a call at those times, so none is made.
    pub fn SetAmigaGuideContextA(&self, cl: &AmigaGuide<'_>, id: t::ULONG) -> bool {
        // SAFETY: the client is open and running, the index names an entry
        // of its context array, and no attributes are passed.
        cl.active.get() && id < cl.contexts && unsafe { SetAmigaGuideContextA(self.as_raw(), cl.handle.as_ptr(), id, core::ptr::null()) } != 0
    }

    /// Asks the client to show the node of the current context
    /// (`SendAmigaGuideContextA`), the first one if none was set. False if
    /// the message was not sent, the client was opened with no context
    /// names, or the client is not running (see
    /// [`Library::SetAmigaGuideContextA`]).
    pub fn SendAmigaGuideContextA(&self, cl: &AmigaGuide<'_>) -> bool {
        // SAFETY: the client is open and running, has a context array with
        // an entry for the current index, and no attributes are passed.
        cl.active.get() && cl.contexts > 0 && unsafe { SendAmigaGuideContextA(self.as_raw(), cl.handle.as_ptr(), core::ptr::null()) } != 0
    }

    /// Sends a command such as `LINK MAIN` to a client
    /// (`SendAmigaGuideCmdA`). True if it was sent; its outcome arrives as
    /// a `ToolCmdReplyID` message. False if it was not sent or the client is
    /// not running (see [`Library::SetAmigaGuideContextA`]). The NDK does
    /// not say whether the string is copied before the call returns, so it
    /// must be a constant.
    pub fn SendAmigaGuideCmdA(&self, cl: &AmigaGuide<'_>, cmd: &'static core::ffi::CStr) -> bool {
        // SAFETY: the client is open and running, the command is
        // NUL-terminated and never freed, and no attributes are passed.
        cl.active.get() && unsafe { SendAmigaGuideCmdA(self.as_raw(), cl.handle.as_ptr(), cmd.as_ptr() as t::STRPTR, core::ptr::null()) != 0 }
    }
}
