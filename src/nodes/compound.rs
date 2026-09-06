use crate::core::analyzer::analyzer::Analyzer;
use crate::core::context::compiler_context::CompilerContext;
use crate::core::emitter::Emitter;
use crate::nodes::node::{Node, NodeContent, NodeTrait};
use crate::nodes::specials::no_op::NodeNoOperation;
use crate::utils::constants::warnings;
use crate::utils::diag::{Diagnostic, DiagnosticKind};
use crate::utils::info::analyze_info::AnalyzeInfo;
use crate::utils::modifiers::optimization::OptimizedResultModifier;
use crate::utils::position::Position;
use apica_common::bytecodes::apica::ApicaBytecode;
use apica_common::bytecodes::types::ApicaTypeBytecode;
use crate::utils::modifiers::analyze::AnalyzerModifier;

pub struct NodeCompound {
    nodes: Vec<Node>,
}

impl NodeCompound {
    pub fn new(nodes: Vec<Node>) -> NodeCompound {
        NodeCompound { nodes }
    }
    
    pub fn nodes(&self) -> &Vec<Node> {
        &self.nodes
    }

    pub fn mut_nodes(&mut self) -> &mut Vec<Node> {
        &mut self.nodes
    }

    pub fn analyze_root(&mut self, analyzer: &mut Analyzer, context: &mut CompilerContext) {
        analyzer.id_check().push_context();

        for node in self.nodes.iter_mut() {
            analyzer.is_main_scope = true;
            node.analyze(analyzer, context, Position::copy(node.position()));
        }

        analyzer.id_check().pop_context(context);
    }

    pub fn emit_root(&self, emitter: &mut Emitter, context: &mut CompilerContext) {
        for node in &self.nodes {
            node.emit(emitter, context, node.position());
        }
    }
}

impl NodeTrait for NodeCompound {
    fn show(&self, indent: &mut String, end: char) {
        if indent.is_empty() {
            print!("ROOT{}", end);
        } else {
            print!("{}NodeCompound<>{}", indent, end);
        }
        
        indent.push_str("  ");
        for node in self.nodes.iter() {
            node.show(indent, end);
        }
        
        indent.pop();
        indent.pop();
    }

    fn analyze(&mut self, analyzer: &mut Analyzer, context: &mut CompilerContext, position: Position) -> AnalyzeInfo {
        analyzer.id_check().push_context();
        
        let ignore_compound = analyzer.analyzer_modifier().contains(AnalyzerModifier::IGNORE_COMPOUND);
        analyzer.analyzer_modifier().remove(AnalyzerModifier::IGNORE_COMPOUND);
        
        let mut index = 0;
        while index < self.nodes.len() {
            let node = self.nodes.get_mut(index).unwrap();
            let mut node_info = node.analyze(analyzer, context, Position::copy(node.position()));
            
            if node_info.optimized_modifier().intersects(OptimizedResultModifier::LITERAL | OptimizedResultModifier::VAR_CONST_CALL) {
                context.diagnostic_bag.add(Diagnostic::with_position(
                    DiagnosticKind::Warning,
                    warnings::ANL_WRN_USELESS_COMPOUND_EXPRESSION.into(),
                    Position::copy(node.position()),
                ));
                
                self.nodes.remove(index);
                continue;
            } else if let Some(optimized) = node_info.take_optimized_result() {
                if matches!(optimized.content(), NodeContent::NoOp(_)) {
                    context.diagnostic_bag.add(Diagnostic::with_position(
                        DiagnosticKind::Warning,
                        warnings::ANL_WRN_USELESS_COMPOUND_EXPRESSION.into(),
                        Position::copy(node.position()),
                    ));
                    
                    self.nodes.remove(index);
                    continue;
                } else {
                    *node = optimized;
                }
            }
            
            index += 1;
        }

        analyzer.id_check().pop_context(context);
        if self.nodes.is_empty() {
            if !ignore_compound {
                context.diagnostic_bag.add(Diagnostic::with_position(
                    DiagnosticKind::Warning,
                    warnings::ANL_WRN_USELESS_COMPOUND.into(),
                    Position::copy(&position),
                ));
            }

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
        emitter.write_bytecode(context, ApicaBytecode::Compound);
        emitter.write_u32(context, self.nodes.len() as u32);

        for node in self.nodes.iter() {
            node.emit(emitter, context, node.position());
        }

        emitter.write_bytecode(context, ApicaBytecode::EndOfBlock);
    }
}