#![no_std]
#![forbid(unsafe_code)]

#[amiga::device::prelude::amiga_device(
    name = "trackdisk-change-smoke.device", version = 1, revision = 0,
    unit = Disk, units = 2, trackdisk_changes
)]
mod smoke {
    use amiga::device::{DmaWorker, IOERR_OPENFAIL, Request, TrackdiskMedia};
    pub struct Disk {
        count: u32,
        armed: bool,
        unavailable: bool,
        sectors: [u8; 1024],
    }

    impl TrackdiskMedia for Disk {
        fn refresh_media(&mut self, _: &mut DmaWorker<'_>) -> Result<(), i8> {
            if self.unavailable {
                return Err(IOERR_OPENFAIL);
            }
            if self.armed {
                self.count = self.count.wrapping_add(1);
                self.armed = false;
            }
            Ok(())
        }
        fn change_count(&self) -> u32 {
            self.count
        }
    }

    #[on_open]
    pub fn open(number: u32) -> Option<Disk> {
        Some(Disk {
            count: 0,
            armed: false,
            unavailable: number == 1,
            sectors: [0; 1024],
        })
    }

    #[command(CMD_WRITE)]
    #[command(TD_FORMAT)]
    #[command(TD_WRITE64)]
    #[command(TD_FORMAT64)]
    #[command(NSCMD_TD_WRITE64)]
    #[command(NSCMD_TD_FORMAT64)]
    #[command(ETD_WRITE)]
    #[command(ETD_FORMAT)]
    #[command(NSCMD_ETD_WRITE64)]
    #[command(NSCMD_ETD_FORMAT64)]
    pub fn write(unit: &mut Disk, request: &mut Request) -> Result<u32, i8> {
        request.write_blocks(512, 2, unit.count, |_, first, data| {
            let start = first as usize * 512;
            unit.sectors[start..start + data.len()].copy_from_slice(data);
            Ok(data.len() as u32)
        })
    }

    #[command(CMD_READ)]
    pub fn read(unit: &Disk, request: &mut Request) -> Result<u32, i8> {
        request.read_blocks(512, 2, unit.count, |_, first, output| {
            let start = first as usize * 512;
            for (dst, &byte) in output.iter_mut().zip(&unit.sectors[start..]) {
                dst.write(byte);
            }
            Ok(output.len() as u32)
        })
    }

    #[command(30)]
    pub fn change_on_next_poll(unit: &mut Disk) -> i8 {
        unit.armed = true;
        0
    }

    #[command(31, quick)]
    pub fn change_now(unit: &mut Disk) -> i8 {
        unit.count = unit.count.wrapping_add(1);
        0
    }
}
