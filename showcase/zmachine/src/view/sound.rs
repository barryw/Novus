//! Sound effects from a Blorb file on a [`Speaker`]: the story's sounds
//! decoded from AIFF as they are needed, and the two bleeps.

use super::blorb::{Blorb, Sound};
use crate::engine::Sounds;
use crate::host::Speaker;
use std::rc::Rc;

/// The bleeps' rate: 8 kHz, which every speaker here plays.
const BLEEP_RATE: u32 = 8000;

pub struct Effects<'s> {
    speaker: Option<Box<dyn Speaker + 's>>,
    blorb: Option<Rc<Blorb>>,
    /// The sounds the speaker holds.
    loaded: Vec<u16>,
}

impl<'s> Effects<'s> {
    /// Sounds from `blorb` on `speaker`; silent without a speaker.
    pub fn new(speaker: Option<Box<dyn Speaker + 's>>, blorb: Option<Rc<Blorb>>) -> Effects<'s> {
        Effects {
            speaker,
            blorb,
            loaded: Vec::new(),
        }
    }

    /// Loads sound `number` into the speaker if it is not there; false if
    /// it cannot be.
    fn load(&mut self, number: u16) -> bool {
        let Some(speaker) = &mut self.speaker else {
            return false;
        };
        if self.loaded.contains(&number) {
            return true;
        }
        let sound = match number {
            1 | 2 => Some(bleep(number == 1)),
            _ => self.blorb.as_ref().and_then(|blorb| blorb.sound(number)),
        };
        let loaded =
            sound.is_some_and(|sound| speaker.load(number, &sound.pcm, sound.rate).is_ok());
        if loaded {
            self.loaded.push(number);
        }
        loaded
    }
}

/// A tenth of a second of square wave: 1000 Hz for the high bleep, 250 Hz
/// for the low.
fn bleep(high: bool) -> Sound {
    let half = if high { 4 } else { 16 };
    let pcm = (0..BLEEP_RATE as usize / 10)
        .map(|i| if i / half % 2 == 0 { 64 } else { -64 })
        .collect();
    Sound {
        pcm,
        rate: BLEEP_RATE,
    }
}

impl Sounds for Effects<'_> {
    fn available(&self) -> bool {
        self.speaker.is_some() && self.blorb.as_ref().is_some_and(|blorb| blorb.has_sounds())
    }

    fn bleep(&mut self, number: u16) {
        if self.load(number) {
            self.speaker
                .as_mut()
                .map(|speaker| speaker.play(number, 8, Some(1)));
        }
    }

    fn prepare(&mut self, number: u16) {
        self.load(number);
    }

    fn start(&mut self, number: u16, volume: u8, plays: Option<u16>) -> bool {
        self.load(number)
            && self
                .speaker
                .as_mut()
                .is_some_and(|speaker| speaker.play(number, volume, plays))
    }

    fn stop(&mut self) {
        if let Some(speaker) = &mut self.speaker {
            speaker.stop();
        }
    }

    fn finish_with(&mut self, number: u16) {
        if let (Some(speaker), true) = (&mut self.speaker, self.loaded.contains(&number)) {
            self.loaded.retain(|&loaded| loaded != number);
            speaker.unload(number);
        }
    }

    fn loops(&self, number: u16) -> bool {
        self.blorb.as_ref().is_some_and(|blorb| blorb.loops(number))
    }

    fn ended(&mut self) -> bool {
        self.speaker.as_mut().is_some_and(|speaker| speaker.ended())
    }
}
