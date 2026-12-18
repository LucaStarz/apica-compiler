use std::io::Write;
use apica_common::bytecodes::{ApicaBytecode, BuiltinFunctionBytecode, TypeBytecode};
use apica_common::constants::files::BUILTIN_PACKAGE_NAME;
use apica_common::utils::InternalError;
use crate::core::analyzer::Analyzer;
use crate::core::emitter::Emitter;
use crate::core::folding;
use crate::core::walk::place_root;
use crate::nodes::node::{Node, NodeContent, NodeInfo};
use crate::nodes::literals::literal::NodeLiteral;
use crate::utils::constants::builtin_functions::ReturnDetail;
use crate::utils::suggest;
use crate::utils::constants::builtin_functions::{ALL_BUILTIN_NAMES, BUILTIN_CONSTANTS};
use crate::utils::constants::{lookup_builtin_constant, lookup_builtin_function};
use crate::utils::optimized::OptimizedResultModifier;
use crate::utils::position::Position;
use apica_common::values::{TypeValue, Value};
use crate::utils::indent::calculate_indent;

#[derive(Debug, Clone)]
pub struct NodePackageCall {
    pub package_name: String,
    pub next: Box<Node>,
    pub builtin_id: Option<BuiltinFunctionBytecode>,
    /// `APICA::Name(…, ...values)`: the last argument stands for its elements.
    pub spread: bool,
    /// The types of the parameters the elements are given to, when the function is not
    /// variadic: they are unpacked; a variadic function takes the list itself.
    pub spread_types: Vec<TypeValue>,
}

impl NodePackageCall {
    /// Splits `A::B::name` into the aliases `["A", "B"]` and the node of `name`.
    pub fn flatten(&self) -> (Vec<String>, &Node) {
        let mut path = vec![self.package_name.clone()];
        let mut next = &*self.next;
        while let NodeContent::PackageCall(inner) = &next.content {
            path.push(inner.package_name.clone());
            next = &inner.next;
        }
        (path, next)
    }

    /// `Alias::name`: `name` exported by an imported file. The node is replaced by the
    /// same call or variable under its internal name (`src/maths/utils::cos`).
    fn analyze_imported(
        &mut self,
        info: &mut NodeInfo,
        analyzer: &mut Analyzer,
    ) -> Result<(), InternalError> {
        info.associated_type = Analyzer::make_simple_type(TypeBytecode::Any, true);
        let (path, inner) = self.flatten();
        let mut resolved = inner.clone();
        let name = match &mut resolved.content {
            NodeContent::FunctionCall(call) if call.callee.is_none() => &mut call.name,
            NodeContent::VarConstCall(var) => &mut var.name,
            _ => {
                analyzer.report_error(resolved.position, "Expected a name after `::`");
                return Ok(());
            }
        };
        match analyzer.resolve_imported_name(&path, name) {
            Ok(key) => *name = key,
            Err(message) => {
                if let Some(message) = message {
                    analyzer.report_error(resolved.position, message);
                }
                for param in self.parameters_mut() {
                    param.analyze(analyzer)?;
                }
                return Ok(());
            }
        }

        resolved.analyze(analyzer)?;
        info.associated_type = resolved.effective().info.associated_type.clone();
        info.is_void = resolved.effective().info.is_void;
        info.optimized_result = Some(Box::new(resolved));
        Ok(())
    }

    /// Arguments of the innermost call, analyzed even when the name cannot be resolved
    /// so that their own errors are still reported.
    fn parameters_mut(&mut self) -> &mut [Node] {
        match &mut self.next.content {
            NodeContent::PackageCall(inner) => inner.parameters_mut(),
            NodeContent::FunctionCall(call) => &mut call.parameters,
            _ => &mut [],
        }
    }

    pub fn show(&self, indent: &str, io: &mut dyn Write) -> Result<(), InternalError> {
        writeln!(io, "{indent}NodePackageCall<package: {}>", self.package_name)
            .map_err(|_| InternalError::WriteFailed)?;
        let mut indent_buf = [0u8; 512];
        self.next
            .show(calculate_indent(indent, &mut indent_buf), io)
    }

    pub fn analyze(
        &mut self,
        info: &mut NodeInfo,
        analyzer: &mut Analyzer,
    ) -> Result<(), InternalError> {
        let next_pos = self.next.position;
        if self.package_name == BUILTIN_PACKAGE_NAME {
            if let NodeContent::FunctionCall(fn_call) = &mut self.next.content {
                for param in &mut fn_call.parameters {
                    param.analyze(analyzer)?;
                }

                let Some(b_info) = lookup_builtin_function(&fn_call.name) else {
                    analyzer.report_error(
                        next_pos,
                        format!(
                            "Unknown builtin function `APICA::{}`{}",
                            fn_call.name,
                            suggest::hint(&fn_call.name, ALL_BUILTIN_NAMES.iter().copied())
                        ),
                    );
                    info.associated_type = Analyzer::make_simple_type(TypeBytecode::Any, true);
                    return Ok(());
                };

                self.builtin_id = Some(b_info.bytecode);
                let is_numeric = b_info.return_detail == ReturnDetail::Numeric;
                let is_variadic = b_info.params.first().is_some_and(|p| p.is_variadic);

                // `...values`: the last arguments.
                let spread_at = fn_call.parameters.iter().position(|p| matches!(&p.content, NodeContent::Parameter(p) if p.spread));
                if let Some(index) = spread_at {
                    self.spread = true;
                    let NodeContent::Parameter(param) = &fn_call.parameters[index].content else { unreachable!() };
                    let element = param.element_type(analyzer);
                    let position = fn_call.parameters[index].position;
                    let named = fn_call.parameters.iter().any(|p| matches!(&p.content, NodeContent::Parameter(p) if p.name.is_some()));
                    if is_numeric {
                        analyzer.report_error(
                            position,
                            format!("`...` cannot give the arguments of `APICA::{}`: the type of its result depends on them", fn_call.name),
                        );
                    } else if index + 1 != fn_call.parameters.len() || named {
                        analyzer.report_error(
                            position,
                            format!("`...` gives the last arguments of `APICA::{}`, all of them positional", fn_call.name),
                        );
                    } else if is_variadic {
                        let expected = b_info.params[0].type_value();
                        if !Analyzer::is_type_compatible(&expected, &element) {
                            analyzer.report_error(
                                position,
                                format!(
                                    "`...` gives elements of type {} where `APICA::{}` expects {}",
                                    apica_common::operations::repr_type(&element),
                                    fn_call.name,
                                    apica_common::operations::repr_type(&expected)
                                ),
                            );
                        }
                    } else if index >= b_info.params.len() {
                        analyzer.report_error(
                            position,
                            format!("Builtin function `APICA::{}` expects {} argument(s)", fn_call.name, b_info.params.len()),
                        );
                    } else {
                        if let Some(expected_param) = b_info.params[index..].iter().find(|p| !Analyzer::is_type_compatible(&p.type_value(), &element)) {
                            let expected = expected_param.type_value();
                            analyzer.report_error(
                                position,
                                format!(
                                    "Parameter `{}` of `APICA::{}` expects {}, but `...` gives {}",
                                    expected_param.name,
                                    fn_call.name,
                                    apica_common::operations::repr_type(&expected),
                                    apica_common::operations::repr_type(&element)
                                ),
                            );
                        }
                        self.spread_types = b_info.params[index..].iter().map(|p| p.type_value()).collect();
                    }
                    let ret_type = match b_info.return_detail {
                        ReturnDetail::SameAsArgument(_) | ReturnDetail::Numeric => Analyzer::make_simple_type(TypeBytecode::Any, true),
                        _ => b_info.return_type_value(),
                    };
                    self.next.info.associated_type = ret_type.clone();
                    info.associated_type = ret_type;
                    return Ok(());
                }

                if !is_variadic && fn_call.parameters.len() != b_info.params.len() {
                    analyzer.report_error(
                        next_pos,
                        format!(
                            "Builtin function `APICA::{}` expects {} argument(s), got {}",
                            fn_call.name,
                            b_info.params.len(),
                            fn_call.parameters.len()
                        ),
                    );
                } else if !is_variadic && !b_info.params.is_empty() {
                    let mut ordered: Vec<Option<Node>> = vec![None; b_info.params.len()];
                    let mut valid_mapping = true;

                    for (idx, param_node) in fn_call.parameters.iter().enumerate() {
                        let NodeContent::Parameter(param) = &param_node.content else {
                            continue;
                        };
                        let target_idx = if let Some(arg_name) = &param.name {
                            match b_info.params.iter().position(|p| p.name == *arg_name) {
                                Some(i) => i,
                                None => {
                                    analyzer.report_error(
                                        param_node.position,
                                        format!(
                                            "Unknown parameter `{arg_name}` for builtin `APICA::{}`{}",
                                            fn_call.name,
                                            suggest::hint(arg_name, b_info.params.iter().map(|p| p.name))
                                        ),
                                    );
                                    valid_mapping = false;
                                    continue;
                                }
                            }
                        } else {
                            idx
                        };

                        if ordered[target_idx].is_some() {
                            analyzer.report_error(
                                param_node.position,
                                format!(
                                    "Duplicate argument for parameter `{}` in `APICA::{}`",
                                    b_info.params[target_idx].name, fn_call.name
                                ),
                            );
                            valid_mapping = false;
                            continue;
                        }

                        let expected_param = &b_info.params[target_idx];
                        let expected_type = expected_param.type_value();
                        let actual_type = &param.expression.effective().info.associated_type;

                        if is_numeric {
                            if !is_number(actual_type) {
                                analyzer.report_error(
                                    param_node.position,
                                    format!(
                                        "Parameter `{}` of `APICA::{}` expects a non-null number (int!, uint! or float!), got {}",
                                        expected_param.name,
                                        fn_call.name,
                                        apica_common::operations::repr_type(actual_type)
                                    ),
                                );
                            }
                        } else if expected_type.kind == TypeBytecode::Reference && expected_param.element.is_none() {
                            check_tween_target(&param.expression, param_node.position, analyzer);
                        } else if !Analyzer::is_type_compatible(&expected_type, actual_type) {
                            analyzer.report_error(
                                param_node.position,
                                format!(
                                    "Parameter `{}` of `APICA::{}` expects {}, got {}",
                                    expected_param.name,
                                    fn_call.name,
                                    apica_common::operations::repr_type(&expected_type),
                                    apica_common::operations::repr_type(actual_type)
                                ),
                            );
                        }

                        ordered[target_idx] = Some(param_node.clone());
                    }

                    if valid_mapping {
                        fn_call.parameters = ordered.into_iter().map(|o| o.unwrap()).collect();
                    }
                }

                let ret_type = match b_info.return_detail {
                    ReturnDetail::Numeric => numeric_result_type(&fn_call.parameters),
                    // `APICA::LoadData(key, default)` has the type of its default.
                    ReturnDetail::SameAsArgument(index) => match fn_call.parameters.get(index).map(|p| &p.content) {
                        Some(NodeContent::Parameter(p)) => p.expression.effective().info.associated_type.clone(),
                        _ => b_info.return_type_value(),
                    },
                    _ => b_info.return_type_value(),
                };
                self.next.info.associated_type = ret_type.clone();
                info.associated_type = ret_type.clone();
                if fn_call.parameters.len() == b_info.params.len()
                    && let Some(color) = fold_color(b_info.bytecode, &fn_call.parameters, &fn_call.name, analyzer)
                {
                    let mut lit_node = Node::create(
                        NodeContent::Literal(NodeLiteral { value: Value::UnsignedInteger(Some(color)) }),
                        next_pos,
                    );
                    lit_node.info.associated_type = ret_type;
                    lit_node.info.optimized_modifier = OptimizedResultModifier::LITERAL;
                    info.optimized_result = Some(Box::new(lit_node));
                }
                if fn_call.parameters.len() == b_info.params.len() {
                    folding::fold_function(b_info.bytecode, &fn_call.parameters, info, next_pos);
                }
                return Ok(());
            }

            if let NodeContent::VarConstCall(vc) = &self.next.content {
                if let Some(constant) = lookup_builtin_constant(&vc.name) {
                    let constant_type = constant.type_value();
                    let mut lit_node = Node::create(
                        NodeContent::Literal(NodeLiteral { value: constant.value() }),
                        next_pos,
                    );
                    lit_node.info.associated_type = constant_type.clone();
                    lit_node.info.optimized_modifier = OptimizedResultModifier::LITERAL;
                    info.associated_type = constant_type;
                    info.optimized_result = Some(Box::new(lit_node));
                    return Ok(());
                }
                let full_name = format!("{BUILTIN_PACKAGE_NAME}::{}", vc.name);
                let message = if let Some(enumeration) = analyzer.enums.get(&full_name) {
                    let example = enumeration.members.first().map_or("", |m| m.name.as_str());
                    format!("Enumeration `{full_name}` is not a value: use one of its members, such as `{full_name}.{example}`")
                } else if apica_common::constants::enums::ApicaColor::ALL.iter().any(|(name, _)| *name == vc.name) {
                    format!("Unknown builtin constant `{full_name}`: the colours are now members of `APICA::Color`, such as `APICA::Color.{}`", vc.name)
                } else {
                    let constants = BUILTIN_CONSTANTS.iter().map(|(name, _)| *name);
                    format!("Unknown builtin constant `{full_name}`{}", suggest::hint(&vc.name, constants))
                };
                analyzer.report_error(next_pos, message);
                info.associated_type = Analyzer::make_simple_type(TypeBytecode::Any, true);
                return Ok(());
            }
        }

        self.analyze_imported(info, analyzer)
    }

    pub fn emit(&self, emitter: &mut Emitter) -> Result<(), InternalError> {
        if let Some(id) = self.builtin_id
            && let NodeContent::FunctionCall(fn_call) = &self.next.content {
                for param in &fn_call.parameters {
                    param.emit(emitter)?;
                }
                if self.spread && self.spread_types.is_empty() {
                    emitter.write_op(ApicaBytecode::BuiltinFunctionCallSpread)?;
                    emitter.write_u32(id as u32)?;
                    return emitter.write_u8(fn_call.parameters.len() as u8);
                }
                let mut count = fn_call.parameters.len();
                if self.spread {
                    for ty in &self.spread_types {
                        emitter.write_type_value(ty)?;
                    }
                    emitter.write_op(ApicaBytecode::Unpack)?;
                    emitter.write_u8(self.spread_types.len() as u8)?;
                    count += self.spread_types.len() - 1;
                }
                emitter.write_op(ApicaBytecode::BuiltinFunctionCall)?;
                emitter.write_u32(id as u32)?;
                return emitter.write_u8(count as u8);
            }

        emitter.write_op(ApicaBytecode::MemberAccess)?;
        emitter.write_string(&self.package_name)?;
        self.next.emit(emitter)
    }
}

/// The first argument of `APICA::Tween` must designate a number that still exists in the next
/// frames: a global, or an attribute or an element of one.
fn check_tween_target(target: &Node, position: Position, analyzer: &mut Analyzer) {
    let ty = target.effective().info.associated_type.clone();
    let is_accepted = ty.kind == TypeBytecode::Any
        || ty.kind == TypeBytecode::Reference && !ty.is_nullable && ty.contained.first().is_some_and(is_number);
    if !is_accepted {
        analyzer.report_error(
            position,
            format!(
                "Parameter `target` of `APICA::Tween` expects a reference to a non-null number (`&score`), got {}",
                apica_common::operations::repr_type(&ty)
            ),
        );
        return;
    }
    let NodeContent::UnaryOp(op) = &target.effective().content else {
        return;
    };
    if let Some((name, false)) = place_root(&op.operand)
        && analyzer.lookup_symbol(name).is_some_and(|symbol| !symbol.is_global)
    {
        analyzer.report_error(
            position,
            format!("`APICA::Tween` cannot change the local `{name}`, which disappears before the next frame: use a global"),
        );
    }
}

/// A non-null `int`, `uint` or `float` (not an enumeration nor a handle), what the numeric
/// builtins take.
fn is_number(t: &TypeValue) -> bool {
    !t.is_nullable
        && t.enum_name.is_none()
        && t.handle.is_none()
        && matches!(t.kind, TypeBytecode::Int | TypeBytecode::UnsignedInt | TypeBytecode::Float)
}

/// Type of a numeric builtin call (`ReturnDetail::Numeric`): `float!` if an argument
/// is a float, else `int!` if one is an int, else `uint!`.
fn numeric_result_type(parameters: &[Node]) -> TypeValue {
    let kinds: Vec<TypeBytecode> = parameters
        .iter()
        .filter_map(|p| match &p.content {
            NodeContent::Parameter(param) => {
                Some(param.expression.effective().info.associated_type.kind)
            }
            _ => None,
        })
        .collect();
    let kind = if kinds.contains(&TypeBytecode::Float) {
        TypeBytecode::Float
    } else if kinds.contains(&TypeBytecode::Int) {
        TypeBytecode::Int
    } else {
        TypeBytecode::UnsignedInt
    };
    Analyzer::make_simple_type(kind, false)
}

/// `APICA::RGBColor`, `APICA::RGBAColor`, `APICA::ColorWithAlpha` and `APICA::HexColor`
/// with literal arguments: each channel is checked to be at most 255 (a colour at most
/// `0xFFFFFFFF`), and the colour is computed now when all the arguments are known.
fn fold_color(
    bytecode: BuiltinFunctionBytecode,
    parameters: &[Node],
    name: &str,
    analyzer: &mut Analyzer,
) -> Option<u64> {
    use BuiltinFunctionBytecode as B;
    // Index of the first channel argument (`ColorWithAlpha` starts with a colour).
    let first_channel = match bytecode {
        B::RGBColor | B::RGBAColor => 0,
        B::ColorWithAlpha | B::HexColor => 1,
        _ => return None,
    };
    let mut values = Vec::with_capacity(parameters.len());
    let mut valid = true;
    for (i, param_node) in parameters.iter().enumerate() {
        let NodeContent::Parameter(param) = &param_node.content else {
            return None;
        };
        let value = match &param.expression.effective().content {
            NodeContent::Literal(NodeLiteral { value: Value::UnsignedInteger(Some(v)) }) => Some(i128::from(*v)),
            NodeContent::Literal(NodeLiteral { value: Value::Integer(Some(v)) }) => Some(i128::from(*v)),
            _ => None,
        };
        if let Some(v) = value {
            let (max, message) = if i >= first_channel {
                (255, format!("Colour channel `{v}` of `APICA::{name}` is out of range: expected 0 to 255"))
            } else {
                (0xFFFF_FFFF, format!("Colour `{v:#X}` of `APICA::{name}` is out of range: expected 0xAARRGGBB"))
            };
            if !(0..=max).contains(&v) {
                analyzer.report_error(param_node.position, message);
                valid = false;
            }
        }
        values.push(value);
    }
    let values: Vec<u64> = values.into_iter().collect::<Option<Vec<_>>>()?.into_iter().map(|v| v as u64).collect();
    if !valid {
        return None;
    }
    let (r, g, b, a) = match (bytecode, &values[..]) {
        (B::RGBColor, &[r, g, b]) => (r, g, b, 0xFF),
        (B::RGBAColor, &[r, g, b, a]) => (r, g, b, a),
        (B::ColorWithAlpha, &[color, a]) => (color >> 16 & 0xFF, color >> 8 & 0xFF, color & 0xFF, a),
        (B::HexColor, &[color]) => return Some(color),
        _ => return None,
    };
    Some(a << 24 | r << 16 | g << 8 | b)
}
