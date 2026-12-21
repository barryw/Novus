#![no_std]
#![forbid(unsafe_code)]

#[amiga::device::prelude::amiga_device(
    name = "trackdisk-change-smoke.device", version = 1, revision = 0,
    unit = Disk, units = 2, trackdisk_changes
)]
mod smoke {
    use amiga::device::{DmaWorker, IOERR_OPENFAIL, TrackdiskMedia};
    pub struct Disk {
        count: u32,
        armed: bool,
        unavailable: bool,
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
