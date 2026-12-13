//! Documentation comments: finding the one of a declaration, and reading its commands.
//!
//! A comment documents what follows when it is right above it (`/** … */`, `/*! … */`,
//! `///`, `//!`), and what precedes when it starts with `<` (`///<`, `/**< … */`…). Ordinary
//! `//` comments right above a declaration are used when it has no documentation comment.

use crate::utils::position::Position;
use crate::utils::source::SourceText;

/// Words that can separate a comment from the name it documents.
const DECLARATION_WORDS: &[&str] = &[
    "export", "global", "var", "const", "func", "enum", "struct", "entry", "public", "private",
    "static",
];

/// Commands that start a new part of the documentation: their names and how the completion
/// inserts them. The aliases are known by [`BlockCommand::from_name`].
pub const BLOCK_COMMANDS: &[(&str, &str, &str)] = &[
    ("brief", "brief ${0}", "Short description"),
    ("details", "details ${0}", "Long description"),
    ("param", "param ${1:name} ${0:description}", "A parameter"),
    ("return", "return ${0}", "The returned value"),
    ("retval", "retval ${1:value} ${0:description}", "One of the returned values"),
    ("throws", "throws ${1:Error} ${0:description}", "An error that can be thrown"),
    ("note", "note ${0}", "A note"),
    ("warning", "warning ${0}", "A warning"),
    ("deprecated", "deprecated ${0}", "What to use instead"),
    ("see", "see ${0}", "Related items"),
    ("example", "example\n${0}", "An example"),
    ("code", "code\n${0}\n@endcode", "Lines of code"),
    ("pre", "pre ${0}", "What must be true before"),
    ("post", "post ${0}", "What is true after"),
    ("since", "since ${0}", "Version that added it"),
    ("version", "version ${0}", "Version"),
    ("author", "author ${0}", "Author"),
    ("todo", "todo ${0}", "What remains to do"),
    ("bug", "bug ${0}", "A known bug"),
    ("par", "par ${1:Title}\n${0}", "A paragraph with a title"),
    ("file", "file\n${0}", "Documents the file"),
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Block {
    /// Text in Markdown, on one or several lines.
    Paragraph(String),
    Heading(String),
    List { ordered: bool, items: Vec<String> },
    Code { language: String, text: String },
}

/// `@param name …`, `@throws Name …` or `@retval value …`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NamedPart {
    pub name: String,
    /// `in`, `out` or `in,out`, for `@param[out] name`.
    pub direction: Option<String>,
    pub text: Vec<Block>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SectionKind {
    Note,
    Warning,
    Deprecated,
    Other,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Section {
    pub kind: SectionKind,
    pub title: String,
    pub text: Vec<Block>,
}

/// The content of a documentation comment.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DocComment {
    pub brief: Vec<Block>,
    pub details: Vec<Block>,
    pub params: Vec<NamedPart>,
    pub returns: Vec<Block>,
    pub retvals: Vec<NamedPart>,
    pub throws: Vec<NamedPart>,
    pub sections: Vec<Section>,
    /// `@file`: documents the file, not the declaration that follows.
    pub is_file: bool,
}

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
    source: &'a SourceText,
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

    fn text(&self, start: u32, end: u32) -> &'a str {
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

// ---------------------------------------------------------------------------
// Reading the commands
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BlockCommand {
    Brief,
    Details,
    Param,
    Return,
    Retval,
    Throws,
    Section(SectionKind, &'static str),
    Paragraph,
    Example,
    File,
    Code,
    EndCode,
    /// Commands about the pages of Doxygen, which have no meaning here: their line is left out.
    Ignored,
}

impl BlockCommand {
    fn from_name(name: &str) -> Option<Self> {
        use SectionKind::{Deprecated, Note, Other, Warning};
        Some(match name {
            "brief" | "short" => Self::Brief,
            "details" => Self::Details,
            "param" | "tparam" => Self::Param,
            "return" | "returns" | "result" => Self::Return,
            "retval" => Self::Retval,
            "throw" | "throws" | "exception" => Self::Throws,
            "note" | "remark" | "remarks" => Self::Section(Note, "Note"),
            "warning" | "attention" | "important" => Self::Section(Warning, "Warning"),
            "deprecated" => Self::Section(Deprecated, "Deprecated"),
            "see" | "sa" => Self::Section(Other, "See also"),
            "since" => Self::Section(Other, "Since"),
            "version" => Self::Section(Other, "Version"),
            "date" => Self::Section(Other, "Date"),
            "author" | "authors" => Self::Section(Other, "Author"),
            "copyright" => Self::Section(Other, "Copyright"),
            "todo" => Self::Section(Other, "To do"),
            "bug" => Self::Section(Warning, "Known bug"),
            "pre" => Self::Section(Other, "Before"),
            "post" => Self::Section(Other, "After"),
            "invariant" => Self::Section(Other, "Invariant"),
            "par" => Self::Paragraph,
            "example" => Self::Example,
            "file" | "mainpage" => Self::File,
            "code" | "verbatim" => Self::Code,
            "endcode" | "endverbatim" => Self::EndCode,
            "ingroup" | "addtogroup" | "defgroup" | "name" | "fn" | "var" | "struct" | "class" | "enum"
            | "internal" | "endinternal" | "private" | "public" | "hideinitializer" | "showinitializer"
            | "tableofcontents" => Self::Ignored,
            _ => return None,
        })
    }
}

enum Piece<'t> {
    Text(&'t str),
    Command(BlockCommand, &'t str),
}

/// Splits a line at its block commands: `Text. @return The sum` holds two pieces. A command is
/// at the start of the line or after a blank, and outside `code`.
fn split_commands(line: &str) -> Vec<Piece<'_>> {
    let mut starts = Vec::new();
    let mut in_code = false;
    let mut previous = ' ';
    for (i, c) in line.char_indices() {
        if c == '`' {
            in_code = !in_code;
        }
        if matches!(c, '@' | '\\') && !in_code && previous.is_whitespace() {
            let word_end = line[i + 1..]
                .find(|c: char| !c.is_ascii_alphabetic())
                .map_or(line.len(), |end| i + 1 + end);
            if let Some(command) = BlockCommand::from_name(&line[i + 1..word_end]) {
                starts.push((i, word_end, command));
            }
        }
        previous = c;
    }

    let mut pieces = Vec::new();
    let text_end = starts.first().map_or(line.len(), |s| s.0);
    if starts.is_empty() || !line[..text_end].trim().is_empty() {
        pieces.push(Piece::Text(&line[..text_end]));
    }
    for (i, &(_, word_end, command)) in starts.iter().enumerate() {
        let end = starts.get(i + 1).map_or(line.len(), |s| s.0);
        pieces.push(Piece::Command(command, line[word_end..end].trim_end()));
    }
    pieces
}

enum RawLine {
    Text(String),
    Code { language: String, lines: Vec<String> },
}

/// Part of the documentation that the lines being read belong to.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Target {
    Brief,
    Details,
    Returns,
    Param(usize),
    Retval(usize),
    Throws(usize),
    Section(usize),
    /// An `@example`, which blank lines do not end.
    Example(usize),
}

#[derive(Default)]
struct Reader {
    doc: DocComment,
    parts: Vec<(Option<Target>, Vec<RawLine>)>,
}

impl Reader {
    fn start(&mut self, target: Target) {
        self.parts.push((Some(target), Vec::new()));
    }

    fn target(&self) -> Target {
        self.parts.last().and_then(|p| p.0).unwrap_or(Target::Details)
    }

    fn push(&mut self, line: RawLine) {
        if self.parts.is_empty() {
            self.parts.push((None, Vec::new()));
        }
        if let Some((_, lines)) = self.parts.last_mut() {
            lines.push(line);
        }
    }

    fn named(rest: &str) -> (NamedPart, &str) {
        let mut rest = rest.trim_start();
        let mut direction = None;
        if let Some((inside, after)) = rest.strip_prefix('[').and_then(|r| r.split_once(']')) {
            direction = Some(inside.split(',').map(str::trim).collect::<Vec<_>>().join(", "));
            rest = after.trim_start();
        }
        let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
        let name = rest[..end].trim_end_matches([':', ',']).to_string();
        let text = rest[end..].trim_start();
        let text = text.strip_prefix("- ").unwrap_or(text);
        (NamedPart { name, direction, text: Vec::new() }, text)
    }

    fn section(&mut self, kind: SectionKind, title: &str) -> usize {
        self.doc.sections.push(Section { kind, title: title.to_string(), text: Vec::new() });
        self.doc.sections.len() - 1
    }

    /// Reads a command, and returns the text that follows it.
    fn command<'t>(&mut self, command: BlockCommand, rest: &'t str) -> &'t str {
        match command {
            BlockCommand::Brief => self.start(Target::Brief),
            BlockCommand::Details => self.start(Target::Details),
            BlockCommand::Return => self.start(Target::Returns),
            BlockCommand::Param => {
                let (part, text) = Self::named(rest);
                self.doc.params.push(part);
                self.start(Target::Param(self.doc.params.len() - 1));
                return text;
            }
            BlockCommand::Retval => {
                let (part, text) = Self::named(rest);
                self.doc.retvals.push(part);
                self.start(Target::Retval(self.doc.retvals.len() - 1));
                return text;
            }
            BlockCommand::Throws => {
                let (part, text) = Self::named(rest);
                self.doc.throws.push(part);
                self.start(Target::Throws(self.doc.throws.len() - 1));
                return text;
            }
            BlockCommand::Section(kind, title) => {
                let index = self.section(kind, title);
                self.start(Target::Section(index));
            }
            BlockCommand::Paragraph => {
                let index = self.section(SectionKind::Other, rest.trim());
                self.start(Target::Section(index));
                return "";
            }
            BlockCommand::Example => {
                let index = self.section(SectionKind::Other, "Example");
                self.start(Target::Example(index));
            }
            BlockCommand::File => {
                self.doc.is_file = true;
                self.start(Target::Details);
                return "";
            }
            BlockCommand::Code | BlockCommand::EndCode => {}
            BlockCommand::Ignored => return "",
        }
        rest
    }

    fn finish(mut self) -> DocComment {
        for (target, lines) in std::mem::take(&mut self.parts) {
            let blocks = build_blocks(lines);
            let destination = match target.unwrap_or(Target::Details) {
                Target::Brief => &mut self.doc.brief,
                Target::Details => &mut self.doc.details,
                Target::Returns => &mut self.doc.returns,
                Target::Param(i) => &mut self.doc.params[i].text,
                Target::Retval(i) => &mut self.doc.retvals[i].text,
                Target::Throws(i) => &mut self.doc.throws[i].text,
                Target::Section(i) | Target::Example(i) => &mut self.doc.sections[i].text,
            };
            destination.extend(blocks);
        }
        // Without `@brief`, the first paragraph is the short description.
        if self.doc.brief.is_empty() && matches!(self.doc.details.first(), Some(Block::Paragraph(_))) {
            self.doc.brief.push(self.doc.details.remove(0));
        }
        self.doc
    }
}

impl DocComment {
    pub fn parse(lines: &[String]) -> Self {
        let mut reader = Reader::default();
        // Block of code being read: its language, its lines and how it ends.
        let mut code: Option<(String, Vec<String>, bool)> = None;
        for line in lines {
            if let Some((language, mut text, is_fence)) = code.take() {
                let trimmed = line.trim();
                let closes = if is_fence {
                    trimmed == "```"
                } else {
                    trimmed
                        .strip_prefix(['@', '\\'])
                        .is_some_and(|name| BlockCommand::from_name(name) == Some(BlockCommand::EndCode))
                };
                if closes {
                    reader.push(RawLine::Code { language, lines: text });
                } else {
                    text.push(line.clone());
                    code = Some((language, text, is_fence));
                }
                continue;
            }
            if let Some(language) = line.trim().strip_prefix("```") {
                code = Some((language.trim().to_string(), Vec::new(), true));
                continue;
            }
            // `@{` and `@}` delimit the groups of Doxygen.
            if matches!(line.trim(), "@{" | "@}" | "\\{" | "\\}") {
                continue;
            }
            if line.trim().is_empty() {
                // A blank line ends the paragraph of a command.
                let ends = match reader.target() {
                    Target::Details | Target::Example(_) => false,
                    _ => reader.parts.last().is_some_and(|(_, lines)| {
                        lines.iter().any(|l| !matches!(l, RawLine::Text(t) if t.trim().is_empty()))
                    }),
                };
                if ends {
                    reader.start(Target::Details);
                }
                reader.push(RawLine::Text(String::new()));
                continue;
            }
            for piece in split_commands(line) {
                match piece {
                    Piece::Text(text) => reader.push(RawLine::Text(text.trim_end().to_string())),
                    Piece::Command(BlockCommand::Code, rest) => {
                        let language = rest
                            .trim()
                            .strip_prefix('{')
                            .and_then(|r| r.split_once('}'))
                            .map_or("", |(language, _)| language.trim_start_matches('.'));
                        code = Some((language.to_string(), Vec::new(), false));
                        break;
                    }
                    Piece::Command(command, rest) => {
                        let text = reader.command(command, rest).trim();
                        if !text.is_empty() {
                            reader.push(RawLine::Text(text.to_string()));
                        }
                    }
                }
            }
        }
        if let Some((language, lines, _)) = code {
            reader.push(RawLine::Code { language, lines });
        }
        reader.finish()
    }

    pub fn is_empty(&self) -> bool {
        *self == Self { is_file: self.is_file, ..Self::default() }
    }

    pub fn param(&self, name: &str) -> Option<&NamedPart> {
        self.params.iter().find(|p| p.name == name)
    }

    /// Text shown by the editors.
    pub fn to_markdown(&self) -> String {
        let mut parts = vec![blocks_to_markdown(&self.brief), blocks_to_markdown(&self.details)];
        parts.push(Self::named_to_markdown("Parameters", &self.params));
        let returns = blocks_to_markdown(&self.returns);
        if !returns.is_empty() {
            parts.push(format!("**Returns** {returns}"));
        }
        parts.push(Self::named_to_markdown("Returned values", &self.retvals));
        parts.push(Self::named_to_markdown("Throws", &self.throws));
        for section in &self.sections {
            let text = blocks_to_markdown(&section.text);
            let separator = if matches!(section.text.first(), Some(Block::Paragraph(_))) { " " } else { "\n\n" };
            parts.push(format!("**{}**{separator}{text}", section.title).trim_end().to_string());
        }
        parts.retain(|p| !p.is_empty());
        parts.join("\n\n")
    }

    /// Like [`Self::to_markdown`], without the parameters: the editors show them apart.
    pub fn to_markdown_without_params(&self) -> String {
        Self { params: Vec::new(), ..self.clone() }.to_markdown()
    }

    fn named_to_markdown(title: &str, parts: &[NamedPart]) -> String {
        if parts.is_empty() {
            return String::new();
        }
        let mut text = format!("**{title}**\n");
        for part in parts {
            let description = blocks_to_markdown(&part.text).replace('\n', "\n  ");
            let separator = if description.is_empty() { "" } else { " — " };
            text.push_str(&format!("\n- `{}`{separator}{description}", part.name));
        }
        text
    }
}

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

fn build_blocks(lines: Vec<RawLine>) -> Vec<Block> {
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::parser::Parser;
    use crate::utils::context::Context;

    /// Documentation of the first `name` in `code` that is a word of the code.
    fn doc_of(code: &str, name: &str) -> Option<DocComment> {
        let mut context = Context::init(code);
        Parser::init(&mut context).parse();
        let start = code.rfind(name).unwrap() as u32;
        Comments::new(&context.source, &context.comments)
            .of_declaration(Position::init(start, start + name.len() as u32))
    }

    fn brief(code: &str, name: &str) -> Option<String> {
        doc_of(code, name).map(|d| blocks_to_markdown(&d.brief))
    }

    fn parse(text: &str) -> DocComment {
        DocComment::parse(&text.lines().map(str::to_string).collect::<Vec<_>>())
    }

    #[test]
    fn every_style_documents_the_next_declaration() {
        for comment in [
            "/** Doc. */",
            "/*! Doc. */",
            "/// Doc.",
            "//! Doc.",
            "// Doc.",
            "/**\n * Doc.\n */",
            "/**\n    Doc.\n*/",
            "/**\n * @brief Doc.\n */",
            "/** Doc. */\n// Ordinary.",
        ] {
            let code = format!("var other: int! = 0\n{comment}\nexport const target: int! = 1\n");
            assert_eq!(brief(&code, "target").as_deref(), Some("Doc."), "{comment}");
        }
    }

    #[test]
    fn comments_that_are_not_documentation() {
        for code in [
            "/** Doc. */\n\nconst target: int! = 1",
            "/* Doc. */\nconst target: int! = 1",
            "/** @file */\nconst target: int! = 1",
            "var other: int! = 0 // Trailing.\nconst target: int! = 1",
            "var other: int! = 0 ///< Trailing.\nconst target: int! = 1",
            "/** Doc. */\nvar other: int! = 0\nconst target: int! = 1",
            "//////////\nconst target: int! = 1",
            "const s = \"/** Doc. */\"\nconst target: int! = 1",
        ] {
            assert_eq!(doc_of(code, "target"), None, "{code}");
        }
    }

    #[test]
    fn trailing_comments_document_what_precedes() {
        let code = "enum E {\n    First, ///< The first.\n           ///< Really.\n    Second = 1 << 2, /**< The second. */ Third /*!< The third. */\n}\n";
        assert_eq!(brief(code, "First").as_deref(), Some("The first.\nReally."));
        assert_eq!(brief(code, "Second").as_deref(), Some("The second."));
        assert_eq!(brief(code, "Third").as_deref(), Some("The third."));
        let code = "func f(pairs: dict<string!, int!>!, ///< Pairs.\n    last: int!, other: int! ///< Other.\n) {}";
        assert_eq!(brief(code, "pairs").as_deref(), Some("Pairs."));
        assert_eq!(brief(code, "last"), None, "it is the comment of `other`");
        assert_eq!(brief(code, "other").as_deref(), Some("Other."));
        assert_eq!(brief(code, "f"), None);
    }

    #[test]
    fn commands() {
        let doc = parse(
            "Adds two numbers.\nOn two lines.\n\nMore text.\n\n@param a The first.\n@param[in,out] b - The second,\n  on two lines.\n\
             @returns The sum. @throws MathError when it overflows\n\\note Careful.\n\nEnd of the text.\n@see sub, mul",
        );
        assert_eq!(doc.brief, [Block::Paragraph("Adds two numbers.\nOn two lines.".into())]);
        assert_eq!(
            doc.details,
            [Block::Paragraph("More text.".into()), Block::Paragraph("End of the text.".into())]
        );
        assert_eq!(doc.params.len(), 2);
        assert_eq!(doc.params[1].name, "b");
        assert_eq!(doc.params[1].direction.as_deref(), Some("in, out"));
        assert_eq!(doc.params[1].text, [Block::Paragraph("The second,\non two lines.".into())]);
        assert_eq!(doc.returns, [Block::Paragraph("The sum.".into())]);
        assert_eq!(doc.throws[0].name, "MathError");
        assert_eq!(doc.sections[0].kind, SectionKind::Note);
        assert_eq!(doc.sections[1].title, "See also");
    }

    #[test]
    fn code_lists_and_inline_commands() {
        let doc = parse(
            "Uses @p name and \\b bold, me@mail.org, @@param and @unknown.\n\n- one\n  more\n- two\n\n1. first\n\n\
             @code{.apc}\n    func f() {\n        // @param is code\n\n    }\n@endcode\n```sh\nls\n```\n`@return x` is code",
        );
        assert_eq!(doc.brief, [Block::Paragraph("Uses `name` and **bold**, me@mail.org, @param and @unknown.".into())]);
        assert_eq!(
            doc.details,
            [
                Block::List { ordered: false, items: vec!["one more".into(), "two".into()] },
                Block::List { ordered: true, items: vec!["first".into()] },
                Block::Code { language: "apc".into(), text: "func f() {\n    // @param is code\n\n}".into() },
                Block::Code { language: "sh".into(), text: "ls".into() },
                Block::Paragraph("`@return x` is code".into()),
            ]
        );
        assert!(doc.returns.is_empty() && doc.params.is_empty());
    }

    #[test]
    fn file_comments() {
        let file = |code: &str| {
            let mut context = Context::init(code);
            Parser::init(&mut context).parse();
            Comments::new(&context.source, &context.comments)
                .of_file()
                .map(|d| blocks_to_markdown(&d.brief))
        };
        assert_eq!(file("// A game.\n// Two players.\n\nconst a: int! = 1").as_deref(), Some("A game.\nTwo players."));
        assert_eq!(file("/** A game. */\nspecs {}").as_deref(), Some("A game."));
        assert_eq!(file("/** Doc of a. */\nconst a: int! = 1"), None);
        assert_eq!(file("const a: int! = 1\n/**\n * @file\n * Late. */\n").as_deref(), Some("Late."));
        assert_eq!(file("const a: int! = 1\n\n// Not first.\n\n"), None);
        assert_eq!(file(""), None);
    }

    #[test]
    fn markdown_for_the_editors() {
        let text = parse("Takes a list<int>, not `list<float>`.\n@param a The values.\n@return Nothing.\n@deprecated").to_markdown();
        assert_eq!(
            text,
            "Takes a list&lt;int>, not `list<float>`.\n\n**Parameters**\n\n- `a` — The values.\n\n**Returns** Nothing.\n\n**Deprecated**"
        );
    }
}
