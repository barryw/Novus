//! The file operations, shared by the window and the command line. Every
//! AmigaDOS call here is one of `amiga-sys`'s safe methods: locks and files
//! are guards, so whatever path an operation leaves by, nothing stays locked.

use crate::entry::{self, Entry, SortKey, Stamp};
use crate::sys::{self, IconInfo, Libs};
use crate::text::{self, BadName, check_name, file_part, is_icon, join, latin1, to_cstring};
use amiga_sys::dos::{Access, DateFormat, Error, FileInfo, Lock, OpenMode};
use amiga_sys::types as t;
use amiga_sys::wb::Update;

/// Why an operation stopped.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OpError {
    /// AmigaDOS refused: what was being done, to what, and the `IoErr` code.
    Dos { doing: &'static str, path: String, code: i32 },
    Name { name: String, why: BadName },
    /// A directory would be copied or moved into itself.
    IntoItself { path: String },
    /// A directory was named without `ALL`.
    NeedsAll { path: String },
    /// Something the user typed cannot be used; the message says what.
    Invalid(String),
    Cancelled,
}

impl OpError {
    /// The AmigaDOS error code, if AmigaDOS refused.
    pub fn code(&self) -> Option<u32> {
        match self {
            OpError::Dos { code, .. } => Some(*code as u32),
            _ => None,
        }
    }
}

/// Called before each object is worked on, with its path; false cancels.
pub type Step<'s> = &'s mut dyn FnMut(&str) -> bool;

/// Everything the Info window shows about one object.
#[derive(Debug, Default)]
pub struct Info {
    pub path: String,
    pub entry: Entry,
    /// The date in the user's format, with the day of the week.
    pub date: String,
    pub icon: Option<IconInfo>,
}

#[derive(Clone, Copy)]
pub struct Engine<'a> {
    pub libs: &'a Libs,
}

fn entry_of(info: &FileInfo<'_>) -> Entry {
    Entry {
        name: latin1(&info.fib_FileName),
        dir: sys::is_dir(info.fib_DirEntryType),
        size: info.fib_Size.max(0) as u32,
        protection: info.fib_Protection as u32,
        stamp: Stamp { days: info.fib_Date.ds_Days, minute: info.fib_Date.ds_Minute, tick: info.fib_Date.ds_Tick },
        comment: latin1(&info.fib_Comment),
        selected: false,
    }
}

/// Turns a DOS error into an [`OpError`] that says what failed.
fn failed(doing: &'static str, path: &str) -> impl Fn(Error) -> OpError {
    let path = path.to_string();
    move |error| OpError::Dos { doing, path: path.clone(), code: error.code }
}

fn named(name: &str) -> Result<(), OpError> {
    check_name(name).map_err(|why| OpError::Name { name: name.chars().take(40).collect(), why })
}

impl<'a> Engine<'a> {
    /// The message for an error, with the system's text for a DOS error code
    /// (`Fault`).
    pub fn describe(&self, error: &OpError) -> String {
        match error {
            OpError::Dos { doing, path, code } => format!("Cannot {doing} {path}: {}", self.fault(*code as u32)),
            OpError::Name { name, why } => match why {
                BadName::Empty => "A name is needed".to_string(),
                BadName::TooLong => format!("The name {name}... is too long ({} characters at most)", text::MAX_NAME),
                BadName::Separator => format!("The name {name} must not contain / or :"),
            },
            OpError::IntoItself { path } => format!("{path} cannot be put into itself"),
            OpError::NeedsAll { path } => format!("{path} is a directory (use ALL)"),
            OpError::Invalid(message) => message.clone(),
            OpError::Cancelled => "Cancelled".to_string(),
        }
    }

    /// The system's text for a DOS error code (`Fault`).
    pub fn fault(&self, code: u32) -> String {
        let mut buffer = [0u8; 100];
        let length = self.libs.dos.Fault(code as i32, c"", &mut buffer);
        let text = latin1(&buffer[..length]);
        // With an empty header the text may still start with the colon.
        let text = text.trim_start_matches([':', ' ']).trim_end();
        if text.is_empty() { format!("error {code}") } else { text.to_string() }
    }

    fn lock(&self, doing: &'static str, path: &str) -> Result<Lock<'a>, OpError> {
        self.libs.dos.Lock(&to_cstring(path), Access::Read).map_err(failed(doing, path))
    }

    pub fn exists(&self, path: &str) -> bool {
        self.libs.dos.Lock(&to_cstring(path), Access::Read).is_ok()
    }

    /// What `path` is.
    pub fn stat(&self, path: &str) -> Result<Entry, OpError> {
        let lock = self.lock("examine", path)?;
        self.libs.dos.Examine(&lock).map(|info| entry_of(&info)).map_err(failed("examine", path))
    }

    /// The full path of `path`, as the filing system spells it.
    pub fn full_path(&self, path: &str) -> Result<String, OpError> {
        sys::name_of(&self.libs.dos, &self.lock("find", path)?).map_err(failed("find", path))
    }

    /// The entries of a directory, with `Examine` and `ExNext`.
    pub fn read_dir_exnext(&self, path: &str) -> Result<Vec<Entry>, OpError> {
        let lock = self.lock("read", path)?;
        self.scan(&lock, false).map_err(failed("read", path))
    }

    fn scan(&self, lock: &Lock<'_>, exall: bool) -> Result<Vec<Entry>, Error> {
        let dos = &self.libs.dos;
        let mut info = dos.Examine(lock)?;
        if !sys::is_dir(info.fib_DirEntryType) {
            return Err(sys::error(t::ERROR_OBJECT_WRONG_TYPE));
        }
        if exall {
            match sys::exall(dos, lock) {
                // Refused on dos.library V40 to V46: read below instead.
                Err(error) if error.code == t::ERROR_ACTION_NOT_KNOWN as i32 => {}
                read => return read,
            }
        }
        let mut entries = Vec::new();
        while dos.ExNext(lock, &mut info)? {
            entries.push(entry_of(&info));
        }
        Ok(entries)
    }

    /// The entries of a directory sorted by `key`: read with `ExAll` from
    /// dos.library V39 (but V40 to V46), with `Examine` and `ExNext` else.
    pub fn read_dir(&self, path: &str, key: SortKey) -> Result<Vec<Entry>, OpError> {
        let lock = self.lock("read", path)?;
        let entries = self.scan(&lock, self.libs.dos.version() >= 39).map_err(failed("read", path))?;
        Ok(self.sort(entries, key))
    }

    /// Sorts with utility.library's `Stricmp`, which follows the user's
    /// language once locale.library is loaded.
    pub fn sort(&self, entries: Vec<Entry>, key: SortKey) -> Vec<Entry> {
        let mut keyed: Vec<_> = entries.into_iter().map(|entry| (to_cstring(&entry.name), entry)).collect();
        keyed.sort_by(|a, b| entry::order(&a.1, &b.1, key, || self.libs.utility.Stricmp(&a.0, &b.0).cmp(&0)));
        keyed.into_iter().map(|pair| pair.1).collect()
    }

    /// Which of `names` match an AmigaDOS pattern, whatever their case.
    pub fn matches(&self, pattern: &str, names: &[&str]) -> Result<Vec<bool>, OpError> {
        let dos = &self.libs.dos;
        let source = to_cstring(pattern);
        let mut tokens = vec![0u8; source.as_bytes().len() * 2 + 2];
        let (parsed, _) = dos.ParsePatternNoCase(&source, &mut tokens).ok_or_else(|| OpError::Invalid(format!("{pattern} is not an AmigaDOS pattern")))?;
        Ok(names.iter().map(|name| dos.MatchPatternNoCase(&parsed, &to_cstring(name))).collect())
    }

    /// A date as `YYYY-MM-DD HH:MM`, by utility.library's `Amiga2Date`.
    pub fn date_text(&self, stamp: Stamp) -> String {
        let mut date = t::ClockData { sec: 0, min: 0, hour: 0, mday: 0, month: 0, year: 0, wday: 0 };
        self.libs.utility.Amiga2Date(stamp.seconds(), &mut date);
        format!("{:04}-{:02}-{:02} {:02}:{:02}", date.year, date.month, date.mday, date.hour, date.min)
    }

    /// Free and total bytes of the volume `path` is on (`Info`).
    pub fn space(&self, path: &str) -> Result<(u64, u64), OpError> {
        let lock = self.lock("examine", path)?;
        let info = self.libs.dos.Info(&lock).map_err(failed("examine", path))?;
        let block = info.id_BytesPerBlock.max(0) as u64;
        Ok(((info.id_NumBlocks - info.id_NumBlocksUsed).max(0) as u64 * block, info.id_NumBlocks.max(0) as u64 * block))
    }

    /// Everything about one object, its icon included.
    pub fn info(&self, path: &str) -> Result<Info, OpError> {
        let entry = self.stat(path)?;
        let stamp = t::DateStamp { ds_Days: entry.stamp.days, ds_Minute: entry.stamp.minute, ds_Tick: entry.stamp.tick };
        let (mut day, mut date, mut time) = ([0u8; 16], [0u8; 16], [0u8; 16]);
        let dated = self.libs.dos.DateToStr(&stamp, DateFormat::Def, false, Some(&mut day), Some(&mut date), Some(&mut time));
        Ok(Info {
            path: self.full_path(path)?,
            date: if dated { format!("{} {} {}", latin1(&day), latin1(&date), latin1(&time)) } else { self.date_text(entry.stamp) },
            icon: self.libs.icon.as_ref().and_then(|icon| sys::icon_info(icon, path)),
            entry,
        })
    }

    /// `names` and, for each that has one in `dir`, its `.info` file, so
    /// that an object and its icon are copied, moved and deleted together.
    pub fn with_icons(&self, dir: &str, names: &[String]) -> Vec<String> {
        let mut all = names.to_vec();
        for name in names.iter().filter(|name| !is_icon(name)) {
            let icon = format!("{name}.info");
            if !all.iter().any(|other| other.eq_ignore_ascii_case(&icon)) && self.exists(&join(dir, &icon)) {
                all.push(icon);
            }
        }
        all
    }

    /// Tells Workbench that an icon file came or went, so that an open
    /// drawer window shows it.
    fn icon_changed(&self, path: &str, action: Update) {
        let (Some(workbench), Some(dir)) = (&self.libs.workbench, text::parent(path)) else { return };
        let name = file_part(path);
        if let (true, Ok(lock)) = (is_icon(name), self.lock("find", dir)) {
            workbench.UpdateWorkbench(&to_cstring(&name[..name.len() - 5]), &lock, action);
        }
    }

    /// Gives `path` the comment, date and protection bits of `source`.
    fn copy_attributes(&self, path: &str, source: &Entry) -> Result<(), OpError> {
        let dos = &self.libs.dos;
        let name = to_cstring(path);
        if !source.comment.is_empty() {
            dos.SetComment(&name, &to_cstring(&source.comment)).map_err(failed("set the comment of", path))?;
        }
        let stamp = t::DateStamp { ds_Days: source.stamp.days, ds_Minute: source.stamp.minute, ds_Tick: source.stamp.tick };
        dos.SetFileDate(&name, &stamp).map_err(failed("set the date of", path))?;
        // Last: the bits may forbid the changes above.
        dos.SetProtection(&name, source.protection as i32).map_err(failed("protect", path))
    }

    /// Copies the bytes of `from` to a new file `to`, then the attributes.
    /// If anything fails after `to` was opened, the half-made copy is removed.
    fn copy_file(&self, from: &str, to: &str, source: &Entry) -> Result<(), OpError> {
        let dos = &self.libs.dos;
        let input = dos.Open(&to_cstring(from), OpenMode::Old).map_err(failed("read", from))?;
        let output = dos.Open(&to_cstring(to), OpenMode::New).map_err(failed("write", to))?;
        let pump = || {
            let mut buffer = vec![0u8; 32 * 1024];
            loop {
                let length = dos.Read(&input, &mut buffer).map_err(failed("read", from))?;
                if length == 0 {
                    // Close tells whether everything reached the disk.
                    return dos.Close(output).map_err(failed("write", to));
                }
                if dos.Write(&output, &buffer[..length]).map_err(failed("write", to))? != length {
                    return Err(OpError::Dos { doing: "write", path: to.to_string(), code: t::ERROR_DISK_FULL as i32 });
                }
            }
        };
        let result = pump().and_then(|()| self.copy_attributes(to, source));
        if result.is_err() {
            let _ = dos.DeleteFile(&to_cstring(to));
        }
        result
    }

    /// True if `path` is `ancestor` or lies inside it: climbs from `path`
    /// with `ParentDir` and compares locks, so assigns and links cannot fool it.
    fn inside(&self, path: &str, ancestor: &str) -> Result<bool, OpError> {
        let dos = &self.libs.dos;
        let top = self.lock("read", ancestor)?;
        let mut lock = self.lock("write", path)?;
        loop {
            if dos.SameLock(&lock, &top) == Ok(t::LOCK_SAME as i32) {
                return Ok(true);
            }
            match dos.ParentDir(&lock).map_err(failed("read", path))? {
                Some(parent) => lock = parent,
                None => return Ok(false),
            }
        }
    }

    /// Copies the file or directory `from` to the path `to`, with its
    /// comment, date and protection bits; a directory with all it holds if
    /// `all`. An existing file is replaced, an existing directory filled.
    /// Returns how many objects were copied.
    pub fn copy(&self, from: &str, to: &str, all: bool, step: Step<'_>) -> Result<u32, OpError> {
        named(file_part(to))?;
        let source = self.stat(from)?;
        if !step(from) {
            return Err(OpError::Cancelled);
        }
        if !source.dir {
            self.copy_file(from, to, &source)?;
            self.icon_changed(to, Update::Added);
            return Ok(1);
        }
        if !all {
            return Err(OpError::NeedsAll { path: from.to_string() });
        }
        if self.inside(text::parent(to).unwrap_or(to), from)? {
            return Err(OpError::IntoItself { path: from.to_string() });
        }
        match self.libs.dos.CreateDir(&to_cstring(to)) {
            Ok(_) => {}
            Err(error) if error.code == t::ERROR_OBJECT_EXISTS as i32 && self.stat(to)?.dir => {}
            Err(error) => return Err(failed("create", to)(error)),
        }
        let mut copied = 1;
        for child in self.read_dir(from, SortKey::Name)? {
            copied += self.copy(&join(from, &child.name), &join(to, &child.name), true, step)?;
        }
        self.copy_attributes(to, &source)?;
        Ok(copied)
    }

    /// Deletes a file or directory; a directory that is not empty only with
    /// `all`, a delete-protected object only with `force`. Returns how many
    /// objects were deleted.
    pub fn delete(&self, path: &str, all: bool, force: bool, step: Step<'_>) -> Result<u32, OpError> {
        let entry = self.stat(path)?;
        if !step(path) {
            return Err(OpError::Cancelled);
        }
        let mut deleted = 1;
        if entry.dir && all {
            for child in self.read_dir(path, SortKey::Name)? {
                deleted += self.delete(&join(path, &child.name), all, force, step)?;
            }
        }
        let name = to_cstring(path);
        if force && entry.protection & t::FIBF_DELETE != 0 {
            self.libs.dos.SetProtection(&name, (entry.protection & !t::FIBF_DELETE) as i32).map_err(failed("unprotect", path))?;
        }
        self.libs.dos.DeleteFile(&name).map_err(failed("delete", path))?;
        self.icon_changed(path, Update::Removed);
        Ok(deleted)
    }

    /// Gives `path` the new name `name` in the same directory.
    pub fn rename(&self, path: &str, name: &str) -> Result<(), OpError> {
        named(name)?;
        let to = join(text::parent(path).unwrap_or(""), name);
        self.libs.dos.Rename(&to_cstring(path), &to_cstring(&to)).map_err(failed("rename", path))?;
        self.icon_changed(path, Update::Removed);
        self.icon_changed(&to, Update::Added);
        Ok(())
    }

    /// Moves `from` to the path `to`: a rename where the filing system can
    /// do it, a copy and a delete from one volume to another.
    pub fn move_to(&self, from: &str, to: &str, step: Step<'_>) -> Result<u32, OpError> {
        named(file_part(to))?;
        match self.libs.dos.Rename(&to_cstring(from), &to_cstring(to)) {
            Ok(()) => {
                self.icon_changed(from, Update::Removed);
                self.icon_changed(to, Update::Added);
                if step(from) { Ok(1) } else { Err(OpError::Cancelled) }
            }
            Err(error) if error.code == t::ERROR_RENAME_ACROSS_DEVICES as i32 => {
                let copied = self.copy(from, to, true, step)?;
                self.delete(from, true, true, step)?;
                Ok(copied)
            }
            Err(error) => Err(failed("move", from)(error)),
        }
    }

    pub fn make_dir(&self, path: &str) -> Result<(), OpError> {
        named(file_part(path))?;
        // The exclusive lock CreateDir returns is released at once.
        self.libs.dos.CreateDir(&to_cstring(path)).map(drop).map_err(failed("create", path))
    }

    pub fn protect(&self, path: &str, bits: u32) -> Result<(), OpError> {
        self.libs.dos.SetProtection(&to_cstring(path), bits as i32).map_err(failed("protect", path))
    }

    pub fn comment(&self, path: &str, comment: &str) -> Result<(), OpError> {
        if comment.chars().count() > text::MAX_COMMENT {
            return Err(OpError::Dos { doing: "set the comment of", path: path.to_string(), code: t::ERROR_COMMENT_TOO_BIG as i32 });
        }
        self.libs.dos.SetComment(&to_cstring(path), &to_cstring(comment)).map_err(failed("set the comment of", path))
    }

    /// True once Ctrl-C was pressed; the signal is taken.
    pub fn interrupted(&self) -> bool {
        self.libs.dos.CheckSignal(t::SIGBREAKF_CTRL_C as i32) != 0
    }
}
