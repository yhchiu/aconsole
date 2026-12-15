use crate::{
    config::{Config, Profile},
    session::shell,
};
use portable_pty::CommandBuilder;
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
            return (shell(), CommandBuilder::new(shell()));
        };
        let mut c = CommandBuilder::new(&p.program);
        if let Some(args) = &p.args {
            c.args(args)
        }
        for (k, v) in p.env.iter().flatten() {
            c.env(k, v)
        }
        (p.name.clone().unwrap_or_else(|| p.program.clone()), c)
    }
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
