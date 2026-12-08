//! `sprite!`: rows of ASCII art to sprite data in chip RAM.

use proc_macro2::{Span, TokenStream};
use quote::quote;
use syn::parse::Parser;
use syn::punctuated::Punctuated;
use syn::{LitStr, Token};

/// The widest sprite the hardware shows.
const WIDTH: usize = 16;

pub(crate) fn expand(input: TokenStream) -> syn::Result<TokenStream> {
    let rows = Punctuated::<LitStr, Token![,]>::parse_terminated.parse2(input)?;
    if rows.is_empty() {
        return Err(syn::Error::new(Span::call_site(), "a sprite needs at least one row"));
    }
    let text: Vec<String> = rows.iter().map(LitStr::value).collect();
    let lines = encode(&text).map_err(|(row, message)| syn::Error::new(rows[row].span(), message))?;
    if lines.len() > i16::MAX as usize {
        return Err(syn::Error::new(Span::call_site(), "a sprite has at most 32767 rows"));
    }
    let count = lines.len() + 2;
    let lines = lines.iter().map(|[low, high]| quote!([#low, #high]));
    Ok(quote! {{
        ::amiga::chip! {
            static __AMIGA_SPRITE: [[u16; 2]; #count] = [[0, 0], #(#lines,)* [0, 0]];
        }
        ::amiga::game::Sprite::__new(&__AMIGA_SPRITE)
    }})
}

/// Encodes rows of `.` (transparent) and `1`, `2`, `3` (the sprite's
/// colours) as hardware sprite lines: the word of each pixel's low colour
/// bit, then the word of its high bit, leftmost pixel in bit 15. Rows
/// narrower than 16 pixels leave the right side transparent. On failure,
/// returns the row at fault and why.
pub(crate) fn encode(rows: &[String]) -> Result<Vec<[u16; 2]>, (usize, String)> {
    let mut width = None;
    let mut lines = Vec::with_capacity(rows.len());
    for (index, row) in rows.iter().enumerate() {
        let number = index + 1;
        let mut line = [0u16; 2];
        let mut pixels = 0;
        for (x, pixel) in row.chars().enumerate() {
            let colour = match pixel {
                '.' => 0,
                '1' => 1,
                '2' => 2,
                '3' => 3,
                other => {
                    return Err((index, format!("row {number} has `{other}`: use `.` for transparent and `1`, `2`, or `3` for the sprite's colours")));
                }
            };
            if x < WIDTH {
                line[0] |= (colour & 1) << (15 - x);
                line[1] |= (colour >> 1) << (15 - x);
            }
            pixels += 1;
        }
        if pixels == 0 {
            return Err((index, format!("row {number} is empty")));
        }
        if pixels > WIDTH {
            return Err((index, format!("row {number} is {pixels} pixels wide; a sprite is at most {WIDTH}")));
        }
        match width {
            None => width = Some(pixels),
            Some(first) if first != pixels => {
                return Err((index, format!("row {number} is {pixels} pixels wide but row 1 is {first}; every row must be the same width")));
            }
            Some(_) => {}
        }
        lines.push(line);
    }
    Ok(lines)
}

#[cfg(test)]
mod tests {
    use super::encode;

    fn rows(rows: &[&str]) -> Vec<String> {
        rows.iter().map(|row| row.to_string()).collect()
    }

    #[test]
    fn hardware_reference_spaceship() {
        // The Amiga Hardware Reference Manual's sprite colour example.
        let ship = rows(&[
            "....12233221....",
            "...1223333221...",
            "..122233332221..",
            "...1223333221...",
            "....12233221....",
        ]);
        let lines = encode(&ship).unwrap();
        assert_eq!(lines[0], [0b0000_1001_1001_0000, 0b0000_0111_1110_0000]);
        assert_eq!(lines[1], [0b0001_0011_1100_1000, 0b0000_1111_1111_0000]);
        assert_eq!(lines[2], [0b0010_0011_1100_0100, 0b0001_1111_1111_1000]);
        assert_eq!(lines[3], lines[1]);
        assert_eq!(lines[4], lines[0]);
    }

    #[test]
    fn narrow_rows_are_padded() {
        assert_eq!(encode(&rows(&["1", "3"])).unwrap(), [[0x8000, 0], [0x8000, 0x8000]]);
        assert_eq!(encode(&rows(&["...............2"])).unwrap(), [[0, 1]]);
    }

    #[test]
    fn rejects_bad_rows() {
        let error = |input: &[&str]| encode(&rows(input)).unwrap_err();
        assert_eq!(error(&["1x"]), (0, "row 1 has `x`: use `.` for transparent and `1`, `2`, or `3` for the sprite's colours".into()));
        assert_eq!(error(&["11", "4"]).0, 1);
        assert_eq!(error(&["11", ""]), (1, "row 2 is empty".into()));
        assert_eq!(error(&["11111111111111111"]), (0, "row 1 is 17 pixels wide; a sprite is at most 16".into()));
        assert_eq!(error(&["111", "11"]), (1, "row 2 is 2 pixels wide but row 1 is 3; every row must be the same width".into()));
    }
}
