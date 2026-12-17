use std::io::Write;
use apica_common::bytecodes::{ApicaBytecode, TypeBytecode};
use apica_common::utils::{InternalError, boolean_state};
use apica_common::values::TypeValue;
use crate::core::analyzer::Analyzer;
use crate::core::emitter::Emitter;
use crate::nodes::calls::_typeof::NodeTypeof;
use crate::nodes::calls::func_call::NodeFunctionCall;
use crate::nodes::calls::package_call::NodePackageCall;
use crate::nodes::calls::var_const_call::NodeVarConstCall;
use crate::nodes::compound::NodeCompound;
use crate::nodes::control_flow::_for::NodeFor;
use crate::nodes::control_flow::_return::NodeReturn;
use crate::nodes::control_flow::_while::NodeWhile;
use crate::nodes::control_flow::if_else::NodeIfElse;
use crate::nodes::control_flow::foreach::NodeForeach;
use crate::nodes::control_flow::switch::NodeSwitch;
use crate::nodes::control_flow::throw::NodeThrow;
use crate::nodes::control_flow::try_catch::NodeTryCatch;
use crate::nodes::declarations::data::NodeData;
use crate::nodes::declarations::entrypoint::NodeEntrypoint;
use crate::nodes::declarations::func_decl::NodeFunctionDeclaration;
use crate::nodes::declarations::enumeration::{NodeEnumChecker, NodeEnumDeclaration};
use crate::nodes::declarations::global::NodeGlobalScope;
use crate::nodes::declarations::import::NodeImport;
use crate::nodes::declarations::lambda::NodeLambda;
use crate::nodes::declarations::parameter::NodeParameter;
use crate::nodes::declarations::specs::NodeDataSpecifications;
use crate::nodes::declarations::structure::NodeStructDeclaration;
use crate::nodes::declarations::type_alias::NodeTypeAlias;
use crate::nodes::declarations::var_const_decl::NodeVarConstDeclaration;
use crate::nodes::literals::dict_literal::NodeDictLiteral;
use crate::nodes::literals::list_literal::NodeListLiteral;
use crate::nodes::literals::literal::NodeLiteral;
use crate::nodes::operations::binary_op::NodeBinaryOperation;
use crate::nodes::operations::ternary_op::NodeTernaryOperation;
use crate::nodes::operations::unary_op::NodeUnaryOperation;
use crate::utils::optimized::OptimizedResultModifier;
use crate::utils::position::Position;

#[derive(Debug, Clone)]
pub struct NodeInfo {
    pub optimized_result: Option<Box<Node>>,
    pub optimized_modifier: OptimizedResultModifier,
    pub associated_type: TypeValue,
    pub is_void: bool,
    /// Numeric type the value must be converted to when it is stored (set by
    /// [`Analyzer::coerce`]); emitted as a `Cast` after the value.
    pub coerce_to: Option<TypeValue>,
}

impl Default for NodeInfo {
    fn default() -> Self {
        Self {
            optimized_result: None,
            optimized_modifier: OptimizedResultModifier::NONE,
            associated_type: TypeValue::new(TypeBytecode::Any, true),
            is_void: false,
            coerce_to: None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Node {
    pub content: NodeContent,
    pub position: Position,
    pub info: NodeInfo,
}

#[derive(Debug, Clone)]
pub enum NodeContent {
    EndOfFile,
    Bad,
    NoOp,

    Return(NodeReturn),
    Continue,
    Break,
    IfElse(NodeIfElse),
    Switch(NodeSwitch),
    While(NodeWhile),
    For(NodeFor),
    Foreach(NodeForeach),
    TryCatch(NodeTryCatch),
    Throw(NodeThrow),

    UnaryOp(NodeUnaryOperation),
    BinaryOp(NodeBinaryOperation),
    TernaryOp(NodeTernaryOperation),

    Entrypoint(NodeEntrypoint),
    GlobalScope(NodeGlobalScope),
    VarConstDecl(NodeVarConstDeclaration),
    Parameter(NodeParameter),
    Data(NodeData),
    Specifications(NodeDataSpecifications),
    FunctionDecl(NodeFunctionDeclaration),
    Lambda(NodeLambda),
    EnumDecl(NodeEnumDeclaration),
    StructDecl(NodeStructDeclaration),
    TypeAlias(NodeTypeAlias),
    EnumChecker(NodeEnumChecker),
    Import(NodeImport),

    VarConstCall(NodeVarConstCall),
    PackageCall(NodePackageCall),
    FunctionCall(NodeFunctionCall),
    Typeof(NodeTypeof),

    Compound(NodeCompound),
    
    Literal(NodeLiteral),
    ListLiteral(NodeListLiteral),
    DictLiteral(NodeDictLiteral),
}

impl Node {
    #[inline]
    pub fn create(content: NodeContent, position: Position) -> Self {
        Self {
            content,
            position,
            info: NodeInfo::default(),
        }
    }

    #[inline]
    pub fn boxed(content: NodeContent, position: Position) -> Box<Self> {
        Box::new(Self::create(content, position))
    }

    #[inline]
    pub fn effective(&self) -> &Node {
        self.info.optimized_result.as_deref().unwrap_or(self)
    }

    /// Truth of this condition when it is known at compile time.
    pub fn known_truth(&self) -> Option<bool> {
        match &self.effective().content {
            NodeContent::Literal(literal) => Some(boolean_state(&literal.value)),
            _ => None,
        }
    }

    /// Whether emitting this node as a statement leaves a value on the stack, which
    /// [`Emitter::emit_statement`] then discards.
    pub fn leaves_value_as_statement(&self) -> bool {
        let target = self.effective();
        match &target.content {
            // A call through a function value records whether it keeps the result; a direct
            // call pushes one exactly when the function returns a value.
            NodeContent::FunctionCall(call) if call.callee.is_some() => call.wants_value,
            NodeContent::FunctionCall(_) => !target.info.is_void,
            // A builtin call only pushes a result when the builtin returns one.
            NodeContent::PackageCall(_) => target.info.associated_type.kind != TypeBytecode::Null,
            // A method call pushes a result when the method returns one.
            NodeContent::BinaryOp(op) if op.method_call().is_some() => {
                op.method_call().is_some_and(|call| !call.info.is_void)
            }
            NodeContent::BinaryOp(op) => !op.consumes_its_value(),
            NodeContent::UnaryOp(_)
            | NodeContent::TernaryOp(_)
            | NodeContent::VarConstCall(_)
            | NodeContent::Typeof(_)
            | NodeContent::Literal(_)
            | NodeContent::ListLiteral(_)
            | NodeContent::DictLiteral(_)
            | NodeContent::Lambda(_) => true,
            _ => false,
        }
    }

    pub fn show(&self, indent: &str, io: &mut dyn Write) -> Result<(), InternalError> {
        match &self.content {
            NodeContent::EndOfFile => {
                writeln!(io, "{indent}NodeEndOfFile").map_err(|_| InternalError::WriteFailed)
            }
            NodeContent::Bad => {
                writeln!(io, "{indent}NodeBad").map_err(|_| InternalError::WriteFailed)
            }
            NodeContent::NoOp => {
                writeln!(io, "{indent}NodeNoOperation").map_err(|_| InternalError::WriteFailed)
            }
            NodeContent::Return(node) => node.show(indent, io),
            NodeContent::Continue => {
                writeln!(io, "{indent}NodeContinue").map_err(|_| InternalError::WriteFailed)
            }
            NodeContent::Break => {
                writeln!(io, "{indent}NodeBreak").map_err(|_| InternalError::WriteFailed)
            }
            NodeContent::IfElse(node) => node.show(indent, io),
            NodeContent::Switch(node) => node.show(indent, io),
            NodeContent::While(node) => node.show(indent, io),
            NodeContent::For(node) => node.show(indent, io),
            NodeContent::Foreach(node) => node.show(indent, io),
            NodeContent::TryCatch(node) => node.show(indent, io),
            NodeContent::Throw(node) => node.show(indent, io),
            NodeContent::UnaryOp(node) => node.show(indent, io),
            NodeContent::BinaryOp(node) => node.show(indent, io),
            NodeContent::TernaryOp(node) => node.show(indent, io),
            NodeContent::Entrypoint(node) => node.show(indent, io),
            NodeContent::GlobalScope(node) => node.show(indent, io),
            NodeContent::VarConstDecl(node) => node.show(indent, io),
            NodeContent::Parameter(node) => node.show(indent, io),
            NodeContent::Data(node) => node.show(indent, io),
            NodeContent::Specifications(node) => node.show(indent, io),
            NodeContent::FunctionDecl(node) => node.show(indent, io),
            NodeContent::Lambda(node) => node.show(indent, io),
            NodeContent::EnumDecl(node) => node.show(indent, io),
            NodeContent::StructDecl(node) => node.show(indent, io),
            NodeContent::TypeAlias(node) => node.show(indent, io),
            NodeContent::EnumChecker(node) => node.show(indent, io),
            NodeContent::Import(node) => node.show(indent, io),
            NodeContent::VarConstCall(node) => node.show(indent, io),
            NodeContent::PackageCall(node) => node.show(indent, io),
            NodeContent::FunctionCall(node) => node.show(indent, io),
            NodeContent::Typeof(node) => node.show(indent, io),
            NodeContent::Compound(node) => node.show(indent, io),
            NodeContent::Literal(node) => node.show(indent, io),
            NodeContent::ListLiteral(node) => node.show(indent, io),
            NodeContent::DictLiteral(node) => node.show(indent, io),
        }
    }

    pub fn emit(&self, emitter: &mut Emitter) -> Result<(), InternalError> {
        emitter.at_position(self.position, |emitter| {
            self.emit_value(emitter)?;
            if let Some(target_type) = &self.info.coerce_to {
                emitter.write_type_value(target_type)?;
                emitter.write_op(ApicaBytecode::Cast)?;
            }
            Ok(())
        })
    }

    /// Emits this node without converting its value.
    pub fn emit_value(&self, emitter: &mut Emitter) -> Result<(), InternalError> {
        let target = self.effective();
        if emitter.load_hoisted(target)? {
            return Ok(());
        }
        match &target.content {
            NodeContent::EndOfFile => emitter.write_op(ApicaBytecode::Halt),
            NodeContent::Bad => Ok(()),
            NodeContent::NoOp => emitter.write_op(ApicaBytecode::NoOperation),
            NodeContent::Return(node) => node.emit(emitter),
            NodeContent::Continue => emitter.emit_continue(),
            NodeContent::Break => emitter.register_break(),
            NodeContent::IfElse(node) => node.emit(emitter),
            NodeContent::Switch(node) => node.emit(emitter),
            NodeContent::While(node) => node.emit(emitter),
            NodeContent::For(node) => node.emit(emitter),
            NodeContent::Foreach(node) => node.emit(emitter),
            NodeContent::TryCatch(node) => node.emit(emitter),
            NodeContent::Throw(node) => node.emit(emitter),
            NodeContent::UnaryOp(node) => node.emit(emitter),
            NodeContent::BinaryOp(node) if node.consumes_its_value() => node.emit_assigned_value(emitter),
            NodeContent::BinaryOp(node) => node.emit(emitter),
            NodeContent::TernaryOp(node) => node.emit(emitter),
            NodeContent::Entrypoint(node) => node.emit(emitter),
            NodeContent::GlobalScope(node) => node.emit(emitter),
            NodeContent::VarConstDecl(node) => node.emit(emitter),
            NodeContent::Parameter(node) => node.emit(emitter),
            NodeContent::Data(node) => node.emit(emitter),
            NodeContent::Specifications(node) => node.emit(emitter),
            NodeContent::FunctionDecl(node) => node.emit(emitter),
            NodeContent::Lambda(node) => node.emit(emitter),
            NodeContent::EnumDecl(_) | NodeContent::StructDecl(_) | NodeContent::TypeAlias(_) | NodeContent::Import(_) => Ok(()),
            NodeContent::EnumChecker(node) => node.emit(emitter),
            NodeContent::VarConstCall(node) => node.emit(emitter),
            NodeContent::PackageCall(node) => node.emit(emitter),
            NodeContent::FunctionCall(node) => node.emit(emitter),
            NodeContent::Typeof(node) => node.emit(emitter),
            NodeContent::Compound(node) => node.emit(emitter),
            NodeContent::Literal(node) => node.emit(emitter),
            NodeContent::ListLiteral(node) => node.emit(emitter),
            NodeContent::DictLiteral(node) => node.emit(emitter),
        }
    }

    pub fn analyze(&mut self, analyzer: &mut Analyzer) -> Result<(), InternalError> {
        if let NodeContent::BinaryOp(access) = &self.content
            && let Some((member, position)) = access.static_member(analyzer)
        {
            (self.content, self.position) = (member, position);
        }
        let pos = self.position;
        match &mut self.content {
            NodeContent::EndOfFile
            | NodeContent::Bad
            | NodeContent::NoOp
            | NodeContent::Continue
            | NodeContent::Break => {
                self.info.associated_type = Analyzer::make_simple_type(TypeBytecode::Null, true);
            }
            NodeContent::Return(node) => node.analyze(pos, &mut self.info, analyzer)?,
            NodeContent::IfElse(node) => node.analyze(&mut self.info, analyzer)?,
            NodeContent::Switch(node) => node.analyze(&mut self.info, analyzer)?,
            NodeContent::While(node) => node.analyze(&mut self.info, analyzer)?,
            NodeContent::For(node) => node.analyze(&mut self.info, analyzer)?,
            NodeContent::Foreach(node) => node.analyze(&mut self.info, analyzer)?,
            NodeContent::TryCatch(node) => node.analyze(pos, &mut self.info, analyzer)?,
            NodeContent::Throw(node) => node.analyze(&mut self.info, analyzer)?,
            NodeContent::UnaryOp(node) => node.analyze(pos, &mut self.info, analyzer)?,
            NodeContent::BinaryOp(node) => node.analyze(pos, &mut self.info, analyzer)?,
            NodeContent::TernaryOp(node) => node.analyze(&mut self.info, analyzer)?,
            NodeContent::Entrypoint(node) => node.analyze(pos, &mut self.info, analyzer)?,
            NodeContent::GlobalScope(node) => node.analyze(&mut self.info, analyzer)?,
            NodeContent::VarConstDecl(node) => node.analyze(pos, &mut self.info, analyzer)?,
            NodeContent::Parameter(node) => node.analyze(&mut self.info, analyzer)?,
            NodeContent::Data(_) => {
                self.info.associated_type = Analyzer::make_simple_type(TypeBytecode::Null, true);
            }
            NodeContent::Specifications(node) => node.analyze(pos, &mut self.info, analyzer)?,
            NodeContent::FunctionDecl(node) => node.analyze(pos, &mut self.info, analyzer)?,
            NodeContent::Lambda(node) => node.analyze(pos, &mut self.info, analyzer)?,
            // Registered (and checked) before the rest of the program.
            NodeContent::StructDecl(node) => {
                analyzer.analyze_struct_declaration(node)?;
                self.info.associated_type = Analyzer::make_simple_type(TypeBytecode::Null, true);
            }
            NodeContent::EnumDecl(_) | NodeContent::TypeAlias(_) | NodeContent::EnumChecker(_) | NodeContent::Import(_) => {
                self.info.associated_type = Analyzer::make_simple_type(TypeBytecode::Null, true);
            }
            NodeContent::VarConstCall(node) => node.analyze(pos, &mut self.info, analyzer)?,
            NodeContent::PackageCall(node) => node.analyze(&mut self.info, analyzer)?,
            NodeContent::FunctionCall(node) => node.analyze(pos, &mut self.info, analyzer)?,
            NodeContent::Typeof(node) => node.analyze(pos, &mut self.info, analyzer)?,
            NodeContent::Compound(node) => node.analyze(pos, &mut self.info, analyzer)?,
            NodeContent::Literal(node) => node.analyze(&mut self.info),
            NodeContent::ListLiteral(node) => node.analyze(&mut self.info, analyzer)?,
            NodeContent::DictLiteral(node) => node.analyze(&mut self.info, analyzer)?,
        }
        Ok(())
    }
}