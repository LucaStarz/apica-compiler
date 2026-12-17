use std::io::Write;
use apica_common::bytecodes::{ApicaBytecode, EntrypointBytecode, TypeBytecode};
use apica_common::utils::InternalError;
use crate::core::analyzer::Analyzer;
use crate::core::emitter::Emitter;
use crate::nodes::node::{Node, NodeInfo};
use crate::utils::indent::calculate_indent;
use crate::utils::position::Position;

#[derive(Debug, Clone)]
pub struct NodeEntrypoint {
    pub body: Box<Node>,
    pub entrypoint: EntrypointBytecode,
}

impl NodeEntrypoint {
    pub fn show(&self, indent: &str, io: &mut dyn Write) -> Result<(), InternalError> {
        writeln!(io, "{indent}NodeEntrypoint<entry: {:?}>", self.entrypoint)
            .map_err(|_| InternalError::WriteFailed)?;
        let mut indent_buf = [0u8; 512];
        self.body
            .show(calculate_indent(indent, &mut indent_buf), io)
    }

    pub fn emit(&self, emitter: &mut Emitter) -> Result<(), InternalError> {
        emitter.write_op(ApicaBytecode::Entrypoint)?;
        emitter.write_u8(self.entrypoint as u8)?;
        let size_patch = emitter.emit_length_placeholder()?;

        let start = emitter.current_offset();
        let prev_global = emitter.is_global_scope;
        let prev_local_slot = emitter.next_local_slot;
        emitter.is_global_scope = false;
        emitter.next_local_slot = 0;

        emitter.enter_scope();
        self.body.emit(emitter)?;
        emitter.write_op(ApicaBytecode::BlankReturn)?;
        let name = match self.entrypoint {
            EntrypointBytecode::Init => "entry init",
            EntrypointBytecode::Update => "entry update",
            EntrypointBytecode::Quit => "entry quit",
        };
        emitter.name_code(start, name);
        emitter.exit_scope();

        emitter.is_global_scope = prev_global;
        emitter.next_local_slot = prev_local_slot;

        emitter.patch_jump(size_patch)
    }

    pub fn analyze(
        &mut self,
        pos: Position,
        info: &mut NodeInfo,
        analyzer: &mut Analyzer,
    ) -> Result<(), InternalError> {
        match self.entrypoint {
            EntrypointBytecode::Init => {
                if analyzer.has_init_entry {
                    analyzer.report_error(pos, "Duplicate `entry init` block");
                }
                analyzer.has_init_entry = true;
            }
            EntrypointBytecode::Update => {
                if analyzer.has_update_entry {
                    analyzer.report_error(pos, "Duplicate `entry update` block");
                }
                analyzer.has_update_entry = true;
            }
            EntrypointBytecode::Quit => {
                if analyzer.has_quit_entry {
                    analyzer.report_error(pos, "Duplicate `entry quit` block");
                }
                analyzer.has_quit_entry = true;
            }
        }

        analyzer.push_scope();
        self.body.analyze(analyzer)?;
        analyzer.pop_scope();
        if self.entrypoint == EntrypointBytecode::Update {
            crate::core::lints::frames::check_update(&self.body, analyzer);
        }
        info.associated_type = Analyzer::make_simple_type(TypeBytecode::Null, true);
        Ok(())
    }
}