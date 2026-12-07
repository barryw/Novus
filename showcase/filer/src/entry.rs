//! One directory entry, how it is ordered and how a pane shows it.

use crate::text::{protection_text, size_text};
use std::cmp::Ordering;

/// When an entry was last changed, as AmigaDOS counts it: days since 1978,
/// minutes of the day, fiftieths of the minute.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Default)]
pub struct Stamp {
    pub days: i32,
    pub minute: i32,
    pub tick: i32,
}

impl Stamp {
    /// Seconds since 1978, for utility.library's `Amiga2Date`.
    pub fn seconds(self) -> u32 {
        (self.days.max(0) as u32).wrapping_mul(86_400).wrapping_add(self.minute.clamp(0, 1439) as u32 * 60 + self.tick.clamp(0, 2999) as u32 / 50)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Entry {
    pub name: String,
    pub dir: bool,
    pub size: u32,
    /// The `FIBF_` bits.
    pub protection: u32,
    pub stamp: Stamp,
    pub comment: String,
    pub selected: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SortKey {
    Name,
    Size,
    Date,
}

impl SortKey {
    pub fn parse(text: &str) -> Option<SortKey> {
        match text.to_ascii_lowercase().as_str() {
            "name" => Some(SortKey::Name),
            "size" => Some(SortKey::Size),
            "date" => Some(SortKey::Date),
            _ => None,
        }
    }
}

/// Directories first, then by `key`; equal entries by name. `by_name` is only
/// asked when the names decide, so it may be costly (utility.library's
/// `Stricmp` on AmigaOS).
pub fn order(a: &Entry, b: &Entry, key: SortKey, by_name: impl FnOnce() -> Ordering) -> Ordering {
    let by_key = match key {
        SortKey::Name => Ordering::Equal,
        SortKey::Size => a.size.cmp(&b.size),
        SortKey::Date => a.stamp.cmp(&b.stamp),
    };
    b.dir.cmp(&a.dir).then(by_key).then_with(by_name)
}

impl Entry {
    /// The entry's line in a pane: a selection mark, the name in `name_width`
    /// columns, size, date, protection bits and comment. The listview clips
    /// what its width does not show.
    pub fn row(&self, name_width: usize, date: &str) -> String {
        let mut name: String = self.name.chars().take(name_width).collect();
        if self.name.chars().count() > name_width {
            name.pop();
            name.push('~');
        }
        let size = if self.dir { "<dir>".to_string() } else { size_text(self.size) };
        let mark = if self.selected { '\u{bb}' } else { ' ' };
        format!("{mark}{name:<name_width$} {size:>7} {date} {} {}", protection_text(self.protection), self.comment)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(name: &str, dir: bool, size: u32, days: i32) -> Entry {
        Entry { name: name.into(), dir, size, stamp: Stamp { days, minute: 0, tick: 0 }, ..Entry::default() }
    }

    #[test]
    fn ordering() {
        let mut list = vec![entry("b", false, 5, 2), entry("a", false, 9, 1), entry("z", true, 0, 9), entry("c", false, 5, 3)];
        let sort = |list: &mut Vec<Entry>, key| list.sort_by(|a, b| order(a, b, key, || a.name.cmp(&b.name)));
        let names = |list: &Vec<Entry>| list.iter().map(|e| e.name.clone()).collect::<String>();
        sort(&mut list, SortKey::Name);
        assert_eq!(names(&list), "zabc");
        sort(&mut list, SortKey::Size);
        assert_eq!(names(&list), "zbca");
        sort(&mut list, SortKey::Date);
        assert_eq!(names(&list), "zabc");
        assert_eq!(SortKey::parse("SIZE"), Some(SortKey::Size));
        assert_eq!(SortKey::parse("colour"), None);
    }

    #[test]
    fn rows() {
        let mut file = entry("readme", false, 1234, 0);
        file.comment = "hello".into();
        assert_eq!(file.row(8, "90-01-02"), " readme      1234 90-01-02 ----rwed hello");
        file.selected = true;
        file.name = "a-very-long-name".into();
        assert_eq!(file.row(8, "d"), "\u{bb}a-very-~    1234 d ----rwed hello");
        assert_eq!(entry("docs", true, 0, 0).row(4, "d"), " docs   <dir> d ----rwed ");
    }

    #[test]
    fn seconds() {
        assert_eq!(Stamp { days: 1, minute: 1, tick: 100 }.seconds(), 86_400 + 60 + 2);
        assert_eq!(Stamp { days: -1, minute: 5000, tick: -3 }.seconds(), 1439 * 60);
    }
}
