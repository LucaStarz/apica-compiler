use crate::nodes::compound::NodeCompound;
use crate::nodes::node::NodeContent;
use crate::utils::context::Context;
use super::Parser;

fn parse_helper(code: &str) -> (Context, NodeCompound) {
    let mut context = Context::init(code);
    let root = {
        let mut parser = Parser::init(&mut context);
        parser.parse()
    };
    (context, root)
}

#[test]
fn parser_variable_declaration_and_nodes_display() {
    let (ctx, root) = parse_helper("const x: uint = 1 + 2 * 3;\n");
    assert_eq!(ctx.diagnostic_bag.error_count, 0);

    let mut buf = Vec::new();
    root.show("", &mut buf).unwrap();
    let expected = concat!(
    "ROOT\n",
    "  NodeVarConstDeclaration<const: true, name: \"x\", type: uint>\n",
    "    NodeBinaryOperation<op: Plus>\n",
    "      NodeLiteral<value: 1>\n",
    "      NodeBinaryOperation<op: Star>\n",
    "        NodeLiteral<value: 2>\n",
    "        NodeLiteral<value: 3>\n",
    "  NodeEndOfFile\n"
    );
    assert_eq!(String::from_utf8(buf).unwrap(), expected);
}

#[test]
fn parser_lambdas_function_types_and_value_calls() {
    let (ctx, root) = parse_helper(
        "const l: function<null, uint> = lambda(a: uint) { return }\nfns[0](1)(2)\n",
    );
    assert_eq!(ctx.diagnostic_bag.error_count, 0);
    let text = show(&root);
    assert!(
        text.contains("NodeVarConstDeclaration<const: true, name: \"l\", type: function<null, uint>>"),
        "{text}"
    );
    assert!(text.contains("NodeLambda<params: (a: uint), return: void>"), "{text}");
    // `fns[0](1)(2)`: a call whose callee is the call `fns[0](1)`.
    assert_eq!(text.matches("NodeFunctionCall<callee>").count(), 2, "{text}");

    // A literal followed by `(` is still an error.
    let (ctx, _) = parse_helper("const x = 1(2)\n");
    assert!(ctx.diagnostic_bag.error_count > 0);
}

#[test]
fn parser_enumerations() {
    let (ctx, root) = parse_helper(
        "enum Color {\n    Blue,\n    Red = 0x23,\n    Green,\n}\nconst c: enum<APICA::Key>! = 3 as enum<Color>\n",
    );
    assert_eq!(ctx.diagnostic_bag.error_count, 0);
    let text = show(&root);
    assert!(text.contains("NodeEnumDeclaration<name: \"Color\", flag: false>"), "{text}");
    assert_eq!(text.matches("EnumMember<").count(), 3, "{text}");
    assert!(text.contains("type: enum<APICA::Key>!>"), "{text}");
    assert!(text.contains("NodeTypeof<type: enum<Color>>"), "{text}");

    let (ctx, _) = parse_helper("entry init {\n    enum Inner { A }\n}\n");
    assert!(ctx.diagnostic_bag.error_count > 0, "enumerations are top-level only");
}

#[test]
fn parser_imports_and_exports() {
    let (ctx, root) = parse_helper(
        "import (\n    \"src/a.apc\" as A,\n    export \"src/b.apc\" as B,\n)\nimport \"src/c.apc\" as C\nexport const X: int! = 1\nexport func f() {}\nexport enum E { V }\n",
    );
    assert_eq!(ctx.diagnostic_bag.error_count, 0);
    let text = show(&root);
    assert!(text.contains("ImportEntry<path: \"src/a.apc\", alias: A, export: false>"), "{text}");
    assert!(text.contains("ImportEntry<path: \"src/b.apc\", alias: B, export: true>"), "{text}");
    assert!(text.contains("ImportEntry<path: \"src/c.apc\", alias: C, export: false>"), "{text}");
    let exported = root.nodes.iter().filter(|n| match &n.content {
        NodeContent::VarConstDecl(d) => d.is_exported,
        NodeContent::FunctionDecl(d) => d.is_exported,
        NodeContent::EnumDecl(d) => d.is_exported,
        _ => false,
    });
    assert_eq!(exported.count(), 3);

    for bad in ["export 1\n", "entry init {\n    export const x = 1\n}\n", "import \"a.apc\"\n", "import (A)\n"] {
        let (ctx, _) = parse_helper(bad);
        assert!(ctx.diagnostic_bag.error_count > 0, "{bad}");
    }
}

#[test]
fn parser_nested_generics_and_try_catch() {
    let code = "\
var ptr: reference<uint>
const grid: list<list<int!>> = null
try {
    throw \"boom\"
} catch (e: DivError) {
    APICA::LogError(e)
} finally {
    APICA::LogInfo(\"cleanup\")
}";
    let (ctx, _root) = parse_helper(code);
    assert_eq!(ctx.diagnostic_bag.error_count, 0);
}

#[test]
fn parser_syntax_errors_report_diagnostics() {
    let invalid_snippets = [
        "var x",
        "var 123 = 1",
        "const x: 42 = 1",
        "a = 1 b = 2",
        "{ var x = 1",
        "entry unknown { }",
        "{ entry init { } }",
        "specs { title: 123 }",
        "if true { }",
        "break",
        "return 1",
        "? true : 1",
        "(1 + 2",
        "$\"{\"",
        "$\"a}b\"",
        "$\"{}\"",
        "$\"{1 2}\"",
        "f(1,",
    ];
    for snippet in invalid_snippets {
        let (ctx, _) = parse_helper(snippet);
        assert!(
            ctx.diagnostic_bag.error_count > 0,
            "Expected error on: {snippet}"
        );
    }
}

fn show(root: &NodeCompound) -> String {
    let mut buf = Vec::new();
    root.show("", &mut buf).unwrap();
    String::from_utf8(buf).unwrap()
}

#[test]
fn parser_postfix_operators_chain_with_binary_operators() {
    let (ctx, root) = parse_helper("c++ == 0 && d-- > 1\n");
    assert_eq!(ctx.diagnostic_bag.error_count, 0);
    let expected = concat!(
    "ROOT\n",
    "  NodeBinaryOperation<op: AmpersandAmpersand>\n",
    "    NodeBinaryOperation<op: EqualsEquals>\n",
    "      NodeBinaryOperation<op: PlusPlus>\n",
    "        NodeVarConstCall<name: c>\n",
    "      NodeLiteral<value: 0>\n",
    "    NodeBinaryOperation<op: Greater>\n",
    "      NodeBinaryOperation<op: MinusMinus>\n",
    "        NodeVarConstCall<name: d>\n",
    "      NodeLiteral<value: 1>\n",
    "  NodeEndOfFile\n"
    );
    assert_eq!(show(&root), expected);
}

#[test]
fn parser_single_line_blocks() {
    let code = "func f(a: int!): int! { if (a > 0) { return 1 } else { return 2 } }\nentry init { var x = f(1); x += 1 }\n";
    let (ctx, _) = parse_helper(code);
    assert_eq!(ctx.diagnostic_bag.error_count, 0);

    let (ctx, _) = parse_helper("entry init { const a = 1 const b = 2 }\n");
    assert!(ctx.diagnostic_bag.error_count > 0, "missing separator must still be an error");
}

#[test]
fn parser_switch() {
    let (ctx, root) = parse_helper("switch (x) {\n    case 1, 2:\n        a\n        b\n    default: c\n}\n");
    assert_eq!(ctx.diagnostic_bag.error_count, 0);
    let expected = concat!(
    "ROOT\n",
    "  NodeSwitch\n",
    "    NodeVarConstCall<name: x>\n",
    "    SwitchCase<values: 2>\n",
    "      NodeLiteral<value: 1>\n",
    "      NodeLiteral<value: 2>\n",
    "      NodeCompound\n",
    "        NodeVarConstCall<name: a>\n",
    "        NodeVarConstCall<name: b>\n",
    "    SwitchDefault\n",
    "      NodeCompound\n",
    "        NodeVarConstCall<name: c>\n",
    "  NodeEndOfFile\n"
    );
    assert_eq!(show(&root), expected);

    // Unfinished code, as typed in an editor, is reported and ends.
    for code in ["switch", "switch (", "switch (x", "switch (x) {", "switch (x) { case", "switch (x) { case 1", "switch (x) { case 1:", "switch (x) { default", "switch (x) { : }", "switch (x) { case 1,: }"] {
        let (ctx, _) = parse_helper(code);
        assert!(ctx.diagnostic_bag.error_count > 0, "{code}");
    }
}

#[test]
fn parser_foreach() {
    let (ctx, root) = parse_helper("foreach (\n  const i, in\n  in in\n) in\nforeach (const c in \"ab\") { c }\n");
    assert_eq!(ctx.diagnostic_bag.error_count, 0, "`in` is still a name");
    let expected = concat!(
    "ROOT\n",
    "  NodeForeach<variables: i, in>\n",
    "    NodeVarConstCall<name: in>\n",
    "    NodeVarConstCall<name: in>\n",
    "  NodeForeach<variables: c>\n",
    "    NodeLiteral<value: ab>\n",
    "    NodeCompound\n",
    "      NodeVarConstCall<name: c>\n",
    "  NodeEndOfFile\n"
    );
    assert_eq!(show(&root), expected);

    for code in ["foreach", "foreach (", "foreach (const", "foreach (const a", "foreach (const a in", "foreach (const a in b", "foreach (const a,", "foreach (const a, b", "foreach (const a, b, c in d) {}", "foreach (const a of b) {}", "foreach (a in b) {}", "foreach (var a in b) {}", "foreach (i, a in b) {}", "foreach (const a, const b in c) {}", "foreach const a in b {}", "foreach (const in b) {}"] {
        let (ctx, _) = parse_helper(code);
        assert!(ctx.diagnostic_bag.error_count > 0, "{code}");
    }
}

#[test]
fn parser_multiline_call_arguments() {
    let code = "f(\n    1,\n    2,\n)\nAPICA::LogInfo(\n    \"a\",\n    (\n        1 + 2\n    )\n)\n";
    let (ctx, root) = parse_helper(code);
    assert_eq!(ctx.diagnostic_bag.error_count, 0);
    assert!(show(&root).starts_with("ROOT\n  NodeFunctionCall<name: f>\n"));
}

#[test]
fn parser_cast_to_builtin_type_name() {
    let (ctx, root) = parse_helper("x as list<float>! + y\n");
    assert_eq!(ctx.diagnostic_bag.error_count, 0);
    let expected = concat!(
    "ROOT\n",
    "  NodeBinaryOperation<op: Plus>\n",
    "    NodeBinaryOperation<op: As>\n",
    "      NodeVarConstCall<name: x>\n",
    "      NodeTypeof<type: list<float>!>\n",
    "    NodeVarConstCall<name: y>\n",
    "  NodeEndOfFile\n"
    );
    assert_eq!(show(&root), expected);
}

#[test]
fn parser_formatted_string_interpolation() {
    let (ctx, root) = parse_helper("$\"a {x + 1} {{b}}\"\n");
    assert_eq!(ctx.diagnostic_bag.error_count, 0);
    let expected = concat!(
    "ROOT\n",
    "  NodeBinaryOperation<op: Plus>\n",
    "    NodeBinaryOperation<op: Plus>\n",
    "      NodeLiteral<value: a >\n",
    "      NodeBinaryOperation<op: Plus>\n",
    "        NodeVarConstCall<name: x>\n",
    "        NodeLiteral<value: 1>\n",
    "    NodeLiteral<value:  {b}>\n",
    "  NodeEndOfFile\n"
    );
    assert_eq!(show(&root), expected);

    let (ctx, root) = parse_helper("$\"{x}\"\n");
    assert_eq!(ctx.diagnostic_bag.error_count, 0);
    assert!(show(&root).contains("NodeLiteral<value: >\n"));
}
