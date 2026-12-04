use crate::fs::File;
use crate::io::{Stderr, StderrLock, Stdin, StdinLock, Stdout, StdoutLock};
use crate::sys::AsInner;
use crate::sys::pal::syscall as sys;
use crate::sys::stdio;

pub trait TerminalHandle {
    fn terminal_handle(&self) -> u32;
}

impl TerminalHandle for File {
    fn terminal_handle(&self) -> u32 { self.as_inner().raw_handle() }
}

impl TerminalHandle for Stdin {
    fn terminal_handle(&self) -> u32 { stdio::input_handle() }
}

impl TerminalHandle for StdinLock<'_> {
    fn terminal_handle(&self) -> u32 { stdio::input_handle() }
}

impl TerminalHandle for Stdout {
    fn terminal_handle(&self) -> u32 { stdio::output_handle() }
}

impl TerminalHandle for StdoutLock<'_> {
    fn terminal_handle(&self) -> u32 { stdio::output_handle() }
}

impl TerminalHandle for Stderr {
    fn terminal_handle(&self) -> u32 { stdio::error_handle() }
}

impl TerminalHandle for StderrLock<'_> {
    fn terminal_handle(&self) -> u32 { stdio::error_handle() }
}

pub fn is_terminal(handle: &impl TerminalHandle) -> bool {
    if !crate::sys::thread::is_dos_process() {
        return false;
    }
    let handle = handle.terminal_handle();
    handle != 0 && unsafe { sys::is_interactive(handle) != 0 }
}
