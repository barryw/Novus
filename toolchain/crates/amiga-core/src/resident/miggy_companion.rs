// SPDX-License-Identifier: GPL-2.0-only
//! Miggy1200 Companion mailbox used by CD eject and the native Wi-Fi tools.
use super::miggy_sd_dma::WorkerTimer;
use super::miggy_semaphore::{BusRef, SharedBus};
use amiga_sys::{exec, exec_base, types as t};
use core::{mem::size_of, ptr};

const NAME: &[u8; 24] = b"NanoMig WiFi control v1\0";
const BASE: usize = 0x00b8_0200;
const ID: usize = 0;
const STATUS: usize = 0x34;
const INDEX: usize = 0x36;
const TX_DATA: usize = 0x38;
const RX_DATA: usize = 0x3a;
const SUBMIT: usize = 0x3c;
const TOKEN: usize = 0x3e;
const PENDING: u16 = 1;
const READY: u16 = 2;
const FIRMWARE: u16 = 4;
const CD_MAGIC: u16 = 0x4344;
const CD_EJECT: u16 = 0x0101;
const CD_EJECT_REPLY: u16 = 0x0181;

const _: () = assert!(size_of::<SharedBus<32>>() == 82);

fn get(offset: usize) -> u16 {
    // SAFETY: checked Miggy1200 register aperture, 16-bit aligned.
    unsafe { ptr::read_volatile((BASE + offset) as *const u16) }
}

fn put(offset: usize, value: u16) {
    // SAFETY: caller holds the mailbox semaphore; register is 16-bit aligned.
    unsafe { ptr::write_volatile((BASE + offset) as *mut u16, value) }
}

pub(super) fn eject(timer: &mut WorkerTimer) -> Result<(), i8> {
    if get(ID) != 0x4e45 || get(STATUS) & (0xff00 | FIRMWARE) != (0x5700 | FIRMWARE) {
        return Err(t::IOERR_NOCMD as i8);
    }
    timer.ensure_open()?;
    let bus = BusRef::<32>::open(NAME, |_| Ok(())).map_err(|_| t::TDERR_DriveInUse as i8)?;
    // SAFETY: bus pins the C semaphore until both the attempt and release finish.
    let lock = unsafe { &raw mut (*bus.as_ptr()).semaphore };
    if unsafe { exec::AttemptSemaphore(exec_base(), lock) } == 0 {
        return Err(t::TDERR_DriveInUse as i8);
    }
    // Keep ownership outside the resident panic boundary. A submitted token
    // remains firmware-owned until PENDING clears, even on timeout.
    let result = super::catch(|| submit_eject(timer));
    unsafe { exec::ReleaseSemaphore(exec_base(), lock) };
    drop(bus);
    result.expect("companion mailbox panicked")
}

fn submit_eject(timer: &mut WorkerTimer) -> Result<(), i8> {
    if get(STATUS) & PENDING != 0 {
        return Err(t::TDERR_DriveInUse as i8);
    }
    for index in 0..256 {
        put(INDEX, index);
        put(
            TX_DATA,
            match index {
                0 => CD_MAGIC,
                1 => CD_EJECT,
                _ => 0,
            },
        );
    }
    let mut token = get(TOKEN).wrapping_add(1);
    if token == 0 {
        token = 1;
    }
    put(SUBMIT, token);
    for _ in 0..200 {
        let status = get(STATUS);
        if get(TOKEN) == token && status & (PENDING | READY) == READY {
            put(INDEX, 0);
            let magic = get(RX_DATA);
            put(INDEX, 1);
            let reply = get(RX_DATA);
            put(INDEX, 2);
            let result = get(RX_DATA);
            return if magic != CD_MAGIC || reply != CD_EJECT_REPLY {
                Err(t::IOERR_NOCMD as i8)
            } else if result == 0 {
                Ok(())
            } else {
                Err(t::TDERR_DriveInUse as i8)
            };
        }
        timer.sleep_us(10_000)?;
    }
    Err(t::TDERR_DriveInUse as i8)
}
