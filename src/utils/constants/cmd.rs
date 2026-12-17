pub const APIC_VERSION: &str = env!("CARGO_PKG_VERSION");

pub const APIC_HELP_MESSAGE: &str = "\
Usage: apic <command> [options]

Commands:
  init        Initialize a new Apica workspace
  build       Compile Apica source files into bytecode
  pack        Package a bytecode file and its assets into an Apica Distribuable (.apd)
  doc         Write the documentation of the source files into an HTML page
  lsp         Start the Apica Language Server
  version     Print the compiler version
  help        Print this help message

Options:
  -i <path>   Input main source file path (build, doc), input bytecode file path (pack)
  -o <path>   Output bytecode file path (build), output .apd file path (pack),
              output HTML file path (doc)
  -a <dirs>   Asset directories to package, separated by ';' (pack)
  --nodes     Display the generated AST nodes
  --werror    Treat warnings as errors
  --no-debug  Leave out the names and lines shown in runtime errors (build)
  --release   Keep the `#if release` code instead of the `#if debug` code, and leave
              out the names and lines shown in runtime errors (build)";

/// Page written by `apic doc` without `-o`.
pub const DEFAULT_DOCUMENTATION_PATH: &str = "doc.html";

pub const APIC_MAIN_SOURCE_FILE: &str = "\
// Basic apica main file - automatically generated

specs {
  id: \"App ID\",
  title: \"App title\",
  version: \"App version\"
}

entry init {}

entry update {}

entry quit {}
";