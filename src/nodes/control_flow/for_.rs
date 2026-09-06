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
use crate::utils::modifiers::analyze::AnalyzerModifier;
use crate::utils::modifiers::optimization::OptimizedResultModifier;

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

    fn analyze(&mut self, analyzer: &mut Analyzer, context: &mut CompilerContext, position: Position) -> AnalyzeInfo {
        analyzer.id_check().push_context();
        let mut is_useless = false;

        if let Some(init) = &mut self.init {
            let mut init_info = init.analyze(analyzer, context, Position::copy(init.position()));
            if let Some(optimized) = init_info.take_optimized_result() {
                if init_info.optimized_modifier().contains(OptimizedResultModifier::LITERAL) || matches!(optimized.content(), NodeContent::NoOp(_)) {
                    context.diagnostic_bag.add(Diagnostic::with_position(
                        DiagnosticKind::Warning,
                        warnings::ANL_WRN_USELESS_FOR_INIT.into(),
                        Position::copy(init.position()),
                    ));
                    self.init = None;
                } else {
                    self.init = Some(Box::new(optimized));
                }
            }
        }

        let mut condition_info = self.condition.analyze(analyzer, context, Position::copy(self.condition.position()));
        if condition_info.optimized_modifier().contains(OptimizedResultModifier::ALWAYS_NULL) {
            context.diagnostic_bag.add(Diagnostic::with_position(
                DiagnosticKind::Error,
                errors::ANL_ERROR_UNEXPECTED_FOR_CONDITION.into(),
                Position::copy(self.condition.position()),
            ));
        } else if let Some(optimized) = condition_info.take_optimized_result() {
            if !AnalyzeInfo::check_is_true(&optimized) {
                is_useless = true;
                context.diagnostic_bag.add(Diagnostic::with_position(
                    DiagnosticKind::Warning,
                    warnings::ANL_WRN_USELESS_FOR.into(),
                    Position::copy(&position),
                ));
            } else {
                self.condition = Box::new(optimized);
            }
        }

        if let Some(end) = &mut self.end {
            let mut end_info = end.analyze(analyzer, context, Position::copy(end.position()));
            if let Some(optimized) = end_info.take_optimized_result() {
                if end_info.optimized_modifier().contains(OptimizedResultModifier::LITERAL) || matches!(optimized.content(), NodeContent::NoOp(_)) {
                    context.diagnostic_bag.add(Diagnostic::with_position(
                        DiagnosticKind::Warning,
                        warnings::ANL_WRN_USELESS_FOR_END.into(),
                        Position::copy(end.position()),
                    ));
                    self.end = None;
                } else {
                    self.end = Some(Box::new(optimized));
                }
            }
        }
        
        analyzer.analyzer_modifier().insert(AnalyzerModifier::IGNORE_COMPOUND);
        let mut body_info = self.body.analyze(analyzer, context, Position::copy(self.body.position()));
        analyzer.analyzer_modifier().remove(AnalyzerModifier::IGNORE_COMPOUND);
        
        if let Some(optimized) = body_info.take_optimized_result() {
            self.body = Box::new(optimized);
        }

        analyzer.id_check().pop_context(context);
        if is_useless {
            AnalyzeInfo::with_data(
                OptimizedResultModifier::ALWAYS_NULL,
                Node::new(NodeContent::NoOp(NodeNoOperation::new()), position),
                ApicaTypeBytecode::Any,
            )
        } else {
            AnalyzeInfo::new(OptimizedResultModifier::ALWAYS_NULL)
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