use crate::core::analyzer::analyzer::Analyzer;
use crate::core::context::compiler_context::CompilerContext;
use crate::core::emitter::Emitter;
use crate::nodes::node::{Node, NodeContent, NodeTrait};
use crate::nodes::specials::no_op::NodeNoOperation;
use crate::utils::constants::{errors, warnings};
use crate::utils::diag::{Diagnostic, DiagnosticKind};
use crate::utils::position::Position;
use apica_common::bytecodes::apica::ApicaBytecode;
use apica_common::bytecodes::types::ApicaTypeBytecode;
use crate::utils::info::analyze_info::AnalyzeInfo;
use crate::utils::modifiers::optimization::OptimizedResultModifier;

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

    fn analyze(&mut self, analyzer: &mut Analyzer, context: &mut CompilerContext, position: Position) -> AnalyzeInfo {
        let mut useless_state = IfElseUseless::NotUseless;

        let mut condition_info = self.condition.analyze(analyzer, context, Position::copy(self.condition.position()));
        if condition_info.optimized_modifier().contains(OptimizedResultModifier::ALWAYS_NULL) {
            context.diagnostic_bag.add(Diagnostic::with_position(
                DiagnosticKind::Error,
                errors::ANL_ERROR_UNEXPECTED_IF_CONDITION.into(),
                Position::copy(self.condition.position()),
            ));
        } else if let Some(optimized) = condition_info.take_optimized_result() {
            if condition_info.optimized_modifier().contains(OptimizedResultModifier::LITERAL) {
                context.diagnostic_bag.add(Diagnostic::with_position(
                    DiagnosticKind::Warning,
                    warnings::ANL_WRN_USELESS_IF.into(),
                    Position::copy(&position),
                ));

                match AnalyzeInfo::check_is_true(&optimized) {
                    true => useless_state = IfElseUseless::OnlyIfBodyUseful,
                    false => useless_state = if self.else_body.is_some() { IfElseUseless::OnlyElseBodyUseful } else { IfElseUseless::AllBodyUseless },
                }
            } else {
                self.condition = Box::new(optimized);
            }
        }

        let mut if_body_info = self.if_body.analyze(analyzer, context, Position::copy(self.if_body.position()));
        if let Some(optimized) = if_body_info.take_optimized_result() {
            self.if_body = Box::new(optimized);
        }

        if let Some(else_body) = &mut self.else_body {
            let mut else_body_info = else_body.analyze(analyzer, context, Position::copy(else_body.position()));
            if let Some(optimized) = else_body_info.take_optimized_result() {
                if matches!(optimized.content(), NodeContent::NoOp(_)) {
                    self.else_body = None;
                } else {
                    self.else_body = Some(Box::new(optimized));
                }
            }
        }

        match useless_state {
            IfElseUseless::OnlyIfBodyUseful => {
                let optimized = std::mem::replace(
                    &mut self.if_body,
                    Box::new(Node::new(NodeContent::NoOp(NodeNoOperation::new()), Position::new()))
                );

                AnalyzeInfo::with_data(
                    OptimizedResultModifier::ALWAYS_NULL,
                    *optimized,
                    ApicaTypeBytecode::Any,
                )
            },

            IfElseUseless::OnlyElseBodyUseful => {
                let optimized = std::mem::replace(
                    self.else_body.as_mut().unwrap(),
                    Box::new(Node::new(NodeContent::NoOp(NodeNoOperation::new()), Position::new()))
                );

                AnalyzeInfo::with_data(
                    OptimizedResultModifier::ALWAYS_NULL,
                    *optimized,
                    ApicaTypeBytecode::Any,
                )
            },

            IfElseUseless::AllBodyUseless => AnalyzeInfo::with_data(
                OptimizedResultModifier::ALWAYS_NULL,
                Node::new(NodeContent::NoOp(NodeNoOperation::new()), position),
                ApicaTypeBytecode::Any,
            ),

            IfElseUseless::NotUseless => AnalyzeInfo::new(OptimizedResultModifier::ALWAYS_NULL),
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