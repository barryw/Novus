//! `commodities.library`: the reviewed methods of `amiga_sys::Commodities`.

use crate::Check;
use amiga_sys::types as t;

pub fn check() -> Check {
    let Ok(commodities) = amiga_sys::Commodities::open(37) else {
        println!("skipped");
        return Ok(());
    };
    println!("ndk: commodities: version {}", commodities.version());
    let blank = || t::IX { ix_Version: 0, ix_Class: 0, ix_Code: 0, ix_CodeMask: 0, ix_Qualifier: 0, ix_QualMask: 0, ix_QualSame: 0 };

    let mut ix = blank();
    ensure!(commodities.ParseIX(c"ctrl alt h", &mut ix) == Ok(()));
    // The version byte is the caller's to set. Not documented, but what the
    // library does: ParseIX leaves it alone.
    ensure!(ix.ix_Version == 0 && u32::from(ix.ix_Class) == t::IECLASS_RAWKEY);
    let wanted = (t::IEQUALIFIER_CONTROL | t::IEQUALIFIER_LALT) as u16;
    ensure!(ix.ix_Qualifier & t::IEQUALIFIER_CONTROL as u16 != 0 && ix.ix_Qualifier & !(wanted | t::IEQUALIFIER_RALT as u16) == 0);
    let code = ix.ix_Code;

    // The same key without qualifiers, and another key.
    let mut plain = blank();
    ensure!(commodities.ParseIX(c"h", &mut plain) == Ok(()));
    ensure!(plain.ix_Code == code && plain.ix_Qualifier == 0);
    ensure!(commodities.ParseIX(c"j", &mut plain) == Ok(()) && plain.ix_Code != code);

    // Descriptions that say nothing useful are answered, not followed.
    ensure!(commodities.ParseIX(c"h j", &mut ix) == Err(-1));
    let long = std::ffi::CString::new("shift ".repeat(2000)).map_err(|error| error.to_string())?;
    for description in [c"", c" ", c"\x01\x02\xff", c"rawkey", c"-upstroke -caps", c"ctrl ctrl ctrl", long.as_c_str()] {
        let _ = commodities.ParseIX(description, &mut ix);
    }
    Ok(())
}
