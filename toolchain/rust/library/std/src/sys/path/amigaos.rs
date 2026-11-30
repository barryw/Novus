use crate::ffi::OsStr;
use crate::path::{Path, PathBuf, Prefix};
use crate::{env, io};

path_separator_bytes!(b'/');

#[inline]
pub const fn is_verbatim_sep(b: u8) -> bool {
    is_sep_byte(b)
}

#[inline]
pub fn parse_prefix(path: &OsStr) -> Option<Prefix<'_>> {
    let bytes = path.as_encoded_bytes();
    let end = bytes.iter().position(|&byte| byte == b':' || byte == b'/')?;
    if bytes[end] != b':' {
        return None;
    }
    Some(Prefix::AmigaVolume(unsafe {
        OsStr::from_encoded_bytes_unchecked(&bytes[..end])
    }))
}

pub const HAS_PREFIXES: bool = true;

pub(crate) fn absolute(path: &Path) -> io::Result<PathBuf> {
    let mut result = if path.is_absolute() { PathBuf::new() } else { env::current_dir()? };
    if path.has_root() && path.prefix().is_none() {
        let parents = path.as_os_str().as_encoded_bytes().iter().take_while(|&&byte| byte == b'/').count();
        for _ in 0..parents {
            result.pop();
        }
        result.extend(path.components().skip(1));
    } else {
        result.extend(path.components());
    }
    Ok(result)
}

pub(crate) fn is_absolute(path: &Path) -> bool {
    path.has_root() && path.prefix().is_some()
}
