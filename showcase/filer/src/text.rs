//! Text that crosses the AmigaDOS boundary: Latin-1 strings, paths,
//! protection bits, sizes and requester texts. No system calls, so the unit
//! tests run on the development machine.

use std::ffi::CString;

/// The longest file name a `FileInfoBlock` can report.
pub const MAX_NAME: usize = 107;
/// The longest comment the ROM filing system and `RAM:` store.
pub const MAX_COMMENT: usize = 79;

/// AmigaDOS text is ISO Latin-1: each byte is the character of that number.
pub fn latin1(bytes: &[u8]) -> String {
    bytes.iter().take_while(|&&byte| byte != 0).map(|&byte| byte as char).collect()
}

/// The Latin-1 C string for `text`; a character outside Latin-1 becomes `?`
/// and the text ends at a NUL.
pub fn to_cstring(text: &str) -> CString {
    let bytes: Vec<u8> = text.chars().take_while(|&c| c != '\0').map(|c| u8::try_from(c as u32).unwrap_or(b'?')).collect();
    CString::new(bytes).unwrap_or_default()
}

/// `dir` and `name` as one path: `RAM:` + `a` is `RAM:a`, `RAM:a` + `b` is `RAM:a/b`.
pub fn join(dir: &str, name: &str) -> String {
    if dir.is_empty() || dir.ends_with(':') || dir.ends_with('/') { format!("{dir}{name}") } else { format!("{dir}/{name}") }
}

/// The last component of a path.
pub fn file_part(path: &str) -> &str {
    path.rsplit(['/', ':']).next().unwrap_or(path)
}

/// The path of the directory holding `path`; `None` for a volume root.
pub fn parent(path: &str) -> Option<&str> {
    let name = file_part(path);
    if name.is_empty() {
        return None;
    }
    let head = &path[..path.len() - name.len()];
    Some(head.strip_suffix('/').unwrap_or(head))
}

/// The volume or assign part of a path, with its colon.
pub fn root(path: &str) -> Option<&str> {
    path.find(':').map(|colon| &path[..=colon])
}

/// True for the name of a Workbench icon file.
pub fn is_icon(name: &str) -> bool {
    name.len() > 5 && name.is_char_boundary(name.len() - 5) && name[name.len() - 5..].eq_ignore_ascii_case(".info")
}

/// Why a name cannot be given to a file.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum BadName {
    Empty,
    TooLong,
    Separator,
}

/// Checks a single file name before it is handed to AmigaDOS, which cuts a
/// long name short on some filing systems instead of refusing it.
pub fn check_name(name: &str) -> Result<(), BadName> {
    if name.is_empty() {
        Err(BadName::Empty)
    } else if name.chars().count() > MAX_NAME {
        Err(BadName::TooLong)
    } else if name.contains(['/', ':']) {
        Err(BadName::Separator)
    } else {
        Ok(())
    }
}

/// A size in at most seven columns: bytes up to 9,999,999, then megabytes.
pub fn size_text(size: u32) -> String {
    if size < 10_000_000 { size.to_string() } else { format!("{}.{}M", size >> 20, (u64::from(size & 0xF_FFFF) * 10) >> 20) }
}

const FLAGS: [(char, u32, bool); 8] =
    [('h', 128, true), ('s', 64, true), ('p', 32, true), ('a', 16, true), ('r', 8, false), ('w', 4, false), ('e', 2, false), ('d', 1, false)];

/// Protection bits as the shell's `hsparwed`: the low four bits deny when
/// set, the others grant.
pub fn protection_text(bits: u32) -> String {
    FLAGS.iter().map(|&(letter, bit, grants)| if (bits & bit != 0) == grants { letter } else { '-' }).collect()
}

/// New protection bits from `text`: `rwed` sets exactly those flags, `+s-d`
/// changes the flags named and keeps the rest of `current`.
pub fn parse_protection(text: &str, current: u32) -> Option<u32> {
    let relative = text.starts_with(['+', '-']);
    // Nothing granted: the four deny bits set.
    let mut bits = if relative { current } else { current & !0xFF | 0x0F };
    let mut on = true;
    for c in text.chars() {
        match c {
            '+' => on = true,
            '-' if relative => on = false,
            '-' => {}
            _ => {
                let &(_, bit, grants) = FLAGS.iter().find(|flag| flag.0 == c.to_ascii_lowercase())?;
                if on == grants { bits |= bit } else { bits &= !bit }
            }
        }
    }
    (!text.is_empty()).then_some(bits)
}

/// A message made fit for `EasyRequestArgs`: lines wrapped to 70 bytes, at
/// a space where there is one, at most 12 lines, and `%` doubled, since the
/// text is a `RawDoFmt` format.
pub fn request_text(message: &str) -> String {
    let mut lines = Vec::new();
    for line in message.lines() {
        let chars: Vec<char> = line.chars().collect();
        let mut start = 0;
        loop {
            let (mut end, mut width) = (start, 0);
            while end < chars.len() && width + 1 + usize::from(chars[end] == '%') <= 70 {
                width += 1 + usize::from(chars[end] == '%');
                end += 1;
            }
            if end < chars.len() {
                if let Some(space) = chars[start..end].iter().rposition(|&c| c == ' ').filter(|&space| space > 0) {
                    end = start + space + 1;
                }
            }
            lines.push(chars[start..end].iter().collect::<String>().trim_end().replace('%', "%%"));
            start = end;
            if start >= chars.len() {
                break;
            }
        }
    }
    lines.truncate(12);
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn latin1_round_trip() {
        assert_eq!(latin1(b"caf\xe9\0junk"), "café");
        assert_eq!(to_cstring("café").as_bytes(), b"caf\xe9");
        assert_eq!(to_cstring("a\u{2603}b\0c").as_bytes(), b"a?b");
    }

    #[test]
    fn paths() {
        assert_eq!(join("RAM:", "a"), "RAM:a");
        assert_eq!(join("RAM:a", "b"), "RAM:a/b");
        assert_eq!(join("", "b"), "b");
        assert_eq!(file_part("RAM:a/b"), "b");
        assert_eq!(file_part("RAM:"), "");
        assert_eq!(parent("RAM:a/b"), Some("RAM:a"));
        assert_eq!(parent("RAM:a"), Some("RAM:"));
        assert_eq!(parent("RAM:"), None);
        assert_eq!(root("Work:a/b"), Some("Work:"));
        assert_eq!(root("a/b"), None);
        assert!(is_icon("Disk.info") && is_icon("x.INFO") && !is_icon(".info") && !is_icon("info"));
    }

    #[test]
    fn names() {
        assert_eq!(check_name(""), Err(BadName::Empty));
        assert_eq!(check_name("a/b"), Err(BadName::Separator));
        assert_eq!(check_name(&"n".repeat(MAX_NAME)), Ok(()));
        assert_eq!(check_name(&"n".repeat(MAX_NAME + 1)), Err(BadName::TooLong));
    }

    #[test]
    fn sizes() {
        assert_eq!(size_text(0), "0");
        assert_eq!(size_text(9_999_999), "9999999");
        assert_eq!(size_text(10 << 20), "10.0M");
        assert_eq!(size_text(u32::MAX), "4095.9M");
    }

    #[test]
    fn protection() {
        assert_eq!(protection_text(0), "----rwed");
        assert_eq!(protection_text(0x0F), "--------");
        assert_eq!(protection_text(64 | 1), "-s--rwe-");
        assert_eq!(parse_protection("rwed", 0xFF), Some(0));
        assert_eq!(parse_protection("rs", 0), Some(64 | 4 | 2 | 1));
        assert_eq!(parse_protection("+s-d", 0), Some(64 | 1));
        assert_eq!(parse_protection("-s+d", 64 | 1), Some(0));
        assert_eq!(parse_protection("+x", 0), None);
        assert_eq!(parse_protection("", 0), None);
    }

    #[test]
    fn requester_text() {
        assert_eq!(request_text("100% full"), "100%% full");
        assert_eq!(request_text(&"x".repeat(100)), format!("{}\n{}", "x".repeat(70), "x".repeat(30)));
        assert_eq!(request_text(&format!("Cannot copy {}: object in use", "p".repeat(60))), format!("Cannot copy\n{}: object\nin use", "p".repeat(60)));
        assert_eq!(request_text(&"a\n".repeat(20)).lines().count(), 12);
        assert_eq!(request_text(&"%".repeat(40)), format!("{}\n{}", "%".repeat(70), "%".repeat(10)));
        assert_eq!(request_text("a\n\nb"), "a\n\nb");
    }
}
