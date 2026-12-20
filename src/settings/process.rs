use super::*;
use std::{
    io,
    path::Path,
    process::{Command, Stdio},
    sync::mpsc::{self, Receiver},
};

pub(super) const CHILD: &str = "ACONSOLE_SETTINGS_CHILD";
pub(super) const SAVED: i32 = 10;
pub(super) const FRAME: &str = "ACONSOLE_SETTINGS_FRAME";

fn command(path: &Path) -> io::Result<Command> {
    let mut cmd = Command::new(std::env::current_exe()?);
    cmd.arg("--settings")
        .arg("--config")
        .arg(std::path::absolute(path)?)
        .env(CHILD, "1")
        .stdin(Stdio::null());
    for key in [
        "ACONSOLE_PROBE",
        "ACONSOLE_COST",
        "ACONSOLE_BENCH",
        "ACONSOLE_MENUS",
        "ACONSOLE_TRACE",
    ] {
        cmd.env_remove(key);
    }
    if std::env::var_os(FRAME).is_none() {
        cmd.stdout(Stdio::null());
    }
    Ok(cmd)
}

enum Event {
    Started(instance::Endpoint),
    Exited(Option<i32>),
}

pub struct Editor {
    events: Receiver<Event>,
    owner: Option<instance::Endpoint>,
}

impl Editor {
    fn launch(path: PathBuf, wake: Wake, token: Option<String>) -> io::Result<Self> {
        let (sender, events) = mpsc::channel();
        std::thread::Builder::new().spawn(move || {
            // Check outside the event loop: resolving a custom path can do I/O.
            let launch = || -> io::Result<Option<i32>> {
                let endpoint = instance::Endpoint::new(&path)?;
                if endpoint.notify(token.as_deref())? {
                    return Ok(Some(0));
                }
                // The child arbitrates simultaneous launches before creating a window.
                let mut cmd = command(&path)?;
                #[cfg(target_os = "linux")]
                {
                    cmd.env_remove("XDG_ACTIVATION_TOKEN");
                    if let Some(value) = &token {
                        cmd.env("XDG_ACTIVATION_TOKEN", value);
                    }
                }
                let mut child = cmd.spawn()?;
                let _ = sender.send(Event::Started(endpoint));
                wake();
                Ok(child.wait()?.code())
            };
            let _ = sender.send(Event::Exited(launch().ok().flatten()));
            wake();
        })?;
        Ok(Self {
            events,
            owner: None,
        })
    }
}

impl App {
    pub fn open_settings(&mut self) {
        self.editor_events();
        // A launch or a focus request is already in flight.
        if self.editor.as_ref().is_some_and(|e| e.owner.is_none()) {
            return;
        }
        #[cfg(target_os = "linux")]
        let token = self
            .window
            .as_ref()
            .and_then(|w| self.settings_activation.request(w));
        #[cfg(not(target_os = "linux"))]
        let token = None;
        if let Some(owner) = self.editor.as_ref().and_then(|e| e.owner.as_ref()) {
            if owner.notify(token.as_deref()).is_err() {
                self.editor_failed();
            }
            return;
        }
        match Editor::launch(self.path.clone(), self.wake.clone(), token) {
            Ok(editor) => self.editor = Some(editor),
            Err(_) => self.editor_failed(),
        }
    }

    fn editor_failed(&mut self) {
        self.toast_as(
            self.lang.tr(
                "Settings failed. Open again to retry.",
                "設定視窗啟動或執行失敗，請重新開啟。",
            ),
            Tone::Error,
        );
    }

    pub fn editor_events(&mut self) {
        let Some(editor) = &mut self.editor else {
            return;
        };
        while let Ok(event) = editor.events.try_recv() {
            match event {
                Event::Started(owner) => editor.owner = Some(owner),
                Event::Exited(code) => {
                    self.editor = None;
                    match code {
                        Some(SAVED) => self.read_settings(true),
                        Some(0) => (),
                        _ => self.editor_failed(),
                    }
                    return;
                }
            }
        }
    }
}

#[test]
fn launch_only_passes_settings_and_absolute_main_path() {
    let path = Path::new("missing dir/設定.toml");
    let cmd = command(path).unwrap();
    let args = cmd.get_args().collect::<Vec<_>>();
    assert_eq!(args.len(), 3);
    assert_eq!(args[0], "--settings");
    assert_eq!(args[1], "--config");
    assert_eq!(args[2], std::path::absolute(path).unwrap());
    assert!(
        cmd.get_envs()
            .any(|(k, v)| k == "ACONSOLE_PROBE" && v.is_none())
    );
}

#[cfg(all(test, target_os = "linux"))]
#[test]
fn exit_and_notify_share_one_reload_and_keep_live_sessions() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("test.toml");
    let mut a = App::fixture(path.clone(), "read x");
    let mut b = App::fixture(path.clone(), "read x");
    let original = a.active().id;
    let exit = |app: &mut App, code| {
        let (tx, events) = mpsc::channel();
        app.editor = Some(Editor {
            events,
            owner: None,
        });
        tx.send(Event::Exited(code)).unwrap();
        app.editor_events();
        assert!(app.editor.is_none());
    };
    std::fs::write(&path, "[font]\nsize=16.0").unwrap();
    exit(&mut a, Some(0));
    assert_ne!(a.c.font.size, 16.);
    exit(&mut a, None);
    assert_eq!(a.tone, Tone::Error);
    assert!(a.watch.is_none());
    exit(&mut a, Some(SAVED));
    assert_eq!(a.c.font.size, 16.);
    a.offset = 5;
    a.read_settings(false);
    assert_eq!(a.offset, 5);
    b.read_settings(false);
    b.offset = 4;
    exit(&mut b, Some(SAVED));
    assert_eq!(b.offset, 4);
    assert_eq!(a.c, b.c);
    std::fs::write(&path, "[bad").unwrap();
    exit(&mut a, Some(SAVED));
    assert_eq!(a.c, b.c);
    assert_eq!(a.active().id, original);
}
