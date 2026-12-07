//! What the monitor shows: one record type for each kind of system object,
//! as `sys` copies it out of the system's lists, and the table each page
//! makes of them. Nothing here touches the system, so it is tested on the
//! development machine too.
//!
//! The bit values below are those of the NDK headers; `sys` asserts at
//! compile time that they agree with `amiga_sys::types`.

use crate::fmt::{Align, Grouping, Table, duration, human, percent};
use std::ffi::CStr;

const LEFT: Align = Align::Left;
const RIGHT: Align = Align::Right;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Page {
    Tasks,
    Memory,
    Libraries,
    Devices,
    Resources,
    Ports,
    Semaphores,
    Volumes,
    Hardware,
}

impl Page {
    pub const ALL: [Page; 9] = [
        Page::Tasks,
        Page::Memory,
        Page::Libraries,
        Page::Devices,
        Page::Resources,
        Page::Ports,
        Page::Semaphores,
        Page::Volumes,
        Page::Hardware,
    ];

    /// The page's name, as the cycle gadget needs it.
    pub const fn label(self) -> &'static CStr {
        match self {
            Page::Tasks => c"Tasks",
            Page::Memory => c"Memory",
            Page::Libraries => c"Libraries",
            Page::Devices => c"Devices",
            Page::Resources => c"Resources",
            Page::Ports => c"Ports",
            Page::Semaphores => c"Semaphores",
            Page::Volumes => c"Volumes and assigns",
            Page::Hardware => c"Hardware",
        }
    }

    pub fn title(self) -> &'static str {
        self.label().to_str().unwrap_or("")
    }
}

// ---- Tasks ----

pub const TS_RUN: u8 = 2;
pub const TS_READY: u8 = 3;
pub const TS_WAIT: u8 = 4;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct TaskInfo {
    pub name: String,
    /// The command a shell process is running; empty for anything else.
    pub command: String,
    pub process: bool,
    /// The shell's number, for a process that is one.
    pub cli: Option<i32>,
    pub priority: i8,
    pub state: u8,
    pub stack_size: u32,
    /// `None` when the stack pointer is outside the task's own stack.
    pub stack_free: Option<u32>,
    pub sig_alloc: u32,
    pub sig_wait: u32,
    pub sig_recvd: u32,
}

pub fn task_state(state: u8) -> &'static str {
    match state {
        1 => "added",
        TS_RUN => "run",
        TS_READY => "ready",
        TS_WAIT => "wait",
        5 => "except",
        6 => "removed",
        _ => "invalid",
    }
}

/// Highest priority first; tasks of one priority by name.
pub fn sort_tasks(tasks: &mut [TaskInfo]) {
    tasks.sort_by(|a, b| {
        b.priority.cmp(&a.priority).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
}

fn tasks_table(tasks: &[TaskInfo], grouping: &Grouping) -> Table {
    let mut table = Table::new(&[
        ("Name", LEFT),
        ("Type", LEFT),
        ("Pri", RIGHT),
        ("State", LEFT),
        ("Stack", RIGHT),
        ("Free", RIGHT),
        ("SigAlloc", LEFT),
        ("SigWait", LEFT),
        ("SigRecvd", LEFT),
    ]);
    for task in tasks {
        let name = if task.command.is_empty() {
            task.name.clone()
        } else {
            format!("{} [{}]", task.name, task.command)
        };
        let kind = match (task.process, task.cli) {
            (_, Some(number)) => format!("cli {number}"),
            (true, None) => "process".to_string(),
            (false, None) => "task".to_string(),
        };
        table.row([
            name,
            kind,
            task.priority.to_string(),
            task_state(task.state).to_string(),
            grouping.number(task.stack_size.into()),
            task.stack_free.map_or("?".to_string(), |free| grouping.number(free.into())),
            format!("{:08X}", task.sig_alloc),
            format!("{:08X}", task.sig_wait),
            format!("{:08X}", task.sig_recvd),
        ]);
    }
    let count = |state| tasks.iter().filter(|task| task.state == state).count();
    table.notes.push(format!("{} tasks: {} ready, {} waiting", tasks.len(), count(TS_READY), count(TS_WAIT)));
    table
}

// ---- Memory ----

pub const MEMF_CHIP: u16 = 2;
pub const MEMF_FAST: u16 = 4;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct MemRegion {
    pub name: String,
    pub attributes: u16,
    pub priority: i8,
    pub lower: u32,
    pub upper: u32,
    pub free: u32,
    pub largest: u32,
}

/// What `AvailMem` says about each kind of memory.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct MemTotals {
    pub chip_free: u32,
    pub chip_total: u32,
    pub chip_largest: u32,
    pub fast_free: u32,
    pub fast_total: u32,
    pub fast_largest: u32,
}

fn memory_table(regions: &[MemRegion], totals: &MemTotals, grouping: &Grouping) -> Table {
    let mut table = Table::new(&[
        ("Name", LEFT),
        ("Type", LEFT),
        ("Pri", RIGHT),
        ("Lower", LEFT),
        ("Upper", LEFT),
        ("Size", RIGHT),
        ("Free", RIGHT),
        ("Largest", RIGHT),
        ("Used", RIGHT),
    ]);
    for region in regions {
        let size = region.upper.saturating_sub(region.lower);
        let kind = match (region.attributes & MEMF_CHIP != 0, region.attributes & MEMF_FAST != 0) {
            (true, _) => "chip",
            (false, true) => "fast",
            (false, false) => "other",
        };
        table.row([
            region.name.clone(),
            kind.to_string(),
            region.priority.to_string(),
            format!("{:08X}", region.lower),
            format!("{:08X}", region.upper),
            grouping.number(size.into()),
            grouping.number(region.free.into()),
            grouping.number(region.largest.into()),
            percent(size.saturating_sub(region.free).into(), size.into()),
        ]);
    }
    for (kind, free, total, largest) in [
        ("Chip", totals.chip_free, totals.chip_total, totals.chip_largest),
        ("Fast", totals.fast_free, totals.fast_total, totals.fast_largest),
    ] {
        table.notes.push(format!(
            "{kind}: {} free of {}, largest block {}",
            grouping.number(free.into()),
            grouping.number(total.into()),
            grouping.number(largest.into())
        ));
    }
    table
}

// ---- Libraries, devices, resources ----

#[derive(Clone, Debug, Default, PartialEq)]
pub struct LibInfo {
    pub name: String,
    pub version: u16,
    pub revision: u16,
    pub open_count: u16,
    pub priority: i8,
    pub base: u32,
}

fn libraries_table(libraries: &[LibInfo]) -> Table {
    let mut table =
        Table::new(&[("Name", LEFT), ("Version", RIGHT), ("Open", RIGHT), ("Pri", RIGHT), ("Base", LEFT)]);
    for library in libraries {
        table.row([
            library.name.clone(),
            format!("{}.{}", library.version, library.revision),
            library.open_count.to_string(),
            library.priority.to_string(),
            format!("{:08X}", library.base),
        ]);
    }
    table.notes.push(format!("{} entries", libraries.len()));
    table
}

/// A resource: a named node. Its base need not be a `Library` (that of
/// `FileSystem.resource` is not), so no version is read from it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ResourceInfo {
    pub name: String,
    pub priority: i8,
    pub base: u32,
}

fn resources_table(resources: &[ResourceInfo]) -> Table {
    let mut table = Table::new(&[("Name", LEFT), ("Pri", RIGHT), ("Base", LEFT)]);
    for resource in resources {
        table.row([resource.name.clone(), resource.priority.to_string(), format!("{:08X}", resource.base)]);
    }
    table.notes.push(format!("{} resources", resources.len()));
    table
}

// ---- Ports and semaphores ----

#[derive(Clone, Debug, Default, PartialEq)]
pub struct PortInfo {
    pub name: String,
    pub priority: i8,
    /// `mp_Flags & PF_ACTION`: what the arrival of a message does.
    pub action: u8,
    pub sig_bit: u8,
    /// The task signalled, if it is still one of the system's tasks.
    pub task: String,
}

fn ports_table(ports: &[PortInfo]) -> Table {
    let mut table =
        Table::new(&[("Name", LEFT), ("Pri", RIGHT), ("Action", LEFT), ("Bit", RIGHT), ("Task", LEFT)]);
    for port in ports {
        let (action, signals) = match port.action {
            0 => ("signal", true),
            1 => ("softint", false),
            2 => ("ignore", false),
            _ => ("?", false),
        };
        table.row([
            port.name.clone(),
            port.priority.to_string(),
            action.to_string(),
            if signals { port.sig_bit.to_string() } else { String::new() },
            if signals { port.task.clone() } else { String::new() },
        ]);
    }
    table.notes.push(format!("{} public ports", ports.len()));
    table
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct SemInfo {
    pub name: String,
    pub priority: i8,
    pub nest: i16,
    /// `ss_QueueCount`: -1 when free, otherwise how many tasks wait.
    pub queue: i16,
    pub owner: String,
}

fn semaphores_table(semaphores: &[SemInfo]) -> Table {
    let mut table =
        Table::new(&[("Name", LEFT), ("Pri", RIGHT), ("Nest", RIGHT), ("Waiting", RIGHT), ("Owner", LEFT)]);
    for semaphore in semaphores {
        table.row([
            semaphore.name.clone(),
            semaphore.priority.to_string(),
            semaphore.nest.to_string(),
            semaphore.queue.max(0).to_string(),
            semaphore.owner.clone(),
        ]);
    }
    table.notes.push(format!("{} public semaphores", semaphores.len()));
    table
}

// ---- Volumes and assigns ----

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Usage {
    pub blocks: u32,
    pub used: u32,
    pub block_size: u32,
    /// `id_DiskState`.
    pub state: i32,
    /// `id_DiskType`.
    pub disk_type: u32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum AssignKind {
    Locked,
    Late,
    NonBinding,
}

#[derive(Clone, Debug, PartialEq)]
pub enum DosEntry {
    Volume {
        name: String,
        created: String,
        /// `None` for a volume that is not in a drive, or whose handler
        /// did not answer.
        usage: Option<Usage>,
    },
    Assign {
        name: String,
        kind: AssignKind,
        target: String,
        /// Further directories of a multiple assign.
        more: u32,
    },
    Device {
        name: String,
        started: bool,
    },
}

impl DosEntry {
    fn key(&self) -> (u8, String) {
        match self {
            DosEntry::Volume { name, .. } => (0, name.to_lowercase()),
            DosEntry::Assign { name, .. } => (1, name.to_lowercase()),
            DosEntry::Device { name, .. } => (2, name.to_lowercase()),
        }
    }
}

/// A disk type such as `ID_FFS_DISK` as text: "DOS\1".
pub fn disk_type_name(disk_type: u32) -> String {
    disk_type
        .to_be_bytes()
        .iter()
        .map(|&byte| match byte {
            0..=9 => format!("\\{byte}"),
            0x20..=0x7E => (byte as char).to_string(),
            _ => "?".to_string(),
        })
        .collect()
}

fn disk_state(state: i32) -> &'static str {
    match state {
        80 => "read only",
        81 => "validating",
        82 => "read/write",
        _ => "unknown state",
    }
}

fn volumes_table(entries: &[DosEntry]) -> Table {
    let mut entries: Vec<&DosEntry> = entries.iter().collect();
    entries.sort_by_key(|entry| entry.key());
    let mut table = Table::new(&[
        ("Name", LEFT),
        ("Kind", LEFT),
        ("Size", RIGHT),
        ("Used", RIGHT),
        ("Free", RIGHT),
        ("Full", RIGHT),
        ("Details", LEFT),
    ]);
    let none = String::new;
    for entry in entries {
        match entry {
            DosEntry::Volume { name, created, usage: Some(usage) } => {
                let bytes = |blocks: u32| blocks as u64 * usage.block_size as u64;
                table.row([
                    format!("{name}:"),
                    "volume".to_string(),
                    human(bytes(usage.blocks)),
                    human(bytes(usage.used)),
                    human(bytes(usage.blocks.saturating_sub(usage.used))),
                    percent(usage.used.into(), usage.blocks.into()),
                    format!("{} {}, created {created}", disk_type_name(usage.disk_type), disk_state(usage.state)),
                ]);
            }
            DosEntry::Volume { name, created, usage: None } => {
                let details = format!("not available, created {created}");
                table.row([format!("{name}:"), "volume".to_string(), none(), none(), none(), none(), details]);
            }
            DosEntry::Assign { name, kind, target, more } => {
                let kind = match kind {
                    AssignKind::Locked => "assign",
                    AssignKind::Late => "late",
                    AssignKind::NonBinding => "path",
                };
                let target = if *more == 0 { target.clone() } else { format!("{target} (+{more} more)") };
                table.row([format!("{name}:"), kind.to_string(), none(), none(), none(), none(), target]);
            }
            DosEntry::Device { name, started } => {
                let details = if *started { "handler running" } else { "handler not started" };
                table.row([format!("{name}:"), "device".to_string(), none(), none(), none(), none(), details.to_string()]);
            }
        }
    }
    table
}

// ---- Hardware ----

#[derive(Clone, Debug, Default, PartialEq)]
pub struct DisplayMode {
    pub id: u32,
    /// The mode's name, if the display database has one.
    pub name: String,
    pub width: u16,
    pub height: u16,
    pub depth: u16,
    /// `DisplayInfo.PropertyFlags`.
    pub properties: u32,
}

pub const DIPF_IS_LACE: u32 = 0x0001;
pub const DIPF_IS_DUALPF: u32 = 0x0002;
pub const DIPF_IS_HAM: u32 = 0x0008;
pub const DIPF_IS_PAL: u32 = 0x0020;
pub const DIPF_IS_EXTRAHALFBRITE: u32 = 0x1000;

/// A display mode in words: "PAL 640 x 512, 4 planes, interlaced".
pub fn mode_text(mode: &DisplayMode) -> String {
    let mut text = if mode.name.is_empty() { String::new() } else { format!("{}: ", mode.name) };
    let video = if mode.properties & DIPF_IS_PAL != 0 { "PAL" } else { "NTSC" };
    text.push_str(&format!("{video} {} x {}, {} planes", mode.width, mode.height, mode.depth));
    for (flag, word) in [
        (DIPF_IS_LACE, "interlaced"),
        (DIPF_IS_HAM, "HAM"),
        (DIPF_IS_EXTRAHALFBRITE, "extra halfbrite"),
        (DIPF_IS_DUALPF, "dual playfield"),
    ] {
        if mode.properties & flag != 0 {
            text.push_str(", ");
            text.push_str(word);
        }
    }
    text
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Board {
    pub manufacturer: u16,
    pub product: u8,
    pub address: u32,
    pub size: u32,
    pub zorro3: bool,
    pub serial: u32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Hardware {
    /// Named facts, in the order shown.
    pub facts: Vec<(String, String)>,
    pub modes: Vec<DisplayMode>,
    pub boards: Vec<Board>,
}

/// The processor `ExecBase.AttnFlags` describes.
pub fn cpu_name(attn: u16) -> &'static str {
    [(0x80, "68060"), (0x08, "68040"), (0x04, "68030"), (0x02, "68020"), (0x01, "68010")]
        .iter()
        .find(|(flag, _)| attn & flag != 0)
        .map_or("68000", |(_, name)| name)
}

/// The floating point unit `ExecBase.AttnFlags` describes. The 68040 FPU
/// bit "is valid only if the 68040 bit is set" (exec/execbase.h).
pub fn fpu_name(attn: u16) -> &'static str {
    match (attn & 0x48 == 0x48, attn & 0x20 != 0, attn & 0x10 != 0) {
        (true, _, _) if attn & 0x80 != 0 => "68060 internal",
        (true, _, _) => "68040 internal",
        (false, true, _) => "68882",
        (false, false, true) => "68881",
        (false, false, false) => "none",
    }
}

/// The chip set `GfxBase.ChipRevBits0` describes.
pub fn chipset_name(chip_rev: u8) -> &'static str {
    match (chip_rev & 0x0C != 0, chip_rev & 0x02 != 0, chip_rev & 0x01 != 0) {
        (true, _, _) => "AGA",
        (false, true, _) => "ECS",
        (false, false, true) => "ECS Agnus with OCS Denise",
        (false, false, false) => "OCS",
    }
}

fn hardware_table(hardware: &Hardware) -> Table {
    let mut table = Table::new(&[("Item", LEFT), ("Value", LEFT)]);
    for (item, value) in &hardware.facts {
        table.row([item.clone(), value.clone()]);
    }
    for board in &hardware.boards {
        table.row([
            format!("Board {}/{}", board.manufacturer, board.product),
            format!(
                "Zorro {} at {:08X}, {}, serial {}",
                if board.zorro3 { "III" } else { "II" },
                board.address,
                human(board.size.into()),
                board.serial
            ),
        ]);
    }
    for mode in &hardware.modes {
        table.row([format!("Mode {:08X}", mode.id), mode_text(mode)]);
    }
    table.notes.push(format!(
        "{} expansion boards, {} display modes available",
        hardware.boards.len(),
        hardware.modes.len()
    ));
    table
}

// ---- Pages and the report ----

/// What one page was last seen to hold.
#[derive(Clone, Debug, PartialEq)]
pub enum PageData {
    Tasks(Vec<TaskInfo>),
    Memory(Vec<MemRegion>, MemTotals),
    Libraries(Vec<LibInfo>),
    Resources(Vec<ResourceInfo>),
    Ports(Vec<PortInfo>),
    Semaphores(Vec<SemInfo>),
    Volumes(Vec<DosEntry>),
    Hardware(Hardware),
}

impl PageData {
    pub fn table(&self, grouping: &Grouping) -> Table {
        match self {
            PageData::Tasks(tasks) => tasks_table(tasks, grouping),
            PageData::Memory(regions, totals) => memory_table(regions, totals, grouping),
            PageData::Libraries(libraries) => libraries_table(libraries),
            PageData::Resources(resources) => resources_table(resources),
            PageData::Ports(ports) => ports_table(ports),
            PageData::Semaphores(semaphores) => semaphores_table(semaphores),
            PageData::Volumes(entries) => volumes_table(entries),
            PageData::Hardware(hardware) => hardware_table(hardware),
        }
    }
}

/// How free memory changed between two samples `micros` apart: "+12K in 2.0s".
pub fn change_text(grouping: &Grouping, before: u64, free: u64, micros: u64) -> String {
    let sign = if free >= before { '+' } else { '-' };
    format!("{sign}{} in {}.{}s", grouping.kilobytes(free.abs_diff(before)), micros / 1_000_000, micros / 100_000 % 10)
}

/// The status line's fields, the ones to keep in a narrow window first.
/// `rate` is the seconds between updates, zero when paused.
pub fn status_fields(grouping: &Grouping, uptime: u64, totals: &MemTotals, change: &str, rate: u8) -> Vec<String> {
    let rate = match rate {
        0 => "paused".to_string(),
        1 => "every second".to_string(),
        seconds => format!("every {seconds}s"),
    };
    let fields = [
        format!("Up {}", duration(uptime)),
        format!("Chip {}", grouping.kilobytes(totals.chip_free.into())),
        format!("Fast {} free", grouping.kilobytes(totals.fast_free.into())),
        change.to_string(),
        rate,
    ];
    fields.into_iter().filter(|field| !field.is_empty()).collect()
}

/// The text report: `heading` lines, then every page as a titled table.
pub fn report(heading: &[String], pages: &[(Page, Table)]) -> String {
    let mut text = String::new();
    for line in heading {
        text.push_str(line);
        text.push('\n');
    }
    for (page, table) in pages {
        let header = table.header();
        text.push_str(&format!("\n== {} ==\n{header}\n{}\n", page.title(), "-".repeat(header.chars().count())));
        for line in table.lines() {
            text.push_str(&line);
            text.push('\n');
        }
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    fn task(name: &str, priority: i8, state: u8) -> TaskInfo {
        TaskInfo { name: name.into(), priority, state, stack_size: 4096, stack_free: Some(1000), ..TaskInfo::default() }
    }

    #[test]
    fn tasks_sort_and_format() {
        let mut tasks = vec![task("zeta", 0, TS_WAIT), task("input.device", 20, TS_WAIT), task("Alpha", 0, TS_READY)];
        tasks[2].command = "sysmon".into();
        tasks[2].cli = Some(1);
        tasks[2].process = true;
        tasks[0].stack_free = None;
        sort_tasks(&mut tasks);
        let names: Vec<&str> = tasks.iter().map(|task| task.name.as_str()).collect();
        assert_eq!(names, ["input.device", "Alpha", "zeta"]);
        let grouping = Grouping { separator: ",".into(), sizes: vec![3, 0] };
        let table = PageData::Tasks(tasks).table(&grouping);
        let lines = table.lines();
        assert!(lines[1].starts_with("Alpha [sysmon]  cli 1"), "{}", lines[1]);
        assert!(lines[1].contains("ready  4,096  1,000  00000000"), "{}", lines[1]);
        assert!(lines[2].contains("    ?  "), "{}", lines[2]);
        assert_eq!(lines.last().unwrap(), "3 tasks: 1 ready, 2 waiting");
    }

    #[test]
    fn decodes_hardware_flags() {
        assert_eq!(cpu_name(0), "68000");
        assert_eq!(cpu_name(0x03), "68020");
        assert_eq!(cpu_name(0x0F), "68040");
        assert_eq!(cpu_name(0x8F), "68060");
        assert_eq!(fpu_name(0x03), "none");
        assert_eq!(fpu_name(0x13), "68881");
        assert_eq!(fpu_name(0x37), "68882");
        assert_eq!(fpu_name(0x7F), "68040 internal");
        // Kickstart 2.04 on an emulated 68030 with a 68882 sets the 68040 FPU bit too.
        assert_eq!(fpu_name(0x77), "68882");
        let mut mode = DisplayMode { id: 0x29004, name: String::new(), width: 640, height: 512, depth: 4, properties: 0x21 };
        assert_eq!(mode_text(&mode), "PAL 640 x 512, 4 planes, interlaced");
        mode.name = "NTSC:HAM".into();
        mode.properties = 0x08;
        assert_eq!(mode_text(&mode), "NTSC:HAM: NTSC 640 x 512, 4 planes, HAM");
        assert_eq!(fpu_name(0xFF), "68060 internal");
        assert_eq!(chipset_name(0), "OCS");
        assert_eq!(chipset_name(3), "ECS");
        assert_eq!(chipset_name(0x0F), "AGA");
        assert_eq!(disk_type_name(0x444F5303), "DOS\\3");
        assert_eq!(disk_type_name(0x50465303), "PFS\\3");
        assert_eq!(task_state(9), "invalid");
    }

    #[test]
    fn volumes_come_first_and_sizes_do_not_overflow() {
        let entries = vec![
            DosEntry::Device { name: "DF0".into(), started: false },
            DosEntry::Assign { name: "LIBS".into(), kind: AssignKind::Locked, target: "Work:Libs".into(), more: 1 },
            DosEntry::Volume {
                name: "Work".into(),
                created: "01-Jan-26".into(),
                usage: Some(Usage { blocks: 8_000_000, used: 2_000_000, block_size: 1024, state: 82, disk_type: 0x444F5301 }),
            },
            DosEntry::Volume { name: "Empty".into(), created: "02-Jan-26".into(), usage: None },
        ];
        let lines = PageData::Volumes(entries).table(&Grouping::plain()).lines();
        assert_eq!(
            lines,
            [
                "Empty:  volume                          not available, created 02-Jan-26",
                "Work:   volume  7.6G  1.9G  5.7G   25%  DOS\\1 read/write, created 01-Jan-26",
                "LIBS:   assign                          Work:Libs (+1 more)",
                "DF0:    device                          handler not started",
            ]
        );
    }

    #[test]
    fn report_has_every_page() {
        let memory = PageData::Memory(
            vec![MemRegion { name: "chip memory".into(), attributes: 3, priority: -10, lower: 0x400, upper: 0x200000, free: 1_000_000, largest: 900_000 }],
            MemTotals { chip_free: 1_000_000, chip_total: 2_096_128, chip_largest: 900_000, ..MemTotals::default() },
        );
        let libraries = PageData::Libraries(vec![LibInfo { name: "exec.library".into(), version: 47, revision: 3, open_count: 12, priority: 0, base: 0x8000 }]);
        let grouping = Grouping::plain();
        let text = report(
            &["sysmon snapshot".to_string()],
            &[(Page::Memory, memory.table(&grouping)), (Page::Libraries, libraries.table(&grouping))],
        );
        assert!(text.starts_with("sysmon snapshot\n\n== Memory ==\nName"), "{text}");
        assert!(text.contains("chip memory  chip  -10  00000400  00200000  2096128  1000000   900000   52%"), "{text}");
        assert!(text.contains("Fast: 0 free of 0, largest block 0\n"), "{text}");
        assert!(text.contains("\n== Libraries ==\n"), "{text}");
        assert!(text.contains("exec.library     47.3    12    0  00008000\n"), "{text}");
        assert_eq!(Page::ALL.len(), 9);
        assert_eq!(Page::Volumes.title(), "Volumes and assigns");
    }

    #[test]
    fn status_line_fields() {
        let grouping = Grouping::plain();
        let totals = MemTotals { chip_free: 2048, fast_free: 4096, ..MemTotals::default() };
        assert_eq!(change_text(&grouping, 4096, 1024, 2_340_000), "-3K in 2.3s");
        assert_eq!(status_fields(&grouping, 61, &totals, "+0K in 2.0s", 2), ["Up 00:01:01", "Chip 2K", "Fast 4K free", "+0K in 2.0s", "every 2s"]);
        assert_eq!(status_fields(&grouping, 0, &totals, "", 0), ["Up 00:00:00", "Chip 2K", "Fast 4K free", "paused"]);
    }
}
