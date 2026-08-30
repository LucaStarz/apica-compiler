use crate::core::analyzer::analyzer::Analyzer;
use crate::core::compiler_context::CompilerContext;
use crate::core::emitter::Emitter;
use crate::core::optimizer::Optimizer;
use crate::nodes::bad::NodeBad;
use crate::nodes::binary::NodeBinaryOperation;
use crate::nodes::break_::NodeBreak;
use crate::nodes::compound::NodeCompound;
use crate::nodes::continue_::NodeContinue;
use crate::nodes::data::NodeData;
use crate::nodes::entry::NodeEntrypoint;
use crate::nodes::eof::NodeEndOfFile;
use crate::nodes::for_::NodeFor;
use crate::nodes::func_call::NodeFunctionCall;
use crate::nodes::global::NodeGlobalScope;
use crate::nodes::if_else::NodeIfElse;
use crate::nodes::literal::NodeLiteral;
use crate::nodes::no_op::NodeNoOperation;
use crate::nodes::package_call::NodePackageCall;
use crate::nodes::parameter::NodeParameter;
use crate::nodes::return_::NodeReturn;
use crate::nodes::specs::NodeDataSpecifications;
use crate::nodes::ternary::NodeTernaryOperation;
use crate::nodes::typeof_::NodeTypeof;
use crate::nodes::unary::NodeUnaryOperation;
use crate::nodes::var_const_call::NodeVarConstCall;
use crate::nodes::var_const_decl::NodeVarConstDeclaration;
use crate::nodes::while_::NodeWhile;
use crate::utils::optimized::OptimizedResult;
use crate::utils::position::Position;

pub trait NodeTrait {
    fn show(&self, indent: &mut String, end: char);
    fn analyze(&mut self, analyzer: &mut Analyzer, context: &mut CompilerContext, position: Position);
    fn optimize(&mut self, optimizer: &mut Optimizer, position: Position) -> OptimizedResult;
    fn emit(&self, emitter: &mut Emitter, context: &mut CompilerContext, position: &Position);
}

pub enum NodeContent {
    Bad(NodeBad),
    BinaryOp(Box<NodeBinaryOperation>),
    Break(NodeBreak),
    Compound(NodeCompound),
    Continue(NodeContinue),
    Data(NodeData),
    Entrypoint(NodeEntrypoint),
    EndOfFile(NodeEndOfFile),
    For(Box<NodeFor>),
    FunctionCall(Box<NodeFunctionCall>),
    GlobalScope(NodeGlobalScope),
    IfElse(NodeIfElse),
    Literal(NodeLiteral),
    NoOp(NodeNoOperation),
    PackageCall(Box<NodePackageCall>),
    Parameter(Box<NodeParameter>),
    Return(NodeReturn),
    Specs(NodeDataSpecifications),
    TernaryOp(NodeTernaryOperation),
    Typeof(Box<NodeTypeof>),
    UnaryOp(NodeUnaryOperation),
    VarConstCall(Box<NodeVarConstCall>),
    VarConstDecl(Box<NodeVarConstDeclaration>),
    While(NodeWhile),
}

pub struct Node {
    content: NodeContent,
    position: Position,
}

impl Node {
    pub fn new(content: NodeContent, position: Position) -> Node {
        Node { content, position }
    }

    pub fn content(&self) -> &NodeContent {
        &self.content
    }

    pub fn mut_content(&mut self) -> &mut NodeContent {
        &mut self.content
    }
    
    pub fn position(&self) -> &Position {
        &self.position
    }
}

impl NodeTrait for Node {
    fn show(&self, indent: &mut String, end: char) {
        match &self.content {
            NodeContent::Bad(n) => n.show(indent, end),
            NodeContent::BinaryOp(n) => n.show(indent, end),
            NodeContent::Break(n) => n.show(indent, end),
            NodeContent::Compound(n) => n.show(indent, end),
            NodeContent::Continue(n) => n.show(indent, end),
            NodeContent::Data(n) => n.show(indent, end),
            NodeContent::Entrypoint(n) => n.show(indent, end),
            NodeContent::EndOfFile(n) => n.show(indent, end),
            NodeContent::For(n) => n.show(indent, end),
            NodeContent::FunctionCall(n) => n.show(indent, end),
            NodeContent::GlobalScope(n) => n.show(indent, end),
            NodeContent::IfElse(n) => n.show(indent, end),
            NodeContent::Literal(n) => n.show(indent, end),
            NodeContent::NoOp(n) => n.show(indent, end),
            NodeContent::PackageCall(n) => n.show(indent, end),
            NodeContent::Parameter(n) => n.show(indent, end),
            NodeContent::Return(n) => n.show(indent, end),
            NodeContent::Specs(n) => n.show(indent, end),
            NodeContent::TernaryOp(n) => n.show(indent, end),
            NodeContent::Typeof(n) => n.show(indent, end),
            NodeContent::UnaryOp(n) => n.show(indent, end),
            NodeContent::VarConstCall(n) => n.show(indent, end),
            NodeContent::VarConstDecl(n) => n.show(indent, end),
            NodeContent::While(n) => n.show(indent, end),
        }
    }

    fn analyze(&mut self, analyzer: &mut Analyzer, context: &mut CompilerContext, position: Position) {
        match &mut self.content {
            NodeContent::Bad(n) => n.analyze(analyzer, context, position),
            NodeContent::BinaryOp(n) => n.analyze(analyzer, context, position),
            NodeContent::Break(n) => n.analyze(analyzer, context, position),
            NodeContent::Compound(n) => n.analyze(analyzer, context, position),
            NodeContent::Continue(n) => n.analyze(analyzer, context, position),
            NodeContent::Data(n) => n.analyze(analyzer, context, position),
            NodeContent::Entrypoint(n) => n.analyze(analyzer, context, position),
            NodeContent::EndOfFile(n) => n.analyze(analyzer, context, position),
            NodeContent::For(n) => n.analyze(analyzer, context, position),
            NodeContent::FunctionCall(n) => n.analyze(analyzer, context, position),
            NodeContent::GlobalScope(n) => n.analyze(analyzer, context, position),
            NodeContent::IfElse(n) => n.analyze(analyzer, context, position),
            NodeContent::Literal(n) => n.analyze(analyzer, context, position),
            NodeContent::NoOp(n) => n.analyze(analyzer, context, position),
            NodeContent::PackageCall(n) => n.analyze(analyzer, context, position),
            NodeContent::Parameter(n) => n.analyze(analyzer, context, position),
            NodeContent::Return(n) => n.analyze(analyzer, context, position),
            NodeContent::Specs(n) => n.analyze(analyzer, context, position),
            NodeContent::TernaryOp(n) => n.analyze(analyzer, context, position),
            NodeContent::Typeof(n) => n.analyze(analyzer, context, position),
            NodeContent::UnaryOp(n) => n.analyze(analyzer, context, position),
            NodeContent::VarConstCall(n) => n.analyze(analyzer, context, position),
            NodeContent::VarConstDecl(n) => n.analyze(analyzer, context, position),
            NodeContent::While(n) => n.analyze(analyzer, context, position),
        }
    }

    fn optimize(&mut self, optimizer: &mut Optimizer, position: Position) -> OptimizedResult {
        match &mut self.content {
            NodeContent::Bad(n) => n.optimize(optimizer, position),
            NodeContent::BinaryOp(n) => n.optimize(optimizer, position),
            NodeContent::Break(n) => n.optimize(optimizer, position),
            NodeContent::Compound(n) => n.optimize(optimizer, position),
            NodeContent::Continue(n) => n.optimize(optimizer, position),
            NodeContent::Data(n) => n.optimize(optimizer, position),
            NodeContent::Entrypoint(n) => n.optimize(optimizer, position),
            NodeContent::EndOfFile(n) => n.optimize(optimizer, position),
            NodeContent::For(n) => n.optimize(optimizer, position),
            NodeContent::FunctionCall(n) => n.optimize(optimizer, position),
            NodeContent::GlobalScope(n) => n.optimize(optimizer, position),
            NodeContent::IfElse(n) => n.optimize(optimizer, position),
            NodeContent::Literal(n) => n.optimize(optimizer, position),
            NodeContent::NoOp(n) => n.optimize(optimizer, position),
            NodeContent::PackageCall(n) => n.optimize(optimizer, position),
            NodeContent::Parameter(n) => n.optimize(optimizer, position),
            NodeContent::Return(n) => n.optimize(optimizer, position),
            NodeContent::Specs(n) => n.optimize(optimizer, position),
            NodeContent::TernaryOp(n) => n.optimize(optimizer, position),
            NodeContent::Typeof(n) => n.optimize(optimizer, position),
            NodeContent::UnaryOp(n) => n.optimize(optimizer, position),
            NodeContent::VarConstCall(n) => n.optimize(optimizer, position),
            NodeContent::VarConstDecl(n) => n.optimize(optimizer, position),
            NodeContent::While(n) => n.optimize(optimizer, position),
        }
    }

    fn emit(&self, emitter: &mut Emitter, context: &mut CompilerContext, position: &Position) {
        match &self.content {
            NodeContent::Bad(n) => n.emit(emitter, context, position),
            NodeContent::BinaryOp(n) => n.emit(emitter, context, position),
            NodeContent::Break(n) => n.emit(emitter, context, position),
            NodeContent::Compound(n) => n.emit(emitter, context, position),
            NodeContent::Continue(n) => n.emit(emitter, context, position),
            NodeContent::Data(n) => n.emit(emitter, context, position),
            NodeContent::Entrypoint(n) => n.emit(emitter, context, position),
            NodeContent::EndOfFile(n) => n.emit(emitter, context, position),
            NodeContent::For(n) => n.emit(emitter, context, position),
            NodeContent::FunctionCall(n) => n.emit(emitter, context, position),
            NodeContent::GlobalScope(n) => n.emit(emitter, context, position),
            NodeContent::IfElse(n) => n.emit(emitter, context, position),
            NodeContent::Literal(n) => n.emit(emitter, context, position),
            NodeContent::NoOp(n) => n.emit(emitter, context, position),
            NodeContent::PackageCall(n) => n.emit(emitter, context, position),
            NodeContent::Parameter(n) => n.emit(emitter, context, position),
            NodeContent::Return(n) => n.emit(emitter, context, position),
            NodeContent::Specs(n) => n.emit(emitter, context, position),
            NodeContent::TernaryOp(n) => n.emit(emitter, context, position),
            NodeContent::Typeof(n) => n.emit(emitter, context, position),
            NodeContent::UnaryOp(n) => n.emit(emitter, context, position),
            NodeContent::VarConstCall(n) => n.emit(emitter, context, position),
            NodeContent::VarConstDecl(n) => n.emit(emitter, context, position),
            NodeContent::While(n) => n.emit(emitter, context, position),
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::nodes::node::NodeContent;

    #[test]
    fn test_node_size() {
        assert!(size_of::<NodeContent>() <= 32, "Node size should not exceed 32 bytes (currently: {})", size_of::<NodeContent>());
    }
}