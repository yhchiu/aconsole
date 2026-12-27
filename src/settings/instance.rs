//! A settings window owns its endpoint until its process exits. Its listener
//! also waits for the last requesting terminal, unless launched standalone.
use super::*;
use std::{
    hash::{DefaultHasher, Hash, Hasher},
    io,
    path::{Component, Path},
};

#[cfg(target_os = "linux")]
#[path = "instance/linux.rs"]
mod platform;
#[cfg(windows)]
#[path = "instance/windows.rs"]
mod platform;

pub use platform::{Endpoint, Server};

// Resolve the existing prefix, even before the first save creates the directory.
// Keep the filename: a save replaces the inode and Draft rejects symlink writes.
fn config_key(path: &Path) -> io::Result<u64> {
    let absolute = std::path::absolute(path)?;
    let (prefix, mut resolved) = absolute
        .ancestors()
        .skip(1)
        .find_map(|p| p.canonicalize().ok().map(|dir| (p, dir)))
        .ok_or(io::ErrorKind::NotFound)?;
    for part in absolute.strip_prefix(prefix).unwrap().components() {
        match part {
            Component::ParentDir => {
                resolved.pop();
            }
            Component::Normal(name) => resolved.push(name),
            _ => (),
        }
    }
    #[cfg(windows)]
    let resolved = resolved.to_string_lossy().to_lowercase();
    let mut hash = DefaultHasher::new();
    resolved.hash(&mut hash);
    Ok(hash.finish())
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Target {
    #[default]
    Current,
    About,
    Snippets,
    Selection,
}

#[derive(Default)]
pub struct Focus {
    pub terminal: Option<u32>,
    pub target: Target,
    #[cfg(target_os = "linux")]
    pub token: Option<String>,
}

// Zero means a direct --settings request. A racing child forwards its parent's
// PID, never its own short-lived PID. Only a process handle is waited on.
fn header(terminal: Option<u32>, target: Target) -> [u8; 5] {
    let mut bytes = [0; 5];
    bytes[0] = match target {
        Target::Current => 2,
        Target::About => 3,
        Target::Snippets => 4,
        Target::Selection => 5,
    };
    bytes[1..].copy_from_slice(&terminal.unwrap_or_default().to_le_bytes());
    bytes
}

fn parse_header(bytes: &[u8]) -> Option<Focus> {
    let target = match bytes.first()? {
        2 => Target::Current,
        3 => Target::About,
        4 => Target::Snippets,
        5 => Target::Selection,
        _ => return None,
    };
    let pid = u32::from_le_bytes(bytes.get(1..5)?.try_into().unwrap());
    Some(Focus {
        terminal: (pid != 0).then_some(pid),
        target,
        #[cfg(target_os = "linux")]
        token: None,
    })
}

pub enum Request {
    Raise(Focus),
    Closed,
}

#[derive(Default)]
pub struct Pending(std::sync::Mutex<Option<Request>>);

impl Pending {
    // Wake once per burst. Preserve the latest compositor permission even
    // when a command-line invocation without one races the desktop shortcut.
    fn submit(&self, mut request: Request) -> bool {
        let mut pending = self.0.lock().unwrap();
        if let Request::Raise(next) = &mut request {
            match pending.as_mut() {
                Some(Request::Closed) if next.terminal.is_none() => return false,
                Some(Request::Raise(old)) => {
                    next.terminal = next.terminal.or(old.terminal);
                    // An ordinary raise preserves the requested page, even in a burst.
                    if next.target == Target::Current {
                        next.target = old.target;
                        if old.target == Target::Selection {
                            next.terminal = old.terminal;
                        }
                    }
                    #[cfg(target_os = "linux")]
                    if next.token.is_none() {
                        next.token = old.token.take();
                    }
                }
                _ => (),
            }
        }
        pending.replace(request).is_none()
    }

    pub fn take(&self) -> Option<Request> {
        self.0.lock().unwrap().take()
    }
}

pub fn claim(path: &Path) -> io::Result<Option<Server>> {
    let endpoint = Endpoint::new(path)?;
    let token = std::env::var("XDG_ACTIVATION_TOKEN").ok();
    let target = process::initial_target();
    // Only retry during the short gap between owning the name and listening
    // or when the previous owner is exiting. Never poll while editing.
    for delay in [0, 1, 4, 16, 64, 128] {
        if delay > 0 {
            std::thread::sleep(Duration::from_millis(delay));
        }
        if let Some(server) = endpoint.bind()? {
            return Ok(Some(server));
        }
        if endpoint.notify(process::launcher(), token.as_deref(), target)? {
            return Ok(None);
        }
    }
    Err(io::Error::new(
        io::ErrorKind::TimedOut,
        "settings window unavailable",
    ))
}

pub fn listen(server: Server, wake: Wake, requested: Arc<Pending>) -> io::Result<()> {
    let launcher = process::launcher();
    std::thread::Builder::new()
        .name("settings-focus".into())
        .spawn(move || {
            let send = |event| {
                if requested.submit(event) {
                    wake();
                }
            };
            // On a platform without process notifications, keep the editor
            // open. Only a confirmed exit can discard an unmodified form.
            let watch = |pid| match platform::watch(pid) {
                Ok(Some(handle)) => Some(handle),
                Ok(None) => {
                    send(Request::Closed);
                    None
                }
                Err(_) => None,
            };
            let mut terminal = launcher.and_then(watch);
            loop {
                match server.receive(terminal.as_ref()) {
                    Ok(Request::Raise(focus)) => {
                        let pid = focus.terminal;
                        send(Request::Raise(focus));
                        if launcher.is_some()
                            && let Some(pid) = pid
                        {
                            terminal = watch(pid);
                        }
                    }
                    Ok(Request::Closed) => {
                        terminal = None;
                        send(Request::Closed);
                    }
                    Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                    // Do not relinquish the name while the editor is still alive.
                    Err(_) => std::thread::sleep(Duration::from_secs(1)),
                }
            }
        })?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preserve_about_across_a_burst_of_focus_requests() {
        assert!(parse_header(&[3, 0, 0, 0]).is_none());
        assert!(parse_header(&[9, 0, 0, 0, 0]).is_none());
        let pending = Pending::default();
        let send = |pid, target| {
            pending.submit(Request::Raise(parse_header(&header(pid, target)).unwrap()))
        };
        assert!(send(Some(123), Target::Current));
        assert!(!send(Some(456), Target::About));
        assert!(!send(None, Target::Current));
        assert!(matches!(
            pending.take(),
            Some(Request::Raise(Focus {
                terminal: Some(456),
                target: Target::About,
                ..
            }))
        ));
    }

    #[test]
    fn one_wakeup_per_burst() {
        let pending = Pending::default();
        assert!(pending.submit(Request::Raise(Focus::default())));
        for _ in 0..100 {
            assert!(!pending.submit(Request::Raise(Focus::default())));
        }
        assert!(pending.take().is_some());
        assert!(pending.take().is_none());
        assert!(pending.submit(Request::Raise(Focus::default())));
    }

    #[test]
    fn handoff_supersedes_a_queued_exit_but_a_cli_request_does_not() {
        let pending = Pending::default();
        assert!(pending.submit(Request::Closed));
        assert!(!pending.submit(Request::Raise(Focus::default())));
        assert!(matches!(pending.take(), Some(Request::Closed)));
        assert!(pending.submit(Request::Closed));
        let request = Focus {
            terminal: Some(123),
            ..Default::default()
        };
        assert!(!pending.submit(Request::Raise(request)));
        assert!(!pending.submit(Request::Raise(Focus::default())));
        assert!(matches!(
            pending.take(),
            Some(Request::Raise(Focus {
                terminal: Some(123),
                ..
            }))
        ));
    }

    #[test]
    fn keep_a_request_sent_before_the_listener_starts() {
        let dir = tempfile::tempdir().unwrap();
        let endpoint = Endpoint::new(&dir.path().join("settings.toml")).unwrap();
        let server = endpoint.bind().unwrap().unwrap();
        let pid = std::process::id();
        assert!(endpoint.notify(Some(pid), None, Target::About).unwrap());
        let (tx, rx) = std::sync::mpsc::channel();
        let listener = std::thread::spawn(move || tx.send(server.receive(None)).unwrap());
        let request = rx.recv_timeout(Duration::from_secs(5)).unwrap().unwrap();
        listener.join().unwrap();
        assert!(
            matches!(request, Request::Raise(Focus { terminal: Some(id), target: Target::About, .. }) if id == pid)
        );
    }

    #[test]
    fn listener_wakes_on_process_exit_and_can_accept_another_request() {
        use std::process::{Command, Stdio};
        let dir = tempfile::tempdir().unwrap();
        let endpoint = Endpoint::new(&dir.path().join("settings.toml")).unwrap();
        let server = endpoint.bind().unwrap().unwrap();
        let mut command = if cfg!(windows) {
            Command::new("cmd.exe")
        } else {
            Command::new("/bin/cat")
        };
        let mut child = command
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .spawn()
            .unwrap();
        let owner = platform::watch(child.id()).unwrap().unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        let listener = std::thread::spawn(move || {
            tx.send(server.receive(Some(&owner)).unwrap()).unwrap();
            tx.send(server.receive(None).unwrap()).unwrap();
        });
        child.wait().unwrap();
        let next = || rx.recv_timeout(Duration::from_secs(5)).unwrap();
        assert!(matches!(next(), Request::Closed));
        assert!(endpoint.notify(Some(456), None, Target::Current).unwrap());
        assert!(matches!(
            next(),
            Request::Raise(Focus {
                terminal: Some(456),
                target: Target::Current,
                ..
            })
        ));
        listener.join().unwrap();
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn keep_latest_valid_wayland_request() {
        let dir = tempfile::tempdir().unwrap();
        let endpoint = Endpoint::new(&dir.path().join("settings.toml")).unwrap();
        let server = endpoint.bind().unwrap().unwrap();
        let pending = Pending::default();
        for value in ["first", "latest", "", "bad\0value", &"a".repeat(8192)] {
            assert!(
                endpoint
                    .notify(Some(123), Some(value), Target::Current)
                    .unwrap()
            );
            pending.submit(server.receive(None).unwrap());
        }
        let Some(Request::Raise(focus)) = pending.take() else {
            panic!()
        };
        assert_eq!(focus.token.as_deref(), Some("latest"));
        assert_eq!(focus.terminal, Some(123));
    }

    #[test]
    fn same_path_before_and_after_first_save() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("新 資料夾/config.toml");
        let key = config_key(&path).unwrap();
        assert_eq!(
            key,
            config_key(&dir.path().join("missing/../新 資料夾/./config.toml")).unwrap()
        );
        std::fs::create_dir(path.parent().unwrap()).unwrap();
        std::fs::write(&path, "").unwrap();
        assert_eq!(key, config_key(&path).unwrap());
        assert_ne!(key, config_key(&path.with_file_name("other.toml")).unwrap());
    }

    #[test]
    fn one_owner_per_config_and_release_on_close() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("one.toml");
        let owner = claim(&path).unwrap().unwrap();
        assert!(claim(&dir.path().join("two.toml")).unwrap().is_some());
        let (tx, rx) = std::sync::mpsc::channel();
        let listener = std::thread::spawn(move || tx.send(owner.receive(None)).unwrap());
        assert!(claim(&path).unwrap().is_none());
        rx.recv_timeout(Duration::from_secs(5)).unwrap().unwrap();
        listener.join().unwrap();
        assert!(claim(&path).unwrap().is_some());
        assert!(!path.exists());
    }

    #[test]
    fn simultaneous_requests_elect_one_editor_before_the_first_frame() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.toml");
        let start = std::sync::Barrier::new(8);
        let owners = std::thread::scope(|scope| {
            let requests: Vec<_> = (0..8)
                .map(|_| {
                    scope.spawn(|| {
                        start.wait();
                        claim(&path).unwrap()
                    })
                })
                .collect();
            requests
                .into_iter()
                .filter_map(|r| r.join().unwrap())
                .collect::<Vec<_>>()
        });
        assert_eq!(owners.len(), 1);
    }
}
