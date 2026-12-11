
# Temporary DOS mounts

Use this module after writing an RDB partition when DOS has not mounted it.
Build [`MountSpec`] from the partition's `amiga_core::rdb::Model::dos_envec` result:
`name` has no trailing colon; `driver` is the exec device name; `env[0]`
must be 16. The filesystem handler comes from a supplied [`HandlerImage`],
or without one, from a live device or `FileSystem.resource` entry.

```rust,no_run
use amiga_core::Dos;
use amiga_core::mount::{mount_default_filesystem, MountError, MountSpec};

fn mount(dos: &Dos, env: [u32; 17]) -> Result<(), MountError> {
    let spec = MountSpec {
        name: c"DH2",
        driver: c"scsi.device",
        unit: 0,
        env,
        image: None,
    };
    mount_default_filesystem(dos, &spec)
}
```

[`mount_default_filesystem`] adds a DOS node before starting its handler.
The node can remain until reboot even when startup fails; call
[`remove_dos_node`] when cleanup is needed. This API does not format a
volume or make a partition safe to modify.

## Obtain the environment from an RDB model

`Model::dos_envec` selects the partition's geometry and DosType. Pass its
17 longwords directly to `MountSpec`; avoid reconstructing them by hand.
`MountSpec::name` is a DOS device name without `:`, while `driver` is an
exec device name such as `scsi.device`. The unit must match the disk whose
RDB supplied the partition. This example only builds a specification:

```rust,no_run
use amiga_core::mount::MountSpec;
use amiga_core::rdb::Model;

fn spec_for<'a>(model: &Model, index: usize, name: &'a core::ffi::CStr,
                driver: &'a core::ffi::CStr, unit: u32) -> Option<MountSpec<'a>> {
    Some(MountSpec { name, driver, unit, env: model.dos_envec(index)?, image: None })
}
```

For a non-ROM filesystem, supply a [`HandlerImage`] containing the full hunk
load file and matching handler parameters. The mount routine stages that
image in `RAM:` and loads it for this unit alone, even when a live device or
`FileSystem.resource` entry has the same DosType: a Novus handler's image
runs one unit, and refuses a second start with `ERROR_OBJECT_IN_USE`. With
no image, the mount shares the code of such a device or entry.
`mount_default_filesystem` may leave a DOS node after a handler-start failure;
`remove_dos_node` removes the name but DOS retains node memory until reboot.
Mounting does not validate liveness or create filesystem data on a partition.
