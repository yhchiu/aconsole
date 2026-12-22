use crate::scheme;
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap as Map,
    fs,
    path::{Path, PathBuf},
};
use toml::Value;
pub const DEFAULT: &str = include_str!("../examples/aconsole.toml");
static DEFAULTS: std::sync::LazyLock<Value> =
    std::sync::LazyLock::new(|| toml::from_str(DEFAULT).unwrap());

macro_rules! model {
    ($name:ident { $($key:ident: $ty:ty),* $(,)? }) => {
        #[derive(Clone, Debug, Deserialize, PartialEq)]
        #[serde(deny_unknown_fields)]
        pub struct $name {
            $(pub $key: $ty),*
        }
    }
}
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Colors {
    pub foreground: [u8; 3],
    pub background: [u8; 3],
    pub selection: [u8; 3],
    pub ansi: [[u8; 3]; 16],
}
model!(Terminal { theme: String });
model!(Cursor {
    shape: String,
    blink: bool
});
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Ui {
    pub language: String,
    pub theme: String,
    pub show_menu_bar: bool,
    #[serde(default)]
    pub colors: UiColors,
}
/// Interface overrides for the selected scheme, independent of terminal colors.
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct UiColors {
    pub foreground: Option<[u8; 3]>,
    pub background: Option<[u8; 3]>,
    pub bar: Option<[u8; 3]>,
    pub raised: Option<[u8; 3]>,
    pub border: Option<[u8; 3]>,
    pub window_border: Option<[u8; 3]>,
    pub unfocused_window_border: Option<[u8; 3]>,
    pub hover: Option<[u8; 3]>,
    pub muted: Option<[u8; 3]>,
    pub faint: Option<[u8; 3]>,
    pub accent: Option<[u8; 3]>,
    pub selection: Option<[u8; 3]>,
    pub mark: Option<[u8; 3]>,
    pub ok: Option<[u8; 3]>,
    pub warn: Option<[u8; 3]>,
    pub danger: Option<[u8; 3]>,
}
model!(Window {
    initial_columns: usize,
    remember: bool,
    hide_title_bar: bool,
    show_border: bool,
    initial_rows: usize
});
/// Fonts chosen for exact code points, checked on load and sorted by range.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(try_from = "Map<String, String>")]
pub struct CodepointMap(Vec<(char, char, String)>);
impl CodepointMap {
    pub fn font(&self, c: char) -> Option<&str> {
        let after = self.0.partition_point(|(first, ..)| *first <= c);
        let (_, last, font) = self.0[..after].last()?;
        (c <= *last).then_some(font)
    }
    /// Whether plain English text must be checked against the map.
    pub fn has_ascii(&self) -> bool {
        self.0.first().is_some_and(|(first, ..)| first.is_ascii())
    }
}
impl TryFrom<Map<String, String>> for CodepointMap {
    type Error = String;
    fn try_from(map: Map<String, String>) -> Result<Self, String> {
        let show = |c: char| format!("U+{:04X}", c as u32);
        let mut rules = vec![];
        for (range, font) in map {
            let (first, last) = range.split_once('-').unwrap_or((&range, &range));
            let rule = code_point(first).zip(code_point(last)).filter(|(a, b)| {
                // No text contains surrogates, so such a range is a mistake.
                a <= b && (*b <= '\u{d7ff}' || *a >= '\u{e000}')
            });
            match rule {
                Some((a, b)) if !font.trim().is_empty() => rules.push((a, b, font.trim().into())),
                _ => return Err(format!("font.codepoint_map \"{range}\"")),
            }
        }
        rules.sort_unstable();
        for pair in rules.windows(2) {
            let [(a, b, _), (c, d, _)] = pair else {
                continue;
            };
            if c <= b {
                let [a, b, c, d] = [a, b, c, d].map(|c| show(*c));
                return Err(format!("font.codepoint_map {a}-{b} / {c}-{d}"));
            }
        }
        Ok(Self(rules))
    }
}
/// `U+` and up to six hexadecimal digits.
fn code_point(s: &str) -> Option<char> {
    let hex = s.strip_prefix("U+")?;
    if !(1..=6).contains(&hex.len()) || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    char::from_u32(u32::from_str_radix(hex, 16).ok()?)
}
model!(Font {
    family: Option<String>,
    size: f32,
    letter_spacing: i32,
    line_height: f32,
    ligatures: bool,
    cjk_locale: String,
    codepoint_map: CodepointMap,
    emoji_family: Option<String>,
    fallback: Vec<String>
});
impl Font {
    pub const LETTER_SPACING: std::ops::RangeInclusive<i32> = -4..=8;
}
model!(Tabs {
    position: String,
    min_width: u32,
    vertical_width: u32,
    show_numbers: bool,
    number_format: String,
    tab_close_button: String,
    new_button: Button,
    close_button: Button,
    confirm_close: bool,
    close_on_exit: String,
    new_tab_directory: String
});
impl Tabs {
    pub const WIDTH_CELLS: std::ops::RangeInclusive<u32> = 4..=26;
    pub const VERTICAL_CELLS: std::ops::RangeInclusive<u32> = 8..=40;

    pub fn should_close_on_exit(&self, code: u32) -> bool {
        match self.close_on_exit.as_str() {
            "always" => true,
            "never" => false,
            _ => code == 0,
        }
    }
}
model!(Button {
    visible: bool,
    position: String
});
model!(Mouse {
    cursor: String,
    right_click: String,
    middle_click: String,
    keep_right_click: bool,
    keep_middle_click: bool,
    word_delimiters: String
});
model!(Scroll {
    wheel_lines: i32,
    scroll_to_bottom_on_input: bool,
    scroll_to_bottom_on_output: bool,
    show_scrollbar: String
});
model!(Clipboard {
    default_copy_format: String,
    copy_on_select: bool,
    osc52_write: bool,
    osc52_background: bool,
    confirm_multiline_paste: bool,
    confirm_large_paste: bool,
    large_paste_threshold: usize,
    ctrl_copy_paste: String
});
impl Clipboard {
    /// Whether Ctrl+C copies a selection and Ctrl+V pastes on this platform.
    pub fn ctrl_copy_paste(&self) -> bool {
        match self.ctrl_copy_paste.as_str() {
            "on" => true,
            "off" => false,
            _ => cfg!(windows),
        }
    }
}
model!(History {
    max_lines_per_tab: usize,
    max_mib_per_tab: usize,
    max_mib_total: usize
});
model!(Profile {
program:String,name:Option<String>,args:Option<Vec<String>>,env:Option<Map<String,String>>,working_directory:Option<PathBuf>});
model!(General {
default_profile:Option<String>,keymap_file:Option<PathBuf>});
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Config {
    pub ui: Ui,
    pub terminal: Terminal,
    pub colors: Colors,
    pub cursor: Cursor,
    pub window: Window,
    pub font: Font,
    pub tabs: Tabs,
    pub mouse: Mouse,
    pub scrolling: Scroll,
    pub clipboard: Clipboard,
    pub scrollback: History,
    pub keys: toml::Table,
    pub shell: Option<Profile>,
    pub general: Option<General>,
    #[serde(default)]
    pub profiles: Map<String, Profile>,
    /// Key chord to action, such as "ctrl+shift+c" to "copy".
    #[serde(skip)]
    pub bindings: Map<String, String>,
    /// Action to its chords in the order written; the first is the one shown in menus.
    #[serde(skip)]
    pub shortcuts: Map<String, Vec<String>>,
}
pub fn defaults() -> &'static Value {
    &DEFAULTS
}

pub fn choices(name: &str) -> &'static [&'static str] {
    match name {
        "ui.language" => &["auto", "en", "zh-TW"],
        "font.cjk_locale" => &["auto", "zh-TW", "zh-CN", "ja-JP", "ko-KR"],
        "ui.theme" => scheme::UI_IDS,
        "terminal.theme" => scheme::TERMINAL_IDS,
        "cursor.shape" => &["block", "bar", "underline"],
        "tabs.position" => &["top", "bottom", "left", "right"],
        "tabs.tab_close_button" => &["always", "active_or_hover", "never"],
        "tabs.new_button.position" | "tabs.close_button.position" => {
            &["start", "end", "after_last"]
        }
        "tabs.new_tab_directory" => &["inherit", "home", "profile"],
        "tabs.close_on_exit" => &["success", "always", "never"],
        "mouse.cursor" => &["default", "text"],
        "mouse.right_click" | "mouse.middle_click" => &["paste", "menu", "none"],
        "scrolling.show_scrollbar" => &["auto", "never", "always"],
        "clipboard.default_copy_format" => &["plain", "html", "ansi"],
        "clipboard.ctrl_copy_paste" => &["platform", "on", "off"],
        _ => &[],
    }
}
pub fn path() -> PathBuf {
    let dir = std::env::var_os(if cfg!(windows) {
        "APPDATA"
    } else {
        "XDG_CONFIG_HOME"
    })
    .map(PathBuf::from)
    .unwrap_or_else(|| std::env::home_dir().unwrap_or_default().join(".config"));
    dir.join("aconsole/aconsole.toml")
}
fn merge(to: &mut Value, v: Value) {
    if let (Some(t), Value::Table(fields)) = (to.as_table_mut(), &v) {
        for (k, x) in fields {
            if let Some(y) = t.get_mut(k) {
                merge(y, x.clone())
            } else {
                t.insert(k.clone(), x.clone());
            }
        }
    } else {
        *to = v;
    }
}
/// Whether any shortcut in a `[keys]` table uses this chord.
fn uses_chord(keys: &Value, wanted: &str) -> bool {
    match keys {
        Value::String(s) => chord(s).is_some_and(|c| c == wanted),
        Value::Array(a) => a.iter().any(|v| uses_chord(v, wanted)),
        Value::Table(t) => t.values().any(|v| uses_chord(v, wanted)),
        _ => false,
    }
}
/// Default keys introduced after existing configuration files. They must not
/// turn a key those files already use into a conflict.
const LATER_KEYS: [&str; 1] = ["tab_list"];
pub fn chord(key: &str) -> Option<String> {
    let lower = key.to_ascii_lowercase();
    let mut parts = lower.split('+').collect::<Vec<_>>();
    let main = match parts.pop()? {
        "," => "comma",
        "=" => "equal",
        "-" => "minus",
        k => k,
    };
    if !(main.len() == 1 && main.as_bytes()[0].is_ascii_alphanumeric()
        || matches!(
            main,
            "tab"
                | "up"
                | "down"
                | "left"
                | "right"
                | "pageup"
                | "pagedown"
                | "home"
                | "end"
                | "insert"
                | "equal"
                | "minus"
                | "comma"
                | "numpadadd"
                | "numpadsubtract"
        )
        || main
            .strip_prefix('f')
            .and_then(|s| s.parse::<u8>().ok())
            .is_some_and(|n| (1..=12).contains(&n) && main == format!("f{n}")))
    {
        return None;
    }
    parts.sort_unstable();
    if parts.windows(2).any(|w| w[0] == w[1])
        || parts
            .iter()
            .any(|s| !matches!(*s, "ctrl" | "alt" | "shift"))
    {
        return None;
    }
    parts.push(main);
    Some(parts.join("+"))
}
impl Config {
    pub fn load(file: &Path) -> Result<Self, String> {
        match fs::read_to_string(file) {
            Ok(s) => Self::parse_at(&s, file, true),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Self::parse(""),
            Err(e) => Err(e.to_string()),
        }
    }
    pub fn safe() -> Self {
        let mut c = Self::parse("").unwrap();
        c.clipboard.osc52_write = false;
        c
    }
    pub fn parse(s: &str) -> Result<Self, String> {
        Self::parse_at(s, Path::new("aconsole.toml"), false)
    }
    pub(crate) fn parse_at(s: &str, file: &Path, existing_file: bool) -> Result<Self, String> {
        Self::validate(Self::values(s, Some(file), existing_file)?)
    }
    // The form can still show local fields if a referenced keymap is unavailable.
    pub(crate) fn values(
        s: &str,
        file: Option<&Path>,
        existing_file: bool,
    ) -> Result<Value, String> {
        let mut v = DEFAULTS.clone();
        // Before the separate per-tab preference, even a sparse file showed
        // the bar button. Explicit choices still win in the merge below.
        if existing_file {
            v["tabs"]["close_button"]["visible"] = true.into();
        }
        let mut custom: Value = toml::from_str(s).map_err(|e| e.to_string())?;
        let own = |v: &Value, key: &str| v.get("keys").is_some_and(|k| k.get(key).is_some());
        let mut later: Vec<&str> = LATER_KEYS
            .into_iter()
            .filter(|k| !own(&custom, k))
            .collect();
        if let Some(m) = custom.get_mut("mouse").and_then(Value::as_table_mut)
            && let Some(old) = m.remove("paste_buttons")
        {
            let list: Vec<String> = old.try_into().map_err(|_| "mouse.paste_buttons")?;
            let (right, middle) = match list.join(",").as_str() {
                "middle" => ("menu", "paste"),
                "right" => ("paste", "none"),
                "middle,right" | "right,middle" if list.len() == 2 => ("paste", "paste"),
                _ => return Err("mouse.paste_buttons".into()),
            };
            v["mouse"]["right_click"] = Value::from(right);
            v["mouse"]["middle_click"] = Value::from(middle);
        }

        // Follow the interface scheme before applying either set of overrides.
        let theme = |section: &str| {
            custom
                .get(section)
                .and_then(|s| s.get("theme"))
                .unwrap_or(&DEFAULTS[section]["theme"])
                .as_str()
                .unwrap_or_default()
        };
        let terminal = scheme::terminal(theme("terminal"), theme("ui"));
        let colors = Value::try_from(terminal.colors).map_err(|e| e.to_string())?;
        v.as_table_mut()
            .ok_or("defaults")?
            .insert("colors".into(), colors);

        if let Some(file) = file
            && let Some(name) = custom
                .get("general")
                .and_then(|x| x.get("keymap_file"))
                .and_then(Value::as_str)
        {
            let file = file.parent().unwrap_or(Path::new(".")).join(name);
            let raw = fs::read_to_string(file).map_err(|e| format!("general.keymap_file {e}"))?;
            let map: Value =
                toml::from_str(&raw).map_err(|e| format!("general.keymap_file {e}"))?;
            if !map
                .as_table()
                .is_some_and(|t| t.len() == 1 && t.get("keys").is_some_and(Value::is_table))
            {
                return Err("general.keymap_file".into());
            }
            later.retain(|k| !own(&map, k));
            merge(&mut v, map);
        }
        merge(&mut v, custom);
        for key in later {
            let default = std::mem::replace(&mut v["keys"][key], "".into());
            let wanted = default.as_str().and_then(chord).ok_or("defaults")?;
            if !uses_chord(&v["keys"], &wanted) {
                v["keys"][key] = default;
            }
        }
        Ok(v)
    }
    fn validate(v: Value) -> Result<Self, String> {
        let defaults = &DEFAULTS["keys"];
        let mut c: Self = v.try_into().map_err(|e: toml::de::Error| e.to_string())?;
        macro_rules! require {
            ($cond:expr,$field:expr) => {
                if !($cond) {
                    return Err($field.to_string());
                }
            };
        }
        let t = &c.tabs;
        require!(Tabs::WIDTH_CELLS.contains(&t.min_width), "tabs.min_width");
        require!(
            Tabs::VERTICAL_CELLS.contains(&t.vertical_width),
            "tabs.vertical_width"
        );
        for (key, value) in [
            ("ui.theme", &c.ui.theme),
            ("terminal.theme", &c.terminal.theme),
            ("cursor.shape", &c.cursor.shape),
            ("font.cjk_locale", &c.font.cjk_locale),
            ("tabs.position", &t.position),
            ("tabs.tab_close_button", &t.tab_close_button),
            ("tabs.new_button.position", &t.new_button.position),
            ("tabs.close_button.position", &t.close_button.position),
            ("tabs.new_tab_directory", &t.new_tab_directory),
            ("tabs.close_on_exit", &t.close_on_exit),
            ("mouse.cursor", &c.mouse.cursor),
            ("mouse.right_click", &c.mouse.right_click),
            ("mouse.middle_click", &c.mouse.middle_click),
            ("scrolling.show_scrollbar", &c.scrolling.show_scrollbar),
            (
                "clipboard.default_copy_format",
                &c.clipboard.default_copy_format,
            ),
            ("clipboard.ctrl_copy_paste", &c.clipboard.ctrl_copy_paste),
        ] {
            require!(choices(key).contains(&value.as_str()), key);
        }
        for (id, profile) in c
            .profiles
            .iter()
            .map(|(id, p)| (id.as_str(), p))
            .chain(c.shell.iter().map(|p| ("shell", p)))
        {
            require!(
                !id.trim().is_empty()
                    && !profile.program.trim().is_empty()
                    && !profile.program.contains('\0'),
                format!("{id}.program")
            );
            if let Some(env) = &profile.env {
                require!(
                    env.iter().all(|(key, val)| !key.is_empty()
                        && !key.contains(['=', '\0'])
                        && !val.contains('\0')),
                    format!("{id}.env")
                );
            }
        }
        let fmt = t.number_format.replacen("{n}", "", 1);
        let fmt = if fmt == t.number_format {
            fmt.replacen("{n:02}", "", 1)
        } else {
            fmt
        };
        require!(
            fmt != t.number_format && !fmt.contains(['{', '}']),
            "tabs.number_format"
        );
        require!(
            (2..=4096).contains(&c.window.initial_columns)
                && (1..=4096).contains(&c.window.initial_rows)
                && c.window.initial_columns * c.window.initial_rows <= 1_000_000,
            "window.initial_columns / initial_rows"
        );
        require!(
            c.font.size > 0.
                && c.font.size.is_finite()
                && c.font.line_height > 0.
                && c.font.line_height.is_finite(),
            "font.size / line_height"
        );
        require!(
            Font::LETTER_SPACING.contains(&c.font.letter_spacing),
            "font.letter_spacing"
        );
        require!(c.scrolling.wheel_lines > 0, "scrolling.wheel_lines");
        require!(
            c.clipboard.large_paste_threshold > 0,
            "clipboard.large_paste_threshold"
        );
        let h = &c.scrollback;
        require!(
            h.max_lines_per_tab > 0 && h.max_mib_per_tab > 0 && h.max_mib_total > 0,
            "scrollback.max_lines_per_tab / max_mib_per_tab / max_mib_total"
        );
        if let Some(name) = c.general.as_ref().and_then(|g| g.default_profile.as_ref()) {
            require!(c.profiles.contains_key(name), "general.default_profile");
        }
        let numbers = c
            .keys
            .get("enable_tab_numbers")
            .and_then(Value::as_bool)
            .ok_or("keys.enable_tab_numbers")?;
        let mut bind = |action: String, value: &Value, active: bool| -> Result<(), String> {
            let values = match value {
                Value::Array(list) => list.iter().map(Value::as_str).collect::<Option<Vec<_>>>(),
                v => v.as_str().map(|s| vec![s]),
            }
            .ok_or_else(|| action.clone())?;
            for value in values.into_iter().filter(|v| !v.is_empty()) {
                let k = chord(value).ok_or_else(|| format!("{action} = {value}"))?;
                if !active {
                    continue;
                }
                if let Some(other) = c.bindings.insert(k.clone(), action.clone()) {
                    return Err(format!("{action} / {other} = {value}"));
                }
                c.shortcuts.entry(action.clone()).or_default().push(k);
            }
            Ok(())
        };
        for (k, v) in &c.keys {
            match k.as_str() {
                "enable_tab_numbers" => (),
                "select_tab" | "new_tab_profile" => {
                    for (id, key) in v.as_table().ok_or(k)? {
                        let num = k == "select_tab";
                        require!(
                            if num {
                                defaults["select_tab"].get(id).is_some()
                            } else {
                                c.profiles.contains_key(id)
                            },
                            format!("keys.{k}.{id}")
                        );
                        bind(format!("{k}.{id}"), key, !num || numbers)?;
                    }
                }
                _ => {
                    require!(defaults.get(k).is_some(), format!("keys.{k}"));
                    bind(k.clone(), v, true)?;
                }
            }
        }
        Ok(c)
    }
}

#[test]
fn horizontal_tab_width_defaults_to_twelve_and_stays_in_cell_bounds() {
    assert_eq!(
        Config::parse("[tabs]\nposition='bottom'")
            .unwrap()
            .tabs
            .min_width,
        12
    );
    for width in [4, 8, 16, 26] {
        let tabs = Config::parse(&format!("[tabs]\nmin_width={width}"))
            .unwrap()
            .tabs;
        assert_eq!(tabs.min_width, width);
    }
    for width in ["-1", "0", "3", "27", "8.5", "'12'"] {
        assert!(Config::parse(&format!("[tabs]\nmin_width={width}")).is_err());
    }
}
#[test]
fn vertical_tab_width_is_separate_and_bounded() {
    let tabs = |s: &str| Config::parse(&format!("[tabs]\n{s}")).map(|c| c.tabs);
    let c = tabs("position='left'\nmin_width=9").unwrap();
    assert_eq!((c.min_width, c.vertical_width), (9, 18));
    for width in [8, 40] {
        let c = tabs(&format!("vertical_width={width}")).unwrap();
        assert_eq!((c.min_width, c.vertical_width), (12, width));
    }
    for width in ["7", "41", "-1", "18.5", "'18'"] {
        assert!(tabs(&format!("vertical_width={width}")).is_err());
    }
}
#[test]
fn per_tab_close_button_modes_are_independent_of_the_bar_button() {
    assert_eq!(Config::safe().tabs.tab_close_button, "active_or_hover");
    for mode in ["always", "active_or_hover", "never"] {
        for visible in [true, false] {
            let tabs = Config::parse(&format!(
                "[tabs]\ntab_close_button='{mode}'\nclose_button={{ visible={visible}, position='start' }}"
            )).unwrap().tabs;
            assert_eq!(tabs.tab_close_button, mode);
            assert_eq!(tabs.close_button.visible, visible);
            assert_eq!(tabs.close_button.position, "start");
        }
    }
    assert_eq!(
        Config::parse("[tabs]\ntab_close_button='end'").unwrap_err(),
        "tabs.tab_close_button"
    );
}
#[test]
fn close_on_exit_defaults_and_validation() {
    assert_eq!(Config::parse("").unwrap().tabs.close_on_exit, "success");
    for (value, zero, nonzero) in [
        ("success", true, false),
        ("always", true, true),
        ("never", false, false),
    ] {
        let c = Config::parse(&format!("[tabs]\nclose_on_exit='{value}'")).unwrap();
        assert_eq!(c.tabs.should_close_on_exit(0), zero);
        assert_eq!(c.tabs.should_close_on_exit(1), nonzero);
        assert_eq!(c.tabs.should_close_on_exit(u32::MAX), nonzero);
    }
    assert_eq!(
        Config::parse("[tabs]\nclose_on_exit='auto'").unwrap_err(),
        "tabs.close_on_exit"
    );
}
#[test]
fn mouse_cursor_is_independent_of_the_terminal_caret() {
    assert_eq!(Config::parse("").unwrap().mouse.cursor, "default");
    let c = Config::parse("[mouse]\ncursor='text'\n[cursor]\nshape='bar'").unwrap();
    assert_eq!(c.mouse.cursor, "text");
    assert_eq!(c.cursor.shape, "bar");
    assert_eq!(
        Config::parse("[mouse]\ncursor='bar'").unwrap_err(),
        "mouse.cursor"
    );
}
#[test]
fn legacy_paste_buttons_and_explicit_overrides() {
    for (settings, right, middle) in [
        ("paste_buttons=['middle']", "menu", "paste"),
        ("paste_buttons=['right']", "paste", "none"),
        ("paste_buttons=['right','middle']", "paste", "paste"),
        ("paste_buttons=['middle','right']", "paste", "paste"),
        (
            "paste_buttons=['middle']\nright_click='none'\nmiddle_click='menu'",
            "none",
            "menu",
        ),
        (
            "paste_buttons=['right']\nright_click='menu'",
            "menu",
            "none",
        ),
        (
            "paste_buttons=['right']\nmiddle_click='paste'",
            "paste",
            "paste",
        ),
    ] {
        let mouse = Config::parse(&format!("[mouse]\n{settings}"))
            .unwrap()
            .mouse;
        assert!(!mouse.keep_right_click && !mouse.keep_middle_click);
        assert_eq!(
            (mouse.right_click.as_str(), mouse.middle_click.as_str()),
            (right, middle),
            "{settings}"
        );
    }
}
#[test]
fn initial_window_size_defaults_to_80_by_24_unless_configured() {
    let size = |settings: &str| {
        let window = Config::parse(settings).unwrap().window;
        (window.initial_columns, window.initial_rows)
    };
    assert_eq!(size(""), (80, 24));
    assert_eq!(
        size("[window]\ninitial_columns=120\ninitial_rows=40"),
        (120, 40)
    );
}
#[test]
fn title_bar_is_visible_by_default() {
    assert!(!Config::parse("").unwrap().window.hide_title_bar);
    assert!(
        Config::parse("[window]\nhide_title_bar=true")
            .unwrap()
            .window
            .hide_title_bar
    );
    assert!(Config::parse("[window]\nhide_title_bar='yes'").is_err());
}
#[test]
fn inner_window_border_defaults_and_overrides() {
    let c = Config::parse("[window]\nhide_title_bar=true").unwrap();
    assert!(c.window.show_border);
    assert_eq!(c.ui.colors.window_border, None);
    assert_eq!(c.ui.colors.unfocused_window_border, None);
    for invalid in [
        "[window]\nshow_border=1",
        "[ui.colors]\nwindow_border=[0,0]",
        "[ui.colors]\nunfocused_window_border=[0,0,256]",
    ] {
        assert!(Config::parse(invalid).is_err());
    }
}
#[test]
fn font_size_defaults_to_twelve_points_unless_configured() {
    assert_eq!(Config::parse("").unwrap().font.size, 12.0);
    assert_eq!(Config::parse("[font]\nsize=14.0").unwrap().font.size, 14.0);
}
#[test]
fn letter_spacing_is_an_optional_bounded_integer() {
    assert_eq!(
        Config::parse("[font]\nsize=14")
            .unwrap()
            .font
            .letter_spacing,
        0
    );
    for n in [-4, -1, 0, 1, 8] {
        let c = Config::parse(&format!("[font]\nletter_spacing={n}")).unwrap();
        assert_eq!(c.font.letter_spacing, n);
    }
    for bad in ["-5", "9", "0.25", "'1'", "false"] {
        assert!(Config::parse(&format!("[font]\nletter_spacing={bad}")).is_err());
    }
}
#[test]
fn code_points_choose_fonts_by_range() {
    let c = Config::parse(
        r#"[font.codepoint_map]
        "U+4E00-U+9FFF" = " Han "
        "U+A000" = "Yi"
        "U+3d" = "Equals"
        "U+E000-U+10FFFF" = "Rest"
        "U+0-U+1F" = "Control""#,
    )
    .unwrap();
    let map = &c.font.codepoint_map;
    for (c, font) in [
        ('\0', Some("Control")),
        ('\u{1f}', Some("Control")),
        (' ', None),
        ('<', None),
        ('=', Some("Equals")),
        ('>', None),
        ('\u{4dff}', None),
        ('\u{4e00}', Some("Han")),
        ('\u{9fff}', Some("Han")),
        ('\u{a000}', Some("Yi")),
        ('\u{a001}', None),
        ('\u{d7ff}', None),
        ('\u{e000}', Some("Rest")),
        (char::MAX, Some("Rest")),
    ] {
        assert_eq!(map.font(c), font, "{c:?}");
    }
    assert!(map.has_ascii());
    let han = Config::parse("[font.codepoint_map]\n'U+4E00-U+9FFF'='Han'").unwrap();
    assert!(!han.font.codepoint_map.has_ascii());
    let none = Config::parse("").unwrap().font.codepoint_map;
    assert_eq!(none, CodepointMap::default());
    assert!(!none.has_ascii() && none.font('A').is_none());
}
#[test]
fn unclear_code_point_rules_are_rejected_by_name() {
    for bad in [
        "U+9FFF-U+4E00",
        "U+110000",
        "U+0-U+110000",
        "U+D800",
        "U+DFFF",
        "U+D7FF-U+E000",
        "U+",
        "U++41",
        "U+0000041",
        "4E00",
        "u+4E00",
        "U+4E00-9FFF",
        "U+4E00-",
        "U+4E00 - U+9FFF",
        "U+1-U+2-U+3",
        "",
    ] {
        let e = Config::parse(&format!("[font.codepoint_map]\n'{bad}'='A'")).unwrap_err();
        assert!(e.contains(&format!("font.codepoint_map \"{bad}\"")), "{e}");
    }
    for bad in ["'U+41'=''", "'U+41'=' '", "'U+41'=1", "'U+41'=['A']"] {
        assert!(Config::parse(&format!("[font.codepoint_map]\n{bad}")).is_err());
    }
    // Neither the order in the file nor an equal font makes an overlap clear.
    for (a, b) in [
        ("U+41-U+5A", "U+5A-U+60"),
        ("U+5A-U+60", "U+41-U+5A"),
        ("U+41-U+5A", "U+50"),
        ("U+41-U+5A", "U+41-U+42"),
        ("U+e9", "U+00E9"),
    ] {
        let toml = format!("[font.codepoint_map]\n'{a}'='A'\n'{b}'='A'");
        let e = Config::parse(&toml).unwrap_err();
        assert!(
            e.contains("font.codepoint_map U+") && e.contains(" / U+"),
            "{e}"
        );
    }
}
#[test]
fn validate() {
    let c = Config::parse("[tabs.new_button]\nvisible=false\n[keys.select_tab]\n19='F2'").unwrap();
    assert_eq!(c.tabs.new_button.position, "after_last");
    assert_eq!(c.bindings["alt+1"], "select_tab.1");
    assert_eq!(c.bindings["f2"], "select_tab.19");
    for bad in [
        "[mouse]\npaste_buttons=[]",
        "[mouse]\nright_click='copy'",
        "[mouse]\nmiddle_click='copy'",
        "[mouse]\nkeep_right_click='true'",
        "[mouse]\nkeep_middle_click=1",
        "[tabs]\nnumber_format='{n}{n}'",
        "[keys.select_tab]\n20='F5'",
        "[font]\nsize=false",
        "[keys]\nsearch='shift+CTRL+c'",
        "[scrollback]\nmax_mib_total=0",
        "[ui.colors]\nunknown=[0,0,0]",
        "[ui.colors]\nforeground=[255,255]",
        "[ui.colors]\nbackground=[0,0,-1]",
        "[ui.colors]\naccent=[256,0,0]",
        "[ui.colors]\naccent='blue'",
    ] {
        assert!(Config::parse(bad).is_err(), "{bad}");
    }
    for bad in [
        "[keys]\ncopy=['Ctrl+Shift+C', 'Ctrl+Shift+V']",
        "[keys]\ncopy=['Ctrl+Shift+C', 3]",
        "[keys]\ncopy='Ctrl+Shift+Space'",
        "[clipboard]\nctrl_copy_paste='sometimes'",
    ] {
        assert!(Config::parse(bad).is_err(), "{bad}");
    }
    let d = Config::parse("").unwrap();
    for (key, action) in [
        ("ctrl+insert", "copy"),
        ("shift+insert", "paste"),
        ("ctrl+pageup", "previous_tab"),
        ("ctrl+pagedown", "next_tab"),
        ("ctrl+shift+equal", "zoom_in"),
        ("ctrl+numpadadd", "zoom_in"),
        ("ctrl+numpadsubtract", "zoom_out"),
        ("ctrl+shift+comma", "settings"),
        ("shift+pageup", "scroll_page_up"),
        ("ctrl+shift+end", "scroll_to_bottom"),
    ] {
        assert_eq!(d.bindings[key], action, "{key}");
    }
    for gone in ["alt+shift+1", "alt+shift+9", "ctrl+shift+d"] {
        assert!(!d.bindings.contains_key(gone), "{gone}");
    }
    assert_eq!(d.shortcuts["copy"], ["ctrl+shift+c", "ctrl+insert"]);
    let own = Config::parse(
        "[keys]\ncopy_tab='Ctrl+Shift+D'\nsettings='Ctrl+,'\n[keys.select_tab]\n11='Alt+Shift+1'",
    )
    .unwrap();
    assert_eq!(own.bindings["ctrl+shift+d"], "copy_tab");
    assert_eq!(own.bindings["ctrl+comma"], "settings");
    assert_eq!(own.bindings["alt+shift+1"], "select_tab.11");
    assert_eq!(d.clipboard.ctrl_copy_paste, "off");
    assert!(!d.clipboard.ctrl_copy_paste());
    for (v, on) in [("on", true), ("off", false), ("platform", cfg!(windows))] {
        let c = Config::parse(&format!("[clipboard]\nctrl_copy_paste='{v}'")).unwrap();
        assert_eq!(c.clipboard.ctrl_copy_paste(), on);
    }
    let safe = Config::safe();
    assert!(safe.tabs.confirm_close && !safe.clipboard.osc52_write);
    assert_eq!(safe.ui.colors, UiColors::default());
    let ui = Config::parse("[ui]\nlanguage='en'\n[ui.colors]\nbar=[1,2,3]\nmark=[4,5,6]").unwrap();
    assert_eq!(ui.ui.language, "en");
    assert_eq!(
        (ui.ui.colors.bar, ui.ui.colors.mark),
        (Some([1, 2, 3]), Some([4, 5, 6]))
    );
    assert_eq!(ui.ui.colors.accent, None);
}

#[test]
fn interface_and_terminal_have_independent_scheme_defaults() {
    let c = Config::parse("").unwrap();
    assert_eq!(c.ui.theme, "aconsole-light");
    assert_eq!(c.terminal.theme, "aconsole-dark");
    assert_eq!(c.colors, scheme::get("aconsole-dark").unwrap().colors);
    for s in scheme::SCHEMES {
        let ui = Config::parse(&format!("[ui]\ntheme='{}'", s.id)).unwrap();
        assert_eq!(ui.colors, c.colors);
        let terminal = Config::parse(&format!("[terminal]\ntheme='{}'", s.id)).unwrap();
        assert_eq!(terminal.ui.theme, c.ui.theme);
        assert_eq!(terminal.colors, s.colors);
        let follow = Config::parse(&format!(
            "[ui]\ntheme='{}'\n[ui.colors]\nforeground=[1,2,3]\nbackground=[4,5,6]\n[terminal]\ntheme='follow-ui'",
            s.id
        ))
        .unwrap();
        assert_eq!(follow.colors, s.colors);
    }
    for (section, id) in [
        ("ui", "nope"),
        ("ui", "follow-ui"),
        ("terminal", "nope"),
        ("terminal", "system"),
    ] {
        let err = Config::parse(&format!("[{section}]\ntheme='{id}'")).unwrap_err();
        assert!(err.contains(&format!("{section}.theme")));
    }
}
#[test]
fn later_default_keys_give_way_to_existing_bindings() {
    let c = Config::parse("").unwrap();
    assert_eq!(c.bindings["ctrl+shift+l"], "tab_list");
    for (keys, action) in [
        ("copy_tab='shift+CTRL+l'", "copy_tab"),
        ("search=['F3','Ctrl+Shift+L']", "search"),
        ("[keys.select_tab]\n11='Ctrl+Shift+L'", "select_tab.11"),
    ] {
        let c = Config::parse(&format!("[keys]\n{keys}")).unwrap();
        assert_eq!(c.bindings["ctrl+shift+l"], action);
        assert!(!c.shortcuts.contains_key("tab_list"));
    }
    // A key the user chose for the new action is checked like any other.
    assert!(Config::parse("[keys]\ntab_list='F3'\nsearch='F3'").is_err());
    assert!(Config::parse("[keys]\ntab_list='Ctrl+Shift+L'\nsearch='Ctrl+Shift+L'").is_err());
    let c = Config::parse("[keys]\ntab_list='F3'\nsearch='Ctrl+Shift+L'").unwrap();
    assert_eq!(c.bindings["f3"], "tab_list");
}
#[test]
fn keymap() {
    let root = std::env::temp_dir().join(format!("aconsole-{}", std::process::id()));
    fs::create_dir_all(&root).unwrap();
    fs::write(root.join("keys.toml"), "[keys]\ncopy='F5'\npaste='F6'").unwrap();
    let c = Config::parse_at(
        "[general]\nkeymap_file='keys.toml'\n[keys]\ncopy=''\nenable_tab_numbers=false",
        &root.join("main.toml"),
        false,
    )
    .unwrap();
    assert_eq!(c.bindings["f6"], "paste");
    assert!(!c.bindings.contains_key("alt+1"));
    assert!(!c.bindings.contains_key("f5"));
    fs::write(root.join("keys.toml"), "keys = false").unwrap();
    assert!(
        Config::parse_at(
            "[general]\nkeymap_file='keys.toml'\n[keys]\ncopy='F2'",
            &root.join("main.toml"),
            false,
        )
        .is_err()
    );
    fs::remove_file(root.join("keys.toml")).unwrap();
}
