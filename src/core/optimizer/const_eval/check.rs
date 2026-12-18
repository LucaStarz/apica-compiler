//! What a `const func` can hold.

use apica_common::operations::builtins::functions;
use crate::core::analyzer::Analyzer;
use crate::nodes::node::{Node, NodeContent};
use crate::utils::token::TokenKind;
use super::builtin_method;

/// Reports what the body of a `const func` uses that cannot be computed at compile time.
pub fn check_body(node: &Node, analyzer: &mut Analyzer) {
    let node = node.effective();
    let forbid = |what: &str, analyzer: &mut Analyzer| {
        analyzer.report_error(
            node.position,
            format!("A `const func` cannot use {what}: its calls are computed at compile time"),
        );
    };
    match &node.content {
        NodeContent::Literal(_) | NodeContent::NoOp | NodeContent::Break | NodeContent::Continue | NodeContent::Bad => {}
        NodeContent::Compound(compound) => compound.nodes.iter().for_each(|node| check_body(node, analyzer)),
        NodeContent::Parameter(parameter) => check_body(&parameter.expression, analyzer),
        NodeContent::VarConstDecl(decl) => match &decl.expression {
            Some(expression) => check_body(expression, analyzer),
            None => analyzer.report_error(
                node.position,
                format!("`{}` needs a value: the variables of a `const func` are given one where they are declared", decl.name),
            ),
        },
        NodeContent::Return(ret) => {
            if let Some(expression) = &ret.expression {
                check_body(expression, analyzer);
            }
        }
        NodeContent::IfElse(if_else) => {
            check_body(&if_else.condition, analyzer);
            check_body(&if_else.if_body, analyzer);
            if let Some(else_body) = &if_else.else_body {
                check_body(else_body, analyzer);
            }
        }
        NodeContent::While(lp) => {
            check_body(&lp.condition, analyzer);
            check_body(&lp.body, analyzer);
        }
        NodeContent::For(lp) => {
            for part in [lp.init.as_deref(), Some(&*lp.condition), lp.end.as_deref(), Some(&*lp.body)].into_iter().flatten() {
                check_body(part, analyzer);
            }
        }
        NodeContent::Foreach(lp) => match &lp.range_end {
            Some(end) if lp.variables.len() == 1 => {
                check_body(&lp.collection, analyzer);
                check_body(end, analyzer);
                check_body(&lp.body, analyzer);
            }
            _ => forbid("a `foreach` on a collection (only on a range, `start..end`)", analyzer),
        },
        NodeContent::Switch(switch) => {
            check_body(&switch.value, analyzer);
            for case in &switch.cases {
                case.values.iter().for_each(|value| check_body(value, analyzer));
                check_body(&case.body, analyzer);
            }
            if let Some(body) = &switch.default_body {
                check_body(body, analyzer);
            }
        }
        NodeContent::TernaryOp(ternary) => {
            check_body(&ternary.condition, analyzer);
            check_body(&ternary.true_expression, analyzer);
            check_body(&ternary.false_expression, analyzer);
        }
        NodeContent::UnaryOp(unary) => match unary.operator {
            TokenKind::Ampersand => forbid("references", analyzer),
            TokenKind::Ellipsis => forbid("lists", analyzer),
            _ => check_body(&unary.operand, analyzer),
        },
        NodeContent::BinaryOp(binary) if let Some((_, parameters)) = builtin_method(binary) => {
            check_body(&binary.left, analyzer);
            parameters.iter().for_each(|parameter| check_body(parameter, analyzer));
        }
        NodeContent::BinaryOp(binary) => match binary.operator {
            TokenKind::Dot | TokenKind::QuestionDot => forbid("members or methods", analyzer),
            TokenKind::LeftBracket => forbid("indexing", analyzer),
            _ => {
                check_body(&binary.left, analyzer);
                if let Some(right) = &binary.right {
                    check_body(right, analyzer);
                }
            }
        },
        NodeContent::VarConstCall(var) => {
            if var.function.is_some() {
                forbid("functions as values", analyzer);
            } else if var.name.contains("::") {
                forbid(&format!("the global `{}`", crate::nodes::declarations::structure::display_name(&var.name)), analyzer);
            }
        }
        NodeContent::FunctionCall(call) => {
            if call.callee.is_some() {
                forbid("function values", analyzer);
            } else if call.is_error_constructor {
                forbid("errors", analyzer);
            } else if call.is_method {
                forbid("members or methods", analyzer);
            } else if call.func_index.is_some_and(|index| !analyzer.is_const_function(index)) {
                let name = crate::nodes::declarations::structure::display_name(&call.name);
                analyzer.report_error(
                    node.position,
                    format!("A `const func` can only call other `const func`s: `{name}` is not one"),
                );
            }
            call.parameters.iter().for_each(|parameter| check_body(parameter, analyzer));
        }
        NodeContent::PackageCall(package) => match (package.builtin_id, &package.next.content) {
            (Some(bytecode), NodeContent::FunctionCall(call)) if functions::is_pure(bytecode) => {
                call.parameters.iter().for_each(|parameter| check_body(parameter, analyzer));
            }
            (Some(_), NodeContent::FunctionCall(call)) => {
                forbid(&format!("`APICA::{}`, which depends on more than its arguments", call.name), analyzer);
            }
            _ => forbid("this name", analyzer),
        },
        NodeContent::Lambda(_) => forbid("lambdas", analyzer),
        NodeContent::TryCatch(try_catch) => forbid(if try_catch.deferred { "`defer`" } else { "`try`" }, analyzer),
        NodeContent::Throw(_) => forbid("`throw`", analyzer),
        NodeContent::ListLiteral(_) => forbid("lists", analyzer),
        NodeContent::DictLiteral(_) => forbid("dicts", analyzer),
        NodeContent::Typeof(_) => forbid("`typeof`", analyzer),
        _ => forbid("this", analyzer),
    }
}
