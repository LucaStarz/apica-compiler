pub const PAR_NOT_SEPARATED_STATEMENTS: &str =
    "Statements must be separated by a newline or semicolon";
pub const PAR_BRACE_AWAITED: &str = "Expected closing '}'";
pub const PAR_ENTRYPOINT_OUT_OF_MAIN_SCOPE: &str =
    "Entrypoint must be declared at top-level scope";
pub const PAR_UNKNOWN_ENTRYPOINT: &str = "Unknown entrypoint name";
pub const PAR_ENTRYPOINT_WITHOUT_COMPOUND: &str =
    "Expected '{' after entrypoint declaration";
pub const PAR_SPECS_WITHOUT_COMPOUND: &str = "Expected '{' after 'specs'";
pub const PAR_UNTERMINATED_SPECS: &str = "Expected closing '}' for 'specs' block";
pub const PAR_SPECS_OUT_OF_MAIN_SCOPE: &str =
    "'specs' block must be declared at top-level scope";
pub const PAR_SPEC_WITHOUT_ID: &str = "Expected specification identifier";
pub const PAR_SPEC_WITHOUT_COLON: &str = "Expected ':' after specification identifier";
pub const PAR_SPEC_UNKNOWN_ID: &str = "Unknown specification identifier";
pub const PAR_SPEC_STRING_INCORRECT: &str = "Specification expects a string literal";
pub const PAR_SPEC_BOOL_INCORRECT: &str = "Specification expects a boolean literal";
pub const PAR_SPEC_UINT_INCORRECT: &str =
    "Specification expects an unsigned integer literal";
pub const PAR_VAR_CONST_WITHOUT_ID: &str =
    "Expected identifier in variable or constant declaration";
pub const PAR_VAR_CONST_INCORRECT_TYPE: &str = "Expected type identifier after ':'";
pub const PAR_VAR_CONST_WITHOUT_ANYTHING: &str =
    "Declaration must specify a type, an initial value, or both";
pub const PAR_IF_WITHOUT_LEFT_PARENTHESIS: &str = "Expected '(' after 'if'";
pub const PAR_UNTERMINATED_IF_CONDITION: &str = "Expected ')' after 'if' condition";
pub const PAR_DO_WITHOUT_WHILE: &str = "Expected 'while' after the body of 'do'";
pub const PAR_WHILE_WITHOUT_LEFT_PARENTHESIS: &str = "Expected '(' after 'while'";
pub const PAR_UNTERMINATED_WHILE_CONDITION: &str = "Expected ')' after 'while' condition";
pub const PAR_FOR_WITHOUT_LEFT_PARENTHESIS: &str = "Expected '(' after 'for'";
pub const PAR_UNTERMINATED_FOR: &str = "Expected ')' after 'for' clauses";
pub const PAR_FOREACH_WITHOUT_LEFT_PARENTHESIS: &str = "Expected '(' after 'foreach'";
pub const PAR_FOREACH_WITHOUT_CONST: &str = "Expected 'const' before the variables of 'foreach'";
pub const PAR_FOREACH_WITHOUT_VARIABLE: &str = "Expected the name of a variable in 'foreach'";
pub const PAR_FOREACH_TOO_MANY_VARIABLES: &str = "'foreach' takes one or two variables";
pub const PAR_FOREACH_WITHOUT_IN: &str = "Expected 'in' before the collection of 'foreach'";
pub const PAR_UNTERMINATED_FOREACH: &str = "Expected ')' after the collection of 'foreach'";
pub const PAR_PARENTHESIS_AWAITED: &str = "Expected closing ')'";
pub const PAR_INCORRECT_TOKEN: &str = "Unexpected token in expression";
pub const PAR_TERNARY_SEPARATOR_CONDITION_TRUE_EXPRESSION: &str =
    "Expected ':' after ternary condition";
pub const PAR_TERNARY_SEPARATOR_TRUE_FALSE_EXPRESSION: &str =
    "Expected ':' after ternary true branch";
pub const PAR_PACKAGE_CALL: &str = "Expected variable or function call after '::'";
pub const PAR_COMMA_BETWEEN_PARAMS: &str = "Expected ',' between function call arguments";
pub const PAR_UNTERMINATED_FUNCTION_CALL: &str =
    "Expected ')' after function call arguments";
pub const PAR_TYPEOF_WITHOUT_LESS_CHARACTER: &str = "Expected '<' after 'typeof'";
pub const PAR_TYPEOF_INCORRECT_TYPE: &str = "Expected type identifier inside 'typeof<...>'";
pub const PAR_UNTERMINATED_TYPEOF: &str = "Expected '>' after 'typeof' type";
pub const PAR_INVALID_LITERAL: &str = "Invalid literal value or overflow";
pub const PAR_FUNC_OUT_OF_MAIN_SCOPE: &str = "Function declaration must be in global scope";
pub const PAR_FUNC_WITHOUT_ID: &str = "Expected function name after `func`";
pub const PAR_FUNC_WITHOUT_LEFT_PARENTHESIS: &str = "Expected `(` after function name";
pub const PAR_TRY_WITHOUT_COMPOUND: &str = "Expected '{' after 'try'";
pub const PAR_TRY_WITHOUT_CATCH: &str = "Expected at least one 'catch' block after 'try'";
pub const PAR_CATCH_WITHOUT_ID: &str = "Expected identifier in 'catch' clause";
pub const PAR_CATCH_EXPECTED_ERROR_NAME: &str =
    "Expected error name identifier after ':' in 'catch' clause";
pub const PAR_UNTERMINATED_CATCH_PARAM: &str = "Expected ')' after 'catch' parameter";
pub const PAR_CATCH_WITHOUT_COMPOUND: &str = "Expected '{' after 'catch'";
pub const PAR_FINALLY_WITHOUT_COMPOUND: &str = "Expected '{' after 'finally'";
pub const PAR_UNTERMINATED_LIST_ACCESSOR: &str = "Expected ']' after index expression";
pub const PAR_UNTERMINATED_LIST_LITERAL: &str = "Expected ']' to close list literal";
pub const PAR_UNTERMINATED_INTERPOLATION: &str =
    "Expected '}' to close interpolation in formatted string";
pub const PAR_UNMATCHED_INTERPOLATION_BRACE: &str =
    "Unmatched '}' in formatted string (use '}}' for a literal brace)";
pub const PAR_EMPTY_INTERPOLATION: &str = "Empty interpolation in formatted string";
pub const PAR_LAMBDA_WITHOUT_LEFT_PARENTHESIS: &str = "Expected `(` after `lambda`";
pub const PAR_LAMBDA_WITHOUT_COMPOUND: &str = "Expected '{' before the body of the lambda";
pub const PAR_ENUM_OUT_OF_MAIN_SCOPE: &str = "Enumeration declaration must be in global scope";
pub const PAR_ENUM_WITHOUT_ID: &str = "Expected enumeration name after `enum`";
pub const PAR_ENUM_WITHOUT_COMPOUND: &str = "Expected '{' after the enumeration name";
pub const PAR_ENUM_MEMBER_WITHOUT_ID: &str = "Expected enumeration member name";
pub const PAR_ENUM_UNTERMINATED: &str = "Expected '}' to close the enumeration";
pub const PAR_STRUCT_OUT_OF_MAIN_SCOPE: &str = "Structure declaration must be in global scope";
pub const PAR_STRUCT_WITHOUT_ID: &str = "Expected structure name after `struct`";
pub const PAR_STRUCT_WITHOUT_COMPOUND: &str = "Expected '{' after the structure name";
pub const PAR_STRUCT_UNTERMINATED: &str = "Expected '}' to close the structure";
pub const PAR_STRUCT_MEMBER_WITHOUT_VISIBILITY: &str =
    "Every attribute and method of a structure must be declared `public` or `private`";
pub const PAR_STRUCT_INVALID_MEMBER: &str =
    "Expected an attribute (`var` / `const`), a method (`func`) or a `constructor`";
pub const PAR_STRUCT_FIELD_WITHOUT_TYPE: &str = "A structure attribute must declare its type";
pub const PAR_STRUCT_STATIC_CONSTRUCTOR: &str = "A constructor builds an instance: it cannot be `static`";
pub const PAR_STRUCT_PRIVATE_CONSTRUCTOR: &str = "Constructors are always public";
pub const PAR_CONSTRUCTOR_WITH_RETURN_TYPE: &str =
    "A constructor has no return type: it returns the new instance"; 
pub const PAR_EXPORT_OUT_OF_MAIN_SCOPE: &str = "`export` can only be used at top level";
pub const PAR_EXPORT_WITHOUT_DECLARATION: &str =
    "`export` must be followed by `var`, `const`, `func` or `enum`";
pub const PAR_IMPORT_OUT_OF_MAIN_SCOPE: &str = "`import` can only be used at top level";
pub const PAR_IMPORT_WITHOUT_PATH: &str = "Expected the path of the imported file, as a string";
pub const PAR_IMPORT_WITHOUT_AS: &str = "Expected `as` after the path of the imported file";
pub const PAR_IMPORT_WITHOUT_ALIAS: &str = "Expected the name of the import after `as`";
pub const PAR_UNTERMINATED_IMPORT: &str = "Expected ')' to close the import list";
pub const PAR_MEMBER_NAME_AWAITED: &str = "Expected a member name after `.`";

pub const PAR_SWITCH_WITHOUT_LEFT_PARENTHESIS: &str = "Expected `(` after `switch`";
pub const PAR_UNTERMINATED_SWITCH_VALUE: &str = "Expected `)` after the value of the `switch`";
pub const PAR_SWITCH_WITHOUT_COMPOUND: &str = "Expected '{' before the cases of the `switch`";
pub const PAR_SWITCH_UNTERMINATED: &str = "Expected '}' to close the `switch`";
pub const PAR_SWITCH_WITHOUT_CASE: &str = "`switch` has no `case` nor `default`";
pub const PAR_SWITCH_CASE_AWAITED: &str = "Expected `case` or `default` in the `switch`";
pub const PAR_CASE_WITHOUT_VALUE: &str = "Expected a value after `case`";
pub const PAR_CASE_WITHOUT_COLON: &str = "Expected ':' before the statements of the branch";
pub const PAR_DUPLICATE_DEFAULT: &str = "`switch` already has a `default`";
pub const PAR_CASE_OUT_OF_SWITCH: &str =
    "`case` and `default` can only be used directly in a `switch`";
pub const PAR_JUMP_OUT_OF_LOOP: &str =
    "`break` and `continue` can only be used in a loop (a `case` ends by itself, without `break`)";
