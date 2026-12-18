//! Checks of the operations, and their types.

use apica_common::bytecodes::{BuiltinMethodBytecode, TypeBytecode};
use apica_common::utils::InternalError;
use apica_common::values::{TypeValue, Value};
use crate::core::analyzer::Analyzer;
use crate::core::lints::{branches, comparisons};
use crate::core::optimizer::folding;
use crate::nodes::declarations::structure::display_name;
use crate::nodes::literals::literal::NodeLiteral;
use crate::nodes::node::{Node, NodeContent, NodeInfo};
use crate::nodes::operations::certain_errors;
use crate::utils::constants::{lookup_builtin_method, lookup_method_call, renamed_method_hint};
use crate::utils::optimized::OptimizedResultModifier;
use crate::utils::position::Position;
use crate::utils::token::TokenKind;
use super::NodeBinaryOperation;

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
                pkg.package_name != apica_common::constants::system::files::BUILTIN_PACKAGE_NAME
            }
            NodeContent::VarConstCall(call) => call.name.contains("::"),
            _ => false,
        }
    }

    /// `PI` when `node` is the builtin constant `APICA::PI`.
    pub(crate) fn builtin_constant_name(node: &Node) -> Option<&str> {
        let NodeContent::PackageCall(pkg) = &node.content else { return None };
        if pkg.package_name != apica_common::constants::system::files::BUILTIN_PACKAGE_NAME {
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
            return self.analyze_step(eff_left, pos, info, analyzer);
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
            return self.analyze_builtin_member(eff_left, pos, info, analyzer);
        }

        // The right operand of `false && x` and `true || x` is not evaluated.
        let is_skipped = match self.operator {
            TokenKind::AmpersandAmpersand => self.left.known_truth() == Some(false),
            TokenKind::PipePipe => self.left.known_truth() == Some(true),
            _ => false,
        };
        // `x != null && x.f()`, `x == null || x.f()`: `x` is not null on the right.
        let guard = match self.operator {
            TokenKind::AmpersandAmpersand => crate::core::analyzer::narrowing::non_null_facts(&self.left, true),
            TokenKind::PipePipe => crate::core::analyzer::narrowing::non_null_facts(&self.left, false),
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
        crate::nodes::operations::operand_types::check_binary(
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
            return self.analyze_index(eff_left, eff_right, pos, info, analyzer);
        }

        if self.operator == TokenKind::QuestionQuestion {
            Self::analyze_null_coalescing(&eff_left, right_node, pos, info, analyzer);
            return Ok(());
        }

        if self.operator == TokenKind::As {
            return self.analyze_cast(eff_left, eff_right, pos, info, analyzer);
        }

        if Analyzer::is_assignment_operator(self.operator) {
            return self.analyze_assignment(eff_left, eff_right, pos, info, analyzer);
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

    /// `x++` and `x--`.
    fn analyze_step(
        &mut self,
        eff_left: Node,
        pos: Position,
        info: &mut NodeInfo,
        analyzer: &mut Analyzer,
    ) -> Result<(), InternalError> {
        if Self::is_conditional_attribute(&self.left) {
            analyzer.report_error(pos, "`?.` cannot be changed: compare the instance with `null` first");
        }
        // `x++` and `x--`.
        crate::nodes::operations::operand_types::check_unary(self.operator, &eff_left.info.associated_type, pos, analyzer);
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
        Ok(())
    }

    /// `value.length`, `value.trim()`: a builtin method or property that only needs its receiver.
    fn analyze_builtin_member(
        &mut self,
        eff_left: Node,
        pos: Position,
        info: &mut NodeInfo,
        analyzer: &mut Analyzer,
    ) -> Result<(), InternalError> {
        let Some(right_node) = &mut self.right else {
            return Ok(());
        };
        match &right_node.content {
            NodeContent::FunctionCall(fn_call) => {
                if let Some(m_info) = lookup_method_call(&fn_call.name, &fn_call.parameters) {
                    if crate::nodes::operations::value_methods::is_value_method(m_info.bytecode) {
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
        Ok(())
    }

    /// `list[i]`, `dict[key]`, `text[i]`.
    fn analyze_index(
        &mut self,
        eff_left: Node,
        eff_right: Node,
        _pos: Position,
        info: &mut NodeInfo,
        analyzer: &mut Analyzer,
    ) -> Result<(), InternalError> {
        let Some(right_node) = &mut self.right else {
            return Ok(());
        };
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
        Ok(())
    }

    /// `=`, `+=`…: the target and the value.
    fn analyze_assignment(
        &mut self,
        eff_left: Node,
        eff_right: Node,
        pos: Position,
        info: &mut NodeInfo,
        analyzer: &mut Analyzer,
    ) -> Result<(), InternalError> {
        let Some(right_node) = &mut self.right else {
            return Ok(());
        };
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
        Ok(())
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
