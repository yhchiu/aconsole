use super::*;
use aconsole::draft::{Draft, SaveError};
use aconsole::scheme;
use egui::{RichText, Ui};
use std::path::Path;
use toml::Value;

type Field = (&'static str, &'static str, &'static str);
const ABOUT: &str = "About";
const APPEARANCE: &str = "Appearance";
/// The two schemes share a preview. Each set of overrides has its own tab.
const APPEARANCE_TABS: [(&str, &str); 3] = [
    ("Color schemes", "配色方案"),
    ("Terminal", "終端機"),
    ("Interface", "介面"),
];
/// Headings within a page, shown above the field they name.
const SECTIONS: &[Field] = &[
    ("ui.language", "Interface", "介面"),
    ("window.hide_title_bar", "Window", "視窗"),
    ("tabs.close_on_exit", "Sessions", "工作階段"),
    ("tabs.position", "Tab bar", "分頁列"),
    ("tabs.show_numbers", "Titles", "標題"),
    ("tabs.confirm_close", "Opening and closing", "開啟與關閉"),
    ("tabs.new_button.visible", "Buttons", "按鈕"),
    ("font.cjk_locale", "Font", "字型"),
    ("cursor.shape", "Cursor", "游標"),
    ("mouse.cursor", "Pointer and buttons", "指標與按鍵"),
    ("scrolling.wheel_lines", "Scrolling", "捲動"),
    ("clipboard.default_copy_format", "Copying", "複製"),
    (
        "clipboard.osc52_write",
        "Writes from programs",
        "程式寫入剪貼簿",
    ),
    ("clipboard.confirm_multiline_paste", "Pasting", "貼上"),
];
/// What a title alone does not tell, shown below it.
const HELP: &[Field] = &[
    (
        "window.hide_title_bar",
        "Moves the window buttons into the tab bar",
        "視窗按鈕改放在分頁列",
    ),
    (
        "window.show_border",
        "Hidden when maximized or fullscreen",
        "最大化或全螢幕時隱藏",
    ),
    (
        "general.keymap_file",
        "A shared TOML file, relative to this config file",
        "共用的 TOML 檔，路徑相對於這份設定檔",
    ),
    (
        "tabs.min_width",
        "For tabs at the top or bottom. Below 8 cells the close button is hidden.",
        "用於上方和下方的分頁列，不足 8 字格時隱藏關閉按鈕",
    ),
    (
        "tabs.number_format",
        "{n} is the number, {n:02} pads it to two digits",
        "{n} 代表編號，{n:02} 會補成兩位數",
    ),
    (
        "font.cjk_locale",
        "For shared Chinese, Japanese, and Korean characters. Automatic follows the system locale.",
        "中日韓共用漢字的寫法。「自動」依系統語系決定，與介面語言無關。",
    ),
    (
        "font.ligatures",
        "Draws pairs such as -> as one symbol if the font has it. The built-in font does not.",
        "字型支援時，將 -> 等組合畫成單一符號。內建字型不含連字。",
    ),
    (
        "font.fallback",
        "Used for characters the main font lacks",
        "主字型缺字時依序使用",
    ),
    (
        "font.emoji_family",
        "Emoji appear in one color, so choose an outline font such as Noto Emoji. Leave empty for the usual order.",
        "Emoji 只以單色顯示，宜選用 Noto Emoji 等輪廓字型。留空則依一般順序選用。",
    ),
    (
        "mouse.keep_right_click",
        "Even when a program such as vim or tmux handles the mouse",
        "vim、tmux 等程式接管滑鼠時，仍執行上方的動作",
    ),
    (
        "mouse.keep_middle_click",
        "Even when a program such as vim or tmux handles the mouse",
        "vim、tmux 等程式接管滑鼠時，仍執行上方的動作",
    ),
    (
        "mouse.word_delimiters",
        "Double-click selects up to one of these",
        "點兩下選取單字時，遇到這些符號就停止",
    ),
    (
        "clipboard.osc52_write",
        "Lets programs such as tmux copy to your clipboard, also over SSH. They can never read it.",
        "讓 tmux 等程式複製到您的剪貼簿，透過 SSH 也有效。程式無法讀取剪貼簿。",
    ),
    (
        "clipboard.osc52_background",
        "Also from other tabs, or while the window is not focused",
        "其他分頁或視窗沒有焦點時也允許",
    ),
    (
        "clipboard.ctrl_copy_paste",
        "With nothing selected, Ctrl+C still interrupts the program",
        "沒有選取文字時，Ctrl+C 仍會中斷程式",
    ),
    (
        "scrollback.max_lines_per_tab",
        "The oldest rows are removed once any of these limits is reached",
        "任一上限先到時，就移除最舊的內容",
    ),
];
/// Shortcuts in reading order. Every action with default keys is in one group.
const KEY_GROUPS: &[(&str, &str, &str)] = &[
    (
        "Tabs",
        "分頁",
        "new_tab close_tab close_other_tabs next_tab previous_tab tab_list rename_tab set_tab_color \
         sync_input sync_off sync_all sync_selected",
    ),
    (
        "Copy and paste",
        "複製與貼上",
        "copy copy_plain copy_ansi copy_html select_all copy_screen copy_tab paste snippets save_snippet",
    ),
    (
        "Find and scroll",
        "尋找與捲動",
        "search scroll_page_up scroll_page_down scroll_to_top scroll_to_bottom clear_scrollback",
    ),
    (
        "View",
        "檢視",
        "show_menu fullscreen zoom_in zoom_out zoom_reset diagnostics",
    ),
    (
        "Application",
        "應用程式",
        "settings show_config_path about toggle_passthrough",
    ),
];
/// Rows narrower than this put the control below its title.
const TWO_COLUMNS: f32 = 520.;
const PAGES: &[(&str, &str, &[Field])] = &[
    (
        "General",
        "一般",
        &[
            ("ui.language", "Language", "介面語言"),
            ("ui.show_menu_bar", "Always show menu bar", "常駐選單列"),
            ("window.hide_title_bar", "Hide title bar", "隱藏標題列"),
            (
                "window.show_border",
                "Show inner window border",
                "顯示視窗內框",
            ),
            (
                "window.remember",
                "Remember window size and position",
                "記住視窗大小與位置",
            ),
            ("window.initial_columns", "Initial columns", "啟動欄數"),
            ("window.initial_rows", "Initial rows", "啟動列數"),
            (
                "tabs.close_on_exit",
                "When a session ends",
                "工作階段結束時",
            ),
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
            (
                "tabs.min_width",
                "Minimum tab width (4–26 cells)",
                "分頁最小寬度（4–26 字格）",
            ),
            (
                "tabs.vertical_width",
                "Width of a side tab bar (8–40 cells)",
                "直式分頁列寬度（8–40 字格）",
            ),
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
                "tabs.tab_close_button",
                "Close button on each tab",
                "分頁上的關閉按鈕",
            ),
            (
                "tabs.close_button.visible",
                "Show close button on the tab bar",
                "顯示分頁列關閉按鈕",
            ),
            (
                "tabs.close_button.position",
                "Tab bar close button placement",
                "分頁列關閉按鈕位置",
            ),
        ],
    ),
    (
        "Font & cursor",
        "字型與游標",
        &[
            ("font.cjk_locale", "CJK character shapes", "CJK 字形偏好"),
            ("font.family", "Main font", "主字型"),
            ("font.size", "Size in points", "字級（點）"),
            (
                "font.letter_spacing",
                "Letter spacing (logical px)",
                "字距（邏輯像素）",
            ),
            ("font.line_height", "Line height", "行高倍數"),
            ("font.ligatures", "Ligatures", "連字"),
            ("font.fallback", "Fallback fonts in order", "遞補字型順序"),
            ("font.emoji_family", "Emoji font", "Emoji 字型"),
            ("cursor.shape", "Cursor shape", "游標形狀"),
            ("cursor.blink", "Blink cursor", "游標閃爍"),
        ],
    ),
    (
        APPEARANCE,
        "外觀",
        &[
            ("ui.theme", "Interface color scheme", "介面配色方案"),
            ("terminal.theme", "Terminal color scheme", "終端機配色方案"),
            ("colors.foreground", "Text", "文字"),
            ("colors.background", "Background", "背景"),
            ("colors.selection", "Selection", "選取範圍"),
            ("colors.ansi", "ANSI palette", "ANSI 色盤"),
            ("ui.colors.foreground", "Text", "文字"),
            ("ui.colors.background", "Background", "背景"),
            ("ui.colors.bar", "Tab bar and menu bar", "分頁列與選單列"),
            ("ui.colors.raised", "Menus and dialogs", "選單與對話框"),
            ("ui.colors.border", "Borders and dividers", "邊框與分隔線"),
            (
                "ui.colors.window_border",
                "Focused window border",
                "視窗內框（聚焦）",
            ),
            (
                "ui.colors.unfocused_window_border",
                "Unfocused window border",
                "視窗內框（失焦）",
            ),
            ("ui.colors.hover", "Item under the pointer", "滑鼠停留項目"),
            ("ui.colors.muted", "Secondary text", "次要文字"),
            (
                "ui.colors.faint",
                "Disabled items and scrollbar",
                "停用項目與捲軸",
            ),
            ("ui.colors.accent", "Accent", "強調色"),
            ("ui.colors.selection", "Highlighted item", "選取項目"),
            ("ui.colors.mark", "Search matches", "搜尋結果標示"),
            ("ui.colors.ok", "Success", "成功提示"),
            ("ui.colors.warn", "Warning", "警告"),
            ("ui.colors.danger", "Error", "錯誤"),
        ],
    ),
    (
        "Mouse",
        "滑鼠",
        &[
            ("mouse.cursor", "Mouse pointer shape", "滑鼠指標形狀"),
            ("mouse.right_click", "Right click", "右鍵"),
            (
                "mouse.keep_right_click",
                "Keep right clicks in aconsole",
                "保留右鍵給 aconsole",
            ),
            ("mouse.middle_click", "Middle click", "中鍵"),
            (
                "mouse.keep_middle_click",
                "Keep middle clicks in aconsole",
                "保留中鍵給 aconsole",
            ),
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
            (
                "clipboard.ctrl_copy_paste",
                "Ctrl+C copies a selection, Ctrl+V pastes",
                "有選取時 Ctrl+C 複製，Ctrl+V 貼上",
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
    (snippets::PAGE, "程式碼片段", &[]),
    (ABOUT, "關於", &[]),
];

#[derive(Default)]
pub enum Action {
    #[default]
    None,
    Close,
    Discard,
    Continue,
    Save,
    Apply,
    Reload,
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum ClosePrompt {
    Settings,
    TerminalClosed,
}

impl ClosePrompt {
    fn question(self, l: Lang) -> &'static str {
        match self {
            Self::Settings => l.tr(
                "Save your changes before closing settings?",
                "要先儲存變更再關閉設定視窗嗎？",
            ),
            Self::TerminalClosed => l.tr(
                "The terminal window closed.\nSave your changes before closing settings?",
                "終端視窗已關閉。要先儲存變更再關閉設定視窗嗎？",
            ),
        }
    }
}

#[derive(PartialEq)]
enum EditState {
    Clean,
    Modified,
    Applied,
}

pub struct Form {
    draft: Option<Draft>,
    page: usize,
    tab: usize,
    about: licenses::About,
    snippets: Option<Box<snippets::Page>>,
    validation: Option<String>,
    pub(super) error: Option<String>,
    new_profile: String,
    new_variable: String,
    key_query: String,
    /// Shortcuts that matched when the query was typed. Editing one must not hide it.
    key_found: Option<Vec<Vec<String>>>,
    recording: Option<Recording>,
    pub(super) fonts: fonts::Picker,
    state: EditState,
    pub(super) close_prompt: Option<ClosePrompt>,
    pub external: bool,
}

impl Form {
    pub(super) fn navigate(&mut self, target: Target) -> bool {
        if target == Target::Current {
            return false;
        }
        let name = if target == Target::About {
            ABOUT
        } else {
            snippets::PAGE
        };
        let page = PAGES.iter().position(|p| p.0 == name).unwrap();
        let changed = self.page != page;
        self.page = page;
        self.recording = None;
        (target == Target::About && self.about.show_overview()) || changed
    }

    pub(super) fn modified(&self) -> bool {
        self.state == EditState::Modified || self.snippets.as_ref().is_some_and(|p| p.dirty)
    }

    pub fn new(path: &Path) -> Self {
        let result = Draft::open(path);
        let validation = match &result {
            Ok(d) => d.validate().err(),
            Err(e) => Some(e.clone()),
        };
        Self {
            draft: result.ok(),
            page: 0,
            tab: 0,
            about: licenses::About::default(),
            snippets: None,
            validation,
            error: None,
            new_profile: String::new(),
            new_variable: String::new(),
            key_query: String::new(),
            key_found: None,
            recording: None,
            fonts: fonts::Picker::default(),
            state: EditState::Clean,
            close_prompt: None,
            external: false,
        }
    }
    pub fn reload(&mut self, path: &Path, l: Lang) {
        let mut fresh = Self::new(path);
        if self.modified()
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
        fresh.tab = self.tab;
        fresh.about = std::mem::take(&mut self.about);
        fresh.key_query = std::mem::take(&mut self.key_query);
        fresh.key_found = self.key_found.take();
        fresh.fonts = std::mem::take(&mut self.fonts);
        *self = fresh;
    }
    /// Whether the draft uses the desktop's light or dark preference.
    pub(super) fn follows_system(&self) -> bool {
        self.draft.is_some() && self.scheme_id() == scheme::SYSTEM
    }
    pub(super) fn system_changed(&mut self) {
        if let Some(draft) = &mut self.draft {
            draft.refresh();
        }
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
                self.state = EditState::Modified;
            }
            Err(e) => self.error = Some(e),
        }
    }
    pub fn import_selection(&mut self, path: &Path, l: Lang, text: String) {
        self.snippets
            .get_or_insert_with(|| Box::new(snippets::Page::open(path, l)))
            .import_selection(text, l);
    }
    pub fn save(&mut self, l: Lang) -> Option<Config> {
        if let Some(page) = &mut self.snippets
            && page.dirty
        {
            if let Err(msg) = page.save(l) {
                self.error = Some(msg);
                self.navigate(Target::Snippets);
                return None;
            }
            self.error = None;
            if self.state != EditState::Modified {
                return self.draft.as_ref()?.validate().ok();
            }
        }
        match self.draft.as_mut()?.save() {
            Ok(c) => {
                self.state = EditState::Applied;
                self.external = false;
                self.validation = None;
                self.error = None;
                Some(c)
            }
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
    pub(super) fn prompt_title(l: Lang) -> &'static str {
        l.tr("Unsaved settings", "尚未儲存的設定")
    }

    fn close_dialog(ctx: &egui::Context, l: Lang, prompt: ClosePrompt) -> Action {
        let mut action = Action::None;
        let frame = egui::Frame::popup(&ctx.style()).inner_margin(16);
        egui::Modal::new("unsaved_settings".into())
            .frame(frame)
            .show(ctx, |ui| {
                ui.set_max_width(440.);
                ui.heading(Self::prompt_title(l));
                ui.add_space(6.);
                ui.label(prompt.question(l));
                ui.add_space(12.);
                ui.horizontal_wrapped(|ui| {
                    let save = ui.button(l.tr("Save and close", "儲存並關閉"));
                    let discard = ui.button(l.tr("Discard and close", "捨棄並關閉"));
                    let keep = ui.button(l.tr("Keep editing", "繼續編輯"));
                    if !save.has_focus() && !discard.has_focus() && !keep.has_focus() {
                        keep.request_focus();
                    }
                    action = if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                        Action::Continue
                    } else if save.clicked()
                        || ctx.input_mut(|i| i.consume_key(egui::Modifiers::CTRL, egui::Key::S))
                    {
                        Action::Save
                    } else if discard.clicked() {
                        Action::Discard
                    } else if keep.clicked() || ctx.input(|i| i.key_pressed(egui::Key::Enter)) {
                        Action::Continue
                    } else {
                        Action::None
                    };
                });
            });
        action
    }

    /// Whether the next key press belongs to a shortcut instead of the window.
    pub(super) fn recording(&self) -> bool {
        self.recording.is_some()
    }
    pub(super) fn stop_recording(&mut self) -> bool {
        self.recording.take().is_some()
    }
    /// Take a pressed key as the new shortcut. Escape alone cancels.
    pub(super) fn record(&mut self, key: &str, mods: Mods, l: Lang) {
        let Some(recording) = &mut self.recording else {
            return;
        };
        if ["control", "shift", "alt", "super", "meta"]
            .iter()
            .any(|m| key.starts_with(m))
        {
            return;
        }
        if key == "escape" && mods.is_empty() {
            self.recording = None;
            return;
        }
        match recorded(key, mods, l) {
            Err(problem) => recording.problem = Some(problem),
            Ok(text) => {
                let Recording { path, index, .. } = self.recording.take().unwrap();
                let path: Vec<&str> = path.iter().map(String::as_str).collect();
                let mut keys = keys_of(self.draft().get(&path));
                keys.resize(keys.len().max(index + 1), String::new());
                keys[index] = text;
                self.edit(&path, Some(keys_value(keys)));
            }
        }
    }

    pub fn show(&mut self, ctx: &egui::Context, c: &Config, path: &Path, l: Lang) -> Action {
        let mut action = Action::None;
        self.fonts.tidy(ctx);
        if self.close_prompt.is_some() {
            self.fonts.close(ctx);
        }
        let recording = self.recording.as_ref().map(|r| (r.path.clone(), r.index));
        egui::TopBottomPanel::top("top").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.heading(l.tr("Settings", "設定"));
                let status = match self.state {
                    EditState::Modified => Some(l.tr("Unsaved", "尚未儲存")),
                    EditState::Applied if !self.external => Some(l.tr("Applied", "已套用")),
                    _ => None,
                };
                if let Some(text) = status {
                    ui.label(RichText::new(text).color(ui.visuals().hyperlink_color));
                }
                ui.add(egui::Label::new(path.display().to_string()).truncate());
            });
        });
        egui::TopBottomPanel::bottom("bottom").show(ctx, |ui| {
            if self.close_prompt.is_some() {
                ui.disable();
            }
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
                let ok =
                    self.close_prompt.is_none() && self.validation.is_none() && self.modified();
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
                if ui
                    .add_enabled(ok, egui::Button::new(l.tr("Apply", "套用")))
                    .on_hover_text(l.tr(
                        "Save changes and keep settings open",
                        "儲存變更並保持設定視窗開啟",
                    ))
                    .clicked()
                {
                    action = Action::Apply;
                }
                let mut close = ui.button(l.tr("Cancel   Esc", "取消   Esc")).clicked();
                if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                    // An open list closes itself later in this frame.
                    if self.key_query.is_empty() {
                        close |= !egui::Popup::is_any_open(ctx);
                    } else {
                        self.key_query.clear();
                        self.key_found = None;
                    }
                }
                if close {
                    action = Action::Close;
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
            .exact_width((ctx.content_rect().width() * 0.2).clamp(136., 168.))
            .show(ctx, |ui| {
                if self.close_prompt.is_some() {
                    ui.disable();
                }
                egui::ScrollArea::vertical().show(ui, |ui| {
                    ui.add_space(8.);
                    for (i, (en, zh, _)) in PAGES.iter().enumerate() {
                        ui.add_space(3.);
                        let size = egui::vec2(ui.available_width(), 28.);
                        // An empty text on the right keeps the name at the left edge.
                        let button = egui::Button::selectable(self.page == i, l.tr(en, zh))
                            .right_text("")
                            .min_size(size);
                        if ui.add(button).clicked() {
                            self.page = i;
                            self.key_query.clear();
                            self.key_found = None;
                        }
                    }
                });
            });
        egui::CentralPanel::default().show(ctx, |ui| {
            if self.close_prompt.is_some() {
                ui.disable();
            }
            let (en, zh, fields) = PAGES[self.page];
            ui.heading(RichText::new(l.tr(en, zh)).size(23.).strong());
            ui.add_space(2.);
            if en == snippets::PAGE {
                let page = self
                    .snippets
                    .get_or_insert_with(|| Box::new(snippets::Page::open(path, l)));
                egui::ScrollArea::vertical()
                    .id_salt("snippet-editor")
                    .show(ui, |ui| page.show(ui, l));
                return;
            }
            if en == ABOUT {
                self.about.show(ui, l);
                return;
            }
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
                    if en == APPEARANCE {
                        self.appearance(ui, fields, l);
                    } else {
                        for (key, en, zh) in fields {
                            section(ui, key, l);
                            let path = key.split('.').collect::<Vec<_>>();
                            self.row(ui, &path, l.tr(en, zh), l);
                        }
                    }
                    match self.page {
                        1 => self.profiles(ui, l),
                        2 => self.keys(ui, c, l),
                        _ => (),
                    }
                });
        });
        // A click anywhere else ends the recording. Its own button already did.
        if ctx.input(|i| i.pointer.any_click())
            && recording.is_some()
            && recording == self.recording.as_ref().map(|r| (r.path.clone(), r.index))
        {
            self.recording = None;
            ctx.request_repaint();
        }
        // Global form shortcuts (especially Esc) must not bypass the dialog.
        if let Some(prompt) = self.close_prompt {
            Self::close_dialog(ctx, l, prompt)
        } else {
            action
        }
    }
    fn appearance(&mut self, ui: &mut Ui, fields: &[Field], l: Lang) {
        ui.horizontal(|ui| {
            for (i, (en, zh)) in APPEARANCE_TABS.iter().enumerate() {
                if ui
                    .selectable_label(self.tab == i, RichText::new(l.tr(en, zh)).size(15.))
                    .clicked()
                {
                    self.tab = i;
                }
            }
        });
        ui.separator();
        let note = |ui: &mut Ui, en: &str, zh: &str| {
            ui.label(l.tr(en, zh));
        };
        match self.tab {
            0 => {
                self.scheme_selectors(ui, fields, l);
                note(
                    ui,
                    "“Follow system” switches between Aconsole light and dark with the desktop.",
                    "選「跟隨系統」時，介面會隨桌面切換 Aconsole 的淺色與深色。",
                );
                note(
                    ui,
                    "“Follow interface” uses the interface scheme and keeps terminal overrides.",
                    "選「跟隨介面」時，終端機會套用介面所選的方案，並保留終端機的自訂顏色。",
                );
                ui.add_space(6.);
                ui.strong(l.tr("Preview", "搭配預覽"));
                if let Some((theme, colors)) = self.preview_colors() {
                    let show_border = self
                        .draft()
                        .get(&["window", "show_border"])
                        .and_then(Value::as_bool)
                        .unwrap_or_default();
                    let border = show_border.then(|| {
                        self.ui_color("window_border")
                            .unwrap_or_else(|| automatic_window_border(colors.background, true))
                    });
                    preview::show(ui, &theme, &colors, border, l);
                } else {
                    ui.label(l.tr(
                        "Check the color settings to see a preview.",
                        "請修正配色設定以顯示預覽。",
                    ));
                }
                self.custom_terminal_note(ui, l);
            }
            1 => {
                note(
                    ui,
                    "These colors apply only to the terminal. Reset restores the scheme color.",
                    "這裡的顏色只套用到終端機。按「重設」可改回方案的顏色。",
                );
                self.custom_terminal_note(ui, l);
                for (key, en, zh) in fields.iter().filter(|f| f.0.starts_with("colors.")) {
                    let path = key.split('.').collect::<Vec<_>>();
                    self.row(ui, &path, l.tr(en, zh), l);
                }
            }
            _ => {
                note(
                    ui,
                    "Window borders adapt to the terminal background. Other automatic colors use the interface scheme, text and background.",
                    "視窗內框依終端機背景自動配色。其他自動色彩依介面方案、文字與背景推算。",
                );
                self.interface_colors(ui, fields, l);
            }
        }
    }
    fn scheme_selectors(&mut self, ui: &mut Ui, fields: &[Field], l: Lang) {
        let selectors = fields.iter().filter(|f| f.0.ends_with(".theme"));
        let mut show = |ui: &mut Ui, (key, en, zh): &Field| {
            let path = key.split('.').collect::<Vec<_>>();
            ui.spacing_mut().combo_width = ui.available_width();
            self.row(ui, &path, l.tr(en, zh), l);
        };
        if ui.available_width() >= 480. {
            ui.columns(2, |cols| {
                for (col, field) in cols.iter_mut().zip(selectors) {
                    show(col, field);
                }
            });
        } else {
            for field in selectors {
                show(ui, field);
            }
        }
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
                    "Custom terminal colors override the terminal scheme.",
                    "終端機有自訂顏色，已覆寫部分方案色彩。",
                ))
                .color(ui.visuals().warn_fg_color),
            );
            if ui
                .small_button(l.tr("Reset terminal colors", "重設終端機顏色"))
                .clicked()
            {
                self.edit(&["colors"], None);
            }
        });
    }
    fn scheme_id(&self) -> &str {
        self.draft()
            .get(&["ui", "theme"])
            .and_then(Value::as_str)
            .unwrap_or(scheme::DEFAULT_UI)
    }
    /// The draft already resolves follow-ui and overlays individual terminal colors.
    fn preview_colors(&self) -> Option<(Theme, config::Colors)> {
        let ui = self.draft().get(&["ui"])?.clone().try_into().ok()?;
        let colors = self.draft().get(&["colors"])?.clone().try_into().ok()?;
        Some((Theme::new(&ui), colors))
    }
    /// A malformed override should not hide other swatches while editing.
    fn ui_color(&self, name: &str) -> Option<Rgb> {
        self.draft()
            .get(&["ui", "colors", name])?
            .clone()
            .try_into()
            .ok()
    }
    fn automatic_colors(&self) -> Theme {
        Theme::automatic(
            self.scheme_id(),
            self.ui_color("foreground"),
            self.ui_color("background"),
        )
    }
    fn interface_colors(&mut self, ui: &mut Ui, fields: &[Field], l: Lang) {
        let auto = self.automatic_colors();
        let background = self
            .draft()
            .get(&["colors", "background"])
            .and_then(|v| v.clone().try_into().ok())
            .unwrap_or(auto.bg);
        let mut edits = vec![];
        egui::Grid::new("ui-colors")
            .num_columns(3)
            .spacing([18., 8.])
            .show(ui, |ui| {
                for (key, en, zh) in fields.iter().filter(|f| f.0.starts_with("ui.colors.")) {
                    let name = &key["ui.colors.".len()..];
                    ui.label(l.tr(en, zh)).on_hover_text(*key);
                    let mut rgb = self
                        .ui_color(name)
                        .unwrap_or_else(|| theme_color(&auto, background, name));
                    if ui.color_edit_button_srgb(&mut rgb).changed() {
                        edits.push((name, Some(rgb)));
                    }
                    if self.draft().overridden(&["ui", "colors", name]) {
                        if ui.small_button(l.tr("Back to auto", "改回自動")).clicked() {
                            edits.push((name, None));
                        }
                    } else {
                        ui.label(RichText::new(l.tr("Auto", "自動")).weak());
                    }
                    ui.end_row();
                }
            });
        for (name, rgb) in edits {
            self.set_ui_color(name, rgb);
        }
    }
    /// Set one interface color, or return it to automatic; an emptied [ui.colors] goes away.
    fn set_ui_color(&mut self, name: &str, rgb: Option<[u8; 3]>) {
        let value = rgb.map(|c| Value::Array(c.into_iter().map(Value::from).collect()));
        self.edit(&["ui", "colors", name], value);
        if rgb.is_none()
            && self
                .draft()
                .get(&["ui", "colors"])
                .and_then(Value::as_table)
                .is_some_and(|t| t.is_empty())
        {
            self.edit(&["ui", "colors"], None);
        }
    }
    /// Whether a setting has an effect together with the rest of the draft.
    fn applies(&self, name: &str) -> bool {
        match name {
            "tabs.min_width" | "tabs.vertical_width" => {
                let position = self.draft().get(&["tabs", "position"]);
                let side = matches!(position.and_then(Value::as_str), Some("left" | "right"));
                side == (name == "tabs.vertical_width")
            }
            "tabs.close_button.position" | "tabs.new_button.position" => {
                let button = name.split('.').nth(1).unwrap_or_default();
                let visible = self.draft().get(&["tabs", button, "visible"]);
                visible.and_then(Value::as_bool) != Some(false)
            }
            _ if name.starts_with("keys.select_tab.") => {
                let numbers = self.draft().get(&["keys", "enable_tab_numbers"]);
                numbers.and_then(Value::as_bool) != Some(false)
            }
            _ => true,
        }
    }
    /// One setting: its title on the left, the control on the right and a reset button
    /// at the end once it differs from the default.
    fn row(&mut self, ui: &mut Ui, path: &[&str], title: &str, l: Lang) {
        ui.push_id(path, |ui| {
            let name = path.join(".");
            if !self.applies(&name) {
                ui.disable();
            }
            let width = ui.available_width();
            // All sixteen colors read best as two rows of eight.
            let wide = width >= TWO_COLUMNS && name != "colors.ansi";
            ui.spacing_mut().item_spacing.y = 4.;
            ui.add_space(5.);
            if wide {
                let reset = 72.;
                let label = (width * 0.42).min(326.);
                ui.horizontal_top(|ui| {
                    ui.allocate_ui(egui::vec2(label, 0.), |ui| {
                        ui.set_width(label);
                        ui.vertical(|ui| {
                            // Line up with the text inside the control.
                            ui.add_space(3.);
                            ui.strong(title).on_hover_text(&name);
                            row_help(ui, &name, l);
                        });
                    });
                    let room = ui.available_width() - reset;
                    ui.allocate_ui(egui::vec2(room, 0.), |ui| {
                        ui.set_width(room);
                        ui.spacing_mut().combo_width = room.min(280.);
                        ui.vertical(|ui| self.control(ui, path, &name, l));
                    });
                    ui.with_layout(egui::Layout::top_down(egui::Align::Max), |ui| {
                        ui.add_space(3.);
                        self.reset_button(ui, path, l)
                    });
                });
            } else {
                ui.horizontal_wrapped(|ui| {
                    ui.strong(title).on_hover_text(&name);
                    self.reset_button(ui, path, l);
                });
                row_help(ui, &name, l);
                self.control(ui, path, &name, l);
            }
            ui.add_space(5.);
            let rect = ui.min_rect();
            let line = ui.visuals().widgets.noninteractive.bg_stroke;
            // Narrow rows are only as wide as their content.
            let across = egui::Rangef::new(rect.left(), rect.left() + width);
            ui.painter().hline(across, rect.bottom(), line);
        });
    }
    fn reset_button(&mut self, ui: &mut Ui, path: &[&str], l: Lang) {
        if self.draft().overridden(path) && ui.small_button(l.tr("Reset", "重設")).clicked() {
            self.edit(path, None);
        }
    }
    fn control(&mut self, ui: &mut Ui, path: &[&str], name: &str, l: Lang) {
        let mut value = self
            .draft()
            .get(path)
            .cloned()
            .unwrap_or_else(|| match path.last() {
                Some(&"args") => Value::Array(vec![]),
                _ => "".into(),
            });
        let options = config::choices(name);
        let changed = if !options.is_empty() {
            let mut current = value.as_str().unwrap_or("").to_owned();
            let mut selected = false;
            egui::ComboBox::from_id_salt("choice")
                .selected_text(option_label(name, &current, l))
                .show_ui(ui, |ui| {
                    for &v in options {
                        selected |= ui
                            .selectable_value(&mut current, v.into(), option_label(name, v, l))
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
                Value::Integer(n) if matches!(name, "font.size" | "font.line_height") => {
                    let mut f = *n as f64;
                    let edited = ui.add(egui::DragValue::new(&mut f).speed(0.05)).changed();
                    value = f.into();
                    edited
                }
                Value::Integer(n) if name == "font.letter_spacing" => ui
                    .add(
                        egui::DragValue::new(n)
                            .range(config::Font::LETTER_SPACING)
                            .clamp_existing_to_range(false),
                    )
                    .changed(),
                Value::Integer(n) if name == "tabs.min_width" => ui
                    .add(
                        egui::DragValue::new(n)
                            .range(config::Tabs::WIDTH_CELLS)
                            .clamp_existing_to_range(false),
                    )
                    .changed(),
                Value::Integer(n) if name == "tabs.vertical_width" => ui
                    .add(
                        egui::DragValue::new(n)
                            .range(config::Tabs::VERTICAL_CELLS)
                            .clamp_existing_to_range(false),
                    )
                    .changed(),
                Value::Integer(n) => ui.add(egui::DragValue::new(n)).changed(),
                Value::Float(n) => ui.add(egui::DragValue::new(n).speed(0.05)).changed(),
                Value::String(_) | Value::Array(_) if name.starts_with("keys.") => {
                    key_list(ui, &mut value, path, &mut self.recording, l)
                }
                Value::String(s) if name == "font.family" => {
                    let field = egui::Id::new(name);
                    self.fonts
                        .field(ui, field, s, Some(DEFAULT_FAMILY), 380., l)
                }
                Value::String(s) if name == "font.emoji_family" => {
                    let field = egui::Id::new(name);
                    self.fonts.field(ui, field, s, None, 380., l)
                }
                Value::String(s) => ui
                    .add(egui::TextEdit::singleline(s).desired_width(380.))
                    .changed(),
                Value::Array(a) if name == "colors.ansi" => {
                    let mut change = false;
                    egui::Grid::new("ansi").spacing([10., 6.]).show(ui, |ui| {
                        for (i, color) in a.iter_mut().take(16).enumerate() {
                            ui.push_id(i, |ui| {
                                ui.horizontal(|ui| {
                                    ui.label(format!("{i:>2}"));
                                    change |= color_array(ui, color);
                                });
                            });
                            if i % 8 == 7 {
                                ui.end_row();
                            }
                        }
                    });
                    change
                }
                Value::Array(_) if name.starts_with("colors.") => color_array(ui, &mut value),
                Value::Array(a) if name == "font.fallback" => self.fonts.ordered(ui, a, l),
                Value::Array(a) => strings(ui, a, l),
                _ => false,
            }
        };
        if changed {
            self.edit(path, Some(value));
        }
    }
    fn names(&self, path: &[&str]) -> Vec<String> {
        self.draft()
            .get(path)
            .and_then(Value::as_table)
            .map(|t| t.keys().cloned().collect())
            .unwrap_or_default()
    }
    /// Every shortcut by group, with its path and title.
    fn key_rows(&self, c: &Config, l: Lang) -> Vec<(&'static str, Vec<KeyRow>)> {
        let row = |path: &[&str], en: String, zh: String| {
            let path: Vec<String> = path.iter().map(|s| s.to_string()).collect();
            KeyRow { path, en, zh }
        };
        let mut groups: Vec<_> = (KEY_GROUPS.iter())
            .map(|(en, zh, keys)| {
                let rows = keys.split(' ').map(|key| {
                    let (en, zh) = match key {
                        "sync_input" => {
                            ("Copy input to (menu)".into(), "複製輸入到（選單）".into())
                        }
                        "sync_off" => ("Stop copying input".into(), "停止複製輸入".into()),
                        "sync_all" => (
                            "Copy input to all tabs in this window".into(),
                            "複製輸入到目前視窗所有分頁".into(),
                        ),
                        "sync_selected" => (
                            "Copy input to selected tabs…".into(),
                            "複製輸入到選取的分頁…".into(),
                        ),
                        "copy_plain" => ("Copy as plain text".into(), "複製為純文字".into()),
                        "copy_ansi" => ("Copy as ANSI text".into(), "複製為 ANSI 文字".into()),
                        "copy_html" => ("Copy as HTML".into(), "複製為 HTML".into()),
                        _ => (c.label(key, Lang(false)), c.label(key, Lang(true))),
                    };
                    row(&["keys", key], en, zh)
                });
                (l.tr(en, zh), rows.collect())
            })
            .collect();
        let numbers = (1..=19).map(|n| {
            let path = ["keys", "select_tab", &n.to_string()];
            row(&path, format!("Go to tab {n}"), format!("切換至分頁 {n}"))
        });
        groups.push((
            l.tr("Go to a numbered tab", "依序號切換"),
            numbers.collect(),
        ));
        let mut ids = self.names(&["profiles"]);
        ids.extend(self.names(&["keys", "new_tab_profile"]));
        ids.sort();
        ids.dedup();
        let profiles = ids.iter().map(|id| {
            let path = ["keys", "new_tab_profile", id];
            row(&path, format!("New tab {id}"), format!("新增分頁 {id}"))
        });
        groups.push((l.tr("Open a profile", "開啟 Profile"), profiles.collect()));
        groups
    }
    fn find_keys(&mut self, groups: &[(&str, Vec<KeyRow>)]) {
        let query = self.key_query.trim().to_lowercase();
        self.key_found = (!query.is_empty()).then(|| {
            let rows = groups.iter().flat_map(|g| &g.1);
            rows.filter(|r| {
                let path: Vec<&str> = r.path.iter().map(String::as_str).collect();
                r.matches(&query, &keys_of(self.draft().get(&path)))
            })
            .map(|r| r.path.clone())
            .collect()
        });
    }
    fn keys(&mut self, ui: &mut Ui, c: &Config, l: Lang) {
        ui.label(l.tr(
            "Record a shortcut or type it. Leave it blank to unbind it. Reset uses the keymap file or defaults.",
            "按「錄製」後直接按下按鍵，也可以手動輸入。留空即解除綁定，重設會使用鍵位檔或預設值。",
        ));
        let groups = self.key_rows(c, l);
        ui.add_space(4.);
        ui.horizontal(|ui| {
            let hint = l.tr("Find an action or key", "尋找動作或按鍵");
            let search = egui::TextEdit::singleline(&mut self.key_query)
                .hint_text(hint)
                .desired_width(318.);
            let mut changed = ui.add(search).changed();
            if !self.key_query.is_empty() && ui.small_button(l.tr("Clear", "清除")).clicked() {
                self.key_query.clear();
                changed = true;
            }
            if changed {
                self.find_keys(&groups);
            }
        });
        let mut any = false;
        for (title, rows) in &groups {
            let found = self.key_found.clone();
            let mut rows = rows
                .iter()
                .filter(|r| found.as_ref().is_none_or(|f| f.contains(&r.path)))
                .peekable();
            if rows.peek().is_none() {
                continue;
            }
            any = true;
            section_title(ui, title);
            for row in rows {
                let path: Vec<&str> = row.path.iter().map(String::as_str).collect();
                self.row(ui, &path, l.tr(&row.en, &row.zh), l);
            }
        }
        if !any {
            ui.add_space(8.);
            ui.label(l.tr("No matching shortcuts", "沒有符合的快捷鍵"));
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

/// The heading that starts at this field, if any.
fn section(ui: &mut Ui, key: &str, l: Lang) {
    if let Some((_, en, zh)) = SECTIONS.iter().find(|s| s.0 == key) {
        section_title(ui, l.tr(en, zh));
    }
}
fn section_title(ui: &mut Ui, title: &str) {
    ui.add_space(12.);
    ui.label(
        RichText::new(title)
            .size(17.)
            .color(ui.visuals().hyperlink_color),
    );
}
/// What a setting needs explained, below its title.
fn row_help(ui: &mut Ui, name: &str, l: Lang) {
    if let Some((_, en, zh)) = HELP.iter().find(|h| h.0 == name) {
        ui.label(RichText::new(l.tr(en, zh)).size(12.5).weak());
    }
}
fn option_label(field: &str, v: &str, l: Lang) -> String {
    if let Some(s) = aconsole::scheme::get(v) {
        let tone = if s.dark() {
            l.tr("Dark", "深色")
        } else {
            l.tr("Light", "淺色")
        };
        return format!("{} · {tone}", l.tr(s.en, s.zh));
    }
    match v {
        scheme::FOLLOW_UI => l.tr("Follow interface", "跟隨介面"),
        scheme::SYSTEM => l.tr("Follow system", "跟隨系統"),
        "zh-TW" if field == "font.cjk_locale" => l.tr("Traditional Chinese", "繁體中文"),
        "zh-CN" => l.tr("Simplified Chinese", "簡體中文"),
        "ja-JP" => l.tr("Japanese", "日文"),
        "ko-KR" => l.tr("Korean", "韓文"),
        // A language names itself, so people can find their own.
        "zh-TW" => "繁體中文",
        "en" => "English",
        "auto" => l.tr("Automatic", "自動"),
        "success" => l.tr(
            "Close only on success (default)",
            "僅正常結束時關閉（預設）",
        ),
        "always" if field == "tabs.close_on_exit" => l.tr("Always close", "一律自動關閉"),
        "never" if field == "tabs.close_on_exit" => l.tr("Always keep the screen", "一律保留畫面"),
        "always" if field == "tabs.tab_close_button" => l.tr("Always show", "永遠顯示"),
        "active_or_hover" => l.tr("When active or hovered", "啟用或懸停時顯示"),
        "never" if field == "tabs.tab_close_button" => l.tr("Hide", "隱藏"),
        "always" => l.tr("Always", "一律顯示"),
        "never" => l.tr("Never", "永不顯示"),
        "block" => l.tr("Block", "方塊"),
        "bar" => l.tr("Bar", "直線"),
        "underline" => l.tr("Underline", "底線"),
        "default" => l.tr("Arrow (default)", "箭頭（預設）"),
        "text" => l.tr("I-beam (text selection)", "I 字形（文字選取）"),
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
        "platform" => l.tr(
            "By platform (on for Windows)",
            "依平台（Windows 開啟、Linux 關閉）",
        ),
        "on" => l.tr("On", "開啟"),
        "off" => l.tr("Off", "關閉"),
        "plain" => l.tr("Plain text", "純文字"),
        "ansi" => "ANSI",
        "html" => "HTML",
        _ => v,
    }
    .into()
}
fn theme_color(t: &Theme, terminal_bg: Rgb, name: &str) -> Rgb {
    match name {
        "foreground" => t.fg,
        "background" => t.bg,
        "bar" => t.bar,
        "raised" => t.raised,
        "border" => t.border,
        "window_border" => automatic_window_border(terminal_bg, true),
        "unfocused_window_border" => automatic_window_border(terminal_bg, false),
        "hover" => t.hover,
        "muted" => t.muted,
        "faint" => t.faint,
        "accent" => t.accent,
        "selection" => t.selection,
        "mark" => t.mark,
        "ok" => t.ok,
        "warn" => t.warn,
        "danger" => t.danger,
        _ => unreachable!("unknown interface color {name}"),
    }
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
/// One line on the Shortcuts page.
struct KeyRow {
    path: Vec<String>,
    en: String,
    zh: String,
}
impl KeyRow {
    /// Whether every word occurs in either title, the action's name or a key.
    fn matches(&self, query: &str, keys: &[String]) -> bool {
        let text = format!(
            "{} {} {} {}",
            self.en,
            self.zh,
            self.path[1..].join("."),
            keys.join(" ")
        )
        .to_lowercase();
        let bound: Vec<_> = keys.iter().filter_map(|k| config::chord(k)).collect();
        query.split_whitespace().all(|word| {
            // Keys also match in another order or spelling, such as shift+ctrl+=.
            let chord = config::chord(word).filter(|_| word.contains('+'));
            text.contains(word) || chord.is_some_and(|c| bound.contains(&c))
        })
    }
}
fn keys_of(value: Option<&Value>) -> Vec<String> {
    match value {
        Some(Value::Array(a)) => (a.iter())
            .filter_map(|v| v.as_str().map(String::from))
            .collect(),
        Some(Value::String(s)) => vec![s.clone()],
        _ => vec![],
    }
}
/// A single key is saved as a string, several as a list.
fn keys_value(mut keys: Vec<String>) -> Value {
    match keys.len() {
        0 => Value::from(""),
        1 => Value::from(keys.remove(0)),
        _ => Value::Array(keys.into_iter().map(Value::from).collect()),
    }
}
/// The key box that waits for a key press.
struct Recording {
    path: Vec<String>,
    index: usize,
    /// Why the last key was not accepted.
    problem: Option<&'static str>,
}
/// Write a pressed key the way the configuration file does, such as "Ctrl+Shift+PageUp".
fn recorded(key: &str, mods: Mods, l: Lang) -> Result<String, &'static str> {
    if mods.super_key() || config::chord(key).is_none() {
        return Err(l.tr("This key is not supported", "不支援這個按鍵"));
    }
    let (ctrl, alt, shift) = (mods.control_key(), mods.alt_key(), mods.shift_key());
    let function = key.len() > 1 && key.starts_with('f');
    // Shift alone still types these.
    let types = key.len() == 1
        || matches!(
            key,
            "equal" | "minus" | "comma" | "numpadadd" | "numpadsubtract" | "tab"
        );
    if !(function || ctrl || alt || shift && !types) {
        return Err(l.tr("Combine this key with Ctrl or Alt", "請搭配 Ctrl 或 Alt"));
    }
    let name = match key {
        "pageup" => "PageUp".into(),
        "pagedown" => "PageDown".into(),
        "numpadadd" => "NumpadAdd".into(),
        "numpadsubtract" => "NumpadSubtract".into(),
        _ => format!("{}{}", key[..1].to_uppercase(), &key[1..]),
    };
    let mods = [(ctrl, "Ctrl+"), (alt, "Alt+"), (shift, "Shift+")];
    let mods = mods.iter().filter(|m| m.0).map(|m| m.1);
    Ok(mods.collect::<String>() + &name)
}
/// Edit the keys of one shortcut, one per line.
fn key_list(
    ui: &mut Ui,
    value: &mut Value,
    path: &[&str],
    recording: &mut Option<Recording>,
    l: Lang,
) -> bool {
    let mut keys = keys_of(Some(value));
    if keys.is_empty() {
        // An unbound shortcut still shows one empty box to type into.
        keys.push(String::new());
    }
    let mut changed = false;
    let mut remove = None;
    let mut add = false;
    let count = keys.len();
    for (i, key) in keys.iter_mut().enumerate() {
        ui.push_id(i, |ui| {
            ui.horizontal_wrapped(|ui| {
                let active = recording
                    .as_ref()
                    .is_some_and(|r| r.index == i && r.path == path);
                if active {
                    let text = RichText::new(l.tr("Press the keys…", "請按下按鍵…"));
                    let text = text.color(ui.visuals().hyperlink_color);
                    let size = egui::vec2(158., ui.spacing().interact_size.y);
                    let layout = egui::Layout::left_to_right(egui::Align::Center);
                    ui.allocate_ui_with_layout(size, layout, |ui| {
                        ui.set_min_width(size.x);
                        ui.label(text);
                    });
                } else {
                    changed |= ui
                        .add(egui::TextEdit::singleline(key).desired_width(150.))
                        .changed();
                }
                let (name, hint) = if active {
                    (l.tr("Cancel", "取消"), l.tr("Or press Esc", "也可以按 Esc"))
                } else {
                    let hint = l.tr("Press a shortcut to set it", "直接按下要使用的按鍵");
                    (l.tr("Record", "錄製"), hint)
                };
                if ui.small_button(name).on_hover_text(hint).clicked() {
                    *recording = (!active).then(|| Recording {
                        path: path.iter().map(|s| s.to_string()).collect(),
                        index: i,
                        problem: None,
                    });
                }
                // A lone key is cleared by emptying its box, so only lists get ×.
                if count > 1
                    && ui
                        .small_button("×")
                        .on_hover_text(l.tr("Remove this key", "移除這組按鍵"))
                        .clicked()
                {
                    remove = Some(i)
                }
                if i + 1 == count {
                    add = ui
                        .small_button(l.tr("+ Key", "＋ 按鍵"))
                        .on_hover_text(l.tr("Add another key", "再加一組按鍵"))
                        .clicked();
                }
            });
            let problem = recording
                .as_ref()
                .filter(|r| r.index == i && r.path == path);
            if let Some(problem) = problem.and_then(|r| r.problem) {
                ui.colored_label(ui.visuals().error_fg_color, problem);
            }
        });
    }
    if let Some(i) = remove {
        keys.remove(i);
        // Its position may now belong to another key.
        *recording = None;
    }
    if add {
        keys.push(String::new());
    }
    changed |= add || remove.is_some();
    if changed {
        *value = keys_value(keys);
    }
    changed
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

#[cfg(test)]
impl Form {
    pub fn modify_for_test(&mut self) {
        self.edit(&["ui", "language"], Some("zh-TW".into()));
    }
    pub fn assert_draft(&self) {
        assert!(self.state == EditState::Modified);
        assert_eq!(self.draft().validate().unwrap().ui.language, "zh-TW");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn about_keeps_the_unsaved_draft_and_preferences_keeps_the_current_page() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.toml");
        let mut form = Form::new(&path);
        form.modify_for_test();
        assert!(!form.navigate(Target::Current));
        assert_eq!(form.page, 0);
        assert!(form.navigate(Target::About));
        assert_eq!(PAGES[form.page], ("About", "關於", &[][..]));
        assert!(!form.navigate(Target::Current));
        assert!(!form.navigate(Target::About));
        assert_eq!(PAGES[form.page].0, ABOUT);
        form.assert_draft();
        assert!(!path.exists());
    }

    #[test]
    fn minimum_tab_width_survives_a_vertical_bar_and_resets_independently() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.toml");
        let mut form = Form::new(&path);
        let width = &["tabs", "min_width"];
        form.edit(width, Some(18.into()));
        form.edit(&["tabs", "position"], Some("left".into()));
        assert_eq!(form.save(Lang(true)).unwrap().tabs.min_width, 18);
        let mut form = Form::new(&path);
        assert_eq!(form.draft().get(width).unwrap().as_integer(), Some(18));
        form.edit(&["tabs", "position"], Some("bottom".into()));
        form.edit(width, None);
        let tabs = form.save(Lang(false)).unwrap().tabs;
        assert_eq!(tabs.min_width, 12);
        assert_eq!(tabs.position, "bottom");
        assert!(!form.draft().overridden(width));
    }

    #[test]
    fn the_cjk_choice_is_named_saved_and_reset_in_both_languages() {
        let field = "font.cjk_locale";
        let names = |l| {
            config::choices(field)
                .iter()
                .map(move |v| option_label(field, v, l))
        };
        assert!(names(Lang(false)).all(|name| name.is_ascii()));
        assert!(names(Lang(true)).eq(["自動", "繁體中文", "簡體中文", "日文", "韓文"]));
        assert_eq!(
            option_label("ui.language", "zh-TW", Lang(false)),
            "繁體中文"
        );
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.toml");
        let original = "# Mine\n[font]\nsize = 13.0 # keep\n";
        std::fs::write(&path, original).unwrap();
        let key = &["font", "cjk_locale"];
        let mut form = Form::new(&path);
        assert_eq!(form.draft().get(key).unwrap().as_str(), Some("auto"));
        for choice in &config::choices(field)[1..] {
            form.edit(key, Some((*choice).into()));
            // Apply keeps the form, reopening reads the file.
            assert_eq!(form.save(Lang(false)).unwrap().font.cjk_locale, *choice);
            let reopened = Form::new(&path);
            assert_eq!(reopened.draft().get(key).unwrap().as_str(), Some(*choice));
        }
        // The interface language is a separate choice.
        form.edit(&["ui", "language"], Some("en".into()));
        assert_eq!(form.save(Lang(true)).unwrap().font.cjk_locale, "ko-KR");
        form.edit(&["ui", "language"], None);
        form.edit(key, None);
        assert_eq!(form.save(Lang(true)).unwrap().font.cjk_locale, "auto");
        let saved = std::fs::read_to_string(&path).unwrap();
        assert!(saved.contains("size = 13.0 # keep"), "{saved}");
        assert!(!saved.contains("cjk_locale"), "{saved}");
    }

    #[test]
    fn tab_close_controls_follow_the_draft_and_keep_the_bar_position() {
        let field = "tabs.tab_close_button";
        assert_eq!(
            config::choices(field),
            ["always", "active_or_hover", "never"]
        );
        for (value, en, zh) in [
            ("always", "Always show", "永遠顯示"),
            (
                "active_or_hover",
                "When active or hovered",
                "啟用或懸停時顯示",
            ),
            ("never", "Hide", "隱藏"),
        ] {
            assert_eq!(option_label(field, value, Lang(false)), en);
            assert_eq!(option_label(field, value, Lang(true)), zh);
        }
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.toml");
        let mut form = Form::new(&path);
        let mode = &["tabs", "tab_close_button"];
        let placement = &["tabs", "close_button", "position"];
        form.edit(mode, Some("never".into()));
        form.edit(placement, Some("start".into()));
        for visible in [false, true, false] {
            form.edit(&["tabs", "close_button", "visible"], Some(visible.into()));
            assert_eq!(form.applies("tabs.close_button.position"), visible);
            assert!(form.applies("tabs.tab_close_button"));
            assert!(form.applies("tabs.new_button.position"));
        }
        let saved = form.save(Lang(true)).unwrap();
        assert!(!saved.tabs.close_button.visible);
        assert_eq!(saved.tabs.close_button.position, "start");
        assert_eq!(saved.tabs.tab_close_button, "never");
        let mut form = Form::new(&path);
        form.edit(mode, None);
        let tabs = form.draft().validate().unwrap().tabs;
        assert_eq!(tabs.tab_close_button, "active_or_hover");
        assert_eq!(tabs.close_button, saved.tabs.close_button);
    }

    #[test]
    fn general_exit_choices_are_distinct_from_scrollbar_choices() {
        let field = "tabs.close_on_exit";
        assert!(
            PAGES[0]
                .2
                .contains(&(field, "When a session ends", "工作階段結束時"))
        );
        assert_eq!(config::choices(field), ["success", "always", "never"]);
        for (key, en, zh) in [
            (
                "success",
                "Close only on success (default)",
                "僅正常結束時關閉（預設）",
            ),
            ("always", "Always close", "一律自動關閉"),
            ("never", "Always keep the screen", "一律保留畫面"),
        ] {
            assert_eq!(option_label(field, key, Lang(false)), en);
            assert_eq!(option_label(field, key, Lang(true)), zh);
        }
        assert_eq!(
            option_label("scrolling.show_scrollbar", "never", Lang(true)),
            "永不顯示"
        );
        let dir = tempfile::tempdir().unwrap();
        let mut form = Form::new(&dir.path().join("settings.toml"));
        let path = &["tabs", "close_on_exit"];
        form.edit(path, Some("never".into()));
        assert_eq!(form.draft().validate().unwrap().tabs.close_on_exit, "never");
        form.edit(path, None);
        assert_eq!(
            form.draft().validate().unwrap().tabs.close_on_exit,
            "success"
        );
    }

    #[test]
    fn mouse_pointer_choices_are_localized_and_reset_to_arrow() {
        assert_eq!(config::choices("mouse.cursor"), ["default", "text"]);
        for (key, en, zh) in [
            ("default", "Arrow (default)", "箭頭（預設）"),
            ("text", "I-beam (text selection)", "I 字形（文字選取）"),
        ] {
            assert_eq!(option_label("mouse.cursor", key, Lang(false)), en);
            assert_eq!(option_label("mouse.cursor", key, Lang(true)), zh);
        }
        let dir = tempfile::tempdir().unwrap();
        let mut form = Form::new(&dir.path().join("settings.toml"));
        let path = &["mouse", "cursor"];
        form.edit(path, Some("text".into()));
        assert_eq!(form.draft().validate().unwrap().mouse.cursor, "text");
        form.edit(path, None);
        assert_eq!(form.draft().validate().unwrap().mouse.cursor, "default");
    }

    #[test]
    fn mouse_click_actions_share_localized_choices_and_reset_to_distinct_defaults() {
        for field in ["mouse.right_click", "mouse.middle_click"] {
            assert_eq!(config::choices(field), ["paste", "menu", "none"]);
            for (key, en, zh) in [
                ("paste", "Paste", "貼上"),
                ("menu", "Menu", "選單"),
                ("none", "No action", "無動作"),
            ] {
                assert_eq!(option_label(field, key, Lang(false)), en);
                assert_eq!(option_label(field, key, Lang(true)), zh);
            }
        }
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.toml");
        let mut form = Form::new(&path);
        let right = &["mouse", "right_click"];
        let middle = &["mouse", "middle_click"];
        form.edit(right, Some("none".into()));
        form.edit(middle, Some("menu".into()));
        let saved = form.save(Lang(true)).unwrap().mouse;
        assert_eq!(saved.right_click, "none");
        assert_eq!(saved.middle_click, "menu");
        let mut form = Form::new(&path);
        assert_eq!(form.draft().validate().unwrap().mouse, saved);
        form.edit(right, None);
        form.edit(middle, None);
        let reset = form.draft().validate().unwrap().mouse;
        assert_eq!(reset.right_click, "menu");
        assert_eq!(reset.middle_click, "paste");
    }

    #[test]
    fn mouse_buttons_can_be_kept_and_reset_independently() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.toml");
        let mut form = Form::new(&path);
        let right = &["mouse", "keep_right_click"];
        let middle = &["mouse", "keep_middle_click"];
        let buttons = |form: &Form| {
            let mouse = form.draft().validate().unwrap().mouse;
            (mouse.keep_right_click, mouse.keep_middle_click)
        };
        assert_eq!(buttons(&form), (false, false));
        form.edit(right, Some(true.into()));
        assert_eq!(buttons(&form), (true, false));
        form.edit(middle, Some(true.into()));
        assert_eq!(buttons(&form), (true, true));
        form.edit(right, None);
        assert_eq!(buttons(&form), (false, true));
        form.edit(middle, None);
        assert_eq!(buttons(&form), (false, false));
    }

    #[test]
    fn every_default_has_a_bilingual_control() {
        fn visit(name: &str, v: &Value) {
            if let Some(t) = v.as_table() {
                for (k, v) in t {
                    visit(&format!("{name}.{k}"), v)
                }
            } else if let Some(k) = name.strip_prefix("keys.")
                && (v.is_str() || v.is_array())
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
    fn close_prompts_keep_the_draft_by_default_in_both_languages() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.toml");
        let c = Config::safe();
        for l in [Lang(false), Lang(true)] {
            assert_ne!(
                ClosePrompt::Settings.question(l),
                ClosePrompt::TerminalClosed.question(l)
            );
            for prompt in [ClosePrompt::Settings, ClosePrompt::TerminalClosed] {
                for key in [egui::Key::Enter, egui::Key::Escape, egui::Key::S] {
                    let ctx = egui::Context::default();
                    let mut form = Form::new(&path);
                    form.modify_for_test();
                    form.close_prompt = Some(prompt);
                    let _ = ctx.run(Default::default(), |ctx| {
                        assert!(matches!(form.show(ctx, &c, &path, l), Action::None));
                    });
                    let mut input = egui::RawInput::default();
                    if key == egui::Key::S {
                        input.modifiers = egui::Modifiers::CTRL;
                    }
                    input.events.push(egui::Event::Key {
                        key,
                        physical_key: Some(key),
                        pressed: true,
                        repeat: false,
                        modifiers: input.modifiers,
                    });
                    let mut action = Action::None;
                    let _ = ctx.run(input, |ctx| action = form.show(ctx, &c, &path, l));
                    if key == egui::Key::S {
                        assert!(matches!(action, Action::Save));
                    } else {
                        assert!(matches!(action, Action::Continue));
                    }
                    form.assert_draft();
                    assert!(!path.exists());
                }
            }
        }
    }

    #[test]
    fn recorded_keys_use_the_configuration_format() {
        let l = Lang(false);
        let (ctrl, alt, shift) = (Mods::CONTROL, Mods::ALT, Mods::SHIFT);
        for (key, mods, text) in [
            ("t", ctrl | shift, "Ctrl+Shift+T"),
            ("pageup", shift, "Shift+PageUp"),
            ("numpadadd", ctrl, "Ctrl+NumpadAdd"),
            ("comma", ctrl | alt | shift, "Ctrl+Alt+Shift+Comma"),
            ("tab", ctrl, "Ctrl+Tab"),
            ("f12", Mods::empty(), "F12"),
        ] {
            let found = recorded(key, mods, l).unwrap();
            assert_eq!(found, text);
            assert_eq!(
                config::chord(&found),
                config::chord(&crate::input::chord(key, mods))
            );
        }
        for (key, mods) in [
            ("a", Mods::empty()),
            ("a", shift),
            ("f", Mods::empty()),
            ("equal", shift),
            ("tab", shift),
            ("up", Mods::empty()),
            ("space", ctrl),
            ("f13", ctrl),
            ("escape", ctrl),
            ("enter", ctrl),
            ("", ctrl),
            ("t", ctrl | Mods::SUPER),
        ] {
            assert!(recorded(key, mods, l).is_err(), "{key}");
        }
    }

    #[test]
    fn recording_changes_only_its_own_key_and_can_be_cancelled() {
        let dir = tempfile::tempdir().unwrap();
        let mut form = Form::new(&dir.path().join("settings.toml"));
        let start = |form: &mut Form, path: &[&str], index| {
            form.recording = Some(Recording {
                path: path.iter().map(|s| s.to_string()).collect(),
                index,
                problem: None,
            })
        };
        let l = Lang(false);
        start(&mut form, &["keys", "copy"], 1);
        form.record("controlleft", Mods::CONTROL, l);
        form.record("escape", Mods::empty(), l);
        assert!(!form.recording() && !form.modified());
        start(&mut form, &["keys", "copy"], 1);
        form.record("j", Mods::empty(), l);
        assert!(form.recording() && !form.modified());
        assert!(form.recording.as_ref().unwrap().problem.is_some());
        form.record("j", Mods::CONTROL, l);
        assert!(!form.recording() && form.modified());
        let keys = |form: &Form, path: &[&str]| keys_of(form.draft().get(path));
        assert_eq!(keys(&form, &["keys", "copy"]), ["Ctrl+Shift+C", "Ctrl+J"]);
        // An unbound action has no value to replace yet.
        start(&mut form, &["keys", "about"], 0);
        form.record("f8", Mods::empty(), l);
        start(&mut form, &["keys", "select_tab", "11"], 0);
        form.record("1", Mods::ALT | Mods::SHIFT, l);
        let c = form.draft().validate().unwrap();
        assert_eq!(c.bindings["f8"], "about");
        assert_eq!(c.bindings["alt+shift+1"], "select_tab.11");
        // A key in use is reported like a typed one.
        start(&mut form, &["keys", "search"], 0);
        form.record("j", Mods::CONTROL, l);
        assert!(form.validation.as_ref().unwrap().contains("Ctrl+J"));
    }

    #[test]
    fn escape_leaves_a_list_or_search_before_the_window() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.toml");
        let c = Config::safe();
        let ctx = egui::Context::default();
        let mut form = Form::new(&path);
        let run = |form: &mut Form, events: Vec<egui::Event>| {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(960., 620.),
                )),
                events,
                ..Default::default()
            };
            let mut action = Action::None;
            let _ = ctx.run(input, |ctx| action = form.show(ctx, &c, &path, Lang(false)));
            action
        };
        let escape = || {
            vec![egui::Event::Key {
                key: egui::Key::Escape,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Default::default(),
            }]
        };
        let pos = egui::pos2(650., 124.);
        let button = |pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        run(&mut form, vec![]);
        run(&mut form, vec![egui::Event::PointerMoved(pos)]);
        run(&mut form, vec![button(true)]);
        run(&mut form, vec![button(false)]);
        assert!(egui::Popup::is_any_open(&ctx));
        assert!(matches!(run(&mut form, escape()), Action::None));
        assert!(!egui::Popup::is_any_open(&ctx));
        form.key_query = "copy".into();
        assert!(matches!(run(&mut form, escape()), Action::None));
        assert!(form.key_query.is_empty());
        assert!(matches!(run(&mut form, escape()), Action::Close));
    }

    #[test]
    fn the_font_list_keeps_the_draft_and_survives_pages_and_reloads() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.toml");
        let original = "# Mine\n[font]\nfamily = \"Not Installed\" # keep\nsize = 13.0\n";
        std::fs::write(&path, original).unwrap();
        let c = Config::safe();
        let ctx = egui::Context::default();
        let mut form = Form::new(&path);
        let mut reads = 0;
        let mut run = |form: &mut Form, events: Vec<egui::Event>| {
            let size = egui::vec2(960., 620.);
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
                events,
                ..Default::default()
            };
            let mut action = Action::None;
            let _ = ctx.run(input, |ctx| {
                action = form.show(ctx, &c, &path, Lang(false));
                form.fonts.load(ctx, || {
                    reads += 1;
                    vec!["First".into(), "Second".into()]
                });
            });
            (action, reads)
        };
        let key = |key| egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Default::default(),
        };
        let field = egui::Id::new("font.family");
        let family = |form: &Form| {
            let value = form.draft().get(&["font", "family"]);
            value.and_then(Value::as_str).map(String::from)
        };
        fn open(
            ctx: &egui::Context,
            form: &mut Form,
            name: &str,
            mut run: impl FnMut(&mut Form, Vec<egui::Event>),
            down: egui::Event,
        ) {
            ctx.memory_mut(|m| m.request_focus(egui::Id::new(name)));
            for events in [vec![], vec![down], vec![]] {
                run(form, events);
            }
            assert!(egui::Popup::is_any_open(ctx));
        }
        let down = || key(egui::Key::ArrowDown);
        form.page = PAGES.iter().position(|p| p.0 == "Font & cursor").unwrap();
        for _ in 0..3 {
            assert_eq!(
                run(&mut form, vec![]).1,
                0,
                "opening the page reads no names"
            );
        }
        open(&ctx, &mut form, "font.family", |f, e| _ = run(f, e), down());
        run(&mut form, vec![egui::Event::Text("sec".into())]);
        assert!(!form.modified());
        // Escape leaves the list, then the window. Nothing was chosen or written.
        assert!(matches!(
            run(&mut form, vec![key(egui::Key::Escape)]).0,
            Action::None
        ));
        assert!(ctx.memory(|m| m.has_focus(field)));
        assert!(!form.modified());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), original);
        // Another setting leaves the unlisted name alone.
        form.edit(&["cursor", "blink"], Some(true.into()));
        form.save(Lang(false)).unwrap();
        let saved = std::fs::read_to_string(&path).unwrap();
        assert!(saved.starts_with(original), "{saved}");
        // The same list serves after a page change and a reload from disk.
        open(&ctx, &mut form, "font.family", |f, e| _ = run(f, e), down());
        form.page = 0;
        run(&mut form, vec![]);
        run(&mut form, vec![]);
        assert!(!egui::Popup::is_any_open(&ctx));
        form.reload(&path, Lang(false));
        form.page = PAGES.iter().position(|p| p.0 == "Font & cursor").unwrap();
        run(&mut form, vec![]);
        open(&ctx, &mut form, "font.family", |f, e| _ = run(f, e), down());
        run(&mut form, vec![egui::Event::Text("sec".into())]);
        assert_eq!(
            run(&mut form, vec![key(egui::Key::Enter)]).1,
            1,
            "read once"
        );
        assert!(form.modified());
        assert_eq!(family(&form).as_deref(), Some("Second"));
        assert_eq!(
            form.save(Lang(false)).unwrap().font.family.as_deref(),
            Some("Second")
        );
        form.edit(&["font", "family"], None);
        assert_eq!(family(&form), None);
        assert_eq!(form.save(Lang(false)).unwrap().font.family, None);
        assert!(!std::fs::read_to_string(&path).unwrap().contains("family"));
        // The emoji font uses the names already read. Empty means no preference.
        let emoji = "font.emoji_family";
        open(&ctx, &mut form, emoji, |f, e| _ = run(f, e), down());
        run(&mut form, vec![egui::Event::Text("sec".into())]);
        assert_eq!(run(&mut form, vec![key(egui::Key::Enter)]).1, 1);
        let font = form.save(Lang(false)).unwrap().font;
        assert_eq!(font.emoji_family.as_deref(), Some("Second"));
        assert_eq!(font.family, None);
        form.edit(&["font", "emoji_family"], None);
        assert_eq!(form.save(Lang(false)).unwrap().font.emoji_family, None);
        assert!(matches!(
            run(&mut form, vec![key(egui::Key::Escape)]).0,
            Action::Close
        ));
    }

    #[test]
    fn fallback_order_is_saved_as_shown_and_reset_to_the_default() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.toml");
        let list = |names: &[&str]| Value::Array(names.iter().map(|s| Value::from(*s)).collect());
        let key = &["font", "fallback"];
        std::fs::write(
            &path,
            "[font]\nfallback = ['B', 'A', 'B', 'Missing'] # mine\n",
        )
        .unwrap();
        let mut form = Form::new(&path);
        form.edit(&["cursor", "blink"], Some(true.into()));
        // Repeated and unknown names are the user's choice.
        let names = form.save(Lang(false)).unwrap().font.fallback;
        assert_eq!(names, ["B", "A", "B", "Missing"]);
        assert!(std::fs::read_to_string(&path).unwrap().contains("# mine"));
        form.edit(key, Some(list(&["A", "B"])));
        form.save(Lang(false)).unwrap();
        let mut form = Form::new(&path);
        assert_eq!(form.draft().get(key), Some(&list(&["A", "B"])));
        // An emptied list is saved. A reset removes the key.
        form.edit(key, Some(list(&[])));
        assert!(form.save(Lang(false)).unwrap().font.fallback.is_empty());
        assert!(form.draft().overridden(key));
        form.edit(key, None);
        assert_eq!(
            form.save(Lang(false)).unwrap().font.fallback,
            Config::safe().font.fallback
        );
        assert!(!std::fs::read_to_string(&path).unwrap().contains("fallback"));
    }

    #[test]
    fn shortcuts_are_grouped_once_and_found_by_title_name_or_key() {
        let grouped: Vec<&str> = KEY_GROUPS.iter().flat_map(|g| g.2.split(' ')).collect();
        for (key, value) in config::defaults()["keys"].as_table().unwrap() {
            let count = grouped.iter().filter(|k| *k == key).count();
            let expected = value.is_str() || value.is_array();
            assert_eq!(count, usize::from(expected), "{key}");
        }
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.toml");
        std::fs::write(&path, "[profiles.dev]\nprogram='sh'").unwrap();
        let mut form = Form::new(&path);
        let c = Config::safe();
        let mut find = |query: &str| {
            form.key_query = query.into();
            let groups = form.key_rows(&c, Lang(false));
            form.find_keys(&groups);
            let found = form.key_found.clone().unwrap_or_default();
            found.iter().map(|p| p[1..].join(".")).collect::<Vec<_>>()
        };
        assert_eq!(find("  "), [""; 0]);
        assert_eq!(find("ANSI"), ["copy_ansi"]);
        assert_eq!(find("重設字級"), ["zoom_reset"]);
        assert_eq!(find("tab_list"), ["tab_list"]);
        let sync = ["sync_input", "sync_off", "sync_all", "sync_selected"];
        assert_eq!(find("sync_"), sync);
        assert_eq!(find("複製輸入"), sync);
        assert_eq!(find("copy input to selected"), ["sync_selected"]);
        assert_eq!(find("shift+ctrl+f"), ["search"]);
        assert_eq!(find("ctrl+="), ["zoom_in"]);
        assert_eq!(find("tab 19"), ["select_tab.19"]);
        assert_eq!(find("dev"), ["new_tab_profile.dev"]);
        assert_eq!(find("no such action"), [""; 0]);
        // Changing the key that was searched for keeps its row until the next search.
        assert_eq!(find("ctrl+shift+k"), ["clear_scrollback"]);
        form.edit(&["keys", "clear_scrollback"], Some("F4".into()));
        assert_eq!(form.key_found.as_ref().unwrap().len(), 1);
        form.edit(&["keys", "enable_tab_numbers"], Some(false.into()));
        assert!(!form.applies("keys.select_tab.3") && form.applies("keys.search"));
    }

    #[test]
    fn sections_start_at_existing_fields_and_disabled_rows_ignore_input() {
        for (i, (key, en, zh)) in SECTIONS.iter().enumerate() {
            assert!(
                PAGES.iter().any(|p| p.2.iter().any(|f| f.0 == *key)),
                "{key}"
            );
            assert!(!en.is_empty() && !zh.is_empty());
            assert!(SECTIONS[..i].iter().all(|s| s.0 != *key));
        }
        for (i, (key, en, zh)) in HELP.iter().enumerate() {
            assert!(
                PAGES.iter().any(|p| p.2.iter().any(|f| f.0 == *key)),
                "{key}"
            );
            assert!(!en.is_empty() && !zh.is_empty());
            assert!(HELP[..i].iter().all(|h| h.0 != *key));
        }
        // Click where the checkbox or drag value is, in both layouts.
        let dir = tempfile::tempdir().unwrap();
        let mut form = Form::new(&dir.path().join("settings.toml"));
        for (width, x) in [(700., 310.), (400., 10.)] {
            for (side, enabled) in [("top", false), ("left", true)] {
                form.edit(&["tabs", "position"], Some(side.into()));
                let ctx = egui::Context::default();
                let mut hit = None;
                for frame in 0..2 {
                    let mut input = egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(
                            egui::Pos2::ZERO,
                            egui::vec2(width, 300.),
                        )),
                        ..Default::default()
                    };
                    if frame == 1 {
                        let y = if width >= TWO_COLUMNS { 20. } else { 45. };
                        input
                            .events
                            .push(egui::Event::PointerMoved(egui::pos2(x, y)));
                    }
                    let _ = ctx.run(input, |ctx| {
                        let frame = egui::Frame::NONE;
                        egui::CentralPanel::default().frame(frame).show(ctx, |ui| {
                            form.row(ui, &["tabs", "vertical_width"], "Width", Lang(false));
                        });
                        hit = Some(ctx.output(|o| o.cursor_icon));
                    });
                }
                let drag = hit == Some(egui::CursorIcon::ResizeHorizontal);
                assert_eq!(drag, enabled, "{width} {side}");
            }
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
        form.edit(
            &["keys", "paste"],
            Some(Value::Array(vec!["F6".into(), "Shift+Insert".into()])),
        );
        assert!(form.validation.is_none());
        assert_eq!(form.draft().validate().unwrap().bindings["f6"], "paste");
        assert!(
            form.draft()
                .text()
                .contains(r#"paste = ["F6", "Shift+Insert"]"#)
        );
        form.edit(&["keys", "copy"], Some("Ctrl+Shift+F".into()));
        assert!(form.validation.as_ref().unwrap().contains("search"));
        for l in [Lang(false), Lang(true)] {
            for (i, page) in PAGES.iter().enumerate() {
                form.page = i;
                let tabs = if page.0 == APPEARANCE {
                    APPEARANCE_TABS.len()
                } else {
                    1
                };
                for tab in 0..tabs {
                    form.tab = tab;
                    let out = ctx.run(Default::default(), |ctx| {
                        assert!(matches!(form.show(ctx, &c, &path, l), Action::None));
                    });
                    assert!(!out.shapes.is_empty());
                }
            }
        }
        assert!(!path.exists());
    }

    #[test]
    fn only_the_terminal_can_follow_the_interface() {
        let ui = config::choices("ui.theme");
        let terminal = config::choices("terminal.theme");
        let (system, schemes) = ui.split_first().unwrap();
        assert_eq!((*system, schemes.len()), (scheme::SYSTEM, 6));
        assert_eq!(terminal.split_first(), Some((&scheme::FOLLOW_UI, schemes)));
        assert_eq!(option_label("ui.theme", system, Lang(true)), "跟隨系統");
        assert_eq!(
            option_label("terminal.theme", scheme::FOLLOW_UI, Lang(false)),
            "Follow interface"
        );
        assert_eq!(
            option_label("terminal.theme", scheme::FOLLOW_UI, Lang(true)),
            "跟隨介面"
        );
    }

    #[test]
    fn preview_matches_the_saved_pair_after_switching_and_resetting_colors() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.toml");
        let mut form = Form::new(&path);
        let (ui, terminal) = form.preview_colors().unwrap();
        assert!(!ui.dark);
        assert_eq!(terminal, scheme::get("aconsole-dark").unwrap().colors);

        form.edit(&["terminal", "theme"], Some("graphite".into()));
        let graphite = scheme::get("graphite").unwrap().colors;
        assert_eq!(form.preview_colors(), Some((ui, graphite)));
        form.set_ui_color("bar", Some([10, 20, 30]));
        form.edit(
            &["colors", "background"],
            Some(Value::try_from([1, 2, 3]).unwrap()),
        );
        form.edit(&["terminal", "theme"], Some("follow-ui".into()));
        form.edit(&["ui", "theme"], Some("paper".into()));
        let paper = scheme::get("paper").unwrap().colors;
        let (custom, terminal) = form.preview_colors().unwrap();
        assert_eq!(custom.bar, [10, 20, 30]);
        assert_eq!(
            terminal,
            config::Colors {
                background: [1, 2, 3],
                ..paper
            }
        );
        assert!(!path.exists());

        form.edit(&["colors", "background"], None);
        assert_eq!(form.preview_colors(), Some((custom, paper)));
        form.set_ui_color("bar", None);
        let (automatic, terminal) = form.preview_colors().unwrap();
        assert_ne!(automatic.bar, custom.bar);
        assert_eq!(terminal, paper);
        let saved = form.save(Lang(false)).unwrap();
        assert_eq!(saved.terminal.theme, scheme::FOLLOW_UI);
        assert_eq!(
            Form::new(&path).preview_colors(),
            Some((Theme::new(&saved.ui), saved.colors))
        );
    }

    #[test]
    fn interface_swatches_follow_draft_edits_and_reset_to_the_current_scheme() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.toml");
        std::fs::write(
            &path,
            "[colors]\nforeground=[255,255,255]\nbackground=[0,0,0]",
        )
        .unwrap();
        let mut form = Form::new(&path);
        form.edit(&["ui", "theme"], Some("aconsole-light".into()));
        let light = form.automatic_colors();
        let palette = scheme::get("aconsole-light").unwrap().colors;
        assert_eq!(
            theme_color(&light, [0; 3], "foreground"),
            palette.foreground
        );
        assert_eq!(
            theme_color(&light, [0; 3], "background"),
            palette.background
        );
        assert_eq!(theme_color(&light, [0; 3], "window_border"), [96; 3]);
        assert_eq!(
            theme_color(&light, [0; 3], "unfocused_window_border"),
            [56; 3]
        );
        assert!(!light.dark);

        form.set_ui_color("foreground", Some([220; 3]));
        form.set_ui_color("background", Some([30; 3]));
        let custom = form.automatic_colors();
        assert!(custom.dark);
        assert_eq!(custom.border, mix([30; 3], [220; 3], 0.2));
        form.edit(&["ui", "colors", "accent"], Some("invalid".into()));
        assert!(form.validation.is_some());
        assert_eq!(form.automatic_colors(), custom);
        assert!(form.save(Lang(true)).is_none());
        form.set_ui_color("accent", None);
        let saved = form.save(Lang(true)).unwrap();
        assert_eq!(Theme::new(&saved.ui), custom);
        assert_eq!(
            (saved.colors.foreground, saved.colors.background),
            ([255; 3], [0; 3])
        );

        let mut form = Form::new(&path);
        form.edit(&["ui", "theme"], Some("paper".into()));
        form.set_ui_color("foreground", None);
        let paper = scheme::get("paper").unwrap().colors;
        let partial = form.automatic_colors();
        assert_eq!((partial.fg, partial.bg), (paper.foreground, [30; 3]));
        form.set_ui_color("background", None);
        let reset = form.save(Lang(true)).unwrap();
        assert_eq!(reset.ui.colors, config::UiColors::default());
        assert_eq!(Theme::new(&reset.ui).bg, paper.background);
        assert_eq!(reset.colors.background, [0; 3]);
        assert!(!form.draft().overridden(&["ui", "colors"]));
    }

    #[test]
    fn interface_colors_save_only_what_was_set() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.toml");
        let mut form = Form::new(&path);
        form.set_ui_color("accent", Some([1, 2, 3]));
        form.set_ui_color("bar", Some([4, 5, 6]));
        form.set_ui_color("bar", None);
        let c = form.save(Lang(false)).unwrap();
        assert_eq!(
            (c.ui.colors.accent, c.ui.colors.bar),
            (Some([1, 2, 3]), None)
        );
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("accent") && !text.contains("bar") && !text.contains("foreground"));
        form.set_ui_color("accent", None);
        form.save(Lang(false)).unwrap();
        assert!(!std::fs::read_to_string(&path).unwrap().contains("colors"));
    }

    #[test]
    fn apply_advances_the_revision_without_resetting_the_page() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.toml");
        let mut form = Form::new(&path);
        form.page = PAGES.iter().position(|p| p.0 == APPEARANCE).unwrap();
        form.tab = 2;
        form.set_ui_color("accent", Some([1, 2, 3]));
        form.error = Some("previous failure".into());
        form.external = true;
        let first = form.save(Lang(false)).unwrap();
        assert_eq!(first.ui.colors.accent, Some([1, 2, 3]));
        assert!(form.state == EditState::Applied);
        assert!(!form.external && form.error.is_none());
        assert_eq!((PAGES[form.page].0, form.tab), (APPEARANCE, 2));

        form.set_ui_color("accent", Some([4, 5, 6]));
        assert!(form.state == EditState::Modified);
        let second = form.save(Lang(true)).unwrap();
        assert_eq!(second.ui.colors.accent, Some([4, 5, 6]));
        form.set_ui_color("accent", None);
        drop(form);
        assert_eq!(Config::load(&path).unwrap(), second);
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
        assert!(form.external && form.state == EditState::Modified);
        form.reload(&path, Lang(false));
        assert_eq!(form.draft().validate().unwrap().ui.language, "en");
        assert!(form.state == EditState::Clean && !form.external);
        form.edit(&["ui", "language"], Some("zh-TW".into()));
        std::fs::write(&path, "[ui").unwrap();
        form.reload(&path, Lang(true));
        assert!(form.state == EditState::Modified && form.error.is_some());
        assert_eq!(form.draft().validate().unwrap().ui.language, "zh-TW");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "[ui");
    }
}
