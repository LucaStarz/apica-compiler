use crate::core::docs::model::{Documentation, check_documentation};
use crate::core::program::Program;
use crate::core::program::tests::temp_project;
use super::render;

const MATHS: &str = "/**\n * @file\n * Maths on <points>.\n */\n\n\
        /// A point.\n///\n/// @see length, Point.x\n\
        export struct Point {\n    public var x: int! = 0 ///< Across.\n    private var y: int! = 0\n\
        \x20   constructor(x: int!, y: int! = 2) { this.x = x; this.y = y }\n\
        \x20   /** The sum. See #x. */\n    public func sum(): int! { return this.x + this.y }\n}\n\
        export enum Kind { Flat, /**< Not deep. */ Deep = 1 << 2 }\n";
const MAIN: &str = "specs { id: \"a\", title: \"My <app>\", version: \"1.2\" }\n\
        import \"src/maths.apc\" as Maths\n\
        /**\n * @brief Moves `p` with length().\n *\n * Uses Maths::Point.sum() and [a site](https://a.org), not [this](javascript:alert).\n *\n\
        \x20* @param[in] p The point.\n * @param wrong Nothing.\n * @return The length.\n * @throws MathError <b>never</b>\n * @deprecated Use `length`.\n\
        \x20* @code\n * const a = length(Maths::Point(1)) // ok\n * @endcode\n */\n\
        func moved(p: struct<Maths::Point>!, factor: float! = 1.5): int! { APICA::LognInfo(factor); return length(p) }\n\
        func length(p: struct<Maths::Point>!): int! { return p.sum() }\n\
        entry init { global var origin = Maths::Point(0)\n const local = 1\n APICA::LognInfo(origin, local, moved(origin)) }\n\
        entry update {}\nentry quit {}\n";

fn documented(name: &str, main: &str) -> (Program, Documentation) {
    let root = temp_project(name, &[("src/main.apc", main), ("src/maths.apc", MATHS)]);
    let path = root.join("src/main.apc");
    let mut program = Program::load(&path, main.to_string(), &root, &|p| std::fs::read_to_string(p).ok());
    let analysis = program.analyze(false).unwrap();
    let errors: Vec<_> = program
        .modules
        .iter()
        .flat_map(|m| &m.context.diagnostic_bag.diagnostics)
        .filter(|d| d.severity == crate::utils::diagnostic::Severity::Error)
        .map(|d| &d.message)
        .collect();
    assert!(errors.is_empty(), "{errors:?}");
    let documentation = Documentation::of_program(&program, &analysis);
    let _ = std::fs::remove_dir_all(root);
    (program, documentation)
}

#[test]
fn declarations_of_a_program() {
    let (_, documentation) = documented("doc-model", MAIN);
    assert_eq!(documentation.title, "My <app>");
    assert_eq!(documentation.files.len(), 2);
    let main = &documentation.files[0];
    assert_eq!(main.path, "src/main.apc");
    let signatures: Vec<&str> = main.items.iter().map(|i| i.signature.as_str()).collect();
    assert_eq!(
        signatures,
        [
            "func moved(p: struct<Maths::Point>!, factor: float! = 1.5): int!",
            "func length(p: struct<Maths::Point>!): int!",
            "entry init",
            "var origin: struct<Point>! = Maths::Point(0)",
            "entry update",
            "entry quit",
        ]
    );
    let maths = &documentation.files[1];
    assert!(maths.doc.is_some());
    let point: Vec<&str> = maths.items[0].members.iter().map(|i| i.signature.as_str()).collect();
    assert_eq!(
        point,
        [
            "public var x: int! = 0",
            "private var y: int! = 0",
            "constructor(x: int!, y: int! = 2)",
            "public func sum(): int!",
        ]
    );
    let kind: Vec<&str> = maths.items[1].members.iter().map(|i| i.signature.as_str()).collect();
    assert_eq!(kind, ["Flat = 0", "Deep = 4"]);
}

#[test]
fn static_members() {
    let main = MAIN.replace("func length(", "struct Enemy {\n/// The most.\npublic static const MAX = 3\npublic var life: int! = 0\npublic constructor() {}\n/// Adds.\nprivate static func _add(x: int!): int! { return x }\n}\nfunc length(");
    let (_, documentation) = documented("doc-static", &main);
    let enemy = documentation.files[0].items.iter().find(|item| item.name == "Enemy").unwrap();
    let signatures: Vec<&str> = enemy.members.iter().map(|m| m.signature.as_str()).collect();
    assert_eq!(
        signatures,
        [
            "public var life: int! = 0",
            "public static const MAX: uint! = 3",
            "constructor()",
            "private static func _add(x: int!): int!",
        ]
    );
    assert!(enemy.members[1].doc.is_some() && enemy.members[3].doc.is_some());
    assert!(!documentation.files[0].items.iter().any(|item| item.name.contains("MAX")));
}

#[test]
fn page() {
    let (_, documentation) = documented("doc-page", MAIN);
    let page = render(&documentation);
    for expected in [
        "<title>My &lt;app&gt; — Documentation</title>",
        "<p>Maths on &lt;points&gt;.</p>",
        "Moves <code>p</code> with <a href=\"#src-main-apc.length\"><code>length()</code></a>.",
        "<a href=\"#src-maths-apc.Point.sum\"><code>Maths::Point.sum()</code></a>",
        "<a href=\"https://a.org\">a site</a>",
        "[this](javascript:alert)",
        "&lt;b&gt;never&lt;/b&gt;",
        "<a class=\"t\" href=\"#src-maths-apc.Point\">Maths::Point</a>",
        "<a class=\"f\" href=\"#src-main-apc.length\">length</a>",
        "<span class=\"c\">// ok</span>",
        "Other parameters",
        "<tr><td><code>p</code> <span class=\"badge\">in</span></td>",
        "See <a href=\"#src-maths-apc.Point.x\"><code>x</code></a>.",
        "<p>Across.</p>",
        "<tr id=\"src-maths-apc.Kind.Flat\"><td><code>Flat</code></td><td><code>0</code></td><td><p>Not deep.</p>",
    ] {
        assert!(page.contains(expected), "{expected}\n{page}");
    }
    // Every link of the page leads somewhere, and no identifier is used twice.
    let ids: Vec<&str> = page.split(" id=\"").skip(1).filter_map(|t| t.split('"').next()).collect();
    for target in page.split("href=\"#").skip(1).filter_map(|t| t.split('"').next()) {
        assert_eq!(ids.iter().filter(|id| **id == target).count(), 1, "{target}");
    }
}

#[test]
fn documentation_that_does_not_match() {
    let (mut program, _) = documented("doc-check", &format!("{MAIN}/** @return x */\nfunc nothing() {{}}\n"));
    let module = program.main_mut();
    module.context.diagnostic_bag.clear();
    check_documentation(module);
    let messages: Vec<&str> =
        module.context.diagnostic_bag.diagnostics.iter().map(|d| d.message.as_str()).collect();
    assert_eq!(
        messages,
        ["`@param wrong` is not a parameter of `moved`", "`@return` documents `nothing`, which returns nothing"]
    );
}
