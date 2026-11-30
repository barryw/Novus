extern crate alloc;

use alloc::{string::String, vec::Vec};

/// Splits AmigaDOS Shell arguments, including quoted names and `*` escapes.
pub fn parse_command_line(line: &[u8]) -> Vec<String> {
    let mut args = Vec::new();
    let mut pos = 0;
    while pos < line.len() {
        if matches!(line[pos], b' ' | b'\t' | b'\n' | b'\r' | 0) {
            pos += 1;
            continue;
        }
        let quoted = line[pos] == b'"';
        if quoted {
            pos += 1;
        }
        let mut arg = String::new();
        while pos < line.len() {
            let byte = line[pos];
            if (quoted && byte == b'"')
                || (!quoted && matches!(byte, b' ' | b'\t' | b'\n' | b'\r' | 0))
            {
                break;
            }
            pos += 1;
            let byte = if quoted && byte == b'*' && pos < line.len() {
                let escaped = line[pos];
                pos += 1;
                match escaped {
                    b'n' | b'N' => b'\n',
                    b'e' | b'E' => 0x1b,
                    other => other,
                }
            } else {
                byte
            };
            arg.push(char::from(byte));
        }
        if quoted && pos < line.len() && line[pos] == b'"' {
            pos += 1;
        }
        args.push(arg);
    }
    args
}

#[cfg(test)]
mod tests {
    use super::parse_command_line;

    #[test]
    fn amiga_quoting_and_latin1() {
        assert_eq!(
            parse_command_line(b"show uaehf.device 1"),
            ["show", "uaehf.device", "1"]
        );
        assert_eq!(
            parse_command_line(b"fsadd \"RAM:my*\"fs* n\xE9\" PFS3"),
            ["fsadd", "RAM:my\"fs n\u{e9}", "PFS3"]
        );
        assert_eq!(parse_command_line(b" \t\"\"  "), [""]);
    }
}
