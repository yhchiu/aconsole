use crate::{Size, pipe::Pipe};
use portable_pty::{ChildKiller, CommandBuilder, MasterPty, PtySize};
use std::{
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread,
};
pub type Wake = Arc<dyn Fn() + Send + Sync>;
#[cfg(windows)]
pub fn shell() -> String {
    "powershell.exe".into()
}
#[cfg(unix)]
pub fn shell() -> String {
    std::env::var("SHELL").unwrap_or_else(|_| "/bin/sh".into())
}
fn dimensions(Size(c, r): Size) -> PtySize {
    PtySize {
        cols: c as u16,
        rows: r as u16,
        ..Default::default()
    }
}
type Master = Arc<Mutex<Option<Box<dyn MasterPty + Send>>>>;
#[derive(Default)]
struct State {
    status: Option<Result<u32, String>>,
    drained: bool,
    failure: Option<String>,
}
pub struct Session {
    pub input: Arc<Pipe>,
    pub output: Arc<Pipe>,
    pub pid: Option<u32>,
    master: Master,
    killer: Box<dyn ChildKiller + Send + Sync>,
    state: Arc<Mutex<State>>,
    closed: Arc<AtomicBool>,
}
impl Session {
    pub fn start(cmd: CommandBuilder, size: Size, wake: Wake) -> Result<Self, String> {
        #[cfg(unix)]
        let mut cmd = cmd;
        #[cfg(unix)]
        for (k, v) in [("TERM", "xterm-256color"), ("COLORTERM", "truecolor")] {
            if !cmd.iter_extra_env_as_str().any(|(key, _)| key == k) {
                cmd.env(k, v);
            }
        }
        let pair = portable_pty::native_pty_system()
            .openpty(dimensions(size))
            .map_err(|e| e.to_string())?;
        let mut reader = pair.master.try_clone_reader().map_err(|e| e.to_string())?;
        let mut writer = pair.master.take_writer().map_err(|e| e.to_string())?;
        let mut child = pair.slave.spawn_command(cmd).map_err(|e| e.to_string())?;
        drop(pair.slave);
        let session = Self {
            pid: child.process_id(),
            input: Arc::default(),
            output: Arc::default(),
            state: Arc::default(),
            master: Arc::new(Mutex::new(Some(pair.master))),
            killer: child.clone_killer(),
            closed: Arc::default(),
        };
        let (input, state, w) = (session.input.clone(), session.state.clone(), wake.clone());
        thread::spawn(move || {
            loop {
                match input.write(&mut writer) {
                    Ok(true) => w(),
                    Ok(false) => break,
                    Err(e) => {
                        state.lock().unwrap().failure = Some(e.to_string());
                        w();
                        break;
                    }
                }
            }
        });
        let (output, state, w, closed) = (
            session.output.clone(),
            session.state.clone(),
            wake.clone(),
            session.closed.clone(),
        );
        thread::spawn(move || {
            let mut scratch = [0; 8192];
            loop {
                let draining = closed.load(Ordering::Acquire);
                let n = if draining {
                    std::io::Read::read(&mut reader, &mut scratch)
                } else {
                    output.read(&mut reader)
                };
                match n {
                    Ok(0) if !draining && closed.load(Ordering::Acquire) => continue,
                    Ok(0) => break,
                    Ok(_) if draining => continue,
                    Ok(_) => w(),
                    Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                    Err(e) => {
                        if !(cfg!(unix) && e.raw_os_error() == Some(5)
                            || cfg!(windows) && e.kind() == std::io::ErrorKind::BrokenPipe)
                        {
                            state.lock().unwrap().failure = Some(e.to_string());
                        }
                        break;
                    }
                }
            }
            state.lock().unwrap().drained = true;
            w();
        });
        let (state, master, input) = (
            session.state.clone(),
            session.master.clone(),
            session.input.clone(),
        );
        thread::spawn(move || {
            let result = child
                .wait()
                .map(|s| s.exit_code())
                .map_err(|e| e.to_string());
            state.lock().unwrap().status = Some(result);
            input.close();
            // Closing the console may wait for the reader. Never close it from the UI.
            drop(master.lock().unwrap().take());
            wake();
        });
        Ok(session)
    }
    pub fn resize(&self, size: Size) {
        if let Ok(guard) = self.master.try_lock()
            && let Some(m) = guard.as_ref()
        {
            let _ = m.resize(dimensions(size));
        }
    }
    pub fn status(&self) -> Option<Result<u32, String>> {
        let s = self.state.lock().unwrap();
        if let Some(e) = &s.failure {
            return Some(Err(e.clone()));
        }
        if !s.drained || self.output.stats().0 != 0 {
            return None;
        }
        s.status.clone()
    }
}
impl Drop for Session {
    fn drop(&mut self) {
        self.closed.store(true, Ordering::Release);
        self.input.close();
        self.output.close();
        if self.state.lock().unwrap().status.is_none() {
            let _ = self.killer.kill();
        }
    }
}
#[cfg(all(test, unix))]
mod tests {
    use super::*;
    #[test]
    #[cfg(unix)]
    fn real_shell() {
        let mut c = CommandBuilder::new("/bin/bash");
        c.args([
            "-c",
            "printf '%s %s ' \"$TERM\" \"$COLORTERM\"; stty size; exit 7",
        ]);
        let s = Session::start(c, Size(81, 23), Arc::new(|| {})).unwrap();
        let mut data = vec![];
        for _ in 0..500 {
            data.extend(s.output.take(4096));
            if s.status().is_some() {
                break;
            }
            thread::sleep(std::time::Duration::from_millis(5));
        }
        assert_eq!(s.status(), Some(Ok(7)));
        assert!(String::from_utf8_lossy(&data).contains("xterm-256color truecolor 23 81"));
    }
}
#[cfg(all(test, windows))]
#[test]
fn conpty_output_before_exit() {
    let mut cmd = CommandBuilder::new(shell());
    cmd.args(["-NoProfile", "-Command", "Write-Output 'two words'; exit 9"]);
    let s = Session::start(cmd, Size(80, 24), Arc::new(|| {})).unwrap();
    let mut data = vec![];
    for _ in 0..1000 {
        data.extend(s.output.take(4096));
        if s.status().is_some() {
            break;
        }
        thread::sleep(std::time::Duration::from_millis(10));
    }
    assert_eq!(s.status(), Some(Ok(9)));
    assert!(String::from_utf8_lossy(&data).contains("two words"));
}
