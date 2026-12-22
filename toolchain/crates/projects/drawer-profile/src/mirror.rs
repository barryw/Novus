use super::{MAX_ICONS, MIRROR_LIMIT};
use std::{
    ffi::OsString,
    fs::{self, File},
    io::{self, Read, Write},
    path::{Path, PathBuf},
};

pub(super) struct Entry {
    pub base: OsString,
    pub info: PathBuf,
    pub size: u32,
}

pub(super) struct Mirror {
    pub root: PathBuf,
    files: Vec<PathBuf>,
    removed: bool,
}

impl Mirror {
    pub fn create(parent: &Path, seed: u32) -> Result<Self, String> {
        let mut files = Vec::new();
        files.try_reserve_exact(MAX_ICONS).map_err(|_| "no memory for RAM mirror entries")?;
        for offset in 0..16u32 {
            let root = parent.join(format!("NMProfile{:08x}", seed.wrapping_add(offset)));
            match fs::create_dir(&root) {
                Ok(()) => return Ok(Self { root, files, removed: false }),
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e.to_string()),
            }
        }
        Err("no free RAM mirror name".into())
    }

    fn create_icon(&mut self, base: &OsString) -> io::Result<File> {
        let mut name = base.clone();
        name.push(".info");
        let path = self.root.join(name);
        let file = File::create_new(&path)?;
        self.files.push(path);
        Ok(file)
    }

    fn cleanup(&mut self) -> io::Result<()> {
        if self.removed { return Ok(()); }
        let mut error = None;
        self.files.retain(|path| match fs::remove_file(path) {
            Ok(()) => false,
            Err(e) if e.kind() == io::ErrorKind::NotFound => false,
            Err(e) => { error = Some(e); true }
        });
        if let Some(e) = error { return Err(e); }
        fs::remove_dir(&self.root)?;
        self.removed = true;
        Ok(())
    }

    pub fn close(mut self) -> io::Result<()> { self.cleanup() }
}

impl Drop for Mirror {
    fn drop(&mut self) { let _ = self.cleanup(); }
}

pub(super) fn read_infos(
    entries: &[Entry], buffer: &mut [u8], mut mirror: Option<&mut Mirror>,
) -> Result<u32, String> {
    let mut bytes = 0;
    for entry in entries {
        if entry.size > MIRROR_LIMIT - bytes { return Err("RAM mirror limit exceeded".into()); }
        let mut input = File::open(&entry.info).map_err(|e| e.to_string())?;
        let mut output = mirror.as_mut().map(|m| m.create_icon(&entry.base))
            .transpose().map_err(|e| e.to_string())?;
        let mut total = 0;
        loop {
            let count = input.read(buffer).map_err(|e| e.to_string())?;
            if count == 0 { break; }
            if count > (entry.size - total) as usize { return Err("icon grew during read".into()); }
            if let Some(file) = &mut output {
                file.write_all(&buffer[..count]).map_err(|e| e.to_string())?;
            }
            total += count as u32;
        }
        if total != entry.size { return Err("icon shrank during read".into()); }
        if let Some(file) = &mut output { file.flush().map_err(|e| e.to_string())?; }
        bytes += total;
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn partial_copy_is_bounded_and_cleanup_preserves_foreign_files() {
        let parent = std::env::temp_dir();
        let seed = std::process::id();
        let fixture = Mirror::create(&parent, seed).unwrap();
        let source = fixture.root.join("source");
        fs::write(&source, b"original").unwrap();
        let entry = |size| Entry { base: "Icon".into(), info: source.clone(), size };
        let mut buffer = [0; 2];

        let mut mirror = Mirror::create(&fixture.root, seed).unwrap();
        let path = mirror.root.join("Icon.info");
        assert!(read_infos(&[entry(3)], &mut buffer, Some(&mut mirror)).is_err());
        assert_eq!(fs::read(&path).unwrap(), b"or");
        let old_root = mirror.root.clone();
        drop(mirror);
        assert!(!old_root.exists());

        let mut mirror = Mirror::create(&fixture.root, seed).unwrap();
        fs::write(&path, b"keep").unwrap();
        assert!(read_infos(&[entry(8)], &mut buffer, Some(&mut mirror)).is_err());
        assert!(mirror.close().is_err());
        assert_eq!(fs::read(&path).unwrap(), b"keep");
        fs::remove_file(&path).unwrap();
        fs::remove_dir(&old_root).unwrap();

        let mut mirror = Mirror::create(&fixture.root, seed).unwrap();
        assert!(read_infos(&[entry(MIRROR_LIMIT + 1)], &mut buffer, Some(&mut mirror)).is_err());
        assert!(!path.exists());
        assert_eq!(read_infos(&[entry(8)], &mut buffer, Some(&mut mirror)), Ok(8));
        assert_eq!(fs::read(&path).unwrap(), b"original");
        mirror.close().unwrap();
        assert!(!old_root.exists());
        fs::remove_file(source).unwrap();
        fixture.close().unwrap();
    }
}
