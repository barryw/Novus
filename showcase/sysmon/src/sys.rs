//! Reading the system: Exec's lists, the DOS list, the hardware.
//!
//! This is one of the program's two modules with `unsafe` code (the other
//! is `ui`). `amiga-sys` has no vector that walks a system list, so the
//! structures are read directly. Every list is read while the lock its
//! owner prescribes is held, into records of fixed size prepared before
//! the lock is taken: nothing is allocated and nothing can wait while task
//! switching is forbidden. The records become the `model` types after it
//! is permitted again.

use crate::fmt::{Grouping, latin1};
use crate::model::{
    self, AssignKind, Board, DisplayMode, DosEntry, Hardware, LibInfo, MemRegion, MemTotals, Page, PageData, PortInfo,
    ResourceInfo, SemInfo, TaskInfo, Usage,
};
use amiga_sys::dos::{Access, DateFormat};
use amiga_sys::exec::Forbidden;
use amiga_sys::types as t;
use amiga_sys::{Battclock, Dos, Exec, Expansion, Graphics, Locale, OpenError, Timer, Utility, exec};
use std::ffi::{CStr, CString, c_char};

// The values `model` decodes are the NDK's.
const _: () = assert!(
    model::TS_RUN as u32 == t::TS_RUN
        && model::TS_READY as u32 == t::TS_READY
        && model::TS_WAIT as u32 == t::TS_WAIT
        && model::MEMF_CHIP as u32 == t::MEMF_CHIP
        && model::MEMF_FAST as u32 == t::MEMF_FAST
        && t::AFF_68010 == 0x01
        && t::AFF_68020 == 0x02
        && t::AFF_68030 == 0x04
        && t::AFF_68040 == 0x08
        && t::AFF_68881 == 0x10
        && t::AFF_68882 == 0x20
        && t::AFF_FPU40 == 0x40
        && t::AFF_68060 == 0x80
        && t::GFXF_HR_AGNUS == 0x01
        && t::GFXF_HR_DENISE == 0x02
        && t::GFXF_AA_ALICE | t::GFXF_AA_LISA == 0x0C
        && model::DIPF_IS_LACE == t::DIPF_IS_LACE
        && model::DIPF_IS_DUALPF == t::DIPF_IS_DUALPF
        && model::DIPF_IS_HAM == t::DIPF_IS_HAM
        && model::DIPF_IS_PAL == t::DIPF_IS_PAL
        && model::DIPF_IS_EXTRAHALFBRITE == t::DIPF_IS_EXTRAHALFBRITE
        && t::PF_ACTION == 3
        && t::ID_VALIDATED == 82
);

/// The most entries read from one list.
// ponytail: fixed capacity, so that nothing is allocated under Forbid; a
// list longer than this is cut short. Raise it if systems outgrow it.
const CAPACITY: usize = 256;

/// A name copied out of a system structure: at most 47 bytes of it.
#[derive(Clone, Copy)]
struct Name {
    bytes: [u8; 47],
    len: u8,
}

impl Name {
    const EMPTY: Name = Name { bytes: [0; 47], len: 0 };

    /// # Safety
    /// `text` must be NULL or point to a NUL-terminated string that stays
    /// readable during the call.
    unsafe fn from_c(text: *const c_char) -> Name {
        let mut name = Name::EMPTY;
        if text.is_null() {
            return name;
        }
        let text = text.cast::<u8>();
        while (name.len as usize) < name.bytes.len() {
            // SAFETY: every byte up to the terminator is readable, and the loop stops there.
            let byte = unsafe { text.add(name.len as usize).read() };
            if byte == 0 {
                break;
            }
            name.bytes[name.len as usize] = byte;
            name.len += 1;
        }
        name
    }

    /// # Safety
    /// `text` must be zero or a BSTR, a length byte and that many
    /// characters, that stays readable during the call.
    unsafe fn from_bstr(text: t::BSTR) -> Name {
        let mut name = Name::EMPTY;
        if !text.is_null() {
            // SAFETY: the length byte and the characters it counts are readable.
            unsafe {
                name.len = text.to_ptr().read().min(name.bytes.len() as u8);
                text.to_ptr().add(1).copy_to_nonoverlapping(name.bytes.as_mut_ptr(), name.len as usize);
            }
        }
        name
    }

    fn as_bytes(&self) -> &[u8] {
        &self.bytes[..self.len as usize]
    }

    fn text(&self) -> String {
        latin1(self.as_bytes())
    }

    fn or(&self, fallback: &str) -> String {
        if self.len == 0 { fallback.to_string() } else { self.text() }
    }
}

/// Calls `visit` with every node of an Exec list, first to last.
///
/// # Safety
/// `list` must be an initialised list that nothing changes during the call.
unsafe fn for_each_node(list: *const t::List, mut visit: impl FnMut(*mut t::Node)) {
    // SAFETY: a node with a successor is a real node; the one without is the list's tail.
    unsafe {
        let mut node = (*list).lh_Head;
        while !(*node).ln_Succ.is_null() {
            visit(node);
            node = (*node).ln_Succ;
        }
    }
}

/// The tasks the system had at one moment, by address.
struct TaskSet {
    tasks: [*mut t::Task; CAPACITY],
    count: usize,
    /// The task that made the set.
    current: *mut t::Task,
}

impl TaskSet {
    const EMPTY: TaskSet = TaskSet { tasks: [core::ptr::null_mut(); CAPACITY], count: 0, current: core::ptr::null_mut() };

    fn push(&mut self, task: *mut t::Task) {
        if self.count < CAPACITY {
            self.tasks[self.count] = task;
            self.count += 1;
        }
    }

    fn as_slice(&self) -> &[*mut t::Task] {
        &self.tasks[..self.count]
    }

    /// The name of `task` if it is one of the set, which a pointer left in
    /// a port or semaphore by a task that has ended is not.
    fn name_of(&self, task: *mut t::Task) -> Name {
        if !self.as_slice().contains(&task) {
            return Name::EMPTY;
        }
        // SAFETY: the set was made under the Forbid that still holds, so the task exists; its name is a C string.
        unsafe { Name::from_c((*task).tc_Node.ln_Name) }
    }
}

struct RawTask {
    task: t::Task,
    name: Name,
    command: Name,
    cli: Option<i32>,
    current: bool,
}

struct RawDos {
    kind: i32,
    name: Name,
    started: bool,
    created: t::DateStamp,
    target: Name,
    more: u32,
}

/// While this lives, AmigaDOS puts up no "Please insert volume" requester
/// for this process: a call that would need one fails instead.
struct NoRequesters {
    process: *mut t::Process,
    saved: t::APTR,
}

impl NoRequesters {
    fn new(exec: &Exec) -> Option<NoRequesters> {
        if !amiga_sys::in_process() {
            return None;
        }
        let process = exec.FindTask(None)?.as_ptr().cast::<t::Process>();
        // SAFETY: the calling task is a process, so its Task starts a Process; `pr_WindowPtr` is
        // the process's own to set, and -1 means "no requesters" (dos/dosextens.h).
        let saved = unsafe { core::mem::replace(&mut (*process).pr_WindowPtr, usize::MAX as t::APTR) };
        Some(NoRequesters { process, saved })
    }
}

impl Drop for NoRequesters {
    fn drop(&mut self) {
        // SAFETY: as in `new`; the guard is not sent to another task.
        unsafe { (*self.process).pr_WindowPtr = self.saved };
    }
}

/// The time since power on and the system's clock.
pub struct Clock {
    pub uptime: u64,
    pub now: t::timeval,
}

/// The libraries every mode of the program needs, and those it can do
/// without.
pub struct System {
    pub exec: Exec,
    pub dos: Dos,
    pub gfx: Graphics,
    pub timer: Timer,
    utility: Utility,
    expansion: Option<Expansion>,
    battclock: Option<Battclock>,
    pub grouping: Grouping,
}

impl System {
    pub fn open() -> Result<System, OpenError> {
        Ok(System {
            exec: Exec::open(37)?,
            dos: Dos::open(37)?,
            gfx: Graphics::open(37)?,
            timer: Timer::open()?,
            utility: Utility::open(37)?,
            expansion: Expansion::open(37).ok(),
            battclock: Battclock::open().ok(),
            grouping: locale_grouping(),
        })
    }

    /// Whether numbers are grouped as `locale.library` says.
    pub fn localized(&self) -> bool {
        !self.grouping.separator.is_empty()
    }

    // ---- Exec lists ----

    /// The address of every task, taken with interrupts disabled:
    /// interrupts move tasks between the two lists.
    fn task_set(&self, _held: &Forbidden<'_>) -> TaskSet {
        let mut set = TaskSet::EMPTY;
        let base = self.exec.as_raw();
        // SAFETY: interrupts are off only while at most CAPACITY pointers are copied
        // into an array on the stack, well inside the time `Disable` allows, and the
        // guard is dropped right after.
        let disabled = unsafe { self.exec.Disable() };
        // SAFETY: ExecBase is valid; with interrupts disabled nothing changes its task
        // lists, whose nodes are Tasks. The current task is on neither list.
        unsafe {
            for list in [&raw const (*base).TaskReady, &raw const (*base).TaskWait] {
                for_each_node(list, |node| set.push(node.cast()));
            }
            set.current = (*base).ThisTask;
            set.push(set.current);
        }
        drop(disabled);
        set
    }

    /// Reads one of ExecBase's lists with task switching forbidden, which
    /// is what protects them. `read` gets each node and, when `tasks` asks
    /// for it, the set of tasks that exist at that moment; it must not
    /// allocate or wait.
    fn snapshot<R>(
        &self,
        tasks: bool,
        list: impl FnOnce(exec::Base) -> *const t::List,
        mut read: impl FnMut(*mut t::Node, &TaskSet) -> R,
    ) -> Vec<R> {
        let mut records = Vec::with_capacity(CAPACITY);
        let forbidden = self.exec.Forbid();
        let set = if tasks { self.task_set(&forbidden) } else { TaskSet::EMPTY };
        // SAFETY: `list` names a list of ExecBase that only changes under Forbid, which is held.
        unsafe {
            for_each_node(list(self.exec.as_raw()), |node| {
                if records.len() < CAPACITY {
                    records.push(read(node, &set));
                }
            });
        }
        drop(forbidden);
        records
    }

    /// Every task, as one consistent picture.
    pub fn tasks(&self) -> Vec<TaskInfo> {
        let mut raw: Vec<RawTask> = Vec::with_capacity(CAPACITY);
        let forbidden = self.exec.Forbid();
        let set = self.task_set(&forbidden);
        for &task in set.as_slice() {
            // SAFETY: no task can end while switching is forbidden, so each address is a Task.
            raw.push(unsafe { read_task(task, task == set.current) });
        }
        drop(forbidden);

        // A local variable is as near to this task's stack pointer as safe code gets;
        // `tc_SPReg` is only stored when a task is switched out.
        let marker = 0u8;
        let here = core::ptr::from_ref(&marker) as u32;
        let mut tasks: Vec<TaskInfo> = raw
            .iter()
            .map(|raw| {
                let (lower, upper) = (raw.task.tc_SPLower as u32, raw.task.tc_SPUpper as u32);
                let pointer = if raw.current { here } else { raw.task.tc_SPReg as u32 };
                TaskInfo {
                    name: raw.name.or("(no name)"),
                    command: raw.command.text(),
                    process: raw.task.tc_Node.ln_Type as u32 == t::NT_PROCESS,
                    cli: raw.cli,
                    priority: raw.task.tc_Node.ln_Pri,
                    state: raw.task.tc_State,
                    stack_size: upper.saturating_sub(lower),
                    stack_free: (lower..=upper).contains(&pointer).then(|| pointer - lower),
                    sig_alloc: raw.task.tc_SigAlloc,
                    sig_wait: raw.task.tc_SigWait,
                    sig_recvd: raw.task.tc_SigRecvd,
                }
            })
            .collect();
        model::sort_tasks(&mut tasks);
        tasks
    }

    pub fn memory(&self) -> (Vec<MemRegion>, MemTotals) {
        let raw = self.snapshot(
            false,
            // SAFETY: the address of a field of ExecBase is taken, nothing is read.
            |base| unsafe { &raw const (*base).MemList },
            |node, _| {
                // SAFETY: the nodes of MemList are MemHeaders, each with a chain of free chunks
                // ended by NULL that only changes under Forbid.
                unsafe {
                    let header = node.cast::<t::MemHeader>().read();
                    let mut largest = 0;
                    let mut chunk = header.mh_First;
                    while !chunk.is_null() {
                        largest = (*chunk).mc_Bytes.max(largest);
                        chunk = (*chunk).mc_Next;
                    }
                    (header, Name::from_c(header.mh_Node.ln_Name), largest)
                }
            },
        );
        let regions = raw
            .iter()
            .map(|(header, name, largest)| MemRegion {
                name: name.or("(no name)"),
                attributes: header.mh_Attributes,
                priority: header.mh_Node.ln_Pri,
                lower: header.mh_Lower as u32,
                upper: header.mh_Upper as u32,
                free: header.mh_Free,
                largest: *largest,
            })
            .collect();
        (regions, self.mem_totals())
    }

    pub fn mem_totals(&self) -> MemTotals {
        let avail = |flags| self.exec.AvailMem(flags);
        MemTotals {
            chip_free: avail(t::MEMF_CHIP),
            chip_total: avail(t::MEMF_CHIP | t::MEMF_TOTAL),
            chip_largest: avail(t::MEMF_CHIP | t::MEMF_LARGEST),
            fast_free: avail(t::MEMF_FAST),
            fast_total: avail(t::MEMF_FAST | t::MEMF_TOTAL),
            fast_largest: avail(t::MEMF_FAST | t::MEMF_LARGEST),
        }
    }

    fn libraries(&self, list: impl FnOnce(exec::Base) -> *const t::List) -> Vec<LibInfo> {
        // SAFETY: the nodes of LibList and DeviceList are Library structures with C string names.
        let raw = self.snapshot(false, list, |node, _| unsafe {
            let library = node.cast::<t::Library>().read();
            (library, Name::from_c(library.lib_Node.ln_Name), node as u32)
        });
        raw.iter()
            .map(|(library, name, base)| LibInfo {
                name: name.or("(no name)"),
                version: library.lib_Version,
                revision: library.lib_Revision,
                open_count: library.lib_OpenCnt,
                priority: library.lib_Node.ln_Pri,
                base: *base,
            })
            .collect()
    }

    fn resources(&self) -> Vec<ResourceInfo> {
        let raw = self.snapshot(
            false,
            // SAFETY: the address of a field of ExecBase is taken, nothing is read.
            |base| unsafe { &raw const (*base).ResourceList },
            // SAFETY: a resource is at least a Node with a C string name; no more of it is read.
            |node, _| unsafe { (Name::from_c((*node).ln_Name), (*node).ln_Pri, node as u32) },
        );
        raw.iter().map(|(name, priority, base)| ResourceInfo { name: name.or("(no name)"), priority: *priority, base: *base }).collect()
    }

    fn ports(&self) -> Vec<PortInfo> {
        let raw = self.snapshot(
            true,
            // SAFETY: the address of a field of ExecBase is taken, nothing is read.
            |base| unsafe { &raw const (*base).PortList },
            |node, tasks| {
                // SAFETY: the nodes of PortList are MsgPorts with C string names.
                let (port, name) = unsafe { (node.cast::<t::MsgPort>().read(), Name::from_c((*node).ln_Name)) };
                let signals = port.mp_Flags as u32 & t::PF_ACTION == t::PA_SIGNAL;
                (port, name, if signals { tasks.name_of(port.mp_SigTask.cast()) } else { Name::EMPTY })
            },
        );
        raw.iter()
            .map(|(port, name, task)| PortInfo {
                name: name.or("(no name)"),
                priority: port.mp_Node.ln_Pri,
                action: port.mp_Flags & t::PF_ACTION as u8,
                sig_bit: port.mp_SigBit,
                task: task.text(),
            })
            .collect()
    }

    fn semaphores(&self) -> Vec<SemInfo> {
        let raw = self.snapshot(
            true,
            // SAFETY: the address of a field of ExecBase is taken, nothing is read.
            |base| unsafe { &raw const (*base).SemaphoreList },
            |node, tasks| {
                // SAFETY: the nodes of SemaphoreList are SignalSemaphores with C string names.
                let (semaphore, name) = unsafe { (node.cast::<t::SignalSemaphore>().read(), Name::from_c((*node).ln_Name)) };
                (semaphore, name, tasks.name_of(semaphore.ss_Owner))
            },
        );
        raw.iter()
            .map(|(semaphore, name, owner)| SemInfo {
                name: name.or("(no name)"),
                priority: semaphore.ss_Link.ln_Pri,
                nest: semaphore.ss_NestCount,
                queue: semaphore.ss_QueueCount,
                owner: owner.text(),
            })
            .collect()
    }

    // ---- The DOS list ----

    /// Volumes, assigns and devices. The list is copied while it is locked;
    /// the volumes are asked for their sizes after it is unlocked, since a
    /// handler must not be waited for under the lock.
    fn dos_entries(&self) -> Vec<DosEntry> {
        const KINDS: u32 = t::LDF_VOLUMES | t::LDF_ASSIGNS | t::LDF_DEVICES;
        let mut raw: Vec<RawDos> = Vec::with_capacity(CAPACITY);
        // SAFETY: the list is locked for reading for all three kinds and unlocked with the same
        // flags; entries are reached only through NextDosEntry, with kinds that are locked, and
        // none is used after the unlock. Nothing between allocates or waits (the lock may be
        // a Forbid). A NULL result of LockDosList ends the loop at once.
        unsafe {
            let mut entry = self.dos.LockDosList(KINDS | t::LDF_READ);
            while let Some(current) = entry.and_then(|entry| self.dos.NextDosEntry(entry, KINDS)) {
                if raw.len() < CAPACITY {
                    raw.push(read_dos_entry(current.as_ptr()));
                }
                entry = Some(current);
            }
            self.dos.UnLockDosList(KINDS | t::LDF_READ);
        }

        let _quiet = NoRequesters::new(&self.exec);
        raw.iter()
            .filter_map(|raw| {
                let name = raw.name.text();
                let path = CString::new([raw.name.as_bytes(), b":"].concat()).ok();
                let lock = || self.dos.Lock(path.as_deref()?, Access::Read).ok();
                Some(match raw.kind as u32 {
                    t::DLT_VOLUME => DosEntry::Volume {
                        name,
                        created: self.date(&raw.created, false),
                        // A volume without a handler is not in any drive: asking would only fail.
                        usage: raw.started.then(lock).flatten().and_then(|lock| self.dos.Info(&lock).ok()).map(|info| Usage {
                            blocks: info.id_NumBlocks.max(0) as u32,
                            used: info.id_NumBlocksUsed.max(0) as u32,
                            block_size: info.id_BytesPerBlock.max(0) as u32,
                            state: info.id_DiskState,
                            disk_type: info.id_DiskType as u32,
                        }),
                    },
                    t::DLT_DIRECTORY => {
                        let mut buffer = [0u8; 256];
                        let target = lock().and_then(|lock| self.dos.NameFromLock(&lock, &mut buffer).ok().map(|path| latin1(path.to_bytes())));
                        DosEntry::Assign { name, kind: AssignKind::Locked, target: target.unwrap_or_else(|| "(not available)".into()), more: raw.more }
                    }
                    t::DLT_LATE => DosEntry::Assign { name, kind: AssignKind::Late, target: raw.target.text(), more: 0 },
                    t::DLT_NONBINDING => DosEntry::Assign { name, kind: AssignKind::NonBinding, target: raw.target.text(), more: 0 },
                    t::DLT_DEVICE => DosEntry::Device { name, started: raw.started },
                    _ => return None,
                })
            })
            .collect()
    }

    // ---- Hardware ----

    fn hardware(&self) -> Hardware {
        let base = self.exec.as_raw();
        // SAFETY: ExecBase is valid, and these fields are set once when the system starts.
        let (attn, vblank, power, exec_version, exec_revision) = unsafe {
            ((*base).AttnFlags, (*base).VBlankFrequency, (*base).PowerSupplyFrequency, (*base).LibNode.lib_Version, (*base).LibNode.lib_Revision)
        };
        let gfx = self.gfx.as_raw();
        // SAFETY: the handle holds graphics.library open; these fields of its base are numbers set at start.
        let (chip_rev, display_flags, gfx_version, gfx_revision) =
            unsafe { ((*gfx).ChipRevBits0, (*gfx).DisplayFlags, (*gfx).LibNode.lib_Version, (*gfx).LibNode.lib_Revision) };
        let mut eclock = t::EClockVal { ev_hi: 0, ev_lo: 0 };
        let eclock_rate = self.timer.ReadEClock(&mut eclock);
        let video = match (display_flags as u32 & t::PAL != 0, display_flags as u32 & t::NTSC != 0) {
            (true, _) => "PAL",
            (false, true) => "NTSC",
            (false, false) => "unknown",
        };
        let battery = match &self.battclock {
            None => "no battclock.resource".to_string(),
            Some(battclock) => match battclock.ReadBattClock() {
                0 => "not set".to_string(),
                seconds => {
                    let mut date = t::ClockData { sec: 0, min: 0, hour: 0, mday: 0, month: 0, year: 0, wday: 0 };
                    self.utility.Amiga2Date(seconds, &mut date);
                    format!("{:04}-{:02}-{:02} {:02}:{:02}:{:02}", date.year, date.month, date.mday, date.hour, date.min, date.sec)
                }
            },
        };
        let clock = self.clock();
        let fact = |item: &str, value: String| (item.to_string(), value);
        let facts = vec![
            fact("CPU", format!("{} (AttnFlags {attn:04X})", model::cpu_name(attn))),
            fact("FPU", model::fpu_name(attn).to_string()),
            fact("Chip set", format!("{}, {video}", model::chipset_name(chip_rev))),
            fact("exec.library", format!("{exec_version}.{exec_revision}")),
            fact("graphics.library", format!("{gfx_version}.{gfx_revision}")),
            fact("Vertical blank", format!("{vblank} Hz")),
            fact("Power supply", format!("{power} Hz")),
            fact("E clock", format!("{} Hz", self.grouping.number(eclock_rate.into()))),
            fact("Up since power on", crate::fmt::duration(clock.uptime)),
            fact("System time", self.date(&self.dos.DateStamp(), true)),
            fact("Battery clock", battery),
            fact("Number format", if self.localized() { "locale.library" } else { "plain (no locale.library)" }.to_string()),
        ];
        Hardware { facts, modes: self.display_modes(), boards: self.boards() }
    }

    /// The modes of the display database that can be shown now.
    fn display_modes(&self) -> Vec<DisplayMode> {
        let mut modes = Vec::new();
        let mut id = self.gfx.NextDisplayInfo(t::INVALID_ID as u32);
        while id != t::INVALID_ID as u32 && modes.len() < CAPACITY {
            if self.gfx.ModeNotAvailable(id) == 0
                && let Some(size) = self.gfx.GetDisplayInfoData::<t::DimensionInfo>(id)
            {
                let name = self.gfx.GetDisplayInfoData::<t::NameInfo>(id);
                modes.push(DisplayMode {
                    id,
                    name: name.map_or(String::new(), |name| latin1(name.Name.split(|byte| *byte == 0).next().unwrap_or_default())),
                    width: (size.Nominal.MaxX - size.Nominal.MinX + 1).max(0) as u16,
                    height: (size.Nominal.MaxY - size.Nominal.MinY + 1).max(0) as u16,
                    depth: size.MaxDepth,
                    properties: self.gfx.GetDisplayInfoData::<t::DisplayInfo>(id).map_or(0, |info| info.PropertyFlags),
                });
            }
            id = self.gfx.NextDisplayInfo(id);
        }
        modes
    }

    fn boards(&self) -> Vec<Board> {
        let Some(expansion) = &self.expansion else { return Vec::new() };
        let mut boards = Vec::new();
        let mut board = None;
        while let Some(found) = expansion.FindConfigDev(board, -1, -1) {
            let entry = found.get();
            boards.push(Board {
                manufacturer: entry.cd_Rom.er_Manufacturer,
                product: entry.cd_Rom.er_Product,
                address: entry.cd_BoardAddr as u32,
                size: entry.cd_BoardSize,
                zorro3: entry.cd_Rom.er_Type as u32 & t::ERT_TYPEMASK == t::ERT_ZORROIII,
                serial: entry.cd_Rom.er_SerialNumber,
            });
            board = Some(found);
            if boards.len() == CAPACITY {
                break;
            }
        }
        boards
    }

    // ---- Time ----

    pub fn clock(&self) -> Clock {
        let mut eclock = t::EClockVal { ev_hi: 0, ev_lo: 0 };
        let rate = self.timer.ReadEClock(&mut eclock).max(1);
        let mut now = t::timeval { tv_secs: 0, tv_micro: 0 };
        self.timer.GetSysTime(&mut now);
        Clock { uptime: ((eclock.ev_hi as u64) << 32 | eclock.ev_lo as u64) / rate as u64, now }
    }

    /// Microseconds from `earlier` to `later`; zero if the clock was set back.
    pub fn elapsed_micros(&self, earlier: &t::timeval, later: &t::timeval) -> u64 {
        let mut span = *later;
        if self.timer.CmpTime(later, earlier) != Some(core::cmp::Ordering::Greater) || !self.timer.SubTime(&mut span, earlier) {
            return 0;
        }
        span.tv_secs as u64 * 1_000_000 + span.tv_micro as u64
    }

    /// A date as AmigaDOS writes it, with the time of day if asked.
    pub fn date(&self, stamp: &t::DateStamp, with_time: bool) -> String {
        let mut date = [0u8; t::LEN_DATSTRING as usize];
        let mut time = [0u8; t::LEN_DATSTRING as usize];
        if !self.dos.DateToStr(stamp, DateFormat::Dos, false, None, Some(&mut date), Some(&mut time)) {
            return "(no date)".to_string();
        }
        let text = |buffer: &[u8]| CStr::from_bytes_until_nul(buffer).map_or(String::new(), |text| latin1(text.to_bytes()));
        if with_time { format!("{} {}", text(&date), text(&time)) } else { text(&date) }
    }

    // ---- Pages ----

    pub fn gather(&self, page: Page) -> PageData {
        match page {
            Page::Tasks => PageData::Tasks(self.tasks()),
            Page::Memory => {
                let (regions, totals) = self.memory();
                PageData::Memory(regions, totals)
            }
            // SAFETY: the address of a field of ExecBase is taken, nothing is read.
            Page::Libraries => PageData::Libraries(self.libraries(|base| unsafe { &raw const (*base).LibList })),
            // SAFETY: as above.
            Page::Devices => PageData::Libraries(self.libraries(|base| unsafe { &raw const (*base).DeviceList })),
            Page::Resources => PageData::Resources(self.resources()),
            Page::Ports => PageData::Ports(self.ports()),
            Page::Semaphores => PageData::Semaphores(self.semaphores()),
            Page::Volumes => PageData::Volumes(self.dos_entries()),
            Page::Hardware => PageData::Hardware(self.hardware()),
        }
    }
}

/// Copies what the Tasks page shows of one task.
///
/// # Safety
/// `task` must be a task of the system, and task switching must be forbidden.
unsafe fn read_task(task: *mut t::Task, current: bool) -> RawTask {
    // SAFETY: the task exists and cannot run, so neither it nor what it owns changes: its
    // name, and for a process its CLI structure, whose command name is a BSTR.
    unsafe {
        let copy = task.read();
        let mut raw = RawTask { task: copy, name: Name::from_c(copy.tc_Node.ln_Name), command: Name::EMPTY, cli: None, current };
        if copy.tc_Node.ln_Type as u32 == t::NT_PROCESS {
            let process = task.cast::<t::Process>();
            let cli: *mut t::CommandLineInterface = (*process).pr_CLI.to_ptr();
            if !cli.is_null() {
                raw.cli = Some((*process).pr_TaskNum);
                raw.command = Name::from_bstr((*cli).cli_CommandName);
            }
        }
        if current {
            raw.task.tc_State = t::TS_RUN as u8;
        }
        raw
    }
}

/// Copies what the Volumes page shows of one entry of the DOS list.
///
/// # Safety
/// `entry` must be an entry of the DOS list, and the list must be locked.
unsafe fn read_dos_entry(entry: *mut t::DosList) -> RawDos {
    // SAFETY: the entry is valid while the list is locked. Which member of `dol_misc` is in use
    // follows from `dol_Type` (dos/dosextens.h); an assign's list of further locks ends with NULL.
    unsafe {
        let copy = entry.read();
        let mut raw = RawDos {
            kind: copy.dol_Type,
            name: Name::from_bstr(copy.dol_Name),
            started: !copy.dol_Task.is_null(),
            created: t::DateStamp { ds_Days: 0, ds_Minute: 0, ds_Tick: 0 },
            target: Name::EMPTY,
            more: 0,
        };
        match copy.dol_Type as u32 {
            t::DLT_VOLUME => raw.created = copy.dol_misc.dol_volume.dol_VolumeDate,
            t::DLT_LATE | t::DLT_NONBINDING => raw.target = Name::from_c(copy.dol_misc.dol_assign.dol_AssignName.cast()),
            t::DLT_DIRECTORY => {
                let mut next = copy.dol_misc.dol_assign.dol_List;
                while !next.is_null() {
                    raw.more += 1;
                    next = (*next).al_Next;
                }
            }
            _ => {}
        }
        raw
    }
}

/// How the user's locale groups digits; no grouping when `locale.library`
/// or the locale does not open.
fn locale_grouping() -> Grouping {
    let Ok(locale) = Locale::open(38) else { return Grouping::plain() };
    let Some(opened) = locale.OpenLocale(None) else { return Grouping::plain() };
    let raw = opened.as_raw().as_ptr();
    let mut sizes = Vec::new();
    // SAFETY: the locale stays open until `opened` is dropped; its structure is read-only, the
    // separator is a C string, and the grouping array ends with 0 or 255 (libraries/locale.h).
    let separator = unsafe {
        let mut group = (*raw).loc_Grouping;
        while !group.is_null() && sizes.len() < 8 {
            sizes.push(group.read());
            if matches!(sizes.last(), Some(0 | 255)) {
                break;
            }
            group = group.add(1);
        }
        Name::from_c((*raw).loc_GroupSeparator.cast())
    };
    Grouping { separator: separator.text(), sizes }
}
