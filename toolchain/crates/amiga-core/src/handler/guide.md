# DOS handlers

A DOS handler is a program under `L:` that DOS starts when a device is
mounted. It answers DOS packets for that device: a filesystem such as
`RAM:`, or a stream such as `PIPE:`.

## FileSystem and `#[amiga_handler]`

Implement [`FileSystem`] and mark the `impl` with `#[amiga_handler]` from
`amiga::handler::prelude`. The attribute writes `main`, which calls [`run`]:
it takes the startup packet, adds the volume, answers packets until DOS
sends `ACTION_DIE` while nothing is open, and removes the volume. The
packet loop converts BCPL strings and pointers, resolves paths against
locks, keeps lock and open-file state, seek positions, and directory
listings, and turns each [`Error`] into the packet's `Res2`.

```rust,ignore
use amiga::handler::prelude::*;

struct Hello;

#[amiga_handler(device = "HELLO", volume = "Hello")]
impl FileSystem for Hello {
    type File = ();
    fn start(_startup: &str) -> Result<Self, Error> { Ok(Hello) }
    fn examine(&mut self, path: &str) -> Result<Entry, Error> {
        if same_name(path, "greeting") { Ok(Entry::file("greeting", 6, Date::default())) }
        else { Err(Error::OBJECT_NOT_FOUND) }
    }
    fn list(&mut self, _path: &str) -> Result<Vec<Entry>, Error> {
        Ok(vec![Entry::file("greeting", 6, Date::default())])
    }
    fn open(&mut self, path: &str, mode: OpenMode) -> Result<(), Error> {
        if mode == OpenMode::Read && same_name(path, "greeting") { Ok(()) } else { Err(Error::OBJECT_NOT_FOUND) }
    }
    fn read(&mut self, _file: &mut (), offset: u32, buffer: &mut [u8]) -> Result<usize, Error> {
        let rest = b"hello\n".get(offset as usize..).unwrap_or_default();
        let count = rest.len().min(buffer.len());
        buffer[..count].copy_from_slice(&rest[..count]);
        Ok(count)
    }
}
```

Attribute arguments:

| Argument | Meaning | Default |
| --- | --- | --- |
| `device` | Device name, without the colon | package name in capitals |
| `volume` | Volume name; without it, a stream handler | none |
| `startup` | Text passed to `FileSystem::start` | empty |
| `stack` | `StackSize` of the mount file | 4096 |
| `priority` | `Priority` of the mount file | 5 |

A filesystem must implement `examine`, `list`, and `read`; a stream handler
`read` or `write`. The attribute rejects the others at compile time.

`build-executable-llvm.py handler <package>` links the handler and writes
`<package>-install/L/<package>` and `DEVS/DOSDrivers/<DEVICE>`, the mount
file, with its icon. Copy both to the Amiga. AmigaOS 3.x mounts it with
`Mount <DEVICE>:`, AmigaOS 2.04 with `Mount DEVS:DOSDrivers/<DEVICE>`, and
both at boot.

`Mount <DEVICE>: SHUTDOWN` (AmigaOS 3.2) sends `ACTION_DIE`. The device
stays in the DOS list, and its next use loads `L:<package>` again, so a new
build takes effect. DOS unloads the old code once the handler's process has
ended, unless another device, `FileSystem.resource`, or the resident list
holds the same image. A unit whose node names no file to load, as an RDB
partition or a `mount_default_filesystem` unit does, keeps its image
instead, and its next use fails with `ERROR_OBJECT_IN_USE` until the
machine restarts: with no code in the node, DOS could start its standard
file handler on the partition.

An imported Amiga GCC handler can use this ownership check from C. Build the
support object with `python3 toolchain/build-handler-support.py novus-handler.elf`,
then run `m68k-amigaos-objcopy -O amiga novus-handler.elf novus-handler.o`.
Link the resulting object into the handler. Include the generated sibling
header `novus-handler.h` and call
`novus_handler_take_image(DOSBase, node, process)` after receiving startup
and before allocating per-run resources or replying. The Rust code and its
stack check support a 68000 caller without a Rust runtime initializer.
Normal Rust handlers perform this step during startup automatically.

A loaded image runs one handler: its statics are that handler's. A second
unit started from the same image, as partitions that share one
`FileSystem.resource` entry are, fails to start with `ERROR_OBJECT_IN_USE`:
units that run at once each need an image of their own. A handler that
cannot start (no memory for its stack, a CPU or Kickstart it does not
support) answers `ACTION_STARTUP` with `DOSFALSE` and an error, so DOS
does not wait for it.

A panic in a `FileSystem` method, or any other end of the handler's
program, fails the packet it was answering and stops serving: the device
and volume no longer point at the process, so the next request starts a
new handler, and every later packet is refused with
`ERROR_DEVICE_NOT_MOUNTED`. `UnLock` and `Close` of what clients still
hold succeed, and the process ends when nothing is left. A client that
never frees its lock keeps the old process, and its memory, until reboot:
a process that ended would leave the lock pointing at a freed port.

Paths are relative to the volume root with `/` between components; the
root is `""`. DOS names ignore case: compare with [`same_name`] or key maps
by [`fold_case`]. The handler checks lock and open conflicts before it
calls `open` and `delete`, refuses `ACTION_DIE` while locks or files are
open, and answers `ACTION_SET_COMMENT`, `ACTION_SET_FILE_SIZE`, record
locks, and notification with `ERROR_ACTION_NOT_KNOWN`. Methods run in the
handler process: they must not use DOS on their own volume, or the
handler waits for itself.

## Raw packets

For a handler that answers packets itself, [`serve`] receives the startup
packet, connects the mount's `DosList` node to the process port, replies,
and passes later packets to a callback. It handles `ACTION_DIE` without
checking for open files. If the program ends inside the callback, the
packet fails, and the process refuses every later packet but
`ACTION_FREE_LOCK` and `ACTION_END` for as long as the machine runs, since
it cannot know which locks the callback gave out.

```rust,no_run
use amiga_core::handler::serve;
use amiga_sys::types as t;

fn main() -> Result<(), amiga_core::handler::HandlerError> {
    serve(|request| {
        match request.action {
            // Add supported ACTION_* operations here.
            _ => (0, t::ERROR_ACTION_NOT_KNOWN as i32),
        }
    })
}
```

The seven arguments in [`Request`] are raw packet words. Some encode BPTRs
or buffers; inspect the NDK contract for each action and validate pointers
before dereferencing.

A handler that takes its packets with `amiga_sys` alone, without `serve`
or `run`, must take `ACTION_STARTUP` with
`amiga_sys::dos::take_startup_packet`, not `WaitPkt`. The startup code
answers that packet for a handler that ends before taking it, so that DOS
does not wait; taken with `WaitPkt`, the startup code still waits for it
at the program's end, and the handler never ends.
