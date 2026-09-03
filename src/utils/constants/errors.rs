// Apic init errors
pub const INT_ERROR_ASSETS_DIRECTORY: &str = "apic error : failed to create the assets folder";
pub const INT_ERROR_SOURCES_DIRECTORY: &str = "apic error : failed to create the sources folder";
pub const INT_ERROR_MAIN_FILE: &str = "apic error : failed to create the main apica source file";


// Apic build errors
pub const BLD_ERROR_NO_SOURCE: &str = "apic error : `build` command needs a specified apica source file (i.e. -i)";
pub const BLD_ERROR_READ_SOURCE: &str = "apic error : failed to read or locate main apica source file";


// Apic Options errors
pub const OPT_ERROR_NO_ARGUMENT: &str = "apic error : use `apic help` to see how to use the Apica compiler";
pub const OPT_ERROR_UNKNOWN_COMMAND: &str = "apic error : incorrect command found. use `apic help` to see available commands";
pub const OPT_ERROR_AWAITED_VALUE: &str = "apic error: expected a value for previous option";
pub const OPT_ERROR_OPTION_EXPECTED_VALUE: &str = "apic error : cannot use an option right after an option that awaited a value";
pub const OPT_ERROR_INVALID_OPTION: &str = "apic error : invalid option";
pub const OPT_ERROR_VALUE_UNEXPECTED: &str = "apic error : didn't expect a value without option before it";


// Lexer errors
pub const LEX_ERROR_UNTERMINATED_MULTILINE_COMMENT: &str = "LexerError: Unterminated multiline comment";
pub const LEX_ERROR_INCORRECT_BINARY_REPR: &str = "LexerError: `\\B` needs a binary representation of a character after it";
pub const LEX_ERROR_INCORRECT_OCTAL_REPR: &str = "LexerError: `\\o` needs an octal representation of a character after it";
pub const LEX_ERROR_INCORRECT_HEXADECIMAL_REPR: &str = "LexerError: `\\u` and `\\x` need a hexadecimal representation of a character after it";
pub const LEX_ERROR_INCORRECT_CHARACTER_FOUND: &str = "LexerError: Incorrect character found";
pub const LEX_ERROR_POINT_OR_EXP_AWAITING_IN_NUMBER: &str = "LexerError: A `.` or a `e` (exp) needs at least one digit after it in a number declaration";
pub const LEX_ERROR_DECIMAL_NUMBER_CANT_HAVE_MODIFIER_I: &str = "LexerError: Decimal numbers cannot have modifier `i` (u64)";
pub const LEX_ERROR_HEXADECIMAL_OCTAL_BINARY_CANT_HAVE_MODIFIER_L: &str = "LexerError: Hexadecimal, octal and binary numbers cannot have modifier `l` (f64)";
pub const LEX_ERROR_HEXADECIMAL_OCTAL_BINARY_CANT_BE_DECIMAL: &str = "LexerError: Hexadecimal, octal and binary numbers cannot be declared as decimal numbers";
pub const LEX_ERROR_POINT_AFTER_EXP_NUMBER: &str = "LexerError: Cannot add `.` after using `e` (exp) to declare an exponential number";
pub const LEX_ERROR_DECIMAL_NUMBER_TOO_MANY_POINTS: &str = "LexerError: Decimal numbers cannot contain more than one `.`";
pub const LEX_ERROR_HEXADECIMAL_OCTAL_BINARY_CANT_BE_EXP: &str = "LexerError: Hexadecimal, octal and binary numbers cannot be declared as exponential numbers";
pub const LEX_ERROR_EXP_NUMBER_TOO_MANY_EXP: &str = "LexerError: Exponential numbers cannot contain more than one `e` (exp)";
pub const LEX_ERROR_EXP_NUMBER_POINT_RIGHT_BEFORE: &str = "LexerError: Cannot add `e` (exp) right after `.` without any digit in between";
pub const LEX_ERROR_EXP_NUMBER_NEED_PLUS_OR_MINUS: &str = "LexerError: Exponential numbers must have `+` or `-` sign after `e` (exp)";
pub const LEX_ERROR_BINARY_NUMBER_INCORRECT: &str = "LexerError: Binary numbers can only contain digits 0 and 1 (0b)";
pub const LEX_ERROR_OCTAL_NUMBER_INCORRECT: &str = "LexerError: Octal numbers can only contains digits from 0 to 7 (0o)";
pub const LEX_ERROR_ONLY_HEXADECIMAL_CONTAIN_A_TO_F: &str = "LexerError: Letters A to F can only be used in hexadecimal numbers (0x)";
pub const LEX_ERROR_MACRO_INCORRECT: &str = "LexerError: Macro definitions need a valid identifier after `#`";
pub const LEX_ERROR_EMPTY_CHARACTER: &str = "LexerError: Empty character literal declaration";
pub const LEX_ERROR_UNTERMINATED_CHARACTER: &str = "LexerError: Unterminated character literal declaration";
pub const LEX_ERROR_UNTERMINATED_STRING: &str = "LexerError: Unterminated string literal declaration";
pub const LEX_ERROR_UNTERMINATED_RAW_STRING: &str = "LexerError: Unterminated raw-string literal declaration";
pub const LEX_ERROR_FORMATTED_STRING_INCORRECT: &str = "LexerError: `$` must be followed by a string literal to be formatted";


// Parser errors
pub const PAR_ERROR_BRACE_AWAITED: &str = "ParserError: Expected a `}` to end a block of statements";
pub const PAR_ERROR_INCORRECT_TOKEN: &str = "ParserError: Incorrect token found";
pub const PAR_ERROR_UNKNOWN_ENTRYPOINT: &str = "ParserError: Unknown entrypoint identifier found (accepted are `init`, `update` and `quit`)";
pub const PAR_ERROR_ENTRYPOINT_OUT_OF_MAIN_SCOPE: &str = "ParserError: Cannot declare an entrypoint out of the main global scope";
pub const PAR_ERROR_ENTRYPOINT_WITHOUT_COMPOUND: &str = "ParserError: All entrypoint must be followed by a block of statements (i.e. { ... })";
pub const PAR_ERROR_PARENTHESIS_AWAITED: &str = "ParserError: Expected a `)` to end a parenthesized expression";
pub const PAR_ERROR_TERNARY_SEPARATOR_CONDITION_TRUE_EXPRESSION: &str = "ParserError: Expected a `:` to separate true-result from the condition of a ternary expression";
pub const PAR_ERROR_TERNARY_SEPARATOR_TRUE_FALSE_EXPRESSION: &str = "ParserError: Expected a `:` to separate false-result from true-result of a ternary expression";
pub const PAR_ERROR_PACKAGE_CALL: &str = "ParserError: Package call must be followed by a var/const call or a function call";
pub const PAR_ERROR_COMMA_BETWEEN_PARAMS: &str = "ParserError: Expected a `,` between parameters in a function call";
pub const PAR_ERROR_UNTERMINATED_FUNCTION_CALL: &str = "ParserError: Expected a `)` to end a function call";
pub const PAR_ERROR_SPECS_WITHOUT_COMPOUND: &str = "ParserError: `specs` must be followed by a block of specifications";
pub const PAR_ERROR_UNTERMINATED_SPECS: &str = "ParserError: `specs` block of specifications must be closed by a `}`";
pub const PAR_ERROR_SPECS_OUT_OF_MAIN_SCOPE: &str = "ParserError: Cannot declare specifications out of the main global scope";
pub const PAR_ERROR_SPEC_WITHOUT_ID: &str = "ParserError: A specification attribute must begin with an identifier";
pub const PAR_ERROR_SPEC_WITHOUT_COLON: &str = "ParserError: Expected a `:` after a specification attribute";
pub const PAR_ERROR_SPEC_UNKNOWN_ID: &str = "ParserError: An incorrect specification attribute id was found";
pub const PAR_ERROR_SPEC_STRING_INCORRECT: &str = "ParserError: Specification attribute must be a string literal for";
pub const PAR_ERROR_SPEC_BOOL_INCORRECT: &str = "ParserError: Specification attribute must be a bool literal for";
pub const PAR_ERROR_SPEC_U32_INCORRECT: &str = "ParserError: Specification attribute must be a u32 literal for";
pub const PAR_ERROR_VAR_CONST_WITHOUT_ID: &str = "ParserError: `const` and `var` must be followed by an identifier to initialize a constant or a variable";
pub const PAR_ERROR_VAR_CONST_INCORRECT_TYPE: &str = "ParserError: `const` and `var` need a valid type after `:`";
pub const PAR_ERROR_VAR_CONST_WITHOUT_ANYTHING: &str = "ParserError: Cannot declare a variable or a constant without type and expression";
pub const PAR_ERROR_IF_WITHOUT_LEFT_PARENTHESIS: &str = "ParserError: Expected a `(` to begin a if condition";
pub const PAR_ERROR_UNTERMINATED_IF_CONDITION: &str = "ParserError: Expected a `) to end a if condition";
pub const PAR_ERROR_WHILE_WITHOUT_LEFT_PARENTHESIS: &str = "ParserError: Expected a `(` to begin a while condition";
pub const PAR_ERROR_UNTERMINATED_WHILE_CONDITION: &str = "ParserError: Expected a `)` to end a while condition";
pub const PAR_ERROR_NOT_SEPARATED_STATEMENTS: &str = "ParserError: Statements must be separated by a new-line or a `;`";
pub const PAR_ERROR_FOR_WITHOUT_LEFT_PARENTHESIS: &str = "ParserError: Expected a `(` to begin a for declaration";
pub const PAR_ERROR_UNTERMINATED_FOR: &str = "ParserError: Expected a `)` to end a for declaration";
pub const PAR_ERROR_TYPEOF_WITHOUT_LESS_CHARACTER: &str = "ParserError: Expected a `<` to begin a typeof expression";
pub const PAR_ERROR_TYPEOF_INCORRECT_TYPE: &str = "ParserError: `typeof` need a type identifier after `<`";
pub const PAR_ERROR_UNTERMINATED_TYPEOF: &str = "ParserError: Expected a `>` to end a typeof expression";


// SpecificationChecker errors
pub const SPC_ERROR_NO_TITLE_SPECIFICATION: &str = "SpecificationCheckerError: A correct main apica source file must contain a `title` specification attribute on the block of specifications";
pub const SPC_ERROR_NO_ID_SPECIFICATION: &str = "SpecificationCheckerError: A correct main apica source file must contain a `id` specification attribute on the block of specifications";
pub const SPC_ERROR_NO_VERSION_SPECIFICATION: &str = "SpecificationCheckerError: A correct main apica source file must contain a `version` specification attribute on the block of specifications";
pub const SPC_ERROR_NO_UNIQUE_SPECIFICATIONS: &str = "SpecificationCheckerError: A correct main apica source file must contain a unique block of specifications on the main global scope";
pub const SPC_ERROR_OUT_OF_MAIN_SCOPE: &str = "SpecificationCheckerError: Block of specifications cannot be outside of the main global scope";


// EntrypointChecker errors
pub const EPC_ERROR_NO_UNIQUE_INIT: &str = "EntrypointCheckerError: A correct main apica source file must contain a unique `init` entrypoint on the main global scope";
pub const EPC_ERROR_NO_UNIQUE_UPDATE: &str = "EntrypointCheckerError: A correct main apica source file must contain a unique `update` entrypoint on the main global scope";
pub const EPC_ERROR_NO_UNIQUE_QUIT: &str = "EntrypointCheckerError: A correct main apica source file must contain a unique `quit` entrypoint on the main global scope";
pub const EPC_ERROR_OUT_OF_MAIN_SCOPE: &str = "EntrypointCheckerError: Entrypoints cannot be outside of the main global scope";


// TypeChecker errors
pub const TYC_ERROR_INCORRECT_TYPEOF: &str = "TypeCheckerError: An unknown type literal was found in the typeof";
pub const TYC_ERROR_VAR_CONST_INCORRECT_TYPE: &str = "TypeCheckerError: An unknown type was found to declare a variable or a constant";
pub const TYC_ERROR_INCORRECT_EXPRESSION_TYPE: &str = "TypeCheckerError: Cannot convert the expression to the expected type";
pub const TYC_ERROR_INCORRECT_AS_RIGHT_OPERAND: &str = "TypeCheckerError: `as` right operand should be a typeof expression";


// IdGenerator errors
pub const IDG_ERROR_CONSTANT_OPERATION: &str = "IdGeneratorError: This operator cannot be used with a constant";
pub const IDG_ERROR_NOT_UNIQUE_VAR_CONST: &str = "IdGeneratorError: Cannot declare twice a variable or constant with the same name in the same scope";
pub const IDG_ERROR_UNDEFINED_VAR_CONST: &str = "IdGeneratorError: Cannot call an undefined variable or constant";
pub const IDG_ERROR_OPERATOR_EXPECTED_VAR_CONST: &str = "IdGeneratorError: The operator cannot be applied to a non var-const-call operand";


// Analyzer errors
pub const ANL_ERROR_TOO_FEW_ARGUMENTS: &str = "AnalyzerError: Too many arguments were given";
pub const ANL_ERROR_TOO_MANY_ARGUMENTS: &str = "AnalyzerError: Too many arguments were given";
pub const ANL_ERROR_UNKNOWN_BUILTIN_FUNCTION_CALL: &str = "AnalyzerError: Cannot call an undefined builtin-function";
pub const ANL_ERROR_EXTRACT_GLOBALS: &str = "AnalyzerError: Failed to extract globals";
pub const ANL_ERROR_UNEXPECTED_PARAMETER: &str = "AnalyzerError: The parameter is not a valid expression";
pub const ANL_ERROR_UNEXPECTED_RETURN: &str = "AnalyzerError: The return expression is not a valid expression";
pub const ANL_ERROR_UNEXPECTED_VAR_CONST_EXPRESSION: &str = "AnalyzerError: The var/const expression is not a valid expression";
pub const ANL_ERROR_UNEXPECTED_OPERAND: &str = "AnalyzerError: The operand is not a valid expression";
pub const ANL_ERROR_UNEXPECTED_IF_CONDITION: &str = "AnalyzerError: The if condition is not a valid expression";
pub const ANL_ERROR_UNEXPECTED_WHILE_CONDITION: &str = "AnalyzerError: The while condition is not a valid expression";
pub const ANL_ERROR_UNEXPECTED_TERNARY_CONDITION: &str = "AnalyzerError: The ternary-operation condition is not a valid expression";
pub const ANL_ERROR_UNEXPECTED_TERNARY_TRUE: &str = "AnalyzerError: The ternary-operation true expression is not a valid expression";
pub const ANL_ERROR_UNEXPECTED_TERNARY_FALSE: &str = "AnalyzerError: The ternary-operation false expression is not a valid expression";
pub const ANL_ERROR_UNEXPECTED_GLOBAL_EXPRESSION: &str = "AnalyzerError: The global expression is not a valid expression";
pub const ANL_ERROR_UNEXPECTED_FOR_CONDITION: &str = "AnalyzerError: The for condition is not a valid expression";
pub const ANL_ERROR_INCORRECT_VAR_CONST_BUILTIN: &str = "AnalyzerError: An unknown builtin variable or constant was found";
pub const ANL_ERROR_USER_DEFINED_FUNCTION_CALL: &str = "AnalyzerError: Cannot call a user defined function";

// Emitter errors
pub const EMT_ERROR_OUTPUT_FILE: &str = "EmitterError: Failed to open the output file at";
pub const EMT_ERROR_WRITING_U8: &str = "EmitterError: Failed to emit a 8-bit word";
pub const EMT_ERROR_WRITING_U16: &str = "EmitterError: Failed to emit a 16-bit word";
pub const EMT_ERROR_WRITING_U32: &str = "EmitterError: Failed to emit a 32-bit word";
pub const EMT_ERROR_WRITING_U64: &str = "EmitterError: Failed to emit a 64-bit word";
pub const EMT_ERROR_WRITING_F32: &str = "EmitterError: Failed to emit a 32-bit floating-word";
pub const EMT_ERROR_WRITING_F64: &str = "EmitterError: Failed to emit a 64-bit floating-word";
pub const EMT_ERROR_WRITING_STRING: &str = "EmitterError: Failed to emit a string literal";
pub const EMT_ERROR_INCORRECT_UNARY_OPERATOR: &str = "EmitterError: An unsupported unary operator was found";
pub const EMT_ERROR_INCORRECT_BINARY_OPERATOR: &str = "EmitterError: An unsupported binary operator was found";
pub const EMT_ERROR_INCORRECT_LITERAL: &str = "EmitterError: An unsupported literal type was found";