fn strip_underscores(text: &str) -> std::borrow::Cow<'_, str> {
    if text.as_bytes().contains(&b'_') {
        std::borrow::Cow::Owned(text.chars().filter(|&c| c != '_').collect())
    } else {
        std::borrow::Cow::Borrowed(text)
    }
}

pub fn decode_integer(text: &str) -> Option<u64> {
    let cleaned = strip_underscores(text);
    cleaned.parse::<u64>().ok()
}

pub fn decode_binary(text: &str) -> Option<u64> {
    if text.len() <= 2 {
        return None;
    }
    let cleaned = strip_underscores(&text[2..]);
    if cleaned.is_empty() {
        return None;
    }
    u64::from_str_radix(&cleaned, 2).ok()
}

pub fn decode_octal(text: &str) -> Option<u64> {
    if text.len() <= 2 {
        return None;
    }
    let cleaned = strip_underscores(&text[2..]);
    if cleaned.is_empty() {
        return None;
    }
    u64::from_str_radix(&cleaned, 8).ok()
}

pub fn decode_hexadecimal(text: &str) -> Option<u64> {
    if text.len() <= 2 {
        return None;
    }
    let cleaned = strip_underscores(&text[2..]);
    if cleaned.is_empty() {
        return None;
    }
    u64::from_str_radix(&cleaned, 16).ok()
}

pub fn decode_decimal(text: &str) -> Option<f64> {
    let cleaned = strip_underscores(text);
    // `1e400` would parse as infinity: an overflow.
    cleaned.parse::<f64>().ok().filter(|v| v.is_finite())
}

pub fn decode_character(text: &str) -> Option<u32> {
    if text.len() < 3 {
        return None;
    }
    let inner = &text[1..text.len() - 1];
    let bytes = inner.as_bytes();
    if bytes.first() == Some(&b'\\') {
        let mut idx = 1;
        return decode_escape(inner, &mut idx);
    }
    let mut chars = inner.chars();
    let ch = chars.next()?;
    if chars.next().is_some() {
        return None;
    }
    Some(ch as u32)
}

pub fn decode_string(text: &str) -> Option<String> {
    if text.len() < 2 {
        return None;
    }
    let inner = &text[1..text.len() - 1];
    let bytes = inner.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;

    while i < bytes.len() {
        if bytes[i] == b'\\' {
            i += 1;
            let cp = decode_escape(inner, &mut i)?;
            let ch = char::from_u32(cp)?;
            let mut utf8_buf = [0u8; 4];
            let encoded = ch.encode_utf8(&mut utf8_buf);
            out.extend_from_slice(encoded.as_bytes());
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }

    String::from_utf8(out).ok()
}

fn decode_escape(inner: &str, idx: &mut usize) -> Option<u32> {
    let bytes = inner.as_bytes();
    if *idx >= bytes.len() {
        return None;
    }
    let code = bytes[*idx];
    *idx += 1;

    match code {
        b'n' => Some(u32::from(b'\n')),
        b'r' => Some(u32::from(b'\r')),
        b't' => Some(u32::from(b'\t')),
        b'0' => Some(0),
        b'\\' => Some(u32::from(b'\\')),
        b'\'' => Some(u32::from(b'\'')),
        b'"' => Some(u32::from(b'"')),
        b'B' => parse_escape_radix(inner, idx, 2, 32),
        b'o' => parse_escape_radix(inner, idx, 8, 11),
        b'u' | b'x' => parse_escape_radix(inner, idx, 16, 8),
        _ => Some(u32::from(code)),
    }
}

fn parse_escape_radix(inner: &str, idx: &mut usize, radix: u32, max_digits: usize) -> Option<u32> {
    let bytes = inner.as_bytes();
    let start = *idx;
    let mut count = 0;

    while *idx < bytes.len() && count < max_digits {
        let c = bytes[*idx];
        let valid = match radix {
            2 => c == b'0' || c == b'1',
            8 => (b'0'..=b'7').contains(&c),
            16 => c.is_ascii_hexdigit(),
            _ => false,
        };
        if !valid {
            break;
        }
        *idx += 1;
        count += 1;
    }

    if *idx == start {
        return None;
    }
    let val = u32::from_str_radix(&inner[start..*idx], radix).ok()?;
    char::from_u32(val).map(|ch| ch as u32)
}

/// Skips a quoted literal (`"…"`, `'…'` or `` `…` ``) whose opening quote is at `start`.
/// When `formatted` is set, `{…}` interpolations are skipped as a whole, so quotes inside
/// them do not end the literal. Returns the index just past the closing quote.
pub fn skip_quoted_literal(bytes: &[u8], start: usize, formatted: bool) -> Option<usize> {
    let quote = *bytes.get(start)?;
    let mut i = start + 1;
    while i < bytes.len() {
        match bytes[i] {
            b'\\' if quote != b'`' => i += 2,
            b'{' if formatted && bytes.get(i + 1) == Some(&b'{') => i += 2,
            b'{' if formatted => i = find_interpolation_end(bytes, i + 1)? + 1,
            c if c == quote => return Some(i + 1),
            _ => i += 1,
        }
    }
    None
}

/// Given `start` just after the `{` of an interpolation, returns the index of its matching
/// `}`, skipping nested braces and string / character literals (including nested
/// formatted strings).
pub fn find_interpolation_end(bytes: &[u8], start: usize) -> Option<usize> {
    let mut depth = 0usize;
    let mut i = start;
    while i < bytes.len() {
        match bytes[i] {
            b'"' => {
                let formatted = i > 0 && bytes[i - 1] == b'$';
                i = skip_quoted_literal(bytes, i, formatted)?;
            }
            b'\'' | b'`' => i = skip_quoted_literal(bytes, i, false)?,
            b'{' => {
                depth += 1;
                i += 1;
            }
            b'}' if depth == 0 => return Some(i),
            b'}' => {
                depth -= 1;
                i += 1;
            }
            _ => i += 1,
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_64_bits() {
        assert_eq!(decode_integer("18_446_744_073_709_551_615"), Some(u64::MAX));
        assert_eq!(decode_integer("18446744073709551616"), None);
        assert_eq!(decode_integer("4294967296"), Some(1 << 32));
        assert_eq!(decode_hexadecimal("0xFFFF_FFFF_FFFF_FFFF"), Some(u64::MAX));
        assert_eq!(decode_hexadecimal("0x1_0000_0000_0000_0000"), None);
        assert_eq!(decode_binary(&format!("0b1{}", "0".repeat(63))), Some(1 << 63));
        assert_eq!(decode_octal("0o1777777777777777777777"), Some(u64::MAX));
        // Floats keep their double precision.
        assert_eq!(decode_decimal("0.1"), Some(0.1));
        assert_eq!(decode_decimal("3.141592653589793"), Some(std::f64::consts::PI));
        assert_eq!(decode_decimal("1e300"), Some(1e300));
        assert_eq!(decode_decimal("1e400"), None);
    }

    #[test]
    fn interpolation_end_skips_nested_literals() {
        let text = br#"x + "}" + '}' + `}` + $"{"}"}" + [1].length()} tail"#;
        let end = find_interpolation_end(text, 0).unwrap();
        assert_eq!(&text[end..], b"} tail");
        assert_eq!(find_interpolation_end(b"no end", 0), None);
    }

    #[test]
    fn quoted_literal_skips_interpolations_when_formatted() {
        let text = br#""a {"b"} c" rest"#;
        assert_eq!(skip_quoted_literal(text, 0, true), Some(text.len() - 5));
        assert_eq!(skip_quoted_literal(text, 0, false), Some(5));
    }
}
