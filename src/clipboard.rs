use super::*;
use arboard::Clipboard;
pub fn local(b: MouseButton, m: Mods, c: &config::Mouse) -> Option<&'static str> {
    let action = match b {
        MouseButton::Right => c.right_click.as_str(),
        MouseButton::Middle => c.middle_click.as_str(),
        _ => return None,
    };
    let swap = b == MouseButton::Right && m.shift_key() && m.control_key();
    match (action, swap) {
        ("paste", false) | ("menu", true) => Some("paste"),
        ("menu", false) | ("paste", true) => Some("menu"),
        _ => None,
    }
}
impl App {
    pub fn clipboard(&mut self) -> Result<&mut Clipboard, arboard::Error> {
        if self.clipboard.is_none() {
            self.clipboard = Some(Clipboard::new()?)
        }
        Ok(self.clipboard.as_mut().unwrap())
    }
    pub fn write(&mut self, out: copy::Output) -> Result<(), arboard::Error> {
        let c = self.clipboard()?;
        if let Some(html) = out.html {
            c.set_html(html, Some(out.text))
        } else {
            c.set_text(out.text)
        }
    }
}
#[test]
fn mouse_click_actions_respect_no_action_and_only_swap_the_right_button() {
    let mut mouse = Config::safe().mouse;
    mouse.right_click = "none".into();
    mouse.middle_click = "menu".into();
    for mods in [Mods::empty(), Mods::SHIFT, Mods::CONTROL | Mods::SHIFT] {
        assert_eq!(local(MouseButton::Right, mods, &mouse), None);
        assert_eq!(local(MouseButton::Middle, mods, &mouse), Some("menu"));
    }
}
#[test]
fn policy() {
    let c = Config::parse("").unwrap();
    assert_eq!(
        local(MouseButton::Middle, Mods::empty(), &c.mouse),
        Some("paste")
    );
    assert_eq!(
        local(MouseButton::Right, Mods::empty(), &c.mouse),
        Some("menu")
    );
    assert_eq!(
        local(MouseButton::Right, Mods::SHIFT | Mods::CONTROL, &c.mouse),
        Some("paste")
    );
    let c = Config::parse("[mouse]\nright_click='paste'").unwrap();
    assert_eq!(
        local(MouseButton::Right, Mods::empty(), &c.mouse),
        Some("paste")
    );
    assert_eq!(
        local(MouseButton::Right, Mods::SHIFT | Mods::CONTROL, &c.mouse),
        Some("menu")
    );
}
impl App {
    pub fn toast(&mut self, s: &str) {
        self.toast_as(s, Tone::Info)
    }
    pub fn toast_as(&mut self, s: &str, tone: Tone) {
        self.notice = s.into();
        self.tone = tone;
        self.until = Some(Instant::now() + Duration::from_secs(2));
        self.dirty = true
    }
    pub fn copy_action(&mut self, key: &str) {
        self.copy_using(key, |app, data| app.write(data).is_ok());
    }
    pub(super) fn copy_using(
        &mut self,
        key: &str,
        write: impl FnOnce(&mut Self, copy::Output) -> bool,
    ) {
        let fmt = match key {
            "copy_plain" => "plain",
            "copy_html" => "html",
            "copy_ansi" => "ansi",
            _ => &self.c.clipboard.default_copy_format,
        }
        .to_owned();
        let colors = self.c.colors;
        #[cfg(any(test, feature = "perf-probes"))]
        let started = self.copy_probe.as_ref().map(|_| Instant::now());
        let out = copy::capture(&mut self.tab().screen, key, &fmt, colors);
        #[cfg(any(test, feature = "perf-probes"))]
        if let (Some(p), Some(start)) = (&mut self.copy_probe, started) {
            p.captured(start, out.as_ref().ok());
        }
        let l = self.lang;
        let (msg, tone) = match out {
            Err(copy::Failure::Empty) => (l.tr("Nothing to copy", "沒有可複製文字"), Tone::Error),
            Err(copy::Failure::Limit) => (
                l.tr("Copy exceeds 8 MiB", "複製內容超過 8 MiB"),
                Tone::Error,
            ),
            Ok(data) => {
                if let Some(run) = &mut self.soak {
                    run.unexpected |=
                        key != "copy_tab" || self.find.is_some() || self.read.is_some();
                    run.checkpoint(
                        &self.tabs,
                        self.index,
                        &self.fonts,
                        data.text.len() + data.html.as_ref().map_or(0, String::len),
                    );
                }
                let written = write(self, data);
                #[cfg(any(test, feature = "perf-probes"))]
                if let Some(p) = &mut self.copy_probe {
                    p.written(written);
                }
                copy_result(l, &fmt, written)
            }
        };
        self.toast_as(msg, tone)
    }
}
pub fn copy_result(l: Lang, fmt: &str, written: bool) -> (&'static str, Tone) {
    if written {
        (success(l, fmt), Tone::Done)
    } else {
        (
            l.tr("Clipboard write failed", "剪貼簿寫入失敗"),
            Tone::Error,
        )
    }
}
fn success(l: Lang, fmt: &str) -> &'static str {
    match fmt {
        "html" => l.tr("Copied HTML", "已複製為 HTML"),
        "ansi" => l.tr("Copied ANSI text", "已複製為 ANSI 文字"),
        _ => l.tr("Copied plain text", "已複製為純文字"),
    }
}
#[test]
fn messages() {
    assert!(success(Lang(true), "html").contains("HTML"));
    assert!(success(Lang(false), "ansi").contains("ANSI"));
}
pub fn remote(bytes: &[u8], policy: &config::Clipboard, foreground: bool) -> Option<String> {
    use base64::{Engine, engine::general_purpose::STANDARD};
    if !policy.osc52_write || !foreground && !policy.osc52_background {
        return None;
    }
    let pos = bytes.iter().position(|b| *b == b';')?;
    if !matches!(&bytes[..pos], b"c" | b"") {
        return None;
    }
    let raw = &bytes[pos + 1..];
    if raw.is_empty() || raw.len() > MIB.div_ceil(3) * 4 {
        return None;
    }
    let mut buf = vec![0; MIB.min(raw.len())];
    let n = STANDARD.decode_slice(raw, &mut buf).ok()?;
    buf.truncate(n);
    String::from_utf8(buf).ok()
}
#[test]
fn policy52() {
    use base64::{Engine, engine::general_purpose::STANDARD};
    let c = Config::parse("").unwrap().clipboard;
    assert!(remote(b"c;?", &c, true).is_none());
    assert!(remote(b"c;YQ==", &c, false).is_none());
    for n in [MIB, MIB + 1] {
        let s = format!("c;{}", STANDARD.encode(vec![b'A'; n]));
        assert_eq!(remote(s.as_bytes(), &c, true).is_some(), n == MIB)
    }
}
impl App {
    pub fn auto_copy(&mut self) {
        if self.display_available()
            && self.c.clipboard.copy_on_select
            && selection::range(&self.active().screen).is_some()
        {
            self.copy_action("copy")
        }
    }
}
#[test]
fn copy_on_select_defaults_to_on_unless_disabled() {
    let disabled = Config::parse("[clipboard]\ncopy_on_select=false").unwrap();
    assert!(!disabled.clipboard.copy_on_select);
    for fmt in ["plain", "html", "ansi"] {
        let c = Config::parse(&format!("[clipboard]\ndefault_copy_format='{fmt}'")).unwrap();
        assert!(c.clipboard.copy_on_select);
        assert_eq!(c.clipboard.default_copy_format, fmt)
    }
}
