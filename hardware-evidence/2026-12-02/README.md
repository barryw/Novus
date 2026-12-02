# Miggy1200 quick-immediate backend qualification, 2026-12-02

Freshly rebuilt Rust executables using LLVM's M68k `ADDQ`/`SUBQ` selection ran on Miggy1200 (68020):

- [`stdcheck`](quick-stdcheck.png): default eight-group suite reported `PASS 8 runtime checks` and returned to Shell without Guru. Hunk: 947,724 bytes; SHA-256 `6b4b5943f9bb82653336e8faf29eae9853c2bcbf19873f42acbb84288d47bd0d`.
- [`threadcheck`](quick-threadcheck.png): `CD0:threadcheck RAM:thread-result.txt` reported `PASS 13 thread checks`; typing result file showed same pass line. Returned to Shell without Guru. Hunk SHA-256 `0648fbcc6af9b750e54a1faa121323decb65af39cd4feab06afc89487de85860`.

Test ISO `NovusQuick-20261202.iso` was uploaded and read back with matching SHA-256 `de1bd4672cb95307c4d32e533838b3a360180237d3a4c55b9d0bd45c9e436306`. CD0 was ejected and test ISO removed from board afterward.

## `BFFFO` leading-zero backend qualification

- Fresh M68020 [`stdcheck`](bfffo-stdcheck.png) includes runtime-sourced zero and nonzero `u32::leading_zeros()` checks. Full eight-group suite reported `PASS 8 runtime checks` and returned to Shell without Guru. Hunk: 935,012 bytes; SHA-256 `cd84b613955aacea3c45dcdb6c665b7227345c8ced99036f9296b22ce4dba8ba`.
- `NovusBFFFO-20261202.iso` upload/readback SHA-256 matched `f917cf5926560dfaae23b619383cb8290b6fd1938c6ba81c56a2d994d1b0aca4`. Test ISO was ejected and removed afterward.

## Small integer zero-count qualification

- Fresh M68020 [`stdcheck`](small-zero-stdcheck.png) includes runtime-sourced zero and nonzero 8-, 16-, and 32-bit leading/trailing zero counts. `CD0:stdcheck one "two words"` reported `PASS 8 runtime checks` and returned to Shell without Guru. Hunk: 935,780 bytes; SHA-256 `5482356a5fe2d3c4b1f64cf692d819243a2daddf13c5d2759a8b5bd2384d48a7`.
- First invocation omitted the fixture's required arguments and reported two expected assertions. The corrected invocation above passed all eight groups.
- `NovusSmallZero-20261202.iso` upload/readback SHA-256 matched `5e9908e787770aa3ca263970743566b5d8fc55e618edc94498c0cacecb7b7b96`. CD0 was ejected and the test ISO removed afterward.
