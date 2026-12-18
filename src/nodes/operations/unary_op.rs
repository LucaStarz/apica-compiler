use std::io::Write;
use apica_common::bytecodes::{ApicaBytecode, TypeBytecode};
use apica_common::utils::InternalError;
use apica_common::values::{TypeValue, Value};
use crate::core::analyzer::Analyzer;
use crate::core::emitter::Emitter;
use crate::core::lints::constant_references::ConstantReference;
use crate::core::analyzer::structures::PlaceRoot;
use crate::nodes::operations::binary_op::NodeBinaryOperation;
use crate::nodes::literals::literal::NodeLiteral;
use crate::nodes::node::{Node, NodeContent, NodeInfo};
use crate::utils::indent::calculate_indent;
use crate::utils::optimized::OptimizedResultModifier;
use crate::utils::position::Position;
use crate::utils::token::TokenKind;

#[derive(Debug, Clone)]
pub struct NodeUnaryOperation {
    pub operator: TokenKind,
    pub operand: Box<Node>,
}

impl NodeUnaryOperation {
    pub fn show(&self, indent: &str, io: &mut dyn Write) -> Result<(), InternalError> {
        writeln!(io, "{indent}NodeUnaryOperation<op: {:?}>", self.operator)
            .map_err(|_| InternalError::WriteFailed)?;
        let mut indent_buf = [0u8; 512];
        self.operand
            .show(calculate_indent(indent, &mut indent_buf), io)
    }

    pub fn emit(&self, emitter: &mut Emitter) -> Result<(), InternalError> {
        // `++a[f()]` reads and writes `a[f()]`: `f` is called once, before.
        if matches!(self.operator, TokenKind::PlusPlus | TokenKind::MinusMinus)
            && let Some(settled) = emitter.settle_place(&self.operand)?
        {
            return Self { operator: self.operator, operand: Box::new(settled) }.emit_settled(emitter);
        }
        self.emit_settled(emitter)
    }

    fn emit_settled(&self, emitter: &mut Emitter) -> Result<(), InternalError> {
        // `&instance.attribute`, `&list[i]`: a reference following the attribute or the index.
        if self.operator == TokenKind::Ampersand && matches!(self.operand.content, NodeContent::BinaryOp(_)) {
            return emitter.emit_slot_ref(&self.operand);
        }
        if self.operator == TokenKind::Ampersand
            && let NodeContent::VarConstCall(vc) = &self.operand.content {
                let entry = emitter.get_variable(&vc.name);
                emitter.write_op(ApicaBytecode::ReferenceOf)?;
                emitter.write_bool(entry.is_global)?;
                return emitter.write_u16(entry.slot);
            }

        if matches!(self.operator, TokenKind::PlusPlus | TokenKind::MinusMinus) {
            let increment = self.operator == TokenKind::PlusPlus;
            if let NodeContent::UnaryOp(deref) = &self.operand.content
                && deref.operator == TokenKind::Star {
                    return emitter.emit_reference_step(&deref.operand, increment, false);
                }
            if let NodeContent::BinaryOp(access) = &self.operand.content
                && access.field_index.is_some()
            {
                return access.emit_field_step(emitter, increment, false);
            }
            if let NodeContent::BinaryOp(index_op) = &self.operand.content
                && index_op.emit_index_step(emitter, increment, false)? {
                    return Ok(());
                }
        }

        // `!(a < b)` is `a >= b`, `!(a == b && c)` is `a != b || !c`.
        if self.operator == TokenKind::Bang
            && let Some(negation) = negation(&self.operand)
        {
            return negation.emit(emitter);
        }

        // `!!ready`
        if self.operator == TokenKind::Bang
            && let NodeContent::UnaryOp(inner) = &self.operand.content
            && inner.operator == TokenKind::Bang
        {
            let ty = &inner.operand.effective().info.associated_type;
            if ty.kind == TypeBytecode::Bool && !ty.is_nullable {
                return inner.operand.emit(emitter);
            }
        }

        self.operand.emit(emitter)?;
        match self.operator {
            TokenKind::Minus => emitter.write_op(ApicaBytecode::Negate),
            TokenKind::Bang => emitter.write_op(ApicaBytecode::LogicalNot),
            TokenKind::Tilde => emitter.write_op(ApicaBytecode::BitwiseNot),
            TokenKind::PlusPlus => emitter.write_op(ApicaBytecode::LeftIncrement),
            TokenKind::MinusMinus => emitter.write_op(ApicaBytecode::LeftDecrement),
            TokenKind::Ampersand => emitter.write_op(ApicaBytecode::ReferenceOf),
            TokenKind::Star => emitter.write_op(ApicaBytecode::Dereference),
            _ => Ok(()),
        }
    }

    /// Whether a reference can designate what `node` does: a variable, an attribute, or
    /// an element (`list[i]`, `dict[key]`) of one of them or of a reference (`(*r)[i]`).
    fn is_referenceable(node: &Node) -> bool {
        match &node.content {
            NodeContent::VarConstCall(_) => true,
            NodeContent::BinaryOp(access) if access.field_index.is_some() => true,
            NodeContent::BinaryOp(access) if access.operator == TokenKind::LeftBracket => {
                matches!(&access.left.content, NodeContent::UnaryOp(deref) if deref.operator == TokenKind::Star)
                    || Self::is_referenceable(&access.left)
            }
            _ => false,
        }
    }

    fn is_character_access(node: &Node) -> bool {
        matches!(&node.content, NodeContent::BinaryOp(access)
            if access.operator == TokenKind::LeftBracket
                && access.left.effective().info.associated_type.kind == TypeBytecode::String)
    }

    pub fn analyze(
        &mut self,
        pos: Position,
        info: &mut NodeInfo,
        analyzer: &mut Analyzer,
    ) -> Result<(), InternalError> {
        self.operand.analyze(analyzer)?;
        let eff_op = self.operand.effective().clone();
        if matches!(
            self.operator,
            TokenKind::PlusPlus | TokenKind::MinusMinus | TokenKind::Ampersand
        ) && let Some(name) = NodeBinaryOperation::builtin_constant_name(&self.operand)
        {
            analyzer.report_error(
                pos,
                format!("Cannot modify or reference the builtin constant `APICA::{name}`"),
            );
            info.associated_type = eff_op.info.associated_type;
            return Ok(());
        }
        if matches!(
            self.operator,
            TokenKind::PlusPlus | TokenKind::MinusMinus | TokenKind::Ampersand
        ) && NodeBinaryOperation::is_imported_name(&self.operand)
        {
            analyzer.report_error(
                pos,
                "Cannot modify or reference a variable of another file: export a function that uses it",
            );
            info.associated_type = eff_op.info.associated_type;
            return Ok(());
        }

        if matches!(
            self.operator,
            TokenKind::PlusPlus | TokenKind::MinusMinus | TokenKind::Ampersand
        ) {
            if NodeBinaryOperation::is_conditional_attribute(&self.operand) {
                analyzer.report_error(pos, "`?.` cannot be changed or referenced: compare the instance with `null` first");
            }
            NodeBinaryOperation::check_attribute_mutation(&self.operand, pos, analyzer);
        }
        if matches!(self.operator, TokenKind::PlusPlus | TokenKind::MinusMinus) {
            if let Some(root) = NodeBinaryOperation::extract_root_var_name(&eff_op) {
                analyzer.mark_symbol_mutated(root);
                if let Some(sym) = analyzer.lookup_symbol(root)
                    && sym.is_const && !matches!(eff_op.content, NodeContent::VarConstCall(_)) {
                        analyzer.report_error(pos, format!("Cannot mutate constant {}", sym.name));
                    }
            }
            if let NodeContent::VarConstCall(vc) = &eff_op.content {
                vc.reject_function_target(pos, analyzer);
                analyzer.mark_symbol_mutated(&vc.name);
                if let Some(sym) = analyzer.lookup_symbol(&vc.name)
                    && sym.is_const {
                        analyzer.report_error(
                            pos,
                            format!("Cannot mutate constant {}", sym.name),
                        );
                    }
            }
        }

        super::operand_types::check_unary(self.operator, &eff_op.info.associated_type, pos, analyzer);
        if self.operator == TokenKind::Bang {
            crate::core::lints::style::check_negated_comparison(&self.operand, pos, analyzer);
        }
        // `~bits` on a flag keeps the bits of its members: `bits ^ mask`.
        if self.operator == TokenKind::Tilde
            && let Some(name) = &eff_op.info.associated_type.enum_name
            && let Some(flag) = analyzer.enums.get(&**name).filter(|e| e.is_flag)
        {
            let flag_type = TypeValue::enumeration(name.clone(), eff_op.info.associated_type.is_nullable);
            let mask = flag.mask();
            let mut complement = match &eff_op.content {
                NodeContent::Literal(NodeLiteral { value: Value::UnsignedInteger(Some(bits)) }) => {
                    let mut literal = Node::create(NodeContent::Literal(NodeLiteral { value: Value::UnsignedInteger(Some(bits ^ mask)) }), pos);
                    literal.info.optimized_modifier = OptimizedResultModifier::LITERAL;
                    literal
                }
                _ => {
                    let mut mask_node = Node::create(NodeContent::Literal(NodeLiteral { value: Value::UnsignedInteger(Some(mask)) }), pos);
                    mask_node.info.associated_type = flag_type.clone();
                    mask_node.info.optimized_modifier = OptimizedResultModifier::LITERAL;
                    Node::create(
                        NodeContent::BinaryOp(NodeBinaryOperation {
                            operator: TokenKind::Hat,
                            left: self.operand.clone(),
                            right: Some(Box::new(mask_node)),
                            field_index: None,
                        }),
                        pos,
                    )
                }
            };
            complement.info.associated_type = flag_type.clone();
            info.associated_type = flag_type;
            info.optimized_result = Some(Box::new(complement));
            return Ok(());
        }
        if let NodeContent::Literal(lit) = &eff_op.content
            && let Some(folded_val) = analyzer.fold_unary(self.operator, &lit.value) {
                let mut lit_node =
                    Node::create(NodeContent::Literal(NodeLiteral { value: folded_val }), pos);
                lit_node.info.associated_type = Analyzer::type_of_value(
                    if let NodeContent::Literal(literal) = &lit_node.content {
                        &literal.value
                    } else {
                        unreachable!()
                    },
                );
                lit_node.info.optimized_modifier = OptimizedResultModifier::LITERAL;
                info.associated_type = lit_node.info.associated_type.clone();
                info.optimized_result = Some(Box::new(lit_node));
                return Ok(());
            }

        info.associated_type = match self.operator {
            TokenKind::Bang => Analyzer::make_simple_type(TypeBytecode::Bool, false),
            TokenKind::Ampersand => {
                if Self::is_character_access(&self.operand) {
                    analyzer.report_error(pos, "A character of a string cannot be referenced");
                } else if !Self::is_referenceable(&self.operand) {
                    analyzer.report_error(
                        pos,
                        "Only a variable, an attribute, an element of a list or a value of a dict can be \
                         referenced",
                    );
                }
                if let Some(root) = NodeBinaryOperation::extract_root_var_name(&eff_op) {
                    analyzer.mark_symbol_mutated(root);
                }
                let mut referenced = eff_op.info.associated_type.clone();
                if let NodeContent::VarConstCall(vc) = &eff_op.content {
                    vc.reject_function_target(pos, analyzer);
                    analyzer.mark_symbol_mutated(&vc.name);
                    // The reference can set the variable to null: it has its declared type.
                    analyzer.forget_non_null(&vc.name);
                    if let Some(sym) = analyzer.lookup_symbol(&vc.name) {
                        referenced = sym.var_type.clone();
                    }
                }
                if let PlaceRoot::Variable { name, is_const } = analyzer.place_info(&self.operand).root {
                    if let Some(symbol) = analyzer.lookup_symbol(&name) {
                        let declaration = symbol.position;
                        analyzer.referenced_symbols.insert(declaration);
                    }
                    if is_const {
                        let module = analyzer.current_module;
                        analyzer.constant_references.push(ConstantReference { module, position: pos, name });
                    }
                }
                TypeValue::with_contained(TypeBytecode::Reference, false, vec![referenced])
            }
            TokenKind::Star => {
                if eff_op.info.associated_type.kind == TypeBytecode::Reference
                    && eff_op.info.associated_type.contained.len() == 1
                {
                    eff_op.info.associated_type.contained[0].clone()
                } else {
                    if eff_op.info.associated_type.kind != TypeBytecode::Any {
                        analyzer.report_error(
                            pos,
                            format!(
                                "Cannot dereference non-reference type {}",
                                apica_common::operations::repr_type(&eff_op.info.associated_type)
                            ),
                        );
                    }
                    Analyzer::make_simple_type(TypeBytecode::Any, true)
                }
            }
            TokenKind::Minus | TokenKind::Tilde => {
                // Arithmetic on an enumeration value or a handle gives a plain number.
                eff_op.info.associated_type.without_nominal()
            }
            _ => eff_op.info.associated_type,
        };
        Ok(())
    }
}
/// The operator whose result is the opposite of `operator` on values of these types: `>=` for
/// `<` on integers or characters (not on floats: a comparison with NaN is always false).
fn opposite_comparison(operator: TokenKind, left: &TypeValue, right: &TypeValue) -> Option<TokenKind> {
    use TypeBytecode as T;
    let is_ordered = |ty: &TypeValue| !ty.is_nullable && matches!(ty.kind, T::Int | T::UnsignedInt | T::Char);
    match operator {
        TokenKind::EqualsEquals => return Some(TokenKind::BangEquals),
        TokenKind::BangEquals => return Some(TokenKind::EqualsEquals),
        _ => {}
    }
    if !is_ordered(left) || !is_ordered(right) || (left.kind == T::Char) != (right.kind == T::Char) {
        return None;
    }
    Some(match operator {
        TokenKind::Less => TokenKind::GreaterEquals,
        TokenKind::LessEquals => TokenKind::Greater,
        TokenKind::Greater => TokenKind::LessEquals,
        TokenKind::GreaterEquals => TokenKind::Less,
        _ => return None,
    })
}

/// `!node` written without `!`, when it costs no more: a comparison turned over, the operand
/// of a `!` on a `bool!`, or `&&` and `||` whose operands can both be turned over.
pub(crate) fn negation(node: &Node) -> Option<Node> {
    let target = node.effective();
    if node.info.coerce_to.is_some() {
        return None;
    }
    let content = match &target.content {
        NodeContent::UnaryOp(inner) if inner.operator == TokenKind::Bang => {
            let ty = &inner.operand.effective().info.associated_type;
            return (ty.kind == TypeBytecode::Bool && !ty.is_nullable).then(|| (*inner.operand).clone());
        }
        NodeContent::BinaryOp(binary) => {
            let right = binary.right.as_deref()?;
            match binary.operator {
                TokenKind::AmpersandAmpersand | TokenKind::PipePipe => {
                    let operator = if binary.operator == TokenKind::AmpersandAmpersand {
                        TokenKind::PipePipe
                    } else {
                        TokenKind::AmpersandAmpersand
                    };
                    NodeContent::BinaryOp(crate::nodes::operations::binary_op::NodeBinaryOperation {
                        operator,
                        left: Box::new(negation(&binary.left)?),
                        right: Some(Box::new(negation(right)?)),
                        ..binary.clone()
                    })
                }
                operator => {
                    let left_type = &binary.left.effective().info.associated_type;
                    let right_type = &right.effective().info.associated_type;
                    NodeContent::BinaryOp(crate::nodes::operations::binary_op::NodeBinaryOperation {
                        operator: opposite_comparison(operator, left_type, right_type)?,
                        ..binary.clone()
                    })
                }
            }
        }
        _ => return None,
    };
    let mut negated = Node::create(content, target.position);
    negated.info.associated_type = target.info.associated_type.clone();
    Some(negated)
}
