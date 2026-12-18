//! A full PTY input queue can keep a blocking write asleep after the slave
//! exits. Both workers wait on the master and a shared close notification.
use portable_pty::MasterPty;
use std::{
    fs::File,
    io::{self, Read, Write},
    os::fd::{AsRawFd, BorrowedFd, FromRawFd},
    sync::Arc,
};

#[derive(Clone)]
pub(super) struct Endpoint {
    master: Arc<File>,
    cancel: Arc<File>,
}

impl Endpoint {
    pub fn open(pty: &dyn MasterPty) -> io::Result<Self> {
        let fd = pty.as_raw_fd().ok_or(io::ErrorKind::Unsupported)?;
        // SAFETY: the master owns the descriptor for the duration of the
        // borrow. Only the master side is changed, before either worker runs.
        let (owned, event) = unsafe {
            let owned = BorrowedFd::borrow_raw(fd).try_clone_to_owned()?;
            let flags = libc::fcntl(fd, libc::F_GETFL);
            if flags == -1 || libc::fcntl(fd, libc::F_SETFL, flags | libc::O_NONBLOCK) == -1 {
                return Err(io::Error::last_os_error());
            }
            let event = libc::eventfd(0, libc::EFD_CLOEXEC | libc::EFD_NONBLOCK);
            if event < 0 {
                return Err(io::Error::last_os_error());
            }
            (owned, File::from_raw_fd(event))
        };
        Ok(Self {
            master: Arc::new(owned.into()),
            cancel: Arc::new(event),
        })
    }

    pub fn cancel(&self) {
        // Leave the counter readable so both workers see the close.
        let _ = (&*self.cancel).write_all(&1u64.to_ne_bytes());
    }

    fn ready(&self, events: i16) -> io::Result<bool> {
        let mut fds = [
            libc::pollfd {
                fd: self.master.as_raw_fd(),
                events,
                revents: 0,
            },
            libc::pollfd {
                fd: self.cancel.as_raw_fd(),
                events: libc::POLLIN,
                revents: 0,
            },
        ];
        // SAFETY: both descriptors remain owned and poll can write both entries.
        if unsafe { libc::poll(fds.as_mut_ptr(), 2, -1) } < 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(fds[1].revents == 0 && fds[0].revents & events != 0)
    }
}

impl Read for Endpoint {
    fn read(&mut self, data: &mut [u8]) -> io::Result<usize> {
        loop {
            match (&*self.master).read(data) {
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                    if !self.ready(libc::POLLIN)? {
                        return Ok(0);
                    }
                }
                Err(e) if e.raw_os_error() == Some(libc::EIO) => return Ok(0),
                result => return result,
            }
        }
    }
}

impl Write for Endpoint {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        loop {
            match (&*self.master).write(data) {
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                    if !self.ready(libc::POLLOUT)? {
                        return Err(io::ErrorKind::BrokenPipe.into());
                    }
                }
                result => return result,
            }
        }
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}
