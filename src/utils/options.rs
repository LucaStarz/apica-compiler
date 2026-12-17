use crate::utils::constants::errors::options as opt_err;

#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ApicOptionKind {
    Bad = 0,
    Init = 1,
    Build = 2,
    Help = 3,
    Version = 4,
    Lsp = 5,
    SourcePath = 6,
    OutputPath = 7,
    ShowNodes = 8,
    WarningsAsErrors = 9,
    Pack = 10,
    AssetDirectories = 11,
    NoDebugInfo = 12,
    Doc = 13,
    Release = 14,
}

const OPTION_COUNT: usize = 15;

#[derive(Clone, Copy)]
enum FlagAction {
    Value(ApicOptionKind),
    Toggle(ApicOptionKind),
}

#[derive(Debug, Clone, Default)]
pub struct ApicOptions {
    options: [Option<String>; OPTION_COUNT],
}

impl ApicOptions {
    pub fn empty() -> Self {
        Self::default()
    }

    pub fn init<S: AsRef<str>>(args: &[S]) -> Self {
        let mut s = Self::empty();
        if args.len() < 2 {
            s.set(ApicOptionKind::Bad, opt_err::OPT_NO_ARGUMENT);
            return s;
        }

        let cmd = match args[1].as_ref() {
            "help" => ApicOptionKind::Help,
            "init" => ApicOptionKind::Init,
            "build" => ApicOptionKind::Build,
            "version" => ApicOptionKind::Version,
            "lsp" => ApicOptionKind::Lsp,
            "pack" => ApicOptionKind::Pack,
            "doc" => ApicOptionKind::Doc,
            _ => {
                s.set(ApicOptionKind::Bad, opt_err::OPT_UNKNOWN_COMMAND);
                return s;
            }
        };
        s.set(cmd, "");

        let mut awaited_kind: Option<ApicOptionKind> = None;
        let mut awaited_cmd: Option<&str> = None;

        for raw_arg in &args[2..] {
            let arg = raw_arg.as_ref();
            // Language clients add `--stdio` to the server command: it is the only
            // transport of `apic lsp`, so the flag is accepted and has no effect.
            if cmd == ApicOptionKind::Lsp && arg == "--stdio" {
                continue;
            }
            if arg.starts_with('-') {
                if let Some(prev_cmd) = awaited_cmd {
                    return s.fail_fmt(format!(
                        "{}: `{prev_cmd}`",
                        opt_err::OPT_OPTION_EXPECTED_VALUE
                    ));
                }

                let action = match arg {
                    "-i" => FlagAction::Value(ApicOptionKind::SourcePath),
                    "-o" => FlagAction::Value(ApicOptionKind::OutputPath),
                    "-a" if cmd == ApicOptionKind::Pack => {
                        FlagAction::Value(ApicOptionKind::AssetDirectories)
                    }
                    "--no-debug" if cmd == ApicOptionKind::Build => {
                        FlagAction::Toggle(ApicOptionKind::NoDebugInfo)
                    }
                    "--release" if cmd == ApicOptionKind::Build => FlagAction::Toggle(ApicOptionKind::Release),
                    // Nothing to show: `doc` only reads the declarations.
                    "--nodes" if cmd != ApicOptionKind::Doc => FlagAction::Toggle(ApicOptionKind::ShowNodes),
                    "--werror" => FlagAction::Toggle(ApicOptionKind::WarningsAsErrors),
                    _ => return s.fail_fmt(format!("{}: `{arg}`", opt_err::OPT_INVALID_OPTION)),
                };

                match action {
                    FlagAction::Value(kind) => {
                        awaited_kind = Some(kind);
                        awaited_cmd = Some(arg);
                    }
                    FlagAction::Toggle(kind) => s.set(kind, ""),
                }
            } else if let Some(kind) = awaited_kind {
                s.set(kind, arg);
                awaited_kind = None;
                awaited_cmd = None;
            } else {
                return s.fail_fmt(format!("{}: `{arg}`", opt_err::OPT_VALUE_UNEXPECTED));
            }
        }

        if let Some(prev_cmd) = awaited_cmd {
            return s.fail_fmt(format!("{}: `{prev_cmd}`", opt_err::OPT_AWAITED_VALUE));
        }

        s
    }

    #[inline]
    pub fn option(&self, kind: ApicOptionKind) -> Option<&str> {
        self.options[kind as usize].as_deref()
    }

    /// Asset directories of `apic pack -a "dir1;dir2"`, empty entries skipped.
    pub fn asset_directories(&self) -> Vec<&str> {
        self.option(ApicOptionKind::AssetDirectories)
            .map(|dirs| dirs.split(';').map(str::trim).filter(|d| !d.is_empty()).collect())
            .unwrap_or_default()
    }

    #[inline]
    pub fn has(&self, kind: ApicOptionKind) -> bool {
        self.options[kind as usize].is_some()
    }

    fn set(&mut self, kind: ApicOptionKind, val: impl Into<String>) {
        self.options[kind as usize] = Some(val.into());
    }

    fn fail_fmt(mut self, msg: String) -> Self {
        self.set(ApicOptionKind::Bad, msg);
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn valid_commands_and_flags() {
        let opts = ApicOptions::init(&[
            "apic", "build", "-i", "src/main.ap", "-o", "out.apb", "--nodes", "--werror", "--no-debug",
        ]);
        assert!(!opts.has(ApicOptionKind::Bad));
        assert!(opts.has(ApicOptionKind::Build));
        assert_eq!(opts.option(ApicOptionKind::SourcePath), Some("src/main.ap"));
        assert_eq!(opts.option(ApicOptionKind::OutputPath), Some("out.apb"));
        assert!(opts.has(ApicOptionKind::ShowNodes));
        assert!(opts.has(ApicOptionKind::WarningsAsErrors));
        assert!(opts.has(ApicOptionKind::NoDebugInfo));
        assert!(ApicOptions::init(&["apic", "pack", "--no-debug"]).has(ApicOptionKind::Bad));
        assert!(ApicOptions::init(&["apic", "build", "--release"]).has(ApicOptionKind::Release));
        assert!(ApicOptions::init(&["apic", "doc", "--release"]).has(ApicOptionKind::Bad));
    }

    #[test]
    fn lsp_accepts_the_stdio_flag() {
        let opts = ApicOptions::init(&["apic", "lsp", "--stdio"]);
        assert!(!opts.has(ApicOptionKind::Bad));
        assert!(opts.has(ApicOptionKind::Lsp));
        assert!(ApicOptions::init(&["apic", "build", "--stdio"]).has(ApicOptionKind::Bad));
    }

    #[test]
    fn pack_takes_asset_directories() {
        let opts = ApicOptions::init(&[
            "apic", "pack", "-i", "out.apb", "-a", "assets; fonts;", "-o", "build/Game.apd",
        ]);
        assert!(!opts.has(ApicOptionKind::Bad));
        assert!(opts.has(ApicOptionKind::Pack));
        assert_eq!(opts.option(ApicOptionKind::SourcePath), Some("out.apb"));
        assert_eq!(opts.option(ApicOptionKind::OutputPath), Some("build/Game.apd"));
        assert_eq!(opts.asset_directories(), ["assets", "fonts"]);
        assert!(ApicOptions::init(&["apic", "pack", "-i", "out.apb"]).asset_directories().is_empty());
        // `-a` only belongs to `pack`.
        assert!(ApicOptions::init(&["apic", "build", "-a", "assets"]).has(ApicOptionKind::Bad));
    }

    #[test]
    fn doc_takes_an_input_and_an_output() {
        let opts = ApicOptions::init(&["apic", "doc", "-i", "src/main.apc", "-o", "doc/index.html", "--werror"]);
        assert!(!opts.has(ApicOptionKind::Bad));
        assert!(opts.has(ApicOptionKind::Doc));
        assert_eq!(opts.option(ApicOptionKind::OutputPath), Some("doc/index.html"));
        assert!(ApicOptions::init(&["apic", "doc", "--nodes"]).has(ApicOptionKind::Bad));
    }

    #[test]
    fn error_cases() {
        for bad in [
            &["apic"][..],
            &["apic", "unknown"],
            &["apic", "build", "-i"],
            &["apic", "build", "-i", "--nodes"],
            &["apic", "build", "--invalid"],
            &["apic", "build", "unexpected_value"],
        ] {
            let opts = ApicOptions::init(bad);
            assert!(opts.has(ApicOptionKind::Bad));
        }
    }
}