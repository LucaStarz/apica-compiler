//! Documentation comments: finding the one of a declaration, and reading its commands.
//!
//! A comment documents what follows when it is right above it (`/** … */`, `/*! … */`,
//! `///`, `//!`), and what precedes when it starts with `<` (`///<`, `/**< … */`…). Ordinary
//! `//` comments right above a declaration are used when it has no documentation comment.

mod blocks;
mod lookup;
mod reader;

pub use blocks::{blocks_to_markdown, is_apica_language};
pub use lookup::Comments;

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

#[cfg(test)]
mod tests;
