# zmachine

A Z-machine interpreter for AmigaOS, written in Rust with the Novus toolchain.
It plays Infocom's text adventures (Zork, Trinity, A Mind Forever Voyaging,
Border Zone and the rest) and the many games written since in the same format.

It is the first Novus showcase: an ordinary `std` Rust program, about 3,300
lines, that builds to a 236 KB AmigaOS executable for a 68020 or better and
runs from the shell, in its console window or on a screen of its own. It
uses nothing newer than AmigaOS 2.04; so far it has been run on AmigaOS 3.2,
3.1, 3.0 and 2.04 under emulation and on a real 68020 (Miggy1200).

![Zork I in an AmigaOS console window](screenshot.png)

Zork I on AmigaOS 3.2 (emulated 68020). Screen captures of the program on
a Miggy1200 are in `hardware-evidence/2026-12-06` and
`hardware-evidence/2026-12-08`.

## Run

```
zmachine STORY
zmachine --screen 40 STORY
zmachine --screen 80 STORY
zmachine --seed 7 STORY
```

`STORY` is a story file of version 3, 4, 5 or 8 (`.z3`, `.z4`, `.z5`, `.z8`).
`--screen` plays on a screen of its own (below). `--seed` makes the story's
random numbers repeatable.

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

### On a screen of its own

`--screen 40` and `--screen 80` open a screen 40 or 80 columns wide and 25
rows high in the ROM's topaz 8 font, light text on black, the way an 8-bit
home computer showed these games: 320 by 200 pixels for 40 columns, 640 by
200 for 80. A PAL display shows a border above and below. Stories of version
5 and later get the Z-machine's standard colours and can change them;
earlier ones, which cannot, get a white-on-black screen that draws faster.

![Zork I on a 40-column screen](screen-40.png)

![Zork I on an 80-column screen](screen-80.png)

![Beyond Zork in colour on an 80-column screen](screen-colour.png)

Zork I at 40 and 80 columns, and Beyond Zork, on AmigaOS 3.2 (emulated
68020).

Keys come from the screen: the cursor keys and F1 to F10 reach the story,
and Ctrl-C quits. Timed input works as in a console window. A 40-column
status line shows the score and moves as two numbers, `score/moves`. If the
screen cannot be opened the program says why and stops with return code 20.

With input redirected the commands come from the file and `[MORE]` is off;
with output redirected the file receives the same transcript as without
`--screen`, while the screen shows the game:

```
zmachine --screen 80 zork1.z3 <commands >transcript
```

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
- With `--screen 80` and redirected input and output, the transcript is
  the same, byte for byte, for praxix and the Zork I script, and for czech
  apart from the header lines that describe the screen (colour, 80x25).
  At 40 columns praxix passes and no line is wider than 39 characters.
  These runs give the same results on Kickstart 3.2, 3.1, 3.0 and 2.04.
- Played on its own screen under emulation (AmigaOS 3.2): Zork I at 40 and
  80 columns, Beyond Zork in colour (with the cursor keys in its menus),
  czech's `[MORE]` pages, Border Zone's timed input, Ctrl-C. The current
  build also plays Zork I in an AmigaOS console window.
- Played in an AmigaOS console: Zork I (version 3), Nord and Bert and
  A Mind Forever Voyaging (version 4), Border Zone (version 5).
- On a Miggy1200 (68020, no FPU): czech and praxix pass, and Zork I
  (with save and restore), Trinity and Border Zone play. See
  `hardware-evidence/2026-12-06`. The current build passes czech, and
  praxix on its own 40-column screen, on the same machine
  (`hardware-evidence/2026-12-08`); it has not been played by hand there.

## Layout

| File | Contents |
| --- | --- |
| `src/machine.rs` | Memory, stack, routine calls and the instruction set |
| `src/objects.rs` | The object tree and its properties |
| `src/text.rs` | Text decoding and encoding, the dictionary |
| `src/save.rs` | Quetzal saved games |
| `src/screen.rs` | What the interpreter asks of the screen (`Io`), and the text model of versions 1 to 5 that provides it: windows, word wrap, status line, `[MORE]`, line editing |
| `src/console.rs` | The console window as a grid of character cells (`Terminal`): control sequences, keys, timed input, window size |
| `src/display.rs` | The program's own screen as a grid of character cells: screen, window, drawing, keys, `timer.device` |
| `src/main.rs` | Options, and the choice between console, screen and plain transcript |

The interpreter's files reach the screen only through `Io`. The text model
draws on a `Terminal` (the console window, or the program's own screen) or,
with input or output redirected, writes a plain transcript.

The program has no unsafe code. `console.rs` and `display.rs` call AmigaOS
(`dos.library`, `exec.library`, `graphics.library`, `intuition.library` and
`timer.device`) through the Amiga SDK's `amiga-sys` crate, which is why an
AmigaOS build needs `AMIGA_NDK` set to an NDK 3.2 directory.

## Limits

- No version 6 (graphical) stories, and no versions 1, 2 or 7.
- No sound, pictures or mouse, and colour only on the program's own screen.
  Stories are told so and do without.
- No character-graphics font (font 3). Beyond Zork draws its map and frames
  in it anyway, so they show as punctuation.
- No transcript or command-recording streams.
- The lower window always enters at the bottom of the screen. In a console
  window the upper window scrolls with the text and is drawn again before
  the next input.
- On the program's own screen italic shows as underlined, and text appears
  when the story waits for input rather than line by line.
- AmigaOS requesters, such as one asking for a disk, open on the Workbench
  screen, behind the program's own screen.
- Keys typed while the program is still loading can be lost.
- Trinity needs at least 62 columns, and A Mind Forever Voyaging and
  Bureaucracy expect 80: a console window that wide, or `--screen 80`.
