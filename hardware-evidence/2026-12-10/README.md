# Miggy1200, 2026-12-10: zmachine, every feature

Runs on the Miggy1200 (68020, no FPU, AmigaOS 3.2.3, Workbench running).
Each session's files came from a CD image made from one directory; the
runner typed every key into the Shell, captured the screen after each step,
and afterwards ejected and deleted the image. The board settings matched the
pretest snapshot after every session.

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
