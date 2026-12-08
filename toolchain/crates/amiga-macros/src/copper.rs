//! `copper!`: Copper instructions for a screen's user Copper list, checked at
//! compile time.

use proc_macro2::{Span, TokenStream};
use quote::quote;
use syn::ext::IdentExt;
use syn::parse::{ParseStream, Parser};
use syn::{Ident, LitInt, Token};

/// One checked instruction.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Op {
    Wait { line: u16, x: u16 },
    Move { register: u16, value: u16 },
}

pub(crate) fn expand(input: TokenStream) -> syn::Result<TokenStream> {
    let ops = parse.parse2(input)?;
    let ops = ops.iter().map(|op| match *op {
        Op::Wait { line, x } => quote!(::amiga::game::CopperOp::Wait { line: #line, x: #x }),
        Op::Move { register, value } => quote!(::amiga::game::CopperOp::Move { register: #register, value: #value }),
    });
    Ok(quote! {{
        const __AMIGA_COPPER: ::amiga::game::CopperList<'static> = match ::amiga::game::CopperList::new(&[#(#ops),*]) {
            ::core::option::Option::Some(list) => list,
            ::core::option::Option::None => ::core::panic!("copper! accepted a list CopperList::new rejects"),
        };
        __AMIGA_COPPER
    }})
}

fn parse(input: ParseStream<'_>) -> syn::Result<Vec<Op>> {
    let mut ops = Vec::new();
    let mut at: Option<(u16, u16)> = None;
    while !input.is_empty() {
        // Any identifier, so that lowercase `move` is an instruction too.
        let instruction = input.call(Ident::parse_any)?;
        match instruction.to_string().to_ascii_uppercase().as_str() {
            "WAIT" => {
                let line_literal: LitInt = input.parse()?;
                input.parse::<Token![,]>()?;
                let x_literal: LitInt = input.parse()?;
                let line = number(&line_literal)?;
                let x = number(&x_literal)?;
                if line > 255 {
                    return Err(syn::Error::new(line_literal.span(), format!("WAIT line {line} is out of range: lines are 0 to 255 from the top of the screen")));
                }
                if x > 222 {
                    return Err(syn::Error::new(x_literal.span(), format!("WAIT position {x} is out of range: horizontal positions are 0 to 222")));
                }
                let (line, x) = (line as u16, x as u16);
                if let Some((before_line, before_x)) = at
                    && (line, x) < (before_line, before_x)
                {
                    return Err(syn::Error::new(
                        instruction.span(),
                        format!("WAIT {line}, {x} is above the WAIT {before_line}, {before_x} before it: the beam only moves down the screen"),
                    ));
                }
                at = Some((line, x));
                ops.push(Op::Wait { line, x });
            }
            "MOVE" => {
                let name = input.call(Ident::parse_any)?;
                input.parse::<Token![,]>()?;
                let value_literal: LitInt = input.parse()?;
                let register = writable(&name)?;
                let value = number(&value_literal)?;
                if value > 0xFFFF {
                    return Err(syn::Error::new(value_literal.span(), format!("value ${value:X} does not fit a 16-bit register")));
                }
                if (0x180..=0x1BE).contains(&register) && value > 0xFFF {
                    return Err(syn::Error::new(value_literal.span(), format!("colour ${value:X} has more than 12 bits: colours are $RGB, 0x000 to 0xFFF")));
                }
                ops.push(Op::Move { register, value: value as u16 });
            }
            "END" => {
                if !input.is_empty() {
                    input.parse::<Token![;]>()?;
                }
                if !input.is_empty() {
                    return Err(input.error("nothing may follow END"));
                }
                break;
            }
            "SKIP" => {
                return Err(syn::Error::new(instruction.span(), "SKIP is not available in a user copper list: graphics.library has no CSKIP; use WAIT"));
            }
            _ => {
                return Err(syn::Error::new(instruction.span(), format!("unknown copper instruction `{instruction}`: use WAIT, MOVE, or END")));
            }
        }
        if !input.is_empty() {
            input.parse::<Token![;]>()?;
        }
    }
    if ops.len() > i16::MAX as usize - 1 {
        return Err(syn::Error::new(Span::call_site(), "a user copper list holds at most 32766 instructions"));
    }
    Ok(ops)
}

fn number(literal: &LitInt) -> syn::Result<u64> {
    literal.base10_parse::<u64>().map_err(|_| syn::Error::new(literal.span(), "expected a number from 0 to 0xFFFF"))
}

/// The offset of `name` if a user copper list may write it, or why not.
fn writable(name: &Ident) -> syn::Result<u16> {
    let text = name.to_string().to_ascii_uppercase();
    let Some(offset) = register(&text) else {
        return Err(syn::Error::new(name.span(), format!("unknown custom chip register `{name}`")));
    };
    let message = match offset {
        0x000..=0x03E => format!("the Copper can never write `{text}` (${offset:03X}): registers below $040 are protected (COPCON)"),
        0x040..=0x07E => {
            format!("`{text}` (${offset:03X}) is protected: the Copper writes $040-$07E only with COPCON's danger bit, which a user copper list never has")
        }
        _ if display_register(offset) => return Ok(offset),
        _ => format!(
            "`{text}` (${offset:03X}) belongs to the system: a user copper list may write only COLOR00-COLOR31, BPLCON0-BPLCON4, BPL1MOD, BPL2MOD, and sprite registers"
        ),
    };
    Err(syn::Error::new(name.span(), message))
}

/// Registers that change only how a screen looks.
fn display_register(offset: u16) -> bool {
    matches!(offset, 0x100..=0x10C | 0x140..=0x17E | 0x180..=0x1BE)
}

/// The offset from `$DFF000` of the custom chip register `name`, as the
/// Amiga Hardware Reference Manual (Appendix B) and the AGA additions name it.
fn register(name: &str) -> Option<u16> {
    const SINGLE: &[(&str, u16)] = &[
        ("BLTDDAT", 0x000), ("DMACONR", 0x002), ("VPOSR", 0x004), ("VHPOSR", 0x006), ("DSKDATR", 0x008),
        ("JOY0DAT", 0x00A), ("JOY1DAT", 0x00C), ("CLXDAT", 0x00E), ("ADKCONR", 0x010), ("POT0DAT", 0x012),
        ("POT1DAT", 0x014), ("POTGOR", 0x016), ("POTINP", 0x016), ("SERDATR", 0x018), ("DSKBYTR", 0x01A),
        ("INTENAR", 0x01C), ("INTREQR", 0x01E), ("DSKPTH", 0x020), ("DSKPTL", 0x022), ("DSKLEN", 0x024),
        ("DSKDAT", 0x026), ("REFPTR", 0x028), ("VPOSW", 0x02A), ("VHPOSW", 0x02C), ("COPCON", 0x02E),
        ("SERDAT", 0x030), ("SERPER", 0x032), ("POTGO", 0x034), ("JOYTEST", 0x036), ("STREQU", 0x038),
        ("STRVBL", 0x03A), ("STRHOR", 0x03C), ("STRLONG", 0x03E),
        ("BLTCON0", 0x040), ("BLTCON1", 0x042), ("BLTAFWM", 0x044), ("BLTALWM", 0x046), ("BLTCPTH", 0x048),
        ("BLTCPTL", 0x04A), ("BLTBPTH", 0x04C), ("BLTBPTL", 0x04E), ("BLTAPTH", 0x050), ("BLTAPTL", 0x052),
        ("BLTDPTH", 0x054), ("BLTDPTL", 0x056), ("BLTSIZE", 0x058), ("BLTCON0L", 0x05A), ("BLTSIZV", 0x05C),
        ("BLTSIZH", 0x05E), ("BLTCMOD", 0x060), ("BLTBMOD", 0x062), ("BLTAMOD", 0x064), ("BLTDMOD", 0x066),
        ("BLTCDAT", 0x070), ("BLTBDAT", 0x072), ("BLTADAT", 0x074), ("SPRHDAT", 0x078), ("BPLHDAT", 0x07A),
        ("DENISEID", 0x07C), ("LISAID", 0x07C), ("DSKSYNC", 0x07E),
        ("COP1LCH", 0x080), ("COP1LCL", 0x082), ("COP2LCH", 0x084), ("COP2LCL", 0x086), ("COPJMP1", 0x088),
        ("COPJMP2", 0x08A), ("COPINS", 0x08C), ("DIWSTRT", 0x08E), ("DIWSTOP", 0x090), ("DDFSTRT", 0x092),
        ("DDFSTOP", 0x094), ("DMACON", 0x096), ("CLXCON", 0x098), ("INTENA", 0x09A), ("INTREQ", 0x09C),
        ("ADKCON", 0x09E),
        ("BPLCON0", 0x100), ("BPLCON1", 0x102), ("BPLCON2", 0x104), ("BPLCON3", 0x106), ("BPL1MOD", 0x108),
        ("BPL2MOD", 0x10A), ("BPLCON4", 0x10C), ("CLXCON2", 0x10E),
        ("HTOTAL", 0x1C0), ("HSSTOP", 0x1C2), ("HBSTRT", 0x1C4), ("HBSTOP", 0x1C6), ("VTOTAL", 0x1C8),
        ("VSSTOP", 0x1CA), ("VBSTRT", 0x1CC), ("VBSTOP", 0x1CE), ("SPRHSTRT", 0x1D0), ("SPRHSTOP", 0x1D2),
        ("BPLHSTRT", 0x1D4), ("BPLHSTOP", 0x1D6), ("HHPOSW", 0x1D8), ("HHPOSR", 0x1DA), ("BEAMCON0", 0x1DC),
        ("HSSTRT", 0x1DE), ("VSSTRT", 0x1E0), ("HCENTER", 0x1E2), ("DIWHIGH", 0x1E4), ("BPLHMOD", 0x1E6),
        ("SPRHPTH", 0x1E8), ("SPRHPTL", 0x1EA), ("BPLHPTH", 0x1EC), ("BPLHPTL", 0x1EE), ("FMODE", 0x1FC),
    ];
    if let Some(&(_, offset)) = SINGLE.iter().find(|(single, _)| *single == name) {
        return Some(offset);
    }
    let numbered = |prefix: &str, digits: usize, range: core::ops::RangeInclusive<u16>| -> Option<(u16, &str)> {
        let rest = name.strip_prefix(prefix)?;
        let number_len = rest.bytes().take_while(u8::is_ascii_digit).count();
        if number_len != digits {
            return None;
        }
        let number: u16 = rest[..number_len].parse().ok()?;
        range.contains(&number).then_some((number, &rest[number_len..]))
    };
    if let Some((n, "")) = numbered("COLOR", 2, 0..=31) {
        return Some(0x180 + 2 * n);
    }
    if let Some((n, suffix)) = numbered("AUD", 1, 0..=3) {
        let field = ["LCH", "LCL", "LEN", "PER", "VOL", "DAT"].iter().position(|field| *field == suffix)? as u16;
        return Some(0x0A0 + 0x10 * n + 2 * field);
    }
    if let Some((n, suffix)) = numbered("BPL", 1, 1..=8) {
        return match suffix {
            "PTH" => Some(0x0E0 + 4 * (n - 1)),
            "PTL" => Some(0x0E2 + 4 * (n - 1)),
            "DAT" => Some(0x110 + 2 * (n - 1)),
            _ => None,
        };
    }
    if let Some((n, suffix)) = numbered("SPR", 1, 0..=7) {
        return match suffix {
            "PTH" => Some(0x120 + 4 * n),
            "PTL" => Some(0x122 + 4 * n),
            "POS" => Some(0x140 + 8 * n),
            "CTL" => Some(0x142 + 8 * n),
            "DATA" => Some(0x144 + 8 * n),
            "DATB" => Some(0x146 + 8 * n),
            _ => None,
        };
    }
    None
}

#[cfg(test)]
mod tests {
    use super::{Op, parse, register};
    use quote::quote;
    use syn::parse::Parser;

    fn error(input: proc_macro2::TokenStream) -> String {
        parse.parse2(input).unwrap_err().to_string()
    }

    #[test]
    fn register_offsets() {
        // Appendix B of the Amiga Hardware Reference Manual.
        assert_eq!(register("COLOR00"), Some(0x180));
        assert_eq!(register("COLOR31"), Some(0x1BE));
        assert_eq!(register("COLOR32"), None);
        assert_eq!(register("COLOR1"), None);
        assert_eq!(register("BPL1PTH"), Some(0x0E0));
        assert_eq!(register("BPL6PTL"), Some(0x0F6));
        assert_eq!(register("BPL1DAT"), Some(0x110));
        assert_eq!(register("SPR0PTH"), Some(0x120));
        assert_eq!(register("SPR7PTL"), Some(0x13E));
        assert_eq!(register("SPR0POS"), Some(0x140));
        assert_eq!(register("SPR7DATB"), Some(0x17E));
        assert_eq!(register("AUD0LCH"), Some(0x0A0));
        assert_eq!(register("AUD3PER"), Some(0x0D6));
        assert_eq!(register("BLTCON0"), Some(0x040));
        assert_eq!(register("COPCON"), Some(0x02E));
        assert_eq!(register("DMACON"), Some(0x096));
        assert_eq!(register("FMODE"), Some(0x1FC));
        assert_eq!(register("SPR8POS"), None);
    }

    #[test]
    fn accepts_a_gradient() {
        let ops = parse.parse2(quote! {
            WAIT 0, 0; MOVE COLOR00, 0x000;
            wait 128, 0; move color00, 0x00F;
            WAIT 128, 100; MOVE BPLCON3, 0x0C00; MOVE SPR2POS, 0xFFFF;
            END;
        }).unwrap();
        assert_eq!(ops, [
            Op::Wait { line: 0, x: 0 },
            Op::Move { register: 0x180, value: 0 },
            Op::Wait { line: 128, x: 0 },
            Op::Move { register: 0x180, value: 0xF },
            Op::Wait { line: 128, x: 100 },
            Op::Move { register: 0x106, value: 0x0C00 },
            Op::Move { register: 0x150, value: 0xFFFF },
        ]);
        assert_eq!(parse.parse2(quote!(MOVE COLOR01, 1)).unwrap(), [Op::Move { register: 0x182, value: 1 }]);
        assert!(parse.parse2(quote!()).unwrap().is_empty());
    }

    #[test]
    fn rejects_what_the_copper_or_system_forbids() {
        assert!(error(quote!(MOVE COLOUR00, 0)).contains("unknown custom chip register `COLOUR00`"));
        assert!(error(quote!(MOVE COPCON, 2)).contains("registers below $040 are protected (COPCON)"));
        assert!(error(quote!(MOVE BLTCON0, 0)).contains("is protected: the Copper writes $040-$07E only with COPCON's danger bit"));
        assert!(error(quote!(MOVE DMACON, 0x8020)).contains("`DMACON` ($096) belongs to the system"));
        assert!(error(quote!(MOVE COP1LCH, 0)).contains("belongs to the system"));
        assert!(error(quote!(MOVE COLOR00, 0x10000)).contains("value $10000 does not fit a 16-bit register"));
        assert!(error(quote!(MOVE COLOR00, 0x1000)).contains("colour $1000 has more than 12 bits"));
        assert!(error(quote!(WAIT 256, 0)).contains("WAIT line 256 is out of range"));
        assert!(error(quote!(WAIT 0, 223)).contains("WAIT position 223 is out of range"));
        assert!(error(quote!(WAIT 20, 0; WAIT 10, 0)).contains("WAIT 10, 0 is above the WAIT 20, 0 before it"));
        assert!(error(quote!(WAIT 20, 8; WAIT 20, 4)).contains("is above"));
        assert!(error(quote!(SKIP 10, 0)).contains("SKIP is not available in a user copper list"));
        assert!(error(quote!(END; MOVE COLOR00, 0)).contains("nothing may follow END"));
        assert!(error(quote!(JUMP 0)).contains("unknown copper instruction `JUMP`"));
        assert!(error(quote!(MOVE COLOR00 0)).contains("expected `,`"));
    }
}
