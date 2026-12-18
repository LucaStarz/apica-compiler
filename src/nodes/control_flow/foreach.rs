use std::io::Write;
use apica_common::bytecodes::{ApicaBytecode, TypeBytecode};
use apica_common::operations::numbers::{NumberKind, TypedOperator};
use apica_common::operations::repr_type;
use apica_common::utils::InternalError;
use apica_common::values::{TypeValue, Value};
use crate::core::analyzer::{Analyzer, Symbol};
use crate::core::emitter::fused::{InlineOperand, operator_byte};
use crate::core::emitter::{Emitter, VariableEntry};
use crate::core::analyzer::structures::PlaceRoot;
use crate::core::walk::span;
use crate::nodes::literals::literal::NodeLiteral;
use crate::nodes::node::{Node, NodeContent, NodeInfo};
use crate::utils::indent::calculate_indent;
use crate::utils::position::Position;
use crate::utils::token::TokenKind;

#[derive(Debug, Clone)]
pub struct ForeachVariable {
    pub name: String,
    pub position: Position,
}

/// `foreach (const item in collection) body` and
/// `foreach (const key, item in collection) body`.
///
/// The collection is evaluated once, and the loop visits it as it was then: changing it
/// in the body does not change the iteration. Over a reference (`in &list`), the items are
/// references to the elements of the list or the values of the dict.
///
/// `foreach (const i in start..end) body` goes through the integers from `start` to the
/// one before `end`, both evaluated once; nothing when `start` is not below `end`.
#[derive(Debug, Clone)]
pub struct NodeForeach {
    /// One or two variables, constants that are new at each step.
    pub variables: Vec<ForeachVariable>,
    /// The collection, or the start of the range.
    pub collection: Box<Node>,
    pub range_end: Option<Box<Node>>,
    pub body: Box<Node>,
}

impl NodeForeach {
    pub fn show(&self, indent: &str, io: &mut dyn Write) -> Result<(), InternalError> {
        let names: Vec<&str> = self.variables.iter().map(|v| v.name.as_str()).collect();
        writeln!(io, "{indent}NodeForeach<variables: {}>", names.join(", "))
            .map_err(|_| InternalError::WriteFailed)?;
        let mut indent_buf = [0u8; 512];
        let child_indent = calculate_indent(indent, &mut indent_buf);
        self.collection.show(child_indent, io)?;
        if let Some(end) = &self.range_end {
            end.show(child_indent, io)?;
        }
        self.body.show(child_indent, io)
    }

    pub fn emit(&self, emitter: &mut Emitter) -> Result<(), InternalError> {
        if self.is_known_empty() {
            emitter.skip_dead_code(&self.body);
            return Ok(());
        }
        if let Some(end) = &self.range_end {
            return self.emit_range(end, emitter);
        }
        let values_per_step = self.variables.len() as u8;
        self.collection.emit(emitter)?;
        emitter.write_op(ApicaBytecode::BuildIterator)?;
        emitter.write_u8(values_per_step)?;
        emitter.write_enter_scope()?;
        let iterator = emitter.store_temporary()?;

        let hoisted = emitter.hoist_constants(&[&self.body])?;
        let loop_start = emitter.current_offset();
        emitter.push_loop(loop_start);
        emitter.write_op(ApicaBytecode::NextElement)?;
        emitter.write_u16(iterator.slot)?;
        emitter.write_bool(iterator.is_global)?;
        emitter.write_u8(values_per_step)?;
        let exit_patch = emitter.emit_jump_placeholder()?;

        for variable in self.variables.iter().rev() {
            let entry = emitter.declare_variable(&variable.name);
            emitter.write_op(ApicaBytecode::DeclareConst)?;
            emitter.write_u16(entry.slot)?;
            emitter.write_bool(entry.is_global)?;
        }
        emitter.emit_statement(&self.body)?;

        emitter.emit_loop_back(loop_start)?;
        emitter.patch_jump(exit_patch)?;
        emitter.end_hoisting(hoisted);
        emitter.pop_loop()?;
        emitter.write_exit_scope()
    }

    /// A counter going from the start to the end of the range, in hidden variables.
    fn emit_range(&self, end: &Node, emitter: &mut Emitter) -> Result<(), InternalError> {
        let load = |entry: VariableEntry, emitter: &mut Emitter| {
            emitter.write_op(if entry.is_global { ApicaBytecode::LoadGlobal } else { ApicaBytecode::LoadVar })?;
            emitter.write_u16(entry.slot)
        };
        let is_signed = Self::is_signed_range(&self.collection, end);
        match &self.collection.effective().content {
            // `0..n` counts in `int` from the start when `n` is one.
            NodeContent::Literal(NodeLiteral { value: Value::UnsignedInteger(Some(start)) })
                if is_signed && i64::try_from(*start).is_ok() =>
            {
                emitter.write_value(&Value::Integer(Some(*start as i64)))?;
            }
            _ => self.collection.emit(emitter)?,
        }
        end.emit(emitter)?;
        emitter.write_enter_scope()?;
        let last = emitter.store_temporary()?;
        let counter = emitter.store_temporary()?;

        let hoisted = emitter.hoist_constants(&[&self.body])?;
        let loop_start = emitter.current_offset();
        emitter.push_loop_with_deferred_continue();
        let operands = (InlineOperand::variable(counter), InlineOperand::variable(last));
        let exit_patch = emitter.write_jump_on_operation(operator_byte(ApicaBytecode::LessThan, &self.collection, end), operands.0, operands.1, false)?;

        for variable in &self.variables {
            load(counter, emitter)?;
            let entry = emitter.declare_variable(&variable.name);
            emitter.write_op(ApicaBytecode::DeclareConst)?;
            emitter.write_u16(entry.slot)?;
            emitter.write_bool(entry.is_global)?;
        }
        emitter.emit_statement(&self.body)?;

        emitter.set_loop_continue_target()?;
        let one = emitter.inline_constant(&if is_signed {
            Value::Integer(Some(1))
        } else {
            Value::UnsignedInteger(Some(1))
        });
        if let Some(one) = one {
            let kind = if is_signed { NumberKind::Int } else { NumberKind::Uint };
            let add = TypedOperator::find(ApicaBytecode::Add, kind, kind).map_or(ApicaBytecode::Add as u8, TypedOperator::to_u8);
            emitter.write_update(add, counter, one)?;
        }

        emitter.emit_loop_back(loop_start)?;
        emitter.patch_jump(exit_patch)?;
        emitter.end_hoisting(hoisted);
        emitter.pop_loop()?;
        emitter.write_exit_scope()
    }

    /// Whether the range or the collection is known at compile time to hold nothing.
    pub fn is_known_empty(&self) -> bool {
        let collection = &self.collection.effective().content;
        let Some(end) = &self.range_end else {
            return match collection {
                NodeContent::ListLiteral(list) => list.items.is_empty(),
                NodeContent::DictLiteral(dict) => dict.entries.is_empty(),
                NodeContent::Literal(literal) => {
                    matches!(&literal.value, Value::String(Some(text)) if text.is_empty())
                }
                _ => false,
            };
        };
        let bound = |content: &NodeContent| match content {
            NodeContent::Literal(literal) => match literal.value {
                Value::Integer(Some(value)) => Some(value),
                Value::UnsignedInteger(Some(value)) => i64::try_from(value).ok(),
                _ => None,
            },
            _ => None,
        };
        matches!((bound(collection), bound(&end.effective().content)), (Some(start), Some(end)) if start >= end)
    }

    /// Whether a range goes through `int` values: one of its bounds is an `int`.
    fn is_signed_range(start: &Node, end: &Node) -> bool {
        [start, end].iter().any(|bound| {
            let kind = match &bound.info.coerce_to {
                Some(target) => target.kind,
                None => bound.effective().info.associated_type.kind,
            };
            kind == TypeBytecode::Int
        })
    }

    /// Analyzes `start..end` and returns the type of the variable.
    fn analyze_range(
        &mut self,
        analyzer: &mut Analyzer,
    ) -> Result<TypeValue, InternalError> {
        let Some(end) = &mut self.range_end else {
            return Ok(Analyzer::make_simple_type(TypeBytecode::Any, true));
        };
        end.analyze(analyzer)?;
        for bound in [&self.collection, &*end] {
            let found = &bound.effective().info;
            let is_integer = matches!(found.associated_type.kind, TypeBytecode::Int | TypeBytecode::UnsignedInt);
            if found.is_void || !is_integer || found.associated_type.is_nullable {
                analyzer.report_error(
                    bound.position,
                    format!(
                        "The bounds of a range must be <int!> or <uint!>, got {}",
                        repr_type(&found.associated_type)
                    ),
                );
            }
        }
        if let Some(extra) = self.variables.get(1) {
            analyzer.report_error(extra.position, "`foreach` over a range takes a single variable");
        }
        let kind = if Self::is_signed_range(&self.collection, end) {
            TypeBytecode::Int
        } else {
            TypeBytecode::UnsignedInt
        };
        let bound_type = Analyzer::make_simple_type(kind, false);
        Analyzer::coerce(&mut self.collection, &bound_type);
        Analyzer::coerce(end, &bound_type);
        Ok(bound_type)
    }

    /// Analyzes the collection and returns the types of the variables.
    fn analyze_collection(&self, analyzer: &mut Analyzer) -> Vec<TypeValue> {
        let node = self.collection.effective();
        let collection = &node.info;
        let is_literal = matches!(node.content, NodeContent::Literal(_));
        // Over a reference: its items are references too.
        let reference = Self::referenced_collection(&collection.associated_type).cloned();
        let iterated = reference.as_ref().unwrap_or(&collection.associated_type);
        let is_dict = iterated.kind == TypeBytecode::Dict;
        if let NodeContent::UnaryOp(unary) = &node.content
            && unary.operator == TokenKind::Ampersand
            && let PlaceRoot::Variable { name, is_const: true } = analyzer.place_info(&unary.operand).root
        {
            analyzer.report_error(
                self.collection.position,
                format!("Cannot iterate over a reference to the constant `{name}`"),
            );
        }
        if reference.is_some() {
            let reason = match iterated.kind {
                TypeBytecode::String => Some("its characters cannot be referenced"),
                TypeBytecode::Set => Some("its elements cannot be referenced"),
                TypeBytecode::Dict if self.variables.len() == 1 => {
                    Some("its keys cannot be referenced; use two variables, or the dict itself")
                }
                _ => None,
            };
            if let Some(reason) = reason {
                analyzer.report_error(
                    self.collection.position,
                    format!("Cannot iterate over {}: {reason}", repr_type(&collection.associated_type)),
                );
            }
        }
        let types = if collection.is_void || collection.associated_type.kind == TypeBytecode::Null && !is_literal {
            analyzer.report_error(self.collection.position, "The collection of `foreach` has no value");
            None
        } else {
            let types = Self::variable_types(iterated);
            if types.is_none() {
                analyzer.report_error(
                    self.collection.position,
                    format!(
                        "Cannot iterate over {}: expected a list, a dict, a set or a string",
                        repr_type(&collection.associated_type)
                    ),
                );
            }
            types
        };
        let any = || Analyzer::make_simple_type(TypeBytecode::Any, true);
        let (key_type, mut item_type) = types.unwrap_or_else(|| (any(), any()));
        if reference.is_some() {
            item_type = TypeValue::with_contained(TypeBytecode::Reference, false, vec![item_type]);
        }

        match self.variables.len() {
            1 if is_dict => vec![key_type],
            1 => vec![item_type],
            _ => vec![key_type, item_type],
        }
    }

    pub fn analyze(
        &mut self,
        info: &mut NodeInfo,
        analyzer: &mut Analyzer,
    ) -> Result<(), InternalError> {
        analyzer.forget_reassigned_in(&self.body);
        // Outside the scope of the variables: `foreach (x in x)` iterates over an outer `x`.
        self.collection.analyze(analyzer)?;
        let types = if self.range_end.is_some() {
            let counter = self.analyze_range(analyzer)?;
            vec![counter; self.variables.len()]
        } else {
            self.analyze_collection(analyzer)
        };

        analyzer.push_scope();
        for (variable, var_type) in self.variables.iter().zip(types) {
            let holds_function = var_type.kind == TypeBytecode::Function;
            crate::core::lints::naming::check(crate::core::lints::naming::NameKind::Variable { holds_function }, &variable.name, variable.position, analyzer);
            analyzer.declare_symbol(
                variable.position,
                Symbol {
                    name: variable.name.clone(),
                    is_const: true,
                    is_global: false,
                    is_parameter: false,
                    var_type,
                    const_value: None,
                    known_content: None,
                    position: variable.position,
                    // The syntax imposes the variables: an unused one is not a mistake.
                    used: true,
                    mutated: false,
                },
            );
        }
        analyzer.analyze_statement(&mut self.body)?;
        analyzer.pop_scope();
        if crate::core::walk::is_empty_block(&self.body) && !self.is_known_empty() {
            analyzer.report_warning(self.collection.position, "The body of this loop is empty");
        }

        if self.is_known_empty() {
            analyzer.mark_unused_code(span(&self.body));
            let is_repeat = self.variables.iter().any(|v| v.name.starts_with(crate::core::syntax::parser::loops::REPEAT_COUNTER));
            let message = if is_repeat {
                "This `repeat` runs 0 times: its body never runs and is not compiled".to_string()
            } else {
                let what = if self.range_end.is_some() { "range" } else { "collection" };
                format!("This {what} is always empty: the loop never runs and is not compiled")
            };
            analyzer.report_warning(self.collection.position, message);
        }

        info.associated_type = Analyzer::make_simple_type(TypeBytecode::Null, true);
        Ok(())
    }

    /// `T` when the type is `reference<T>` and `T` can be iterated over.
    fn referenced_collection(r#type: &TypeValue) -> Option<&TypeValue> {
        let target = r#type.contained.first().filter(|_| r#type.kind == TypeBytecode::Reference)?;
        Self::variable_types(target).map(|_| target)
    }

    /// Types of the key (the index, except for a dict) and of the item of a collection,
    /// `None` when the type is not a collection. An `any` is checked by the VM.
    fn variable_types(collection: &TypeValue) -> Option<(TypeValue, TypeValue)> {
        let any = || Analyzer::make_simple_type(TypeBytecode::Any, true);
        let contained = |i: usize| collection.contained.get(i).cloned().unwrap_or_else(any);
        let index = || Analyzer::make_simple_type(TypeBytecode::UnsignedInt, false);
        match collection.kind {
            TypeBytecode::List => Some((index(), contained(0))),
            // In a fixed order, numbered like a list.
            TypeBytecode::Set => Some((index(), contained(0))),
            TypeBytecode::Dict => {
                let mut key = contained(0);
                // A key is never null, whatever the type written in `dict<…>`.
                if key.kind != TypeBytecode::Any {
                    key.is_nullable = false;
                }
                Some((key, contained(1)))
            }
            TypeBytecode::String => {
                Some((index(), Analyzer::make_simple_type(TypeBytecode::Char, false)))
            }
            TypeBytecode::Any => Some((any(), any())),
            _ => None,
        }
    }
}
