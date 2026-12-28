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
                let changed = self.apply_config(c);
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
    pub fn apply_config(&mut self, c: Config) -> bool {
        // Only consult the policy when a session actually ends. Keep any
        // already retained output until the user closes or restarts its tab.
        let exit_changed = self.c.tabs.close_on_exit != c.tabs.close_on_exit;
        if exit_changed {
            self.c.tabs.close_on_exit.clone_from(&c.tabs.close_on_exit);
        }
        let cursor_changed = self.c.mouse.cursor != c.mouse.cursor;
        let mouse_changed = self.c.mouse != c.mouse;
        // Only word delimiters change terminal options. Keep any held button's recipient.
        if mouse_changed && self.c.mouse.word_delimiters == c.mouse.word_delimiters {
            self.c.mouse.clone_from(&c.mouse);
        }
        let tab_close_changed = self.c.tabs.tab_close_button != c.tabs.tab_close_button;
        let bar_close_changed = self.c.tabs.close_button != c.tabs.close_button;
        let width_changed = self.c.tabs.min_width != c.tabs.min_width;
        let horizontal_resize =
            width_changed && matches!(c.tabs.position.as_str(), "top" | "bottom");
        self.c.tabs.min_width = c.tabs.min_width;
        let vertical_changed = self.c.tabs.vertical_width != c.tabs.vertical_width;
        let vertical_resize =
            vertical_changed && matches!(c.tabs.position.as_str(), "left" | "right");
        self.c.tabs.vertical_width = c.tabs.vertical_width;
        if tab_close_changed {
            self.c
                .tabs
                .tab_close_button
                .clone_from(&c.tabs.tab_close_button);
        }
        if bar_close_changed {
            self.c.tabs.close_button.clone_from(&c.tabs.close_button);
        }
        let border_changed = self.c.window.show_border != c.window.show_border
            || self.c.ui.colors.window_border != c.ui.colors.window_border
            || self.c.ui.colors.unfocused_window_border != c.ui.colors.unfocused_window_border;
        if border_changed {
            self.c.window.show_border = c.window.show_border;
            self.c.ui.colors.window_border = c.ui.colors.window_border;
            self.c.ui.colors.unfocused_window_border = c.ui.colors.unfocused_window_border;
            self.dirty = true;
        }
        let hide = c.window.hide_title_bar;
        let frame_changed = self.c.window.hide_title_bar != hide;
        if frame_changed {
            self.c.window.hide_title_bar = hide;
            self.cancel_frame_input();
            self.hover_hit = None;
            if self.recovery_frame.is_none()
                && let Some(w) = &self.window
            {
                w.set_decorations(!hide);
            }
            self.dirty = true;
        }
        // These changes need neither font eviction nor new PTY options.
        // Compare the remaining file values without temporary zoom.
        let zoom = std::mem::replace(&mut self.c.font.size, self.base);
        if self.c == c {
            self.c.font.size = zoom;
            if frame_changed || bar_close_changed || horizontal_resize {
                self.reveal_tab();
            }
            if vertical_resize {
                // The terminal gets the columns the bar gives up, and the other way around.
                self.pending.get_or_insert(self.extent);
                self.dirty = true;
            }
            if (frame_changed || bar_close_changed || vertical_resize)
                && let Some(menu) = self.menu.as_ref().filter(|m| m.at_menu_button())
            {
                self.open_at_menu_button(menu.root);
            }
            let close_changed = tab_close_changed || bar_close_changed;
            if close_changed || horizontal_resize || vertical_resize {
                if self.hover_hit.is_some()
                    || ((horizontal_resize || vertical_resize) && self.frame.pointer_inside)
                {
                    self.hover_bar();
                }
                self.dirty = true;
            }
            if cursor_changed || frame_changed {
                self.refresh_cursor();
            }
            return frame_changed
                || border_changed
                || mouse_changed
                || exit_changed
                || close_changed
                || width_changed
                || vertical_changed;
        }
        self.lang = Lang::new(
            &c.ui.language,
            &sys_locale::get_locale().unwrap_or_default(),
        );
        let remeasure = self.c.font != c.font || zoom != c.font.size;
        self.base = c.font.size;
        self.c = c;
        if remeasure {
            self.scale(self.dpi);
        } else {
            self.invalidate_text();
        }
        self.offset = 0;
        if hide || horizontal_resize {
            self.reveal_tab();
        }
        if let Some(m) = self.menu.take() {
            let l = &m.levels[0];
            if m.at_menu_button() {
                self.open_at_menu_button(m.root)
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
        true
    }
    pub fn watch_config(&mut self) {
        if let Ok(w) = Watch::new(&self.path, &self.c, self.wake.clone()) {
            self.watch = Some(w)
        }
    }
}
#[cfg(all(test, target_os = "linux"))]
#[test]
fn spacing_reload_resizes_the_same_session_and_invalidates_masks() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = App::fixture(dir.path().join("config.toml"), "exec cat");
    let id = app.active().id;
    let (_, _, w, h) = app.margins();
    app.extent = PhysicalSize::new(w + 800, h + 24 * 22);
    let mut config = app.c.clone();
    for (spacing, width, columns) in [(1, 11, 72), (-2, 8, 100), (0, 10, 80)] {
        let evictions = app.fonts.evictions;
        config.font.letter_spacing = spacing;
        assert!(app.apply_config(config.clone()));
        assert_eq!(app.cell, (width, 22));
        assert!(app.fonts.evictions > evictions);
        app.resize();
        assert_eq!(app.size, Size(columns, 24));
        assert_eq!(app.active().id, id);
        assert!(!app.apply_config(config.clone()));
    }
}
#[cfg(all(test, target_os = "linux"))]
#[test]
fn the_region_updates_drawn_characters_but_the_interface_language_does_not() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config.toml");
    let mut app = App::fixture(path.clone(), "printf '\\357\\275\\233'; exec cat");
    app.fonts = crate::draw::Fonts::regional("en-US");
    let (_, _, w, h) = app.margins();
    app.extent = PhysicalSize::new(w + 800, h + 24 * 22);
    app.pump_until(|a| {
        let grid = a.active().screen.term.grid();
        grid.display_iter().any(|cell| cell.c == '｛')
    });
    let id = app.active().id;
    let mut pixels = vec![0; (app.extent.width * app.extent.height * 4) as usize];
    let mut draw = |app: &mut App, toml: &str| {
        std::fs::write(&path, toml).unwrap();
        app.read_settings(false);
        app.paint(&mut pixels, false);
        assert_eq!(app.active().id, id);
        assert_eq!(app.size, Size(80, 24));
        app.fonts.mask("｛").clone()
    };
    let system = draw(&mut app, "[ui]\nlanguage='en'");
    assert_eq!(system, draw(&mut app, "[ui]\nlanguage='zh-TW'"));
    assert!(app.lang.0);
    let china = draw(&mut app, "[font]\ncjk_locale='zh-CN'");
    assert_ne!(system, china);
    // An unknown region keeps the previous settings and what is on screen.
    assert_eq!(china, draw(&mut app, "[font]\ncjk_locale='zh'"));
    assert_eq!(app.c.font.cjk_locale, "zh-CN");
    let taiwan = draw(&mut app, "[font]\ncjk_locale='zh-TW'");
    assert_ne!(china, taiwan);
}
#[cfg(all(test, target_os = "linux"))]
#[test]
fn code_point_rules_redraw_open_tabs_and_reject_mistakes() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config.toml");
    let mut app = App::fixture(path.clone(), "printf 'A=>'; exec cat");
    app.fonts = crate::draw::Fonts::regional("en-US");
    let (_, _, w, h) = app.margins();
    app.extent = PhysicalSize::new(w + 800, h + 24 * 22);
    app.pump_until(|a| {
        let grid = a.active().screen.term.grid();
        grid.display_iter().any(|cell| cell.c == '>')
    });
    let id = app.active().id;
    let mut pixels = vec![0; (app.extent.width * app.extent.height * 4) as usize];
    let mut draw = |app: &mut App, rules: &str| {
        let toml = format!("[font]\nligatures=true\n[font.codepoint_map]\n{rules}");
        std::fs::write(&path, toml).unwrap();
        app.read_settings(false);
        app.paint(&mut pixels, false);
        assert_eq!((app.active().id, app.size), (id, Size(80, 24)));
        // The stand-in for this region has bold shapes in its regular face.
        (app.fonts.mask("A").clone(), app.fonts.drew("=>"))
    };
    let (plain, pair) = draw(&mut app, "");
    assert!(pair);
    let (bold, pair) = draw(&mut app, "'U+41'='Noto Sans CJK SC'");
    assert_ne!(plain, bold);
    assert!(pair);
    // A mistake keeps the last rules and what is on screen.
    let rules = app.c.font.codepoint_map.clone();
    for bad in ["'U+42-U+41'='A'", "'U+41-U+43'='A'\n'U+42'='B'"] {
        assert_eq!(draw(&mut app, bad).0, bold);
        assert_eq!(app.c.font.codepoint_map, rules);
        assert!(app.notice.contains("font.codepoint_map"), "{}", app.notice);
    }
    // A ligature may not hide a rule for one of its characters.
    assert!(!draw(&mut app, "'U+3E'='Noto Sans CJK SC'").1);
    assert!(app.fonts.drew("=") && app.fonts.drew(">"));
    assert!(!draw(&mut app, "'U+3D'='Noto Sans CJK SC'").1);
    assert!(draw(&mut app, "'U+3C-U+3E'='Noto Sans CJK SC'").1);
    assert_eq!(draw(&mut app, "").0, plain);
}
#[cfg(all(test, target_os = "linux"))]
#[test]
fn changing_tab_width_reveals_the_active_tab_without_resetting_zoom_or_fonts() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = App::fixture(dir.path().join("config.toml"), "exec cat");
    let mut config = app.c.clone();
    app.tabs.push(Tab::spawn(
        &app.c,
        app.size,
        app.wake.clone(),
        String::new(),
        app.active().command.clone(),
    ));
    app.act("zoom_in");
    let zoom = app.c.font.size;
    let evictions = app.fonts.evictions;
    app.extent = PhysicalSize::new(38 * app.cell.0, 420);
    app.activate(1);
    let id = app.active().id;
    app.pointer = (2 * app.cell.0, 10);
    app.hover_bar();
    assert_eq!(app.hover_hit, Some(bar::Hit::Tab(0)));
    for (width, first) in [(26, 1), (8, 0)] {
        config.tabs.min_width = width;
        app.dirty = false;
        assert!(app.apply_config(config.clone()));
        assert!(app.dirty);
        assert!(!app.apply_config(config.clone()));
        assert_eq!(app.bar().first, first);
        assert_eq!(app.hover_hit, Some(bar::Hit::Tab(first)));
        assert_eq!(app.active().id, id);
        assert_eq!(app.c.font.size, zoom);
        assert_eq!(app.fonts.evictions, evictions);
    }
}
#[cfg(all(test, target_os = "linux"))]
#[test]
fn tab_close_settings_refresh_a_stationary_pointer_without_losing_zoom() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = App::fixture(dir.path().join("config.toml"), "exec cat");
    let mut config = app.c.clone();
    app.extent = PhysicalSize::new(880, 420);
    app.act("zoom_in");
    let zoom = app.c.font.size;
    let bar::Rect(x, y, w, h) = app.bar().slots[0].1;
    app.pointer = (x + w - 2 * app.cell.0, y + h / 2);
    app.hover_bar();
    assert_eq!(app.hover_hit, Some(bar::Hit::TabClose(0)));
    config.tabs.tab_close_button = "never".into();
    app.dirty = false;
    assert!(app.apply_config(config.clone()));
    assert!(app.dirty);
    assert_eq!(app.hover_hit, Some(bar::Hit::Tab(0)));
    config.tabs.close_button.visible = true;
    config.tabs.close_button.position = "start".into();
    assert!(app.apply_config(config.clone()));
    assert_eq!(app.bar().slots[0].0, bar::Hit::Close);
    assert!(!app.apply_config(config));
    assert_eq!(app.c.font.size, zoom);
}
#[cfg(all(test, target_os = "linux"))]
#[test]
fn changing_the_inner_border_preserves_zoom_cache_and_grid() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = App::fixture(dir.path().join("config.toml"), "exec cat");
    let mut config = app.c.clone();
    app.extent = PhysicalSize::new(820, 522);
    app.act("zoom_in");
    app.resize();
    let (zoom, evictions, size) = (app.c.font.size, app.fonts.evictions, app.size);
    config.ui.colors.window_border = Some([1, 2, 3]);
    config.ui.colors.unfocused_window_border = Some([4, 5, 6]);
    for show in [true, false, true] {
        config.window.show_border = show;
        app.dirty = false;
        assert!(app.apply_config(config.clone()));
        assert!(app.dirty && app.pending.is_none());
        assert!(!app.apply_config(config.clone()));
        assert_eq!(app.c.ui.colors, config.ui.colors);
        assert_eq!(app.c.window.show_border, show);
        assert_eq!(app.c.font.size, zoom);
        assert_eq!(app.fonts.evictions, evictions);
        assert_eq!(app.size, size);
    }
}
#[cfg(all(test, target_os = "linux"))]
#[test]
fn toggling_the_title_bar_retains_zoom_cache_and_session() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = App::fixture(dir.path().join("config.toml"), "exec cat");
    let mut config = app.c.clone();
    let id = app.active().id;
    app.act("zoom_in");
    let zoom = app.c.font.size;
    let evictions = app.fonts.evictions;
    for hide in [true, false] {
        config.window.hide_title_bar = hide;
        assert!(app.apply_config(config.clone()));
        assert!(!app.apply_config(config.clone()));
        assert_eq!(app.c.window.hide_title_bar, hide);
        assert_eq!(app.c.font.size, zoom);
        assert_eq!(app.fonts.evictions, evictions);
        assert_eq!(app.active().id, id);
    }
    config.window.hide_title_bar = true;
    config.font.size = 18.;
    assert!(app.apply_config(config));
    assert_eq!(app.base, 18.);
    assert_eq!(app.c.font.size, 18.);
    assert!(app.fonts.evictions > evictions);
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
#[cfg(all(test, target_os = "linux"))]
#[test]
fn vertical_width_moves_columns_between_the_bar_and_the_same_session() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = App::fixture(dir.path().join("config.toml"), "exec cat");
    app.extent = PhysicalSize::new(1200, 600);
    let mut config = app.c.clone();
    config.tabs.position = "left".into();
    app.apply_config(config.clone());
    app.resize();
    let (id, before) = (app.active().id, app.size.0);
    app.act("zoom_in");
    app.act("zoom_out");
    let evictions = app.fonts.evictions;
    let cw = app.cell.0;
    for width in [8, 30] {
        config.tabs.vertical_width = width;
        assert!(app.apply_config(config.clone()));
        app.resize();
        assert_eq!(app.bar().area.2, width * cw);
        assert_eq!(app.size.0 as u32, before as u32 + 18 - width);
        assert!(!app.apply_config(config.clone()));
    }
    assert_eq!(
        (app.active().id, app.fonts.evictions),
        (id, evictions),
        "same session and font cache"
    );
    // A wide bar still leaves half of a small window to the terminal.
    app.pending = Some(PhysicalSize::new(400, 600));
    app.resize();
    assert_eq!(app.bar().area.2, 200);
    assert!(app.size.0 as u32 * cw > 160);
    // The setting has no effect on a horizontal bar.
    config.tabs.position = "top".into();
    app.apply_config(config.clone());
    app.resize();
    let size = app.size;
    config.tabs.vertical_width = 12;
    assert!(app.apply_config(config));
    assert!(app.pending.is_none());
    assert_eq!(app.size, size);
}
