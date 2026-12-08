//! Sampled sound through the Amiga SDK's `amiga-core` audio: Paula, one
//! channel on each side playing the same sound, or one channel if that is
//! all there is.

use crate::host::Speaker;
use amiga_core::audio::{Channels, Paula, Play, Repeat, Sample};

pub struct Speakers {
    paula: Paula,
    /// Each sound loaded, with its id.
    sounds: Vec<(u16, Sample)>,
    /// The sound playing, until it ends or is stopped.
    playing: Option<u16>,
}

/// Paula, if `audio.device` has channels free.
pub fn speaker() -> Option<Box<dyn Speaker>> {
    let paula = Paula::open(Channels::Stereo, 0)
        .or_else(|_| Paula::open(Channels::One, 0))
        .ok()?;
    Some(Box::new(Speakers {
        paula,
        sounds: Vec::new(),
        playing: None,
    }))
}

impl Speaker for Speakers {
    fn load(&mut self, id: u16, pcm: &[i8], rate: u32) -> Result<(), String> {
        // A rate faster than Paula's fastest is halved, a pair of samples
        // becoming one, until Paula can play it at its pitch.
        let fastest = self.paula.rate_for(u32::MAX).map_err(|e| e.to_string())?;
        let (mut pcm, mut rate) = (pcm.to_vec(), rate);
        while rate > fastest {
            pcm = pcm
                .chunks(2)
                .map(|pair| (pair.iter().map(|&s| s as i16).sum::<i16>() / pair.len() as i16) as i8)
                .collect();
            rate /= 2;
        }
        let sample = Sample::copy(&pcm, rate).map_err(|e| e.to_string())?;
        self.sounds.retain(|(loaded, _)| *loaded != id);
        self.sounds.push((id, sample));
        Ok(())
    }

    fn unload(&mut self, id: u16) {
        if self.playing == Some(id) {
            self.stop();
        }
        self.sounds.retain(|(loaded, _)| *loaded != id);
    }

    fn play(&mut self, id: u16, volume: u8, plays: Option<u16>) -> bool {
        self.stop();
        let Some((_, sample)) = self.sounds.iter().find(|(loaded, _)| *loaded == id) else {
            return false;
        };
        let play = Play {
            volume: volume.clamp(1, 8) * 8,
            rate: None,
            repeat: plays.map_or(Repeat::Forever, |plays| Repeat::Times(plays.max(1))),
        };
        let mut started = false;
        for voice in self.paula.voices().iter() {
            started |= self.paula.play(voice, sample, play).is_ok();
        }
        if started {
            self.playing = Some(id);
        }
        started
    }

    fn stop(&mut self) {
        for voice in self.paula.voices().iter() {
            self.paula.stop(voice);
        }
        self.paula.finished();
        self.playing = None;
    }

    fn ended(&mut self) -> bool {
        if self.playing.is_some() && !self.paula.finished().is_empty() {
            self.playing = None;
            return true;
        }
        false
    }
}
