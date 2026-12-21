//! Checked views onto the NDK HD_SCSICMD request.
use super::{DmaWorker, Request};
use crate::resident::MiggySdDma;
use amiga_sys::types as t;
use core::{
    mem::{MaybeUninit, size_of},
    ptr, slice,
};

/// Output may initially be uninitialized. Only bytes written by the driver
/// can be reported as returned data. Writes append and preserve the tail.
pub struct ScsiOutput<'a> {
    buffer: &'a mut [MaybeUninit<u8>],
    written: &'a mut usize,
}

impl ScsiOutput<'_> {
    /// Bytes still available to append.
    pub fn remaining(&self) -> usize {
        self.buffer.len() - *self.written
    }

    /// Append an initialized control or sense reply.
    pub fn write(&mut self, bytes: &[u8]) -> Result<(), i8> {
        if bytes.len() > self.remaining() {
            return Err(t::IOERR_BADLENGTH as i8);
        }
        let start = *self.written;
        let end = start + bytes.len();
        self.buffer[start..end].write_copy_of_slice(bytes);
        *self.written = end;
        Ok(())
    }

    /// Initialize exactly `length` bytes for a driver that needs mutable bytes.
    pub fn append_zeroed(&mut self, length: usize) -> Result<&mut [u8], i8> {
        if length > self.remaining() {
            return Err(t::IOERR_BADLENGTH as i8);
        }
        let start = *self.written;
        *self.written += length;
        let output = &mut self.buffer[start..*self.written];
        // SAFETY: every byte of the returned prefix is initialized here.
        unsafe {
            ptr::write_bytes(output.as_mut_ptr(), 0, length);
            Ok(slice::from_raw_parts_mut(
                output.as_mut_ptr().cast(),
                length,
            ))
        }
    }

    /// Read transport sectors directly into the caller's output buffer.
    pub fn read_sectors(
        &mut self,
        device: &mut MiggySdDma,
        worker: &mut DmaWorker<'_>,
        generation: Option<u16>,
        first: u32,
        capacity: u32,
        sectors: u32,
    ) -> Result<(), i8> {
        let bytes = sectors.checked_mul(512).ok_or(t::IOERR_BADLENGTH as i8)? as usize;
        if bytes > self.remaining() {
            return Err(t::IOERR_BADLENGTH as i8);
        }
        let start = *self.written;
        device.read_blocks_into(
            worker,
            generation,
            first,
            capacity,
            &mut self.buffer[start..start + bytes],
        )?;
        *self.written += bytes;
        Ok(())
    }
}

/// NDK sense format requested on a check condition.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScsiAutoSense {
    /// No automatic sense transfer.
    None,
    /// Standard extended sense, bounded by scsi_SenseLength.
    Extended,
    /// Four-byte non-extended sense.
    Legacy,
}

/// Input fields shared by both directions of the SCSI data phase.
pub struct ScsiCommand<'a> {
    /// Initialized command descriptor bytes.
    pub bytes: &'a [u8],
    /// Requested automatic sense format.
    pub autosense: ScsiAutoSense,
}

/// Data direction as seen by the device.
pub enum ScsiData<'a> {
    /// The caller provided initialized input.
    ToDevice(&'a [u8]),
    /// The device supplies the output.
    FromDevice(ScsiOutput<'a>),
}

/// Completion counts and both status layers. The SDK derives scsi_SenseActual
/// from the sense bytes written by the handler.
pub struct ScsiCompletion {
    /// Exec io_Error, zero on success.
    pub io_error: i8,
    /// Status byte returned by the SCSI target.
    pub status: u8,
    /// Command bytes consumed.
    pub command_actual: usize,
    /// Data bytes transferred. Read completions may report only initialized output.
    pub data_actual: usize,
}

#[derive(Clone, Copy)]
struct Region {
    ptr: *mut u8,
    len: usize,
}

impl Region {
    fn new(ptr: *mut u8, len: usize) -> Result<Self, i8> {
        if len == 0 {
            return Ok(Self {
                ptr: ptr::NonNull::dangling().as_ptr(),
                len,
            });
        }
        if len > isize::MAX as usize {
            return Err(t::IOERR_BADLENGTH as i8);
        }
        if ptr.is_null() || (ptr as usize).checked_add(len).is_none() {
            return Err(t::IOERR_BADADDRESS as i8);
        }
        Ok(Self { ptr, len })
    }

    fn overlaps(self, other: Self) -> bool {
        let a = self.ptr as usize;
        let b = other.ptr as usize;
        self.len != 0 && other.len != 0 && a < b + other.len && b < a + self.len
    }

    unsafe fn output<'a>(self, written: &'a mut usize) -> ScsiOutput<'a> {
        // SAFETY: caller checked disjointness and holds the exclusive Exec request.
        ScsiOutput {
            buffer: unsafe { slice::from_raw_parts_mut(self.ptr.cast(), self.len) },
            written,
        }
    }
}

impl Request<'_> {
    /// Handle one direct SCSI command. Exec callers must own every nonempty
    /// advertised region until the reply. Disabled sense fields are ignored.
    pub fn scsi(
        &mut self,
        handle: impl FnOnce(
            ScsiCommand<'_>,
            &mut ScsiData<'_>,
            &mut ScsiOutput<'_>,
            Option<DmaWorker<'_>>,
        ) -> Result<ScsiCompletion, i8>,
    ) -> Result<(), i8> {
        if self.command() != t::HD_SCSICMD as u16 {
            return Err(t::IOERR_NOCMD as i8);
        }
        let standard = self.standard().ok_or(t::IOERR_BADLENGTH as i8)?;
        let (_, address, len) = self.payload()?;
        // SAFETY: standard() checked io_Actual and the declared request header.
        unsafe { (*standard).io_Actual = 0 };
        if len < size_of::<t::SCSICmd>() {
            return Err(t::IOERR_BADLENGTH as i8);
        }
        let header_len =
            unsafe { (*self.io).io_Message.mn_Length as usize }.max(size_of::<t::IOStdReq>());
        let header = Region::new(self.io.cast(), header_len)?;
        let outer = Region::new(address, size_of::<t::SCSICmd>())?;
        if outer.overlaps(header) {
            return Err(t::IOERR_BADADDRESS as i8);
        }
        let raw = address.cast::<t::SCSICmd>();
        // SAFETY: read only input fields, unaligned. Output fields and unused
        // sense fields may be uninitialized on entry.
        let (cmd, data, sense, flags, autosense) = unsafe {
            let flags = (&raw const (*raw).scsi_Flags).read_unaligned();
            let n = (&raw const (*raw).scsi_CmdLength).read_unaligned() as usize;
            if n == 0 {
                return Err(t::IOERR_BADLENGTH as i8);
            }
            let cmd = Region::new((&raw const (*raw).scsi_Command).read_unaligned(), n)?;
            let len = (&raw const (*raw).scsi_Length).read_unaligned() as usize;
            let data = Region::new(
                if len == 0 {
                    ptr::null_mut()
                } else {
                    (&raw const (*raw).scsi_Data).read_unaligned().cast()
                },
                len,
            )?;
            let autosense = match flags & t::SCSIF_OLDAUTOSENSE as u8 {
                f if f == t::SCSIF_OLDAUTOSENSE as u8 => ScsiAutoSense::Legacy,
                f if f == t::SCSIF_AUTOSENSE as u8 => ScsiAutoSense::Extended,
                _ => ScsiAutoSense::None,
            };
            let sense = if autosense != ScsiAutoSense::None {
                let n = (&raw const (*raw).scsi_SenseLength).read_unaligned() as usize;
                if !(4..=255).contains(&n) {
                    return Err(t::IOERR_BADLENGTH as i8);
                }
                let cap = if autosense == ScsiAutoSense::Legacy {
                    4
                } else {
                    n
                };
                Region::new((&raw const (*raw).scsi_SenseData).read_unaligned(), cap)?
            } else {
                Region::new(ptr::null_mut(), 0)?
            };
            (cmd, data, sense, flags, autosense)
        };
        for (i, region) in [cmd, data, sense].into_iter().enumerate() {
            if region.overlaps(header)
                || region.overlaps(outer)
                || [cmd, data, sense][..i]
                    .iter()
                    .any(|&other| region.overlaps(other))
            {
                return Err(t::IOERR_BADADDRESS as i8);
            }
        }
        let reading = flags & t::SCSIF_READ as u8 != 0;
        let (mut produced, mut sensed) = (0, 0);
        // SAFETY: all live regions are disjoint. Exec lends CDB and write data
        // initialized, while read data and sense can be fresh output storage.
        let result = unsafe {
            (&raw mut (*raw).scsi_Actual).write_unaligned(0);
            (&raw mut (*raw).scsi_CmdActual).write_unaligned(0);
            (&raw mut (*raw).scsi_SenseActual).write_unaligned(0);
            (&raw mut (*raw).scsi_Status).write_unaligned(0);
            let cdb = slice::from_raw_parts(cmd.ptr.cast_const(), cmd.len);
            let mut phase = if reading {
                ScsiData::FromDevice(data.output(&mut produced))
            } else {
                ScsiData::ToDevice(slice::from_raw_parts(data.ptr.cast_const(), data.len))
            };
            handle(
                ScsiCommand {
                    bytes: cdb,
                    autosense,
                },
                &mut phase,
                &mut sense.output(&mut sensed),
                self.dma_worker(),
            )?
        };
        if result.command_actual > cmd.len
            || result.data_actual > if reading { produced } else { data.len }
        {
            return Err(t::IOERR_BADLENGTH as i8);
        }
        // SAFETY: all three buffer borrows ended; counts fit the ABI widths.
        unsafe {
            (&raw mut (*raw).scsi_Actual).write_unaligned(result.data_actual as u32);
            (&raw mut (*raw).scsi_CmdActual).write_unaligned(result.command_actual as u16);
            (&raw mut (*raw).scsi_SenseActual).write_unaligned(sensed as u16);
            (&raw mut (*raw).scsi_Status).write_unaligned(result.status);
            if result.io_error == 0 {
                (*standard).io_Actual = size_of::<t::SCSICmd>() as u32;
            }
        }
        if result.io_error == 0 {
            Ok(())
        } else {
            Err(result.io_error)
        }
    }
}
