# Miggy1200 quick-immediate backend qualification, 2026-12-02

Freshly rebuilt Rust executables using LLVM's M68k `ADDQ`/`SUBQ` selection ran on Miggy1200 (68020):

- [`stdcheck`](quick-stdcheck.png): default eight-group suite reported `PASS 8 runtime checks` and returned to Shell without Guru. Hunk: 947,724 bytes; SHA-256 `6b4b5943f9bb82653336e8faf29eae9853c2bcbf19873f42acbb84288d47bd0d`.
- [`threadcheck`](quick-threadcheck.png): `CD0:threadcheck RAM:thread-result.txt` reported `PASS 13 thread checks`; typing result file showed same pass line. Returned to Shell without Guru. Hunk SHA-256 `0648fbcc6af9b750e54a1faa121323decb65af39cd4feab06afc89487de85860`.

Test ISO `NovusQuick-20261202.iso` was uploaded and read back with matching SHA-256 `de1bd4672cb95307c4d32e533838b3a360180237d3a4c55b9d0bd45c9e436306`. CD0 was ejected and test ISO removed from board afterward.
