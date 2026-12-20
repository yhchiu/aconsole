use super::config_key;
use std::{
    fs::{File, OpenOptions},
    io::{self, Read, Write},
    os::windows::{
        fs::OpenOptionsExt,
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
    },
    path::Path,
    ptr::{null, null_mut},
};
use windows_sys::Win32::{
    Foundation::{
        ERROR_ALREADY_EXISTS, ERROR_NO_DATA, ERROR_PIPE_BUSY, ERROR_PIPE_CONNECTED, GetLastError,
        HANDLE, INVALID_HANDLE_VALUE,
    },
    Security::{GetTokenInformation, TOKEN_QUERY, TOKEN_STATISTICS, TokenStatistics},
    Storage::FileSystem::{
        FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_ACCESS_INBOUND, SECURITY_ANONYMOUS,
        SECURITY_SQOS_PRESENT,
    },
    System::{
        Pipes::{
            ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, GetNamedPipeServerProcessId,
            PIPE_REJECT_REMOTE_CLIENTS,
        },
        Threading::{
            CreateMutexW, GetCurrentProcess, OpenProcess, OpenProcessToken,
            PROCESS_QUERY_LIMITED_INFORMATION,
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
    _mutex: OwnedHandle,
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
        // SAFETY: both names are NUL-terminated. The handles are synchronous,
        // non-inheritable and transferred into RAII wrappers on success.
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
            let raw = CreateNamedPipeW(
                pipe.as_ptr(),
                PIPE_ACCESS_INBOUND | FILE_FLAG_FIRST_PIPE_INSTANCE,
                PIPE_REJECT_REMOTE_CLIENTS,
                1,
                0,
                1,
                0,
                null(),
            );
            if raw == INVALID_HANDLE_VALUE {
                return Err(io::Error::last_os_error());
            }
            Ok(Some(Server {
                pipe: File::from_raw_handle(raw),
                _mutex: mutex,
            }))
        }
    }

    pub fn notify(&self, _token: Option<&str>) -> io::Result<bool> {
        let mut pipe = match OpenOptions::new()
            .write(true)
            .custom_flags(SECURITY_SQOS_PRESENT | SECURITY_ANONYMOUS)
            .open(self.pipe_name())
        {
            Ok(pipe) => pipe,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(false),
            Err(e) if e.raw_os_error() == Some(ERROR_PIPE_BUSY as i32) => return Ok(true),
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
        pipe.write_all(&[1])?;
        Ok(true)
    }
}

impl Server {
    pub fn receive(&self) -> io::Result<super::Focus> {
        let handle = self.pipe.as_raw_handle();
        loop {
            // SAFETY: there is one reader and this synchronous pipe remains
            // open for the whole connect/read/disconnect cycle.
            if unsafe { ConnectNamedPipe(handle, null_mut()) } == 0 {
                let e = io::Error::last_os_error();
                if !matches!(
                    e.raw_os_error().map(|n| n as u32),
                    Some(ERROR_PIPE_CONNECTED | ERROR_NO_DATA)
                ) {
                    return Err(e);
                }
            }
            let mut byte = [0];
            let received = (&self.pipe).read_exact(&mut byte).is_ok() && byte == [1];
            // SAFETY: release the client before waiting for another request.
            unsafe { DisconnectNamedPipe(handle) };
            if received {
                return Ok(super::Focus::default());
            }
        }
    }
}
