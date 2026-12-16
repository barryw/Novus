# {{PROJECT_NAME}} BOOPSI class

This project builds a public image class in safe Rust with
`#[amiga_class]`. The class `{{PROJECT_NAME}}.image` is a subclass of
`imageclass`: it fills its box with a pen and outlines it, counts its draws,
and has one custom method. The project needs no unsafe code.

## Build and install

From the repository root:

```sh
AMIGA_NDK=/path/to/NDK3.2R4 python3 toolchain/build-resident-llvm.py boopsi {{PROJECT_NAME}}
```

Copy `toolchain/crates/target/m68020-unknown-amigaos/release/{{PROJECT_NAME}}.image`
to `SYS:Classes/Images/`. A program opens it with
`OpenLibrary("images/{{PROJECT_NAME}}.image", 1)` and then makes objects by
name: `NewObject(NULL, "{{PROJECT_NAME}}.image", IA_Width, 16, ...)`. Keep the
library open while objects exist. A class without `public` is private; get its
`IClass *` from library vector -30 instead.

| Attribute or method | ID | Use |
| --- | --- | --- |
| Fill pen | `0x85500001` | `OM_NEW`, `SetAttrs`, `GetAttr` |
| Draw count | `0x85500002` | `GetAttr` |
| Add | `0x85500101` | `DoMethod(object, 0x85500101, amount)` adds `amount` to the draw count and returns it |

The class works on Kickstart 2.04 and later.

## Packed `OM_GET` validation, 2026-12-16

Linux NDK generation represents `opGet` as `repr(C, packed(2))`; the SDK copies
its storage pointer before entering the attribute callback. An A1200/020
FS-UAE `classprobe` run passed attribute, draw, method, and 100-object memory
checks. The Linux-built class Hunk (SHA-256
`745dc7984266569995aaea348e4321d431bef97063dcf1c65663e0412cec8b38`)
passed the same `classprobe` on Miggy1200: RC 0, steady memory across 100
objects, no Guru. [Capture](evidence/miggy1200-packed-opget.png); test ISO
SHA-256 `28f2d7c0821d1c5ad190f7e86d6530af324b19d5cd0ed4212bfbd4bae9e5f9ea`.
The ISO was ejected and deleted; board settings matched their pretest values.

## Write a class

`src/lib.rs` is the whole class. The attribute names the file
(`NAME.image`, `NAME.gadget`, or `NAME.class`), version and revision, the
superclass, and `public` to register the class ID. The superclass is an
Intuition class such as `imageclass`, `gadgetclass`, `modelclass`, or
`rootclass`, or a public class file such as `"bevel.image"` or
`"button.gadget"`, which the class opens from `images/` or `gadgets/`.

The module holds:

- one `#[instance]` struct, the instance data of each object. `Class::new`
  builds it when an object is made; it is dropped when the object is disposed.
- `#[attr(TAG, isgu)]` on fields: the tag, which must have `TAG_USER` set, and
  when it applies: `i` (`OM_NEW`), `s` (`OM_SET`), `g` (`OM_GET`), and `u`
  (`OM_UPDATE`). Fields may be `bool`, `u8`, `i8`, `u16`, `i16`, `u32`, or
  `i32`.
- `impl Image` for an image class (`draw`) or `impl Gadget` for a gadget class
  (`render`, `hit_test`, `go_active`, `handle_input`, `go_inactive`). Each
  handler defaults to the superclass; `forward()` also calls it.
- `#[method(ID)]` functions taking `&mut self` and optionally a `#[message]`
  struct, whose fields are the 32-bit words after the method ID.

Every other method goes to the superclass. Duplicate tags or method IDs, a
method ID of a standard method, an attribute type that does not fit a tag's
data word, and instance data over 65535 bytes are compile errors.

`Draw` coordinates are relative to the box and every operation is clipped to
it. Methods run on the caller's task, which for gadgets is often
`input.device`: do not wait, do DOS I/O, or allocate in `draw`, `render`, or
the input handlers. A method that reaches an object while one of its
handlers runs goes to the superclass. A handler that panics returns 0
(`GMR_NOREUSE` from the input handlers) and breaks the class: it makes no new
objects, sends other methods to the superclass, and still disposes objects
and expunges. What the handler held when it panicked is not freed, so avoid
code that can panic. `FAIL` is a test method that panics; delete it.

`amiga_core::resident::ClassHooks` with `amiga_core::export_class!` remains the
path for raw dispatchers. Reference: [Intuition MakeClass](https://developer.amigaos3.net/autodocs/intuition.library/MakeClass).
