use super::Dos;
use amiga_sys::{self as sys, types as t};
use core::ffi::CStr;

impl Dos {
    /// Runs a Shell command with this process's standard input and output.
    /// Returns the command's return code, or a negative DOS failure code.
    pub fn run(&self, command: &CStr) -> i32 {
        let tags = [t::TagItem { ti_Tag: t::TAG_DONE, ti_Data: 0 }];
        // SAFETY: command is NUL-terminated; SystemTagList finishes before it drops.
        unsafe { sys::SystemTagList(self.base(), command.as_ptr().cast(), tags.as_ptr()) }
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
}
