//! Programs made of several files: `import ( "src/maths/utils.apc" as MathUtils )`.
//!
//! Import paths are relative to the project root (the directory the compiler runs
//! from). Every file is parsed once, even when several files import it, and the files
//! are ordered dependencies first, the main file last: that is the order in which they
//! are analyzed and emitted, so the globals of an imported file are initialized before
//! the code importing it.

mod loader;

use crate::core::analyzer::{Analyzer, EnumSymbol, ExportedItem, FunctionSymbol, ModuleInfo, ModuleUnit, Symbol, SymbolReference};
use crate::core::emitter::{EmittedModule, Emitter};
use crate::nodes::compound::NodeCompound;
use crate::utils::context::Context;
use crate::utils::position::Position;
use apica_common::utils::InternalError;
use std::collections::HashMap;
use std::path::Path;
use loader::{Loader, debug_path};

/// One file of a program.
pub struct Module {
    /// Path relative to the project root, as shown in messages.
    pub display_path: String,
    /// Prefix of the internal names of its top-level declarations (empty for the main
    /// file), see [`Analyzer::qualify`].
    pub prefix: String,
    pub context: Context,
    pub root: NodeCompound,
    /// Imports by alias: the imported module (`None` when it could not be loaded) and
    /// whether the import is re-exported.
    pub imports: HashMap<String, (Option<usize>, bool)>,
    /// Position of each import alias, to report problems of the imported file there.
    pub import_positions: HashMap<String, Position>,
    pub is_main: bool,
}

impl Module {
    fn info(&self) -> ModuleInfo {
        ModuleInfo {
            prefix: self.prefix.clone(),
            display_path: self.display_path.clone(),
            imports: self.imports.clone(),
            is_main: self.is_main,
        }
    }
}

/// What the analysis of a program tells about its main file.
pub struct ProgramAnalysis {
    pub declarations: Vec<Symbol>,
    pub references: Vec<SymbolReference>,
    pub functions: HashMap<String, FunctionSymbol>,
    pub enums: HashMap<String, EnumSymbol>,
    /// Structures by internal name.
    pub structs: HashMap<String, crate::core::analyzer::structures::StructSymbol>,
    /// Items exported by each import of the main file, by alias.
    pub imported_items: HashMap<String, Vec<ExportedItem>>,
}

/// The files of a program, dependencies first and the main file last.
pub struct Program {
    pub modules: Vec<Module>,
}

impl Program {
    /// Loads `main_code` (the file `main_path`) and, recursively, the files it imports.
    /// `read` returns the content of a file (the language server gives the unsaved
    /// content of open files). Loading problems are reported on the import entries.
    pub fn load(
        main_path: &Path,
        main_code: String,
        project_root: &Path,
        read: &dyn Fn(&Path) -> Option<String>,
    ) -> Self {
        Self::load_with(main_path, main_code, project_root, read, false)
    }

    /// [`Program::load`], with the `#if release` code instead of the `#if debug` code when
    /// `release`.
    pub fn load_with(
        main_path: &Path,
        main_code: String,
        project_root: &Path,
        read: &dyn Fn(&Path) -> Option<String>,
        release: bool,
    ) -> Self {
        let root = std::fs::canonicalize(project_root).unwrap_or_else(|_| project_root.to_path_buf());
        let mut loader = Loader {
            root,
            read,
            modules: Vec::new(),
            by_path: HashMap::new(),
            in_progress: Vec::new(),
            release,
        };
        let main_canonical = std::fs::canonicalize(main_path).unwrap_or_else(|_| main_path.to_path_buf());
        let display = loader.display_path(&main_canonical);
        loader.load(main_canonical, display, main_code, true);
        Self {
            modules: loader.modules,
        }
    }

    pub fn main(&self) -> &Module {
        self.modules.last().expect("a program has a main file")
    }

    pub fn main_mut(&mut self) -> &mut Module {
        self.modules.last_mut().expect("a program has a main file")
    }

    /// Analyzes every file; diagnostics go to the context of their file.
    /// `require_program_structure`: whether a missing `specs` block or entrypoint is an
    /// error (only when compiling: the language server also opens library files).
    pub fn analyze(&mut self, require_program_structure: bool) -> Result<ProgramAnalysis, InternalError> {
        let mut scratch = Context::init("");
        let mut analyzer = Analyzer::init(&mut scratch);
        analyzer.require_program_structure = require_program_structure;
        analyzer.release = self.modules.first().is_some_and(|m| m.context.release);
        let units = self
            .modules
            .iter_mut()
            .map(|m| {
                let info = m.info();
                ModuleUnit {
                    root: &mut m.root,
                    diagnostics: Some(&mut m.context.diagnostic_bag),
                    info,
                }
            })
            .collect();
        analyzer.analyze_modules(units)?;

        let main = self.main();
        let imported_items = main
            .imports
            .iter()
            .filter_map(|(alias, (module, _))| Some((alias.clone(), analyzer.exported_items((*module)?))))
            .collect();
        Ok(ProgramAnalysis {
            declarations: std::mem::take(&mut analyzer.declarations),
            references: std::mem::take(&mut analyzer.references),
            functions: std::mem::take(&mut analyzer.functions),
            enums: std::mem::take(&mut analyzer.enums),
            structs: std::mem::take(&mut analyzer.structs),
            imported_items,
        })
    }

    /// Bytecode of the whole program, followed by its debug information when asked: the
    /// names and lines shown in the stack traces of runtime errors.
    pub fn emit(&self, with_debug_info: bool) -> Result<Vec<u8>, InternalError> {
        let modules: Vec<EmittedModule> = self
            .modules
            .iter()
            .map(|m| EmittedModule {
                prefix: &m.prefix,
                root: &m.root,
                source: with_debug_info.then(|| (debug_path(&m.display_path), &m.context.source)),
            })
            .collect();
        let mut emitter = Emitter::init();
        emitter.emit_program(&modules)?;
        if with_debug_info {
            emitter.debug.append_to(&mut emitter.buffer);
        }
        Ok(emitter.buffer)
    }

    pub fn error_count(&self) -> u32 {
        self.modules.iter().map(|m| m.context.diagnostic_bag.error_count).sum()
    }

    pub fn warning_count(&self) -> u32 {
        self.modules.iter().map(|m| m.context.diagnostic_bag.warning_count).sum()
    }

    /// Whether module `index` or a file it imports (directly or not) has errors.
    pub fn has_errors_within(&self, index: usize) -> bool {
        let mut stack = vec![index];
        let mut seen = vec![false; self.modules.len()];
        while let Some(i) = stack.pop() {
            if std::mem::replace(&mut seen[i], true) {
                continue;
            }
            if self.modules[i].context.diagnostic_bag.error_count > 0 {
                return true;
            }
            stack.extend(self.modules[i].imports.values().filter_map(|(m, _)| *m));
        }
        false
    }
}

#[cfg(test)]
pub(crate) mod tests;
