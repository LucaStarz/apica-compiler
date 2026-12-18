use std::io::Write;
use apica_common::bytecodes::{ApicaBytecode, TypeBytecode};
use apica_common::utils::InternalError;
use apica_common::values::TypeValue;
use crate::core::analyzer::{Analyzer, flow};
use crate::core::emitter::Emitter;
use crate::core::lints::recursion;
use crate::nodes::declarations::structure::{
    INSTANCE_SLOT_NAME, InstanceLayout, MemberKind, THIS_NAME, display_name,
};
use crate::nodes::node::{Node, NodeInfo};
use crate::utils::indent::calculate_indent;
use crate::utils::position::Position;
use crate::utils::type_spec::TypeSpec;

#[derive(Debug, Clone)]
pub struct FunctionParam {
    pub name: String,
    /// Position of the parameter name in the source.
    pub position: Position,
    pub param_type: TypeSpec,
    pub is_variadic: bool,
    pub default_value: Option<Box<Node>>,
}

#[derive(Debug, Clone)]
pub struct NodeFunctionDeclaration {
    pub name: String,
    pub params: Vec<FunctionParam>,
    pub return_type: Option<TypeSpec>,
    pub body: Box<Node>,
    pub func_index: u16,
    pub is_used: bool,
    /// `export func`: callable from the files importing this one.
    pub is_exported: bool,
    /// Set for the constructors and methods of a structure.
    pub member: Option<Box<crate::nodes::declarations::structure::MemberInfo>>,
    /// `const func`: a call with constant arguments is evaluated at compile time.
    pub is_const: bool,
}

impl NodeFunctionDeclaration {
    pub fn show(&self, indent: &str, io: &mut dyn Write) -> Result<(), InternalError> {
        write!(
            io,
            "{indent}NodeFunctionDeclaration<name: \"{}\", params: (",
            self.name
        )
            .map_err(|_| InternalError::WriteFailed)?;
        for (i, p) in self.params.iter().enumerate() {
            if i > 0 {
                write!(io, ", ").map_err(|_| InternalError::WriteFailed)?;
            }
            if p.is_variadic {
                write!(io, "{}<", p.name).map_err(|_| InternalError::WriteFailed)?;
                p.param_type.format(io)?;
                write!(io, ">").map_err(|_| InternalError::WriteFailed)?;
            } else {
                write!(io, "{}: ", p.name).map_err(|_| InternalError::WriteFailed)?;
                p.param_type.format(io)?;
            }
        }
        write!(io, "), return: ").map_err(|_| InternalError::WriteFailed)?;
        if let Some(rt) = &self.return_type {
            rt.format(io)?;
        } else {
            write!(io, "void").map_err(|_| InternalError::WriteFailed)?;
        }
        writeln!(io, ">").map_err(|_| InternalError::WriteFailed)?;

        let mut indent_buf = [0u8; 512];
        self.body
            .show(calculate_indent(indent, &mut indent_buf), io)
    }

    pub fn analyze(
        &mut self,
        pos: Position,
        info: &mut NodeInfo,
        analyzer: &mut Analyzer,
    ) -> Result<(), InternalError> {
        let Some(func_sym) = analyzer.lookup_function(&self.name).cloned() else {
            return Ok(());
        };
        self.func_index = func_sym.func_index;

        analyzer.push_scope();
        let prev_return = analyzer.current_return_type.take();
        let prev_in_function = analyzer.in_function;
        let prev_func_name = analyzer.current_function_name.replace(self.name.clone());

        analyzer.current_return_type = func_sym.return_type.clone();
        analyzer.in_function = true;
        let prev_in_const = std::mem::replace(&mut analyzer.in_const_function, self.is_const);
        if self.is_const {
            if self.member.is_some() {
                analyzer.report_error(pos, "Only a function can be `const`, not a constructor or a method");
            }
            if let Some(param) = self.params.iter().find(|param| param.is_variadic) {
                analyzer.report_error(
                    param.position,
                    format!("A `const func` cannot take a variadic parameter: `{}`", param.name),
                );
            }
        }
        // `this`, then the parameters, for a constructor or a method.
        let previous_member = analyzer.enter_member(self, pos);
        if self.member.as_ref().is_some_and(|m| m.kind == MemberKind::Constructor) {
            // The body builds the instance; the constructor returns it.
            analyzer.current_return_type = None;
        }

        for (idx, param) in self.params.iter().enumerate() {
            // A function declared twice may be checked against the other symbol.
            let Some(resolved_param) = func_sym.params.get(idx) else { break };
            let holds_function = resolved_param.param_type.kind == TypeBytecode::Function;
            crate::core::lints::naming::check(crate::core::lints::naming::NameKind::Variable { holds_function }, &param.name, param.position, analyzer);
            let var_type = if param.is_variadic {
                TypeValue::with_contained(
                    TypeBytecode::List,
                    false,
                    vec![resolved_param.param_type.clone()],
                )
            } else {
                resolved_param.param_type.clone()
            };

            analyzer.declare_symbol(
                param.position,
                crate::core::analyzer::Symbol {
                    name: param.name.clone(),
                    is_const: false,
                    is_global: false,
                    is_parameter: true,
                    var_type,
                    const_value: None,
                    known_content: None,
                    position: param.position,
                    used: false,
                    mutated: true,
                },
            );
        }

        self.body.analyze(analyzer)?;
        if self.is_const {
            crate::core::optimizer::const_eval::check_body(&self.body, analyzer);
        }
        // A plain function may also be computed when its arguments are known (see
        // `NodeFunctionCall::compute_const_call`).
        if self.is_const || (self.member.is_none() && !self.params.iter().any(|param| param.is_variadic)) {
            analyzer.const_functions.insert(
                self.func_index,
                crate::core::optimizer::const_eval::ConstFunction::of(self, func_sym.return_type.clone()),
            );
        }
        analyzer.in_const_function = prev_in_const;
        analyzer.check_returns(&format!("`{}`", display_name(&self.name)), pos, &self.body);
        if recursion::never_ends(self) {
            analyzer.report_error(
                pos,
                format!("`{}` calls itself whatever happens: it never ends", display_name(&self.name)),
            );
        }
        if let Some(previous) = previous_member {
            analyzer.exit_member(self, pos, previous);
        }

        analyzer.pop_scope();
        analyzer.current_return_type = prev_return;
        analyzer.in_function = prev_in_function;
        analyzer.current_function_name = prev_func_name;

        info.associated_type = Analyzer::make_simple_type(TypeBytecode::Null, true);
        Ok(())
    }

    /// Start of a constructor: builds the instance with the default value of each
    /// attribute (`null` without one), keeps it in a hidden local and makes `this` a
    /// reference to it.
    fn emit_new_instance(emitter: &mut Emitter, layout: &InstanceLayout) -> Result<(), InternalError> {
        for (_, default) in &layout.fields {
            match default {
                Some(value) => value.emit(emitter)?,
                None => emitter.write_op(ApicaBytecode::LoadNull)?,
            }
        }
        let names = std::iter::once(&layout.struct_key).chain(layout.fields.iter().map(|(name, _)| name));
        let interned: Option<Vec<u16>> = names.map(|name| emitter.intern(name)).collect();
        if let Some([struct_name, fields @ ..]) = interned.as_deref() {
            emitter.write_op(ApicaBytecode::BuildNamedStruct)?;
            emitter.write_u16(*struct_name)?;
            emitter.write_u16(fields.len() as u16)?;
            fields.iter().try_for_each(|name| emitter.write_u16(*name))?;
        } else {
            emitter.write_op(ApicaBytecode::BuildStruct)?;
            emitter.write_string(&layout.struct_key)?;
            emitter.write_u16(layout.fields.len() as u16)?;
            layout.fields.iter().try_for_each(|(name, _)| emitter.write_string(name))?;
        }
        let instance = emitter.declare_variable(INSTANCE_SLOT_NAME);
        emitter.write_op(ApicaBytecode::DeclareVar)?;
        emitter.write_u16(instance.slot)?;
        emitter.write_bool(false)?;

        let this = emitter.declare_variable(THIS_NAME);
        emitter.write_op(ApicaBytecode::ReferenceOf)?;
        emitter.write_bool(false)?;
        emitter.write_u16(instance.slot)?;
        emitter.write_op(ApicaBytecode::DeclareVar)?;
        emitter.write_u16(this.slot)?;
        emitter.write_bool(false)
    }

    pub fn emit(&self, emitter: &mut Emitter) -> Result<(), InternalError> {
        if !self.is_used {
            return Ok(());
        }

        emitter.write_op(ApicaBytecode::Jump)?;
        let skip_patch = emitter.emit_length_placeholder()?;

        let start_offset = emitter.current_offset();
        emitter.register_function(self.func_index, start_offset);

        let saved_local_slot = emitter.next_local_slot;
        let saved_is_global = emitter.is_global_scope;
        emitter.next_local_slot = 0;
        emitter.is_global_scope = false;

        emitter.enter_scope();
        let kind = self.member.as_ref().map(|m| m.kind);
        // A method receives a reference to its instance before its arguments.
        if kind == Some(MemberKind::Method) {
            emitter.declare_variable(THIS_NAME);
        }
        for param in &self.params {
            emitter.declare_variable(&param.name);
        }
        for param in self.params.iter().rev() {
            let entry = emitter.get_variable(&param.name);
            emitter.write_op(ApicaBytecode::DeclareVar)?;
            emitter.write_u16(entry.slot)?;
            emitter.write_bool(false)?;
        }
        if kind == Some(MemberKind::Method) {
            let entry = emitter.get_variable(THIS_NAME);
            emitter.write_op(ApicaBytecode::DeclareVar)?;
            emitter.write_u16(entry.slot)?;
            emitter.write_bool(false)?;
        }
        let instance = self.member.as_ref().and_then(|m| m.instance.as_ref());
        if let Some(layout) = instance {
            Self::emit_new_instance(emitter, layout)?;
        }

        self.body.emit(emitter)?;
        if instance.is_some() {
            let entry = emitter.get_variable(INSTANCE_SLOT_NAME);
            emitter.write_op(ApicaBytecode::LoadVar)?;
            emitter.write_u16(entry.slot)?;
            emitter.write_op(ApicaBytecode::FilledReturn)?;
        } else if flow::completes(&self.body) {
            emitter.write_op(ApicaBytecode::BlankReturn)?;
        }
        emitter.name_code(start_offset, display_name(&self.name));
        emitter.exit_scope();

        emitter.next_local_slot = saved_local_slot;
        emitter.is_global_scope = saved_is_global;

        emitter.patch_jump(skip_patch)
    }
}