# zmachine

A Z-machine interpreter for AmigaOS, written in Rust with the Novus toolchain.
It plays Infocom's text adventures (Zork, Trinity, A Mind Forever Voyaging,
Border Zone and the rest) and the many games written since in the same format.

It is the first Novus showcase: an ordinary `std` Rust program, about 2,500
lines, that builds to a 212 KB AmigaOS executable for a 68020 or better and
runs from the shell. It uses nothing newer than AmigaOS 2.04; so far it has
been run on AmigaOS 3.2 under emulation and on a real 68020 (Miggy1200).

![Zork I in an AmigaOS console window](screenshot.png)

Zork I on AmigaOS 3.2 (emulated 68020). Screen captures of the program on
a Miggy1200 are in `hardware-evidence/2026-12-06`.

## Run

```
zmachine STORY
zmachine --seed 7 STORY
```

`STORY` is a story file of version 3, 4, 5 or 8 (`.z3`, `.z4`, `.z5`, `.z8`).
`--seed` makes the story's random numbers repeatable.

In a console window the interpreter draws the status line and upper window
over the top rows, wraps text to the window's width, pauses with `[MORE]`
when a page fills, and reads single keys and timed input. It keeps the
console in raw mode and does its own line editing; Ctrl-C quits. With input or
output redirected it prints a plain transcript and echoes the commands it
reads, so a script of commands produces a complete record:

```
zmachine zork1.z3 <commands >transcript
```

Saved games are Quetzal files, the format other interpreters use.

## Build

For AmigaOS, with the Novus toolchain as the compiler:

```
cargo build --release
```

The executable is `target/m68020-unknown-amigaos/release/zmachine`.

The same source builds for the development machine, which is the quick way
to work on the interpreter:

```
cargo build --release --target aarch64-apple-darwin
```

On a development machine keys are read only after Return and time limits are
ignored, because `std` offers neither.

## Test

`./test.sh` builds for the development machine and runs two public
conformance stories, `czech.z5` and `praxix.z5`, which you put in `stories/`
(from the IF Archive, under `infocom/interpreters/tools`). Story files are
not part of this repository.

Results so far:

- czech: 406 passed, 0 failed. praxix: all tests passed.
- The AmigaOS executable, on an emulated 68020, produces the same output as
  the development build, byte for byte, for czech, praxix and a 400-command
  Zork I script with a fixed seed. The script is not a winning game: the
  player dies fighting the troll, identically on both.
- Played in an AmigaOS console: Zork I (version 3), Nord and Bert and
  A Mind Forever Voyaging (version 4), Border Zone (version 5).
- On a Miggy1200 (68020, no FPU): czech and praxix pass, and Zork I
  (with save and restore), Trinity and Border Zone play. See
  `hardware-evidence/2026-12-06`. That was the build before `console.rs`
  moved to `amiga-sys`; the current one has run only under emulation.

## Layout

| File | Contents |
| --- | --- |
| `src/machine.rs` | Memory, stack, routine calls and the instruction set |
| `src/objects.rs` | The object tree and its properties |
| `src/text.rs` | Text decoding and encoding, the dictionary |
| `src/screen.rs` | Windows, word wrap, status line, input |
| `src/save.rs` | Quetzal saved games |
| `src/console.rs` | Key presses, timed input and window size |

The program has no unsafe code. `console.rs` calls `dos.library` through
the Amiga SDK's `amiga-sys` crate, which is why an AmigaOS build needs
`AMIGA_NDK` set to an NDK 3.2 directory.

## Limits

- No version 6 (graphical) stories, and no versions 1, 2 or 7.
- No colour, sound, pictures or mouse. Stories are told so and do without.
- No transcript or command-recording streams.
- The lower window always enters at the bottom of the console.
- Keys typed while the program is still loading can be lost.
- Trinity needs a console at least 62 columns wide, and A Mind Forever
  Voyaging and Bureaucracy expect 80.
