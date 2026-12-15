use super::*;
use arboard::Clipboard;
pub fn local(b: MouseButton, m: Mods, c: &config::Mouse) -> Option<&'static str> {
    match b {
        MouseButton::Right => Some(
            if (c.right_click == "paste") ^ (m.shift_key() && m.control_key()) {
                "paste"
            } else {
                "menu"
            },
        ),
        MouseButton::Middle if c.middle_click == "paste" => Some("paste"),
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
fn policy() {
    let c = Config::parse("[mouse]\npaste_buttons=['middle']").unwrap();
    assert_eq!(
        local(MouseButton::Right, Mods::empty(), &c.mouse),
        Some("menu")
    );
    assert_eq!(
        local(MouseButton::Right, Mods::SHIFT | Mods::CONTROL, &c.mouse),
        Some("paste")
    );
}
