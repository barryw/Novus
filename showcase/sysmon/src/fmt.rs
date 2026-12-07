//! Text that does not depend on the system: numbers, sizes, times and
//! tables of aligned columns. AmigaOS text is ISO 8859-1, one byte for each
//! character; `latin1` and `to_latin1` convert at the boundary.

/// How to group the digits of a number, as `locale.library` describes it:
/// `sizes` holds the size of each group from the right; a final 0 repeats
/// the size before it and a final 255 (or the end) stops grouping.
#[derive(Clone, Debug, PartialEq)]
pub struct Grouping {
    pub separator: String,
    pub sizes: Vec<u8>,
}

impl Grouping {
    /// No grouping: what is used when `locale.library` does not open.
    pub fn plain() -> Grouping {
        Grouping { separator: String::new(), sizes: Vec::new() }
    }

    pub fn number(&self, value: u64) -> String {
        let digits = value.to_string();
        if self.separator.is_empty() {
            return digits;
        }
        // Collected from the right, group by group.
        let mut groups: Vec<&str> = Vec::new();
        let mut rest = digits.as_str();
        let explicit: Vec<usize> =
            self.sizes.iter().take_while(|&&size| size != 0 && size != 255).map(|&size| size as usize).collect();
        let repeat = self.sizes.get(explicit.len()) == Some(&0);
        for index in 0.. {
            let size = match (explicit.get(index), explicit.last()) {
                (Some(&size), _) => size,
                (None, Some(&last)) if repeat => last,
                _ => break,
            };
            if rest.len() <= size {
                break;
            }
            let (head, group) = rest.split_at(rest.len() - size);
            groups.push(group);
            rest = head;
        }
        let mut text = rest.to_string();
        for group in groups.iter().rev() {
            text.push_str(&self.separator);
            text.push_str(group);
        }
        text
    }

    /// A byte count in kilobytes, rounded down: "1,024K".
    pub fn kilobytes(&self, bytes: u64) -> String {
        format!("{}K", self.number(bytes / 1024))
    }
}

/// A byte count with a binary unit and one decimal: "880K", "1.4M".
pub fn human(bytes: u64) -> String {
    const UNITS: [(u64, &str); 3] = [(1 << 30, "G"), (1 << 20, "M"), (1 << 10, "K")];
    for (unit, suffix) in UNITS {
        if bytes >= unit {
            let tenths = (bytes as u128 * 10 / unit as u128) as u64;
            return if tenths >= 100 || tenths % 10 == 0 {
                format!("{}{suffix}", tenths / 10)
            } else {
                format!("{}.{}{suffix}", tenths / 10, tenths % 10)
            };
        }
    }
    bytes.to_string()
}

/// `part` of `whole` as a whole percentage; "-" when there is no whole.
pub fn percent(part: u64, whole: u64) -> String {
    if whole == 0 {
        return "-".to_string();
    }
    format!("{}%", (part as u128 * 100 / whole as u128).min(100))
}

/// A duration as "2d 03:04:05", without the days when there are none.
pub fn duration(seconds: u64) -> String {
    let (days, rest) = (seconds / 86400, seconds % 86400);
    let clock = format!("{:02}:{:02}:{:02}", rest / 3600, rest / 60 % 60, rest % 60);
    if days == 0 { clock } else { format!("{days}d {clock}") }
}

/// ISO 8859-1 bytes as a string. Control characters become '?': a name
/// taken from a system list is shown, never obeyed.
pub fn latin1(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|&byte| if byte < 0x20 || (0x7F..0xA0).contains(&byte) { '?' } else { byte as char })
        .collect()
}

/// A string as ISO 8859-1 bytes; '?' for what the character set lacks.
pub fn to_latin1(text: &str) -> Vec<u8> {
    text.chars().map(|character| u8::try_from(character as u32).unwrap_or(b'?')).collect()
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Align {
    Left,
    Right,
}

/// Rows of cells under column titles, laid out for a fixed-width font.
#[derive(Clone, Debug, PartialEq)]
pub struct Table {
    columns: Vec<(&'static str, Align)>,
    rows: Vec<Vec<String>>,
    /// Lines shown after the rows, as they are.
    pub notes: Vec<String>,
}

impl Table {
    pub fn new(columns: &[(&'static str, Align)]) -> Table {
        Table { columns: columns.to_vec(), rows: Vec::new(), notes: Vec::new() }
    }

    /// Adds a row. Missing cells are empty and extra ones are dropped.
    pub fn row<const N: usize>(&mut self, cells: [String; N]) {
        let mut cells = Vec::from(cells);
        cells.resize(self.columns.len(), String::new());
        self.rows.push(cells);
    }

    fn widths(&self) -> Vec<usize> {
        let mut widths: Vec<usize> = self.columns.iter().map(|(title, _)| title.chars().count()).collect();
        for row in &self.rows {
            for (width, cell) in widths.iter_mut().zip(row) {
                *width = (*width).max(cell.chars().count());
            }
        }
        widths
    }

    fn line<'a>(&self, widths: &[usize], cells: impl Iterator<Item = &'a str>) -> String {
        let mut line = String::new();
        for ((cell, width), (_, align)) in cells.zip(widths).zip(&self.columns) {
            if !line.is_empty() {
                line.push_str("  ");
            }
            let pad = width - cell.chars().count();
            match align {
                Align::Left => {
                    line.push_str(cell);
                    line.extend(std::iter::repeat_n(' ', pad));
                }
                Align::Right => {
                    line.extend(std::iter::repeat_n(' ', pad));
                    line.push_str(cell);
                }
            }
        }
        line.truncate(line.trim_end().len());
        line
    }

    /// How many leading columns are shown in `columns` characters: a column
    /// counts when its title ends within them, and all of it if it is
    /// right-aligned, so no title and no number is ever cut. The first
    /// column always counts.
    fn shown(&self, widths: &[usize], columns: usize) -> usize {
        let mut start = 0usize;
        let fits = |((title, align), width): &(&(&str, Align), &usize)| {
            let need = if *align == Align::Left { title.chars().count() } else { **width };
            let fits = start.saturating_add(need) <= columns;
            start += **width + 2;
            fits
        };
        self.columns.iter().zip(widths).take_while(fits).count().max(1)
    }

    /// The column titles, aligned with `lines`.
    pub fn header(&self) -> String {
        self.header_within(usize::MAX)
    }

    /// One line for each row, then a blank line and the notes if there are any.
    pub fn lines(&self) -> Vec<String> {
        self.lines_within(usize::MAX)
    }

    /// The longest text of the first column, its title included.
    pub fn first_column(&self) -> &str {
        let cells = self.rows.iter().filter_map(|row| row.first()).map(String::as_str);
        self.columns.first().map(|(title, _)| *title).into_iter().chain(cells).max_by_key(|text| text.chars().count()).unwrap_or("")
    }

    /// The titles of the columns that fit in `columns` characters.
    pub fn header_within(&self, columns: usize) -> String {
        let widths = self.widths();
        self.line(&widths[..self.shown(&widths, columns)], self.columns.iter().map(|(title, _)| *title))
    }

    /// `lines` with only the columns `header_within` shows; the notes are whole.
    pub fn lines_within(&self, columns: usize) -> Vec<String> {
        let widths = self.widths();
        let widths = &widths[..self.shown(&widths, columns)];
        let mut lines: Vec<String> =
            self.rows.iter().map(|row| self.line(widths, row.iter().map(String::as_str))).collect();
        if !self.notes.is_empty() {
            lines.push(String::new());
            lines.extend(self.notes.iter().cloned());
        }
        lines
    }
}

/// As many of the leading `fields` as fit in `columns` characters, two
/// spaces apart; the first one always.
pub fn join_within(fields: &[String], columns: usize) -> String {
    let mut line = String::new();
    for field in fields {
        if !line.is_empty() && line.chars().count() + 2 + field.chars().count() > columns {
            break;
        }
        if !line.is_empty() {
            line.push_str("  ");
        }
        line.push_str(field);
    }
    line
}

#[cfg(test)]
mod tests {
    use super::*;

    fn grouping(sizes: &[u8]) -> Grouping {
        Grouping { separator: ",".into(), sizes: sizes.to_vec() }
    }

    #[test]
    fn groups_digits_as_the_locale_says() {
        assert_eq!(Grouping::plain().number(1234567), "1234567");
        assert_eq!(grouping(&[3, 0]).number(1234567), "1,234,567");
        assert_eq!(grouping(&[3, 0]).number(123), "123");
        assert_eq!(grouping(&[3, 0]).number(1000), "1,000");
        assert_eq!(grouping(&[3, 0]).number(0), "0");
        assert_eq!(grouping(&[3, 255]).number(1234567), "1234,567");
        assert_eq!(grouping(&[3]).number(1234567), "1234,567");
        assert_eq!(grouping(&[3, 2, 0]).number(1234567), "12,34,567");
        assert_eq!(grouping(&[0]).number(1234567), "1234567");
        assert_eq!(grouping(&[]).number(1234567), "1234567");
        assert_eq!(grouping(&[3, 0]).number(u64::MAX), "18,446,744,073,709,551,615");
        assert_eq!(grouping(&[3, 0]).kilobytes(2 * 1024 * 1024), "2,048K");
    }

    #[test]
    fn sizes_and_times() {
        assert_eq!(human(0), "0");
        assert_eq!(human(1023), "1023");
        assert_eq!(human(901_120), "880K");
        assert_eq!(human(1_474_560), "1.4M");
        assert_eq!(human(2 << 30), "2G");
        assert_eq!(human(u64::MAX), "17179869183G");
        assert_eq!(percent(1, 3), "33%");
        assert_eq!(percent(5, 0), "-");
        assert_eq!(duration(59), "00:00:59");
        assert_eq!(duration(86400 * 2 + 3600 * 3 + 60 * 4 + 5), "2d 03:04:05");
    }

    #[test]
    fn latin1_round_trip() {
        assert_eq!(latin1(b"Gr\xFC\xDFe\x9B1m\n"), "Gr\u{fc}\u{df}e?1m?");
        assert_eq!(to_latin1("Gr\u{fc}\u{df}e \u{2192}"), b"Gr\xFC\xDFe ?");
    }

    #[test]
    fn tables_align() {
        let mut table = Table::new(&[("Name", Align::Left), ("Size", Align::Right), ("Note", Align::Left)]);
        table.row(["exec.library".to_string(), "47".to_string(), "rom".to_string()]);
        table.row(["dos".to_string(), "1,234".to_string()]);
        assert_eq!(table.header(), "Name           Size  Note");
        assert_eq!(table.lines(), ["exec.library     47  rom", "dos           1,234"]);
        table.notes.push("2 rows".into());
        assert_eq!(table.lines().len(), 4);
    }

    #[test]
    fn narrow_tables_drop_whole_columns() {
        let mut table = Table::new(&[("Name", Align::Left), ("Size", Align::Right), ("Note", Align::Left)]);
        table.row(["exec.library".to_string(), "1,234".to_string(), "in the ROM".to_string()]);
        table.notes.push("a note that is longer than the table".into());
        assert_eq!(table.first_column(), "exec.library");
        assert_eq!(Table::new(&[]).first_column(), "");
        // The last column counts as soon as its title fits: its text may run on.
        for (columns, header, row) in [
            (usize::MAX, "Name           Size  Note", "exec.library  1,234  in the ROM"),
            (25, "Name           Size  Note", "exec.library  1,234  in the ROM"),
            (24, "Name           Size", "exec.library  1,234"),
            (19, "Name           Size", "exec.library  1,234"),
            (18, "Name", "exec.library"),
            (0, "Name", "exec.library"),
        ] {
            assert_eq!(table.header_within(columns), header, "{columns}");
            assert_eq!(table.lines_within(columns), [row, "", "a note that is longer than the table"], "{columns}");
        }
    }

    #[test]
    fn status_fields_are_dropped_whole() {
        let fields = ["Up 00:01".to_string(), "Chip 1K".to_string(), "paused".to_string()];
        assert_eq!(join_within(&fields, 80), "Up 00:01  Chip 1K  paused");
        assert_eq!(join_within(&fields, 25), "Up 00:01  Chip 1K  paused");
        assert_eq!(join_within(&fields, 24), "Up 00:01  Chip 1K");
        assert_eq!(join_within(&fields, 3), "Up 00:01");
        assert_eq!(join_within(&[], 3), "");
    }
}
