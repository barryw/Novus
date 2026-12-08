# Exec foundation API

**Status:** proposed `amiga-exec` crate and API boundaries, not implemented
coverage. This corrects the [SDK crate map](amiga-sdk-crate-map.md).

Exec is its own L2 subsystem. Every native subsystem needs its tasks, signals,
message ports, memory, libraries, and devices. `amiga-sys::exec` remains the
faithful L1 NDK path; new `amiga-exec` becomes the canonical L2 owner; L3
`amiga::exec` re-exports safe common operations without unsafe source code.
Keep `amiga-exec` usable in compact `no_std` programs; require allocation only
for handles or messages whose lifetime needs it.
Applications still use `std::thread`, `std::sync`, and other standard Rust APIs
when those semantics fit. `amiga-exec` exposes Amiga-specific capabilities and
is also usable directly by L2 developers.

## Crate boundary

| `amiga-exec` module | Owns or models | L3 path |
| --- | --- | --- |
| `library` | Open/close, minimum versions, borrowed bases, library lifetime | `amiga::exec::Library` when native library control is wanted; subsystem openers hide it. |
| `resource` and `list` | Exec resources and intrusive lists; pinning, links, and removal ownership | Direct L2 where safe; raw L1 for unchecked list manipulation. |
| `memory` | Exec allocations, Chip/Fast/Public memory classes, pools, DMA-capable ownership | `amiga::memory` and explicit `amiga::exec::memory`. |
| `task` and `signal` | Current task, task affinity, allocated signal bits, typed masks, combined waits, Ctrl-C | `amiga::exec::{Signal, SignalMask}`; ordinary threads remain `std::thread`. |
| `port` and `message` | Owned/borrowed message ports, publication, queue polling, message lifetime and reply ownership | `amiga::exec::{Port, channel}` for safe application messages; subsystem event APIs build on L2. |
| `device` | Open/close, I/O request allocation, synchronous and pending I/O, cancellation/completion | `amiga::exec::Device` for generic devices; audio/input/block crates add typed commands. |
| `semaphore` | Exec semaphore ownership and task rules | Safe L2 use directly; re-export only when an application workflow needs it. |
| `timer` | Common timer.device requests and completion, built on `device` | `amiga::exec::Timer` if needed outside `std::time`. |
| `interrupt` and `cache` | Interrupt servers, critical sections, cache/DMA coherence, privileged operations | Advanced L2, with explicit unsafe contracts where Rust cannot prove them. |

Resident library/device/class authoring stays in `amiga_core::resident` and
`amiga-macros`, using `amiga-exec` primitives. DOS process, file, assign, and handler
semantics belong in `amiga-dos`/`amiga_core::handler`, not `amiga-exec`. CPU capability
probes rooted in Exec can live here; chipset and mode queries stay with display.

## Message-port contract

Exec ports are queues signaled by bits, not Rust `mpsc` channels in disguise.
`WaitPort` does not remove a message; `GetMsg` does. A signal can arrive with
no message, and multiple messages can be queued behind one wait. Combining
port signal bits in `Wait` is normal. [Exec `WaitPort` Autodoc](https://developer.amigaos3.net/autodocs/exec.library/WaitPort.html),
[Exec messages and ports](https://wiki.amigaos.net/wiki/Exec_Messages_and_Ports).

L2 needs two distinct paths:

1. `PortOwner` owns native `MsgPort`, its signal bit, optional registration,
   and cleanup;
   `PortRef<'_>` borrows it. `poll` uses `GetMsg` without waiting. A multi-source
   waiter polls registered sources before `Wait`, then drains again after wake.
   It never treats a signal bit as a message count. Port deletion must wait for
   or safely retire outstanding messages and senders.
2. Safe typed `channel::<Request, Reply>()` uses only SDK-created endpoints and
   `Send + 'static` payloads when crossing tasks. Typed endpoints are never
   published as untyped named ports that foreign code can write into.
   `send` transfers a stable request into a `PendingReply`; receiver owns a
   request guard until reply. Sender cannot read, mutate, or free in-flight
   storage. Reply restores ownership exactly once. Type parameters cannot
   make an arbitrary foreign `MsgPort` safe: its message layout and reply rule
   come from its protocol.

Illustrative application shape:

```rust
use amiga::exec::channel;

let (sender, mut receiver) = channel::<Command, ResultCode>()?;
let pending = sender.send(Command::RenderFrame(42))?;

if let Some(request) = receiver.try_recv()? {
    let command = request.payload();
    request.reply(handle(command))?;
}
let result = pending.wait()?;
```

This example describes ownership, not a requirement to allocate for every
message or copy payloads on every send. Reusable pinned request storage and
one setup allocation are acceptable implementations if validated on target.
The exact API must avoid a same-task deadlock when caller waits before its
receiver runs; native tests will qualify ordering and shutdown.

Intuition `IntuiMessage`, Commodities messages, device completions, DOS
packets, and ARexx messages have distinct reply contracts. `amiga-exec`
supplies storage and protocol-aware guard machinery; each subsystem defines
its own decoder and reply policy. A generic safe `GetMsg::<T>()` on a foreign
port would be unsound. Raw `GetMsg`, `PutMsg`, `ReplyMsg`, named-port lookup,
interrupt delivery, and borrowed native pointers remain available through L1
or explicit unsafe L2 operations with caller obligations.

`mem::forget` of a pending send or received guard may leak request/port state,
but cannot free storage still used by another task. A receiver's task owns its
port; crossing tasks requires a sender capability with a defined shutdown
handshake. `PortOwner`/`Signal` are task-affine unless a specific handle has a
safe transfer rule. Named public ports need registration removal before
deallocation and a race-safe find-and-send protocol; neither plain `FindPort`
nor a raw pointer can promise continued lifetime after lookup. [Exec `AddPort`
Autodoc](https://developer.amigaos3.net/autodocs/exec.library/AddPort.html).

## Migration from `amiga-core`

Current `amiga-core` mixes Exec and DOS concerns. Its `Library`, private
device-I/O `Port`, `IoDevice`, instance ports, workers, and semaphore code are
starting points for `amiga-exec`; current private port must become one shared
implementation used by Commodities, display, ARexx, and devices. `Dos`, file,
format, and DOS return-code APIs move toward `amiga-dos`. Keep `amiga-core` as
temporary re-export/compatibility crate while migrating callers. Its exports
must refer to the *same* `amiga-exec` types, never independent port, signal,
or library owners. Dependency direction: `amiga-core -> amiga-exec`, and new
subsystem crates depend directly on `amiga-exec`. No `amiga-exec -> amiga-core`
edge.

First implementation slice: `Library`, `Signal`, `SignalMask`, owned/borrowed
ports, queue-before-wait helper, and typed message guards for one concrete
protocol. Migrate Commodities as first consumer; preserve its existing public
API while fixing the queued-message bug. Then move device I/O and other Exec
users. Target tests must cover multiple queued messages, spurious signals,
reply exactly once, dropped/forgotten guards, cross-task send, shutdown with
in-flight messages, and port publication/removal.
