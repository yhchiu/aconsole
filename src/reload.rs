use super::*;
use notify::{EventKind, RecommendedWatcher, RecursiveMode, Watcher};
pub struct Watch {
    _watcher: RecommendedWatcher,
    changed: Arc<AtomicBool>,
    due: Option<Instant>,
}
impl Watch {
    pub fn new(file: &std::path::Path, c: &Config, wake: Wake) -> notify::Result<Self> {
        let path = std::path::absolute(file)?;
        let parent = path.parent().unwrap_or(&path);
        let mut targets = vec![path.clone()];
        if let Some(k) = c.general.as_ref().and_then(|g| g.keymap_file.as_ref()) {
            targets.push(parent.join(k))
        }
        // Also watch a newly referenced keymap if it fails validation.
        if let Ok(s) = std::fs::read_to_string(file)
            && let Ok(table) = toml::from_str::<toml::Table>(&s)
            && let Some(k) = table
                .get("general")
                .and_then(|g| g.get("keymap_file"))
                .and_then(|k| k.as_str())
        {
            targets.push(parent.join(k))
        }
        let roots: std::collections::BTreeSet<_> = targets
            .iter()
            .filter_map(|p| {
                p.ancestors()
                    .skip(1)
                    .find(|d| d.is_dir())
                    .map(PathBuf::from)
            })
            .collect();
        let changed = Arc::new(AtomicBool::new(false));
        let flag = changed.clone();
        let mut watcher =
            notify::recommended_watcher(move |result: notify::Result<notify::Event>| {
                if let Ok(e) = result
                    && !matches!(e.kind, EventKind::Access(_))
                    && e.paths
                        .iter()
                        .any(|p| targets.iter().any(|t| t.starts_with(p)))
                {
                    flag.store(true, Ordering::Release);
                    wake()
                }
            })?;
        for root in roots {
            watcher.watch(&root, RecursiveMode::NonRecursive)?
        }
        Ok(Self {
            _watcher: watcher,
            changed,
            due: None,
        })
    }
    pub fn ready(&mut self, next: &mut Option<Instant>) -> bool {
        if self.changed.swap(false, Ordering::AcqRel) {
            self.due = Some(Instant::now() + Duration::from_millis(150))
        }
        let Some(due) = self.due else { return false };
        if due > Instant::now() {
            *next = Some(next.map_or(due, |n| n.min(due)));
            return false;
        }
        self.due = None;
        true
    }
}
impl App {
    pub fn reload(&mut self, next: &mut Option<Instant>) {
        if !self.watch.as_mut().is_some_and(|w| w.ready(next)) {
            return;
        }
        self.read_settings(false);
    }
    pub fn read_settings(&mut self, saved: bool) {
        match Config::load(&self.path) {
            Ok(c) => {
                let changed = self.c != c;
                if changed {
                    self.apply_config(c);
                }
                if saved {
                    self.toast_as(self.lang.tr("Settings saved", "設定已儲存"), Tone::Done);
                } else if changed {
                    self.toast_as(
                        self.lang.tr("Settings reloaded", "設定已重新載入"),
                        Tone::Done,
                    )
                }
            }
            Err(e) => self.toast_as(
                &format!(
                    "{} — {e}",
                    self.lang.tr(
                        "Invalid settings, keeping previous values",
                        "設定無效，保留原設定"
                    )
                ),
                Tone::Error,
            ),
        }
        self.watch_config();
    }
    pub fn apply_config(&mut self, c: Config) {
        self.lang = Lang::new(
            &c.ui.language,
            &sys_locale::get_locale().unwrap_or_default(),
        );
        self.base = c.font.size;
        self.c = c;
        self.scale(self.dpi);
        self.offset = 0;
        if let Some(m) = self.menu.take() {
            let l = &m.levels[0];
            if m.panel() {
                self.open_panel()
            } else {
                self.popup(m.root, l.x, l.y)
            }
        }
        for tab in &mut self.tabs {
            tab.screen
                .term
                .set_options(alacritty_terminal::term::Config {
                    scrolling_history: self.c.scrollback.max_lines_per_tab,
                    semantic_escape_chars: self.c.mouse.word_delimiters.clone(),
                    osc52: alacritty_terminal::term::Osc52::Disabled,
                    ..Default::default()
                });
            tab.screen.events.0.borrow_mut().title = None;
            let h = &self.c.scrollback;
            tab.screen.with_primary(|s| {
                tab.budget.sync(
                    s,
                    self.tick,
                    h.max_mib_per_tab.saturating_mul(MIB),
                    h.max_lines_per_tab,
                )
            });
        }
    }
    pub fn watch_config(&mut self) {
        if let Ok(w) = Watch::new(&self.path, &self.c, self.wake.clone()) {
            self.watch = Some(w)
        }
    }
}
#[test]
fn changes() {
    let dir = std::env::temp_dir().join(format!("aconsole-watch-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("main.toml");
    let key = dir.join("keymap.toml");
    std::fs::write(&file, "[general]\nkeymap_file='keymap.toml'").unwrap();
    std::fs::write(&key, "[keys]\nabout='F6'").unwrap();
    let old = Config::load(&file).unwrap();
    let (wake, rx) = std::sync::mpsc::channel();
    let _watch = Watch::new(
        &file,
        &old,
        Arc::new(move || {
            let _ = wake.send(());
        }),
    )
    .unwrap();
    std::fs::write(&key, "[keys]\nabout='Ctrl+Shift+C'").unwrap();
    rx.recv_timeout(Duration::from_secs(5)).unwrap();
    assert!(Config::load(&file).is_err());
    assert_eq!(old.bindings["f6"], "about");
    std::fs::write(&key, "[keys]\nabout='F7'").unwrap();
    assert_eq!(Config::load(&file).unwrap().bindings["f7"], "about");
    std::fs::remove_file(file).unwrap();
    std::fs::remove_file(key).unwrap();
}
