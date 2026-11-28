use std::io::Write;
use apica_common::bytecodes::{ApicaBytecode, TypeBytecode};
use apica_common::utils::InternalError;
use apica_common::values::Value;
use crate::core::analyzer::Analyzer;
use crate::core::emitter::Emitter;
use crate::nodes::literals::literal::NodeLiteral;
use crate::nodes::node::{Node, NodeContent, NodeInfo};
use crate::utils::indent::calculate_indent;
use crate::utils::optimized::OptimizedResultModifier;
use crate::utils::position::Position;
use crate::utils::token::TokenKind;

#[derive(Debug, Clone)]
pub struct NodeBinaryOperation {
    pub operator: TokenKind,
    pub left: Box<Node>,
    pub right: Option<Box<Node>>,
}

impl NodeBinaryOperation {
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
        let (Some(index_expr), NodeContent::VarConstCall(vc)) = (&self.right, &self.left.content)
        else {
            return Ok(false);
        };
        if self.operator != TokenKind::LeftBracket {
            return Ok(false);
        }
        let entry = emitter.get_variable(&vc.name);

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
        emitter.write_op(if entry.is_global {
            ApicaBytecode::StoreGlobal
        } else {
            ApicaBytecode::StoreVar
        })?;
        emitter.write_u16(entry.slot)?;
        if !postfix {
            self.emit(emitter)?;
        }
        Ok(true)
    }

    fn compound_arithmetic_op(op: TokenKind) -> ApicaBytecode {
        match op {
            TokenKind::PlusEquals => ApicaBytecode::Add,
            TokenKind::MinusEquals => ApicaBytecode::Subtract,
            TokenKind::StarEquals => ApicaBytecode::Multiply,
            TokenKind::SlashEquals => ApicaBytecode::Divide,
            TokenKind::PercentEquals => ApicaBytecode::Modulo,
            TokenKind::LeftShiftEquals => ApicaBytecode::LeftShift,
            TokenKind::RightShiftEquals => ApicaBytecode::RightShift,
            TokenKind::AmpersandEquals => ApicaBytecode::BitwiseAnd,
            TokenKind::PipeEquals => ApicaBytecode::BitwiseOr,
            TokenKind::HatEquals => ApicaBytecode::BitwiseXor,
            _ => ApicaBytecode::Add,
        }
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
        let Some(right) = &self.right else {
            let increment = self.operator == TokenKind::PlusPlus;
            if let NodeContent::UnaryOp(deref) = &self.left.content {
                if deref.operator == TokenKind::Star {
                    return emitter.emit_reference_step(&deref.operand, increment, true);
                }
            }
            if let NodeContent::BinaryOp(index_op) = &self.left.content {
                if index_op.emit_index_step(emitter, increment, true)? {
                    return Ok(());
                }
            }
            self.left.emit(emitter)?;
            return match self.operator {
                TokenKind::PlusPlus => emitter.write_op(ApicaBytecode::RightIncrement),
                TokenKind::MinusMinus => emitter.write_op(ApicaBytecode::RightDecrement),
                _ => Ok(()),
            };
        };

        if matches!(self.operator, TokenKind::Dot | TokenKind::QuestionDot) {
            self.left.emit(emitter)?;
            if let NodeContent::FunctionCall(fn_call) = &right.content {
                if let Some(m_info) = crate::utils::constants::lookup_builtin_method(&fn_call.name)
                {
                    emitter.write_op(ApicaBytecode::BuiltinMethodCall)?;
                    return emitter.write_u32(m_info.bytecode as u32);
                }
            } else if let NodeContent::VarConstCall(vc) = &right.content {
                emitter.write_op(if self.operator == TokenKind::QuestionDot {
                    ApicaBytecode::ConditionalMemberAccess
                } else {
                    ApicaBytecode::MemberAccess
                })?;
                return emitter.write_string(&vc.name);
            }
            return Ok(());
        }

        if self.operator == TokenKind::LeftBracket {
            self.left.emit(emitter)?;
            right.emit(emitter)?;
            return emitter.write_op(ApicaBytecode::IndexAccess);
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

        if Analyzer::is_assignment_operator(self.operator) {
            // 1. Indexation : `arr[i] = val` ou `dict["k"] += val`
            if let NodeContent::BinaryOp(index_op) = &self.left.content {
                if index_op.operator == TokenKind::LeftBracket {
                    if let Some(index_expr) = &index_op.right {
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

                        if let NodeContent::VarConstCall(vc) = &index_op.left.content {
                            let entry = emitter.get_variable(&vc.name);
                            emitter.write_op(if entry.is_global {
                                ApicaBytecode::StoreGlobal
                            } else {
                                ApicaBytecode::StoreVar
                            })?;
                            return emitter.write_u16(entry.slot);
                        } else if let NodeContent::UnaryOp(deref_op) = &index_op.left.content {
                            if deref_op.operator == TokenKind::Star {
                                deref_op.operand.emit(emitter)?;
                                emitter.write_op(ApicaBytecode::Assign)?;
                                return emitter.write_op(ApicaBytecode::Pop);
                            }
                        }
                        return Ok(());
                    }
                }
            }

            // 2. Déréférencement : `*ptr = val` ou `*ptr += val`
            if let NodeContent::UnaryOp(deref_op) = &self.left.content {
                if deref_op.operator == TokenKind::Star {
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

        self.left.emit(emitter)?;
        right.emit(emitter)?;
        let op = match self.operator {
            TokenKind::As => ApicaBytecode::Cast,
            TokenKind::Plus => ApicaBytecode::Add,
            TokenKind::PlusEquals => ApicaBytecode::AddAssignment,
            TokenKind::Minus => ApicaBytecode::Subtract,
            TokenKind::MinusEquals => ApicaBytecode::SubtractAssignment,
            TokenKind::Star => ApicaBytecode::Multiply,
            TokenKind::StarEquals => ApicaBytecode::MultiplyAssignment,
            TokenKind::Slash => ApicaBytecode::Divide,
            TokenKind::SlashEquals => ApicaBytecode::DivideAssignment,
            TokenKind::Percent => ApicaBytecode::Modulo,
            TokenKind::PercentEquals => ApicaBytecode::ModuloAssignment,
            TokenKind::LeftShift => ApicaBytecode::LeftShift,
            TokenKind::LeftShiftEquals => ApicaBytecode::LeftShiftAssignment,
            TokenKind::RightShift => ApicaBytecode::RightShift,
            TokenKind::RightShiftEquals => ApicaBytecode::RightShiftAssignment,
            TokenKind::Ampersand => ApicaBytecode::BitwiseAnd,
            TokenKind::AmpersandEquals => ApicaBytecode::BitwiseAndAssignment,
            TokenKind::Pipe => ApicaBytecode::BitwiseOr,
            TokenKind::PipeEquals => ApicaBytecode::BitwiseOrAssignment,
            TokenKind::Hat => ApicaBytecode::BitwiseXor,
            TokenKind::HatEquals => ApicaBytecode::BitwiseXorAssignment,
            TokenKind::EqualsEquals => ApicaBytecode::Equals,
            TokenKind::BangEquals => ApicaBytecode::NotEquals,
            TokenKind::Less => ApicaBytecode::LessThan,
            TokenKind::LessEquals => ApicaBytecode::LessOrEquals,
            TokenKind::Greater => ApicaBytecode::GreaterThan,
            TokenKind::GreaterEquals => ApicaBytecode::GreaterOrEquals,
            _ => return Ok(()),
        };
        emitter.write_op(op)
    }

    pub fn analyze(
        &mut self,
        pos: Position,
        info: &mut NodeInfo,
        analyzer: &mut Analyzer,
    ) -> Result<(), InternalError> {
        self.left.analyze(analyzer)?;
        let eff_left = self.left.effective().clone();

        let Some(right_node) = &mut self.right else {
            if let Some(root) = Self::extract_root_var_name(&eff_left) {
                analyzer.mark_symbol_mutated(root);
            }
            if let NodeContent::VarConstCall(vc) = &eff_left.content {
                analyzer.mark_symbol_mutated(&vc.name);
                if let Some(sym) = analyzer.lookup_symbol(&vc.name) {
                    if sym.is_const {
                        analyzer.report_error(
                            pos,
                            format!("Cannot mutate constant `{}`", sym.name),
                        );
                    }
                }
            }
            info.associated_type = eff_left.info.associated_type;
            return Ok(());
        };

        if matches!(self.operator, TokenKind::Dot | TokenKind::QuestionDot) {
            match &right_node.content {
                NodeContent::FunctionCall(fn_call) => {
                    if let Some(m_info) =
                        crate::utils::constants::lookup_builtin_method(&fn_call.name)
                    {
                        if !fn_call.parameters.is_empty() {
                            analyzer.report_error(
                                right_node.position,
                                format!("Builtin method `{}` takes 0 arguments", fn_call.name),
                            );
                        }
                        info.associated_type = Analyzer::make_simple_type(
                            m_info.return_type,
                            m_info.is_nullable || self.operator == TokenKind::QuestionDot,
                        );
                    } else {
                        analyzer.report_error(
                            right_node.position,
                            format!("Unknown builtin method `{}`", fn_call.name),
                        );
                        info.associated_type = Analyzer::make_simple_type(TypeBytecode::Any, true);
                    }
                }
                NodeContent::VarConstCall(vc) => {
                    if let Some(m_info) = crate::utils::constants::lookup_builtin_method(&vc.name) {
                        info.associated_type = Analyzer::make_simple_type(
                            m_info.return_type,
                            m_info.is_nullable || self.operator == TokenKind::QuestionDot,
                        );
                    } else {
                        analyzer.report_error(
                            right_node.position,
                            format!("Unknown member property `{}`", vc.name),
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

        right_node.analyze(analyzer)?;
        let eff_right = right_node.effective().clone();

        if self.operator == TokenKind::LeftBracket {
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
                    if let Some(expected) = target_ty.contained.first() {
                        if !Analyzer::is_type_compatible(expected, idx_ty) {
                            analyzer.report_error(
                                right_node.position,
                                format!("Dictionary key must be {}, got {}", apica_common::operations::repr_type(expected), apica_common::operations::repr_type(idx_ty)),
                            );
                        }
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

        if self.operator == TokenKind::As {
            if let NodeContent::Literal(NodeLiteral {
                                            value: Value::Type(tv),
                                        }) = &eff_right.content
            {
                info.associated_type = (**tv).clone();
            } else if let NodeContent::Typeof(t) = &eff_right.content {
                info.associated_type = t
                    .target_type
                    .resolve()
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

            // A cast applied to a literal is evaluated now, with the runtime's own
            // conversion rules: impossible casts become compile errors.
            let target = info.associated_type.clone();
            if target.kind != TypeBytecode::Any {
                if let NodeContent::Literal(lit) = &eff_left.content {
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
            }
            return Ok(());
        }

        if Analyzer::is_assignment_operator(self.operator) {
            if let Some(root_name) = Self::extract_root_var_name(&self.left) {
                analyzer.mark_symbol_mutated(root_name);
            }

            if let NodeContent::BinaryOp(index_op) = &self.left.content {
                if index_op.operator == TokenKind::LeftBracket {
                    let target_ty = &index_op.left.effective().info.associated_type;
                    if target_ty.kind == TypeBytecode::String {
                        analyzer.report_error(
                            pos,
                            "Cannot assign to character index of immutable <string>",
                        );
                    } else if let Some(root_name) = Self::extract_root_var_name(&index_op.left) {
                        if let Some(sym) = analyzer.lookup_symbol(root_name) {
                            if sym.is_const {
                                analyzer.report_error(
                                    pos,
                                    format!("Cannot mutate constant {}", sym.name),
                                );
                            }
                        }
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
                    }
                    info.associated_type = eff_left.info.associated_type;
                    return Ok(());
                }
            }

            if let NodeContent::VarConstCall(vc) = &self.left.content {
                if let Some(sym) = analyzer.lookup_symbol(&vc.name) {
                    if sym.is_const {
                        analyzer.report_error(
                            pos,
                            format!("Cannot assign to constant {}", sym.name),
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
            }
            info.associated_type = eff_left.info.associated_type;
            return Ok(());
        }

        if let (NodeContent::Literal(l_lit), NodeContent::Literal(r_lit)) =
            (&eff_left.content, &eff_right.content)
        {
            if let Some(folded_val) =
                analyzer.fold_binary(self.operator, &l_lit.value, &r_lit.value, pos)
            {
                let assoc_ty = Analyzer::type_of_value(&folded_val);
                let mut lit =
                    Node::create(NodeContent::Literal(NodeLiteral { value: folded_val }), pos);
                lit.info.associated_type = assoc_ty.clone();
                lit.info.optimized_modifier = OptimizedResultModifier::LITERAL;
                info.optimized_result = Some(Box::new(lit));
                info.associated_type = assoc_ty;
                return Ok(());
            }
        }

        info.associated_type = Analyzer::infer_binary_type(
            self.operator,
            eff_left.info.associated_type,
            eff_right.info.associated_type,
        );
        Ok(())
    }
}