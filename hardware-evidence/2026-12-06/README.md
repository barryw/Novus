# Miggy1200, 2026-12-06: Z-machine showcase

Runs of `showcase/zmachine` on hardware. Miggy1200 has a 68020 without
FPU. The Hunk and story files came from CD (ISO SHA-256
`5173bd7baa7c67c65796171d4c7b15f30d75d58063e39c551d8ac7bad97aaa4f`). The runner typed every command into a full-screen Shell opened with
`NewShell CON:0/0/-1/-1/Zmachine`.

## Second run: raw console mode

After the first run the interpreter was changed to hold the console in raw
mode for the whole session and to do its own line editing, and tidied
without change in behaviour. Rerun from a new CD (ISO SHA-256
`375d40d6ce0d3f286a02835325203dfde1794b0c62e83fafd7f7a3f7ed51aa1f`) in the same full-screen Shell.

`zmachine`: 206,564 bytes, SHA-256
`0f2adf7be8b8e3824e6c3aa53a873b4af0b8a93e4ce7df2c120a7dd5c43b861b`.

| Run | Result |
|---|---|
| `czech.z5`, input redirected | [425 tests: 406 passed, 0 failed, 19 print tests](zmachine-raw-czech.png) |
| `praxix.z5`, `all` | [All tests passed](zmachine-raw-praxix.png) |
| `zork1.z3`, typed | [Status line, save to `RAM:zork.sav`, restore](zmachine-raw-zork-save-restore.png) |
| `border.z5`, typed | [Chapter 1, clock in the status line, no stray character](zmachine-raw-borderzone.png) |
| `Echo back in shell` after quitting | [Shell echoes and runs it: the console is out of raw mode](zmachine-raw-shell-after.png) |

Every command returned to Shell without Guru. Afterwards the runner ejected
and deleted the ISO and the board settings matched the pretest snapshot.

## First run

The Hunk and story files came from the CD named at the top.

`zmachine`: 205,304 bytes, SHA-256
`8d0a49283b81764b138d8f72ad3e1afa99b95cb2dcb66688cac6544e186a5bf1`.

| Run | Result |
|---|---|
| `czech.z5`, input redirected | [425 tests: 406 passed, 0 failed, 19 print tests](zmachine-czech.png) |
| `praxix.z5`, `all` | [All tests passed](zmachine-praxix.png) |
| `zork1.z3 <zork.wlk`, `--seed 7`, 400 commands | Ran to the end and returned to Shell. Not compared with the emulator transcript: output went to the screen only. |
| `zork1.z3`, typed | [Status line, save to `RAM:zork.sav`, restore](zmachine-zork-save-restore.png) |
| `trinity.z4`, typed | [Opening and `examine watch`](zmachine-trinity.png) |
| `border.z5`, typed | [Chapter 1, clock in the status line](zmachine-borderzone.png) |

Every command returned to Shell without Guru. Afterwards the runner ejected
and deleted the ISO and the board settings matched the pretest snapshot.

Defect seen: in Border Zone a typed `1` appeared at the right edge of one line
of story text. It did not recur in the second run, which keeps the console
from echoing keys.
