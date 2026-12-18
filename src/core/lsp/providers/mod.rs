//! Hover, completion, signature help and semantic tokens.

mod completion;
mod hover;
mod semantic_tokens;
mod signatures;

use super::DocumentState;
use crate::core::analyzer::BUILTIN_ENUM_NAMES;
use crate::utils::position::Position;

pub use completion::compute_completion;
pub use hover::compute_hover;
pub use semantic_tokens::compute_semantic_tokens;
pub use signatures::compute_signature_help;

fn is_ident_byte(c: u8) -> bool {
    c.is_ascii_alphanumeric() || c == b'_' || c >= 0x80
}

/// Documentation of the declaration at `position`, in Markdown. The one of a parameter can be
/// next to it or in the `@param` of its function.
fn doc_comment(doc: &DocumentState, position: Position) -> Option<String> {
    doc.documentation(position).map(|d| d.to_markdown())
}

/// Documentation of `alias::name`, declared in an imported file.
fn imported_doc(doc: &DocumentState, alias: &str, name: &str) -> Option<String> {
    doc.imported_docs.get(alias)?.get(name).cloned()
}

/// Full name of the builtin enumeration written `short` inside the `APICA` package
/// (`Key` → `APICA::Key`).
fn builtin_enum_name(short: &str) -> Option<&'static str> {
    BUILTIN_ENUM_NAMES.iter().copied().find(|name| builtin_enum_short_name(name) == short)
}

/// `Key` for `APICA::Key`.
fn builtin_enum_short_name(name: &str) -> &str {
    name.rsplit("::").next().unwrap_or(name)
}

fn utf16_len(s: &str) -> usize {
    s.encode_utf16().count()
}
