pub const LEX_INCORRECT_CHARACTER_FOUND: &str = "Incorrect character found";
pub const LEX_UNTERMINATED_MULTILINE_COMMENT: &str = "Unterminated multiline comment";
pub const LEX_INCORRECT_BINARY_REPR: &str = "Incorrect binary character escape sequence";
pub const LEX_INCORRECT_OCTAL_REPR: &str = "Incorrect octal character escape sequence";
pub const LEX_INCORRECT_HEXADECIMAL_REPR: &str =
    "Incorrect hexadecimal character escape sequence";
pub const LEX_HEX_OCT_BIN_CANT_BE_EXP: &str =
    "Hexadecimal, octal, or binary numbers cannot have an exponent";
pub const LEX_EXP_NUMBER_TOO_MANY_EXP: &str =
    "Decimal number cannot have multiple exponents";
pub const LEX_EXP_NUMBER_POINT_RIGHT_BEFORE: &str =
    "Exponent cannot immediately follow a decimal point";
pub const LEX_EXP_NUMBER_NEED_PLUS_OR_MINUS: &str =
    "Exponent must be followed by '+' or '-'";
pub const LEX_HEX_OCT_BIN_CANT_BE_DECIMAL: &str =
    "Hexadecimal, octal, or binary numbers cannot contain a decimal point";
pub const LEX_POINT_AFTER_EXP_NUMBER: &str =
    "Decimal point cannot appear after an exponent";
pub const LEX_DECIMAL_NUMBER_TOO_MANY_POINTS: &str =
    "Decimal number cannot contain multiple decimal points";
pub const LEX_BINARY_NUMBER_INCORRECT: &str = "Invalid digit in binary number literal";
pub const LEX_OCTAL_NUMBER_INCORRECT: &str = "Invalid digit in octal number literal";
pub const LEX_ONLY_HEX_CONTAIN_A_TO_F: &str =
    "Letters A-F are only valid in hexadecimal literals";
pub const LEX_POINT_OR_EXP_AWAITING_IN_NUMBER: &str =
    "Incomplete decimal point or exponent in number literal";
pub const LEX_MACRO_INCORRECT: &str = "Expected valid identifier after '#'";
pub const LEX_EMPTY_CHARACTER: &str = "Empty character literal";
pub const LEX_UNTERMINATED_CHARACTER: &str = "Unterminated character literal";
pub const LEX_UNTERMINATED_STRING: &str = "Unterminated string literal";
pub const LEX_UNTERMINATED_RAW_STRING: &str = "Unterminated raw string literal";
pub const LEX_FORMATTED_STRING_INCORRECT: &str = "Expected string literal after '$'";