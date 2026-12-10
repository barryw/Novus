//! Z-machine text: decoding packed strings, encoding dictionary words, and
//! the dictionary itself.

use super::machine::Machine;

/// The three alphabets of versions 2 and later. In A2, the first two
/// positions are an escape and a line break, not characters.
const ALPHABETS: [&[u8; 26]; 3] = [
    b"abcdefghijklmnopqrstuvwxyz",
    b"ABCDEFGHIJKLMNOPQRSTUVWXYZ",
    b"  0123456789.,!?_#'\"/\\-:()",
];

/// Version 1's A2: after the escape, characters only, with `<`; its line
/// break is Z-character 1.
const VERSION_1_A2: &[u8; 26] = b" 0123456789.,!?_#'\"/\\<-:()";

/// The characters of ZSCII codes 155 upwards, unless the story replaces them.
const EXTRA_CHARACTERS: &str =
    "äöüÄÖÜß»«ëïÿËÏáéíóúýÁÉÍÓÚÝàèìòùÀÈÌÒÙâêîôûÂÊÎÔÛåÅøØãñõÃÑÕæÆçÇþðÞÐ£œŒ¡¿";

impl Machine<'_> {
    /// Reads the alphabet and extra-character tables a version 5 story may
    /// supply in place of the standard ones.
    pub fn load_text_tables(&mut self) {
        self.alphabets = ALPHABETS.map(|alphabet| *alphabet);
        if self.version == 1 {
            self.alphabets[2] = *VERSION_1_A2;
        }
        self.extra_characters = EXTRA_CHARACTERS.chars().collect();
        if self.version < 5 {
            return;
        }
        let table = self.word(0x34) as usize;
        if table != 0 {
            for index in 0..78 {
                self.alphabets[index / 26][index % 26] = self.byte(table + index);
            }
        }
        // Word 3 of the header extension table is the Unicode table.
        let extension = self.word(0x36) as usize;
        if extension != 0 && self.word(extension) >= 3 {
            let table = self.word(extension + 6) as usize;
            if table != 0 {
                let count = self.byte(table) as usize;
                self.extra_characters = (0..count)
                    .map(|index| {
                        char::from_u32(self.word(table + 1 + 2 * index) as u32).unwrap_or('?')
                    })
                    .collect();
            }
        }
    }

    /// Decodes the packed string at `address` into ZSCII codes and returns
    /// the address after it.
    pub fn decode(&self, address: usize, codes: &mut Vec<u16>) -> usize {
        self.decode_string(address, codes, true)
    }

    /// Versions 1 and 2 shift with Z-characters 2 and 3 for one character
    /// and 4 and 5 until shifted again, each relative to the alphabet locked
    /// in; version 1's 1 is a line break and version 2's the one block of
    /// abbreviations. Later versions shift with 4 and 5 for one character
    /// and have three blocks of abbreviations.
    fn decode_string(
        &self,
        mut address: usize,
        codes: &mut Vec<u16>,
        abbreviations: bool,
    ) -> usize {
        let early = self.version <= 2;
        // The alphabet locked in (versions 1 and 2), and the one for the
        // next character.
        let mut lock = 0;
        let mut alphabet = 0;
        // Set after an abbreviation character: which block of 32 it selects.
        let mut abbreviation = None;
        // A ten-bit ZSCII code in progress: zero, one or two halves read.
        let mut escape = 0;
        let mut high = 0;
        loop {
            let word = self.word(address);
            address += 2;
            for shift in [10, 5, 0] {
                let z = (word >> shift) & 0x1f;
                if let Some(block) = abbreviation.take() {
                    if abbreviations {
                        let entry =
                            self.abbreviations + 2 * (32 * (block as usize - 1) + z as usize);
                        self.decode_string(2 * self.word(entry) as usize, codes, false);
                    }
                } else if escape == 1 {
                    high = z;
                    escape = 2;
                } else if escape == 2 {
                    codes.push(high << 5 | z);
                    escape = 0;
                } else {
                    match z {
                        0 => codes.push(32),
                        1 if self.version == 1 => codes.push(13),
                        1 if early => abbreviation = Some(1),
                        2 | 3 if early => {
                            alphabet = (lock + z as usize - 1) % 3;
                            continue;
                        }
                        4 | 5 if early => {
                            lock = (lock + z as usize - 3) % 3;
                            alphabet = lock;
                            continue;
                        }
                        1..=3 => abbreviation = Some(z),
                        4 | 5 => {
                            alphabet = z as usize - 3;
                            continue;
                        }
                        6 if alphabet == 2 => escape = 1,
                        7 if alphabet == 2 && self.version != 1 => codes.push(13),
                        _ => codes.push(self.alphabets[alphabet][z as usize - 6] as u16),
                    }
                }
                alphabet = lock;
            }
            if word & 0x8000 != 0 || address >= self.memory.len() {
                return address;
            }
        }
    }

    /// The character a ZSCII code prints as, if any.
    pub fn character(&self, code: u16) -> Option<char> {
        match code {
            13 => Some('\n'),
            32..=126 => Some(code as u8 as char),
            155..=251 => Some(
                self.extra_characters
                    .get(code as usize - 155)
                    .copied()
                    .unwrap_or('?'),
            ),
            _ => None,
        }
    }

    /// The ZSCII code of a typed character; `?` for one ZSCII lacks.
    pub fn zscii(&self, character: char) -> u8 {
        match character {
            ' '..='~' => character as u8,
            _ => match self
                .extra_characters
                .iter()
                .position(|&extra| extra == character)
            {
                Some(index) => (155 + index) as u8,
                None => b'?',
            },
        }
    }

    /// Encodes a word as the dictionary stores it: four bytes in version 3,
    /// six later. Longer words are cut; shorter ones are padded.
    pub fn encode(&self, word: &[u8]) -> ([u8; 6], usize) {
        let length = if self.version <= 3 { 6 } else { 9 };
        // The one-character shifts to A1 and A2; version 1's A2 has a
        // character where later ones have the line break.
        let (to_a1, to_a2) = if self.version <= 2 { (2, 3) } else { (4, 5) };
        let first_a2 = if self.version == 1 { 1 } else { 2 };
        let mut z = Vec::with_capacity(length + 4);
        for &code in word {
            if z.len() >= length {
                break;
            }
            if code == b' ' {
                z.push(0);
            } else if let Some(index) = self.alphabets[0].iter().position(|&c| c == code) {
                z.push(index as u8 + 6);
            } else if let Some(index) = self.alphabets[1].iter().position(|&c| c == code) {
                z.extend([to_a1, index as u8 + 6]);
            } else if let Some(index) = self.alphabets[2]
                .iter()
                .skip(first_a2)
                .position(|&c| c == code)
            {
                z.extend([to_a2, (index + first_a2) as u8 + 6]);
            } else {
                z.extend([to_a2, 6, code >> 5, code & 0x1f]);
            }
        }
        z.resize(length, 5);
        let mut bytes = [0; 6];
        for (index, triple) in z.chunks(3).enumerate() {
            let last = (index + 1) * 3 == length;
            let packed = (last as u16) << 15
                | (triple[0] as u16) << 10
                | (triple[1] as u16) << 5
                | triple[2] as u16;
            bytes[2 * index..2 * index + 2].copy_from_slice(&packed.to_be_bytes());
        }
        (bytes, length / 3 * 2)
    }

    /// The address of `word`'s entry in `dictionary`, or zero.
    fn lookup(&self, dictionary: usize, word: &[u8]) -> u16 {
        let (encoded, length) = self.encode(word);
        let encoded = &encoded[..length];
        let header = dictionary + 1 + self.byte(dictionary) as usize;
        let entry_length = self.byte(header) as usize;
        let count = self.word(header + 1) as i16;
        let entry = |index: usize| header + 3 + index * entry_length;
        let key = |index: usize| {
            self.memory
                .get(entry(index)..entry(index) + length)
                .unwrap_or(&[])
        };
        if count < 0 {
            // A negative count marks an unsorted dictionary.
            return (0..count.unsigned_abs() as usize)
                .find(|&i| key(i) == encoded)
                .map_or(0, |i| entry(i) as u16);
        }
        let (mut low, mut high) = (0, count as usize);
        while low < high {
            let middle = (low + high) / 2;
            match key(middle).cmp(encoded) {
                std::cmp::Ordering::Less => low = middle + 1,
                std::cmp::Ordering::Greater => high = middle,
                std::cmp::Ordering::Equal => return entry(middle) as u16,
            }
        }
        0
    }

    /// Splits the text buffer at `text` into words and writes each word's
    /// dictionary entry, length and position to the parse buffer at `parse`.
    /// With `known_only`, a word the dictionary lacks leaves its slot alone.
    pub fn tokenise(&mut self, text: usize, parse: usize, dictionary: usize, known_only: bool) {
        let dictionary = if dictionary == 0 {
            self.dictionary
        } else {
            dictionary
        };
        let (start, length) = if self.version >= 5 {
            (2, self.byte(text + 1) as usize)
        } else {
            (
                1,
                (1..256)
                    .find(|&offset| self.byte(text + offset) == 0)
                    .map_or(0, |end| end - 1),
            )
        };
        let input: Vec<u8> = (0..length)
            .map(|index| self.byte(text + start + index))
            .collect();
        let separator_count = self.byte(dictionary) as usize;
        let separators: Vec<u8> = (0..separator_count)
            .map(|index| self.byte(dictionary + 1 + index))
            .collect();

        // (position, length) of each word; a separator is a word by itself.
        let mut words = Vec::new();
        let mut word_start = None;
        for (index, &code) in input.iter().enumerate() {
            let separator = separators.contains(&code);
            if code == b' ' || separator {
                if let Some(start) = word_start.take() {
                    words.push((start, index - start));
                }
                if separator {
                    words.push((index, 1));
                }
            } else if word_start.is_none() {
                word_start = Some(index);
            }
        }
        if let Some(start) = word_start {
            words.push((start, length - start));
        }

        words.truncate(self.byte(parse) as usize);
        self.set_byte(parse + 1, words.len() as u8);
        for (index, &(position, length)) in words.iter().enumerate() {
            let entry = self.lookup(dictionary, &input[position..position + length]);
            if entry == 0 && known_only {
                continue;
            }
            let slot = parse + 2 + 4 * index;
            self.set_word(slot, entry);
            self.set_byte(slot + 2, length as u8);
            self.set_byte(slot + 3, (start + position) as u8);
        }
    }
}
