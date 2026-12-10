//! The Z-machine processor: memory, stack, routine calls and the
//! instruction set of versions 1 to 8.

use super::{Io, Key, Line, Sounds, with_extension};
use crate::host::{BLACK, Storage, WHITE};
use std::collections::VecDeque;

/// Where a routine's result goes: a variable number, or one of these.
const DISCARD: u16 = 0x100;
/// How many `save_undo` states are kept.
const UNDO_LEVELS: usize = 8;
/// The routine was called by the interpreter during timed input.
const INTERRUPT: u16 = 0x200;

/// Operand `index` of an instruction, or zero if it was left out.
fn argument(a: &[u16], index: usize) -> u16 {
    a.get(index).copied().unwrap_or(0)
}

/// One routine call in progress.
#[derive(Clone)]
pub struct Frame {
    pub return_pc: usize,
    /// Index in the stack of the first local variable. The routine's
    /// evaluation stack follows its locals.
    pub locals: usize,
    pub local_count: u8,
    pub argument_count: u8,
    pub result: u16,
}

/// Everything a saved game holds.
/// An output stream 3 table.
struct Table {
    /// The length word of the line being written.
    address: usize,
    length: usize,
    /// Version 6: the pixels a line may hold, or `u16::MAX` when the text
    /// is not broken into lines; the pixels on this line and on those before
    /// it; and the word not yet written.
    width: u16,
    used: u16,
    total: u16,
    word: Vec<u8>,
}

#[derive(Clone)]
pub struct Snapshot {
    pub dynamic: Vec<u8>,
    pub stack: Vec<u16>,
    pub frames: Vec<Frame>,
    /// Address of the save instruction's store or branch byte, where
    /// execution continues after a restore.
    pub pc: usize,
}

pub enum Halt {
    Quit,
    Fault(String),
}

pub struct Machine<'a> {
    pub memory: Vec<u8>,
    /// Dynamic memory as the story file had it, for restart and save files.
    pub original: Vec<u8>,
    pub version: u8,
    /// The interpreter number the story is told (header 0x1e).
    interpreter: u8,
    pub pc: usize,
    pub stack: Vec<u16>,
    pub frames: Vec<Frame>,
    /// First address the story may not write to.
    pub static_base: usize,
    pub objects: usize,
    pub dictionary: usize,
    pub abbreviations: usize,
    globals: usize,
    pub alphabets: [[u8; 26]; 3],
    pub extra_characters: Vec<char>,
    pub halt: Option<Halt>,
    pub screen: Box<dyn Io + 'a>,
    /// Where saved games are written and read.
    files: Box<dyn Storage + 'a>,
    sounds: Box<dyn Sounds + 'a>,
    /// Version 5 on: the routine to call when the sound playing ends by
    /// itself; zero for none.
    sound_routine: u16,
    /// The sound last started, until it is stopped; zero for none.
    sound_playing: u16,
    /// True if that sound was started since the last input.
    sound_this_turn: bool,
    /// Default name offered for save files.
    pub save_name: String,
    random: u32,
    /// Next value of the counting sequence a story asks for with a negative
    /// `random` argument below 1000; zero when random numbers are random.
    random_step: u16,
    random_limit: u16,
    /// Output stream 1: false while the story has turned the screen off.
    screen_output: bool,
    /// Output stream 3: tables receiving text, and how much each has.
    memory_output: Vec<Table>,
    /// Output stream 2: the transcript's file, once named, whether it is on
    /// (bit 0 of Flags 2 says so too), and text not yet added to it.
    transcript: Option<String>,
    scripting: bool,
    script: String,
    /// Output stream 4: the file commands are recorded in, while it is on.
    recording: Option<String>,
    /// The command file last recorded or read, offered for the next.
    command_file: Option<String>,
    /// Input stream 1: commands being read from a file, and how far.
    replay: Option<(Vec<char>, usize)>,
    /// States saved by `save_undo`, oldest first.
    undo: VecDeque<Snapshot>,
    interrupt_result: u16,
    /// True while a routine called for timed input is running.
    interrupting: bool,
    /// Version 6 newline interrupt routines running, one inside another.
    newline_depth: u8,
    font: u16,
    codes: Vec<u16>,
}

/// Checks that `story` is a story file this interpreter plays.
pub fn check(story: &[u8]) -> Result<(), String> {
    if story.len() < 64 {
        return Err("not a story file: shorter than a Z-machine header".into());
    }
    let version = story[0];
    if !(1..=8).contains(&version) {
        return Err(format!(
            "this is a version {version} story; versions 1 to 8 are supported"
        ));
    }
    let static_base = u16::from_be_bytes([story[0x0e], story[0x0f]]) as usize;
    if static_base < 64 || static_base > story.len() {
        return Err("not a story file: static memory lies outside the file".into());
    }
    Ok(())
}

impl<'a> Machine<'a> {
    /// Loads a story file that [`check`] accepted. `seed` starts the random
    /// numbers: the same seed, the same numbers.
    pub fn new(
        story: Vec<u8>,
        save_name: String,
        seed: u32,
        screen: Box<dyn Io + 'a>,
        files: Box<dyn Storage + 'a>,
        sounds: Box<dyn Sounds + 'a>,
    ) -> Machine<'a> {
        let version = story[0];
        let word =
            |address: usize| u16::from_be_bytes([story[address], story[address + 1]]) as usize;
        let static_base = word(0x0e);
        let mut machine = Machine {
            original: story[..static_base].to_vec(),
            version,
            interpreter: 4,
            pc: 0,
            stack: Vec::with_capacity(1024),
            frames: Vec::with_capacity(64),
            static_base,
            objects: word(0x0a),
            dictionary: word(0x08),
            abbreviations: word(0x18),
            globals: word(0x0c),
            alphabets: [[0; 26]; 3],
            extra_characters: Vec::new(),
            halt: None,
            screen,
            files,
            sounds,
            sound_routine: 0,
            sound_playing: 0,
            sound_this_turn: false,
            save_name,
            random: seed | 1,
            random_step: 0,
            random_limit: 0,
            screen_output: true,
            memory_output: Vec::new(),
            transcript: None,
            scripting: false,
            script: String::new(),
            recording: None,
            command_file: None,
            replay: None,
            undo: VecDeque::new(),
            interrupt_result: 0,
            interrupting: false,
            newline_depth: 0,
            font: 1,
            codes: Vec::new(),
            memory: story,
        };
        machine.load_text_tables();
        machine.start();
        machine
    }

    /// Tells the story it runs under interpreter `number` rather than 4
    /// (Amiga): Journey makes its menus only for 3 (Macintosh).
    pub fn set_interpreter(&mut self, number: u8) {
        self.interpreter = number;
        self.describe_interpreter();
    }

    /// Puts the processor at the story's first instruction.
    fn start(&mut self) {
        self.stop_sound();
        self.stack.clear();
        self.frames.clear();
        self.frames.push(Frame {
            return_pc: 0,
            locals: 0,
            local_count: 0,
            argument_count: 0,
            result: DISCARD,
        });
        self.memory_output.clear();
        self.screen_output = true;
        self.describe_interpreter();
        // Version 6 starts by calling its main routine; the others at an
        // instruction.
        if self.version == 6 {
            self.call(&[self.word(0x06)], DISCARD, 0);
        } else {
            self.pc = self.word(0x06) as usize;
        }
    }

    /// Fills in the header fields that tell the story what this interpreter
    /// and its screen can do.
    fn describe_interpreter(&mut self) {
        let (rows, columns) = self.screen.size();
        let colours = self.screen.colours();
        let sound = self.sounds.available();
        let mut flags = self.memory[1];
        if self.version <= 3 {
            // Status line available (bit 4 clear) and the screen can split.
            flags = flags & !0x50 | 0x20;
        } else {
            // Bold, italic and fixed-pitch text; colours if the screen has
            // them (version 5 on); no pictures or sound.
            flags = flags & !0x23 | 0x1c | (colours && self.version >= 5) as u8;
            flags = if self.screen.timed() {
                flags | 0x80
            } else {
                flags & !0x80
            };
            // Interpreter number 4, unless asked for another, is the Amiga:
            // Infocom's graphical stories then lay out and colour their
            // screens as on an Amiga (Zork Zero's text on light grey), and
            // `view::v6` follows the screen model of Infocom's Amiga
            // interpreter. An endless page (255 rows) tells a story not to
            // pause output that goes to a file.
            self.memory[0x1e] = self.interpreter;
            // A letter, except that version 6 stories print it as a number
            // ("Interpreter version 6.1").
            self.memory[0x1f] = if self.version == 6 { 1 } else { b'N' };
            self.memory[0x20] = rows.min(255) as u8;
            self.memory[0x21] = columns.min(255) as u8;
        }
        self.memory[1] = flags;
        if self.version == 6 {
            // Pixels, pictures and sounds if there are any.
            let pictures = self.screen.picture_data(0).is_some();
            self.memory[1] = self.memory[1] & !0x22 | (pictures as u8) << 1 | (sound as u8) << 5;
            // The font's height, then its width, the other way round from
            // version 5 (§8.1.1).
            let (width, height, font_width, font_height) = self.screen.pixels();
            self.memory[0x22..0x26]
                .copy_from_slice(&[width.to_be_bytes(), height.to_be_bytes()].concat());
            self.memory[0x26] = font_height;
            self.memory[0x27] = font_width;
            self.memory[0x2c] = BLACK;
            self.memory[0x2d] = WHITE;
            // Pictures, sounds, the mouse, and menus if the screen has them.
            if !self.screen.menus() {
                self.memory[0x10] &= !0x01;
            }
            self.memory[0x11] &= !(if pictures { 0 } else { 0x08 } | if sound { 0 } else { 0x80 });
        } else if self.version >= 5 {
            // Screen size in units, and a font one unit wide and high.
            let (width, height) = (self.memory[0x21], self.memory[0x20]);
            self.memory[0x22..0x26].copy_from_slice(&[0, width, 0, height]);
            self.memory[0x26] = 1;
            self.memory[0x27] = 1;
            // Default colours: black background, white text.
            self.memory[0x2c] = BLACK;
            self.memory[0x2d] = WHITE;
        }
        // No pictures or menus; the mouse (version 5 and later) and colours
        // only if the screen has them, sounds only if there are some to play.
        if self.version != 6 {
            let mouse = self.version >= 5 && self.screen.clicks();
            self.memory[0x10] &= !0x01;
            self.memory[0x11] &= !(0x08
                | if mouse { 0 } else { 0x20 }
                | if colours { 0 } else { 0x40 }
                | if sound { 0 } else { 0x80 });
        }
        // Standard 1.0.
        self.memory[0x32] = 1;
        self.memory[0x33] = 0;
    }

    /// Runs until the story quits or fails.
    pub fn run(&mut self) -> Halt {
        self.run_frames(0);
        self.flush_script();
        self.screen.flush();
        self.halt.take().unwrap_or(Halt::Quit)
    }

    fn run_frames(&mut self, depth: usize) {
        while self.halt.is_none() && self.frames.len() > depth {
            self.step();
        }
    }

    /// Stops the story with a message. Execution continues to the end of the
    /// current instruction, with reads returning zero.
    pub fn fault(&mut self, message: String) {
        if self.halt.is_none() {
            self.halt = Some(Halt::Fault(format!("{message} (at {:#x})", self.pc)));
        }
    }

    // ---- Memory ----
    //
    // The accessors here and below that every instruction calls are always
    // inlined: the program is built for size, which would otherwise call
    // them, and the interpreter is faster with them inlined.

    /// Reads a byte. An address outside the story reads as zero.
    #[inline(always)]
    pub fn byte(&self, address: usize) -> u8 {
        self.memory.get(address).copied().unwrap_or(0)
    }

    #[inline(always)]
    pub fn word(&self, address: usize) -> u16 {
        (self.byte(address) as u16) << 8 | self.byte(address + 1) as u16
    }

    pub fn set_byte(&mut self, address: usize, value: u8) {
        if address < self.static_base {
            self.memory[address] = value;
        } else {
            self.fault(format!("write to read-only address {address:#x}"));
        }
    }

    pub fn set_word(&mut self, address: usize, value: u16) {
        self.set_byte(address, (value >> 8) as u8);
        self.set_byte(address + 1, value as u8);
    }

    #[inline(always)]
    fn fetch_byte(&mut self) -> u8 {
        self.pc += 1;
        self.byte(self.pc - 1)
    }

    #[inline(always)]
    fn fetch_word(&mut self) -> u16 {
        self.pc += 2;
        self.word(self.pc - 2)
    }

    /// Address of a routine from its packed form.
    fn unpack(&self, packed: u16) -> usize {
        self.unpack_at(packed, 0x28)
    }

    /// Address of a routine or string, whose offset in version 6 is in the
    /// header at `offset`.
    fn unpack_at(&self, packed: u16, offset: usize) -> usize {
        match self.version {
            1..=3 => packed as usize * 2,
            6 | 7 => packed as usize * 4 + self.word(offset) as usize * 8,
            8 => packed as usize * 8,
            _ => packed as usize * 4,
        }
    }

    /// What the header's file length is multiplied by.
    fn scale(&self) -> usize {
        match self.version {
            1..=3 => 2,
            4 | 5 => 4,
            _ => 8,
        }
    }

    // ---- Stack and variables ----

    #[inline(always)]
    fn frame(&self) -> &Frame {
        self.frames
            .last()
            .expect("the main routine's frame is never removed")
    }

    #[inline(always)]
    fn push(&mut self, value: u16) {
        self.stack.push(value);
    }

    /// The value on top of the routine's stack, 0 when it has none: Zork I
    /// release 2 pulls a value (false) that its compiler never pushed, and
    /// Infocom's interpreters did not check.
    #[inline(always)]
    fn pop(&mut self) -> u16 {
        let frame = self.frame();
        if self.stack.len() > frame.locals + frame.local_count as usize {
            self.stack.pop().unwrap_or(0)
        } else {
            0
        }
    }

    /// Address in the stack or in memory of variable 1 to 255.
    #[inline(always)]
    fn local(&mut self, variable: u8) -> Option<usize> {
        let frame = self.frame();
        if variable <= frame.local_count {
            Some(frame.locals + variable as usize - 1)
        } else {
            self.fault(format!("routine has no local variable {variable}"));
            None
        }
    }

    #[inline(always)]
    fn variable(&mut self, variable: u8) -> u16 {
        match variable {
            0 => self.pop(),
            1..=15 => self.local(variable).map_or(0, |index| self.stack[index]),
            _ => self.word(self.globals + 2 * (variable as usize - 16)),
        }
    }

    #[inline(always)]
    fn set_variable(&mut self, variable: u8, value: u16) {
        match variable {
            0 => self.push(value),
            1..=15 => {
                if let Some(index) = self.local(variable) {
                    self.stack[index] = value;
                }
            }
            _ => self.set_word(self.globals + 2 * (variable as usize - 16), value),
        }
    }

    /// Reads a variable named by an operand: the stack is read in place.
    fn peek_variable(&mut self, variable: u16) -> u16 {
        let value = self.variable(variable as u8);
        if variable == 0 {
            self.push(value);
        }
        value
    }

    /// Writes a variable named by an operand: the top of the stack is replaced.
    fn poke_variable(&mut self, variable: u16, value: u16) {
        if variable == 0 {
            self.pop();
        }
        self.set_variable(variable as u8, value);
    }

    /// Adds `step` to a variable named by an operand and returns the sum.
    fn adjust_variable(&mut self, variable: u16, step: i16) -> i16 {
        let value = (self.peek_variable(variable) as i16).wrapping_add(step);
        self.poke_variable(variable, value as u16);
        value
    }

    // ---- Instruction endings ----

    #[inline(always)]
    fn store(&mut self, value: u16) {
        let variable = self.fetch_byte();
        self.set_variable(variable, value);
    }

    #[inline(always)]
    fn branch(&mut self, condition: bool) {
        let first = self.fetch_byte();
        let offset = if first & 0x40 != 0 {
            (first & 0x3f) as i32
        } else {
            // Fourteen bits, signed.
            let value = ((first & 0x3f) as i32) << 8 | self.fetch_byte() as i32;
            if value & 0x2000 != 0 {
                value - 0x4000
            } else {
                value
            }
        };
        if condition == (first & 0x80 != 0) {
            match offset {
                0 | 1 => self.return_value(offset as u16),
                _ => self.pc = (self.pc as i32 + offset - 2) as usize,
            }
        }
    }

    /// Calls the routine `arguments[0]` with the rest as its arguments.
    /// The routine returns to `return_pc`.
    fn call(&mut self, arguments: &[u16], result: u16, return_pc: usize) {
        if arguments[0] == 0 {
            // Calling address zero does nothing and returns false.
            self.finish_call(result, 0);
            return;
        }
        let address = self.unpack(arguments[0]);
        let local_count = self.byte(address);
        if local_count > 15 || self.frames.len() >= 4096 || self.stack.len() >= 0x10000 {
            self.fault(format!(
                "call to {address:#x}, which is not a routine, or the stack is full"
            ));
            return;
        }
        let locals = self.stack.len();
        self.pc = address + 1;
        for index in 0..local_count as usize {
            // Before version 5 the routine supplies its locals' first values.
            let initial = if self.version < 5 {
                self.fetch_word()
            } else {
                0
            };
            self.stack
                .push(arguments.get(index + 1).copied().unwrap_or(initial));
        }
        self.frames.push(Frame {
            return_pc,
            locals,
            local_count,
            argument_count: (arguments.len() - 1) as u8,
            result,
        });
    }

    /// `call` for an instruction: the result variable, if any, follows the
    /// operands and execution resumes after it.
    fn call_instruction(&mut self, arguments: &[u16], stores: bool) {
        let result = if stores {
            self.fetch_byte() as u16
        } else {
            DISCARD
        };
        self.call(arguments, result, self.pc);
    }

    fn finish_call(&mut self, result: u16, value: u16) {
        match result {
            DISCARD => {}
            INTERRUPT => self.interrupt_result = value,
            variable => self.set_variable(variable as u8, value),
        }
    }

    fn return_value(&mut self, value: u16) {
        if self.frames.len() <= 1 {
            self.fault("return from the main routine".into());
            return;
        }
        let frame = self.frames.pop().expect("checked above");
        self.stack.truncate(frame.locals);
        self.pc = frame.return_pc;
        self.finish_call(frame.result, value);
    }

    /// Runs a routine to completion on the story's behalf and returns its
    /// result. Used for the routines timed input calls.
    ///
    /// Input read by such a routine has no time limit: each nested
    /// interrupt would run on the interpreter's own stack, and a story
    /// could nest them until it overflowed.
    fn interrupt(&mut self, routine: u16) -> u16 {
        if routine == 0 || self.interrupting {
            return 0;
        }
        self.interrupting = true;
        let result = self.run_routine(routine);
        self.interrupting = false;
        result
    }

    fn run_routine(&mut self, routine: u16) -> u16 {
        let depth = self.frames.len();
        self.interrupt_result = 0;
        self.call(&[routine], INTERRUPT, self.pc);
        self.run_frames(depth);
        self.interrupt_result
    }

    /// Version 6: has the screen lay out what was printed, running newline
    /// interrupt routines as they fall due; with `all`, the last word too.
    ///
    /// A routine that prints new lines can make another fall due, which runs
    /// inside it on the interpreter's own stack. ponytail: past 8 deep a due
    /// routine is skipped, so a story cannot nest them until the stack
    /// overflows. The scripted plays of Zork Zero and Arthur never nest them.
    fn settle(&mut self, all: bool) {
        while let Some(routine) = self.screen.settle(all) {
            if self.halt.is_some() {
                return;
            }
            if self.newline_depth < 8 {
                self.newline_depth += 1;
                self.run_routine(routine);
                self.newline_depth -= 1;
            }
        }
    }

    // ---- Text output ----

    fn print_code(&mut self, code: u16) {
        if code == 0 {
            // ZSCII 0 is "no character", on every output stream.
        } else if !self.memory_output.is_empty() {
            self.print_to_table(code as u8);
        } else if self.version == 6 && matches!(code, 9 | 11) {
            // Version 6's paragraph indent and sentence space (Standard
            // §3.8.2.3), which Infocom's stories print after a full stop.
            let spaces = if code == 9 { 3 } else { 2 };
            for _ in 0..spaces {
                self.output(' ');
            }
        } else if let Some(character) = self.character(code) {
            self.output(character);
        }
    }

    /// A character for the screen (output stream 1) and the transcript (2).
    fn output(&mut self, character: char) {
        if self.scripting && self.screen.transcribed() {
            // Version 6: the font of the window printed in.
            let font = if self.version == 6 {
                self.screen.property(-3i16 as u16, 12)
            } else {
                self.font
            };
            self.script.push(match font {
                3 => crate::view::font3::stand_in(character),
                _ => character,
            });
        }
        if self.screen_output {
            self.screen.print(character);
            if self.version == 6 {
                self.settle(false);
            }
        }
    }

    /// Output stream 3. Version 6 measures the text and, given a width,
    /// breaks it into lines of words for `print_form`, as Frotz does.
    fn print_to_table(&mut self, code: u8) {
        let advance = self.width(&[code]);
        let Some(table) = self.memory_output.last_mut() else {
            return;
        };
        if table.width == u16::MAX {
            if code == 13 {
                table.total = table.total.saturating_add(table.used);
                table.used = 0;
            } else {
                table.used = table.used.saturating_add(advance);
            }
            self.write_to_table(&[code]);
        } else if code == 13 {
            self.flush_word();
            self.end_table_line();
        } else {
            if code == b' ' || table.word.last() == Some(&b'-') && code != b'-' {
                self.flush_word();
            }
            if let Some(table) = self.memory_output.last_mut() {
                table.word.push(code);
            }
        }
    }

    /// Writes the waiting word, on a new line if it does not fit; a space
    /// starting it is dropped there.
    fn flush_word(&mut self) {
        let Some(table) = self.memory_output.last_mut() else {
            return;
        };
        let mut word = std::mem::take(&mut table.word);
        let (used, limit) = (table.used, table.width);
        let mut width = self.width(&word);
        if used > 0 && used.saturating_add(width) > limit {
            if word.first() == Some(&b' ') {
                word.remove(0);
                width = self.width(&word);
            }
            self.end_table_line();
        }
        if let Some(table) = self.memory_output.last_mut() {
            table.used = table.used.saturating_add(width);
        }
        self.write_to_table(&word);
    }

    /// Pixels the screen gives ZSCII `codes` in version 6.
    fn width(&self, codes: &[u8]) -> u16 {
        codes.iter().fold(0u16, |width, &code| {
            let character = self.character(u16::from(code)).unwrap_or('?');
            width.saturating_add(self.screen.char_width(character))
        })
    }

    /// Ends a line of a table being broken into lines: the next starts with
    /// its own length word.
    fn end_table_line(&mut self) {
        let Some(table) = self.memory_output.last_mut() else {
            return;
        };
        table.total = table.total.saturating_add(table.used);
        table.used = 0;
        let (address, length) = (table.address, table.length);
        table.address = address + 2 + length;
        table.length = 0;
        self.set_word(address, length as u16);
        self.set_word(address + 2 + length, 0);
    }

    fn write_to_table(&mut self, codes: &[u8]) {
        let Some(table) = self.memory_output.last_mut() else {
            return;
        };
        let start = table.address + 2 + table.length;
        table.length += codes.len();
        for (index, &code) in codes.iter().enumerate() {
            self.set_byte(start + index, code);
        }
    }

    /// Prints the packed string at `address` and returns the address after it.
    fn print_string(&mut self, address: usize) -> usize {
        let mut codes = std::mem::take(&mut self.codes);
        codes.clear();
        let end = self.decode(address, &mut codes);
        for &code in &codes {
            self.print_code(code);
        }
        self.codes = codes;
        end
    }

    fn print_text(&mut self, text: &str) {
        for byte in text.bytes() {
            self.print_code(byte as u16);
        }
    }

    fn print_object(&mut self, object: u16) {
        if let Some(name) = self.object_name(object) {
            self.print_string(name);
        }
    }

    /// Version 3's status line: the current room, and the score and turns or
    /// the time of day.
    fn show_status(&mut self) {
        if self.version > 3 {
            return;
        }
        let mut codes = Vec::new();
        if let Some(name) = self.object_name(self.word(self.globals)) {
            self.decode(name, &mut codes);
        }
        let room: String = codes
            .iter()
            .filter_map(|&code| self.character(code))
            .collect();
        let (first, second) = (
            self.word(self.globals + 2) as i16,
            self.word(self.globals + 4),
        );
        let right = if self.memory[1] & 0x02 != 0 {
            format!("Time: {first}:{second:02}")
        } else if self.screen.size().1 < 60 {
            // Narrow screens leave room for long names: score/moves.
            format!("{first}/{second}")
        } else {
            format!("Score: {first}  Moves: {second}")
        };
        self.screen.set_status(&room, &right);
    }

    // ---- Input ----

    /// Reads a line from the player, running the timed-input routine when
    /// the time limit passes. `None` means the routine ended the input.
    /// The text comes with the key that ended it. The line starts with
    /// `left`, characters left over that the story has shown; a line of a
    /// command file is a whole command and replaces them.
    fn read_line(
        &mut self,
        tenths: u16,
        routine: u16,
        max: usize,
        left: &str,
    ) -> Option<(String, u16)> {
        self.sound_this_turn = false;
        // From version 5 lines also end with the keys of the story's table
        // (Standard §10.5.2.1).
        let table = self.word(0x2e) as usize;
        let terminators: Vec<u8> = if self.version >= 5 && table != 0 {
            (table..)
                .map(|address| self.byte(address))
                .take_while(|&code| code != 0)
                .take(32)
                .collect()
        } else {
            Vec::new()
        };
        if let Some(text) = self.replayed_line() {
            // Shown, and transcribed, as if typed.
            for character in text.chars().chain(['\n']) {
                self.output(character);
            }
            return Some((text, 13));
        }
        self.flush_script();
        if !left.is_empty() {
            self.screen.left_over(left);
        }
        let mut waited = 0;
        loop {
            self.settle(true);
            let wait = self.input_wait(tenths, waited);
            if self.halt.is_some() {
                self.screen.discard_partial();
                return None;
            }
            let line = self.screen.read_input(wait, max, &terminators);
            self.settle(true);
            match line {
                Line::Text(text) => {
                    self.typed(&text, left);
                    return Some((text, 13));
                }
                Line::Key(text, code) => {
                    self.note_click(code);
                    self.typed(&text, left);
                    return Some((text, code));
                }
                Line::Eof => {
                    self.halt.get_or_insert(Halt::Quit);
                    return None;
                }
                Line::Timeout => {
                    waited += wait;
                    if tenths != 0 && waited >= tenths {
                        waited = 0;
                        if self.interrupt(routine) != 0 || self.halt.is_some() {
                            self.screen.discard_partial();
                            return None;
                        }
                    }
                }
            }
        }
    }

    /// `read`: reads a command into the text buffer and splits it into words.
    fn read(&mut self, a: &[u16]) {
        let (text, parse) = (a[0] as usize, argument(a, 1) as usize);
        let (tenths, routine) = if self.version >= 4 && a.len() >= 4 {
            (a[2], a[3])
        } else {
            (0, 0)
        };
        // In version 5 the instruction stores the key that ended the line.
        let result = (self.version >= 5).then(|| self.fetch_byte());
        self.show_status();

        let max = if self.version >= 5 {
            self.byte(text) as usize
        } else {
            255
        };
        // From version 5 the count in the second byte is of characters left
        // over from an interrupted input; the line goes on after them.
        let left: String = if self.version >= 5 {
            let count = (self.byte(text + 1) as usize).min(max);
            (0..count)
                .filter_map(|index| self.character(self.byte(text + 2 + index) as u16))
                .collect()
        } else {
            String::new()
        };
        let line = self.read_line(tenths, routine, max, &left);
        let ended = line.as_ref().map_or(0, |line| line.1);
        let codes: Vec<u8> = line
            .map(|line| line.0)
            .unwrap_or_default()
            .chars()
            .flat_map(char::to_lowercase)
            .map(|character| self.zscii(character))
            .collect();
        if self.version >= 5 {
            let length = codes.len().min(self.byte(text) as usize);
            self.set_byte(text + 1, length as u8);
            for (index, &code) in codes[..length].iter().enumerate() {
                self.set_byte(text + 2 + index, code);
            }
        } else {
            // The buffer's first byte is its size less one for the final zero.
            let length = codes
                .len()
                .min((self.byte(text) as usize).saturating_sub(1));
            for (index, &code) in codes[..length].iter().enumerate() {
                self.set_byte(text + 1 + index, code);
            }
            self.set_byte(text + 1 + length, 0);
        }
        if parse != 0 && ended != 0 {
            self.tokenise(text, parse, 0, false);
        }
        if let Some(variable) = result {
            self.set_variable(variable, ended);
        }
    }

    /// `read_char`: reads one key.
    fn read_char(&mut self, a: &[u16]) {
        let (tenths, routine) = if a.len() >= 3 { (a[1], a[2]) } else { (0, 0) };
        let result = self.fetch_byte();
        self.sound_this_turn = false;
        self.settle(true);
        if let Some(code) = self.replayed_key() {
            self.set_variable(result, code);
            return;
        }
        self.flush_script();
        let mut waited = 0;
        let code = loop {
            let wait = self.input_wait(tenths, waited);
            if self.halt.is_some() {
                break 0;
            }
            match self.screen.read_key(wait) {
                // Delete, Return, Escape, the cursor keys and F1 to F12.
                Key::Char(code @ (8 | 13 | 27 | 129..=144)) => break code,
                // A click, and in version 6 a double click or a menu choice.
                Key::Mouse(code) => {
                    self.note_click(code);
                    break code;
                }
                Key::Char(code) => {
                    if let Some(character) = char::from_u32(code as u32).filter(|c| !c.is_control())
                    {
                        break self.zscii(character) as u16;
                    }
                }
                Key::Eof => {
                    self.halt.get_or_insert(Halt::Quit);
                    break 0;
                }
                Key::Timeout => {
                    waited += wait;
                    if tenths != 0 && waited >= tenths {
                        waited = 0;
                        if self.interrupt(routine) != 0 || self.halt.is_some() {
                            break 0;
                        }
                    }
                }
            }
        };
        // Recorded as the character it is: Return as a line end, the cursor
        // and function keys as their codes. ponytail: clicks, which carry a
        // position, are not recorded.
        let key = match code {
            13 => Some('\n'),
            129..=154 => char::from_u32(code as u32),
            _ => self.character(code).filter(|&c| c != '\n'),
        };
        if let Some(key) = key {
            self.record(&key.to_string());
        }
        self.set_variable(result, code);
    }

    /// A line typed at the keyboard, for the transcript and the recording.
    /// The transcript has the characters left over already, as the story
    /// printed them.
    fn typed(&mut self, text: &str, left: &str) {
        if self.scripting {
            self.script.push_str(text.strip_prefix(left).unwrap_or(text));
            self.script.push('\n');
        }
        self.record(&format!("{text}\n"));
    }

    // ---- Transcripts and command files ----

    /// Output stream 4: adds keys typed to the command file.
    fn record(&mut self, text: &str) {
        if let Some(name) = &self.recording
            && let Err(error) = self.files.append(name, text)
        {
            let message = format!("Cannot record to {name}: {error}\r");
            self.recording = None;
            self.print_text(&message);
        }
    }

    /// The next line of the command file (input stream 1); the keyboard
    /// takes over where the file ends.
    fn replayed_line(&mut self) -> Option<String> {
        let (text, at) = self.replay.as_mut()?;
        if *at >= text.len() {
            self.replay = None;
            return None;
        }
        let end = text[*at..]
            .iter()
            .position(|&c| c == '\n')
            .map_or(text.len(), |offset| *at + offset);
        let line = text[*at..end].iter().filter(|&&c| c != '\r').collect();
        *at = end + 1;
        Some(line)
    }

    /// The next key of the command file, as `read_char` returns it.
    fn replayed_key(&mut self) -> Option<u16> {
        loop {
            let (text, at) = self.replay.as_mut()?;
            let Some(&character) = text.get(*at) else {
                self.replay = None;
                return None;
            };
            *at += 1;
            match character {
                '\r' => {}
                '\n' => return Some(13),
                '\u{81}'..='\u{9a}' => return Some(character as u16),
                _ => return Some(self.zscii(character) as u16),
            }
        }
    }

    /// Turns the transcript (output stream 2) on or off, asking for its
    /// file the first time it starts. Bit 0 of Flags 2 follows.
    fn set_transcript(&mut self, on: bool) {
        if on && !self.scripting && self.transcript.is_none() {
            let default = with_extension(&self.save_name, "txt");
            if let Some(name) = self.ask_file_name(&default) {
                match self.files.append(&name, "") {
                    Ok(()) => self.transcript = Some(name),
                    Err(error) => self.print_text(&format!("Cannot write to {name}: {error}\r")),
                }
            }
        }
        if !on {
            self.flush_script();
        }
        self.scripting = on && self.transcript.is_some();
        self.memory[0x11] = self.memory[0x11] & !1 | self.scripting as u8;
    }

    /// A story may turn the transcript on or off by writing Flags 2 itself,
    /// as version 3 stories do.
    fn watch_flags(&mut self) {
        if (self.memory[0x11] & 1 != 0) != self.scripting {
            self.set_transcript(self.memory[0x11] & 1 != 0);
        }
    }

    /// Adds the text waiting for the transcript to its file. A transcript
    /// that cannot be written stops.
    fn flush_script(&mut self) {
        if self.script.is_empty() {
            return;
        }
        let text = std::mem::take(&mut self.script);
        if let Some(name) = &self.transcript
            && let Err(error) = self.files.append(name, &text)
        {
            let message = format!("Cannot write to {name}: {error}\r");
            self.set_transcript(false);
            self.transcript = None;
            self.print_text(&message);
        }
    }

    /// Output stream 4: asks for the file and starts it empty.
    fn start_recording(&mut self) {
        if let Some(name) = self.ask_file_name(&self.command_file()) {
            match self.files.write(&name, &[]) {
                Ok(()) => {
                    self.command_file = Some(name.clone());
                    self.recording = Some(name);
                }
                Err(error) => self.print_text(&format!("Cannot record to {name}: {error}\r")),
            }
        }
    }

    /// The command file to offer: the last one, or the story's name with
    /// `.rec`.
    fn command_file(&self) -> String {
        self.command_file
            .clone()
            .unwrap_or_else(|| with_extension(&self.save_name, "rec"))
    }

    /// Input stream 1: asks for a command file and reads it.
    fn start_replay(&mut self) {
        if let Some(name) = self.ask_file_name(&self.command_file()) {
            match self.files.read_text(&name) {
                Ok(text) => {
                    self.replay = Some((text.chars().collect(), 0));
                    self.command_file = Some(name);
                }
                Err(error) => self.print_text(&format!("Cannot read {name}: {error}\r")),
            }
        }
    }

    /// Runs the routine of a sound that has ended, then says how long to
    /// wait for input, in tenths: what is left of the story's time limit,
    /// `tenths` (zero for none), of which `waited` has passed; at most a
    /// tenth while a sound's routine waits for it to end.
    fn input_wait(&mut self, tenths: u16, waited: u16) -> u16 {
        self.sound_ended();
        let left = tenths.saturating_sub(waited);
        if self.sound_routine != 0 && self.screen.timed() {
            if tenths == 0 { 1 } else { left.min(1) }
        } else {
            left
        }
    }

    /// Calls the routine of a sound that has ended by itself; its result
    /// means nothing. Not inside another interrupt, which would refuse it:
    /// the sound is noticed when that one returns.
    ///
    /// ponytail: sounds are noticed only while input is awaited, where a
    /// story spends its time; a sound that ends during a long computation
    /// calls its routine at the next input.
    fn sound_ended(&mut self) {
        if self.sound_routine == 0 || self.interrupting || !self.sounds.ended() {
            return;
        }
        self.sound_playing = 0;
        let routine = std::mem::take(&mut self.sound_routine);
        self.interrupt(routine);
    }

    fn stop_sound(&mut self) {
        self.sounds.stop();
        self.sound_routine = 0;
        self.sound_playing = 0;
    }

    /// `sound_effect`: bleeps 1 and 2, and the story's sounds from 3, which
    /// are prepared, started, stopped and finished with. Number 0 stops, or
    /// finishes with, whatever is playing.
    fn sound_effect(&mut self, a: &[u16]) {
        let number = a.first().copied().unwrap_or(1);
        // Missing operands: start, at the loudest.
        let effect = if a.len() >= 2 { a[1] } else { 2 };
        let volume = if a.len() >= 3 { a[2] } else { 8 };
        match (number, effect) {
            // A bleep takes the place of any sound playing.
            (1 | 2, _) => {
                self.stop_sound();
                self.sounds.bleep(number);
            }
            (_, 1) => self.sounds.prepare(number),
            (0, 2) => {}
            (_, 2) => {
                // The low byte is the volume, 1 to 8 (255 the loudest); from
                // version 5 the high byte is how many times to play it, 255
                // for until stopped. In version 3 the Blorb file says
                // whether it loops.
                let level = match volume as u8 {
                    level @ 1..=8 => level,
                    _ => 8,
                };
                let plays = if self.version >= 5 {
                    match volume >> 8 {
                        255 => None,
                        plays => Some(plays.max(1)),
                    }
                } else if self.sounds.loops(number) {
                    None
                } else {
                    Some(1)
                };
                // The Lurking Horror, the one version 3 story with sounds,
                // starts several in a turn, made for an interpreter slow
                // enough to play most of each (Standard §9, remarks): one
                // started since the last input plays once through first,
                // with the text printed meanwhile on the screen.
                if self.version == 3 && self.sound_playing != 0 && self.sound_this_turn {
                    self.screen.flush();
                    self.sounds.play_through();
                }
                // A sound interrupted does not call its routine.
                self.stop_sound();
                if self.sounds.start(number, level, plays) {
                    self.sound_playing = number;
                    self.sound_this_turn = true;
                    self.sound_routine = if self.version >= 5 { argument(a, 3) } else { 0 };
                }
            }
            (_, 3 | 4) => {
                if number == 0 || number == self.sound_playing {
                    self.stop_sound();
                }
                if effect == 4 && number != 0 {
                    self.sounds.finish_with(number);
                }
            }
            _ => {}
        }
    }

    /// After a click: where it was, in the header extension table.
    fn note_click(&mut self, code: u16) {
        let table = self.word(0x36) as usize;
        if matches!(code, 253 | 254) && table != 0 && self.word(table) >= 2 {
            let (x, y) = self.screen.click();
            self.set_word(table + 2, x);
            self.set_word(table + 4, y);
        }
    }

    // ---- Saved games ----

    fn snapshot(&self) -> Snapshot {
        Snapshot {
            dynamic: self.memory[..self.static_base].to_vec(),
            stack: self.stack.clone(),
            frames: self.frames.clone(),
            pc: self.pc,
        }
    }

    /// Replaces dynamic memory. The transcript and fixed-pitch requests
    /// belong to the session, not to the game, and are kept.
    fn load_dynamic(&mut self, dynamic: &[u8]) {
        let session = self.memory[0x11] & 0x03;
        self.memory[..self.static_base].copy_from_slice(dynamic);
        self.memory[0x11] = self.memory[0x11] & !0x03 | session;
    }

    fn apply(&mut self, snapshot: Snapshot) {
        self.load_dynamic(&snapshot.dynamic);
        self.stack = snapshot.stack;
        self.frames = snapshot.frames;
        self.pc = snapshot.pc;
        self.memory_output.clear();
        self.describe_interpreter();
    }

    /// Completes a save or restore instruction, whose store or branch byte is
    /// at the program counter: 0 failed, 1 saved, 2 restored.
    fn finish_save(&mut self, outcome: u16) {
        if self.version <= 3 {
            self.branch(outcome != 0);
        } else {
            self.store(outcome);
        }
    }

    /// Asks for a file name, offering `default`.
    fn ask_file_name(&mut self, default: &str) -> Option<String> {
        let prompt = format!("File name [{default}]: ");
        for character in prompt.chars() {
            self.screen.print(character);
        }
        self.settle(true);
        let line = self.screen.read_line(0);
        self.settle(true);
        match line {
            Line::Text(name) if name.trim().is_empty() => Some(default.to_string()),
            Line::Text(name) => Some(name.trim().to_string()),
            _ => None,
        }
    }

    fn save(&mut self) {
        let snapshot = self.snapshot();
        let saved = self.ask_file_name(&self.save_name.clone()).is_some_and(|name| {
            let data = super::save::encode(self, &snapshot);
            let written = self.files.write(&name, &data);
            if let Err(error) = &written {
                self.print_text(&format!("Cannot save to {name}: {error}\r"));
            } else {
                self.save_name = name;
            }
            written.is_ok()
        });
        self.finish_save(saved as u16);
    }

    fn restore(&mut self) {
        let restored = self.ask_file_name(&self.save_name.clone()).and_then(|name| {
            let loaded = self
                .files
                .read(&name)
                .and_then(|bytes| super::save::decode(self, &bytes));
            match loaded {
                Ok(snapshot) => {
                    self.save_name = name;
                    Some(snapshot)
                }
                Err(error) => {
                    self.print_text(&format!("Cannot restore from {name}: {error}\r"));
                    None
                }
            }
        });
        match restored {
            Some(snapshot) => {
                self.apply(snapshot);
                self.finish_save(2);
            }
            None => self.finish_save(0),
        }
    }

    fn restart(&mut self) {
        self.undo.clear();
        self.load_dynamic(&self.original.clone());
        if self.version == 6 {
            self.screen.restart(WHITE, BLACK);
        } else {
            self.screen.erase(-1);
        }
        self.start();
    }

    /// True when the story file's checksum matches its header.
    fn verify(&self) -> bool {
        let length = (self.word(0x1a) as usize * self.scale()).min(self.memory.len());
        // The header's checksum covers the file as shipped: dynamic memory
        // is summed from the original, not from the game in progress.
        let sum = (0x40..length).fold(0u16, |sum, address| {
            sum.wrapping_add(*self.original.get(address).unwrap_or(&self.memory[address]) as u16)
        });
        sum == self.word(0x1c)
    }

    // ---- Random numbers ----

    fn random(&mut self, range: i16) -> u16 {
        if range > 0 {
            if self.random_limit != 0 {
                // Predictable mode: count 1, 2, ... up to the seed, repeating.
                self.random_step = self.random_step % self.random_limit + 1;
                return (self.random_step - 1) % range as u16 + 1;
            }
            // Xorshift: plenty for a game, and cheap on a 68020.
            self.random ^= self.random << 13;
            self.random ^= self.random >> 17;
            self.random ^= self.random << 5;
            return ((self.random >> 8) % range as u32) as u16 + 1;
        }
        // Zero asks for real randomness again; a negative number seeds.
        self.random_step = 0;
        self.random_limit = if range > -1000 {
            range.unsigned_abs()
        } else {
            0
        };
        if range <= -1000 {
            self.random = range as u32 | 1;
        }
        0
    }

    // ---- The instruction set ----

    #[inline(always)]
    fn operand(&mut self, kind: u16) -> u16 {
        match kind {
            0 => self.fetch_word(),
            1 => self.fetch_byte() as u16,
            _ => {
                let variable = self.fetch_byte();
                self.variable(variable)
            }
        }
    }

    /// Reads operands described by `kinds`, two bits each from the top;
    /// kind 3 ends the list. Returns how many there were.
    fn operands(&mut self, kinds: u16, a: &mut [u16; 8]) -> usize {
        for (index, slot) in a.iter_mut().enumerate() {
            let kind = kinds >> (14 - 2 * index) & 3;
            if kind == 3 {
                return index;
            }
            *slot = self.operand(kind);
        }
        8
    }

    /// Decodes and executes one instruction.
    fn step(&mut self) {
        let mut a = [0u16; 8];
        let opcode = self.fetch_byte();
        match opcode {
            // Extended form (version 5): an opcode byte, then operand kinds.
            0xbe if self.version >= 5 => {
                let number = self.fetch_byte();
                let kinds = (self.fetch_byte() as u16) << 8 | 0xff;
                let count = self.operands(kinds, &mut a);
                self.extended(number, &a[..count]);
            }
            // Long form: two operands, each a small constant or a variable.
            0x00..=0x7f => {
                a[0] = self.operand(if opcode & 0x40 != 0 { 2 } else { 1 });
                a[1] = self.operand(if opcode & 0x20 != 0 { 2 } else { 1 });
                self.two_operands(opcode & 0x1f, &a[..2]);
            }
            // Short form: one operand or none.
            0x80..=0xbf => match opcode >> 4 & 3 {
                3 => self.no_operands(opcode & 0x0f),
                kind => {
                    a[0] = self.operand(kind as u16);
                    self.one_operand(opcode & 0x0f, a[0]);
                }
            },
            // Variable form: operand kinds follow in one byte, or in two for
            // the calls that take up to seven arguments.
            _ => {
                let number = opcode & 0x1f;
                let variable = opcode & 0x20 != 0;
                let kinds = if variable && (number == 12 || number == 26) {
                    self.fetch_word()
                } else {
                    (self.fetch_byte() as u16) << 8 | 0xff
                };
                let count = self.operands(kinds, &mut a);
                if variable {
                    self.variable_operands(number, &a[..count]);
                } else if count == 0 {
                    self.fault(format!("instruction {opcode:#x} needs operands"));
                } else {
                    // A two-operand instruction may be given fewer or more.
                    self.two_operands(number, &a[..count.max(2)]);
                }
            }
        }
    }

    fn two_operands(&mut self, number: u8, a: &[u16]) {
        let (x, y) = (a[0], a[1]);
        let (signed_x, signed_y) = (x as i16, y as i16);
        match number {
            1 => self.branch(a[1..].contains(&x)),
            2 => self.branch(signed_x < signed_y),
            3 => self.branch(signed_x > signed_y),
            4 => {
                let value = self.adjust_variable(x, -1);
                self.branch(value < signed_y);
            }
            5 => {
                let value = self.adjust_variable(x, 1);
                self.branch(value > signed_y);
            }
            6 => self.branch(self.parent(x) == y),
            7 => self.branch(x & y == y),
            8 => self.store(x | y),
            9 => self.store(x & y),
            10 => self.branch(self.test_attribute(x, y)),
            11 => self.set_attribute(x, y, true),
            12 => self.set_attribute(x, y, false),
            13 => self.poke_variable(x, y),
            14 => self.insert_object(x, y),
            15 => self.store(self.word(x.wrapping_add(y.wrapping_mul(2)) as usize)),
            16 => self.store(self.byte(x.wrapping_add(y) as usize) as u16),
            17 => {
                let value = self.property(x, y);
                self.store(value);
            }
            18 => self.store(self.property_address(x, y)),
            19 => {
                let value = self.next_property(x, y);
                self.store(value);
            }
            20 => self.store(signed_x.wrapping_add(signed_y) as u16),
            21 => self.store(signed_x.wrapping_sub(signed_y) as u16),
            22 => self.store(signed_x.wrapping_mul(signed_y) as u16),
            23 | 24 => {
                if y == 0 {
                    self.fault("division by zero".into());
                } else if number == 23 {
                    self.store(signed_x.wrapping_div(signed_y) as u16);
                } else {
                    self.store(signed_x.wrapping_rem(signed_y) as u16);
                }
            }
            25 if self.version >= 4 => self.call_instruction(a, true),
            26 if self.version >= 5 => self.call_instruction(a, false),
            27 if self.version == 6 => {
                self.settle(true);
                self.screen
                    .set_colour_in(x, y, a.get(2).copied().unwrap_or(-3i16 as u16));
            }
            27 if self.version >= 5 => self.screen.set_colour(x, y),
            28 if self.version >= 5 => self.throw(x, y),
            _ => self.fault(format!("unknown two-operand instruction {number}")),
        }
    }

    fn one_operand(&mut self, number: u8, x: u16) {
        match number {
            0 => self.branch(x == 0),
            1 | 2 => {
                let object = if number == 1 {
                    self.sibling(x)
                } else {
                    self.child(x)
                };
                self.store(object);
                self.branch(object != 0);
            }
            3 => self.store(self.parent(x)),
            4 => self.store(self.property_length(x)),
            5 => {
                self.adjust_variable(x, 1);
            }
            6 => {
                self.adjust_variable(x, -1);
            }
            7 => {
                self.print_string(x as usize);
            }
            8 if self.version >= 4 => self.call_instruction(&[x], true),
            9 => self.remove_object(x),
            10 => self.print_object(x),
            11 => self.return_value(x),
            12 => self.pc = (self.pc as i32 + x as i16 as i32 - 2) as usize,
            13 => {
                self.print_string(self.unpack_at(x, 0x2a));
            }
            14 => {
                let value = self.peek_variable(x);
                self.store(value);
            }
            15 if self.version >= 5 => self.call_instruction(&[x], false),
            15 => self.store(!x),
            _ => self.fault(format!("unknown one-operand instruction {number}")),
        }
    }

    fn no_operands(&mut self, number: u8) {
        match number {
            0 => self.return_value(1),
            1 => self.return_value(0),
            2 => self.pc = self.print_string(self.pc),
            3 => {
                self.print_string(self.pc);
                self.print_code(13);
                self.return_value(1);
            }
            4 => {}
            5 if self.version <= 4 => self.save(),
            6 if self.version <= 4 => self.restore(),
            7 => self.restart(),
            8 => {
                let value = self.pop();
                self.return_value(value);
            }
            // catch: the current depth of calls identifies this routine.
            9 if self.version >= 5 => self.store(self.frames.len() as u16),
            9 => {
                self.pop();
            }
            10 => {
                self.halt.get_or_insert(Halt::Quit);
            }
            11 => self.print_code(13),
            12 => self.show_status(),
            13 => self.branch(self.verify()),
            // piracy: the disk is, of course, genuine.
            15 if self.version >= 5 => self.branch(true),
            _ => self.fault(format!("unknown instruction with no operands {number}")),
        }
    }

    fn variable_operands(&mut self, number: u8, a: &[u16]) {
        let (x, y, z) = (argument(a, 0), argument(a, 1), argument(a, 2));
        match number {
            0 | 12 if !a.is_empty() => self.call_instruction(a, true),
            1 => {
                self.set_word(x.wrapping_add(y.wrapping_mul(2)) as usize, z);
                self.watch_flags();
            }
            2 => {
                self.set_byte(x.wrapping_add(y) as usize, z as u8);
                self.watch_flags();
            }
            3 => self.set_property(x, y, z),
            4 if !a.is_empty() => self.read(a),
            5 => self.print_code(x),
            6 => self.print_text(&(x as i16).to_string()),
            7 => {
                let value = self.random(x as i16);
                self.store(value);
            }
            8 => self.push(x),
            // pull: in version 6 from a user stack if one is given, stored.
            9 if self.version == 6 => {
                let value = if a.is_empty() {
                    self.pop()
                } else {
                    let free = self.word(x as usize).wrapping_add(1);
                    self.set_word(x as usize, free);
                    self.word(x as usize + 2 * free as usize)
                };
                self.store(value);
            }
            9 => {
                let value = self.pop();
                self.poke_variable(x, value);
            }
            10 | 11 | 13 | 14 | 15 | 16 if self.version == 6 => {
                self.settle(true);
                match number {
                    10 => self.screen.split(x as usize, false),
                    11 => {
                        self.screen.set_window(x);
                        self.font_size();
                    }
                    13 => self.screen.erase(x as i16),
                    14 => self.screen.erase_pixels(x),
                    15 => {
                        self.screen
                            .set_cursor_in(x, y, if a.len() > 2 { z } else { -3i16 as u16 })
                    }
                    _ => {
                        let (row, column) = self.screen.cursor();
                        self.set_word(x as usize, row as u16);
                        self.set_word(x as usize + 2, column as u16);
                    }
                }
            }
            10 => self.screen.split(x as usize, self.version <= 3),
            11 => self.screen.select(x == 1),
            13 => self.screen.erase(x as i16),
            14 => self.screen.erase_line(),
            15 => self.screen.set_cursor(x as usize, y as usize),
            16 => {
                let (row, column) = self.screen.cursor();
                self.set_word(x as usize, row as u16);
                self.set_word(x as usize + 2, column as u16);
            }
            17 => self.screen.set_style(x),
            // buffer_mode: output is always word-wrapped.
            18 => {}
            19 => self.select_output(x as i16, y as usize, a.get(2).copied()),
            // input_stream: the keyboard (0) or a command file (1).
            20 => match x {
                0 => self.replay = None,
                1 => self.start_replay(),
                _ => {}
            },
            21 => self.sound_effect(a),
            22 => self.read_char(a),
            23 => {
                // scan_table: the form's top bit selects words, the rest is
                // the length of each entry.
                let form = if a.len() > 3 { a[3] } else { 0x82 };
                let step = (form & 0x7f) as usize;
                let found =
                    (0..z as usize)
                        .map(|index| y as usize + index * step)
                        .find(|&address| {
                            if form & 0x80 != 0 {
                                self.word(address) == x
                            } else {
                                self.byte(address) as u16 == x
                            }
                        });
                self.store(found.unwrap_or(0) as u16);
                self.branch(found.is_some());
            }
            24 if self.version >= 5 => self.store(!x),
            25 | 26 if self.version >= 5 && !a.is_empty() => self.call_instruction(a, false),
            27 if self.version >= 5 => {
                self.tokenise(x as usize, y as usize, z as usize, argument(a, 3) != 0)
            }
            28 if self.version >= 5 => {
                // encode_text: a word of `y` characters at `x + z`.
                let start = x as usize + z as usize;
                let word: Vec<u8> = (0..y as usize)
                    .map(|index| self.byte(start + index))
                    .collect();
                let (encoded, length) = self.encode(&word);
                for (index, &byte) in encoded[..length].iter().enumerate() {
                    self.set_byte(argument(a, 3) as usize + index, byte);
                }
            }
            29 if self.version >= 5 => {
                self.copy_table(x as usize, y as usize, z as i16);
                self.watch_flags();
            }
            30 if self.version >= 5 => {
                // print_table: a rectangle of text, `y` wide and `z` high.
                let height = if a.len() > 2 { z as usize } else { 1 };
                let stride = y as usize + argument(a, 3) as usize;
                self.settle(true);
                let (row, column) = self.screen.cursor();
                for line in 0..height {
                    if line > 0 && self.version == 6 && self.memory_output.is_empty() {
                        // Each row starts below the last, where the first did.
                        self.settle(true);
                        self.screen.next_row(column as u16);
                    } else if line > 0 && self.screen.in_upper() && self.memory_output.is_empty() {
                        self.screen.set_cursor(row + line, column);
                    } else if line > 0 {
                        // The lower window has no cursor to move.
                        self.print_code(13);
                    }
                    for index in 0..y as usize {
                        self.print_code(self.byte(x as usize + line * stride + index) as u16);
                    }
                }
            }
            31 if self.version >= 5 => self.branch(x <= self.frame().argument_count as u16),
            _ => self.fault(format!("unknown variable-operand instruction {number}")),
        }
    }

    fn extended(&mut self, number: u8, a: &[u16]) {
        let (x, y) = (argument(a, 0), argument(a, 1));
        match number {
            0 => self.save(),
            1 => self.restore(),
            2 | 3 => {
                // log_shift and art_shift: left for positive, right for negative.
                let places = y as i16;
                let value = match (places, number) {
                    (16.., _) | (..=-16, 2) => 0,
                    (..=-16, _) => (x as i16 >> 15) as u16,
                    (0.., _) => x << places,
                    (_, 2) => x >> -places,
                    (_, _) => (x as i16 >> -places) as u16,
                };
                self.store(value);
            }
            4 => {
                // set_font: the screen says which fonts it has. In version
                // 6 each window has its own.
                let previous = if self.version == 6 {
                    self.screen.property(-3i16 as u16, 12)
                } else {
                    self.font
                };
                match x {
                    0 => self.store(previous),
                    _ if self.screen.set_font(x) => {
                        self.font = x;
                        if self.version == 6 {
                            self.screen.set_property(-3i16 as u16, 12, x);
                            self.font_size();
                        }
                        self.store(previous);
                    }
                    _ => self.store(0),
                }
            }
            5..=8 | 0x10..=0x14 | 0x19 if self.version == 6 => {
                self.settle(true);
                let z = argument(a, 2);
                // The window operand, where it is optional.
                let window = if a.len() > 2 { z } else { -3i16 as u16 };
                match number {
                    5 => self.screen.draw_picture(x, y, z),
                    6 => {
                        let data = self.screen.picture_data(x);
                        if let Some((first, second)) = data {
                            self.set_word(y as usize, first);
                            self.set_word(y as usize + 2, second);
                        }
                        self.branch(data.is_some());
                    }
                    7 => self.screen.erase_picture(x, y, z),
                    8 => self.screen.set_margins(x, y, window),
                    0x10 => self.screen.move_window(x, y, z),
                    0x11 => self.screen.window_size(x, y, z),
                    0x12 => self.screen.window_style(x, y, z),
                    0x13 => {
                        let value = self.screen.property(x, y);
                        self.store(value);
                    }
                    0x14 => self.screen.scroll_window(x, y),
                    _ => self.screen.set_property(x, y, z),
                }
            }
            // pop_stack: from a user stack if one is given.
            0x15 if self.version == 6 => {
                if a.len() > 1 {
                    let free = self.word(y as usize).wrapping_add(x);
                    self.set_word(y as usize, free);
                } else {
                    for _ in 0..x {
                        self.pop();
                    }
                }
            }
            0x16 if self.version == 6 => {
                for (index, value) in self.screen.mouse().into_iter().enumerate() {
                    self.set_word(x as usize + 2 * index, value);
                }
            }
            0x17 if self.version == 6 => self.screen.set_mouse_window(x),
            // push_stack: onto a user stack, branching if there was room.
            0x18 if self.version == 6 => {
                let free = self.word(y as usize);
                if free != 0 {
                    self.set_word(y as usize + 2 * free as usize, x);
                    self.set_word(y as usize, free - 1);
                }
                self.branch(free != 0);
            }
            // print_form: lines of a length word and that many characters.
            0x1a if self.version == 6 => {
                let mut address = x as usize;
                loop {
                    let length = self.word(address) as usize;
                    if length == 0 {
                        break;
                    }
                    if address != x as usize {
                        self.print_code(13);
                    }
                    for index in 0..length {
                        self.print_code(self.byte(address + 2 + index) as u16);
                    }
                    address += 2 + length;
                }
            }
            // make_menu: a table of a count and the addresses of strings, each
            // a length byte and its characters, as Journey makes it: the
            // menu's title, then its entries. Menus 0 to 2 are the system's.
            0x1b if self.version == 6 => {
                let menu = (y != 0).then(|| {
                    (1..=self.word(y as usize) as usize)
                        .map(|index| {
                            let text = self.word(y as usize + 2 * index) as usize;
                            (1..=self.byte(text) as usize)
                                .map(|at| {
                                    self.character(u16::from(self.byte(text + at)))
                                        .unwrap_or('?')
                                })
                                .collect()
                        })
                        .collect()
                });
                let made = x > 2 && self.screen.make_menu(x, menu);
                self.branch(made);
            }
            // picture_table: pictures are read when drawn.
            0x1c if self.version == 6 => {}
            // buffer_screen: the screen is updated at once, as mode 0 asks.
            0x1d if self.version == 6 => self.store(0),
            9 => {
                // Each state is a copy of dynamic memory: keep only a few.
                if self.undo.len() == UNDO_LEVELS {
                    self.undo.pop_front();
                }
                self.undo.push_back(self.snapshot());
                self.store(1);
            }
            10 => match self.undo.pop_back() {
                Some(snapshot) => {
                    self.apply(snapshot);
                    self.store(2);
                }
                None => self.store(0),
            },
            // print_unicode: a table takes the character as ZSCII, or '?'.
            11 => {
                if let Some(character) = char::from_u32(x as u32).filter(|c| !c.is_control()) {
                    if self.memory_output.is_empty() {
                        self.output(character);
                    } else {
                        self.print_to_table(self.zscii(character));
                    }
                }
            }
            // check_unicode: printed and typed if the screen has it.
            12 => {
                let shown = char::from_u32(x as u32).is_some_and(|c| self.screen.shows(c));
                self.store(if shown { 3 } else { 0 });
            }
            _ => self.fault(format!("unknown extended instruction {number}")),
        }
    }

    /// Version 6: the header gives the current window's font's size,
    /// height first (§8.1.1); Journey reads it in font 4.
    fn font_size(&mut self) {
        let (.., width, height) = self.screen.pixels();
        (self.memory[0x26], self.memory[0x27]) = (height, width);
    }

    /// `throw`: returns `value` from the routine that executed `catch`.
    fn throw(&mut self, value: u16, depth: u16) {
        let depth = depth as usize;
        if depth < 2 || depth > self.frames.len() {
            self.fault("throw to a routine that has returned".into());
            return;
        }
        self.frames.truncate(depth);
        self.return_value(value);
    }

    /// `output_stream`: turns the screen (1), the transcript (2), a memory
    /// table (3) or the command file (4) on, or with a negative number off.
    /// Version 6 may give a table a width: a window's (zero or more) or a
    /// number of pixels (negative); the header gets the width of the text.
    fn select_output(&mut self, stream: i16, table: usize, width: Option<u16>) {
        let formatted = |machine: &Self| {
            machine
                .memory_output
                .last()
                .is_some_and(|table| table.width != u16::MAX)
        };
        match stream {
            1 => self.screen_output = true,
            -1 => self.screen_output = false,
            2 => self.set_transcript(true),
            -2 => self.set_transcript(false),
            4 if self.recording.is_none() => self.start_recording(),
            -4 => self.recording = None,
            3 if self.memory_output.len() < 16 => {
                if formatted(self) {
                    self.flush_word();
                }
                let width = match width {
                    Some(window) if self.version == 6 && window as i16 >= 0 => {
                        self.screen.line_width(window)
                    }
                    Some(pixels) if self.version == 6 => (pixels as i16).unsigned_abs(),
                    _ => u16::MAX,
                };
                self.memory_output.push(Table {
                    address: table,
                    length: 0,
                    width,
                    used: 0,
                    total: 0,
                    word: Vec::new(),
                });
            }
            3 => self.fault("more than 16 nested memory output streams".into()),
            -3 => {
                if formatted(self) {
                    self.flush_word();
                    self.end_table_line();
                }
                if let Some(table) = self.memory_output.pop() {
                    self.set_word(table.address, table.length as u16);
                    if self.version == 6 {
                        let width = if table.width == u16::MAX {
                            table.used
                        } else {
                            table.total
                        };
                        self.set_word(0x30, width);
                    }
                }
            }
            _ => {}
        }
    }

    /// `copy_table`: zeroes `from` when `to` is zero; otherwise copies,
    /// forwards if `size` is negative and as if through a buffer if not.
    fn copy_table(&mut self, from: usize, to: usize, size: i16) {
        let length = size.unsigned_abs() as usize;
        if to == 0 {
            for index in 0..length {
                self.set_byte(from + index, 0);
            }
        } else if size < 0 || to <= from {
            for index in 0..length {
                self.set_byte(to + index, self.byte(from + index));
            }
        } else {
            for index in (0..length).rev() {
                self.set_byte(to + index, self.byte(from + index));
            }
        }
    }
}
