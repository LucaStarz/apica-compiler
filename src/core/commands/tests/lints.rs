//! Warnings about what is suspicious or useless.

use crate::core::analyzer::Analyzer;
use crate::core::syntax::parser::Parser;
use crate::utils::context::Context;
use crate::utils::diagnostic::Severity;
use super::{analyzer_warnings, assert_diagnostics, compile, diagnostics, warns};

#[test]
fn code_that_never_runs_is_reported() {
    let warnings = |body: &str| -> Vec<String> {
        let code = format!("const OFF = false\nconst TWO = 2\nentry init {{\n{body}\n}}\nconst _UNUSED = OFF || TWO == 2\n");
        let mut context = Context::init(code);
        let mut root = Parser::init(&mut context).parse();
        let mut analyzer = Analyzer::init(&mut context);
        analyzer.require_program_structure = false;
        analyzer.analyze_root(&mut root).unwrap();
        context.diagnostic_bag.diagnostics.iter().map(|d| d.message.clone()).collect()
    };
    let reported = |body: &str, expected: &[&str]| {
        let found = warnings(body);
        assert!(
            found.len() == expected.len() && found.iter().zip(expected).all(|(f, e)| f.contains(e)),
            "{body}: {found:?}"
        );
    };
    let log = "APICA::LognInfo(1)";
    let random = "const r = APICA::RandomInt(0, 9)";

    for condition in ["false", "OFF", "!true", "TWO > 2", "null", "0", "\"\"", "OFF && APICA::FileExists(\"a\")"] {
        reported(&format!("if ({condition}) {log}"), &["always false: the `if` branch"]);
        reported(&format!("while ({condition}) {log}"), &["always false: the loop"]);
        reported(&format!("for (;{condition};) {log}"), &["always false: the loop"]);
    }
    for condition in ["true", "!OFF", "TWO", "!OFF || APICA::FileExists(\"a\")"] {
        reported(&format!("if ({condition}) {log}"), &[]);
        reported(&format!("if ({condition}) {log}\nelse {log}"), &["always true: the `else` branch"]);
        reported(&format!("while ({condition}) {{ {log}; break }}"), &[]);
    }
    reported(&format!("{random}\nif (r > 2) {log}\nwhile (r > 20) {{ {log}; break }}\nif (r > 2 && OFF) {log}"), &[]);

    // The variable of a `for` is known the first time.
    reported(&format!("for (var i = 3; i < 3; i++) {log}"), &["false from the start"]);
    reported(&format!("for (var i: int! = 0; i > TWO && i < 9; i++) {log}"), &["false from the start"]);
    reported(&format!("for (var i = 0; i < 3; i++) {log}"), &[]);
    reported(&format!("{random}\nfor (var i = r; i < 0; i++) {log}\nfor (var i = 3; i < r; i++) {log}"), &[]);

    reported(&format!("foreach (const i in 3..TWO) {log}"), &["This range is always empty"]);
    reported(&format!("foreach (const i in -2..0) {log}"), &[]);
    for empty in ["[]", "[:]", "\"\""] {
        reported(&format!("foreach (const i in {empty}) {log}"), &["This collection is always empty"]);
    }

    reported("APICA::LognInfo(? OFF : 1 : 2)", &["the first value is never used"]);
    reported("APICA::LognInfo(? TWO : 1 : 2)", &["the second value is never used"]);

    reported(&format!("switch (TWO) {{ case 1: {log}; case 2: {log}; default: {log} }}"), &["always `2`: the other branches"]);
    reported(&format!("switch (TWO) {{ case 1: {log}; default: {log} }}"), &["always `2`: only `default` runs"]);
    reported(&format!("switch (TWO) {{ case 1: {log} }}"), &["always `2`: no branch ever runs"]);
    reported(&format!("switch (TWO) {{ case 1, 2: {log} }}"), &[]);
    reported(&format!("{random}\nswitch (true) {{ case r > 2: {log}; default: {log} }}"), &[]);
    reported(
        &format!("{random}\nswitch (true) {{ case OFF: {log}; case r > 2: {log}; case true: {log}; default: {log} }}"),
        &["This `case` never runs", "`default` never runs"],
    );
    reported(&format!("{random}\nswitch (r) {{ case 1: {log}; default: {log} }}"), &[]);
}

#[test]
fn a_function_must_return_on_every_path() {
    let check = |body: &str, expected: &[&str]| {
        assert_diagnostics(&format!("func _f(a: int!): int! {{ {body} }}"), expected);
        assert_diagnostics(&format!("const _f = lambda(a: int!): int! {{ {body} }}"), expected);
    };
    let missing = "E: must return a value of type <int!> but can end without `return`";
    for complete in [
        "return a",
        "if (a > 1) { return 1 } else return 2",
        "if (a > 1) { return 1 }\nreturn 2",
        "while (true) { if (a > 2) return 1\na++ }",
        "for (;true;) { while (a < 3) { a++; break }\n if (a > 5) return 1 }",
        "switch (a) { case 1: return 1\ndefault: throw error(\"A\") }",
        "try { return a } catch (e: error) { throw e }",
        "try { a++ } catch (e: error) { a-- } finally { return a }",
        "{ return a }",
        "if (true) return 1",
    ] {
        check(complete, &[]);
    }
    for incomplete in [
        "a++",
        "if (a > 1) return 1",
        "if (a > 1) { a++ } else return 1",
        "while (a > 1) return 1",
        "while (true) { if (a > 2) break; a++ }",
        "switch (a) { case 1: return 1 }",
        "switch (a) { case 1: return 1\ndefault: a++ }",
        "try { return a } catch (e: error) { a++ }",
        "foreach (const i in 0..a) return 1",
    ] {
        check(incomplete, &[missing]);
    }
    assert_diagnostics("func _f(a: int!): int { if (a > 1) return 1 }\nfunc _g(a: int!) { a++ }", &[]);
    // The body is not complete: the syntax error is enough.
    let broken = diagnostics("func _f(a: int!): int! { + }");
    assert!(!broken.iter().any(|d| d.contains("must return") || d.contains("never runs")), "{broken:?}");
}

#[test]
fn code_after_a_jump_is_reported_and_not_emitted() {
    let dead = "W: This code never runs and is not compiled";
    let log = "APICA::LognInfo(1)";
    let check = |body: &str, expected: &[&str]| {
        assert_diagnostics(&format!("func _f() {{ {body} }}"), expected);
    };
    check(&format!("return; {log}; {log}"), &[dead]);
    check(&format!("throw error(\"A\")\n{log}"), &[dead]);
    check(&format!("while (true) {{ break; {log} }}"), &[dead]);
    check(&format!("while (true) {{ continue; {log} }}"), &[dead]);
    check(&format!("while (true) {{ {log} }}\n{log}"), &[dead]);
    check(&format!("while (true) {{ {log}; break }}\n{log}"), &[]);
    check(&format!("{{ return }}\n{log}"), &[dead]);
    check(&format!("foreach (const i in 0..3) {{ if (i == 1) {{ return }} else continue\n{log} }}\n{log}"), &[dead]);

    let emit = |body: &str| {
        compile(&format!(
            "specs {{ id: \"a\", title: \"a\", version: \"1\" }}\nfunc f() {{\n{body}\n}}\nentry init {{ f() }}\nentry update {{}}\nentry quit {{}}\n"
        ))
    };
    assert_eq!(emit(&format!("{log}; return; {log}; {log}")), emit(&format!("{log}; return")));
    assert_eq!(emit(&format!("while (true) {{ {log}; break; {log} }}")), emit(&format!("while (true) {{ {log}; break }}")));
}

#[test]
fn an_assignment_in_a_condition_is_reported() {
    let found = "W: This condition assigns a value";
    let check = |body: &str, expected: &[&str]| {
        assert_diagnostics(&format!("func next(): int! {{ return 1 }}\nfunc _f(x: int!) {{ {body} }}"), expected);
    };
    check("if (x = 3) next()", &[found]);
    check("while (x = next()) next()", &[found]);
    check("for (;x = next();) next()", &[found]);
    check("if (next() == 1 && !(x = 3)) next()", &[found]);
    check("const _y = ? x = 3 : 1 : 2", &[found]);
    check("if (x == 3) x = 3", &[]);
    check("while ((x = next()) != 2) next()", &[]);
}

#[test]
fn an_expression_whose_value_is_lost_is_reported() {
    let inert = "W: This expression has no effect and is not compiled";
    let unused = "W: The result of this expression is not used";
    let check = |statement: &str, expected: &[&str]| {
        assert_diagnostics(
            &format!("func f(): int! {{ return 1 }}\nfunc _f(x: int!, s: string!, m: int, l: list<int!>!) {{ {statement} }}"),
            expected,
        );
    };
    for statement in ["x == 3", "x", "x + 1", "x < 3", "3", "s.toUpper()", "s.length", "f", "[1, x]", "!x", "APICA::PI", "x == 3 && x > 1", "x / 2"] {
        check(statement, &[inert]);
        check(&format!("if (x > 1) {statement}"), &[inert]);
    }
    // Computing them can throw, or calls a function.
    for statement in ["x / x", "m + 1", "l[0]", "f() + 1", "[f()]", "x as string!", "l.contains(f())"] {
        check(statement, &[unused]);
    }
    for statement in [
        "f()", "x++", "--x", "x = 3", "x += 1", "l[0] = 3", "l.push(1)", "l.pop()", "APICA::LognInfo(1)",
        "x > 1 && f() == 2", "x > 1 && l.isEmpty() || f()", "? x > 1 : f() : 0", "m ?? f()", "l.map(lambda(v: int!): int! { return v })",
    ] {
        let found = diagnostics(&format!("func f(): int! {{ return 1 }}\nfunc _f(x: int!, m: int, l: list<int!>!) {{ {statement} }}"));
        let is_comparison_lost = statement == "x > 1 && f() == 2";
        assert_eq!(found.iter().any(|d| d.contains("not used")), is_comparison_lost, "{statement}: {found:?}");
    }
    // Only the error is reported.
    check("unknown", &["E: Undefined identifier `unknown`"]);

    let emit = |body: &str| {
        compile(&format!(
            "specs {{ id: \"a\", title: \"a\", version: \"1\" }}\nentry init {{\nvar x: int! = APICA::RandomInt(0, 9)\nx++\n{body}\n}}\nentry update {{}}\nentry quit {{}}\n"
        ))
    };
    assert_eq!(emit("x == 3; x + 1; [x, 2]; \"a\".toUpper()"), emit(""));
    assert_ne!(emit("x / x"), emit(""));
}

#[test]
fn an_operation_that_always_fails_is_an_error() {
    let check = |body: &str, expected: &[&str]| {
        assert_diagnostics(
            &format!("const ZERO: int! = 0\nconst LIST = [1, 2]\nconst DICT = [\"a\": 1]\nfunc change(l: reference<list<uint!>!>!) {{ (*l).push(1) }}\nfunc _f(x: int!, s: string!) {{ {body} }}\nconst _USED = ZERO + LIST[0] + DICT[\"a\"]\nfunc _g() {{ var l = [1]; change(&l) }}"),
            expected,
        );
    };
    for body in ["const _y = x / 0", "const _y = x % ZERO", "x /= 0", "x %= ZERO", "const _y = 1.5 * x / 0.0"] {
        check(body, &["E: always fails: division by zero"]);
    }
    check("const _y = x << -1", &["E: the right operand of a shift cannot be negative"]);
    check("x >>= -2", &["E: the right operand of a shift cannot be negative"]);
    check("const _y = x + null", &["E: one of its operands is null"]);
    check("const _y = LIST[2]", &["E: Index 2 is always out of bounds: the collection has 2 elements"]);
    check("const _y = LIST[-3]", &["E: Index -3 is always out of bounds"]);
    check("const _y = [x][1]", &["E: the collection has 1 element"]);
    check("const _y = \"été\"[3]", &["E: the collection has 3 characters"]);
    check("const _y = DICT[\"b\"]", &["E: The key `b` is never in this dict"]);

    check("const _y = x / 2 + x % -1 + LIST[1] + LIST[-2] + DICT[\"a\"] + x << 0", &[]);
    check("const _y = \"été\"[2]", &[]);
    check("var l = [1]\nl.push(2)\nconst _y = l[1]", &[]);
    check("const list = [1, 2, 3]\nconst _y = list[2]", &[]);
    check("const l = [1]\nchange(&l)\nconst _y = l[1]", &["E: Index 1 is always out of bounds", "E: `change` can modify its parameter `l`"]);
    // Code that never runs does not fail.
    check("if (ZERO != 0) x = x / ZERO", &["W: always false"]);
    check("if (ZERO == 0) { x = 1 } else x = 5 / ZERO", &["W: always true"]);
    check("const _y = ZERO != 0 && x / ZERO > 1", &[]);
    check("x = ? ZERO != 0 : x / ZERO : 0", &["W: always false"]);
}

#[test]
fn a_constant_cannot_be_modified_through_a_reference() {
    let check = |body: &str, expected: &[&str]| {
        let decls = "const LIST = [1, 2]\n\
                func read(l: reference<list<uint!>!>!): uint! { return (*l).length }\n\
                func grow(l: reference<list<uint!>!>!) { (*l).push(1) }\n\
                func give(_a: int!, l: reference<list<uint!>!>!) { grow(l) }\n\
                func keep(l: reference<list<uint!>!>!): reference<list<uint!>!>! { return l }\n\
                func each(l: reference<list<uint!>!>!) { foreach (const v in l) *v = 1 }\n\
                func element(v: reference<uint!>!) { (*v)++ }\n\
                struct Box { public var x: int!\npublic constructor() { this.x = 1 }\npublic func set(b: reference<struct<Box>!>!) { b.move() }\nprivate func move() { this.x = 2 } }\n";
        assert_diagnostics(&format!("{decls}func _f() {{ {body} }}"), expected);
    };
    check("read(&LIST)", &[]);
    check("APICA::LognInfo(read(&LIST), *&LIST)", &[]);
    check("var l = [1]\ngrow(&l); give(1, &l); each(&l); element(&l[0])", &[]);
    check("grow(&LIST)", &["E: `grow` can modify its parameter `l`: it cannot be given a reference to the constant `LIST`"]);
    check("give(1, &LIST)", &["E: `give` can modify its parameter `l`"]);
    check("keep(&LIST)", &["E: `keep` can modify its parameter `l`"]);
    check("each(&LIST)", &["E: `each` can modify its parameter `l`"]);
    check("element(&LIST[0])", &["E: `element` can modify its parameter `v`"]);
    check("const b = Box()\nvar c = Box()\nc.set(&b)", &["E: can modify its parameter `b`"]);
    check("const r = &LIST\nAPICA::LognInfo(*r)", &["E: The reference to the constant `LIST` could be used to modify it"]);
    check("const f = grow\nf(&LIST)", &["E: The reference to the constant `LIST` could be used to modify it"]);
}

#[test]
fn an_endless_recursion_is_an_error() {
    let check = |body: &str, is_endless: bool| {
        let code = format!("func next(): int! {{ return 1 }}\nfunc f(a: int!): int! {{ {body} }}\nfunc _g() {{ f(1) }}");
        let expected: &[&str] = if is_endless { &["E: `f` calls itself whatever happens: it never ends"] } else { &[] };
        assert_diagnostics(&code, expected);
    };
    for endless in [
        "return f(a - 1)",
        "if (a > 1) { return f(1) }\nreturn f(2)",
        "const x = f(a)\nreturn x",
        "while (f(a) > 1) { return 1 }\nreturn 2",
        "switch (a) { case 1: return f(1); default: return f(2) }",
        "return a + f(a) * 2",
    ] {
        check(endless, true);
    }
    for finite in [
        "if (a > 1) { return f(a - 1) }\nreturn 2",
        "return ? a > 1 : f(a - 1) : 0",
        "if (a > 1 && f(a - 1) > 2) { return 1 }\nreturn 2",
        "if (a < 0) { throw error(\"A\") }\nreturn f(a - 1)",
        "foreach (const i in 0..a) { f(i) }\nreturn 1",
        "while (a > 1) { a = f(a - 1) }\nreturn 1",
        "try { return f(a) } catch (_e: error) { return 1 }",
        "const g = lambda(x: int!): int! { return f(x) }\nreturn g(a) - 1",
    ] {
        check(finite, false);
    }
}

#[test]
fn unused_parameters_and_private_members_are_reported() {
    let unused = |code: &str| -> Vec<String> {
        let mut context = Context::init(code.to_string());
        let mut root = Parser::init(&mut context).parse();
        let mut analyzer = Analyzer::init(&mut context);
        analyzer.require_program_structure = false;
        analyzer.analyze_root(&mut root).unwrap();
        assert!(context.diagnostic_bag.diagnostics.iter().all(|d| d.severity != Severity::Error), "{code}");
        context.diagnostic_bag.diagnostics.iter().map(|d| d.message.clone()).collect()
    };
    assert_eq!(unused("func _f(a: int!, _b: int!, c: int! = 2): int! { return c }"), ["Unused parameter `a`"]);
    // Something else decides the parameters of a function used as a value.
    assert_eq!(unused("func f(a: int!): int! { return 1 }\nconst _g = f"), Vec::<String>::new());
    // A lambda says with `_` that its signature imposes a parameter it does not need.
    assert_eq!(
        unused("const _g = lambda(a: int!): int! { return 1 }"),
        ["Unused parameter `a` of this lambda: start its name with `_` if the signature requires it"]
    );
    assert_eq!(unused("const _g = lambda(_a: int!): int! { return 1 }"), Vec::<String>::new());
    let structure = |members: &str| {
        unused(&format!("struct S {{\n{members}\npublic constructor(a: int!) {{ this.x = a }}\n}}\nconst _S = S(1)"))
    };
    assert_eq!(
        structure("private var x: int!\nprivate var y: int! = 2\nprivate var _z: int! = 2\nprivate func m() {}\npublic func n() {}"),
        ["Unused private attribute `y` of `S`", "Unused private method `m` of `S`"]
    );
    assert_eq!(
        structure("private var x: int!\nprivate var y: int! = 2\nprivate func m(): int! { return this.y }\npublic func n(): int! { return this.m() }"),
        Vec::<String>::new()
    );
}

#[test]
fn suspicious_comparisons_are_reported() {
    let check = |condition: &str, expected: &[&str]| {
        assert_diagnostics(
            &format!("func f(): int! {{ return 1 }}\nfunc _f(x: int!, u: uint!, n: int, d: float!, s: string!, a: any) {{ const _c = {condition}\nconst _v = f() + x + u + d + (n ?? 0)\nAPICA::LognInfo(s, a) }}"),
            expected,
        );
    };
    let compares = |condition: &str, result: &str| check(condition, &[&format!("W: This comparison is always {result}")]);
    compares("x == x", "true: it compares a value with itself");
    compares("s.length < s.length", "false: it compares a value with itself");
    compares("u >= 0", "true: a `uint` is never negative");
    compares("0 > u", "false: a `uint` is never negative");
    compares("x == null", "false: a value of type <int!> is never null");
    compares("null != s", "true: a value of type <string!> is never null");
    check("x > 1 && x > 1", &["W: Both operands are the same"]);
    check("x > 5 && x < 2", &["W: This condition is always false: its comparisons exclude each other"]);
    check("x == 1 && x == 2", &["W: This condition is always false"]);
    check("x != 1 || x != 2", &["W: This condition is always true: its comparisons cover every value"]);
    check("x > 2 || 5 > x", &["W: This condition is always true"]);
    check("d * 3 == 0.3", &["W: `==` is not reliable on a computed float"]);
    check("0.3 != d + x", &["W: `!=` is not reliable on a computed float"]);
    for fine in [
        "n == null", "a == null", "u > 0", "u == 0", "x >= 0", "d == d", "f() == f()", "x > 2 && x < 5", "x < 2 || x > 5",
        "x >= 2 && x <= 2", "x != 1 && x != 2", "x == 1 || x == 2", "d == 0.5", "d * 2 == 5.0", "d / 8 == 5.0",
        "d % 1.0 == 0.0", "x > 1 && u < 1", "d > 1.0 && d < 1.5", "x > 4 && x < 6",
    ] {
        check(fine, &[]);
    }
}

#[test]
fn suspicious_branches_and_assignments_are_reported() {
    let check = |body: &str, expected: &[&str]| {
        assert_diagnostics(&format!("func f(): int! {{ return 1 }}\nfunc _f(x: int!, y: int!) {{ var l = [x, y]\n{body}\nl.clear() }}"), expected);
    };
    check("if (x > 1) { f() } else { f() }", &["W: Both branches of this `if` do the same thing"]);
    check("if (x > 1) { x = 1 } else { x = 2 }", &[]);
    check("if (x > 1) { f() } else if (y > 1) { x++ } else if (x > 1) { y++ }", &["W: already tested by a previous `if`"]);
    check("if (f() > 1) { f() } else if (f() > 1) { x++ }", &[]);
    check("if (x > 1) { f() } else if ((x = f()) > 2) { x++ } else if (x > 1) { y++ }", &[]);
    check("if (x > 1) {}", &["W: This `if` has an empty body and is not compiled"]);
    check("if (f() > 1) {}", &["W: This `if` has an empty body"]);
    check("if (x > 1) {} else f()", &[]);
    check("x = x", &["W: This assignment gives a variable its own value and is not compiled"]);
    check("l[0] = l[0]", &["W: This assignment gives a variable its own value"]);
    check("x = y; l[0] = l[1]", &[]);
    check("try { f() } catch (e: error) {}", &["W: This `catch` hides the error"]);
    check("try { f() } catch (_e: error) {}", &[]);

    let emit = |body: &str| {
        compile(&format!(
            "specs {{ id: \"a\", title: \"a\", version: \"1\" }}\nentry init {{\nvar x: int! = APICA::RandomInt(0, 9)\nx++\n{body}\n}}\nentry update {{}}\nentry quit {{}}\n"
        ))
    };
    assert_eq!(emit("x = x; if (x > 2) {}"), emit(""));
    assert_ne!(emit("if (x++ > 2) {}"), emit(""));
}

#[test]
fn a_loop_whose_condition_cannot_change_is_reported() {
    let check = |body: &str, expected: &[&str]| {
        assert_diagnostics(
            &format!("var count: int! = 0\nfunc f(): int! {{ count++; return 1 }}\nfunc add(r: reference<int!>!) {{ (*r)++ }}\nfunc _f(x: int!, y: int!, l: list<int!>!) {{ {body}\nl.clear(); x = y }}"),
            expected,
        );
    };
    let frozen = |names: &str| format!("W: This loop never ends once it starts: nothing in it changes {names}");
    check("while (x > 100) { f() }", &[&frozen("`x`")]);
    check("while (x > y) { f() }", &[&frozen("`x` or `y`")]);
    check("for (var i = 0; i < 3; x++) f()", &[&frozen("`i`"), "W: is never mutated"]);
    check("while (l.isEmpty()) f()", &[&frozen("`l`")]);
    for fine in [
        "while (x > 100) x--",
        "while (x > 100) { if (f() > 2) break }",
        "while (x > 100) { throw error(\"A\") }",
        "while (x > 100) { if (f() > 2) return }",
        "while (x > y) y++",
        "while (count < 3) f()",
        "while (f() > 2) f()",
        "while (l.length() < 3) l.push(1)",
        "while (l[0] < 3) l[0]++",
        "while (x < 100) add(&x)",
        "const r = &x\nwhile (x < 100) (*r)++",
        "while (!APICA::IsKeyPressed(APICA::Key.A)) f()",
        "while (x++ < 100) f()",
    ] {
        check(fine, &[]);
    }
}

#[test]
fn integer_overflows_between_constants_are_reported() {
    let overflow = "W: This operation overflows its integer type";
    assert_diagnostics("const _A = 2 - 3", &[overflow]);
    assert_diagnostics("const _A = 18446744073709551615 * 2", &[overflow]);
    assert_diagnostics("const _A = -9223372036854775807 - 5", &[overflow]);
    assert_diagnostics("const _A = 3 - 2 + 4 * 5", &[]);
    assert_diagnostics("const _A = -2 - 3", &[]);
}

#[test]
fn work_repeated_on_every_frame_is_reported() {
    let update = |body: &str| format!("entry update {{ {body} }}");
    assert!(warns(&update("const _f = APICA::LoadFont(\"a.png\")"), "`APICA::LoadFont` runs on every frame here"));
    assert!(warns(&update("const _t = APICA::Every(1.0, lambda() {})"), "`APICA::Every` creates a new timer on every frame"));
    assert!(!warns(&update("if (APICA::IsKeyPressed(APICA::Key.A)) { const _f = APICA::LoadFont(\"a.png\") }"), "every frame"));
    assert!(!warns("entry init { const _f = APICA::LoadFont(\"a.png\") }", "every frame"));
}

#[test]
fn empty_loops_are_reported() {
    assert!(warns("func _f() { while (true) {} }", "This loop does nothing and never ends: its body is empty"));
    assert!(warns("func _f(x: int!) { while (x > 0) {} }", "The body of this loop is empty"));
    assert!(warns("func _f() { foreach (const _i in 0..3) {} }", "The body of this loop is empty"));
    assert!(!warns("func _f(x: int!) { var y = x\nwhile (y > 0) { y-- } }", "is empty"));
}

#[test]
fn needless_code_is_reported() {
    assert!(warns("func _f(i: int!): int! { return i as int! }", "This cast changes nothing: the value is already <int!>"));
    assert!(!warns("func _f(i: int): int! { return i as int! }", "changes nothing"));
    assert!(warns("func _f(a: int!, b: int!): bool! { return !(a == b) }", "`!(a == b)` is simpler as `a != b`"));
    assert!(warns("func _f(a: int!): bool! { if (a > 1) return true else return false }", "This `if` returns its condition"));
    assert!(warns("func _f(a: int!): bool! { if (a > 1) { return false } else { return true } }", "returns the opposite of its condition"));
    assert!(warns("func _f(a: int!): bool! { return ? a > 1 : true : false }", "This ternary gives its condition"));
    assert!(warns("func _f(a: int!): int! { if (a > 1) { return 1 } else { APICA::LognInfo(a) }\nreturn 2 }", "This `else` is not needed"));
    assert!(!warns("func _f(a: int!): int! { if (a > 1) { APICA::LognInfo(a) } else { return 1 }\nreturn 2 }", "else"));
    assert!(warns("func _f(s: string!): uint! { return s?.length }", "`?.` is not needed: the value of type <string!> is never null"));
    assert!(!warns("func _f(s: string): uint { return s?.length }", "is not needed"));
}

#[test]
fn unused_names_are_reported() {
    assert!(warns("func _f(): function<int!, int!>! { return lambda(a: int!): int! { return 1 } }", "Unused parameter `a` of this lambda"));
    assert!(!warns("func _f(): function<int!, int!>! { return lambda(_a: int!): int! { return 1 } }", "Unused parameter"));
    let members = analyzer_warnings("enum E { A, B, _C }\nfunc _f(): enum<E>! { return E.A }");
    assert_eq!(members.iter().filter(|w| w.contains("of enumeration `E`")).collect::<Vec<_>>(), ["Unused member `B` of enumeration `E`"]);
    assert!(!warns("export enum E { A, B }\nfunc _f(): enum<E>! { return E.A }", "Unused member"));
}

#[test]
fn a_default_that_never_runs_is_reported() {
    let switch = |cases: &str| format!("enum E {{ A, B }}\nfunc _f(e: enum<E>!) {{ switch (e) {{ {cases} }} }}");
    assert!(warns(&switch("case E.A: APICA::LognInfo(1)\ncase E.B: APICA::LognInfo(2)\ndefault: APICA::LognInfo(3)"), "This `default` never runs"));
    assert!(!warns(&switch("case E.A: APICA::LognInfo(1)\ndefault: APICA::LognInfo(3)"), "never runs"));
}

#[test]
fn names_follow_the_conventions() {
    let names = |code: &str| analyzer_warnings(code).into_iter().filter(|w| w.contains("is the name of")).collect::<Vec<_>>();
    assert_eq!(
        names("struct point_2d { public var X: int! = 0; public constructor() {} }\nenum color { Red }\nconst max = 3\nfunc do_it(Value: int!): int! { const Local = Value\nreturn Local + max }"),
        [
            "`color` is the name of a type, written in PascalCase: `Color`",
            "`point_2d` is the name of a type, written in PascalCase: `Point2d`",
            "`X` is the name of a variable, written in snake_case: `x`",
            "`do_it` is the name of a function, written in camelCase: `doIt`",
            "`max` is the name of a constant, written in UPPER_CASE: `MAX`",
            "`Value` is the name of a variable, written in snake_case: `value`",
            "`Local` is the name of a variable, written in snake_case: `local`",
        ],
    );
    assert!(names("struct Point { public var x_pos: int! = 0; public constructor() {} }\nconst MAX_LIFE = 3\nfunc _doIt(value: int!): int! { const local_value = value\nconst on_hit = lambda() {}\non_hit()\nreturn local_value + MAX_LIFE }").is_empty());
}
