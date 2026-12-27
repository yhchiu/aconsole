use super::*;
use std::{
    io::{self, Read, Write},
    path::Path,
    process::{Command, Stdio},
    sync::mpsc::{self, Receiver},
};

pub(super) const CHILD: &str = "ACONSOLE_SETTINGS_CHILD";
const ABOUT: &str = "ACONSOLE_SETTINGS_ABOUT";
pub(super) const SAVED: i32 = 10;
const REUSED: i32 = 11;
const FRAME: &str = "ACONSOLE_SETTINGS_FRAME";
const FIRST_FRAME: &[u8] = b"settings_frame\n";

pub(super) fn report_frame() {
    if std::env::var_os(FRAME).is_some() {
        let _ = io::stdout().write_all(FIRST_FRAME);
    }
}

/// How long an input took to show a font list. Written only while measuring.
pub(super) fn report_list(cause: &str, since: std::time::Instant, matches: usize, reads: usize) {
    if std::env::var_os(FRAME).is_some() {
        let us = since.elapsed().as_micros();
        let line = format!("font_list {cause} {us} {matches} {reads}\n");
        // A terminal closes this pipe after the first frame.
        let _ = io::stdout().write_all(line.as_bytes());
    }
}

pub(super) fn launcher() -> Option<u32> {
    std::env::var(CHILD)
        .ok()?
        .parse()
        .ok()
        .filter(|&pid| pid > 0)
}

pub(super) fn initial_target() -> Target {
    if launcher().is_none() {
        return Target::Current;
    }
    match std::env::var(ABOUT).as_deref() {
        Ok("1") => Target::About,
        Ok("snippets") => Target::Snippets,
        Ok("selection") => Target::Selection,
        _ => Target::Current,
    }
}

fn already_open(lang: Lang) -> &'static str {
    lang.tr(
        "The settings window is already open. Switch to it if needed.",
        "設定視窗已開啟，若未顯示請手動切換。",
    )
}

pub fn report_reuse() {
    // Another editor can claim the endpoint between our parent's check and spawn.
    if std::env::var_os(CHILD).is_some() {
        std::process::exit(REUSED);
    }
    // Direct --settings calls return before loading the config or opening a display.
    cli::attach_parent_console();
    let lang = Lang::new("auto", &sys_locale::get_locale().unwrap_or_default());
    eprintln!("{}", already_open(lang));
}

fn command(path: &Path, target: Target) -> io::Result<Command> {
    let mut cmd = Command::new(std::env::current_exe()?);
    cmd.arg("--settings")
        .arg("--config")
        .arg(std::path::absolute(path)?)
        .env(CHILD, std::process::id().to_string())
        .stdin(Stdio::null());
    match target {
        Target::Current => cmd.env_remove(ABOUT),
        Target::About => cmd.env(ABOUT, "1"),
        Target::Snippets => cmd.env(ABOUT, "snippets"),
        Target::Selection => cmd.env(ABOUT, "selection"),
    };
    for key in [
        "ACONSOLE_PROBE",
        "ACONSOLE_COST",
        "ACONSOLE_BENCH",
        "ACONSOLE_MENUS",
        "ACONSOLE_TRACE",
    ] {
        cmd.env_remove(key);
    }
    // The launch thread waits for this one-shot event, never the terminal UI.
    cmd.env(FRAME, "1").stdout(Stdio::piped());
    Ok(cmd)
}

enum Event {
    Started(instance::Endpoint),
    Exited(Option<i32>),
}

pub struct Editor {
    events: Receiver<Event>,
    owner: Option<instance::Endpoint>,
    pending_page: Target,
}

impl Editor {
    fn launch(
        path: PathBuf,
        wake: Wake,
        token: Option<String>,
        target: Target,
    ) -> io::Result<Self> {
        let (sender, events) = mpsc::channel();
        std::thread::Builder::new().spawn(move || {
            // Check outside the event loop: resolving a custom path can do I/O.
            let launch = || -> io::Result<Option<i32>> {
                let endpoint = instance::Endpoint::new(&path)?;
                if endpoint.notify(Some(std::process::id()), token.as_deref(), target)? {
                    return Ok(Some(REUSED));
                }
                // The child arbitrates simultaneous launches before creating a window.
                let mut cmd = command(&path, target)?;
                #[cfg(target_os = "linux")]
                {
                    cmd.env_remove("XDG_ACTIVATION_TOKEN");
                    if let Some(value) = &token {
                        cmd.env("XDG_ACTIVATION_TOKEN", value);
                    }
                }
                let mut child = cmd.spawn()?;
                // Spawning alone does not mean the child can receive a page request.
                let mut frame = [0; FIRST_FRAME.len()];
                if child.stdout.take().unwrap().read_exact(&mut frame).is_ok()
                    && frame == FIRST_FRAME
                {
                    report_frame();
                    let _ = sender.send(Event::Started(endpoint));
                    wake();
                }
                Ok(child.wait()?.code())
            };
            let _ = sender.send(Event::Exited(launch().ok().flatten()));
            wake();
        })?;
        Ok(Self {
            events,
            owner: None,
            pending_page: Target::Current,
        })
    }
}

impl App {
    pub fn open_settings(&mut self, target: Target) {
        self.editor_events();
        self.request_settings(target);
    }

    fn request_settings(&mut self, target: Target) {
        let opening = self.lang.tr("Opening settings…", "正在開啟設定視窗…");
        if let Some(editor) = self.editor.as_mut()
            && editor.owner.is_none()
        {
            if target != Target::Current {
                editor.pending_page = target;
            }
            return self.toast(opening);
        }
        #[cfg(target_os = "linux")]
        let token = self.window.as_ref().and_then(|w| self.wayland.request(w));
        #[cfg(not(target_os = "linux"))]
        let token = None;
        if let Some(owner) = self.editor.as_ref().and_then(|e| e.owner.as_ref()) {
            match owner.notify(Some(std::process::id()), token.as_deref(), target) {
                Ok(true) => self.toast(already_open(self.lang)),
                Ok(false) => self.toast(opening),
                Err(_) => self.editor_failed(),
            }
            return;
        }
        match Editor::launch(self.path.clone(), self.wake.clone(), token, target) {
            Ok(editor) => self.editor = Some(editor),
            Err(_) => self.editor_failed(),
        }
    }

    fn editor_failed(&mut self) {
        self.transfer = None;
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
                    let pending_page = editor.pending_page;
                    self.editor = None;
                    match code {
                        Some(SAVED) => self.read_settings(true),
                        Some(REUSED) if pending_page != Target::Current => {
                            self.request_settings(pending_page)
                        }
                        Some(REUSED) => self.toast(already_open(self.lang)),
                        Some(0) => (),
                        _ => self.editor_failed(),
                    }
                    return;
                }
            }
        }
        // A single wake can cover both startup and exit. Drain it before
        // sending a queued navigation request to the surviving window.
        if editor.owner.is_some() && editor.pending_page != Target::Current {
            let target = std::mem::take(&mut editor.pending_page);
            self.request_settings(target);
        }
    }
}

#[test]
fn launch_only_passes_settings_and_absolute_main_path() {
    let path = Path::new("missing dir/設定.toml");
    let cmd = command(path, Target::Current).unwrap();
    let args = cmd.get_args().collect::<Vec<_>>();
    assert_eq!(args.len(), 3);
    assert_eq!(args[0], "--settings");
    assert_eq!(args[1], "--config");
    assert_eq!(args[2], std::path::absolute(path).unwrap());
    assert!(cmd.get_envs().any(|(k, v)| k == ABOUT && v.is_none()));
    let about = command(path, Target::About).unwrap();
    assert!(about.get_args().eq(args));
    assert!(
        about
            .get_envs()
            .any(|(k, v)| k == ABOUT && v == Some("1".as_ref()))
    );
    assert!(
        cmd.get_envs()
            .any(|(k, v)| k == "ACONSOLE_PROBE" && v.is_none())
    );
}

#[test]
fn menu_about_during_startup_reaches_the_same_editor() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("test.toml");
    let mut app = App::fixture(path.clone(), "exit 0");
    let (tx, events) = mpsc::channel();
    app.editor = Some(Editor {
        events,
        owner: None,
        pending_page: Target::Current,
    });
    app.heading(5); // Help
    app.navigate("up");
    app.navigate("enter");
    assert!(app.menu.is_none());
    app.act("settings");
    let endpoint = instance::Endpoint::new(&path).unwrap();
    let server = endpoint.bind().unwrap().unwrap();
    tx.send(Event::Started(endpoint)).unwrap();
    app.editor_events();
    let (tx, rx) = mpsc::channel();
    let listener = std::thread::spawn(move || tx.send(server.receive(None)).unwrap());
    let request = rx.recv_timeout(Duration::from_secs(5)).unwrap().unwrap();
    assert!(matches!(request, instance::Request::Raise(instance::Focus {
        target: Target::About, terminal: Some(pid), ..
    }) if pid == std::process::id()));
    listener.join().unwrap();
}

#[test]
fn pending_about_does_not_hide_a_queued_exit() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("test.toml");
    let mut app = App::fixture(path.clone(), "exit 0");
    let (tx, events) = mpsc::channel();
    app.editor = Some(Editor {
        events,
        owner: None,
        pending_page: Target::About,
    });
    tx.send(Event::Started(instance::Endpoint::new(&path).unwrap()))
        .unwrap();
    tx.send(Event::Exited(Some(0))).unwrap();
    app.editor_events();
    assert!(app.editor.is_none());
}

#[test]
fn repeated_open_distinguishes_startup_from_reuse() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("test.toml");
    let mut app = App::fixture(path.clone(), "exit 0");
    let (tx, events) = mpsc::channel();
    app.editor = Some(Editor {
        events,
        owner: None,
        pending_page: Target::Current,
    });
    app.act("settings");
    assert_eq!(app.notice, "Opening settings…");

    // A spawned child may not have claimed its endpoint yet.
    let endpoint = instance::Endpoint::new(&path).unwrap();
    tx.send(Event::Started(endpoint)).unwrap();
    app.lang = Lang(true);
    app.act("settings");
    assert_eq!(app.notice, "正在開啟設定視窗…");
    assert!(app.editor.is_some());

    // Another terminal won the launch race. No save or failure occurred.
    tx.send(Event::Exited(Some(REUSED))).unwrap();
    app.editor_events();
    assert!(app.editor.is_none());
    assert_eq!(app.notice, "設定視窗已開啟，若未顯示請手動切換。");
    assert_eq!(app.tone, Tone::Info);
    assert!(app.until.is_some());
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
            pending_page: Target::Current,
        });
        tx.send(Event::Exited(code)).unwrap();
        app.editor_events();
        assert!(app.editor.is_none());
    };
    std::fs::write(&path, "[font]\nsize=16.0").unwrap();
    exit(&mut a, Some(0));
    assert!(a.notice.is_empty());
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
