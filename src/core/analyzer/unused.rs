//! What is declared and never used.

use std::collections::HashSet;
use crate::nodes::compound::NodeCompound;
use crate::nodes::declarations::structure::{MEMBER_SEPARATOR, display_name};
use crate::nodes::node::{Node, NodeContent};
use crate::utils::position::Position;
use super::Analyzer;

impl<'a> Analyzer<'a> {
    pub(super) fn propagate_function_usage(&mut self) {
        let mut queue: Vec<String> = self
            .functions
            .values()
            .filter(|f| f.used)
            .map(|f| f.name.clone())
            .collect();

        while let Some(caller_name) = queue.pop() {
            let callees: Vec<String> = self
                .functions
                .get(&caller_name)
                .map(|f| f.callees.iter().cloned().collect())
                .unwrap_or_default();

            for callee in callees {
                if let Some(target) = self.functions.get_mut(&callee)
                    && !target.used {
                        target.used = true;
                        queue.push(callee);
                    }
            }
        }
    }

    /// Reports the unused top-level declarations of the current module. Exported ones
    /// are the module's interface and are never reported.
    pub(super) fn report_unused_globals_and_functions(&mut self) {
        let exports = self.module_states[self.current_module].exports.clone();
        let mut unused_globals: Vec<(Position, String, bool)> = self.scopes[self.global_scope]
            .symbols
            .values()
            .filter(|s| !s.used && !s.name.starts_with('_') && !exports.contains(&s.name))
            .map(|s| (s.position, s.name.clone(), s.is_const))
            .collect();
        unused_globals.sort_by_key(|(pos, _, _)| pos.start);

        for (pos, name, is_const) in unused_globals {
            if name.contains(MEMBER_SEPARATOR) {
                continue;
            }
            let kind = if is_const { "constant" } else { "variable" };
            self.report_warning(pos, format!("Unused global {kind} `{name}`"));
        }

        let mut unmutated_globals: Vec<(Position, String)> = self.scopes[self.global_scope]
            .symbols
            .values()
            .filter(|s| !s.is_const && s.used && !s.mutated && !s.name.starts_with('_'))
            .filter(|s| !s.name.split_once(MEMBER_SEPARATOR).is_some_and(|(_, member)| member.starts_with('_')))
            .map(|s| (s.position, s.name.clone()))
            .collect();
        unmutated_globals.sort_by_key(|(pos, _)| pos.start);

        for (pos, name) in unmutated_globals {
            self.report_warning(
                pos,
                format!(
                    "{} `{}` is never mutated; consider declaring it as `const`",
                    if name.contains(MEMBER_SEPARATOR) { "Static attribute" } else { "Global variable" },
                    display_name(&name)
                ),
            );
        }

        let prefix = self.modules[self.current_module].prefix.clone();
        let mut unused_funcs: Vec<(Position, String)> = self
            .functions
            .values()
            .filter(|f| {
                let Some(plain) = f.name.strip_prefix(prefix.as_str()) else {
                    return false;
                };
                !f.used
                    && !plain.contains("::")
                    && !plain.starts_with('_')
                    && !plain.contains(crate::nodes::declarations::structure::MEMBER_SEPARATOR)
                    && !exports.contains(plain)
            })
            .map(|f| (f.position, Self::plain_name(&f.name).to_string()))
            .collect();
        unused_funcs.sort_by_key(|(pos, _)| pos.start);

        for (pos, name) in unused_funcs {
            self.report_warning(pos, format!("Unused function `{name}`"));
        }
    }

    /// Reports what the functions and the structures of the current module declare for nothing:
    /// parameters, and private attributes and methods.
    /// Warns about the members of the enumerations of the current file that nothing names. An
    /// exported enumeration is left alone: other files can use its members.
    pub(super) fn report_unused_enum_members(&mut self) {
        let module = self.current_module;
        let prefix = self.modules[module].prefix.clone();
        let mut unused = Vec::new();
        for (key, enumeration) in &self.enums {
            let Some(plain) = key.strip_prefix(prefix.as_str()).filter(|plain| !plain.contains("::")) else {
                continue;
            };
            // A value converted at run time (`n as enum<Name>`) can be any member.
            if enumeration.position.is_none() || self.is_exported(module, plain) || self.enum_checkers.contains(key) {
                continue;
            }
            for member in &enumeration.members {
                if !member.name.starts_with('_')
                    && !self.used_enum_members.contains(&format!("{key}.{}", member.name))
                    && let Some(position) = member.position
                {
                    let kind = if enumeration.is_flag { "flag" } else { "enumeration" };
                    unused.push((position, format!("Unused member `{}` of {kind} `{plain}`", member.name)));
                }
            }
        }
        unused.sort_by_key(|(position, _)| position.start);
        for (position, message) in unused {
            self.report_warning(position, message);
        }
    }

    pub(super) fn report_unused_parameters_and_members(&mut self) {
        let module = self.current_module;
        let mut unused: Vec<(Position, String)> = self
            .unused_parameters
            .iter()
            .filter(|(k, function, ..)| *k == module && !self.functions_as_values.contains(function))
            .map(|(_, _, position, name)| (*position, format!("Unused parameter `{name}`")))
            .collect();

        let called: HashSet<&String> = self.functions.values().flat_map(|function| &function.callees).collect();
        let is_called = |key: &String| called.contains(key) || self.functions.get(key).is_some_and(|f| f.used);
        let prefix = &self.modules[module].prefix;
        let is_local = |name: &str| name.strip_prefix(prefix.as_str()).is_some_and(|plain| !plain.contains("::"));
        for symbol in self.structs.values().filter(|symbol| is_local(&symbol.name)) {
            let attributes = symbol
                .fields
                .iter()
                .filter(|field| !field.is_public)
                .filter(|field| !self.used_attributes.contains(&format!("{}.{}", symbol.name, field.name)))
                .map(|field| (field.position, "attribute", &field.name));
            let methods = symbol
                .methods
                .iter()
                .filter(|method| !method.is_public && !is_called(&method.function_key))
                .map(|method| (method.position, "method", &method.name));
            let statics = symbol
                .statics
                .iter()
                .filter(|member| {
                    !member.is_public
                        && match member.is_function {
                            true => !is_called(&member.key),
                            false => self.lookup_symbol(&self.name_here(&member.key)).is_some_and(|s| !s.used),
                        }
                })
                .map(|member| {
                    (member.position, if member.is_function { "static method" } else { "static attribute" }, &member.name)
                });
            for (position, kind, name) in attributes.chain(methods).chain(statics).filter(|(.., name)| !name.starts_with('_')) {
                unused.push((position, format!("Unused private {kind} `{name}` of `{}`", symbol.plain_name())));
            }
        }
        unused.sort_by_key(|(position, _)| position.start);
        for (position, message) in unused {
            self.report_warning(position, message);
        }
    }

    pub(super) fn mark_unused_declarations(&self, compound: &mut NodeCompound) {
        for node in &mut compound.nodes {
            self.mark_unused_node(node);
        }
    }

    fn mark_unused_node(&self, node: &mut Node) {
        match &mut node.content {
            NodeContent::VarConstDecl(decl) => {
                // A declaration may already be left out (see `simplify`).
                if let Some(sym) = self.find_symbol_by_position(&decl.name, node.position) {
                    decl.is_used &= sym.used;
                }
            }
            NodeContent::FunctionDecl(decl) => {
                decl.is_used = self.emitted_functions.contains(&decl.func_index);
                if decl.is_used {
                    self.mark_unused_node(&mut decl.body);
                }
            }
            NodeContent::Compound(c) => self.mark_unused_declarations(c),
            NodeContent::Entrypoint(e) => self.mark_unused_node(&mut e.body),
            NodeContent::GlobalScope(g) => self.mark_unused_node(&mut g.contained),
            NodeContent::IfElse(ie) => {
                self.mark_unused_node(&mut ie.if_body);
                if let Some(eb) = &mut ie.else_body {
                    self.mark_unused_node(eb);
                }
            }
            NodeContent::Switch(switch) => {
                for body in switch.bodies_mut() {
                    self.mark_unused_node(body);
                }
            }
            NodeContent::While(w) => self.mark_unused_node(&mut w.body),
            NodeContent::Foreach(f) => self.mark_unused_node(&mut f.body),
            NodeContent::For(f) => {
                if let Some(init) = &mut f.init {
                    self.mark_unused_node(init);
                }
                self.mark_unused_node(&mut f.body);
            }
            NodeContent::TryCatch(tc) => {
                self.mark_unused_node(&mut tc.try_body);
                for c in &mut tc.catches {
                    self.mark_unused_node(&mut c.body);
                }
                if let Some(fb) = &mut tc.finally_body {
                    self.mark_unused_node(fb);
                }
            }
            _ => {}
        }
    }
}
