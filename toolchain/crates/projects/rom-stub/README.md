# {{PROJECT_NAME}} ROM resident resource

This project builds a relocatable Exec `NT_RESOURCE` resident module. ROMTag
has `RTF_COLDSTART`; initializer allocates public RAM for a resource named
`{{PROJECT_NAME}}.resource`, sets starter value `42`, and publishes it through
`AddResource`. ROM code and name stay immutable; writable state lives in
Exec-allocated RAM. `OpenResource` returns the resource header, which clients
can cast to `RomResource` when they know its layout.

## Build and check

From the repository root:

```sh
AMIGA_NDK=/path/to/NDK3.2R4 python3 toolchain/build-resident-llvm.py rom {{PROJECT_NAME}}
```

Output: `toolchain/crates/target/m68020-unknown-amigaos/release/{{PROJECT_NAME}}.rommod`.
This is a LoadSeg-compatible resident module for inclusion in a custom
Kickstart or extension ROM, not a standalone bootable ROM image. Do not copy
it to `LIBS:`, execute it, or flash it by itself. ROM image layout, base
address, available space, checksums, and boot modules depend on target
machine. A ROM builder such as `romtool` can place the module into an image.
For a scan-only extension image, with `romtool` installed:

```sh
romtool build -t ext -s 512 -o custom-ext.rom \
  toolchain/crates/target/m68020-unknown-amigaos/release/{{PROJECT_NAME}}.rommod
romtool scan -b e00000 custom-ext.rom
```

This image alone does not add extension-ROM support to a Kickstart. Compose it
with compatible licensed boot modules before attempting to boot. Test the
complete image in an emulator before flashing hardware. Imported `romprobe`
has a lifecycle check, but its executable still needs an LLVM build path.
Current LLVM validation checks the linked Hunk and ROMTag, not `InitResident`.

## Customize

Shared assembly sets permanent resource name from the Cargo package name.
The optional, fully commented `initialize` hook can
change `RomResource.value` before `AddResource`. Extend `RomResource` in shared
code only when every client and test agrees on the layout, or use a
project-local resource structure and initializer. `initialize` may reject
publication by returning `false`; shared code frees allocated RAM then.
Resource lifetime normally ends at reset. ROM resident callbacks cannot use
`std`, a Rust global allocator, DOS process startup, or unwinding.

References: [Exec InitResident](https://developer.amigaos3.net/autodocs/exec.library/InitResident), [romtool build](https://amitools.readthedocs.io/en/latest/tools/romtool.html#build-a-new-rom).
