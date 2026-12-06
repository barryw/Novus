# Miggy1200 qualification, 2026-12-05

Rerun after the heap allocator and typed memory changes in `std`
(`sys/alloc/amigaos.rs`, `os/amigaos/memory.rs`). Miggy1200 has a 68020
without FPU. Hunks came from CD. Before each run the runner typed a marker
line into the Shell and compared two screenshots, so keystrokes are known to
have reached a Shell.

## `stdcheck`

`novuscertf.iso` (6,608,896 bytes, SHA-256
`132b664b12c7cfcec7ef1780d049e47cc202f8b73c71547407f84d60c583d3d9`), three
`stdcheck` builds, each in its own directory:

| Build | Bytes | SHA-256 | Result |
|---|---:|---|---|
| `panic = "abort"` | 1,103,628 | `47e3ed88ca7e7077d9184e56e7e52c37c437cfb44262f37be5a6ace8c58b6d48` | [eight runtime groups](abort-stdcheck.png), [`core`](abort-core.png), [`backtrace` with symbol names](abort-backtrace.png), [`thread-stress`, 40 rounds](thread-stress.png), [`allocbench`](allocbench.png), [`memory`](memory.png) |
| `panic = "unwind"` | 1,353,616 | `eacee2b04b6ecff05f915321789b6fa8235a361d7dbb55072de7baacb18d6099` | [eight runtime groups](unwind-stdcheck.png), [`unwind`](unwind-check.png), [`backtrace`](unwind-backtrace.png) |
| `inline-fpu` | 1,102,220 | `a551016f82c77c6da6728f1b3197729d6391bc37afa1774363f233b6623ef758` | [refuses to start without an FPU](inline-fpu-refused.png), as designed |

`memory` includes the typed allocators: a `Vec<u16, Chip>` grown to 4,096
words, with its buffer address checked to lie in the first 2 MiB, and a
`Box` in `Public` memory.

`allocbench` times, read from the screenshot (milliseconds, approximate):
20,000 short-lived buffers on an empty heap 2,155; building, thinning, and
refilling 10,000 held boxes 870; the same 20,000 buffers with those boxes
held 2,198; 3,000 formatted strings 942; freeing the boxes 207.

## Upstream test Hunks

Rebuilt against the new `std`. `novuscertg.iso` (12,488,704 bytes, SHA-256
`bf3d30a968d96e0085bd97d71edfe174a9865f236fb7b2a9545998057d807cb5`) held all
four Hunks. Its run ended after the second suite when the host that drives
the board ran out of disk quota while saving a screenshot; the board was
unaffected and the ISO was ejected. The last two suites ran from
`novuscerth.iso` (7,833,600 bytes, SHA-256
`c618daf38bd1549b0b64ef14d643b32ffea27bcfd20440f543c2bb35287e9af2`), which
holds the same two Hunks.

| Hunk | Bytes | SHA-256 | Result |
|---|---:|---|---|
| `std` unit, one process per test | 2,455,724 | `9fd175a02b6c90cfa333949b9a9eb4d131418f47cba7a2c495a874e1cc10ce80` | [381 tests run, no `FAIL` line](std-unit.png) |
| `alloc` unit | 2,137,632 | `a7e217b1fd7dc771f3483c4c02f2cd8fe931e4c43b479c2c7b4316f1fecef10f` | [338 passed, 0 failed](allocunit.png) |
| `alloctests` | 3,620,640 | `64a99d64aaca8851bef11eae67ea82fab8557783007dc6de7d9f918c0a943536` | [1,503 passed, 0 failed](alloctests.png) |
| `coretests` | 3,840,656 | `fe29849af407a26a8acacad6cf0f3a7b2b452de05928149e5d3c36ee5d5dda9d` | [2,997 passed, 0 failed, 2 ignored](coretests.png) |

The `std` unit script (`stdunit.script`, 58,384 bytes, SHA-256
`7711bf1ba06b99e81dc4ed91eff554c6a4524eaf06393c79afde254a51ed7d32`) runs each
test in its own process and prints a `FAIL` line for any nonzero return code.

Every command returned to Shell without Guru. After each ISO the runner
ejected and deleted it, and board settings matched the pretest snapshot.

Not run on the board: SIMD tests, doctests, third-party crate suites, the
`std::sync` and smaller integration Hunks, and `inline-fpu` code on a real
FPU (the board has none).
