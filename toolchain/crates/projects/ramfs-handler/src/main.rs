//! A RAM disk as a DOS filesystem: `Mount RAMFS:` gives the volume `RustRAM:`.
//! The mount file's `Startup` is its size in KB.
#![forbid(unsafe_code)]

use amiga::handler::prelude::*;
use amiga::handler::{fold_case, parent};
use std::collections::BTreeMap;

struct Node {
    entry: Entry,
    data: Vec<u8>,
}

/// Files and directories by their path in [`fold_case`] form.
struct RamFs {
    nodes: BTreeMap<String, Node>,
    capacity: usize,
    used: usize,
}

impl RamFs {
    fn node(&mut self, path: &str) -> Result<&mut Node, Error> {
        self.nodes.get_mut(&fold_case(path)).ok_or(Error::OBJECT_NOT_FOUND)
    }

    /// Checks that the directory to hold `path` exists.
    fn check_parent(&self, path: &str) -> Result<(), Error> {
        match parent(path) {
            Some("") | None => Ok(()),
            Some(dir) => match self.nodes.get(&fold_case(dir)) {
                Some(node) if node.entry.directory => Ok(()),
                Some(_) => Err(Error::OBJECT_WRONG_TYPE),
                None => Err(Error::DIR_NOT_FOUND),
            },
        }
    }

    fn add(&mut self, path: &str, entry: Entry) -> Result<(), Error> {
        self.check_parent(path)?;
        self.nodes.insert(fold_case(path), Node { entry, data: Vec::new() });
        Ok(())
    }
}

#[amiga_handler(device = "RAMFS", volume = "RustRAM", startup = "1024")]
impl FileSystem for RamFs {
    /// The open file's folded path.
    type File = String;

    fn start(startup: &str) -> Result<Self, Error> {
        let size: usize = match startup.trim() {
            "" => 1024,
            text => text.parse().map_err(|_| Error::OBJECT_WRONG_TYPE)?,
        };
        Ok(RamFs { nodes: BTreeMap::new(), capacity: size * 1024, used: 0 })
    }

    fn examine(&mut self, path: &str) -> Result<Entry, Error> {
        self.check_parent(path)?;
        Ok(self.node(path)?.entry.clone())
    }

    fn list(&mut self, path: &str) -> Result<Vec<Entry>, Error> {
        let key = fold_case(path);
        if !key.is_empty() && !self.node(path)?.entry.directory {
            return Err(Error::OBJECT_WRONG_TYPE);
        }
        Ok(self.nodes.iter().filter(|(child, _)| parent(child) == Some(&key)).map(|(_, node)| node.entry.clone()).collect())
    }

    fn open(&mut self, path: &str, mode: OpenMode) -> Result<String, Error> {
        let name = amiga::handler::file_name(path).to_string();
        match (mode, self.nodes.contains_key(&fold_case(path))) {
            (OpenMode::Read, false) => {
                self.check_parent(path)?;
                return Err(Error::OBJECT_NOT_FOUND);
            }
            (OpenMode::Read | OpenMode::Update, true) => {}
            (OpenMode::Write, true) => {
                let node = self.node(path)?;
                if node.entry.protection & PROTECT_WRITE != 0 {
                    return Err(Error::WRITE_PROTECTED);
                }
                let freed = node.data.len();
                node.data.clear();
                node.entry.size = 0;
                node.entry.date = Date::now();
                self.used -= freed;
            }
            (OpenMode::Write | OpenMode::Update, false) => self.add(path, Entry::file(&name, 0, Date::now()))?,
        }
        Ok(fold_case(path))
    }

    fn read(&mut self, file: &mut String, offset: u32, buffer: &mut [u8]) -> Result<usize, Error> {
        let data = &self.node(file)?.data;
        let rest = data.get(offset as usize..).unwrap_or_default();
        let count = rest.len().min(buffer.len());
        buffer[..count].copy_from_slice(&rest[..count]);
        Ok(count)
    }

    fn write(&mut self, file: &mut String, offset: u32, data: &[u8]) -> Result<usize, Error> {
        let free = self.capacity - self.used;
        let node = self.nodes.get_mut(file.as_str()).ok_or(Error::OBJECT_NOT_FOUND)?;
        let offset = offset as usize;
        let end = offset + data.len();
        let grow = end.saturating_sub(node.data.len());
        if grow > free {
            return Err(Error::DISK_FULL);
        }
        if end > node.data.len() {
            node.data.resize(end, 0);
        }
        node.data[offset..end].copy_from_slice(data);
        node.entry.size = node.data.len() as u32;
        node.entry.date = Date::now();
        self.used += grow;
        Ok(data.len())
    }

    fn delete(&mut self, path: &str) -> Result<(), Error> {
        let key = fold_case(path);
        let node = self.node(path)?;
        if node.entry.protection & PROTECT_DELETE != 0 {
            return Err(Error::DELETE_PROTECTED);
        }
        if node.entry.directory && self.nodes.keys().any(|child| parent(child) == Some(&key)) {
            return Err(Error::DIRECTORY_NOT_EMPTY);
        }
        let node = self.nodes.remove(&key).ok_or(Error::OBJECT_NOT_FOUND)?;
        self.used -= node.data.len();
        Ok(())
    }

    fn rename(&mut self, from: &str, to: &str) -> Result<(), Error> {
        let (old, new) = (fold_case(from), fold_case(to));
        self.node(from)?;
        if old != new && self.nodes.contains_key(&new) {
            return Err(Error::OBJECT_EXISTS);
        }
        self.check_parent(to)?;
        // The object and, for a directory, everything inside it move.
        let moved: Vec<String> = self.nodes.keys()
            .filter(|key| **key == old || key.strip_prefix(&old).is_some_and(|rest| rest.starts_with('/')))
            .cloned().collect();
        for key in moved {
            let node = self.nodes.remove(&key).ok_or(Error::OBJECT_NOT_FOUND)?;
            self.nodes.insert(format!("{new}{}", &key[old.len()..]), node);
        }
        self.node(to)?.entry.name = amiga::handler::file_name(to).into();
        Ok(())
    }

    fn create_dir(&mut self, path: &str) -> Result<(), Error> {
        if self.nodes.contains_key(&fold_case(path)) {
            return Err(Error::OBJECT_EXISTS);
        }
        self.add(path, Entry::directory(amiga::handler::file_name(path), Date::now()))
    }

    fn set_protection(&mut self, path: &str, protection: u32) -> Result<(), Error> {
        self.node(path)?.entry.protection = protection;
        Ok(())
    }

    fn set_date(&mut self, path: &str, date: Date) -> Result<(), Error> {
        self.node(path)?.entry.date = date;
        Ok(())
    }

    fn info(&mut self) -> Info {
        Info { blocks: (self.capacity / 512) as u32, used: self.used.div_ceil(512) as u32, block_size: 512, writable: true }
    }
}

/// `FIBF_WRITE`: set to forbid writing.
const PROTECT_WRITE: u32 = 1 << 2;
/// `FIBF_DELETE`: set to forbid deleting.
const PROTECT_DELETE: u32 = 1 << 0;
