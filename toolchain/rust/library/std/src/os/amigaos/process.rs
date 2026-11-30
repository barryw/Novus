//! Process lifetime hooks.

/// Registers `callback` to run when the program ends.
///
/// Callbacks also run after a panic or CPU exception, when destructors do not.
/// They run in reverse registration order, before tracked memory is released.
/// Returns `false` if the callback table is full.
pub fn at_exit(callback: fn()) -> bool {
    crate::sys::add_exit_callback(callback)
}
