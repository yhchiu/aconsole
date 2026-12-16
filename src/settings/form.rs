use super::*;
use aconsole::draft::{Draft, SaveError};
use egui::{RichText, Ui};
use std::path::Path;
use toml::Value;

type Field = (&'static str, &'static str, &'static str);
const PAGES: &[(&str, &str, &[Field])] = &[
    (
        "General",
        "一般",
        &[
            ("ui.language", "Language", "介面語言"),
            ("ui.show_menu_bar", "Always show menu bar", "常駐選單列"),
            (
                "window.remember",
                "Remember window size and position",
                "記住視窗大小與位置",
            ),
            ("window.initial_columns", "Initial columns", "啟動欄數"),
            ("window.initial_rows", "Initial rows", "啟動列數"),
        ],
    ),
    (
        "Profiles",
        "啟動設定",
        &[("general.default_profile", "Default profile", "預設 Profile")],
    ),
    (
        "Shortcuts",
        "快捷鍵",
        &[
            ("general.keymap_file", "Keymap file", "鍵位檔路徑"),
            (
                "keys.enable_tab_numbers",
                "Numbered tab shortcuts",
                "依序號切換分頁",
            ),
        ],
    ),
    (
        "Tabs",
        "分頁",
        &[
            ("tabs.position", "Tab bar", "分頁列位置"),
            ("tabs.show_numbers", "Show tab numbers", "顯示分頁編號"),
            ("tabs.number_format", "Number format", "編號格式"),
            ("tabs.confirm_close", "Confirm closing tabs", "關閉前確認"),
            (
                "tabs.new_tab_directory",
                "Starting directory",
                "新分頁目錄政策",
            ),
            (
                "tabs.new_button.visible",
                "Show new tab button",
                "顯示新增按鈕",
            ),
            (
                "tabs.new_button.position",
                "New tab button placement",
                "新增按鈕位置",
            ),
            (
                "tabs.close_button.visible",
                "Show close button",
                "顯示關閉按鈕",
            ),
            (
                "tabs.close_button.position",
                "Close button placement",
                "關閉按鈕位置",
            ),
        ],
    ),
    (
        "Font & cursor",
        "字型與游標",
        &[
            ("font.family", "Font family", "字型名稱"),
            ("font.size", "Size in points", "字級（點）"),
            ("font.line_height", "Line height", "行高倍數"),
            ("font.ligatures", "Ligatures", "連字"),
            ("font.fallback", "Fallback fonts in order", "遞補字型順序"),
            ("cursor.shape", "Cursor shape", "游標形狀"),
            ("cursor.blink", "Blink cursor", "游標閃爍"),
        ],
    ),
    (
        "Colors",
        "色彩",
        &[
            ("ui.theme", "Color scheme", "配色方案"),
            ("colors.foreground", "Text", "文字"),
            ("colors.background", "Background", "背景"),
            ("colors.selection", "Selection", "選取範圍"),
            ("colors.ansi", "ANSI palette", "ANSI 色盤"),
        ],
    ),
    (
        "Mouse & scroll",
        "滑鼠與捲動",
        &[
            ("mouse.right_click", "Right click", "右鍵"),
            ("mouse.middle_click", "Middle click", "中鍵"),
            ("mouse.word_delimiters", "Word delimiters", "單字分隔符號"),
            (
                "scrolling.wheel_lines",
                "Rows per wheel step",
                "滾輪捲動列數",
            ),
            (
                "scrolling.scroll_to_bottom_on_input",
                "Follow input",
                "輸入時捲到底部",
            ),
            (
                "scrolling.scroll_to_bottom_on_output",
                "Follow output",
                "輸出時捲到底部",
            ),
            ("scrolling.show_scrollbar", "Scrollbar", "捲軸"),
        ],
    ),
    (
        "Clipboard",
        "剪貼簿",
        &[
            (
                "clipboard.default_copy_format",
                "Default copy format",
                "預設複製格式",
            ),
            (
                "clipboard.copy_on_select",
                "Copy on selection",
                "選取後自動複製",
            ),
            (
                "clipboard.osc52_write",
                "Allow OSC 52 writes",
                "允許 OSC 52 寫入",
            ),
            (
                "clipboard.osc52_background",
                "Allow background writes",
                "允許背景分頁寫入",
            ),
            (
                "clipboard.confirm_multiline_paste",
                "Confirm multiline paste",
                "多行貼上前確認",
            ),
            (
                "clipboard.confirm_large_paste",
                "Confirm large paste",
                "大量貼上前確認",
            ),
            (
                "clipboard.large_paste_threshold",
                "Large paste threshold (bytes)",
                "大量貼上門檻（位元組）",
            ),
        ],
    ),
    (
        "Resources",
        "資源",
        &[
            (
                "scrollback.max_lines_per_tab",
                "History rows per tab",
                "單頁回捲列數上限",
            ),
            (
                "scrollback.max_mib_per_tab",
                "History per tab (MiB)",
                "單頁回捲容量（MiB）",
            ),
            (
                "scrollback.max_mib_total",
                "Total history (MiB)",
                "總回捲容量（MiB）",
            ),
        ],
    ),
];

#[derive(Default)]
pub enum Action {
    #[default]
    None,
    Cancel,
    Save,
    Reload,
}

pub struct Form {
    draft: Option<Draft>,
    page: usize,
    validation: Option<String>,
    pub(super) error: Option<String>,
    new_profile: String,
    new_variable: String,
    modified: bool,
    pub external: bool,
}

impl Form {
    pub fn new(path: &Path) -> Self {
        let result = Draft::open(path);
        let validation = match &result {
            Ok(d) => d.validate().err(),
            Err(e) => Some(e.clone()),
        };
        Self {
            draft: result.ok(),
            page: 0,
            validation,
            error: None,
            new_profile: String::new(),
            new_variable: String::new(),
            modified: false,
            external: false,
        }
    }
    pub fn reload(&mut self, path: &Path, l: Lang) {
        let mut fresh = Self::new(path);
        if self.modified
            && let Some(e) = &fresh.validation
        {
            self.error = Some(format!(
                "{} — {}",
                l.tr("Reload failed, draft retained", "重新載入失敗，已保留草稿"),
                e.lines().next().unwrap_or_default()
            ));
            return;
        }
        fresh.page = self.page;
        *self = fresh;
    }
    fn draft(&self) -> &Draft {
        self.draft.as_ref().expect("editable document")
    }
    fn edit(&mut self, path: &[&str], value: Option<Value>) {
        let Some(d) = &mut self.draft else { return };
        match d.edit(path, value) {
            Ok(()) => {
                self.validation = d.validate().err();
                self.error = None;
                self.modified = true;
            }
            Err(e) => self.error = Some(e),
        }
    }
    pub fn save(&mut self, l: Lang) -> Option<Config> {
        match self.draft.as_mut()?.save() {
            Ok(c) => Some(c),
            Err(SaveError::Changed) => {
                self.external = true;
                self.error = Some(
                    l.tr(
                        "File changed on disk. Reload before saving.",
                        "檔案已被修改，請重新載入後再儲存。",
                    )
                    .into(),
                );
                None
            }
            Err(SaveError::Invalid(e)) => {
                self.validation = Some(e);
                None
            }
            Err(SaveError::Io(e)) => {
                self.error = Some(format!("{} — {e}", l.tr("Save failed", "無法儲存")));
                None
            }
        }
    }
    pub fn show(&mut self, ctx: &egui::Context, c: &Config, path: &Path, l: Lang) -> Action {
        let mut action = Action::None;
        egui::TopBottomPanel::top("top").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.heading(l.tr("Settings", "設定"));
                if self.modified {
                    ui.label(
                        RichText::new(l.tr("Unsaved", "尚未儲存"))
                            .color(ui.visuals().hyperlink_color),
                    );
                }
                ui.add(egui::Label::new(path.display().to_string()).truncate());
            });
        });
        egui::TopBottomPanel::bottom("bottom").show(ctx, |ui| {
            ui.add_space(5.);
            if let Some(e) = &self.error {
                ui.colored_label(ui.visuals().error_fg_color, e);
            } else if let Some(e) = &self.validation {
                let detail = if e.contains("TOML parse error") {
                    e.lines().next().unwrap_or(e)
                } else {
                    e
                };
                ui.colored_label(
                    ui.visuals().error_fg_color,
                    format!(
                        "{} — {}",
                        l.tr("Check settings", "請檢查設定"),
                        detail.chars().take(240).collect::<String>()
                    ),
                );
            } else if self.external {
                ui.colored_label(
                    ui.visuals().warn_fg_color,
                    l.tr(
                        "Files changed on disk. Reload to see the latest values.",
                        "設定檔已異動，重新載入可查看最新內容。",
                    ),
                );
            }
            ui.horizontal_wrapped(|ui| {
                let ok = self.validation.is_none() && self.modified;
                if ui
                    .add_enabled(
                        ok,
                        egui::Button::new(l.tr("Save   Ctrl+S", "儲存   Ctrl+S"))
                            .fill(ui.visuals().selection.bg_fill),
                    )
                    .clicked()
                    || ok && ctx.input_mut(|i| i.consume_key(egui::Modifiers::CTRL, egui::Key::S))
                {
                    action = Action::Save;
                }
                if ui.button(l.tr("Cancel   Esc", "取消   Esc")).clicked()
                    || ctx.input(|i| i.key_pressed(egui::Key::Escape))
                {
                    action = Action::Cancel;
                }
                if ui
                    .button(l.tr("Reload from disk", "重新載入"))
                    .on_hover_text(l.tr(
                        "Discard changes and read the file again",
                        "捨棄草稿並重讀設定檔",
                    ))
                    .clicked()
                {
                    action = Action::Reload;
                }
            });
            ui.add_space(5.);
        });
        egui::SidePanel::left("pages")
            .resizable(false)
            .exact_width((ctx.content_rect().width() * 0.2).clamp(88., 168.))
            .show(ctx, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    ui.add_space(8.);
                    for (i, (en, zh, _)) in PAGES.iter().enumerate() {
                        ui.add_space(3.);
                        if ui
                            .add_sized(
                                [ui.available_width(), 28.],
                                egui::Button::selectable(self.page == i, l.tr(en, zh)),
                            )
                            .clicked()
                        {
                            self.page = i;
                        }
                    }
                });
            });
        egui::CentralPanel::default().show(ctx, |ui| {
            let (en, zh, fields) = PAGES[self.page];
            ui.heading(RichText::new(l.tr(en, zh)).strong());
            ui.add_space(6.);
            if self.draft.is_none() {
                ui.label(l.tr(
                    "Fix the file in a text editor, then reload.",
                    "請先以文字編輯器修正檔案，再重新載入。",
                ));
                return;
            }
            egui::ScrollArea::vertical()
                .id_salt(self.page)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 7.;
                    if en == "Colors" {
                        self.custom_terminal_note(ui, l);
                    }
                    for (key, en, zh) in fields {
                        let path = key.split('.').collect::<Vec<_>>();
                        self.row(ui, &path, l.tr(en, zh), l);
                    }
                    match self.page {
                        1 => self.profiles(ui, l),
                        2 => self.keys(ui, c, l),
                        _ => (),
                    }
                });
        });
        action
    }
    /// A warning when [colors] replaces part of the chosen scheme, with a way back.
    fn custom_terminal_note(&mut self, ui: &mut Ui, l: Lang) {
        let custom = ["foreground", "background", "selection", "ansi"]
            .iter()
            .any(|k| self.draft().overridden(&["colors", k]));
        if !custom {
            return;
        }
        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new(l.tr(
                    "Custom terminal colors replace part of this scheme.",
                    "終端機有自訂色彩，會取代這個方案的部分顏色。",
                ))
                .color(ui.visuals().warn_fg_color),
            );
            if ui
                .small_button(l.tr("Use scheme colors", "改用方案色彩"))
                .clicked()
            {
                self.edit(&["colors"], None);
            }
        });
    }
    fn row(&mut self, ui: &mut Ui, path: &[&str], title: &str, l: Lang) {
        ui.push_id(path, |ui| {
            let name = path.join(".");
            ui.horizontal_wrapped(|ui| {
                ui.strong(title).on_hover_text(&name);
                if self.draft().overridden(path) && ui.small_button(l.tr("Reset", "重設")).clicked()
                {
                    self.edit(path, None);
                }
            });
            let mut value = self
                .draft()
                .get(path)
                .cloned()
                .unwrap_or_else(|| match path.last() {
                    Some(&"args") => Value::Array(vec![]),
                    _ => "".into(),
                });
            let options = config::choices(&name);
            let changed = if !options.is_empty() {
                let mut current = value.as_str().unwrap_or("").to_owned();
                let mut selected = false;
                egui::ComboBox::from_id_salt("choice")
                    .selected_text(option_label(&current, l))
                    .show_ui(ui, |ui| {
                        for &v in options {
                            selected |= ui
                                .selectable_value(&mut current, v.into(), option_label(v, l))
                                .changed();
                        }
                    });
                value = current.into();
                selected
            } else {
                match &mut value {
                    Value::Boolean(b) => ui
                        .checkbox(
                            b,
                            if *b {
                                l.tr("On", "開啟")
                            } else {
                                l.tr("Off", "關閉")
                            },
                        )
                        .changed(),
                    Value::Integer(n)
                        if matches!(name.as_str(), "font.size" | "font.line_height") =>
                    {
                        let mut f = *n as f64;
                        let edited = ui.add(egui::DragValue::new(&mut f).speed(0.05)).changed();
                        value = f.into();
                        edited
                    }
                    Value::Integer(n) => ui.add(egui::DragValue::new(n)).changed(),
                    Value::Float(n) => ui.add(egui::DragValue::new(n).speed(0.05)).changed(),
                    Value::String(s) => ui
                        .add(egui::TextEdit::singleline(s).desired_width(380.))
                        .changed(),
                    Value::Array(a) if name == "colors.ansi" => {
                        let mut change = false;
                        ui.horizontal_wrapped(|ui| {
                            for (i, color) in a.iter_mut().take(16).enumerate() {
                                ui.push_id(i, |ui| {
                                    ui.label(i.to_string());
                                    change |= color_array(ui, color);
                                });
                            }
                        });
                        change
                    }
                    Value::Array(_) if name.starts_with("colors.") => color_array(ui, &mut value),
                    Value::Array(a) => strings(ui, a, l),
                    _ => false,
                }
            };
            if changed {
                self.edit(path, Some(value));
            }
            ui.separator();
        });
    }
    fn names(&self, path: &[&str]) -> Vec<String> {
        self.draft()
            .get(path)
            .and_then(Value::as_table)
            .map(|t| t.keys().cloned().collect())
            .unwrap_or_default()
    }
    fn keys(&mut self, ui: &mut Ui, c: &Config, l: Lang) {
        ui.label(l.tr(
            "Leave a shortcut blank to unbind it. Reset inherits from the keymap or defaults.",
            "留空即可解除綁定，重設會繼承鍵位檔或預設值。",
        ));
        for (key, value) in config::defaults()["keys"].as_table().unwrap() {
            if value.is_str() {
                self.row(ui, &["keys", key], &c.label(key, l), l);
            }
        }
        for n in 1..=19 {
            self.row(
                ui,
                &["keys", "select_tab", &n.to_string()],
                &format!("{} {n}", l.tr("Go to tab", "切換至分頁")),
                l,
            );
        }
        let mut ids = self.names(&["profiles"]);
        ids.extend(self.names(&["keys", "new_tab_profile"]));
        ids.sort();
        ids.dedup();
        for id in ids {
            self.row(
                ui,
                &["keys", "new_tab_profile", &id],
                &format!("{} {id}", l.tr("New tab", "新增分頁")),
                l,
            );
        }
    }
    fn profiles(&mut self, ui: &mut Ui, l: Lang) {
        ui.label(l.tr(
            "Launch changes apply to new tabs only.",
            "啟動設定只影響新分頁。",
        ));
        ui.horizontal_wrapped(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut self.new_profile)
                    .hint_text(l.tr("Profile ID", "Profile 識別碼"))
                    .desired_width(160.),
            );
            let id = self.new_profile.trim().to_owned();
            if ui
                .add_enabled(
                    !id.is_empty() && self.draft().get(&["profiles", &id]).is_none(),
                    egui::Button::new(l.tr("Add profile", "新增 Profile")),
                )
                .clicked()
            {
                self.edit(
                    &["profiles", &id, "program"],
                    Some(aconsole::session::shell().into()),
                );
                self.new_profile.clear();
            }
        });
        if self.draft().get(&["shell"]).is_none() {
            if ui
                .button(l.tr("Configure fallback shell", "設定備用 Shell"))
                .clicked()
            {
                self.edit(
                    &["shell", "program"],
                    Some(aconsole::session::shell().into()),
                );
            }
        } else {
            self.profile(ui, l, &["shell"], l.tr("Fallback shell", "備用 Shell"));
        }
        for id in self.names(&["profiles"]) {
            self.profile(ui, l, &["profiles", &id], &id);
        }
    }
    fn profile(&mut self, ui: &mut Ui, l: Lang, base: &[&str], title: &str) {
        egui::CollapsingHeader::new(title)
            .id_salt(base)
            .show(ui, |ui| {
                for (field, en, zh) in [
                    ("name", "Display name", "顯示名稱"),
                    ("program", "Program", "執行檔"),
                    ("args", "Arguments in order", "啟動參數順序"),
                    ("working_directory", "Working directory", "工作目錄"),
                ] {
                    let mut path = base.to_vec();
                    path.push(field);
                    self.row(ui, &path, l.tr(en, zh), l);
                }
                let mut env = base.to_vec();
                env.push("env");
                ui.strong(l.tr("Environment variables", "環境變數"));
                for name in self.names(&env) {
                    let mut path = env.clone();
                    path.push(&name);
                    self.row(ui, &path, &name, l);
                }
                ui.horizontal_wrapped(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut self.new_variable)
                            .hint_text(l.tr("Variable name", "變數名稱"))
                            .desired_width(160.),
                    );
                    let name = self.new_variable.trim().to_string();
                    let mut env = env.clone();
                    env.push(&name);
                    if ui
                        .add_enabled(
                            !name.is_empty() && self.draft().get(&env).is_none(),
                            egui::Button::new(l.tr("Add variable", "新增變數")),
                        )
                        .clicked()
                    {
                        self.edit(&env, Some("".into()));
                        self.new_variable.clear();
                    }
                });
                if ui
                    .button(l.tr("Remove this configuration", "移除此設定"))
                    .clicked()
                {
                    if let ["profiles", id] = base {
                        self.edit(&["keys", "new_tab_profile", id], None);
                        if self
                            .draft()
                            .get(&["general", "default_profile"])
                            .and_then(Value::as_str)
                            == Some(*id)
                        {
                            self.edit(&["general", "default_profile"], None);
                        }
                    }
                    self.edit(base, None);
                }
            });
    }
}

fn option_label(v: &str, l: Lang) -> String {
    if let Some(s) = aconsole::scheme::get(v) {
        let tone = if s.dark() {
            l.tr("Dark", "深色")
        } else {
            l.tr("Light", "淺色")
        };
        return format!("{} · {tone}", l.tr(s.en, s.zh));
    }
    match v {
        "zh-TW" => "繁體中文",
        "en" => "English",
        "auto" => l.tr("Automatic", "自動"),
        "always" => l.tr("Always", "一律顯示"),
        "never" => l.tr("Never", "永不顯示"),
        "block" => l.tr("Block", "方塊"),
        "bar" => l.tr("Bar", "直線"),
        "underline" => l.tr("Underline", "底線"),
        "top" => l.tr("Top", "上方"),
        "bottom" => l.tr("Bottom", "下方"),
        "left" => l.tr("Left", "左側"),
        "right" => l.tr("Right", "右側"),
        "start" => l.tr("Start", "開頭"),
        "end" => l.tr("End", "末端"),
        "after_last" => l.tr("After last tab", "最後一頁後方"),
        "inherit" => l.tr("Current directory", "目前目錄"),
        "home" => l.tr("Home directory", "家目錄"),
        "profile" => l.tr("Profile directory", "Profile 目錄"),
        "paste" => l.tr("Paste", "貼上"),
        "menu" => l.tr("Menu", "選單"),
        "none" => l.tr("No action", "無動作"),
        "plain" => l.tr("Plain text", "純文字"),
        "ansi" => "ANSI",
        "html" => "HTML",
        _ => v,
    }
    .into()
}
fn color_array(ui: &mut Ui, v: &mut Value) -> bool {
    let Ok(mut rgb) = v.clone().try_into::<[u8; 3]>() else {
        return false;
    };
    if ui.color_edit_button_srgb(&mut rgb).changed() {
        *v = Value::Array(rgb.into_iter().map(Value::from).collect());
        true
    } else {
        false
    }
}
fn strings(ui: &mut Ui, values: &mut Vec<Value>, l: Lang) -> bool {
    let mut remove = None;
    let mut changed = false;
    for (i, v) in values.iter_mut().enumerate() {
        if let Value::String(s) = v {
            ui.horizontal_wrapped(|ui| {
                ui.label((i + 1).to_string());
                changed |= ui
                    .add(egui::TextEdit::singleline(s).desired_width(260.))
                    .changed();
                if ui.button(l.tr("Remove", "移除")).clicked() {
                    remove = Some(i)
                }
            });
        }
    }
    if let Some(i) = remove {
        values.remove(i);
        changed = true;
    }
    if ui.button(l.tr("Add item", "新增項目")).clicked() {
        values.push("".into());
        changed = true;
    }
    changed
}

#[cfg(all(test, target_os = "linux"))]
impl Form {
    pub fn modify_for_test(&mut self) {
        self.edit(&["ui", "language"], Some("zh-TW".into()));
    }
    pub fn assert_draft(&self) {
        assert!(self.modified);
        assert_eq!(self.draft().validate().unwrap().ui.language, "zh-TW");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_default_has_a_bilingual_control() {
        fn visit(name: &str, v: &Value) {
            if let Some(t) = v.as_table() {
                for (k, v) in t {
                    visit(&format!("{name}.{k}"), v)
                }
            } else if let Some(k) = name.strip_prefix("keys.")
                && v.is_str()
            {
                let c = Config::safe();
                for l in [Lang(false), Lang(true)] {
                    assert!(!c.label(k, l).is_empty(), "{k}");
                }
            } else {
                assert!(
                    PAGES
                        .iter()
                        .flat_map(|p| p.2)
                        .any(|(id, en, zh)| *id == name && !en.is_empty() && !zh.is_empty()),
                    "{name}"
                );
            }
        }
        for (key, v) in config::defaults().as_table().unwrap() {
            visit(key, v);
        }
    }

    #[test]
    fn forms_render_in_both_languages_without_touching_disk() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.toml");
        let ctx = egui::Context::default();
        let c = Config::safe();
        let mut form = Form::new(&path);
        form.edit(&["profiles", "dev", "program"], Some("sh".into()));
        form.edit(&["keys", "copy"], Some("Ctrl+Shift+F".into()));
        assert!(form.validation.as_ref().unwrap().contains("search"));
        for l in [Lang(false), Lang(true)] {
            for i in 0..PAGES.len() {
                form.page = i;
                let out = ctx.run(Default::default(), |ctx| {
                    assert!(matches!(form.show(ctx, &c, &path, l), Action::None));
                });
                assert!(!out.shapes.is_empty());
            }
        }
        assert!(!path.exists());
    }

    #[test]
    fn form_tracks_validation_and_stale_revisions() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.toml");
        let mut form = Form::new(&path);
        form.edit(&["scrollback", "max_mib_total"], Some(0.into()));
        assert!(form.validation.is_some());
        assert!(form.save(Lang(true)).is_none());
        assert!(!path.exists());
        form.edit(&["scrollback", "max_mib_total"], None);
        form.edit(&["ui", "language"], Some("zh-TW".into()));
        assert!(form.validation.is_none());
        assert_eq!(form.save(Lang(false)).unwrap().ui.language, "zh-TW");
        std::fs::write(&path, "[ui]\nlanguage='en'").unwrap();
        form.edit(&["ui", "language"], Some("auto".into()));
        assert!(form.save(Lang(false)).is_none());
        assert!(form.external);
        form.reload(&path, Lang(false));
        assert_eq!(form.draft().validate().unwrap().ui.language, "en");
        assert!(!form.modified && !form.external);
        form.edit(&["ui", "language"], Some("zh-TW".into()));
        std::fs::write(&path, "[ui").unwrap();
        form.reload(&path, Lang(true));
        assert!(form.modified && form.error.is_some());
        assert_eq!(form.draft().validate().unwrap().ui.language, "zh-TW");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "[ui");
    }
}
