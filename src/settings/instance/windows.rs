use super::{Request, Target, config_key};
use std::{
    fs::{File, OpenOptions},
    io::{self, Write},
    os::windows::{
        fs::OpenOptionsExt,
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
    },
    path::Path,
    ptr::{null, null_mut},
};
use windows_sys::Win32::{
    Foundation::{
        ERROR_ALREADY_EXISTS, ERROR_INVALID_PARAMETER, ERROR_IO_PENDING, ERROR_NO_DATA,
        ERROR_OPERATION_ABORTED, ERROR_PIPE_BUSY, ERROR_PIPE_CONNECTED, GetLastError, HANDLE,
        INVALID_HANDLE_VALUE, WAIT_OBJECT_0,
    },
    Security::{GetTokenInformation, TOKEN_QUERY, TOKEN_STATISTICS, TokenStatistics},
    Storage::FileSystem::{
        FILE_FLAG_FIRST_PIPE_INSTANCE, FILE_FLAG_OVERLAPPED, PIPE_ACCESS_INBOUND, ReadFile,
        SECURITY_ANONYMOUS, SECURITY_SQOS_PRESENT,
    },
    System::{
        IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED},
        Pipes::{
            ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, GetNamedPipeServerProcessId,
            PIPE_REJECT_REMOTE_CLIENTS,
        },
        Threading::{
            CreateEventW, CreateMutexW, GetCurrentProcess, INFINITE, OpenProcess, OpenProcessToken,
            PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE, WaitForMultipleObjects,
        },
    },
    UI::WindowsAndMessaging::AllowSetForegroundWindow,
};

pub struct Endpoint {
    name: String,
    logon: u64,
}

pub struct Server {
    pipe: File,
    ready: OwnedHandle,
    _mutex: OwnedHandle,
}

pub fn watch(pid: u32) -> io::Result<Option<OwnedHandle>> {
    // SAFETY: request only wait access to the specific process. A handle
    // remains tied to this process even if Windows later recycles its PID.
    unsafe {
        let raw = OpenProcess(PROCESS_SYNCHRONIZE, 0, pid);
        if raw.is_null() {
            let e = io::Error::last_os_error();
            if e.raw_os_error() == Some(ERROR_INVALID_PARAMETER as i32) {
                return Ok(None);
            }
            return Err(e);
        }
        Ok(Some(OwnedHandle::from_raw_handle(raw)))
    }
}

// AuthenticationId identifies the logon even if the same account has several
// desktop sessions. Named pipes (unlike Local mutexes) span sessions.
fn logon_id(process: HANDLE) -> io::Result<u64> {
    let mut raw = null_mut();
    let mut info = TOKEN_STATISTICS::default();
    let mut len = 0;
    // SAFETY: process is a live process handle. The token handle is owned on
    // success and the output buffer is exactly one TOKEN_STATISTICS.
    unsafe {
        if OpenProcessToken(process, TOKEN_QUERY, &mut raw) == 0 {
            return Err(io::Error::last_os_error());
        }
        let token = OwnedHandle::from_raw_handle(raw);
        if GetTokenInformation(
            token.as_raw_handle(),
            TokenStatistics,
            (&raw mut info).cast(),
            size_of::<TOKEN_STATISTICS>() as u32,
            &mut len,
        ) == 0
        {
            return Err(io::Error::last_os_error());
        }
    }
    let id = info.AuthenticationId;
    Ok((id.HighPart as u64) << 32 | id.LowPart as u64)
}

impl Endpoint {
    pub fn new(path: &Path) -> io::Result<Self> {
        // SAFETY: this pseudo-handle is valid in the current process.
        let logon = logon_id(unsafe { GetCurrentProcess() })?;
        let name = format!("aconsole.settings.{logon:016x}.{:016x}", config_key(path)?);
        Ok(Self { name, logon })
    }

    fn pipe_name(&self) -> String {
        format!(r"\\.\pipe\{}", self.name)
    }

    pub fn bind(&self) -> io::Result<Option<Server>> {
        let wide = |name: String| name.encode_utf16().chain([0]).collect::<Vec<_>>();
        let mutex = wide(format!(r"Local\{}", self.name));
        let pipe = wide(self.pipe_name());
        // SAFETY: both names are NUL-terminated. Handles are non-inheritable
        // and transferred into RAII wrappers on success.
        unsafe {
            let raw = CreateMutexW(null(), 0, mutex.as_ptr());
            if raw.is_null() {
                return Err(io::Error::last_os_error());
            }
            let exists = GetLastError() == ERROR_ALREADY_EXISTS;
            let mutex = OwnedHandle::from_raw_handle(raw);
            if exists {
                return Ok(None);
            }
            let raw = CreateEventW(null(), 1, 0, null());
            if raw.is_null() {
                return Err(io::Error::last_os_error());
            }
            let ready = OwnedHandle::from_raw_handle(raw);
            let raw = CreateNamedPipeW(
                pipe.as_ptr(),
                PIPE_ACCESS_INBOUND | FILE_FLAG_FIRST_PIPE_INSTANCE | FILE_FLAG_OVERLAPPED,
                PIPE_REJECT_REMOTE_CLIENTS,
                1,
                0,
                5,
                0,
                null(),
            );
            if raw == INVALID_HANDLE_VALUE {
                return Err(io::Error::last_os_error());
            }
            Ok(Some(Server {
                pipe: File::from_raw_handle(raw),
                ready,
                _mutex: mutex,
            }))
        }
    }

    pub fn notify(
        &self,
        terminal: Option<u32>,
        _token: Option<&str>,
        target: Target,
    ) -> io::Result<bool> {
        let mut pipe = match OpenOptions::new()
            .write(true)
            .custom_flags(SECURITY_SQOS_PRESENT | SECURITY_ANONYMOUS)
            .open(self.pipe_name())
        {
            Ok(pipe) => pipe,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(false),
            // A pending raise is sufficient only for a direct CLI request.
            Err(e) if e.raw_os_error() == Some(ERROR_PIPE_BUSY as i32) => {
                return Ok(terminal.is_none());
            }
            Err(e) => return Err(e),
        };
        let mut pid = 0;
        // SAFETY: query the connected pipe, not a PID from a file or message.
        // Grant foreground permission only to the server in our logon session.
        unsafe {
            if GetNamedPipeServerProcessId(pipe.as_raw_handle(), &mut pid) == 0 {
                return Err(io::Error::last_os_error());
            }
            let raw = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if raw.is_null() {
                return Err(io::Error::last_os_error());
            }
            let process = OwnedHandle::from_raw_handle(raw);
            if logon_id(process.as_raw_handle())? != self.logon {
                return Err(io::ErrorKind::PermissionDenied.into());
            }
            AllowSetForegroundWindow(pid);
        }
        pipe.write_all(&super::header(terminal, target))?;
        Ok(true)
    }
}

impl Server {
    pub fn receive(&self, terminal: Option<&OwnedHandle>) -> io::Result<Request> {
        let handle = self.pipe.as_raw_handle();
        loop {
            let mut op = OVERLAPPED {
                hEvent: self.ready.as_raw_handle(),
                ..Default::default()
            };
            // SAFETY: a single listener owns all pipe I/O. The OVERLAPPED
            // and its event remain live until the pending operation finishes.
            unsafe {
                if ConnectNamedPipe(handle, &mut op) == 0 {
                    match GetLastError() {
                        // A short-lived client can finish writing and close
                        // before ConnectNamedPipe. Drain the buffered request
                        // before DisconnectNamedPipe discards unread bytes.
                        ERROR_PIPE_CONNECTED | ERROR_NO_DATA => (),
                        ERROR_IO_PENDING => {
                            let exited = terminal.is_some_and(|process| {
                                let handles = [op.hEvent, process.as_raw_handle()];
                                // Prefer a queued handoff when both handles are ready.
                                WaitForMultipleObjects(2, handles.as_ptr(), 0, INFINITE)
                                    == WAIT_OBJECT_0 + 1
                            });
                            if exited {
                                CancelIoEx(handle, &op);
                            }
                            // Even after cancellation, wait for completion before
                            // releasing op. A racing connection can still succeed.
                            let mut bytes = 0;
                            if GetOverlappedResult(handle, &op, &mut bytes, 1) == 0 {
                                let e = io::Error::last_os_error();
                                if exited
                                    && e.raw_os_error() == Some(ERROR_OPERATION_ABORTED as i32)
                                {
                                    return Ok(Request::Closed);
                                }
                                return Err(e);
                            }
                        }
                        _ => return Err(io::Error::last_os_error()),
                    }
                }
                let mut packet = [0; 5];
                let mut bytes = 0;
                let mut read = OVERLAPPED {
                    hEvent: op.hEvent,
                    ..Default::default()
                };
                let received = ReadFile(handle, packet.as_mut_ptr(), 5, &mut bytes, &mut read) != 0
                    || GetLastError() == ERROR_IO_PENDING
                        && GetOverlappedResult(handle, &read, &mut bytes, 1) != 0;
                DisconnectNamedPipe(handle);
                if received && let Some(focus) = super::parse_header(&packet[..bytes as usize]) {
                    return Ok(Request::Raise(focus));
                }
            }
        }
    }
}
