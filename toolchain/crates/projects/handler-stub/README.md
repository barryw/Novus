# {{PROJECT_NAME}} DOS handler

This project builds an AmigaDOS filesystem handler for 68020 or newer
machines, in safe Rust. `src/main.rs` implements `amiga::handler::FileSystem`
for a read-only volume `Stub:` with one file, `ReadMe`. The
`#[amiga_handler]` attribute writes the rest: the process startup, the DOS
device and volume nodes, the packet loop, BCPL strings, locks, seek
positions, directory listings, and the shutdown on `ACTION_DIE`.

## Build

From the repository root:

```sh
AMIGA_NDK=/path/to/NDK3.2R4 python3 toolchain/build-executable-llvm.py handler {{PROJECT_NAME}}
```

The build writes `toolchain/crates/target/m68020-unknown-amigaos/release/{{PROJECT_NAME}}-install/`
with the files to copy to the Amiga's system disk:

| File | Amiga destination |
| --- | --- |
| `L/{{PROJECT_NAME}}` | `L:{{PROJECT_NAME}}` |
| `DEVS/DOSDrivers/<DEVICE>` | `DEVS:DOSDrivers/<DEVICE>`, the mount file |
| `DEVS/DOSDrivers/<DEVICE>.info` | its icon; opening it runs `C:Mount` |

`<DEVICE>` is the package name in capitals unless `#[amiga_handler(device =
"NAME")]` names it.

## Mount

The Workbench `Startup-Sequence` of AmigaOS 2.04 and 3.x mounts everything
in `DEVS:DOSDrivers` at boot. To mount without rebooting:

- AmigaOS 3.x: open the icon or type `Mount <DEVICE>:`.
- AmigaOS 2.04: type `Mount DEVS:DOSDrivers/<DEVICE>`.

The mount file uses `Mount = 1` (2.04's word for 3.x's `Activate = 1`), so
the handler starts and its volume appears as soon as it is mounted.

## Writing a filesystem

Each `FileSystem` method takes paths as strings relative to the volume root
and answers with an `Entry`, data, or an `Error` (`Error::OBJECT_NOT_FOUND`
and the other DOS codes). Methods left out answer as their documentation
says: a volume without `write`, `delete`, `rename`, and `create_dir` is
read-only. Names compare without regard to case: use `same_name` or key
maps by `fold_case`. A handler without `volume` is a stream handler, like
`CON:` or `PIPE:`, that only opens, reads, writes, and closes.

A handler runs as its own DOS process. It must not use DOS on its own
volume, or it waits for itself. `toolchain/crates/projects/ramfs-handler`
is a writable RAM disk built the same way.
