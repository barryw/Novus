// The functions of amiga.lib, debug.lib and ddebug.lib that take their
// arguments from the stack, behind the entries of support.s. Written from
// the Autodocs, and where they say nothing, as the NDK 3.2 libraries behave.

use crate::{commodities as cx, exec, exec_base, types as t};
use core::ffi::{CStr, c_void};
use core::ptr::{null, null_mut};

core::arch::global_asm!(
    include_str!("support.s"),
    new_list = sym new_list,
    create_port = sym create_port,
    delete_port = sym delete_port,
    create_ext_io = sym create_ext_io,
    create_std_io = sym create_std_io,
    delete_ext_io = sym delete_ext_io,
    create_task = sym create_task,
    delete_task = sym delete_task,
    lib_create_pool = sym lib_create_pool,
    lib_delete_pool = sym lib_delete_pool,
    lib_alloc_pooled = sym lib_alloc_pooled,
    lib_free_pooled = sym lib_free_pooled,
    fast_rand = sym fast_rand,
    range_rand = sym range_rand,
    wait_beam = sym wait_beam,
    time_delay = sym time_delay,
    afp = sym afp,
    fpa = sym fpa,
    dbf = sym dbf,
    arnd = sym arnd,
    arg_array_init = sym arg_array_init,
    arg_array_done = sym arg_array_done,
    arg_string = sym arg_string,
    arg_int = sym arg_int,
    hot_key = sym hot_key,
    invert_string = sym invert_string,
    free_ievents = sym free_ievents,
    check_rexx_msg = sym check_rexx_msg,
    a_crypt = sym a_crypt,
    k_get_num = sym k_get_num,
    k_cmp_str = sym k_cmp_str,
    d_put_char = sym d_put_char,
    d_put_str = sym d_put_str,
);

unsafe extern "C" {
    #[link_name = "_RangeSeed"]
    static mut RANGE_SEED: u32;
}

fn open(name: &CStr) -> *mut t::Library {
    // SAFETY: the name is a C string; ROM and LIBS: libraries only.
    unsafe { exec::OpenLibrary(exec_base(), name.as_ptr().cast(), 0) }
}

fn close(library: *mut t::Library) {
    // SAFETY: the library is one `open` returned, closed once.
    unsafe { exec::CloseLibrary(exec_base(), library) }
}

unsafe extern "C" fn new_list(list: *mut t::List) {
    unsafe {
        (*list).lh_Head = (&raw mut (*list).lh_Tail).cast();
        (*list).lh_Tail = null_mut();
        (*list).lh_TailPred = list.cast();
    }
}

unsafe extern "C" fn create_port(name: t::CONST_STRPTR, pri: t::LONG) -> *mut t::MsgPort {
    let exec = exec_base();
    unsafe {
        let signal = exec::AllocSignal(exec, -1);
        if signal < 0 {
            return null_mut();
        }
        let port = exec::AllocMem(exec, size_of::<t::MsgPort>() as u32, t::MEMF_PUBLIC | t::MEMF_CLEAR).cast::<t::MsgPort>();
        if port.is_null() {
            exec::FreeSignal(exec, signal);
            return null_mut();
        }
        (*port).mp_Node.ln_Name = name.cast_mut().cast();
        (*port).mp_Node.ln_Pri = pri as i8;
        (*port).mp_Node.ln_Type = t::NT_MSGPORT as u8;
        (*port).mp_SigBit = signal as u8;
        (*port).mp_SigTask = exec::FindTask(exec, null()).cast();
        if name.is_null() {
            new_list(&raw mut (*port).mp_MsgList);
        } else {
            exec::AddPort(exec, port);
        }
        port
    }
}

unsafe extern "C" fn delete_port(port: *mut t::MsgPort) {
    let exec = exec_base();
    unsafe {
        if !(*port).mp_Node.ln_Name.is_null() {
            exec::RemPort(exec, port);
        }
        (*port).mp_Node.ln_Type = 0xFF;
        (*port).mp_MsgList.lh_Head = usize::MAX as *mut t::Node;
        exec::FreeSignal(exec, (*port).mp_SigBit as i8);
        exec::FreeMem(exec, port.cast(), size_of::<t::MsgPort>() as u32);
    }
}

unsafe extern "C" fn create_ext_io(port: *const t::MsgPort, size: t::LONG) -> *mut t::IORequest {
    if port.is_null() {
        return null_mut();
    }
    unsafe {
        let io = exec::AllocMem(exec_base(), size as u32, t::MEMF_PUBLIC | t::MEMF_CLEAR).cast::<t::IORequest>();
        if !io.is_null() {
            (*io).io_Message.mn_Node.ln_Type = t::NT_REPLYMSG as u8;
            (*io).io_Message.mn_Length = size as u16;
            (*io).io_Message.mn_ReplyPort = port.cast_mut();
        }
        io
    }
}

unsafe extern "C" fn create_std_io(port: *const t::MsgPort) -> *mut t::IOStdReq {
    unsafe { create_ext_io(port, size_of::<t::IOStdReq>() as t::LONG).cast() }
}

unsafe extern "C" fn delete_ext_io(io: *mut t::IORequest) {
    if io.is_null() {
        return;
    }
    unsafe {
        (*io).io_Message.mn_Node.ln_Succ = usize::MAX as *mut t::Node;
        (*io).io_Device = usize::MAX as *mut t::Device;
        exec::FreeMem(exec_base(), io.cast(), (*io).io_Message.mn_Length.into());
    }
}

/// The two blocks `CreateTask` asks of `AllocEntry`: the task, then its stack.
#[repr(C)]
struct TaskMemory {
    list: t::MemList,
    stack: t::MemEntry,
}

unsafe extern "C" fn create_task(name: t::CONST_STRPTR, pri: t::LONG, init_pc: t::APTR, stack_size: t::ULONG) -> *mut t::Task {
    let exec = exec_base();
    let size = stack_size.wrapping_add(3) & !3;
    let entry = |reqs, length| t::MemEntry { me_Un: t::MemEntry__bindgen_ty_1 { meu_Reqs: reqs }, me_Length: length };
    unsafe {
        let mut memory: TaskMemory = core::mem::zeroed();
        memory.list.ml_NumEntries = 2;
        memory.list.ml_ME[0] = entry(t::MEMF_PUBLIC | t::MEMF_CLEAR, size_of::<t::Task>() as u32);
        memory.stack = entry(t::MEMF_CLEAR, size);
        let list = exec::AllocEntry(exec, &raw const memory.list);
        // On failure AllocEntry returns the refused requirements with bit 31 set.
        if list as u32 & 0x8000_0000 != 0 {
            return null_mut();
        }
        let task = (*list).ml_ME[0].me_Un.meu_Addr.cast::<t::Task>();
        let stack = (*list.cast::<TaskMemory>()).stack.me_Un.meu_Addr.cast::<u8>();
        (*task).tc_SPLower = stack.cast();
        (*task).tc_SPUpper = stack.add(size as usize).cast();
        (*task).tc_SPReg = (*task).tc_SPUpper;
        (*task).tc_Node.ln_Type = t::NT_TASK as u8;
        (*task).tc_Node.ln_Pri = pri as i8;
        (*task).tc_Node.ln_Name = name.cast_mut().cast();
        new_list(&raw mut (*task).tc_MemEntry);
        exec::AddHead(exec, &raw mut (*task).tc_MemEntry, list.cast());
        // Before V37 AddTask returns nothing.
        if exec::AddTask(exec, task, init_pc, null_mut()).is_null() && (*exec).LibNode.lib_Version >= 37 {
            exec::FreeEntry(exec, list);
            return null_mut();
        }
        task
    }
}

unsafe extern "C" fn delete_task(task: *mut t::Task) {
    unsafe { exec::RemTask(exec_base(), task) }
}

/// A pool of `LibCreatePool` before Exec has pools (V39): puddles, which
/// are memory headers, at the head of its list, large blocks at the tail.
#[repr(C)]
struct Pool {
    list: t::MinList,
    flags: u32,
    puddle: u32,
    thresh: u32,
}

/// The node of a large block. A puddle has its node type, priority and
/// name where this has `zero`.
#[repr(C)]
struct Large {
    node: t::MinNode,
    zero: u32,
}

/// Room for a puddle's memory header and the 8-byte alignment of its memory.
const PUDDLE_HEADER: u32 = 36;

fn exec_pools() -> bool {
    // SAFETY: ExecBase is valid.
    unsafe { (*exec_base()).LibNode.lib_Version >= 39 }
}

/// `AllocMem` with the block's size kept in front of it.
unsafe fn alloc_sized(size: u32, flags: u32) -> *mut c_void {
    let Some(total) = size.checked_add(4) else { return null_mut() };
    unsafe {
        let block = exec::AllocMem(exec_base(), total, flags).cast::<u32>();
        if block.is_null() {
            return null_mut();
        }
        block.write(total);
        block.add(1).cast()
    }
}

unsafe fn free_sized(memory: *mut c_void) {
    unsafe {
        let block = memory.cast::<u32>().sub(1);
        exec::FreeMem(exec_base(), block.cast(), block.read());
    }
}

unsafe extern "C" fn lib_create_pool(flags: t::ULONG, puddle: t::ULONG, thresh: t::ULONG) -> t::APTR {
    let exec = exec_base();
    if exec_pools() {
        return unsafe { exec::CreatePool(exec, flags, puddle, thresh) };
    }
    if puddle < thresh {
        return null_mut();
    }
    unsafe {
        let pool = exec::AllocMem(exec, size_of::<Pool>() as u32, t::MEMF_ANY).cast::<Pool>();
        if !pool.is_null() {
            new_list(pool.cast());
            (*pool).flags = flags;
            (*pool).puddle = puddle.wrapping_add(7) & !7;
            (*pool).thresh = thresh;
        }
        pool.cast()
    }
}

unsafe extern "C" fn lib_delete_pool(pool: t::APTR) {
    let exec = exec_base();
    if exec_pools() {
        return unsafe { exec::DeletePool(exec, pool) };
    }
    let pool = pool.cast::<Pool>();
    if pool.is_null() {
        return;
    }
    unsafe {
        let mut node = (*pool).list.mlh_Head;
        while !(*node).mln_Succ.is_null() {
            let next = (*node).mln_Succ;
            free_sized(node.cast());
            node = next;
        }
        exec::FreeMem(exec, pool.cast(), size_of::<Pool>() as u32);
    }
}

unsafe extern "C" fn lib_alloc_pooled(pool: t::APTR, size: t::ULONG) -> t::APTR {
    let exec = exec_base();
    if exec_pools() {
        return unsafe { exec::AllocPooled(exec, pool, size) };
    }
    let pool = pool.cast::<Pool>();
    if size == 0 || pool.is_null() {
        return null_mut();
    }
    unsafe {
        let (list, flags) = ((&raw mut (*pool).list).cast::<t::List>(), (*pool).flags);
        if size >= (*pool).thresh {
            let large = alloc_sized(size.saturating_add(size_of::<Large>() as u32), flags).cast::<Large>();
            if large.is_null() {
                return null_mut();
            }
            exec::AddTail(exec, list, large.cast());
            (*large).zero = 0;
            return large.add(1).cast();
        }
        loop {
            let mut node = (*pool).list.mlh_Head;
            while !(*node).mln_Succ.is_null() && (*node.cast::<Large>()).zero != 0 {
                let memory = exec::Allocate(exec, node.cast(), size);
                if !memory.is_null() {
                    if flags & t::MEMF_CLEAR != 0 {
                        memory.cast::<u8>().write_bytes(0, (size as usize + 7) & !7);
                    }
                    return memory;
                }
                node = (*node).mln_Succ;
            }
            let puddle = (*pool).puddle;
            let header = alloc_sized(puddle.saturating_add(PUDDLE_HEADER), flags).cast::<t::MemHeader>();
            if header.is_null() {
                return null_mut();
            }
            exec::AddHead(exec, list, header.cast());
            let chunk = ((header as usize + PUDDLE_HEADER as usize) & !7) as *mut t::MemChunk;
            chunk.write(t::MemChunk { mc_Next: null_mut(), mc_Bytes: puddle });
            (*header).mh_Node.ln_Type = t::NT_MEMORY as u8;
            (*header).mh_Node.ln_Pri = 10;
            (*header).mh_Node.ln_Name = c"Pool".as_ptr().cast_mut();
            (*header).mh_Attributes = flags as u16;
            (*header).mh_First = chunk;
            (*header).mh_Lower = chunk.cast();
            (*header).mh_Upper = chunk.cast::<u8>().add(puddle as usize).cast();
            (*header).mh_Free = puddle;
        }
    }
}

unsafe extern "C" fn lib_free_pooled(pool: t::APTR, memory: t::APTR, size: t::ULONG) {
    let exec = exec_base();
    if exec_pools() {
        return unsafe { exec::FreePooled(exec, pool, memory, size) };
    }
    let pool = pool.cast::<Pool>();
    if pool.is_null() || memory.is_null() {
        return;
    }
    unsafe {
        if size >= (*pool).thresh {
            let large = memory.cast::<Large>().sub(1);
            exec::Remove(exec, large.cast());
            return free_sized(large.cast());
        }
        let mut node = (*pool).list.mlh_Head;
        let header = loop {
            if (*node).mln_Succ.is_null() || (*node.cast::<Large>()).zero == 0 {
                return exec::Alert(exec, t::AN_BadFreeAddr);
            }
            let header = node.cast::<t::MemHeader>();
            if memory >= (*header).mh_Lower && memory < (*header).mh_Upper {
                break header;
            }
            node = (*node).mln_Succ;
        };
        exec::Deallocate(exec, header, memory, size);
        // As in amiga.lib, the puddle moves one place toward the head; the
        // list header is the node whose predecessor is NULL.
        let before = (*(*node).mln_Pred).mln_Pred;
        if !before.is_null() {
            exec::Remove(exec, node.cast());
            let after = if (*before).mln_Pred.is_null() { null_mut() } else { before.cast() };
            exec::Insert(exec, (&raw mut (*pool).list).cast(), node.cast(), after);
        }
        if (*header).mh_Free == ((*header).mh_Upper as u32).wrapping_sub((*header).mh_Lower as u32) {
            exec::Remove(exec, node.cast());
            free_sized(node.cast());
        }
    }
}

extern "C" fn fast_rand(seed: t::ULONG) -> t::ULONG {
    let (next, carry) = seed.overflowing_add(seed);
    if carry || next == 0 { next ^ 0x1D87_2B41 } else { next }
}

unsafe extern "C" fn range_rand(max: t::ULONG) -> t::UWORD {
    let max = max as u16;
    unsafe {
        let mut seed = RANGE_SEED;
        // One step per bit of max - 1, at least one.
        let mut bits = max.wrapping_sub(1);
        loop {
            seed = fast_rand(seed);
            bits >>= 1;
            if bits == 0 {
                break;
            }
        }
        RANGE_SEED = seed;
        if max == 0 { seed as u16 } else { ((u32::from(seed as u16) * u32::from(max)) >> 16) as u16 }
    }
}

unsafe extern "C" fn wait_beam(position: t::LONG) {
    let graphics = open(c"graphics.library");
    if graphics.is_null() {
        return;
    }
    // SAFETY: graphics.library is open.
    while unsafe { crate::graphics::VBeamPos(graphics.cast()) } < position {}
    close(graphics);
}

unsafe extern "C" fn time_delay(unit: t::LONG, secs: t::ULONG, micro: t::ULONG) -> t::LONG {
    let exec = exec_base();
    unsafe {
        let signal = exec::AllocSignal(exec, -1);
        if signal < 0 {
            return -1;
        }
        let mut port: t::MsgPort = core::mem::zeroed();
        port.mp_Node.ln_Type = t::NT_MSGPORT as u8;
        port.mp_SigBit = signal as u8;
        port.mp_SigTask = exec::FindTask(exec, null()).cast();
        new_list(&raw mut port.mp_MsgList);
        let mut request: t::timerequest = core::mem::zeroed();
        let request = &raw mut request;
        let io = &raw mut (*request).tr_node;
        let result = if exec::OpenDevice(exec, c"timer.device".as_ptr().cast(), unit as u32, io, 0) == 0 {
            (*io).io_Message.mn_ReplyPort = &raw mut port;
            (*io).io_Command = t::TR_ADDREQUEST as u16;
            (*request).tr_time = t::timeval { tv_secs: secs, tv_micro: micro };
            exec::DoIO(exec, io);
            exec::CloseDevice(exec, io);
            0
        } else {
            -1
        };
        exec::FreeSignal(exec, signal);
        result
    }
}

unsafe extern "C" fn afp(text: t::CONST_STRPTR) -> u32 {
    crate::ffp::afp(unsafe { CStr::from_ptr(text.cast()) }.to_bytes_with_nul())
}

unsafe extern "C" fn fpa(value: u32, text: t::STRPTR) -> t::LONG {
    crate::ffp::fpa(value, unsafe { &mut *text.cast() })
}

extern "C" fn dbf(exp: t::ULONG, mant: t::ULONG) -> u32 {
    crate::ffp::dbf(exp, mant)
}

unsafe extern "C" fn arnd(place: t::LONG, exp: t::LONG, text: t::STRPTR) {
    crate::ffp::arnd(place, exp, unsafe { &mut *text.cast() })
}

/// What one `ArgArrayInit` made: its copy of the CLI arguments, or its
/// Workbench icon and the icon.library it came from. Freed by the same
/// task's `ArgArrayDone`, or when the program ends (see [`crate::exit`]).
struct HeldArgArray {
    arguments: *mut t::STRPTR,
    icon: *mut t::Library,
    object: *mut t::DiskObject,
    /// The task whose `ArgArrayInit` made it; NULL until it is in [`ARG_ARRAYS`].
    task: *mut t::Task,
    /// Whether it is that task's latest, which its `ArgArrayDone` frees.
    latest: bool,
    next: *mut HeldArgArray,
}

impl Drop for HeldArgArray {
    fn drop(&mut self) {
        // SAFETY: the list changes only under Forbid; each array is NULL or
        // this value's own, freed once here; FreeVec accepts NULL.
        unsafe {
            if !self.task.is_null() {
                let exec = exec_base();
                exec::Forbid(exec);
                let mut link = &raw mut ARG_ARRAYS;
                while !(*link).is_null() {
                    if *link == self as *mut HeldArgArray {
                        *link = self.next;
                        break;
                    }
                    link = &raw mut (**link).next;
                }
                exec::Permit(exec);
            }
            exec::FreeVec(exec_base(), self.arguments.cast());
            if !self.object.is_null() {
                crate::icon::FreeDiskObject(self.icon, self.object);
                close(self.icon);
            }
        }
    }
}

/// Every array `ArgArrayInit` made that is not yet freed, each in its
/// tracked node. A task's `ArgArrayDone` frees its own latest, so one task's
/// call never frees what another task reads. Each array takes itself off
/// when it is freed, also when the program ends, so the list never names
/// freed memory: a pure program run again from the same segments starts
/// with what its last run left here. Changed only under Forbid.
static mut ARG_ARRAYS: *mut HeldArgArray = null_mut();

/// Lists what an `ArgArrayInit` made as the calling task's latest. False,
/// with it freed, when there is no memory to list it.
fn keep_arg_array(state: HeldArgArray) -> bool {
    let Ok(held) = crate::exit::Tracked::new(state) else { return false };
    // An earlier call's array may still be read: what made it stays listed
    // and is freed when the program ends, as amiga.lib leaves it to then.
    let held = held.into_listed().as_ptr();
    let exec = exec_base();
    // SAFETY: the list changes only under Forbid, which nothing here breaks;
    // every array in it is live, as it takes itself off when freed.
    unsafe {
        exec::Forbid(exec);
        let task = exec::FindTask(exec, null());
        let mut array = ARG_ARRAYS;
        while !array.is_null() {
            if (*array).task == task {
                (*array).latest = false;
            }
            array = (*array).next;
        }
        (*held).task = task;
        (*held).latest = true;
        (*held).next = ARG_ARRAYS;
        ARG_ARRAYS = held;
        exec::Permit(exec);
    }
    true
}

unsafe extern "C" fn arg_array_init(argc: t::LONG, argv: *mut t::CONST_STRPTR) -> *mut t::STRPTR {
    unsafe {
        if argc == 0 {
            // From Workbench argv is the WBStartup message.
            let icon = open(c"icon.library");
            if icon.is_null() {
                return null_mut();
            }
            let object = crate::icon::GetDiskObject(icon, (*(*argv.cast::<t::WBStartup>()).sm_ArgList).wa_Name);
            if object.is_null() {
                close(icon);
                return null_mut();
            }
            if !keep_arg_array(HeldArgArray { arguments: null_mut(), icon, object, task: null_mut(), latest: false, next: null_mut() }) {
                return null_mut();
            }
            return (*object).do_ToolTypes;
        }
        if argc == 1 {
            return null_mut();
        }
        let array = exec::AllocVec(exec_base(), (argc as u32).wrapping_mul(4), t::MEMF_CLEAR).cast::<t::STRPTR>();
        if array.is_null() {
            return null_mut();
        }
        array.copy_from_nonoverlapping(argv.add(1).cast(), argc as usize - 1);
        let state = HeldArgArray { arguments: array, icon: null_mut(), object: null_mut(), task: null_mut(), latest: false, next: null_mut() };
        if keep_arg_array(state) { array } else { null_mut() }
    }
}

unsafe extern "C" fn arg_array_done() {
    let exec = exec_base();
    // SAFETY: the list changes only under Forbid. The calling task's latest
    // stops being the latest there, so nothing else takes it; it is freed
    // after Permit, as freeing a DiskObject may wait.
    let latest = unsafe {
        exec::Forbid(exec);
        let task = exec::FindTask(exec, null());
        let mut array = ARG_ARRAYS;
        while !array.is_null() && !((*array).task == task && (*array).latest) {
            array = (*array).next;
        }
        if !array.is_null() {
            (*array).latest = false;
        }
        exec::Permit(exec);
        array
    };
    if let Some(latest) = core::ptr::NonNull::new(latest) {
        // SAFETY: the array came from `into_listed`, is live while it is in
        // the list, and only this call owns it again.
        drop(unsafe { crate::exit::Tracked::from_listed(latest) });
    }
}

/// `FindToolType`, NULL for a NULL array.
unsafe fn tool_type(types: *mut t::CONST_STRPTR, entry: t::CONST_STRPTR) -> *mut u8 {
    let icon = if types.is_null() { null_mut() } else { open(c"icon.library") };
    if icon.is_null() {
        return null_mut();
    }
    let value = unsafe { crate::icon::FindToolType(icon, types, entry) };
    close(icon);
    value
}

unsafe extern "C" fn arg_string(types: *mut t::CONST_STRPTR, entry: t::CONST_STRPTR, default: t::CONST_STRPTR) -> t::STRPTR {
    let value = unsafe { tool_type(types, entry) };
    if value.is_null() { default.cast_mut() } else { value }
}

unsafe extern "C" fn arg_int(types: *mut t::CONST_STRPTR, entry: t::CONST_STRPTR, default: t::LONG) -> t::LONG {
    let mut number = default;
    let value = unsafe { tool_type(types, entry) };
    let dos = if value.is_null() { null_mut() } else { open(c"dos.library") };
    if !dos.is_null() {
        // SAFETY: dos.library is open and the value a C string.
        unsafe { crate::dos::StrToLong(dos.cast(), value, &mut number) };
        close(dos);
    }
    number
}

unsafe extern "C" fn hot_key(description: t::CONST_STRPTR, port: *mut t::MsgPort, id: t::LONG) -> *mut t::CxObj {
    let commodities = open(c"commodities.library");
    if commodities.is_null() {
        return null_mut();
    }
    unsafe {
        let mut filter = cx::CreateCxObj(commodities, t::CX_FILTER, description as t::LONG, 0);
        if !filter.is_null() {
            cx::AttachCxObj(commodities, filter, cx::CreateCxObj(commodities, t::CX_SEND, port as t::LONG, id));
            cx::AttachCxObj(commodities, filter, cx::CreateCxObj(commodities, t::CX_TRANSLATE, 0, 0));
            if cx::CxObjError(commodities, filter) != 0 {
                cx::DeleteCxObjAll(commodities, filter);
                filter = null_mut();
            }
        }
        close(commodities);
        filter
    }
}

unsafe extern "C" fn invert_string(text: t::CONST_STRPTR, km: *const t::KeyMap) -> *mut t::InputEvent {
    if text.is_null() || unsafe { *text } == 0 {
        return null_mut();
    }
    let commodities = open(c"commodities.library");
    if commodities.is_null() {
        return null_mut();
    }
    let events = unsafe { invert(commodities, CStr::from_ptr(text.cast()).to_bytes(), km) };
    close(commodities);
    events
}

/// The events of `InvertString`, last character first; characters the key
/// map cannot type are left out, as in amiga.lib.
unsafe fn invert(commodities: *mut t::Library, text: &[u8], km: *const t::KeyMap) -> *mut t::InputEvent {
    let exec = exec_base();
    let (mut first, mut event, mut at) = (null_mut::<t::InputEvent>(), null_mut::<t::InputEvent>(), 0);
    let failed = 'fail: {
        while at < text.len() {
            unsafe {
                if event.is_null() {
                    event = exec::AllocMem(exec, size_of::<t::InputEvent>() as u32, t::MEMF_CLEAR).cast();
                    if event.is_null() {
                        break 'fail true;
                    }
                }
                let ansi = match (text[at], text.get(at + 1)) {
                    (b'<', Some(_)) => {
                        // A description runs to '>' or to the end of the string.
                        let rest = &text[at + 1..];
                        let length = rest.iter().position(|&byte| byte == b'>').unwrap_or(rest.len());
                        at += length + 2;
                        if length == 0 {
                            continue;
                        }
                        let mut ix: t::IX = core::mem::zeroed();
                        if !parse_ix(commodities, &rest[..length], &mut ix) {
                            break 'fail true;
                        }
                        (*event).ie_Class = ix.ix_Class;
                        (*event).ie_Code = ix.ix_Code;
                        (*event).ie_Qualifier = ix.ix_Qualifier;
                        (*event).ie_NextEvent = first;
                        (first, event) = (event, null_mut());
                        continue;
                    }
                    (b'\\', Some(&escaped)) => {
                        at += 2;
                        match escaped {
                            b'n' | b'r' => b'\r',
                            b't' => b'\t',
                            b'0' => 0,
                            b'\\' => b'\\',
                            _ => break 'fail true,
                        }
                    }
                    (byte, _) => {
                        at += 1;
                        byte
                    }
                };
                if cx::InvertKeyMap(commodities, ansi.into(), event, km) != 0 {
                    (*event).ie_NextEvent = first;
                    (first, event) = (event, null_mut());
                } else {
                    // Cleared again for the next character, as InvertKeyMap needs before V40.
                    event.write_bytes(0, 1);
                }
            }
        }
        false
    };
    unsafe {
        if !event.is_null() {
            exec::FreeMem(exec, event.cast(), size_of::<t::InputEvent>() as u32);
        }
        if failed {
            free_ievents(first);
            return null_mut();
        }
    }
    first
}

/// `ParseIX` of a description without its NUL.
unsafe fn parse_ix(commodities: *mut t::Library, description: &[u8], ix: *mut t::IX) -> bool {
    let exec = exec_base();
    let size = description.len() as u32 + 1;
    unsafe {
        let copy = exec::AllocMem(exec, size, t::MEMF_CLEAR).cast::<u8>();
        if copy.is_null() {
            return false;
        }
        copy.copy_from_nonoverlapping(description.as_ptr(), description.len());
        let parsed = cx::ParseIX(commodities, copy, ix) == 0;
        exec::FreeMem(exec, copy.cast(), size);
        parsed
    }
}

unsafe extern "C" fn free_ievents(mut events: *mut t::InputEvent) {
    while !events.is_null() {
        unsafe {
            let next = (*events).ie_NextEvent;
            exec::FreeMem(exec_base(), events.cast(), size_of::<t::InputEvent>() as u32);
            events = next;
        }
    }
}

unsafe extern "C" fn check_rexx_msg(message: *const t::RexxMsg) -> t::BOOL {
    let rexx = open(c"rexxsyslib.library");
    if rexx.is_null() {
        return 0;
    }
    let valid = unsafe {
        if (*message).rm_LibBase == rexx.cast() && !(*message).rm_TaskBlock.is_null() {
            crate::rexxsyslib::IsRexxMsg(rexx.cast(), message)
        } else {
            0
        }
    };
    close(rexx);
    valid
}

unsafe extern "C" fn a_crypt(buffer: t::STRPTR, password: t::CONST_STRPTR, user: t::CONST_STRPTR) -> t::STRPTR {
    // Each name gives its bytes, then the indexes of the bytes it lacks.
    let next = |text: &mut t::CONST_STRPTR, index: u32| unsafe {
        let byte = **text;
        if byte == 0 {
            index
        } else {
            *text = text.add(1);
            u32::from(byte)
        }
    };
    let (mut password, mut user) = (password, user);
    let mut code = [0u32; 12];
    for (index, code) in (0..).zip(&mut code) {
        *code = next(&mut password, index) + next(&mut user, index) + u32::from(b'A');
    }
    for index in 0..12 {
        for other in (0..12).rev() {
            code[index] = (code[index] + code[other]) % 53;
        }
        unsafe { *buffer.add(index) = code[index] as u8 + b'A' };
    }
    unsafe { *buffer.add(11) = 0 };
    buffer
}

unsafe extern "C" fn k_get_num() -> t::LONG {
    use crate::debug::{KGetChar, KPutChar};
    'start: loop {
        let (mut value, mut count, mut negative) = (0u32, 0u16, false);
        let mut ch = unsafe { KGetChar() };
        if ch as u8 == b'-' {
            unsafe { KPutChar(ch) };
            (count, negative) = (1, true);
            ch = unsafe { KGetChar() };
        }
        loop {
            match ch as u8 {
                // Backspace: when it takes the last character, all starts anew.
                8 => {
                    if count == 0 {
                        continue 'start;
                    }
                    unsafe {
                        KPutChar(8);
                        KPutChar(b' '.into());
                        KPutChar(8);
                    }
                    count -= 1;
                    if count == 0 {
                        continue 'start;
                    }
                    value /= 10;
                }
                // A digit that would overflow is ignored, as in debug.lib.
                digit @ b'0'..=b'9' => {
                    let next = (value as i32).checked_mul(4).and_then(|times4| times4.checked_add(value as i32));
                    if let Some(next) = next.and_then(|times5| (times5.wrapping_mul(2) as u32).checked_add((digit - b'0').into())) {
                        value = next;
                        unsafe { KPutChar(ch) };
                        count += 1;
                    }
                }
                b'\r' => return if negative { (value as i32).wrapping_neg() } else { value as i32 },
                _ => {}
            }
            ch = unsafe { KGetChar() };
        }
    }
}

unsafe extern "C" fn k_cmp_str(a: t::CONST_STRPTR, b: t::CONST_STRPTR) -> t::LONG {
    let mut index = 0;
    loop {
        let (x, y) = unsafe { (*a.add(index), *b.add(index)) };
        let place = index as t::LONG + 1;
        if x == 0 {
            return if y == 0 { 0 } else { -place };
        }
        if x != y {
            return place;
        }
        index += 1;
    }
}

const CIAB_PRA: *mut u8 = 0xBF_D000 as *mut u8;
const CIAA_PRB: *mut u8 = 0xBF_E101 as *mut u8;
const CIAA_DDRB: *mut u8 = 0xBF_E301 as *mut u8;

/// Sends a byte to the parallel port when BUSY (CIAB PRA bit 0) is clear,
/// as ddebug.lib does, also waiting for ever when nothing takes it.
fn parallel(byte: u8) {
    // SAFETY: the CIA registers are always there; ddebug.lib bangs them too.
    unsafe {
        CIAB_PRA.read_volatile();
        CIAB_PRA.read_volatile();
        while CIAB_PRA.read_volatile() & 1 != 0 {}
        CIAA_DDRB.write_volatile(0xFF);
        CIAA_PRB.write_volatile(byte);
        CIAB_PRA.read_volatile();
        CIAB_PRA.read_volatile();
    }
}

extern "C" fn d_put_char(ch: t::LONG) {
    if ch as u8 == b'\n' {
        parallel(b'\r');
        // SAFETY: as in `parallel`.
        unsafe { CIAB_PRA.read_volatile() };
    }
    parallel(ch as u8);
}

unsafe extern "C" fn d_put_str(text: t::CONST_STRPTR) {
    unsafe { CStr::from_ptr(text.cast()) }.to_bytes().iter().for_each(|&byte| d_put_char(byte.into()));
}
