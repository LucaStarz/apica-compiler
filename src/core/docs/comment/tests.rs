use crate::core::syntax::parser::Parser;
use crate::utils::context::Context;
use crate::utils::position::Position;
use super::{Block, Comments, DocComment, SectionKind, blocks_to_markdown};

/// Documentation of the first `name` in `code` that is a word of the code.
fn doc_of(code: &str, name: &str) -> Option<DocComment> {
    let mut context = Context::init(code);
    Parser::init(&mut context).parse();
    let start = code.rfind(name).unwrap() as u32;
    Comments::new(&context.source, &context.comments)
        .of_declaration(Position::init(start, start + name.len() as u32))
}

fn brief(code: &str, name: &str) -> Option<String> {
    doc_of(code, name).map(|d| blocks_to_markdown(&d.brief))
}

fn parse(text: &str) -> DocComment {
    DocComment::parse(&text.lines().map(str::to_string).collect::<Vec<_>>())
}

#[test]
fn every_style_documents_the_next_declaration() {
    for comment in [
        "/** Doc. */",
        "/*! Doc. */",
        "/// Doc.",
        "//! Doc.",
        "// Doc.",
        "/**\n * Doc.\n */",
        "/**\n    Doc.\n*/",
        "/**\n * @brief Doc.\n */",
        "/** Doc. */\n// Ordinary.",
    ] {
        let code = format!("var other: int! = 0\n{comment}\nexport const target: int! = 1\n");
        assert_eq!(brief(&code, "target").as_deref(), Some("Doc."), "{comment}");
    }
}

#[test]
fn comments_that_are_not_documentation() {
    for code in [
        "/** Doc. */\n\nconst target: int! = 1",
        "/* Doc. */\nconst target: int! = 1",
        "/** @file */\nconst target: int! = 1",
        "var other: int! = 0 // Trailing.\nconst target: int! = 1",
        "var other: int! = 0 ///< Trailing.\nconst target: int! = 1",
        "/** Doc. */\nvar other: int! = 0\nconst target: int! = 1",
        "//////////\nconst target: int! = 1",
        "const s = \"/** Doc. */\"\nconst target: int! = 1",
    ] {
        assert_eq!(doc_of(code, "target"), None, "{code}");
    }
}

#[test]
fn trailing_comments_document_what_precedes() {
    let code = "enum E {\n    First, ///< The first.\n           ///< Really.\n    Second = 1 << 2, /**< The second. */ Third /*!< The third. */\n}\n";
    assert_eq!(brief(code, "First").as_deref(), Some("The first.\nReally."));
    assert_eq!(brief(code, "Second").as_deref(), Some("The second."));
    assert_eq!(brief(code, "Third").as_deref(), Some("The third."));
    let code = "func f(pairs: dict<string!, int!>!, ///< Pairs.\n    last: int!, other: int! ///< Other.\n) {}";
    assert_eq!(brief(code, "pairs").as_deref(), Some("Pairs."));
    assert_eq!(brief(code, "last"), None, "it is the comment of `other`");
    assert_eq!(brief(code, "other").as_deref(), Some("Other."));
    assert_eq!(brief(code, "f"), None);
}

#[test]
fn commands() {
    let doc = parse(
        "Adds two numbers.\nOn two lines.\n\nMore text.\n\n@param a The first.\n@param[in,out] b - The second,\n  on two lines.\n\
             @returns The sum. @throws MathError when it overflows\n\\note Careful.\n\nEnd of the text.\n@see sub, mul",
    );
    assert_eq!(doc.brief, [Block::Paragraph("Adds two numbers.\nOn two lines.".into())]);
    assert_eq!(
        doc.details,
        [Block::Paragraph("More text.".into()), Block::Paragraph("End of the text.".into())]
    );
    assert_eq!(doc.params.len(), 2);
    assert_eq!(doc.params[1].name, "b");
    assert_eq!(doc.params[1].direction.as_deref(), Some("in, out"));
    assert_eq!(doc.params[1].text, [Block::Paragraph("The second,\non two lines.".into())]);
    assert_eq!(doc.returns, [Block::Paragraph("The sum.".into())]);
    assert_eq!(doc.throws[0].name, "MathError");
    assert_eq!(doc.sections[0].kind, SectionKind::Note);
    assert_eq!(doc.sections[1].title, "See also");
}

#[test]
fn code_lists_and_inline_commands() {
    let doc = parse(
        "Uses @p name and \\b bold, me@mail.org, @@param and @unknown.\n\n- one\n  more\n- two\n\n1. first\n\n\
             @code{.apc}\n    func f() {\n        // @param is code\n\n    }\n@endcode\n```sh\nls\n```\n`@return x` is code",
    );
    assert_eq!(doc.brief, [Block::Paragraph("Uses `name` and **bold**, me@mail.org, @param and @unknown.".into())]);
    assert_eq!(
        doc.details,
        [
            Block::List { ordered: false, items: vec!["one more".into(), "two".into()] },
            Block::List { ordered: true, items: vec!["first".into()] },
            Block::Code { language: "apc".into(), text: "func f() {\n    // @param is code\n\n}".into() },
            Block::Code { language: "sh".into(), text: "ls".into() },
            Block::Paragraph("`@return x` is code".into()),
        ]
    );
    assert!(doc.returns.is_empty() && doc.params.is_empty());
}

#[test]
fn file_comments() {
    let file = |code: &str| {
        let mut context = Context::init(code);
        Parser::init(&mut context).parse();
        Comments::new(&context.source, &context.comments)
            .of_file()
            .map(|d| blocks_to_markdown(&d.brief))
    };
    assert_eq!(file("// A game.\n// Two players.\n\nconst a: int! = 1").as_deref(), Some("A game.\nTwo players."));
    assert_eq!(file("/** A game. */\nspecs {}").as_deref(), Some("A game."));
    assert_eq!(file("/** Doc of a. */\nconst a: int! = 1"), None);
    assert_eq!(file("const a: int! = 1\n/**\n * @file\n * Late. */\n").as_deref(), Some("Late."));
    assert_eq!(file("const a: int! = 1\n\n// Not first.\n\n"), None);
    assert_eq!(file(""), None);
}

#[test]
fn markdown_for_the_editors() {
    let text = parse("Takes a list<int>, not `list<float>`.\n@param a The values.\n@return Nothing.\n@deprecated").to_markdown();
    assert_eq!(
        text,
        "Takes a list&lt;int>, not `list<float>`.\n\n**Parameters**\n\n- `a` — The values.\n\n**Returns** Nothing.\n\n**Deprecated**"
    );
}
