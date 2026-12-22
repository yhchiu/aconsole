use super::*;
use portable_pty::CommandBuilder;
use std::ffi::OsString;
#[derive(Default)]
pub struct Cli {
    pub settings: bool,
    pub file: Option<PathBuf>,
    /// Text for `--explain-font`.
    pub explain: Option<String>,
    profile: Option<String>,
    cwd: Option<PathBuf>,
    pub title: String,
    execute: Vec<OsString>,
}
impl Cli {
    pub fn parse(mut args: impl Iterator<Item = OsString>) -> Result<Self, &'static str> {
        let mut cli = Self::default();
        let mut terminal = false;
        while let Some(opt) = args.next() {
            if opt == "--settings" {
                if cli.settings || terminal || cli.explain.is_some() {
                    return Err("--settings");
                }
                cli.settings = true;
                continue;
            }
            let explain = opt == "--explain-font";
            if opt != "--config" {
                if cli.settings {
                    return Err("--settings [--config PATH]");
                }
                if cli.explain.is_some() || explain && terminal {
                    return Err("--explain-font TEXT [--config PATH]");
                }
                terminal = !explain;
            }
            let value = args.next().filter(|v| !v.is_empty()).ok_or(OPTIONS)?;
            match opt.to_str() {
                Some("--config") => cli.file = Some(value.into()),
                Some("--explain-font") => {
                    cli.explain = Some(value.into_string().map_err(|_| "--explain-font")?)
                }
                Some("--profile") => {
                    cli.profile = Some(value.into_string().map_err(|_| "--profile")?)
                }
                Some("--title") => {
                    cli.title = history::title(&value.into_string().map_err(|_| "--title")?)
                }
                Some("--working-directory") => {
                    cli.cwd = Some(
                        PathBuf::from(value)
                            .canonicalize()
                            .ok()
                            .filter(|p| p.is_dir())
                            .ok_or("--working-directory")?,
                    )
                }
                Some("-e") => {
                    cli.execute.push(value);
                    cli.execute.extend(args);
                    break;
                }
                _ => {
                    return Err(OPTIONS);
                }
            }
        }
        Ok(cli)
    }
    pub fn command(&self, c: &Config) -> Result<(String, CommandBuilder), &'static str> {
        let id = self.profile.as_deref();
        if id.is_some() && c.profile(id).is_none() {
            return Err("--profile");
        }
        let (mut name, mut cmd) = c.command(id);
        if !self.execute.is_empty() {
            let mut direct = CommandBuilder::from_argv(self.execute.clone());
            for (k, v) in cmd.iter_extra_env_as_str() {
                direct.env(k, v)
            }
            name = program_name(&self.execute[0].to_string_lossy());
            cmd = direct;
        }
        if let Some(dir) = self
            .cwd
            .clone()
            .or_else(|| directory(c, id, std::env::current_dir().ok()))
        {
            cmd.cwd(dir)
        }
        Ok((name, cmd))
    }
}

/// Use the invoking terminal for command output without allocating a console.
pub fn attach_parent_console() {
    #[cfg(windows)]
    {
        use windows_sys::Win32::System::Console::{ATTACH_PARENT_PROCESS, AttachConsole};
        // SAFETY: the documented parent sentinel needs no handles or pointers.
        // An absent parent console is normal, e.g. when output goes to a pipe.
        unsafe { AttachConsole(ATTACH_PARENT_PROCESS) };
    }
}

/// Shown when an option is unknown.
const OPTIONS: &str =
    "--settings | --explain-font | --config | --profile | --working-directory | --title | -e";

pub fn invalid(opt: &str) -> ! {
    attach_parent_console();
    let l = Lang::new("auto", &sys_locale::get_locale().unwrap_or_default());
    eprintln!("{} — {opt}", l.tr("Invalid argument", "無效參數"));
    std::process::exit(2)
}
#[test]
fn argv() {
    let c = Config::parse("[profiles.test]\nprogram='abc'\nenv={ACONSOLE_TEST='1'}").unwrap();
    let cli = Cli::parse(
        [
            "--profile",
            "test",
            "--working-directory",
            ".",
            "-e",
            "app name",
            "--title",
            "a b",
            "",
        ]
        .into_iter()
        .map(OsString::from),
    )
    .unwrap();
    let (_, cmd) = cli.command(&c).unwrap();
    assert_eq!(cmd.get_argv(), &cli.execute);
    assert!(cmd.get_env("ACONSOLE_TEST").is_some());
    assert!(cmd.get_cwd().is_some());
    assert!(Cli::parse([OsString::from("-e")].into_iter()).is_err())
}

#[test]
fn explaining_fonts_accepts_only_a_text_and_a_config() {
    let parse = |args: &[&str]| Cli::parse(args.iter().map(OsString::from));
    for args in [
        ["--explain-font", "-e 繁", "--config", "a.toml"],
        ["--config", "a.toml", "--explain-font", "-e 繁"],
    ] {
        let cli = parse(&args).unwrap();
        assert_eq!(cli.explain.as_deref(), Some("-e 繁"));
        assert_eq!(cli.file, Some("a.toml".into()));
    }
    assert!(parse(&["--explain-font"]).is_err());
    assert!(parse(&["--explain-font", ""]).is_err());
    assert!(parse(&["--explain-font", "a", "--explain-font", "b"]).is_err());
    for other in [&["--settings"][..], &["--title", "a"], &["-e", "a"]] {
        assert!(parse(&[&["--explain-font", "a"], other].concat()).is_err());
        if other[0] != "-e" {
            assert!(parse(&[other, &["--explain-font", "a"]].concat()).is_err());
        }
    }
    // Arguments of the program to run are not ours.
    let cli = parse(&["-e", "tool", "--explain-font", "a"]).unwrap();
    assert!(cli.explain.is_none() && cli.execute.len() == 3);
}

#[test]
fn settings_accepts_only_config_and_leaves_execute_arguments_alone() {
    let parse = |args: &[&str]| Cli::parse(args.iter().map(OsString::from));
    assert!(parse(&["--settings"]).unwrap().file.is_none());
    let path = "new directory/設定 檔.toml";
    for args in [
        ["--settings", "--config", path],
        ["--config", path, "--settings"],
    ] {
        let cli = parse(&args).unwrap();
        assert!(cli.settings);
        assert_eq!(cli.file, Some(path.into()));
    }
    for opt in [
        "--profile",
        "--title",
        "--working-directory",
        "-e",
        "--font-license",
    ] {
        assert!(parse(&["--settings", opt, "."]).is_err());
        if opt != "-e" {
            assert!(parse(&[opt, ".", "--settings"]).is_err());
        }
    }
    assert!(parse(&["--settings", "--settings"]).is_err());
    let cli = parse(&["-e", "other", "--settings", "--config", path]).unwrap();
    assert!(!cli.settings);
    assert_eq!(cli.execute, ["other", "--settings", "--config", path]);
}
