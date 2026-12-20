//! A settings window owns its endpoint until its process exits, independently
//! of the terminal that launched it. Writers still use Draft's short save lock.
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

#[derive(Default)]
pub struct Focus {
    #[cfg(target_os = "linux")]
    pub token: Option<String>,
}

#[derive(Default)]
pub struct Pending(std::sync::Mutex<Option<Focus>>);

impl Pending {
    // Wake once per burst. Preserve the latest compositor permission even
    // when a command-line invocation without one races the desktop shortcut.
    fn submit(&self, focus: Focus) -> bool {
        let mut pending = self.0.lock().unwrap();
        #[cfg(target_os = "linux")]
        if pending.is_some() && focus.token.is_none() {
            return false;
        }
        pending.replace(focus).is_none()
    }

    pub fn take(&self) -> Option<Focus> {
        self.0.lock().unwrap().take()
    }
}

pub fn claim(path: &Path) -> io::Result<Option<Server>> {
    let endpoint = Endpoint::new(path)?;
    let token = std::env::var("XDG_ACTIVATION_TOKEN").ok();
    // Only retry during the short gap between owning the name and listening
    // or when the previous owner is exiting. Never poll while editing.
    for delay in [0, 1, 4, 16, 64, 128] {
        if delay > 0 {
            std::thread::sleep(Duration::from_millis(delay));
        }
        if let Some(server) = endpoint.bind()? {
            return Ok(Some(server));
        }
        if endpoint.notify(token.as_deref())? {
            return Ok(None);
        }
    }
    Err(io::Error::new(
        io::ErrorKind::TimedOut,
        "settings window unavailable",
    ))
}

pub fn listen(server: Server, wake: Wake, requested: Arc<Pending>) -> io::Result<()> {
    std::thread::Builder::new()
        .name("settings-focus".into())
        .spawn(move || {
            loop {
                match server.receive() {
                    Ok(focus) => {
                        if requested.submit(focus) {
                            wake();
                        }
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
    fn one_wakeup_per_burst() {
        let pending = Pending::default();
        assert!(pending.submit(Focus::default()));
        for _ in 0..100 {
            assert!(!pending.submit(Focus::default()));
        }
        assert!(pending.take().is_some());
        assert!(pending.take().is_none());
        assert!(pending.submit(Focus::default()));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn keep_latest_valid_wayland_request() {
        let dir = tempfile::tempdir().unwrap();
        let endpoint = Endpoint::new(&dir.path().join("settings.toml")).unwrap();
        let server = endpoint.bind().unwrap().unwrap();
        let pending = Pending::default();
        for value in ["first", "latest", "", "bad\0value", &"a".repeat(8192)] {
            assert!(endpoint.notify(Some(value)).unwrap());
            pending.submit(server.receive().unwrap());
        }
        assert_eq!(pending.take().unwrap().token.as_deref(), Some("latest"));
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
        let listener = std::thread::spawn(move || tx.send(owner.receive()).unwrap());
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
