pub fn char_length(c: u8) -> u8 {
    if (c & 0b11100000) == 0b11000000 {
        2
    } else if (c & 0b11110000) == 0b11100000 {
        3
    } else if (c & 0b11111000) == 0b11110000 {
        4
    } else {
        1
    }
}

pub fn is_id_part(c: u8) -> bool {
    if c < 0b01111111 {
        c.is_ascii_alphanumeric() || c == b'_'
    } else {
        true
    }
}