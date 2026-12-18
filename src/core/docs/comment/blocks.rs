//! The text of a comment: paragraphs, lists, code.

use super::Block;
use super::reader::RawLine;

pub fn blocks_to_markdown(blocks: &[Block]) -> String {
    let parts: Vec<String> = blocks
        .iter()
        .map(|block| match block {
            Block::Paragraph(text) => escape_angle_brackets(text),
            Block::Heading(text) => format!("**{}**", escape_angle_brackets(text)),
            Block::List { ordered, items } => items
                .iter()
                .enumerate()
                .map(|(i, item)| {
                    let item = escape_angle_brackets(item);
                    if *ordered { format!("{}. {item}", i + 1) } else { format!("- {item}") }
                })
                .collect::<Vec<_>>()
                .join("\n"),
            Block::Code { language, text } => {
                let language = if is_apica_language(language) { "apica" } else { language };
                format!("```{language}\n{text}\n```")
            }
        })
        .collect();
    parts.join("\n\n")
}

/// Whether a block of code is in Apica, the default.
pub fn is_apica_language(language: &str) -> bool {
    matches!(language, "" | "apc" | "apica")
}

/// `list<int>` outside `code` would be taken for an HTML tag by the editors.
fn escape_angle_brackets(text: &str) -> String {
    let mut in_code = false;
    let mut result = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '`' => {
                in_code = !in_code;
                result.push(c);
            }
            '<' if !in_code => result.push_str("&lt;"),
            _ => result.push(c),
        }
    }
    result
}

pub(super) fn build_blocks(lines: Vec<RawLine>) -> Vec<Block> {
    let mut blocks: Vec<Block> = Vec::new();
    // Whether the next line of text continues the last block.
    let mut open = false;
    for line in lines {
        let text = match line {
            RawLine::Code { language, lines } => {
                blocks.push(Block::Code { language, text: dedent(&lines) });
                open = false;
                continue;
            }
            RawLine::Text(text) => text,
        };
        let trimmed = text.trim();
        if trimmed.is_empty() {
            open = false;
            continue;
        }
        if let Some((ordered, item)) = list_item(trimmed) {
            let item = inline_commands(item);
            match blocks.last_mut() {
                Some(Block::List { ordered: current, items }) if *current == ordered => items.push(item),
                _ => blocks.push(Block::List { ordered, items: vec![item] }),
            }
            open = true;
            continue;
        }
        if trimmed.starts_with('#') {
            let title = trimmed.trim_start_matches('#');
            if title.starts_with(' ') && trimmed.len() - title.len() <= 6 {
                blocks.push(Block::Heading(inline_commands(title.trim())));
                open = false;
                continue;
            }
        }
        let content = inline_commands(trimmed);
        match blocks.last_mut() {
            Some(Block::Paragraph(paragraph)) if open => {
                paragraph.push('\n');
                paragraph.push_str(&content);
            }
            Some(Block::List { items, .. }) if open => {
                if let Some(item) = items.last_mut() {
                    item.push(' ');
                    item.push_str(&content);
                }
            }
            _ => blocks.push(Block::Paragraph(content)),
        }
        open = true;
    }
    blocks
}

/// `- item`, `* item`, `+ item`, `-# item` (numbered by Doxygen) or `1. item`.
fn list_item(line: &str) -> Option<(bool, &str)> {
    if let Some(item) = line.strip_prefix("-# ") {
        return Some((true, item));
    }
    for marker in ["- ", "* ", "+ "] {
        if let Some(item) = line.strip_prefix(marker) {
            return Some((false, item.trim_start()));
        }
    }
    let digits = line.bytes().take_while(u8::is_ascii_digit).count();
    let item = line[digits..].strip_prefix(". ")?;
    (digits > 0 && digits <= 3).then_some((true, item.trim_start()))
}

fn dedent(lines: &[String]) -> String {
    let indent = lines
        .iter()
        .filter(|l| !l.trim().is_empty())
        .map(|l| l.len() - l.trim_start_matches(' ').len())
        .min()
        .unwrap_or(0);
    let lines: Vec<&str> = lines.iter().map(|l| l.get(indent..).unwrap_or("").trim_end()).collect();
    lines.join("\n").trim_matches('\n').to_string()
}

/// Turns the commands applied to one word (`@p name`, `@c value`, `@b word`, `@e word`,
/// `@ref Item`) into Markdown, and `@@` into `@`.
fn inline_commands(text: &str) -> String {
    let mut result = String::with_capacity(text.len());
    let mut rest = text;
    let mut in_code = false;
    while let Some(c) = rest.chars().next() {
        let after = &rest[c.len_utf8()..];
        if c == '`' {
            in_code = !in_code;
        }
        if !matches!(c, '@' | '\\') || in_code {
            result.push(c);
            rest = after;
            continue;
        }
        if after.starts_with(['@', '\\']) {
            result.push_str(&after[..1]);
            rest = &after[1..];
            continue;
        }
        let word_start = result.chars().next_back().is_none_or(|p| !p.is_alphanumeric());
        let name_end = after.find(|c: char| !c.is_ascii_alphabetic()).unwrap_or(after.len());
        let delimiter = match &after[..name_end] {
            "p" | "c" | "a" | "ref" | "link" => Some("`"),
            "b" => Some("**"),
            "e" | "em" => Some("*"),
            "endlink" if word_start => {
                rest = &after[name_end..];
                continue;
            }
            _ => None,
        };
        let argument = after[name_end..].trim_start();
        if let Some(delimiter) = delimiter
            && word_start
            && argument.len() < after.len() - name_end
            && !argument.is_empty()
        {
            let end = argument.find(char::is_whitespace).unwrap_or(argument.len());
            let word = argument[..end].trim_end_matches(['.', ',', ';', ':', '!', '?']);
            if !word.is_empty() {
                result.push_str(delimiter);
                result.push_str(word);
                result.push_str(delimiter);
                rest = &argument[word.len()..];
                continue;
            }
        }
        result.push(c);
        rest = after;
    }
    result
}
