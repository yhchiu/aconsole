use crate::{config::Config, lang::Lang};
pub type Id = u64;
#[derive(Clone, Debug, PartialEq)]
pub struct Action {
    pub target: Id,
    pub key: String,
}
impl Action {
    pub fn new(target: Id, key: &str) -> Self {
        Self {
            target,
            key: key.into(),
        }
    }
    pub fn enabled(&self, id: Id, count: usize, selection: bool, history: bool) -> bool {
        self.target == id
            && match self.key.as_str() {
                "close_other_tabs" => count > 1,
                "copy" | "copy_plain" | "copy_ansi" | "copy_html" | "formats" | "save_snippet" => {
                    selection
                }
                "clear_scrollback" => history,
                _ => true,
            }
    }
}
impl Config {
    pub fn shortcut(&self, key: &str, pass: bool) -> String {
        self.shortcuts
            .get(key)
            .and_then(|keys| keys.first())
            .map(|k| {
                if pass && key != "toggle_passthrough" {
                    format!("({k})")
                } else {
                    k.clone()
                }
            })
            .unwrap_or_default()
    }
    /// A shortcut for display, such as "Ctrl+Shift+T" or "(Ctrl+=)".
    pub fn shortcut_label(&self, key: &str, pass: bool) -> String {
        let raw = self.shortcut(key, pass);
        let (open, inner, close) = match raw.strip_prefix('(').and_then(|s| s.strip_suffix(')')) {
            Some(s) => ("(", s.to_string(), ")"),
            None => ("", raw.clone(), ""),
        };
        if inner.is_empty() {
            return String::new();
        }
        let parts: Vec<String> = inner
            .split('+')
            .map(|p| match p {
                "equal" => "=".into(),
                "minus" => "-".into(),
                "comma" => ",".into(),
                "numpadadd" => "Num+".into(),
                "numpadsubtract" => "Num-".into(),
                "pageup" => "PageUp".into(),
                "pagedown" => "PageDown".into(),
                p => {
                    let mut c = p.chars();
                    c.next()
                        .map(|f| f.to_uppercase().chain(c).collect())
                        .unwrap_or_default()
                }
            })
            .collect();
        format!("{open}{}{close}", parts.join("+"))
    }
    pub fn label(&self, k: &str, l: Lang) -> String {
        if let Some(n) = k.strip_prefix("select_tab.") {
            return n.into();
        }
        if let Some(n) = k.strip_prefix("new_tab_profile.") {
            return self
                .profiles
                .get(n)
                .and_then(|p| p.name.clone())
                .unwrap_or_else(|| n.into());
        }
        let (en, zh) = match k {
            "show_menu" => ("Menu", "選單"),
            "settings" => ("Preferences", "偏好設定"),
            "show_config_path" => ("Configuration path", "設定檔路徑"),
            "about" => ("About", "關於"),
            "diagnostics" => ("Resource usage", "資源診斷"),
            "fullscreen" => ("Fullscreen", "全螢幕"),
            "toggle_passthrough" => ("Pass shortcuts through", "切換快捷鍵直通"),
            "zoom_in" => ("Zoom in", "放大"),
            "zoom_out" => ("Zoom out", "縮小"),
            "zoom_reset" => ("Reset zoom", "重設字級"),
            "new_tab" => ("New tab", "新增分頁"),
            "close_tab" => ("Close tab", "關閉分頁"),
            "close_other_tabs" => ("Close other tabs", "關閉其他分頁"),
            "rename_tab" => ("Rename tab", "重新命名"),
            "set_tab_color" => ("Tab color", "分頁色彩"),
            "previous_tab" => ("Previous tab", "上一頁"),
            "next_tab" => ("Next tab", "下一頁"),
            "sync_input" => ("Copy input to", "複製輸入到"),
            "sync_off" => ("None", "無"),
            "sync_all" => ("All tabs in this window", "目前視窗所有分頁"),
            "sync_selected" => ("Selected tabs…", "選取的分頁…"),
            "snippets" => ("Code Snippets…", "程式碼片段…"),
            "save_snippet" => ("Save selection as snippet…", "將選取文字存為片段…"),
            "tab_list" => ("Tab list", "分頁清單"),
            "copy" => ("Copy", "複製"),
            "copy_plain" => ("Plain text", "純文字"),
            "copy_ansi" => ("ANSI text", "ANSI 文字"),
            "copy_html" => ("HTML", "HTML"),
            "copy_screen" => ("Copy screen", "複製目前畫面"),
            "copy_tab" => ("Copy tab with history", "複製分頁含歷史文字"),
            "paste" => ("Paste", "貼上"),
            "select_all" => ("Select all", "全選"),
            "search" => ("Find", "搜尋"),
            "clear_scrollback" => ("Clear history", "清除回捲紀錄"),
            "scroll_page_up" => ("Scroll up a page", "向上捲一頁"),
            "scroll_page_down" => ("Scroll down a page", "向下捲一頁"),
            "scroll_to_top" => ("Scroll to top", "捲到最上面"),
            "scroll_to_bottom" => ("Scroll to bottom", "捲到最下面"),
            "profiles" => ("New from profile", "依 Profile 新增"),
            "formats" => ("Copy as", "指定格式複製"),
            "menu_edit" => ("Edit", "編輯"),
            "menu_tabs" => ("Tabs", "分頁"),
            "zoom" => ("Zoom", "縮放"),
            _ => ("", ""),
        };
        l.tr(en, zh).into()
    }
}
#[test]
fn dispatch() {
    let c = Config::parse("").unwrap();
    assert_eq!(c.label("about", Lang(false)), "About");
    assert_eq!(c.label("about", Lang(true)), "關於");
    for key in c.bindings.values() {
        for l in [Lang(true), Lang(false)] {
            assert!(!c.label(key, l).is_empty())
        }
    }
    let copy = Action::new(3, "copy");
    assert!(!copy.enabled(4, 1, true, true));
    assert!(!copy.enabled(3, 1, false, true));
    assert_eq!(c.shortcut("select_tab.10", true), "(alt+0)");
    assert_eq!(c.shortcut("select_tab.19", true), "");
    assert_eq!(c.shortcut_label("zoom_in", false), "Ctrl+=");
    // The first key of a list is the one menus show.
    assert_eq!(c.shortcut_label("copy", false), "Ctrl+Shift+C");
    assert_eq!(c.shortcut_label("paste", false), "Ctrl+Shift+V");
    assert_eq!(c.shortcut_label("settings", false), "Ctrl+Shift+,");
    assert_eq!(c.shortcut_label("scroll_to_top", false), "Ctrl+Shift+Home");
}
