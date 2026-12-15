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
