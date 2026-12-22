use super::Dos;
use amiga_sys::{self as sys, types as t};
use core::ffi::CStr;

impl Dos {
    /// Starts a static command from this executable's directory. The new
    /// Shell inherits a duplicate of the temporary current-directory lock;
    /// `PROGDIR:` does not resolve in an asynchronous Shell.
    pub fn start_silent_from_program_dir(&self, command: &'static CStr, stack_size: u32) -> bool {
        let base = self.base();
        // SAFETY: GetProgramDir lends its lock; CurrentDir returns the old
        // lock without unlocking either. The guard restores it on every exit.
        unsafe {
            let dir = sys::GetProgramDir(base);
            if dir.is_null() { return false; }
            let old = sys::CurrentDir(base, dir);
            struct Restore { base: amiga_sys::dos::Base, old: t::BPTR }
            impl Drop for Restore {
                fn drop(&mut self) {
                    // SAFETY: old was this process's current directory lock.
                    unsafe { sys::CurrentDir(self.base, self.old); }
                }
            }
            let _restore = Restore { base, old };
            self.start_silent(command, stack_size)
        }
    }

    /// Starts a Shell command asynchronously with both streams on `NIL:`.
    /// Requires DOS V47, whose failed `SystemTagList` leaves both handles
    /// owned by the caller. A successful call transfers them to the child.
    pub fn start_silent(&self, command: &'static CStr, stack_size: u32) -> bool {
        let base = self.base();
        // SAFETY: base is an open dos.library; V47 fixes failed async handle ownership.
        if unsafe { (*base).dl_lib.lib_Version } < 47 { return false; }
        // SAFETY: static command outlives child; on success the child closes
        // both distinct NIL: streams, on failure this caller closes them.
        unsafe {
            let input = sys::Open(base, c"NIL:".as_ptr().cast(), t::MODE_OLDFILE as i32);
            if input.is_null() { return false; }
            let output = sys::Open(base, c"NIL:".as_ptr().cast(), t::MODE_NEWFILE as i32);
            if output.is_null() {
                sys::Close(base, input);
                return false;
            }
            let tags = [
                t::TagItem { ti_Tag: t::SYS_Input, ti_Data: input.0 as u32 },
                t::TagItem { ti_Tag: t::SYS_Output, ti_Data: output.0 as u32 },
                t::TagItem { ti_Tag: t::SYS_Asynch, ti_Data: 1 },
                t::TagItem { ti_Tag: t::NP_StackSize, ti_Data: stack_size },
                t::TagItem { ti_Tag: t::TAG_DONE, ti_Data: 0 },
            ];
            if sys::SystemTagList(base, command.as_ptr().cast(), tags.as_ptr()) >= 0 {
                true
            } else {
                sys::Close(base, input);
                sys::Close(base, output);
                false
            }
        }
    }

    /// Runs a Shell command with this process's standard input and output.
    /// Returns the command's return code, or a negative DOS failure code.
    pub fn run(&self, command: &CStr) -> i32 {
        let tags = [t::TagItem { ti_Tag: t::TAG_DONE, ti_Data: 0 }];
        // SAFETY: command is NUL-terminated; SystemTagList finishes before it drops.
        unsafe { sys::SystemTagList(self.base(), command.as_ptr().cast(), tags.as_ptr()) }
    }

    /// Runs quoted arguments with inherited console streams and a chosen
    /// child stack size. Returns `None` for invalid arguments or allocation
    /// failure; a negative result is a DOS launch failure.
    #[cfg(feature = "alloc")]
    pub fn run_argv(&self, parts: &[&CStr], stack_size: u32) -> Option<i32> {
        let command = crate::args::quote_shell_argv(parts)?;
        let command = CStr::from_bytes_with_nul(&command).ok()?;
        let base = self.base();
        let tags = [
            t::TagItem {
                ti_Tag: t::SYS_Input,
                ti_Data: unsafe { sys::Input(base) }.0 as u32,
            },
            t::TagItem {
                ti_Tag: t::SYS_Output,
                ti_Data: unsafe { sys::Output(base) }.0 as u32,
            },
            t::TagItem {
                ti_Tag: t::NP_StackSize,
                ti_Data: stack_size,
            },
            t::TagItem {
                ti_Tag: t::TAG_DONE,
                ti_Data: 0,
            },
        ];
        // SAFETY: command and inherited streams remain live until this
        // synchronous SystemTagList returns.
        Some(unsafe { sys::SystemTagList(base, command.as_ptr().cast(), tags.as_ptr()) })
    }

    /// Runs a Shell command with both streams connected to `NIL:`.
    ///
    /// Returns `None` if either stream cannot be opened. A nonzero result is
    /// the command's return code. This call waits for the command to finish;
    /// run it outside a GUI event loop when the command may take time.
    pub fn run_silent(&self, command: &CStr, stack_size: u32) -> Option<i32> {
        let base = self.base();
        // SAFETY: DOS owns both handles; SystemTagList returns before they close.
        unsafe {
            let input = sys::Open(base, c"NIL:".as_ptr().cast(), t::MODE_OLDFILE as i32);
            if input.is_null() { return None; }
            let output = sys::Open(base, c"NIL:".as_ptr().cast(), t::MODE_NEWFILE as i32);
            if output.is_null() {
                sys::Close(base, input);
                return None;
            }
            let tags = [
                t::TagItem { ti_Tag: t::SYS_Input, ti_Data: input.0 as u32 },
                t::TagItem { ti_Tag: t::SYS_Output, ti_Data: output.0 as u32 },
                t::TagItem { ti_Tag: t::SYS_UserShell, ti_Data: 0 },
                t::TagItem { ti_Tag: t::NP_StackSize, ti_Data: stack_size },
                t::TagItem { ti_Tag: t::TAG_DONE, ti_Data: 0 },
            ];
            let result = sys::SystemTagList(base, command.as_ptr().cast(), tags.as_ptr());
            sys::Close(base, input);
            sys::Close(base, output);
            Some(result)
        }
    }

    /// Runs a program with quoted arguments and both streams on `NIL:`.
    /// Rejects empty arguments, line controls, `$`, and backticks to prevent
    /// Shell expansion; returns `None` on invalid input or allocation failure.
    pub fn run_silent_argv(&self, parts: &[&CStr], stack_size: u32) -> Option<i32> {
        let command = crate::args::quote_shell_argv(parts)?;
        self.run_silent(CStr::from_bytes_with_nul(&command).ok()?, stack_size)
    }
}
