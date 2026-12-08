//! Exercises a mounted ramfs-handler volume through `std::fs`. Run it on the
//! Amiga after `Mount RAMFS:` as `fscheck RustRAM:`; it prints one line per
//! check and fails with the number of checks that did not pass.

use std::fs::{self, File, OpenOptions};
use std::io::{ErrorKind, Read, Seek, SeekFrom, Write};

fn main() {
    let root = std::env::args().nth(1).unwrap_or_else(|| "RustRAM:".into());
    let path = |name: &str| format!("{root}{name}");
    let mut failed = 0;
    let mut check = |name: &str, passed: bool| {
        println!("{} {name}", if passed { "PASS" } else { "FAIL" });
        failed += usize::from(!passed);
    };

    check("create_dir", fs::create_dir(path("Dir")).is_ok());
    check("create_dir twice fails", fs::create_dir(path("Dir")).is_err());
    check("write", fs::write(path("Dir/Hello.txt"), "hello world").is_ok());
    check("read back", fs::read_to_string(path("Dir/Hello.txt")).ok().as_deref() == Some("hello world"));
    check("names ignore case", fs::read_to_string(path("DIR/hello.TXT")).ok().as_deref() == Some("hello world"));
    let metadata = fs::metadata(path("Dir/Hello.txt"));
    check("metadata", metadata.as_ref().is_ok_and(|m| m.is_file() && m.len() == 11));
    check("directory metadata", fs::metadata(path("Dir")).is_ok_and(|m| m.is_dir()));
    check("missing file", fs::metadata(path("nope")).is_err_and(|e| e.kind() == ErrorKind::NotFound));
    check("missing directory", fs::write(path("nodir/x"), "x").is_err());

    let appended = OpenOptions::new().write(true).open(path("Dir/Hello.txt")).and_then(|mut file| {
        file.seek(SeekFrom::End(0))?;
        file.write_all(b", again")
    });
    check("write at end", appended.is_ok());
    let mut text = String::new();
    let seeked = File::open(path("Dir/Hello.txt")).and_then(|mut file| {
        file.seek(SeekFrom::Start(6))?;
        file.read_to_string(&mut text)?;
        file.seek(SeekFrom::End(0))
    });
    check("seek and read", seeked.ok() == Some(18) && text == "world, again");

    let names: Vec<String> = fs::read_dir(path("Dir")).map(|entries| {
        entries.filter_map(|entry| entry.ok().map(|entry| entry.file_name().to_string_lossy().into_owned())).collect()
    }).unwrap_or_default();
    check("read_dir keeps case", names == ["Hello.txt"]);

    check("rename", fs::rename(path("Dir/Hello.txt"), path("Dir/Moved.txt")).is_ok());
    check("old name gone", fs::metadata(path("Dir/Hello.txt")).is_err());
    check("copy", fs::copy(path("Dir/Moved.txt"), path("Copy.txt")).ok() == Some(18));
    check("copy content", fs::read(path("Copy.txt")).ok().as_deref() == Some(&b"hello world, again"[..]));
    check("rename directory", fs::rename(path("Dir"), path("Folder")).is_ok());
    check("file moved with directory", fs::read(path("Folder/Moved.txt")).is_ok_and(|data| data.len() == 18));
    check("remove non-empty directory fails", fs::remove_dir(path("Folder")).is_err());

    let big: Vec<u8> = (0..200_000u32).map(|n| (n * 7 % 251) as u8).collect();
    check("large write", fs::write(path("Folder/big"), &big).is_ok());
    check("large read", fs::read(path("Folder/big")).is_ok_and(|data| data == big));
    // Without this, DOS asks the user to make room on the volume.
    let full = amiga::sys::dos::without_requesters(|| fs::write(path("huge"), vec![0u8; 2 << 20]));
    check("disk full", full.is_err_and(|e| e.kind() == ErrorKind::StorageFull));
    let _ = fs::remove_file(path("huge"));

    let mut permissions = fs::metadata(path("Copy.txt")).map(|m| m.permissions()).ok();
    if let Some(permissions) = &mut permissions {
        permissions.set_readonly(true);
    }
    check("set read-only", permissions.is_some_and(|p| fs::set_permissions(path("Copy.txt"), p).is_ok()));
    check("read-only refuses writes", fs::write(path("Copy.txt"), "x").is_err());
    check("read-only flag reads back", fs::metadata(path("Copy.txt")).is_ok_and(|m| m.permissions().readonly()));

    let open = File::open(path("Folder/big"));
    check("open file blocks delete", fs::remove_file(path("Folder/big")).is_err());
    drop(open);
    check("remove files", fs::remove_file(path("Folder/big")).is_ok() && fs::remove_file(path("Folder/Moved.txt")).is_ok());
    check("remove empty directory", fs::remove_dir(path("Folder")).is_ok());
    check("canonicalize", fs::canonicalize(path("Copy.txt")).is_ok_and(|p| p.to_string_lossy() == "RustRAM:Copy.txt"));

    println!("{failed} failed");
    std::process::exit(i32::from(failed != 0) * 10);
}
