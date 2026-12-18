//! Reading the commands of a comment.

use super::{Block, DocComment, NamedPart, Section, SectionKind};
use super::blocks::{blocks_to_markdown, build_blocks};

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

pub(super) enum RawLine {
    Text(String),
    Code { language: String, lines: Vec<String> },
}

/// Part of the documentation that the lines being read belong to.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Target {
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
    pub(super) doc: DocComment,
    pub(super) parts: Vec<(Option<Target>, Vec<RawLine>)>,
}

impl Reader {
    pub(super) fn start(&mut self, target: Target) {
        self.parts.push((Some(target), Vec::new()));
    }

    fn target(&self) -> Target {
        self.parts.last().and_then(|p| p.0).unwrap_or(Target::Details)
    }

    pub(super) fn push(&mut self, line: RawLine) {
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
