use crate::{
    BlockDevice, DiskEntry, DiskStatus, Liveness, NAME_BYTES, add_unique, blocks_to_mb, c_bytes,
    copy_c, decide_liveness, is_device_name, is_partitionable,
};
use amiga_core::{Dos, baddr, is_ram};
use amiga_sys::types as t;
use core::ffi::CStr;

/// Common disk drivers probed in addition to whatever DOS has mounted.
pub const CANDIDATE_DRIVERS: [&CStr; 11] = [
    c"scsi.device",
    c"2nd.scsi.device",
    c"uaehf.device",
    c"lide.device",
    c"ide.device",
    c"oktagon.device",
    c"gvpscsi.device",
    c"omniscsi.device",
    c"a4091.device",
    c"a3000scsi.device",
    c"z3scsi.device",
];
const PROBE_UNITS: u32 = 8;

/// Copies a BCPL string into `out`, NUL-terminated and truncated to fit.
///
/// # Safety
/// `b` must point at a readable BCPL string.
unsafe fn read_bstr(b: *const u8, out: &mut [u8]) {
    // SAFETY: the length byte and that many characters are readable.
    let s = unsafe { core::slice::from_raw_parts(b.add(1), *b as usize) };
    let n = s.len().min(out.len() - 1);
    out[..n].copy_from_slice(&s[..n]);
    out[n] = 0;
}

/// The exec device and unit behind a DOS entry. Many entries are handlers whose
/// startup value is not a FileSysStartupMsg, so every pointer is checked first.
fn backing(e: &t::DosList, driver: &mut [u8; NAME_BYTES]) -> Option<u32> {
    // SAFETY: the union read is plain data, and pointers are validated before use.
    unsafe {
        let startup = e.dol_misc.dol_handler.dol_Startup;
        if startup == 0 {
            return None;
        }
        let fssm = baddr::<t::FileSysStartupMsg>(startup);
        if !is_ram(fssm) || (*fssm).fssm_Device.is_null() {
            return None;
        }
        let name = baddr::<u8>((*fssm).fssm_Device.0 as u32);
        if !is_ram(name) {
            return None;
        }
        read_bstr(name, driver);
        is_device_name(driver).then(|| (*fssm).fssm_Unit)
    }
}

fn scan_dos(dos: &Dos, out: &mut [DiskEntry], count: &mut usize, driver_filter: Option<&[u8]>) {
    let Some(mut list) = dos.lock_devices() else { return };
    while let Some(e) = list.next() {
        if e.dol_Type != t::DLT_DEVICE as i32 {
            continue;
        }
        let mut driver = [0u8; NAME_BYTES];
        let Some(unit) = backing(e, &mut driver) else { continue };
        if driver_filter.is_some_and(|filter| !c_bytes(&driver).eq_ignore_ascii_case(filter)) { continue; }
        let Some(i) = add_unique(out, count, &driver, unit) else { continue };
        out[i].status = DiskStatus::Mounted;
        if out[i].label[0] == 0 {
            let name = baddr::<u8>(e.dol_Name.0 as u32);
            if is_ram(name) {
                // SAFETY: dol_Name is a BSTR in RAM while the list is locked.
                unsafe { read_bstr(name, &mut out[i].label) };
            }
        }
    }
}

fn probe(d: &mut DiskEntry) {
    let opened = CStr::from_bytes_until_nul(&d.driver).ok().and_then(|n| BlockDevice::open(n, d.unit));
    let Some(mut dev) = opened else {
        mark_empty(d);
        return;
    };
    if !dev.media_present() {
        mark_empty(d);
        return;
    }
    let g = dev.geometry();
    if !g.has_media || g.total_blocks == 0 {
        mark_empty(d);
        return;
    }
    d.size_mb = blocks_to_mb(g.total_blocks, g.block_bytes);
    d.partitionable = is_partitionable(&d.driver, g.total_blocks);
    if d.label[0] == 0 {
        let mut model = [0u8; 40];
        if dev.inquiry_model(&mut model) && model[0] != 0 {
            copy_c(&mut d.label, &model);
        }
    }
    if d.status != DiskStatus::Mounted {
        d.status = if amiga_rdb::present(&mut dev) == amiga_rdb::OK { DiskStatus::Rdb } else { DiskStatus::Blank };
    }
}

fn mark_empty(d: &mut DiskEntry) {
    if d.status == DiskStatus::Unknown {
        d.status = DiskStatus::NoMedia;
    }
}

/// Live DOS mount overlapping cylinder range on an exec device.
pub struct MountedPartition {
    /// NUL-terminated DOS device name.
    pub name: [u8; NAME_BYTES],
    /// Filesystem DosType from its DOS environment.
    pub dos_type: u32,
    /// First cylinder occupied by this mount.
    pub low_cyl: u32,
    /// Last cylinder occupied by this mount, inclusive.
    pub high_cyl: u32,
}

/// Finds a live DOS mount on `driver`/`unit` overlapping `low..=high`.
///
/// Returns `None` when no matching mount is visible in the DOS device list.
pub fn mounted_partition(dos: &Dos, driver: &[u8], unit: u32, low: u32, high: u32) -> Option<MountedPartition> {
    let mut list = dos.lock_devices()?;
    while let Some(entry) = list.next() {
        if entry.dol_Type != t::DLT_DEVICE as i32 { continue; }
        let mut backing_name = [0u8; NAME_BYTES];
        if backing(entry, &mut backing_name) != Some(unit)
            || !c_bytes(&backing_name).eq_ignore_ascii_case(c_bytes(driver)) {
            continue;
        }
        // SAFETY: DLT_DEVICE selects the handler arm of dol_misc.
        let startup = unsafe { entry.dol_misc.dol_handler.dol_Startup };
        let message = baddr::<t::FileSysStartupMsg>(startup);
        if !is_ram(message) { continue; }
        // SAFETY: the startup message was validated as RAM while DOS list is locked.
        let env = unsafe { baddr::<t::DosEnvec>((*message).fssm_Environ.0 as u32) };
        if !is_ram(env) { continue; }
        // SAFETY: the environment remains valid while DOS list is locked.
        let (first, last, kind) = unsafe {
            if (*env).de_TableSize < 16 { continue; }
            ((*env).de_LowCyl, (*env).de_HighCyl, (*env).de_DosType)
        };
        if low > last || first > high { continue; }
        let name = baddr::<u8>(entry.dol_Name.0 as u32);
        if !is_ram(name) { continue; }
        let mut out = [0u8; NAME_BYTES];
        // SAFETY: DOS list lock pins this BSTR; its address was checked above.
        unsafe { read_bstr(name, &mut out) };
        return Some(MountedPartition { name: out, dos_type: kind, low_cyl: first, high_cyl: last });
    }
    None
}

/// Lists mounted disks, then every probed driver/unit, and classifies each.
pub fn discover(dos: &Dos, out: &mut [DiskEntry]) -> usize {
    let mut count = 0;
    scan_dos(dos, out, &mut count, None);
    for driver in CANDIDATE_DRIVERS {
        for unit in 0..PROBE_UNITS {
            if BlockDevice::open(driver, unit).is_some() {
                add_unique(out, &mut count, driver.to_bytes(), unit);
            }
        }
    }
    for d in &mut out[..count] {
        probe(d);
    }
    count
}

/// Probes only selected driver's units, avoiding startup probes of unrelated disks.
pub fn discover_driver(dos: &Dos, driver: &CStr, out: &mut [DiskEntry]) -> usize {
    let mut count = 0;
    scan_dos(dos, out, &mut count, Some(driver.to_bytes()));
    for unit in 0..PROBE_UNITS {
        if BlockDevice::open(driver, unit).is_some() {
            add_unique(out, &mut count, driver.to_bytes(), unit);
        }
    }
    for entry in &mut out[..count] { probe(entry); }
    count
}

/// Is this unit the boot device, mounted, or safe to rewrite?
pub fn classify(dos: &Dos, driver: &[u8], unit: u32) -> Liveness {
    let driver = c_bytes(driver);
    let boot_port = dos.boot_port();
    let (mut is_boot, mut mounted, mut boot_known) = (false, false, false);
    if let Some(mut list) = dos.lock_devices() {
        while let Some(e) = list.next() {
            let mut name = [0u8; NAME_BYTES];
            let Some(u) = backing(e, &mut name) else { continue };
            let same = u == unit && c_bytes(&name).eq_ignore_ascii_case(driver);
            mounted |= same;
            if !boot_port.is_null() && e.dol_Task == boot_port {
                boot_known = true;
                is_boot |= same;
            }
        }
    }
    decide_liveness(is_boot, mounted, boot_known)
}
