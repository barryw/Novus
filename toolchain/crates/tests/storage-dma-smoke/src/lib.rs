#![no_std]
#![forbid(unsafe_code)]

use amiga::device::prelude::*;

#[amiga_device(name = "storage-dma-smoke.device", version = 1, revision = 0, unit = Storage, units = 3)]
mod storage {
    use amiga::device::{IOERR_ABORTED, IOERR_BADADDRESS, IOERR_OPENFAIL, MiggySdDma, Request};

    pub type Storage = MiggySdDma;

    #[on_open]
    pub fn open(number: u32) -> Option<Storage> {
        if number == 2 {
            MiggySdDma::open_cd()
        } else {
            MiggySdDma::open_sd(number)
        }
        .ok()
    }

    fn media(unit: &Storage, request: &mut Request) -> Result<(u32, Option<u16>), i8> {
        if unit.is_cd() {
            let cd = unit.cd_media_request(request)?;
            Ok((cd.sectors, Some(cd.generation)))
        } else {
            let mut worker = request.dma_worker().ok_or(IOERR_ABORTED)?;
            Ok((unit.sd_sectors(&mut worker)?, None))
        }
    }

    #[command(20)]
    pub fn sectors(unit: &Storage, request: &mut Request) -> Result<u32, i8> {
        Ok(media(unit, request)?.0)
    }

    #[command(CMD_READ)]
    pub fn read(unit: &mut Storage, request: &mut Request) -> Result<u32, i8> {
        let (sectors, generation) = media(unit, request)?;
        let scale = if generation.is_some() { 4 } else { 1 };
        request.read_blocks(512 * scale, sectors / scale, 1, |worker, first, output| {
            let sector = first.checked_mul(scale).ok_or(IOERR_BADADDRESS)?;
            unit.read_blocks_into(
                &mut worker.ok_or(IOERR_ABORTED)?,
                generation,
                sector,
                sectors,
                output,
            )?;
            Ok(output.len() as u32)
        })
    }

    #[command(TD_READ64)]
    pub fn legacy_read64(unit: &mut Storage, request: &mut Request) -> Result<u32, i8> {
        read(unit, request)
    }

    #[command(NSCMD_TD_READ64)]
    pub fn read64(unit: &mut Storage, request: &mut Request) -> Result<u32, i8> {
        read(unit, request)
    }

    #[command(ETD_READ)]
    pub fn extended_read(unit: &mut Storage, request: &mut Request) -> Result<u32, i8> {
        read(unit, request)
    }

    #[command(NSCMD_ETD_READ64)]
    pub fn extended_read64(unit: &mut Storage, request: &mut Request) -> Result<u32, i8> {
        read(unit, request)
    }

    #[command(TD_EJECT)]
    pub fn eject(unit: &Storage, request: &mut Request) -> Result<u32, i8> {
        if request.length()? == 0 {
            return Err(amiga::device::IOERR_NOCMD);
        }
        let mut worker = request.dma_worker().ok_or(IOERR_ABORTED)?;
        Ok(u32::from(!unit.eject_cd(&mut worker)?))
    }

    // Exercise the real CD write-protection path without exposing SD writes.
    #[command(CMD_WRITE)]
    pub fn write(unit: &mut Storage, request: &mut Request) -> Result<u32, i8> {
        if !unit.is_cd() {
            return Err(IOERR_OPENFAIL);
        }
        let (sectors, _) = media(unit, request)?;
        request.write_blocks(2048, sectors / 4, 0, |worker, first, input| {
            unit.write_blocks(&mut worker.ok_or(IOERR_ABORTED)?, first * 4, sectors, input)?;
            Ok(input.len() as u32)
        })
    }
}
