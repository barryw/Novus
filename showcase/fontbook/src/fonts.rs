//! The font catalogue as plain data: what `AvailFonts` reports, grouped into
//! families, the metric tables of an open font, and the tags of an `.otag`
//! file. Nothing here calls the system, so all of it is tested on the host.

use std::fmt::Write;

pub const FSF_UNDERLINED: u8 = 0x01;
pub const FSF_BOLD: u8 = 0x02;
pub const FSF_ITALIC: u8 = 0x04;
pub const FSF_EXTENDED: u8 = 0x08;
pub const FSF_COLORFONT: u8 = 0x40;
pub const FPF_ROMFONT: u8 = 0x01;
pub const FPF_DISKFONT: u8 = 0x02;
pub const FPF_REVPATH: u8 = 0x04;
pub const FPF_TALLDOT: u8 = 0x08;
pub const FPF_WIDEDOT: u8 = 0x10;
pub const FPF_PROPORTIONAL: u8 = 0x20;
pub const FPF_DESIGNED: u8 = 0x40;
pub const AFF_MEMORY: u16 = 0x01;
pub const AFF_DISK: u16 = 0x02;
pub const AFF_OTAG: u16 = 0x10;

/// One font at one size, as `AvailFonts` or the system font list reports it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// The name a font is opened by, such as `topaz.font`.
    pub name: String,
    pub size: u16,
    pub style: u8,
    pub flags: u8,
    /// `AFF_` bits: where the font is, and whether it is an outline.
    pub kind: u16,
}

/// Reads the buffer `AvailFonts` filled: a count, then for each font a type
/// word, a name pointer, a height, a style byte and a flags byte. The names
/// lie in the buffer too; `base` is the buffer's address, which turns each
/// pointer into an offset. Entries whose name is not inside the buffer are
/// left out.
pub fn decode_avail_fonts(words: &[u16], base: u32) -> Vec<Entry> {
    let count = words.first().copied().unwrap_or(0) as usize;
    let byte = |offset: usize| words.get(offset / 2).map(|word| word.to_be_bytes()[offset % 2]);
    let mut entries = Vec::with_capacity(count);
    for record in words.get(1..).unwrap_or(&[]).chunks_exact(5).take(count) {
        let pointer = (record[1] as u32) << 16 | record[2] as u32;
        let Some(start) = pointer.checked_sub(base).map(|offset| offset as usize) else { continue };
        let name: Vec<u8> = (start..).map_while(|offset| byte(offset).filter(|&byte| byte != 0)).collect();
        if name.is_empty() || byte(start + name.len()).is_none() {
            continue;
        }
        let [style, flags] = record[4].to_be_bytes();
        entries.push(Entry { name: latin1(&name), size: record[3], style, flags, kind: record[0] });
    }
    entries
}

/// Amiga text is ISO 8859-1: every byte is the character of the same number.
pub fn latin1(bytes: &[u8]) -> String {
    bytes.iter().map(|&byte| byte as char).collect()
}

/// The reverse of [`latin1`]; a character outside ISO 8859-1 becomes `?`.
pub fn to_latin1(text: &str) -> Vec<u8> {
    text.chars().map(|character| u8::try_from(character as u32).unwrap_or(b'?')).collect()
}

/// All sizes of one font.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Family {
    /// The name without `.font`.
    pub name: String,
    /// The sizes that exist, ascending.
    pub sizes: Vec<u16>,
    pub style: u8,
    pub flags: u8,
    pub kind: u16,
}

impl Family {
    /// The name the font is opened by.
    pub fn file_name(&self) -> String {
        format!("{}.font", self.name)
    }

    /// True for an outline font, which exists at any size.
    pub fn is_outline(&self) -> bool {
        self.kind & AFF_OTAG != 0
    }

    /// The size nearest to `wanted` among those that exist.
    pub fn nearest_size(&self, wanted: u16) -> u16 {
        self.sizes.iter().copied().min_by_key(|&size| size.abs_diff(wanted)).unwrap_or(wanted)
    }

    pub fn sizes_text(&self) -> String {
        self.sizes.iter().map(u16::to_string).collect::<Vec<_>>().join(" ")
    }

    pub fn kind_text(&self) -> &'static str {
        match (self.kind & AFF_OTAG != 0, self.kind & AFF_DISK != 0, self.kind & AFF_MEMORY != 0) {
            (true, ..) => "Outline",
            (_, true, true) => "Disk+Mem",
            (_, true, false) => "Disk",
            _ if self.flags & FPF_ROMFONT != 0 => "ROM",
            _ => "Memory",
        }
    }
}

/// Groups entries into families, ordered by name without regard to case.
/// An outline font is reported both as an outline and, for sizes already
/// made, as a bitmap: the family is an outline if any entry says so.
pub fn families(entries: &[Entry]) -> Vec<Family> {
    let mut families: Vec<Family> = Vec::new();
    for entry in entries {
        let name = entry.name.strip_suffix(".font").unwrap_or(&entry.name);
        let position = match families.iter().position(|family| family.name.eq_ignore_ascii_case(name)) {
            Some(position) => position,
            None => {
                families.push(Family { name: name.to_string(), sizes: Vec::new(), style: 0, flags: 0, kind: 0 });
                families.len() - 1
            }
        };
        let family = &mut families[position];
        if !family.sizes.contains(&entry.size) {
            family.sizes.push(entry.size);
        }
        family.style |= entry.style;
        family.flags |= entry.flags;
        family.kind |= entry.kind;
    }
    for family in &mut families {
        family.sizes.sort_unstable();
    }
    families.sort_by_key(|family| family.name.to_ascii_lowercase());
    families
}

/// Names the bits of a style byte.
pub fn style_text(style: u8) -> String {
    let names = [(FSF_BOLD, "bold"), (FSF_ITALIC, "italic"), (FSF_UNDERLINED, "underlined"), (FSF_EXTENDED, "extended"), (FSF_COLORFONT, "colour")];
    let text = names.iter().filter(|(bit, _)| style & bit != 0).map(|(_, name)| *name).collect::<Vec<_>>().join(" ");
    if text.is_empty() { "plain".to_string() } else { text }
}

/// Names the bits of a flags byte.
pub fn flags_text(flags: u8) -> String {
    let names = [(FPF_PROPORTIONAL, "proportional"), (FPF_DESIGNED, "designed"), (FPF_ROMFONT, "rom"), (FPF_DISKFONT, "disk"), (FPF_REVPATH, "reverse"), (FPF_TALLDOT, "talldot"), (FPF_WIDEDOT, "widedot")];
    let text = names.iter().filter(|(bit, _)| flags & bit != 0).map(|(_, name)| *name).collect::<Vec<_>>().join(" ");
    if text.is_empty() { "fixed".to_string() } else { text }
}

/// The text catalogue that "Print list" and `fontbook LIST` write.
pub fn catalogue(families: &[Family]) -> String {
    let width = families.iter().map(|family| family.name.len()).max().unwrap_or(0).max(6);
    let mut text = format!("{:width$}  {:8}  {:28}  Sizes\n", "Family", "Kind", "Style and flags");
    for family in families {
        let attributes = format!("{}, {}", style_text(family.style), flags_text(family.flags & !(FPF_ROMFONT | FPF_DISKFONT)));
        let _ = writeln!(text, "{:width$}  {:8}  {:28}  {}", family.name, family.kind_text(), attributes, family.sizes_text());
    }
    let sizes: usize = families.iter().map(|family| family.sizes.len()).sum();
    let _ = writeln!(text, "{} families, {} sizes", families.len(), sizes);
    text
}

/// What the tables of a `TextFont` say about one character.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Glyph {
    /// Bit offset of the glyph in each row of the font's character data.
    pub offset: u16,
    /// Width of the glyph in bits.
    pub width: u16,
    /// How far the pen advances (`tf_CharSpace`), or the font's `tf_XSize`.
    pub space: i16,
    /// How far the pen moves before the glyph is drawn (`tf_CharKern`).
    pub kern: i16,
}

/// A copy of the fields and tables of an open `TextFont`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Metrics {
    pub y_size: u16,
    pub x_size: u16,
    pub baseline: u16,
    pub bold_smear: u16,
    pub style: u8,
    pub flags: u8,
    pub accessors: u16,
    pub lo_char: u8,
    pub hi_char: u8,
    /// Bytes in a row of the character data.
    pub modulo: u16,
    /// Offset and width for `lo_char` to `hi_char`, then for the glyph shown
    /// for every other character.
    pub char_loc: Vec<(u16, u16)>,
    pub char_space: Option<Vec<i16>>,
    pub char_kern: Option<Vec<i16>>,
}

impl Metrics {
    /// The entry of the tables that `code` is drawn with.
    pub fn index(&self, code: u8) -> usize {
        if (self.lo_char..=self.hi_char).contains(&code) { (code - self.lo_char) as usize } else { self.char_loc.len().saturating_sub(1) }
    }

    pub fn glyph(&self, code: u8) -> Option<Glyph> {
        let index = self.index(code);
        let &(offset, width) = self.char_loc.get(index)?;
        let space = self.char_space.as_ref().and_then(|table| table.get(index).copied()).unwrap_or(self.x_size as i16);
        let kern = self.char_kern.as_ref().and_then(|table| table.get(index).copied()).unwrap_or(0);
        Some(Glyph { offset, width, space, kern })
    }

    /// Checks that the tables agree with each other: the rules `Text` relies
    /// on when it reads them.
    pub fn validate(&self) -> Result<(), String> {
        if self.y_size == 0 {
            return Err("height is zero".into());
        }
        if self.lo_char > self.hi_char {
            return Err(format!("tf_LoChar {} is above tf_HiChar {}", self.lo_char, self.hi_char));
        }
        if self.baseline >= self.y_size {
            return Err(format!("baseline {} is not inside the height {}", self.baseline, self.y_size));
        }
        let glyphs = (self.hi_char - self.lo_char) as usize + 2;
        if self.char_loc.len() != glyphs {
            return Err(format!("tf_CharLoc has {} entries for {glyphs} glyphs", self.char_loc.len()));
        }
        for (name, table) in [("tf_CharSpace", &self.char_space), ("tf_CharKern", &self.char_kern)] {
            if table.as_ref().is_some_and(|table| table.len() != glyphs) {
                return Err(format!("{name} does not have {glyphs} entries"));
            }
        }
        if self.flags & FPF_PROPORTIONAL != 0 && self.char_space.is_none() {
            return Err("proportional font without tf_CharSpace".into());
        }
        let row_bits = self.modulo as u32 * 8;
        for (index, &(offset, width)) in self.char_loc.iter().enumerate() {
            if offset as u32 + width as u32 > row_bits {
                return Err(format!("glyph {index} ends at bit {} of a {row_bits}-bit row", offset as u32 + width as u32));
            }
        }
        Ok(())
    }
}

const OT_INDIRECT: u32 = 0x8000;
const OT_FILE_IDENT: u32 = 0x8000_1001;
const OT_ENGINE: u32 = 0x8000_9002;
const OT_AVAIL_SIZES: u32 = 0x8000_9020;

/// One tag of an `.otag` file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OTag {
    pub tag: u32,
    pub value: OTagValue,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OTagValue {
    Number(u32),
    Text(String),
    Sizes(Vec<u16>),
}

impl OTag {
    /// The name `diskfont/diskfonttag.h` gives the tag.
    pub fn name(&self) -> String {
        let names = [
            (OT_FILE_IDENT, "FileIdent"), (OT_ENGINE, "Engine"), (0x8000_9003, "Family"), (0x8000_A005, "BName"), (0x8000_A006, "IName"),
            (0x8000_A007, "BIName"), (0x8000_A009, "RName"), (0x8000_1010, "SymbolSet"), (0x8000_1011, "YSizeFactor"), (0x8000_2012, "SpaceWidth"),
            (0x8000_2013, "IsFixed"), (0x8000_1014, "SerifFlag"), (0x8000_1015, "StemWeight"), (0x8000_1016, "SlantStyle"), (0x8000_1017, "HorizStyle"),
            (0x8000_2018, "SpaceFactor"), (0x8000_2019, "InhibitAlgoStyle"), (OT_AVAIL_SIZES, "AvailSizes"), (0x8000_1100, "SpecCount"),
        ];
        match names.iter().find(|(tag, _)| *tag == self.tag) {
            Some((_, name)) => format!("OT_{name}"),
            None if self.tag & !0x800F == 0x8000_1100 => format!("OT_Spec{}", self.tag & 15),
            None => format!("tag {:08X}", self.tag),
        }
    }

    pub fn value_text(&self) -> String {
        match &self.value {
            OTagValue::Number(number) => format!("{number} (0x{number:X})"),
            OTagValue::Text(text) => text.clone(),
            OTagValue::Sizes(sizes) => sizes.iter().map(u16::to_string).collect::<Vec<_>>().join(" "),
        }
    }
}

/// Reads the tag list an `.otag` file holds: pairs of big-endian longwords
/// up to `TAG_DONE`, the first of which is `OT_FileIdent` with the file's
/// size. The data of a tag with `OT_Indirect` set is an offset into the file.
pub fn parse_otag(bytes: &[u8]) -> Result<Vec<OTag>, String> {
    let long = |offset: usize| bytes.get(offset..offset + 4).map(|four| u32::from_be_bytes([four[0], four[1], four[2], four[3]]));
    if long(0) != Some(OT_FILE_IDENT) || long(4) != Some(bytes.len() as u32) {
        return Err("not an .otag file: OT_FileIdent does not give the file's size".into());
    }
    let mut tags = Vec::new();
    for offset in (0..).step_by(8) {
        let (Some(tag), Some(data)) = (long(offset), long(offset + 4)) else { return Err("tag list has no TAG_DONE".into()) };
        if tag == 0 {
            break;
        }
        let value = if tag & OT_INDIRECT == 0 {
            OTagValue::Number(data)
        } else if tag == OT_AVAIL_SIZES {
            let word = |index: usize| bytes.get(data as usize + index * 2..data as usize + index * 2 + 2).map(|two| u16::from_be_bytes([two[0], two[1]]));
            let count = word(0).ok_or("OT_AvailSizes points outside the file")? as usize;
            // A font engine reads all `count` words, so all must be in the file.
            OTagValue::Sizes((1..=count).map(word).collect::<Option<_>>().ok_or("OT_AvailSizes runs past the end of the file")?)
        } else {
            // A font engine reads the text up to its NUL, so the NUL must be in the file.
            let text = bytes.get(data as usize..).ok_or_else(|| format!("tag {tag:08X} points outside the file"))?;
            let end = text.iter().position(|&byte| byte == 0).ok_or_else(|| format!("the text of tag {tag:08X} does not end inside the file"))?;
            OTagValue::Text(latin1(&text[..end]))
        };
        tags.push(OTag { tag, value });
    }
    Ok(tags)
}

/// The engine an outline font is drawn by (`OT_Engine`), such as `bullet`.
pub fn otag_engine(tags: &[OTag]) -> Option<&str> {
    tags.iter().find(|tag| tag.tag == OT_ENGINE).and_then(|tag| match &tag.value {
        OTagValue::Text(text) => Some(text.as_str()),
        _ => None,
    })
}

/// The file as the tag list a font engine wants: longwords in memory at
/// `base`, with that address added to the data of every indirect tag.
pub fn relocate_otag(bytes: &[u8], base: u32) -> Vec<u32> {
    let mut words: Vec<u32> = bytes.chunks(4).map(|four| four.iter().fold(0, |word, &byte| word << 8 | byte as u32) << (8 * (4 - four.len()))).collect();
    for pair in words.chunks_exact_mut(2) {
        if pair[0] == 0 {
            break;
        }
        if pair[0] & OT_INDIRECT != 0 {
            pair[1] = pair[1].wrapping_add(base);
        }
    }
    words
}

/// Where the window was when it was last snapshot, as the preferences file
/// and the icon's tool types hold it: `LEFT=10 TOP=20 WIDTH=500 HEIGHT=300`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Snapshot {
    pub left: i16,
    pub top: i16,
    pub width: u16,
    pub height: u16,
}

impl Snapshot {
    pub fn parse(text: &str) -> Option<Self> {
        let field = |name: &str| text.split_whitespace().find_map(|part| part.strip_prefix(name)?.strip_prefix('=')?.parse::<i32>().ok());
        let (left, top, width, height) = (field("LEFT")?, field("TOP")?, field("WIDTH")?, field("HEIGHT")?);
        // A window smaller than this cannot hold the gadgets; one larger than any screen is a damaged file.
        let sane = (0..=16000).contains(&left) && (0..=16000).contains(&top) && (64..=16000).contains(&width) && (48..=16000).contains(&height);
        sane.then_some(Self { left: left as i16, top: top as i16, width: width as u16, height: height as u16 })
    }

    pub fn format(&self) -> String {
        format!("LEFT={} TOP={} WIDTH={} HEIGHT={}", self.left, self.top, self.width, self.height)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(name: &str, size: u16, kind: u16) -> Entry {
        Entry { name: name.into(), size, style: 0, flags: FPF_DESIGNED, kind }
    }

    #[test]
    fn avail_fonts_buffer_is_decoded() {
        // Two entries at base 0x1000; the names follow the entries, at byte 22 and 34.
        let mut words = vec![2u16, AFF_MEMORY, 0, 0x1000 + 22, 8, 0x0041, AFF_DISK, 0, 0x1000 + 34, 11, 0x0262];
        for name in [&b"topaz.font\0\0"[..], &b"ruby.font\0\0\0"[..]] {
            words.extend(name.chunks(2).map(|pair| u16::from_be_bytes([pair[0], pair[1]])));
        }
        let entries = decode_avail_fonts(&words, 0x1000);
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0], Entry { name: "topaz.font".into(), size: 8, style: 0, flags: 0x41, kind: AFF_MEMORY });
        assert_eq!(entries[1], Entry { name: "ruby.font".into(), size: 11, style: 2, flags: 0x62, kind: AFF_DISK });
        // A name pointer outside the buffer drops the entry instead of reading beyond it.
        words[3] = 0x4000;
        assert_eq!(decode_avail_fonts(&words, 0x1000).len(), 1);
        assert!(decode_avail_fonts(&[], 0).is_empty());
        assert!(decode_avail_fonts(&[9, 1, 0], 0).is_empty());
    }

    #[test]
    fn entries_group_into_sorted_families() {
        let list = [entry("topaz.font", 9, AFF_MEMORY), entry("CGTimes.font", 24, AFF_DISK | AFF_OTAG), entry("Topaz.font", 8, AFF_DISK), entry("topaz.font", 9, AFF_DISK)];
        let families = families(&list);
        assert_eq!(families.iter().map(|family| family.name.as_str()).collect::<Vec<_>>(), ["CGTimes", "topaz"]);
        assert_eq!(families[1].sizes, [8, 9]);
        assert_eq!(families[1].kind_text(), "Disk+Mem");
        assert!(families[0].is_outline());
        assert_eq!(families[1].nearest_size(100), 9);
        assert_eq!(families[1].file_name(), "topaz.font");
        let text = catalogue(&families);
        assert!(text.contains("topaz") && text.ends_with("2 families, 3 sizes\n"));
    }

    fn topaz_like() -> Metrics {
        Metrics { y_size: 8, x_size: 8, baseline: 6, lo_char: 32, hi_char: 34, modulo: 4, char_loc: vec![(0, 8), (8, 8), (16, 8), (24, 8)], ..Metrics::default() }
    }

    #[test]
    fn metrics_are_validated() {
        let good = topaz_like();
        assert_eq!(good.validate(), Ok(()));
        assert_eq!(good.glyph(33), Some(Glyph { offset: 8, width: 8, space: 8, kern: 0 }));
        // A character the font lacks is drawn with the last glyph.
        assert_eq!(good.glyph(200).map(|glyph| glyph.offset), Some(24));
        let cases: [fn(&mut Metrics); 5] = [
            |metrics| metrics.baseline = 8,
            |metrics| metrics.char_loc[3] = (30, 8),
            |metrics| metrics.char_loc.truncate(3),
            |metrics| metrics.flags = FPF_PROPORTIONAL,
            |metrics| metrics.char_space = Some(vec![8, 8, 8]),
        ];
        for break_it in cases {
            let mut bad = topaz_like();
            break_it(&mut bad);
            assert!(bad.validate().is_err(), "{bad:?}");
        }
    }

    #[test]
    fn otag_file_is_parsed_and_relocated() {
        // FileIdent, Engine -> "bullet" at 40, AvailSizes -> 2 sizes at 48, IsFixed, TAG_DONE.
        let mut file = Vec::new();
        for long in [OT_FILE_IDENT, 54, OT_ENGINE, 40, OT_AVAIL_SIZES, 48, 0x8000_2013, 1, 0, 0] {
            file.extend(long.to_be_bytes());
        }
        file.extend(b"bullet\0\0");
        file.extend([0, 2, 0, 12, 0, 24]);
        let tags = parse_otag(&file).unwrap();
        assert_eq!(otag_engine(&tags), Some("bullet"));
        assert_eq!(tags[2].value, OTagValue::Sizes(vec![12, 24]));
        assert_eq!((tags[3].name().as_str(), tags[1].name().as_str()), ("OT_IsFixed", "OT_Engine"));
        let words = relocate_otag(&file, 0x10000);
        assert_eq!(&words[..8], [OT_FILE_IDENT, 54, OT_ENGINE, 0x10000 + 40, OT_AVAIL_SIZES, 0x10000 + 48, 0x8000_2013, 1]);
        // Sizes cut short, and a text with no NUL before the end of the file.
        let (mut short, mut open) = (file[..52].to_vec(), file[..46].to_vec());
        (short[7], open[7]) = (52, 46);
        open[16..20].fill(0); // TAG_DONE after OT_Engine
        assert_eq!(parse_otag(&short).unwrap_err(), "OT_AvailSizes runs past the end of the file");
        assert!(parse_otag(&open).unwrap_err().contains("does not end inside the file"));
        file[7] = 99;
        assert!(parse_otag(&file).is_err());
    }

    #[test]
    fn snapshot_round_trips() {
        let snapshot = Snapshot { left: 12, top: 30, width: 520, height: 300 };
        assert_eq!(Snapshot::parse(&snapshot.format()), Some(snapshot));
        assert_eq!(Snapshot::parse("TOP=1 WIDTH=100 HEIGHT=100"), None);
        assert_eq!(Snapshot::parse("LEFT=0 TOP=0 WIDTH=5 HEIGHT=100"), None);
        assert_eq!(Snapshot::parse("LEFT=x TOP=0 WIDTH=500 HEIGHT=100"), None);
    }

    #[test]
    fn latin1_round_trips() {
        assert_eq!(to_latin1(&latin1(&[65, 0xE9, 0xFF])), [65, 0xE9, 0xFF]);
        assert_eq!(to_latin1("\u{20AC}"), b"?");
    }
}
