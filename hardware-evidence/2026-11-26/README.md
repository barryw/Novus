# Rust `std::net` on Miggy1200

- Target: 68020 AmigaOS Hunk, Rust/LLVM release build.
- `stdcheck`: 272,208 bytes, SHA-256 `d205959a2ccbc2d095e996972e97210ba6357b2aba5201bdcf4527f5277291a1`.
- Test ISO `NovusNet7-20261126.iso`: upload and full readback matched SHA-256 `30d3127f28a7a3387cbc32a4d4264892144b7b210238a4bf8ab9425e45703ad0`.
- Miggy1200 Shell: `CD0:stdcheck --novus-network-check` returned `PASS network present` after DNS, cross-thread TCP, and UDP loopback ([screenshot](std-net-loopback.png)).
- Same executable: `CD0:stdcheck --novus-network-peer 192.168.1.3` returned `PASS network peer` after TCP SSH banner and UDP DNS response over Wi-Fi ([screenshot](std-net-peer.png)). Both commands returned to Shell without Guru.
- FS-UAE: same build passed `test-cli-fsuae.py --package=stdcheck --mode=network` with its bridge enabled, and `--mode=network-absent` with it disabled. Missing `bsdsocket.library` reports `Unsupported`.
- Miggy1200 C ping to LAN peer reported 237/237 replies after earlier Novus network run. Final ISO was ejected after testing.

The AmigaOS backend keeps listening sockets owned by one task for their lifetime. This is required by Miggy1200's pinned `bsdsocket.library`; parking a listener while a connection arrives previously caused a trap. Public `std::net` calls remain identical on Miggy1200 and FS-UAE.

This checks IPv4 loopback and one LAN peer. IPv6, other stacks and adapters, and long-running stress are not certified.

## Rust `std` runtime and filesystem

- Final `stdcheck` Hunk: 304,400 bytes, SHA-256 `4d2d30b78d9dbac1f89a62e9b16d00846dc79de89d63ce6c322fa0782eec73a2`.
- Test ISO `NovusStd28-20261126.iso`: upload and full readback matched SHA-256 `13a85aafa0343dde6256ad1cbb4c8973e83e4f72ac9c10cf66abb82b0c72e019`.
- Miggy1200 Shell: `CD0:stdcheck one "two words"` completed all eight runtime checks and returned to prompt without Guru ([screenshot](std-runtime-links.png)). Tests include global environment enumeration, cross-thread environment visibility, semicolon path-list round trips, `HOME` lookup, file copy, shared-offset `File::try_clone`, locks, terminal detection, and safe sync, exclusive-create, and rename failure behavior.
- Miggy1200 filesystem supports DOS hard links; test created link, read it, removed it, and confirmed original file survived. It reports `Unsupported` for DOS soft-link creation. FS-UAE host mount reports `Unsupported` for hard links. Both use the same Rust API and report filesystem capability honestly.
- Final FS-UAE build passed `test-cli-fsuae.py --package=stdcheck` with the same Hunk.
- Same Hunk passed `CD0:stdcheck --novus-command-check` on Miggy1200 ([screenshot](std-command-status.png)) and FS-UAE `--mode=command`: child exit code, quoted arguments, NIL: input/output, file-backed stdin, and working directory. On DOS V47, explicit stderr redirection returns `Unsupported` before launching child; `SYS_Error` requires V50. Separate inherited stderr also returns `Unsupported` on V47. Shell returned without Guru.

`std::process::Command::spawn` and `output`, environment overrides, `std::io::pipe`, durable file syncing, and `SystemRng` remain unsupported; this is not full standard-library certification.
