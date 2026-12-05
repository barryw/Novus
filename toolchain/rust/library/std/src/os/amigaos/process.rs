//! Process lifetime hooks.

/// Registers `callback` to run when the program ends.
///
/// Callbacks also run after a panic or CPU exception, when destructors do not.
/// They run in reverse registration order, before tracked memory is released.
/// Returns `false` if the callback table is full.
pub fn at_exit(callback: fn()) -> bool {
    crate::sys::add_exit_callback(callback)
}

/// Chooses whether Ctrl-C ends the program, and returns the previous choice.
///
/// AmigaOS cannot interrupt a program: Ctrl-C only sets `SIGBREAKF_CTRL_C` on
/// the main thread. By default `std` looks for that signal on the main thread
/// when it sleeps, waits for a thread, child, or lock, and after each DOS read
/// or write. It then prints `***Break` and exits with code 5 as
/// [`std::process::exit`](crate::process::exit) would: destructors do not run,
/// [`at_exit`] callbacks do.
///
/// A loop that never reaches one of those points is not interrupted. Pass
/// `false` in a program that waits for `SIGBREAKF_CTRL_C` itself.
pub fn set_break_exit(enabled: bool) -> bool {
    crate::sys::thread::set_break_exit(enabled)
}
