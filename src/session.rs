use crate::{Size, pipe::Pipe};
#[cfg(not(target_os = "linux"))]
use portable_pty::ChildKiller;
use portable_pty::{CommandBuilder, MasterPty, PtySize};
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
#[cfg(target_os = "linux")]
mod linux_io;
#[cfg(target_os = "linux")]
mod process {
    use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
    use std::sync::Mutex;

    pub enum Target {
        Descriptor(OwnedFd),
        Unreaped(Mutex<Option<libc::pid_t>>),
    }
    impl Target {
        pub fn open(pid: u32) -> Self {
            match handle(pid).filter(|fd| signal(fd, 0)) {
                Some(fd) => Self::Descriptor(fd),
                None => Self::legacy(pid),
            }
        }
        pub fn legacy(pid: u32) -> Self {
            Self::Unreaped(Mutex::new(i32::try_from(pid).ok().filter(|p| *p > 0)))
        }
        // Without pidfds, defer reaping until numeric signals have been disabled.
        // The waiter owns the only Child. It never blocks with the mutex held.
        pub fn before_wait(&self) {
            let Self::Unreaped(slot) = self else { return };
            let Some(pid) = *slot.lock().unwrap() else {
                return;
            };
            let mut info = std::mem::MaybeUninit::<libc::siginfo_t>::uninit();
            loop {
                // SAFETY: pid is our child, info is writable and never read.
                let r = unsafe {
                    libc::waitid(
                        libc::P_PID,
                        pid as _,
                        info.as_mut_ptr(),
                        libc::WEXITED | libc::WNOWAIT,
                    )
                };
                if r == 0
                    || std::io::Error::last_os_error().kind() != std::io::ErrorKind::Interrupted
                {
                    break;
                }
            }
            *slot.lock().unwrap() = None;
        }
        pub fn send(&self, sig: i32) -> bool {
            match self {
                Self::Descriptor(fd) => signal(fd, sig),
                Self::Unreaped(slot) => {
                    let guard = slot.lock().unwrap();
                    let Some(pid) = *guard else { return false };
                    // SAFETY: positive pid remains reserved until before_wait takes this lock.
                    unsafe { libc::kill(pid, sig) == 0 }
                }
            }
        }
    }
    fn handle(pid: u32) -> Option<OwnedFd> {
        // SAFETY: pidfd_open takes a numeric PID and zero flags. On success it
        // returns a fresh descriptor for this child, which is still unreaped.
        let fd = unsafe { libc::syscall(libc::SYS_pidfd_open, pid, 0) };
        (fd >= 0).then(|| unsafe { OwnedFd::from_raw_fd(fd as i32) })
    }
    fn signal(fd: &OwnedFd, sig: i32) -> bool {
        // SAFETY: the descriptor remains owned for the call. Null siginfo and
        // zero flags request an ordinary signal to the exact referenced process.
        unsafe {
            libc::syscall(
                libc::SYS_pidfd_send_signal,
                fd.as_raw_fd(),
                sig,
                std::ptr::null::<libc::siginfo_t>(),
                0,
            ) == 0
        }
    }
}
pub struct Session {
    #[cfg(target_os = "linux")]
    handle: Option<Arc<process::Target>>,
    #[cfg(target_os = "linux")]
    endpoint: linux_io::Endpoint,
    pub input: Arc<Pipe>,
    pub output: Arc<Pipe>,
    pub pid: Option<u32>,
    master: Master,
    #[cfg(not(target_os = "linux"))]
    killer: Box<dyn ChildKiller + Send + Sync>,
    state: Arc<Mutex<State>>,
    closed: Arc<AtomicBool>,
}
impl Session {
    pub fn start(cmd: CommandBuilder, size: Size, wake: Wake) -> Result<Self, String> {
        Self::spawn(
            cmd,
            size,
            wake,
            #[cfg(target_os = "linux")]
            process::Target::open,
        )
    }
    fn spawn(
        cmd: CommandBuilder,
        size: Size,
        wake: Wake,
        #[cfg(target_os = "linux")] target: fn(u32) -> process::Target,
    ) -> Result<Self, String> {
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
        #[cfg(target_os = "linux")]
        let endpoint = linux_io::Endpoint::open(&*pair.master).map_err(|e| e.to_string())?;
        #[cfg(target_os = "linux")]
        let (mut reader, mut writer) = (endpoint.clone(), endpoint.clone());
        #[cfg(not(target_os = "linux"))]
        let mut reader = pair.master.try_clone_reader().map_err(|e| e.to_string())?;
        #[cfg(not(target_os = "linux"))]
        let mut writer = pair.master.take_writer().map_err(|e| e.to_string())?;
        let mut child = pair.slave.spawn_command(cmd).map_err(|e| e.to_string())?;
        drop(pair.slave);
        let tracing = std::env::var("ACONSOLE_BENCH").as_deref() == Ok("verified")
            && std::env::var_os("ACONSOLE_TRACE").is_some();
        let session = Self {
            pid: child.process_id(),
            #[cfg(target_os = "linux")]
            handle: child.process_id().map(target).map(Arc::new),
            #[cfg(target_os = "linux")]
            endpoint,
            input: Arc::new(Pipe::new(tracing)),
            output: Arc::new(Pipe::new(tracing)),
            state: Arc::default(),
            master: Arc::new(Mutex::new(Some(pair.master))),
            #[cfg(not(target_os = "linux"))]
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
                // ConPTY shutdown can wait for output to drain. Linux can
                // release the master immediately when the owner is gone.
                #[cfg(target_os = "linux")]
                if draining {
                    break;
                }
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
        #[cfg(target_os = "linux")]
        let handle = session.handle.clone();
        thread::spawn(move || {
            #[cfg(target_os = "linux")]
            if let Some(handle) = handle {
                handle.before_wait();
            }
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
        #[cfg(target_os = "linux")]
        self.endpoint.cancel();
        self.input.close();
        self.output.close();
        if self.state.lock().unwrap().status.is_none() {
            #[cfg(target_os = "linux")]
            if let Some(handle) = self.handle.take()
                && handle.send(libc::SIGHUP)
            {
                thread::spawn(move || {
                    thread::sleep(std::time::Duration::from_millis(500));
                    handle.send(libc::SIGKILL);
                });
            }
            #[cfg(not(target_os = "linux"))]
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
    let mut screen = crate::terminal::Screen::new(Size(80, 24), 0, String::new());
    for _ in 0..1000 {
        // ConPTY can request the cursor position before PowerShell prints anything.
        s.output.consume(4096, |bytes| screen.feed(bytes));
        let reply = std::mem::take(&mut screen.events.0.borrow_mut().reply);
        if !reply.is_empty() {
            assert!(s.input.push(reply.as_bytes()));
        }
        if s.status().is_some() {
            break;
        }
        thread::sleep(std::time::Duration::from_millis(10));
    }
    assert_eq!(s.status(), Some(Ok(9)));
    let text: String = screen
        .term
        .grid()
        .display_iter()
        .map(|cell| cell.c)
        .collect();
    assert!(text.contains("two words"));
}
#[cfg(all(test, target_os = "linux"))]
#[test]
fn resistant_child() {
    check_shutdown(process::Target::open);
}
#[cfg(all(test, target_os = "linux"))]
#[test]
fn resistant_child_without_pidfd() {
    check_shutdown(process::Target::legacy);
}
#[cfg(all(test, target_os = "linux"))]
fn check_shutdown(target: fn(u32) -> process::Target) {
    use std::time::Duration;
    let mut c = CommandBuilder::new("/bin/sh");
    c.args(["-c", "trap '' HUP; printf ready; exec /bin/sleep 10"]);
    let s = Session::spawn(c, Size(80, 24), Arc::new(|| {}), target).unwrap();
    let handle = s.handle.clone().unwrap();
    let state = s.state.clone();
    for _ in 0..200 {
        if s.output.stats().0 != 0 {
            break;
        }
        thread::sleep(Duration::from_millis(5))
    }
    assert_eq!(s.output.take(5), b"ready");
    drop(s);
    for _ in 0..300 {
        if state.lock().unwrap().status.is_some() {
            assert!(!handle.send(0));
            return;
        }
        thread::sleep(Duration::from_millis(10))
    }
    panic!("child was not reaped");
}
