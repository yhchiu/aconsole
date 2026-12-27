//! Edit the main document without expanding inherited defaults or key bindings.
use crate::config::Config;
use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
};
use toml::Value;
use toml_edit::{DocumentMut, Item, Table};

#[derive(Debug)]
pub enum SaveError {
    Invalid(String),
    Changed,
    Io(io::Error),
}
impl From<io::Error> for SaveError {
    fn from(e: io::Error) -> Self {
        Self::Io(e)
    }
}

pub struct Draft {
    file: PathBuf,
    original: Option<String>,
    document: DocumentMut,
    fields: Value,
}

fn read(file: &Path) -> io::Result<Option<String>> {
    match fs::read_to_string(file) {
        Ok(s) => Ok(Some(s)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

// The config inode changes on every successful replacement. Lock a stable
// object instead. Never unlink the Windows sidecar while waiters may exist.
pub(crate) fn writer_lock(parent: &Path) -> io::Result<fs::File> {
    #[cfg(unix)]
    let lock = fs::File::open(parent)?;
    #[cfg(not(unix))]
    let lock = fs::File::options()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(parent.join(".aconsole-settings.lock"))?;
    lock.lock()?;
    Ok(lock)
}

impl Draft {
    pub fn open(file: &Path) -> Result<Self, String> {
        let original = read(file).map_err(|e| e.to_string())?;
        let text = original.as_deref().unwrap_or_default();
        let document = text
            .parse()
            .map_err(|e: toml_edit::TomlError| e.to_string())?;
        let fields = Self::resolve(text, file, original.is_some())?;
        Ok(Self {
            file: file.into(),
            original,
            document,
            fields,
        })
    }
    fn resolve(text: &str, file: &Path, existing_file: bool) -> Result<Value, String> {
        Config::values(text, Some(file), existing_file)
            .or_else(|_| Config::values(text, None, existing_file))
    }
    pub fn get(&self, path: &[&str]) -> Option<&Value> {
        path.iter().try_fold(&self.fields, |v, k| v.get(*k))
    }
    pub fn overridden(&self, path: &[&str]) -> bool {
        path.iter()
            .try_fold(self.document.as_item(), |v, k| v.get(*k))
            .is_some()
    }
    pub fn text(&self) -> String {
        self.document.to_string()
    }
    pub fn validate(&self) -> Result<Config, String> {
        Config::parse_at(&self.text(), &self.file, self.original.is_some())
    }
    /// Resolve inherited values again after something outside the file changed.
    pub fn refresh(&mut self) {
        if let Ok(fields) = Self::resolve(&self.text(), &self.file, self.original.is_some()) {
            self.fields = fields;
        }
    }
    pub fn edit(&mut self, path: &[&str], value: Option<Value>) -> Result<(), String> {
        let doc = self.edited(path, value)?;
        self.fields = Self::resolve(&doc.to_string(), &self.file, self.original.is_some())?;
        self.document = doc;
        Ok(())
    }
    fn edited(&self, path: &[&str], value: Option<Value>) -> Result<DocumentMut, String> {
        let (key, parents) = path.split_last().ok_or("field")?;
        let mut doc = self.document.clone();
        let mut item = doc.as_item_mut();
        for &part in parents {
            let table = item.as_table_like_mut().ok_or_else(|| path.join("."))?;
            if !table.contains_key(part) {
                if value.is_none() {
                    return Ok(doc);
                }
                let mut new = Table::new();
                new.set_implicit(true);
                table.insert(part, Item::Table(new));
            }
            item = table.get_mut(part).ok_or_else(|| path.join("."))?;
        }
        let table = item.as_table_like_mut().ok_or_else(|| path.join("."))?;
        if let Some(value) = value {
            let mut new = value
                .to_string()
                .parse::<toml_edit::Value>()
                .map_err(|e| e.to_string())?;
            if let Some(old) = table.get_mut(key) {
                if let Some(v) = old.as_value() {
                    *new.decor_mut() = v.decor().clone();
                }
                *old = Item::Value(new);
            } else {
                table.insert(key, Item::Value(new));
            }
        } else {
            table.remove(key);
        }
        Ok(doc)
    }
    pub fn save(&mut self) -> Result<Config, SaveError> {
        // Pin the initial visibility on first save. Otherwise the next load
        // would use the compatibility default for an existing sparse file.
        let visible = &["tabs", "close_button", "visible"];
        let initial = if self.original.is_none() && !self.overridden(visible) {
            Some(
                self.edited(visible, self.get(visible).cloned())
                    .map_err(SaveError::Invalid)?,
            )
        } else {
            None
        };
        let text = initial.as_ref().unwrap_or(&self.document).to_string();
        let config = Config::parse_at(&text, &self.file, true).map_err(SaveError::Invalid)?;
        let parent = self
            .file
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        fs::create_dir_all(parent)?;
        let mut tmp = tempfile::NamedTempFile::new_in(parent)?;
        tmp.write_all(text.as_bytes())?;
        if self.original.is_some() {
            let info = fs::symlink_metadata(&self.file)?;
            if !info.is_file() || info.permissions().readonly() {
                return Err(io::Error::from(io::ErrorKind::PermissionDenied).into());
            }
            tmp.as_file().set_permissions(info.permissions())?;
        }
        tmp.as_file().sync_all()?;
        let _lock = writer_lock(parent)?;
        // Only replace a revision we actually opened. For a new file, keep
        // no-clobber semantics even if another writer wins after this read.
        if read(&self.file)? != self.original {
            return Err(SaveError::Changed);
        }
        if self.original.is_some() {
            tmp.persist(&self.file).map_err(|e| e.error)?;
        } else {
            tmp.persist_noclobber(&self.file).map_err(|e| e.error)?;
        }
        self.original = Some(text);
        if let Some(doc) = initial {
            self.document = doc;
        }
        Ok(config)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn code_point_rules_survive_edits_to_other_font_settings() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("font.toml");
        let rules = "[font.codepoint_map] # icons\n\"U+E000-U+F8FF\" = \"Icons\" # keep\n";
        for before in ["", "[font]\nsize = 14.0\n\n"] {
            std::fs::write(&file, format!("{before}{rules}")).unwrap();
            let rule = Config::load(&file).unwrap().font.codepoint_map;
            let mut draft = Draft::open(&file).unwrap();
            draft
                .edit(&["font", "ligatures"], Some(true.into()))
                .unwrap();
            draft.edit(&["font", "size"], Some(16.0.into())).unwrap();
            let font = draft.save().unwrap().font;
            assert!(font.ligatures && font.size == 16.);
            assert_eq!(font.codepoint_map, rule);
            draft.edit(&["font", "size"], None).unwrap();
            assert_eq!(draft.save().unwrap().font.codepoint_map, rule);
            let saved = std::fs::read_to_string(&file).unwrap();
            assert!(saved.contains(rules), "{saved}");
        }
    }

    #[test]
    fn spacing_edit_and_reset_preserve_existing_font_settings() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("font.toml");
        let old = "[font]\nsize = 14 # keep\n";
        std::fs::write(&file, old).unwrap();
        let key = &["font", "letter_spacing"];
        let mut draft = Draft::open(&file).unwrap();
        assert_eq!(draft.get(key).unwrap().as_integer(), Some(0));
        draft.edit(key, Some((-1).into())).unwrap();
        assert_eq!(draft.save().unwrap().font.letter_spacing, -1);
        let mut draft = Draft::open(&file).unwrap();
        assert_eq!(draft.validate().unwrap().font.letter_spacing, -1);
        draft.edit(key, None).unwrap();
        assert_eq!(draft.save().unwrap().font.letter_spacing, 0);
        assert_eq!(std::fs::read_to_string(file).unwrap(), old);
    }

    #[test]
    fn new_files_keep_the_bar_close_button_hidden_after_an_unrelated_edit() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("new.toml");
        let tabs = Config::load(&file).unwrap().tabs;
        assert!(!tabs.close_button.visible);
        assert_eq!(tabs.close_button.position, "end");
        assert!(tabs.new_button.visible);
        assert_eq!(tabs.tab_close_button, "active_or_hover");
        let mut draft = Draft::open(&file).unwrap();
        let visible = &["tabs", "close_button", "visible"];
        assert!(!draft.overridden(visible));
        draft.edit(visible, Some(true.into())).unwrap();
        assert!(draft.validate().unwrap().tabs.close_button.visible);
        draft.edit(visible, None).unwrap();
        assert_eq!(draft.validate().unwrap().tabs, tabs);
        draft.edit(&["ui", "language"], Some("en".into())).unwrap();
        assert!(!file.exists());
        assert_eq!(draft.save().unwrap().tabs, tabs);
        assert_eq!(Config::load(&file).unwrap().tabs, tabs);
        let mut draft = Draft::open(&file).unwrap();
        draft
            .edit(&["tabs", "tab_close_button"], Some("always".into()))
            .unwrap();
        assert!(!draft.save().unwrap().tabs.close_button.visible);
    }

    #[test]
    fn first_save_preserves_explicit_visibility_and_failed_saves_leave_the_draft_intact() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("new.toml");
        let mut draft = Draft::open(&file).unwrap();
        draft
            .edit(&["tabs", "number_format"], Some("bad".into()))
            .unwrap();
        let original = draft.text();
        assert!(matches!(draft.save(), Err(SaveError::Invalid(_))));
        assert_eq!(draft.text(), original);
        draft.edit(&["tabs", "number_format"], None).unwrap();
        draft
            .edit(&["tabs", "close_button", "visible"], Some(true.into()))
            .unwrap();
        assert!(draft.save().unwrap().tabs.close_button.visible);
        assert!(Config::load(&file).unwrap().tabs.close_button.visible);
    }

    #[test]
    fn editing_an_existing_file_keeps_the_original_bar_button() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("existing.toml");
        for (source, visible, position) in [
            ("", true, "end"),
            ("[ui]\nlanguage='en'", true, "end"),
            (
                "[tabs.close_button]\nposition='after_last'",
                true,
                "after_last",
            ),
            (
                "[tabs]\nclose_button={visible=true, position='start'}",
                true,
                "start",
            ),
            ("[tabs.close_button]\nvisible=false", false, "end"),
        ] {
            fs::write(&file, source).unwrap();
            let tabs = Config::load(&file).unwrap().tabs;
            assert_eq!(tabs.close_button.visible, visible);
            assert_eq!(tabs.close_button.position, position);
            let mut draft = Draft::open(&file).unwrap();
            assert_eq!(draft.validate().unwrap().tabs, tabs);
            draft
                .edit(&["tabs", "tab_close_button"], Some("never".into()))
                .unwrap();
            assert_eq!(fs::read_to_string(&file).unwrap(), source);
            assert_eq!(draft.save().unwrap().tabs.close_button, tabs.close_button);
            assert_eq!(
                Config::load(&file).unwrap().tabs.close_button,
                tabs.close_button
            );
        }
    }

    #[test]
    fn preserves_comments_inheritance_and_inline_tables() {
        let d = tempfile::tempdir().unwrap();
        let file = d.path().join("custom.toml");
        let keymap = d.path().join("keys.toml");
        fs::write(&keymap, "[keys]\ncopy='F6'").unwrap();
        fs::write(&file, "# note\n[general]\nkeymap_file='keys.toml'\n[tabs]\nnew_button = { visible = true, position = 'end' }\n[font]\nsize = 14.0 # points\n").unwrap();
        let mut draft = Draft::open(&file).unwrap();
        assert_eq!(draft.get(&["keys", "copy"]).unwrap().as_str(), Some("F6"));
        draft.edit(&["keys", "copy"], Some("".into())).unwrap();
        assert!(!draft.validate().unwrap().bindings.contains_key("f6"));
        draft.edit(&["keys", "copy"], None).unwrap();
        draft
            .edit(&["tabs", "new_button", "visible"], Some(false.into()))
            .unwrap();
        draft.edit(&["font", "size"], Some(15.0.into())).unwrap();
        let c = draft.save().unwrap();
        assert!(!c.tabs.new_button.visible);
        assert_eq!(c.bindings["f6"], "copy");
        let text = fs::read_to_string(&file).unwrap();
        assert!(text.contains("# note") && text.contains("15.0 # points"));
        assert!(!text.contains("copy") && !text.contains("scrollback"));
        fs::write(keymap, "[keys]\ncopy='F7'").unwrap();
        assert_eq!(Config::load(&file).unwrap().bindings["f7"], "copy");
    }

    #[test]
    fn keeps_interface_color_overrides() {
        let d = tempfile::tempdir().unwrap();
        let file = d.path().join("custom.toml");
        fs::write(
            &file,
            "[ui]\nlanguage = 'en'\n[ui.colors]\naccent = [1, 2, 3]\n",
        )
        .unwrap();
        let mut draft = Draft::open(&file).unwrap();
        draft
            .edit(&["ui", "language"], Some("zh-TW".into()))
            .unwrap();
        let c = draft.save().unwrap();
        assert_eq!(
            (c.ui.language.as_str(), c.ui.colors.accent),
            ("zh-TW", Some([1, 2, 3]))
        );
        assert!(
            fs::read_to_string(&file)
                .unwrap()
                .contains("accent = [1, 2, 3]")
        );
    }
    #[test]
    fn following_the_interface_preserves_overrides_and_saves_only_explicit_choices() {
        let d = tempfile::tempdir().unwrap();
        let file = d.path().join("custom.toml");
        fs::write(&file, "[colors]\nbackground = [1, 2, 3]\n").unwrap();
        let mut draft = Draft::open(&file).unwrap();
        draft.edit(&["ui", "theme"], Some("paper".into())).unwrap();
        draft
            .edit(&["terminal", "theme"], Some("follow-ui".into()))
            .unwrap();
        let paper = crate::scheme::get("paper").unwrap().colors;
        assert_eq!(
            draft.get(&["colors", "foreground"]),
            Some(&Value::try_from(paper.foreground).unwrap())
        );
        let c = draft.save().unwrap();
        assert_eq!(
            (c.ui.theme.as_str(), c.colors.background),
            ("paper", [1, 2, 3])
        );
        let text = fs::read_to_string(&file).unwrap();
        assert!(text.contains("theme = \"paper\"") && text.contains("theme = \"follow-ui\""));
        assert!(!text.contains("foreground") && !text.contains("ansi"));
        let mut draft = Draft::open(&file).unwrap();
        draft.edit(&["colors"], None).unwrap();
        assert_eq!(draft.save().unwrap().colors, paper);
        assert!(!fs::read_to_string(&file).unwrap().contains("[colors]"));
        draft.edit(&["ui", "theme"], None).unwrap();
        assert_eq!(
            draft.validate().unwrap().colors,
            crate::scheme::get("aconsole-light").unwrap().colors
        );
        draft.edit(&["terminal", "theme"], None).unwrap();
        assert_eq!(draft.validate().unwrap().colors, Config::safe().colors);
    }
    #[test]
    fn conflict_and_concurrent_changes_do_not_replace_the_file() {
        let d = tempfile::tempdir().unwrap();
        let file = d.path().join("custom.toml");
        fs::write(&file, "# first").unwrap();
        let mut draft = Draft::open(&file).unwrap();
        draft
            .edit(&["keys", "search"], Some("shift+ctrl+c".into()))
            .unwrap();
        let error = draft.validate().unwrap_err();
        assert!(error.contains("search") && error.contains("copy"));
        assert!(matches!(draft.save(), Err(SaveError::Invalid(_))));
        assert_eq!(fs::read_to_string(&file).unwrap(), "# first");
        draft.edit(&["keys", "search"], None).unwrap();
        fs::write(&file, "# external").unwrap();
        assert!(matches!(draft.save(), Err(SaveError::Changed)));
        assert_eq!(fs::read_to_string(&file).unwrap(), "# external");
        assert!(fs::read_dir(d.path()).unwrap().all(|p| {
            let path = p.unwrap().path();
            path == file || path == d.path().join(".aconsole-settings.lock")
        }));
    }

    #[test]
    fn missing_file_and_dotted_profile_name() {
        let d = tempfile::tempdir().unwrap();
        let file = d.path().join("new/custom.toml");
        let mut draft = Draft::open(&file).unwrap();
        assert_eq!(
            draft.validate().unwrap().font.size,
            Config::parse("").unwrap().font.size
        );
        draft
            .edit(&["profiles", "test.dev", "program"], Some("sh".into()))
            .unwrap();
        draft
            .edit(
                &["profiles", "test.dev", "args"],
                Some(Value::Array(vec!["one two".into()])),
            )
            .unwrap();
        draft
            .edit(&["general", "default_profile"], Some("test.dev".into()))
            .unwrap();
        assert!(!file.exists());
        draft.save().unwrap();
        assert_eq!(
            Config::load(&file).unwrap().profiles["test.dev"]
                .args
                .as_ref()
                .unwrap(),
            &["one two"]
        );
        draft.edit(&["profiles", "test.dev"], None).unwrap();
        assert!(draft.validate().is_err());
    }

    #[test]
    fn failed_save_and_cancel_preserve_original_bytes() {
        let d = tempfile::tempdir().unwrap();
        let file = d.path().join("custom.toml");
        fs::write(&file, "[ui]\nlanguage='en'").unwrap();
        let mut draft = Draft::open(&file).unwrap();
        draft
            .edit(&["ui", "language"], Some("zh-TW".into()))
            .unwrap();
        let original = fs::metadata(&file).unwrap().permissions();
        let mut ro = original.clone();
        ro.set_readonly(true);
        fs::set_permissions(&file, ro).unwrap();
        assert!(matches!(draft.save(), Err(SaveError::Io(_))));
        fs::set_permissions(&file, original).unwrap();
        assert_eq!(fs::read_to_string(&file).unwrap(), "[ui]\nlanguage='en'");
        assert_eq!(draft.save().unwrap().ui.language, "zh-TW");
    }

    #[cfg(unix)]
    #[test]
    fn reject_symlink_and_preserve_mode_on_retry() {
        use std::os::unix::fs::{PermissionsExt, symlink};
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("settings.toml");
        let target = dir.path().join("target");
        fs::write(&target, "# original").unwrap();
        symlink(&target, &file).unwrap();
        let mut draft = Draft::open(&file).unwrap();
        draft.edit(&["font", "size"], Some(15.0.into())).unwrap();
        assert!(matches!(draft.save(), Err(SaveError::Io(_))));
        assert_eq!(fs::read_to_string(&target).unwrap(), "# original");
        fs::rename(target, &file).unwrap();
        fs::set_permissions(&file, fs::Permissions::from_mode(0o640)).unwrap();
        draft.save().unwrap();
        assert_eq!(
            fs::metadata(file).unwrap().permissions().mode() & 0o777,
            0o640
        );
    }
}
