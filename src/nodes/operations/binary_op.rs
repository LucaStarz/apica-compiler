use std::io::Write;
use apica_common::bytecodes::{ApicaBytecode, BuiltinMethodBytecode, TypeBytecode};
use apica_common::utils::InternalError;
use apica_common::values::{TypeValue, Value};
use crate::core::analyzer::Analyzer;
use crate::core::emitter::Emitter;
use crate::core::folding;
use crate::core::fused::operation_opcode;
use crate::core::lints::{branches, comparisons};
use crate::nodes::literals::literal::NodeLiteral;
use crate::nodes::declarations::structure::display_name;
use crate::nodes::node::{Node, NodeContent, NodeInfo};
use crate::nodes::operations::certain_errors;
use crate::utils::constants::{lookup_builtin_method, lookup_method_call, renamed_method_hint};
use crate::utils::indent::calculate_indent;
use crate::utils::optimized::OptimizedResultModifier;
use crate::utils::position::Position;
use crate::utils::suggest;
use crate::utils::token::TokenKind;

#[derive(Debug, Clone)]
pub struct NodeBinaryOperation {
    pub operator: TokenKind,
    pub left: Box<Node>,
    pub right: Option<Box<Node>>,
    /// Set by the analyzer for `instance.attribute`: index of the attribute.
    pub field_index: Option<u16>,
}

impl NodeBinaryOperation {
    /// Whether `right` calls a builtin method that every value has (`serialize`) on an
    /// instance of `struct_key` that declares no method of that name.
    fn is_builtin_struct_method(struct_key: &str, right: &Node, analyzer: &Analyzer) -> bool {
        let NodeContent::FunctionCall(call) = &right.content else {
            return false;
        };
        call.callee.is_none()
            && lookup_builtin_method(&call.name)
                .is_some_and(|m| m.bytecode == apica_common::bytecodes::BuiltinMethodBytecode::Serialize)
            && analyzer.structs.get(struct_key).is_some_and(|s| s.method(&call.name).is_none())
    }

    pub(crate) fn extract_root_var_name(node: &Node) -> Option<&str> {
        let mut curr = node.effective();
        while let NodeContent::BinaryOp(op) = &curr.content {
            if op.operator == TokenKind::LeftBracket {
                curr = op.left.effective();
            } else {
                break;
            }
        }
        if let NodeContent::VarConstCall(vc) = &curr.content {
            Some(&vc.name)
        } else {
            None
        }
    }

    /// Emits `++` / `--` on `variable[index]` as `variable[index] = variable[index] ± 1`,
    /// because the VM only writes increments back for plain variables. Leaves the old
    /// value (postfix) or the new value (prefix) on the stack. Returns `false` when the
    /// target shape is not supported (the caller then falls back to the plain opcode).
    pub(crate) fn emit_index_step(
        &self,
        emitter: &mut Emitter,
        increment: bool,
        postfix: bool,
    ) -> Result<bool, InternalError> {
        let Some(index_expr) = &self.right else {
            return Ok(false);
        };
        let supported = match &self.left.content {
            NodeContent::VarConstCall(_) => true,
            NodeContent::BinaryOp(access) => access.is_stored_in_place(),
            _ => false,
        };
        if self.operator != TokenKind::LeftBracket || !supported {
            return Ok(false);
        }

        if postfix {
            self.emit(emitter)?;
        }
        self.left.emit(emitter)?;
        index_expr.emit(emitter)?;
        self.emit(emitter)?;
        emitter.write_value(&apica_common::values::Value::UnsignedInteger(Some(1)))?;
        emitter.write_op(if increment {
            ApicaBytecode::Add
        } else {
            ApicaBytecode::Subtract
        })?;
        emitter.write_op(ApicaBytecode::IndexAssign)?;
        Self::emit_store_container(&self.left, emitter)?;
        if !postfix {
            self.emit(emitter)?;
        }
        Ok(true)
    }

    /// Whether the emitted code leaves nothing on the stack: an assignment to an element
    /// of a variable (`list[i] = v`) or of a dereferenced reference (`(*r)[i] = v`)
    /// writes the container back without keeping a value.
    pub fn consumes_its_value(&self) -> bool {
        if self.right.is_none() || !Analyzer::is_assignment_operator(self.operator) {
            return false;
        }
        let NodeContent::BinaryOp(index_op) = &self.left.content else {
            return false;
        };
        index_op.operator == TokenKind::LeftBracket
            && index_op.right.is_some()
            && match &index_op.left.content {
                NodeContent::VarConstCall(_) => true,
                NodeContent::UnaryOp(deref) => deref.operator == TokenKind::Star,
                NodeContent::BinaryOp(access) => access.is_stored_in_place(),
                _ => false,
            }
    }

    /// Whether this is an attribute (`instance.list`) or an element (`grid[y]`), which
    /// [`Self::emit_store_container`] can write back.
    fn is_stored_in_place(&self) -> bool {
        self.field_index.is_some() || self.operator == TokenKind::LeftBracket && self.right.is_some()
    }

    /// Whether this is `instance.method(…)`.
    pub fn method_call(&self) -> Option<&Node> {
        let right = self.right.as_deref()?;
        matches!(&right.content, NodeContent::FunctionCall(call) if call.is_method).then_some(right)
    }

    /// Writes the container updated by an element assignment (on the stack) back to
    /// where it comes from, leaving nothing. `false` for an unsupported container.
    fn emit_store_container(container: &Node, emitter: &mut Emitter) -> Result<bool, InternalError> {
        match &container.content {
            NodeContent::VarConstCall(vc) => {
                let entry = emitter.get_variable(&vc.name);
                emitter.write_op(if entry.is_global {
                    ApicaBytecode::StoreGlobal
                } else {
                    ApicaBytecode::StoreVar
                })?;
                emitter.write_u16(entry.slot)?;
                Ok(true)
            }
            NodeContent::BinaryOp(access) if access.field_index.is_some() => {
                access.emit_field_store(emitter)?;
                emitter.write_op(ApicaBytecode::Pop)?;
                Ok(true)
            }
            // An element of another collection: `grid[y][x] = v`.
            NodeContent::BinaryOp(access) if access.operator == TokenKind::LeftBracket => {
                emitter.emit_slot_ref(container)?;
                emitter.write_op(ApicaBytecode::Assign)?;
                emitter.write_op(ApicaBytecode::Pop)?;
                Ok(true)
            }
            _ => Ok(false),
        }
    }

    /// `FieldSet` of this attribute access: stores the value on the stack in it and
    /// leaves the value.
    pub(crate) fn emit_field_store(&self, emitter: &mut Emitter) -> Result<(), InternalError> {
        emitter.emit_place_ref(&self.left)?;
        emitter.write_op(ApicaBytecode::FieldSet)?;
        emitter.write_u16(self.field_index.unwrap_or_default())
    }

    /// `FieldGet` of this attribute access through a reference to its instance.
    fn emit_field_load(&self, emitter: &mut Emitter) -> Result<(), InternalError> {
        emitter.emit_place_ref(&self.left)?;
        emitter.write_op(ApicaBytecode::FieldGet)?;
        emitter.write_u16(self.field_index.unwrap_or_default())
    }

    /// `++` / `--` on this attribute access. Leaves the old value (postfix) or the new
    /// value (prefix).
    pub(crate) fn emit_field_step(
        &self,
        emitter: &mut Emitter,
        increment: bool,
        postfix: bool,
    ) -> Result<(), InternalError> {
        if postfix {
            self.emit_field_load(emitter)?;
        }
        self.emit_field_load(emitter)?;
        emitter.write_value(&Value::UnsignedInteger(Some(1)))?;
        emitter.write_op(if increment {
            ApicaBytecode::Add
        } else {
            ApicaBytecode::Subtract
        })?;
        self.emit_field_store(emitter)?;
        if postfix {
            emitter.write_op(ApicaBytecode::Pop)?;
        }
        Ok(())
    }

    /// The place whose expressions the emitted code evaluates twice, to read it then to
    /// write it: the one a compound assignment or a step modifies, or the collection whose
    /// element is assigned.
    fn place_used_twice(&self) -> Option<&Node> {
        if self.right.is_none() {
            return Some(&self.left);
        }
        if !Analyzer::is_assignment_operator(self.operator) {
            return None;
        }
        if self.operator != TokenKind::Equals {
            return Some(&self.left);
        }
        match &self.left.content {
            NodeContent::BinaryOp(target) if target.operator == TokenKind::LeftBracket => Some(&target.left),
            _ => None,
        }
    }

    /// The operand that this operation gives as it is, or its negation: `x * 1`, `x + 0`,
    /// `ready == true`, `ready == false`.
    pub(crate) fn simplified(&self) -> Option<(&Node, bool)> {
        use TypeBytecode as T;
        let right = self.right.as_deref()?;
        let constant = |node: &Node| match &node.effective().content {
            NodeContent::Literal(literal) => Some(literal.value.clone()),
            _ => None,
        };
        let (operand, value, is_left) = match (constant(&self.left), constant(right)) {
            (None, Some(value)) => (&*self.left, value, true),
            (Some(value), None) => (right, value, false),
            _ => return None,
        };
        let ty = &operand.effective().info.associated_type;
        if ty.is_nullable {
            return None;
        }
        if let (T::Bool, Value::Boolean(Some(value))) = (ty.kind, &value) {
            return match self.operator {
                TokenKind::EqualsEquals => Some((operand, !value)),
                TokenKind::BangEquals => Some((operand, *value)),
                _ => None,
            };
        }
        // The constant must not change the type of the result.
        let number = match (ty.kind, &value) {
            (T::Int | T::UnsignedInt | T::Float, Value::UnsignedInteger(Some(value))) => *value as f64,
            (T::Int | T::Float, Value::Integer(Some(value))) => *value as f64,
            (T::Float, Value::Float(Some(value))) => *value,
            _ => return None,
        };
        let is_neutral = match self.operator {
            TokenKind::Star => number == 1.0,
            TokenKind::Slash => is_left && number == 1.0,
            // `-0.0 + 0` is `0.0`.
            TokenKind::Plus => number == 0.0 && ty.kind != T::Float,
            TokenKind::Minus => is_left && number == 0.0 && ty.kind != T::Float,
            _ => false,
        };
        is_neutral.then_some((operand, false))
    }

    /// Whether this is a cast to the type the value already has: `x as int!` on an `int!`.
    pub(crate) fn is_needless_cast(&self) -> bool {
        if self.operator != TokenKind::As || self.left.info.coerce_to.is_some() {
            return false;
        }
        let Some(NodeContent::Literal(NodeLiteral { value: Value::Type(target) })) =
            self.right.as_deref().map(|right| &right.effective().content)
        else {
            return false;
        };
        let source = &self.left.effective().info.associated_type;
        target.enum_name.is_none()
            && !matches!(source.kind, TypeBytecode::Any | TypeBytecode::Null)
            && TypeValue { is_nullable: target.is_nullable, ..source.clone() } == **target
            && (target.is_nullable || !source.is_nullable)
    }

    /// Opcode of the operation of a compound assignment.
    fn compound_arithmetic_op(op: TokenKind) -> ApicaBytecode {
        operation_opcode(op).unwrap_or(ApicaBytecode::Add)
    }

    pub fn show(&self, indent: &str, io: &mut dyn Write) -> Result<(), InternalError> {
        writeln!(io, "{indent}NodeBinaryOperation<op: {:?}>", self.operator)
            .map_err(|_| InternalError::WriteFailed)?;
        let mut indent_buf = [0u8; 512];
        let child_indent = calculate_indent(indent, &mut indent_buf);
        self.left.show(child_indent, io)?;
        if let Some(r) = &self.right {
            r.show(child_indent, io)?;
        }
        Ok(())
    }

    pub fn emit(&self, emitter: &mut Emitter) -> Result<(), InternalError> {
        // `a[f()] += 1` reads and writes `a[f()]`: `f` is called once, before.
        if let Some(place) = self.place_used_twice()
            && let Some(settled) = emitter.settle_place(place)?
        {
            let mut once = self.clone();
            if self.operator == TokenKind::Equals
                && let NodeContent::BinaryOp(target) = &mut once.left.content
            {
                *target.left = settled;
            } else {
                *once.left = settled;
            }
            return once.emit_settled(emitter);
        }
        self.emit_settled(emitter)
    }

    /// Emits an assignment to an element whose value is used: `x = list[i] = v`. The element is
    /// read again, its index being evaluated only once.
    pub(crate) fn emit_assigned_value(&self, emitter: &mut Emitter) -> Result<(), InternalError> {
        let settled = emitter.settle_place(&self.left)?;
        let place = settled.as_ref().unwrap_or(&self.left);
        let assignment = Self { left: Box::new(place.clone()), ..self.clone() };
        assignment.emit_settled(emitter)?;
        place.emit(emitter)
    }

    fn emit_settled(&self, emitter: &mut Emitter) -> Result<(), InternalError> {
        let Some(right) = &self.right else {
            let increment = self.operator == TokenKind::PlusPlus;
            if let NodeContent::UnaryOp(deref) = &self.left.content
                && deref.operator == TokenKind::Star {
                    return emitter.emit_reference_step(&deref.operand, increment, true);
                }
            if let NodeContent::BinaryOp(access) = &self.left.content
                && access.field_index.is_some()
            {
                return access.emit_field_step(emitter, increment, true);
            }
            if let NodeContent::BinaryOp(index_op) = &self.left.content
                && index_op.emit_index_step(emitter, increment, true)? {
                    return Ok(());
                }
            self.left.emit(emitter)?;
            return match self.operator {
                TokenKind::PlusPlus => emitter.write_op(ApicaBytecode::RightIncrement),
                TokenKind::MinusMinus => emitter.write_op(ApicaBytecode::RightDecrement),
                _ => Ok(()),
            };
        };

        if self.operator == TokenKind::QuestionDot && (self.field_index.is_some() || self.method_call().is_some()) {
            return self.emit_conditional_member(emitter);
        }
        if let Some(field) = self.field_index {
            return emitter.emit_attribute(self, field);
        }
        if let Some(call) = self.method_call() {
            emitter.emit_place_ref(&self.left)?;
            return call.emit(emitter);
        }

        if let Some(method) = self.place_method() {
            return self.emit_place_method(method, emitter);
        }
        if matches!(self.operator, TokenKind::Dot | TokenKind::QuestionDot) {
            // `text.length` is compiled like `text.length()`.
            let (name, parameters) = match &right.content {
                NodeContent::FunctionCall(call) => (&call.name, &*call.parameters),
                NodeContent::VarConstCall(property) => (&property.name, &[][..]),
                _ => return self.left.emit(emitter),
            };
            if self.operator == TokenKind::Dot
                && let Some(method) = lookup_method_call(name, parameters)
                && emitter.emit_method_through(&self.left, method.bytecode, parameters)?
            {
                return Ok(());
            }
            self.left.emit(emitter)?;
            if let Some(m_info) = lookup_method_call(name, parameters) {
                // `?.` on null: null, without evaluating the arguments.
                let mut end_patch = None;
                if self.operator == TokenKind::QuestionDot {
                    emitter.write_op(ApicaBytecode::JumpIfNotNull)?;
                    let call_patch = emitter.emit_jump_placeholder()?;
                    emitter.write_op(ApicaBytecode::LoadNull)?;
                    emitter.write_op(ApicaBytecode::Jump)?;
                    end_patch = Some(emitter.emit_jump_placeholder()?);
                    emitter.patch_jump(call_patch)?;
                }
                if parameters.is_empty() {
                    emitter.write_op(ApicaBytecode::BuiltinMethodCall)?;
                    emitter.write_u32(m_info.bytecode as u32)?;
                } else {
                    for param in parameters {
                        param.emit(emitter)?;
                    }
                    emitter.write_op(ApicaBytecode::BuiltinMethodCallWithArguments)?;
                    emitter.write_u32(m_info.bytecode as u32)?;
                    emitter.write_u8(parameters.len() as u8)?;
                }
                return match end_patch {
                    Some(patch) => emitter.patch_jump(patch),
                    None => Ok(()),
                };
            }
            return Ok(());
        }

        if self.operator == TokenKind::LeftBracket {
            return emitter.emit_element(self);
        }

        // `true && x` and `false || x` are `x`; the opposites are folded by the analyzer.
        if matches!(self.operator, TokenKind::AmpersandAmpersand | TokenKind::PipePipe)
            && self.left.known_truth() == Some(self.operator == TokenKind::AmpersandAmpersand)
        {
            return right.emit(emitter);
        }

        if let Some((operand, is_negated)) = self.simplified() {
            operand.emit(emitter)?;
            return if is_negated { emitter.write_op(ApicaBytecode::LogicalNot) } else { Ok(()) };
        }

        if self.operator == TokenKind::AmpersandAmpersand {
            self.left.emit(emitter)?;
            emitter.write_op(ApicaBytecode::Dup)?;
            emitter.write_op(ApicaBytecode::JumpIfFalse)?;
            let end_patch = emitter.emit_jump_placeholder()?;
            emitter.write_op(ApicaBytecode::Pop)?;
            right.emit(emitter)?;
            return emitter.patch_jump(end_patch);
        }

        if self.operator == TokenKind::PipePipe {
            self.left.emit(emitter)?;
            emitter.write_op(ApicaBytecode::Dup)?;
            emitter.write_op(ApicaBytecode::JumpIfTrue)?;
            let end_patch = emitter.emit_jump_placeholder()?;
            emitter.write_op(ApicaBytecode::Pop)?;
            right.emit(emitter)?;
            return emitter.patch_jump(end_patch);
        }

        if self.operator == TokenKind::QuestionQuestion {
            self.left.emit(emitter)?;
            emitter.write_op(ApicaBytecode::JumpIfNotNull)?;
            let end_patch = emitter.emit_jump_placeholder()?;
            right.emit(emitter)?;
            return emitter.patch_jump(end_patch);
        }

        if Analyzer::is_assignment_operator(self.operator) {
            // 0. Attribute: `instance.attribute = val` or `instance.attribute += val`
            if let NodeContent::BinaryOp(access) = &self.left.content
                && access.field_index.is_some()
            {
                if self.operator == TokenKind::Equals {
                    right.emit(emitter)?;
                } else {
                    access.emit_field_load(emitter)?;
                    right.emit(emitter)?;
                    emitter.write_op(Self::compound_arithmetic_op(self.operator))?;
                }
                return access.emit_field_store(emitter);
            }

            // 1. Indexation : `arr[i] = val` ou `dict["k"] += val`
            if let NodeContent::BinaryOp(index_op) = &self.left.content
                && index_op.operator == TokenKind::LeftBracket
                    && let Some(index_expr) = &index_op.right {
                        index_op.left.emit(emitter)?;
                        index_expr.emit(emitter)?;

                        if self.operator == TokenKind::Equals {
                            right.emit(emitter)?;
                        } else {
                            index_op.left.emit(emitter)?;
                            index_expr.emit(emitter)?;
                            emitter.write_op(ApicaBytecode::IndexAccess)?;
                            right.emit(emitter)?;
                            emitter.write_op(Self::compound_arithmetic_op(self.operator))?;
                        }

                        emitter.write_op(ApicaBytecode::IndexAssign)?;

                        if Self::emit_store_container(&index_op.left, emitter)? {
                            return Ok(());
                        } else if let NodeContent::UnaryOp(deref_op) = &index_op.left.content
                            && deref_op.operator == TokenKind::Star {
                                deref_op.operand.emit(emitter)?;
                                emitter.write_op(ApicaBytecode::Assign)?;
                                return emitter.write_op(ApicaBytecode::Pop);
                            }
                        return Ok(());
                    }

            // 2. Déréférencement : `*ptr = val` ou `*ptr += val`
            if let NodeContent::UnaryOp(deref_op) = &self.left.content
                && deref_op.operator == TokenKind::Star {
                    if self.operator == TokenKind::Equals {
                        right.emit(emitter)?;
                    } else {
                        deref_op.emit(emitter)?;
                        right.emit(emitter)?;
                        emitter.write_op(Self::compound_arithmetic_op(self.operator))?;
                    }
                    deref_op.operand.emit(emitter)?;
                    return emitter.write_op(ApicaBytecode::Assign);
                }

            // 3. Variable directe : `x = val` ou `x += val`
            if let NodeContent::VarConstCall(vc) = &self.left.content {
                let entry = emitter.get_variable(&vc.name);
                if self.operator == TokenKind::Equals {
                    right.emit(emitter)?;
                } else {
                    self.left.emit(emitter)?;
                    right.emit(emitter)?;
                    emitter.write_op(Self::compound_arithmetic_op(self.operator))?;
                }
                emitter.write_op(ApicaBytecode::Dup)?;
                emitter.write_op(if entry.is_global {
                    ApicaBytecode::StoreGlobal
                } else {
                    ApicaBytecode::StoreVar
                })?;
                return emitter.write_u16(entry.slot);
            }
        }

        // `x as int!` on an `int!` gives `x`.
        if self.is_needless_cast() {
            return self.left.emit(emitter);
        }
        if let Some(operator) = operation_opcode(self.operator) {
            return emitter.emit_operation(operator, &self.left, right);
        }
        self.left.emit(emitter)?;
        right.emit(emitter)?;
        if let (TokenKind::As, Some(enum_name)) = (self.operator, Self::enum_cast_target(right)) {
            // Converts to `uint`, then the checker returns the value or throws.
            emitter.write_op(ApicaBytecode::Cast)?;
            emitter.write_op(ApicaBytecode::Call)?;
            emitter.write_u16(emitter.enum_checker_slot(enum_name))?;
            return emitter.write_u8(1);
        }
        if self.operator == TokenKind::As {
            return emitter.write_op(ApicaBytecode::Cast);
        }
        Ok(())
    }

    /// Whether `value as target` can succeed for some non-null `value` of type `source`,
    /// following the conversion rules of the runtime (`apica_common::operations::convert`).
    /// Unknown types (`any`) and `null` are given the benefit of the doubt.
    pub fn cast_can_succeed(source: &TypeValue, target: &TypeValue) -> bool {
        use TypeBytecode as T;
        const SCALARS: [TypeBytecode; 5] = [T::Int, T::UnsignedInt, T::Float, T::Bool, T::Char];
        if matches!(source.kind, T::Any | T::Null) || target.kind == T::Any {
            return true;
        }
        // Every value has a truth, a representation and a type.
        if matches!(target.kind, T::Bool | T::String | T::Type) {
            return true;
        }
        match source.kind {
            kind if SCALARS.contains(&kind) => SCALARS.contains(&target.kind),
            T::Error => target.kind == T::Error,
            // A list and a set give each other their elements.
            T::List | T::Set => match (source.contained.first(), target.contained.first()) {
                (Some(from), Some(to)) if matches!(target.kind, T::List | T::Set) => Self::cast_can_succeed(from, to),
                _ => false,
            },
            T::Dict => {
                target.kind == T::Dict
                    && source.contained.len() == 2
                    && target.contained.len() == 2
                    && source.contained.iter().zip(&target.contained).all(|(from, to)| Self::cast_can_succeed(from, to))
            }
            T::Reference => {
                target.kind == T::Reference
                    && matches!((target.contained.first(), source.contained.first()), (Some(to), Some(from)) if to.can_collect(from))
            }
            T::Function => {
                let mut expected = target.clone();
                expected.is_nullable = source.is_nullable;
                target.kind == T::Function && expected.can_collect(source)
            }
            T::Struct => target.kind == T::Struct && target.struct_name == source.struct_name,
            _ => target.kind == source.kind,
        }
    }

    /// `Name.Member`: folded into the `uint` value of the member, typed `enum<Name>!`.
    fn analyze_enum_member(
        &mut self,
        enum_name: &str,
        pos: Position,
        info: &mut NodeInfo,
        analyzer: &mut Analyzer,
    ) -> Result<(), InternalError> {
        info.associated_type = Analyzer::make_simple_type(TypeBytecode::Any, true);
        let Some(enumeration) = analyzer.enums.get(enum_name).cloned() else {
            return Ok(());
        };
        let is_local = !enum_name.contains("::");
        analyzer.check_deprecation(enum_name, self.left.position);
        if let (NodeContent::VarConstCall(_), Some(decl), true) =
            (&self.left.content, enumeration.position, is_local)
        {
            analyzer.add_reference(self.left.position, decl, false);
        }
        let Some(right) = &self.right else {
            return Ok(());
        };
        if let NodeContent::FunctionCall(call) = &right.content
            && call.name == "values"
            && call.callee.is_none()
        {
            if !call.parameters.is_empty() {
                analyzer.report_error(right.position, "Method `values` takes 0 arguments");
            }
            // Every member, in the order of the declaration: a list known at compile time.
            for member in &enumeration.members {
                analyzer.used_enum_members.insert(format!("{enum_name}.{}", member.name));
            }
            let list_type = TypeValue::with_contained(TypeBytecode::List, false, vec![member_type(enum_name)]);
            let mut list = Node::create(NodeContent::Literal(NodeLiteral { value: enum_members_list(&enumeration) }), pos);
            list.info.associated_type = list_type.clone();
            info.associated_type = list_type;
            info.optimized_result = Some(Box::new(list));
            return Ok(());
        }
        let NodeContent::VarConstCall(member_call) = &right.content else {
            analyzer.report_error(
                right.position,
                format!("Expected a member of enumeration `{enum_name}` after `.`"),
            );
            return Ok(());
        };
        let Some(member) = enumeration.member(&member_call.name) else {
            analyzer.report_error(
                right.position,
                format!(
                    "Enumeration `{enum_name}` has no member `{}`{}",
                    member_call.name,
                    suggest::hint(&member_call.name, enumeration.members.iter().map(|member| member.name.as_str()))
                ),
            );
            return Ok(());
        };
        if let (Some(decl), true) = (member.position, is_local) {
            analyzer.add_reference(right.position, decl, false);
        }
        analyzer.used_enum_members.insert(format!("{enum_name}.{}", member.name));

        let enum_type = member_type(enum_name);
        let mut lit_node = Node::create(
            NodeContent::Literal(NodeLiteral {
                value: Value::UnsignedInteger(Some(member.value)),
            }),
            pos,
        );
        lit_node.info.associated_type = enum_type.clone();
        lit_node.info.optimized_modifier = OptimizedResultModifier::LITERAL;
        info.associated_type = enum_type;
        info.optimized_result = Some(Box::new(lit_node));
        Ok(())
    }

    /// `value as enum<Name>`: a literal is checked now; any other value is checked at
    /// runtime by the generated checker function of `Name`.
    fn analyze_enum_cast(
        enum_name: &str,
        target: &TypeValue,
        eff_left: &Node,
        pos: Position,
        info: &mut NodeInfo,
        analyzer: &mut Analyzer,
    ) {
        let source = &eff_left.info.associated_type;
        if !matches!(
            source.kind,
            TypeBytecode::Int
                | TypeBytecode::UnsignedInt
                | TypeBytecode::Char
                | TypeBytecode::Any
                | TypeBytecode::Null
        ) {
            analyzer.report_error(
                pos,
                format!(
                    "Cannot cast {} to {}: only integers convert to an enumeration",
                    apica_common::operations::repr_type(source),
                    apica_common::operations::repr_type(target)
                ),
            );
            return;
        }

        let NodeContent::Literal(lit) = &eff_left.content else {
            analyzer.require_enum_checker(enum_name);
            return;
        };
        let converted = apica_common::operations::convert(
            &apica_common::results::Element::init(lit.value.clone()),
            target,
            false,
        );
        let is_member = |value: &Value| match value {
            Value::UnsignedInteger(Some(v)) => analyzer
                .enums
                .get(enum_name)
                .is_some_and(|e| e.has_value(*v)),
            _ => true,
        };
        match converted {
            Ok(converted) if is_member(&converted.value) => {
                if let (Value::UnsignedInteger(Some(v)), Some(enumeration)) = (&converted.value, analyzer.enums.get(enum_name))
                    && let Some(member) = enumeration.members.iter().find(|m| m.value == *v)
                {
                    let used = format!("{enum_name}.{}", member.name);
                    analyzer.used_enum_members.insert(used);
                }
                let mut lit_node = Node::create(
                    NodeContent::Literal(NodeLiteral { value: converted.value }),
                    pos,
                );
                lit_node.info.associated_type = target.clone();
                lit_node.info.optimized_modifier = OptimizedResultModifier::LITERAL;
                info.optimized_result = Some(Box::new(lit_node));
            }
            _ if analyzer.enums.get(enum_name).is_some_and(|e| e.is_flag) => analyzer.report_error(
                pos,
                format!(
                    "`{}` is not a combination of the members of the flag `{}`",
                    apica_common::operations::repr_value(&lit.value),
                    Analyzer::plain_name(enum_name)
                ),
            ),
            _ => analyzer.report_error(
                pos,
                format!(
                    "No member of {} has the value `{}`",
                    apica_common::operations::repr_type(&TypeValue::enumeration(enum_name, true)),
                    apica_common::operations::repr_value(&lit.value)
                ),
            ),
        }
    }

    /// `value ?? fallback`: the value, or the fallback when the value is null. The fallback
    /// has the type of the value, and the result is null only if the fallback can be.
    fn analyze_null_coalescing(
        left: &Node,
        right: &mut Node,
        pos: Position,
        info: &mut NodeInfo,
        analyzer: &mut Analyzer,
    ) {
        let (value_info, fallback_info) = (&left.info, &right.effective().info);
        info.associated_type = Analyzer::make_simple_type(TypeBytecode::Any, true);
        // A builtin function that returns nothing has the type of `null`.
        let has_no_value = |node: &Node| {
            node.info.is_void
                || node.info.associated_type.kind == TypeBytecode::Null
                    && !matches!(node.content, NodeContent::Literal(_))
        };
        if has_no_value(left) || has_no_value(right.effective()) {
            analyzer.report_error(pos, "Both operands of `??` must have a value");
            return;
        }
        let value_type = &value_info.associated_type;
        let fallback_type = fallback_info.associated_type.clone();
        let literal = match &left.content {
            NodeContent::Literal(literal) => Some(&literal.value),
            _ => None,
        };
        // `null ?? fallback`, or a constant known to be null.
        if value_type.kind == TypeBytecode::Null {
            info.associated_type = fallback_type;
            info.optimized_result = Some(Box::new(right.effective().clone()));
            return;
        }
        if !value_type.is_nullable || literal.is_some_and(|value| !value.is_null()) {
            analyzer.report_warning(
                pos,
                format!(
                    "The fallback of `??` is never used: the value of type {} is never null",
                    apica_common::operations::repr_type(value_type)
                ),
            );
        }
        let nullable = TypeValue { is_nullable: true, ..value_type.clone() };
        if !Analyzer::is_type_compatible(&nullable, &fallback_type) {
            analyzer.report_error(
                right.position,
                format!(
                    "The fallback of `??` must be {}, got {}",
                    apica_common::operations::repr_type(&nullable),
                    apica_common::operations::repr_type(&fallback_type)
                ),
            );
            return;
        }
        info.associated_type = TypeValue { is_nullable: fallback_type.is_nullable, ..nullable };
        Analyzer::coerce(right, &info.associated_type);
    }

    /// Whether `node` is `Alias::name`, a name exported by an imported file, or a static
    /// attribute of an imported structure.
    pub(crate) fn is_imported_name(node: &Node) -> bool {
        match &node.content {
            NodeContent::PackageCall(pkg) => {
                pkg.package_name != apica_common::constants::files::BUILTIN_PACKAGE_NAME
            }
            NodeContent::VarConstCall(call) => call.name.contains("::"),
            _ => false,
        }
    }

    /// `PI` when `node` is the builtin constant `APICA::PI`.
    pub(crate) fn builtin_constant_name(node: &Node) -> Option<&str> {
        let NodeContent::PackageCall(pkg) = &node.content else { return None };
        if pkg.package_name != apica_common::constants::files::BUILTIN_PACKAGE_NAME {
            return None;
        }
        match &pkg.next.content {
            NodeContent::VarConstCall(vc)
                if crate::utils::constants::lookup_builtin_constant(&vc.name).is_some() =>
            {
                Some(&vc.name)
            }
            _ => None,
        }
    }

    fn contains_enum(ty: &TypeValue) -> bool {
        ty.enum_name.is_some() || ty.contained.iter().any(Self::contains_enum)
    }

    /// Enumeration targeted by `as` when `right` is an `enum<Name>` type.
    fn enum_cast_target(right: &Node) -> Option<&str> {
        match &right.effective().content {
            NodeContent::Literal(NodeLiteral { value: Value::Type(tv) }) => tv.enum_name.as_deref(),
            _ => None,
        }
    }

    pub fn analyze(
        &mut self,
        pos: Position,
        info: &mut NodeInfo,
        analyzer: &mut Analyzer,
    ) -> Result<(), InternalError> {
        self.analyze_operands(pos, info, analyzer)?;
        if !analyzer.in_dead_code {
            comparisons::check(self, pos, analyzer);
        }
        if self.operator == TokenKind::Equals
            && let Some(right) = &self.right
        {
            branches::check_assignment(&self.left, right, analyzer);
        }
        Ok(())
    }

    fn analyze_operands(
        &mut self,
        pos: Position,
        info: &mut NodeInfo,
        analyzer: &mut Analyzer,
    ) -> Result<(), InternalError> {
        if matches!(self.operator, TokenKind::Dot | TokenKind::QuestionDot)
            && let Some(enum_name) = analyzer.enum_access_target(&self.left) {
                return self.analyze_enum_member(&enum_name, pos, info, analyzer);
            }
        if matches!(self.operator, TokenKind::Dot | TokenKind::QuestionDot)
            && let Some(struct_key) = analyzer.struct_access_target(&self.left)
        {
            return self.report_missing_static(&struct_key, info, analyzer);
        }

        let left_is_this = matches!(&self.left.content,
            NodeContent::VarConstCall(vc) if vc.name == crate::nodes::declarations::structure::THIS_NAME);
        analyzer.this_as_receiver =
            left_is_this && matches!(self.operator, TokenKind::Dot | TokenKind::QuestionDot);
        self.left.analyze(analyzer)?;
        analyzer.this_as_receiver = false;
        let eff_left = self.left.effective().clone();
        let left_type = &eff_left.info.associated_type;
        if self.operator == TokenKind::QuestionDot
            && !left_type.is_nullable
            && !matches!(left_type.kind, TypeBytecode::Any | TypeBytecode::Null)
        {
            analyzer.report_warning(
                pos,
                format!(
                    "`?.` is not needed: the value of type {} is never null, `.` is enough",
                    apica_common::operations::repr_type(left_type)
                ),
            );
        }
        let mutates = self.right.is_none() || Analyzer::is_assignment_operator(self.operator);
        if mutates && let Some(name) = Self::builtin_constant_name(&self.left) {
            analyzer.report_error(pos, format!("Cannot modify the builtin constant `APICA::{name}`"));
            info.associated_type = eff_left.info.associated_type;
            return Ok(());
        }
        if mutates && Self::is_imported_name(&self.left) {
            analyzer.report_error(
                pos,
                "Cannot modify a variable of another file: export a function that changes it",
            );
            info.associated_type = eff_left.info.associated_type;
            return Ok(());
        }

        let place_method = self.place_method();
        let Some(right_node) = &mut self.right else {
            if Self::is_conditional_attribute(&self.left) {
                analyzer.report_error(pos, "`?.` cannot be changed: compare the instance with `null` first");
            }
            // `x++` and `x--`.
            super::operand_types::check_unary(self.operator, &eff_left.info.associated_type, pos, analyzer);
            Self::check_attribute_mutation(&self.left, pos, analyzer);
            if let Some(root) = Self::extract_root_var_name(&eff_left) {
                analyzer.mark_symbol_mutated(root);
            }
            if let NodeContent::VarConstCall(vc) = &eff_left.content {
                vc.reject_function_target(pos, analyzer);
                analyzer.mark_symbol_mutated(&vc.name);
                if let Some(sym) = analyzer.lookup_symbol(&vc.name)
                    && sym.is_const {
                        analyzer.report_error(
                            pos,
                            format!("Cannot mutate constant `{}`", display_name(&sym.name)),
                        );
                    }
            }
            info.associated_type = eff_left.info.associated_type;
            return Ok(());
        };

        if matches!(self.operator, TokenKind::Dot | TokenKind::QuestionDot)
            && let Some(struct_key) = Analyzer::struct_of_type(&eff_left.info.associated_type)
            && !Self::is_builtin_struct_method(struct_key, right_node, analyzer)
        {
            let struct_key = struct_key.to_string();
            return self.analyze_struct_member(&struct_key, pos, info, analyzer);
        }

        if let Some(method) = place_method {
            return self.analyze_place_method(method, pos, info, analyzer);
        }
        if matches!(self.operator, TokenKind::Dot | TokenKind::QuestionDot) {
            match &right_node.content {
                NodeContent::FunctionCall(fn_call) => {
                    if let Some(m_info) = lookup_method_call(&fn_call.name, &fn_call.parameters) {
                        if super::value_methods::is_value_method(m_info.bytecode) {
                            return self.analyze_value_method(m_info.bytecode, pos, info, analyzer);
                        }
                        if !fn_call.parameters.is_empty() {
                            analyzer.report_error(
                                right_node.position,
                                format!("Builtin method `{}` takes 0 arguments", fn_call.name),
                            );
                        }
                        info.associated_type = m_info.value_type(self.operator == TokenKind::QuestionDot);
                        // A non-null error always has a name.
                        if m_info.bytecode == BuiltinMethodBytecode::Name
                            && !eff_left.info.associated_type.is_nullable
                            && self.operator == TokenKind::Dot
                        {
                            info.associated_type.is_nullable = false;
                        }
                        folding::fold_method(&self.left, m_info.bytecode, &[], info, pos, analyzer);
                    } else {
                        analyzer.report_error(
                            right_node.position,
                            format!("Unknown builtin method `{}`{}", fn_call.name, renamed_method_hint(&fn_call.name)),
                        );
                        info.associated_type = Analyzer::make_simple_type(TypeBytecode::Any, true);
                    }
                }
                NodeContent::VarConstCall(vc) => {
                    if let Some(m_info) = lookup_builtin_method(&vc.name)
                        .filter(|m| m.bytecode.is_property())
                    {
                        info.associated_type = m_info.value_type(self.operator == TokenKind::QuestionDot);
                        folding::fold_method(&self.left, m_info.bytecode, &[], info, pos, analyzer);
                    } else {
                        analyzer.report_error(
                            right_node.position,
                            format!("Unknown member property `{}`{}", vc.name, renamed_method_hint(&vc.name)),
                        );
                        info.associated_type = Analyzer::make_simple_type(TypeBytecode::Any, true);
                    }
                }
                _ => {
                    analyzer.report_error(
                        right_node.position,
                        "Expected method or property name after `.`",
                    );
                    info.associated_type = Analyzer::make_simple_type(TypeBytecode::Any, true);
                }
            }
            return Ok(());
        }

        // The right operand of `false && x` and `true || x` is not evaluated.
        let is_skipped = match self.operator {
            TokenKind::AmpersandAmpersand => self.left.known_truth() == Some(false),
            TokenKind::PipePipe => self.left.known_truth() == Some(true),
            _ => false,
        };
        // `x != null && x.f()`, `x == null || x.f()`: `x` is not null on the right.
        let guard = match self.operator {
            TokenKind::AmpersandAmpersand => crate::core::narrowing::non_null_facts(&self.left, true),
            TokenKind::PipePipe => crate::core::narrowing::non_null_facts(&self.left, false),
            _ => Vec::new(),
        };
        analyzer.with_non_null(&guard, |analyzer| {
            analyzer.analyze_branch(is_skipped, |analyzer| right_node.analyze(analyzer))
        })?;
        let mut eff_right = right_node.effective().clone();
        if self.operator == TokenKind::Equals && Analyzer::list_literal_as_set(right_node, &eff_left.info.associated_type) {
            eff_right.info.associated_type = right_node.info.associated_type.clone();
        }
        certain_errors::check_operation(self.operator, &eff_left, &eff_right, pos, analyzer);
        // Two literals are folded, which reports the operations that fail.
        let both_literals = matches!(
            (&eff_left.content, &eff_right.content),
            (NodeContent::Literal(_), NodeContent::Literal(_))
        );
        super::operand_types::check_binary(
            self.operator,
            &eff_left.info.associated_type,
            &eff_right.info.associated_type,
            !both_literals,
            pos,
            analyzer,
        );

        // `numbers == [1, 2]`: the elements of the literal are of the type of the others.
        if matches!(self.operator, TokenKind::EqualsEquals | TokenKind::BangEquals) {
            let (left_type, right_type) = (&eff_left.info.associated_type, &eff_right.info.associated_type);
            let is_literal = |node: &Node| matches!(node.content, NodeContent::ListLiteral(_) | NodeContent::DictLiteral(_));
            if is_literal(right_node) && Analyzer::is_type_compatible(left_type, right_type) {
                Analyzer::coerce(right_node, left_type);
            } else if is_literal(&self.left) && Analyzer::is_type_compatible(right_type, left_type) {
                Analyzer::coerce(&mut self.left, right_type);
            }
        }

        if self.operator == TokenKind::LeftBracket {
            certain_errors::check_index(&self.left, right_node, analyzer);
            let idx_ty = &eff_right.info.associated_type;
            let target_ty = &eff_left.info.associated_type;
            info.associated_type = match target_ty.kind {
                TypeBytecode::List => {
                    if !matches!(
                        idx_ty.kind,
                        TypeBytecode::Int | TypeBytecode::UnsignedInt | TypeBytecode::Any
                    ) {
                        analyzer.report_error(
                            right_node.position,
                            format!("Index expression must be <int> or <uint>, got {}", apica_common::operations::repr_type(idx_ty)),
                        );
                    }
                    target_ty
                        .contained
                        .first()
                        .cloned()
                        .unwrap_or_else(|| Analyzer::make_simple_type(TypeBytecode::Any, true))
                }
                TypeBytecode::Dict => {
                    if let Some(expected) = target_ty.contained.first()
                        && !Analyzer::is_type_compatible(expected, idx_ty) {
                            analyzer.report_error(
                                right_node.position,
                                format!("Dictionary key must be {}, got {}", apica_common::operations::repr_type(expected), apica_common::operations::repr_type(idx_ty)),
                            );
                        }
                    target_ty
                        .contained
                        .get(1)
                        .cloned()
                        .unwrap_or_else(|| Analyzer::make_simple_type(TypeBytecode::Any, true))
                }
                TypeBytecode::String => {
                    if !matches!(
                        idx_ty.kind,
                        TypeBytecode::Int | TypeBytecode::UnsignedInt | TypeBytecode::Any
                    ) {
                        analyzer.report_error(
                            right_node.position,
                            format!("Index expression must be <int> or <uint>, got {}", apica_common::operations::repr_type(idx_ty)),
                        );
                    }
                    Analyzer::make_simple_type(TypeBytecode::Char, false)
                }
                TypeBytecode::Any => Analyzer::make_simple_type(TypeBytecode::Any, true),
                _ => {
                    analyzer.report_error(
                        self.left.position,
                        format!("Cannot index into value of type {}", apica_common::operations::repr_type(target_ty)),
                    );
                    Analyzer::make_simple_type(TypeBytecode::Any, true)
                }
            };
            return Ok(());
        }

        if self.operator == TokenKind::QuestionQuestion {
            Self::analyze_null_coalescing(&eff_left, right_node, pos, info, analyzer);
            return Ok(());
        }

        if self.operator == TokenKind::As {
            if let NodeContent::Literal(NodeLiteral {
                                            value: Value::Type(tv),
                                        }) = &eff_right.content
            {
                info.associated_type = (**tv).clone();
            } else if let NodeContent::Typeof(t) = &eff_right.content {
                info.associated_type = analyzer
                    .resolve_type(&t.target_type)
                    .unwrap_or_else(|| Analyzer::make_simple_type(TypeBytecode::Any, true));
            } else if eff_right.info.associated_type.kind != TypeBytecode::Type
                && eff_right.info.associated_type.kind != TypeBytecode::Any
            {
                analyzer.report_error(
                    right_node.position,
                    format!(
                        "Right operand of `as` must be a type expression, got {}",
                        apica_common::operations::repr_type(&eff_right.info.associated_type)
                    ),
                );
                info.associated_type = Analyzer::make_simple_type(TypeBytecode::Any, true);
            } else {
                info.associated_type = Analyzer::make_simple_type(TypeBytecode::Any, true);
            }

            // Converting a value that is never null never gives null (it gives a value or
            // throws), whatever the nullability written after `as`.
            let source = &eff_left.info.associated_type;
            let written = info.associated_type.clone();
            if !source.is_nullable && source.kind != TypeBytecode::Any {
                info.associated_type.is_nullable = false;
            }
            // `x as int!` when `x` is already an `int!`.
            let same_type = TypeValue { is_nullable: written.is_nullable, ..source.clone() } == written;
            if same_type
                && !matches!(source.kind, TypeBytecode::Any | TypeBytecode::Null)
                && (written.is_nullable || !source.is_nullable)
                && !matches!(eff_left.content, NodeContent::Literal(_))
            {
                analyzer.report_warning(
                    pos,
                    format!(
                        "This cast changes nothing: the value is already {}",
                        apica_common::operations::repr_type(source)
                    ),
                );
            }
            let target = info.associated_type.clone();
            // Enumeration casts and literals have their own, more precise, checks.
            if target.enum_name.is_none()
                && !matches!(eff_left.content, NodeContent::Literal(_))
                && !Self::cast_can_succeed(source, &target)
            {
                analyzer.report_error(
                    pos,
                    format!(
                        "Cannot cast {} to {}: this conversion always fails",
                        apica_common::operations::repr_type(source),
                        apica_common::operations::repr_type(&target)
                    ),
                );
                return Ok(());
            }
            if let Some(enum_name) = &target.enum_name {
                Self::analyze_enum_cast(enum_name, &target, &eff_left, pos, info, analyzer);
                return Ok(());
            }
            if target.contained.iter().any(Self::contains_enum) {
                analyzer.report_error(
                    pos,
                    format!(
                        "Cannot cast to {}: only a direct `as enum<…>` checks enumeration values",
                        apica_common::operations::repr_type(&target)
                    ),
                );
                return Ok(());
            }

            // A cast applied to a literal is evaluated now, with the runtime's own
            // conversion rules: impossible casts become compile errors.
            if target.kind != TypeBytecode::Any
                && let NodeContent::Literal(lit) = &eff_left.content {
                    match apica_common::operations::convert(
                        &apica_common::results::Element::init(lit.value.clone()),
                        &target,
                        false,
                    ) {
                        Ok(converted) => {
                            let mut lit_node = Node::create(
                                NodeContent::Literal(NodeLiteral { value: converted.value }),
                                pos,
                            );
                            lit_node.info.associated_type = target;
                            lit_node.info.optimized_modifier = OptimizedResultModifier::LITERAL;
                            info.optimized_result = Some(Box::new(lit_node));
                        }
                        Err(_) => analyzer.report_error(
                            pos,
                            format!(
                                "Cannot convert `{}` to {}",
                                apica_common::operations::repr_value(&lit.value),
                                apica_common::operations::repr_type(&target)
                            ),
                        ),
                    }
                }
            return Ok(());
        }

        if Analyzer::is_assignment_operator(self.operator) {
            if Self::is_conditional_attribute(&self.left) {
                analyzer.report_error(pos, "`?.` cannot be assigned: compare the instance with `null` first");
            }
            if let Some(root_name) = Self::extract_root_var_name(&self.left) {
                analyzer.mark_symbol_mutated(root_name);
            }

            if let NodeContent::BinaryOp(access) = &self.left.content
                && access.field_index.is_some()
            {
                analyzer.check_field_mutation(&self.left, pos);
                let field_type = eff_left.info.associated_type.clone();
                if !Analyzer::is_type_compatible(&field_type, &eff_right.info.associated_type) {
                    analyzer.report_error(
                        right_node.position,
                        format!(
                            "Incompatible assignment of {} to {}",
                            apica_common::operations::repr_type(&eff_right.info.associated_type),
                            apica_common::operations::repr_type(&field_type)
                        ),
                    );
                } else if self.operator == TokenKind::Equals {
                    Analyzer::coerce(right_node, &field_type);
                }
                info.associated_type = field_type;
                return Ok(());
            }

            if let NodeContent::BinaryOp(index_op) = &self.left.content
                && index_op.operator == TokenKind::LeftBracket {
                    Self::check_attribute_mutation(&index_op.left, pos, analyzer);
                    let target_ty = &index_op.left.effective().info.associated_type;
                    if target_ty.kind == TypeBytecode::String {
                        analyzer.report_error(
                            pos,
                            "Cannot assign to character index of immutable <string>",
                        );
                    } else if let Some(root_name) = Self::extract_root_var_name(&index_op.left)
                        && let Some(sym) = analyzer.lookup_symbol(root_name)
                            && sym.is_const {
                                analyzer.report_error(
                                    pos,
                                    format!("Cannot mutate constant {}", sym.name),
                                );
                            }

                    if !Analyzer::is_type_compatible(
                        &eff_left.info.associated_type,
                        &eff_right.info.associated_type,
                    ) {
                        analyzer.report_error(
                            right_node.position,
                            format!(
                                "Incompatible index assignment of {} to {}",
                                apica_common::operations::repr_type(&eff_right.info.associated_type), apica_common::operations::repr_type(&eff_left.info.associated_type)
                            ),
                        );
                    } else if self.operator == TokenKind::Equals {
                        Analyzer::coerce(right_node, &eff_left.info.associated_type);
                    }
                    info.associated_type = eff_left.info.associated_type;
                    return Ok(());
                }

            if let NodeContent::VarConstCall(vc) = &self.left.content {
                vc.reject_function_target(pos, analyzer);
                // `x = value`: `x` is null exactly when the value can be.
                if self.operator == TokenKind::Equals {
                    if eff_right.info.associated_type.is_nullable || eff_right.info.associated_type.kind == TypeBytecode::Null {
                        analyzer.forget_non_null(&vc.name);
                    } else {
                        analyzer.assume_non_null(&[&vc.name]);
                    }
                }
                if let Some(sym) = analyzer.lookup_symbol(&vc.name).cloned() {
                    if sym.is_const {
                        analyzer.report_error(
                            pos,
                            format!("Cannot assign to constant `{}`", display_name(&sym.name)),
                        );
                    } else if !Analyzer::is_type_compatible(
                        &sym.var_type,
                        &eff_right.info.associated_type,
                    ) {
                        analyzer.report_error(
                            right_node.position,
                            format!(
                                "Incompatible assignment of {} to {}",
                                apica_common::operations::repr_type(&eff_right.info.associated_type), apica_common::operations::repr_type(&sym.var_type)
                            ),
                        );
                    } else if self.operator == TokenKind::Equals
                        // A variable that holds a number converts the next one itself; a null one
                        // takes the value as it is.
                        && (sym.var_type.is_nullable
                            || matches!(
                                right_node.effective().content,
                                NodeContent::Literal(_) | NodeContent::ListLiteral(_) | NodeContent::DictLiteral(_)
                            )
                            || Analyzer::needs_runtime_check(&sym.var_type, &eff_right.info.associated_type))
                    {
                        Analyzer::coerce(right_node, &sym.var_type);
                    }
                }
            } else if !Analyzer::is_type_compatible(
                &eff_left.info.associated_type,
                &eff_right.info.associated_type,
            ) {
                analyzer.report_error(
                    right_node.position,
                    format!(
                        "Incompatible assignment of {} to {}",
                        apica_common::operations::repr_type(&eff_right.info.associated_type), apica_common::operations::repr_type(&eff_left.info.associated_type)
                    ),
                );
            } else if self.operator == TokenKind::Equals {
                Analyzer::coerce(right_node, &eff_left.info.associated_type);
            }
            info.associated_type = eff_left.info.associated_type;
            return Ok(());
        }

        // `false && x` and `true || x`, whatever `x` is: it is not evaluated.
        let decisive = match self.operator {
            TokenKind::AmpersandAmpersand => Some(false),
            TokenKind::PipePipe => Some(true),
            _ => None,
        };
        if decisive.is_some() && self.left.known_truth() == decisive {
            let value = Value::Boolean(decisive);
            let mut literal = Node::create(NodeContent::Literal(NodeLiteral { value }), pos);
            literal.info.associated_type = Analyzer::make_simple_type(TypeBytecode::Bool, false);
            literal.info.optimized_modifier = OptimizedResultModifier::LITERAL;
            info.associated_type = literal.info.associated_type.clone();
            info.optimized_result = Some(Box::new(literal));
            return Ok(());
        }

        let flag = Self::flag_of_operands(
            self.operator,
            &eff_left.info.associated_type,
            &eff_right.info.associated_type,
            analyzer,
        );
        if let (NodeContent::Literal(l_lit), NodeContent::Literal(r_lit)) =
            (&eff_left.content, &eff_right.content)
            && let Some(folded_val) =
                analyzer.fold_binary(self.operator, &l_lit.value, &r_lit.value, pos)
            {
                let assoc_ty = flag.clone().unwrap_or_else(|| Analyzer::type_of_value(&folded_val));
                let mut lit =
                    Node::create(NodeContent::Literal(NodeLiteral { value: folded_val }), pos);
                lit.info.associated_type = assoc_ty.clone();
                lit.info.optimized_modifier = OptimizedResultModifier::LITERAL;
                info.optimized_result = Some(Box::new(lit));
                info.associated_type = assoc_ty;
                return Ok(());
            }

        info.associated_type = match flag {
            Some(flag) => flag,
            None => Analyzer::infer_binary_type(
                self.operator,
                eff_left.info.associated_type,
                eff_right.info.associated_type,
            ),
        };
        Ok(())
    }

    /// `instance?.attribute` and `instance?.method(…)`: null, without evaluating the
    /// arguments, when the instance is null. The instance is evaluated once.
    fn emit_conditional_member(&self, emitter: &mut Emitter) -> Result<(), InternalError> {
        let mut receiver = (*self.left).clone();
        let is_place = match &receiver.effective().content {
            NodeContent::VarConstCall(_) => true,
            NodeContent::BinaryOp(op) => op.field_index.is_some() || op.operator == TokenKind::LeftBracket,
            NodeContent::UnaryOp(op) => op.operator == TokenKind::Star,
            _ => false,
        };
        if !is_place {
            emitter.settle_value(&mut receiver)?;
        } else if let Some(settled) = emitter.settle_place(&receiver)? {
            receiver = settled;
        }
        let receiver = &receiver;
        receiver.emit(emitter)?;
        emitter.write_op(ApicaBytecode::JumpIfNotNull)?;
        let member_patch = emitter.emit_jump_placeholder()?;
        emitter.write_op(ApicaBytecode::LoadNull)?;
        emitter.write_op(ApicaBytecode::Jump)?;
        let end_patch = emitter.emit_jump_placeholder()?;
        emitter.patch_jump(member_patch)?;
        if let Some(field) = self.field_index {
            emitter.write_op(ApicaBytecode::FieldGet)?;
            emitter.write_u16(field)?;
        } else if let Some(call) = self.method_call() {
            // The method receives the place of the instance, to change it.
            emitter.write_op(ApicaBytecode::Pop)?;
            emitter.emit_place_ref(receiver)?;
            call.emit(emitter)?;
            if call.effective().info.is_void {
                emitter.write_op(ApicaBytecode::LoadNull)?;
            }
        }
        emitter.patch_jump(end_patch)
    }

    /// Whether `node` is `instance?.attribute`, which cannot be assigned or referenced.
    pub(crate) fn is_conditional_attribute(node: &Node) -> bool {
        matches!(&node.content, NodeContent::BinaryOp(access) if access.operator == TokenKind::QuestionDot && access.field_index.is_some())
    }

    /// The type of `a | b`, `a & b` or `a ^ b` on two values of the same flag: that flag.
    fn flag_of_operands(op: TokenKind, left: &TypeValue, right: &TypeValue, analyzer: &Analyzer) -> Option<TypeValue> {
        if !matches!(op, TokenKind::Pipe | TokenKind::Ampersand | TokenKind::Hat) {
            return None;
        }
        let name = left.enum_name.as_ref()?;
        if right.enum_name.as_ref() != Some(name) || !analyzer.enums.get(&**name).is_some_and(|e| e.is_flag) {
            return None;
        }
        Some(TypeValue::enumeration(name.clone(), left.is_nullable || right.is_nullable))
    }
}

/// The members of `enumeration` as a constant `list<uint!>!`, in the order of the declaration.
pub(crate) fn enum_members_list(enumeration: &crate::core::analyzer::EnumSymbol) -> Value {
    let items = enumeration.members.iter().map(|member| Value::UnsignedInteger(Some(member.value))).collect();
    Value::List(Box::new(apica_common::values::ListValue {
        items: Some(items),
        r#type: TypeValue::new(TypeBytecode::UnsignedInt, false),
    }))
}

/// Type of the members of the enumeration `enum_name`: `enum<Name>!`, but `builtin<color>!` for the
/// colours of `APICA::Color`.
fn member_type(enum_name: &str) -> TypeValue {
    if enum_name == apica_common::constants::enums::COLOR_ENUM_NAME {
        return TypeValue::handle(apica_common::values::HandleType::Color, false);
    }
    TypeValue::enumeration(enum_name, false)
}
