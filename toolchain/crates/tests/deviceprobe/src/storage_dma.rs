//! Read-only parity with the installed SD and CD providers. The only write
//! request targets the test resident's protected CD unit.
use super::{Io, close, do_io, flush, loaded, open, t};
use core::ffi::CStr;
use std::time::Instant;

const NAME: &CStr = c"storage-dma-smoke.device";
const FILE: &CStr = c"RAM:OU21/storage-dma-smoke.device";

struct Device(Io);
impl Drop for Device {
    fn drop(&mut self) {
        close(self.0);
    }
}

fn device(name: &CStr, unit: u32, port: *mut t::MsgPort) -> Result<Device, String> {
    open(name, unit, port)
        .map(Device)
        .map_err(|e| format!("open {name:?} unit {unit}: {e}"))
}

fn parity(
    c: &Device,
    rust: &Device,
    unit: u32,
    block: usize,
    lba: u32,
    length: usize,
    odd: bool,
    pairs: usize,
) -> Result<(), String> {
    let offset = lba.checked_mul(block as u32).ok_or("offset overflow")?;
    let mut buffers = [vec![0xa3u8; length + 5], vec![0xc5u8; length + 5]];
    let starts = buffers
        .each_ref()
        .map(|buf| 2 + ((buf.as_ptr() as usize ^ usize::from(odd)) & 1));
    let mut times = [Vec::new(), Vec::new()];
    for round in 0..=pairs {
        for step in 0..2 {
            let i = (round + step) % 2;
            let start = starts[i];
            let buffer = &mut buffers[i];
            let fill = if i == 0 { 0xa3 } else { 0xc5 };
            buffer.fill(fill);
            let io = [c.0, rust.0][i];
            let address = buffer[start..].as_mut_ptr();
            let now = Instant::now();
            let result = do_io(io, t::CMD_READ as u16, address, length as u32, offset);
            let elapsed = now.elapsed().as_micros();
            if result != (0, length as u32) {
                return Err(format!(
                    "unit {unit} provider {i} offset {offset} length {length} got {result:?}"
                ));
            }
            if buffer[..start]
                .iter()
                .chain(&buffer[start + length..])
                .any(|&b| b != fill)
            {
                return Err(format!("unit {unit} provider {i} damaged guard bytes"));
            }
            if round > 0 {
                times[i].push(elapsed);
            }
        }
        let a = &buffers[0][starts[0]..starts[0] + length];
        let b = &buffers[1][starts[1]..starts[1] + length];
        if a != b || (unit == 2 && lba == 16 && &a[1..6] != b"CD001") {
            return Err(format!(
                "unit {unit} offset {offset} length {length} data mismatch"
            ));
        }
    }
    if pairs > 1 {
        for samples in &mut times {
            samples.sort_unstable();
        }
        println!(
            "DMA_READ unit={unit} bytes={length} odd={odd} pairs={pairs} C_us={} Rust_us={}",
            times[0][pairs / 2],
            times[1][pairs / 2]
        );
    }
    Ok(())
}

fn extended(
    rust: &Device,
    port: *mut t::MsgPort,
    block: usize,
    sectors: u32,
) -> Result<(), String> {
    let length = core::mem::size_of::<t::IOExtTD>() as u32;
    // SAFETY: an independently allocated extended request uses the already-open
    // unit synchronously. Its parent open and reply port outlive every DoIO.
    let request = unsafe { super::exec::CreateIORequest(super::exec_base(), port, length) };
    if request.is_null() {
        return Err("CreateIORequest for IOExtTD".into());
    }
    let io = request.cast::<t::IOStdReq>();
    let mut expected = vec![0; block];
    let mut buffer = vec![0xcc; block];
    let offset = 16 * block as u32;
    let result = (|| {
        if do_io(
            rust.0,
            t::CMD_READ as u16,
            expected.as_mut_ptr(),
            block as u32,
            offset,
        ) != (0, block as u32)
        {
            return Err("reference read for extended request failed".into());
        }
        unsafe {
            (*io).io_Device = (*rust.0).io_Device;
            (*io).io_Unit = (*rust.0).io_Unit;
        }
        for (command, count, high, expected_rc) in [
            (t::TD_READ64 as u16, 0, 0, 0),
            (t::NSCMD_TD_READ64 as u16, 0, 0, 0),
            (t::ETD_READ as u16, 1, 0, 0),
            (0xe000, 1, 0, 0),
            (0xe000, 0, 0, t::TDERR_DiskChanged as i8),
            (
                t::NSCMD_TD_READ64 as u16,
                0,
                u32::MAX,
                t::IOERR_BADADDRESS as i8,
            ),
        ] {
            buffer.fill(0xcc);
            super::set(io, command, buffer.as_mut_ptr(), block as u32, offset);
            unsafe {
                (*request.cast::<t::IOExtTD>()).iotd_Count = count;
                (*io).io_Actual = high;
                super::exec::DoIO(super::exec_base(), request.cast());
            }
            let (rc, actual) = super::result(io);
            if rc != expected_rc
                || (rc == 0 && (actual != block as u32 || buffer != expected))
                || (rc != 0 && (actual != 0 || buffer.iter().any(|&b| b != 0xcc)))
            {
                return Err(format!(
                    "extended command {command:04x} got {rc}/{actual}, capacity {sectors}"
                ));
            }
        }
        Ok(())
    })();
    super::delete(io);
    result
}

fn check_unit(port: *mut t::MsgPort, unit: u32, native: &CStr, block: usize) -> Result<(), String> {
    let c = device(native, 0, port)?;
    let rust = device(FILE, unit, port)?;
    let (error, sectors) = do_io(rust.0, 20, core::ptr::null_mut(), 0, 0);
    if error != 0 || sectors < 256 {
        return Err(format!("unit {unit} capacity {sectors} error {error}"));
    }
    println!("DMA_MEDIA unit={unit} transport_sectors={sectors}");
    for odd in [false, true] {
        parity(&c, &rust, unit, block, 16, block, odd, 7)?;
        parity(&c, &rust, unit, block, 1, 65536 + block, odd, 5)?;
    }
    let last = sectors / (block as u32 / 512) - 1;
    if last.checked_mul(block as u32).is_some() {
        parity(&c, &rust, unit, block, last, block, false, 1)?;
    }
    extended(&rust, port, block, sectors)?;
    let mut buf = vec![0x5c; block];
    let (error, _) = do_io(
        rust.0,
        t::CMD_READ as u16,
        buf.as_mut_ptr(),
        block as u32 - 1,
        0,
    );
    if error != t::IOERR_BADLENGTH as i8 {
        return Err(format!("short sector accepted: {error}"));
    }
    if unit == 2 {
        let boundary = sectors.checked_mul(512).ok_or("fixture too large")?;
        let (error, _) = do_io(
            rust.0,
            t::CMD_READ as u16,
            buf.as_mut_ptr(),
            block as u32,
            boundary,
        );
        if error != t::IOERR_BADADDRESS as i8 {
            return Err(format!("past CD end: {error}"));
        }
        let (error, _) = do_io(
            rust.0,
            t::CMD_WRITE as u16,
            buf.as_mut_ptr(),
            block as u32,
            0,
        );
        if error != t::TDERR_WriteProt as i8 {
            return Err(format!("CD write returned {error}"));
        }
    }
    if buf.iter().any(|&byte| byte != 0x5c) {
        return Err("rejected request touched data".into());
    }
    Ok(())
}

/// Eject only our disposable ISO. Run entirely from RAM with the CD drawer closed.
pub(super) fn eject(port: *mut t::MsgPort) -> Result<(), String> {
    let rust = device(FILE, 2, port)?;
    let native = device(c"miggy1200cd.device", 0, port)?;
    let sd = device(FILE, 0, port)?;
    let mut pvd = [0u8; 2048];
    let read = do_io(rust.0, t::CMD_READ as u16, pvd.as_mut_ptr(), 2048, 16 * 2048);
    if read != (0, 2048) || &pvd[..7] != b"\x01CD001\x01"
        || &pvd[40..50] != b"EJECTCHECK" || !pvd[50..72].iter().all(|&b| b == 0 || b == b' ') {
        return Err("expected disposable EJECTCHECK ISO".into());
    }
    let scalar = |dev: &Device, command: u16, length: u32|
        do_io(dev.0, command, core::ptr::null_mut(), length, 0);
    let cmd = t::TD_EJECT as u16;
    for (dev, length) in [(&sd, 1), (&rust, 0)] {
        let (error, _) = scalar(dev, cmd, length);
        if error != t::IOERR_NOCMD as i8 { return Err(format!("unsupported eject/load: {error}")); }
    }
    if scalar(&native, t::TD_CHANGESTATE as u16, 0) != (0, 0) {
        return Err("installed driver did not see the test disc".into());
    }
    let start = Instant::now();
    let first = scalar(&rust, cmd, 1);
    let elapsed = start.elapsed().as_micros();
    if first != (0, 0) { return Err(format!("eject returned {first:?}")); }
    for result in [scalar(&native, t::TD_CHANGESTATE as u16, 0), scalar(&rust, cmd, 1)] {
        if result != (0, 1) { return Err(format!("empty drive returned {result:?}")); }
    }
    if scalar(&rust, 20, 0) != (0, 0) { return Err("nonzero capacity after eject".into()); }
    drop(sd);
    drop(native);
    drop(rust);
    flush();
    if loaded(NAME) { return Err("fixture retained after eject".into()); }
    println!("PASS CD eject {elapsed} us, empty repeat, installed CD reports empty, SD eject and CD load refused, fixture expunged");
    Ok(())
}

pub(super) fn run(port: *mut t::MsgPort, absent: bool) -> Result<(), String> {
    if loaded(NAME) {
        return Err("test resident already loaded".into());
    }
    if absent {
        for unit in [0, 2] {
            match open(FILE, unit, port) {
                Ok(io) => {
                    close(io);
                    return Err(format!("absent storage unit {unit} opened"));
                }
                Err(e) if e == t::IOERR_OPENFAIL as i8 => (),
                Err(e) => return Err(format!("absent storage unit {unit} returned {e}")),
            }
        }
    } else {
        check_unit(port, 2, c"miggy1200cd.device", 2048)?;
        check_unit(port, 0, c"scsi.device", 512)?;
        let mut buf = vec![0; 2048];
        let mut baseline = 0;
        for round in 0..24 {
            for unit in [0, 2] {
                let dev = device(FILE, unit, port)?;
                if do_io(dev.0, t::CMD_READ as u16, buf.as_mut_ptr(), 2048, 32768) != (0, 2048) {
                    return Err(format!("unit {unit} repeated DMA read failed"));
                }
            }
            let free = flush();
            if loaded(NAME) {
                return Err("resident retained after final close".into());
            }
            // Measure after teardown with the same caller buffer and no log growth.
            if round == 3 {
                baseline = free;
            }
            if round == 23 && baseline != free {
                return Err(format!("free memory after cycles: {baseline} then {free}"));
            }
        }
        println!("PASS 48 storage open/read/close cycles; steady free memory {baseline}");
    }
    flush();
    if loaded(NAME) {
        return Err("test resident failed to expunge".into());
    }
    println!(
        "PASS storage DMA {}",
        if absent {
            "absent hardware"
        } else {
            "SD/CD read parity and CD write protection"
        }
    );
    Ok(())
}
