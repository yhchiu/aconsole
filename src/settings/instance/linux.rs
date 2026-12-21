use super::{Request, Target, config_key};
use rustix::{
    event::{PollFd, PollFlags, poll},
    io::Errno,
    net::{self, AddressFamily, SocketAddrUnix, SocketFlags, SocketType, sockopt},
    process::{Pid, PidfdFlags, geteuid, pidfd_open},
};
use std::{env, io, os::fd::OwnedFd, path::Path};

// A single bounded packet per connection. Empty tokens request ordinary focus.
const LIMIT: usize = 4096;

pub struct Endpoint(SocketAddrUnix);
pub struct Server(OwnedFd);

pub fn watch(pid: u32) -> io::Result<Option<OwnedFd>> {
    let pid = i32::try_from(pid)
        .ok()
        .and_then(Pid::from_raw)
        .ok_or(io::ErrorKind::InvalidInput)?;
    match pidfd_open(pid, PidfdFlags::empty()) {
        Ok(fd) => Ok(Some(fd)),
        Err(Errno::SRCH) => Ok(None),
        Err(e) => Err(e.into()),
    }
}

fn socket(flags: SocketFlags) -> io::Result<OwnedFd> {
    Ok(net::socket_with(
        AddressFamily::UNIX,
        SocketType::SEQPACKET,
        SocketFlags::CLOEXEC | flags,
        None,
    )?)
}

impl Endpoint {
    pub fn new(path: &Path) -> io::Result<Self> {
        use std::hash::{DefaultHasher, Hash, Hasher};
        let mut hash = DefaultHasher::new();
        // XWayland and native Wayland clients share the session's X display.
        // Keep the same name across the startup fallback to X11.
        env::var_os("XDG_SESSION_ID").hash(&mut hash);
        if let Some(display) = env::var_os("DISPLAY").filter(|v| !v.is_empty()) {
            display.hash(&mut hash);
        } else {
            env::var_os("XDG_RUNTIME_DIR").hash(&mut hash);
            env::var_os("WAYLAND_DISPLAY").hash(&mut hash);
        }
        let name = format!(
            "aconsole.settings.{}.{:016x}.{:016x}",
            geteuid().as_raw(),
            hash.finish(),
            config_key(path)?
        );
        Ok(Self(SocketAddrUnix::new_abstract_name(name.as_bytes())?))
    }

    pub fn bind(&self) -> io::Result<Option<Server>> {
        // The kernel releases an abstract name even on SIGKILL. No files in
        // the settings directory and no cleanup race with a new process.
        let fd = socket(SocketFlags::empty())?;
        match net::bind(&fd, &self.0) {
            Ok(()) => {
                net::listen(&fd, 64)?;
                Ok(Some(Server(fd)))
            }
            Err(Errno::ADDRINUSE) => Ok(None),
            Err(e) => Err(e.into()),
        }
    }

    pub fn notify(
        &self,
        terminal: Option<u32>,
        token: Option<&str>,
        target: Target,
    ) -> io::Result<bool> {
        let fd = socket(SocketFlags::NONBLOCK)?;
        match net::connect(&fd, &self.0) {
            Err(Errno::CONNREFUSED) => return Ok(false),
            // A queued focus request covers a CLI invocation, but it cannot
            // transfer ownership on a different terminal's behalf.
            Err(Errno::AGAIN) => return Ok(terminal.is_none()),
            Err(e) => return Err(e.into()),
            Ok(()) => (),
        }
        if sockopt::socket_peercred(&fd)?.uid != geteuid() {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        let token = token.filter(|v| v.len() <= LIMIT).unwrap_or_default();
        let mut packet = [0; LIMIT + 5];
        packet[..5].copy_from_slice(&super::header(terminal, target));
        packet[5..5 + token.len()].copy_from_slice(token.as_bytes());
        net::send(&fd, &packet[..5 + token.len()], net::SendFlags::NOSIGNAL)?;
        Ok(true)
    }
}

impl Server {
    pub fn receive(&self, terminal: Option<&OwnedFd>) -> io::Result<Request> {
        loop {
            if let Some(process) = terminal {
                let mut fds = [
                    PollFd::new(&self.0, PollFlags::IN),
                    PollFd::new(process, PollFlags::IN),
                ];
                poll(&mut fds, None)?;
                // Honor a queued handoff before the previous terminal's exit.
                if fds[0].revents().is_empty() {
                    return Ok(Request::Closed);
                }
            }
            let client = net::accept_with(&self.0, SocketFlags::CLOEXEC)?;
            if sockopt::socket_peercred(&client)?.uid != geteuid() {
                continue;
            }
            sockopt::set_socket_timeout(
                &client,
                sockopt::Timeout::Recv,
                Some(std::time::Duration::from_millis(250)),
            )?;
            let mut data = [0; LIMIT + 5];
            if let Ok((n, total)) = net::recv(client, &mut data, net::RecvFlags::TRUNC)
                && total == n
                && let Some(mut focus) = super::parse_header(&data[..n])
            {
                focus.token = std::str::from_utf8(&data[5..n])
                    .ok()
                    .filter(|v| !v.is_empty() && !v.contains('\0'))
                    .map(str::to_owned);
                return Ok(Request::Raise(focus));
            }
        }
    }
}
