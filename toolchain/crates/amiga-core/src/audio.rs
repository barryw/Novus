//! Paula's four sound channels through `audio.device`.
//!
//! [`Paula`] allocates channels the way the system expects, so programs
//! share them: a sound of higher precedence may take a channel, and the
//! program is told ([`Status::Stolen`]). [`Sample`]s are 8-bit signed PCM in
//! chip RAM; nothing here decodes a file format.
//!
//! A program learns that sounds have finished by waiting for
//! [`Paula::signal`] alongside its other signals, then calling
//! [`Paula::finished`]; or it blocks in [`Paula::wait_finished`].
//!
//! ```ignore
//! use amiga_core::audio::{Channels, Paula, Play, Sample};
//! let mut paula = Paula::open(Channels::One, 0)?;
//! let voice = paula.voices().first().unwrap();
//! let beep = Sample::copy(&square_wave, 8_000)?;
//! paula.play(voice, &beep, Play::default())?;
//! paula.wait_finished();
//! ```
//!
//! A `Paula` that is never dropped, after a panic for example, is closed at
//! process exit: its sounds stop and its channels are freed.
//!
//! There is no pause. `audio.device`'s `CMD_STOP` and `CMD_START` do not
//! continue a sound where it stopped: on FS-UAE with Kickstart 3.2 a
//! two-second sound stopped after half a second ended 0.15 seconds after
//! `CMD_START`.

use crate::Chip;
use crate::display::Resource;
use alloc::boxed::Box;
#[cfg(feature = "std")]
use alloc::rc::Rc;
#[cfg(feature = "std")]
use alloc::vec::Vec;
use amiga_sys::{self as sys, exec, types as t};
use amiga_sys::exit::{Parent, Reserved, Tracked};
use core::fmt;
use core::mem::size_of;
use core::ptr::null_mut;

/// The most bytes one sample can hold: what Paula plays in one go.
pub const MAX_SAMPLE_BYTES: usize = 131_072;

/// The shortest period `audio.device` accepts, the fastest rate.
const MIN_PERIOD: u32 = 124;
const MAX_PERIOD: u32 = 65_535;
/// Paula's clock on a PAL machine, if Exec does not say.
const PAL_CLOCK: u32 = 3_546_895;

/// Why an audio operation failed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum AudioError {
    /// `audio.device` could not be opened, or its port or requests created.
    Unavailable,
    /// Every combination of channels asked for is held by programs of equal
    /// or higher precedence.
    Busy,
    /// A program of higher precedence took the channel.
    Stolen,
    /// The voice is not one of this `Paula`'s.
    NotAllocated,
    /// A sample must hold an even number of bytes, from 2 to
    /// [`MAX_SAMPLE_BYTES`].
    Length,
    /// Volumes run from 0 to 64.
    Volume,
    /// The rate is zero, or slower than Paula can play.
    Rate,
    /// `Repeat::Times(0)`.
    Repeat,
    /// Not enough chip RAM.
    NoMemory,
}

impl fmt::Display for AudioError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Unavailable => "audio.device is not available",
            Self::Busy => "the sound channels are in use",
            Self::Stolen => "another program took the sound channel",
            Self::NotAllocated => "the sound channel is not allocated",
            Self::Length => "a sample must hold an even number of bytes, from 2 to 131072",
            Self::Volume => "volume must be from 0 to 64",
            Self::Rate => "the sample rate is too low",
            Self::Repeat => "a sound must play at least once",
            Self::NoMemory => "not enough chip memory",
        })
    }
}

#[cfg(feature = "std")]
impl std::error::Error for AudioError {}

/// Which speaker a channel feeds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    /// Channels 0 and 3.
    Left,
    /// Channels 1 and 2.
    Right,
}

/// One of Paula's channels, 0 to 3.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Voice(u8);

impl Voice {
    /// Channel `index`, if it is 0 to 3.
    pub const fn new(index: u8) -> Option<Voice> {
        if index < 4 { Some(Voice(index)) } else { None }
    }

    /// The channel number, 0 to 3.
    pub const fn index(self) -> u8 {
        self.0
    }

    /// The speaker the channel feeds.
    pub const fn side(self) -> Side {
        if self.0 == 0 || self.0 == 3 { Side::Left } else { Side::Right }
    }

    const fn bit(self) -> u8 {
        1 << self.0
    }
}

/// A set of voices.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Voices(u8);

impl Voices {
    /// Whether `voice` is in the set.
    pub const fn contains(self, voice: Voice) -> bool {
        self.0 & voice.bit() != 0
    }

    /// Whether the set is empty.
    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }

    /// How many voices the set holds.
    pub const fn len(self) -> usize {
        self.0.count_ones() as usize
    }

    /// The lowest-numbered voice in the set.
    pub fn first(self) -> Option<Voice> {
        self.iter().next()
    }

    /// The voices in channel order.
    pub fn iter(self) -> impl Iterator<Item = Voice> {
        (0..4).filter(move |index| self.0 & 1 << index != 0).map(Voice)
    }
}

/// The channels to allocate.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Channels {
    /// Any one channel.
    One,
    /// One channel on the left.
    Left,
    /// One channel on the right.
    Right,
    /// One channel on each side.
    Stereo,
    /// All four.
    All,
}

impl Channels {
    /// The combinations `ADCMD_ALLOCATE` tries, in order.
    fn combinations(self) -> &'static [u8] {
        match self {
            Self::One => &[1, 2, 4, 8],
            Self::Left => &[1, 8],
            Self::Right => &[2, 4],
            Self::Stereo => &[3, 5, 10, 12],
            Self::All => &[15],
        }
    }
}

/// 8-bit signed PCM in chip RAM, with the rate it was recorded at. Cloning
/// shares the data.
#[derive(Clone)]
pub struct Sample {
    data: Data,
    rate: u32,
}

#[derive(Clone)]
enum Data {
    Static(&'static Chip<[i8]>),
    #[cfg(feature = "std")]
    Owned(Rc<Vec<i8, std::os::amigaos::memory::Chip>>),
}

fn check_length(length: usize) -> Result<(), AudioError> {
    if length < 2 || length > MAX_SAMPLE_BYTES || length % 2 != 0 {
        return Err(AudioError::Length);
    }
    Ok(())
}

impl Sample {
    /// A sample declared with [`chip!`](crate::chip!), recorded at `rate`
    /// Hz. Its length must be even, from 2 to [`MAX_SAMPLE_BYTES`].
    pub fn from_chip(data: &'static Chip<[i8]>, rate: u32) -> Result<Sample, AudioError> {
        check_length(data.as_ptr().len())?;
        if rate == 0 {
            return Err(AudioError::Rate);
        }
        Ok(Sample { data: Data::Static(data), rate })
    }

    /// Copies `pcm`, recorded at `rate` Hz, into chip RAM. An odd length
    /// gains a silent byte; the result must hold at most
    /// [`MAX_SAMPLE_BYTES`].
    #[cfg(feature = "std")]
    pub fn copy(pcm: &[i8], rate: u32) -> Result<Sample, AudioError> {
        let length = pcm.len() + pcm.len() % 2;
        check_length(length)?;
        if rate == 0 {
            return Err(AudioError::Rate);
        }
        let mut data = Vec::new_in(std::os::amigaos::memory::Chip);
        data.try_reserve_exact(length).map_err(|_| AudioError::NoMemory)?;
        data.extend_from_slice(pcm);
        data.resize(length, 0);
        Ok(Sample { data: Data::Owned(Rc::new(data)), rate })
    }

    /// Bytes, which are also sample frames.
    pub fn len(&self) -> usize {
        match &self.data {
            Data::Static(data) => data.as_ptr().len(),
            #[cfg(feature = "std")]
            Data::Owned(data) => data.len(),
        }
    }

    /// Never true: a sample holds at least 2 bytes.
    pub fn is_empty(&self) -> bool {
        false
    }

    /// The rate it was recorded at, in Hz.
    pub fn rate(&self) -> u32 {
        self.rate
    }

    /// Whether Exec reports the data in chip RAM, as Paula needs.
    pub fn in_chip_ram(&self) -> bool {
        // SAFETY: TypeOfMem only looks the address up in Exec's memory list.
        let attributes = unsafe { exec::TypeOfMem(sys::exec_base(), self.address().cast()) };
        attributes & t::MEMF_CHIP != 0
    }

    fn address(&self) -> *mut u8 {
        match &self.data {
            Data::Static(data) => data.as_ptr().cast(),
            #[cfg(feature = "std")]
            Data::Owned(data) => data.as_ptr().cast_mut().cast(),
        }
    }
}

/// How many times a sound plays.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Repeat {
    /// Once.
    Once,
    /// This many times, 1 to 65535.
    Times(u16),
    /// Until stopped.
    Forever,
}

/// How to play a sample.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Play {
    /// 0 (silent) to 64 (loudest), linear.
    pub volume: u8,
    /// The rate in Hz; `None` plays at the sample's own rate. Rates faster
    /// than Paula can play are played at its fastest.
    pub rate: Option<u32>,
    /// How many times it plays.
    pub repeat: Repeat,
}

impl Default for Play {
    /// Loudest, at the sample's rate, once.
    fn default() -> Play {
        Play { volume: 64, rate: None, repeat: Repeat::Once }
    }
}

/// What a voice is doing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    /// Silent.
    Idle,
    /// Playing.
    Playing,
    /// Another program took the channel; this `Paula` cannot use it again.
    Stolen,
}

/// What a channel is playing.
struct Slot {
    /// This channel's write request; null if the channel is not allocated.
    request: *mut t::IOAudio,
    /// A write is outstanding.
    busy: bool,
    /// Holds the data while Paula reads it.
    sample: Option<Sample>,
    period: u16,
    volume: u16,
}

/// Everything `audio.device` holds for a `Paula`, at an address that does
/// not move, so that exit cleanup can find it.
pub(crate) struct Inner {
    /// Receives finished writes; its signal is [`Paula::signal`].
    writes: *mut t::MsgPort,
    /// Receives the synchronous control commands, so that waiting for one
    /// never takes a finished write's signal.
    control_port: *mut t::MsgPort,
    /// The request `OpenDevice` filled; used for control commands.
    control: *mut t::IOAudio,
    opened: bool,
    allocated: u8,
    stolen: u8,
    /// Voices that finished since [`Paula::finished`] last reported.
    ended: u8,
    slots: [Slot; 4],
    /// Paula's clock in Hz: the colour clock.
    clock: u32,
}

impl Inner {
    /// Stops every sound and frees the channels and the device. Safe to
    /// call twice.
    fn release(&mut self) {
        let exec = sys::exec_base();
        // SAFETY: every pointer is null or was created here and is freed once.
        unsafe {
            for slot in &mut self.slots {
                if slot.busy {
                    exec::AbortIO(exec, slot.request.cast());
                    exec::WaitIO(exec, slot.request.cast());
                    slot.busy = false;
                }
                slot.sample = None;
            }
            if self.opened {
                // CloseDevice frees the channels in io_Unit that still carry
                // this allocation key; stolen ones carry another program's.
                (*self.control).ioa_Request.io_Unit = self.allocated as usize as *mut t::Unit;
                exec::CloseDevice(exec, self.control.cast());
                self.opened = false;
            }
            for slot in &mut self.slots {
                if !slot.request.is_null() {
                    exec::DeleteIORequest(exec, slot.request.cast());
                    slot.request = null_mut();
                }
            }
            if !self.control.is_null() {
                exec::DeleteIORequest(exec, self.control.cast());
                self.control = null_mut();
            }
            for port in [&mut self.writes, &mut self.control_port] {
                if !port.is_null() {
                    exec::DeleteMsgPort(exec, *port);
                    *port = null_mut();
                }
            }
        }
    }
}

impl Drop for Inner {
    fn drop(&mut self) {
        self.release();
    }
}

/// Closes a `Paula` that was never dropped, at process exit.
///
/// # Safety
/// `inner` is a live `Inner` that nothing else uses.
pub(crate) unsafe fn release_leaked(inner: *mut Inner) {
    // SAFETY: the caller's contract.
    unsafe { (*inner).release() }
}

/// Channels allocated from `audio.device`, each playing one sample at a
/// time. Freed when dropped.
pub struct Paula {
    // Field order releases device state before the Box is freed.
    _held: Tracked<Resource>,
    inner: Box<Inner>,
}

impl Paula {
    /// Allocates `channels` at `precedence` (-128 to 127): a program of
    /// higher precedence may take them, and they can be taken from programs
    /// of lower precedence. Fails with [`AudioError::Busy`] at once rather
    /// than wait.
    pub fn open(channels: Channels, precedence: i8) -> Result<Paula, AudioError> {
        let node = Reserved::<Resource>::new().ok_or(AudioError::NoMemory)?;
        let exec = sys::exec_base();
        // SAFETY: ExecBase is always valid; ex_EClockFrequency exists from V36.
        let eclock = unsafe { (*exec).ex_EClockFrequency };
        let slot = || Slot { request: null_mut(), busy: false, sample: None, period: 0, volume: 0 };
        let mut inner = Box::new(Inner {
            writes: null_mut(),
            control_port: null_mut(),
            control: null_mut(),
            opened: false,
            allocated: 0,
            stolen: 0,
            ended: 0,
            slots: [slot(), slot(), slot(), slot()],
            clock: if eclock == 0 { PAL_CLOCK } else { eclock * 5 },
        });
        // SAFETY: inner stays at this heap address until the listed state
        // releases its partial or complete device setup.
        let held = unsafe { node.list(Resource::Audio(&raw mut *inner), Parent::NONE) };
        let combinations = channels.combinations();
        // SAFETY: each resource is stored in `inner` as soon as it exists, so
        // dropping `inner` on an early return frees it.
        unsafe {
            inner.writes = exec::CreateMsgPort(exec);
            inner.control_port = exec::CreateMsgPort(exec);
            if inner.writes.is_null() || inner.control_port.is_null() {
                return Err(AudioError::Unavailable);
            }
            let request_bytes = size_of::<t::IOAudio>() as u32;
            inner.control = exec::CreateIORequest(exec, inner.control_port, request_bytes).cast();
            if inner.control.is_null() {
                return Err(AudioError::Unavailable);
            }
            let control = &mut *inner.control;
            control.ioa_Request.io_Message.mn_Node.ln_Pri = precedence;
            control.ioa_AllocKey = 0;
            control.ioa_Data = combinations.as_ptr().cast_mut();
            control.ioa_Length = combinations.len() as u32;
            let error = exec::OpenDevice(exec, sys::types::AUDIONAME.as_ptr(), 0, inner.control.cast(), 0);
            if error != 0 {
                return Err(if error as i32 == t::ADIOERR_ALLOCFAILED { AudioError::Busy } else { AudioError::Unavailable });
            }
            inner.opened = true;
            inner.allocated = (*inner.control).ioa_Request.io_Unit as usize as u8 & 15;
            for index in 0..4 {
                if inner.allocated & 1 << index == 0 {
                    continue;
                }
                let request = exec::CreateIORequest(exec, inner.writes, request_bytes).cast::<t::IOAudio>();
                if request.is_null() {
                    return Err(AudioError::Unavailable);
                }
                inner.slots[index].request = request;
                (*request).ioa_Request.io_Device = (*inner.control).ioa_Request.io_Device;
                (*request).ioa_Request.io_Unit = (1usize << index) as *mut t::Unit;
                (*request).ioa_AllocKey = (*inner.control).ioa_AllocKey;
            }
        }
        Ok(Paula { _held: held, inner })
    }

    /// The voices allocated.
    pub fn voices(&self) -> Voices {
        Voices(self.inner.allocated)
    }

    /// Paula's clock in Hz: 3546895 on a PAL machine, 3579545 on NTSC.
    pub fn clock(&self) -> u32 {
        self.inner.clock
    }

    /// The rate Paula plays at when asked for `rate` Hz, or
    /// [`AudioError::Rate`] if it is zero or too slow. Rates are rounded to
    /// the nearest period Paula has; the fastest is about 28.6 kHz.
    pub fn rate_for(&self, rate: u32) -> Result<u32, AudioError> {
        Ok(self.inner.clock / self.period(rate)? as u32)
    }

    fn period(&self, rate: u32) -> Result<u16, AudioError> {
        if rate == 0 {
            return Err(AudioError::Rate);
        }
        let period = (self.inner.clock + rate / 2) / rate;
        if period > MAX_PERIOD {
            return Err(AudioError::Rate);
        }
        Ok(period.max(MIN_PERIOD) as u16)
    }

    /// The bit for `voice`, if it can be used.
    fn usable(&mut self, voice: Voice) -> Result<u8, AudioError> {
        self.drain();
        let bit = voice.bit();
        if self.inner.allocated & bit == 0 {
            return Err(AudioError::NotAllocated);
        }
        if self.inner.stolen & bit != 0 {
            return Err(AudioError::Stolen);
        }
        Ok(bit)
    }

    /// Runs a synchronous control command on the voices in `bits`.
    fn command(&mut self, command: u32, bits: u8, period: u16, volume: u16) -> Result<(), AudioError> {
        let control = self.inner.control;
        // SAFETY: the control request is open and idle: every command on it is
        // synchronous and waited for here.
        let error = unsafe {
            (*control).ioa_Request.io_Command = command as u16;
            (*control).ioa_Request.io_Flags = 0;
            (*control).ioa_Request.io_Unit = bits as usize as *mut t::Unit;
            (*control).ioa_Period = period;
            (*control).ioa_Volume = volume;
            exec::DoIO(sys::exec_base(), control.cast())
        };
        match error as i32 {
            0 => Ok(()),
            t::ADIOERR_NOALLOCATION => {
                self.inner.stolen |= bits;
                Err(AudioError::Stolen)
            }
            _ => Err(AudioError::Unavailable),
        }
    }

    /// Plays `sample` on `voice`, in place of anything it was playing (which
    /// does not count as finished). Returns the rate it plays at. The
    /// `Paula` holds the sample until it finishes.
    pub fn play(&mut self, voice: Voice, sample: &Sample, play: Play) -> Result<u32, AudioError> {
        let bit = self.usable(voice)?;
        if play.volume > 64 {
            return Err(AudioError::Volume);
        }
        let period = self.period(play.rate.unwrap_or(sample.rate))?;
        let cycles = match play.repeat {
            Repeat::Once => 1,
            Repeat::Times(0) => return Err(AudioError::Repeat),
            Repeat::Times(times) => times,
            Repeat::Forever => 0,
        };
        self.stop(voice);
        let exec = sys::exec_base();
        let slot = &mut self.inner.slots[voice.0 as usize];
        let request = slot.request;
        // SAFETY: the request is idle (stopped above), and the sample's data
        // stays alive in the slot until the write is replied.
        let refused = unsafe {
            let io = &mut *request;
            io.ioa_Request.io_Command = t::CMD_WRITE as u16;
            io.ioa_Request.io_Flags = t::ADIOF_PERVOL as u8;
            io.ioa_Data = sample.address();
            io.ioa_Length = sample.len() as u32;
            io.ioa_Period = period;
            io.ioa_Volume = play.volume as u16;
            io.ioa_Cycles = cycles;
            // Not SendIO: it clears io_Flags, and without ADIOF_PERVOL the
            // channel keeps its old period and volume (zero after a reset).
            // IOF_QUICK is clear, so the device always replies.
            sys::alib::BeginIO(request.cast());
            // A write the device refuses is replied at once; a write it takes
            // is replied when it has played.
            if exec::CheckIO(exec, request.cast()).is_null() {
                None
            } else {
                exec::WaitIO(exec, request.cast());
                Some((*request).ioa_Request.io_Error)
            }
        };
        match refused {
            None => {
                slot.busy = true;
                slot.sample = Some(sample.clone());
                slot.period = period;
                slot.volume = play.volume as u16;
                Ok(self.inner.clock / period as u32)
            }
            // Played already: a sample shorter than the time SendIO took.
            Some(0) => {
                self.inner.ended |= bit;
                Ok(self.inner.clock / period as u32)
            }
            Some(_) => {
                self.inner.stolen |= bit;
                Err(AudioError::Stolen)
            }
        }
    }

    /// Stops `voice` at once. A stopped sound does not count as finished.
    /// Does nothing to a silent or stolen voice.
    pub fn stop(&mut self, voice: Voice) {
        let slot = &mut self.inner.slots[voice.0 as usize];
        if slot.busy {
            let exec = sys::exec_base();
            // SAFETY: the write is outstanding; WaitIO takes its reply off the port.
            unsafe {
                exec::AbortIO(exec, slot.request.cast());
                exec::WaitIO(exec, slot.request.cast());
            }
            slot.busy = false;
            slot.sample = None;
        }
    }

    /// Changes the volume of what `voice` is playing, 0 to 64.
    pub fn set_volume(&mut self, voice: Voice, volume: u8) -> Result<(), AudioError> {
        let bit = self.usable(voice)?;
        if volume > 64 {
            return Err(AudioError::Volume);
        }
        let period = self.inner.slots[voice.0 as usize].period;
        self.command(t::ADCMD_PERVOL, bit, period, volume as u16)?;
        self.inner.slots[voice.0 as usize].volume = volume as u16;
        Ok(())
    }

    /// Changes the rate of what `voice` is playing; returns the rate it now
    /// plays at.
    pub fn set_rate(&mut self, voice: Voice, rate: u32) -> Result<u32, AudioError> {
        let bit = self.usable(voice)?;
        let period = self.period(rate)?;
        let volume = self.inner.slots[voice.0 as usize].volume;
        self.command(t::ADCMD_PERVOL, bit, period, volume)?;
        self.inner.slots[voice.0 as usize].period = period;
        Ok(self.inner.clock / period as u32)
    }

    /// What `voice` is doing.
    pub fn status(&mut self, voice: Voice) -> Status {
        self.drain();
        let bit = voice.bit();
        if self.inner.stolen & bit != 0 {
            Status::Stolen
        } else if self.inner.slots[voice.0 as usize].busy {
            Status::Playing
        } else {
            Status::Idle
        }
    }

    /// The signal that a sound has finished: wait for it with the program's
    /// other signals, then call [`finished`](Self::finished).
    pub fn signal(&self) -> u32 {
        // SAFETY: the port lives as long as the Paula.
        1 << unsafe { (*self.inner.writes).mp_SigBit }
    }

    /// The voices whose sounds finished, or were stolen, since the last
    /// call.
    pub fn finished(&mut self) -> Voices {
        self.drain();
        Voices(core::mem::take(&mut self.inner.ended))
    }

    /// Waits until a sound finishes and returns [`finished`](Self::finished);
    /// returns at once if nothing is playing.
    pub fn wait_finished(&mut self) -> Voices {
        loop {
            let finished = self.finished();
            if !finished.is_empty() || self.inner.slots.iter().all(|slot| !slot.busy) {
                return finished;
            }
            // SAFETY: waiting on our own port's signal.
            unsafe { exec::Wait(sys::exec_base(), self.signal()) };
        }
    }

    /// Takes the replies of finished writes off the port.
    fn drain(&mut self) {
        let exec = sys::exec_base();
        loop {
            // SAFETY: only this Paula's write requests are replied to the port.
            let message = unsafe { exec::GetMsg(exec, self.inner.writes) };
            if message.is_null() {
                return;
            }
            let request = message.cast::<t::IOAudio>();
            let Some(index) = self.inner.slots.iter().position(|slot| slot.request == request) else {
                continue;
            };
            let slot = &mut self.inner.slots[index];
            slot.busy = false;
            slot.sample = None;
            // A write ends the same way whether it played out or its channel
            // was taken, so ask whether the channel is still ours. CMD_CLEAR
            // does nothing to a channel it is given the key of; `command`
            // marks the channel stolen if the key no longer fits.
            let _ = self.command(t::CMD_CLEAR, 1 << index, 0, 0);
            self.inner.ended |= 1 << index;
        }
    }
}
