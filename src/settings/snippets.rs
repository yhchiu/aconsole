//! Snippets live in the settings process. Only the current draft owns a body.
use super::*;
use aconsole::snippets::{
    self, Entry, Library,
    sequence::{NAMES, Sequence},
};
use egui::{TextBuffer, TextEdit, Ui};
use std::path::Path;

pub const PAGE: &str = "Code Snippets";

#[derive(Default)]
pub struct Page {
    library: Option<Library>,
    selected: Option<usize>,
    entry: Entry,
    text: String,
    pub dirty: bool,
    remove: bool,
    error: Option<String>,
    mods: [bool; 3],
    generation: u64,
    offset: usize,
}

impl Page {
    pub fn open(path: &Path, l: Lang) -> Self {
        let mut page = Self::default();
        match Library::open(path) {
            Ok(lib) => page.library = Some(lib),
            Err(err) => page.error = Some(err.message(l).into()),
        }
        page
    }
    fn replace(&mut self, at: Option<usize>, entry: Entry, text: String) {
        self.entry = entry;
        self.selected = at;
        self.text = text;
        self.offset = 0;
        self.generation += 1;
        self.dirty = false;
        self.remove = false;
        self.error = None;
        self.mods = [false; 3];
    }
    fn select(&mut self, at: Option<usize>, l: Lang) {
        if let Some(i) = at
            && let Some(lib) = &self.library
        {
            match lib.body(i) {
                Ok(text) => self.replace(at, lib.items()[i].clone(), text),
                Err(err) => self.error = Some(err.message(l).into()),
            }
        } else {
            self.replace(None, Entry::default(), String::new())
        }
    }
    pub fn import_selection(&mut self, text: String, l: Lang) {
        if self.dirty {
            self.error = Some(
                l.tr(
                    "Save or discard the current snippet first",
                    "請先儲存或捨棄目前的片段",
                )
                .into(),
            );
            return;
        }
        self.replace(None, Entry::default(), text);
        self.dirty = true;
    }
    pub fn save(&mut self, l: Lang) -> Result<(), String> {
        if !self.dirty {
            return Ok(());
        }
        if self.entry.name.trim().is_empty() {
            return Err(l.tr("Enter a name", "請輸入名稱").into());
        }
        Sequence::parse(self.text.clone(), self.entry.special).map_err(|e| e.message(l))?;
        let lib = self
            .library
            .as_mut()
            .ok_or_else(|| snippets::Error::File.message(l).to_owned())?;
        let i = lib
            .save(self.selected, self.entry.clone(), &self.text)
            .map_err(|e| e.message(l).to_owned())?;
        self.entry = lib.items()[i].clone();
        self.selected = Some(i);
        self.error = None;
        self.dirty = false;
        Ok(())
    }
    fn reorder(&mut self, i: usize, j: usize, l: Lang) {
        if let Some(lib) = self.library.as_mut() {
            match lib.swap(i, j) {
                Ok(()) => self.selected = Some(j),
                Err(e) => self.error = Some(e.message(l).into()),
            }
        }
    }
    fn list(&mut self, ui: &mut Ui, l: Lang) {
        let Some(lib) = &self.library else { return };
        let n = lib.items().len();
        let mut choice = None;
        ui.add_enabled_ui(!self.dirty, |ui| {
            if n != 0 {
                let row = ui.spacing().interact_size.y;
                egui::ScrollArea::vertical()
                    .id_salt("snippet-list")
                    .max_height(112.)
                    .auto_shrink([false, true])
                    .show_rows(ui, row, n, |ui, rows| {
                        for i in rows {
                            let label = lib.items()[i].label();
                            if ui
                                .add_sized(
                                    [ui.available_width(), row],
                                    egui::Button::selectable(self.selected == Some(i), label)
                                        .truncate()
                                        .right_text(""),
                                )
                                .clicked()
                            {
                                choice = Some(i);
                            }
                        }
                    });
            }
        });
        if let Some(i) = choice {
            self.select(Some(i), l)
        }
        ui.horizontal_wrapped(|ui| {
            if ui
                .add_enabled(!self.dirty, egui::Button::new(l.tr("+ New", "＋ 新增")))
                .clicked()
            {
                self.select(None, l)
            }
            if let Some(i) = self.selected {
                if ui
                    .add_enabled(
                        !self.dirty && i > 0,
                        egui::Button::new(l.tr("Move up", "上移")),
                    )
                    .clicked()
                {
                    self.reorder(i, i - 1, l)
                }
                if ui
                    .add_enabled(
                        !self.dirty && i + 1 < n,
                        egui::Button::new(l.tr("Move down", "下移")),
                    )
                    .clicked()
                {
                    self.reorder(i, i + 1, l)
                }
                if ui
                    .add_enabled(!self.dirty, egui::Button::new(l.tr("Delete…", "刪除…")))
                    .clicked()
                {
                    self.remove = true
                }
            }
        });
        if self.remove
            && let Some(i) = self.selected
        {
            ui.horizontal(|ui| {
                ui.label(l.tr("Delete this snippet?", "刪除此片段？"));
                if ui.button(l.tr("Cancel", "取消")).clicked() {
                    self.remove = false
                }
                if ui.button(l.tr("Delete", "刪除")).clicked() {
                    match self.library.as_mut().unwrap().delete(i) {
                        Ok(()) => self.select(None, l),
                        Err(e) => self.error = Some(e.message(l).into()),
                    }
                }
            });
        }
    }
    fn toggle(&mut self) {
        if self.entry.special {
            self.entry.confirm = true
        }
        self.dirty = true;
    }
    fn key_menu(&mut self, ui: &mut Ui, l: Lang) -> Option<String> {
        let mut result = None;
        egui::ComboBox::from_id_salt("key-menu")
            .selected_text(l.tr("Insert special key", "插入特殊鍵"))
            .width(175.)
            .height(360.)
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .show_ui(ui, |ui| {
                ui.horizontal(|ui| {
                    for (m, label) in self.mods.iter_mut().zip(["Ctrl", "Alt", "Shift"]) {
                        ui.checkbox(m, label);
                    }
                });
                ui.separator();
                let mut choose = |ui: &mut Ui, k: &str| {
                    if ui.button(k).clicked() {
                        let mut token = String::from("{");
                        for (m, label) in self.mods.iter().zip(["Ctrl+", "Alt+", "Shift+"]) {
                            if *m {
                                token.push_str(label)
                            }
                        }
                        token.push_str(k);
                        token.push('}');
                        result = Some(token);
                        ui.close();
                    }
                };
                for group in [&NAMES[..4], &NAMES[4..8], &NAMES[8..14], &NAMES[14..]] {
                    ui.horizontal_wrapped(|ui| {
                        ui.set_max_width(340.);
                        for k in group {
                            choose(ui, k)
                        }
                    });
                }
                if self.mods.contains(&true) {
                    ui.horizontal_wrapped(|ui| {
                        ui.set_max_width(340.);
                        for ch in 'A'..='Z' {
                            choose(ui, &ch.to_string())
                        }
                    });
                }
            });
        result
    }
    fn body(&mut self, ui: &mut Ui, insert: Option<String>, l: Lang) {
        // Never lay out a multi-megabyte file in a single egui text widget.
        const PAGE_BYTES: usize = 16384;
        let start = self.offset;
        let end = self
            .text
            .floor_char_boundary((start + PAGE_BYTES).min(self.text.len()));
        let mut part = self.text[start..end].to_owned();
        let id = ui.make_persistent_id(("body", self.generation, start));
        let mut state = TextEdit::load_state(ui.ctx(), id).unwrap_or_default();
        let mut changed = false;
        if let Some(token) = insert {
            let len = part.chars().count();
            let range = state
                .cursor
                .char_range()
                .map(|r| r.as_sorted_char_range())
                .unwrap_or(len..len);
            let pos = range.start.min(len);
            part.delete_char_range(pos..range.end.min(len));
            let count = part.insert_text(&token, pos);
            let cursor = egui::text::CCursor::new(pos + count);
            state
                .cursor
                .set_char_range(Some(egui::text::CCursorRange::one(cursor)));
            TextEdit::store_state(ui.ctx(), id, state);
            ui.memory_mut(|m| m.request_focus(id));
            changed = true;
        }
        egui::ScrollArea::vertical()
            .id_salt(id)
            .max_height(170.)
            .show(ui, |ui| {
                changed |= ui
                    .add(
                        TextEdit::multiline(&mut part)
                            .id(id)
                            .desired_width(f32::INFINITY)
                            .desired_rows(5)
                            .font(egui::TextStyle::Monospace),
                    )
                    .changed();
            });
        if changed {
            if self.text.len() - (end - start) + part.len() <= snippets::BODY_LIMIT {
                self.text.replace_range(start..end, &part);
                self.dirty = true;
            } else {
                self.error = Some(l.tr("Over 8 MiB", "超過 8 MiB").into())
            }
        }
        if self.text.len() > PAGE_BYTES || start != 0 {
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(start > 0, egui::Button::new(l.tr("Previous", "上一段")))
                    .clicked()
                {
                    self.offset = self
                        .text
                        .ceil_char_boundary(start.saturating_sub(PAGE_BYTES))
                }
                let next = self
                    .text
                    .floor_char_boundary((start + PAGE_BYTES).min(self.text.len()));
                ui.label(format!("{}–{} / {} B", start, next, self.text.len()));
                if ui
                    .add_enabled(
                        next < self.text.len(),
                        egui::Button::new(l.tr("Next", "下一段")),
                    )
                    .clicked()
                {
                    self.offset = next
                }
            });
        }
    }
    pub fn show(&mut self, ui: &mut Ui, l: Lang) {
        self.list(ui, l);
        if let Some(e) = &self.error {
            ui.colored_label(ui.visuals().error_fg_color, e);
        }
        if self.library.is_none() {
            return;
        }
        ui.separator();
        ui.add_enabled_ui(!self.remove, |ui| {
            egui::Grid::new("snippet-fields")
                .num_columns(2)
                .show(ui, |ui| {
                    for (name, value) in [
                        (l.tr("Name", "名稱"), &mut self.entry.name),
                        (l.tr("Category", "分類"), &mut self.entry.category),
                    ] {
                        ui.label(name);
                        self.dirty |= ui
                            .add(
                                TextEdit::singleline(value)
                                    .char_limit(85)
                                    .desired_width(300.),
                            )
                            .changed();
                        ui.end_row();
                    }
                });
            let mut insert = None;
            ui.horizontal_wrapped(|ui| {
                if ui
                    .checkbox(
                        &mut self.entry.special,
                        l.tr("Enable special keys", "啟用特殊鍵解析"),
                    )
                    .changed()
                {
                    self.toggle()
                }
                self.dirty |= ui
                    .checkbox(
                        &mut self.entry.confirm,
                        l.tr("Confirm before sending", "傳送前確認"),
                    )
                    .changed();
                ui.add_enabled_ui(self.entry.special, |ui| insert = self.key_menu(ui, l));
            });
            if self.entry.special {
                ui.small(l.tr(
                    "Use {{Enter}} for literal {Enter}. Keys and line breaks can run commands.",
                    "{{Enter}} 表示原文 {Enter}。按鍵與換行可能執行命令。",
                ));
            }
            self.body(ui, insert, l);
            ui.horizontal_wrapped(|ui| {
                if ui
                    .add_enabled(
                        self.dirty,
                        egui::Button::new(l.tr("Save snippet", "儲存片段")),
                    )
                    .clicked()
                    && let Err(err) = self.save(l)
                {
                    self.error = Some(err)
                }
                if ui
                    .add_enabled(
                        self.dirty,
                        egui::Button::new(l.tr("Discard edits", "取消編輯")),
                    )
                    .clicked()
                {
                    self.select(self.selected, l)
                }
                if self.dirty {
                    ui.label(l.tr("Unsaved", "尚未儲存"));
                }
            });
        });
    }
}

#[test]
fn saving_and_discarding_do_not_change_the_main_config() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("test.toml");
    let l = Lang(false);
    let mut page = Page::open(&path, l);
    page.import_selection("中文{Enter}".into(), l);
    page.entry.name = "Example".into();
    assert!(!page.entry.special);
    page.entry.special = true;
    page.toggle();
    assert!(page.entry.confirm);
    page.save(l).unwrap();
    page.text.push('{');
    page.dirty = true;
    assert!(page.save(l).is_err());
    page.select(Some(0), l);
    assert_eq!(page.text, "中文{Enter}");
    assert!(!page.dirty && !path.exists());
}

fn transfer_path(config: &Path, pid: u32) -> PathBuf {
    snippets::directory(config).join(format!(".selection-{pid}"))
}

impl Settings {
    pub fn navigate(&mut self, target: Target, pid: Option<u32>) -> bool {
        let changed = self.form.navigate(target);
        if target != Target::Selection {
            return changed;
        }
        if let Some(pid) = pid {
            use std::io::Read;
            let file = transfer_path(&self.path, pid);
            let read = || -> std::io::Result<String> {
                if !std::fs::symlink_metadata(&file)?.is_file() {
                    return Err(std::io::ErrorKind::InvalidData.into());
                }
                let mut text = String::new();
                std::fs::File::open(&file)?
                    .take(snippets::BODY_LIMIT as u64 + 1)
                    .read_to_string(&mut text)?;
                if text.len() > snippets::BODY_LIMIT {
                    return Err(std::io::ErrorKind::InvalidData.into());
                }
                Ok(text)
            };
            let text = read();
            let _ = std::fs::remove_file(&file);
            match text {
                Ok(text) => self.form.import_selection(&self.path, self.lang, text),
                Err(_) => {
                    self.form.error = Some(
                        self.lang
                            .tr("Cannot read selection", "無法讀取選取文字")
                            .into(),
                    )
                }
            }
        }
        true
    }
}

// Publish only after writing the whole draft. Neither command lines nor
// clipboard carry the selection. The sender owns cleanup if launch fails.
fn transfer(config: &Path, text: &str) -> std::io::Result<tempfile::TempPath> {
    use std::io::Write;
    let dest = transfer_path(config, std::process::id());
    let dir = dest.parent().unwrap();
    std::fs::create_dir_all(dir)?;
    let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
    tmp.write_all(text.as_bytes())?;
    tmp.persist_noclobber(&dest).map_err(|e| e.error)?;
    tempfile::TempPath::try_from_path(dest)
}

pub struct Transfer {
    pending: Option<std::sync::mpsc::Receiver<std::io::Result<tempfile::TempPath>>>,
    file: Option<tempfile::TempPath>,
}
impl App {
    pub fn selection_snippet(&mut self) {
        if self.transfer.as_ref().is_some_and(|t| t.pending.is_some()) {
            return;
        }
        self.transfer = None;
        let colors = self.c.colors;
        let Ok(data) = copy::capture(&mut self.tab().screen, "copy_plain", "plain", colors) else {
            return self.toast_as(
                self.lang
                    .tr("Select up to 8 MiB of text", "請選取 8 MiB 以內的文字"),
                Tone::Error,
            );
        };
        let (tx, rx) = std::sync::mpsc::channel();
        let config = self.path.clone();
        let wake = self.wake.clone();
        self.transfer = Some(Box::new(Transfer {
            pending: Some(rx),
            file: None,
        }));
        std::thread::spawn(move || {
            let _ = tx.send(transfer(&config, &data.text));
            wake();
        });
    }
    pub fn transfer_events(&mut self) {
        let Some(t) = self.transfer.as_mut() else {
            return;
        };
        let Some(rx) = &t.pending else { return };
        match rx.try_recv() {
            Ok(Ok(path)) => {
                t.pending = None;
                t.file = Some(path);
                self.open_settings(Target::Selection);
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => (),
            _ => {
                self.transfer = None;
                self.toast_as(
                    self.lang.tr("Cannot prepare selection", "無法準備選取文字"),
                    Tone::Error,
                );
            }
        }
    }
}

#[test]
fn selection_handoff_is_consumed_once_and_never_saved_implicitly() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("test.toml");
    let mut editor = Settings::new(path.clone(), Config::safe(), Lang(false));
    let file = transfer(&path, "example").unwrap();
    assert!(editor.navigate(Target::Selection, Some(std::process::id())));
    assert!(!file.exists() && editor.form.modified());
    assert!(Library::open(&path).unwrap().items().is_empty());
}
