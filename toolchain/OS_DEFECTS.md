# AmigaOS defects found while building `amiga-sys`

Defects in AmigaOS libraries, and places where they contradict their own
Autodocs, found while writing the L1 SDK's safe methods and their runtime
checks (`stdcheck --novus-check ndk`). `amiga-sys` shields Rust programs from
each one where it can, so a program written against the safe methods does not
need to know about them. The raw vectors stay as the OS has them.

"Observed" means seen under FS-UAE with the named ROM and libraries, by a
check that is part of `stdcheck`. Nothing here has been confirmed on real
hardware yet unless stated.

## Present in AmigaOS 3.2 (candidates for a report to Hyperion)

| Library | Defect | Evidence | Shield in `amiga-sys` |
| --- | --- | --- | --- |
| asl.library 47.11 | A screen mode requester that returns at once because its filters leave no mode, with `ASLSM_DoOverscanType` TRUE, loses 32 bytes per call. None of 18 other tags does. | Observed: 4,480 bytes over 140 requests, through the raw vector with no guard (`ndk/asl.rs` measures the raw loss). | None. The loss is measured and the safe method is checked to add nothing to it. |
| dos.library 47 | `EndNotify` after a failed `StartNotify` crashes (privilege violation) when `nr_Handler` is NULL (`NIL:`, an unknown device). The Autodoc says `EndNotify` is safe after a failure. | Observed on Kickstart 3.2. | `dos::Notify` calls `EndNotify` only when `nr_Handler` is set, and `StartNotify` on a device that is not a filing system is refused before any packet is sent. |
| dos.library 47 | `AssignLock` and the other assign calls with a name longer than 30 bytes fail with error 210 and lose 16 bytes each time. | Observed on Kickstart 3.2. | Assign names of 1 to 30 bytes without a colon only; longer ones are refused before the call. |
| commodities.library 45 | `ParseIX` returns 0 (success) with `ix_Code` 0 for a description that names no key: `"alt ,"`, `"alt"`, `","`, `" "`, `"rawkey"`, `"ctrl alt"`. A filter made from it has no error and matches the key left of `1`. An empty description returns -2, which the Autodoc does not list. | Observed on the 3.2 disk library. | `commodities::Library::ParseIX` returns `IxError::NoKey` for these and `IxError::Empty` for an empty string. |
| dos.library Autodoc | The example in `LockDosList`'s Autodoc, `while (dl = FindDosEntry(dl,name,LDF_VOLUMES))`, never ends once it finds an entry: `FindDosEntry` starts its search with the entry it is given, as its own Autodoc says, and returns that entry again each time. A documentation fault; the two Autodocs disagree. | Observed by the `ndk/dos.rs` check on Kickstart 2.04, 3.0, 3.1 and 3.2: from the volume `Ram Disk`, with that name, the vector returns the same volume. | `dos::Library::FindDosEntry` goes on to the entry after the one it is given. |
| intuition.library 47 | `DoubleClick` returns with D2 changed, a register the calling convention keeps: given 1001 there, it returns -1 (D3 is kept). A caller that holds a value in D2 across the call, as a compiler may, loses it. | Observed by the `ndk/intuition.rs` check on Kickstart 3.2 (intuition 47) under FS-UAE, and on the Miggy1200 (AmigaOS 3.2.3): zmachine kept a click's time in D2 across the call, so a double click that followed a single click was never recognised. Not in older releases: the same check on Kickstart 3.1 (intuition 40), 3.0 (39) and 2.04 (37) under FS-UAE gets 1001 back. | Every generated vector treats its argument registers as changed by the call (`ndkgen`), so no value is held in one across a call to the OS. |
| graphics.library 47 | `FindColor` with `MaxPen` -1 on a colour map without palette sharing, which its Autodoc says searches every colour of the map, reads one entry past the end and can answer with it: pen 32 of a map of 32. | Observed by the `ndk/graphics.rs` check on Kickstart 3.2 under FS-UAE: black on a 32-entry map gave pen 32 when the memory after the table matched; with other memory there it gave a pen inside the map. | `graphics::Library::FindColor` passes the map's last entry instead of -1 when the map has no `PalExtra`. |
| mathtrans.library 47 | `SPSincos` takes the address for the cosine from A0, not from D1 as its Autodoc and the FD file say. Given the address in D1 only, it returns the sine and writes no cosine. | Observed by the `ndk/mathtrans.rs` check on Kickstart 3.2 under FS-UAE and on the Miggy1200: the cosine of 2 stays 0 with the address in D1, and is -0.41614684 with it in A0. | `mathtrans::Library::SPSincos` passes the address in both registers. |
| rexxsyslib.library 47 | `IsRexxMsg` is true only when `ln_Name` points at `"REXX"`, which only the interpreter sets. A message made with `CreateRexxMsg` and sent by a program answers false although it is a valid command. A documentation gap rather than a fault. | Observed on the 3.2 disk library. | `rexxsyslib::Port` tells commands from replies by message size and type, not by `IsRexxMsg`. |

## Only in older releases

| Release | Defect | Evidence | Shield |
| --- | --- | --- | --- |
| Kickstart 3.1 A1200 ROM (exec 40.10), mathieeesingbas.library 40.4 (16.3.93) | On a machine without FPU (`AFF_68881` clear) the library uses a second function table in which `IEEESPMul` and `IEEESPDiv` point into the table itself. A call runs `ORI.B #$5E,(A4)+`, writing a byte wherever A4 points, then stops at the line-F word `$FE5E`: "unimplemented line-F instruction". | Observed: crash in `ndk/mathieeesingbas.rs` at `IEEESPMul(1.5, -4.0)`, PC `$00FC1B96`. The table was then read from the ROM image: entries `$FC1B92` and `$FC1B94`, inside the table at `$FC1B78`. The FPU table at `$FC1B9C` is correct. The 3.1 A3000 ROM has only the FPU table. | `mathieeesingbas::Library::IEEESPMul` and `IEEESPDiv` compute the result in the program on 40.4 without FPU. Rust's own `f32` arithmetic does not use the library. |
| Kickstart 3.0 (dos.library 39) | `ExAllEnd` while scanning `RAM:` returns with D2 changed to 1035 (`ACTION_EXAMINE_ALL_END`), and about 2 MB of chip memory disappears from the free list; later allocations fail. | Observed on Kickstart 3.0. | `dos::ExAllControl` calls `ExAllEnd` only from V47; on V37 and V39 an abandoned scan is read to its end. |
| dos.library 40 to 46 (3.1 to 3.9) | The `ExAll` Autodoc reports that the V40 filing system can crash on a disk error during `ExAll`, mended only by a SetPatch a program cannot detect. | From the Autodoc; not reproduced. | `ExAllControl::new` refuses these versions with `ERROR_ACTION_NOT_KNOWN`; programs read the directory with `Examine`/`ExNext`. |
| Kickstart 3.0 (graphics.library 39) | `LoadRGB4` with a count of 0 changes colours it was not given: after it, colour 0 of the ViewPort no longer reads back as set, and the program does not finish. | Observed: `ndk/graphics.rs` (`screen_colours`) on Kickstart 3.0; 2.04, 3.1 and 3.2 leave the colours alone. | `graphics::Library::LoadRGB4` makes no call for an empty slice. |
| graphics.library 37 | `TextFit` counts too few characters (Autodoc BUGS). | Observed on Kickstart 2.04: 2 characters where 3.0 and 3.2 fit 3. | Passed through and documented on the method. |
| iffparse.library before 39 | Clipboard support broken (Autodoc BUGS). | From the Autodoc. | `OpenClipboard` returns `None` before V39. |

## Races with the running system

| Where | Hazard | Evidence | Shield |
| --- | --- | --- | --- |
| icon.library and Workbench | A write or delete of an icon right after another write of it fails with `ERROR_OBJECT_IN_USE` (202): the program watching the drawer opens the `.info` file a moment after each write. A program that saves its settings twice, or reads, changes and writes its icon at once, gets the error. Not a fault of one library, but every icon writer meets it. | Observed on the Miggy1200 (icon.library 51, Workbench and MiggyDesktop running): a write immediately after the previous one failed with 202, the same write 3 s later succeeded. Not seen under FS-UAE, where no Workbench runs. | `icon::Library::PutDiskObject` and `DeleteDiskObject` try again for up to two seconds while the error is 202. `ndk/icon.rs` holds the file from another process for 0.4 s and checks that the write goes through, and that a longer hold still returns 202. |

## Adding to this list

A defect goes here when a check in `stdcheck` shows it (or the Autodoc admits
it), with the release, what was observed, and what `amiga-sys` does about it.
The check stays in `stdcheck` so a fixed release shows up as a changed result.
