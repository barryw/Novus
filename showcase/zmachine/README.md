# zmachine

A Z-machine interpreter for AmigaOS, written in Rust with the Novus toolchain.
It plays Infocom's text adventures (Zork, Trinity, A Mind Forever Voyaging,
Border Zone and the rest), the many games written since in the same format,
and Infocom's four graphical games, Zork Zero, Arthur, Shogun and Journey.

It is the first Novus showcase: an ordinary `std` Rust program, about 7,100
lines (8,700 with its tests), that builds to a 273,484-byte (267.1 KiB)
AmigaOS executable for a 68020 or better and runs from the shell, in its
console window or on a screen of its own. It uses nothing newer than
AmigaOS 2.04; so far it has
been run on AmigaOS 3.2, 3.1, 3.0 and 2.04 under emulation and on a real
68020 (Miggy1200).

![Zork I in an AmigaOS console window](screenshot.png)

Zork I on AmigaOS 3.2 (emulated 68020). Screen captures of the program on
a Miggy1200 are in `hardware-evidence/2026-12-06`, `2026-12-08` and
`2026-12-10`.

## Run

```
zmachine STORY
zmachine --screen 40 STORY
zmachine --screen 80 STORY
zmachine --seed 7 STORY
zmachine --interpreter 3 STORY
zmachine --font helvetica/9 STORY
```

`STORY` is a story file of any version, 1 to 8 (`.z1` to `.z8`).
`--screen` plays on a screen of its own (below); a version 6 story always
does, at 80 columns unless told 40. `--seed` makes the story's random
numbers repeatable. `--interpreter` tells the story it runs on another
computer than an Amiga (4), by Infocom's number from 1 to 11; Journey, told
3 (Macintosh), makes its menu. `--font` sets a version 6 story's text in a
font of the system's (below). Trinity needs at least 62 columns, and A Mind
Forever Voyaging and Bureaucracy expect 80: the Shell's window on a screen
640 pixels wide has 80, and `--screen 80` gives them too.

In a console window the interpreter draws the status line and upper window
over the top rows and scrolls only the rows below them, wraps text to the
window's width, pauses with `[MORE]` when a page fills, and reads single keys
and timed input; the cursor keys and F1 to F10 reach the story. From version 5 the lower window's text starts at its top
once the story clears it. It keeps the
console in raw mode and does its own line editing; Ctrl-C quits. With input or
output redirected it prints a plain transcript and echoes the commands it
reads, so a script of commands produces a complete record:

```
zmachine zork1.z3 <commands >transcript
```

Saved games are Quetzal files, the format other interpreters use.

A story's SCRIPT command (output stream 2) asks for a file name, offering
the story's name ending `.txt`, and writes a transcript of the game to it
until UNSCRIPT. Stories made with Inform's library can also record the
commands typed to a file (output stream 4, offered as `.rec`) and play them
back later (input stream 1), the commands then shown as if typed. Keys typed
while the program is still loading are kept for the story.

### On a screen of its own

`--screen 40` and `--screen 80` open a screen 40 or 80 columns wide and 25
rows high in the ROM's topaz 8 font, light text on black, the way an 8-bit
home computer showed these games: 320 by 200 pixels for 40 columns, 640 by
200 for 80. A PAL display shows a border above and below. Stories of version
5 and later get the Z-machine's standard colours and can change them;
earlier ones, which cannot, get a white-on-black screen that draws faster.
The mouse pointer is hidden unless the story asks for the mouse (version 5,
Beyond Zork among them, and version 6, below); a click then reaches the story
as ZSCII 254 with the character cell it was in. AmigaOS requesters, such as
one asking for a disk, open on this screen. Font 3, the
character graphics that Beyond Zork draws its frames and map in, is drawn
as the Z-Machine Standard (§16) gives Infocom's Amiga version of it; in a
console window or a transcript it stands in as lines, corners and blocks of
punctuation. Italic is topaz slanted by `graphics.library`. Text shows as it
is printed, at least ten times a second, not only when the story waits.

![Zork I on a 40-column screen](screen-40.png)

![Zork I on an 80-column screen](screen-80.png)

![Beyond Zork in colour on an 80-column screen](screen-colour.png)

Zork I at 40 and 80 columns, and Beyond Zork with its frame and map in
font 3, on AmigaOS 3.2 (emulated 68020).

Keys come from the screen: the cursor keys and F1 to F10 reach the story,
and Ctrl-C quits. From version 5 they, and a click, end a line typed for the
story where the story's table of terminating characters has them, in a
console window too. Characters a story leaves in its input for the next
line, as Beyond Zork's function keys do when they type a command such as
`EXAMINE `, start that line and can be rubbed out like typed ones. Timed input works as in a console window. A 40-column
status line shows the score and moves as two numbers, `score/moves`. If the
screen cannot be opened the program says why and stops with return code 20.

With input redirected the commands come from the file and `[MORE]` is off;
with output redirected the file receives the same transcript as without
`--screen`, while the screen shows the game:

```
zmachine --screen 80 zork1.z3 <commands >transcript
```

### Graphical stories (version 6)

```
zmachine zork0.z6
```

A version 6 story draws pictures, text and its own windows in pixels, so it
always plays on a screen of its own, 80 columns wide unless `--screen 40`
asks for 40. The
pictures come from the Blorb file with the story's name and `.blb` in place
of its extension (`zork0.blb` beside `zork0.z6`); the program reads Blorb
and PNG itself. The screen is 640 by 200 pixels at 80 columns, each picture
pixel two screen pixels wide, or 320 by 200 at 40 columns. Text is topaz 8:
font 1 sets each character in the width of its ink and a blank column, as
Infocom's Amiga interpreter used a proportional font (Journey's source
keeps a fixed-width font for its commands on the Amiga), while digits keep
topaz's 8 pixels so that the width of `0` the header gives still holds and
numbers line up. Font 4 and the fixed style are topaz of fixed pitch, italic
slants within the character, and font 3 is drawn, as Journey draws its
borders in it. Output stream 3 measures text in the same widths.
`--font NAME/SIZE` sets font 1 in a font from `FONTS:` instead
(`helvetica/9`, `times/11`; 8 to 64 pixels high): its own widths, ink a
character puts left of its origin, and lines its height, which
the header gives the story as the font's size, so that fewer lines fit a
taller font. Topaz, in fonts 3 and 4 and the fixed style, then sits on the
font's baseline, and font 3 stretches to the line, so that Journey's
borders still join. The header gives the size of the current font, its
height first (§8.1.1), as Journey reads it in font 4 to lay out its
columns; told it runs on an Amiga or a Macintosh, Journey keeps its story
text in font 4 too, so that only its prompts show the font. Journey
centres each picture in the lines above its commands, and lines 11 pixels
high leave too few: it then places the picture above the screen
(`output.zil`), and the picture is not seen. In a font 9 pixels high its
pictures show.
The story is told it runs on an Amiga (interpreter number 4), so it lays out
and colours its screen as the Amiga versions did, Zork Zero's text on light
grey, although Blorb files hold the pictures of the PC (MCGA) versions.

![Zork Zero on an 80-column screen](screen-zork0.png)

Zork Zero's opening on AmigaOS 3.2 (emulated 68020).

The screen has 16 colours, as the Amiga versions of these games had: two
for the text and its background, and fourteen that a picture sets from its
palette when it is drawn, so a picture can change the colours of one drawn
before it. The pointer shows, and a click with the left button reaches the
story, as on Zork Zero's compass rose; two clicks within the double-click
time set in Preferences are a double click. The menus a story makes with
`make_menu` show in the screen's title bar under the right mouse button, and
a choice reaches the story as the Standard gives it; with no menus made the
button shows an empty title bar. Of Infocom's four stories only Journey makes
menus, and only when told it runs on a Macintosh (`--interpreter 3`). Keys
and clicks come from the screen whether or not input and output are
redirected, and redirected output gets no transcript, but the story's SCRIPT
command writes one.

## Sound

Sherlock and The Lurking Horror play their sampled sounds from the Blorb file
of the story's name (`sherlock.blb` beside `sherlock.z5`), on Paula through
`audio.device`: one channel on each side playing the same sound, or one
channel if only one is free. The program asks for channels only when the
Blorb file has sounds, and gives them back when it ends. The sounds are AIFF,
which the program decodes itself; one faster than Paula can play (one of The
Lurking Horror's is 31250 Hz) is played at half its rate from half its
samples. A sound's volume (1 to 8) and repeats are the story's; in version 3
the Blorb file says which sounds repeat until stopped. When a sound a version
5 story started ends, the story's routine for it runs while the story waits
for input, as a timed-input routine does: the Standard asks only that it
run after the sound ends (§9.4.4), and Sherlock's, the one Infocom story
with such routines, starts its background sound again. The Lurking Horror starts several
sounds in one turn, made for an interpreter slow enough to play most of each:
as the Z-Machine Standard asks (§9, remarks), a sound it started since the
last command plays once through before the next replaces it. Bleeps 1 and 2
are a tenth of a second of square wave. Blorb files may hold music (MOD)
and Ogg Vorbis too, which the Standard leaves to the interpreter (§9); no
Infocom story has either (the Blorb files of Sherlock and The Lurking Horror
hold 29 sounds, all AIFF), and the program plays neither.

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
(from the IF Archive, under `infocom/interpreters/tools`). Builds of them
for other versions, made with Inform 6 from the same archive's sources
(`inform -v7 czech.inf stories/czech.z7`, and `-v3`, `-v4`, `-v8`), are run
too when they are there. Story files are not part of this repository.

`cargo test --release --target aarch64-apple-darwin` runs the engine on
small stories it builds itself (the text of versions 1 and 2, version 7's
packed addresses, transcripts, command files, `check_unicode`, The Lurking
Horror's sound rule, menus, a pull from an empty stack, text measured for
output stream 3, version 5's terminating characters, mouse and characters
left over in the input), the text model on an imitation console (the lower
window scrolling under the upper window, version 5's cursor after
`erase_window`, a line ended by a key of the story's table, a click's
character cell, the console's cursor and function keys, and Beyond Zork's
F4 with `beyondzork.z5` in `stories/`),
and the version 6 checks with `zork0.z6`, `zork0.blb`,
`arthur.z6`, `arthur.blb`, `shogun.z6`, `shogun.blb`, `journey.z6` and
`journey.blb` in `stories/`, and the sound checks with `sherlock.blb` and
`lurking.blb` (each is skipped without its files): the AIFF decoder and
every sound of both sound files, the decompressor, every picture of Zork
Zero's and Arthur's Blorb files against the same pictures decoded by
Python's PIL (`python3 pix.py stories/zork0.blb stories/zork0.pix`, and the
same for Arthur), and the four games played for a few commands on an
imitation screen.

`lurksound.inf` is a small version 3 story that plays The Lurking Horror's
sounds one at a time, as the game plays them, and says how long each should
last and whether it repeats: a way to hear every sound without playing the
game. Build it with Inform 6 and give it a copy of the game's Blorb file:

```
inform -v3 lurksound.inf stories/lurksound.z3
cp stories/lurking.blb stories/lurksound.blb
zmachine --screen 80 stories/lurksound.z3
```

`upper.inf` checks version 5's screen rules where they show: the lower
window's text starting at its top, an upper window that stays while 150
lines scroll below it, a cursor key of the story's table ending a line, a
click and its character cell, and italic beside roman. Its first lines say
how to build it.

`twosounds.inf`, built the same way with its own copy of the Blorb file,
starts two of those sounds in one turn: the line printed between them
shows at once, and the second sound starts when the first, 5.2 seconds
long, has played through.

Results so far:

- On Miggy1200 (68020, AmigaOS 3.2.3), the 2026-12-11 build passed czech.z5
  (406 passed, 0 failed) and praxix.z5 (all tests passed). Zork Zero opened
  its graphical screen and exited with Ctrl-C.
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
  80 columns, Beyond Zork in colour (with the cursor keys in its menus,
  and its frame, map and arrows in font 3), czech's `[MORE]` pages, Border
  Zone's timed input, Ctrl-C. The current build also plays Zork I in an
  AmigaOS console window.
- Played in an AmigaOS console: Zork I (version 3), Nord and Bert and
  A Mind Forever Voyaging (version 4), Border Zone (version 5).
- Version 6, under emulation: Zork Zero (release 393) and Arthur (release
  74) played for about ten commands each on AmigaOS 3.2 at 80 columns,
  Zork Zero also at 40 columns and on Kickstart 2.04, with a click on Zork
  Zero's compass rose moving the player. All 396 pictures of Zork Zero and
  137 of Arthur decode as PIL decodes them. Two games in a row leave the same
  free memory after each.
- On a Miggy1200 (68020, no FPU, AmigaOS 3.2.3), the builds of
  2026-12-10 (`hardware-evidence/2026-12-10`): czech of versions 3, 4, 5, 7
  and 8 and praxix of versions 5 and 7 pass, and Zork I release 2
  (version 1) and Zork II release 7 (version 2) play.
  Transcripts and command files (streams 2 and 4, input stream 1), Zork I's
  `script`, `save` and `restore` work, and keys typed while a story loads
  are kept. Bold, slanted italic, reverse and font 3 show on the program's
  own screen, font 3's stand-ins in the console, and a long burst of output
  shows as it is printed on the screen, in the console and in version 6.
  Beyond Zork plays on its own screen and in the console, `undo` included;
  Shogun, Journey, Zork Zero and Arthur play in the proportional font 1,
  with clicks and double clicks told apart; a story's menus show in the
  title bar and their choices reach it, Journey's (`--interpreter 3`)
  among them; The Lurking Horror and Sherlock load their sounds, and a
  sound started in the same turn as another waits for it to play through
  (`twosounds.inf`). In the console only the rows below the upper window
  scroll; from version 5 the lower window's text starts at its top once it
  is erased, a cursor key of the story's table ends a line, and on the
  program's own screen a click reaches the story with the character cell it
  was in (`upper.inf`); Beyond Zork's F4 types `EXAMINE ` and the line goes
  on after it, in the console and on the screen; italic shows whole;
  Shogun plays in helvetica 9 and Zork Zero in times 11 with `--font`. No
  program loses free memory run after run, or keeps a library, device,
  font, port or task, and run one command at a time under `memdiff run`
  each gives back all the memory it took. Earlier builds: Zork I, Trinity
  and Border Zone played (`hardware-evidence/2026-12-06`), and `lurksound`
  played The Lurking Horror's sounds through Paula, which sounded right by
  ear.

## Size and performance (2026-12-11)

The release Hunk built with `opt-level = "s"` is **273,484 bytes (267.1 KiB)**,
without story or Blorb files. For a repeatable interpreter workload,
`bench/loop.inf` compiles with `inform -v5 bench/loop.inf loop.z5`. Its two
nested loops execute the body 100,000 times, do arithmetic and a branch, then
print `checksum=10320`. There is no input or output inside the loops.

Timing used a separate copy of the same source with `Instant::now()` immediately
before `Machine::run()` and `elapsed()` immediately after it. Input came from
`NIL:` and output went to a file. Timing includes the story's final checksum
output, but excludes loading the story and constructing the machine. This
instrumentation is absent from the release Hunk above.

| Build and system | Hunk size | Loop time |
| --- | ---: | ---: |
| `opt-level = "s"`, Miggy1200 68020, AmigaOS 3.2.3, three runs | 276,280 bytes (instrumented) | 71.215, 71.205, 71.701 s; median 71.215 s |
| `opt-level = "s"`, FS-UAE 68020, AmigaOS 3.2, five runs | 276,280 bytes (instrumented) | 60.856, 60.856, 60.856, 60.856, 60.857 s of emulated time |
| `opt-level = 2`, same emulator, three runs | 394,900 bytes (instrumented) | 59.617, 59.616, 59.618 s of emulated time |

The size build is 30.0% smaller than the speed build for this instrumented
comparison. The speed build cuts this workload's emulated time by 2.0%.
Miggy1200 completes 1,404 loop bodies per second at the median 71.215 s.
FS-UAE used warp mode, so its host wall time is not a 68020 performance number.
This workload does not qualify other CPU profiles or interactive graphics speed.

## Layout

The engine and the views are portable Rust. Everything they need from the
machine goes through the traits in `src/host.rs`; `src/platform` implements
them for AmigaOS and for a development host. A port to another machine is a
new directory under `src/platform`.

| File | Contents |
| --- | --- |
| `src/host.rs` | The interfaces to the machine: `Input` (keys, timed waits, the pointer), `Terminal` (a grid of character cells), `Surface` (a frame of pens, a palette, a font, menus), `Device` (both: a screen of the program's own), `Console` (a window that takes ECMA-48 control sequences), `Stream` (standard input and output), `Storage` (files), `Speaker` (sampled sound) |
| `src/engine/` | The Z-machine, which reaches the screen through `Io`, sound through `Sounds` and saved games through `Storage`: `machine.rs` (memory, stack, routine calls, the instruction set), `objects.rs` (the object tree), `text.rs` (text decoding and encoding, the dictionary), `save.rs` (Quetzal saved games), `tests.rs` (small stories built to test it) |
| `src/view/screen.rs` | The text model of versions 1 to 5 that provides `Io` on a `Terminal`, or as a plain transcript on a `Stream`: windows, word wrap, status line, `[MORE]`, line editing |
| `src/view/v6.rs` | The version 6 model that provides `Io` in pixels: eight windows, pictures, word wrap with the stories' newline interrupts, the mouse; it draws into a frame of pens that a `Surface` shows |
| `src/view/blorb.rs` | Blorb files and the PNG pictures and AIFF sounds in them |
| `src/view/font3.rs` | Font 3, the character graphics, and the punctuation that stands in for it |
| `src/view/sound.rs` | The Z-machine's sound effects on a `Speaker`: the story's sounds and the two bleeps |
| `src/view/ansi.rs` | A `Terminal` on a `Console`: cells as control sequences |
| `src/platform/stdlib.rs` | `Storage`, `Stream` and the random seed from Rust's standard library |
| `src/platform/amiga/` | AmigaOS: `console.rs` (the console window in raw mode: keys, timed input, window size), `display.rs` (the program's own screen as a `Device`: screen, window, drawing, keys, the mouse and double clicks, menus with `gadtools.library`, `timer.device`), `speaker.rs` (Paula as a `Speaker`), and ISO 8859-1 text |
| `src/platform/hosted/` | A development host: line input, UTF-8 text, no screen of its own, no sound |
| `src/main.rs` | Options, and the choice between console, screen and plain transcript |

The program has no unsafe code. `src/platform/amiga` calls AmigaOS
(`dos.library`, `exec.library`, `graphics.library`, `intuition.library`,
`gadtools.library` and `timer.device`) through the Amiga SDK's `amiga-sys` crate, and plays sound
through `amiga-core`'s Paula, which is why an AmigaOS build needs
`AMIGA_NDK` set to an NDK 3.2 directory.

## Limits

- Sound on AmigaOS only, sampled sounds (AIFF) only, and only from a Blorb
  file. Pictures only for version 6, and colour and the mouse only on the
  program's own screen: a console window's pens are the Workbench's
  colours. Stories are told so and do without.
