use super::*;
use portable_pty::CommandBuilder;
use std::ffi::OsString;
#[derive(Default)]
pub struct Cli {
    pub settings: bool,
    pub file: Option<PathBuf>,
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
                if cli.settings || terminal {
                    return Err("--settings");
                }
                cli.settings = true;
                continue;
            }
            if opt != "--config" {
                if cli.settings {
                    return Err("--settings [--config PATH]");
                }
                terminal = true;
            }
            let value = args
                .next()
                .filter(|v| !v.is_empty())
                .ok_or("--settings | --config | --profile | --working-directory | --title | -e")?;
            match opt.to_str() {
                Some("--config") => cli.file = Some(value.into()),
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
                    return Err(
                        "--settings | --config | --profile | --working-directory | --title | -e",
                    );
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
