// A console subsystem executable can open Windows Terminal before main runs.
#![cfg_attr(all(windows, not(test)), windows_subsystem = "windows")]

mod appearance;
mod benchmark;
mod cli;
mod clipboard;
mod copy;
#[cfg(any(test, feature = "perf-probes"))]
mod copy_probe;
#[cfg(feature = "perf-probes")]
mod cost;
mod diagnostics;
mod dialog;
mod explain;
mod find;
mod frame;
mod geometry;
mod icon;
mod link;
#[cfg(target_os = "linux")]
mod linux_display;
#[cfg(any(windows, target_os = "linux"))]
#[cfg_attr(windows, path = "gdi.rs")]
#[cfg_attr(target_os = "linux", path = "x11.rs")]
mod native;
mod paste;
#[cfg(all(windows, feature = "heap-probes"))]
mod reclaim;
mod recovery;
#[cfg(any(windows, target_os = "linux"))]
mod software;
#[cfg(target_os = "linux")]
mod wayland;
use recovery::{Fault, Recovery, Signal};
mod reload;
mod selection;
mod settings;
mod snippet_picker;
mod soak;
mod sync_input;
use sync_input::SyncInput;
mod tablist;
use std::time::{Duration, Instant};
mod bar;
use aconsole::launch::{directory, local, program_name};
mod menu;
use menu::Menu;
use winit::event::MouseButton;
mod input;
mod wheel;
use winit::{dpi::PhysicalPosition, event::Ime, keyboard::ModifiersState as Mods};
mod draw;
use aconsole::{
    Size,
    config::{self, Config},
    history::{self, Budget},
    lang::Lang,
    pipe::next_id,
    session::{Session, Wake},
    terminal::{MIB, Screen},
};
use alacritty_terminal::term::{TermMode, cell::Flags};
use draw::*;
use pixels::{Pixels, SurfaceTexture};

use std::{
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};
use winit::{
    application::ApplicationHandler,
    dpi::PhysicalSize,
    event::WindowEvent,
    event_loop::{ActiveEventLoop, EventLoop},
    keyboard::Key,
    window::{Window, WindowId},
};
struct Tab {
    command: portable_pty::CommandBuilder,
    activity: Activity,
    paste: Option<paste::Paste>,
    #[cfg(any(windows, test))]
    win32_keys: input::win32::Keyboard,
    pass: bool,
    name: String,
    color: usize,
    dir: Option<String>,
    id: u64,
    screen: Screen,
    budget: Budget,
    io: Option<Session>,
    title: String,
    // Keep the exit code or diagnostic independent of the current UI language.
    finished: Option<Result<u32, String>>,
}
impl Tab {
    fn write_text(&self, data: &str) -> bool {
        data.is_empty()
            || self
                .io
                .as_ref()
                .is_none_or(|io| io.input.push(data.as_bytes()))
    }

    fn label(&self) -> &str {
        if self.name.is_empty() {
            &self.title
        } else {
            &self.name
        }
    }
    fn start(c: &Config, size: Size, w: Wake, name: Option<&str>, cwd: Option<PathBuf>) -> Self {
        let (shell, mut cmd) = c.command(name);
        if let Some(path) = directory(c, name, cwd) {
            cmd.cwd(path)
        }
        Self::spawn(c, size, w, shell, cmd)
    }
    fn spawn(
        c: &Config,
        size: Size,
        w: Wake,
        shell: String,
        cmd: portable_pty::CommandBuilder,
    ) -> Self {
        let (io, finished) = match Session::start(cmd.clone(), size, w) {
            Ok(session) => (Some(session), None),
            Err(e) => (None, Some(Err(e))),
        };
        let mut screen = Screen::new(
            size,
            c.scrollback.max_lines_per_tab,
            c.mouse.word_delimiters.clone(),
        );
        let mut budget = Budget::default();
        budget.sync(
            &mut screen,
            0,
            c.scrollback.max_mib_per_tab.saturating_mul(MIB),
            c.scrollback.max_lines_per_tab,
        );
        Self {
            id: next_id(),
            command: cmd,
            activity: Activity::None,
            paste: None,
            #[cfg(any(windows, test))]
            win32_keys: Default::default(),
            pass: false,
            name: String::new(),
            color: 0,
            dir: None,
            screen,
            budget,
            io,
            title: shell,
            finished,
        }
    }

    /// A removed tab drops the entire session. A retained tab drops only
    /// its PTY and pending input, keeping the terminal grid and command.
    fn finish(&mut self, status: Result<u32, String>, tabs: &config::Tabs) -> bool {
        if matches!(status, Ok(code) if tabs.should_close_on_exit(code)) {
            return true;
        }
        self.paste = None;
        #[cfg(any(windows, test))]
        {
            self.win32_keys = Default::default();
        }
        self.io = None;
        self.finished = Some(status);
        false
    }
}
/// How a notice reads: a finished action, plain information or a failure.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Tone {
    Info,
    Done,
    Error,
}
struct App {
    editor: Option<settings::Editor>,
    transfer: Option<Box<settings::Transfer>>,
    #[cfg(target_os = "linux")]
    wayland: wayland::Client,
    #[cfg(target_os = "linux")]
    num_lock: std::cell::OnceCell<Option<bool>>,
    composition: Option<u64>,
    ime_active: bool,
    held: input::Held,
    #[cfg(windows)]
    key_source: input::win32::native::Source,
    d_down: bool,
    canceled_ime: bool,
    recovery: Recovery,
    recovery_frame: Option<recovery::RecoveryFrame>,
    frame: frame::Frame,
    normal: Option<geometry::Geometry>,
    blink: Instant,
    cursor_on: bool,
    stats: diagnostics::Report,
    #[cfg(feature = "perf-probes")]
    cost: Option<cost::Cost>,
    #[cfg(any(test, feature = "perf-probes"))]
    copy_probe: Option<copy_probe::Probe>,
    watch: Option<reload::Watch>,
    hover: Option<String>,
    hover_hit: Option<bar::Hit>,
    bench: bool,
    sequence: Option<benchmark::Sequence>,
    soak: Option<Box<soak::Soak>>,
    timing: Option<(Instant, bool)>,
    read: Option<paste::Read>,
    until: Option<Instant>,
    clipboard: Option<arboard::Clipboard>,
    local_button: Option<MouseButton>,
    find: Option<find::Find>,
    list: Option<tablist::TabList>,
    tip: Option<bar::Tip>,
    system: appearance::System,
    scrubbing: bool,
    scroll_time: Instant,
    selecting: Option<selection::Drag>,
    clicks: Option<(alacritty_terminal::index::Point, Instant, u8)>,
    dialog: Option<dialog::Dialog>,
    drag: Option<bar::Drag>,
    offset: usize,
    signal: Arc<Signal>,
    focused: bool,
    report: Option<(MouseButton, u8, bool)>,
    menu: Option<Menu>,
    pointer: (u32, u32),
    // Hit testing clamps to the window, but captured drags can go above it.
    above_window: u32,
    wheel: wheel::Wheel,
    mods: Mods,
    preedit: String,
    base: f32,
    fonts: Fonts,
    dpi: f32,
    c: Config,
    lang: Lang,
    path: PathBuf,
    notice: String,
    tone: Tone,
    snippet_read: Option<snippet_picker::Read>,
    snippet_start: usize,
    sync_input: SyncInput,
    tabs: Vec<Tab>,
    index: usize,
    size: Size,
    cell: (u32, u32),
    window: Option<Arc<Window>>,
    #[cfg(any(windows, target_os = "linux"))]
    software: software::Software,
    retry_gl: bool,
    gpu: Option<Pixels<'static>>,
    extent: PhysicalSize<u32>,
    pending: Option<PhysicalSize<u32>>,
    wake: Wake,
    queued: Arc<AtomicBool>,
    tick: u64,
    dirty: bool,
    redraw_pending: bool,
    hidden: bool,
    suspended: bool,
    reconfigure: bool,
}
impl App {
    fn activate(&mut self, i: usize) {
        if i >= self.tabs.len() {
            return;
        }
        if self.index != i {
            self.focus(false);
            self.reset_tab_input();
            self.index = i;
            self.tab().activity = Activity::None;
            self.reveal_tab();
            self.focus(true);
        }
        self.dirty = true;
    }
    fn reset_tab_input(&mut self) {
        // On Windows winit sends Enabled at WM_IME_STARTCOMPOSITION,
        // before the first preedit. Reassociating an idle context on
        // every tab switch causes sustained private memory growth.
        self.reset_input(!cfg!(windows) || self.ime_active || self.composition.is_some());
    }
    fn reset_input(&mut self, restart_ime: bool) {
        self.ime_active = false;
        if let Some(seq) = &mut self.sequence {
            seq.cancel("tab_change");
        }
        self.cancel_input();
        self.find = None;
        if restart_ime && let Some(w) = &self.window {
            w.set_ime_allowed(false);
            w.set_ime_allowed(true)
        }
    }
    fn cancel_window_input(&mut self) {
        self.mods = Mods::empty();
        self.d_down = false;
        self.cancel_input();
    }
    #[cfg(any(windows, test))]
    fn key_owners(&mut self) -> &mut [Tab] {
        if self.sync_input == SyncInput::Off {
            self.tabs
                .get_mut(self.index..=self.index)
                .unwrap_or_default()
        } else {
            &mut self.tabs
        }
    }
    #[cfg(any(windows, test))]
    fn release_keys(&mut self) {
        for tab in self.key_owners() {
            tab.win32_keys.reset(
                tab.io.as_ref().map(|io| io.input.as_ref()),
                tab.screen.win32_input(),
            );
        }
    }
    fn cancel_input(&mut self) {
        self.wheel = wheel::Wheel::default();
        #[cfg(any(windows, test))]
        self.release_keys();
        self.release_mouse();
        self.cancel_frame_input();
        // ModifiersChanged tracks the window. Only key repeats belong to the old tab.
        self.held.clear();
        self.hover = None;
        self.read = None;
        if let Some(t) = self.tabs.get_mut(self.index)
            && t.paste
                .as_ref()
                .is_some_and(|p| !p.is_snippet() && !p.started())
        {
            t.paste = None;
        }
        self.menu = None;
        self.list = None;
        self.drag = None;
        self.scrubbing = false;
        self.local_button = None;
        self.stop_selecting();
        self.clicks = None;
        self.preedit.clear();
        self.canceled_ime |= self.composition.take().is_some();
        if matches!(
            self.dialog.as_ref().map(|d| &d.job),
            Some(dialog::Job::Paste(..))
        ) {
            self.dialog = None;
        }
    }
    fn focus_changed(&mut self, focused: bool) {
        #[cfg(target_os = "linux")]
        self.num_lock.take();
        let changed = self.focused != focused;
        self.focused = focused;
        if focused {
            self.remember();
        } else {
            self.cancel_window_input();
        }
        if changed {
            self.focus(focused);
        }
        self.dirty = true;
    }
    fn accept_ime(&mut self, ime: &Ime) -> bool {
        match ime {
            Ime::Enabled => self.ime_active = true,
            Ime::Disabled => self.ime_active = false,
            _ => (),
        }
        if !self.focused {
            return false;
        }
        match ime {
            Ime::Preedit(s, _) if !s.is_empty() => {
                self.composition = Some(self.active().id);
                self.canceled_ime = false;
            }
            Ime::Commit(_) => {
                self.preedit.clear();
                return !std::mem::take(&mut self.canceled_ime)
                    && input::commit_allowed(
                        self.composition.take(),
                        self.active().id,
                        self.focused,
                    );
            }
            Ime::Disabled => {
                self.canceled_ime |= self.composition.take().is_some();
                self.preedit.clear();
            }
            _ => (),
        }
        true
    }
    fn remove(&mut self, ended: &[u64]) {
        if ended.is_empty() || self.tabs.is_empty() {
            return;
        }
        self.offset = 0;
        let id = self.active().id;
        if ended.contains(&id) {
            self.reset_tab_input();
        }
        for &id in ended {
            self.sync_input.forget(id);
        }
        let interrupted: Vec<_> = self
            .tabs
            .iter()
            .enumerate()
            .filter(|(_, t)| ended.contains(&t.id))
            .filter_map(|(i, t)| {
                t.paste
                    .as_ref()
                    .filter(|p| p.is_snippet())
                    .map(|p| (i + 1, p.started()))
            })
            .collect();
        if !interrupted.is_empty() {
            self.snippet_interrupted(&interrupted)
        }
        self.tabs.retain(|t| !ended.contains(&t.id));
        self.index = self
            .tabs
            .iter()
            .position(|t| t.id == id)
            .unwrap_or(self.index.min(self.tabs.len().saturating_sub(1)));
        if self.index != 0 {
            self.reveal_tab();
        }
        if self
            .dialog
            .as_ref()
            .is_some_and(|d| ended.contains(&d.target))
        {
            self.dialog = None
        }
        if ended.contains(&id) && !self.tabs.is_empty() && self.focused {
            self.focus(true)
        }
        self.dirty = true;
    }

    fn cwd(&self) -> Option<PathBuf> {
        let t = self.active();
        let pid = t.io.as_ref()?.pid;
        local(pid, t.dir.as_deref()).or_else(|| local(pid, None))
    }
    fn new_tab(&mut self, name: Option<&str>) {
        self.tabs.push(Tab::start(
            &self.c,
            self.size,
            self.wake.clone(),
            name,
            self.cwd(),
        ));
        self.activate(self.tabs.len() - 1);
    }
    fn focus(&mut self, f: bool) {
        if self
            .active()
            .screen
            .term
            .mode()
            .contains(TermMode::FOCUS_IN_OUT)
        {
            let bytes = if f { b"\x1b[I" } else { b"\x1b[O" };
            let t = self.tab();
            if let Some(io) = &t.io {
                if let Some(paste) = &mut t.paste {
                    paste.reply(&io.input, bytes);
                } else {
                    io.input.push(bytes);
                }
            }
        }
    }
    fn coords(&self) -> (u32, u32) {
        let (x, y, _, _) = self.margins();
        (
            (self.pointer.0.saturating_sub(x) / self.cell.0 + 1).min(self.size.0 as u32),
            (self.pointer.1.saturating_sub(y) / self.cell.1 + 1).min(self.size.1 as u32),
        )
    }
    fn mouse(&self, b: u8, release: bool, sgr: bool) -> bool {
        let (x, y) = self.coords();
        let bytes = input::mouse(b, x, y, release, sgr);
        !bytes.is_empty()
            && self.active().paste.is_none()
            && self
                .active()
                .io
                .as_ref()
                .is_some_and(|io| io.input.push(&bytes))
    }
    fn release_mouse(&mut self) {
        if let Some((_, code, sgr)) = self.report.take() {
            self.mouse(code, true, sgr);
        }
    }
    fn move_pointer(&mut self, position: (u32, u32)) {
        self.above_window = 0;
        let previous = std::mem::replace(&mut self.pointer, position);
        if self.stats.next.is_some() {
            self.stats_hover(previous);
        }
        if self.selecting.is_some() && !self.dirty && previous != position {
            // These overlays can change even when the selection stays put.
            self.dirty = self.hover.is_some()
                || self.track().is_some_and(|track| {
                    let area = selection::scroll_hover_area(track);
                    area.contains(previous) != area.contains(position)
                });
        }
        self.motion();
    }
    fn motion(&mut self) {
        self.frame.pointer_inside = true;
        self.refresh_cursor();
        if self.dialog.is_some() {
            return;
        }
        if self.local_button.is_some() {
            return;
        }
        if self.scrubbing {
            return self.scrub();
        }
        if self.selecting.is_some() {
            return self.extend();
        }
        if let Some(d) = &mut self.drag {
            d.moved |=
                d.origin.0.abs_diff(self.pointer.0) + d.origin.1.abs_diff(self.pointer.1) > 5;
            self.dirty = true;
            return;
        }
        if self.menu.is_some() {
            return self.menu_hover();
        }
        if self.list.is_some() {
            return self.list_hover();
        }
        if self.frame_motion() {
            return;
        }
        if self.has_resize_cursor() || self.report.is_none() && self.over_stats() {
            self.dirty |= self.hover_hit.take().is_some();
            self.dirty |= self.hover.take().is_some();
            return;
        }
        self.hover_bar();
        if self.report.is_none() && self.bar().area.contains(self.pointer) {
            if self.hover.take().is_some() {
                self.dirty = true
            }
            return;
        }
        if self.find.is_some() && self.find_box().outer.contains(self.pointer) {
            self.dirty = true;
            return;
        }
        let m = *self.active().screen.term.mode();
        let hover = if self.mods.control_key() {
            link::target(&self.active().screen, self.point())
        } else {
            None
        };
        if self.hover != hover {
            self.hover = hover;
            self.dirty = true
        }
        if let Some((_, b, sgr)) = self.report {
            if m.intersects(TermMode::MOUSE_DRAG | TermMode::MOUSE_MOTION) {
                self.mouse(b + 32, false, sgr);
            }
        } else if m.contains(TermMode::MOUSE_MOTION) && !self.mods.shift_key() {
            self.mouse(35, false, m.contains(TermMode::SGR_MOUSE));
        }
    }
    fn press(&mut self, b: MouseButton) {
        if self.stats_press(b) {
            return;
        }
        if self.find.is_some() {
            return self.find_click();
        }
        if b == MouseButton::Left && self.track().is_some_and(|r| r.contains(self.pointer)) {
            self.scrubbing = true;
            return self.scrub();
        }
        let mode = *self.active().screen.term.mode();
        // Choose the recipient once. Motion and release follow local_button or report.
        let keep_local = match b {
            MouseButton::Right => self.c.mouse.keep_right_click,
            MouseButton::Middle => self.c.mouse.keep_middle_click,
            _ => false,
        };
        if mode.intersects(TermMode::MOUSE_MODE) && !self.mods.shift_key() && !keep_local {
            // Reported clicks bypass select(), which normally replaces the selection.
            if b == MouseButton::Left {
                self.clear_mouse_selection();
            }
            let code = match b {
                MouseButton::Left => 0,
                MouseButton::Middle => 1,
                MouseButton::Right => 2,
                _ => return,
            } + if self.mods.control_key() { 16 } else { 0 }
                + if self.mods.alt_key() { 8 } else { 0 };
            let sgr = mode.contains(TermMode::SGR_MOUSE);
            self.release_mouse();
            if self.mouse(code, false, sgr) {
                self.report = Some((b, code, sgr));
            }
        } else if b == MouseButton::Left {
            if self.mods.control_key()
                && !self.mods.alt_key()
                && let Some(url) = link::target(&self.active().screen, self.point())
            {
                self.toast(&url);
                let _ = open::that_detached(url);
            } else {
                self.select()
            }
        } else {
            self.local_button = Some(b);
            match clipboard::local(b, self.mods, &self.c.mouse) {
                Some("paste") => self.act("paste"),
                Some("menu") => self.popup(9, self.pointer.0, self.pointer.1),
                _ => (),
            }
        }
    }

    fn send(&mut self, data: &str) {
        self.send_input(!data.is_empty(), |app, i| app.tabs[i].write_text(data))
    }
    fn send_input(&mut self, typing: bool, push: impl FnMut(&mut Self, usize) -> bool) {
        if self.active().paste.is_some() {
            return self.toast(self.lang.tr("Paste in progress", "正在貼上"));
        }
        if self.c.scrolling.scroll_to_bottom_on_input
            && typing
            && self.active().screen.term.grid().display_offset() != 0
        {
            self.dirty = true;
            self.tab()
                .screen
                .term
                .scroll_display(alacritty_terminal::grid::Scroll::Bottom)
        }
        if self.deliver_input(push) && typing && self.active().io.is_some() {
            self.clear_mouse_selection();
        }
    }
    fn act(&mut self, key: &str) {
        // Starting the asynchronous clipboard read changes no visible state.
        // A dialog, error, cleared selection or PTY echo requests its own frame.
        self.dirty |= key != "paste";
        if let Some(run) = &mut self.soak {
            run.unexpected |= matches!(key, "paste" | "search" | "diagnostics");
        }
        match key {
            "fullscreen" => self.toggle_fullscreen(),
            "diagnostics" => {
                if self.stats.next.is_some() {
                    self.stats = Default::default()
                } else {
                    self.stats.next = Some(Instant::now())
                }
            }
            "paste" => self.paste(),
            "select_all" => {
                self.stop_selecting();
                selection::all(&mut self.tab().screen);
                self.auto_copy()
            }
            "copy_tab" | "copy" | "copy_plain" | "copy_html" | "copy_ansi" | "copy_screen" => {
                self.copy_action(key)
            }
            "tab_list" => self.open_tab_list(),
            "sync_input" => self.open_at_menu_button(menu::SYNC_INPUT),
            "sync_off" => self.set_sync(SyncInput::Off),
            "sync_all" => self.set_sync(SyncInput::All),
            "sync_selected" => self.select_sync_tabs(),
            "search" => self.find = Some(find::Find::default()),
            "clear_scrollback" => {
                let tab = self.tab();
                tab.screen.term.selection = None;
                tab.budget.clear(&mut tab.screen);
                self.find = None;
            }
            "toggle_passthrough" => self.tab().pass = !self.active().pass,
            "close_other_tabs" => self.others(),
            "rename_tab" | "set_tab_color" => self.edit_tab(key),
            "close_tab" => self.close(false),
            "next_tab" => self.activate((self.index + 1) % self.tabs.len()),
            "previous_tab" => self.activate((self.index + self.tabs.len() - 1) % self.tabs.len()),
            k if k.starts_with("select_tab.") => {
                if let Some(i) = ordinal(k) {
                    self.activate(i)
                }
            }

            "new_tab" => self.new_tab(None),
            k if k.starts_with("new_tab_profile.") => {
                self.new_tab(k.strip_prefix("new_tab_profile."))
            }
            "snippets" => self.open_snippets(),
            "save_snippet" => self.selection_snippet(),
            "manage_snippets" => self.open_settings(settings::Target::Snippets),
            "settings" => self.open_settings(settings::Target::Current),
            "about" => self.open_settings(settings::Target::About),
            "show_menu" => self.show_menu(),
            "show_config_path" => {
                self.notice = self.path.display().to_string();
                self.tone = Tone::Info
            }
            "scroll_page_up" | "scroll_page_down" | "scroll_to_top" | "scroll_to_bottom" => {
                use alacritty_terminal::grid::Scroll;
                self.tab().screen.term.scroll_display(match key {
                    "scroll_page_up" => Scroll::PageUp,
                    "scroll_page_down" => Scroll::PageDown,
                    "scroll_to_top" => Scroll::Top,
                    _ => Scroll::Bottom,
                })
            }
            "zoom_in" | "zoom_out" | "zoom_reset" => {
                self.c.font.size = match key {
                    "zoom_in" => (self.c.font.size + 1.).min(96.),
                    "zoom_out" => (self.c.font.size - 1.).max(4.),
                    _ => self.base,
                };
                self.scale(self.dpi)
            }
            _ => (),
        }
    }
    fn accept_key(&mut self, key: winit::keyboard::PhysicalKey, down: bool, repeat: bool) -> bool {
        if self.recovery.blocked() {
            if down && key == winit::keyboard::KeyCode::F5 && self.recovery.retry(repeat) {
                self.dirty = true;
            }
            return false;
        }
        // Tab changes and EOF clear self.held. Remember D until key-up so
        // the same press cannot both end the shell and close its output.
        if key == winit::keyboard::KeyCode::KeyD {
            let was_down = std::mem::replace(&mut self.d_down, down);
            if down
                && (repeat || was_down)
                && self.mods == Mods::CONTROL
                && self.active().finished.is_some()
            {
                return false;
            }
        }
        if repeat
            && down
            && self.snippet_picker().is_some()
            && matches!(
                key,
                winit::keyboard::PhysicalKey::Code(
                    winit::keyboard::KeyCode::Enter
                        | winit::keyboard::KeyCode::NumpadEnter
                        | winit::keyboard::KeyCode::Escape
                )
            )
        {
            return false;
        }
        if repeat && down && !self.active().pass {
            let name = input::name(key);
            if self
                .c
                .bindings
                .get(&input::chord(&name, self.mods))
                .is_some_and(|a| {
                    a.starts_with("sync_")
                        || matches!(a.as_str(), "paste" | "snippets" | "save_snippet")
                })
                || self.c.clipboard.ctrl_copy_paste()
                    && input::ctrl_copy_paste(&name, self.mods) == Some("paste")
            {
                return false;
            }
        }
        self.held.accept(key, down, repeat)
    }

    fn dispatch(&mut self, e: WindowEvent) {
        self.check_device();
        match &e {
            WindowEvent::KeyboardInput {
                event,
                is_synthetic,
                ..
            } => {
                // Re-read the actual state on demand. Lock keys can be
                // remapped, repeated or toggled while another window has focus.
                #[cfg(target_os = "linux")]
                if event.logical_key == winit::keyboard::NamedKey::NumLock
                    || event.physical_key == winit::keyboard::KeyCode::NumLock
                {
                    self.num_lock.take();
                }
                if *is_synthetic
                    || !self.accept_key(event.physical_key, event.state.is_pressed(), event.repeat)
                {
                    return;
                }
                #[cfg(windows)]
                if (self.active().screen.win32_input()
                    || self.sync_input.member(self.active())
                        && self
                            .tabs
                            .iter()
                            .any(|t| self.sync_input.member(t) && t.screen.win32_input()))
                    && let Some(window) = &self.window
                {
                    let native = self.key_source.event(window.id(), event);
                    self.win32_event(
                        native,
                        event.text.as_deref().unwrap_or(""),
                        &event.logical_key,
                    );
                    return;
                }
            }
            WindowEvent::Focused(_)
            | WindowEvent::CursorLeft { .. }
            | WindowEvent::CloseRequested
            | WindowEvent::Moved(_)
            | WindowEvent::Resized(_)
            | WindowEvent::ScaleFactorChanged { .. }
            | WindowEvent::Occluded(_)
            | WindowEvent::RedrawRequested
            | WindowEvent::Destroyed => (),
            _ if self.recovery.blocked() => return,
            _ => (),
        }
        if let WindowEvent::Ime(ime) = &e
            && !self.accept_ime(ime)
        {
            return;
        }
        match e {
            WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                self.scale(scale_factor as f32);
                self.remember();
            }
            WindowEvent::ModifiersChanged(m) => self.mods = m.state(),
            WindowEvent::Ime(Ime::Preedit(s, _)) => {
                self.preedit = s;
                self.dirty = true
            }
            WindowEvent::Ime(Ime::Commit(s)) => {
                if self.dialog.is_some() {
                    self.dialog_key("", &s)
                } else if self.menu.is_none() {
                    if self.list.is_some() {
                        self.list_key("", &s)
                    } else if self.find.is_some() {
                        self.find_key("", &s)
                    } else {
                        self.send(&s)
                    }
                }
                self.dirty = true
            }
            WindowEvent::Ime(Ime::Disabled) => {
                self.preedit.clear();
                self.dirty = true
            }
            WindowEvent::KeyboardInput {
                event,
                is_synthetic: false,
                ..
            } if event.state.is_pressed() && self.preedit.is_empty() => self.key_event(
                &input::name(event.physical_key),
                event.text.as_deref().unwrap_or(""),
                &event.logical_key,
            ),
            WindowEvent::CursorMoved { position, .. } => {
                self.move_pointer((position.x as u32, position.y as u32));
                self.above_window = (-position.y) as u32;
            }
            WindowEvent::CursorLeft { .. } => {
                self.frame.pointer_inside = false;
                self.dirty |= self.over_stats();
                self.cancel_frame_input();
                self.refresh_cursor();
                self.dirty |= self.hover_hit.take().is_some();
            }
            WindowEvent::MouseInput { button, state, .. } => {
                self.click(button, state.is_pressed());
                self.refresh_cursor();
            }
            WindowEvent::Focused(f) => self.focus_changed(f),
            WindowEvent::ThemeChanged(theme) => appearance::report(Some(theme)),
            WindowEvent::MouseWheel { delta, .. } => self.wheel(delta),
            WindowEvent::CloseRequested => {
                if self.dialog.take().is_none() {
                    self.close(true)
                }
                self.dirty = true
            }
            WindowEvent::Moved(_) => self.remember(),
            WindowEvent::Resized(s) => {
                self.pending = Some(s);
                if self.drawable() {
                    self.remember();
                } else {
                    self.redraw_pending = false;
                }
                self.dirty = true
            }
            WindowEvent::Occluded(b) => {
                self.hidden = b;
                if b {
                    self.redraw_pending = false;
                } else {
                    self.remember();
                    self.dirty = true;
                }
            }
            WindowEvent::RedrawRequested => {
                self.redraw_pending = false;
                self.redraw();
            }
            _ => (),
        }
    }
    fn start_timing(&mut self, menu: bool) {
        if let Some(seq) = &mut self.sequence {
            if seq.trace.is_some()
                && let Some(io) = &self.tabs[self.index].io
            {
                io.input.trace_next_input();
            }
            seq.begin(self.tabs[self.index].id, menu);
        } else {
            self.timing = Some((Instant::now(), menu));
        }
    }
    fn num_lock(&mut self) -> Option<bool> {
        #[cfg(target_os = "linux")]
        {
            *self.num_lock.get_or_init(|| {
                let window = self.window.as_ref()?;
                if wayland::is_wayland(window) {
                    self.wayland.num_lock(window)
                } else {
                    native::num_lock()
                }
            })
        }
        #[cfg(windows)]
        {
            use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, VK_NUMLOCK};
            // SAFETY: query the toggle bit on the window's message thread.
            Some(unsafe { GetKeyState(i32::from(VK_NUMLOCK)) } & 1 != 0)
        }
        #[cfg(not(any(windows, target_os = "linux")))]
        None
    }
    fn terminal_shortcut(&self, k: &str, mode: TermMode) -> Option<&str> {
        let action = self.c.bindings.get(&input::chord(k, self.mods))?;
        if self.active().pass && action != "toggle_passthrough" {
            return None;
        }
        // Full-screen programs have no history, so they keep their own paging keys.
        if mode.contains(TermMode::ALT_SCREEN) && action.starts_with("scroll_") {
            return None;
        }
        Some(action)
    }
    fn encoded(&mut self, i: usize, k: &str, text: &str, logical: &Key) -> String {
        let screen = &self.tabs[i].screen;
        input::encode_key(
            k,
            text,
            self.mods,
            *screen.term.mode(),
            screen.backarrow(),
            logical,
            || self.num_lock(),
        )
    }

    fn key_event(&mut self, k: &str, text: &str, logical: &Key) {
        self.route_press(k, text, |app| {
            let source = app.encoded(app.index, k, text, logical);
            app.send_input(!source.is_empty(), |app, i| {
                if i == app.index {
                    app.tabs[i].write_text(&source)
                } else {
                    let data = app.encoded(i, k, text, logical);
                    app.tabs[i].write_text(&data)
                }
            });
        });
    }

    #[cfg(any(windows, test))]
    fn win32_event(&mut self, event: input::win32::Event<'_>, text: &str, logical: &Key) {
        if !event.down {
            // A menu or composition may have started since the press.
            for tab in self.key_owners() {
                if let Some(io) = &tab.io {
                    tab.win32_keys.release(event, &io.input);
                }
            }
            return;
        }
        if !self.focused || self.ime_active || !self.preedit.is_empty() || event.key.vk == 0xe5 {
            // VK_PROCESSKEY belongs to the IME even before its first preedit.
            return;
        }
        let k = input::name(event.physical);
        if event.repeat
            && self.terminal_shortcut(&k, *self.active().screen.term.mode())
                == Some("toggle_passthrough")
        {
            return;
        }
        self.route_press(&k, text, |app| {
            app.send_input(!event.is_modifier(), |app, i| {
                if !app.tabs[i].screen.win32_input() {
                    let data = app.encoded(i, &k, text, logical);
                    return app.tabs[i].write_text(&data);
                }
                let tab = &mut app.tabs[i];
                let Some(io) = &tab.io else {
                    return true;
                };
                tab.win32_keys.press(event, &io.input)
            });
        });
    }

    fn route_press(&mut self, k: &str, text: &str, forward: impl FnOnce(&mut Self)) {
        self.dirty |= !self.cursor_on;
        self.cursor_on = true;
        self.blink = Instant::now() + Duration::from_millis(550);
        if self.dialog.is_some() {
            return self.dialog_key(k, text);
        }
        if k == "escape" && self.drag.take().is_some() {
            self.dirty = true;
            return;
        }
        if self.menu.is_some() {
            self.navigate(k);
            return;
        }
        if self.list.is_some() {
            return self.list_key(k, text);
        }
        if self.find.is_some() {
            if let Some(a) = self.c.bindings.get(&input::chord(k, self.mods)).cloned()
                && (matches!(a.as_str(), "previous_tab" | "next_tab" | "tab_list")
                    || a.starts_with("select_tab."))
            {
                self.act(&a);
                return;
            }
            return self.find_key(k, text);
        }
        if k == "escape" && self.tab().screen.term.selection.take().is_some() {
            self.selecting = None;
            self.dirty = true;
            return;
        }
        if k == "d" && self.mods == Mods::CONTROL && self.active().finished.is_some() {
            self.remove(&[self.active().id]);
            return;
        }
        if self.until.is_none() && !self.notice.is_empty() {
            self.notice.clear();
            self.dirty = true
        }
        if self.active().finished.is_some() && matches!(k, "enter" | "numpadenter") {
            let old = self.active();
            let mut t = Tab::spawn(
                &self.c,
                self.size,
                self.wake.clone(),
                old.title.clone(),
                old.command.clone(),
            );
            t.name = old.name.clone();
            t.color = old.color;
            self.reset_tab_input();
            *self.tab() = t;
            self.dirty = true;
            return;
        }
        let mode = *self.active().screen.term.mode();
        if let Some(a) = self.terminal_shortcut(k, mode).map(str::to_owned) {
            if self.bench && matches!(a.as_str(), "show_menu" | "sync_input") {
                self.start_timing(true)
            }
            self.act(&a);
            return;
        }
        if !self.active().pass
            && self.c.clipboard.ctrl_copy_paste()
            && let Some(a) = input::ctrl_copy_paste(k, self.mods)
        {
            if a == "paste" {
                self.act("paste");
                return;
            }
            if selection::range(&self.active().screen).is_some() {
                // Copying clears the selection so the next Ctrl+C interrupts again.
                self.act("copy");
                self.tab().screen.term.selection = None;
                self.selecting = None;
                return;
            }
        }
        if self.bench && k == "x" {
            self.start_timing(false)
        }
        forward(self);
    }

    fn scale(&mut self, dpi: f32) {
        self.dpi = dpi;
        self.cell = self.fonts.metrics(&self.c.font, dpi);
        self.invalidate_text();
    }
    fn invalidate_text(&mut self) {
        self.fonts.clear();
        self.pending.get_or_insert(self.extent);
        self.dirty = true;
    }
    fn active(&self) -> &Tab {
        &self.tabs[self.index]
    }
    fn tab(&mut self) -> &mut Tab {
        &mut self.tabs[self.index]
    }
    fn pump(&mut self) {
        self.tick += 1;
        let h = &self.c.scrollback;
        let mut has_sequences = false;
        let mut stopped = Vec::new();
        let mut ended = Vec::new();
        let mut remote = None;
        let mut active_finished = false;
        let available = self.display_available();
        for (i, t) in self.tabs.iter_mut().enumerate() {
            let Some(io) = &t.io else { continue };
            if let Some(p) = &mut t.paste {
                if p.is_snippet() {
                    has_sequences = true
                } else if p.pump(&io.input) {
                    t.paste = None
                }
            }
            let max = if i == self.index { 32768 } else { 8192 };
            if io.output.consume_timed(max, |bytes, read| {
                let trace = self
                    .sequence
                    .as_mut()
                    .and_then(|s| s.trace.as_mut())
                    .filter(|_| i == self.index);
                if let Some(trace) = trace {
                    trace.read = read;
                    trace.consuming = Some(Instant::now());
                    t.screen.feed(bytes);
                    trace.parsed = Some(Instant::now());
                } else {
                    t.screen.feed(bytes)
                }
            }) {
                if i == self.index
                    && let Some(f) = &mut self.find
                {
                    f.invalidate(&t.screen)
                }

                if i == self.index
                    && let Some((_, ready)) = &mut self.timing
                {
                    *ready = true
                }
                if self.c.scrolling.scroll_to_bottom_on_output {
                    t.screen
                        .term
                        .scroll_display(alacritty_terminal::grid::Scroll::Bottom)
                }
                let mut ev = t.screen.events.0.borrow_mut().take();
                #[cfg(any(windows, test))]
                if ev.win32_input_ended {
                    t.win32_keys.reset(Some(&io.input), false);
                }
                if let Some(run) = &mut self.soak {
                    run.unexpected |= ev.clipboard.is_some();
                }
                if i != self.index {
                    let mark = t.activity.after(ev.bell, false);
                    self.dirty |= mark != t.activity;
                    t.activity = mark;
                }
                if available
                    && let Some(raw) = ev.clipboard.take()
                    && let Some(data) =
                        clipboard::remote(&raw, &self.c.clipboard, i == self.index && self.focused)
                {
                    remote = Some(data)
                }
                if ev.directory.is_some() {
                    t.dir = ev.directory.take()
                }
                if let Some(s) = ev.title.take() {
                    t.title = history::title(&s);
                    self.dirty = true
                }
                if !ev.reply.is_empty() {
                    if let Some(paste) = &mut t.paste {
                        paste.reply(&io.input, ev.reply.as_bytes());
                    } else {
                        io.input.push(ev.reply.as_bytes());
                    }
                }
                t.budget.sync(
                    &mut t.screen,
                    self.tick,
                    h.max_mib_per_tab.saturating_mul(MIB),
                    h.max_lines_per_tab,
                );
                self.dirty |= i == self.index;
                if io.output.stats().0 != 0 {
                    (self.wake)()
                }
            }
            if let Some(exit) = io.status() {
                if let Some(p) = t.paste.as_ref().filter(|p| p.is_snippet()) {
                    stopped.push((i + 1, p.started()));
                }
                if t.finish(exit, &self.c.tabs) {
                    ended.push(t.id);
                } else {
                    self.sync_input.forget(t.id);
                    if i != self.index {
                        t.activity = t.activity.after(false, true)
                    }
                    active_finished |= i == self.index;
                    self.dirty = true;
                }
            }
        }
        history::shared(
            self.tabs
                .iter_mut()
                .map(|t| (&mut t.budget, &mut t.screen))
                .collect(),
            h.max_mib_total.saturating_mul(MIB),
        );
        if has_sequences {
            self.pump_snippets();
        }
        if let Some(run) = &mut self.soak {
            run.observe(&self.tabs);
        }
        if active_finished {
            self.cancel_input();
        }
        let background = ended.iter().any(|&id| id != self.active().id);
        self.remove(&ended);
        if background {
            self.toast(self.lang.tr("Background tab exited", "背景分頁已結束"))
        }
        if !stopped.is_empty() {
            self.snippet_interrupted(&stopped)
        }
        if !self.tabs.is_empty() {
            self.tab().activity = Activity::None
        }
        if let Some(f) = &mut self.find
            && let Some(t) = self.tabs.get(self.index)
        {
            f.discard_evicted(&t.screen)
        }
        if let Some(text) = remote
            && self.display_available()
        {
            let _ = self.write(copy::Output { text, html: None });
        }
    }
    fn drawable(&self) -> bool {
        let size = self.pending.unwrap_or(self.extent);
        !self.hidden && !self.suspended && size.width != 0 && size.height != 0
    }
    fn resize(&mut self) {
        let Some(ext) = self.pending.take() else {
            return;
        };
        self.extent = ext;
        if ext.width == 0 || ext.height == 0 {
            return;
        }
        // Window size and font scale both change how many whole tabs fit.
        if self.index != 0 || self.offset != 0 {
            self.reveal_tab();
        }
        let (_, _, w, h) = self.margins();
        let size = Size(
            (ext.width.saturating_sub(w) / self.cell.0).max(2) as usize,
            (ext.height.saturating_sub(h) / self.cell.1).max(1) as usize,
        );
        if size != self.size {
            self.find = None;
            self.size = size;
            for t in &mut self.tabs {
                t.screen.term.resize(size);
                let h = &self.c.scrollback;
                t.screen.with_primary(|s| {
                    t.budget.sync(
                        s,
                        self.tick,
                        h.max_mib_per_tab.saturating_mul(MIB),
                        h.max_lines_per_tab,
                    )
                });
                if let Some(io) = &t.io {
                    io.resize(size)
                }
            }
        }
        history::shared(
            self.tabs
                .iter_mut()
                .map(|t| (&mut t.budget, &mut t.screen))
                .collect(),
            self.c.scrollback.max_mib_total.saturating_mul(MIB),
        );
        let force = std::mem::take(&mut self.reconfigure);
        if let Some(g) = &mut self.gpu {
            let changed = (g.texture().width(), g.texture().height()) != (ext.width, ext.height);
            if ((force || changed) && g.resize_surface(ext.width, ext.height).is_err())
                || (changed && g.resize_buffer(ext.width, ext.height).is_err())
            {
                self.display_fault(Fault::Init);
            }
        }
    }
    fn redraw(&mut self) {
        if !self.drawable() || !self.recovery.can_draw(Instant::now()) {
            return;
        }
        self.dirty = false;
        self.resize();
        #[cfg(feature = "perf-probes")]
        if self.cost.as_ref().is_some_and(cost::Cost::parse_only) {
            return;
        }
        if self.recovery == Recovery::Manual {
            return;
        }
        let ext = self.extent;
        let win = self.window.as_ref().unwrap().clone();
        let label = if let Some(status) = &self.active().finished {
            self.lang.session_end(status)
        } else if !self.notice.is_empty() {
            self.notice.clone()
        } else {
            self.active().label().into()
        };
        #[cfg(target_os = "linux")]
        linux_display::set_title(&win, &format!("aconsole — {label}"));
        #[cfg(not(target_os = "linux"))]
        win.set_title(&format!("aconsole — {label}"));
        #[cfg(any(windows, target_os = "linux"))]
        if matches!(self.software, software::Software::Canvas(..)) {
            return self.software_frame(&win);
        }
        if self.gpu.is_none() {
            #[cfg(any(windows, target_os = "linux"))]
            if matches!(self.software, software::Software::Unknown)
                && let Some(target) = native::probe(&win)
            {
                if self.bench {
                    println!("adapter {} Cpu", native::NAME);
                }
                self.fonts.rows = None;
                self.software = software::Software::Canvas(Vec::new(), target);
                return self.software_frame(&win);
            }
            match recovery::create_pixels(&win, ext, ext, self.retry_gl) {
                Ok(mut g) => {
                    #[cfg(any(windows, target_os = "linux"))]
                    {
                        self.software = software::Software::Pixels;
                    }
                    g.enable_vsync(false);
                    if self.bench {
                        println!(
                            "adapter {:?} {:?}",
                            g.adapter().get_info().backend,
                            g.adapter().get_info().device_type
                        );
                    }
                    self.signal.listen(g.device(), self.wake.clone());
                    self.gpu = Some(g);
                }
                Err(_) => {
                    self.display_fault(Fault::Init);
                    return;
                }
            }
        }
        let mut g = self.gpu.take().unwrap();
        let result = {
            if let Some(trace) = self.sequence.as_mut().and_then(|s| s.trace.as_mut()) {
                trace.painting = Some(Instant::now());
            }
            self.paint(g.frame_mut(), false);
            if let Some(trace) = self.sequence.as_mut().and_then(|s| s.trace.as_mut()) {
                trace.painted = Some(Instant::now());
                g.render_with(|encoder, view, context| {
                    // pixels acquires the surface and uploads the buffer before this callback.
                    trace.acquired = Some(Instant::now());
                    context.scaling_renderer.render(encoder, view);
                    Ok(())
                })
            } else {
                g.render()
            }
        };
        self.gpu = Some(g);
        if let Some(fault) = self
            .signal
            .pending()
            .or_else(|| result.err().map(Fault::from))
        {
            self.display_fault(fault);
        } else {
            self.submitted();
        }
    }
    fn submitted(&mut self) {
        #[cfg(any(test, feature = "perf-probes"))]
        if let Some(p) = &mut self.copy_probe {
            p.submitted();
        }
        #[cfg(feature = "perf-probes")]
        if let Some(c) = &mut self.cost {
            c.submitted();
        }
        self.recovery = Recovery::Ready;
        if let Some(frame) = self.recovery_frame.take()
            && let Some(w) = &self.window
        {
            frame.restore(w, self.c.window.hide_title_bar);
        }
        // Layout and overlays can change underneath a stationary pointer.
        if self.frame.pointer_inside {
            self.refresh_cursor();
        }
        if let Some(seq) = &mut self.sequence {
            if let Some(trace) = &mut seq.trace {
                trace.frames += 1;
            }
            let tab = &self.tabs[self.index];
            if let Some(elapsed) = seq.submitted(tab.id, &tab.screen, self.menu.is_some()) {
                if let (Some(trace), Some(io)) = (&seq.trace, &tab.io) {
                    println!(
                        "verified_us {} {}{}",
                        seq.ordinal,
                        elapsed.as_micros(),
                        trace.record(io)
                    );
                } else {
                    println!("verified_us {} {}", seq.ordinal, elapsed.as_micros());
                }
            }
        }
        if self.sequence.is_some() {
            self.menu_frame();
        }
        if let Some((start, true)) = self.timing {
            println!("submit_us {}", start.elapsed().as_micros());
            self.timing = None;
        }
    }
    fn paint(&mut self, frame: &mut [u8], bgra: bool) {
        use alacritty_terminal::index::Point;

        #[cfg(feature = "perf-probes")]
        if self.cost.as_ref().is_some_and(cost::Cost::frozen) {
            return;
        }
        let (cw, ch) = self.cell;
        let mut fonts = std::mem::take(&mut self.fonts);
        let mut canvas = Canvas {
            buf: frame,
            bgra,
            width: self.extent.width,
            height: self.extent.height,
            cw,
            ch,
            dpi: self.dpi,
            fonts: &mut fonts,
            font: &self.c.font,
        };
        let t = &self.tabs[self.index];
        let term = &t.screen.term;
        let grid = term.grid();
        let selected = self
            .find
            .as_ref()
            .and_then(find::Find::hit)
            .or_else(|| selection::range(&t.screen));
        let th = self.theme();
        let top_line = -(grid.display_offset() as i32);
        let marks: Vec<_> = self
            .find
            .as_ref()
            .map(|f| {
                f.visible(top_line, top_line + self.size.1 as i32 - 1)
                    .copied()
                    .collect()
            })
            .unwrap_or_default();
        // Paint all backgrounds first. A spacer must not erase the right half
        // of a full-width glyph, ligature or selection painted by its neighbor.
        let (ox, oy, _, _) = self.margins();
        // Only the retained CPU canvas owns the previous frame. Keep a key
        // for its text area while drawing overlays so intersections invalidate it.
        let border = self.border_width();
        let rows = (bgra && selected.is_none() && self.find.is_none())
            .then(|| canvas.plain_rows(&t.screen, (ox, oy), &self.c.colors, border))
            .flatten();
        let reused = canvas.prepare(rows.as_ref(), self.c.colors.background);
        let position = |p: Point| {
            (
                ox + p.column.0 as u32 * cw,
                oy + (p.line.0 + grid.display_offset() as i32) as u32 * ch,
            )
        };
        // The mark belongs to the interface scheme, so terminal text can vanish
        // on it. Neighboring cells usually share a color, so keep the last answer.
        let mut marked = None;
        let mut colors = |cell: &alacritty_terminal::term::cell::Cell, point| {
            let (mut fg, mut bg) = (rgb(cell.fg, &self.c.colors), rgb(cell.bg, &self.c.colors));
            if cell.flags.contains(Flags::INVERSE) {
                std::mem::swap(&mut fg, &mut bg)
            }
            if selected.is_some_and(|r| selection::contains(&t.screen, r, point)) {
                bg = self.c.colors.selection
            } else if marks.iter().any(|r| r.contains(point)) {
                bg = th.mark;
                fg = match marked {
                    Some((text, shown)) if text == fg => shown,
                    _ => {
                        let c = &self.c.colors;
                        let shown = draw::readable_on(bg, fg, [c.foreground, c.background]);
                        marked = Some((fg, shown));
                        shown
                    }
                }
            }
            (fg, bg)
        };
        if rows.is_none() {
            for item in grid.display_iter() {
                let (x, y) = position(item.point);
                let (_, bg) = colors(item.cell, item.point);
                if bg != self.c.colors.background {
                    canvas.rect(x, y, cw, ch, bg)
                }
            }
        }
        let show_cursor =
            self.cursor_on && t.io.is_some() && term.mode().contains(TermMode::SHOW_CURSOR);
        let cell_width = |p| if t.screen.wide_at(p) { 2 * cw } else { cw };
        // Cursor motion can land on the trailing cell, including after writing
        // a wide character at the right edge. Keep the PTY's position intact.
        let cursor = t.screen.character_start(grid.cursor.point);
        let cursor_width = cell_width(cursor);
        let mut skip_glyph = false;
        for item in grid.display_iter().skip(reused * self.size.0) {
            let cell = item.cell;
            let (x, y) = position(item.point);
            let (mut fg, bg) = colors(cell, item.point);
            if show_cursor && cursor == item.point {
                match self.c.cursor.shape.as_str() {
                    "bar" => canvas.rect(x, y, 2, ch, fg),
                    "underline" => canvas.rect(x, y + ch - 2, cursor_width, 2, fg),
                    _ => {
                        canvas.rect(x, y, cursor_width, ch, fg);
                        fg = bg
                    }
                }
            }
            // A ligature shares a glyph, but each column keeps its own underline.
            let joined = std::mem::take(&mut skip_glyph);
            if cell.flags.intersects(
                Flags::HIDDEN | Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER,
            ) {
                continue;
            }
            if cell.c == ' '
                && cell.extra.is_none()
                && !cell.flags.intersects(Flags::ALL_UNDERLINES)
            {
                continue;
            }
            if !joined {
                let mut text = cell.c.to_string();
                text.extend(cell.zerowidth().unwrap_or_default());
                let col = item.point.column;
                if self.c.font.ligatures && "=-><!".contains(cell.c) && col.0 + 1 < self.size.0 {
                    let next = &grid[item.point.line][col + 1];
                    let map = &self.c.font.codepoint_map;
                    if "=-><".contains(next.c)
                        && next.fg == cell.fg
                        && next.bg == cell.bg
                        && map.font(cell.c) == map.font(next.c)
                    {
                        text.push(next.c);
                        skip_glyph = true;
                    }
                }
                canvas.run(x, y, &text, fg, cell.flags.contains(Flags::BOLD));
            }
            if cell.flags.intersects(Flags::ALL_UNDERLINES) {
                canvas.rect(x, y + ch - 2, cell_width(item.point), 1, fg)
            }
        }
        let (mut x, mut y) = position(cursor);
        if let Some((fx, fy)) = self.list_caret().or_else(|| self.find_caret()) {
            (x, y) = (fx, fy);
        }
        x = x.min(canvas.width.saturating_sub(cw));
        y = y.min(canvas.height.saturating_sub(ch));
        if let Some(w) = &self.window {
            w.set_ime_cursor_area(PhysicalPosition::new(x, y), PhysicalSize::new(cw, ch))
        }
        canvas.fonts.rows = rows;
        self.draw_scroll(&mut canvas);
        self.draw_tabs(&mut canvas);
        self.draw_find(&mut canvas);
        let mut overlays = [bar::Rect::default(); 6];
        if let Some(status) = &t.finished {
            overlays[0] = self.draw_banner(&mut canvas, status);
        }
        self.stats.panel = self.draw_stats(&mut canvas);
        overlays[3] = self.stats.panel.outer;
        if !self.notice.is_empty() {
            overlays[1] = self.draw_toast(&mut canvas, &self.notice);
        }
        if let Some(url) = &self.hover {
            overlays[2] = self.draw_tip(&mut canvas, url);
        }
        overlays[5] = self.draw_tab_tip(&mut canvas);
        self.draw_tab_list(&mut canvas);
        if !self.preedit.is_empty() {
            overlays[4] = self.draw_preedit(&mut canvas, x, y);
        }
        self.frame.overlays = overlays;
        self.draw_menu(&mut canvas);
        self.draw_dialog(&mut canvas);
        self.draw_window_border(&mut canvas, border);
        self.fonts = fonts;
    }
}
impl App {
    /// Leave room for both key hints on narrower terminals.
    fn draw_banner(&self, c: &mut Canvas, status: &Result<u32, String>) -> bar::Rect {
        let th = self.theme();
        let accent = if matches!(status, Ok(0)) {
            th.ok
        } else {
            th.danger
        };
        let text = self.lang.session_end(status);
        let (ox, oy, _, _) = self.margins();
        let w = self.size.0 as u32 * c.cw;
        let cols = (w / c.cw).saturating_sub(3);
        let lines = banner_lines(&text, cols, self.size.1.saturating_sub(1).clamp(1, 3));
        let h = c.ch * lines.len() as u32 + self.px(12.);
        let y = (oy + self.size.1 as u32 * c.ch).saturating_sub(h);
        let fill = mix(th.raised, accent, 0.22);
        c.panel([ox, y, w, h], self.px(6.), fill, accent, th.dark);
        let r = (c.ch / 6).max(3);
        c.dot(ox + c.cw, y + h / 2, r, accent);
        for (i, line) in lines.iter().enumerate() {
            c.label(
                ox + 2 * c.cw,
                y + self.px(6.) + i as u32 * c.ch,
                c.ch,
                line,
                th.fg,
            );
        }
        bar::Rect(ox, y, w, h)
    }
    /// A short notice in a pill at the bottom right of the terminal.
    fn draw_toast(&self, c: &mut Canvas, text: &str) -> bar::Rect {
        let th = self.theme();
        let (ox, oy, _, _) = self.margins();
        let room = self.size.0 as u32 * c.cw;
        let text = ellipsize(text, (room / c.cw).saturating_sub(5));
        let w = (cells(&text) + 3) * c.cw + self.px(4.);
        let h = c.ch + self.px(12.);
        let gap = self.px(10.);
        let x = (ox + room).saturating_sub(w + gap);
        let y = (oy + self.size.1 as u32 * c.ch).saturating_sub(h + gap);
        let edge = match self.tone {
            Tone::Done => th.ok,
            Tone::Error => th.danger,
            Tone::Info => th.border,
        };
        c.panel([x, y, w, h], h / 2, th.raised, edge, th.dark);
        match self.tone {
            Tone::Done => c.check(x + c.cw, y + h / 2 - c.cw / 2, c.cw, th.ok),
            Tone::Error => c.label(x + c.cw, y, h, "!", th.danger),
            Tone::Info => c.dot(x + c.cw + c.cw / 2, y + h / 2, self.px(3.), th.accent),
        }
        c.label(x + 2 * c.cw + self.px(4.), y, h, &text, th.fg);
        bar::Rect(x, y, w, h)
    }
    /// The link under the pointer, in a tooltip near it.
    fn draw_tip(&self, c: &mut Canvas, url: &str) -> bar::Rect {
        let th = self.theme();
        let text = ellipsize(url, (c.width / c.cw).saturating_sub(4).min(80));
        let pad = self.px(6.);
        let w = cells(&text) * c.cw + 2 * pad;
        let h = c.ch + 2 * pad;
        let (px, py) = self.pointer;
        let x = px.min(c.width.saturating_sub(w + 2));
        let below = py + c.ch + self.px(4.);
        let y = if below + h <= c.height {
            below
        } else {
            py.saturating_sub(h + self.px(4.))
        };
        c.panel([x, y, w, h], self.px(5.), th.raised, th.border, th.dark);
        c.text(x + pad, y + pad, &text, th.accent);
        bar::Rect(x, y, w, h)
    }
    /// Text being composed by the input method, at the caret.
    fn draw_preedit(&self, c: &mut Canvas, x: u32, y: u32) -> bar::Rect {
        let th = self.theme();
        let pad = self.px(3.);
        let w = (cells(&self.preedit) * c.cw + 2 * pad).min(c.width);
        let x = x.min(c.width.saturating_sub(w));
        c.boxed([x, y, w, c.ch], self.px(3.), th.raised, th.border);
        c.text(x + pad, y, &self.preedit, th.fg);
        c.rect(x + pad, y + c.ch - 2, w - 2 * pad, 2, th.accent);
        bar::Rect(x, y, w, c.ch)
    }
}
impl ApplicationHandler<()> for App {
    fn exiting(&mut self, _: &ActiveEventLoop) {
        self.save_window();
        // EGL destroys Wayland proxies during drop. Keep the event loop and
        // its display connection alive until graphics and window teardown finish.
        self.gpu = None;
        self.clipboard = None;
        #[cfg(target_os = "linux")]
        {
            self.wayland = Default::default();
        }
        self.window = None;
    }
    fn suspended(&mut self, _: &ActiveEventLoop) {
        self.suspended = true;
        self.redraw_pending = false;
    }
    fn resumed(&mut self, el: &ActiveEventLoop) {
        self.suspended = false;
        if let Some(w) = &self.window {
            self.pending = Some(w.inner_size());
            self.dirty = true;
            self.remember();
            return;
        }
        appearance::report(el.system_theme());
        self.follow_system();
        if let Some(m) = el.primary_monitor()
            && self.dpi != m.scale_factor() as f32
        {
            self.scale(m.scale_factor() as f32)
        }
        let (_, _, w, h) = self.margins();
        let ext = PhysicalSize::new(
            self.cell.0 * self.size.0 as u32 + w,
            self.cell.1 * self.size.1 as u32 + h,
        );
        let attrs = icon::attributes()
            .with_decorations(!self.c.window.hide_title_bar)
            .with_inner_size(ext);
        let w = Arc::new(el.create_window(attrs).expect("window"));
        w.set_ime_allowed(true);
        self.restore(&w, ext);
        if self.dpi != w.scale_factor() as f32 {
            self.scale(w.scale_factor() as f32);
        }
        self.pending = Some(w.inner_size());
        self.window = Some(w);
        if !self.frame.maximized {
            self.remember();
        }
        self.dirty = true;
    }
    fn user_event(&mut self, _: &ActiveEventLoop, _: ()) {
        if let Some(trace) = self.sequence.as_mut().and_then(|s| s.trace.as_mut()) {
            trace.wakes += 1;
        }
        self.queued.store(false, Ordering::Release);
        self.editor_events();
        self.transfer_events();
        self.check_device();
        if !self.tabs.is_empty() {
            self.pump();
            #[cfg(feature = "perf-probes")]
            self.observe_cost();
            self.receive();
            self.receive_snippets();
            if self.find.as_ref().is_some_and(find::Find::pending) {
                self.find_more()
            }
        }
    }
    fn window_event(&mut self, el: &ActiveEventLoop, _: WindowId, e: WindowEvent) {
        if self.tabs.is_empty() {
            el.exit();
            return;
        }
        if let Some(seq) = &mut self.sequence
            && matches!(
                e,
                WindowEvent::KeyboardInput { .. } | WindowEvent::MouseInput { .. }
            )
        {
            seq.received = Some(Instant::now());
        }
        #[cfg(any(test, feature = "perf-probes"))]
        if let Some(p) = &mut self.copy_probe {
            p.event = Some(Instant::now());
        }
        self.dispatch(e);
    }
    fn about_to_wait(&mut self, el: &ActiveEventLoop) {
        let mut next = None;
        self.drag_tick(&mut next);
        self.tip_tick(&mut next);
        self.scroll_tick(&mut next);
        self.reload(&mut next);
        self.follow_system();
        self.measure(&mut next);
        #[cfg(feature = "perf-probes")]
        self.report_cost(&mut next);
        if let Recovery::Timeout(due) = self.recovery
            && self.drawable()
            && due > Instant::now()
        {
            next = Some(next.map_or(due, |n| n.min(due)));
        }
        if !self.recovery.blocked()
            && self.c.cursor.blink
            && self.focused
            && self.drawable()
            && !self.tabs.is_empty()
            && self.active().io.is_some()
            && self
                .active()
                .screen
                .term
                .mode()
                .contains(TermMode::SHOW_CURSOR)
        {
            if Instant::now() >= self.blink {
                self.cursor_on = !self.cursor_on;
                self.dirty = true;
                self.blink = Instant::now() + Duration::from_millis(550)
            }
            next = Some(next.map_or(self.blink, |n| n.min(self.blink)))
        } else {
            self.cursor_on = true
        }
        if let Some(t) = self.until {
            if t <= Instant::now() {
                self.notice.clear();
                self.until = None;
                self.dirty = true
            } else {
                next = Some(next.map_or(t, |n| n.min(t)))
            }
        }
        el.set_control_flow(
            next.map(winit::event_loop::ControlFlow::WaitUntil)
                .unwrap_or(winit::event_loop::ControlFlow::Wait),
        );
        if self.tabs.is_empty() {
            el.exit()
        } else if self.dirty
            && !self.redraw_pending
            && self.recovery.can_draw(Instant::now())
            && self.drawable()
            && let Some(w) = &self.window
        {
            if let Some(trace) = self.sequence.as_mut().and_then(|s| s.trace.as_mut()) {
                trace.requested = Some(Instant::now());
            }
            self.redraw_pending = true;
            w.request_redraw()
        }
    }
}
#[cfg(feature = "perf-probes")]
mod probe;

fn main() {
    if std::env::args_os().skip(1).eq(["--font-license"]) {
        cli::attach_parent_console();
        print!("{}", include_str!("../assets/jetbrains-mono/OFL.txt"));
        return;
    }
    if std::env::args_os().skip(1).eq(["--version"]) {
        cli::attach_parent_console();
        println!("aconsole {}", env!("CARGO_PKG_VERSION"));
        return;
    }
    #[cfg(feature = "perf-probes")]
    if let Ok(mode) = std::env::var("ACONSOLE_PROBE") {
        cli::attach_parent_console();
        return probe::run(&mode);
    }
    if std::env::var_os("ACONSOLE_BENCH").is_some() {
        cli::attach_parent_console();
    }
    let cli = cli::Cli::parse(std::env::args_os().skip(1)).unwrap_or_else(|e| cli::invalid(e));
    let path = cli.file.clone().unwrap_or_else(config::path);
    if let Some(text) = &cli.explain {
        std::process::exit(explain::run(&path, text));
    }
    // Direct invocations and simultaneous terminal launches rendezvous before
    // loading the configuration, opening a display or allocating graphics state.
    let server = if cli.settings {
        match settings::claim(&path) {
            Ok(Some(server)) => Some(server),
            Ok(None) => return settings::report_reuse(),
            Err(e) => {
                cli::attach_parent_console();
                eprintln!("Cannot open settings — {e}");
                std::process::exit(1);
            }
        }
    } else {
        None
    };
    let result = Config::load(&path);
    let error = result.as_ref().err().cloned();
    let c = result.unwrap_or_else(|_| Config::safe());
    let lang = Lang::new(
        &c.ui.language,
        &sys_locale::get_locale().unwrap_or_default(),
    );
    let notice = error.map(|e| lang.error(true, &e)).unwrap_or_default();
    let command = (!cli.settings).then(|| cli.command(&c).unwrap_or_else(|e| cli::invalid(e)));
    #[cfg(target_os = "linux")]
    let fallback = linux_display::retry();
    let mut builder = EventLoop::with_user_event();
    #[cfg(windows)]
    let key_source = input::win32::native::Source::default();
    #[cfg(windows)]
    if !cli.settings {
        key_source.install(&mut builder);
    }
    let el = builder.build().unwrap_or_else(|e| {
        #[cfg(target_os = "linux")]
        if let Some(mut cmd) = fallback {
            use std::os::unix::process::CommandExt;
            eprintln!(
                "{} — {e}",
                lang.tr(
                    "Wayland unavailable, retrying with X11",
                    "Wayland 無法啟動，改用 X11 重試"
                )
            );
            let error = cmd.exec();
            eprintln!("{error}");
        }
        cli::attach_parent_console();
        eprintln!("{} — {e}", lang.tr("Cannot open desktop", "無法開啟桌面"));
        std::process::exit(1)
    });
    let proxy = el.create_proxy();
    let queued = Arc::new(AtomicBool::new(false));
    let flag = queued.clone();
    let wake: Wake = Arc::new(move || {
        if !flag.swap(true, Ordering::AcqRel) {
            let _ = proxy.send_event(());
        }
    });
    let Some((shell, cmd)) = command else {
        return settings::run(
            el,
            settings::Settings::new(path, c, lang),
            wake,
            queued,
            server.unwrap(),
        );
    };
    let size = Size(c.window.initial_columns, c.window.initial_rows);
    let mut first = Tab::spawn(&c, size, wake.clone(), shell, cmd);
    first.name = cli.title;
    let mut app = App::new(c, path, lang, first, wake, queued);
    #[cfg(windows)]
    {
        app.key_source = key_source;
    }
    app.watch_config();
    app.notice = notice;
    app.tone = Tone::Error;
    if !app.notice.is_empty() {
        eprintln!("{} {}", app.path.display(), app.notice)
    }

    el.run_app(&mut app).unwrap();
}
impl App {
    fn new(
        c: Config,
        path: PathBuf,
        lang: Lang,
        first: Tab,
        wake: Wake,
        queued: Arc<AtomicBool>,
    ) -> Self {
        let size = Size(c.window.initial_columns, c.window.initial_rows);
        let tabs = vec![first];
        let mut fonts = Fonts::default();
        let cell = fonts.metrics(&c.font, 1.);
        Self {
            editor: None,
            transfer: None,
            snippet_read: None,
            snippet_start: 0,
            sync_input: SyncInput::Off,
            #[cfg(target_os = "linux")]
            wayland: Default::default(),
            #[cfg(target_os = "linux")]
            num_lock: Default::default(),
            composition: None,
            ime_active: false,
            held: Default::default(),
            #[cfg(windows)]
            key_source: Default::default(),
            d_down: false,
            canceled_ime: false,
            recovery: Recovery::default(),
            recovery_frame: None,
            frame: Default::default(),
            normal: None,
            blink: Instant::now(),
            cursor_on: true,
            stats: Default::default(),
            #[cfg(feature = "perf-probes")]
            cost: cost::Cost::new(),
            #[cfg(any(test, feature = "perf-probes"))]
            copy_probe: copy_probe::Probe::new(),
            watch: None,
            hover: None,
            hover_hit: None,
            bench: std::env::var_os("ACONSOLE_BENCH").is_some(),
            soak: (std::env::var_os("ACONSOLE_BENCH").as_deref()
                == Some(std::ffi::OsStr::new("budgets")))
            .then(Box::default),
            sequence: (std::env::var_os("ACONSOLE_BENCH").as_deref()
                == Some(std::ffi::OsStr::new("verified")))
            .then(|| {
                let mut sequence = benchmark::Sequence::default();
                if std::env::var_os("ACONSOLE_MENUS").is_some() {
                    sequence.menus = Some(Default::default());
                }
                if std::env::var_os("ACONSOLE_TRACE").is_some() {
                    sequence.trace = Some(benchmark::Trace::default());
                }
                sequence
            }),
            timing: None,
            read: None,
            until: None,
            clipboard: None,
            local_button: None,
            find: None,
            list: None,
            tip: None,
            system: Default::default(),
            scrubbing: false,
            scroll_time: Instant::now(),
            selecting: None,
            clicks: None,
            dialog: None,
            drag: None,
            offset: 0,
            signal: Arc::default(),
            focused: true,
            report: None,
            menu: None,
            pointer: (0, 0),
            above_window: 0,
            wheel: wheel::Wheel::default(),
            mods: Mods::empty(),
            preedit: String::new(),
            base: c.font.size,
            fonts,
            dpi: 1.,
            cell,
            c,
            lang,
            path,
            notice: String::new(),
            tone: Tone::Info,
            tabs,
            index: 0,
            size,

            window: None,
            #[cfg(any(windows, target_os = "linux"))]
            software: software::Software::Unknown,
            retry_gl: false,
            gpu: None,
            extent: PhysicalSize::default(),
            pending: None,
            wake,
            queued,
            tick: 0,
            dirty: true,
            redraw_pending: false,
            hidden: false,
            suspended: false,
            reconfigure: false,
        }
    }
}
#[cfg(test)]
mod session_tests;

#[cfg(test)]
impl App {
    fn key(&mut self, k: &str, text: &str) {
        self.key_event(
            k,
            text,
            &Key::Unidentified(winit::keyboard::NativeKey::Unidentified),
        );
    }
    fn fixture(path: PathBuf, script: &str) -> Self {
        let mut c = Config::safe();
        c.window.initial_columns = 80;
        c.window.initial_rows = 24;
        let wake: Wake = Arc::new(|| {});
        let mut cmd = if cfg!(windows) {
            let mut cmd = portable_pty::CommandBuilder::new("cmd.exe");
            cmd.args(["/d", "/c", script]);
            cmd
        } else {
            let mut cmd = portable_pty::CommandBuilder::new("/bin/sh");
            cmd.args(["-c", script]);
            cmd
        };
        cmd.cwd(path.parent().unwrap());
        let first = Tab::spawn(&c, Size(80, 24), wake.clone(), String::new(), cmd);
        assert!(first.io.is_some());
        Self::new(c, path, Lang(false), first, wake, Arc::default())
    }
    fn pump_until(&mut self, ready: impl Fn(&Self) -> bool) {
        let deadline = Instant::now() + Duration::from_secs(if cfg!(windows) { 30 } else { 5 });
        loop {
            self.pump();
            if ready(self) {
                return;
            }
            assert!(
                Instant::now() < deadline,
                "PTY did not reach expected state"
            );
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}
fn banner_lines(mut text: &str, cols: u32, rows: usize) -> Vec<String> {
    let mut lines = Vec::with_capacity(rows);
    while lines.len() + 1 < rows && cells(text) > cols {
        let mut width = 0;
        let mut end = 0;
        for (i, ch) in text.char_indices() {
            width += unicode_width::UnicodeWidthChar::width(ch).unwrap_or(0) as u32;
            if width > cols {
                break;
            }
            end = i + ch.len_utf8();
        }
        if end == 0 {
            break;
        }
        if !text[end..].starts_with(' ')
            && let Some(space) = text[..end].rfind(' ')
        {
            end = space;
        }
        lines.push(text[..end].into());
        text = text[end..].trim_start();
    }
    lines.push(ellipsize(text, cols));
    lines
}

fn ordinal(k: &str) -> Option<usize> {
    k.strip_prefix("select_tab.")?
        .parse::<usize>()
        .ok()?
        .checked_sub(1)
        .filter(|&n| n < 19)
}
#[test]
fn numbers() {
    assert_eq!(ordinal("select_tab.19"), Some(18));
    assert_eq!(ordinal("select_tab.20"), None);
}
/// What happened in a background tab since it was last shown.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Activity {
    #[default]
    None,
    Output,
    Bell,
    Ended,
}
impl Activity {
    fn after(self, bell: bool, exit: bool) -> Self {
        if exit {
            Self::Ended
        } else if bell || self == Self::Bell {
            Self::Bell
        } else {
            Self::Output
        }
    }
}
#[test]
fn markers() {
    use Activity::*;
    assert_eq!(Bell.after(false, false), Bell);
    assert_eq!(None.after(false, false), Output);
    assert_eq!(None.after(false, true), Ended);
}

#[cfg(all(test, target_os = "linux"))]
mod input_tests {
    use super::*;

    fn receiver(dir: &tempfile::TempDir) -> App {
        let path = dir.path().join("test.toml");
        let mut app = App::fixture(
            path,
            "stty raw -echo; printf '\\033]2;ready\\007'; exec cat > bytes",
        );
        app.pump_until(|a| a.active().title == "ready");
        app
    }

    fn received(dir: &tempfile::TempDir, expected: &[u8]) {
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            let data = std::fs::read(dir.path().join("bytes")).unwrap_or_default();
            if data.len() >= expected.len() || Instant::now() > deadline {
                assert_eq!(data, expected);
                return;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn snippet_targets_survive_reorder_but_reject_replacement_and_local_shortcuts() {
        use aconsole::snippets::sequence::Sequence;
        let dirs = std::array::from_fn::<_, 3, _>(|_| tempfile::tempdir().unwrap());
        let mut app = receiver(&dirs[0]);
        for dir in &dirs[1..] {
            app.tabs.push(receiver(dir).tabs.pop().unwrap());
        }
        app.tabs[1].screen.feed(b"\x1b[?1h\x1b[20h\x1b[?2004h");
        app.act("sync_all");
        let all = app.snippet_targets().unwrap();
        app.tabs.swap(1, 2);
        assert_eq!(app.snippet_targets().unwrap(), all);
        app.c.bindings.insert("ctrl+c".into(), "close_tab".into());
        let s = || Sequence::parse("{Ctrl+C}clear{Enter}{Esc}:wq{Enter}{Up}".into(), true).unwrap();
        app.send_snippet(&all, s(), true).unwrap();
        app.send_snippet(
            &all,
            Sequence::parse("{Enter}".into(), false).unwrap(),
            false,
        )
        .unwrap();
        let group = |a: &App, i: usize| SyncInput::Selected([a.tabs[0].id, a.tabs[i].id].into());
        app.set_sync(group(&app, 1));
        let old = app.snippet_targets().unwrap();
        app.set_sync(group(&app, 2));
        assert!(app.send_snippet(&old, s(), true).is_err());
        app.activate(1);
        let local = app.snippet_targets().unwrap();
        assert_eq!(local.ready.len(), 1);
        app.send_snippet(&local, Sequence::parse("!".into(), true).unwrap(), true)
            .unwrap();
        received(&dirs[0], b"\x03clear\r\x1b:wq\r\x1b[A{Enter}");
        received(
            &dirs[1],
            b"\x03clear\r\n\x1b:wq\r\n\x1bOA\x1b[200~{Enter}\x1b[201~",
        );
        received(&dirs[2], b"\x03clear\r\x1b:wq\r\x1b[A{Enter}!");
    }

    #[test]
    fn slow_snippet_recipient_does_not_hold_up_fast_peers() {
        use aconsole::snippets::sequence::Sequence;
        let a = tempfile::tempdir().unwrap();
        let b = tempfile::tempdir().unwrap();
        let mut app = receiver(&a);
        let mut slow = App::fixture(
            b.path().join("test.toml"),
            "stty raw -echo; printf '\\033]2;ready\\007'; while [ ! -f resume ]; do sleep 0.01; done; exec cat > bytes",
        );
        slow.pump_until(|a| a.active().title == "ready");
        app.tabs.push(slow.tabs.pop().unwrap());
        app.act("sync_all");
        let targets = app.snippet_targets().unwrap();
        let text = "a".repeat(2 * MIB);
        let seq =
            Sequence::parse(format!("{text}{{Ctrl+C}}{}", "{Tab}".repeat(128)), true).unwrap();
        app.send_snippet(&targets, seq, true).unwrap();
        app.activate(1);
        app.activate(0);
        app.pump_until(|a| a.active().paste.is_none());
        let next = app.snippet_targets().unwrap();
        assert_eq!((next.ready.len(), next.skipped.len()), (1, 1));
        app.send("!");
        std::fs::write(b.path().join("resume"), []).unwrap();
        app.pump_until(|a| a.tabs[1].paste.is_none());
        let expected = format!("{text}\x03{}", "\t".repeat(128));
        received(&a, format!("{expected}!").as_bytes());
        received(&b, expected.as_bytes());
        for t in &app.tabs {
            assert!(t.io.as_ref().unwrap().input.stats().1 <= MIB);
        }
    }

    #[test]
    fn selected_tabs_exchange_input_once_and_keep_identity_after_reordering() {
        let dirs = std::array::from_fn::<_, 3, _>(|_| tempfile::tempdir().unwrap());
        let mut app = receiver(&dirs[0]);
        for dir in &dirs[1..] {
            app.tabs.push(receiver(dir).tabs.pop().unwrap());
        }
        app.key("a", "a");
        app.act("sync_selected");
        for k in ["up", "space", "enter"] {
            app.key(k, "");
        }
        assert_eq!(app.sync_count(), 2);
        app.key("b", "b");
        app.activate(2);
        app.key("c", "c");
        app.activate(1);
        assert_eq!(app.sync_status(), "Sync paused · 2");
        app.key("d", "d");
        app.act("sync_selected");
        app.key("space", " ");
        app.key("escape", "");
        assert!(!app.sync_input.member(app.active()));
        app.tabs.swap(0, 1);
        app.index = 0;
        app.activate(1);
        app.dispatch(WindowEvent::Ime(Ime::Enabled));
        app.dispatch(WindowEvent::Ime(Ime::Preedit("字".into(), None)));
        app.dispatch(WindowEvent::Ime(Ime::Commit("中文".into())));
        app.dispatch(WindowEvent::Ime(Ime::Disabled));
        app.act("sync_all");
        app.key("e", "e");
        app.activate(0);
        app.key("f", "f");
        app.act("sync_off");
        app.key("g", "g");
        received(&dirs[0], "abc中文ef".as_bytes());
        received(&dirs[1], b"defg");
        received(&dirs[2], "bc中文ef".as_bytes());
    }

    #[test]
    fn sync_encodes_each_mode_and_keeps_automatic_replies_local() {
        let a = tempfile::tempdir().unwrap();
        let b = tempfile::tempdir().unwrap();
        let mut app = receiver(&a);
        app.act("sync_all");
        app.tabs.push(receiver(&b).tabs.pop().unwrap());
        app.tabs[1]
            .screen
            .feed(b"\x1b[?1h\x1b[?67h\x1b[20h\x1b[?2004h");
        app.key("up", "");
        app.key("backspace", "");
        app.key("enter", "\r");
        app.deliver(app.active().id, "text".into());
        // Background output and its cursor report are not input events.
        assert!(app.tabs[1].io.as_ref().unwrap().output.push(b"Z\x1b[6n"));
        app.pump();
        app.activate(1);
        app.key("x", "x");
        received(&a, b"\x1b[A\x7f\rtextx");
        received(&b, b"\x1bOA\x08\r\n\x1b[200~text\x1b[201~\x1b[1;2Rx");
    }

    #[test]
    fn native_and_vt_peers_handle_both_directions_and_release_to_original_owners() {
        use input::win32::{Event, press};
        let a = tempfile::tempdir().unwrap();
        let b = tempfile::tempdir().unwrap();
        let mut app = receiver(&a);
        app.tabs.push(receiver(&b).tabs.pop().unwrap());
        app.tabs[1].screen.feed(b"\x1b[?9001h");
        app.act("sync_all");
        let x = Event {
            text: Some("x"),
            ..press(winit::keyboard::KeyCode::KeyX, 88, 45, 0)
        };
        let logical = Key::Character("x".into());
        app.win32_event(x, "x", &logical);
        app.activate(1);
        app.win32_event(Event { down: false, ..x }, "", &logical);
        app.win32_event(x, "x", &logical);
        app.win32_event(Event { down: false, ..x }, "", &logical);
        app.tabs[0].screen.feed(b"\x1b[?9001h");
        app.win32_event(x, "x", &logical);
        app.act("sync_off");
        app.win32_event(Event { down: false, ..x }, "", &logical);
        app.act("sync_all");
        app.send("!");
        let pair = "\x1b[88;45;120;1;0;1_\x1b[88;45;120;0;0;1_";
        received(&a, format!("xx{pair}!").as_bytes());
        received(&b, format!("{pair}{pair}{pair}!").as_bytes());
    }

    #[test]
    fn a_blocked_peer_cannot_stall_others_or_interleave_its_paste() {
        let a = tempfile::tempdir().unwrap();
        let b = tempfile::tempdir().unwrap();
        let c = tempfile::tempdir().unwrap();
        let mut app = receiver(&a);
        let mut stalled = App::fixture(
            b.path().join("test.toml"),
            "stty raw -echo; printf '\\033]2;ready\\007'; while [ ! -f resume ]; do sleep 0.01; done; exec cat > bytes",
        );
        stalled.pump_until(|a| a.active().title == "ready");
        app.tabs.push(stalled.tabs.pop().unwrap());
        app.tabs.push(receiver(&c).tabs.pop().unwrap());
        app.act("sync_all");
        let data = "abcdefgh".repeat(MIB);
        app.deliver(app.active().id, data.clone());
        app.pump_until(|a| a.tabs[0].paste.is_none() && a.tabs[2].paste.is_none());
        app.key("x", "x");
        assert!(app.notice.contains("tabs · 2"));
        assert!(app.tabs[1].paste.is_some());
        app.open_panel();
        app.key("escape", "");
        for tab in &app.tabs {
            assert!(tab.io.as_ref().unwrap().input.stats().1 <= MIB);
        }
        std::fs::write(b.path().join("resume"), []).unwrap();
        app.pump_until(|a| a.tabs[1].paste.is_none());
        app.send("!");
        received(&b, format!("{data}!").as_bytes());
        let expected = format!("{data}x!");
        received(&a, expected.as_bytes());
        received(&c, expected.as_bytes());
    }

    #[test]
    fn vt_keyboard_modes_reach_the_pty() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = receiver(&dir);
        for sequence in [b"".as_slice(), b"\x1b[?67h\x1b[20h", b"\x1b[?67l\x1b[20l"] {
            for byte in sequence {
                app.tab().screen.feed(&[*byte]);
            }
            for mods in [
                Mods::empty(),
                Mods::CONTROL,
                Mods::ALT,
                Mods::ALT | Mods::CONTROL,
            ] {
                app.mods = mods;
                app.key("backspace", "");
                app.key("enter", "\r");
                app.key("numpadenter", "\r");
            }
        }
        let normal = "\x7f\r\r\x08\r\r\x1b\x7f\x1b\r\x1b\r\x1b\x08\x1b\r\x1b\r";
        let changed = "\x08\r\n\r\n\x7f\r\n\r\n\x1b\x08\x1b\r\n\x1b\r\n\x1b\x7f\x1b\r\n\x1b\r\n";
        received(&dir, format!("{normal}{changed}{normal}").as_bytes());
    }

    #[test]
    fn every_default_shortcut_respects_passthrough_and_screen() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = receiver(&dir);
        for (chord, action) in Config::parse("").unwrap().bindings {
            let mut parts = chord.split('+');
            let key = parts.next_back().unwrap();
            app.mods = Mods::empty();
            for part in parts {
                app.mods |= match part {
                    "ctrl" => Mods::CONTROL,
                    "shift" => Mods::SHIFT,
                    "alt" => Mods::ALT,
                    _ => panic!("unknown modifier {part}"),
                };
            }
            for mode in [TermMode::empty(), TermMode::ALT_SCREEN] {
                app.tab().pass = false;
                let scroll = matches!(
                    action.as_str(),
                    "scroll_page_up" | "scroll_page_down" | "scroll_to_top" | "scroll_to_bottom"
                );
                let expected = (mode.is_empty() || !scroll).then_some(action.as_str());
                assert_eq!(app.terminal_shortcut(key, mode), expected, "{chord}");
                app.tab().pass = true;
                let expected = (action == "toggle_passthrough").then_some(action.as_str());
                assert_eq!(app.terminal_shortcut(key, mode), expected, "{chord}");
            }
        }
    }

    #[test]
    fn keypad_navigation_and_ime_use_the_terminal_after_shortcuts() {
        use winit::keyboard::NamedKey;
        let dir = tempfile::tempdir().unwrap();
        let mut app = receiver(&dir);
        app.tab().screen.feed(b"\x1b[?1h\x1b=");
        app.mods = Mods::CONTROL;
        app.key("pageup", ""); // Bound to previous_tab.
        app.key_event("numpad9", "", &Key::Named(NamedKey::PageUp));
        app.mods = Mods::empty();
        app.key_event("numpad2", "", &Key::Named(NamedKey::ArrowDown));
        app.key_event("f13", "", &Key::Named(NamedKey::F13));
        app.focus_changed(true);
        app.dispatch(WindowEvent::Ime(Ime::Enabled));
        app.dispatch(WindowEvent::Ime(Ime::Preedit("中".into(), None)));
        app.mods = Mods::CONTROL;
        app.dispatch(WindowEvent::Ime(Ime::Commit("中/".into())));
        app.key("slash", "/");
        received(&dir, "\x1b[5;5~\x1bOB\x1b[25~中/\x1f".as_bytes());
    }

    #[test]
    fn legacy_ctrl_bindings_and_passthrough_reach_the_pty_once() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = receiver(&dir);
        app.c.bindings.insert("ctrl+3".into(), "zoom_in".into());
        let size = app.c.font.size;
        app.mods = Mods::CONTROL;
        app.key("3", "3");
        assert!(app.c.font.size > size);
        app.key("0", "0");
        assert_eq!(app.c.font.size, size);
        app.key("2", "2");
        app.mods |= Mods::SHIFT;
        app.key("2", "@"); // Default copy_ansi binding consumes the key.
        app.key("f12", "");
        assert!(app.active().pass);
        app.key("2", "@");
        app.key("3", "#");
        app.mods = Mods::CONTROL;
        app.key("3", "3");
        app.key("0", "0");
        app.key("bracketleft", "[");
        app.key("backspace", "");
        app.key("numpad2", "");
        app.mods |= Mods::ALT;
        app.key("7", "7");
        app.mods = Mods::CONTROL | Mods::SHIFT;
        app.key("f12", "");
        assert!(!app.active().pass);
        app.mods = Mods::empty();
        app.key("x", "x");
        received(&dir, b"\0\0#\x1b0\x1b\x08\x1b[1;5B\x1b\x1fx");
    }

    fn win32(app: &mut App, event: input::win32::Event<'_>) {
        assert!(app.active().screen.win32_input());
        if app.accept_key(event.physical, event.down, event.repeat) {
            app.win32_event(
                event,
                event.text.unwrap_or(""),
                &Key::Unidentified(winit::keyboard::NativeKey::Unidentified),
            );
        }
    }

    #[test]
    fn sync_shortcuts_suppress_repeats_and_pass_through_to_win32() {
        use input::win32::{Event, press};
        use winit::keyboard::KeyCode::*;
        let dir = tempfile::tempdir().unwrap();
        let mut app = receiver(&dir);
        app.c = Config::parse(
            "[keys]\nsync_input='F6'\nsync_off='F7'\nsync_all='F8'\nsync_selected='F9'",
        )
        .unwrap();
        app.tab().screen.feed(b"\x1b[?9001h");
        for code in [F6, F7, F8, F9] {
            let key = code.into();
            assert!(app.accept_key(key, true, false));
            assert!(!app.accept_key(key, true, true));
            assert!(app.accept_key(key, false, false));
        }
        let all = press(F8, 119, 66, 0);
        let release = Event { down: false, ..all };
        win32(&mut app, all);
        win32(&mut app, release);
        assert!(app.sync_input == SyncInput::All);
        app.act("sync_off");
        app.act("toggle_passthrough");
        win32(&mut app, all);
        win32(
            &mut app,
            Event {
                repeat: true,
                ..all
            },
        );
        win32(&mut app, release);
        assert!(app.sync_input == SyncInput::Off);
        received(
            &dir,
            b"\x1b[119;66;0;1;0;1_\x1b[119;66;0;1;0;1_\x1b[119;66;0;0;0;1_",
        );
    }

    #[test]
    fn win32_shortcuts_own_the_whole_press_and_passthrough_keeps_repeat() {
        use input::win32::{Event, press};
        use winit::keyboard::KeyCode::*;
        let dir = tempfile::tempdir().unwrap();
        let mut app = receiver(&dir);
        app.tab().screen.feed(b"\x1b[?9001h");
        app.c.bindings.insert("ctrl+j".into(), "zoom_in".into());
        let size = app.c.font.size;
        let j = press(KeyJ, 74, 36, 8);
        let up = |e| Event { down: false, ..e };
        app.mods = Mods::CONTROL;
        win32(&mut app, j);
        win32(&mut app, up(j));
        assert!(app.c.font.size > size);
        let toggle = press(F12, 123, 88, 24);
        app.mods |= Mods::SHIFT;
        win32(&mut app, toggle);
        win32(
            &mut app,
            Event {
                repeat: true,
                ..toggle
            },
        );
        win32(&mut app, up(toggle));
        assert!(app.active().pass);
        app.mods = Mods::CONTROL;
        win32(&mut app, j);
        win32(
            &mut app,
            Event {
                repeat: true,
                count: 3,
                ..j
            },
        );
        app.mods = Mods::empty();
        app.popup(0, 0, 0);
        win32(&mut app, up(j));
        let esc = press(Escape, 27, 1, 0);
        win32(&mut app, esc);
        win32(&mut app, up(esc));
        assert!(app.menu.is_none());
        app.send("!");
        received(
            &dir,
            b"\x1b[74;36;10;1;8;1_\x1b[74;36;10;1;8;3_\x1b[74;36;10;0;8;1_!",
        );
    }

    #[test]
    fn win32_ime_commit_and_paste_are_atomic_text_without_stray_releases() {
        use input::win32::{Event, press};
        use winit::keyboard::KeyCode::*;
        let dir = tempfile::tempdir().unwrap();
        let mut app = receiver(&dir);
        app.tab().screen.feed(b"\x1b[?9001h\x1b[?2004h");
        let process = press(KeyA, 0xe5, 30, 0);
        win32(&mut app, process);
        win32(
            &mut app,
            Event {
                down: false,
                ..process
            },
        );
        app.dispatch(WindowEvent::Ime(Ime::Enabled));
        let enter = press(Enter, 13, 28, 0);
        win32(&mut app, enter);
        app.dispatch(WindowEvent::Ime(Ime::Preedit("中".into(), None)));
        win32(&mut app, enter);
        app.dispatch(WindowEvent::Ime(Ime::Commit("中文".into())));
        app.dispatch(WindowEvent::Ime(Ime::Disabled));
        win32(
            &mut app,
            Event {
                down: false,
                ..enter
            },
        );
        let ctrl = press(ControlRight, 17, 0x11d, 4);
        win32(&mut app, ctrl);
        app.deliver(app.active().id, "貼上".into());
        win32(
            &mut app,
            Event {
                down: false,
                ..ctrl
            },
        );
        app.send("!");
        received(
            &dir,
            "中文\x1b[17;29;0;1;260;1_\x1b[17;29;0;0;256;1_\x1b[200~貼上\x1b[201~!".as_bytes(),
        );
    }

    #[test]
    fn win32_focus_loss_releases_once_and_mode_reset_forgets_held_keys() {
        use input::win32::{Event, press};
        use winit::keyboard::KeyCode::*;
        let dir = tempfile::tempdir().unwrap();
        let mut app = receiver(&dir);
        app.tab().screen.feed(b"\x1b[?9001h");
        let x = Event {
            text: Some("x"),
            ..press(KeyX, 88, 45, 0)
        };
        let release = Event { down: false, ..x };
        for _ in 0..2 {
            win32(&mut app, x);
            app.focus_changed(false);
            app.focus_changed(true);
            win32(&mut app, Event { repeat: true, ..x });
            win32(&mut app, release);
        }
        win32(&mut app, x);
        assert!(
            app.active()
                .io
                .as_ref()
                .unwrap()
                .output
                .push(b"\x1b[?9001l\x1b[?9001h")
        );
        app.pump();
        win32(&mut app, Event { repeat: true, ..x });
        win32(&mut app, release);
        app.send("!");
        let down = "\x1b[88;45;120;1;0;1_";
        let up = "\x1b[88;45;120;0;0;1_";
        received(&dir, format!("{down}{up}{down}{up}{down}!").as_bytes());
    }

    #[test]
    fn win32_tab_switch_releases_only_to_the_original_pty() {
        use input::win32::{Event, press};
        use winit::keyboard::KeyCode;
        let first = tempfile::tempdir().unwrap();
        let second = tempfile::tempdir().unwrap();
        let mut app = receiver(&first);
        app.tabs.push(receiver(&second).tabs.pop().unwrap());
        for tab in &mut app.tabs {
            tab.screen.feed(b"\x1b[?9001h");
        }
        let j = press(KeyCode::KeyJ, 74, 36, 8);
        win32(&mut app, j);
        app.activate(1);
        win32(&mut app, Event { repeat: true, ..j });
        win32(&mut app, Event { down: false, ..j });
        app.send("!");
        app.activate(0);
        app.send("!");
        received(&first, b"\x1b[74;36;10;1;8;1_\x1b[74;36;10;0;0;1_!");
        received(&second, b"!");
    }

    #[test]
    fn ctrl_j_stays_lf_on_unix_even_with_a_win32_mode_request() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = receiver(&dir);
        app.tab().screen.feed(b"\x1b[?9001h");
        app.c.bindings.insert("ctrl+j".into(), "zoom_in".into());
        app.mods = Mods::CONTROL;
        let size = app.c.font.size;
        app.key("j", "j");
        assert!(app.c.font.size > size);
        app.tab().pass = true;
        app.key("j", "j");
        app.key("j", "j");
        app.mods = Mods::empty();
        app.key("enter", "\r");
        app.key("escape", "");
        app.key("x", "x");
        received(&dir, b"\n\n\r\x1bx");
    }

    #[test]
    fn ctrl_slash_reaches_the_pty_once_per_press() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = receiver(&dir);
        let slash = input::name(winit::keyboard::KeyCode::Slash.into());
        app.mods = Mods::CONTROL;
        app.key(&slash, "/");
        app.key(&slash, "/");
        app.mods = Mods::empty();
        app.key(&slash, "/");
        received(&dir, b"\x1f\x1f/");
    }

    #[test]
    fn application_operators_respect_shortcuts_and_focus_changes() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = receiver(&dir);
        app.tab().screen.feed(b"\x1b=");
        app.mods = Mods::CONTROL;
        app.key("numpadadd", "+"); // Local zoom must not query the keyboard.
        assert!(app.num_lock.get().is_none());
        app.key("0", "0");
        app.tab().pass = true;
        app.num_lock.set(Some(false)).unwrap();
        app.key("numpadadd", "+");
        app.key("numpaddivide", "/");
        app.focus_changed(false);
        app.focus_changed(true);
        assert!(app.num_lock.get().is_none());
        app.num_lock.set(Some(true)).unwrap();
        app.mods = Mods::CONTROL | Mods::ALT;
        app.key("numpadadd", "+");
        app.key("numpaddivide", "/");
        app.tab().screen.feed(b"\x1b>");
        app.key("numpaddivide", "/");
        app.mods = Mods::CONTROL;
        app.key("slash", "/");
        received(&dir, b"\x1bO5k\x1bO5o+/\x1b/\x1f");
    }

    #[test]
    fn application_keypad_preserves_screen_and_tmux_window_numbers() {
        use winit::keyboard::KeyCode;

        let dir = tempfile::tempdir().unwrap();
        let mut app = receiver(&dir);
        app.tab().screen.feed(b"\x1b[?1h\x1b=");
        for (prefix, key, digit) in [("a", KeyCode::Numpad0, "0"), ("b", KeyCode::Numpad9, "9")] {
            app.mods = Mods::CONTROL;
            app.key(prefix, prefix);
            app.mods = Mods::empty();
            app.key(&input::name(key.into()), digit);
        }
        // Keypad operators still follow the mode, while Enter always submits.
        app.key("numpad1", "");
        app.key("numpadadd", "+");
        app.key("numpadenter", "\r");
        app.tab().screen.feed(b"\x1b>");
        app.key("numpadadd", "+");
        app.key("numpadenter", "\r");
        received(&dir, b"\x010\x029\x1bOq\x1bOk\r+\r");
    }

    #[test]
    #[ignore = "requires less and the screen terminfo entry"]
    fn numpad_enter_submits_a_less_search() {
        use winit::keyboard::KeyCode;

        let dir = tempfile::tempdir().unwrap();
        // The screen entry enables application keypad mode without defining kent.
        let mut app = App::fixture(
            dir.path().join("test.toml"),
            "seq 200 | TERM=screen LESS= LESSHISTFILE=- LC_ALL=C less",
        );
        app.pump_until(|a| a.active().screen.term.mode().contains(TermMode::APP_KEYPAD));
        app.send("/125");
        app.key(&input::name(KeyCode::NumpadEnter.into()), "\r");
        // The prompt itself contains 125. Only the result page shows 126.
        app.pump_until(|a| {
            let grid = a.active().screen.term.grid();
            grid.display_iter()
                .map(|c| c.c)
                .collect::<String>()
                .contains("126")
        });
        app.key("q", "q");
        app.pump_until(|a| a.tabs.is_empty());
    }

    #[test]
    fn kept_buttons_stay_local_until_release_across_settings_changes() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = receiver(&dir);
        app.extent = PhysicalSize::new(880, 520);
        app.tab().screen.feed(b"\x1b[?1003h\x1b[?1006h");
        let mut config = app.c.clone();
        app.act("zoom_in");
        let zoom = app.c.font.size;
        let evictions = app.fonts.evictions;
        let (x, y, _, _) = app.margins();
        app.pointer = (x, y);

        // A reported press still needs its release even after opting out.
        app.click(MouseButton::Right, true);
        config.mouse.keep_right_click = true;
        assert!(app.apply_config(config.clone()));
        app.mods = Mods::SHIFT;
        app.click(MouseButton::Right, false);
        app.mods = Mods::empty();
        assert!(app.menu.is_none());
        app.click(MouseButton::Middle, true);
        app.click(MouseButton::Middle, false);

        // A local menu press must not leak motion or a release to the PTY.
        app.click(MouseButton::Right, true);
        assert_eq!(app.menu.as_ref().unwrap().root, 9);
        config.mouse.keep_right_click = false;
        config.mouse.keep_middle_click = true;
        config.mouse.middle_click = "none".into();
        assert!(app.apply_config(config.clone()));
        app.pointer = (0, 0);
        app.motion();
        app.click(MouseButton::Right, false);
        assert_eq!(app.menu.as_ref().unwrap().root, 9);
        app.key("escape", "");
        app.pointer = (x, y);
        app.click(MouseButton::Right, true);
        app.click(MouseButton::Right, false);

        // Even "none" consumes the entire local gesture, including motion.
        app.click(MouseButton::Middle, true);
        config.mouse.keep_middle_click = false;
        assert!(app.apply_config(config.clone()));
        assert!(!app.apply_config(config));
        app.motion();
        app.click(MouseButton::Middle, false);
        assert!(app.menu.is_none() && app.read.is_none());
        assert_eq!(app.c.font.size, zoom);
        assert_eq!(app.fonts.evictions, evictions);
        app.motion();
        app.send("!");
        received(
            &dir,
            b"\x1b[<2;1;1M\x1b[<2;1;1m\x1b[<1;1;1M\x1b[<1;1;1m\
              \x1b[<2;1;1M\x1b[<2;1;1m\x1b[<35;1;1M!",
        );
    }

    fn shift_drag(app: &mut App) {
        app.extent = PhysicalSize::new(880, 520);
        app.c.clipboard.copy_on_select = false;
        let (x, y, _, _) = app.margins();
        app.mods = Mods::SHIFT;
        app.pointer = (x + 1, y + 1);
        app.click(MouseButton::Left, true);
        app.move_pointer((x + 3 * app.cell.0, y + 1));
        app.click(MouseButton::Left, false);
        app.mods = Mods::empty();
        assert!(app.selecting.is_none());
        assert!(selection::range(&app.active().screen).is_some());
        app.dirty = false;
    }

    #[test]
    fn shift_selection_then_click_at_origin_starts_a_fresh_click() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = receiver(&dir);
        app.tab().screen.feed(b"abcdefghi");
        shift_drag(&mut app);
        let (x, y, _, _) = app.margins();
        app.move_pointer((x + 1, y + 1));
        app.click(MouseButton::Left, true);
        app.click(MouseButton::Left, false);
        assert!(selection::range(&app.active().screen).is_none());
        app.click(MouseButton::Left, true);
        app.click(MouseButton::Left, false);
        assert!(selection::range(&app.active().screen).is_some());
    }

    #[test]
    fn shift_selection_clears_on_reported_left_click_without_swallowing_it() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = receiver(&dir);
        app.tab().screen.feed(b"abcdefghi\x1b[?1002h\x1b[?1006h");
        shift_drag(&mut app);
        let first = selection::range(&app.active().screen).unwrap();
        app.pointer.0 += 2 * app.cell.0;
        app.motion();
        assert_eq!(selection::range(&app.active().screen), Some(first));
        app.mods = Mods::SHIFT;
        app.click(MouseButton::Left, true);
        app.click(MouseButton::Left, false);
        assert!(selection::range(&app.active().screen).unwrap().end > first.end);
        app.mods = Mods::empty();
        app.dirty = false;
        app.click(MouseButton::Left, true);
        assert!(app.active().screen.term.selection.is_none());
        assert!(app.dirty);
        app.pointer.0 += app.cell.0;
        app.motion();
        app.click(MouseButton::Left, false);
        app.key("escape", "");
        received(&dir, b"\x1b[<0;6;1M\x1b[<32;7;1M\x1b[<0;7;1m\x1b");
    }

    #[test]
    fn shift_selection_clears_on_input_but_survives_local_actions_and_preedit() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = receiver(&dir);
        app.tab().screen.feed(b"abcdefghi");
        shift_drag(&mut app);
        app.key("shiftleft", "");
        app.popup(0, 0, 0);
        app.key("escape", "");
        assert!(selection::range(&app.active().screen).is_some());
        app.dirty = false;
        app.key("x", "x");
        assert!(app.active().screen.term.selection.is_none());
        assert!(app.dirty);
        app.tab().screen.feed(b"\x1b[?1002h");
        shift_drag(&mut app);
        app.dispatch(WindowEvent::Ime(Ime::Preedit("中".into(), None)));
        assert!(selection::range(&app.active().screen).is_some());
        app.dispatch(WindowEvent::Ime(Ime::Commit("中文".into())));
        assert!(app.active().screen.term.selection.is_none());
        shift_drag(&mut app);
        app.deliver(app.active().id, "paste".into());
        assert!(app.active().screen.term.selection.is_none());
        received(&dir, "x中文paste".as_bytes());
    }

    #[test]
    fn shift_selection_survives_win32_modifiers_until_a_key_is_forwarded() {
        use input::win32::{Event, press};
        use winit::keyboard::KeyCode;
        let dir = tempfile::tempdir().unwrap();
        let mut app = receiver(&dir);
        app.tab().screen.feed(b"abcdefghi\x1b[?1000h\x1b[?9001h");
        shift_drag(&mut app);
        let shift = press(KeyCode::ShiftLeft, 16, 42, 16);
        win32(&mut app, shift);
        win32(
            &mut app,
            Event {
                down: false,
                key: input::win32::Key {
                    flags: 0,
                    ..shift.key
                },
                ..shift
            },
        );
        assert!(selection::range(&app.active().screen).is_some());
        let x = Event {
            text: Some("x"),
            ..press(KeyCode::KeyX, 88, 45, 0)
        };
        win32(&mut app, x);
        assert!(app.active().screen.term.selection.is_none());
        assert!(app.dirty);
        win32(&mut app, Event { down: false, ..x });
        received(
            &dir,
            b"\x1b[16;42;0;1;16;1_\x1b[16;42;0;0;0;1_\x1b[88;45;120;1;0;1_\x1b[88;45;120;0;0;1_",
        );
    }

    #[test]
    fn keeping_both_buttons_preserves_left_drag_wheel_and_shortcuts() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = receiver(&dir);
        app.extent = PhysicalSize::new(880, 520);
        let (x, y, _, _) = app.margins();
        app.pointer = (x, y);
        app.c.mouse.keep_right_click = true;
        app.c.mouse.keep_middle_click = true;
        app.c.mouse.right_click = "paste".into();
        app.c.mouse.middle_click = "none".into();
        app.tab().screen.feed(b"\x1b[?1002h\x1b[?1006h");
        app.mods = Mods::CONTROL | Mods::SHIFT;
        app.click(MouseButton::Right, true);
        app.click(MouseButton::Right, false);
        assert_eq!(app.menu.as_ref().unwrap().root, 9);
        app.key("escape", "");
        app.mods = Mods::ALT;
        app.click(MouseButton::Middle, true);
        app.click(MouseButton::Middle, false);
        app.mods = Mods::empty();
        app.click(MouseButton::Left, true);
        app.pointer.0 += app.cell.0;
        app.motion();
        app.click(MouseButton::Left, false);
        app.wheel(winit::event::MouseScrollDelta::LineDelta(0., 1.));
        app.send("!");
        received(&dir, b"\x1b[<0;1;1M\x1b[<32;2;1M\x1b[<0;2;1m\x1b[<64;2;1M!");
    }

    #[test]
    fn wheel_reports_each_detent_but_shift_scrolls_only_local_history() {
        use winit::event::MouseScrollDelta::LineDelta;
        let dir = tempfile::tempdir().unwrap();
        let mut app = receiver(&dir);
        let (x, y, _, _) = app.margins();
        app.pointer = (x + 1, y + 1);
        app.tab().screen.feed(&[b'\n'; 64]);
        app.tab().screen.feed(b"\x1b[?1000h\x1b[?1006h");
        app.wheel(LineDelta(0., 2.75));
        app.mods = Mods::SHIFT;
        app.wheel(LineDelta(0., 3.));
        assert_eq!(app.active().screen.term.grid().display_offset(), 9);
        app.mods = Mods::empty();
        app.wheel(LineDelta(0., 0.25));
        app.wheel(LineDelta(0., -1.25));
        app.send("!");
        received(&dir, b"\x1b[<64;1;1M\x1b[<64;1;1M\x1b[<65;1;1M!");
    }

    #[test]
    fn escape_and_its_repeats_still_reach_a_live_shell() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = receiver(&dir);
        app.c.tabs.close_on_exit = "always".into();
        let esc = winit::keyboard::KeyCode::Escape.into();
        for repeat in [false, true] {
            assert!(app.accept_key(esc, true, repeat));
            app.key("escape", "");
        }
        received(&dir, b"\x1b\x1b");
        assert!(app.active().io.is_some());
    }

    #[test]
    fn held_modifiers_survive_tab_switches_and_shell_exits() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = receiver(&dir);
        for _ in 0..2 {
            let mut command = portable_pty::CommandBuilder::new("/bin/sh");
            command.args(["-c", "read line || exit 0"]);
            app.tabs.push(Tab::spawn(
                &app.c,
                app.size,
                app.wake.clone(),
                String::new(),
                command,
            ));
        }
        app.activate(2);
        app.dispatch(WindowEvent::ModifiersChanged(Mods::ALT.into()));
        for (index, digit) in ["1", "2", "3"].iter().enumerate() {
            app.key(digit, digit);
            assert_eq!(app.index, index);
        }

        app.dispatch(WindowEvent::ModifiersChanged(Mods::CONTROL.into()));
        let d = winit::keyboard::KeyCode::KeyD.into();
        for remaining in [2, 1] {
            assert!(app.accept_key(d, true, false));
            app.key("d", "d");
            app.pump_until(|a| a.tabs.len() == remaining);
            assert!(!app.accept_key(d, true, true));
            assert!(app.accept_key(d, false, false));
        }
        app.dispatch(WindowEvent::ModifiersChanged(Mods::empty().into()));
        app.key("d", "d");
        received(&dir, b"d");
    }

    #[test]
    fn focus_cleans_once_and_preserves_selection() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = receiver(&dir);
        app.tab()
            .screen
            .feed(b"abc\x1b[?1000h\x1b[?1006h\x1b[?1004h");
        app.tab().pass = true;
        selection::all(&mut app.tab().screen);
        app.press(MouseButton::Left);
        app.mods = Mods::CONTROL;
        app.scrubbing = true;
        app.clicks = Some((app.point(), Instant::now(), 2));
        app.drag = Some(bar::Drag {
            id: app.active().id,
            origin: (0, 0),
            moved: true,
            next: Instant::now(),
        });
        assert!(app.accept_ime(&Ime::Preedit("x".into(), None)));
        app.display_fault(Fault::Timeout);
        assert!(app.report.is_some());
        app.focus_changed(false);
        app.focus_changed(false);
        app.focus_changed(true);
        app.focus_changed(true);
        assert!(app.drag.is_none() && app.clicks.is_none() && !app.scrubbing);
        assert!(app.active().pass && selection::range(&app.active().screen).is_some());
        assert!(!app.accept_ime(&Ime::Commit("x".into())));
        app.click(MouseButton::Left, false);
        app.key("c", "c");
        received(&dir, b"\x1b[<0;1;1M\x1b[<0;1;1m\x1b[O\x1b[Ic");
    }

    #[test]
    fn history_keys_and_ctrl_copy_follow_the_screen() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = receiver(&dir);
        app.tab().screen.feed("line\r\n".repeat(100).as_bytes());
        use alacritty_terminal::grid::Dimensions;
        let offset = |a: &App| a.active().screen.term.grid().display_offset();
        app.mods = Mods::SHIFT;
        app.key("pageup", "");
        assert!(offset(&app) > 0);
        app.mods = Mods::CONTROL | Mods::SHIFT;
        app.key("home", "");
        assert_eq!(offset(&app), app.active().screen.term.grid().history_size());
        app.key("end", "");
        assert_eq!(offset(&app), 0);
        // With the setting off, Ctrl+C interrupts even over a selection.
        app.c.clipboard.ctrl_copy_paste = "off".into();
        selection::all(&mut app.tab().screen);
        app.mods = Mods::CONTROL;
        app.key("c", "c");
        assert!(app.active().screen.term.selection.is_some());
        // With it on, the first Ctrl+C copies and clears the selection; the next one interrupts.
        app.c.clipboard.ctrl_copy_paste = "on".into();
        app.key("c", "c");
        assert!(app.active().screen.term.selection.is_none());
        app.key("c", "c");
        // A full-screen program gets Shift+PageUp itself.
        app.tab().screen.feed(b"\x1b[?1049h");
        app.mods = Mods::SHIFT;
        app.key("pageup", "");
        assert_eq!(offset(&app), 0);
        received(&dir, b"\x03\x03\x1b[5;2~");
    }

    #[test]
    fn closing_a_busy_tab_releases_input_and_search_state() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = receiver(&dir);
        let base = app.active().id;
        let mut command = portable_pty::CommandBuilder::new("/bin/sh");
        command.args(["-c", "stty raw -echo; exec yes activity"]);
        let tab = Tab::spawn(&app.c, app.size, app.wake.clone(), String::new(), command);
        let id = tab.id;
        let io = tab.io.as_ref().unwrap();
        let input = Arc::downgrade(&io.input);
        let output = Arc::downgrade(&io.output);
        app.tabs.push(tab);
        app.pump_until(|a| a.tabs[1].budget.used > 0);
        app.activate(1);
        app.deliver(id, "x".repeat(2 * MIB));
        assert!(
            app.active()
                .paste
                .as_ref()
                .is_some_and(paste::Paste::started)
        );
        app.act("search");
        app.find_key("a", "activity");
        assert!(app.find.is_some());
        app.remove(&[id]);
        assert_eq!(app.active().id, base);
        assert!(app.find.is_none() && app.active().paste.is_none());
        app.pump_until(|_| input.strong_count() == 0 && output.strong_count() == 0);
        app.key("x", "x");
        received(&dir, b"x");
    }

    #[test]
    fn canceled_composition_cannot_follow_a_tab_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = receiver(&dir);
        let other = Tab::spawn(
            &app.c,
            app.size,
            app.wake.clone(),
            String::new(),
            portable_pty::CommandBuilder::new("cat"),
        );
        app.tabs.push(other);
        assert!(!app.ime_active);
        app.dispatch(WindowEvent::Ime(Ime::Enabled));
        assert!(app.ime_active);
        assert!(app.accept_ime(&Ime::Preedit("x".into(), None)));
        app.activate(1);
        assert!(!app.ime_active);
        app.activate(0);
        assert!(!app.accept_ime(&Ime::Commit("x".into())));
        assert!(app.accept_ime(&Ime::Preedit("y".into(), None)));
        assert!(app.accept_ime(&Ime::Commit("y".into())));
    }

    #[test]
    fn faults_block_dispatch_before_dialog_and_terminal() {
        use winit::{
            event::{DeviceId, ElementState, MouseScrollDelta, TouchPhase},
            keyboard::{KeyCode, PhysicalKey},
        };
        let dir = tempfile::tempdir().unwrap();
        let mut app = receiver(&dir);
        let press = |app: &mut App, key, repeat| {
            let key = PhysicalKey::Code(key);
            if app.accept_key(key, true, repeat) {
                app.key(&input::name(key), "x");
            }
        };
        let operations = |app: &mut App| {
            press(app, KeyCode::KeyX, false);
            press(app, KeyCode::Enter, false);
            press(app, KeyCode::F9, false);
            app.dispatch(WindowEvent::Ime(Ime::Commit("bad".into())));
            app.dispatch(WindowEvent::MouseInput {
                device_id: DeviceId::dummy(),
                state: ElementState::Pressed,
                button: MouseButton::Right,
            });
            app.dispatch(WindowEvent::MouseWheel {
                device_id: DeviceId::dummy(),
                delta: MouseScrollDelta::LineDelta(0., 1.),
                phase: TouchPhase::Moved,
            });
            assert!(app.menu.is_none() && app.read.is_none());
        };
        app.tab().screen.feed(b"\x1b[?1000h");
        app.display_fault(Fault::Surface);
        operations(&mut app);
        app.dispatch(WindowEvent::CloseRequested);
        app.dialog.as_mut().unwrap().yes = true;
        app.display_fault(Fault::Surface);
        operations(&mut app);
        assert!(app.dialog.is_some() && app.tabs.len() == 1);
        press(&mut app, KeyCode::F5, true);
        assert_eq!(app.recovery, Recovery::Manual);
        press(&mut app, KeyCode::F5, false);
        assert_eq!(app.recovery, Recovery::Retrying);
        operations(&mut app);
        assert!(app.dialog.is_some());
        app.dialog = None;
        app.recovery = Recovery::Ready;
        app.display_fault(Fault::Memory);
        operations(&mut app);
        assert!(!app.path.exists());
        press(&mut app, KeyCode::F5, false);
        app.recovery = Recovery::Ready;
        press(&mut app, KeyCode::F5, true);
        press(&mut app, KeyCode::F5, false);
        press(&mut app, KeyCode::KeyX, false);
        received(&dir, b"\x1b[15~x");
    }
    #[test]
    fn clipboard_results_expire_on_cancel_and_restart() {
        use std::sync::mpsc::channel;
        let dir = tempfile::tempdir().unwrap();
        let mut app = receiver(&dir);
        let id = app.active().id;
        let request = |a: &mut App| {
            let (tx, rx) = channel();
            a.read = Some((id, rx));
            tx
        };
        for failure in [
            arboard::Error::ContentNotAvailable,
            arboard::Error::ClipboardOccupied,
            arboard::Error::Unknown {
                description: "denied".into(),
            },
        ] {
            request(&mut app).send(Err(failure)).unwrap();
            app.receive();
            assert!(app.read.is_none());
            assert_eq!(app.notice, "Cannot read clipboard");
            assert_eq!(app.tone, Tone::Error);
        }
        drop(request(&mut app));
        app.receive();
        assert!(app.read.is_none());
        request(&mut app)
            .send(Ok("a".repeat(copy::LIMIT + 1)))
            .unwrap();
        app.receive();
        assert_eq!(app.notice, "Paste exceeds 8 MiB");
        for text in ["old", "a\nb"] {
            let tx = request(&mut app);
            if text.contains('\n') {
                tx.send(Ok(text.into())).unwrap();
                app.receive();
                assert!(app.dialog.is_some());
            }
            app.focus_changed(false);
            app.focus_changed(true);
            assert!(tx.send(Ok(text.into())).is_err());
            assert!(app.dialog.is_none());
        }
        let other = Tab::spawn(
            &app.c,
            app.size,
            app.wake.clone(),
            String::new(),
            portable_pty::CommandBuilder::new("cat"),
        );
        app.tabs.push(other);
        let tx = request(&mut app);
        app.activate(1);
        app.activate(0);
        assert!(tx.send(Ok("late".into())).is_err());
        let tx = request(&mut app);
        app.display_fault(Fault::Surface);
        app.recovery = Recovery::Ready;
        assert!(tx.send(Ok("late".into())).is_err());
        request(&mut app).send(Ok("new".into())).unwrap();
        app.receive();
        app.receive();
        received(&dir, b"new");
        let tx = request(&mut app);
        assert!(!app.tabs[0].finish(Ok(1), &app.c.tabs));
        app.key("enter", "");
        assert_ne!(id, app.active().id);
        assert!(tx.send(Ok("old".into())).is_err());
        request(&mut app).send(Ok("old".into())).unwrap();
        app.receive();
        assert!(app.read.is_none() && app.active().paste.is_none());
    }

    #[test]
    fn paste_waits_for_a_visible_change_and_keeps_existing_redraws() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = receiver(&dir);
        app.tab().screen.feed(b"sample\x1b[?2004h");
        let request = |app: &mut App, text: &str| {
            let (tx, rx) = std::sync::mpsc::channel();
            app.read = Some((app.active().id, rx));
            app.dirty = false;
            app.act("paste"); // A second request while the clipboard is busy.
            assert!(!app.dirty);
            tx.send(Ok(text.into())).unwrap();
            app.receive();
        };
        app.dirty = false;
        app.act("paste");
        assert!(app.read.is_some() && !app.dirty);
        app.dirty = true;
        app.act("paste");
        assert!(app.dirty);
        app.cancel_input();
        request(&mut app, "中文");
        assert!(!app.dirty);
        request(&mut app, "no\n");
        assert!(app.dirty && app.dialog.is_some());
        app.dialog_key("escape", "");
        request(&mut app, "yes\n");
        assert!(app.dirty && app.dialog.is_some());
        app.dialog_key("tab", "");
        app.dialog_key("enter", "");
        request(&mut app, "\x1b");
        assert!(app.dirty && app.dialog.is_none());
        received(
            &dir,
            "\x1b[200~中文\x1b[201~\x1b[200~yes\n\x1b[201~".as_bytes(),
        );
    }

    #[test]
    fn stopped_reader_allows_menu_and_resumes_in_order() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = App::fixture(
            dir.path().join("test.toml"),
            "stty raw -echo; printf '\\033]2;ready\\007'; while [ ! -f resume ]; do sleep 0.01; done; exec cat > bytes",
        );
        app.pump_until(|a| a.active().title == "ready");
        let text = "abcdefgh".repeat(MIB / 4);
        app.deliver(app.active().id, text.clone());
        app.pump();
        assert!(app.active().paste.is_some());
        app.heading(0);
        assert!(app.menu.is_some());
        app.menu = None;
        assert!(app.active().io.as_ref().unwrap().input.stats().1 <= MIB);
        std::fs::write(dir.path().join("resume"), []).unwrap();
        app.pump_until(|a| a.active().paste.is_none());
        app.send("!");
        received(&dir, (text + "!").as_bytes());
    }

    #[test]
    fn paste_finishes_through_backpressure_and_faults() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = receiver(&dir);
        app.tab().screen.feed(b"\x1b[?2004h");
        let text = "0123456789".repeat(200000);
        let expected = format!("\x1b[200~{text}\x1b[201~");
        app.deliver(app.active().id, text);
        assert!(app.active().paste.is_some());
        app.focus_changed(false);
        app.display_fault(Fault::Device);
        app.pump_until(|a| a.active().paste.is_none());
        received(&dir, expected.as_bytes());
    }

    #[test]
    fn exited_target_drops_tail_and_blocked_osc_is_consumed() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = App::fixture(
            dir.path().join("test.toml"),
            "stty raw -echo; printf '\\033]2;ready\\007'; head -c 1 >/dev/null; printf '\\033]52;c;YQ==\\007'; exit 3",
        );
        app.pump_until(|a| a.active().title == "ready");
        app.c.clipboard.osc52_write = true;
        app.c.clipboard.osc52_background = true;
        app.deliver(app.active().id, "a".repeat(2 * MIB));
        app.display_fault(Fault::Memory);
        app.pump_until(|a| a.active().io.is_none());
        assert!(app.active().paste.is_none());
        assert!(app.active().screen.events.0.borrow().clipboard.is_none());
        app.recovery = Recovery::Ready;
        app.pump();
        assert!(app.clipboard.is_none());
    }
}

#[test]
fn text_underlines_cover_exactly_the_styled_columns() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = App::fixture(dir.path().join("test.toml"), "exit 0");
    app.cursor_on = false;
    app.c.font.ligatures = true;
    let (cw, ch) = app.cell;
    let (ox, oy, w, h) = app.margins();
    app.extent = PhysicalSize::new(w + 80 * cw, h + 24 * ch);
    let mut pixels = vec![0; (app.extent.width * app.extent.height * 4) as usize];
    app.tab().screen.feed(
        concat!(
            "\x1b[4mA 中、文e\u{301}\x1b[0m\r\n",
            "\x1b[4m=> =\x1b[0m> -\x1b[4m>\x1b[0m",
            "\x1b[3;79H\x1b[4m中",
            "\x1b[4;80H文",
        )
        .as_bytes(),
    );
    for bgra in [false, true] {
        app.paint(&mut pixels, bgra);
        let mut fg = app.c.colors.foreground;
        if bgra {
            fg.reverse();
        }
        for (row, cols, underlined) in [
            (0, 0..9, true),
            (0, 9..10, false),
            (1, 0..4, true),
            (1, 4..7, false),
            (1, 7..8, true),
            (1, 8..9, false),
            (2, 77..78, false),
            (2, 78..80, true),
            (3, 79..80, false), // The last column only holds a wrap placeholder.
            (4, 0..2, true),
            (4, 2..3, false),
        ] {
            let y = oy + (row + 1) * ch - 2;
            for x in ox + cols.start * cw..ox + cols.end * cw {
                let i = ((y * app.extent.width + x) * 4) as usize;
                assert_eq!(
                    pixels[i..i + 3] == fg,
                    underlined,
                    "bgra={bgra}, row={row}, x={x}"
                );
            }
        }
    }
}

#[test]
fn cursor_paints_the_whole_wide_character_from_either_column() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = App::fixture(dir.path().join("test.toml"), "exit 0");
    let (cw, ch) = app.cell;
    let (ox, oy, w, h) = app.margins();
    app.extent = PhysicalSize::new(w + 80 * cw, h + 24 * ch);
    let mut pixels = vec![0; (app.extent.width * app.extent.height * 4) as usize];
    let stride = app.extent.width as usize * 4;
    let offset = |x, y| ((oy + y) as usize * stride) + (ox + x) as usize * 4;

    // The second row is the same text with only the wide glyph in reverse video.
    app.tab()
        .screen
        .feed("A中B\r\nA\x1b[7m中\x1b[0mB".as_bytes());
    for bgra in [false, true] {
        for column in [2, 3] {
            app.tab()
                .screen
                .feed(format!("\x1b[1;{column}H").as_bytes());
            app.paint(&mut pixels, bgra);
            assert_eq!(
                app.active().screen.term.grid().cursor.point.column.0,
                column - 1
            );
            for y in 0..ch {
                let row = |y| &pixels[offset(0, y)..offset(4 * cw, y)];
                assert_eq!(row(y), row(y + ch), "column {column}, row {y}");
            }
        }
    }

    let fg = app.c.colors.foreground;
    let bg = app.c.colors.background;
    app.tab().screen.feed(b"\x1b[1;1H");
    app.paint(&mut pixels, false);
    assert_eq!(pixels[offset(0, 0)..][..3], fg);
    assert_eq!(pixels[offset(cw, 0)..][..3], bg);

    // A wide glyph ending in the last column leaves the cursor on its spacer.
    app.tab().screen.feed("\x1b[1;79H中".as_bytes());
    let x = 78 * cw;
    for (shape, width) in [("bar", 2), ("underline", 2 * cw), ("block", 2 * cw)] {
        app.c.cursor.shape = shape.into();
        app.paint(&mut pixels, false);
        let pixel = |dx| {
            let i = offset(x + dx, ch - 1);
            &pixels[i..i + 3]
        };
        assert_eq!(pixel(0), fg, "{shape}");
        assert_eq!(pixel(width - 1), fg, "{shape}");
        assert_eq!(pixel(width), bg, "{shape}");
    }
}

#[cfg(all(test, target_os = "linux"))]
#[test]
fn retained_rows_match_full_paint() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = App::fixture(dir.path().join("test.toml"), "exec cat");
    let (_, _, w, h) = app.margins();
    app.extent = PhysicalSize::new(w + app.cell.0 * 80, h + app.cell.1 * 24);
    let mut buf = vec![0; (app.extent.width * app.extent.height * 4) as usize];
    for i in 0..48 {
        app.tab()
            .screen
            .feed(format!("#{}{:08}!\r\n", "Z".repeat(54), i).as_bytes());
    }
    app.paint(&mut buf, true);
    app.paint(&mut buf, true);
    assert!(app.fonts.rows.is_some());
    let check = |app: &mut App, buf: &mut [u8], expected| {
        app.paint(buf, true);
        assert_eq!(app.fonts.reused, expected);
        let mut reference = vec![0; buf.len()];
        app.fonts.rows = None;
        app.paint(&mut reference, true);
        assert!(buf == reference);
    };
    check(&mut app, &mut buf, 23);
    app.focus_changed(false);
    check(&mut app, &mut buf, 23);
    app.frame.maximized = true;
    check(&mut app, &mut buf, 0);
    app.frame.maximized = false;
    check(&mut app, &mut buf, 0);
    app.focus_changed(true);
    for i in 0..4 {
        app.tab()
            .screen
            .feed(format!("#{}{:08}!\r\n", "Z".repeat(54), i).as_bytes());
        check(&mut app, &mut buf, 22);
        assert!(app.fonts.rows.is_some());
    }
    app.notice = "toast".into();
    check(&mut app, &mut buf, 23);
    assert!(app.fonts.rows.is_none());
    app.notice.clear();
    check(&mut app, &mut buf, 0);
    app.tab()
        .screen
        .feed("\x1b[2;3H寬a\u{301}\x1b[31m!\x1b[0m".as_bytes());
    check(&mut app, &mut buf, 0);
    selection::all(&mut app.tab().screen);
    check(&mut app, &mut buf, 0);
    app.scroll(4);
    check(&mut app, &mut buf, 0);
}
