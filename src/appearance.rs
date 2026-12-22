//! Follow the desktop's light or dark preference while `ui.theme` is "system".
//! winit reports it on Windows. Linux desktops publish it through the settings
//! portal, which winit does not read.
use super::*;
use aconsole::scheme;

/// Whether this window follows the desktop, and the preference it last used.
#[derive(Default)]
pub struct System {
    wanted: bool,
    dark: bool,
    #[cfg(target_os = "linux")]
    portal: Option<portal::Watch>,
}
impl System {
    /// Start or stop following. True when the colors in use have to change.
    #[cfg_attr(not(target_os = "linux"), allow(unused_variables))]
    pub fn follow(&mut self, wanted: bool, wake: &Wake) -> bool {
        if self.wanted != wanted {
            self.wanted = wanted;
            #[cfg(target_os = "linux")]
            {
                self.portal = wanted.then(|| portal::watch(wake.clone())).flatten();
            }
        }
        wanted && std::mem::replace(&mut self.dark, scheme::system_dark()) != self.dark
    }
}
/// Remember what winit knows. It knows nothing on Linux.
pub fn report(theme: Option<winit::window::Theme>) {
    if let Some(theme) = theme {
        scheme::set_system_dark(theme == winit::window::Theme::Dark);
    }
}
impl App {
    pub fn follow_system(&mut self) {
        let wanted = self.c.ui.theme == scheme::SYSTEM;
        if !self.system.follow(wanted, &self.wake) {
            return;
        }
        // The terminal may follow the interface below its own overrides. Take only the
        // colors, since a full reload would also reset a temporary zoom.
        if let Ok(c) = Config::load(&self.path) {
            self.c.colors = c.colors;
        }
        self.pending.get_or_insert(self.extent);
        self.dirty = true;
    }
}

/// A read-only client for one D-Bus property. A D-Bus library would add dozens of
/// crates to read a single number.
#[cfg(target_os = "linux")]
mod portal {
    use super::*;
    use std::{
        io::{self, BufRead, BufReader, Read, Write},
        net::Shutdown,
        os::{
            linux::net::SocketAddrExt,
            unix::{ffi::OsStringExt, net::SocketAddr, net::UnixStream},
        },
        sync::mpsc,
    };

    const NAME: &str = "org.freedesktop.portal.Desktop";
    const PATH: &str = "/org/freedesktop/portal/desktop";
    const SETTINGS: &str = "org.freedesktop.portal.Settings";
    const NAMESPACE: &str = "org.freedesktop.appearance";
    const KEY: &str = "color-scheme";
    const ENDIAN: u8 = if cfg!(target_endian = "big") {
        b'B'
    } else {
        b'l'
    };
    /// The serial of the call whose reply holds the current value.
    const READ: u32 = 3;

    /// Dropping this closes the connection, which ends its thread.
    pub struct Watch(UnixStream);
    impl Drop for Watch {
        fn drop(&mut self) {
            let _ = self.0.shutdown(Shutdown::Both);
        }
    }
    pub fn watch(wake: Wake) -> Option<Watch> {
        // Without an answer, stay with the light scheme.
        scheme::set_system_dark(false);
        let stream = addresses()
            .iter()
            .find_map(|a| UnixStream::connect_addr(a).ok())?;
        let ours = Watch(stream.try_clone().ok()?);
        let (answered, answer) = mpsc::channel();
        std::thread::Builder::new()
            .name("appearance".into())
            .stack_size(128 << 10)
            .spawn(move || {
                let _ = listen(stream, |dark| {
                    if scheme::set_system_dark(dark) {
                        wake()
                    }
                    let _ = answered.send(());
                });
            })
            .ok()?;
        // A running portal answers in a few milliseconds. Waiting for it avoids
        // opening in one scheme and switching to the other right away.
        let _ = answer.recv_timeout(Duration::from_millis(150));
        Some(ours)
    }

    fn addresses() -> Vec<SocketAddr> {
        let text = std::env::var("DBUS_SESSION_BUS_ADDRESS").unwrap_or_default();
        let mut found: Vec<_> = text.split(';').filter_map(address).collect();
        if text.is_empty()
            && let Some(dir) = std::env::var_os("XDG_RUNTIME_DIR")
        {
            found.extend(SocketAddr::from_pathname(PathBuf::from(dir).join("bus")).ok());
        }
        found
    }
    fn address(text: &str) -> Option<SocketAddr> {
        let options = text.strip_prefix("unix:")?;
        options.split(',').find_map(|option| {
            let (key, value) = option.split_once('=')?;
            let value = unescape(value)?;
            match key {
                "path" => SocketAddr::from_pathname(std::ffi::OsString::from_vec(value)).ok(),
                "abstract" => SocketAddr::from_abstract_name(value).ok(),
                _ => None,
            }
        })
    }
    fn unescape(text: &str) -> Option<Vec<u8>> {
        let mut bytes = text.bytes();
        let mut out = vec![];
        while let Some(b) = bytes.next() {
            out.push(if b == b'%' {
                let digit = |b: Option<u8>| char::from(b?).to_digit(16);
                (digit(bytes.next())? * 16 + digit(bytes.next())?) as u8
            } else {
                b
            });
        }
        Some(out)
    }

    /// Ask for the current preference, then report every change until the
    /// connection closes.
    fn listen(mut bus: UnixStream, mut report: impl FnMut(bool)) -> io::Result<()> {
        let uid = rustix::process::getuid().as_raw().to_string();
        let hex: String = uid.bytes().map(|b| format!("{b:02x}")).collect();
        bus.write_all(format!("\0AUTH EXTERNAL {hex}\r\n").as_bytes())?;
        let mut input = BufReader::with_capacity(4096, bus.try_clone()?);
        let mut line = vec![];
        input.by_ref().take(1024).read_until(b'\n', &mut line)?;
        if !line.starts_with(b"OK ") {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        bus.write_all(b"BEGIN\r\n")?;
        let daemon = ["org.freedesktop.DBus", "/org/freedesktop/DBus"];
        let rule = format!(
            "type='signal',sender='{NAME}',path='{PATH}',interface='{SETTINGS}',\
             member='SettingChanged',arg0='{NAMESPACE}'"
        );
        bus.write_all(&call(1, daemon, daemon[0], "Hello", &[]))?;
        bus.write_all(&call(2, daemon, daemon[0], "AddMatch", &[&rule]))?;
        // ReadOne is newer, but every version still answers Read.
        let args = [NAMESPACE, KEY];
        bus.write_all(&call(READ, [NAME, PATH], SETTINGS, "Read", &args))?;
        loop {
            if let Some(dark) = receive(&mut input)?.as_deref().and_then(preference) {
                report(dark)
            }
        }
    }

    fn pad(out: &mut Vec<u8>, to: usize) {
        out.resize(out.len().next_multiple_of(to), 0);
    }
    fn put(out: &mut Vec<u8>, text: &str) {
        pad(out, 4);
        out.extend((text.len() as u32).to_ne_bytes());
        out.extend(text.as_bytes());
        out.push(0);
    }
    fn call(
        serial: u32,
        [name, path]: [&str; 2],
        interface: &str,
        member: &str,
        args: &[&str],
    ) -> Vec<u8> {
        let mut fields = vec![];
        for (code, kind, text) in [
            (1, b'o', path),
            (2, b's', interface),
            (3, b's', member),
            (6, b's', name),
        ] {
            pad(&mut fields, 8);
            fields.extend([code, 1, kind, 0]);
            put(&mut fields, text);
        }
        if !args.is_empty() {
            pad(&mut fields, 8);
            fields.extend([8, 1, b'g', 0, args.len() as u8]);
            fields.extend(args.iter().map(|_| b's'));
            fields.push(0);
        }
        let mut body = vec![];
        for arg in args {
            put(&mut body, arg);
        }
        let mut out = vec![ENDIAN, 1, 0, 1];
        for n in [body.len() as u32, serial, fields.len() as u32] {
            out.extend(n.to_ne_bytes());
        }
        out.extend(fields);
        pad(&mut out, 8);
        out.extend(body);
        out
    }

    /// The next message. None when it is too long to be one of ours.
    fn receive(input: &mut impl Read) -> io::Result<Option<Vec<u8>>> {
        let mut data = vec![0; 16];
        input.read_exact(&mut data)?;
        let number = |at: usize| u32::from_ne_bytes(data[at..at + 4].try_into().unwrap());
        if data[0] != ENDIAN {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let rest = u64::from(number(12)).next_multiple_of(8) + u64::from(number(4));
        if rest > 64 << 10 {
            io::copy(&mut input.take(rest), &mut io::sink())?;
            return Ok(None);
        }
        data.resize(16 + rest as usize, 0);
        input.read_exact(&mut data[16..])?;
        Ok(Some(data))
    }

    struct Cursor<'a> {
        data: &'a [u8],
        at: usize,
    }
    impl<'a> Cursor<'a> {
        fn take(&mut self, len: usize) -> Option<&'a [u8]> {
            let part = self.data.get(self.at..self.at.checked_add(len)?)?;
            self.at += len;
            Some(part)
        }
        fn byte(&mut self) -> Option<u8> {
            self.take(1).map(|b| b[0])
        }
        fn number(&mut self) -> Option<u32> {
            self.at = self.at.next_multiple_of(4);
            Some(u32::from_ne_bytes(self.take(4)?.try_into().ok()?))
        }
        fn text(&mut self, len: usize) -> Option<&'a str> {
            let text = std::str::from_utf8(self.take(len)?).ok();
            self.at += 1;
            text
        }
        fn string(&mut self) -> Option<&'a str> {
            let len = self.number()? as usize;
            self.text(len)
        }
        fn signature(&mut self) -> Option<&'a str> {
            let len = self.byte()? as usize;
            self.text(len)
        }
    }
    /// Whether a message says that dark is preferred, if it says anything about it.
    fn preference(data: &[u8]) -> Option<bool> {
        let mut c = Cursor { data, at: 12 };
        let end = 16 + c.number()? as usize;
        let (mut member, mut reply) = (None, None);
        while c.at < end {
            c.at = c.at.next_multiple_of(8);
            let code = c.byte()?;
            match c.signature()? {
                "u" => {
                    let n = c.number()?;
                    reply = reply.or((code == 5).then_some(n));
                }
                "g" => drop(c.signature()?),
                "s" | "o" => {
                    let s = c.string()?;
                    member = member.or((code == 3).then_some(s));
                }
                _ => return None,
            }
        }
        c.at = c.at.next_multiple_of(8);
        match data[1] {
            2 if reply == Some(READ) => (),
            // No portal, or a desktop without this setting.
            3 if reply == Some(READ) => return Some(false),
            4 if member == Some("SettingChanged") => {
                if c.string()? != NAMESPACE || c.string()? != KEY {
                    return None;
                }
            }
            _ => return None,
        }
        // Read wraps the value in a second variant.
        loop {
            match c.signature()? {
                "v" => (),
                "u" => return Some(c.number()? == 1),
                _ => return None,
            }
        }
    }

    #[test]
    fn addresses_follow_the_specification() {
        let path = |s: &str| address(s)?.as_pathname().map(PathBuf::from);
        let expected = Some(PathBuf::from("/run/user/1000/bus"));
        assert_eq!(path("unix:path=/run/user/1000/bus"), expected);
        assert_eq!(path("unix:guid=ab12,path=/run/user%2f1000/bus"), expected);
        let name = address("unix:abstract=/tmp/dbus-x,guid=1").unwrap();
        assert_eq!(name.as_abstract_name(), Some(&b"/tmp/dbus-x"[..]));
        for other in ["", "tcp:host=127.0.0.1", "unix:tmpdir=/tmp", "unix:path=%2"] {
            assert!(address(other).is_none(), "{other}");
        }
    }

    #[test]
    fn answers_and_signals_are_read_and_damaged_messages_ignored() {
        // Bodies as the portal sends them: a nested variant, then a signal.
        let message = |kind: u8, field: &[u8], body: &[u8]| {
            let mut m = vec![ENDIAN, kind, 0, 1];
            for n in [body.len() as u32, 9, field.len() as u32] {
                m.extend(n.to_ne_bytes());
            }
            m.extend(field);
            pad(&mut m, 8);
            m.extend(body);
            m
        };
        let reply_to = |serial: u32| {
            let mut f = vec![5, 1, b'u', 0];
            f.extend(serial.to_ne_bytes());
            f
        };
        let value = |n: u32| {
            let mut b = vec![1, b'v', 0, 1, b'u', 0, 0, 0];
            b.extend(n.to_ne_bytes());
            b
        };
        for (n, dark) in [(0, false), (1, true), (2, false)] {
            let m = message(2, &reply_to(READ), &value(n));
            assert_eq!(preference(&m), Some(dark));
            // Every shorter version of it is refused without a panic.
            for len in 2..m.len() {
                assert_eq!(preference(&m[..len]), None);
            }
        }
        assert_eq!(preference(&message(2, &reply_to(1), &value(1))), None);
        assert_eq!(preference(&message(3, &reply_to(READ), &[])), Some(false));
        let signal = |key: &str| {
            let mut field = vec![3, 1, b's', 0];
            put(&mut field, "SettingChanged");
            let mut body = vec![];
            put(&mut body, NAMESPACE);
            put(&mut body, key);
            body.extend([1, b'u', 0]);
            pad(&mut body, 4);
            body.extend(1u32.to_ne_bytes());
            message(4, &field, &body)
        };
        assert_eq!(preference(&signal(KEY)), Some(true));
        assert_eq!(preference(&signal("accent-color")), None);
        // An oversized message is skipped without losing the next one.
        let mut input = message(4, &[], &vec![0; 70 << 10]);
        input.extend(signal(KEY));
        let mut input = &input[..];
        assert!(receive(&mut input).unwrap().is_none());
        let next = receive(&mut input).unwrap().unwrap();
        assert_eq!(preference(&next), Some(true));
        assert!(receive(&mut input).is_err());
    }

    #[test]
    fn a_session_authenticates_asks_once_and_ends_with_the_connection() {
        let (client, server) = UnixStream::pair().unwrap();
        let (tx, rx) = mpsc::channel();
        let ours = Watch(client.try_clone().unwrap());
        let thread = std::thread::spawn(move || listen(client, |dark| tx.send(dark).unwrap()));
        let mut input = BufReader::new(server.try_clone().unwrap());
        let mut line = String::new();
        input.read_line(&mut line).unwrap();
        assert!(line.starts_with("\0AUTH EXTERNAL "));
        (&server).write_all(b"OK 0123\r\n").unwrap();
        line.clear();
        input.read_line(&mut line).unwrap();
        assert_eq!(line, "BEGIN\r\n");
        for member in ["Hello", "AddMatch", "Read"] {
            let m = receive(&mut input).unwrap().unwrap();
            assert!(m.windows(member.len()).any(|w| w == member.as_bytes()));
        }
        let mut answer = vec![ENDIAN, 2, 0, 1];
        for n in [12u32, 1, 8] {
            answer.extend(n.to_ne_bytes());
        }
        answer.extend([5, 1, b'u', 0]);
        answer.extend(READ.to_ne_bytes());
        answer.extend([1, b'v', 0, 1, b'u', 0, 0, 0]);
        answer.extend(1u32.to_ne_bytes());
        (&server).write_all(&answer).unwrap();
        assert!(rx.recv_timeout(Duration::from_secs(5)).unwrap());
        drop(ours);
        assert!(thread.join().unwrap().is_err());
    }
}

#[cfg(all(test, target_os = "linux"))]
#[test]
fn a_change_recolors_the_window_and_keeps_the_zoom() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("test.toml");
    let text = "[ui]\ntheme='system'\n[terminal]\ntheme='follow-ui'\n[colors]\nselection=[1,2,3]";
    std::fs::write(&path, text).unwrap();
    let mut app = App::fixture(path.clone(), "exec cat");
    app.c = Config::load(&path).unwrap();
    // Not connected to the desktop running this test.
    app.system.wanted = true;
    app.system.dark = scheme::system_dark();
    let zoom = app.c.font.size + 3.;
    app.c.font.size = zoom;
    for dark in [true, false, true] {
        report(Some(if dark {
            winit::window::Theme::Dark
        } else {
            winit::window::Theme::Light
        }));
        app.dirty = false;
        app.follow_system();
        let scheme = if dark {
            "aconsole-dark"
        } else {
            "aconsole-light"
        };
        let colors = &scheme::get(scheme).unwrap().colors;
        assert_eq!(app.theme().dark, dark);
        assert_eq!(app.c.colors.background, colors.background);
        assert_eq!(app.c.colors.selection, [1, 2, 3]);
        assert_eq!(app.c.font.size, zoom);
        assert!(app.dirty);
        app.dirty = false;
        app.follow_system();
        assert!(!app.dirty);
    }
    // Other schemes ignore the desktop.
    app.c.ui.theme = "paper".into();
    report(Some(winit::window::Theme::Light));
    app.follow_system();
    assert!(!app.dirty && app.system.portal.is_none());
}
