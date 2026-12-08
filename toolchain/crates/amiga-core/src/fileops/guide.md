
# Portable settings I/O

Implement [`FileOps`] once for a host test backend and use [`DosFiles`] on
Amiga. `read` returns `Ok(None)` only for a missing path; I/O failures remain
errors. `write_replace` truncates existing contents, so important settings
should be written to a staged name before renaming. Path strings use the
backend's syntax; AmigaDOS paths such as `ENV:MyApp.prefs` work with `DosFiles`.

```rust,no_run
use amiga_core::fileops::FileOps;

fn read_prefs<F: FileOps>(files: &mut F) -> Result<Option<Vec<u8>>, F::Error> {
    files.read("ENV:MyApp.prefs", 64 * 1024)
}
```

On Amiga, construct `DosFiles(&dos)` from an open `amiga_core::Dos`:

```rust,no_run
use amiga_core::Dos;
use amiga_core::fileops::{DosFiles, FileOps};

fn main() {
    let Some(dos) = Dos::startup() else { return; };
    let mut files = DosFiles(&dos);
    match files.read("ENV:MyApp.prefs", 64 * 1024) {
        Ok(Some(bytes)) => println!("{} bytes", bytes.len()),
        Ok(None) => println!("No saved settings"),
        Err(error) => eprintln!("Cannot read settings: {error}"),
    }
}
```

Paths cannot contain embedded NUL bytes. Caller owns transaction order and
backup policy; this trait does not make rename atomic across volumes.

## Share one settings reader

Use the same function with `DosFiles` on Amiga and a test backend on the
host. The trait leaves storage policy to the caller; it does not silently
turn an I/O error into “file missing.” A bounded read prevents an unexpected
large file from consuming all memory.

```rust,no_run
use amiga_core::fileops::FileOps;

fn load_profile<F: FileOps>(files: &mut F) -> Result<Option<Vec<u8>>, F::Error> {
    files.read("ENV:MyApp.profile", 16 * 1024)
}

fn create_profile<F: FileOps>(files: &mut F, bytes: &[u8]) -> Result<(), F::Error> {
    // write_new refuses an occupied name; the caller chooses a fresh path.
    files.write_new("ENV:MyApp.profile.new", bytes)
}
```

`exists` propagates lookup errors, `same_target` compares two paths as one
backend understands them, and `rename` follows that backend's filesystem
rules. For `DosFiles`, path strings must have no embedded NUL. Check target
occupancy and define backup or rollback steps before replacing settings;
`write_replace` truncates the old file as soon as DOS opens it.
