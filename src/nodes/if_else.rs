use crate::core::emitter::Emitter;
use crate::core::optimizer::Optimizer;
use crate::nodes::no_op::NodeNoOperation;
use crate::nodes::node::{Node, NodeContent, NodeTrait};
use crate::utils::diag::{Diagnostic, DiagnosticKind};
use crate::utils::optimized::{OptimizedResult, OptimizedResultModifier};
use crate::utils::position::Position;
use crate::utils::constants::{errors, warnings};
use apica_common::bytecodes::apica::ApicaBytecode;
use crate::core::analyzer::analyzer::Analyzer;
use crate::core::compiler_context::CompilerContext;

enum IfElseUseless {
    NotUseless,
    OnlyIfBodyUseful,
    OnlyElseBodyUseful,
    AllBodyUseless,
}

pub struct NodeIfElse {
    condition: Box<Node>,
    if_body: Box<Node>,
    else_body: Option<Box<Node>>,
}

impl NodeIfElse {
    pub fn new(condition: Box<Node>, if_body: Box<Node>, else_body: Option<Box<Node>>) -> NodeIfElse {
        NodeIfElse { condition, if_body, else_body }
    }
}

impl NodeTrait for NodeIfElse {
    fn show(&self, indent: &mut String, end: char) {
        print!("{}NodeIfElse<>{}", indent, end);
        indent.push_str("  ");

        self.condition.show(indent, end);
        self.if_body.show(indent, end);
        if let Some(else_body) = &self.else_body {
            else_body.show(indent, end);
        }

        indent.pop();
        indent.pop();
    }

    fn analyze(&mut self, analyzer: &mut Analyzer, context: &mut CompilerContext, position: Position) {
        self.condition.analyze(analyzer, context, Position::copy(self.condition.position()));
        self.if_body.analyze(analyzer, context, Position::copy(self.if_body.position()));
        if let Some(else_body) = &mut self.else_body {
            else_body.analyze(analyzer, context, position);
        }
    }

    fn optimize(&mut self, optimizer: &mut Optimizer, position: Position) -> OptimizedResult {
        let mut useless = IfElseUseless::NotUseless;
        let optimized_condition = self.condition.optimize(optimizer, Position::copy(self.condition.position()));

        if optimized_condition.modifier.contains(OptimizedResultModifier::ALWAYS_NULL) {
            optimizer.diagnostic_bag().add(Diagnostic::with_position(
                DiagnosticKind::Error,
                errors::OPM_ERROR_UNEXPECTED_IF_CONDITION.into(),
                Position::copy(self.condition.position()),
            ));
        } else if optimized_condition.modifier.contains(OptimizedResultModifier::LITERAL) {
            optimizer.diagnostic_bag().add(Diagnostic::with_position(
                DiagnosticKind::Warning,
                warnings::OPM_WRN_USELESS_IF.into(),
                Position::copy(&position),
            ));
            
            match optimized_condition.literal_boolean_value() {
                true => useless = IfElseUseless::OnlyIfBodyUseful,
                false => useless = if self.else_body.is_some() { IfElseUseless::OnlyElseBodyUseful } else { IfElseUseless::AllBodyUseless },
            }
        } else if optimized_condition.modifier.contains(OptimizedResultModifier::OPTIMIZED) {
            self.condition = Box::new(optimized_condition.optimized.unwrap());
        }

        let optimized_if_body = self.if_body.optimize(optimizer, Position::copy(self.if_body.position()));
        if optimized_if_body.modifier.contains(OptimizedResultModifier::OPTIMIZED) {
            self.if_body = Box::new(optimized_if_body.optimized.unwrap());
        }

        if let Some(else_body) = &mut self.else_body {
            let optimized_else_body = else_body.optimize(optimizer, Position::copy(else_body.position()));
            if optimized_else_body.modifier.contains(OptimizedResultModifier::OPTIMIZED) {
                let else_body_node = optimized_else_body.optimized.unwrap();
                if matches!(else_body_node.content(), NodeContent::NoOp(_)) {
                    self.else_body = None;
                } else {
                    self.else_body = Some(Box::new(else_body_node));
                }
            }
        }

        match useless {
            IfElseUseless::OnlyIfBodyUseful => {
                let optimized = std::mem::replace(
                    &mut self.if_body,
                    Box::new(Node::new(NodeContent::NoOp(NodeNoOperation::new()), Position::new()))
                );

                OptimizedResult::new(
                    OptimizedResultModifier::ALWAYS_NULL | OptimizedResultModifier::OPTIMIZED,
                    Some(*optimized)
                )
            },

            IfElseUseless::OnlyElseBodyUseful => {
                let optimized = std::mem::replace(
                    self.else_body.as_mut().unwrap(),
                    Box::new(Node::new(NodeContent::NoOp(NodeNoOperation::new()), Position::new()))
                );

                OptimizedResult::new(
                    OptimizedResultModifier::ALWAYS_NULL | OptimizedResultModifier::OPTIMIZED,
                    Some(*optimized)
                )
            },

            IfElseUseless::AllBodyUseless => OptimizedResult::new(
                OptimizedResultModifier::ALWAYS_NULL | OptimizedResultModifier::OPTIMIZED,
                Some(Node::new(
                    NodeContent::NoOp(NodeNoOperation::new()),
                    position,
                ))
            ),

            IfElseUseless::NotUseless => OptimizedResult::new(OptimizedResultModifier::ALWAYS_NULL, None),
        }
    }

    fn emit(&self, emitter: &mut Emitter, context: &mut CompilerContext, _position: &Position) {
        if let Some(else_body) = &self.else_body {
            emitter.write_bytecode(context, ApicaBytecode::IfElse);
            self.condition.emit(emitter, context, self.condition.position());
            self.if_body.emit(emitter, context, self.if_body.position());
            else_body.emit(emitter, context, else_body.position());
        } else {
            emitter.write_bytecode(context, ApicaBytecode::If);
            self.condition.emit(emitter, context, self.condition.position());
            self.if_body.emit(emitter, context, self.if_body.position());
        }
    }
}