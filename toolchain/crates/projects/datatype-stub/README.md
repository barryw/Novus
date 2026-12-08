# {{PROJECT_NAME}} picture datatype

This project builds a `picture.datatype` subclass in safe Rust with
`#[amiga_datatype]`. Its format is minimal: the bytes `RUSTDT`, the width and
height as big-endian 16-bit numbers, then three bytes (red, green, blue) per
pixel, row by row from the top. The project needs no unsafe code.

## Build and install

From the repository root:

```sh
AMIGA_NDK=/path/to/NDK3.2R4 python3 toolchain/build-resident-llvm.py datatype {{PROJECT_NAME}}
```

Outputs appear under `toolchain/crates/target/m68020-unknown-amigaos/release/`:

| Output | Install as |
| --- | --- |
| `{{PROJECT_NAME}}.datatype` | `SYS:Classes/DataTypes/{{PROJECT_NAME}}.datatype` |
| `{{PROJECT_NAME}}.dtyp` | `DEVS:DataTypes/{{PROJECT_NAME}}.dtyp` |

Run `C:AddDataTypes REFRESH` or reboot, then open a file with MultiView. The
descriptor is generated from the macro: the descriptor name is the project
name, the group is `pict`, and files are recognized by the `magic` bytes at
their start. The datatype needs `picture.datatype` V43 or later, as in
AmigaOS 3.5 and 3.2.

## Write a decoder

`src/lib.rs` is the whole datatype: one function with the attribute

```rust
#[amiga_datatype(name = "{{PROJECT_NAME}}.datatype", version = 1, revision = 0, magic = b"RUSTDT")]
pub fn decode(file: &mut File<'_>, picture: &mut Picture<'_>) -> Result<(), Error>
```

`magic` is 1 to 64 bytes; an optional `pattern = "#?.ext"` also requires the
file name to match. `File` reads the file from its start (`read`,
`read_exact`). `Picture::rows(width, height, format, fill)` sets the size and
calls `fill` for each row with a buffer to fill: `Format::Rgb`,
`Format::Rgba`, or `Format::Indexed(palette)` with one byte per pixel.
Return `Error::Invalid` for bad data and `Error::Truncated` for a short file;
the object is then refused and the error set for the caller. The decoder runs
on the task that opens the file.

The `qoi` project is a complete example. `amiga_core::resident::ClassHooks`
with `amiga_core::export_class!` and a `descriptor.toml` remains the path for
other datatype groups. References: [AmigaOS datatype class guide](https://wiki.amigaos.net/wiki/Writing_Datatype_Classes), [datatype API](https://developer.amigaos3.net/autodocs/datatypes.library/).
