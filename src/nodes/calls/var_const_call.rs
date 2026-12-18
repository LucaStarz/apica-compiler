use std::io::Write;
use apica_common::bytecodes::{ApicaBytecode, TypeBytecode};
use apica_common::utils::InternalError;
use apica_common::values::TypeValue;
use crate::core::analyzer::Analyzer;
use crate::core::emitter::Emitter;
use crate::nodes::declarations::structure::{MemberKind, display_name};
use crate::nodes::literals::literal::NodeLiteral;
use crate::nodes::node::{Node, NodeContent, NodeInfo};
use crate::utils::optimized::OptimizedResultModifier;
use crate::utils::position::Position;

#[derive(Debug, Clone)]
pub struct NodeVarConstCall {
    pub name: String,
    /// Set by the analyzer when `name` is a user function used as a value: its
    /// analyzer index and its `function<…>` type.
    pub function: Option<(u16, TypeValue)>,
    /// Set by the analyzer when `name` is a local `var`: the key of its symbol (see
    /// [`crate::core::optimizer::simplify`]).
    pub local_key: Option<(usize, u32)>,
}

impl NodeVarConstCall {
    #[inline]
    pub fn new(name: String) -> Self {
        Self {
            name,
            function: None,
            local_key: None,
        }
    }

    /// Reports an error when this names a function that an operator tries to modify
    /// (assignment, `++`, `--`) or to reference (`&`): functions are not variables.
    pub fn reject_function_target(&self, pos: Position, analyzer: &mut Analyzer) {
        if self.function.is_some() {
            analyzer.report_error(
                pos,
                format!(
                    "`{}` is a function, not a variable: it cannot be assigned, incremented \
                     or referenced",
                    display_name(&self.name)
                ),
            );
        }
    }

    pub fn show(&self, indent: &str, io: &mut dyn Write) -> Result<(), InternalError> {
        writeln!(io, "{indent}NodeVarConstCall<name: {}>", self.name)
            .map_err(|_| InternalError::WriteFailed)
    }

    pub fn emit(&self, emitter: &mut Emitter) -> Result<(), InternalError> {
        if let Some((func_index, signature)) = &self.function {
            emitter.write_op(ApicaBytecode::LoadFunction)?;
            emitter.write_u16(emitter.function_slot(*func_index))?;
            return emitter.write_type_value(signature);
        }

        let entry = emitter.get_variable(&self.name);
        emitter.write_op(if entry.is_global {
            ApicaBytecode::LoadGlobal
        } else {
            ApicaBytecode::LoadVar
        })?;
        emitter.write_u16(entry.slot)
    }

    pub fn analyze(
        &mut self,
        pos: Position,
        info: &mut NodeInfo,
        analyzer: &mut Analyzer,
    ) -> Result<(), InternalError> {
        let Some(sym) = analyzer.lookup_symbol(&self.name).cloned() else {
            if let Some(func) = analyzer.lookup_function(&self.name).cloned() {
                analyzer.mark_function_used(&self.name);
                let key = analyzer.qualify(&self.name);
                analyzer.check_deprecation(&key, pos);
                analyzer.functions_as_values.insert(key);
                if !self.name.contains("::") {
                    analyzer.add_reference(pos, func.position, true);
                }
                let signature = Analyzer::function_symbol_type(&func);
                info.associated_type = signature.clone();
                self.function = Some((func.func_index, signature));
                return Ok(());
            }

            if analyzer.is_uncaptured_local(&self.name) {
                analyzer.report_error(
                    pos,
                    format!(
                        "A lambda cannot use the local `{}` of the enclosing code: lambdas \
                         only see their parameters and the globals",
                        self.name
                    ),
                );
            } else if self.name == crate::nodes::declarations::structure::THIS_NAME {
                let is_static = analyzer.current_member.as_ref().is_some_and(|m| m.kind == MemberKind::Static);
                analyzer.report_error(
                    pos,
                    if is_static {
                        "`this` does not exist here: a static member belongs to the structure, not to an instance"
                    } else {
                        "`this` only exists in the constructors and methods of a structure"
                    },
                );
            } else if analyzer.current_member.as_ref().is_some_and(|m| {
                analyzer.structs.get(&m.struct_key).is_some_and(|s| s.field(&self.name).is_some())
            }) {
                analyzer.report_error(
                    pos,
                    format!(
                        "Undefined identifier `{0}`: an attribute is accessed with `this.{0}`",
                        self.name
                    ),
                );
            } else if analyzer.in_const_function && analyzer.module_globals.contains(&self.name) {
                analyzer.report_error(
                    pos,
                    format!(
                        "A `const func` cannot use the global `{}`: it only uses its parameters and its locals",
                        self.name
                    ),
                );
            } else {
                let hint = analyzer.name_hint(&self.name);
                analyzer.report_error(pos, format!("Undefined identifier `{}`{hint}", display_name(&self.name)));
            }
            info.associated_type = Analyzer::make_simple_type(TypeBytecode::Any, true);
            return Ok(());
        };

        analyzer.mark_symbol_used(&self.name);
        if sym.is_global {
            let key = analyzer.qualify(&self.name);
            analyzer.check_deprecation(&key, pos);
        }
        if self.name == crate::nodes::declarations::structure::THIS_NAME {
            analyzer.note_this_use();
        }
        // A name of another file (`src/maths/utils::PI`) has no position in this one.
        if !self.name.contains("::") {
            analyzer.add_reference(pos, sym.position, false);
        }
        info.associated_type = sym.var_type.clone();
        if analyzer.is_known_non_null(&sym) {
            info.associated_type.is_nullable = false;
        }
        if !sym.is_const && !sym.is_global && !sym.is_parameter {
            let key = (analyzer.current_module, sym.position.start);
            self.local_key = Some(key);
            *analyzer.local_uses.entry(key).or_default() += 1;
        }
        if sym.is_const
            && let Some(cv) = sym.const_value {
                let mut lit_node =
                    Node::create(NodeContent::Literal(NodeLiteral { value: cv }), pos);
                lit_node.info.associated_type = sym.var_type;
                lit_node.info.optimized_modifier = OptimizedResultModifier::LITERAL;
                info.optimized_result = Some(Box::new(lit_node));
            }
        Ok(())
    }
}
