use std::path::{Path, PathBuf};
use crate::utils::diagnostic::Severity;
use super::Program;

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
