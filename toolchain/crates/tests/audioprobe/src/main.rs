//! Checks `amiga_core::audio` against `audio.device` and Paula.
//!
//! `audioprobe` runs every check and prints PASS or FAIL for each, with
//! return code 10 if one failed. `audioprobe exit` and `audioprobe panic`
//! leave a sound playing on all four channels and end without dropping
//! anything, for the SDK's exit cleanup to stop it; a later `audioprobe` in
//! the same boot can only allocate the channels if the cleanup freed them.

use amiga_core::audio::{AudioError, Channels, Paula, Play, Repeat, Sample, Side, Status, Voice};
use std::time::{Duration, Instant};

amiga_core::chip! {
    /// Two cycles of a square wave.
    static SQUARE: [i8; 4] = [100, -100, 100, -100];
    static ODD: [i8; 3] = [0, 0, 0];
    static EMPTY: [i8; 0] = [];
}

/// A square wave of `bytes` bytes, period 16.
fn square(bytes: usize) -> Vec<i8> {
    (0..bytes).map(|i| if i % 16 < 8 { 90 } else { -90 }).collect()
}

struct Checks {
    failed: usize,
    passed: usize,
}

impl Checks {
    fn check(&mut self, name: &str, ok: bool, detail: impl std::fmt::Debug) {
        if ok {
            self.passed += 1;
            println!("PASS {name}");
        } else {
            self.failed += 1;
            println!("FAIL {name}: {detail:?}");
        }
    }

    /// `seconds` is within 10% (and 50 ms) of `expected`.
    fn timed(&mut self, name: &str, seconds: f64, expected: f64) {
        let ok = (seconds - expected).abs() <= (expected * 0.1).max(0.05);
        self.check(&format!("{name} ({seconds:.3}s, expected {expected:.3}s)"), ok, seconds);
    }
}

/// Plays and waits; the seconds it took.
fn time_play(paula: &mut Paula, voice: Voice, sample: &Sample, play: Play) -> Result<f64, AudioError> {
    let start = Instant::now();
    paula.play(voice, sample, play)?;
    let finished = paula.wait_finished();
    assert!(finished.contains(voice), "{finished:?}");
    Ok(start.elapsed().as_secs_f64())
}

fn checks() -> Checks {
    let mut c = Checks { failed: 0, passed: 0 };

    // Samples, without the device.
    c.check("voice 4 does not exist", Voice::new(4).is_none(), ());
    c.check("voice sides", Voice::new(0).map(Voice::side) == Some(Side::Left)
        && Voice::new(1).map(Voice::side) == Some(Side::Right)
        && Voice::new(2).map(Voice::side) == Some(Side::Right)
        && Voice::new(3).map(Voice::side) == Some(Side::Left), ());
    c.check("chip sample", Sample::from_chip(&SQUARE, 8000).is_ok_and(|s| s.len() == 4 && s.in_chip_ram()), ());
    c.check("odd chip sample refused", Sample::from_chip(&ODD, 8000).err() == Some(AudioError::Length), ());
    c.check("empty chip sample refused", Sample::from_chip(&EMPTY, 8000).err() == Some(AudioError::Length), ());
    c.check("rate 0 refused", Sample::from_chip(&SQUARE, 0).err() == Some(AudioError::Rate), ());
    c.check("empty copy refused", Sample::copy(&[], 8000).err() == Some(AudioError::Length), ());
    let padded = Sample::copy(&[1, 2, 3], 8000);
    c.check("odd copy padded", padded.as_ref().is_ok_and(|s| s.len() == 4 && s.in_chip_ram()), padded.as_ref().err());
    let largest = Sample::copy(&vec![0; 131_072], 8000);
    c.check("128 KB copy", largest.as_ref().is_ok_and(|s| s.len() == 131_072 && s.in_chip_ram()), largest.as_ref().err());
    drop(largest);
    c.check("over 128 KB refused", Sample::copy(&vec![0; 131_073], 8000).err() == Some(AudioError::Length), ());

    // Allocation.
    let all = match Paula::open(Channels::All, 0) {
        Ok(paula) => paula,
        Err(error) => {
            c.check("allocate all four", false, error);
            return c;
        }
    };
    c.check("allocate all four", all.voices().len() == 4, all.voices());
    c.check("clock is PAL or NTSC", matches!(all.clock(), 3_546_895 | 3_579_545), all.clock());
    c.check("equal precedence cannot take a channel", Paula::open(Channels::One, 0).err() == Some(AudioError::Busy), ());
    c.check("lower precedence cannot take a channel", Paula::open(Channels::One, -5).err() == Some(AudioError::Busy), ());
    drop(all);
    let stereo = Paula::open(Channels::Stereo, 0);
    c.check("stereo is one left and one right", stereo.as_ref().is_ok_and(|p| {
        let sides: Vec<Side> = p.voices().iter().map(Voice::side).collect();
        sides.len() == 2 && sides.contains(&Side::Left) && sides.contains(&Side::Right)
    }), stereo.as_ref().map(Paula::voices).err());
    drop(stereo);
    let mut one = Paula::open(Channels::Left, 0).expect("one left channel");
    let voice = one.voices().first().unwrap();
    let other = Voice::new(1).unwrap();
    let second = Sample::copy(&square(8000), 8000).unwrap();
    c.check("left channel", one.voices().len() == 1 && voice.side() == Side::Left, one.voices());
    c.check("unallocated voice refused", one.play(other, &second, Play::default()).err() == Some(AudioError::NotAllocated), ());
    c.check("volume 65 refused", one.play(voice, &second, Play { volume: 65, ..Play::default() }).err() == Some(AudioError::Volume), ());
    c.check("rate 0 refused when playing", one.play(voice, &second, Play { rate: Some(0), ..Play::default() }).err() == Some(AudioError::Rate), ());
    c.check("rate 20 Hz refused", one.play(voice, &second, Play { rate: Some(20), ..Play::default() }).err() == Some(AudioError::Rate), ());
    c.check("zero repeats refused", one.play(voice, &second, Play { repeat: Repeat::Times(0), ..Play::default() }).err() == Some(AudioError::Repeat), ());
    c.check("nothing played after refusals", one.status(voice) == Status::Idle && one.finished().is_empty(), ());
    let fastest = one.rate_for(100_000);
    c.check("fastest rate is clock / 124", fastest == Ok(one.clock() / 124), fastest);
    c.check("rate rounds to a period", one.rate_for(8000) == Ok(one.clock() / ((one.clock() + 4000) / 8000)), one.rate_for(8000));
    drop(one);

    // Playing and its timing.
    let mut paula = Paula::open(Channels::All, 0).expect("all four channels");
    let voice = Voice::new(0).unwrap();
    match time_play(&mut paula, voice, &second, Play::default()) {
        Ok(seconds) => c.timed("one second plays for a second", seconds, 8000.0 / paula.rate_for(8000).unwrap() as f64),
        Err(error) => c.check("one second plays", false, error),
    }
    c.check("finished is reported once", paula.finished().is_empty() && paula.status(voice) == Status::Idle, ());
    match time_play(&mut paula, voice, &second, Play { repeat: Repeat::Times(2), ..Play::default() }) {
        Ok(seconds) => c.timed("twice plays for two seconds", seconds, 16000.0 / paula.rate_for(8000).unwrap() as f64),
        Err(error) => c.check("twice plays", false, error),
    }
    match time_play(&mut paula, voice, &second, Play { rate: Some(16000), ..Play::default() }) {
        Ok(seconds) => c.timed("double rate plays for half a second", seconds, 8000.0 / paula.rate_for(16000).unwrap() as f64),
        Err(error) => c.check("double rate plays", false, error),
    }
    let chip = Sample::from_chip(&SQUARE, 8000).unwrap();
    match time_play(&mut paula, Voice::new(3).unwrap(), &chip, Play { repeat: Repeat::Times(4000), ..Play::default() }) {
        Ok(seconds) => c.timed("chip sample repeated", seconds, 16000.0 / paula.rate_for(8000).unwrap() as f64),
        Err(error) => c.check("chip sample plays", false, error),
    }

    // Four at once, each reported.
    let samples: Vec<Sample> = (1..=4).map(|n| Sample::copy(&square(2000 * n), 8000).unwrap()).collect();
    let start = Instant::now();
    for (voice, sample) in paula.voices().iter().zip(samples) {
        paula.play(voice, &sample, Play::default()).unwrap();
        // `sample` is dropped here: the Paula keeps the data until it has played.
    }
    let mut reported = 0u8;
    while reported != 15 {
        let finished = paula.wait_finished();
        for voice in finished.iter() {
            reported |= 1 << voice.index();
        }
        if finished.is_empty() {
            break;
        }
    }
    c.check("four voices each reported", reported == 15, reported);
    c.timed("four voices end with the longest", start.elapsed().as_secs_f64(), 8000.0 / paula.rate_for(8000).unwrap() as f64);

    // Stopping, replacing, changing.
    paula.play(voice, &second, Play { repeat: Repeat::Forever, ..Play::default() }).unwrap();
    std::thread::sleep(Duration::from_millis(300));
    c.check("forever is playing", paula.status(voice) == Status::Playing, paula.status(voice));
    c.check("volume change", paula.set_volume(voice, 20).is_ok(), ());
    c.check("volume 65 refused while playing", paula.set_volume(voice, 65).err() == Some(AudioError::Volume), ());
    c.check("rate change", paula.set_rate(voice, 11_025) == paula.rate_for(11_025), ());
    paula.stop(voice);
    c.check("stopped is idle", paula.status(voice) == Status::Idle, paula.status(voice));
    c.check("stopped is not finished", paula.finished().is_empty(), ());
    paula.stop(voice);
    paula.play(voice, &second, Play { repeat: Repeat::Forever, ..Play::default() }).unwrap();
    std::thread::sleep(Duration::from_millis(200));
    match time_play(&mut paula, voice, &second, Play::default()) {
        Ok(seconds) => c.timed("play replaces what was playing", seconds, 8000.0 / paula.rate_for(8000).unwrap() as f64),
        Err(error) => c.check("play replaces", false, error),
    }
    c.check("replaced sound is not reported", paula.finished().is_empty(), ());

    // Stealing: a program of higher precedence takes a channel.
    drop(paula);
    let mut low = Paula::open(Channels::All, -10).expect("all four at low precedence");
    for voice in low.voices().iter() {
        low.play(voice, &second, Play { repeat: Repeat::Forever, ..Play::default() }).unwrap();
    }
    std::thread::sleep(Duration::from_millis(100));
    let high = Paula::open(Channels::One, 10);
    c.check("higher precedence takes a channel", high.as_ref().is_ok_and(|p| p.voices().len() == 1), high.as_ref().err());
    if let Ok(high) = &high {
        let taken = high.voices().first().unwrap();
        std::thread::sleep(Duration::from_millis(100));
        let finished = low.finished();
        c.check("taken voice is reported", finished.contains(taken) && finished.len() == 1, finished);
        c.check("taken voice is stolen", low.status(taken) == Status::Stolen, low.status(taken));
        c.check("stolen voice refuses play", low.play(taken, &second, Play::default()).err() == Some(AudioError::Stolen), ());
        c.check("stolen voice refuses volume", low.set_volume(taken, 10).err() == Some(AudioError::Stolen), ());
        let others = low.voices().iter().filter(|&v| v != taken).all(|v| low.status(v) == Status::Playing);
        c.check("other voices still play", others, ());
    }
    drop(high);
    drop(low);
    c.check("all four free again", Paula::open(Channels::All, 0).is_ok(), ());
    c
}

/// Leaves a sound on every channel and the channels allocated.
fn leave_playing() -> &'static mut Paula {
    let mut paula = Paula::open(Channels::All, 0).expect("all four channels");
    let sample = Sample::copy(&square(8000), 8000).unwrap();
    for voice in paula.voices().iter() {
        paula.play(voice, &sample, Play { repeat: Repeat::Forever, ..Play::default() }).unwrap();
    }
    std::thread::sleep(Duration::from_millis(200));
    Box::leak(Box::new(paula))
}

fn main() {
    match std::env::args().nth(1).as_deref() {
        Some("exit") => {
            leave_playing();
            println!("exiting with sounds playing");
            std::process::exit(5);
        }
        Some("panic") => {
            leave_playing();
            panic!("panicking with sounds playing");
        }
        _ => {
            let c = checks();
            println!("audioprobe: {} passed, {} failed", c.passed, c.failed);
            std::process::exit(if c.failed == 0 { 0 } else { 10 });
        }
    }
}
