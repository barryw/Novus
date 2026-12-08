# QOI picture datatype

Rust `picture.datatype` subclass for Quite OK Image (`.qoi`) files. `amiga_core::qoi`
holds format decoding without AmigaOS dependencies; this project supplies the
AmigaOS class, file I/O, palette, and picture pixel buffer. No Miggy1200
hardware is required.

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
| `qoi.dtyp` | `DEVS:DataTypes/qoi` (remove `.dtyp`) |

Run `C:AddDataTypes REFRESH`, then open a `.qoi` file in MultiView or another
DataTypes client. Requires AmigaOS 3.2 picture.datatype with
`PDTA_ObtainPixelBuffer`. The descriptor recognizes QOI magic `qoif`, not just
the filename extension.

Decoder streams file data and keeps one RGBA row in memory. On an indexed
picture buffer, colors are mapped to a fixed 256-color 3:3:2 palette and
transparent pixels are composited onto white; full RGBA buffers keep alpha.
Malformed or truncated QOI files fail object creation. Images wider or taller
than 32767 pixels are rejected because `BitMapHeader` page dimensions are
signed 16-bit values.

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
The same probe passed on Miggy1200; MultiView also rendered a 128x96 QOI and
closed cleanly. Both installation files remain on that machine's DH0.
