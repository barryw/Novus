# Miggy1200, 2026-12-10: zmachine, every feature

Runs on the Miggy1200 (68020, no FPU, AmigaOS 3.2.3, Workbench running).
Each session's files came from a CD image made from one directory; the
runner typed every key into the Shell, captured the screen after each step,
and afterwards ejected and deleted the image. The board settings matched the
pretest snapshot after every session that ran to its end (all but K, N, AS,
AW, AZ and BE).

## The program and the stories

| File | Bytes | SHA-256 |
|---|---|---|
| `zmachine` | 228,684 | `feb6c6278c9505e17b95c6f4fb631a9176ef00d8fcbbf70134a3341b2a29da09` |
| `czech.z3` | 10,752 | `2611140d05764e2cc6b39a83c59aeb2ea41737810bae228c8a1b553e3f8cf6ec` |
| `czech.z4` | 11,264 | `7cc11a87d4139d14f1434d1aab0227a7731af30e45dc8e935630020fc180260d` |
| `czech.z5` | 13,312 | `9f7e01b94353798e1eb8c3b4521f06db4c830a6120f5b3ab7f0d1ec1bc882b5a` |
| `czech.z7` | 13,820 | `c010fd6ec2a8583ccecee27d5a6aaddf94bc095fd12db9f2104fa9048330682a` |
| `czech.z8` | 14,336 | `b85b3b150e616e74f72e5e098d50c28d1aa95a701ebb295891eb985109bea4ba` |
| `praxix.z5` | 31,744 | `bef3bdc2543cc7161833062855aa9bb1682db9eca69d9d36e9101347c21b48ac` |
| `praxix.z7` | 31,228 | `1c1476e7bae23b7b7c09e6e89cde0ad6e902b06ce607faed5c2d38448a28fa5f` |
| `early.z1` | 2,560 | `b34d083131257901e400f2e994a2d8d7ddedb4f63e37b020c300cf570d6f6083` |
| `early.z2` | 2,560 | `b679a49afb2beed1cfefeffb10fd81aa3b2732213fe03f148d84fe82cbc5ec11` |
| `streams.z5` | 4,096 | `188fc73529050a19748dbc93bdd057bc3ac03d98b5ee68328738e29296ab80cd` |
| `styles.z5` | 4,096 | `98f1f293a6476ea53e6f166e50157ec83caeea36890785de7befab7a9cf349b4` |
| `styles.z6` | 4,096 | `65c6349dfc868d64cad1dd19fa0a1866fccbb0dab34105f2ddcc5b47c1b8507e` |
| `lurksound.z3` | 2,560 | `f3017895288ed8be6df22fab54617c7e373439d114d38742a6e74ab1bef54951` |
| `zork1.z3` | 92,160 | `0ae5ac229e79094ff368b6669356444af0f35e21d862a1baaa546989085c15fd` |
| `lurking.z3` | 129,944 | `1862ef7ce4c25abd32d442392fe7eaba9c1595ed5411df75e99b06f43af6f5af` |
| `lurking.blb` | 583,200 | `326d90c58f94006fd9ede9a687fa2b7723689c227579a4458f2d92d4eb9363c7` |
| `beyondzork.z5` | 276,480 | `fbec73412b663ee8272795e9fa528e69c52c49ca942e221259ff088ef4799206` |
| `sherlock.z5` | 188,445 | `ba9c2c81d6b55eb9fc7de43a2e439fc65304231cbb834c208005cd9460f44ff0` |
| `sherlock.blb` | 488,794 | `f4b47e7a7eb48dde3f08371957cfce3f5a81072269f657cd73c67e79ab3fd27c` |
| `shogun.z6` | 341,416 | `226781276079418dc290e60551e6fe8be19443af49f52d1023ff05da3384df30` |
| `shogun.blb` | 191,084 | `92681473f29a6ca17df7f2cd338e176d0a5125f25500cf6a092251e76f6683d7` |
| `journey.z6` | 282,624 | `cd3cbaca2dd8d8afcd7dfe24f12fa8636b181d8676ac7254f42ace331e54d77f` |
| `journey.blb` | 439,206 | `b292fa3cee8727799483111bb4986349d9f625af191aebd83f4e138d5765a3a9` |
| `zork0.z6` | 300,032 | `a89c38f0072c8b2aaf9d2ce61c613d81ac79fcdec66419dfa92bda8db25affc1` |
| `zork0.blb` | 234,316 | `29464733baf89b7a4b522e77b01bff64533f4769761a7bec5838dd0bc125181f` |
| `arthur.z6` | 269,312 | `57bc01b8f80ec79e583b5f8c5b9fc5227af8baa770906e372d5cc538ffff511a` |
| `arthur.blb` | 276,538 | `edc51f82f78530703ecc71f2d5142c8b95afeb9b0af56f760da7831ad5611398` |

`czech` and `praxix` of versions 3, 4, 7 and 8 are Inform 6 builds of the IF
Archive sources; `early.z1` and `early.z2` are stories of versions 1 and 2
made by a script; `streams`, `styles` and `lurksound` are small Inform 6
stories written for these checks. `lurksound.blb` is a copy of
`lurking.blb`. The Infocom story files are not part of this repository.

## Sessions

| Session | ISO SHA-256 |
|---|---|
| 1: conformance, versions 1 and 2, streams, Zork I | `7b18e58fec5a7fdd6d15be7f04b8ef4b227cc49af7772a2457ae8b1efd36a45a` |
| 2: keys typed while loading, styles and font 3, Beyond Zork | `7ebf015cfec6e2c0f0cc9d8312dd967beb00dea0147f0e7c7c4b1ff5942e7036` |
| 3: version 6 | `d607c3345801a8e8750fd32625d455ff9e2c8cae8ea133fec55476a50dd10771` |
| 4: sound | `52a25b1bbf0a211f9161f68822a6002f96dae11455cd2d354935b5720a63a8ed` |
| 5: free memory around each sound story | `473771ceae95070cf032357956fc3c1b157dae132b848de6775e7a52096d96a8` |

The images differ only in their time stamps; `zmachine` and the stories are
the same files in all five.

## Results

| Run | Result |
|---|---|
| `zmachine czech.z3 <NIL:`, and `.z4`, `.z5`, `.z7`, `.z8`; `zmachine praxix.z5 <praxix.cmd` and `.z7`; `early.z1` and `early.z2` with `look` | [349, 367, 406, 406 and 406 passed, 0 failed; praxix: all tests passed, both versions; versions 1 and 2 print their alphabets and match `look`](zmachine-batch.png) |
| `streams.z5`: transcript (stream 2) and command file (stream 4) to `RAM:`, then the command file read back (input stream 1) | [file names asked for, both files written, the commands replayed](zmachine-streams.png) |
| Zork I: `script`, `unscript`, `save`, `restore`, `quit` | [saved and restored](zmachine-zork-save-restore.png); [the transcript holds what was scripted](zmachine-zork-transcript.png) |
| Zork I, `look` typed before the story had loaded, on its own screen and in the console | [answered on the screen](zmachine-typeahead-screen.png); [answered in the console, not echoed by the Shell](zmachine-typeahead-console.png) |
| `styles.z5` on its own screen and in the console | [bold, italic slanted, reverse, fixed; font 3 drawn as its pictures](zmachine-styles-screen.png); a burst of 16 slow lines shows as it is printed, [lines 1 to 4 after 3 s on the screen](zmachine-burst-screen.png) and [lines 1 to 3 in the console](zmachine-burst-console.png), font 3 as punctuation in the console |
| Beyond Zork on its own screen and in the console | [colour, its character menu](zmachine-beyondzork-screen.png); [the menu in the console, in reverse](zmachine-beyondzork-console.png); Ctrl-C quits both |
| `styles.z6`: burst, click, double click | [lines 1 to 4 shown after 3 s](zmachine-v6-burst.png); [click, double click, click, double click, double click: 254; 254 253; 254; 254 253; 254 253](zmachine-v6-clicks.png) |
| Shogun | [title, menu, START, `look`, `inventory`](zmachine-shogun.png); Ctrl-C quits at its prompt |
| Journey | [restore question, title, credits, the Start menu](zmachine-journey-menu.png), [the story and the party's command menus](zmachine-journey-party.png) |
| Zork Zero | [`inventory`, `northeast`, with its border and compass rose](zmachine-zork0.png) |
| Arthur | [the opening, then `look` and `inventory` in the churchyard](zmachine-arthur.png) |
| `Avail TOTAL` before and after session 3's five programs | [23,773,618 both times](zmachine-v6-avail.png) |
| `lurksound.z3`: sounds 3 and 4, stop, quit | [5.1 s at 9,676 Hz; 1.6 s at 12,981 Hz repeating](zmachine-lurksound.png) |
| The Lurking Horror and Sherlock, with their Blorb files | The Lurking Horror plays to `quit`; Sherlock [reaches its title](zmachine-sherlock.png) and Ctrl-C quits it |
| `Avail FLUSH TOTAL` before and after lurksound twice, The Lurking Horror, Sherlock twice | [23,917,272 every time](zmachine-sound-avail.png) |

Every command returned to the Shell without a Guru.

Not checked here: the sound itself, by ear (the runner cannot hear; the
2026-12-08 run's sounds were heard); Beyond Zork's `undo`, because the
script's `north` and `undo` arrived while the game still wanted a key for its
introduction. Session 4 alone ended about 700 bytes lower than it began; session 5
shows that was memory `Avail FLUSH` gives back, not memory lost by a run.

## How the final run came about

Earlier runs of the same checks on this machine found four faults, each
fixed with a test before the final run:

- **Output in the console** appeared only when the story next waited for a
  key; a long burst arrived at once. The console now shows what was written
  at each new line once a tenth of a second has passed.
- **Version 6 output** did the same; the version 6 view now shows its frame
  on a line feed after a tenth of a second.
- **A double click after a single click** came through as two clicks:
  [254, 254](zmachine-doubleclick-before.png). [A build that printed each
  press](zmachine-doubleclick-d2.png) showed the gap from the last press as
  about 1.5 × 10¹² ms after a press that had called `DoubleClick`: the time
  it kept came back wrong. intuition's `DoubleClick` returns with D2 changed,
  and the generated binding had told the compiler D2 survives the call, so
  the compiler kept the press time there. `stdcheck --novus-check ndk` now
  reports it: under FS-UAE with the Kickstart 3.2 ROM (intuition 47, nothing
  patched) D2 comes back as -1 for 1001. Every generated vector now treats
  its argument registers as changed by the call
  (`toolchain/OS_DEFECTS.md`).
- **Ctrl-C at `[MORE]`** was taken as the key that continues, so Shogun
  kept running and the next commands went to it. The end of input at
  `[MORE]` now ends the next read.

## Second build: menus, the proportional font, Infocom's versions 1 and 2

The same machine and runner, later the same day. Sessions A to D ran one
build; a fix to `amiga-sys` then changed how a window closes (DOS requesters
lent to it go back to the Workbench screen), and sessions E to H ran the
build of the committed source. The board settings matched the pretest
snapshot after every session.

| File | Bytes | SHA-256 |
|---|---|---|
| `zmachine`, sessions A to D | 245,624 | `b802e289050d3374223e82c9271dbbd1eea33970c54602ca1783f362a0fd4d80` |
| `zmachine`, sessions E to H | 245,676 | `4b769bba6c05098610474c6016998552b5959b44b618a9c291a15fb8243c1b82` |
| `menus.z6` | 4,604 | `313eadb386701366ab8ec966beeeb7e8f53ccab88cb0289baa2a67b56b7e077a` |
| `zork1r2.z1` | 82,944 | `b06d8b87c1a4f59008b25df3889616d0cdb1292cc93d21dd1aabd9b8d25e4528` |
| `zork2r7.z2` | 85,260 | `279ed9950bf5b261fc0fa01a265d88061bd603a45578d819d68a5a77f0ef0ccb` |

`styles.z6`, `beyondzork.z5` and the four version 6 stories with their Blorb
files are the files listed above. `menus.z6` is a small Inform 6 story
written for these checks, its header flag for menus set. `zork1r2.z1` is
Zork I release 2 (version 1) and `zork2r7.z2` Zork II release 7 (version 2).

| Session | ISO SHA-256 |
|---|---|
| A: menus, styles, Zork I release 2, Zork II release 7, Beyond Zork `undo` | `3906e5edb81532eebf20d276595119bf71701017d0c234bb6d83f8717235c263` |
| B: Journey, Shogun, Zork Zero, Arthur | `73878ad00dd4e8245ae55569b289f0a0736f48b57da4d20aad1a5474718cb914` |
| C: free memory after each program, full-resolution captures | `7b5f2782d775b567f7032d0eefe2b920efd8baf9e1954cbd1c95d941708c357e` |
| D: `styles.z6` three times | `f95a50d9adebca2ca22ff5ca827bc443f074495594c18910aedfb9a33dc56aea` |
| E: session A again | `4938d1a9dc6dd2d58cb09d6e0daf0673510e8ba4b0908dae9b89710a4b9910e5` |
| F: session B again | `bcb0b09d06ce9572206bf4580084b6a5ce6a8c01fb4f5ba3f38f92ca250738f1` |
| G: session C again | `b738a4c28ec0f80ee19ee3c7a6a8b7230fc621d8ed2f4c2145787e93709c0ec5` |
| H: no zmachine: `List SYS:C` eight times | `d9e5719f1161465944a547b6658211de180c203fd4ebfee88f2a3e713eac0051` |

| Run | Result |
|---|---|
| `menus.z6`: two menus made and a third refused; choices with the right button | [the strip in the title bar, an item lit](zmachine-menus-open.png); [Rezrov (menu 3, entry 2) and Lamp (menu 4, entry 1) read by `read_char`, Frotz ending a line of typed `abc`, Tools taken away](zmachine-menus-choices.png); [the bar then has Spells alone](zmachine-menus-removed.png) |
| `styles.z6` and Shogun, captured at full resolution | [roman, bold, italic, reverse and fixed in the proportional font 1](zmachine-proportional.png); [Shogun's text, its bold and italic](zmachine-shogun-proportional.png) |
| Zork I release 2 in the console: `open mailbox`, `read leaflet`, `inventory`, `quit` | [played](zmachine-zork1-r2.png) |
| Zork II release 7 on its own screen: `take sword`, `score`, `quit` | [played](zmachine-zork2-r7.png) |
| Beyond Zork: `north`, then `undo` | [`[UNDO completed.]`](zmachine-beyondzork-undo.png) |
| Journey, Shogun, Zork Zero, Arthur | [each plays](zmachine-v6-games.png); Ctrl-C quits each |
| Sessions E and F | the same screens as A and B, step for step |
| `Avail FLUSH TOTAL` at the start, after `Dir CD0:`, and after each of `menus.z6`, `styles.z6`, Zork I, Zork II, Beyond Zork and Shogun | session C: [23,945,904 until `styles.z6`, then 23,944,840 to the end](zmachine-avail-each.png); session G: [23,943,776 until `styles.z6`, 23,942,712 until Shogun, then 23,942,448](zmachine-avail-rerun.png) |
| `Avail FLUSH TOTAL` around `styles.z6` run three times | session D: [23,944,840 every time](zmachine-avail-styles.png) |
| `Avail FLUSH TOTAL` after each of eight `List SYS:C`, no zmachine | session H: [23,945,392 four times, then 23,944,328 four times](zmachine-avail-control.png) |

Every command returned to the Shell without a Guru.

Free memory fell by 1,064 bytes after `styles.z6` in sessions C and G, and
by 264 after Shogun in G. Neither repeats with its program: three runs of
`styles.z6` in a row (D) lost nothing, and Shogun lost nothing in C and F.
Session H fell by the same 1,064 bytes with no zmachine at all. Memory a
program kept would go again on every run. Sessions J to O below follow both
amounts down.

The runner's screenshots are the board's video output scaled to 720 pixels
across: the usual ones keep every second pixel and line, which loses single
pixels of a high resolution screen (bold looked filled in); the
full-resolution ones keep every pixel of the scaler's output, which still
fits about 810 of the screen's pixels into 720. They match the frame the host
tests draw glyph for glyph, not pixel for pixel.

Not checked here: the sound by ear.

## Third build: `--interpreter`, and where free memory goes

The build of commit `f236aaf5b3`, which adds `--interpreter`, on the same
machine and runner. The stories are the files listed above. Sessions J and L
ran no zmachine: their ISO holds `styles.z6` alone.

| File | Bytes | SHA-256 |
|---|---|---|
| `zmachine` | 246,952 | `6e5f8592b3535dca772e3f58680c43875ae7908176c4b0d3cff7a4366cb70f93` |

| Session | ISO SHA-256 |
|---|---|
| I: every program in a second Shell; Journey told it runs on a Macintosh | `390e3d26de329410cbc912109d178e8ec6509b491207281be88b0840f7f8cfa0` |
| J: no zmachine: `NewShell`, `List SYS:C`, `EndShell`, three times | `5f9e7ed4ad01b2880fb5346312e45dffad32a300951d696666012240791a8edf` |
| K: every program, twice over, free memory after each | `bb8f6b2e4a86a3096a54d1d174d59137a8a796dc43525a458622b89cf3790390` |
| L: no zmachine: free memory every two minutes, nothing else run | `9d38a3e50d7974c51d0a14579b0f80195734984cc358abbcfbf11e64c3bd2df7` |
| M: `menus.z6` six times | `f0217a4856f53de37c1a3771e738f7882caf7cd43809799401c24aed1b27bc84` |
| N: session I again, stopped at its 23rd step when the board's web server did not answer | `aac1ff36eb13853a0d0be2e880c20cf08a538cd6d3f0554e009afeb1f2105d87` |
| O: session I again, after a second Shell opened and closed with nothing run | `29766ac6799ab68b77237f5d7299052fd5a492116fd060a04f493731bb5610d5` |

| Run | Result |
|---|---|
| Journey with `--interpreter 3`: the right button on the title bar, Essences chosen | [its Journey menu, Essences lit](zmachine-journey-mac-menu.png); [Praxix checks his pouch of essences](zmachine-journey-mac-essences.png) |
| `Avail FLUSH TOTAL` at the start and after each program, K: `menus.z6`, `styles.z6`, Zork I, Zork II, Beyond Zork, Journey, Shogun, Zork Zero, Arthur, then the first five again (the board stopped answering during the second Journey) | [23,940,224; 23,939,160 after `menus.z6` to the end of the first round, but 23,938,896 after Zork II until Beyond Zork; 23,938,096 after the second `menus.z6`, 23,937,832 after Zork II, 23,938,096 after Beyond Zork](zmachine-avail-passes.png) |
| `Avail FLUSH TOTAL` after each of six `menus.z6`, M | [23,937,032 every time but after the second, 264 lower](zmachine-avail-menus.png) |
| `Avail FLUSH TOTAL` around three Shells that ran `List SYS:C`, J | [23,942,904; 23,942,904; 23,942,640; 23,942,904](zmachine-avail-shells.png) |
| `Avail FLUSH TOTAL` every two minutes with nothing running, L | [23,940,776 seven times, then 23,939,712 four times](zmachine-avail-idle.png) |
| `Avail FLUSH TOTAL` before a second Shell, after an empty one, and after one that ran every program and closed, O | [23,937,032 three times](zmachine-avail-newshell.png); [23,891,872 while the second Shell was open](zmachine-avail-newshell-open.png) |

Every command returned to the Shell without a Guru. The board settings
matched the pretest snapshot after every session but K and N, which stopped
before that check; the board's media list afterwards held neither one's ISO.

Free memory moves by two amounts with no zmachine running. It falls by
1,064 bytes now and then and stays down: L, running nothing but `Avail`,
fell once, between its 13th and 16th minute. It falls by 264 and comes
back, as it did around J's Shells, which ran nothing but `List`. Both of
K's 1,064-byte falls showed after `menus.z6`, which M then ran six times in
a row without losing a byte; the 264 in K and M came back by the next
program. No program lost memory run after run.

O ran every program in a second Shell and, once it closed, free memory was
where it had started, to the byte. Session I, the same programs, ended 1,424
bytes lower 16 minutes later: 1,064, the size of the fall L shows with
nothing running, and 360 that no later session lost again.

In the second Shell's smaller window, Zork I fills the window before its
first prompt and shows `[MORE]`; I and N typed `inventory` straight away,
so its first letter answered `[MORE]`, and O pressed the space bar first.

### Open counts, and the 360 bytes

| Session | ISO SHA-256 |
|---|---|
| P: no zmachine: a second Shell in a window shape not used before, twice; stopped when the board missed a key's release (the key repeated until a later press released it) | `643282930dfc6269047a34162d8244679ae7e0554ff96f4674e968efc44b7c2d` |
| Q: `opencount` around every program | `46018a8ea968161352ebee749bb02f63a2c46f2e56396e678acf83a189c59557` |
| R: no zmachine: `Date`, then the RAM disk's files changed today | `e34290af7139b2484feec524431e51a12e3e1c1e866da91b59cdd467538490e7` |

| File | Bytes | SHA-256 |
|---|---|---|
| `opencount` | 191,404 | `e2b0760b9c966590f2aa40d897a414680fc11b0c32746ec0d440ad24df909ef6` |

`opencount` (`toolchain/crates/tests/opencount`) records the open count of
every library and device, the accessors of every font in memory, and the
public ports, semaphores and tasks, and compares later runs with the
record. A library, device or font a program never closes costs memory only
when it is first loaded, so free memory measured run after run cannot see
the leak; its open count can. The build here is of the first version of that
source; the committed one adds comments and an error past 1,024 entries.
Under emulation it found the same 26 entries after two runs of Zork I in the
console as with none, and found `dos.library` and `utility.library` opened
once more, and a task more, when the RAM disk's handler started.

| Run | Result |
|---|---|
| P: `Avail FLUSH TOTAL` before and after a second Shell in a new window shape, twice | [23,939,712 three times](zmachine-avail-windows.png) |
| Q: `opencount RAM:oc.txt`, then again after each of `menus.z6`, `styles.z6`, Zork I, Zork II, Beyond Zork, Journey, Shogun, Zork Zero and Arthur | [95 entries; the same 95 after every program but Journey, after which the network stack's `bsdsocket.library stack` tasks were one fewer, and the same again after Shogun](zmachine-opencount.png) |
| R: `Date`; `List RAM: ALL SINCE TODAY` | [no file in the RAM disk from the time of session I; `ENV:Sys/screenmode.prefs`, 62 bytes, written at 05:46:38 by the runner's clock, as session N's board stopped answering](zmachine-ramlist.png) |

The Miggy's clock runs 2 hours 29 minutes ahead of the runner's: R's
listing has `RAM:oc.txt`, which Q wrote at 06:38:22, at 09:07:22.

No program keeps a library, device, font, port, semaphore or task (Q), nor
memory (K, M, O). A window shape never used before costs nothing (P), and
session I left nothing in the RAM disk (R). The zmachine writes no
environment variable. The system changes free memory on its own (J, L), and
wrote screen mode preferences into the RAM disk during N, after Zork I had
quit. Which part of the system took I's 360 bytes is not known; no program
of these took them.

### Sound

Paula is given the samples of the build heard on 2026-12-08 (`f8004068ec`):
the 43 sounds of `lurking.blb`, `sherlock.blb` and `lurksound.blb` decode
with both builds to the same rate, length, loop and bytes (an FNV-1a hash
of every sample), and `speaker.rs`, the bleeps and `amiga-core`'s
`audio.rs` are unchanged since. New since is when a sound starts: in The
Lurking Horror a sound started in the same turn as another now waits for
that one to play once through. Session S below times that wait on the
Miggy, and the Miggy's owner has since listened to it there (below).

## Fourth build: the text before a sound's wait

The build of commit `14537ea7a3`, which shows the text printed before that
wait while the first sound plays (before, it showed only after the wait,
together with the text after). On sob the 32 emulator runs match their
references on Kickstart 2.04, 3.0, 3.1 and 3.2. `twosounds.z3` is
`showcase/zmachine/twosounds.inf`; `twosounds.blb` is `lurking.blb`.
`opencount` here is the committed build of `toolchain/crates/tests/opencount`.

| File | Bytes | SHA-256 |
|---|---|---|
| `zmachine` | 246,976 | `97a748f3be3eac42d5e83c2f1af07807d56248f127c2a9c41510bc9fac05f5e0` |
| `twosounds.z3` | 2,048 | `cfdb5bdb335a0edd1eaabac2af6f2b666c9fc4d90b6347e416f620bc8a990313` |
| `opencount` | 109,328 | `10b68d0564dc4aa240f67fc02830a871b29edbc2cd74e5199a6303779396faa9` |

| Session | ISO SHA-256 |
|---|---|
| S: `twosounds.z3`, Return twice, a capture every two seconds after each | `1e88257709e07fdd97d1b4c4f1ed98d8cd2fe2fa9110dd9a1430d3cc1836be16` |
| T: `opencount` around `twosounds.z3` and `lurksound.z3`, without a flush | `c3f712b71a855b9087298af754d1872c96a8ff098d1bfbd17de941103e920194` |
| U: session T between two `Avail FLUSH TOTAL` | `5234bad5b642988db211a9a1b182b176bcd53cc4b893a67746d246a4d759c6ea` |
| V: no zmachine: the network stack's log (`NetLogViewer`) | `52aec22ea024fddc8cb1a1901ddce35eab8b0884c38afb2ad4302264c8658f62` |

| Run | Result |
|---|---|
| S: Return, which starts sound 7 (5.2 seconds), prints a line, starts sound 3 and prints another | [captures 2, 4 and 6 seconds after Return show the first line alone; the one at 8 seconds both](zmachine-twosounds.png); the same after the second Return; `Avail FLUSH TOTAL` 23,931,512 before, after that run and after another |
| T: `opencount` after `twosounds.z3`, and after `lurksound.z3` playing sound 3, then 4 (which repeats) until `s` stopped it | `audio.device` in exec's list with no opens, which it was not before: loaded by the first sound and left in memory until a flush |
| U: `Avail FLUSH TOTAL`, `opencount`, the two stories, `opencount`, `Avail FLUSH TOTAL`, `opencount` | [23,927,288 before and after; before the flush `audio.device` with no opens and four system tasks absent from exec's lists for the moment, after it the same 95 entries](zmachine-sound-flush.png) |
| V: `NetLogViewer` | eight messages, all from the stack's start at 22:21 by the Miggy's clock; none during session I (06:38 to 06:54 by that clock) |

Every command returned to the Shell without a Guru, and the board settings
matched the pretest snapshot after every session. V's window was closed
with its close gadget after the session, which hides `NetLogViewer` but
leaves it running (session X below).

The sounds close `audio.device` (no opens remain), and the system unloads
it at the next flush, as it does any device no one has open. The network
stack logged nothing during session I, so its log does not say where the
360 bytes went.

### Where free memory goes, recorded

`memdiff` (`toolchain/crates/tests/memdiff`) runs in the background from
`Run >NIL: memdiff watch FILE`: it records exec's list of free memory, and
`memdiff take` makes it record the list again and write to FILE how much
is free now, and each range that was free and is now allocated, with its
owner where it can name one (a task, its stack or memory list, a command's
code, a library, device, port, screen, window or clip rectangle), or else
its first bytes. It allocates all it uses before the first record, so its
own memory stays where it is. Under emulation, a `Run >NIL: Wait 600`
between two records showed as the 19,776 bytes of the background Shell's
task, stack and buffers.

| File | Bytes | SHA-256 |
|---|---|---|
| `memdiff`, W | 112,396 | `20727e3299df8bb1912613b55d9e40f6714abedd30f2d3f18e800ae390fbd6f7` |
| `memdiff`, X to Z: the committed source | 112,516 | `de5d7bd67da4865d8fd86ebc50466240cf3fb7673c53574adcf5a080f6e89c64` |

| Session | ISO SHA-256 |
|---|---|
| W: session O's programs, with a record before and after | `d7787fe966a3f0d0460221a3bf322e93e09c878ed681af4bf50fadd9bd2c3869` |
| X: `Status`; the watcher restarted | `731ea74f8cb2a9fa4c14058925e7fb07f8c58d092d259ce63233741311c8cba8` |
| Y: no zmachine: `NetLogViewer` ended with `Break 2 C` | `128d22aaabd459b95b991c45dbee38c94dcc55efc4dbcb0a525e8e557c1915e7` |
| Z: no zmachine: a record 24 minutes after X's | `7006b3b3430e8211a95c9eb72e7d87db306a0d94814d6c89b845196b373a4494` |
| AA: no zmachine: the watcher stopped | `cb54f39d58cafd4e53cd7b7b59d3ec98a0b68ef384f3e4d1eb5c48b4ac001c0e` |

| Run | Result |
|---|---|
| W: `Avail FLUSH TOTAL`, the watcher started, then in a second Shell `menus.z6`, `styles.z6`, Zork I, Zork II, Beyond Zork, Journey with `--interpreter 3`, Shogun, Zork Zero and Arthur, the second Shell closed, `Avail FLUSH TOTAL`, `memdiff take` | [22,378,200 bytes free at both records; 216 bytes had moved, in 5 ranges taken and 7 given back](zmachine-memdiff-programs.png). W's build filled its room for owners and gave every range one owner, memory listed by the `card.resource` task that covers far more than these ranges; X's build names the smallest owner and has room for 16,384 |
| X: `Status` | [`NetLogViewer` still running as process 2](zmachine-netlogviewer-running.png), as session V had started it; `Avail FLUSH TOTAL` had fallen 281,408 bytes from the end of U to the start of W, with only V between |
| Y: `Break 2 C`, `Status` | `NetLogViewer` ended; MiggyDesktop, Workbench, the Shell and the watcher left |
| Z: `Avail FLUSH TOTAL`, `memdiff take`, 24 minutes after the watcher started, with nothing run between but Y | [284,320 bytes more free than at the first record, `NetLogViewer`'s memory back; 2,832 bytes in 8 ranges taken, and 287,152 in 100 given back](zmachine-memdiff-idle.png) |
| AA: `memdiff stop`, `Status` | the watcher ended; MiggyDesktop, Workbench and the Shell left |

Every program returned to the Shell without a Guru, and the board settings
matched the pretest snapshot after every session.

The programs of session I, run again with a record before and after them,
left free memory where it was, to the byte. Session I's 360 bytes did not
come back in O or W. What session I did first on this machine since it
started is the one thing not repeated: finding out needs the Miggy restarted
and session I run from there under the watcher. Its owner allowed the
restart; "A fresh start" below runs it.

### Listening, and Paula's DMA

The Miggy's owner played `twosounds.z3` on the Miggy and reported:
"twosounds works fine".

`dmawatch` (`toolchain/crates/tests/dmawatch`) reads Paula's audio DMA
enable bits from DMACONR fifty times a second and writes each change with
its time since the start. Started with `Run` before `twosounds.z3` and
Return, under FS-UAE on sob it wrote:

```
  0.00 s DMA on
  0.20 s DMA on  audio 0 audio 1
  5.42 s DMA on
  6.04 s DMA on  audio 0
  6.08 s DMA on
```

On the Miggy it wrote the first line alone, over 30 seconds in which the
program printed that it had started both sounds: the Miggy's chipset reads
these bits as clear while Paula plays. Session S's captures, not this, time
the sounds there.

| File | Bytes | SHA-256 |
|---|---|---|
| `dmawatch` | 90,400 | `b2c21ad71cf62a807d55725eccb2aebbd058e18513966a806676d9d97cb43c95` |

The committed source adds the last two lines of its comment, written after
these runs; without them it builds this file again.

| Session | ISO SHA-256 |
|---|---|
| AB: `Run >NIL: dmawatch 30 RAM:dw.txt`, `twosounds.z3`, Return, `q`; the `Type` that followed went to the story with the `q`, which quit it | `775f693945c5e83723089dd4ca5b37a07600fbacefe56de93e27b13a624d0628` |
| AC: `Type RAM:dw.txt` | `9b1ffbcc09abcc11ec8bddbe50b2dcb43b8bdc61493ba8ff5e0667fb8f7e8153` |

| Run | Result |
|---|---|
| AB, AC: `twosounds.z3` under `dmawatch` | [`Sound 7 started.`, `Sound 3 started.`; the record `0.00 s DMA on` and nothing else](zmachine-dmawatch.png) |

### A fresh start

The Miggy's owner allowed it to be restarted. `C:Reboot` restarted it (AD,
AJ, AP). No Shell opens after a start, so one was opened from Workbench's
Execute Command (Right-Amiga E), and the runner did not check that its keys
reached a Shell in sessions that had none open. AC, AD, AE, AJ, AQ and AR to
AU had `styles.z6` alone on their ISO; the others the fourth build's files,
`opencount`, `memdiff` and `dmawatch`.

`memdiff who ADDRESS LENGTH` shows the first bytes of a range, then every
long word in memory that points into it, with the owner of the place that
holds it: what keeps a range that `take` cannot name.

| File | Bytes | SHA-256 |
|---|---|---|
| `memdiff`, AF: the build of X to Z | 112,516 | `de5d7bd67da4865d8fd86ebc50466240cf3fb7673c53574adcf5a080f6e89c64` |
| `memdiff`, AG and AH: adds `who` | 118,016 | `b32e56832298bbcac83f6c49cda132b8b72d357d51b5b78fbd0fdbaf15437ed9` |
| `memdiff`, AI and AK to AM: `who` shows text too | 118,232 | `8d29006de7a8c296399792f65ed3d26577ffdc9ea4e1a4967acbcbc4dfef9235` |

The committed source keeps the bytes `who` shows around a pointer inside
the range of the memory that holds it, and words its last line differently.

| Session | ISO SHA-256 |
|---|---|
| AD: `C:Reboot` | `87ba9f54e15277b0c2ccd53adc94c90a86eabc949c5242afe520e70fdd64284b` |
| AE: `NewShell` from Execute Command | `6b94312766f22006a4a8ec264cab5ef5941435ae6414adf31b41cf5fc9aa4e46` |
| AF: session I's steps under the watcher | `8905ab9a7711de8b67ff496fef44f4ddb2fd54ba02b4b92c06671d79cd8553d2` |
| AG: `memdiff who` on AF's three ranges | `77926ac1c716e083fb40a92ce306f82d5f86ce2492cb80c9eaf5accff86aac5e` |
| AH: `memdiff who` on the pool and its name | `f683c571f0f7a64e4258618f6e353e25ca73c09de873120b315fb51b6bef735f` |
| AI: both Shells ended, then `memdiff who` on the puddle | `0bacf58695357a06241a74ffaf358f8596260100c58601f03de4c6759f8efc22` |
| AJ: `C:Reboot` | `e3522157c792bf94c0cc1568cc154abd52332e38c97164a8001a1f4fee66c28c` |
| AK: session I's steps, the watcher and the Shell started from Execute Command | `2eb1c1dd9fc1d8fc3fd1bd3fe1e3c7dfd29299fbb74f18f8113ee9bf4dc9686f` |
| AL: AK's Shell ended, the record taken from Execute Command | `cb3432834b33f926c62dbb43608a6b0ba25fffc6bfdb3c6376410149574ef39f` |
| AM: the record again, with `Run` | `a07d7e0ad819f541a2cf81e5717994903a56272ae7e53b372e1bf503c76bcfac` |
| AN: `opencount`'s list of tasks | `b483c4bc0465182af6d5cbf3fc78ba4870752a9ed4a44ab8335a4d2ad1a5c3a3` |
| AO: `opencount` around two Execute Commands | `0d390b087f988d716ac9340b449e3827e9aab6580c32b0b6ccc521fbffb7240d` |
| AP: `memdiff stop`, `C:Reboot` | `4dc812756dc7a572caee09194bf0658a50c9130e9296546569bdd47ea7443af7` |
| AQ: `NewShell "CON:0/100/640/412/shell"` from Execute Command, the Shell the Miggy had before the restarts | `237dd75fc5f926b0a6f6102e2663e402c84cbf8dfac826e62f94c8980658b874` |
| AR: no zmachine: a new Shell, `Avail FLUSH TOTAL` 26 times, `EndShell` | `ce599fa60b3c3d8aa567bcd4c00bcc3e3e1c4ce21078ff8cb847e738b5fa860a` |
| AS: no zmachine: a new Shell, `Avail FLUSH TOTAL` with a comment of 100 `x`s; stopped during the fourth when the board's web server did not answer | `4df42db07e9e7a4bebd61231c6471212ffd9c14c124475fbb1f7c9eb5949593f` |
| AT: no zmachine: a capture; the runner's Return ran AS's fourth line as far as it had been typed | `4f54f14b473d256da91e4b9605b74e2c3c296feab1cf99e441bba4553064a970` |
| AU: no zmachine: eight more of AS's lines, `EndShell` | `7ad3428afc9481e6a1190d70b6508298907e4223fc1930e94e1b22f6bd2f2c2a` |

| Run | Result |
|---|---|
| AF: `Avail FLUSH TOTAL`, the watcher started, `Avail FLUSH TOTAL`, session I's programs in a second Shell, that Shell ended, `Avail FLUSH TOTAL`, `memdiff take` | 21,341,368 bytes free before the programs, 21,340,344 after: 1,024 lower. [The record: 1,088 bytes taken in 3 ranges, 64 given back in 3; the ranges 1,064 bytes at `$40290210`, 16 at `$400F5BB0` and 8 at `$400103D0`](zmachine-memdiff-fresh.png) |
| AG: `memdiff who` on each range | the 1,064 bytes a puddle of an exec memory pool, named `Pool` and using 200 of its 1,024 bytes, the second in a pool whose header is at `$400F8710`; the Shell process's stack holds `$400F872C`, 28 bytes past it. The 16 bytes pointed to from `intuition.library`'s base; the 8 from nowhere `memdiff` can name but its own watcher's stack |
| AH: `memdiff who` on the pool's header and on `Pool` | the header: puddles of 1,024 bytes, larger requests above 512 bytes taken apart, memory public and cleared. `Pool` is a string in the Kickstart ROM, the name exec gives every pool's puddles |
| AI: `EndShell` in the report Shell and in AE's; a Shell from Execute Command; `memdiff who 40290210 64` | [the 1,064 bytes on exec's free list again: their first long words the next free range and the length, 1,064; the rest the puddle's old contents, the text `ewShell` among them](zmachine-shell-pool.png) (above: the puddle in use, AG) |
| AK: session I's programs in a second Shell, as in I | every program returned to the Shell without a Guru. At the end a Right-Amiga E reached the Shell as the letter `e`, and `memdiff take` became `eCD0:memdiff take`, which opened a request to insert volume `eCD0`; one click on its Cancel gadget closed it |
| AL: `Avail FLUSH TOTAL` in AK's Shell; that Shell ended; `Avail >NIL: FLUSH` and `memdiff take` from Execute Command | 21,425,568 free in AK's Shell before the programs, 21,427,368 after. The record: 68,552 bytes taken in 28 ranges, the largest a task named `CON` and its stack |
| AM: the same with `Run >NIL: memdiff take` | 104,920 bytes taken in 42 ranges, the largest tasks named `CON` |
| AN: `opencount RAM:tasks.txt` | 11 tasks named `CON`, with one console window open |
| AO: `opencount` before and after `Avail >NIL: FLUSH` from Execute Command, twice | [one task named `CON` more after the first, two after the second](zmachine-execute-command.png) |
| AR: `Avail FLUSH TOTAL` 26 times in a new Shell | [23,947,464 at the first; from the seventh on 23,946,400, 1,064 lower; the second and the seventh 264 lower again for that reading alone](zmachine-shell-lines.png). In the first Shell 23,991,088 before the new Shell opened, 23,991,128 after it ended |
| AS, AT, AU: 12 lines of up to 119 characters in a new Shell | [23,946,400 after the first; 1,064 lower from the second; 1,064 lower again from AU's fourth](zmachine-shell-long-lines.png). In the first Shell 23,990,064 before the new Shell opened and after it ended; between AR and AS that Shell had itself fallen 1,064, with nothing typed into it but the runner's lines |

Every program returned to the Shell without a Guru. The board settings
matched the pretest snapshot after every session but AS, which stopped
before that check; the board's media list afterwards did not hold AS's ISO,
and none was mounted.

The 1,064-byte falls are the Shell's. A Shell keeps the lines typed into
it, its command history, in an exec memory pool of 1,024-byte puddles,
1,064 bytes each as allocated, and takes another puddle when the lines fill
the last: longer lines fill it sooner (AR: after seven short lines; AS:
after two long ones), the puddle holds typed text (AI), and when that Shell
ends every byte comes back (AI, AR, AU). Every session that fell by 1,064
typed into the Shell that measured it, and the runner types `Echo
novus-ready` into it at the start of every session; L's fall, with nothing
running but `Avail`, is one.

Session I from a fresh start (AF) kept that puddle of the measuring Shell
and 24 bytes held by the system (16 by `intuition.library`, 8 by an owner
`memdiff` cannot name), and gave back 64. None of its ranges is a
program's. Session I's 1,424 bytes are 1,064, the size of such a puddle,
and 360 more, and none of O, W and AF, which ran the same programs at that
uptime and from a fresh start, lost the 360 again. What took them was not
recorded, and the restarts have since cleared it, so it can no longer be
named. No program kept memory in any session recorded.

Workbench's Execute Command left a task named `CON` running after each
command it ran (AO); AN found eleven. AL and AM took their records from it
to keep Shells out of them, and so recorded those tasks. Whether such a
task ends later was not followed; the restart (AP) ended them.

### Soaking the programs, and recording one command

The same machine and runner. Sessions AV and AW ran `memdiff who` on a range
the record had left unnamed, and AW to BE soaked the programs: each story run
again and again, free memory read before and after. A soak records the
programs' memory only as a sum over many runs, so BF to BH ran each program
on its own under a new subcommand, `memdiff run COMMAND`, which records
exec's list of free memory just before the command and just after it, prints
how many bytes were taken and given back, and prints the command's return
code. AW, AZ and BE did not run to their end: the board did not answer
(below).

| File | Bytes | SHA-256 |
|---|---|---|
| `memdiff`, AV to BE: the source committed as `edb2f14367` | 118,256 | `53c6680b6d04be9ca10c15b8638bc57ff63e0d9b9422777313ecd74db0aafe58` |
| `memdiff`, BF, BG and BH's Journey (copied to `RAM:soak` in BF): a draft of `run` | 122,704 | not kept |
| `memdiff`, BH's `who` and `menus.z6`: the committed source of `run` | 122,824 | `46ac51dfac40db0df133acd13990775bdf79b007fb6eeeed836f1865ee0c7f32` |

Both committed sources build their file again, byte for byte. The sizes in
the Miggy's listings ([AZ](zmachine-soak-files.png),
[BF](zmachine-run-files.png)) match. `zmachine` in both listings is the
fourth build's, 246,976 bytes (above).

| Session | ISO SHA-256 |
|---|---|
| AV: `memdiff watch`, two records either side of a `Copy` | `b774c9df8ec45ed1b6755174561a845d3e866ac198491d68d190ab2887696874` |
| AW: `memdiff who` on AV's range; two rounds of the programs in a second Shell; stopped in the third round when the board did not answer | `5c44af1b0ba243ffd9502289d73dc8d6fc44a4c4c00b97f56b6f95270be9e956` |
| AX: AW's third round, from Shogun on | `21849daef904ac85d455a92792f3ceff4e06484d5328f5aec5df168ca43992f2` |
| AY: `memdiff who` on two of AX's ranges, after the watcher had stopped | `a64c55151c102bf662614076b8fea2fd2a817a8ab7b8692d699ec7b97292ee22` |
| AZ: the programs copied to `RAM:soak`, round 1 in a second Shell; stopped at step 60 when the board did not answer | `8bcd207b12886dcba9f4b34d315576af235d5ec25cff076c0822d5b9a7afde6b` |
| BA: AZ's round 1 from Zork Zero on, the watcher started | `4d811b81d6caf7a7aaf3977988d3ce8c4f87957a3b57c0746b32eee9175d8f6b` |
| BB: round 2 in a new Shell, `memdiff take` | `7a93f5ce267eb8b625ccbe3e7db525c63d3df8e278470fa5abef01bd7a27f95b` |
| BC: round 3 in a new Shell, `memdiff take` | `d2255a2cd04a59d0dafe81197c42b60a978eeefd517f65527ac093b6b32d13a4` |
| BD: `memdiff stop`; BB's and BC's records read back; the files deleted | `902b067bf06d50a71f2d27aeb16983177f994a63b6ad2e61d46eef677eb1585a` |
| BE: `memdiff who` on three of those ranges; stopped at its fourth when the board did not answer | `6fe3c459d5c824fdbf602e46aadc9feb7fa4d4a16deb9fa45580fc22805ec5d6` |
| BF: every program under `memdiff run`, in a Shell named `Round` | `3aa9b2061f4f953e773990334e74a21d02203dde10f1d1f3160f238da6fdfe03` |
| BG: BF again; Journey did not start | `4f3f3c86e36b0f2dd2fa1659a10f0381eff2f77166f038df4eda1170f9d580eb` |
| BH: `memdiff who` on BF's 112 bytes and on their port; Journey and `menus.z6` under `run` | `6568a8d2205b4f659511c029422d2233bb66aafed9bd274eee14be8f7b2e7ae1` |

| Run | Result |
|---|---|
| AV: `memdiff watch`, `Avail >NIL: FLUSH`, `memdiff take`, `Copy ENV:Sys/screenmode.prefs RAM:sm1.prefs`, the same two again, `Type` of the record | [21,335,600 bytes free at both records: 8 bytes taken in 1 range, 8 given back in 1; the range is 8 bytes at `$400103E0`, its first bytes `300385d000000008`; the two screen lines read 10 spare clip rectangles](zmachine-memdiff-take-8.png) |
| AW: `memdiff stop`, `memdiff who 400103e0 8` | [first bytes `40010448 00000008`; 3 pointers into the range, held at `$400022BC`, `$40391670` and `$403F82C8`; each owner printed as `?`](zmachine-memdiff-who-8.png) |
| AW: the watcher started in a second Shell, session I's programs, `memdiff take` | [21,289,008 bytes free at both records: 24 bytes taken in 2 ranges, 24 given back in 2; 16 bytes at `$40103CA8` and 8 at `$400101F8`; the screen lines read 11 spare clip rectangles](zmachine-memdiff-soak-round.png). The third round reached Journey's Ctrl-C, then the board's RPC timed out |
| AX: AW's third round from Shogun on, `memdiff take`, `Type` of the record | the record's first lines had scrolled off, so the counts of bytes and ranges are not readable. [The ranges that show: 4,240 bytes at `$40290750`, 2,448 at `$402938F8`, 144 at `$40186030`, 48 at `$400791A0` (first bytes spell `NovusQueue`), 8 at each of `$400101F8`, `$40075270`, `$400766E0`, `$400F5428` and `$400F5FC8`](zmachine-memdiff-soak-ranges.png). At the end `Avail FLUSH TOTAL`: 23,984,408 |
| AY: `memdiff who 40290750 256`, then `memdiff who 400816d0 48` | [8 pointers into the first range, four of them held in the code of `CD0:memdiff`, the program that was running](zmachine-who-reused.png); 5 pointers into the second, all owners `?`. Both ranges were free and reused by then: AX's watcher had stopped. These runs say nothing about what held the ranges |
| AZ: `MakeDir RAM:soak`, the programs copied in, `List RAM:soak` | [15 files, 3,079K; `memdiff` 118,256 bytes, `zmachine` 246,976](zmachine-soak-files.png). Round 1 ran from `menus.z6` to Shogun; the board did not answer at step 60. The log holds no settings check |
| BA: Zork Zero, Arthur, `EndShell`, `Avail >NIL: FLUSH`, the watcher started, `Avail FLUSH TOTAL` | [18,197,952](zmachine-soak-start.png) |
| BB: round 2 in a new Shell, `Avail >NIL: FLUSH`, `memdiff take`, `Avail FLUSH TOTAL` | [18,202,896 free at the watcher's start, 18,201,832 now: 4,664 bytes taken in 12 ranges, 3,600 given back in 17; `Avail FLUSH TOTAL` 18,192,752](zmachine-soak-round-2.png) |
| BC: round 3, the same | [18,202,896 then, 18,197,696 now: 11,496 bytes taken in 13 ranges, 6,296 given back in 16; `Avail FLUSH TOTAL` 18,188,552](zmachine-soak-round-3.png) |
| BD: `memdiff stop`, `Type RAM:rec2.txt`, `Type RAM:rec3.txt`, the soak files deleted, `Avail FLUSH TOTAL` | [BB's 12 ranges: 2,448 bytes at `$401A2648`, 1,064 at `$4019A580`, 552 at `$400F6650`, 160, 152 and 144 bytes, three of 40 bytes (spare clip rectangles of the Workbench screen) and three of 8](zmachine-soak-rec2.png); [BC's 13: 4,888 at `$401A2648`, 4,136 at `$40907FD0`, 1,064 at `$4019A580`, 552 at `$400F6650`, 352, 176 and 144 bytes, an 80, two of 40 and three of 8; then 23,983,104 free](zmachine-soak-rec3.png) |
| BE: `memdiff who 401a2648 64`, `4019a580 64`, `400f6650 64` | [7, 16 and 9 pointers; the 1,064 bytes now hold file names, `arthur.z6` among them; seven pointers into them are held in the stack of `DefIcons`, one in `memdiff`'s own code](zmachine-who-reused-puddle.png). The ranges had been given back and reused. The fourth, `memdiff who 400f6430 64`, did not run. The log holds no settings check |
| BF: `memdiff run Wait 3`, then each program under `memdiff run` in the `Round` Shell, then `Wait 3` again | [`Wait 3`: 18,102,360 free then and now, 0 bytes taken in 0 ranges, 0 given back in 0, the command returned 0; `menus.z6`: 18,102,360 then, 18,102,248 now, 112 bytes taken in 1 range, 0 given back in 0, returned 0, and below it the range, 112 bytes at `$40195698`, with the 6 pointers into it; `styles.z6`: 18,102,248 then and now, 0 and 0, returned 0](zmachine-run-menus.png). Zork I to Journey: [18,101,184 then and now, 0 taken, 0 given back, returned 0 each](zmachine-run-round-1.png); Journey to Arthur and the last `Wait 3`: [the same](zmachine-run-round-1-end.png) |
| BG: BF's steps again, without the copy | [`Wait 3`, `menus.z6`, `styles.z6`: 18,101,184 free then and now, 0 taken, 0 given back, returned 0](zmachine-run-round-2.png); Zork I, Zork II, Beyond Zork, Shogun, Zork Zero, Arthur and the last `Wait 3`: [18,100,120, the same](zmachine-run-round-2-zork.png), [0 and 0, returned 0](zmachine-run-round-2-end.png). Journey: a key was doubled, the Shell typed `RAM:sooak/zmachine`; [`Unknown command`, return code 10, and `memdiff run` printed 0 taken, 0 given back, the command returned 10](zmachine-run-journey-typo.png) |
| BH: `memdiff who 40195698 112` | [the 112 bytes of BF's `menus.z6` run: its first two long words `40285a4c` and `40285a48` point into the port at `$40285A34`; its type byte reads 7, a replied message; 5 pointers into the range, four of them in the 112 bytes themselves](zmachine-who-message.png) |
| BH: `memdiff who 40285a34 40` | [16 pointers into the port: one held by the task `Shell Process`, two by the task `CON` and three in the stack of `CON`; the memory of `CON` is named for each](zmachine-who-port.png) |
| BH: Journey with `--interpreter 3`, the right button on the title bar, Essences, Ctrl-C; then `CD0:memdiff run` `menus.z6` | [Journey: 18,100,120 free then and now, 0 taken in 0 ranges, 0 given back in 0, the command returned 0; `menus.z6`: 18,098,936 then and now, 0 and 0, returned 0](zmachine-run-journey-menus.png) |

[Session I's three readings](zmachine-avail-session-i.png), the crop of its
last capture: `Avail FLUSH TOTAL` read 23,944,328 before the runner's `Echo
novus-ready`, 23,941,648 at the first step and 23,940,224 at the last, after
the second Shell had ended. The last two differ by 1,424, the fall the
sessions above call session I's.

No capture shows a Guru. AW and AZ stopped with Journey on its screen, and
AX and BA went on from there; every other session ended at the Shell's
prompt, and the watcher BA started was still running at BD's `memdiff stop`,
so the Miggy did not restart between them. The board settings matched the
pretest snapshot after every session but AW, AZ and BE, which stopped before
that check; the session after each of them (AX, BA, BF) ended with them
matching.

The soak could not say what, if anything, a program keeps: BB's record
and BC's differ (4,664 bytes taken, then 11,496) and name few owners, and AY
and BE asked about ranges that had been given back and reused by then. Run one command at a time, the answer is
plain. Under `memdiff run`, `menus.z6` took 112 bytes the first time (BF) and
none on any later run (BG, BH); `styles.z6`, Zork I, Zork II, Beyond Zork,
Journey, Shogun, Zork Zero and Arthur took and gave back nothing, and the
control `Wait 3` took and gave back nothing, in every round. The 112 bytes
are one message, replied, in the queue of the port at `$40285A34`, held in the
memory and stack of the task `CON`, the console handler: the system's, not a
program's. The falls of 1,064 bytes in the free figure fell between
commands in the Shell that measured them (BF, BG), as in the sessions above,
and none fell inside a program.

## Fifth build: version 5's screen, its mouse, and input left over

The fifth build follows the Z-Machine Standard 1.1 where the fourth did
not. In a console window only the rows below the upper window scroll
(§8.7.3.1). From version 5, erasing the lower window puts its text at the
top left (§8.7.3.2.1), and a line can end with a key of the story's
terminating characters table (§10.5.2.1). On the program's own screen a
story of version 5 that asks for the mouse gets it: a click is 254, with
its character cell (§10.3). Characters a story leaves in its text buffer
start the next line (§15, `read`), and the console passes F1 to F10 to the
story. Italic is drawn whole beside other styles. `upper.z5` is built from
`showcase/zmachine/upper.inf` as its first lines say.

| File | Bytes | SHA-256 |
|---|---|---|
| `zmachine`, BI and BJ | 248,680 | not kept; it begins `e228f71ea30e32e3` |
| `zmachine`, BK and BL: adds the characters left over | 249,856 | `4e425894b2e8a9aa6702c4659a41e8afc2fa8ada128f128b725cc6b4e1e8844c` |
| `zmachine`, BM to BO: adds the console's function keys; the committed source | 250,068 | `27f6b8483cff243f0ed73c1a1398b23e6024aa7ed4f233fbd8e271ef0d7ce257` |
| `upper.z5` | 4,608 | `3503d687af3e8ea1ef7599fc166b770e9ea8d1311cb67a36209066ebb021b42d` |
| `memdiff`, BK and BM to BO: the committed source of `run` | 122,824 | `46ac51dfac40db0df133acd13990775bdf79b007fb6eeeed836f1865ee0c7f32` |

| Session | ISO SHA-256 |
|---|---|
| BI: `upper.z5` in the console and on an 80-column screen, then Beyond Zork | `63e664453c2363d043a781ee982b2a1e7b547e3a9e5ed3a8469c3e09e92d8111` |
| BJ: the same, with a key for each `[MORE]` | `d647d678b91d6c6dfcfca1c45b50bd6e98ac62490323d593b0b2a4a1ecb40f59` |
| BK: Beyond Zork's F4 in the console and on the screen; `memdiff run` of `Wait 3`, `upper.z5`, Beyond Zork and Shogun | `9e9d1cd4da5f53eeb29bd52324df5eaefee5f65a3acd306d7eaad1bcb82438e4` |
| BL: Beyond Zork's F4 in the console | `44bd90484cc6cc4a1b4ccfebebddfb6f79e55d6ea5f3fb1ad045a2bfa229bdcc` |
| BM: Beyond Zork's F4 in the console under `memdiff run`, and on the screen | `639ae60371aadc9c97e9f08de7d67993992bf4336c66067d2f9b2bc92319ede5` |
| BN: `upper.z5` in the console under `memdiff run`; the board doubled a key | `4bbbb2b07ae54ac53015059de75551f1abd093685e770685f27cc96cbbb9a755` |
| BO: BN again | `3cfa0a3565b1f9c46c9e23af9f70818e8c531b3a6d07ab16585c9d2a33c31ba6` |

| Run | Result |
|---|---|
| BI: `upper.z5` in the console | [its first line at the top left of the window](zmachine-upper-top-left-console.png). The two upper rows stayed at the top while 150 lines scrolled below them, with a `[MORE]` at each page. The runner's later keys went to those `[MORE]`s, so BI tried nothing else in the story, and Beyond Zork's command line went to the Shell |
| BI: `upper.z5` on the screen | [its first line at the top left, and `Mouse wanted and kept: 1`](zmachine-upper-top-left-screen.png); the pointer showed, and the upper rows stayed while the lines scrolled |
| BJ: `upper.z5` in the console | [`go` and the up arrow: `Ended by 129 after 2 characters`; the upper rows above lines 114 to 150](zmachine-upper-console.png). The console has no mouse, so the story was told so, and a key answered `Click anywhere` |
| BJ: `upper.z5` on the screen | [`Ended by 129 after 2 characters`; a click with the pointer at column 42, row 13 gave `254 at column 42 row 13`](zmachine-upper-screen.png); [italic's slant whole beside roman and bold, four times life size](zmachine-italic.png) |
| BJ: Beyond Zork on the screen | `look` played. The up arrow at the prompt drew the upper window again and left the line empty, and Return then gave `[What?]`, Beyond Zork's answer to an empty line; the imitation console gives the same. A click on the map changed nothing shown |
| BK: Beyond Zork on the screen | F4 typed `EXAMINE `, `me` followed it on the line, and the story answered `You're wearing a pack.` |
| BK: Beyond Zork in the console | the runner's keys, counted for the screen's 25 rows, ended in the character choice in the taller window; BL repeats it |
| BK: `memdiff run` | [`Wait 3`, `upper.z5` on the screen, Beyond Zork on the screen and Shogun: each 0 bytes taken in 0 ranges, 0 given back, and returned 0](zmachine-run-fifth.png) |
| BL: Beyond Zork in the console | F4 reached nothing: the console read only the cursor keys' control sequences. `me` alone gave `[There aren't any verbs in that sentence.]`. BM's build reads F1 to F10 (`CSI 0~` to `CSI 9~`) |
| BM: Beyond Zork in the console under `memdiff run` | [F4 typed `EXAMINE `, `me` followed, `You're wearing a pack.`; 0 bytes taken in 0 ranges, 0 given back, returned 0](zmachine-beyondzork-f4-console.png) |
| BM: Beyond Zork on the screen | [the same](zmachine-beyondzork-f4.png) |
| BN: `upper.z5` in the console under `memdiff run` | the board typed `upper.zz5`: `zmachine` could not read it and returned 20, and `memdiff` recorded 0 bytes taken, 0 given back |
| BO: the same | the upper rows stayed while lines 114 to 150 scrolled, and `go` and the up arrow gave `Ended by 129 after 2 characters`, as in BJ; [then 0 bytes taken in 0 ranges, 0 given back, returned 0](zmachine-run-upper-console.png) |

Every program returned to the Shell without a Guru, and the board settings
matched the pretest snapshot after every session. Under FS-UAE on sob, the
builds of BI, BK and BM each give the transcripts recorded as the baseline
for the earlier builds, byte for byte, for
czech, praxix and the Zork I script, plain and at 40 and 80 columns, on
Kickstart 3.2, 3.1, 3.0 and 2.04: 32 runs of 32 each, every one returning 0.

What the Miggy showed of each change is the final build's but for three
things seen only with BI and BJ's: the lower window's text at the top left,
the upper rows held on the program's own screen, and the click and italic
there. Between those builds and the final one, the source of the screen
model, the console's output and the program's own screen changed only in
what the left-over characters and the function keys needed; the
development host's tests of all of it run on the final source.

The fifth build's last session, BP, played the four stories of version 6
under `memdiff run`: Journey told it runs on a Macintosh, its menu used,
then Shogun, Zork Zero and Arthur, each with a command typed.

| Session | ISO SHA-256 |
|---|---|
| BP: the stories of version 6 on the fifth build | `f8e25a575b8e8f21831f04aa4f52e1c651dd0107d9137ed1b7ce1d7455378ce4` |

| Run | Result |
|---|---|
| BP: Journey, `--interpreter 3` | [its menu open over the party's road south](zmachine-journey-final.png) |
| BP: `memdiff run` of the four | [Journey, Shogun, Zork Zero and Arthur: each 0 bytes taken in 0 ranges, 0 given back, and returned 0](zmachine-run-v6-final.png) |

## Sixth build: version 6 in a font of the system's

`--font NAME/SIZE` sets a version 6 story's font 1 in a font from
`FONTS:`; lines are the font's height. The header now gives the current
window's font's size, its height first in version 6 (Standard §8.1.1): the
fifth build wrote the width first and never changed it, which showed
nothing while every font was 8 by 8. Journey reads the size after changing
to font 4 to lay out its columns. After BQ a review found that the program
lost ink a character puts left of its origin, as helvetica 9 and times 11
do by a pixel: BR's build keeps up to 8 such pixels, refuses fonts lower
than 8 pixels, and gives the header the font of a window selected.

| File | Bytes | SHA-256 |
|---|---|---|
| `zmachine`, BQ | 255,708 | `a09fcf6a96f03e161a06e455ed7005be1dfc925e99c18833528d930d981874bc` |
| `zmachine`, BR: the committed source | 256,308 | `846d9117b4b7e3801df419ec3d9a4c8a3d1d6bd8bbad67955f485aace2650b0b` |

| Session | ISO SHA-256 |
|---|---|
| BQ: a font that is not there, Shogun in helvetica 9, Zork Zero in times 11 and Journey in helvetica 11, each under `memdiff run` | `60ab20ad873fd2dc2e10c936686fee57332018231daa7e105bb6103a661656e0` |
| BR: BQ again, a font 7 pixels high, and Journey in helvetica 9 | `fa30c128409bd3055fdf9c44645d0dca9a50119b0fce57129dc04936d1f19f0b` |

| Run | Result |
|---|---|
| BQ and BR: `--font nosuch/9` | `zmachine: cannot open nosuch.font 9`, returned 20 |
| BR: `--font SevenAlone/7` | `zmachine: SevenAlone.font 7 is 7 pixels high, not 8 to 64`, returned 20 |
| BQ and BR: Shogun, `--font helvetica/9` | [the bridge, its text in helvetica 9, the ship's name in italic](zmachine-font-shogun.png) |
| BQ and BR: Zork Zero, `--font times/11` | [the Banquet Hall and `inventory` in times 11](zmachine-font-zork0.png) |
| BQ and BR: Journey, `--font helvetica/11` | its question about a saved game in helvetica; then [its text and commands in topaz, which Journey keeps for them on an Amiga, in lines 11 pixels high, its borders joined](zmachine-font-journey.png). Lines that high leave Journey too little room above its commands for the picture, which it then places above the screen (`output.zil`, `GRAPHIC`); the development host shows the same |
| BR: Journey, `--font helvetica/9` | [the picture beside the text in lines 9 pixels high](zmachine-font-journey-9.png) |
| BR: `memdiff run` of the six | [each 0 bytes taken in 0 ranges, 0 given back; the four stories returned 0](zmachine-font-run.png) |

The board settings matched the pretest snapshot after BP, BQ and BR, and
no program left a Guru. Under FS-UAE on sob each of the sixth builds gives
the baseline transcripts byte for byte in all 32 runs on Kickstart 3.2,
3.1, 3.0 and 2.04, every one returning 0: with topaz the header and the
screen are as before.
