use crate::utils::context::Context;
use crate::utils::diagnostic::{Diagnostic, Severity};
use crate::utils::position::Position;
use crate::utils::token::TokenKind;
use apica_common::bytecodes::TypeBytecode;
use apica_common::operations as ops;
use apica_common::results::Element;
use apica_common::utils::InternalError;
use apica_common::values::{TypeValue, Value};
use std::collections::{HashMap, HashSet};
use crate::nodes::compound::NodeCompound;
use crate::nodes::declarations::func_decl::NodeFunctionDeclaration;
use crate::nodes::node::{Node, NodeContent};
use crate::utils::constants::errors::analyzer as anl_errors;

#[derive(Debug, Clone)]
pub struct Symbol {
    pub name: String,
    pub is_const: bool,
    pub is_global: bool,
    pub is_parameter: bool,
    pub var_type: TypeValue,
    pub const_value: Option<Value>,
    pub position: Position,
    pub used: bool,
    pub mutated: bool,
}

/// One occurrence of a user symbol in the source, linked to its declaration.
/// Used by the language server (definition, references, rename, highlighting).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SymbolReference {
    /// Span of this occurrence (the identifier only).
    pub usage: Position,
    /// Span of the identifier in the declaration.
    pub declaration: Position,
    pub is_function: bool,
}

#[derive(Debug, Clone, Default)]
pub struct Scope {
    pub symbols: HashMap<String, Symbol>,
    pub parent: Option<usize>,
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

pub struct Analyzer<'a> {
    pub context: &'a mut Context,
    pub scopes: Vec<Scope>,
    pub current_scope: usize,
    pub global_scope: usize,
    pub functions: HashMap<String, FunctionSymbol>,
    /// Every symbol declared in the program, in declaration order (all scopes).
    pub declarations: Vec<Symbol>,
    /// Every resolved occurrence of a user symbol, declarations included.
    pub references: Vec<SymbolReference>,
    pub next_func_index: u16,
    pub current_return_type: Option<TypeValue>,
    pub current_function_name: Option<String>,
    pub in_function: bool,

    pub has_init_entry: bool,
    pub has_update_entry: bool,
    pub has_quit_entry: bool,

    pub has_specs_block: bool,
    pub has_spec_id: bool,
    pub has_spec_title: bool,
    pub has_spec_version: bool,
}

impl<'a> Analyzer<'a> {
    pub fn init(context: &'a mut Context) -> Self {
        Self {
            context,
            scopes: vec![Scope::default()],
            current_scope: 0,
            global_scope: 0,
            functions: HashMap::new(),
            declarations: Vec::new(),
            references: Vec::new(),
            next_func_index: 0,
            current_return_type: None,
            current_function_name: None,
            in_function: false,
            has_init_entry: false,
            has_update_entry: false,
            has_quit_entry: false,
            has_specs_block: false,
            has_spec_id: false,
            has_spec_title: false,
            has_spec_version: false,
        }
    }

    pub fn analyze_root(&mut self, root: &mut NodeCompound) -> Result<(), InternalError> {
        for node in &mut root.nodes {
            let pos = node.position;
            if let NodeContent::FunctionDecl(decl) = &mut node.content {
                self.register_function_signature(pos, decl)?;
            }
        }

        for node in &mut root.nodes {
            node.analyze(self)?;
        }

        let root_pos = root
            .nodes
            .first()
            .map(|n| n.position)
            .unwrap_or_else(Position::empty);
        self.validate_program_structure(root_pos);

        // 1. Propagate transitive function usage starting from root/entrypoint calls.
        self.propagate_function_usage();

        // 2. Emit warnings for unused global variables/constants and unused functions.
        self.report_unused_globals_and_functions();

        // 3. Synchronize AST declaration nodes so dead code is skipped during emission.
        self.mark_unused_declarations(root);

        Ok(())
    }

    fn propagate_function_usage(&mut self) {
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
                if let Some(target) = self.functions.get_mut(&callee) {
                    if !target.used {
                        target.used = true;
                        queue.push(callee);
                    }
                }
            }
        }
    }

    fn report_unused_globals_and_functions(&mut self) {
        let mut unused_globals: Vec<(Position, String, bool)> = self.scopes[self.global_scope]
            .symbols
            .values()
            .filter(|s| !s.used && !s.name.starts_with('_'))
            .map(|s| (s.position, s.name.clone(), s.is_const))
            .collect();
        unused_globals.sort_by_key(|(pos, _, _)| pos.start);

        for (pos, name, is_const) in unused_globals {
            let kind = if is_const { "constant" } else { "variable" };
            self.report_warning(pos, format!("Unused global {kind} `{name}`"));
        }

        let mut unmutated_globals: Vec<(Position, String)> = self.scopes[self.global_scope]
            .symbols
            .values()
            .filter(|s| !s.is_const && s.used && !s.mutated && !s.name.starts_with('_'))
            .map(|s| (s.position, s.name.clone()))
            .collect();
        unmutated_globals.sort_by_key(|(pos, _)| pos.start);

        for (pos, name) in unmutated_globals {
            self.report_warning(
                pos,
                format!("Global variable `{name}` is never mutated; consider declaring it as `const`"),
            );
        }

        let mut unused_funcs: Vec<(Position, String)> = self
            .functions
            .values()
            .filter(|f| !f.used && !f.name.starts_with('_'))
            .map(|f| (f.position, f.name.clone()))
            .collect();
        unused_funcs.sort_by_key(|(pos, _)| pos.start);

        for (pos, name) in unused_funcs {
            self.report_warning(pos, format!("Unused function `{name}`"));
        }
    }

    fn mark_unused_declarations(&self, compound: &mut NodeCompound) {
        for node in &mut compound.nodes {
            self.mark_unused_node(node);
        }
    }

    fn mark_unused_node(&self, node: &mut Node) {
        match &mut node.content {
            NodeContent::VarConstDecl(decl) => {
                if let Some(sym) = self.find_symbol_by_position(&decl.name, node.position) {
                    decl.is_used = sym.used;
                }
            }
            NodeContent::FunctionDecl(decl) => {
                if let Some(fn_sym) = self.functions.get(&decl.name) {
                    decl.is_used = fn_sym.used;
                }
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
            NodeContent::While(w) => self.mark_unused_node(&mut w.body),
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

    fn find_symbol_by_position(&self, name: &str, pos: Position) -> Option<&Symbol> {
        for scope in &self.scopes {
            if let Some(sym) = scope.symbols.get(name) {
                if sym.position == pos {
                    return Some(sym);
                }
            }
        }
        self.scopes
            .iter()
            .rev()
            .find_map(|s| s.symbols.get(name))
    }

    fn validate_program_structure(&mut self, fallback_pos: Position) {
        if !self.has_init_entry {
            self.report_error(fallback_pos, anl_errors::ANL_MISSING_INIT_ENTRY);
        }
        if !self.has_update_entry {
            self.report_error(fallback_pos, anl_errors::ANL_MISSING_UPDATE_ENTRY);
        }
        if !self.has_quit_entry {
            self.report_error(fallback_pos, anl_errors::ANL_MISSING_QUIT_ENTRY);
        }

        if !self.has_specs_block {
            self.report_error(fallback_pos, anl_errors::ANL_MISSING_SPECS_BLOCK);
            return;
        }
        if !self.has_spec_id {
            self.report_error(fallback_pos, anl_errors::ANL_MISSING_SPEC_ID);
        }
        if !self.has_spec_title {
            self.report_error(fallback_pos, anl_errors::ANL_MISSING_SPEC_TITLE);
        }
        if !self.has_spec_version {
            self.report_error(fallback_pos, anl_errors::ANL_MISSING_SPEC_VERSION);
        }
    }

    pub fn register_function_signature(
        &mut self,
        pos: Position,
        decl: &mut NodeFunctionDeclaration,
    ) -> Result<(), InternalError> {
        if TypeBytecode::from_name(&decl.name).is_some() {
            self.report_error(
                pos,
                format!("`{}` is a builtin type name and cannot be used as a function name", decl.name),
            );
            return Ok(());
        }
        if self.functions.contains_key(&decl.name) {
            self.report_error(pos, format!("Function `{}` is already declared", decl.name));
            return Ok(());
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

            let p_type = p.param_type.resolve().unwrap_or_else(|| {
                self.report_error(
                    pos,
                    format!(
                        "Invalid type {} for parameter `{}` in function `{}`",
                        p.param_type.repr(), p.name, decl.name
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
            rt.resolve().unwrap_or_else(|| {
                self.report_error(
                    pos,
                    format!(
                        "Invalid return type {} for function `{}`",
                        rt.repr(), decl.name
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
            decl.name.clone(),
            FunctionSymbol {
                name: decl.name.clone(),
                func_index: idx,
                params: resolved_params,
                return_type: resolved_ret,
                position: pos,
                used: false,
                callees: HashSet::new(),
            },
        );
        Ok(())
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

    /// Makes a value stored into a `target`-typed slot (declaration, argument, return)
    /// actually hold that numeric type: integer literals are `uint`, so without this
    /// `const x: int! = 0` would store a `uint` and `~x` would not be `-1`.
    /// Literals are converted at compile time; other values get a `Cast` when emitted.
    pub fn coerce(node: &mut Node, target: &TypeValue) {
        const NUMERIC: [TypeBytecode; 3] =
            [TypeBytecode::Int, TypeBytecode::UnsignedInt, TypeBytecode::Float];
        let source_kind = node.effective().info.associated_type.kind;
        if !NUMERIC.contains(&target.kind)
            || !NUMERIC.contains(&source_kind)
            || source_kind == target.kind
        {
            return;
        }

        if let NodeContent::Literal(lit) = &node.effective().content {
            let converted = ops::convert(&Element::init(lit.value.clone()), target, true);
            if let Ok(element) = converted {
                let mut lit_node = Node::create(
                    NodeContent::Literal(crate::nodes::literals::literal::NodeLiteral {
                        value: element.value,
                    }),
                    node.position,
                );
                lit_node.info.associated_type = target.clone();
                lit_node.info.optimized_modifier =
                    crate::utils::optimized::OptimizedResultModifier::LITERAL;
                node.info.optimized_result = Some(Box::new(lit_node));
                node.info.associated_type = target.clone();
                return;
            }
        }
        node.info.coerce_to = Some(target.clone());
    }

    #[inline]
    pub fn lookup_function(&self, name: &str) -> Option<&FunctionSymbol> {
        self.functions.get(name)
    }

    pub fn mark_function_used(&mut self, name: &str) {
        if let Some(caller) = &self.current_function_name {
            if caller != name {
                if let Some(caller_sym) = self.functions.get_mut(caller) {
                    caller_sym.callees.insert(name.to_string());
                }
            }
        } else if let Some(fn_sym) = self.functions.get_mut(name) {
            fn_sym.used = true;
        }
    }

    pub fn mark_symbol_mutated(&mut self, name: &str) {
        let mut idx = Some(self.current_scope);
        while let Some(i) = idx {
            if let Some(sym) = self.scopes[i].symbols.get_mut(name) {
                sym.mutated = true;
                return;
            }
            idx = self.scopes[i].parent;
        }
    }

    pub fn push_scope(&mut self) {
        let new_idx = self.scopes.len();
        self.scopes.push(Scope {
            symbols: HashMap::new(),
            parent: Some(self.current_scope),
        });
        self.current_scope = new_idx;
    }

    pub fn pop_scope(&mut self) {
        let closing_idx = self.current_scope;
        if let Some(parent) = self.scopes[closing_idx].parent {
            let mut unused: Vec<(Position, String, bool)> = self.scopes[closing_idx]
                .symbols
                .values()
                .filter(|s| !s.used && !s.name.starts_with('_'))
                .map(|s| (s.position, s.name.clone(), s.is_const))
                .collect();
            unused.sort_by_key(|(pos, _, _)| pos.start);

            for (pos, name, is_const) in unused {
                let kind = if is_const { "constant" } else { "variable" };
                self.report_warning(pos, format!("Unused {kind} `{name}`"));
            }

            let mut unmutated: Vec<(Position, String)> = self.scopes[closing_idx]
                .symbols
                .values()
                .filter(|s| !s.is_const && s.used && !s.mutated && !s.name.starts_with('_'))
                .map(|s| (s.position, s.name.clone()))
                .collect();
            unmutated.sort_by_key(|(pos, _)| pos.start);

            for (pos, name) in unmutated {
                self.report_warning(
                    pos,
                    format!("Variable `{name}` is never mutated. consider declaring it as `const`"),
                );
            }

            self.current_scope = parent;
        }
    }

    pub fn declare_symbol(&mut self, pos: Position, mut sym: Symbol) {
        sym.position = pos;
        self.declarations.push(sym.clone());
        self.add_reference(pos, pos, false);
        let target_idx = if sym.is_global {
            self.global_scope
        } else {
            self.current_scope
        };
        if self.scopes[target_idx].symbols.contains_key(&sym.name) {
            self.report_error(
                pos,
                format!("Symbol `{}` is already declared in this scope", sym.name),
            );
            return;
        }
        self.scopes[target_idx]
            .symbols
            .insert(sym.name.clone(), sym);
    }

    /// Records an occurrence of a user symbol for the language server.
    pub fn add_reference(&mut self, usage: Position, declaration: Position, is_function: bool) {
        self.references.push(SymbolReference {
            usage,
            declaration,
            is_function,
        });
    }

    pub fn lookup_symbol(&self, name: &str) -> Option<&Symbol> {
        let mut idx = Some(self.current_scope);
        while let Some(i) = idx {
            if let Some(sym) = self.scopes[i].symbols.get(name) {
                return Some(sym);
            }
            idx = self.scopes[i].parent;
        }
        None
    }

    pub fn mark_symbol_used(&mut self, name: &str) {
        let mut idx = Some(self.current_scope);
        while let Some(i) = idx {
            if let Some(sym) = self.scopes[i].symbols.get_mut(name) {
                sym.used = true;
                return;
            }
            idx = self.scopes[i].parent;
        }
    }

    pub fn report_error(&mut self, pos: Position, msg: impl Into<String>) {
        self.context.diagnostic_bag.add_diagnostic(Diagnostic {
            severity: Severity::Error,
            message: msg.into(),
            position: Some(pos),
        });
    }

    pub fn report_warning(&mut self, pos: Position, msg: impl Into<String>) {
        self.context.diagnostic_bag.add_diagnostic(Diagnostic {
            severity: Severity::Warning,
            message: msg.into(),
            position: Some(pos),
        });
    }

    pub fn fold_unary(&self, op: TokenKind, operand: &Value) -> Option<Value> {
        let elem = Element::init(operand.clone());
        let res = match op {
            TokenKind::Bang => ops::logical_not(&elem),
            TokenKind::Tilde => ops::bitwise_not(&elem),
            TokenKind::Minus => {
                let zero = Element::init(Value::Integer(Some(0)));
                ops::subtract(&zero, &elem)
            }
            _ => return None,
        };
        res.ok().map(|e| e.value)
    }

    pub fn fold_binary(
        &mut self,
        op: TokenKind,
        left: &Value,
        right: &Value,
        pos: Position,
    ) -> Option<Value> {
        let left_elem = Element::init(left.clone());
        let right_elem = Element::init(right.clone());

        let res = match op {
            TokenKind::Plus => ops::add(&left_elem, &right_elem),
            TokenKind::Minus => ops::subtract(&left_elem, &right_elem),
            TokenKind::Star => ops::multiply(&left_elem, &right_elem),
            TokenKind::Slash => ops::divide(&left_elem, &right_elem),
            TokenKind::Percent => ops::modulo(&left_elem, &right_elem),
            TokenKind::LeftShift => ops::left_shift(&left_elem, &right_elem),
            TokenKind::RightShift => ops::right_shift(&left_elem, &right_elem),
            TokenKind::Ampersand => ops::bitwise_and(&left_elem, &right_elem),
            TokenKind::Pipe => ops::bitwise_or(&left_elem, &right_elem),
            TokenKind::Hat => ops::bitwise_xor(&left_elem, &right_elem),
            TokenKind::EqualsEquals => ops::equals(&left_elem, &right_elem),
            TokenKind::BangEquals => ops::not_equals(&left_elem, &right_elem),
            TokenKind::Less => ops::less_than(&left_elem, &right_elem),
            TokenKind::LessEquals => ops::less_or_equals(&left_elem, &right_elem),
            TokenKind::Greater => ops::greater_than(&left_elem, &right_elem),
            TokenKind::GreaterEquals => ops::greater_or_equals(&left_elem, &right_elem),
            TokenKind::AmpersandAmpersand => Ok(ops::logical_and(&left_elem, &right_elem)),
            TokenKind::PipePipe => Ok(ops::logical_or(&left_elem, &right_elem)),
            _ => return None,
        };

        match res {
            Ok(ok) => Some(ok.value),
            Err(sig) => {
                let details = if let Value::Error(e) = &sig.value {
                    e.details.as_deref().unwrap_or(anl_errors::ANL_INVALID_CONSTANT_OPERATION)
                } else {
                    anl_errors::ANL_INVALID_CONSTANT_OPERATION
                };
                self.report_error(pos, details);
                None
            }
        }
    }

    #[inline]
    pub fn make_simple_type(kind: TypeBytecode, is_nullable: bool) -> TypeValue {
        TypeValue::new(kind, is_nullable)
    }

    pub fn type_of_value(value: &Value) -> TypeValue {
        match value {
            Value::Null => Self::make_simple_type(TypeBytecode::Null, true),
            Value::Integer(v) => Self::make_simple_type(TypeBytecode::Int, v.is_none()),
            Value::UnsignedInteger(v) => {
                Self::make_simple_type(TypeBytecode::UnsignedInt, v.is_none())
            }
            Value::Float(v) => Self::make_simple_type(TypeBytecode::Float, v.is_none()),
            Value::Boolean(v) => Self::make_simple_type(TypeBytecode::Bool, v.is_none()),
            Value::Character(v) => Self::make_simple_type(TypeBytecode::Char, v.is_none()),
            Value::String(v) => Self::make_simple_type(TypeBytecode::String, v.is_none()),
            Value::Error(v) => Self::make_simple_type(TypeBytecode::Error, v.name.is_none()),
            Value::Type(v) => (**v).clone(),
            Value::Reference(v) => v.r#type.clone(),
            Value::List(v) => v.r#type.clone(),
            Value::Dict(v) => TypeValue::with_contained(
                TypeBytecode::Dict,
                v.entries.is_none(),
                vec![v.key_type.clone(), v.value_type.clone()],
            ),
        }
    }

    pub fn is_type_compatible(target: &TypeValue, source: &TypeValue) -> bool {
        if target.can_collect(source) {
            return true;
        }
        if !target.is_nullable && source.is_nullable {
            return false;
        }
        match target.kind {
            TypeBytecode::Float => matches!(
                source.kind,
                TypeBytecode::Int
                | TypeBytecode::UnsignedInt
                | TypeBytecode::Char
                | TypeBytecode::Bool
            ),
            TypeBytecode::Int => matches!(
                source.kind,
                TypeBytecode::UnsignedInt | TypeBytecode::Char | TypeBytecode::Bool
            ),
            TypeBytecode::UnsignedInt => matches!(
                source.kind,
                TypeBytecode::Int | TypeBytecode::Char | TypeBytecode::Bool
            ),
            TypeBytecode::Char => {
                matches!(source.kind, TypeBytecode::Int | TypeBytecode::UnsignedInt)
            }
            TypeBytecode::Bool => matches!(
                source.kind,
                TypeBytecode::Int
                | TypeBytecode::UnsignedInt
                | TypeBytecode::Float
                | TypeBytecode::Char
            ),
            _ => false,
        }
    }

    #[inline]
    pub const fn is_assignment_operator(op: TokenKind) -> bool {
        matches!(
            op,
            TokenKind::Equals
            | TokenKind::PlusEquals
            | TokenKind::MinusEquals
            | TokenKind::StarEquals
            | TokenKind::SlashEquals
            | TokenKind::PercentEquals
            | TokenKind::LeftShiftEquals
            | TokenKind::RightShiftEquals
            | TokenKind::AmpersandEquals
            | TokenKind::PipeEquals
            | TokenKind::HatEquals
        )
    }

    pub fn infer_binary_type(op: TokenKind, left: TypeValue, right: TypeValue) -> TypeValue {
        match op {
            TokenKind::EqualsEquals
            | TokenKind::BangEquals
            | TokenKind::Less
            | TokenKind::LessEquals
            | TokenKind::Greater
            | TokenKind::GreaterEquals
            | TokenKind::AmpersandAmpersand
            | TokenKind::PipePipe => Self::make_simple_type(TypeBytecode::Bool, false),
            TokenKind::Plus => {
                if left.kind == TypeBytecode::String {
                    Self::make_simple_type(TypeBytecode::String, false)
                } else if left.kind == TypeBytecode::Float || right.kind == TypeBytecode::Float {
                    Self::make_simple_type(TypeBytecode::Float, false)
                } else if left.kind == TypeBytecode::Int || right.kind == TypeBytecode::Int {
                    Self::make_simple_type(TypeBytecode::Int, false)
                } else {
                    left
                }
            }
            TokenKind::Minus | TokenKind::Star | TokenKind::Slash | TokenKind::Percent => {
                if left.kind == TypeBytecode::Float || right.kind == TypeBytecode::Float {
                    Self::make_simple_type(TypeBytecode::Float, false)
                } else if left.kind == TypeBytecode::Int || right.kind == TypeBytecode::Int {
                    Self::make_simple_type(TypeBytecode::Int, false)
                } else {
                    left
                }
            }
            _ => left,
        }
    }
}
