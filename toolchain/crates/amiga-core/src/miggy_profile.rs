//! Checked access to Miggy1200.card private drawing diagnostics.

/// Number of words returned by private drawing diagnostics.
pub const WORDS: usize = 32;
const MAGIC: u32 = 0x4252_5931;
const ABI1: u32 = 0x0001_0080;
const ABI2: u32 = 0x0002_0080;

fn expected_abi(version: u16, revision: u16) -> Option<u32> {
    match (version, revision) {
        (2, 102) => Some(ABI1),
        (2, 105 | 107 | 109) => Some(ABI2),
        _ => None,
    }
}

fn normalize(words: &mut [u32; WORDS]) {
    if words[1] == ABI2 {
        words[6] = words[6].wrapping_sub(words[13]);
        words[11] = words[11].wrapping_sub(words[14]);
    }
}

/// Why private drawing diagnostics could not be opened or read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    /// Miggy1200.card could not be opened.
    Unavailable,
    /// Card revision does not promise private diagnostics.
    UnsupportedRevision,
    /// Library has no complete private vector at -42.
    MissingVector,
    /// Vector returned an invalid or unexpected state block.
    InvalidState,
}

/// A copied drawing diagnostic block.
pub struct Snapshot {
    /// Thirty-two words in Miggy1200.card diagnostic order.
    pub words: [u32; WORDS],
}

// P96 BoardInfo.ChipData starts at offset 1418, on a word boundary.
#[cfg(any(test, target_arch = "m68k"))]
#[repr(C, packed(2))]
struct CardWord(u32);

/// Open card handle that keeps private diagnostic state live.
#[cfg(target_arch = "m68k")]
pub struct Profile {
    library: crate::Library,
    state: core::ptr::NonNull<CardWord>,
    abi: u32,
}

#[cfg(target_arch = "m68k")]
impl Profile {
    /// Opens a supported Miggy1200.card and validates its private state.
    pub fn open() -> Result<Self, Error> {
        use amiga_sys as sys;

        let library = crate::Library::open(c"Miggy1200.card", 2).ok_or(Error::Unavailable)?;
        let (version, revision) = library.version_revision();
        let abi = expected_abi(version, revision).ok_or(Error::UnsupportedRevision)?;
        let base = library.raw();
        if !library.has_vector(-42) {
            return Err(Error::MissingVector);
        }
        // SAFETY: revision and negative span promise this private -42 vector.
        let address = unsafe { sys::vector::call::<-42>(base, [0; 14]) };
        if (address as usize) > usize::MAX - (WORDS * 4 - 1) {
            return Err(Error::InvalidState);
        }
        let state = core::ptr::NonNull::new(address as usize as *mut CardWord)
            .filter(|pointer| pointer.as_ptr().is_aligned())
            .ok_or(Error::InvalidState)?;
        // Validate every word before dereference, including a block at RAM end.
        for index in 0..WORDS {
            let word = state.as_ptr().wrapping_add(index).cast::<u8>();
            if !crate::is_ram(word) || !crate::is_ram(word.wrapping_add(3)) {
                return Err(Error::InvalidState);
            }
        }
        // SAFETY: all state words are mapped RAM while the library stays open.
        if unsafe { state.as_ptr().read_volatile().0 } != MAGIC
            || unsafe { state.as_ptr().wrapping_add(1).read_volatile().0 } != abi
        {
            return Err(Error::InvalidState);
        }
        Ok(Self { library, state, abi })
    }

    /// Copies all counters under Forbid and applies ABI 2 compatibility correction.
    pub fn snapshot(&self) -> Result<Snapshot, Error> {
        let exec = amiga_sys::Exec::open(0).map_err(|_| Error::InvalidState)?;
        let mut words = [0u32; WORDS];
        {
            let _held = exec.Forbid();
            for (index, word) in words.iter_mut().enumerate() {
                // SAFETY: open handle holds this validated state block live.
                *word = unsafe { self.state.as_ptr().wrapping_add(index).read_volatile().0 };
            }
        }
        if words[0] != MAGIC || words[1] != self.abi {
            return Err(Error::InvalidState);
        }
        normalize(&mut words);
        Ok(Snapshot { words })
    }

    /// Returns pinned library version and revision.
    pub fn version_revision(&self) -> (u16, u16) {
        self.library.version_revision()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn board_info_counters_fit_at_word_offset() {
        #[repr(C, align(4))]
        struct Board([u8; 1418], [CardWord; WORDS]);
        assert_eq!(core::mem::offset_of!(Board, 1), 1418);
        assert_eq!(core::mem::size_of::<[CardWord; WORDS]>(), 128);
    }

    #[test]
    fn private_revision_allowlist_matches_c() {
        assert_eq!(expected_abi(2, 102), Some(ABI1));
        for revision in [105, 107, 109] {
            assert_eq!(expected_abi(2, revision), Some(ABI2));
        }
        assert_eq!(expected_abi(2, 110), None);
        assert_eq!(expected_abi(3, 109), None);
    }

    #[test]
    fn abi2_counter_correction_wraps_like_ulong() {
        let mut words = [0u32; WORDS];
        words[1] = ABI2;
        words[6] = 4;
        words[11] = 2;
        words[13] = 5;
        words[14] = 3;
        normalize(&mut words);
        assert_eq!(words[6], u32::MAX);
        assert_eq!(words[11], u32::MAX);
        words[1] = ABI1;
        normalize(&mut words);
        assert_eq!(words[6], u32::MAX);
    }
}
