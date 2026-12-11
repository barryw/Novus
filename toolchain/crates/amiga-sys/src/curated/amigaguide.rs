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
/// with its windows when dropped, or when the program ends if it is
/// forgotten (see [`crate::exit`]).
///
/// Closing it waits, with no time limit, until the client's process has
/// reported `ActiveToolID` or `ToolStatusID`: the library reads the opening
/// data until then, and the NDK names no way to cancel. The client reports
/// once it has opened the database or failed to, which can take as long as
/// a requester it shows for a missing volume stays open. If it never
/// reports, the task that closes it never continues; no other task is held
/// up. A client that reported failing with `ToolStatusID`, whose process
/// ends then, is closed once that process has ended: closed sooner,
/// amigaguide.library 45 can send its shutdown to the process's freed port.
pub struct AmigaGuide<'a> {
    guide: core::marker::PhantomData<&'a Library>,
    handle: core::ptr::NonNull<core::ffi::c_void>,
    contexts: t::ULONG,
    held: crate::exit::Tracked<HeldGuide>,
}

// Nothing to give back here: the listed state does that. The impl makes the
// compiler keep what this value borrows alive until it is dropped, so what it
// was made from cannot be dropped first and free the state under it.
impl Drop for AmigaGuide<'_> {
    fn drop(&mut self) {}
}

/// An AmigaGuide client to close, listed by [`crate::exit`], with what its
/// guard learns of it from its messages.
struct HeldGuide {
    guide: Base,
    handle: *mut core::ffi::c_void,
    /// The copied `NewAmigaGuide` with its strings, from `AllocVec`; NULL
    /// for a handle wrapped by `from_raw`.
    block: *mut u8,
    /// The task that opened the client, whose signal its messages raise.
    task: *mut t::Task,
    /// Whether `ActiveToolID` or `ToolStatusID` has arrived: until then the
    /// client's process reads `block`.
    started: core::cell::Cell<bool>,
    /// Whether the client has reported `ActiveToolID` and no failure since:
    /// only then are contexts and commands sent to it.
    active: core::cell::Cell<bool>,
    /// The message taken and not yet replied to, or NULL.
    unreplied: core::cell::Cell<*mut t::AmigaGuideMsg>,
    /// The client's process once it has reported failing with
    /// `ToolStatusID`, which it sends only as it ends, with the lower end of
    /// its stack to tell it from a task made later at the same address; NULL
    /// before.
    ending: core::cell::Cell<(*mut t::Task, t::APTR)>,
}

impl HeldGuide {
    /// Takes the next message, unless one is still to be replied to, and
    /// notes what it says of the client: whether it has stopped using the
    /// `NewAmigaGuide`, and whether it runs.
    fn next(&self) -> Option<core::ptr::NonNull<t::AmigaGuideMsg>> {
        if !self.unreplied.get().is_null() {
            return None;
        }
        // SAFETY: the client is open.
        let message = core::ptr::NonNull::new(unsafe { GetAmigaGuideMsg(self.guide, self.handle) })?;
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
                // A failed client's process ends once this is replied to
                // (amigaguide.library 45 sends ToolStatusID nowhere else).
                // SAFETY: the reply port is the client process's own, and
                // the process waits on it for this reply, so the port and
                // the task it signals are valid here.
                unsafe {
                    let port = (*message.as_ptr()).agm_Msg.mn_ReplyPort;
                    let task = if port.is_null() { core::ptr::null_mut() } else { (*port).mp_SigTask.cast::<t::Task>() };
                    if !task.is_null() {
                        self.ending.set((task, (*task).tc_SPLower));
                    }
                }
            }
        }
        Some(message)
    }

    /// Replies to the message taken last, if that is still to be done.
    fn reply(&self) {
        let message = self.unreplied.replace(core::ptr::null_mut());
        if !message.is_null() {
            // SAFETY: GetAmigaGuideMsg returned the message, replied to here once.
            unsafe { ReplyAmigaGuideMsg(self.guide, message) };
        }
    }

    /// Waits until the client has reported, with its messages replied to.
    /// The opening task waits on the client's signal; another one, as at
    /// exit for a client a thread opened, cannot, and looks again each tick
    /// instead. False if it cannot wait at all: no signal, and no DOS.
    fn wait_started(&self) -> bool {
        let exec = crate::exec_base();
        // SAFETY: ExecBase is valid; the name is NUL-terminated; the client
        // is open; Wait takes any non-zero mask, and the opening task owns
        // the client's signal. A DOS open here is closed below, once.
        unsafe {
            let mine = crate::exec::FindTask(exec, core::ptr::null()) == self.task;
            let mut dos: *mut t::Library = core::ptr::null_mut();
            while !self.started.get() {
                while self.next().is_some() {
                    self.reply();
                }
                if self.started.get() {
                    break;
                }
                let signal = AmigaGuideSignal(self.guide, self.handle);
                if mine && signal != 0 {
                    crate::exec::Wait(exec, signal);
                    continue;
                }
                if dos.is_null() && crate::in_process() {
                    dos = crate::exec::OpenLibrary(exec, c"dos.library".as_ptr().cast(), 0);
                }
                if dos.is_null() {
                    return false;
                }
                crate::dos::Delay(dos.cast(), 1);
            }
            crate::exec::CloseLibrary(exec, dos);
        }
        true
    }

    /// Waits until the client's process that sent `ToolStatusID` has ended,
    /// looking again each tick. That process deletes its port once the
    /// message is replied to, and only then clears the client's pointer to
    /// it (amigaguide.library 45): CloseAmigaGuide in between sends its
    /// shutdown into the freed port and waits for a reply that never comes.
    /// A task with no DOS to wait with closes at once.
    fn wait_ended(&self) {
        let (task, stack) = self.ending.get();
        if task.is_null() {
            return;
        }
        let exec = crate::exec_base();
        // SAFETY: ExecBase is valid; the name is NUL-terminated. A DOS open
        // here is closed below, once (CloseLibrary accepts NULL).
        unsafe {
            let mut dos: *mut t::Library = core::ptr::null_mut();
            while task_exists(task, stack) {
                while self.next().is_some() {
                    self.reply();
                }
                if dos.is_null() && crate::in_process() {
                    dos = crate::exec::OpenLibrary(exec, c"dos.library".as_ptr().cast(), 0);
                }
                if dos.is_null() {
                    break;
                }
                crate::dos::Delay(dos.cast(), 1);
            }
            crate::exec::CloseLibrary(exec, dos);
        }
    }
}

/// Whether `task`, whose stack's lower end is `stack`, is one of the
/// system's tasks: the one running, or one ready or waiting.
fn task_exists(task: *mut t::Task, stack: t::APTR) -> bool {
    let exec = crate::exec_base();
    // SAFETY: under Forbid no task is added or removed while the lists are
    // walked, and a task found on them is valid to read.
    unsafe {
        crate::exec::Forbid(exec);
        let mut found = (*exec).ThisTask == task;
        for list in [&raw const (*exec).TaskReady, &raw const (*exec).TaskWait] {
            let mut node = (*list).lh_Head;
            while !found && !(*node).ln_Succ.is_null() {
                found = node.cast::<t::Task>() == task;
                node = (*node).ln_Succ;
            }
        }
        let exists = found && (*task).tc_SPLower == stack;
        crate::exec::Permit(exec);
        exists
    }
}

impl Drop for HeldGuide {
    fn drop(&mut self) {
        let exec = crate::exec_base();
        // A message whose guard was forgotten is replied to before closing.
        self.reply();
        // The NewAmigaGuide must stay valid until ActiveToolID or
        // ToolStatusID arrives: wait for it before the copy is freed. A task
        // that cannot wait keeps the copy rather than free memory in use.
        if !self.wait_started() {
            self.block = core::ptr::null_mut();
        }
        self.wait_ended();
        // SAFETY: the open returned this handle and nothing else closes it.
        // Closing it frees the client's signal in the calling task: in
        // another task than the opener that bit is put back as it was. The
        // copy came from AllocVec and the client, now closed, no longer reads
        // it (FreeVec accepts NULL).
        unsafe {
            let me = crate::exec::FindTask(exec, core::ptr::null());
            if me == self.task {
                CloseAmigaGuide(self.guide, self.handle);
            } else {
                let had = (*me).tc_SigAlloc & AmigaGuideSignal(self.guide, self.handle);
                crate::exec::Forbid(exec);
                CloseAmigaGuide(self.guide, self.handle);
                (*me).tc_SigAlloc |= had;
                crate::exec::Permit(exec);
            }
            crate::exec::FreeVec(exec, self.block.cast());
        }
    }
}

impl<'a> AmigaGuide<'a> {
    /// Takes over a client. With no memory to list it the client is closed
    /// and the result is `None`.
    fn own(guide: &'a Library, handle: core::ptr::NonNull<core::ffi::c_void>, contexts: t::ULONG, block: *mut u8, started: bool) -> Option<Self> {
        let state = HeldGuide {
            guide: guide.as_raw(),
            handle: handle.as_ptr(),
            block,
            // SAFETY: ExecBase is valid.
            task: unsafe { crate::exec::FindTask(crate::exec_base(), core::ptr::null()) },
            started: core::cell::Cell::new(started),
            active: core::cell::Cell::new(started),
            unreplied: core::cell::Cell::new(core::ptr::null_mut()),
            ending: core::cell::Cell::new((core::ptr::null_mut(), core::ptr::null_mut())),
        };
        // SAFETY: the value borrows `guide`, so it cannot outlive the
        // handle's open; an unlisted state closes the client when dropped.
        let held = unsafe { crate::exit::Tracked::with_parent(state, guide.parent()) }.ok()?;
        Some(Self { guide: core::marker::PhantomData, handle, contexts, held })
    }

    /// Wraps a client opened elsewhere, which this value then owns. With no
    /// memory to list it the client is closed and the result is `None`.
    ///
    /// # Safety
    /// `handle` must be a result of the raw `OpenAmigaGuideA` or
    /// `OpenAmigaGuideAsyncA`, made by the calling task, that nothing else
    /// closes. Its `NewAmigaGuide` and everything that points to must stay
    /// valid while this value lives, also until the program ends if it is
    /// forgotten, and `contexts` must be the number of names in its
    /// `nag_Context` array, or zero. The client must have reported
    /// `ActiveToolID`, every message taken from it must have been replied
    /// to, and it must not be locked with `LockAmigaGuideBase` when this
    /// value is dropped.
    pub unsafe fn from_raw(guide: &'a Library, handle: core::ptr::NonNull<core::ffi::c_void>, contexts: t::ULONG) -> Option<Self> {
        Self::own(guide, handle, contexts, core::ptr::null_mut(), true)
    }

    /// The `AMIGAGUIDECONTEXT` handle, for raw vector calls. A lock taken
    /// with the raw `LockAmigaGuideBase` must be released, and a message
    /// taken with the raw `GetAmigaGuideMsg` replied to, before this value
    /// is dropped.
    pub fn as_raw(&self) -> core::ptr::NonNull<core::ffi::c_void> { self.handle }
}

/// A message from an AmigaGuide client, replied to when dropped. A message
/// that is forgotten instead is replied to when its client is closed, also
/// at exit, and the client gives out no other message until then.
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
        self.client.held.reply();
    }
}

impl Library {
    /// Opens an AmigaGuide database in a process of its own
    /// (`OpenAmigaGuideAsyncA`) and returns at once; the client reports
    /// through [`Library::GetAmigaGuideMsg`] when it is running
    /// (`ActiveToolID`) or has failed (`ToolStatusID`). `None` on failure,
    /// with the reason in `IoErr`, and when the caller is not a process.
    /// The client and its windows are closed when the result is dropped,
    /// which waits for one of those two messages first, without limit; a
    /// client whose guard is forgotten is closed before the handle it was
    /// opened with, or when the program ends.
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
        // SAFETY: AllocVec accepts any size and requirements.
        let block = unsafe { crate::exec::AllocVec(crate::exec_base(), size as t::ULONG, t::MEMF_PUBLIC | t::MEMF_CLEAR) }.cast::<u8>();
        if block.is_null() {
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
            // SAFETY: the open failed, so nothing reads the copy.
            unsafe { crate::exec::FreeVec(crate::exec_base(), block.cast()) };
            return None;
        };
        // Without memory to list it the client is closed, once it no longer
        // reads the copy, and the copy freed.
        AmigaGuide::own(self, handle, nag.context.len() as t::ULONG, block, false)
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
        Some(Message { client: cl, message: cl.held.next()? })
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
        cl.held.active.get() && id < cl.contexts && unsafe { SetAmigaGuideContextA(self.as_raw(), cl.handle.as_ptr(), id, core::ptr::null()) } != 0
    }

    /// Asks the client to show the node of the current context
    /// (`SendAmigaGuideContextA`), the first one if none was set. False if
    /// the message was not sent, the client was opened with no context
    /// names, or the client is not running (see
    /// [`Library::SetAmigaGuideContextA`]).
    pub fn SendAmigaGuideContextA(&self, cl: &AmigaGuide<'_>) -> bool {
        // SAFETY: the client is open and running, has a context array with
        // an entry for the current index, and no attributes are passed.
        cl.held.active.get() && cl.contexts > 0 && unsafe { SendAmigaGuideContextA(self.as_raw(), cl.handle.as_ptr(), core::ptr::null()) } != 0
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
        cl.held.active.get() && unsafe { SendAmigaGuideCmdA(self.as_raw(), cl.handle.as_ptr(), cmd.as_ptr() as t::STRPTR, core::ptr::null()) != 0 }
    }
}
