use crate::utils::position::Position;

#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TokenKind {
    Bad,
    EndOfFile,
    NewLine,

    Plus,
    PlusPlus,
    PlusEquals,
    Minus,
    MinusMinus,
    MinusEquals,
    Star,
    StarEquals,
    Slash,
    SlashEquals,
    Equals,
    EqualsEquals,
    Bang,
    BangEquals,
    Ampersand,
    AmpersandAmpersand,
    AmpersandEquals,
    Pipe,
    PipePipe,
    PipeEquals,
    Tilde,
    Hat,
    HatEquals,
    Less,
    LessEquals,
    LeftShift,
    LeftShiftEquals,
    Greater,
    GreaterEquals,
    RightShift,
    RightShiftEquals,
    Percent,
    PercentEquals,

    Identifier,
    Macro,
    Character,
    String,
    RawString,
    FormattedString,
    Integer,
    Decimal,
    Binary,
    Octal,
    Hexadecimal,

    Var,
    Const,
    Func,
    Lambda,
    Enum,
    Struct,
    Import,
    Export,
    True,
    False,
    Null,
    Entrypoint,
    Specifications,
    Global,

    Break,
    Continue,
    Return,

    If,
    Else,
    Switch,
    Case,
    Default,
    For,
    Foreach,
    While,
    Do,
    Try,
    Catch,
    Finally,
    Throw,

    As,
    Typeof,

    Colon,
    DoubleColon,
    SemiColon,
    Comma,
    Dot,
    DotDot,
    /// `...`: spreads a list into a list literal, `[...a, 4]`.
    Ellipsis,
    Question,
    QuestionDot,
    QuestionQuestion,
    LeftParenthesis,
    RightParenthesis,
    LeftBrace,
    RightBrace,
    LeftBracket,
    RightBracket,
}

impl TokenKind {
    #[inline]
    pub const fn binary_precedence(self) -> u8 {
        match self {
            Self::Dot | Self::QuestionDot | Self::LeftBracket => 16,
            Self::PlusPlus | Self::MinusMinus => 15,
            Self::As => 14,
            Self::Star | Self::Slash | Self::Percent => 12,
            Self::Plus | Self::Minus => 11,
            Self::LeftShift | Self::RightShift => 10,
            Self::Less | Self::LessEquals | Self::Greater | Self::GreaterEquals => 9,
            Self::EqualsEquals | Self::BangEquals => 8,
            Self::Ampersand => 7,
            Self::Hat => 6,
            Self::Pipe => 5,
            Self::AmpersandAmpersand => 4,
            Self::PipePipe => 3,
            Self::QuestionQuestion => 2,
            Self::Equals
            | Self::PlusEquals
            | Self::MinusEquals
            | Self::StarEquals
            | Self::SlashEquals
            | Self::PercentEquals
            | Self::AmpersandEquals
            | Self::PipeEquals
            | Self::HatEquals
            | Self::LeftShiftEquals
            | Self::RightShiftEquals => 1,
            _ => 0,
        }
    }

    #[inline]
    pub const fn unary_precedence(self) -> u8 {
        match self {
            Self::Ampersand
            | Self::Star
            | Self::Minus
            | Self::Tilde
            | Self::Bang
            | Self::PlusPlus
            | Self::MinusMinus => 13,
            _ => 0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Token {
    pub kind: TokenKind,
    pub position: Position,
}

impl Token {
    #[inline]
    pub const fn init(kind: TokenKind, position: Position) -> Self {
        Self { kind, position }
    }
}