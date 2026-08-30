use crate::utils::constants::errors;
use std::collections::HashMap;
use std::ffi::{OsStr, OsString};

#[derive(PartialEq, Eq, Hash, Clone, Debug)]
pub enum ApicOptionKind {
    Bad,

    Init, Build, Help, Version, Lsp,

    SourcePath, OutputPath,

    ShowNodes,

    WarningsAsErrors,
}

pub struct ApicOptions {
    options: HashMap<ApicOptionKind, String>,
}

impl ApicOptions {
    pub fn new(args: Vec<OsString>) -> ApicOptions {
        let mut options = HashMap::<ApicOptionKind, String>::new();

        if args.len() < 2 {
            options.insert(ApicOptionKind::Bad, errors::OPT_ERROR_NO_ARGUMENT.into());
            return ApicOptions { options };
        }

        if let Some(command) = ApicOptions::handle_command(args[1].as_os_str()) {
            options.insert(command, String::new());
        } else {
            options.insert(ApicOptionKind::Bad, errors::OPT_ERROR_UNKNOWN_COMMAND.into());
            return ApicOptions { options };
        }

        let mut awaited_kind: Option<ApicOptionKind> = None;
        let mut awaited_cmd: Option<&str> = None;

        for i in 2..args.len() {
            let arg = args[i].as_os_str();

            if *arg.as_encoded_bytes().get(0).unwrap_or(&b'\0') == b'-' {
                if let Some(cmd) = awaited_cmd {
                    options.insert(ApicOptionKind::Bad, format!("{}: `{}`", errors::OPT_ERROR_OPTION_EXPECTED_VALUE, cmd));
                    return ApicOptions { options };
                }

                match arg.to_str() {
                    Some("-i") => {
                        awaited_kind = Some(ApicOptionKind::SourcePath);
                        awaited_cmd = Some("-i");
                    },

                    Some("-o") => {
                        awaited_kind = Some(ApicOptionKind::OutputPath);
                        awaited_cmd = Some("-o");
                    },

                    Some("--nodes") => {
                        options.insert(ApicOptionKind::ShowNodes, String::new());
                    },

                    Some("--werror") => {
                        options.insert(ApicOptionKind::WarningsAsErrors, String::new());
                    },

                    _ => {
                        options.insert(ApicOptionKind::Bad, format!("{}: `{}`", errors::OPT_ERROR_INVALID_OPTION, arg.to_str().unwrap_or("")));
                        return ApicOptions { options };
                    }
                }
            } else {
                if let Some(kind) = awaited_kind.clone() {
                    let value = arg.to_str().unwrap_or("");
                    options.insert(kind, value.into());
                    awaited_cmd = None;
                    awaited_kind = None;
                } else {
                    options.insert(ApicOptionKind::Bad, format!("{}: `{}`", errors::OPT_ERROR_VALUE_UNEXPECTED, arg.to_str().unwrap_or("")));
                    return ApicOptions { options };
                }
            }
        }

        if let Some(cmd) = awaited_cmd {
            options.insert(ApicOptionKind::Bad, format!("{}: `{}`", errors::OPT_ERROR_AWAITED_VALUE, cmd));
            return ApicOptions { options };
        }

        ApicOptions { options }
    }

    pub fn option(&self, kind: ApicOptionKind) -> Option<&str> {
        if let Some(opt) = self.options.get(&kind) {
            Some(opt.as_str())
        } else {
            None
        }
    }

    fn handle_command(command: &OsStr) -> Option<ApicOptionKind> {
        match command.to_str() {
            Some("help") => Some(ApicOptionKind::Help),
            Some("init") => Some(ApicOptionKind::Init),
            Some("build") => Some(ApicOptionKind::Build),
            Some("version") => Some(ApicOptionKind::Version),
            Some("lsp") => Some(ApicOptionKind::Lsp),

            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::utils::options::{ApicOptionKind, ApicOptions};
    use std::ffi::OsString;

    #[test]
    fn test_options() {
        fn check(name: &str, args: Vec<OsString>, expected: Vec<ApicOptionKind>) {
            let options = ApicOptions::new(args);
            for ok in expected.iter() {
                assert!(options.option(ok.clone()).is_some(), "{}-test should have an option {:?}", name, ok);
            }
        }

        // Simple command
        check("empty", vec![OsString::new()], vec![ApicOptionKind::Bad]);
        check("help", vec![OsString::new(), OsString::from("help")], vec![ApicOptionKind::Help]);
        check("version", vec![OsString::new(), OsString::from("version")], vec![ApicOptionKind::Version]);

        // Complex command
        check(
            "build",
            vec![OsString::new(), OsString::from("build"), OsString::from("-i"), OsString::from("file_path")],
            vec![ApicOptionKind::Build, ApicOptionKind::SourcePath]
        );
    }
}