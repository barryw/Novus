# ARexx host ports

Mark an `impl` block with `#[arexx_host(port = "NAME")]` from
`amiga::arexx::prelude`. Each method becomes the command of its name in
capitals; its arguments make the command's ReadArgs template:

| Argument type | Template item |
| --- | --- |
| `&str`, `String` | `NAME/A` |
| `Option<&str>`, `Option<String>` | `NAME` |
| `i32` | `NAME/A/N` |
| `Option<i32>` | `NAME/N` |
| `bool` | `NAME/S` |
| `Vec<String>`, `&[String]` | `NAME/M` |

`#[arexx(name = "...", template = "...")]` on a method renames the command
or writes its template, such as `TEXT/A/F` for the rest of the line; the
template must fit the arguments. A method returns `()`, a string, an
integer, `bool`, an `Option` of these, or a `Result` of these with
[`RexxError`]. `Ok` is `RC` 0 with the value as `RESULT`; `Err` sets `RC`
and `RC2`.

```rust,ignore
use amiga::arexx::prelude::*;

#[derive(Default)]
struct Counter { value: i32, quit: bool }

#[arexx_host(port = "COUNTER")]
impl Counter {
    fn add(&mut self, amount: i32) -> i32 { self.value += amount; self.value }
    fn quit(&mut self) { self.quit = true; }
}

fn main() -> Result<(), amiga::arexx::HostError> {
    let rexx = Rexx::open()?;
    let host = rexx.host::<Counter>()?;
    let mut counter = Counter::default();
    host.run(&mut counter, |counter| counter.quit);
    Ok(())
}
```

[`Rexx::host`] makes the public port `NAME`, or `NAME.1`, `NAME.2`, and so
on when another program has that name; [`Host::name`] says which.
[`Host::run`] serves commands until a condition holds or Ctrl-C. A program
with windows waits on [`Host::signal_mask`] with its other signals and
calls [`Host::dispatch`] when it arrives.

Commands match without regard to case. An unknown command answers `RC` 10,
`RC2` 209 (`ERROR_ACTION_NOT_KNOWN`); arguments that do not fit the template
answer `RC` 10 with the DOS error ReadArgs would give as `RC2`, such as 116
for a missing required argument. With ARexx V45 or later the host also sets
the script's `RC2` variable. Dropping the host removes the port and
answers every command still queued with `RC` 20. The end of the program does
the same however it ends, and a command being served when it panics or calls
`std::process::exit` is answered with `RC` 20 as well, so no script is left
waiting.
