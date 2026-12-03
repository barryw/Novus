# Runtime hardware query, 2026-12-03

Fresh M68020 `stdcheck` Hunk: 963,716 bytes; SHA-256
`e0f1e5ce796074ffb6a59eb311a71eebe697f5f3be200d46bc78f8fa233d4250`.
The test ISO's upload and readback matched SHA-256
`4d0c86b960d170610a9c440811f1229a8cf4c1e8a3bb4d7484be29e6f5181776`.

- [`--novus-check memory`](hardware-memory.png) reported CPU class M68020,
  no FPU, AGA native chipset, registered RTG modes, and `PASS memory`. It
  checked available chip RAM and the largest free chip block before allocating
  chip memory and a separate aligned block. Shell prompt returned without Guru.
- [Full eight-group suite](hardware-full.png) reported `PASS 8 runtime checks`
  and returned to Shell without Guru.
- The same Hunk passed focused memory checks on FS-UAE 68020/30/40/60.
  Exec reported M68020/None, M68030/None, M68040/Integrated, and M68040/None
  respectively. The 68060 emulator profile thus underreported CPU class to
  Exec. All four reported ECS from graphics.library revision bits `0x13` and
  no registered RTG modes. The full eight-group suite also passed FS-UAE 68020.

Miggy1200 reported AGA and registered non-native display modes. This checks
the positive RTG mode-database path on that system; it does not prove every
RTG driver registers modes identically or identify the display card model.
Exec attention flags do not distinguish Apollo 68080 from a compatible 68060.

CD0 was empty before the test. Afterward it was ejected and the temporary ISO
was deleted. Settings values, ROM paths, empty CD0/DF0, and existing DF1
`NovusQueue-20261119.adf` matched the pretest snapshot.
