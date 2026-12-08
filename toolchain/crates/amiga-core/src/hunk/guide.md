
# Inspecting a filesystem image

These functions inspect bytes already read from a hunk executable; they do
not load or execute it. [`dos_type`] is a heuristic, requiring repeated
filesystem markers, and may return `None` for valid images. [`version`]
returns packed `major << 16 | minor`, or zero when absent.

```rust
use amiga_core::hunk::{has_hunk_header, version};

let image = b"\0\0\x03\xf3$VER: ExampleFS 1.2 (24.11.2026)";
assert!(has_hunk_header(image));
assert_eq!(version(image), (1 << 16) | 2);
```

Call [`has_hunk_header`] before offering bytes as an RDB filesystem image.
The four-byte header check does not validate a complete load file. A version
is packed into high and low 16-bit words; zero means no recognized version.
[`dos_type`] only guesses from repeated marker bytes, so obtain the intended
DosType from trusted metadata or the user when this function returns `None`.

```rust
use amiga_core::hunk::{dos_type, PFS3};
assert_eq!(dos_type(b"PFS\x03___PFS\x01"), Some(PFS3));
assert_eq!(dos_type(b"PFS\x03"), None);
```
