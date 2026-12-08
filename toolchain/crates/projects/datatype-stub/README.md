# {{PROJECT_NAME}} datatype class

This project builds a resident subclass of `datatypesclass` plus an IFF DTYP
descriptor. `amiga_core::resident` opens `datatypes.library` and `intuition.library`,
creates the private class, installs the Rust dispatcher, and returns its
pointer from LVO -30. The starter answers custom method `0x80004d47` with
`42` and forwards inherited methods.

## Build and install

From the repository root:

```sh
AMIGA_NDK=/path/to/NDK3.2R4 python3 toolchain/build-resident-llvm.py datatype {{PROJECT_NAME}}
```

Outputs appear under `toolchain/crates/target/m68020-unknown-amigaos/release/`:

| Output | Install as |
| --- | --- |
| `{{PROJECT_NAME}}.datatype` | `SYS:Classes/DataTypes/{{PROJECT_NAME}}.datatype` |
| `{{PROJECT_NAME}}.dtyp` | `DEVS:DataTypes/{{PROJECT_NAME}}` (drop `.dtyp`) |

Run `C:AddDataTypes REFRESH` after installing the descriptor. The starter
descriptor is ASCII text in group `text` whose first six bytes are `RUSTDT`.
Its `name` and class base name come from the Cargo package name. Edit
`descriptor.toml` to change `magic`, four-character `group`, or `kind`
(`ascii`, `binary`, or `iff`); rebuild afterward. Match descriptor flags to
the actual data format. The shared descriptor writer matches an ASCII magic
prefix at byte zero; formats needing binary signatures, masks, or offsets
need a custom descriptor writer. LLVM Hunk and DTYP production are tested;
`ObtainDataTypeA` and `NewDTObjectA` lifecycle testing remains pending.
See [`datatypeprobe`](../../tests/datatypeprobe/src/main.rs) for an existing
probe that still needs the LLVM executable build path.

## Implement a format

Edit `src/lib.rs` to handle `OM_NEW` and decode the source. Call the
superclass first, read `DTA_Handle` and `DTA_SourceType` through their NDK
contracts, populate object attributes for your group, and dispose the object
on a failed decode. Return other methods to `super_method`. The starter only
provides the class and recognition path; it does not parse or render file
contents. Use a suitable datatype superclass for finished text, picture,
sound, or animation formats. The commented hook example shows where setup
belongs: it opens `dos.library`, stores its base in `cl_UserData`, and closes
it after class expunge. Shared code closes `datatypes.library` and
`intuition.library`. Never claim that matching a descriptor proves decoding
works.

Keep class library open while objects exist. Callbacks are `no_std` and cannot
use DOS process startup or unwind. A project-local `resident-llvm.s` can extend
vectors; shared class assembly supplies normal lifecycle and expunge handling.

References: [AmigaOS datatype class guide](https://wiki.amigaos.net/wiki/Writing_Datatype_Classes), [datatype API](https://developer.amigaos3.net/autodocs/datatypes.library/).
