
# Editing an RDB

This module manipulates Amiga Rigid Disk Blocks without depending on AmigaOS.
[`Disk`] supplies 512-byte block I/O. On Amiga,
`amiga_core::blockdev::BlockDevice` implements that trait. A [`Model`] owns
its filesystem images in the program's heap: `init`, `parse`, replacing a
header and dropping the model free them, and the heap gives them back when
the program ends however it ends. [`RdbSession`] keeps a model with its disk.

## Example: validate a layout without touching a disk

```rust
use amiga_core::rdb::{Model, DOSTYPE_FFS_INTL, OK};

let mut model = Model::zeroed();
model.init(1024, 16, 63);
let index = model.add_partition_cyl(b"DH0", 2, 100, DOSTYPE_FFS_INTL);
assert!(index >= 0);
assert_eq!(model.validate(), OK);
assert_eq!(model.parts().len(), 1);
```

For existing media, read with `RdbSession::read(disk)`, inspect
`session.model()`, and edit through `session.model_mut()`. Error codes are
available through [`RdbError`] and the `ERR_*` constants. `read` can retain
chains it could not fully parse; `save` returns `ERR_INCOMPLETE` rather than
discarding them. Verify disk identity and liveness using `blockdev`
before any write. Make a byte-for-byte backup outside this module, then call
`validate` and `RdbSession::save`. Validation failures cause no writes, but
a later block I/O error can leave a partially updated RDB. Do not retry
blindly; restore from backup or inspect disk state first.

## Edit an in-memory layout

Partition names are byte strings without a NUL, limited by [`NAME_LEN`].
Cylinder ranges include both endpoints; [`Model::lo_cyl`] begins after
reserved RDB metadata and [`Model::hi_cyl`] is the last usable cylinder.
`add_partition_cyl` returns a nonnegative index or a negative `ERR_*` code.
`edit_partition` returns a Rust `Result` and restores the old partition when
validation fails. Neither method writes a block until `serialize` or
`RdbSession::save` is called.

```rust
use amiga_core::rdb::{Model, DOSTYPE_FFS_INTL, OK};

let mut model = Model::zeroed();
model.init(1024, 16, 63);
let first = model.lo_cyl;
let index = model.add_partition_cyl(b"DH0", first, first + 99, DOSTYPE_FFS_INTL);
assert!(index >= 0);
model.edit_partition(index as usize, |part| {
    part.bootable = true;
    part.boot_pri = 0;
}).unwrap();
assert_eq!(model.validate(), OK);
let env = model.dos_envec(index as usize).unwrap();
assert_eq!(env[0], 16); // Table size expected by MakeDosNode.
```

`split_equal` clears the partition table before attempting a split; do not
call it on a model you need to preserve unless you have a backup copy.
Add, copy and remove filesystem images with `add_filesystem_image`,
`copy_filesystem` and `remove_filesystem`. A hunk header is required for an
image, and duplicate DosTypes are rejected.
