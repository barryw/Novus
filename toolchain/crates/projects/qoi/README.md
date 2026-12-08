# QOI picture datatype

Rust `picture.datatype` subclass for Quite OK Image (`.qoi`) files, written in
safe Rust with `#[amiga_datatype]`. `amiga_core::qoi` decodes the format
without AmigaOS dependencies; `src/lib.rs` feeds it the file and writes the
pixels row by row. No Miggy1200 hardware is required.

## Build and install

From repository root:

```sh
export AMIGA_NDK=/path/to/NDK3.2R4
sh crates/build.sh --datatype qoi
```

Install both outputs from `crates/target/m68020-unknown-amigaos/release/`:

| Build output | Amiga destination |
| --- | --- |
| `qoi.datatype` | `SYS:Classes/DataTypes/qoi.datatype` |
| `qoi.dtyp` | `DEVS:DataTypes/qoi.dtyp` |

Run `C:AddDataTypes REFRESH`, then open a `.qoi` file in MultiView or another
DataTypes client. Requires `picture.datatype` V43 or later (AmigaOS 3.5, 3.2).
The descriptor recognizes QOI magic `qoif`, not the file name.

The decoder streams file data through a 4 KB buffer and keeps one row in
memory. RGBA images keep their alpha channel; `picture.datatype` maps colors
to the screen. Malformed or truncated QOI files fail object creation. Images
wider or taller than 32767 pixels are rejected because `BitMapHeader` page
dimensions are signed 16-bit values.

## Test

On a host with FS-UAE and an AmigaOS 3.2 system drawer:

```sh
AMIGA_NDK=/path/to/NDK3.2R4 \
AMIGA_OS_ROOT=/path/to/AmigaOS-system-drawer \
REACTION_MODE=qoi sh crates/tests/run-reaction-fsuae.sh
```

Test installs both files on a disposable OS copy. Probe checks descriptor
recognition, `NewDTObjectA`, dimensions, RGB pixels through
`PDTM_READPIXELARRAY`, `DisposeDTObject`, and rejection of truncated input.
