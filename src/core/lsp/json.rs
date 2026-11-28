/// Escapes special characters so a string can be safely embedded inside a JSON literal.
pub fn escape_json(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out
}

/// Extracts the unescaped string value associated with `key` from a JSON payload.
pub fn extract_json_string(json: &str, key: &str) -> Option<String> {
    let pattern = format!("\"{key}\"");
    let mut search_from = 0;

    while let Some(rel_idx) = json[search_from..].find(&pattern) {
        let after_key = search_from + rel_idx + pattern.len();
        let rest = json[after_key..].trim_start();
        let Some(after_colon) = rest.strip_prefix(':') else {
            search_from = after_key;
            continue;
        };
        let after_colon = after_colon.trim_start();
        let Some(str_body) = after_colon.strip_prefix('"') else {
            search_from = after_key;
            continue;
        };
        return parse_json_escaped_string(str_body);
    }
    None
}

/// Parses a JSON-escaped string slice up to the closing unescaped double quote.
fn parse_json_escaped_string(s: &str) -> Option<String> {
    let mut out = String::new();
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c == '"' {
            return Some(out);
        }
        if c == '\\' {
            let esc = chars.next()?;
            match esc {
                '"' => out.push('"'),
                '\\' => out.push('\\'),
                '/' => out.push('/'),
                'n' => out.push('\n'),
                'r' => out.push('\r'),
                't' => out.push('\t'),
                'u' => {
                    let mut hex = String::with_capacity(4);
                    for _ in 0..4 {
                        hex.push(chars.next()?);
                    }
                    if let Ok(cp) = u32::from_str_radix(&hex, 16) {
                        if let Some(ch) = char::from_u32(cp) {
                            out.push(ch);
                        }
                    }
                }
                other => out.push(other),
            }
        } else {
            out.push(c);
        }
    }
    None
}

/// Extracts an unsigned 32-bit integer value associated with `key` from a JSON payload.
pub fn extract_json_u32(json: &str, key: &str) -> Option<u32> {
    let raw = extract_json_raw_field(json, key)?;
    raw.parse::<u32>().ok()
}

/// Extracts the raw JSON token (quoted string, number, boolean, or null) for `key`.
pub fn extract_json_raw_field(json: &str, key: &str) -> Option<String> {
    let pattern = format!("\"{key}\"");
    let mut search_from = 0;

    while let Some(rel_idx) = json[search_from..].find(&pattern) {
        let after_key = search_from + rel_idx + pattern.len();
        let rest = json[after_key..].trim_start();
        let Some(after_colon) = rest.strip_prefix(':') else {
            search_from = after_key;
            continue;
        };
        let after_colon = after_colon.trim_start();
        if after_colon.starts_with('"') {
            let s = parse_json_escaped_string(&after_colon[1..])?;
            return Some(format!("\"{}\"", escape_json(&s)));
        }
        let end = after_colon
            .find(|c: char| [',', '}', ']', ' ', '\r', '\n', '\t'].contains(&c))
            .unwrap_or(after_colon.len());
        if end == 0 {
            return None;
        }
        return Some(after_colon[..end].to_string());
    }
    None
}