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
    At,
    AtEquals,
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
    Question,
    QuestionDot,
    LeftParenthesis,
    RightParenthesis,
    LeftBrace,
    RightBrace,
    LeftBracket,
    RightBracket,
    TypeParameter, // @<
}

impl TokenKind {
    #[inline]
    pub const fn binary_precedence(self) -> u8 {
        match self {
            Self::Dot | Self::QuestionDot | Self::LeftBracket => 15,
            Self::PlusPlus | Self::MinusMinus => 14,
            Self::As => 13,
            Self::Star | Self::Slash | Self::Percent => 11,
            Self::Plus | Self::Minus => 10,
            Self::LeftShift | Self::RightShift => 9,
            Self::Less | Self::LessEquals | Self::Greater | Self::GreaterEquals => 8,
            Self::EqualsEquals | Self::BangEquals => 7,
            Self::Ampersand => 6,
            Self::Hat => 5,
            Self::Pipe => 4,
            Self::AmpersandAmpersand => 3,
            Self::PipePipe => 2,
            Self::Equals
            | Self::PlusEquals
            | Self::MinusEquals
            | Self::StarEquals
            | Self::SlashEquals
            | Self::PercentEquals
            | Self::AtEquals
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
            | Self::MinusMinus => 12,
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