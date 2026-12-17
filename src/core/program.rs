//! Programs made of several files: `import ( "src/maths/utils.apc" as MathUtils )`.
//!
//! Import paths are relative to the project root (the directory the compiler runs
//! from). Every file is parsed once, even when several files import it, and the files
//! are ordered dependencies first, the main file last: that is the order in which they
//! are analyzed and emitted, so the globals of an imported file are initialized before
//! the code importing it.

use crate::core::analyzer::{Analyzer, EnumSymbol, ExportedItem, FunctionSymbol, ModuleInfo, ModuleUnit, Symbol, SymbolReference};
use crate::core::emitter::{EmittedModule, Emitter};
use crate::core::parser::Parser;
use crate::nodes::compound::NodeCompound;
use crate::nodes::node::NodeContent;
use crate::utils::context::Context;
use crate::utils::diagnostic::{Diagnostic, Severity};
use crate::utils::position::Position;
use apica_common::constants::files::{BUILTIN_PACKAGE_NAME, SOURCE_EXTENSION};
use apica_common::utils::InternalError;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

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
    pub structs: HashMap<String, crate::core::structures::StructSymbol>,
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

/// Path of a file in the debug information. A file out of the project has an absolute
/// path, which must not be distributed: only its name is kept.
fn debug_path(display_path: &str) -> &str {
    if Path::new(display_path).is_absolute() || display_path.contains(':') {
        display_path.rsplit('/').next().unwrap_or(display_path)
    } else {
        display_path
    }
}

struct Loader<'r> {
    root: PathBuf,
    read: &'r dyn Fn(&Path) -> Option<String>,
    modules: Vec<Module>,
    by_path: HashMap<PathBuf, usize>,
    /// Files being loaded, outermost first: importing one of them again is a cycle.
    in_progress: Vec<(PathBuf, String)>,
    /// Whether the `#if release` code is kept, instead of the `#if debug` code.
    release: bool,
}

impl Loader<'_> {
    /// Path of `canonical` relative to the project root, with `/` separators.
    fn display_path(&self, canonical: &Path) -> String {
        canonical
            .strip_prefix(&self.root)
            .unwrap_or(canonical)
            .to_string_lossy()
            .replace('\\', "/")
    }

    fn load(&mut self, canonical: PathBuf, display_path: String, code: String, is_main: bool) -> usize {
        let mut context = Context::init(code);
        context.release = self.release;
        let root = Parser::init(&mut context).parse();
        self.in_progress.push((canonical.clone(), display_path.clone()));

        let mut imports = HashMap::new();
        let mut import_positions = HashMap::new();
        let entries: Vec<_> = root
            .nodes
            .iter()
            .filter_map(|n| match &n.content {
                NodeContent::Import(import) => Some(import.entries.clone()),
                _ => None,
            })
            .flatten()
            .collect();

        for entry in entries {
            let mut report = |position: Position, message: String| {
                context.diagnostic_bag.add_diagnostic(Diagnostic {
                    severity: Severity::Error,
                    message,
                    position: Some(position),
                    related: Vec::new(),
                });
            };
            if entry.alias == BUILTIN_PACKAGE_NAME {
                report(entry.alias_position, format!("`{BUILTIN_PACKAGE_NAME}` is reserved for the builtins"));
                continue;
            }
            if imports.contains_key(&entry.alias) {
                report(entry.alias_position, format!("Import `{}` is already declared", entry.alias));
                continue;
            }
            import_positions.insert(entry.alias.clone(), entry.alias_position);

            let module = match std::fs::canonicalize(self.root.join(&entry.path)) {
                Err(_) => {
                    report(
                        entry.path_position,
                        format!(
                            "Cannot find `{}` (import paths are relative to the project root `{}`)",
                            entry.path,
                            self.root.display()
                        ),
                    );
                    None
                }
                Ok(path) => {
                    if let Some(start) = self.in_progress.iter().position(|(p, _)| *p == path) {
                        let cycle: Vec<&str> = self.in_progress[start..]
                            .iter()
                            .map(|(_, d)| d.as_str())
                            .chain(std::iter::once(self.in_progress[start].1.as_str()))
                            .collect();
                        report(entry.path_position, format!("Import cycle: {}", cycle.join(" -> ")));
                        None
                    } else if let Some(&index) = self.by_path.get(&path) {
                        Some(index)
                    } else if let Some(code) = (self.read)(&path) {
                        let display = self.display_path(&path);
                        Some(self.load(path, display, code, false))
                    } else {
                        report(entry.path_position, format!("Cannot read `{}`", entry.path));
                        None
                    }
                }
            };
            imports.insert(entry.alias.clone(), (module, entry.is_exported));
        }

        self.in_progress.pop();
        report_unused_imports(&mut context, &import_positions, &imports);
        let prefix = if is_main {
            String::new()
        } else {
            format!("{}::", display_path.strip_suffix(&format!(".{SOURCE_EXTENSION}")).unwrap_or(&display_path))
        };
        self.modules.push(Module {
            display_path,
            prefix,
            context,
            root,
            imports,
            import_positions,
            is_main,
        });
        let index = self.modules.len() - 1;
        self.by_path.insert(canonical, index);
        index
    }
}

/// Warns about the imports whose name is never used: an imported file is only reached
/// through `Name::item`, so a name that is never followed by `::` is unused. An exported import
/// is used by the files that import this one.
fn report_unused_imports(
    context: &mut Context,
    positions: &HashMap<String, Position>,
    imports: &HashMap<String, (Option<usize>, bool)>,
) {
    use crate::core::lexer::Lexer;
    use crate::utils::token::TokenKind;
    let mut scratch = Context::init(context.source.source.clone());
    let mut tokens = Vec::new();
    {
        let mut lexer = Lexer::init(&mut scratch);
        loop {
            let token = lexer.lex();
            if token.kind == TokenKind::EndOfFile {
                break;
            }
            if token.kind != TokenKind::NewLine {
                tokens.push(token);
            }
        }
    }
    let text = |position: Position| scratch.source.source.get(position.start as usize..position.end as usize).unwrap_or("");
    let mut used = std::collections::HashSet::new();
    for (i, token) in tokens.iter().enumerate() {
        match token.kind {
            TokenKind::Identifier if tokens.get(i + 1).is_some_and(|next| next.kind == TokenKind::DoubleColon) => {
                used.insert(text(token.position));
            }
            // `$"{Name::item}"`
            TokenKind::FormattedString => {
                let content = text(token.position);
                for name in positions.keys().filter(|name| content.contains(&format!("{name}::"))) {
                    used.insert(name.as_str());
                }
            }
            _ => {}
        }
    }
    let mut unused: Vec<(&String, &Position)> = positions
        .iter()
        .filter(|(name, _)| !used.contains(name.as_str()) && imports.get(*name).is_some_and(|(_, exported)| !exported))
        .collect();
    unused.sort_by_key(|(_, position)| position.start);
    for (name, position) in unused {
        context.diagnostic_bag.add_diagnostic(Diagnostic::at(
            Severity::Warning,
            format!("Unused import `{name}`"),
            Some(*position),
        ));
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Writes `files` (path relative to the project, content) into a new temporary
    /// project directory and returns it.
    pub(crate) fn temp_project(name: &str, files: &[(&str, &str)]) -> PathBuf {
        let root = std::env::temp_dir().join(format!("apic-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        for (path, content) in files {
            let file = root.join(path);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, content).unwrap();
        }
        root
    }

    fn load_with(root: &Path, main: &str, require_program_structure: bool) -> Program {
        let main = root.join(main);
        let code = std::fs::read_to_string(&main).unwrap();
        let mut program = Program::load(&main, code, root, &|p| std::fs::read_to_string(p).ok());
        program.analyze(require_program_structure).unwrap();
        program
    }

    fn load(root: &Path) -> Program {
        load_with(root, "src/main.apc", true)
    }

    fn errors(program: &Program) -> Vec<String> {
        program
            .modules
            .iter()
            .flat_map(|m| m.context.diagnostic_bag.diagnostics.iter())
            .filter(|d| d.severity == Severity::Error)
            .map(|d| d.message.clone())
            .collect()
    }

    const MAIN_HEAD: &str = "specs { id: \"a\", title: \"a\", version: \"1\" }\nentry update {}\nentry quit {}\n";

    #[test]
    fn unused_imports_are_reported() {
        let root = temp_project(
            "unused",
            &[
                ("src/main.apc", &format!("{MAIN_HEAD}import (\n    \"src/a.apc\" as A,\n    \"src/a.apc\" as B,\n    \"src/a.apc\" as C,\n)\nentry init {{ APICA::LognInfo(A::X, $\"{{C::X}}\") }}\n")),
                ("src/a.apc", "export const X: int! = 1\n"),
            ],
        );
        let program = load(&root);
        let warnings: Vec<&str> = program.main().context.diagnostic_bag.diagnostics.iter().map(|d| d.message.as_str()).collect();
        assert_eq!(warnings, ["Unused import `B`"]);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn imports_are_loaded_once_dependencies_first() {
        let root = temp_project(
            "once",
            &[
                ("src/main.apc", &format!("{MAIN_HEAD}import (\n    \"src/a.apc\" as A,\n    \"src/b.apc\" as B,\n)\nentry init {{ APICA::LognInfo(A::f() + B::X) }}\n")),
                ("src/a.apc", "import \"src/b.apc\" as B\nexport func f(): int! { return B::X }\n"),
                ("src/b.apc", "export const X: int! = 1\n"),
            ],
        );
        let program = load(&root);
        assert!(errors(&program).is_empty(), "{:?}", errors(&program));
        let order: Vec<&str> = program.modules.iter().map(|m| m.display_path.as_str()).collect();
        assert_eq!(order, ["src/b.apc", "src/a.apc", "src/main.apc"]);
        assert_eq!(program.modules[0].prefix, "src/b::");
        assert!(program.main().prefix.is_empty());
        assert!(program.emit(true).unwrap().len() > 8);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn only_exported_items_are_visible() {
        let root = temp_project(
            "exports",
            &[
                ("src/main.apc", &format!("{MAIN_HEAD}import \"src/lib.apc\" as Lib\nentry init {{\n    APICA::LognInfo(Lib::shown(), Lib::hidden(), Lib::Inner::Y, Lib::Open::Y, Lib::Color.Red)\n    const c: enum<Lib::Color> = null\n    APICA::LognInfo(c)\n}}\n")),
                ("src/lib.apc", "import (\n    \"src/inner.apc\" as Inner,\n    export \"src/inner.apc\" as Open,\n)\nexport enum Color { Red }\nexport func shown(): int! { return hidden() }\nfunc hidden(): int! { return 1 }\n"),
                ("src/inner.apc", "export const Y: int! = 2\n"),
            ],
        );
        let errors = errors(&load(&root));
        assert_eq!(
            errors,
            [
                "`hidden` is not exported by `src/lib.apc`",
                "Import `Inner` is not exported by `src/lib.apc`",
            ],
        );
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn loading_problems_are_reported_on_the_imports() {
        let root = temp_project(
            "problems",
            &[
                ("src/main.apc", &format!("{MAIN_HEAD}import (\n    \"src/a.apc\" as A,\n    \"src/none.apc\" as N,\n    \"src/a.apc\" as A,\n)\nentry init {{ APICA::LognInfo(N::x) }}\n")),
                ("src/a.apc", "import \"src/b.apc\" as B\nspecs { id: \"b\", title: \"b\", version: \"1\" }\n"),
                ("src/b.apc", "import \"src/a.apc\" as A\n"),
            ],
        );
        let errors = errors(&load(&root));
        let has = |text: &str| errors.iter().any(|e| e.contains(text));
        assert!(has("Import cycle: src/a.apc -> src/b.apc -> src/a.apc"), "{errors:?}");
        assert!(has("Cannot find `src/none.apc`"), "{errors:?}");
        assert!(has("Import `A` is already declared"), "{errors:?}");
        assert!(has("Only the main file can declare `specs` and entrypoints"), "{errors:?}");
        // `N::x` is not reported again: its file could not be loaded.
        assert_eq!(errors.len(), 4, "{errors:?}");
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn specs_and_entrypoints_are_only_required_when_compiling() {
        let root = temp_project(
            "structure",
            &[("src/lib.apc", "export func f(): int! { return 1 }\n")],
        );
        let missing = |program: &Program| {
            errors(program).into_iter().filter(|e| e.starts_with("Missing mandatory")).count()
        };
        // Language server: a library file has neither `specs` nor entrypoints.
        assert!(errors(&load_with(&root, "src/lib.apc", false)).is_empty());
        // Compilation: they are required.
        assert_eq!(missing(&load_with(&root, "src/lib.apc", true)), 4);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn structures_across_files() {
        let root = temp_project(
            "structures",
            &[
                ("src/main.apc", &format!("{MAIN_HEAD}import \"src/geo.apc\" as Geo\nentry init {{\n    var p: struct<Geo::Point>! = Geo::Point(1, 2)\n    p.move(1)\n    const q = Geo::Point()\n    APICA::LognInfo(p.x, q.sum(), p.secret, Geo::Hidden())\n    var z: struct<Geo::Hidden> = null\n}}\n")),
                ("src/geo.apc", "export struct Point {\n    public var x: int! = 0\n    private var secret: int! = 0\n    constructor() {}\n    constructor(x: int!, y: int!) { this.x = x; this.secret = y }\n    public func move(dx: int!) { this.x += dx }\n    public func sum(): int! { return this.x + this.secret }\n}\nstruct Hidden {\n    constructor() {}\n}\n"),
            ],
        );
        let program = load(&root);
        let errors = errors(&program);
        assert_eq!(
            errors,
            [
                "Attribute `secret` of `Point` is private",
                "`Hidden` is not exported by `src/geo.apc`",
                "Invalid or unknown type <struct<Geo::Hidden>>",
            ],
        );
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn structure_rules_are_enforced() {
        let code = concat!(
            "struct NoConstructor {\n    public var a: uint\n}\n",
            "struct P {\n",
            "    private var x: uint!\n",
            "    public const id: uint!\n",
            "    var bare: uint\n",
            "    constructor(x: uint!) { this.x = x }\n",
            "    constructor(a: uint!) { this.x = a; this.id = 1 }\n",
            "    constructor(x: uint!, id: uint!) {\n        this.x = x\n        this.id = id\n        this.id = 2\n        return\n    }\n",
            "    public func get(): uint! { return x }\n",
            "    public func set(v: uint!) { this.x = v }\n",
            "    public func bump() { this.set(this.x + 1) }\n",
            "    public func read(): uint! { return this.get() }\n",
            "    private func secret(): uint! { return this.x }\n",
            "    public func renew() { this.id = 3 }\n",
            "}\n",
            "func take(p: reference<struct<P>>): uint! { return p.get() }\n",
            "entry init {\n",
            "    const p = P(1, 2)\n",
            "    p.bump()\n",
            "    APICA::LognInfo(p.read(), p.x, p.secret(), p.nothing, p.missing())\n",
            "    P(1, 2).bump()\n",
            "    var q = P(1, 2)\n",
            "    q.id = 4\n",
            "    take(q)\n",
            "    APICA::LognInfo(take(&q), P(1, 2, 3), this, P(1, 2).get())\n",
            "    const r = P(1, 2)\n",
            "    r.x = 1\n",
            "}\n",
        );
        let root = temp_project("structure_rules", &[("src/main.apc", &format!("{MAIN_HEAD}{code}"))]);
        let errors = errors(&load(&root));
        let expected = [
            "Every attribute and method of a structure must be declared `public` or `private`",
            "`P` already has a constructor taking 1 parameter(s)",
            "Structure `NoConstructor` must declare at least one constructor",
            "This constructor of `P` must assign `this.id`: the attribute is not nullable and has no default value",
            "The constant attribute `id` can only be assigned once",
            "A constructor cannot use `return`: it always returns the instance it builds",
            "Undefined identifier `x`: an attribute is accessed with `this.x`",
            "Cannot modify the constant attribute `id`: it is only assigned by a constructor",
            "Attribute `x` of `P` is private",
            "Method `secret` of `P` is private",
            "`P` has no attribute `nothing`",
            "`P` has no method `missing`",
            "Argument for `p` in `take` expects <reference<struct<P>>>, got <struct<P>!>",
            "`P` has no constructor taking 3 argument(s) (constructors take 1, 2)",
            "`this` only exists in the constructors and methods of a structure",
            "Attribute `x` of `P` is private",
            "Cannot modify an attribute of the constant `r`",
            "`P.bump` modifies its instance and cannot be called on the constant `p`",
            "`P.bump` modifies its instance and cannot be called on a temporary value",
        ];
        for message in expected {
            assert!(errors.iter().any(|e| e == message), "missing `{message}` in {errors:#?}");
        }
        // Reading methods are fine on constants and temporaries.
        assert!(!errors.iter().any(|e| e.contains("`P.read`") || e.contains("`P.get`")), "{errors:#?}");
        let _ = std::fs::remove_dir_all(root);
    }
}
