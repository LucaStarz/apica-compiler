//! The functions and the lambdas: their signatures and their returns.

use std::collections::{HashMap, HashSet};
use apica_common::operations as ops;
use apica_common::bytecodes::TypeBytecode;
use apica_common::utils::InternalError;
use apica_common::values::{TypeValue, Value};
use crate::nodes::declarations::func_decl::NodeFunctionDeclaration;
use crate::nodes::node::{Node, NodeContent};
use crate::utils::position::Position;
use super::Analyzer;
use super::scopes::Scope;

/// State of the code enclosing a lambda, restored when its body is analyzed.
#[derive(Debug, Clone)]
pub struct LambdaContext {
    pub(super) scope: usize,
    return_type: Option<TypeValue>,
    pub(super) in_function: bool,
    pub(super) member: Option<crate::core::analyzer::structures::CurrentMember>,
}

#[derive(Debug, Clone)]
pub struct ResolvedFunctionParam {
    pub name: String,
    pub param_type: TypeValue,
    pub is_variadic: bool,
    pub default_value: Option<Node>,
}

#[derive(Debug, Clone)]
pub struct FunctionSymbol {
    pub name: String,
    pub func_index: u16,
    pub params: Vec<ResolvedFunctionParam>,
    pub return_type: Option<TypeValue>,
    pub position: Position,
    pub used: bool,
    pub callees: HashSet<String>,
}

impl<'a> Analyzer<'a> {
    /// Whether `func_index` is a `const func`.
    pub fn is_const_function(&self, func_index: u16) -> bool {
        self.const_function_indices.contains(&func_index)
    }

    /// Reports a function that can end without the value its return type requires. Called
    /// after its body is analyzed, while its return type is still the current one.
    pub fn check_returns(&mut self, function: &str, pos: Position, body: &Node) {
        if let Some(return_type) = &self.current_return_type
            && !return_type.is_nullable
            && return_type.kind != TypeBytecode::Null
            && super::flow::completes(body)
        {
            let return_type = ops::repr_type(return_type);
            self.report_error(
                pos,
                format!("{function} must return a value of type {return_type} but can end without `return`"),
            );
        }
    }

    /// Registers the signature of `decl`; `false` when it cannot be (reported error).
    pub fn register_function_signature(
        &mut self,
        pos: Position,
        decl: &mut NodeFunctionDeclaration,
    ) -> Result<bool, InternalError> {
        if crate::utils::type_spec::is_builtin_type_name(&decl.name) {
            self.report_error(
                pos,
                format!("`{}` is a builtin type name and cannot be used as a function name", decl.name),
            );
            return Ok(false);
        }
        let key = self.qualify(&decl.name);
        if self.functions.contains_key(&key) {
            let message = match &decl.member {
                Some(m) if m.kind == crate::nodes::declarations::structure::MemberKind::Constructor => format!(
                    "`{}` already has a constructor taking {} parameter(s)",
                    m.struct_name,
                    decl.params.len()
                ),
                Some(m) => format!("`{}` already has a method named `{}`", m.struct_name, m.member_name),
                None if self.structs.contains_key(&key) => {
                    format!("`{}` is already declared as a structure", decl.name)
                }
                None => format!("Function `{}` is already declared", decl.name),
            };
            let first = self.functions.get(&key).map_or_else(Position::empty, |f| f.position);
            self.report_error_with(pos, message, Self::first_place(first));
            return Ok(false);
        }
        if decl.member.is_none() && self.structs.contains_key(&key) {
            self.report_error(pos, format!("`{}` is already declared as a structure", decl.name));
            return Ok(false);
        }
        match &decl.member {
            Some(m) if m.kind == crate::nodes::declarations::structure::MemberKind::Constructor => {
                self.note_deprecation(pos, &key, &format!("constructor of {}", m.struct_name));
            }
            Some(m) => {
                crate::core::lints::naming::check(crate::core::lints::naming::NameKind::Function, &m.member_name, pos, self);
                self.note_deprecation(pos, &key, &format!("{}.{}", m.struct_name, m.member_name));
            }
            None => {
                crate::core::lints::naming::check(crate::core::lints::naming::NameKind::Function, &decl.name, pos, self);
                self.note_deprecation(pos, &key, &decl.name);
            }
        }
        if decl.is_exported {
            self.export_name(&decl.name);
        }

        let mut resolved_params = Vec::with_capacity(decl.params.len());
        let mut has_variadic = false;

        for p in &mut decl.params {
            if p.is_variadic {
                if has_variadic {
                    self.report_error(
                        pos,
                        format!(
                            "Function `{}` cannot have more than one variadic parameter",
                            decl.name
                        ),
                    );
                }
                has_variadic = true;
            }

            let p_type = self.resolve_type(&p.param_type).unwrap_or_else(|| {
                self.report_error(
                    pos,
                    format!(
                        "Invalid type {} for parameter `{}` in function `{}`{}",
                        p.param_type.repr(), p.name, decl.name, self.type_hint(&p.param_type)
                    ),
                );
                Self::make_simple_type(TypeBytecode::Any, true)
            });

            if let Some(def_expr) = &mut p.default_value {
                def_expr.analyze(self)?;
                let def_eff = def_expr.effective();
                if def_eff.info.is_void {
                    self.report_error(
                        def_expr.position,
                        format!("Cannot use void expression as default value for `{}`", p.name),
                    );
                } else if !Self::is_type_compatible(&p_type, &def_eff.info.associated_type) {
                    self.report_error(
                        def_expr.position,
                        format!(
                            "Default value for parameter `{}` in `{}` expects {}, got {}",
                            p.name,
                            decl.name,
                            apica_common::operations::repr_type(&p_type),
                            apica_common::operations::repr_type(&def_eff.info.associated_type)
                        ),
                    );
                }
            }

            resolved_params.push(ResolvedFunctionParam {
                name: p.name.clone(),
                param_type: p_type,
                is_variadic: p.is_variadic,
                default_value: p.default_value.as_deref().cloned(),
            });
        }

        let resolved_ret = decl.return_type.as_ref().map(|rt| {
            self.resolve_type(rt).unwrap_or_else(|| {
                self.report_error(
                    pos,
                    format!(
                        "Invalid return type {} for function `{}`{}",
                        rt.repr(), decl.name, self.type_hint(rt)
                    ),
                );
                Self::make_simple_type(TypeBytecode::Any, true)
            })
        });

        let idx = self.next_func_index;
        self.next_func_index += 1;
        decl.func_index = idx;
        self.add_reference(pos, pos, true);

        self.functions.insert(
            key.clone(),
            FunctionSymbol {
                name: key,
                func_index: idx,
                params: resolved_params,
                return_type: resolved_ret,
                position: pos,
                used: false,
                callees: HashSet::new(),
            },
        );
        Ok(true)
    }

    /// `function<return, param…>!` type. A missing return type is `null`.
    pub fn function_type(
        return_type: Option<&TypeValue>,
        params: impl IntoIterator<Item = TypeValue>,
    ) -> TypeValue {
        let mut contained = vec![
            return_type
                .cloned()
                .unwrap_or_else(|| Self::make_simple_type(TypeBytecode::Null, true)),
        ];
        contained.extend(params);
        TypeValue::with_contained(TypeBytecode::Function, false, contained)
    }

    /// Type of the user function `func` used as a value. A variadic parameter is a
    /// `list<…>!`, which is what the body receives.
    pub fn function_symbol_type(func: &FunctionSymbol) -> TypeValue {
        Self::function_type(
            func.return_type.as_ref(),
            func.params.iter().map(|p| {
                if p.is_variadic {
                    TypeValue::with_contained(TypeBytecode::List, false, vec![p.param_type.clone()])
                } else {
                    p.param_type.clone()
                }
            }),
        )
    }

    /// Enters the body of a lambda returning `return_type`: a scope that only sees the
    /// globals. Returns what [`Self::exit_lambda`] needs to restore the enclosing code.
    pub fn enter_lambda(&mut self, return_type: Option<TypeValue>) -> LambdaContext {
        let outer = LambdaContext {
            scope: self.current_scope,
            return_type: self.current_return_type.take(),
            in_function: self.in_function,
            // A lambda is not a member: `this` is not visible in it.
            member: self.current_member.take(),
        };
        self.lambda_outer_scopes.push(self.current_scope);
        self.non_null.push(Vec::new());
        let new_idx = self.scopes.len();
        self.scopes.push(Scope {
            symbols: HashMap::new(),
            parent: Some(self.global_scope),
        });
        self.current_scope = new_idx;
        self.current_return_type = return_type;
        self.in_function = true;
        outer
    }

    pub fn exit_lambda(&mut self, outer: LambdaContext) {
        self.pop_scope();
        self.lambda_outer_scopes.pop();
        self.current_scope = outer.scope;
        self.current_return_type = outer.return_type;
        self.in_function = outer.in_function;
        self.current_member = outer.member;
    }

    /// Signature of the builtin `error(name: string!, details: string = null): error!`.
    pub fn error_constructor() -> FunctionSymbol {
        let param = |name: &str, nullable: bool, default_value: Option<Node>| ResolvedFunctionParam {
            name: name.to_string(),
            param_type: Self::make_simple_type(TypeBytecode::String, nullable),
            is_variadic: false,
            default_value,
        };
        let null = Node::create(
            NodeContent::Literal(crate::nodes::literals::literal::NodeLiteral { value: Value::Null }),
            Position::empty(),
        );
        FunctionSymbol {
            name: crate::utils::constants::ERROR_CONSTRUCTOR_NAME.to_string(),
            func_index: 0,
            params: vec![param("name", false, None), param("details", true, Some(null))],
            return_type: Some(Self::make_simple_type(TypeBytecode::Error, false)),
            position: Position::empty(),
            used: true,
            callees: HashSet::new(),
        }
    }

    #[inline]
    pub fn lookup_function(&self, name: &str) -> Option<&FunctionSymbol> {
        self.functions.get(&self.qualify(name))
    }

    pub fn mark_function_used(&mut self, name: &str) {
        let callee = self.qualify(name);
        if let Some(caller) = self.current_function_name.as_deref().map(|c| self.qualify(c)) {
            if caller != callee
                && let Some(caller_sym) = self.functions.get_mut(&caller) {
                    caller_sym.callees.insert(callee);
                }
        } else if let Some(fn_sym) = self.functions.get_mut(&callee) {
            fn_sym.used = true;
        }
    }
}
