//! Finding the comment of a declaration.

use crate::utils::position::Position;
use crate::utils::source::SourceText;
use super::DocComment;

/// Words that can separate a comment from the name it documents.
const DECLARATION_WORDS: &[&str] = &[
    "export", "global", "var", "const", "func", "enum", "struct", "entry", "public", "private",
    "static",
];

// ---------------------------------------------------------------------------
// Finding the comment of a declaration
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Style {
    /// `//`
    PlainLine,
    /// `/* … */`
    PlainBlock,
    /// `///` or `//!`
    DocLine,
    /// `/** … */` or `/*! … */`
    DocBlock,
    /// `///<` or `//!<`
    TrailingLine,
    /// `/**< … */` or `/*!< … */`
    TrailingBlock,
}

impl Style {
    fn of(text: &str) -> Self {
        let is_line = text.starts_with("//");
        let mut rest = text.get(2..).unwrap_or("").chars();
        let marker = rest.next();
        let next = rest.next();
        let is_doc = match marker {
            Some('!') => true,
            // `////…` and `/***…` are separators, `/**/` is an empty comment.
            Some('/') if is_line => next != Some('/'),
            Some('*') if !is_line => !matches!(next, Some('*' | '/')),
            _ => false,
        };
        match (is_line, is_doc, next == Some('<')) {
            (true, false, _) => Self::PlainLine,
            (false, false, _) => Self::PlainBlock,
            (true, true, false) => Self::DocLine,
            (false, true, false) => Self::DocBlock,
            (true, true, true) => Self::TrailingLine,
            (false, true, true) => Self::TrailingBlock,
        }
    }
}

/// The comments of a file, in order.
pub struct Comments<'a> {
    pub(super) source: &'a SourceText,
    positions: &'a [Position],
}

impl<'a> Comments<'a> {
    pub fn new(source: &'a SourceText, positions: &'a [Position]) -> Self {
        Self { source, positions }
    }

    /// Documentation of the declaration whose name is at `name`.
    pub fn of_declaration(&self, name: Position) -> Option<DocComment> {
        let above = self.above(name);
        let trailing = self.trailing(name);
        let mut lines = match above {
            // An ordinary comment only counts when nothing else documents the declaration.
            Some((false, _)) if trailing.is_some() => Vec::new(),
            Some((_, lines)) => lines,
            None => Vec::new(),
        };
        if let Some(after) = trailing {
            lines.push(String::new());
            lines.extend(after);
        }
        let doc = DocComment::parse(&lines);
        (!doc.is_file && !doc.is_empty()).then_some(doc)
    }

    /// Documentation of the file: the comment holding `@file`, or the first comment of the
    /// file when it does not belong to a declaration.
    pub fn of_file(&self) -> Option<DocComment> {
        let mut index = 0;
        while index < self.positions.len() {
            let end = self.run_end(index);
            let doc = DocComment::parse(&self.run_lines(index, end));
            if doc.is_file {
                return Some(doc);
            }
            index = end;
        }

        let first = self.positions.first()?;
        if !self.text(0, first.start).trim().is_empty() {
            return None;
        }
        let end = self.run_end(0);
        let last = self.positions[end - 1];
        let following = self.text(last.end, self.source.source.len() as u32);
        let next = following.trim_start();
        let blank_lines = following[..following.len() - next.len()].matches('\n').count();
        if blank_lines < 2 && !next.starts_with("specs") && !next.starts_with("import") && !next.is_empty() {
            return None;
        }
        let doc = DocComment::parse(&self.run_lines(0, end));
        (!doc.is_empty()).then_some(doc)
    }

    /// Whether `offset` is inside a documentation comment.
    pub fn doc_comment_at(&self, offset: u32) -> Option<Position> {
        let position = self.comment_at(offset)?;
        (!matches!(self.style(position), Style::PlainLine | Style::PlainBlock)).then_some(position)
    }

    /// The comment holding `offset`. The end of a line comment still belongs to it.
    pub fn comment_at(&self, offset: u32) -> Option<Position> {
        let index = self.positions.partition_point(|c| c.start < offset);
        let position = *self.positions.get(index.checked_sub(1)?)?;
        let is_line = self.text(position.start, position.end).starts_with("//");
        (offset < position.end || (is_line && offset == position.end)).then_some(position)
    }

    pub(super) fn text(&self, start: u32, end: u32) -> &'a str {
        self.source.text_from(Position::init(start, end)).unwrap_or("")
    }

    fn style(&self, comment: Position) -> Style {
        Style::of(self.text(comment.start, comment.end))
    }

    fn is_first_on_line(&self, comment: Position) -> bool {
        let line = self.source.line_at_offset(comment.start);
        self.source
            .line_position(line)
            .is_some_and(|l| self.text(l.start, comment.start).trim().is_empty())
    }

    /// Whether only blanks and at most one line break separate two positions.
    fn is_adjacent(&self, end: u32, start: u32) -> bool {
        let gap = self.text(end, start);
        gap.trim().is_empty() && gap.matches('\n').count() <= 1
    }

    /// End of the run of comments starting at `index`: the following line comments of the
    /// same style, or only a block comment.
    fn run_end(&self, index: usize) -> usize {
        let style = self.style(self.positions[index]);
        let mut end = index + 1;
        if matches!(style, Style::PlainLine | Style::DocLine | Style::TrailingLine) {
            while end < self.positions.len()
                && self.style(self.positions[end]) == style
                && self.is_first_on_line(self.positions[end])
                && self.is_adjacent(self.positions[end - 1].end, self.positions[end].start)
            {
                end += 1;
            }
        }
        end
    }

    fn run_lines(&self, start: usize, end: usize) -> Vec<String> {
        self.positions[start..end]
            .iter()
            .flat_map(|c| content_lines(self.text(c.start, c.end)))
            .collect()
    }

    /// Lines of the comment right above the declaration of `name`, and whether it is a
    /// documentation comment.
    fn above(&self, name: Position) -> Option<(bool, Vec<String>)> {
        let mut last = self.positions.partition_point(|c| c.end <= name.start).checked_sub(1)?;
        let nearest = self.positions[last];
        let gap = self.text(nearest.end, name.start);
        let keywords = gap.trim_start();
        if !keywords.split_whitespace().all(|word| DECLARATION_WORDS.contains(&word)) {
            return None;
        }
        match gap[..gap.len() - keywords.len()].matches('\n').count() {
            // `{ /** x */ public var x: int! }`
            0 if self.style(nearest) == Style::DocBlock => {}
            1 if self.is_first_on_line(nearest) => {}
            _ => return None,
        }

        // An ordinary comment between the documentation and the declaration is skipped.
        let below = last;
        while matches!(self.style(self.positions[last]), Style::PlainLine | Style::PlainBlock) {
            let Some(previous) = last.checked_sub(1) else {
                break;
            };
            if !self.is_adjacent(self.positions[previous].end, self.positions[last].start)
                || !self.is_first_on_line(self.positions[previous])
            {
                break;
            }
            last = previous;
        }
        let is_doc = matches!(self.style(self.positions[last]), Style::DocLine | Style::DocBlock);
        if !is_doc {
            last = below;
        }

        let style = self.style(self.positions[last]);
        if matches!(style, Style::PlainBlock | Style::TrailingLine | Style::TrailingBlock) {
            return None;
        }
        let mut first = last;
        if matches!(style, Style::DocLine | Style::PlainLine) {
            while let Some(previous) = first.checked_sub(1)
                && self.style(self.positions[previous]) == style
                && self.is_first_on_line(self.positions[previous])
                && self.is_adjacent(self.positions[previous].end, self.positions[first].start)
            {
                first = previous;
            }
        }
        Some((is_doc, self.run_lines(first, last + 1)))
    }

    /// Lines of the comment that follows the declaration of `name` on its line.
    fn trailing(&self, name: Position) -> Option<Vec<String>> {
        let index = self.positions.partition_point(|c| c.start < name.end);
        let comment = *self.positions.get(index)?;
        if !matches!(self.style(comment), Style::TrailingLine | Style::TrailingBlock)
            || !ends_declaration(self.text(name.end, comment.start))
        {
            return None;
        }
        Some(self.run_lines(index, self.run_end(index)))
    }
}

/// Whether `text`, between a name and a comment, is the rest of its declaration only: its
/// type and its value, on one line, without another declaration.
fn ends_declaration(text: &str) -> bool {
    let mut depth = 0i32;
    let mut separated = false;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\n' => return false,
            // `<=`, `<<`, and `>>` outside of a type: operators, not the types of a collection.
            '<' | '>' if chars.peek() == Some(&'=') => {
                chars.next();
            }
            '<' if chars.peek() == Some(&'<') => {
                chars.next();
            }
            '>' if depth == 0 && chars.peek() == Some(&'>') => {
                chars.next();
            }
            '(' | '[' | '{' | '<' => depth += 1,
            ')' | ']' | '}' | '>' => {
                depth -= 1;
                if depth < 0 {
                    return false;
                }
            }
            ',' | ';' if depth == 0 => separated = true,
            c if separated && !c.is_whitespace() => return false,
            _ => {}
        }
    }
    depth == 0
}

/// Lines of a comment without its markers.
fn content_lines(text: &str) -> Vec<String> {
    let style = Style::of(text);
    let marker = match style {
        Style::PlainLine | Style::PlainBlock => 2,
        Style::DocLine | Style::DocBlock => 3,
        Style::TrailingLine | Style::TrailingBlock => 4,
    };
    let body = text.get(marker..).unwrap_or("");
    if matches!(style, Style::PlainLine | Style::DocLine | Style::TrailingLine) {
        let line = body.strip_prefix(' ').unwrap_or(body).trim_end();
        // `// -------------`
        let is_separator = line.len() >= 3 && line.chars().all(|c| "-=*#/~".contains(c));
        return vec![if is_separator { String::new() } else { line.to_string() }];
    }

    let body = body.strip_suffix("*/").unwrap_or(body).trim_end_matches('*');
    let mut lines = body.lines();
    let first = lines.next().unwrap_or("").trim().to_string();
    let others: Vec<&str> = lines.map(str::trim_end).collect();
    // ` * ` in front of every line.
    let has_gutter = others
        .iter()
        .filter(|l| !l.trim().is_empty())
        .all(|l| l.trim_start().starts_with('*'));
    let indent = others
        .iter()
        .filter(|l| !l.trim().is_empty())
        .map(|l| l.len() - l.trim_start().len())
        .min()
        .unwrap_or(0);
    let mut result = vec![first];
    result.extend(others.into_iter().map(|line| {
        if has_gutter {
            let line = line.trim_start();
            let line = line.strip_prefix('*').unwrap_or(line);
            line.strip_prefix(' ').unwrap_or(line).to_string()
        } else {
            line.get(indent..).unwrap_or("").to_string()
        }
    }));
    result
}
