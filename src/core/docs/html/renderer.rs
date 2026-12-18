//! The content of the page.

use apica_common::constants::system::files::BUILTIN_PACKAGE_NAME;
use crate::core::docs::comment::{Block, DocComment, NamedPart, SectionKind, is_apica_language};
use crate::core::docs::model::{Documentation, FileDoc, ItemDoc, ItemKind, ParamDoc, tokens_of};
use crate::nodes::declarations::structure::{CONSTRUCTOR_KEYWORD, PRIVATE_KEYWORD, PUBLIC_KEYWORD};
use crate::utils::constants::lookup_keyword;
use crate::utils::position::Position;
use crate::utils::token::TokenKind;
use crate::utils::type_spec::is_builtin_type_name;
use super::{GROUPS, escape, items_of, search_names};

/// Writes the documentation of a file, and finds what its names designate.
#[derive(Clone, Copy)]
pub(super) struct Renderer<'d> {
    pub(super) documentation: &'d Documentation,
    pub(super) file: usize,
    /// Structure or enumeration being documented: its members are found by their name.
    pub(super) owner: Option<&'d ItemDoc>,
}

impl<'d> Renderer<'d> {
    pub(super) fn file(&self, page: &mut String) {
        let file = &self.documentation.files[self.file];
        page.push_str(&format!("<section data-group id=\"{}\">\n<h2>{}</h2>\n", escape(&file.id), escape(&file.path)));
        if let Some(doc) = &file.doc {
            self.comment(doc, page);
        }
        if !file.imports.is_empty() {
            let imports: Vec<String> = file
                .imports
                .iter()
                .map(|import| {
                    let target = &self.documentation.files[import.file];
                    format!(
                        "<a href=\"#{}\"><code>{}</code></a>{}",
                        escape(&target.id),
                        escape(&import.alias),
                        if import.is_exported { " (exported)" } else { "" }
                    )
                })
                .collect();
            page.push_str(&format!("<p class=\"imports\">Imports {}</p>\n", imports.join(", ")));
        }
        for &(kind, title) in GROUPS {
            let mut items = items_of(file, kind).peekable();
            if items.peek().is_none() {
                continue;
            }
            page.push_str(&format!("<div data-group>\n<h3>{title}</h3>\n"));
            for item in items {
                self.item(item, page);
            }
            page.push_str("</div>\n");
        }
        page.push_str("</section>\n");
    }

    pub(super) fn item(&self, item: &'d ItemDoc, page: &mut String) {
        let inside = Self { owner: if item.members.is_empty() { self.owner } else { Some(item) }, ..*self };
        let is_member = self.owner.is_some();
        // The members of a structure are found through it.
        let names = if is_member { String::new() } else { format!(" data-names=\"{}\"", search_names(item)) };
        page.push_str(&format!(
            "<article id=\"{id}\"{names}>\n<header><h4><a href=\"#{id}\">{name}</a></h4>",
            id = escape(&item.id),
            name = escape(&item.name)
        ));
        let badge = match (is_member, item.is_public) {
            (true, false) => "private",
            (false, true) => "exported",
            _ => "",
        };
        if !badge.is_empty() {
            page.push_str(&format!("<span class=\"badge\">{badge}</span>"));
        }
        let is_deprecated =
            item.doc.as_ref().is_some_and(|d| d.sections.iter().any(|s| s.kind == SectionKind::Deprecated));
        if is_deprecated {
            page.push_str("<span class=\"badge deprecated\">deprecated</span>");
        }
        page.push_str(&format!("<span class=\"line\">line {}</span></header>\n", item.line));
        page.push_str(&format!("<pre><code>{}</code></pre>\n", inside.highlight(&item.signature)));

        let empty = DocComment::default();
        let doc = item.doc.as_ref().unwrap_or(&empty);
        inside.blocks(&doc.brief, page);
        inside.blocks(&doc.details, page);
        inside.parameters(item, doc, page);
        inside.results(item, doc, page);
        inside.sections(doc, page);

        if item.kind == ItemKind::Enumeration {
            inside.enum_members(item, page);
        } else {
            inside.attributes(item, page);
            for (kind, title) in [
                (ItemKind::Constructor, "Constructors"),
                (ItemKind::Method, "Methods"),
            ] {
                let mut members = item.members.iter().filter(|m| m.kind == kind).peekable();
                if members.peek().is_some() {
                    page.push_str(&format!("<h5>{title}</h5>\n"));
                }
                for member in members {
                    inside.item(member, page);
                }
            }
        }
        page.push_str("</article>\n");
    }

    fn attributes(&self, item: &ItemDoc, page: &mut String) {
        let mut attributes = item.members.iter().filter(|m| m.kind == ItemKind::Attribute).peekable();
        if attributes.peek().is_none() {
            return;
        }
        page.push_str("<h5>Attributes</h5>\n<div class=\"table\"><table>\n");
        for attribute in attributes {
            let mut description = String::new();
            if let Some(doc) = &attribute.doc {
                self.comment(doc, &mut description);
            }
            page.push_str(&format!(
                "<tr id=\"{}\"><td><code>{}</code></td><td>{description}</td></tr>\n",
                escape(&attribute.id),
                self.highlight(&attribute.signature)
            ));
        }
        page.push_str("</table></div>\n");
    }

    fn enum_members(&self, item: &ItemDoc, page: &mut String) {
        page.push_str("<div class=\"table\"><table><tr><th>Member</th><th>Value</th><th>Description</th></tr>\n");
        for member in &item.members {
            let value = member.signature.split_once(" = ").map_or("", |(_, value)| value);
            let mut description = String::new();
            if let Some(doc) = &member.doc {
                self.comment(doc, &mut description);
            }
            page.push_str(&format!(
                "<tr id=\"{}\"><td><code>{}</code></td><td><code>{}</code></td><td>{description}</td></tr>\n",
                escape(&member.id),
                escape(&member.name),
                escape(value)
            ));
        }
        page.push_str("</table></div>\n");
    }

    /// A whole comment, for what has no signature.
    fn comment(&self, doc: &DocComment, page: &mut String) {
        self.blocks(&doc.brief, page);
        self.blocks(&doc.details, page);
        self.named("Parameters", &doc.params, page);
        self.sections(doc, page);
    }

    fn parameters(&self, item: &ItemDoc, doc: &DocComment, page: &mut String) {
        let describe = |param: &ParamDoc| {
            let mut text = String::new();
            let part = doc.param(&param.name);
            if let Some(part) = part {
                self.blocks(&part.text, &mut text);
            }
            if let Some(own) = &param.doc {
                self.comment(own, &mut text);
            }
            text
        };
        let descriptions: Vec<String> = item.params.iter().map(describe).collect();
        if descriptions.iter().any(|d| !d.is_empty()) {
            page.push_str("<h5>Parameters</h5>\n<div class=\"table\"><table>\n");
            for (param, description) in item.params.iter().zip(descriptions) {
                let type_name = if param.is_variadic {
                    format!("{}, any number", self.type_code(&param.type_name))
                } else {
                    self.type_code(&param.type_name)
                };
                let direction = doc
                    .param(&param.name)
                    .and_then(|p| p.direction.as_ref())
                    .map(|d| format!(" <span class=\"badge\">{}</span>", escape(d)))
                    .unwrap_or_default();
                page.push_str(&format!(
                    "<tr><td><code>{}</code>{direction}</td><td>{type_name}</td><td>{description}</td></tr>\n",
                    escape(&param.name)
                ));
            }
            page.push_str("</table></div>\n");
        }
        // What is documented without being a parameter is still shown (and reported).
        let unknown: Vec<NamedPart> =
            doc.params.iter().filter(|d| !item.params.iter().any(|p| p.name == d.name)).cloned().collect();
        self.named("Other parameters", &unknown, page);
    }

    fn results(&self, item: &ItemDoc, doc: &DocComment, page: &mut String) {
        if !doc.returns.is_empty() {
            page.push_str("<h5>Returns</h5>\n");
            if let Some(type_name) = &item.return_type {
                page.push_str(&format!("<p>{}</p>\n", self.type_code(type_name)));
            }
            self.blocks(&doc.returns, page);
        }
        self.named("Returned values", &doc.retvals, page);
        self.named("Throws", &doc.throws, page);
    }

    fn named(&self, title: &str, parts: &[NamedPart], page: &mut String) {
        if parts.is_empty() {
            return;
        }
        page.push_str(&format!("<h5>{title}</h5>\n<div class=\"table\"><table>\n"));
        for part in parts {
            page.push_str(&format!("<tr><td>{}</td><td>", self.code_span(&part.name)));
            self.blocks(&part.text, page);
            page.push_str("</td></tr>\n");
        }
        page.push_str("</table></div>\n");
    }

    fn sections(&self, doc: &DocComment, page: &mut String) {
        for section in &doc.sections {
            let class = match section.kind {
                SectionKind::Note => " note",
                SectionKind::Warning => " warning",
                SectionKind::Deprecated => " deprecated",
                SectionKind::Other => "",
            };
            page.push_str(&format!("<div class=\"callout{class}\"><strong>{}</strong>\n", escape(&section.title)));
            if section.title == "See also"
                && let [Block::Paragraph(text)] = section.text.as_slice()
            {
                page.push_str(&format!("<p>{}</p>\n", self.see(text)));
            } else {
                self.blocks(&section.text, page);
            }
            page.push_str("</div>\n");
        }
    }

    /// `@see add, Vector2.x`: the names become links.
    fn see(&self, text: &str) -> String {
        let parts: Vec<String> = text
            .split(',')
            .map(|part| match self.resolve(part.trim().trim_end_matches('.')) {
                Some(_) => self.code_span(part.trim().trim_end_matches('.')),
                None => self.inline(part.trim()),
            })
            .collect();
        parts.join(", ")
    }

    fn blocks(&self, blocks: &[Block], page: &mut String) {
        for block in blocks {
            match block {
                Block::Paragraph(text) => page.push_str(&format!("<p>{}</p>\n", self.inline(text))),
                Block::Heading(text) => page.push_str(&format!("<h5>{}</h5>\n", self.inline(text))),
                Block::List { ordered, items } => {
                    let tag = if *ordered { "ol" } else { "ul" };
                    let items: String = items.iter().map(|i| format!("<li>{}</li>\n", self.inline(i))).collect();
                    page.push_str(&format!("<{tag}>\n{items}</{tag}>\n"));
                }
                Block::Code { language, text } => {
                    let code = if is_apica_language(language) { self.highlight(text) } else { escape(text) };
                    page.push_str(&format!("<pre><code>{code}</code></pre>\n"));
                }
            }
        }
    }

    fn type_code(&self, type_name: &str) -> String {
        format!("<code>{}</code>", self.highlight(type_name))
    }

    /// `name`, with a link to what it designates.
    fn code_span(&self, text: &str) -> String {
        let code = format!("<code>{}</code>", escape(text));
        match self.resolve(text) {
            Some(id) => format!("<a href=\"#{}\">{code}</a>", escape(id)),
            None => code,
        }
    }

    /// Markdown inside a paragraph: `code`, **bold**, *italic*, [links](url) and addresses.
    /// `name()` and `#name` are links when they name a declaration.
    fn inline(&self, text: &str) -> String {
        let mut result = String::new();
        let mut rest = text;
        let mut previous = ' ';
        while let Some(c) = rest.chars().next() {
            let at_word_start = !previous.is_alphanumeric() && previous != '_';
            if let Some((html, length)) = self.inline_element(rest, at_word_start) {
                result.push_str(&html);
                previous = rest[..length].chars().next_back().unwrap_or(' ');
                rest = &rest[length..];
                continue;
            }
            result.push_str(&escape(&rest[..c.len_utf8()]));
            previous = c;
            rest = &rest[c.len_utf8()..];
        }
        result
    }

    /// The element `text` starts with, and its length.
    fn inline_element(&self, text: &str, at_word_start: bool) -> Option<(String, usize)> {
        let delimited = |delimiter: &str| {
            let inside = text.strip_prefix(delimiter)?;
            let end = inside.find(delimiter)?;
            let content = &inside[..end];
            (!content.trim().is_empty()).then_some((content, end + 2 * delimiter.len()))
        };
        if let Some((code, length)) = delimited("`") {
            return Some((self.code_span(code), length));
        }
        for (delimiter, tag) in [("**", "strong"), ("*", "em")] {
            if let Some((content, length)) = delimited(delimiter)
                && !content.starts_with(' ')
                && !content.ends_with(' ')
            {
                return Some((format!("<{tag}>{}</{tag}>", self.inline(content)), length));
            }
        }
        if let Some((label, after)) = text.strip_prefix('[').and_then(|t| t.split_once("]("))
            && let Some((url, _)) = after.split_once(')')
            && !label.contains('[')
            && is_safe_url(url)
        {
            let length = label.len() + url.len() + 4;
            return Some((format!("<a href=\"{}\">{}</a>", escape(url), self.inline(label)), length));
        }
        if !at_word_start {
            return None;
        }
        if text.starts_with("https://") || text.starts_with("http://") {
            let end = text.find(|c: char| c.is_whitespace() || "<>\"`)".contains(c)).unwrap_or(text.len());
            let url = text[..end].trim_end_matches(['.', ',', ';', ':', '!', '?']);
            return Some((format!("<a href=\"{0}\">{0}</a>", escape(url)), url.len()));
        }
        // `#name`, `name()`, `Alias::name()`, `Structure.method()`.
        let name = text.strip_prefix('#').unwrap_or(text);
        let end = name.find(|c: char| !(c.is_alphanumeric() || "_.:".contains(c))).unwrap_or(name.len());
        let is_call = name[end..].starts_with("()");
        let name = if is_call { &name[..end] } else { name[..end].trim_end_matches(['.', ':']) };
        if name.is_empty() || (!is_call && !text.starts_with('#')) {
            return None;
        }
        let id = self.resolve(name)?;
        let shown = if is_call { format!("{name}()") } else { name.to_string() };
        let length = shown.len() + usize::from(text.starts_with('#'));
        Some((format!("<a href=\"#{}\"><code>{}</code></a>", escape(id), escape(&shown)), length))
    }

    /// Identifier of the declaration that `name` designates in this file: `name`, `name()`,
    /// `Structure.member`, `Alias::name`, or the name of a member of the current structure.
    fn resolve(&self, name: &str) -> Option<&'d str> {
        let name = name.strip_prefix('#').unwrap_or(name);
        let name = name.split('(').next().unwrap_or(name).trim();
        let mut path: Vec<&str> = name.split("::").collect();
        let item_path = path.pop()?.replace('#', ".");
        let (item_name, member_name) = match item_path.split_once('.') {
            Some((item, member)) => (item, Some(member)),
            None => (item_path.as_str(), None),
        };
        if item_name.is_empty() {
            return None;
        }

        if path.is_empty()
            && member_name.is_none()
            && let Some(member) = self.owner.and_then(|o| o.members.iter().find(|m| m.name == item_name))
        {
            return Some(&member.id);
        }
        let files = &self.documentation.files;
        let mut file = self.file;
        for alias in &path {
            file = files[file].imports.iter().find(|i| i.alias == *alias)?.file;
        }
        let find = |file: &'d FileDoc| {
            let item = file.items.iter().find(|i| i.name == item_name && i.kind != ItemKind::Entrypoint)?;
            match member_name {
                Some(member) => item.members.iter().find(|m| m.name == member).map(|m| m.id.as_str()),
                None => Some(item.id.as_str()),
            }
        };
        // A type found by the compiler can come from a file that is not imported here.
        find(&files[file]).or_else(|| if path.is_empty() { files.iter().find_map(find) } else { None })
    }

    /// Apica code in colours, the declarations it uses being links.
    fn highlight(&self, code: &str) -> String {
        let (tokens, context) = tokens_of(code);
        let text = |position: Position| context.source.text_from(position).unwrap_or("");
        let mut result = String::new();
        let mut cursor = 0u32;
        // The code between two tokens: blanks and comments.
        let gap = |from: u32, to: u32, result: &mut String| {
            let mut written = from;
            for comment in context.comments.iter().filter(|c| c.start >= from && c.end <= to) {
                result.push_str(&escape(text(Position::init(written, comment.start))));
                result.push_str(&format!("<span class=\"c\">{}</span>", escape(text(*comment))));
                written = comment.end;
            }
            result.push_str(&escape(text(Position::init(written, to))));
        };

        let mut i = 0;
        while i < tokens.len() {
            let token = tokens[i];
            gap(cursor, token.position.start, &mut result);
            cursor = token.position.end;
            let word = text(token.position);
            let previous = i.checked_sub(1).map(|p| tokens[p].kind);
            let next = tokens.get(i + 1).map(|t| t.kind);

            if token.kind == TokenKind::Identifier {
                // `Alias::Name.member` is one name.
                let mut end = i;
                while matches!(tokens.get(end + 1).map(|t| t.kind), Some(TokenKind::DoubleColon | TokenKind::Dot))
                    && tokens.get(end + 2).is_some_and(|t| t.kind == TokenKind::Identifier)
                {
                    end += 2;
                }
                let name = text(Position::init(token.position.start, tokens[end].position.end));
                let following = tokens.get(end + 1).map(|t| t.kind);
                let is_type = previous == Some(TokenKind::Less)
                    && i >= 2
                    && matches!(tokens[i - 2].kind, TokenKind::Struct | TokenKind::Enum);
                let is_declared = matches!(
                    previous,
                    Some(TokenKind::Func | TokenKind::Var | TokenKind::Const | TokenKind::Struct | TokenKind::Enum)
                );
                let is_call = following == Some(TokenKind::LeftParenthesis);
                if !is_declared
                    && word != CONSTRUCTOR_KEYWORD
                    && previous != Some(TokenKind::Dot)
                    && (is_type || is_call || end > i)
                    && let Some(id) = self.resolve(name)
                {
                    let class = if is_call { "f" } else { "t" };
                    result.push_str(&format!("<a class=\"{class}\" href=\"#{}\">{}</a>", escape(id), escape(name)));
                    cursor = tokens[end].position.end;
                    i = end + 1;
                    continue;
                }
                let is_visibility = matches!(word, PUBLIC_KEYWORD | PRIVATE_KEYWORD)
                    && matches!(next, Some(TokenKind::Func | TokenKind::Var | TokenKind::Const));
                let class = if is_visibility || (word == CONSTRUCTOR_KEYWORD && next == Some(TokenKind::LeftParenthesis)) {
                    "k"
                } else if next == Some(TokenKind::LeftParenthesis) || previous == Some(TokenKind::Entrypoint) {
                    "f"
                } else if is_type
                    || matches!(previous, Some(TokenKind::Struct | TokenKind::Enum))
                    || is_builtin_type_name(word)
                    || (word == BUILTIN_PACKAGE_NAME && next == Some(TokenKind::DoubleColon))
                {
                    "t"
                } else {
                    ""
                };
                push_span(class, word, &mut result);
            } else {
                let class = match token.kind {
                    TokenKind::String | TokenKind::RawString | TokenKind::FormattedString | TokenKind::Character => "s",
                    TokenKind::Integer
                    | TokenKind::Decimal
                    | TokenKind::Binary
                    | TokenKind::Octal
                    | TokenKind::Hexadecimal
                    | TokenKind::True
                    | TokenKind::False
                    | TokenKind::Null => "n",
                    TokenKind::Struct | TokenKind::Enum if next == Some(TokenKind::Less) => "t",
                    _ if lookup_keyword(word).is_some() => "k",
                    _ => "",
                };
                push_span(class, word, &mut result);
            }
            i += 1;
        }
        gap(cursor, code.len() as u32, &mut result);
        result
    }
}

fn push_span(class: &str, text: &str, result: &mut String) {
    if class.is_empty() {
        result.push_str(&escape(text));
    } else {
        result.push_str(&format!("<span class=\"{class}\">{}</span>", escape(text)));
    }
}

/// Addresses a link can have: the web, a mail, or a place relative to the page.
fn is_safe_url(url: &str) -> bool {
    if url.is_empty() || url.contains(char::is_whitespace) {
        return false;
    }
    match url.split_once(':') {
        Some((scheme, _)) if !scheme.contains(['/', '?', '#']) => {
            matches!(scheme.to_ascii_lowercase().as_str(), "http" | "https" | "mailto")
        }
        _ => true,
    }
}
