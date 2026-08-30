use crate::core::analyzer::analyzer::Analyzer;
use crate::core::compiler_context::CompilerContext;
use crate::core::emitter::Emitter;
use crate::core::optimizer::{Optimizer, OptimizerModifier};
use crate::nodes::no_op::NodeNoOperation;
use crate::nodes::node::{Node, NodeContent, NodeTrait};
use crate::utils::diag::{Diagnostic, DiagnosticKind};
use crate::utils::optimized::{OptimizedResult, OptimizedResultModifier};
use crate::utils::position::Position;
use crate::utils::constants::warnings;
use apica_common::bytecodes::apica::ApicaBytecode;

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

    fn analyze(&mut self, analyzer: &mut Analyzer, context: &mut CompilerContext, _position: Position) {
        analyzer.id_check().push_context();

        for node in self.nodes.iter_mut() {
            node.analyze(analyzer, context, Position::copy(node.position()));
        }

        analyzer.id_check().pop_context(context);
    }

    fn optimize(&mut self, optimizer: &mut Optimizer, position: Position) -> OptimizedResult {
        let ignore_compound = optimizer.has_modifier(OptimizerModifier::IGNORE_COMPOUND);
        optimizer.remove_modifier(OptimizerModifier::IGNORE_COMPOUND);

        let mut i = 0;
        while i < self.nodes.len() {
            let node = &mut self.nodes[i];
            let optimized = node.optimize(optimizer, Position::copy(node.position()));
            if optimized.modifier.intersects(OptimizedResultModifier::LITERAL) {
                self.nodes.remove(i);
                continue;
            } else if optimized.modifier.contains(OptimizedResultModifier::OPTIMIZED) {
                let optimized_node = optimized.optimized.unwrap();
                if matches!(optimized_node.content(), NodeContent::NoOp(_)) {
                    self.nodes.remove(i);
                    continue
                } else {
                    *node = optimized_node;
                }
            }

            i += 1;
        }

        if self.nodes.is_empty() {
            if !ignore_compound {
                optimizer.diagnostic_bag().add(Diagnostic::with_position(
                    DiagnosticKind::Warning,
                    warnings::OPM_WRN_USELESS_COMPOUND.into(),
                    Position::copy(&position),
                ));
            }

            OptimizedResult::new(
                OptimizedResultModifier::OPTIMIZED | OptimizedResultModifier::ALWAYS_NULL,
                Some(Node::new(
                    NodeContent::NoOp(NodeNoOperation::new()),
                    position,
                ))
            )
        } else {
            OptimizedResult::new(
                OptimizedResultModifier::ALWAYS_NULL,
                None
            )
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