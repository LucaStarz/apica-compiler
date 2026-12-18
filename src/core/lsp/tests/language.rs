//! What the editor shows of each part of the language.

use crate::core::lsp::navigation::{compute_document_symbols, compute_references};
use crate::core::lsp::providers::compute_signature_help;
use super::super::{LspServer, position};

#[test]
fn lsp_enumerations() {
    let mut server = LspServer::new();
    let code = "enum Color { Blue, Red = 3 }\nentry init {\n    const c = Color.\n    APICA::Key.\n}\n";
    server.analyze_document("file:///n.apc", code.to_string());
    let at = |line: u32, character: u32| {
        format!(
            r#"{{"textDocument":{{"uri":"file:///n.apc"}},"position":{{"line":{line},"character":{character}}}}}"#
        )
    };
    let members = server.handle_completion(&at(2, 20));
    assert!(members.contains(r#""label":"Red""#) && !members.contains(r#""label":"length""#), "{members}");
    let keys = server.handle_completion(&at(3, 15));
    assert!(keys.contains(r#""label":"Space""#), "{keys}");

    let hover = server.handle_hover(&at(0, 6)).unwrap();
    assert!(hover.contains("Red = 3"), "{hover}");
    let symbols = compute_document_symbols(&server.documents, &at(0, 0)).unwrap();
    assert!(symbols.contains(r#""name":"Color""#), "{symbols}");

    let code = "entry init {\n    APICA::HourFormat.\n    APICA::SetSystemHourFormat()\n}\n";
    server.analyze_document("file:///n.apc", code.to_string());
    let formats = server.handle_completion(&at(1, 22));
    assert!(formats.contains(r#""label":"H12""#) && formats.contains(r#""label":"H24""#), "{formats}");
    let hover = server.handle_hover(&at(1, 12)).unwrap();
    assert!(hover.contains("H24 = 24"), "{hover}");
    let sig = compute_signature_help(&server.documents, &at(2, 31)).unwrap();
    assert!(sig.contains("hour_format: enum<APICA::HourFormat>!"), "{sig}");

    // Numeric builtins take and return a `number`; constants show their value.
    let code = "entry init {\n    APICA::Clamp()\n    APICA::LognInfo(APICA::PI)\n}\n";
    server.analyze_document("file:///n.apc", code.to_string());
    let sig = compute_signature_help(&server.documents, &at(1, 17)).unwrap();
    assert!(sig.contains("APICA::Clamp(value: number!, min: number!, max: number!): number!"), "{sig}");
    let hover = server.handle_hover(&at(2, 28)).unwrap();
    assert!(hover.contains("const APICA::PI: float! = 3.14159"), "{hover}");
}

#[test]
fn lsp_structures() {
    let mut server = LspServer::new();
    let code = "struct Point {\n    public var x: int! = 0\n    private var y: int! = 0\n    constructor() {}\n    public func sum(): int! { return this.x + this. }\n}\nentry init {\n    const p = Point()\n    APICA::LognInfo(p.)\n}\n";
    server.analyze_document("file:///s.apc", code.to_string());
    let at = |line: u32, character: u32| {
        format!(
            r#"{{"textDocument":{{"uri":"file:///s.apc"}},"position":{{"line":{line},"character":{character}}}}}"#
        )
    };
    let outside = server.handle_completion(&at(8, 22));
    assert!(outside.contains(r#""label":"x""#) && outside.contains(r#""label":"sum""#), "{outside}");
    assert!(!outside.contains(r#""label":"y""#), "{outside}");
    let general = server.handle_completion(&at(7, 4));
    assert!(!general.contains("Point@"), "{general}");
    let inside = server.handle_completion(&at(4, 51));
    assert!(inside.contains(r#""label":"y""#), "{inside}");

    let hover = server.handle_hover(&at(0, 8)).unwrap();
    assert!(hover.contains("private var y: int!") && hover.contains("public func sum(): int!"), "{hover}");
    let symbols = compute_document_symbols(&server.documents, &at(0, 0)).unwrap();
    assert!(symbols.contains(r#""name":"Point""#) && symbols.contains(r#""name":"Point.sum""#), "{symbols}");
}

#[test]
fn lsp_static_members() {
    let mut server = LspServer::new();
    let code = "struct Enemy {\n    /// The most life.\n    public static const MAX: int! = 3\n    private static var log: int! = 0\n    public constructor() { Enemy.log++ }\n    public static func spawn(count: int!): int! { return Enemy.log * count }\n}\nentry init {\n    APICA::LognInfo(Enemy.MAX, Enemy.spawn(2))\n}\n";
    server.analyze_document("file:///s.apc", code.to_string());
    let at = |line: u32, character: u32| {
        format!(
            r#"{{"textDocument":{{"uri":"file:///s.apc"}},"position":{{"line":{line},"character":{character}}}}}"#
        )
    };
    let outside = server.handle_completion(&at(8, 26));
    assert!(outside.contains(r#""label":"MAX""#) && outside.contains(r#""label":"spawn""#), "{outside}");
    assert!(outside.contains("The most life.") && !outside.contains(r#""label":"log""#), "{outside}");
    assert!(server.handle_completion(&at(5, 63)).contains(r#""label":"log""#));
    assert!(!server.handle_completion(&at(8, 4)).contains("Enemy@"));

    let hover = server.handle_hover(&at(8, 27)).unwrap();
    assert!(hover.contains("static const Enemy.MAX: int! = 3") && hover.contains("The most life."), "{hover}");
    let hover = server.handle_hover(&at(8, 33)).unwrap();
    assert!(hover.contains("public static const MAX: int!") && hover.contains("public static func spawn(count: int!): int!"), "{hover}");
    let signature = compute_signature_help(&server.documents, &at(8, 43)).unwrap();
    assert!(signature.contains("Enemy.spawn(count: int!): int!"), "{signature}");
    let symbols = compute_document_symbols(&server.documents, &at(0, 0)).unwrap();
    assert!(symbols.contains(r#""name":"MAX""#) && symbols.contains(r#""name":"Enemy.spawn""#), "{symbols}");
    // The declaration and the two uses.
    let references = compute_references(&server.documents, &at(3, 24)).unwrap_or_default();
    assert_eq!(references.matches("\"range\"").count(), 3, "{references}");

    let tokens = decoded_semantic_tokens(&server, "file:///s.apc", code);
    let kind_of = |line: u32, column: u32| tokens.iter().find(|t| t.0 == line && t.1 == column).map(|t| (t.2.as_str(), t.3));
    assert_eq!(kind_of(8, 20), Some(("Enemy", 0)));
    assert_eq!(kind_of(8, 26), Some(("MAX", 6)));
    assert_eq!(kind_of(8, 37), Some(("spawn", 1)));
    assert_eq!(kind_of(2, 4).or(kind_of(2, 11)), None);
}

/// Decodes `textDocument/semanticTokens/full` into `(line, column, text, type, modifiers)`.
fn decoded_semantic_tokens(server: &LspServer, uri: &str, code: &str) -> Vec<(u32, u32, String, u32, u32)> {
    let out = server.handle_semantic_tokens(&format!(r#"{{"textDocument":{{"uri":"{uri}"}}}}"#));
    let inner = out.trim_start_matches(r#"{"data":["#).trim_end_matches("]}");
    let numbers: Vec<u32> = inner.split(',').filter(|n| !n.is_empty()).map(|n| n.parse().unwrap()).collect();
    let lines: Vec<&str> = code.lines().collect();
    let (mut line, mut column) = (0, 0);
    numbers
        .chunks(5)
        .map(|t| {
            if t[0] > 0 {
                line += t[0];
                column = t[1];
            } else {
                column += t[1];
            }
            let text = lines[line as usize].chars().skip(column as usize).take(t[2] as usize).collect();
            (line, column, text, t[3], t[4])
        })
        .collect()
}

#[test]
fn lsp_structures_semantic_tokens() {
    let mut server = LspServer::new();
    let code = "enum Kind { Flat }\nstruct Point {\n    public var x: int! = 0\n    private const k: enum<Kind>\n    constructor() { this.k = Kind.Flat }\n    public func sum(): int! { return this.x }\n}\nentry init {\n    const p: struct<Point>! = Point()\n    APICA::LognInfo(p.x, p.sum())\n}\n";
    server.analyze_document("file:///t.apc", code.to_string());
    let tokens = decoded_semantic_tokens(&server, "file:///t.apc", code);
    let kind_of = |line: u32, column: u32| {
        tokens
            .iter()
            .find(|t| t.0 == line && t.1 == column)
            .map(|t| (t.2.as_str(), t.3, t.4))
            .unwrap_or_else(|| panic!("no token at {line}:{column} in {tokens:?}"))
    };
    // Legend: type 0, function 1, property 6 / readonly 1, declaration 2, defaultLibrary 4.
    // Keywords are left to the grammar, like `var` and `func`.
    for (line, column) in [(0, 0), (1, 0), (2, 4), (3, 4), (4, 4), (4, 20), (5, 4)] {
        assert!(!tokens.iter().any(|t| t.0 == line && t.1 == column), "keyword token at {line}:{column}");
    }
    assert_eq!(kind_of(0, 5), ("Kind", 0, 2));
    assert_eq!(kind_of(0, 12), ("Flat", 6, 3));
    assert_eq!(kind_of(1, 7), ("Point", 0, 2));
    assert_eq!(kind_of(2, 15), ("x", 6, 2));
    assert_eq!(kind_of(3, 18), ("k", 6, 3));
    assert_eq!(kind_of(3, 21), ("enum", 0, 4));
    assert_eq!(kind_of(4, 25), ("k", 6, 1));
    assert_eq!(kind_of(4, 29), ("Kind", 0, 0));
    assert_eq!(kind_of(4, 34), ("Flat", 6, 1));
    assert_eq!(kind_of(5, 16), ("sum", 1, 2));
    assert_eq!(kind_of(8, 13), ("struct", 0, 4));
    assert_eq!(kind_of(8, 20), ("Point", 0, 0));
    assert_eq!(kind_of(8, 30), ("Point", 0, 0));
    assert_eq!(kind_of(9, 22), ("x", 6, 0));
    assert_eq!(kind_of(9, 27), ("sum", 1, 0));
}

#[test]
fn lsp_fades_the_code_that_never_runs() {
    let mut server = LspServer::new();
    let code = "entry init {\n    if (false) {\n        APICA::LognInfo(1)\n    }\n    return\n    APICA::LognInfo(2)\n}\n";
    server.analyze_document("file:///a.apc", code.to_string());
    let published = position::build_diagnostics_json("file:///a.apc", &server.documents["file:///a.apc"]);
    let hint = |start: &str, end: &str| {
        let hint = format!(
            r#"{{"range":{{"start":{start},"end":{end}}},"severity":4,"source":"apic","message":"This code never runs","tags":[1]}}"#
        );
        assert!(published.contains(&hint), "{hint}\n{published}");
    };
    hint(r#"{"line":1,"character":15}"#, r#"{"line":3,"character":5}"#);
    hint(r#"{"line":5,"character":4}"#, r#"{"line":5,"character":22}"#);
}

#[test]
fn lsp_imports_completion_and_diagnostics() {
    let root = crate::core::program::tests::temp_project(
        "lsp",
        &[
            ("src/lib.apc", "export func cos(x: float!): float! { return x }\nexport const PI: float! = 3.0\nfunc hidden() {}\n"),
            ("src/broken.apc", "export const X: int! = \"no\"\n"),
        ],
    );
    let mut server = LspServer::new();
    server.project_root = Some(root.clone());
    let uri = format!("file://{}", root.join("src/main.apc").display());
    let code = "import (\n    \"src/lib.apc\" as MathUtils,\n    \"src/broken.apc\" as Broken,\n)\nentry init {\n    const c = MathUtils::\n}\n";
    server.analyze_document(&uri, code.to_string());
    let at = |line: u32, character: u32| {
        format!(
            r#"{{"textDocument":{{"uri":"{uri}"}},"position":{{"line":{line},"character":{character}}}}}"#
        )
    };
    let items = server.handle_completion(&at(5, 25));
    assert!(items.contains(r#""label":"cos""#) && items.contains(r#""label":"PI""#), "{items}");
    assert!(!items.contains(r#""label":"hidden""#) && !items.contains(r#""label":"LogInfo""#), "{items}");

    let diagnostics: Vec<&str> = server.documents[&uri].diagnostics.iter().map(|d| d.message.as_str()).collect();
    assert!(diagnostics.contains(&"`src/broken.apc` contains errors"), "{diagnostics:?}");
    assert!(!diagnostics.iter().any(|d| d.contains("lib.apc")), "{diagnostics:?}");

    let hover = server.handle_hover(&at(1, 26)).unwrap();
    assert!(hover.contains("import \\\"src/lib.apc\\\" as MathUtils"), "{hover}");
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn lsp_error_constructor_support() {
    let mut server = LspServer::new();
    let code = "entry init {\n    throw error(\"Oops\", \"x\")\n}\n";
    server.analyze_document("file:///e.apc", code.to_string());
    let at = |line: u32, character: u32| {
        format!(
            r#"{{"textDocument":{{"uri":"file:///e.apc"}},"position":{{"line":{line},"character":{character}}}}}"#
        )
    };
    let hover = server.handle_hover(&at(1, 12)).unwrap();
    assert!(hover.contains("func error(name: string!, details: string = null): error!"), "{hover}");

    let sig = compute_signature_help(&server.documents, &at(1, 23)).unwrap();
    assert!(sig.contains("\"activeParameter\":1"), "{sig}");

    let completion = server.handle_completion(&at(1, 4));
    assert!(completion.contains(r#""label":"error""#));
}

#[test]
fn lsp_documentation_comments() {
    let lib = "/// Cosine.\n/// @param x In radians.\nexport func cos(x: float!): float! { return x }\n";
    let root = crate::core::program::tests::temp_project("lsp-doc", &[("src/lib.apc", lib)]);
    let mut server = LspServer::new();
    server.project_root = Some(root.clone());
    let uri = format!("file://{}", root.join("src/main.apc").display());
    let code = "import \"src/lib.apc\" as Lib\n\
            /**\n * @brief Adds numbers.\n * @param a The first.\n * @param[in] \n * \\\n */\n\
            func add(a: int!, b: int! = 2): int! { return a + b }\n\
            struct Point {\n    public var x: int! = 0 ///< Across.\n}\n\
            entry init {\n    const p = Point()\n    const l = Lib::cos(1.0)\n    const s = add(1, 2)\n    p.x\n}\n\
            // an @ordinary comment\n";
    server.analyze_document(&uri, code.to_string());
    let at = |line: u32, character: u32| {
        format!(
            r#"{{"textDocument":{{"uri":"{uri}"}},"position":{{"line":{line},"character":{character}}}}}"#
        )
    };

    let hover = server.handle_hover(&at(14, 15)).unwrap();
    assert!(hover.contains("Adds numbers.") && hover.contains("- `a` — The first."), "{hover}");
    let hover = server.handle_hover(&at(7, 46)).unwrap();
    assert!(hover.contains("(parameter) a") && hover.contains("The first."), "{hover}");
    let hover = server.handle_hover(&at(13, 20)).unwrap();
    assert!(hover.contains("Cosine.") && hover.contains("In radians."), "{hover}");
    let hover = server.handle_hover(&at(9, 15)).unwrap();
    assert!(hover.contains("Across."), "{hover}");

    let signature = compute_signature_help(&server.documents, &at(14, 18)).unwrap();
    assert!(signature.contains(r#""label":[4,11],"documentation":{"kind":"markdown","value":"The first."}"#), "{signature}");
    assert!(signature.contains("Adds numbers.") && !signature.contains("**Parameters**"), "{signature}");

    assert!(server.handle_completion(&at(13, 19)).contains("Cosine."));
    assert!(server.handle_completion(&at(15, 6)).contains("Across."));

    // Inside the comments.
    let commands = server.handle_completion(&at(2, 4));
    assert!(commands.contains(r#""label":"param""#) && !commands.contains(r#""label":"while""#), "{commands}");
    assert!(commands.contains(r#""insertText":"code\n* ${0}\n* @endcode""#), "{commands}");
    let commands = server.handle_completion(&at(5, 4));
    assert!(commands.contains(r#""insertText":"code\n* ${0}\n* \\\\endcode""#), "{commands}");
    let params = server.handle_completion(&at(4, 14));
    assert!(params.contains(r#""label":"a""#) && params.contains(r#""label":"b""#), "{params}");
    assert_eq!(server.handle_completion(&at(17, 7)), "[]", "an ordinary comment");
    assert_eq!(server.handle_completion(&at(2, 12)), "[]", "text");
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn lsp_context_aware_completion() {
    let mut server = LspServer::new();
    let code = "entry init {\n    APICA::\n    const s = \"a\"\n    s.\n}\n";
    server.analyze_document("file:///c.apc", code.to_string());
    let at = |line: u32, character: u32| {
        format!(
            r#"{{"textDocument":{{"uri":"file:///c.apc"}},"position":{{"line":{line},"character":{character}}}}}"#
        )
    };

    let pkg = server.handle_completion(&at(1, 11));
    assert!(pkg.contains(r#""label":"LogInfo""#) && pkg.contains(r#""label":"Key""#));
    assert!(pkg.contains(r#""label":"HourFormat""#));
    assert!(pkg.contains(r#""label":"MouseButton""#) && pkg.contains(r#""label":"RandomInt""#));
    assert!(pkg.contains(r#""label":"PI""#) && pkg.contains(r#""label":"TAU""#));
    assert!(!pkg.contains(r#""label":"while""#));

    let method = server.handle_completion(&at(3, 6));
    assert!(method.contains(r#""label":"length""#));
    assert!(method.contains(r#""label":"split""#) && method.contains("(separator): list!"), "{method}");
    assert!(!method.contains(r#""label":"LogInfo""#));

    // Builtin methods show their parameters.
    let code = "entry init {\n    const s = \"a,b\"\n    s.replace()\n}\n";
    server.analyze_document("file:///c.apc", code.to_string());
    let sig = compute_signature_help(&server.documents, &at(2, 14)).unwrap();
    assert!(sig.contains(".replace(from, to): string!"), "{sig}");
    let hover = server.handle_hover(&at(2, 8)).unwrap();
    assert!(hover.contains("method .replace(from, to): string!"), "{hover}");
}
