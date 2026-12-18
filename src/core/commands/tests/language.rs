//! Statements and declarations.

use crate::core::analyzer::Analyzer;
use crate::core::syntax::parser::Parser;
use crate::utils::context::Context;
use crate::utils::diagnostic::Severity;
use super::{analyzer_errors, analyzer_warnings, assert_diagnostics, compile, diagnostics};

#[test]
fn enumerations_are_type_checked() {
    let decls = "enum Color { Blue, Red = 0x23, Green }\nenum Other { A }\n";
    let ok = |body: &str| {
        let errors = analyzer_errors(&format!("{decls}entry init {{\n{body}\n}}"));
        assert!(errors.is_empty(), "{body}: {errors:?}");
    };
    ok("const c: enum<Color> = Color.Red\nAPICA::LognInfo(c)");
    ok("const c2 = 0x24 as enum<Color>\nconst u: uint! = c2\nAPICA::LognInfo(u)");
    ok("const k: enum<APICA::Key>! = APICA::Key.Space\nAPICA::LognInfo(APICA::IsKeyPressed(k))");
    ok("var raw: uint! = 1\nraw = 2\nAPICA::LognInfo(raw as enum<Color>)");
    ok("APICA::SetSystemHourFormat(APICA::HourFormat.H12)");
    ok("const f: enum<APICA::HourFormat>! = APICA::GetSystemHourFormat()\nAPICA::SetSystemHourFormat(f)");
    ok("const h: uint! = APICA::GetSystemHourFormat()\nAPICA::LognInfo(h)");
    ok("const v: string = APICA::GetAppVersion(\"Game\")\nAPICA::LognInfo(v)");

    let err = |body: &str, expected: &str| {
        let errors = analyzer_errors(&format!("{decls}entry init {{\n{body}\n}}"));
        assert!(errors.iter().any(|e| e.contains(expected)), "{body}: {errors:?}");
    };
    err("const c: enum<Color> = 3\nAPICA::LognInfo(c)", "Cannot assign expression of type <uint!> to <enum<Color>>");
    err("const c: enum<Color> = Other.A\nAPICA::LognInfo(c)", "Cannot assign expression of type <enum<Other>!>");
    err("APICA::LognInfo(APICA::IsKeyPressed(3))", "expects <enum<APICA::Key>!>, got <uint!>");
    err("APICA::LognInfo(5 as enum<Color>)", "No member of <enum<Color>> has the value `5`");
    err("APICA::LognInfo(Color.Purple)", "Enumeration `Color` has no member `Purple`");
    err("APICA::LognInfo(\"a\" as enum<Color>)", "only integers convert to an enumeration");
    err("const l: list<uint!>! = [1]\nAPICA::LognInfo(l as list<enum<Color>!>)", "only a direct `as enum<…>`");
    err("const c: enum<Unknown> = null\nAPICA::LognInfo(c)", "Invalid or unknown type <enum<Unknown>>");
    err("APICA::LognInfo(APICA::Key)", "Enumeration `APICA::Key` is not a value");
    err("APICA::SetSystemHourFormat(12)", "expects <enum<APICA::HourFormat>!>, got <uint!>");
    err("APICA::SetSystemHourFormat(APICA::Key.A)", "expects <enum<APICA::HourFormat>!>");
    err("APICA::LognInfo(APICA::HourFormat.H6)", "has no member `H6`");
    err("APICA::LognInfo(APICA::HourFormat)", "such as `APICA::HourFormat.H12`");

    let declaration_errors = |decl: &str, expected: &str| {
        let errors = analyzer_errors(&format!("{decl}\nentry init {{}}"));
        assert!(errors.iter().any(|e| e.contains(expected)), "{decl}: {errors:?}");
    };
    declaration_errors("enum E { A, A }", "Member `A` is already declared in `E`");
    declaration_errors("enum E { A }\nenum E { B }", "Enumeration `E` is already declared");
    declaration_errors("enum E { A = \"x\" }", "must be a constant unsigned integer");
    declaration_errors("enum E { A = -1 }", "must be a constant unsigned integer");
    declaration_errors("enum list { A }", "builtin type name");
}

#[test]
fn switch_is_checked() {
    let decls = "enum Color { Blue, Red }\nenum Other { A }\n";
    let errors = |body: &str| analyzer_errors(&format!("{decls}entry init {{\n{body}\n}}"));
    let ok = |body: &str| assert_eq!(errors(body), Vec::<String>::new(), "{body}");
    ok("switch (APICA::RandomInt(0, 3)) {\n  case 0: APICA::LognInfo(0)\n  case 1, 2:\n    const a = 1\n    APICA::LognInfo(a)\n  default:\n    const a = 2\n    APICA::LognInfo(a)\n}");
    ok("const c: enum<Color>! = Color.Red\nswitch (c) { case Color.Blue: APICA::LognInfo(1); case Color.Red: APICA::LognInfo(2) }");
    ok("const t: string = APICA::GetAppVersion(\"A\")\nswitch (t)\n{\n  case null: {}\n  case \"1\",\n    \"2\": { APICA::LognInfo(t) }\n}");
    ok("for (var i: int! = 0; i < 3; i++) { switch (i) { case 1: continue; case 2: break; default: APICA::LognInfo(i) } }");
    ok("const x = APICA::RandomInt(0, 3)\nswitch (true) { case x > 2: APICA::LognInfo(x) }");
    ok("switch (1) { default: }");

    let err = |body: &str, expected: &str| {
        let errors = errors(body);
        assert!(errors.iter().any(|e| e.contains(expected)), "{body}: {errors:?}");
    };
    err("switch (1) { case \"a\": }", "Case value of type <string!> cannot match a `switch` on <uint!>");
    err("switch (Color.Red) { case 1: }", "cannot match a `switch` on <enum<Color>!>");
    err("switch (Color.Red) { case Other.A: }", "cannot match a `switch` on <enum<Color>!>");
    err("switch (1) { case null: }", "cannot match a `switch`");
    err("switch (1) { case 1: case 2, 1: }", "Duplicate case value `1`");
    err("switch (Color.Red) { case Color.Red: case Color.Red: }", "Duplicate case value");
    err("switch (1) { default: default: }", "`switch` already has a `default`");
    err("switch (APICA::LognInfo(1)) { default: }", "The expression of `switch` has no value");
    err("switch (1) { }", "`switch` has no `case` nor `default`");
    err("switch (1) { APICA::LognInfo(1) }", "Expected `case` or `default`");
    err("switch (1) { case: }", "Expected a value after `case`");
    err("switch (1) { case 1 }", "Expected ':'");
    err("switch (1) { case 1: break }", "can only be used in a loop");
    err("case 1: APICA::LognInfo(1)", "can only be used directly in a `switch`");
    err("switch (1) { case 1: const a = 1; case 2: APICA::LognInfo(a) }", "Undefined identifier `a`");
}

#[test]
fn static_members_are_checked() {
    let check = |members: &str, body: &str, expected: &[&str]| {
        assert_diagnostics(
            &format!(
                "struct S {{\n{members}\npublic static const MAX: int! = 3\npublic static var _count: int! = 0\nprivate static func secret(): int! {{ return 1 }}\npublic static func twice(x: int!): int! {{ return x * S.secret() }}\npublic var life: int! = S.MAX\npublic constructor() {{}}\npublic func go() {{ this.life++ }}\n}}\nfunc _f(s: struct<S>!) {{\n{body}\n}}"
            ),
            expected,
        );
    };
    check("", "S._count++; S._count = S.MAX + S.twice(2); const f = S.twice; APICA::LognInfo(f(1), &S._count)", &[]);
    check("public static func make(): struct<S>! { return S() }", "S.make().go()", &["E: modifies its instance"]);
    check("", "S.MAX = 4", &["E: Cannot assign to constant `S.MAX`"]);
    check("", "S.twice = 4", &["E: `S.twice` is a function"]);
    check("", "S.twice(\"a\")", &["E: Argument for `x` in `S.twice` expects <int!>"]);
    check("", "APICA::LognInfo(S.secret())", &["E: The static method `secret` of `S` is private"]);
    check("", "APICA::LognInfo(S.MIX)", &["E: `S` has no static member `MIX`, did you mean `MAX`?"]);
    check("", "APICA::LognInfo(S.life)", &["E: `life` belongs to the instances of `S`"]);
    check("", "S.go()", &["E: `go` belongs to the instances of `S`"]);
    check("", "APICA::LognInfo(S?.MAX)", &["E: write `S.MAX`"]);
    check("", "APICA::LognInfo(s.MAX)", &["E: `MAX` is static: write `S.MAX`"]);
    check("", "s.twice(1)", &["E: `twice` is static: call it with `S.twice(…)`"]);
    check("public static func bad(): int! { return this.life }", "", &["E: `this` does not exist here", "E: Unknown member property `life`"]);
    check("public static func _count() {}", "", &["E: `S` already has a member named `_count`"]);
    check("public static var life: int! = 0", "", &["E: `S` already has a member named `life`"]);
    check("public static constructor(_x: int!) {}", "", &["E: it cannot be `static`"]);
    check("static const X: int! = 0", "", &["E: must be declared `public` or `private`"]);
    check("public static var total: int! = 0", "APICA::LognInfo(S.total)", &["W: Static attribute `S.total` is never mutated"]);
    check("", "while (S._count < 3) { APICA::LognInfo(1) }", &["W: nothing in it changes `S._count`"]);
    let members = "struct S { private static const A: int! = 0; private static func b() {}; private static const _C: int! = 0; public static const D: int! = 0; public constructor() {} }";
    let unused: Vec<_> = analyzer_warnings(members);
    assert_eq!(unused, ["Unused private static attribute `A` of `S`", "Unused private static method `b` of `S`"]);
}

#[test]
fn do_while_is_checked() {
    let check = |body: &str, expected: &[&str]| {
        assert_diagnostics(&format!("func _f(x: int!): int! {{\n{body}\n}}"), expected);
    };
    check("do { x++ } while (x < 3)\nreturn x", &[]);
    // The body always runs.
    check("do { return x } while (x++ < 3)", &["W: never"]);
    check("do { x++ } while (false)\nreturn x", &["W: runs only once"]);
    check("do { x++ }\nreturn x", &["E: Expected 'while' after the body of 'do'", "E: Statements must be separated"]);
    check("do { APICA::QuitApp() } while (x < 3)\nreturn x", &["W: nothing in it changes `x`"]);
    assert!(!diagnostics("func _f(): int! { do { APICA::QuitApp() } while (APICA::RandomInt(0, 3) < 1) }").is_empty());
}

#[test]
fn unknown_names_are_suggested() {
    let check = |code: &str, hint: &str| {
        let found = diagnostics(code);
        assert!(found.iter().any(|message| message.ends_with(hint)), "{code}\n{found:#?}");
    };
    check("func _f() { APICA::LognInfo(APICA::IsKeyPresed(APICA::Key.A)) }", ", did you mean `IsKeyPressed`?");
    check("func _f() { APICA::LognInfo(APICA::IsKeyPressed(APICA::Key.Spcae)) }", ", did you mean `Space`?");
    check("func _f() { IsKeyPressed(APICA::Key.A) }", ", did you mean `APICA::IsKeyPressed`?");
    check("func _f(count: int!) { APICA::LognInfo(coutn) }", ", did you mean `count`?");
    check("func compute() {}\nfunc _f() { compte() }", ", did you mean `compute`?");
    check("func _f(_x: strng) {}", ", did you mean `string`?");
    check("struct Enemy { public constructor() {} }\nfunc _f(_x: struct<Enmy>) {}", ", did you mean `Enemy`?");
    check("struct Enemy { public var life: int! = 0; public constructor() {} }\nfunc _f(x: struct<Enemy>!) { x.lif = 2 }", ", did you mean `life`?");
    // Nothing looks like it.
    assert!(diagnostics("func _f() { zzzzzz() }").iter().all(|message| !message.contains("did you mean")));
}

#[test]
fn a_repeated_key_is_reported() {
    let check = |dict: &str, expected: &[&str]| {
        assert_diagnostics(&format!("func f(): uint! {{ return 1 }}\nfunc _f() {{ const _d = {dict}; f() }}"), expected);
    };
    check("[\"a\": 1, \"b\": 2]", &[]);
    check("[\"a\": 1, \"a\": 2]", &["W: The key `a` is repeated: this value is replaced by a later one and is not compiled"]);
    check("[1: 1, 2: 1, 1: f(), 1: 2]", &["W: later one and is not compiled", "W: is replaced by a later one"]);

    let emit = |dict: &str| {
        compile(&format!(
            "specs {{ id: \"a\", title: \"a\", version: \"1\" }}\nentry init {{\nAPICA::LognInfo({dict})\n}}\nentry update {{}}\nentry quit {{}}\n"
        ))
    };
    assert_eq!(emit("[\"a\": 1, \"b\": 3, \"a\": 2]"), emit("[\"b\": 3, \"a\": 2]"));
}

#[test]
fn a_switch_on_an_enumeration_handles_every_member() {
    let check = |body: &str, expected: &[&str]| {
        assert_diagnostics(
            &format!("enum Color {{ Red, Green, Blue }}\nfunc _f(c: enum<Color>!, n: enum<Color>): int! {{ {body} }}"),
            expected,
        );
    };
    check("switch (c) { case Color.Red: return 1; case Color.Green, Color.Blue: return 2 }", &[]);
    check("switch (c) { case Color.Red: return 1; default: return 2 }", &[]);
    check("switch (n) { case Color.Red, null: return 1; case Color.Green, Color.Blue: return 2 }", &[]);
    check("switch (c) { case Color.Red: return 1 }", &["E: This `switch` on <enum<Color>!> has no `default`: `Green` and `Blue` are not handled"]);
    check("switch (n) { case Color.Red, Color.Green, Color.Blue: return 1 }", &["E: `null` is not handled"]);
    assert_diagnostics(
        "func _f(k: enum<APICA::Key>!) { switch (k) { case APICA::Key.A: return } }",
        &["E: `B`, `C`, `D`, `E`, `F` and 57 others are not handled"],
    );
    assert_diagnostics(
        "enum Kind { A, B }\nstruct _S { public var hp: int!\npublic constructor(k: enum<Kind>!) { switch (k) { case Kind.A: this.hp = 1; case Kind.B: this.hp = 2 } } }",
        &[],
    );

    // The last case needs no comparison.
    let emit = |last: &str| {
        compile(&format!(
            "specs {{ id: \"a\", title: \"a\", version: \"1\" }}\nenum Kind {{ A, B }}\nvar kind: enum<Kind>! = Kind.A\nentry init {{\nkind = Kind.B\nswitch (kind) {{ case Kind.A: APICA::LognInfo(1); {last}: APICA::LognInfo(2) }}\n}}\nentry update {{}}\nentry quit {{}}\n"
        ))
    };
    assert_eq!(emit("case Kind.B"), emit("default"));
}

#[test]
fn foreach_is_checked() {
    let errors = |body: &str| analyzer_errors(&format!("entry init {{\n{body}\n}}"));
    let ok = |body: &str| assert_eq!(errors(body), Vec::<String>::new(), "{body}");
    ok("foreach (const x in [1, 2]) { const y: uint! = x\n APICA::LognInfo(y) }");
    ok("foreach (const i, x in [1.5]) { const a: uint! = i\n const b: float! = x\n APICA::LognInfo(a, b) }");
    ok("const d = [\"a\": 1]\nforeach (const k in d) { const a: string! = k\n APICA::LognInfo(a) }");
    ok("const d = [\"a\": 1]\nforeach (const k, v in d) { const a: string! = k\n const b: uint! = v\n APICA::LognInfo(a, b) }");
    ok("foreach (const c in \"été\") { const a: char! = c\n APICA::LognInfo(a) }");
    ok("const x: any = [1]\nforeach (const v in x) { APICA::LognInfo(v as uint) }");
    ok("foreach (const row in [[1], [2]]) foreach (const x in row) { if (x == 1) continue; break }");
    ok("const x = [1]\nforeach (const x in x) APICA::LognInfo(x)");
    ok("foreach (const i, x in [1]) {}");
    ok("foreach (const w in \"a b\".split(\" \")) { APICA::LognInfo(w.length) }");

    let err = |body: &str, expected: &str| {
        let errors = errors(body);
        assert!(errors.iter().any(|e| e.contains(expected)), "{body}: {errors:?}");
    };
    // Over a reference, the items are references.
    ok("var l = [1, 2]\nforeach (const x in &l) { *x += 1\n const r: reference<uint!>! = x\n APICA::LognInfo(*r) }");
    ok("var d = [\"a\": 1.5]\nforeach (const k, v in &d) { const key: string! = k\n *v = 2.0\n APICA::LognInfo(key) }");
    ok("var grid = [[1], [2]]\nforeach (const row in &grid) { row.push(3)\n foreach (const c in row) (*c)++ }");
    err("const l = [1]\nforeach (const x in &l) {}", "Cannot iterate over a reference to the constant `l`");
    err("var s = \"a\"\nforeach (const c in &s) {}", "its characters cannot be referenced");
    err("var d = [\"a\": 1]\nforeach (const k in &d) {}", "its keys cannot be referenced");
    err("var n = 1\nforeach (const k in &n) {}", "Cannot iterate over <reference<uint!>!>");
    err("foreach (const x in &[1, 2]) {}", "Only a variable, an attribute, an element of a list or a value of a dict can be referenced");
    err("foreach (const x in null) {}", "Cannot iterate over <null>");
    err("foreach (const x in 12) {}", "Cannot iterate over <uint!>: expected a list, a dict, a set or a string");
    err("foreach (const x in APICA::LognInfo(1)) {}", "The collection of `foreach` has no value");
    err("foreach (const x in [1]) { x = 2 }", "const");
    err("foreach (x in [1]) {}", "Expected 'const'");
    err("foreach (var x in [1]) {}", "Expected 'const'");
    err("foreach (const x, x in [1]) {}", "already declared");
    err("foreach (const x in [1]) {}\nAPICA::LognInfo(x)", "Undefined identifier `x`");
    err("foreach (const c in \"a\") { const s: list<int>! = c\n APICA::LognInfo(s) }", "Cannot assign expression");
}

#[test]
fn ranges_are_checked() {
    let errors = |body: &str| analyzer_errors(&format!("entry init {{\n{body}\n}}"));
    let ok = |body: &str| assert_eq!(errors(body), Vec::<String>::new(), "{body}");
    ok("foreach (const i in 0..3) { const a: uint! = i\n APICA::LognInfo(a) }");
    ok("foreach (const i in -1..3) { const a: int! = i\n APICA::LognInfo(a) }");
    ok("const n: int! = 3\nforeach (const i in 0..n) { const a: list<int!>! = [i]\n APICA::LognInfo(a) }");
    ok("const l = [1]\nforeach (const i in 0..l.length) { if (i == 1) continue; break }");
    let err = |body: &str, expected: &str| {
        let errors = errors(body);
        assert!(errors.iter().any(|e| e.contains(expected)), "{body}: {errors:?}");
    };
    err("foreach (const i in 0..2.5) {}", "The bounds of a range must be <int!> or <uint!>, got <float!>");
    err("foreach (const i in [1]..2) {}", "The bounds of a range must be");
    err("var n: int = ?(APICA::RandomInt(0, 1) > 0) : 3 : null\nforeach (const i in 0..n) {}", "The bounds of a range must be <int!> or <uint!>, got <int>");
    err("foreach (const i, x in 0..2) {}", "`foreach` over a range takes a single variable");
    err("foreach (const i in 0..2) { i = 3 }", "const");
    err("const r = 0..2", "");
}

#[test]
fn switch_assigns_attributes_when_every_branch_does() {
    let program = |branches: &str| {
        analyzer_errors(&format!(
            "struct P {{\n  public var x: int!\n  constructor(a: int!) {{ switch (a) {{ {branches} }} }}\n}}\nentry init {{ const p = P(1)\nAPICA::LognInfo(p.x) }}"
        ))
    };
    assert_eq!(program("case 1: this.x = 1; default: this.x = 2"), Vec::<String>::new());
    assert!(!program("case 1: this.x = 1").is_empty());
    assert!(!program("case 1: this.x = 1; default:").is_empty());
}

#[test]
fn enumeration_members_have_distinct_values() {
    let errors = analyzer_errors("enum A { X, Y, Z = 1 }\nenum B { P = 3, Q = 2, R }\nentry init {}");
    assert!(errors.iter().any(|e| e.contains("`A.Z` has the value 1, like `A.Y`")), "{errors:?}");
    assert!(errors.iter().any(|e| e.contains("`B.R` has the value 3, like `B.P`")), "{errors:?}");
}

#[test]
fn jumps_cannot_leave_a_finally_block() {
    let errors = |body: &str| analyzer_errors(&format!("entry init {{ while (true) {{ try {{ APICA::LognInfo(1) }} catch (e: error) {{ throw e }} finally {{ {body} }} }} }}"));
    assert!(errors("break").iter().any(|e| e.contains("`break` cannot leave a `finally` block")));
    assert!(errors("if (true) { continue }").iter().any(|e| e.contains("`continue` cannot leave a `finally` block")));
    assert!(!errors("while (true) { break }").iter().any(|e| e.contains("cannot leave")));
    assert!(!errors("foreach (const i in 0..3) { if (i == 1) continue }").iter().any(|e| e.contains("cannot leave")));
}

#[test]
fn duplicates_point_to_the_first_declaration() {
    let mut context = Context::init("enum E { A }\nenum E { B }".to_string());
    let mut root = Parser::init(&mut context).parse();
    let mut analyzer = Analyzer::init(&mut context);
    analyzer.require_program_structure = false;
    analyzer.analyze_root(&mut root).unwrap();
    let duplicate = context.diagnostic_bag.diagnostics.iter().find(|d| d.message.contains("already declared")).unwrap();
    assert_eq!(duplicate.related.len(), 1);
    assert!(duplicate.related[0].0.start < duplicate.position.unwrap().start);
    assert!(duplicate.related[0].1.contains("first declared here"));
}

#[test]
fn conditions_and_annotations_are_checked() {
    assert_diagnostics("#if debug\nconst _A = 1\n#else\nconst _A = 2\n#end", &[]);
    assert_diagnostics("#if fast\n#end", &["E: Unknown condition `fast`"]);
    assert_diagnostics("#if debug\nconst _A = 1", &["E: This `#if` has no `#end`"]);
    assert_diagnostics("#end", &["E: This `#end` has no `#if`"]);
    assert_diagnostics("#else", &["E: This `#else` has no `#if`"]);
    assert_diagnostics("#if debug\n#else\n#else\n#end", &["E: already has an `#else`"]);
    assert_diagnostics("#inline\nfunc _f() {}", &["E: Unknown macro `#inline`"]);
    assert_diagnostics("#allow(everything)\nfunc _f() {}", &["E: Unknown warning category `everything`"]);
    assert_diagnostics("func _f() {\n#deprecated\nconst _x = 1\n}", &["E: `#deprecated` must be placed before"]);
    // `@` is not a token anymore.
    assert!(!diagnostics("const _A = @1").is_empty());

    let deprecated = "#deprecated(\"use `g`\")\nfunc f(): int! { return 1 }\nfunc _g(): int! { return f() }";
    assert_diagnostics(deprecated, &["W: `f` is deprecated: use `g`"]);
    assert_diagnostics(&deprecated.replace("func _g", "#allow(deprecated)\nfunc _g"), &[]);
    assert_diagnostics("#deprecated\nstruct S { public constructor() {} }\nconst _S = S()", &["W: `S` is deprecated"]);
    assert_diagnostics("#allow(naming)\nconst lower = 1\nconst _B = lower", &[]);
    assert_diagnostics("const lower = 1\nconst _B = lower", &["W: `lower`"]);

    assert_diagnostics("#todo(\"name it\")\nfunc _f() {\n#todo\n}", &["W: Something is still to do: name it", "W: Something is still to do"]);
    assert_diagnostics("#allow(all)\nfunc _f() { #todo }", &["W: Something is still to do"]);
    assert_diagnostics("#todo(3)", &["E: `#todo(…)` takes a text", "W: Something is still to do"]);
    let mut context = Context::init("#todo(\"later\")\nconst _A = 1".to_string());
    context.release = true;
    let _ = Parser::init(&mut context).parse();
    let errors: Vec<_> = context.diagnostic_bag.diagnostics.iter().filter(|d| d.severity == Severity::Error).collect();
    assert!(errors.len() == 1 && errors[0].message.contains("a `--release` build refuses it: later"));
}

#[test]
fn defer_repeat_and_case_ranges_are_checked() {
    let in_function = |body: &str, expected: &[&str]| {
        assert_diagnostics(&format!("func _f(x: int!): int! {{\n{body}\n}}"), expected);
    };
    in_function("defer APICA::LognInfo(x)\nreturn x", &[]);
    in_function("defer { return 1 }\nreturn x", &["E: `return` cannot leave a deferred statement"]);
    in_function("if (x > 0) defer APICA::LognInfo(x)\nreturn x", &["E: `defer` must be placed directly in a block"]);
    in_function("var n = 0\nrepeat (x) n++\nreturn n", &[]);
    in_function("var n = 0\nrepeat (0) n++\nreturn n", &["W: This `repeat` runs 0 times"]);
    in_function("switch (x) { case 0..10: return 1 }\nreturn 0", &[]);
    in_function("switch (x) { case 5..5: return 1 }\nreturn 0", &["W: This range is always empty"]);
    in_function("switch (\"a\") { case \"a\"..\"b\": return 1 }\nreturn 0", &["E: A range in a `case` needs a `switch` on numbers or characters"]);
}

#[test]
fn conditional_members_and_spreads_are_checked() {
    let code = |body: &str| {
        format!("struct S {{ public var life: int! = 1\npublic constructor() {{}}\npublic func hit() {{ this.life-- }} }}\nfunc _f(s: struct<S>) {{\n{body}\n}}")
    };
    assert_diagnostics(&code("s?.hit()\nconst _l: int = s?.life"), &[]);
    assert_diagnostics(&code("s?.life = 2"), &["E: `?.` cannot be assigned"]);
    assert_diagnostics(&code("s?.life++"), &["E: `?.` cannot be changed"]);

    assert_diagnostics("const _A = [1, 2]\nconst _B: list<uint!>! = [..._A, 3]", &[]);
    assert_diagnostics("const _B = [...3]", &["E: `...` spreads a list, not a value of type"]);
}

#[test]
fn spread_arguments_are_checked() {
    let code = |body: &str| format!("func add(a: int!, b: int!): int! {{ return a + b }}\nfunc sum(rest<int!>): int! {{ return rest.length() }}\nfunc _f(l: list<int!>!, s: list<string!>!, n: list<int!>) {{\n{body}\n}}");
    assert_diagnostics(&code("APICA::LogInfo(add(...l), add(1, ...l), sum(1, ...l, ...l), APICA::JoinPath(...s))"), &[]);
    assert_diagnostics(&code("APICA::LogInfo(add(...s))"), &["E: `...` gives elements of type <string!> where `a`"]);
    assert_diagnostics(&code("APICA::LogInfo(add(...l, 2))"), &["E: `...` gives the last arguments", "E: Missing required argument"]);
    assert_diagnostics(&code("APICA::LogInfo(add(...n))"), &["E: `...` needs a list that cannot be null"]);
    assert_diagnostics(&code("APICA::LogInfo(APICA::Max(...l))"), &["E: `...` cannot give the arguments of `APICA::Max`"]);
    assert_diagnostics(&code("l.push(...l)"), &["E: `...` cannot give the arguments of `push`", "E: Argument 1 of `push`"]);
}
