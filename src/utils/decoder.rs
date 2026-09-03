use crate::utils::chars::char_length;

fn special_to_bytes(character: u32) -> [u8; 4] {
    let mut result: [u8; 4] = [ 0, 0, 0, 0 ];
    let mut length = 0;
    if character & 0xff000000 != 0 { result[length] = (character >> 24) as u8 & 0xff; length += 1; }
    if character & 0x00ff0000 != 0 { result[length] = (character >> 16) as u8 & 0xff; length += 1; }
    if character & 0x0000ff00 != 0 { result[length] = (character >> 8) as u8 & 0xff; length += 1; }
    if character & 0x000000ff != 0 { result[length] = character as u8 & 0xff; }

    result
}

fn hexadecimal_value(byte: u8) -> u8 {
    if byte < b'A' {
        byte - b'0'
    } else if byte < b'a' {
        10 + byte - b'A'
    } else {
        10 + byte - b'a'
    }
}

fn decode_special_character(bytes: &[u8], index: &mut usize) -> [u8; 4] {
    *index += 1;
    let first = *bytes.get(*index).unwrap_or(&b'\0');
    *index += 1;

    match first {
        b'0' => [ 0, 0, 0, 0 ],
        b'n' => [ b'\n', 0, 0, 0 ],
        b't' => [ b'\t', 0, 0, 0 ],
        b'r' => [ b'\r', 0, 0, 0 ],
        b'f' => [ b'\x0C', 0, 0, 0 ],
        b'v' => [ b'\x0B', 0, 0, 0 ],
        b'b' => [ b'\x08', 0, 0, 0 ],
        b'a' => [ b'\x07', 0, 0, 0 ],

        b'B' => {
            let mut character: u32 = 0;
            for _ in 0..32 {
                let c = *bytes.get(*index).unwrap_or(&b'\0');
                if c < b'0' || c > b'1' { break; }

                character = (character << 1) + (c - b'0') as u32;
                *index += 1;
            }

            special_to_bytes(character)
        },

        b'o' => {
            let mut character: u32 = 0;
            for _ in 0..10 {
                let c = *bytes.get(*index).unwrap_or(&b'\0');
                if c < b'0' || c > b'7' { break; }

                character = (character << 3) + (c - b'0') as u32;
                *index += 1
            }

            special_to_bytes(character)
        },

        b'u' | b'x' => {
            let mut character: u32 = 0;
            for _ in 0..8 {
                let c = *bytes.get(*index).unwrap_or(&b'\0');
                if !c.is_ascii_hexdigit() { break; }

                character = (character << 4) + hexadecimal_value(c) as u32;
                *index += 1
            }

            special_to_bytes(character)
        },

        _ => [ first, 0, 0, 0 ],
    }
}

fn calculate_exponent(bytes: &[u8], index: usize, end: usize) -> i32 {
    let mut exponent: i32 = 0;
    let mut index = index;
    
    while index < end {
        let c = bytes[index];
        index += 1;

        if c == b'_' { continue; }
        if c < b'0' || c > b'9' { break; }

        exponent = exponent * 10 + (c - b'0') as i32;
    }
    
    exponent
}

pub fn decode_integer(text: &str) -> u32 {
    let mut result: u32 = 0;
    for c in text.bytes() {
        if c != b'_' {
            result = result * 10 + (c - b'0') as u32;
        }
    }

    result
}

pub fn decode_binary(text: &str) -> u32 {
    let mut result: u32 = 0;
    let mut i: usize = 2;

    let bytes = text.as_bytes();
    let end = bytes.len();

    while i < end {
        let c = bytes[i];
        if c != b'_' {
            result = (result << 1) + (c - b'0') as u32;
        }

        i += 1;
    }

    result
}

pub fn decode_octal(text: &str) -> u32 {
    let mut result: u32 = 0;
    let mut i: usize = 2;

    let bytes = text.as_bytes();
    let end = bytes.len();

    while i < end {
        let c = bytes[i];
        if c != b'_' {
            result = (result << 3) + (c - b'0') as u32;
        }

        i += 1;
    }

    result
}

pub fn decode_hexadecimal(text: &str) -> u32 {
    let mut result: u32 = 0;
    let mut i: usize = 2;

    let bytes = text.as_bytes();
    let end = bytes.len();

    while i < end {
        let c = bytes[i];
        if c != b'_' {
            result = (result << 4) + hexadecimal_value(c) as u32;
        }

        i += 1;
    }

    result
}

pub fn decode_big_integer(text: &str) -> u64 {
    let mut result: u64 = 0;
    let mut i: usize = 0;

    let bytes = text.as_bytes();
    let end = bytes.len() - 1;

    while i < end {
        let c = bytes[i];
        if c != b'_' {
            result = result * 10 + (c - b'0') as u64;
        }

        i += 1;
    }

    result
}

pub fn decode_big_binary(text: &str) -> u64 {
    let mut result: u64 = 0;
    let mut i: usize = 2;

    let bytes = text.as_bytes();
    let end = bytes.len() - 1;

    while i < end {
        let c = bytes[i];
        if c != b'_' {
            result = (result << 1) + (c - b'0') as u64;
        }

        i += 1;
    }

    result
}

pub fn decode_big_octal(text: &str) -> u64 {
    let mut result: u64 = 0;
    let mut i: usize = 2;

    let bytes = text.as_bytes();
    let end = bytes.len() - 1;

    while i < end {
        let c = bytes[i];
        if c != b'_' {
            result = (result << 3) + (c - b'0') as u64;
        }

        i += 1;
    }

    result
}

pub fn decode_big_hexadecimal(text: &str) -> u64 {
    let mut result: u64 = 0;
    let mut i: usize = 2;

    let bytes = text.as_bytes();
    let end = bytes.len() - 1;

    while i < end {
        let c = bytes[i];
        if c != b'_' {
            result = (result << 4) + hexadecimal_value(c) as u64;
        }

        i += 1;
    }

    result
}

pub fn decode_decimal(text: &str) -> f32 {
    let mut result: f32 = 0.0;
    let mut i: usize = 0;

    let bytes = text.as_bytes();
    let end = bytes.len();

    while i < end {
        let c = bytes[i];
        i += 1;

        if c == b'_' { continue; }
        if c < b'0' || c > b'9' { break; }

        result = result * 10.0 + (c - b'0') as f32;
    }

    if i < end && bytes[i] == b'.' {
        i += 1;
        let mut factor: f32 = 0.1;
        while i < end {
            let c = bytes[i];
            i += 1;

            if c == b'_' { continue; }
            if c < b'0' || c > b'9' { break; }

            result += (c - b'0') as f32 * factor;
            factor *= 0.1;
        }
    }

    if i < end && (bytes[i] == b'e' || bytes[i] == b'E') {
        i += 1;
        let negative = bytes[i] == b'-';
        i += 1;

        let power = 10.0_f32.powi(calculate_exponent(bytes, i, end));
        if negative {
            result /= power;
        } else {
            result *= power;
        }
    }

    result
}

pub fn decode_big_decimal(text: &str) -> f64 {
    let mut result: f64 = 0.0;
    let mut i: usize = 0;

    let bytes = text.as_bytes();
    let end = bytes.len() - 1;

    while i < end {
        let c = bytes[i];
        i += 1;

        if c == b'_' { continue; }
        if c < b'0' || c > b'9' { break; }

        result = result * 10.0 + (c - b'0') as f64;
    }

    if i < end && bytes[i] == b'.' {
        i += 1;
        let mut factor: f64 = 0.1;
        while i < end {
            let c = bytes[i];
            i += 1;

            if c == b'_' { continue; }
            if c < b'0' || c > b'9' { break; }

            result += (c - b'0') as f64 * factor;
            factor *= 0.1;
        }
    }

    if i < end && (bytes[i] == b'e' || bytes[i] == b'E') {
        i += 1;
        let negative = bytes[i] == b'-';
        i += 1;

        let power = 10.0_f64.powi(calculate_exponent(bytes, i, end));
        if negative {
            result /= power;
        } else {
            result *= power;
        }
    }

    result
}

pub fn decode_character(text: &str) -> u32 {
    let mut result: u32 = 0;
    let mut index: usize = 1;

    let bytes = text.as_bytes();
    let first_char = bytes.get(index).unwrap_or(&b'\0');

    if *first_char == b'\\' {
        for c in decode_special_character(bytes, &mut index) {
            if c == b'\0' { break; }
            result = (result << 8) | c as u32;
        }
    } else {
        let length = (char_length(*first_char) + 1) as usize;
        for i in 1..length {
            result = (result << 8) | *bytes.get(i).unwrap_or(&b'\0') as u32;
        }
    }

    result
}

pub fn decode_string(text: &str) -> String {
    let mut result = Vec::new();
    let mut index = 1;

    let bytes = text.as_bytes();
    let end = bytes.len() - 1;

    while index < end {
        if bytes[index] == b'\\' {
            for c in decode_special_character(bytes, &mut index) {
                if c == b'\0' { break; }
                result.push(c);
            }
        } else {
            let length = char_length(bytes[index]);
            for _ in 0..length {
                result.push(bytes[index]);
                index += 1;
            }
        }
    }

    String::from_utf8_lossy(&result).to_string()
}

#[cfg(test)]
mod tests {
    use crate::utils::decoder::{decode_integer, decode_big_integer, decode_binary, decode_big_binary, decode_octal, decode_big_octal, decode_hexadecimal, decode_big_hexadecimal, decode_character, decode_string};

    #[test]
    fn test_decode_integer() {
        assert_eq!(decode_integer("12_456__"), 12456);
        assert_eq!(decode_integer("0"), 0);

        assert_eq!(decode_big_integer("12_456__"), 12456);
        assert_eq!(decode_big_integer("0"), 0);
    }

    #[test]
    fn test_decode_binary() {
        assert_eq!(decode_binary("0b1010_1010"), 170);
        assert_eq!(decode_binary("0b00___"), 0);

        assert_eq!(decode_big_binary("0b1010_1010i"), 170);
        assert_eq!(decode_big_binary("0b00___i"), 0);
    }

    #[test]
    fn test_decode_octal() {
        assert_eq!(decode_octal("0o765_12___"), 32074);
        assert_eq!(decode_octal("0o70"), 56);

        assert_eq!(decode_big_octal("0o765_12___i"), 32074);
        assert_eq!(decode_big_octal("0o70i"), 56);
    }

    #[test]
    fn test_decode_hexadecimal() {
        assert_eq!(decode_hexadecimal("0xaF123"), 717091);
        assert_eq!(decode_hexadecimal("0xa__"), 10);

        assert_eq!(decode_big_hexadecimal("0xaF123i"), 717091);
        assert_eq!(decode_big_hexadecimal("0xa__i"), 10);
    }

    #[test]
    fn test_decode_character() {
        assert_eq!(decode_character("'_'"), 0x5f);
        assert_eq!(decode_character("'€'"), 0xe282ac);
        assert_eq!(decode_character("'\\ue282ac'"), 0xe282ac);
        assert_eq!(decode_character("'\\n'"), b'\n' as u32);
    }

    #[test]
    fn test_decode_string() {
        assert_eq!(decode_string("\"\""), "");
        assert_eq!(decode_string("\"あなたはバカ\""), "あなたはバカ");
        assert_eq!(decode_string("\"123\\n\\ue282ac\""), "123\n€");
    }
}