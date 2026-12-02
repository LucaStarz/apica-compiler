use std::collections::HashSet;
use std::io::Write;
use apica_common::bytecodes::{SpecificationBytecode, TypeBytecode};
use apica_common::utils::InternalError;
use crate::core::analyzer::Analyzer;
use crate::core::emitter::Emitter;
use crate::nodes::declarations::data::NodeDataContent;
use crate::nodes::node::{Node, NodeContent, NodeInfo};
use crate::utils::indent::calculate_indent;
use crate::utils::position::Position;

#[derive(Debug, Clone)]
pub struct NodeDataSpecifications {
    pub specs: Vec<Node>,
}

impl NodeDataSpecifications {
    pub fn show(&self, indent: &str, io: &mut dyn Write) -> Result<(), InternalError> {
        writeln!(io, "{indent}NodeDataSpecifications").map_err(|_| InternalError::WriteFailed)?;
        let mut indent_buf = [0u8; 512];
        let child_indent = calculate_indent(indent, &mut indent_buf);
        for spec in &self.specs {
            spec.show(child_indent, io)?;
        }
        Ok(())
    }

    pub fn emit(&self, emitter: &mut Emitter) -> Result<(), InternalError> {
        for spec in &self.specs {
            spec.emit(emitter)?;
        }
        Ok(())
    }

    pub fn analyze(
        &mut self,
        pos: Position,
        info: &mut NodeInfo,
        analyzer: &mut Analyzer,
    ) -> Result<(), InternalError> {
        if analyzer.has_specs_block {
            analyzer.report_error(pos, "Duplicate `specs` block");
        }
        analyzer.has_specs_block = true;

        let mut seen = HashSet::new();
        for spec_node in &mut self.specs {
            spec_node.analyze(analyzer)?;
            if let NodeContent::Data(d) = &spec_node.content {
                let spec_kind = d.specification;
                if !seen.insert(spec_kind) {
                    analyzer.report_error(
                        spec_node.position,
                        format!("Duplicate specification `{spec_kind:?}` in `specs` block"),
                    );
                }
                if let (SpecificationBytecode::Icon, NodeDataContent::String(path)) = (spec_kind, &d.content)
                    && !is_relative_asset_path(path)
                {
                    analyzer.report_error(
                        spec_node.position,
                        format!(
                            "Invalid icon path `{path}`: expected a path relative to the \
                             application directory, without `..` (\"assets/icon.png\")"
                        ),
                    );
                }
                match spec_kind {
                    SpecificationBytecode::Id => analyzer.has_spec_id = true,
                    SpecificationBytecode::Title => analyzer.has_spec_title = true,
                    SpecificationBytecode::Version => analyzer.has_spec_version = true,
                    _ => {}
                }
            }
        }
        info.associated_type = Analyzer::make_simple_type(TypeBytecode::Null, true);
        Ok(())
    }
}
/// A path the system accepts for an application asset: relative to the application
/// directory and staying inside it.
fn is_relative_asset_path(path: &str) -> bool {
    !path.is_empty()
        && !path.starts_with('/')
        && !path.starts_with('\\')
        && !path.contains("..")
        && !path.contains(':')
}
