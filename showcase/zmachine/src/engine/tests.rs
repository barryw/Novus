//! The engine on small stories built here: text in every version, packed
//! addresses, and the input and output streams.

use super::{Halt, Io, Line, Machine, Sounds};
use crate::host::{Key, Storage};
use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::rc::Rc;

/// What the story printed, and the lines and keys it is given.
#[derive(Default)]
struct Log {
    printed: String,
    lines: VecDeque<String>,
    keys: VecDeque<Key>,
    /// Each `make_menu` the screen was asked for.
    menus: Vec<(u16, Option<Vec<String>>)>,
    /// What was printed at each flush, and each wait for a sound.
    events: Vec<String>,
    /// Whether clicks reach the story (version 5's mouse).
    mouse: bool,
    /// The key that ends each line if the story's table has it, and the
    /// table the last line was read with.
    ended_by: Option<u16>,
    terminators: Vec<u8>,
    /// The characters left over that start the next line, as a line
    /// editor holds them.
    left: String,
    /// Version 6: the current window, and each window's font.
    window: usize,
    fonts: [u16; 8],
}

/// A screen that keeps what is printed, ISO 8859-1 like an Amiga's.
struct Recorder(Rc<RefCell<Log>>);

impl Io for Recorder {
    fn size(&self) -> (usize, usize) {
        (24, 80)
    }
    fn timed(&self) -> bool {
        false
    }
    fn colours(&self) -> bool {
        false
    }
    fn print(&mut self, character: char) {
        self.0.borrow_mut().printed.push(character);
    }
    fn set_status(&mut self, _left: &str, _right: &str) {}
    fn split(&mut self, _height: usize, _clear: bool) {}
    fn select(&mut self, _upper: bool) {}
    fn in_upper(&self) -> bool {
        false
    }
    fn erase(&mut self, _window: i16) {}
    fn erase_line(&mut self) {}
    fn set_cursor(&mut self, _row: usize, _column: usize) {}
    fn cursor(&self) -> (usize, usize) {
        (1, 1)
    }
    fn set_style(&mut self, _style: u16) {}
    fn set_colour(&mut self, _foreground: u16, _background: u16) {}
    fn shows(&self, character: char) -> bool {
        (character as u32) < 256
    }
    fn set_font(&mut self, font: u16) -> bool {
        matches!(font, 1 | 3 | 4)
    }
    /// A font 1 whose `0` is 5 pixels wide and lines 9 high, and topaz's
    /// 8 in font 4.
    fn pixels(&self) -> (u16, u16, u8, u8) {
        let log = self.0.borrow();
        (640, 200, if log.fonts[log.window] == 4 { 8 } else { 5 }, 9)
    }
    fn set_window(&mut self, window: u16) {
        self.0.borrow_mut().window = window as usize & 7;
    }
    fn set_property(&mut self, _window: u16, property: u16, value: u16) {
        if property == 12 {
            let mut log = self.0.borrow_mut();
            let window = log.window;
            log.fonts[window] = value;
        }
    }
    fn read_line(&mut self, _tenths: u16) -> Line {
        let mut log = self.0.borrow_mut();
        let left = std::mem::take(&mut log.left);
        log.lines
            .pop_front()
            .map_or(Line::Eof, |line| Line::Text(left + &line))
    }
    fn left_over(&mut self, text: &str) {
        self.0.borrow_mut().left = text.to_string();
    }
    fn read_input(&mut self, tenths: u16, _max: usize, terminators: &[u8]) -> Line {
        let ended_by = {
            let mut log = self.0.borrow_mut();
            log.terminators = terminators.to_vec();
            log.ended_by.filter(|&code| terminators.contains(&(code as u8)))
        };
        match (self.read_line(tenths), ended_by) {
            (Line::Text(text), Some(code)) => Line::Key(text, code),
            (line, _) => line,
        }
    }
    fn clicks(&self) -> bool {
        self.0.borrow().mouse
    }
    fn discard_partial(&mut self) {}
    fn read_key(&mut self, _tenths: u16) -> Key {
        self.0.borrow_mut().keys.pop_front().unwrap_or(Key::Eof)
    }
    fn flush(&mut self) {
        let mut log = self.0.borrow_mut();
        let shown = format!("shown {}", log.printed);
        log.events.push(shown);
    }
    fn menus(&self) -> bool {
        true
    }
    fn make_menu(&mut self, number: u16, menu: Option<Vec<String>>) -> bool {
        self.0.borrow_mut().menus.push((number, menu));
        true
    }
    /// A proportional font: 'i' 3 pixels, everything else 8.
    fn char_width(&self, character: char) -> u16 {
        if character == 'i' { 3 } else { 8 }
    }
}

/// Files in memory, as UTF-8 text.
#[derive(Clone, Default)]
struct Memory(Rc<RefCell<HashMap<String, Vec<u8>>>>);

impl Memory {
    fn text(&self, name: &str) -> String {
        String::from_utf8(self.0.borrow().get(name).cloned().unwrap_or_default()).unwrap()
    }
}

impl Storage for Memory {
    fn read(&mut self, name: &str) -> Result<Vec<u8>, String> {
        self.0.borrow().get(name).cloned().ok_or("no such file".into())
    }
    fn write(&mut self, name: &str, data: &[u8]) -> Result<(), String> {
        self.0.borrow_mut().insert(name.into(), data.to_vec());
        Ok(())
    }
    fn append(&mut self, name: &str, text: &str) -> Result<(), String> {
        let mut files = self.0.borrow_mut();
        files.entry(name.into()).or_default().extend(text.bytes());
        Ok(())
    }
    fn read_text(&mut self, name: &str) -> Result<String, String> {
        self.read(name).map(|bytes| String::from_utf8(bytes).unwrap())
    }
}

/// Z-characters packed three to a word, padded with 5s, the last word
/// marked.
fn zstring(zchars: &[u8]) -> Vec<u8> {
    let mut zchars = zchars.to_vec();
    while zchars.is_empty() || !zchars.len().is_multiple_of(3) {
        zchars.push(5);
    }
    let count = zchars.len() / 3;
    zchars
        .chunks(3)
        .enumerate()
        .flat_map(|(index, triple)| {
            let last = (index + 1 == count) as u16;
            (last << 15 | (triple[0] as u16) << 10 | (triple[1] as u16) << 5 | triple[2] as u16)
                .to_be_bytes()
        })
        .collect()
}

/// Where the parts of a test story are.
const ABBREVIATIONS: usize = 0x40;
const OBJECTS: usize = 0x100;
const GLOBALS: usize = 0x200;
const TEXT: usize = 0x400;
const PARSE: usize = 0x480;
const DICTIONARY: usize = 0x600;
const CODE: usize = 0x800;
const STRINGS: usize = 0xc00;
/// Routines and strings of versions 6 and 7 are packed from here: the
/// header's offsets are this over 8.
const OFFSET: usize = 0x400;

/// A story of `version` that runs `code` (version 6: as its main routine)
/// with `strings` at `STRINGS`, and a dictionary of `words`, which are
/// encoded Z-characters.
fn story(version: u8, code: &[u8], strings: &[u8], words: &[&[u8]]) -> Vec<u8> {
    let mut story = vec![0u8; STRINGS + strings.len().max(0x100)];
    let set = |story: &mut Vec<u8>, at: usize, value: usize| {
        story[at..at + 2].copy_from_slice(&(value as u16).to_be_bytes())
    };
    story[0] = version;
    set(&mut story, 0x04, CODE);
    set(&mut story, 0x08, DICTIONARY);
    set(&mut story, 0x0a, OBJECTS);
    set(&mut story, 0x0c, GLOBALS);
    set(&mut story, 0x0e, DICTIONARY);
    set(&mut story, 0x18, ABBREVIATIONS);
    let scale = match version {
        1..=3 => 2,
        4 | 5 => 4,
        _ => 8,
    };
    let length = story.len() / scale;
    set(&mut story, 0x1a, length);
    if version == 6 {
        // The main routine: no locals, then the code.
        set(&mut story, 0x06, (CODE - OFFSET) / 4);
        story[CODE] = 0;
        story[CODE + 1..CODE + 1 + code.len()].copy_from_slice(code);
    } else {
        set(&mut story, 0x06, CODE);
        story[CODE..CODE + code.len()].copy_from_slice(code);
    }
    if matches!(version, 6 | 7) {
        set(&mut story, 0x28, OFFSET / 8);
        set(&mut story, 0x2a, OFFSET / 8);
    }
    story[STRINGS..STRINGS + strings.len()].copy_from_slice(strings);
    // Text and parse buffers of 60 characters and 10 words.
    story[TEXT] = 60;
    story[PARSE] = 10;
    // No separators; entries of the word and one byte of data.
    let length = if version <= 3 { 4 } else { 6 };
    story[DICTIONARY] = 0;
    story[DICTIONARY + 1] = length as u8 + 1;
    set(&mut story, DICTIONARY + 2, words.len());
    for (index, word) in words.iter().enumerate() {
        let at = DICTIONARY + 4 + index * (length + 1);
        story[at..at + length].copy_from_slice(word);
    }
    story
}

/// Sounds that keep a list of what the story asked of them.
struct Played(Rc<RefCell<Vec<String>>>);

impl Sounds for Played {
    fn available(&self) -> bool {
        true
    }
    fn bleep(&mut self, _number: u16) {}
    fn prepare(&mut self, _number: u16) {}
    fn start(&mut self, number: u16, _volume: u8, _plays: Option<u16>) -> bool {
        self.0.borrow_mut().push(format!("start {number}"));
        true
    }
    fn stop(&mut self) {}
    fn finish_with(&mut self, _number: u16) {}
    fn loops(&self, _number: u16) -> bool {
        false
    }
    fn ended(&mut self) -> bool {
        false
    }
    fn play_through(&mut self) {
        self.0.borrow_mut().push("through".into());
    }
}

/// Runs a story with lines and keys to read, ISO 8859-1 output and files in
/// `files`; the machine afterwards and what it printed.
fn run(story: Vec<u8>, lines: &[&str], keys: &[u16], files: &Memory) -> (Vec<u8>, String) {
    let sounds = Box::new(crate::view::sound::Effects::new(None, None));
    run_with(story, lines, keys, files, sounds)
}

/// [`run`] with `sounds`.
fn run_with(
    story: Vec<u8>,
    lines: &[&str],
    keys: &[u16],
    files: &Memory,
    sounds: Box<dyn Sounds>,
) -> (Vec<u8>, String) {
    let log = Rc::new(RefCell::new(Log {
        lines: lines.iter().map(|line| line.to_string()).collect(),
        keys: keys.iter().map(|&key| Key::Char(key)).collect(),
        ..Log::default()
    }));
    let mut machine = Machine::new(
        story,
        "test.sav".into(),
        1,
        Box::new(Recorder(log.clone())),
        Box::new(files.clone()),
        sounds,
    );
    if let Halt::Fault(message) = machine.run() {
        panic!("{message}");
    }
    let printed = log.borrow().printed.clone();
    (machine.memory, printed)
}

/// The text of Z-characters, as a story of `version` decodes them.
fn decode(version: u8, zchars: &[u8], abbreviation: &[u8]) -> String {
    // Abbreviation 0 is at STRINGS + 0x80.
    let mut strings = vec![0; 0x80];
    strings.extend(zstring(abbreviation));
    let mut story = story(version, &[0xba], &strings, &[]);
    let entry = ((STRINGS + 0x80) / 2) as u16;
    story[ABBREVIATIONS..ABBREVIATIONS + 2].copy_from_slice(&entry.to_be_bytes());
    story[STRINGS..STRINGS + 0x40].copy_from_slice(&{
        let mut bytes = zstring(zchars);
        bytes.resize(0x40, 0);
        bytes
    });
    let machine = Machine::new(
        story,
        String::new(),
        1,
        Box::new(Recorder(Rc::default())),
        Box::new(Memory::default()),
        Box::new(crate::view::sound::Effects::new(None, None)),
    );
    let mut codes = Vec::new();
    machine.decode(STRINGS, &mut codes);
    codes
        .iter()
        .map(|&code| machine.character(code).unwrap_or('#'))
        .collect()
}

#[test]
fn version_1_has_its_own_line_break_and_a2() {
    // a, a line break, then 0 from A2.
    assert_eq!(decode(1, &[6, 1, 3, 7], &[]), "a\n0");
    // '<', which only version 1's A2 has.
    assert_eq!(decode(1, &[3, 27], &[]), "<");
}

#[test]
fn versions_1_and_2_lock_alphabets() {
    // Lock A1: A B; lock up again, to A2: 1; lock down, to A1: A.
    assert_eq!(decode(1, &[4, 6, 7, 4, 8, 5, 6], &[]), "AB1A");
    // A shift is relative to the alphabet locked in: from A1, up is A2.
    assert_eq!(decode(2, &[4, 2, 8, 6], &[]), "0A");
    // A shift lasts one character; a lock until changed.
    assert_eq!(decode(2, &[2, 6, 6, 3, 8, 6], &[]), "Aa0a");
}

#[test]
fn version_2_has_one_block_of_abbreviations() {
    assert_eq!(decode(2, &[6, 1, 0, 6], &[7, 8]), "abca");
    // And version 2's A2 has the line break.
    assert_eq!(decode(2, &[3, 7], &[]), "\n");
}

#[test]
fn version_3_shifts_with_4_and_5() {
    assert_eq!(decode(3, &[4, 6, 6, 5, 8, 7], &[]), "Aa0b");
}

#[test]
fn early_versions_encode_with_their_shifts() {
    let machine = |version: u8| {
        Machine::new(
            story(version, &[0xba], &[], &[]),
            String::new(),
            1,
            Box::new(Recorder(Rc::default())),
            Box::new(Memory::default()),
            Box::new(crate::view::sound::Effects::new(None, None)),
        )
    };
    let encoded = |version: u8, word: &[u8]| {
        let (bytes, length) = machine(version).encode(word);
        bytes[..length].to_vec()
    };
    assert_eq!(encoded(2, b"A1"), zstring(&[2, 6, 3, 9, 5, 5]));
    assert_eq!(encoded(1, b"<"), zstring(&[3, 27, 5, 5, 5, 5]));
    assert_eq!(encoded(1, b"0"), zstring(&[3, 7, 5, 5, 5, 5]));
    assert_eq!(encoded(3, b"A1"), zstring(&[4, 6, 5, 9, 5, 5]));
}

#[test]
fn version_1_reads_a_command() {
    // print "hi", sread, quit; the dictionary has "look".
    let look = zstring(&[17, 20, 20, 16, 5, 5]);
    let mut code = vec![0xb2];
    code.extend(zstring(&[13, 14]));
    code.extend([0xe4, 0x0f, 0x04, 0x00, 0x04, 0x80, 0xba]);
    let (memory, printed) = run(story(1, &code, &[], &[&look]), &["look"], &[], &Memory::default());
    assert_eq!(printed, "hi");
    assert_eq!(memory[PARSE + 1], 1, "one word");
    assert_eq!(&memory[PARSE + 2..PARSE + 4], &(DICTIONARY as u16 + 4).to_be_bytes());
}

#[test]
fn version_7_packs_from_the_header_offsets() {
    // call_1n a routine, print_paddr a string, quit.
    let routine = (CODE + 0x100 - OFFSET) / 4;
    let string = (STRINGS - OFFSET) / 4;
    let mut code = vec![0x8f];
    code.extend((routine as u16).to_be_bytes());
    code.push(0x8d);
    code.extend((string as u16).to_be_bytes());
    code.push(0xba);
    code.resize(0x100, 0);
    // The routine: no locals, print "b", rtrue.
    code.extend([0, 0xb2]);
    code.extend(zstring(&[7]));
    code.push(0xb0);
    let (_, printed) = run(story(7, &code, &zstring(&[6]), &[]), &[], &[], &Memory::default());
    assert_eq!(printed, "ba");
}

/// print "x" (6 Z-characters: 'x' and padding) as bytes.
fn print(zchars: &[u8]) -> Vec<u8> {
    let mut code = vec![0xb2];
    code.extend(zstring(zchars));
    code
}

const READ: [u8; 7] = [0xe4, 0x0f, 0x04, 0x00, 0x04, 0x80, 0x10];
const READ_CHAR: [u8; 4] = [0xf6, 0x7f, 0x01, 0x10];
const QUIT: u8 = 0xba;

fn output_stream(stream: i16) -> Vec<u8> {
    if stream > 0 {
        vec![0xf3, 0x7f, stream as u8]
    } else {
        let [high, low] = stream.to_be_bytes();
        vec![0xf3, 0x3f, high, low]
    }
}

#[test]
fn keeps_a_transcript_and_a_command_file() {
    let mut code = output_stream(2);
    code.extend(print(&[6, 0, 7])); // "a b"
    code.extend(output_stream(4));
    code.extend(READ);
    code.extend(output_stream(-2));
    code.extend(print(&[8])); // "c", not in the transcript
    code.extend(READ_CHAR);
    code.extend(output_stream(-4));
    code.extend(READ_CHAR);
    code.push(QUIT);
    let files = Memory::default();
    let (_, printed) = run(
        story(5, &code, &[], &[]),
        &["t.txt", "c.rec", "go north"],
        &[b'y' as u16, b'z' as u16],
        &files,
    );
    assert!(printed.contains("a b") && printed.ends_with('c'), "{printed:?}");
    assert_eq!(files.text("t.txt"), "a bgo north\n");
    assert_eq!(files.text("c.rec"), "go north\ny");
}

#[test]
fn reads_commands_from_a_file_then_the_keyboard() {
    let mut code = vec![0xf4, 0x7f, 0x01];
    code.extend(READ);
    code.extend(READ_CHAR);
    // storeb TEXT 1 0: no characters left over (Standard §15), as a story
    // clears them before it reads again.
    code.extend([0xe2, 0x17, 0x04, 0x00, 0x01, 0x00]);
    code.extend(READ);
    code.push(QUIT);
    let files = Memory::default();
    files.0.borrow_mut().insert("c.rec".into(), b"look\nx".to_vec());
    let (memory, printed) = run(story(5, &code, &[], &[]), &["c.rec", "typed"], &[], &files);
    // The file's command is shown as if typed; the last comes from the keyboard.
    assert!(printed.contains("look\n"), "{printed:?}");
    assert_eq!(&memory[TEXT + 2..TEXT + 2 + 5], b"typed");
    assert_eq!(memory[GLOBALS + 1], 13, "the read ended with Return");
}

#[test]
fn version_3_turns_the_transcript_on_with_flags_2() {
    // storew 0 8 1, print "a", storew 0 8 0, print "b".
    let mut code = vec![0xe1, 0x17, 0x00, 0x00, 0x08, 0x01];
    code.extend(print(&[6]));
    code.extend([0xe1, 0x17, 0x00, 0x00, 0x08, 0x00]);
    code.extend(print(&[7]));
    code.push(QUIT);
    let files = Memory::default();
    let (memory, _) = run(story(3, &code, &[], &[]), &[""], &[], &files);
    assert_eq!(files.text("test.txt"), "a");
    assert_eq!(memory[0x11] & 1, 0);
}

#[test]
fn check_unicode_answers_for_the_screen() {
    // check_unicode é -> global 0; check_unicode Ж -> global 1.
    let code = [
        0xbe, 0x0c, 0x3f, 0x00, 0xe9, 0x10, 0xbe, 0x0c, 0x3f, 0x04, 0x16, 0x11, QUIT,
    ];
    let (memory, _) = run(story(5, &code, &[], &[]), &[], &[], &Memory::default());
    assert_eq!(memory[GLOBALS + 1], 3);
    assert_eq!(memory[GLOBALS + 3], 0);
}

#[test]
fn version_6_prints_the_sentence_space() {
    // "a", ZSCII 11 by the escape, "b".
    let mut code = print(&[6, 5, 6, 0, 11, 7]);
    code.push(QUIT);
    let (_, printed) = run(story(6, &code, &[], &[]), &[], &[], &Memory::default());
    assert_eq!(printed, "a  b");
}

/// sound_effect `number` 2 8: start a sound at the loudest.
fn sound(number: u8) -> [u8; 5] {
    [0xf5, 0x57, number, 0x02, 0x08]
}

/// Sounds 3 and 4 in one turn, a command, then sound 5; the list of what
/// was asked of the sounds.
fn three_sounds(version: u8) -> Vec<String> {
    let mut code = sound(3).to_vec();
    code.extend(sound(4));
    code.extend(if version <= 3 { &READ[..6] } else { &READ[..] });
    code.extend(sound(5));
    code.push(QUIT);
    let played = Rc::new(RefCell::new(Vec::new()));
    let sounds = Box::new(Played(played.clone()));
    run_with(story(version, &code, &[], &[]), &["look"], &[], &Memory::default(), sounds);
    played.take()
}

#[test]
fn version_3_plays_a_sound_through_before_the_next_in_one_turn() {
    // The Lurking Horror's rule (Standard §9, remarks): sound 3, started
    // since the last command, plays once through before 4 replaces it; 4
    // was started before the command and is replaced at once.
    assert_eq!(three_sounds(3), ["start 3", "through", "start 4", "start 5"]);
}

/// Sounds that note each wait for a sound in the screen's log.
struct Waits(Rc<RefCell<Log>>);

impl Sounds for Waits {
    fn available(&self) -> bool {
        true
    }
    fn bleep(&mut self, _number: u16) {}
    fn prepare(&mut self, _number: u16) {}
    fn start(&mut self, _number: u16, _volume: u8, _plays: Option<u16>) -> bool {
        true
    }
    fn stop(&mut self) {}
    fn finish_with(&mut self, _number: u16) {}
    fn loops(&self, _number: u16) -> bool {
        false
    }
    fn ended(&mut self) -> bool {
        false
    }
    fn play_through(&mut self) {
        self.0.borrow_mut().events.push("through".into());
    }
}

#[test]
fn version_3_shows_the_text_before_waiting_for_a_sound() {
    // sound 3; print "a"; sound 4; quit: "a" is on the screen while sound
    // 3 plays through, as on the slow interpreters the rule is for.
    let mut code = sound(3).to_vec();
    code.extend(print(&[6]));
    code.extend(sound(4));
    code.push(QUIT);
    let log = Rc::new(RefCell::new(Log::default()));
    let mut machine = Machine::new(
        story(3, &code, &[], &[]),
        String::new(),
        1,
        Box::new(Recorder(log.clone())),
        Box::new(Memory::default()),
        Box::new(Waits(log.clone())),
    );
    machine.run();
    assert_eq!(log.borrow().events[..2], ["shown a", "through"]);
}

#[test]
fn version_5_replaces_a_sound_at_once() {
    assert_eq!(three_sounds(5), ["start 3", "start 4", "start 5"]);
}

/// Sounds that end, once, after each start when `ends`.
struct Ends(Rc<RefCell<Vec<String>>>, bool, bool);

impl Sounds for Ends {
    fn available(&self) -> bool {
        true
    }
    fn bleep(&mut self, _number: u16) {}
    fn prepare(&mut self, _number: u16) {}
    fn start(&mut self, number: u16, _volume: u8, _plays: Option<u16>) -> bool {
        self.0.borrow_mut().push(format!("start {number}"));
        self.2 = self.1;
        true
    }
    fn stop(&mut self) {}
    fn finish_with(&mut self, _number: u16) {}
    fn loops(&self, _number: u16) -> bool {
        false
    }
    fn ended(&mut self) -> bool {
        std::mem::take(&mut self.2)
    }
    fn play_through(&mut self) {}
}

/// Sherlock's way: sound 3 with a routine that starts sound 4, then a
/// command; what was asked of sounds that end, or do not.
fn restarted(ends: bool) -> Vec<String> {
    let routine = (CODE + 0x100) / 4;
    let mut code = vec![0xf5, 0x54, 3, 2, 8];
    code.extend((routine as u16).to_be_bytes());
    code.extend(READ);
    code.push(QUIT);
    code.resize(0x100, 0);
    // The routine: no locals, sound 4, rtrue.
    code.push(0);
    code.extend(sound(4));
    code.push(0xb0);
    let played = Rc::new(RefCell::new(Vec::new()));
    let sounds = Box::new(Ends(played.clone(), ends, false));
    run_with(story(5, &code, &[], &[]), &["look"], &[], &Memory::default(), sounds);
    played.take()
}

#[test]
fn version_5_calls_a_sounds_routine_once_it_has_ended() {
    // Standard §9.4.4: after the sound ends, at the next input here.
    assert_eq!(restarted(true), ["start 3", "start 4"]);
    assert_eq!(restarted(false), ["start 3"]);
}

/// set_font `font`, the previous font to global 0.
fn set_font(font: u8) -> [u8; 5] {
    [0xbe, 0x04, 0x7f, font, 0x10]
}

#[test]
fn transcribes_font_3_as_stand_ins() {
    // Font 3's ")" is a thin upright line; then "a" in font 1.
    let mut code = output_stream(2);
    code.extend(set_font(3));
    code.extend(print(&[5, 31]));
    code.extend(set_font(1));
    code.extend(print(&[6]));
    code.push(QUIT);
    let files = Memory::default();
    let (_, printed) = run(story(5, &code, &[], &[]), &["t.txt"], &[], &files);
    assert!(printed.ends_with(": )a"), "the screen draws font 3 itself: {printed:?}");
    assert_eq!(files.text("t.txt"), "|a");
}

/// The header's font size is the current font's, its height first in
/// version 6 (Standard §8.1.1): Journey reads it after changing to font 4.
#[test]
fn version_6_gives_the_size_of_the_current_font() {
    let files = Memory::default();
    let (memory, _) = run(story(6, &[QUIT], &[], &[]), &[], &[], &files);
    assert_eq!(memory[0x26..0x28], [9, 5]);
    let mut code = set_font(4).to_vec();
    code.push(QUIT);
    let (memory, _) = run(story(6, &code, &[], &[]), &[], &[], &files);
    assert_eq!(memory[0x26..0x28], [9, 8]);
    // Back in window 0, still in font 1: set_window 0 after font 4 in
    // window 1.
    let mut code = vec![0xeb, 0x7f, 0x01];
    code.extend(set_font(4));
    code.extend([0xeb, 0x7f, 0x00]);
    code.push(QUIT);
    let (memory, _) = run(story(6, &code, &[], &[]), &[], &[], &files);
    assert_eq!(memory[0x26..0x28], [9, 5]);
}

#[test]
fn version_6_transcribes_by_the_window_font() {
    // Font 3 in window 1; window 0 keeps font 1, and its ")" is transcribed
    // as it is.
    let mut code = vec![0xeb, 0x7f, 0x01];
    code.extend(set_font(3));
    code.extend([0xeb, 0x7f, 0x00]);
    code.extend(output_stream(2));
    code.extend(print(&[5, 31]));
    code.push(QUIT);
    let files = Memory::default();
    run(story(6, &code, &[], &[]), &["t.txt"], &[], &files);
    assert_eq!(files.text("t.txt"), ")");
}

#[test]
fn reads_back_the_command_file_just_recorded() {
    // Record one command to c.rec, then replay with the name offered.
    let mut code = output_stream(4);
    code.extend(READ);
    code.extend(output_stream(-4));
    code.extend([0xf4, 0x7f, 0x01]);
    code.extend(READ);
    code.push(QUIT);
    let files = Memory::default();
    let (memory, printed) = run(story(5, &code, &[], &[]), &["c.rec", "look", ""], &[], &files);
    assert!(printed.contains("File name [c.rec]: "), "{printed:?}");
    assert_eq!(&memory[TEXT + 2..TEXT + 2 + 4], b"look");
}

/// `make_menu number table`, printing `zchar` if it succeeds.
fn make_menu(number: u8, table: u16, zchar: u8) -> Vec<u8> {
    let [high, low] = table.to_be_bytes();
    // Branch on failure past the print.
    let mut code = vec![0xbe, 0x1b, 0x4f, number, high, low, 0x45];
    code.extend(print(&[zchar]));
    code
}

#[test]
fn makes_menus_from_3_up() {
    // A table of three strings at STRINGS: "Spells", "Frotz", "Rezrov",
    // each a length byte and its characters.
    let names: [&[u8]; 3] = [b"Spells", b"Frotz", b"Rezrov"];
    let mut strings = vec![0, 3];
    let mut at = STRINGS + 2 + 2 * names.len();
    for name in names {
        strings.extend((at as u16).to_be_bytes());
        at += 1 + name.len();
    }
    for name in names {
        strings.push(name.len() as u8);
        strings.extend(name);
    }
    let table = STRINGS as u16;
    let mut code = make_menu(3, table, 6); // "a"
    code.extend(make_menu(2, table, 7)); // a system menu: no "b"
    code.extend(make_menu(3, 0, 8)); // "c"
    code.push(QUIT);
    let mut story = story(6, &code, &strings, &[]);
    // The story wants menus.
    story[0x10] |= 1;
    let log = Rc::new(RefCell::new(Log::default()));
    let mut machine = Machine::new(
        story,
        String::new(),
        1,
        Box::new(Recorder(log.clone())),
        Box::new(Memory::default()),
        Box::new(crate::view::sound::Effects::new(None, None)),
    );
    machine.run();
    let log = log.borrow();
    assert_eq!(log.printed, "ac");
    let spells = ["Spells", "Frotz", "Rezrov"].map(String::from).to_vec();
    assert_eq!(log.menus, [(3, Some(spells)), (3, None)]);
    assert_eq!(machine.memory[0x10] & 1, 1, "menus are offered");
}

#[test]
fn measures_stream_3_in_the_screen_font() {
    // "iia" into a table at TEXT: 3 + 3 + 8 pixels.
    let [high, low] = (TEXT as u16).to_be_bytes();
    let mut code = vec![0xf3, 0x4f, 0x03, high, low];
    code.extend(print(&[14, 14, 6]));
    code.extend(output_stream(-3));
    code.push(QUIT);
    let log = Rc::new(RefCell::new(Log::default()));
    let mut machine = Machine::new(
        story(6, &code, &[], &[]),
        String::new(),
        1,
        Box::new(Recorder(log.clone())),
        Box::new(Memory::default()),
        Box::new(crate::view::sound::Effects::new(None, None)),
    );
    machine.run();
    assert_eq!(&machine.memory[TEXT..TEXT + 5], &[0, 3, b'i', b'i', b'a']);
    assert_eq!(machine.word(0x30), 14);
}

/// Zork I release 2 pulls a value its compiler never pushed, meaning
/// false; Infocom's interpreters did not check, and the empty stack of a
/// routine gives 0.
#[test]
fn an_empty_stack_gives_0() {
    // G00 = 7; pull G00; print_num G00; quit.
    let code = [0x0d, 0x10, 0x07, 0xe9, 0x7f, 0x10, 0xe6, 0xbf, 0x10, QUIT];
    let (_, printed) = run(story(1, &code, &[], &[]), &[], &[], &Memory::default());
    assert_eq!(printed, "0");
}

/// The story is told interpreter number 4 (Amiga), or the one asked for.
#[test]
fn tells_the_story_its_interpreter_number() {
    // loadb 0 0x1e -> G00; print_num G00; quit.
    let code = [0x10, 0x00, 0x1e, 0x10, 0xe6, 0xbf, 0x10, QUIT];
    let (_, printed) = run(story(5, &code, &[], &[]), &[], &[], &Memory::default());
    assert_eq!(printed, "4");
    let log = Rc::new(RefCell::new(Log::default()));
    let mut machine = Machine::new(
        story(5, &code, &[], &[]),
        String::new(),
        1,
        Box::new(Recorder(log.clone())),
        Box::new(Memory::default()),
        Box::new(crate::view::sound::Effects::new(None, None)),
    );
    machine.set_interpreter(3);
    machine.run();
    assert_eq!(log.borrow().printed, "3");
}

/// A menu choice reaches the story as 252; the letter ü, typed, as the
/// ZSCII code of ü (157), though both are 252 in ISO 8859-1.
#[test]
fn tells_a_menu_choice_from_a_typed_letter() {
    // read_char into G00 and G01, then print both.
    let mut code = vec![0xf6, 0x7f, 0x01, 0x10, 0xf6, 0x7f, 0x01, 0x11];
    code.extend([0xe6, 0xbf, 0x10, 0xe5, 0x7f, 0x20, 0xe6, 0xbf, 0x11, QUIT]);
    let log = Rc::new(RefCell::new(Log {
        keys: [Key::Mouse(252), Key::Char(252)].into(),
        ..Log::default()
    }));
    let mut machine = Machine::new(
        story(6, &code, &[], &[]),
        String::new(),
        1,
        Box::new(Recorder(log.clone())),
        Box::new(Memory::default()),
        Box::new(crate::view::sound::Effects::new(None, None)),
    );
    machine.run();
    assert_eq!(log.borrow().printed, "252 157");
}

/// Standard §10.3.1.1: a story of version 5 that asks for the mouse keeps
/// bit 5 of Flags 2 where the screen gives it clicks, and loses it where
/// not.
#[test]
fn version_5_keeps_the_mouse_where_the_screen_has_one() {
    // loadb 0 0x11 -> G00; print_num G00; quit.
    let code = [0x10, 0x00, 0x11, 0x10, 0xe6, 0xbf, 0x10, QUIT];
    for mouse in [false, true] {
        let mut bytes = story(5, &code, &[], &[]);
        bytes[0x11] = 0x20;
        let log = Rc::new(RefCell::new(Log {
            mouse,
            ..Log::default()
        }));
        let mut machine = Machine::new(
            bytes,
            String::new(),
            1,
            Box::new(Recorder(log.clone())),
            Box::new(Memory::default()),
            Box::new(crate::view::sound::Effects::new(None, None)),
        );
        machine.run();
        assert_eq!(log.borrow().printed, if mouse { "32" } else { "0" });
    }
}

/// Standard §10.5.2.1: from version 5 a line can end with a key of the
/// story's terminating characters table, which `read` stores.
#[test]
fn version_5_ends_a_line_with_a_key_of_its_table() {
    const TABLE: usize = 0x3f0;
    // aread TEXT PARSE -> G00; print_num G00; quit.
    let mut code = vec![0xe4, 0x0f];
    code.extend((TEXT as u16).to_be_bytes());
    code.extend((PARSE as u16).to_be_bytes());
    code.extend([0x10, 0xe6, 0xbf, 0x10, QUIT]);
    let mut bytes = story(5, &code, &[], &[]);
    bytes[0x2e..0x30].copy_from_slice(&(TABLE as u16).to_be_bytes());
    bytes[TABLE..TABLE + 2].copy_from_slice(&[129, 0]);
    let log = Rc::new(RefCell::new(Log {
        lines: ["go".to_string()].into(),
        ended_by: Some(129),
        ..Log::default()
    }));
    let mut machine = Machine::new(
        bytes,
        String::new(),
        1,
        Box::new(Recorder(log.clone())),
        Box::new(Memory::default()),
        Box::new(crate::view::sound::Effects::new(None, None)),
    );
    machine.run();
    assert_eq!(log.borrow().terminators, [129]);
    assert_eq!(log.borrow().printed, "129");
    assert_eq!(&machine.memory[TEXT + 1..TEXT + 4], &[2, b'g', b'o']);
}

/// Standard §15 (`read`): from version 5 the characters left over in the
/// text buffer from an interrupted input start the line, and what is typed
/// follows them. The story printed them, so the transcript has them once;
/// the command file has the whole command.
#[test]
fn version_5_keeps_the_characters_left_over() {
    let mut code = output_stream(2);
    code.extend(print(&[12, 20])); // "go"
    code.extend(output_stream(4));
    code.extend(READ);
    code.extend(output_stream(-2));
    code.extend(output_stream(-4));
    code.push(QUIT);
    let mut bytes = story(5, &code, &[], &[]);
    bytes[TEXT + 1] = 2;
    bytes[TEXT + 2..TEXT + 4].copy_from_slice(b"go");
    let files = Memory::default();
    let (memory, _) = run(bytes, &["t.txt", "c.rec", " north"], &[], &files);
    assert_eq!(&memory[TEXT + 1..TEXT + 10], b"\x08go north");
    assert_eq!(files.text("t.txt"), "go north\n");
    assert_eq!(files.text("c.rec"), "go north\n");
}

/// Before version 5 the second byte of the buffer is the first character
/// of the line, not a count.
#[test]
fn version_4_has_no_characters_left_over() {
    let code = [0xe4, 0x0f, 0x04, 0x00, 0x04, 0x80, QUIT];
    let mut bytes = story(4, &code, &[], &[]);
    bytes[TEXT + 1] = 2;
    let (memory, _) = run(bytes, &["look"], &[], &Memory::default());
    assert_eq!(&memory[TEXT + 1..TEXT + 6], b"look\0");
}
