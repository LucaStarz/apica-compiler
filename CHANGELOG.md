# Changelog

All notable changes to `apica-compiler` are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.4.0]

First tracked release. Complete rewrite of the compiler on top of `apica-common` 0.4.0:
the lexer, parser, analyzer, emitter and language server are rewritten, and the AST
nodes are reorganised by category.

### Added

#### Language

- Declarations: `specs` block, `entry init` / `update` / `quit`, `func` with typed
  parameters, default values and return types, `var` / `const`, `global` variables.
- Types with explicit non-nullability (`int!`, `list<int!>!`), generics
  (`list<…>`, `dict<…, …>`) and `reference<…>`.
- Literals: integers (decimal, hexadecimal, octal, binary), floats with exponents,
  characters, strings, raw strings (`` `…` ``), formatted strings
  (`$"x = {x}"`, with `{{` / `}}` for literal braces), list literals
  (`[…]`), dictionary literals (`["k": v]`, `[:]`), `null`, `true` / `false`.
- Control flow: `if` / `else if` / `else`, `while`, `for`, `break`, `continue`,
  `return`, `try` / `catch (e: ErrorName)` / `finally`, `throw`.
- Errors: `error(name: string!, details: string = null): error!` creates an error value
  (compiled to the `BuildError` opcode). `throw` only accepts `error` values, and
  `catch (e: Name)` catches errors whose name is `Name`, including custom ones.
  `error` and the other builtin type names cannot be used as function names.
- Expressions: unary, binary and ternary operators, compound assignments,
  prefix / postfix increments and decrements, indexing (including negative indices),
  references (`&x`) and dereferences (`*x`), casts (`x as float`,
  `x as typeof<…>`), `typeof<…>`, prefix ternary (`? cond : a : b`).
- Function call arguments and parenthesised expressions can span several lines,
  with an optional trailing comma.
- Blocks can be written on a single line: a closing `}` also ends a statement
  (`func f(): int! { return 1 }`).
- Calls to user functions, to builtin functions of the `APICA::` package and to
  builtin methods (`length`, `is_empty`, `bin_repr`, `oct_repr`, `hex_repr`, `name`,
  `details`, `stack_trace`).

#### Analyzer

- Scope and symbol resolution, type checking and assignability, function signature
  checks (duplicates, arguments, default parameters).
- Checks for the mandatory `specs` block (`id`, `title`, `version`) and the three
  entrypoints.
- Warnings for unused variables, constants, globals and functions.
- Constant folding of unary and binary operations on literals, and of casts applied
  to literals: an impossible cast such as `"12" as int` is a compile error.

#### Emitter

- Variables are resolved through lexical scopes: names declared in a block, a
  function or an entrypoint no longer leak into later code, so a name reused in
  another function or `catch` clause cannot overwrite a live variable.
- Calls use the index the VM assigns to emitted functions, so removing an unused
  function no longer shifts the calls to the functions declared after it.
- `continue` inside a `for` loop jumps to the step expression instead of the
  condition (it used to skip the step and loop forever).
- `++` / `--` through a reference (`(*r)++`) or on an indexed element (`list[i]++`)
  are lowered to explicit assignments, so the target is actually updated.
- Values stored into a numeric slot (declaration, argument, default value, `return`)
  are converted to its type: `const x: int! = 0` holds an `int`, so `~x == -1`.
  Literals are converted at compile time, other values with a `Cast`.
- `finally` also runs when no `catch` clause matches, before the error is rethrown.

#### Command line

- `apic init`: creates `src/`, `assets/` and a starter `src/main.apc`.
- `apic build -i <path> -o <path>`, with `--nodes` (prints the AST) and `--werror`
  (treats warnings as errors).
- `apic version`, `apic help`.

#### Diagnostics

- Error and warning reports with source excerpt, multi-line spans and correct column
  alignment for UTF-8 text.
- Types in messages use `apica-common`'s `repr_type`, with their full nullability:
  ``Argument for `a` in `f` expects <int!>, got <string!>``.

#### Language server

- `apic lsp`: zero-dependency JSON-RPC server over stdio, using UTF-16 positions:
  - diagnostics, with unused symbols tagged as unnecessary;
  - hover with types, function signatures (including default values) and `//` doc
    comments;
  - context-aware completion: builtins after `APICA::`, methods after `.`, types and
    error names after `:` / `<` / `as`, `specs` fields, keyword snippets, and only the
    symbols visible at the cursor;
  - signature help with the active parameter;
  - go to definition, find references, document highlights, rename (with validation
    of the new name);
  - document outline (specs fields, functions, entrypoints, globals);
  - semantic tokens for parameters, constants (`readonly`), declarations and builtins
    (`defaultLibrary`), also inside formatted strings.
- The analyzer records every symbol declaration and reference, so the language server
  resolves names by scope instead of by name.

#### Tooling

- `tests/compile_scripts.rs`: every `tests/apc/**/*.apc` file must compile with
  `--werror`.
- GitHub Actions workflow `release.yml`: on every push to `main`, it runs
  `cargo test --all-targets --locked`. When the version in `Cargo.toml` changes, it
  builds `apic` for Linux, Windows and macOS (x64 and ARM64) and publishes a `vX.Y.Z`
  release with the binaries.
- MIT license declared in `Cargo.toml`.

### Changed

- `apica-common` is now pulled from GitHub at tag `v0.4.2` (adds `BuildError` and the
  `<type>` representation used in messages).
- The crate only builds the `apic` binary.
- The only dependency is `apica-common`: `bitflags`, `lsp-server`, `lsp-types` and
  `serde_json` are removed. The language server and JSON handling are implemented
  by hand.

### Removed

- The previous module layout: `core::analyzer::*` (split checks), `core::commands::*`,
  `core::context::*`, `utils::info`, `utils::modifiers`, `utils::diag`, `utils::chars`
  and the old `nodes::specials` nodes.
- The previous `ci-cd.yml` workflow (replaced by `release.yml`).

[Unreleased]: https://github.com/LucaStarz/apica-compiler/compare/v0.4.0...HEAD
[0.4.0]: https://github.com/LucaStarz/apica-compiler/releases/tag/v0.4.0
