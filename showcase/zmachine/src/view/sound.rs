//! Sound effects from a Blorb file on a [`Speaker`]: the story's sounds
//! decoded from AIFF as they are needed, and the two bleeps.

use super::blorb::{Blorb, Sound};
use crate::engine::Sounds;
use crate::host::Speaker;
use std::rc::Rc;
use std::time::{Duration, Instant};

/// The bleeps' rate: 8 kHz, which every speaker here plays.
const BLEEP_RATE: u32 = 8000;

pub struct Effects<'s> {
    speaker: Option<Box<dyn Speaker + 's>>,
    blorb: Option<Rc<Blorb>>,
    /// The sounds the speaker holds, with how long each plays.
    loaded: Vec<(u16, Duration)>,
    /// When the sound playing will have played once through.
    playing: Option<Instant>,
}

impl<'s> Effects<'s> {
    /// Sounds from `blorb` on `speaker`; silent without a speaker.
    pub fn new(speaker: Option<Box<dyn Speaker + 's>>, blorb: Option<Rc<Blorb>>) -> Effects<'s> {
        Effects {
            speaker,
            blorb,
            loaded: Vec::new(),
            playing: None,
        }
    }

    /// Loads sound `number` into the speaker if it is not there; false if
    /// it cannot be.
    fn load(&mut self, number: u16) -> bool {
        let Some(speaker) = &mut self.speaker else {
            return false;
        };
        if self.loaded.iter().any(|&(loaded, _)| loaded == number) {
            return true;
        }
        let sound = match number {
            1 | 2 => Some(bleep(number == 1)),
            _ => self.blorb.as_ref().and_then(|blorb| blorb.sound(number)),
        };
        let Some(sound) = sound.filter(|sound| speaker.load(number, &sound.pcm, sound.rate).is_ok())
        else {
            return false;
        };
        let length = Duration::from_secs(sound.pcm.len() as u64) / sound.rate.max(1);
        self.loaded.push((number, length));
        true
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
        self.playing = None;
        let started = self.load(number)
            && self
                .speaker
                .as_mut()
                .is_some_and(|speaker| speaker.play(number, volume, plays));
        if started {
            let length = self.loaded.iter().find(|&&(loaded, _)| loaded == number);
            self.playing = length.map(|&(_, length)| Instant::now() + length);
        }
        started
    }

    fn stop(&mut self) {
        self.playing = None;
        if let Some(speaker) = &mut self.speaker {
            speaker.stop();
        }
    }

    fn finish_with(&mut self, number: u16) {
        let loaded = self.loaded.iter().any(|&(loaded, _)| loaded == number);
        if let (Some(speaker), true) = (&mut self.speaker, loaded) {
            self.loaded.retain(|&(loaded, _)| loaded != number);
            speaker.unload(number);
        }
    }

    fn loops(&self, number: u16) -> bool {
        self.blorb.as_ref().is_some_and(|blorb| blorb.loops(number))
    }

    fn ended(&mut self) -> bool {
        self.speaker.as_mut().is_some_and(|speaker| speaker.ended())
    }

    fn play_through(&mut self) {
        if let Some(through) = self.playing.take() {
            std::thread::sleep(through.saturating_duration_since(Instant::now()));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Effects;
    use crate::engine::Sounds;
    use crate::host::Speaker;
    use std::time::{Duration, Instant};

    /// A speaker that plays everything it is given, silently.
    struct Silent;

    impl Speaker for Silent {
        fn load(&mut self, _id: u16, _pcm: &[i8], _rate: u32) -> Result<(), String> {
            Ok(())
        }
        fn unload(&mut self, _id: u16) {}
        fn play(&mut self, _id: u16, _volume: u8, _plays: Option<u16>) -> bool {
            true
        }
        fn stop(&mut self) {}
        fn ended(&mut self) -> bool {
            false
        }
    }

    #[test]
    fn waits_for_a_sound_to_play_through() {
        // A bleep is a tenth of a second.
        let mut effects = Effects::new(Some(Box::new(Silent)), None);
        let start = Instant::now();
        assert!(effects.start(1, 8, None));
        effects.play_through();
        assert!(start.elapsed() >= Duration::from_millis(100));
    }

    #[test]
    fn does_not_wait_for_a_sound_stopped() {
        let mut effects = Effects::new(Some(Box::new(Silent)), None);
        let start = Instant::now();
        assert!(effects.start(1, 8, None));
        effects.stop();
        effects.play_through();
        assert!(start.elapsed() < Duration::from_millis(50));
    }
}
