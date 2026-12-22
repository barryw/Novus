//! exec.library: the reviewed methods of `amiga-sys/src/curated/exec.rs` and
//! the vectors `exec.review` marks safe.

use amiga_sys::Exec;
use amiga_sys::types as t;
use std::ptr::NonNull;

/// Free memory with the exit registry's spare nodes freed first, for counts
/// that must come out exact.
fn free_exactly(exec: &Exec) -> u32 {
    amiga_sys::exit::release_spares();
    exec.AvailMem(t::MEMF_ANY)
}

pub fn check() -> crate::Check {
    let Ok(exec) = Exec::open(37) else {
        println!("skipped");
        return Ok(());
    };
    let base = amiga_sys::exec_base();
    let task = exec.FindTask(None).ok_or("no task")?;
    // SAFETY: the calling task's own structure, read only.
    let allocated_signals = || unsafe { (*task.as_ptr()).tc_SigAlloc };
    // SAFETY: ExecBase is valid; the nesting counts are read only.
    let nesting = || unsafe { ((*base).TDNestCnt, (*base).IDNestCnt) };

    // Forbid and Disable nest and are undone by their guards.
    let (forbids, disables) = nesting();
    {
        let outer = exec.Forbid();
        ensure!(nesting() == (forbids + 1, disables));
        let inner = exec.Forbid();
        ensure!(nesting() == (forbids + 2, disables));
        exec.Permit(outer);
        ensure!(nesting() == (forbids + 1, disables));
        drop(inner);
        ensure!(nesting() == (forbids, disables));
        // SAFETY: interrupts are enabled again after one read of the counts.
        let disabled = unsafe { exec.Disable() };
        let counts = nesting();
        exec.Enable(disabled);
        ensure!(counts == (forbids, disables + 1));
        // SAFETY: dropped at once.
        let _dropped = unsafe { exec.Disable() };
    }
    ensure!(nesting() == (forbids, disables));
    // Forbid nests as deep as its count, a BYTE, goes, and no deeper: one
    // more would panic. Nothing here waits, so the count is this task's.
    {
        let mut deepest = forbids;
        while deepest < i8::MAX {
            std::mem::forget(exec.Forbid());
            deepest += 1;
        }
        let counts = nesting();
        for _ in forbids..deepest {
            // SAFETY: one Permit for each forgotten Forbid.
            unsafe { amiga_sys::exec::Permit(base) };
        }
        ensure!(counts == (i8::MAX, disables));
    }
    ensure!(nesting() == (forbids, disables));

    // SetSignal reads and clears any signal, and sets only the break
    // signals and the task's own: not the system's bits 0 to 11.
    {
        let private = t::SIGF_CHILD;
        let signals = exec.SetSignal(0, 0);
        ensure!(signals & private == 0);
        ensure!(exec.SetSignal(private | t::SIGBREAKF_CTRL_E, private | t::SIGBREAKF_CTRL_E) == signals);
        ensure!(exec.SetSignal(0, 0) == signals | t::SIGBREAKF_CTRL_E);
        ensure!(exec.SetSignal(!0, 0xfff) == signals | t::SIGBREAKF_CTRL_E);
        ensure!(exec.SetSignal(0, t::SIGBREAKF_CTRL_E) == signals | t::SIGBREAKF_CTRL_E);
        // SAFETY: nothing uses SIGF_CHILD, which is cleared again before any other call.
        unsafe { amiga_sys::exec::SetSignal(base, private, private) };
        ensure!(exec.SetSignal(0, private) == signals | private);
        ensure!(exec.SetSignal(0, 0) == signals);
    }

    // AllocMem: what is freed comes back, and impossible sizes are refused.
    ensure!(exec.AllocMem(0, t::MEMF_ANY).is_none());
    ensure!(exec.AllocMem(0x8000_0000, t::MEMF_ANY).is_none());
    ensure!(exec.AllocMem(0xffff_ffff, t::MEMF_ANY).is_none());
    ensure!(exec.AllocMem(0x7fff_0000, t::MEMF_ANY).is_none());
    ensure!(exec.AllocVec(0xffff_ffff, t::MEMF_ANY).is_none());
    {
        // No other task can allocate or free in between.
        let _forbidden = exec.Forbid();
        let free = free_exactly(&exec);
        let block = exec.AllocMem(1000, t::MEMF_CLEAR | t::MEMF_REVERSE).ok_or("AllocMem failed")?;
        ensure!(block.len() == 1000 && !block.is_empty() && block.as_ptr() as usize % 4 == 0);
        // The block, and the few bytes that list it for the program's end.
        ensure!((1000..1064).contains(&(free - exec.AvailMem(t::MEMF_ANY))));
        // SAFETY: 1000 cleared bytes were allocated.
        ensure!(unsafe { std::slice::from_raw_parts(block.as_ptr(), 1000) }.iter().all(|&byte| byte == 0));
        ensure!(exec.TypeOfMem(block.as_ptr()) != 0);
        let chip = exec.AllocMem(64, t::MEMF_CHIP).ok_or("no chip memory")?;
        ensure!(exec.TypeOfMem(chip.as_ptr()) & t::MEMF_CHIP != 0);
        exec.FreeMem(chip);
        drop(block);
        ensure!(free_exactly(&exec) == free);
        // SAFETY: the guard made from it below frees the block once.
        let kept = unsafe { exec.AllocMem(24, t::MEMF_ANY).ok_or("AllocMem failed")?.into_raw() };
        ensure!(free_exactly(&exec) == free - 24);
        // SAFETY: into_raw gave up the 24 bytes, which this guard frees once.
        drop(unsafe { amiga_sys::exec::Memory::from_raw(&exec, kept, 24) });
        ensure!(free_exactly(&exec) == free);
        let reversed = exec.AllocVec(40, t::MEMF_REVERSE).ok_or("AllocVec failed")?;
        drop(reversed);
        ensure!(free_exactly(&exec) == free);
        // A dropped owner's node is kept for the next owner, which then
        // takes no more than its block.
        drop(exec.AllocMem(64, t::MEMF_ANY).ok_or("AllocMem failed")?);
        let free = exec.AvailMem(t::MEMF_ANY);
        let again = exec.AllocMem(64, t::MEMF_ANY).ok_or("AllocMem failed")?;
        ensure!(free - exec.AvailMem(t::MEMF_ANY) == 64);
        drop(again);
    }
    ensure!(exec.AvailMem(t::MEMF_CHIP) > 0);
    ensure!(exec.AvailMem(t::MEMF_LARGEST) <= exec.AvailMem(t::MEMF_ANY) + 0x10000);
    // The ROM and address zero are not managed memory.
    ensure!(exec.TypeOfMem(0x00f8_0000 as *const u8) == 0);
    ensure!(exec.TypeOfMem(std::ptr::null::<u8>()) == 0);
    let _: u32 = exec.GetCC();
    exec.CacheClearU();

    // CopyMem and CopyMemQuick copy what fits.
    let source: Vec<u8> = (0..=255).collect();
    let mut dest = [0u8; 300];
    ensure!(exec.CopyMem(&source, &mut dest) == 256);
    ensure!(dest[..256] == source[..] && dest[256..].iter().all(|&byte| byte == 0));
    ensure!(exec.CopyMem(&source, &mut dest[..7]) == 7 && exec.CopyMem(&[], &mut dest) == 0);
    ensure!(exec.CopyMem(&source[1..], &mut dest[3..]) == 255 && dest[3] == 1 && dest[257] == 255);
    let longs: Vec<u32> = (0..64).map(|index| index * 0x0101_0101).collect();
    let mut copied = [0u32; 65];
    ensure!(exec.CopyMemQuick(&longs, &mut copied) == 64 && copied[..64] == longs[..] && copied[64] == 0);
    ensure!(exec.CopyMemQuick(&longs[1..], &mut copied[..2]) == 2 && copied[..3] == [longs[1], longs[2], longs[2]]);
    // Slices that start on an odd word are still copied.
    let mut bytes = [0u8; 16];
    // SAFETY: any bytes are valid u32 values.
    let (_, odd, _) = unsafe { bytes[2..].align_to_mut::<u32>() };
    ensure!(exec.CopyMemQuick(&longs[5..], &mut odd[..1]) == 1 && odd[0] == longs[5]);

    // Pools exist from V39; everything goes back when the pool is deleted.
    if exec.version() < 39 {
        ensure!(exec.CreatePool(t::MEMF_ANY, 4096, 1024).is_none());
    } else {
        ensure!(exec.CreatePool(t::MEMF_ANY, 1024, 4096).is_none());
        ensure!(exec.CreatePool(t::MEMF_ANY, 0x8000_0000, 16).is_none());
        let _forbidden = exec.Forbid();
        let free = free_exactly(&exec);
        let pool = exec.CreatePool(t::MEMF_CLEAR, 4096, 1024).ok_or("CreatePool failed")?;
        ensure!(exec.AllocPooled(&pool, 0).is_none() && exec.AllocPooled(&pool, 0xffff_fff9).is_none());
        let small = exec.AllocPooled(&pool, 100).ok_or("AllocPooled failed")?;
        let large = exec.AllocPooled(&pool, 10_000).ok_or("AllocPooled failed")?;
        ensure!(small.len() == 100 && large.len() == 10_000 && !small.is_empty());
        ensure!(small.as_ptr() as usize % 4 == 0 && large.as_ptr() as usize % 4 == 0);
        // SAFETY: both blocks were allocated cleared, with these sizes.
        ensure!(unsafe { *small.as_ptr().add(99) == 0 && *large.as_ptr().add(9_999) == 0 });
        let with_both = exec.AvailMem(t::MEMF_ANY);
        exec.FreePooled(large);
        ensure!(exec.AvailMem(t::MEMF_ANY) >= with_both + 10_000);
        drop(small);
        // Left allocated: the pool frees them.
        for size in [8, 500, 2000, 70_000] {
            ensure!(exec.AllocPooled(&pool, size).ok_or("AllocPooled failed")?.into_raw().as_ptr() as usize != 0);
        }
        ensure!(exec.AvailMem(t::MEMF_ANY) < free - 72_000);
        exec.DeletePool(pool);
        ensure!(free_exactly(&exec) == free);
        drop(exec.CreatePool(t::MEMF_ANY, 0, 0).ok_or("CreatePool failed")?);
        ensure!(free_exactly(&exec) == free);
    }

    // Signals: allocated in the task, freed by the guard.
    let before = allocated_signals();
    ensure!(exec.AllocSignal(32).is_none() && exec.AllocSignal(-2).is_none() && exec.AllocSignal(127).is_none());
    {
        let signal = exec.AllocSignal(-1).ok_or("AllocSignal failed")?;
        ensure!(signal.number() < 32 && signal.mask() == 1 << signal.number());
        ensure!(before & signal.mask() == 0 && allocated_signals() == before | signal.mask());
        ensure!(exec.AllocSignal(signal.number() as i8).is_none());
        // A signal the task sets for itself arrives.
        exec.SetSignal(signal.mask(), signal.mask());
        ensure!(exec.Wait(signal.mask()) == signal.mask());
        let number = signal.number();
        exec.FreeSignal(signal);
        ensure!(allocated_signals() == before);
        let again = exec.AllocSignal(number as i8).ok_or("AllocSignal by number failed")?;
        ensure!(again.number() == number);
        // SAFETY: the guard made from it below frees the signal once.
        let raw = unsafe { again.into_raw() };
        ensure!(allocated_signals() != before);
        // SAFETY: into_raw gave up the signal, which this guard frees once.
        drop(unsafe { amiga_sys::exec::SignalBit::from_raw(&exec, raw) });
    }
    ensure!(allocated_signals() == before);
    // A signal the system holds is not given out.
    ensure!(exec.AllocSignal(t::SIGBREAKB_CTRL_C as i8).is_none());

    // Message ports.
    {
        let port = exec.CreateMsgPort().ok_or("CreateMsgPort failed")?;
        let raw = port.as_raw();
        // SAFETY: the port is valid while its guard exists.
        ensure!(unsafe { (*raw.as_ptr()).mp_SigTask } == task.as_ptr().cast());
        ensure!(port.signal_mask().count_ones() == 1 && allocated_signals() == before | port.signal_mask());
        ensure!(exec.GetMsg(&port).is_none());

        // A message sent to the port is waited for, seen and taken once.
        // SAFETY: all zero is a valid unlinked Message.
        let mut message: Box<t::Message> = Box::new(unsafe { std::mem::zeroed() });
        message.mn_Length = size_of::<t::Message>() as u16;
        let sent = NonNull::from(&mut *message);
        // SAFETY: port and message are valid and the message is queued nowhere.
        unsafe { exec.PutMsg(raw, sent) };
        ensure!(exec.WaitPort(&port) == Some(sent));
        ensure!(exec.SetSignal(0, 0) & port.signal_mask() != 0);
        ensure!(exec.GetMsg(&port) == Some(sent) && exec.GetMsg(&port).is_none());
        ensure!(exec.Wait(port.signal_mask()) == port.signal_mask());

        // A public port is found by name while it is on the list.
        let name = c"novus stdcheck port";
        ensure!(exec.FindPort(name).is_none());
        // SAFETY: the port is valid, empty and private until now; the name
        // outlives its time on the list, which RemPort ends.
        unsafe {
            (*raw.as_ptr()).mp_Node.ln_Name = name.as_ptr().cast_mut().cast();
            exec.AddPort(raw);
            let found = exec.FindPort(name);
            exec.RemPort(raw);
            ensure!(found == Some(raw));
        }
        ensure!(exec.FindPort(name).is_none());

        // A borrowed port is not deleted.
        // SAFETY: `port` owns the port and outlives the borrow.
        let borrowed = unsafe { amiga_sys::exec::MsgPort::borrowed(&exec, raw) };
        ensure!(exec.GetMsg(&borrowed).is_none() && borrowed.signal_mask() == port.signal_mask());
        exec.DeleteMsgPort(port);
        ensure!(allocated_signals() == before);
        // SAFETY: the guard below takes the port over again.
        let kept = unsafe { exec.CreateMsgPort().ok_or("CreateMsgPort failed")?.into_raw() };
        ensure!(allocated_signals() != before);
        // SAFETY: into_raw gave up the port, which this guard deletes once.
        drop(unsafe { amiga_sys::exec::MsgPort::from_raw(&exec, kept) }.ok_or("no memory")?);
        ensure!(allocated_signals() == before);
    }

    // I/O requests: the request owns its reply port and gives it back; both go when it is dropped.
    // Requests on a device are in the timer check.
    {
        let _forbidden = exec.Forbid();
        let free = free_exactly(&exec);
        let port = exec.CreateMsgPort().ok_or("CreateMsgPort failed")?;
        let (raw, mask) = (port.as_raw(), port.signal_mask());
        let request = exec.CreateIORequest::<t::IOStdReq>(port).ok_or("CreateIORequest failed")?;
        ensure!(exec.AvailMem(t::MEMF_ANY) < free && request.signal_mask() == mask);
        // SAFETY: the request is valid while its guard exists.
        let message = unsafe { (*request.as_raw().as_ptr()).io_Message };
        ensure!(message.mn_ReplyPort == raw.as_ptr() && message.mn_Length as usize == size_of::<t::IOStdReq>());
        let port = exec.DeleteIORequest(request);
        ensure!(port.as_raw() == raw && allocated_signals() == before | mask);
        // SAFETY: the guard below takes request and port over again.
        let kept = unsafe { exec.CreateIORequest::<t::IORequest>(port).ok_or("CreateIORequest failed")?.into_raw() };
        // SAFETY: the request is valid; into_raw deleted neither it nor its port.
        ensure!(allocated_signals() == before | mask && unsafe { (*kept.as_ptr()).io_Message.mn_ReplyPort } == raw.as_ptr());
        ensure!(exec.AvailMem(t::MEMF_ANY) < free);
        // SAFETY: into_raw gave up the request and its port, which this guard deletes once.
        drop(unsafe { amiga_sys::exec::IORequest::from_raw(&exec, kept) }.ok_or("no memory")?);
        ensure!(allocated_signals() == before && free_exactly(&exec) == free);
    }

    // Public semaphores and resources are found by name.
    {
        let name = c"novus stdcheck semaphore";
        ensure!(exec.FindSemaphore(name).is_none());
        // SAFETY: all zero but name and priority is what AddSemaphore wants.
        let mut semaphore: Box<t::SignalSemaphore> = Box::new(unsafe { std::mem::zeroed() });
        semaphore.ss_Link.ln_Name = name.as_ptr().cast_mut().cast();
        let raw = NonNull::from(&mut *semaphore);
        // SAFETY: the semaphore stays in its box until after RemSemaphore, and
        // no other task learns its name in between.
        unsafe {
            let _forbidden = exec.Forbid();
            exec.AddSemaphore(raw);
            let found = exec.FindSemaphore(name);
            exec.RemSemaphore(raw);
            ensure!(found == Some(raw));
        }
        ensure!(exec.FindSemaphore(name).is_none());
    }
    ensure!(exec.OpenResource(c"ciaa.resource").is_some() && exec.OpenResource(c"ciab.resource").is_some());
    ensure!(exec.OpenResource(c"CIAA.resource").is_none() && exec.OpenResource(c"").is_none());

    // NewMinList, from V45.
    match exec.v45() {
        None => ensure!(exec.version() < 45),
        Some(v45) => {
            let mut list = t::MinList { mlh_Head: 1 as _, mlh_Tail: 1 as _, mlh_TailPred: 1 as _ };
            v45.NewMinList(&mut list);
            ensure!(list.mlh_Head == (&raw mut list.mlh_Tail).cast() && list.mlh_Tail.is_null());
            ensure!(list.mlh_TailPred == (&raw mut list.mlh_Head).cast());
        }
    }
    ensure!(nesting() == (forbids, disables));
    Ok(())
}


pub(super) fn memory_block() -> crate::Check {
    use amiga::{MemoryBlock, MemoryClass};
    for class in [MemoryClass::Chip, MemoryClass::Fast] {
        ensure!(MemoryBlock::new(0, class).is_none());
        ensure!(MemoryBlock::new(isize::MAX as usize + 1, class).is_none());
        if let Some(mut odd) = MemoryBlock::new(7, class) {
            ensure!(odd.volatile_words().is_none());
        }
        for _ in 0..3 {
            let mut block = MemoryBlock::new(256, class).ok_or("unavailable memory class")?;
            ensure!(block.iter().all(|byte| *byte == 0));
            let mut words = block.volatile_words().ok_or("incomplete word view")?;
            ensure!(words.len() == 64 && words.read(64).is_none() && !words.write(64, 1));
            words.for_each_write(|i| 0xfeed0000 | i as u32);
            ensure!(words.read(0) == Some(0xfeed0000) && words.read(63) == Some(0xfeed003f));
        }
    }
    Ok(())
}

/// Run on its own. The next process must be able to start a fresh counter window.
pub(crate) fn profile_counter_exit() -> crate::Check {
    use amiga::hardware::{Miggy1200ProfileCounters as Counters, ProfileError};
    let exec = amiga::Exec::attach().map_err(|e| e.to_string())?;
    let error = |e: ProfileError| format!("counter: {e:?}");
    let mut first = Counters::attach(&exec).map_err(error)?;
    let mut second = Counters::attach(&exec).map_err(error)?;
    ensure!(matches!(second.finish(), Err(ProfileError::Status)));
    first.begin().map_err(error)?;
    ensure!(first.begin() == Err(ProfileError::Busy));
    ensure!(second.begin() == Err(ProfileError::Busy));
    let snapshot = first.finish().map_err(error)?;
    second.begin().map_err(error)?;
    drop(second);
    first.begin().map_err(error)?;
    let next = first.finish().map_err(error)?;
    ensure!(next.epoch == snapshot.epoch && next.sequence == snapshot.sequence.wrapping_add(4));
    first.begin().map_err(error)?;
    std::mem::forget(first);
    println!("exiting with active counter window");
    Ok(())
}
