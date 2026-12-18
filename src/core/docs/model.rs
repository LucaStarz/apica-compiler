//! What the documentation of a program shows: its files, their declarations and the comments
//! that document them.

use crate::core::docs::comment::{Comments, DocComment};
use crate::core::syntax::lexer::Lexer;
use crate::core::program::{Module, Program, ProgramAnalysis};
use crate::nodes::declarations::data::NodeDataContent;
use crate::nodes::declarations::func_decl::{FunctionParam, NodeFunctionDeclaration};
use crate::nodes::declarations::structure::{
    CONSTRUCTOR_KEYWORD, MemberKind, NodeStructDeclaration, PRIVATE_KEYWORD, PUBLIC_KEYWORD, STATIC_KEYWORD,
};
use crate::nodes::declarations::var_const_decl::NodeVarConstDeclaration;
use crate::nodes::node::{Node, NodeContent};
use crate::utils::context::Context;
use crate::utils::diagnostic::{Diagnostic, Severity};
use crate::utils::position::Position;
use crate::utils::token::{Token, TokenKind};
use crate::utils::type_spec::TypeSpec;
use apica_common::bytecodes::SpecificationBytecode;

/// Longest value shown in a signature; a longer one is cut.
const MAX_VALUE_LENGTH: usize = 100;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ItemKind {
    Structure,
    Enumeration,
    Function,
    Constant,
    Variable,
    Entrypoint,
    Constructor,
    Method,
    Attribute,
    EnumMember,
}

#[derive(Debug, Clone)]
pub struct ParamDoc {
    pub name: String,
    /// Type as it is written; the one of each value for a variadic parameter.
    pub type_name: String,
    pub is_variadic: bool,
    pub default: Option<String>,
    pub doc: Option<DocComment>,
}

#[derive(Debug, Clone)]
pub struct ItemDoc {
    pub kind: ItemKind,
    pub name: String,
    /// Identifier of the item in the page.
    pub id: String,
    pub line: u32,
    /// Usable from other files, or from outside its structure.
    pub is_public: bool,
    /// Code of the declaration, without its body.
    pub signature: String,
    pub doc: Option<DocComment>,
    pub params: Vec<ParamDoc>,
    pub return_type: Option<String>,
    pub members: Vec<ItemDoc>,
}

#[derive(Debug, Clone)]
pub struct ImportDoc {
    pub alias: String,
    pub is_exported: bool,
    /// Index of the file in [`Documentation::files`].
    pub file: usize,
}

#[derive(Debug, Clone)]
pub struct FileDoc {
    pub path: String,
    pub id: String,
    pub doc: Option<DocComment>,
    pub imports: Vec<ImportDoc>,
    pub items: Vec<ItemDoc>,
}

#[derive(Debug, Clone)]
pub struct Documentation {
    pub title: String,
    /// Fields of the `specs` block, in order.
    pub specs: Vec<(String, String)>,
    /// The main file first, then the files it imports.
    pub files: Vec<FileDoc>,
}

impl Documentation {
    /// Reads the documentation of an analyzed program.
    pub fn of_program(program: &Program, analysis: &ProgramAnalysis) -> Self {
        // The files are loaded dependencies first.
        let count = program.modules.len();
        let files: Vec<FileDoc> = program
            .modules
            .iter()
            .rev()
            .map(|module| {
                let collector = Collector::new(module, program, analysis);
                let mut imports: Vec<ImportDoc> = module
                    .imports
                    .iter()
                    .filter_map(|(alias, &(target, is_exported))| {
                        Some(ImportDoc { alias: alias.clone(), is_exported, file: count - 1 - target? })
                    })
                    .collect();
                imports.sort_by(|a, b| a.alias.cmp(&b.alias));
                FileDoc {
                    path: module.display_path.clone(),
                    id: collector.file_id.clone(),
                    doc: collector.comments().of_file(),
                    imports,
                    items: collector.items(),
                }
            })
            .collect();

        let specs = specifications(program.main());
        let title = specs
            .iter()
            .find(|(name, _)| name == "title")
            .map(|(_, value)| value.clone())
            .filter(|t| !t.is_empty())
            .unwrap_or_else(|| program.main().display_path.clone());
        Self { title, specs, files }
    }
}

/// Reports, on each declaration of `module`, the documentation that does not match it.
pub fn check_documentation(module: &mut Module) {
    let mut problems = Vec::new();
    {
        let comments = Comments::new(&module.context.source, &module.context.comments);
        for node in &module.root.nodes {
            let NodeContent::FunctionDecl(decl) = &node.content else {
                continue;
            };
            let Some(doc) = comments.of_declaration(node.position) else {
                continue;
            };
            for (i, part) in doc.params.iter().enumerate() {
                if !decl.params.iter().any(|p| p.name == part.name) {
                    problems.push((node.position, format!("`@param {}` is not a parameter of `{}`", part.name, name_of(decl))));
                } else if doc.params[..i].iter().any(|p| p.name == part.name) {
                    problems.push((node.position, format!("`@param {}` is written twice", part.name)));
                }
            }
            let is_constructor = decl.member.as_ref().is_some_and(|m| m.kind == MemberKind::Constructor);
            if !doc.returns.is_empty() && (decl.return_type.is_none() || is_constructor) {
                problems.push((node.position, format!("`@return` documents `{}`, which returns nothing", name_of(decl))));
            }
        }
    }
    for (position, message) in problems {
        module.context.diagnostic_bag.add_diagnostic(Diagnostic {
            severity: Severity::Warning,
            message,
            position: Some(position),
            related: Vec::new(),
        });
    }
}

/// Documentation in Markdown of the top-level items of `module`, by name.
pub fn markdown_by_item(module: &Module) -> Vec<(String, String)> {
    let comments = Comments::new(&module.context.source, &module.context.comments);
    module
        .root
        .nodes
        .iter()
        .filter_map(|node| {
            let name = match &node.content {
                NodeContent::FunctionDecl(decl) if decl.member.is_none() => &decl.name,
                NodeContent::VarConstDecl(decl) if decl.member.is_none() => &decl.name,
                NodeContent::EnumDecl(decl) => &decl.name,
                NodeContent::StructDecl(decl) => &decl.name,
                _ => return None,
            };
            Some((name.clone(), comments.of_declaration(node.position)?.to_markdown()))
        })
        .collect()
}

/// Name of a function, or of a constructor or method, as it is written.
fn name_of(decl: &NodeFunctionDeclaration) -> &str {
    decl.member.as_ref().map_or(&decl.name, |m| &m.member_name)
}

fn specifications(module: &Module) -> Vec<(String, String)> {
    let mut specs = Vec::new();
    for node in &module.root.nodes {
        let NodeContent::Specifications(block) = &node.content else {
            continue;
        };
        for spec in &block.specs {
            let NodeContent::Data(data) = &spec.content else {
                continue;
            };
            let Some(name) = SpecificationBytecode::source_name(data.specification) else {
                continue;
            };
            let value = match &data.content {
                NodeDataContent::String(text) => text.to_string(),
                NodeDataContent::Bool(value) => value.to_string(),
                NodeDataContent::UnsignedInteger(value) => value.to_string(),
            };
            specs.push((name.to_string(), value));
        }
    }
    specs
}

pub fn type_text(spec: &TypeSpec) -> String {
    let mut buffer = Vec::new();
    let _ = spec.format(&mut buffer);
    String::from_utf8_lossy(&buffer).into_owned()
}

/// Tokens of `code`, errors ignored.
pub fn tokens_of(code: &str) -> (Vec<Token>, Context) {
    let mut context = Context::init(code);
    let mut tokens = Vec::new();
    let mut lexer = Lexer::init(&mut context);
    loop {
        let token = lexer.lex();
        if token.kind == TokenKind::EndOfFile {
            break;
        }
        tokens.push(token);
    }
    (tokens, context)
}

struct Collector<'p> {
    module: &'p Module,
    program: &'p Program,
    analysis: &'p ProgramAnalysis,
    tokens: Vec<Token>,
    file_id: String,
}

impl<'p> Collector<'p> {
    fn new(module: &'p Module, program: &'p Program, analysis: &'p ProgramAnalysis) -> Self {
        Self {
            module,
            program,
            analysis,
            tokens: tokens_of(&module.context.source.source).0,
            file_id: slug(&module.display_path),
        }
    }

    fn comments(&self) -> Comments<'p> {
        Comments::new(&self.module.context.source, &self.module.context.comments)
    }

    fn items(&self) -> Vec<ItemDoc> {
        let mut items: Vec<ItemDoc> = Vec::new();
        // The static attributes precede the declaration of their structure.
        let mut statics = Vec::new();
        for node in &self.module.root.nodes {
            match &node.content {
                NodeContent::VarConstDecl(decl) if decl.member.is_some() => statics.push((decl, node.position)),
                NodeContent::StructDecl(decl) => {
                    let mut item = self.structure(decl, node.position);
                    for (attribute, position) in statics.drain(..) {
                        let mut doc = self.variable(attribute, position);
                        doc.id = format!("{}.{}", item.id, doc.name);
                        item.members.push(doc);
                    }
                    items.push(item);
                }
                NodeContent::EnumDecl(decl) => {
                    let values = self.analysis.enums.get(&format!("{}{}", self.module.prefix, decl.name));
                    let mut item = self.item(ItemKind::Enumeration, &decl.name, node.position, decl.is_exported);
                    item.signature = format!("{}enum {}", export_keyword(decl.is_exported), decl.name);
                    for member in &decl.members {
                        let mut doc = self.item(ItemKind::EnumMember, &member.name, member.position, true);
                        doc.id = format!("{}.{}", item.id, member.name);
                        let value = values.and_then(|v| v.member(&member.name)).map(|m| m.value);
                        doc.signature = match value {
                            Some(value) => format!("{} = {value}", member.name),
                            None => member.name.clone(),
                        };
                        item.members.push(doc);
                    }
                    items.push(item);
                }
                NodeContent::FunctionDecl(decl) => match &decl.member {
                    // The members follow the declaration of their structure.
                    Some(member) => {
                        let owner = items
                            .iter_mut()
                            .rfind(|i| i.kind == ItemKind::Structure && i.name == member.struct_name);
                        if let Some(owner) = owner {
                            let function = self.function(decl, node.position, Some(&owner.id));
                            owner.members.push(function);
                        }
                    }
                    None => items.push(self.function(decl, node.position, None)),
                },
                NodeContent::Entrypoint(entry) => {
                    let name = self.source_text(node.position);
                    let mut item = self.item(ItemKind::Entrypoint, name, node.position, false);
                    item.id = format!("{}.entry-{name}", self.file_id);
                    item.signature = format!("entry {name}");
                    items.push(item);
                    self.globals(&entry.body, true, &mut items);
                }
                _ => self.globals(node, false, &mut items),
            }
        }
        items
    }

    /// The variables and constants of a declaration; only those written with `global` in the
    /// body of an entrypoint.
    fn globals(&self, node: &Node, in_body: bool, items: &mut Vec<ItemDoc>) {
        match &node.content {
            NodeContent::VarConstDecl(decl) if !in_body => items.push(self.variable(decl, node.position)),
            NodeContent::GlobalScope(scope) => self.globals(&scope.contained, false, items),
            NodeContent::Compound(block) => {
                for child in &block.nodes {
                    self.globals(child, in_body, items);
                }
            }
            _ => {}
        }
    }

    fn item(&self, kind: ItemKind, name: &str, position: Position, is_public: bool) -> ItemDoc {
        ItemDoc {
            kind,
            name: name.to_string(),
            id: format!("{}.{name}", self.file_id),
            line: self.module.context.source.line_at_offset(position.start) + 1,
            is_public,
            signature: String::new(),
            doc: self.comments().of_declaration(position),
            params: Vec::new(),
            return_type: None,
            members: Vec::new(),
        }
    }

    fn structure(&self, decl: &NodeStructDeclaration, position: Position) -> ItemDoc {
        let mut item = self.item(ItemKind::Structure, &decl.name, position, decl.is_exported);
        item.signature = format!("{}struct {}", export_keyword(decl.is_exported), decl.name);
        for field in &decl.fields {
            let mut doc = self.item(ItemKind::Attribute, &field.name, field.position, field.is_public);
            doc.id = format!("{}.{}", item.id, field.name);
            doc.signature = format!(
                "{} {} {}: {}",
                visibility_keyword(field.is_public),
                if field.is_const { "const" } else { "var" },
                field.name,
                type_text(&field.field_type)
            );
            if field.default_value.is_some() {
                doc.signature.push_str(&self.value_suffix(field.position));
            }
            item.members.push(doc);
        }
        item
    }

    fn variable(&self, decl: &NodeVarConstDeclaration, position: Position) -> ItemDoc {
        let (kind, name, is_public) = match &decl.member {
            Some(member) => (ItemKind::Attribute, &member.member_name, member.is_public),
            None if decl.is_const => (ItemKind::Constant, &decl.name, decl.is_exported),
            None => (ItemKind::Variable, &decl.name, decl.is_exported),
        };
        let mut item = self.item(kind, name, position, is_public);
        let type_name = match (&decl.value_type, &decl.expression) {
            (Some(spec), _) => type_text(spec),
            (None, Some(value)) => self.inferred_type(value),
            (None, None) => "any".to_string(),
        };
        item.signature = format!(
            "{}{} {name}: {type_name}",
            match &decl.member {
                Some(member) => format!("{} {STATIC_KEYWORD} ", visibility_keyword(member.is_public)),
                None => export_keyword(decl.is_exported).to_string(),
            },
            if decl.is_const { "const" } else { "var" },
        );
        if decl.expression.is_some() {
            item.signature.push_str(&self.value_suffix(position));
        }
        item
    }

    /// Type of an analyzed value, with the names of the source.
    fn inferred_type(&self, value: &Node) -> String {
        let mut text = value.effective().info.associated_type.to_string();
        for module in self.program.modules.iter().filter(|m| !m.prefix.is_empty()) {
            text = text.replace(&module.prefix, "");
        }
        text
    }

    fn function(&self, decl: &NodeFunctionDeclaration, position: Position, owner: Option<&str>) -> ItemDoc {
        let member = decl.member.as_deref();
        let is_constructor = member.is_some_and(|m| m.kind == MemberKind::Constructor);
        let kind = match member {
            None => ItemKind::Function,
            Some(_) if is_constructor => ItemKind::Constructor,
            Some(_) => ItemKind::Method,
        };
        let name = name_of(decl);
        let mut item = self.item(kind, name, position, member.map_or(decl.is_exported, |m| m.is_public));
        if let Some(owner) = owner {
            item.id = if is_constructor {
                format!("{owner}.{CONSTRUCTOR_KEYWORD}-{}", decl.params.len())
            } else {
                format!("{owner}.{name}")
            };
        }
        item.params = decl.params.iter().map(|p| self.parameter(p)).collect();
        if !is_constructor {
            item.return_type = decl.return_type.as_ref().map(type_text);
        }

        let keyword = match member {
            None => format!("{}func ", export_keyword(decl.is_exported)),
            Some(_) if is_constructor => String::new(),
            Some(m) => format!(
                "{} {}func ",
                visibility_keyword(m.is_public),
                if m.kind == MemberKind::Static { "static " } else { "" }
            ),
        };
        let params: Vec<String> = item
            .params
            .iter()
            .map(|p| {
                let value = p.default.as_ref().map(|d| format!(" = {d}")).unwrap_or_default();
                if p.is_variadic {
                    format!("{}<{}>", p.name, p.type_name)
                } else {
                    format!("{}: {}{value}", p.name, p.type_name)
                }
            })
            .collect();
        let result = item.return_type.as_ref().map(|t| format!(": {t}")).unwrap_or_default();
        let on_one_line = format!("{keyword}{name}({}){result}", params.join(", "));
        item.signature = if on_one_line.chars().count() > 90 && params.len() > 1 {
            format!("{keyword}{name}(\n    {},\n){result}", params.join(",\n    "))
        } else {
            on_one_line
        };
        item
    }

    fn parameter(&self, param: &FunctionParam) -> ParamDoc {
        ParamDoc {
            name: param.name.clone(),
            type_name: type_text(&param.param_type),
            is_variadic: param.is_variadic,
            default: param.default_value.as_ref().and_then(|_| self.value_after(param.position)),
            doc: self.comments().of_declaration(param.position),
        }
    }

    fn source_text(&self, position: Position) -> &'p str {
        self.module.context.source.text_from(position).unwrap_or("")
    }

    fn value_suffix(&self, name: Position) -> String {
        self.value_after(name).map(|v| format!(" = {v}")).unwrap_or_default()
    }

    /// Source of the value given to the declaration whose name is at `name`, on one line.
    fn value_after(&self, name: Position) -> Option<String> {
        let start = self.tokens.partition_point(|t| t.position.start < name.end);
        let equals = start + self.tokens[start..].iter().position(|t| t.kind == TokenKind::Equals)?;
        let mut depth = 0u32;
        let mut text = String::new();
        let mut previous_end = None;
        for token in &self.tokens[equals + 1..] {
            match token.kind {
                TokenKind::LeftParenthesis | TokenKind::LeftBracket | TokenKind::LeftBrace => depth += 1,
                TokenKind::RightParenthesis | TokenKind::RightBracket | TokenKind::RightBrace if depth > 0 => depth -= 1,
                TokenKind::RightParenthesis
                | TokenKind::RightBracket
                | TokenKind::RightBrace
                | TokenKind::Comma
                | TokenKind::SemiColon
                    if depth == 0 =>
                {
                    break;
                }
                // A value can start on the next line.
                TokenKind::NewLine if depth == 0 && !text.is_empty() => break,
                TokenKind::NewLine => continue,
                _ => {}
            }
            if previous_end.is_some_and(|end| end != token.position.start) {
                text.push(' ');
            }
            text.push_str(self.source_text(token.position));
            previous_end = Some(token.position.end);
        }
        if text.chars().count() > MAX_VALUE_LENGTH || text.contains('\n') {
            let line = text.lines().next().unwrap_or("");
            text = line.chars().take(MAX_VALUE_LENGTH).collect::<String>().trim_end().to_string() + "…";
        }
        (!text.is_empty()).then_some(text)
    }
}

fn visibility_keyword(is_public: bool) -> &'static str {
    if is_public { PUBLIC_KEYWORD } else { PRIVATE_KEYWORD }
}

fn export_keyword(is_exported: bool) -> &'static str {
    if is_exported { "export " } else { "" }
}

/// `src/main.apc` → `src-main-apc`.
fn slug(path: &str) -> String {
    path.chars().map(|c| if c.is_alphanumeric() || c == '_' { c } else { '-' }).collect()
}
