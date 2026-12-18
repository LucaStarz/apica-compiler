//! The outline of a document.

use crate::nodes::compound::NodeCompound;
use crate::nodes::node::NodeContent;
use crate::utils::position::Position;
use crate::utils::source::SourceText;
use crate::utils::token::{Token, TokenKind};
use super::document::OutlineItem;

/// End offset of the `}` closing the block that starts at or after `from`.
fn block_end(tokens: &[Token], from: u32) -> Option<u32> {
    let mut depth = 0u32;
    for tok in tokens.iter().filter(|t| t.position.start >= from) {
        match tok.kind {
            TokenKind::LeftBrace => depth += 1,
            TokenKind::RightBrace => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return Some(tok.position.end);
                }
            }
            _ => {}
        }
    }
    None
}

/// Builds the document outline from the top-level declarations of the AST.
pub(super) fn build_outline(root: &NodeCompound, source: &SourceText, tokens: &[Token]) -> Vec<OutlineItem> {
    let text = |pos: Position| source.text_from(pos).unwrap_or("").to_string();
    let mut items = Vec::new();

    // The static attributes precede the declaration of their structure.
    let mut statics = Vec::new();
    for node in &root.nodes {
        let pos = node.position;
        if let NodeContent::VarConstDecl(decl) = &node.content
            && let Some(member) = &decl.member
        {
            statics.push(OutlineItem {
                name: member.member_name.clone(),
                detail: if decl.is_const { "static const" } else { "static var" }.to_string(),
                kind: if decl.is_const { super::symbol_kind::CONSTANT } else { super::symbol_kind::FIELD },
                range: pos,
                selection: pos,
                children: Vec::new(),
            });
        }
        match &node.content {
            NodeContent::Specifications(specs) => {
                let end = block_end(tokens, pos.start).unwrap_or(pos.end);
                let children = specs
                    .specs
                    .iter()
                    .filter_map(|spec| match &spec.content {
                        NodeContent::Data(data) => Some(OutlineItem {
                            name: data.specification.source_name().unwrap_or("?").to_string(),
                            detail: String::new(),
                            kind: super::symbol_kind::PROPERTY,
                            range: spec.position,
                            selection: spec.position,
                            children: Vec::new(),
                        }),
                        _ => None,
                    })
                    .collect();
                items.push(OutlineItem {
                    name: "specs".to_string(),
                    detail: String::new(),
                    kind: super::symbol_kind::NAMESPACE,
                    range: Position::init(pos.start, end),
                    selection: pos,
                    children,
                });
            }
            NodeContent::FunctionDecl(decl) => {
                let end = decl.body.position.end.max(pos.end);
                let params: Vec<String> = decl
                    .params
                    .iter()
                    .map(|p| {
                        let mut buf = Vec::new();
                        let _ = p.param_type.format(&mut buf);
                        format!("{}: {}", p.name, String::from_utf8_lossy(&buf))
                    })
                    .collect();
                let kind = match decl.member.as_ref().map(|m| m.kind) {
                    Some(crate::nodes::declarations::structure::MemberKind::Constructor) => super::symbol_kind::CONSTRUCTOR,
                    Some(crate::nodes::declarations::structure::MemberKind::Method | crate::nodes::declarations::structure::MemberKind::Static) => super::symbol_kind::METHOD,
                    None => super::symbol_kind::FUNCTION,
                };
                items.push(OutlineItem {
                    name: crate::nodes::declarations::structure::display_name(&decl.name),
                    detail: format!("({})", params.join(", ")),
                    kind,
                    range: Position::init(pos.start, end),
                    selection: pos,
                    children: Vec::new(),
                });
            }
            NodeContent::StructDecl(decl) => {
                let end = block_end(tokens, pos.start).unwrap_or(pos.end);
                let children = decl
                    .fields
                    .iter()
                    .map(|field| {
                        let mut buf = Vec::new();
                        let _ = field.field_type.format(&mut buf);
                        OutlineItem {
                            name: field.name.clone(),
                            detail: String::from_utf8_lossy(&buf).into_owned(),
                            kind: super::symbol_kind::FIELD,
                            range: field.position,
                            selection: field.position,
                            children: Vec::new(),
                        }
                    });
                let children = statics.drain(..).chain(children).collect();
                items.push(OutlineItem {
                    name: decl.name.clone(),
                    detail: "struct".to_string(),
                    kind: super::symbol_kind::STRUCT,
                    range: Position::init(pos.start, end),
                    selection: pos,
                    children,
                });
            }
            NodeContent::EnumDecl(decl) => {
                let end = block_end(tokens, pos.start).unwrap_or(pos.end);
                let children = decl
                    .members
                    .iter()
                    .map(|member| OutlineItem {
                        name: member.name.clone(),
                        detail: String::new(),
                        kind: super::symbol_kind::ENUM_MEMBER,
                        range: member.position,
                        selection: member.position,
                        children: Vec::new(),
                    })
                    .collect();
                items.push(OutlineItem {
                    name: decl.name.clone(),
                    detail: "enum".to_string(),
                    kind: super::symbol_kind::ENUM,
                    range: Position::init(pos.start, end),
                    selection: pos,
                    children,
                });
            }
            NodeContent::Entrypoint(entry) => {
                let end = entry.body.position.end.max(pos.end);
                items.push(OutlineItem {
                    name: format!("entry {}", text(pos)),
                    detail: String::new(),
                    kind: super::symbol_kind::EVENT,
                    range: Position::init(pos.start, end),
                    selection: pos,
                    children: Vec::new(),
                });
            }
            NodeContent::GlobalScope(global) => {
                if let NodeContent::VarConstDecl(decl) = &global.contained.content {
                    let name_pos = global.contained.position;
                    items.push(OutlineItem {
                        name: decl.name.clone(),
                        detail: if decl.is_const { "global const" } else { "global var" }
                            .to_string(),
                        kind: if decl.is_const {
                            super::symbol_kind::CONSTANT
                        } else {
                            super::symbol_kind::VARIABLE
                        },
                        range: Position::init(pos.start, name_pos.end),
                        selection: name_pos,
                        children: Vec::new(),
                    });
                }
            }
            _ => {}
        }
    }
    items
}
