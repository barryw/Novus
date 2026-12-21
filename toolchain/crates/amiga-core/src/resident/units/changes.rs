//! Optional trackdisk notifications. Exec owns the lifetime contract of each
//! submitted interrupt; the driver never receives its pointer.
use super::*;

/// Media state for a unit opting into `trackdisk_changes`.
pub trait TrackdiskMedia {
    /// Sample the drive from its unit task. An I/O error leaves the previous
    /// published count intact; the next timer tick retries.
    fn refresh_media(&mut self, worker: &mut DmaWorker<'_>) -> Result<(), i8>;
    /// Current count, also sampled after command handlers which observed a change.
    fn change_count(&self) -> u32;
}

#[repr(C)]
pub(super) struct Watch {
    registrations: t::List,
    legacy: *mut t::Interrupt,
    generation: u32,
    starter: *mut t::Task,
    pub(super) ready: bool,
    pub(super) polling: bool,
}

// Opted-in units reserve this trailer before their stack. Ordinary units
// retain the original layout and allocation size.
pub(super) fn offset<U>() -> usize {
    size_of::<UnitBlock<U>>().next_multiple_of(align_of::<Watch>())
}

pub(super) unsafe fn watch<U>(block: *mut UnitBlock<U>) -> *mut Watch {
    unsafe { block.cast::<u8>().add(offset::<U>()).cast() }
}

pub(super) unsafe fn initialize<U>(block: *mut UnitBlock<U>) {
    unsafe {
        let w = watch(block);
        new_list(&raw mut (*w).registrations, t::NT_MESSAGE);
        (*w).starter = exec::FindTask(exec_base(), null());
    }
}

// Atomic with the first opener's Wait. On failure this is called only
// in the final Forbid before Exec removes the worker.
pub(super) unsafe fn started<U>(block: *mut UnitBlock<U>, success: bool) {
    unsafe {
        let w = watch(block);
        if !(*w).starter.is_null() {
            (*w).ready = success;
            let opener = (*w).starter;
            (*w).starter = null_mut();
            exec::Signal(exec_base(), opener, t::SIGF_SINGLE);
        }
    }
}

pub(super) unsafe fn publish<U>(block: *mut UnitBlock<U>, count: u32) {
    unsafe {
        let w = watch(block);
        exec::Disable(exec_base());
        if (*w).generation != count {
            (*w).generation = count;
            if !(*w).legacy.is_null() {
                exec::Cause(exec_base(), (*w).legacy);
            }
            let mut node = (*w).registrations.lh_Head;
            while !(*node).ln_Succ.is_null() {
                exec::Cause(exec_base(), (*node.cast::<t::IOStdReq>()).io_Data.cast());
                node = (*node).ln_Succ;
            }
        }
        exec::Enable(exec_base());
    }
}

pub(super) unsafe fn sample<D: DeviceDefinition>(
    block: *mut UnitBlock<D::Unit>,
    timer: &mut WorkerTimer,
) -> bool {
    let mut bus = HeldSdBus::default();
    // SAFETY: called by the worker before open succeeds or with polling set.
    match catch(|| unsafe {
        let unit = &mut (*block).state;
        D::refresh_media(
            unit,
            &mut DmaWorker {
                bus: &mut bus,
                timer,
            },
        )?;
        Ok::<u32, i8>(D::change_count(unit))
    }) {
        Some(Ok(count)) => {
            unsafe { publish(block, count) };
            true
        }
        _ => false,
    }
}

// Called with interrupts disabled. Never unlink a node by trusting only its
// type: an IORequest can legally have been copied from another request.
unsafe fn registered(w: *mut Watch, io: *mut t::IORequest) -> bool {
    unsafe {
        let mut node = (*w).registrations.lh_Head;
        while !(*node).ln_Succ.is_null() {
            if node == io.cast() {
                return true;
            }
            node = (*node).ln_Succ;
        }
        false
    }
}

pub(super) unsafe fn abort<U>(block: *mut UnitBlock<U>, io: *mut t::IORequest) -> bool {
    unsafe {
        if !registered(watch(block), io) {
            return false;
        }
        exec::Remove(exec_base(), io.cast());
        (*io).io_Error = t::IOERR_ABORTED as i8;
        exec::ReplyMsg(exec_base(), io.cast());
        true
    }
}

pub(super) unsafe fn flush<U>(block: *mut UnitBlock<U>) {
    unsafe {
        let w = watch(block);
        loop {
            exec::Disable(exec_base());
            let node = exec::RemHead(exec_base(), &raw mut (*w).registrations);
            if !node.is_null() {
                (*node.cast::<t::IORequest>()).io_Error = t::IOERR_ABORTED as i8;
                exec::ReplyMsg(exec_base(), node.cast());
            }
            exec::Enable(exec_base());
            if node.is_null() {
                break;
            }
        }
    }
}

unsafe fn valid_interrupt(req: *mut t::IOStdReq) -> bool {
    unsafe {
        let p = (*req).io_Data.cast::<t::Interrupt>();
        if p.is_null() || !p.is_aligned() {
            return false;
        }
        let start = p as usize;
        let Some(end) = start.checked_add(size_of::<t::Interrupt>()) else {
            return false;
        };
        let header = req as usize;
        let bytes = usize::from((*req).io_Message.mn_Length).max(size_of::<t::IOStdReq>());
        let Some(header_end) = header.checked_add(bytes) else {
            return false;
        };
        if start < header_end && header < end {
            return false;
        }
        // Native requesters lend the initialized Interrupt until removal.
        // Exec's five software queues admit only priorities -32 through 32.
        (-32..=32).contains(&(*p).is_Node.ln_Pri)
            && (*p).is_Code.is_some_and(|f| (f as usize) & 1 == 0)
    }
}

pub(super) unsafe fn command<U>(block: *mut UnitBlock<U>, io: *mut t::IORequest) -> bool {
    unsafe {
        let w = watch(block);
        exec::Disable(exec_base());
        let command = u32::from((*io).io_Command);
        let pending = registered(w, io);
        if pending && command != t::TD_REMCHANGEINT {
            (*io).io_Error = t::IOERR_UNITBUSY as i8;
            exec::Enable(exec_base());
            return true;
        }
        if !matches!(
            command,
            t::TD_ADDCHANGEINT | t::TD_REMCHANGEINT | t::TD_REMOVE | t::TD_CHANGENUM
        ) {
            exec::Enable(exec_base());
            return false;
        }
        let standard = (Request { io, worker: None }).standard();
        let mut held = false;
        if let Some(req) = standard {
            (*req).io_Actual = 0;
            match command {
                t::TD_CHANGENUM => (*req).io_Actual = (*w).generation,
                t::TD_REMCHANGEINT if pending => {
                    exec::Remove(exec_base(), io.cast());
                    (*io).io_Flags &= !(t::IOF_QUICK as u8);
                }
                t::TD_REMCHANGEINT => (*io).io_Error = t::IOERR_NOCMD as i8,
                _ if broken() || (*block).closing => (*io).io_Error = t::IOERR_ABORTED as i8,
                t::TD_REMOVE if (*req).io_Data.is_null() => (*w).legacy = null_mut(),
                t::TD_ADDCHANGEINT
                    if (*io).io_Flags & t::IOF_QUICK as u8 != 0
                        || (*req).io_Length as usize != size_of::<t::Interrupt>() =>
                {
                    (*io).io_Error = t::IOERR_BADLENGTH as i8
                }
                _ if !valid_interrupt(req) => {
                    (*io).io_Error = t::IOERR_BADADDRESS as i8;
                }
                t::TD_REMOVE => (*w).legacy = (*req).io_Data.cast(),
                _ => {
                    (*io).io_Message.mn_Node.ln_Type = t::NT_MESSAGE as u8;
                    exec::AddTail(exec_base(), &raw mut (*w).registrations, io.cast());
                    held = true;
                }
            }
        } else {
            (*io).io_Error = t::IOERR_BADLENGTH as i8;
        }
        if !held && (*io).io_Flags & t::IOF_QUICK as u8 == 0 {
            exec::ReplyMsg(exec_base(), io.cast());
        }
        exec::Enable(exec_base());
        true
    }
}
