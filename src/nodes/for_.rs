use crate::core::analyzer::analyzer::Analyzer;
use crate::core::compiler_context::CompilerContext;
use crate::core::emitter::Emitter;
use crate::core::optimizer::{Optimizer, OptimizerModifier};
use crate::nodes::no_op::NodeNoOperation;
use crate::nodes::node::{Node, NodeContent, NodeTrait};
use crate::utils::diag::{Diagnostic, DiagnosticKind};
use crate::utils::optimized::{OptimizedResult, OptimizedResultModifier};
use crate::utils::position::Position;
use crate::utils::constants::{errors, warnings};
use apica_common::bytecodes::apica::ApicaBytecode;

pub struct NodeFor {
    init: Option<Box<Node>>,
    condition: Box<Node>,
    end: Option<Box<Node>>,
    body: Box<Node>,
}

impl NodeFor {
    pub fn new(init: Option<Box<Node>>, condition: Box<Node>, end: Option<Box<Node>>, body: Box<Node>) -> NodeFor {
        NodeFor { init, condition, end, body }
    }
}

impl NodeTrait for NodeFor {
    fn show(&self, indent: &mut String, end: char) {
        print!("{}NodeFor<init: {}, end: {}>{}", indent, self.init.is_some(), self.end.is_some(), end);
        indent.push_str("  ");
        if let Some(init) = &self.init {
            init.show(indent, end);
        }
        
        self.condition.show(indent, end);
        if let Some(ending) = &self.end {
            ending.show(indent, end);
        }
        
        self.body.show(indent, end);
        indent.pop();
        indent.pop();
    }

    fn analyze(&mut self, analyzer: &mut Analyzer, context: &mut CompilerContext, _position: Position) {
        analyzer.id_check().push_context();
        
        if let Some(init) = &mut self.init {
            init.analyze(analyzer, context, Position::copy(init.position()));
        }
        
        self.condition.analyze(analyzer, context, Position::copy(self.condition.position()));
        if let Some(end) = &mut self.end {
            end.analyze(analyzer, context, Position::copy(end.position()));
        }
        self.body.analyze(analyzer, context, Position::copy(self.body.position()));
        
        analyzer.id_check().pop_context(context);
    }

    fn optimize(&mut self, optimizer: &mut Optimizer, position: Position) -> OptimizedResult {
        let mut is_useless = false;

        if let Some(init) = &mut self.init {
            let optimized_init = init.optimize(optimizer, Position::copy(init.position()));
            if optimized_init.modifier.intersects(OptimizedResultModifier::LITERAL) {
                optimizer.diagnostic_bag().add(Diagnostic::with_position(
                    DiagnosticKind::Warning,
                    warnings::OPM_WRN_USELESS_FOR_INIT.into(),
                    Position::copy(init.position()),
                ));
            } else if optimized_init.modifier.contains(OptimizedResultModifier::OPTIMIZED) {
                let init_node = optimized_init.optimized.unwrap();
                if matches!(init_node.content(), NodeContent::NoOp(_)) {
                    optimizer.diagnostic_bag().add(Diagnostic::with_position(
                        DiagnosticKind::Warning,
                        warnings::OPM_WRN_USELESS_FOR_INIT.into(),
                        Position::copy(init.position()),
                    ));
                    self.init = None;
                } else {
                    self.init = Some(Box::new(init_node));
                }
            }
        }

        let optimized_condition = self.condition.optimize(optimizer, Position::copy(self.condition.position()));
        if optimized_condition.modifier.contains(OptimizedResultModifier::ALWAYS_NULL) {
            optimizer.diagnostic_bag().add(Diagnostic::with_position(
                DiagnosticKind::Error,
                errors::OPM_ERROR_UNEXPECTED_FOR_CONDITION.into(),
                Position::copy(self.condition.position()),
            ));
        } else if optimized_condition.modifier.contains(OptimizedResultModifier::LITERAL) {
            if !optimized_condition.literal_boolean_value() {
                is_useless = true;
                optimizer.diagnostic_bag().add(Diagnostic::with_position(
                    DiagnosticKind::Warning,
                    warnings::OPM_WRN_USELESS_FOR.into(),
                    Position::copy(self.condition.position()),
                ));
            }
        } else if optimized_condition.modifier.contains(OptimizedResultModifier::OPTIMIZED) {
            self.condition = Box::new(optimized_condition.optimized.unwrap());
        }

        if let Some(end) = &mut self.end {
            let optimized_end = end.optimize(optimizer, Position::copy(end.position()));
            if optimized_end.modifier.intersects(OptimizedResultModifier::LITERAL) {
                optimizer.diagnostic_bag().add(Diagnostic::with_position(
                    DiagnosticKind::Warning,
                    warnings::OPM_WRN_USELESS_FOR_END.into(),
                    Position::copy(end.position()),
                ));
            } else if optimized_end.modifier.contains(OptimizedResultModifier::OPTIMIZED) {
                let end_node = optimized_end.optimized.unwrap();
                if matches!(end_node.content(), NodeContent::NoOp(_)) {
                    optimizer.diagnostic_bag().add(Diagnostic::with_position(
                        DiagnosticKind::Warning,
                        warnings::OPM_WRN_USELESS_FOR_INIT.into(),
                        Position::copy(end.position()),
                    ));
                    self.end = None;
                } else {
                    self.end = Some(Box::new(end_node));
                }
            }
        }

        optimizer.add_modifier(OptimizerModifier::IGNORE_COMPOUND);
        let optimized_body = self.body.optimize(optimizer, Position::copy(self.body.position()));
        if optimized_body.modifier.contains(OptimizedResultModifier::OPTIMIZED) {
            self.body = Box::new(optimized_body.optimized.unwrap());
        }

        match is_useless {
            true => OptimizedResult::new(
                OptimizedResultModifier::ALWAYS_NULL | OptimizedResultModifier::OPTIMIZED,
                Some(Node::new(
                    NodeContent::NoOp(NodeNoOperation::new()),
                    position
                ))
            ),
            false => OptimizedResult::new(
                OptimizedResultModifier::ALWAYS_NULL,
                None
            ),
        }
    }

    fn emit(&self, emitter: &mut Emitter, context: &mut CompilerContext, _position: &Position) {
        if let Some(init) = &self.init {
            init.emit(emitter, context, init.position());
        }

        if let Some(end) = &self.end {
            emitter.write_bytecode(context, ApicaBytecode::For);
            self.condition.emit(emitter, context, self.condition.position());
            end.emit(emitter, context, end.position());
            self.body.emit(emitter, context, self.body.position());
        } else {
            emitter.write_bytecode(context, ApicaBytecode::While);
            self.condition.emit(emitter, context, self.condition.position());
            self.body.emit(emitter, context, self.body.position());
        }
    }
}