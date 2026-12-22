use crate::{
    config::{Config, Profile},
    session::shell,
};
use portable_pty::CommandBuilder;
/// A short tab title for a program: "bash" for "/bin/bash".
pub fn program_name(program: &str) -> String {
    let path = std::path::Path::new(program);
    // Windows shells are known without their extension.
    let name = match path.extension() {
        Some(e) if cfg!(windows) && e.eq_ignore_ascii_case("exe") => path.file_stem(),
        _ => path.file_name(),
    };
    name.map_or_else(|| program.into(), |n| n.to_string_lossy().into_owned())
}
impl Config {
    pub fn profile(&self, name: Option<&str>) -> Option<&Profile> {
        let name = name.or_else(|| self.general.as_ref()?.default_profile.as_deref());
        if let Some(id) = name {
            self.profiles.get(id)
        } else {
            self.shell.as_ref()
        }
    }
    pub fn command(&self, name: Option<&str>) -> (String, CommandBuilder) {
        let Some(p) = self.profile(name) else {
            return (program_name(&shell()), CommandBuilder::new(shell()));
        };
        let mut c = CommandBuilder::new(&p.program);
        if let Some(args) = &p.args {
            c.args(args)
        }
        for (k, v) in p.env.iter().flatten() {
            c.env(k, v)
        }
        let name = p.name.clone();
        (name.unwrap_or_else(|| program_name(&p.program)), c)
    }
}
#[test]
fn titles_name_the_program_without_its_path() {
    for (program, title) in [
        ("/usr/bin/fish", "fish"),
        ("sh", "sh"),
        ("./run me", "run me"),
        ("/", "/"),
    ] {
        assert_eq!(program_name(program), title);
    }
    let c = Config::parse(
        "[shell]\nprogram='/bin/sh'\n[profiles.a]\nprogram='/bin/sh'\nname='/my/name'",
    )
    .unwrap();
    assert_eq!(c.command(None).0, "sh");
    // A name chosen by the user is never shortened, and the full path still runs.
    assert_eq!(c.command(Some("a")).0, "/my/name");
    assert_eq!(c.command(None).1.get_argv()[0], "/bin/sh");
    assert!(!Config::safe().command(None).0.contains('/'));
}
#[cfg(windows)]
#[test]
fn titles_drop_the_executable_extension() {
    assert_eq!(program_name(r"C:\Windows\System32\cmd.EXE"), "cmd");
    assert_eq!(program_name("powershell.exe"), "powershell");
}
#[test]
fn isolation() {
    let c=Config::parse("[shell]\nprogram='sh'\n[profiles.a]\nprogram='a b'\nargs=['one two']\nenv={ACONSOLE_TEST='1'}").unwrap();
    let (_, cmd) = c.command(Some("a"));
    assert_eq!(cmd.get_argv()[1], "one two");
    assert!(cmd.get_env("ACONSOLE_TEST").is_some());
    assert_eq!(c.command(None).0, "sh");
    assert!(c.command(None).1.get_env("ACONSOLE_TEST").is_none());
}
use std::path::PathBuf;
pub fn local(pid: Option<u32>, osc: Option<&str>) -> Option<PathBuf> {
    if !cfg!(target_os = "linux") {
        return None;
    }
    let cwd = std::fs::read_link(format!("/proc/{}/cwd", pid?)).ok()?;
    if let Some(uri) = osc {
        let u = url::Url::parse(uri).ok()?;
        if u.to_file_path().ok()?.canonicalize().ok()? != cwd {
            return None;
        }
    }
    Some(cwd)
}
pub fn directory(c: &Config, p: Option<&str>, current: Option<PathBuf>) -> Option<PathBuf> {
    let policy = c.tabs.new_tab_directory.as_str();
    let profile = c.profile(p).and_then(|p| p.working_directory.clone());
    let valid = |p: &PathBuf| p.is_dir() && std::fs::read_dir(p).is_ok();
    match policy {
        "home" => None,
        "profile" => profile.filter(valid),
        _ => current.filter(valid).or_else(|| profile.filter(valid)),
    }
    .or_else(std::env::home_dir)
}
#[cfg(target_os = "linux")]
#[test]
fn local_only() {
    let id = Some(std::process::id());
    let pwd = std::env::current_dir().unwrap();
    assert_eq!(local(id, None), Some(pwd.clone()));
    assert_eq!(local(id, Some("file://remote.example/tmp")), None);
    assert_eq!(
        directory(&Config::safe(), None, Some(pwd.clone())),
        Some(pwd)
    );
}
