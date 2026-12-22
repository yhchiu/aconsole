//! Font fields: a name to type or pick from one list of installed families.
use super::Lang;
use egui::{Id, Key, Modifiers, Popup, Rect, Sense, TextEdit, Ui, pos2, vec2};
use toml::Value;

const ROW: f32 = 26.;
/// Rows shown at once. Only these are laid out.
const VISIBLE: f32 = 8.5;
/// Room for the buttons of an ordered row.
const BUTTONS: f32 = 156.;

/// The installed families and the list that may be open. Every font field shares it.
#[derive(Default)]
pub(super) struct Picker {
    /// Read when a list first opens and kept until the settings process ends.
    names: Option<Vec<String>>,
    open: Option<Open>,
    /// One number per ordered row. It moves with the row and is never used again.
    rows: Vec<u64>,
    next_row: u64,
    /// What this frame shows, for measurements: a list opened, searched, or closed,
    /// and its matches.
    pub(super) shown: Option<(&'static str, usize)>,
    pub(super) reads: usize,
    #[cfg(test)]
    pub(super) drawn: usize,
    #[cfg(test)]
    pub(super) searches: usize,
}

/// State of the one open list, dropped when it closes.
struct Open {
    field: Id,
    query: String,
    /// Positions in the names that match the query.
    hits: Option<Vec<u32>>,
    cursor: usize,
    offset: f32,
    reveal: bool,
    composing: bool,
}

impl Picker {
    /// Read the names if a list just opened without them. The pass is repeated,
    /// so the list never appears empty first.
    pub(super) fn load(&mut self, ctx: &egui::Context, read: impl FnOnce() -> Vec<String>) {
        if self.open.is_some() && self.names.is_none() {
            self.names = Some(read());
            self.reads += 1;
            ctx.request_discard("installed fonts");
        }
    }
    /// Forget the search once its list has closed, whatever closed it.
    pub(super) fn tidy(&mut self, ctx: &egui::Context) {
        if let Some(open) = &self.open
            && !Popup::is_id_open(ctx, list_id(open.field))
        {
            self.open = None;
        }
    }
    pub(super) fn close(&mut self, ctx: &egui::Context) {
        if let Some(open) = self.open.take() {
            Popup::close_id(ctx, list_id(open.field));
        }
    }

    /// Edit `text` directly or replace it with a listed family. `built_in` is what
    /// an empty field stands for.
    pub(super) fn field(
        &mut self,
        ui: &mut Ui,
        field: Id,
        text: &mut String,
        built_in: Option<&str>,
        width: f32,
        l: Lang,
    ) -> bool {
        let ctx = ui.ctx().clone();
        let margin = egui::Margin {
            left: 8,
            right: 28,
            top: 4,
            bottom: 4,
        };
        let hint = built_in.map(|name| name.to_owned() + l.tr(" (built-in)", "（內建預設）"));
        let edit = TextEdit::singleline(text)
            .id(field)
            .hint_text(hint.unwrap_or_default())
            .margin(margin)
            .desired_width(width.min(ui.available_width()) - margin.sum().x);
        let edit = ui.add(edit);
        let mut changed = edit.changed();
        let arrow = Self::arrow(ui, edit.rect, field, l);
        let list = list_id(field);
        let was_open = Popup::is_id_open(&ctx, list);
        // One line has no use for the arrow key, so it opens the list as in other fields.
        let down =
            edit.has_focus() && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::ArrowDown));
        if was_open && arrow.clicked() {
            self.close(&ctx);
            ctx.memory_mut(|m| m.request_focus(field));
        } else if !was_open && (arrow.clicked() || down) {
            Popup::open_id(&ctx, list);
            self.open = Some(Open {
                field,
                query: String::new(),
                hits: None,
                cursor: 0,
                offset: 0.,
                reveal: true,
                composing: false,
            });
        }
        let current = match text.trim() {
            "" => built_in.unwrap_or_default(),
            name => name,
        };
        // Fit the larger side of the field, less the search box and the frame.
        let screen = ctx.content_rect();
        let side = (screen.bottom() - edit.rect.bottom()).max(edit.rect.top() - screen.top());
        let height = (side - 64.).clamp(ROW * 2.5, ROW * VISIBLE);
        let picked = Popup::new(list, ctx.clone(), edit.rect, ui.layer_id())
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .open_memory(None)
            .gap(2.)
            .show(|ui| {
                ui.set_width((edit.rect.width() - 14.).max(180.));
                self.list(ui, current, height, l)
            })
            .and_then(|shown| shown.inner);
        if let Some(name) = picked {
            changed |= *text != name;
            *text = name;
            self.close(&ctx);
            ctx.memory_mut(|m| m.request_focus(field));
        } else if self.open.as_ref().is_some_and(|o| o.field == field)
            && !Popup::is_id_open(&ctx, list)
        {
            // Escape goes back to the field. A click has already chosen where to go.
            self.open = None;
            self.shown = Some(("close", 0));
            if ctx.input(|i| i.key_pressed(Key::Escape)) {
                ctx.memory_mut(|m| m.request_focus(field));
            }
        }
        changed
    }

    /// Edit families in the order they are tried. Rows may repeat a name.
    pub(super) fn ordered(&mut self, ui: &mut Ui, values: &mut Vec<Value>, l: Lang) -> bool {
        enum Step {
            Remove(usize),
            /// Exchange a row with the next one.
            Swap(usize),
        }
        if self.rows.len() != values.len() {
            self.rows.clear();
            for _ in 0..values.len() {
                self.add_row();
            }
        }
        let mut changed = false;
        let mut step = None;
        let count = values.len();
        for (i, value) in values.iter_mut().enumerate() {
            let Value::String(name) = value else { continue };
            let row = row_id(self.rows[i]);
            // An id of its own keeps the focus and text cursor with a moving row.
            ui.scope_builder(egui::UiBuilder::new().id(row), |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.;
                    ui.add_sized([14., 26.], egui::Label::new((i + 1).to_string()));
                    // Buttons go below the name once it would get too short.
                    let room = ui.available_size_before_wrap().x;
                    let beside = room - BUTTONS;
                    let width = if beside < 170. {
                        room
                    } else {
                        beside.min(380.)
                    };
                    changed |= self.field(ui, name_id(row), name, None, width, l);
                    let button = |ui: &mut Ui, enabled, text: &str, hint: &str| {
                        ui.add_enabled(enabled, egui::Button::new(text))
                            .on_hover_text(hint)
                    };
                    let up = button(ui, i > 0, "↑", l.tr("Move up", "上移"));
                    let down = button(ui, i + 1 < count, "↓", l.tr("Move down", "下移"));
                    // At either end the pressed button turns off. Hand its focus on.
                    if up.clicked() {
                        step = Some(Step::Swap(i - 1));
                        if i == 1 && up.has_focus() {
                            down.request_focus();
                        }
                    }
                    if down.clicked() {
                        step = Some(Step::Swap(i));
                        if i + 2 == count && down.has_focus() {
                            up.request_focus();
                        }
                    }
                    let remove = l.tr("Remove", "移除");
                    if ui.button(remove).clicked() {
                        step = Some(Step::Remove(i));
                    }
                });
            });
        }
        match step {
            Some(Step::Remove(i)) => {
                values.remove(i);
                self.rows.remove(i);
            }
            Some(Step::Swap(i)) => {
                values.swap(i, i + 1);
                self.rows.swap(i, i + 1);
            }
            None => (),
        }
        let add = ui.button(l.tr("Add font", "新增字型")).clicked();
        if add {
            values.push("".into());
            let row = self.add_row();
            ui.memory_mut(|m| m.request_focus(name_id(row_id(row))));
        }
        changed || step.is_some() || add
    }
    fn add_row(&mut self) -> u64 {
        self.next_row += 1;
        self.rows.push(self.next_row);
        self.next_row
    }

    /// The button at the end of a field, drawn like the arrow of other lists.
    fn arrow(ui: &mut Ui, field: Rect, id: Id, l: Lang) -> egui::Response {
        let rect = Rect::from_min_max(pos2(field.right() - 26., field.top()), field.max);
        let name = l.tr("Choose an installed font", "選擇已安裝的字型");
        let arrow = ui.interact(rect, id.with("arrow"), Sense::click());
        let enabled = ui.is_enabled();
        arrow.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, enabled, name));
        let visuals = ui.style().interact(&arrow);
        if arrow.hovered() || arrow.has_focus() {
            let inside = rect.shrink(3.);
            ui.painter().rect(
                inside,
                3.,
                visuals.weak_bg_fill,
                visuals.bg_stroke,
                egui::StrokeKind::Inside,
            );
        }
        let mark = Rect::from_center_size(rect.center(), vec2(9., 5.));
        let points = vec![mark.left_top(), mark.right_top(), mark.center_bottom()];
        let color = visuals.fg_stroke.color;
        ui.painter().add(egui::Shape::convex_polygon(
            points,
            color,
            egui::Stroke::NONE,
        ));
        arrow
            .on_hover_cursor(egui::CursorIcon::Default)
            .on_hover_text(name)
    }

    /// The search box and matching families. Returns the chosen one.
    fn list(&mut self, ui: &mut Ui, current: &str, height: f32, l: Lang) -> Option<String> {
        let names = self.names.as_deref()?;
        let open = self.open.as_mut()?;
        let first = open.hits.is_none();
        let search = open.field.with("search");
        // Keys belong to the input method while it composes, even the one that ends it.
        let composing = open.composing;
        ui.input(|i| {
            for event in &i.events {
                if let egui::Event::Ime(ime) = event {
                    open.composing = matches!(ime, egui::ImeEvent::Preedit(s) if !s.is_empty());
                }
            }
        });
        let ignore = composing || open.composing;
        let (up, down, enter) = ui.input_mut(|i| {
            (
                i.count_and_consume_key(Modifiers::NONE, Key::ArrowUp),
                i.count_and_consume_key(Modifiers::NONE, Key::ArrowDown),
                i.consume_key(Modifiers::NONE, Key::Enter),
            )
        });
        let (up, down, enter) = if ignore {
            (0, 0, false)
        } else {
            (up, down, enter)
        };
        if first {
            // The box holds the arrow keys only after a full frame with the focus.
            ui.memory_mut(|m| m.request_focus(search));
            ui.ctx().request_repaint();
        }
        let edit = TextEdit::singleline(&mut open.query)
            .id(search)
            .hint_text(l.tr("Search fonts", "搜尋字型"))
            .margin(egui::Margin::symmetric(8, 4))
            .desired_width(f32::INFINITY);
        let edited = ui.add(edit).changed();
        // Clicking a row or the scroll bar must not take the keyboard away.
        match ui.memory(|m| m.focused()) {
            Some(id) if id == search => (),
            Some(_) => ui.close(),
            None => ui.memory_mut(|m| m.request_focus(search)),
        }
        if edited || first {
            let hits = matching(names, &open.query);
            #[cfg(test)]
            {
                self.searches += 1;
            }
            open.cursor = (hits.iter())
                .position(|&i| first && names[i as usize] == current)
                .unwrap_or(0);
            open.offset = (open.cursor as f32 * ROW - height / 2.).max(0.);
            open.reveal = true;
            self.shown = Some((if first { "open" } else { "search" }, hits.len()));
            open.hits = Some(hits);
        }
        let hits = open.hits.as_deref().unwrap_or_default();
        ui.add_space(4.);
        if hits.is_empty() {
            ui.label(l.tr(
                "No matching fonts. You can still type a name in the field.",
                "沒有符合的字型，仍可直接在欄位輸入名稱。",
            ));
            return None;
        }
        if up + down > 0 {
            open.cursor = (open.cursor + down).saturating_sub(up).min(hits.len() - 1);
            let top = open.cursor as f32 * ROW;
            open.offset = open.offset.clamp((top + ROW - height).max(0.), top);
            open.reveal = true;
        }
        let mut picked = enter.then(|| hits[open.cursor]);
        ui.spacing_mut().item_spacing.y = 0.;
        let mut area = egui::ScrollArea::vertical()
            .id_salt(search)
            .max_height(height)
            .min_scrolled_height(height)
            .auto_shrink([false, true]);
        if std::mem::take(&mut open.reveal) {
            area = area.vertical_scroll_offset(open.offset);
        }
        let cursor = open.cursor;
        let shown = area.show_rows(ui, ROW, hits.len(), |ui, rows| {
            #[cfg(test)]
            {
                self.drawn = rows.len();
            }
            for row in rows {
                let name = names[hits[row] as usize].as_str();
                let button = egui::Button::selectable(row == cursor, name)
                    .right_text("")
                    .truncate()
                    // Tab leaves the list instead of walking through its rows.
                    .sense(Sense::CLICK)
                    .min_size(vec2(ui.available_width(), ROW));
                let row_width = ui.available_width();
                let button = ui.add(button);
                if button.clicked() {
                    picked = Some(hits[row]);
                }
                if button.hovered() {
                    let font = egui::TextStyle::Button.resolve(ui.style());
                    let text = egui::WidgetText::from(name).into_galley(
                        ui,
                        Some(egui::TextWrapMode::Extend),
                        f32::INFINITY,
                        font,
                    );
                    if text.size().x > row_width - 2. * ui.spacing().button_padding.x {
                        button.on_hover_text(name);
                    }
                }
            }
        });
        open.offset = shown.state.offset.y;
        picked.map(|i| names[i as usize].clone())
    }
}

fn row_id(row: u64) -> Id {
    Id::new(("font.fallback", row))
}

fn name_id(row: Id) -> Id {
    row.with("name")
}

fn list_id(field: Id) -> Id {
    field.with("list")
}

fn matching(names: &[String], query: &str) -> Vec<u32> {
    let query = query.trim().to_lowercase();
    (0u32..)
        .zip(names)
        .filter(|(_, name)| query.is_empty() || name.to_lowercase().contains(&query))
        .map(|(i, _)| i)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Event, ImeEvent, PointerButton, Pos2, RawInput};

    /// One field on an otherwise empty page, driven like the settings window.
    struct Page {
        ctx: egui::Context,
        picker: Picker,
        text: String,
        reads: usize,
        changes: usize,
        installed: Vec<String>,
        rect: Rect,
        again: bool,
    }
    impl Page {
        fn new(installed: &[&str]) -> Self {
            let mut page = Self {
                ctx: egui::Context::default(),
                picker: Picker::default(),
                text: String::new(),
                reads: 0,
                changes: 0,
                installed: installed.iter().map(|s| s.to_string()).collect(),
                rect: Rect::NOTHING,
                again: false,
            };
            page.frame(vec![]);
            page
        }
        fn id() -> Id {
            Id::new("field")
        }
        fn frame(&mut self, events: Vec<Event>) {
            let input = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(600., 500.))),
                events,
                ..Default::default()
            };
            let ctx = self.ctx.clone();
            let out = ctx.run(input, |ctx| {
                self.picker.tidy(ctx);
                egui::CentralPanel::default().show(ctx, |ui| {
                    let (id, l) = (Self::id(), Lang(false));
                    if self.picker.field(ui, id, &mut self.text, None, 380., l) {
                        self.changes += 1;
                    }
                    self.rect = ui.ctx().read_response(id).map_or(Rect::NOTHING, |r| r.rect);
                });
                self.picker.load(ctx, || {
                    self.reads += 1;
                    self.installed.clone()
                });
            });
            // The window repaints at once when asked to.
            let delay = out.viewport_output[&egui::ViewportId::ROOT].repaint_delay;
            self.again = delay.is_zero();
        }
        fn click(&mut self, pos: Pos2) {
            for pressed in [true, false] {
                let button = Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed,
                    modifiers: Modifiers::NONE,
                };
                self.frame(vec![Event::PointerMoved(pos), button]);
            }
        }
        fn arrow(&mut self) {
            self.click(self.rect.right_center() - vec2(12., 0.));
            assert!(self.again);
            self.frame(vec![]);
        }
        fn key(&mut self, key: Key) {
            for pressed in [true, false] {
                self.frame(vec![Event::Key {
                    key,
                    physical_key: None,
                    pressed,
                    repeat: false,
                    modifiers: Modifiers::NONE,
                }]);
            }
        }
        fn write(&mut self, text: &str) {
            self.frame(vec![Event::Text(text.into())]);
        }
        fn hits(&self) -> Vec<&str> {
            let (names, open) = (self.picker.names.as_ref(), self.picker.open.as_ref());
            (open.unwrap().hits.iter().flatten())
                .map(|&i| names.unwrap()[i as usize].as_str())
                .collect()
        }
        fn focused(&self) -> bool {
            self.ctx.memory(|m| m.has_focus(Self::id()))
        }
    }
    const SOME: [&str; 5] = [
        "Arial",
        "DejaVu Sans Mono",
        "Noto Sans CJK TC",
        "思源黑體",
        "文泉驛正黑",
    ];

    #[test]
    fn names_are_read_once_when_a_list_first_opens() {
        let mut page = Page::new(&SOME);
        page.click(page.rect.left_center() + vec2(12., 0.));
        page.write("Ty");
        page.write("ped");
        assert_eq!((page.text.as_str(), page.reads), ("Typed", 0));
        assert!(page.picker.names.is_none() && page.picker.open.is_none());
        for _ in 0..5 {
            page.arrow();
            assert_eq!(page.hits(), SOME);
            assert!(!page.focused());
            page.key(Key::Escape);
            assert!(page.picker.open.is_none(), "closing drops the search");
            assert!(page.focused());
        }
        assert_eq!(page.reads, 1);
        assert_eq!(page.text, "Typed");
    }

    #[test]
    fn searching_filters_without_choosing_and_enter_takes_the_marked_row() {
        let mut page = Page::new(&SOME);
        page.arrow();
        let searches = page.picker.searches;
        for _ in 0..4 {
            page.frame(vec![]);
        }
        assert_eq!(
            page.picker.searches, searches,
            "an idle list does not search again"
        );
        page.write("no");
        assert_eq!(page.hits(), ["DejaVu Sans Mono", "Noto Sans CJK TC"]);
        page.write("t");
        assert_eq!(page.hits(), ["Noto Sans CJK TC"]);
        page.write("hing");
        assert!(page.hits().is_empty());
        page.key(Key::Enter);
        assert_eq!((page.changes, page.text.as_str()), (0, ""));
        page.key(Key::Escape);
        // The arrow key opens the list from the field. A new search starts empty.
        page.key(Key::ArrowDown);
        assert_eq!(page.hits(), SOME);
        page.write("黑");
        assert_eq!(page.hits(), ["思源黑體", "文泉驛正黑"]);
        for key in [Key::ArrowUp, Key::ArrowDown, Key::ArrowDown] {
            page.key(key);
        }
        page.key(Key::Enter);
        assert_eq!((page.changes, page.text.as_str()), (1, "文泉驛正黑"));
        assert!(page.focused() && page.picker.open.is_none());
        // Choosing the same family again is not an edit.
        page.arrow();
        assert_eq!(page.picker.open.as_ref().unwrap().cursor, 4);
        page.key(Key::Enter);
        assert_eq!(page.changes, 1);
        // Text typed together with Enter counts before the choice.
        page.arrow();
        let enter = Event::Key {
            key: Key::Enter,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        };
        page.frame(vec![Event::Text("ari".into()), enter]);
        assert_eq!(page.text, "Arial");
    }

    #[test]
    fn the_pointer_chooses_closes_and_keeps_the_keyboard_in_the_search() {
        let mut page = Page::new(&SOME);
        page.arrow();
        let row = |page: &Page, i: f32| page.rect.left_bottom() + vec2(60., 40. + ROW * i);
        page.click(row(&page, 1.5));
        assert_eq!(page.text, "DejaVu Sans Mono");
        page.arrow();
        assert_eq!(page.picker.open.as_ref().unwrap().cursor, 1);
        page.click(pos2(590., 490.));
        assert!(
            page.picker.open.is_none(),
            "a click elsewhere closes the list"
        );
        page.arrow();
        page.arrow();
        assert!(page.picker.open.is_none(), "the arrow closes its own list");
        page.key(Key::ArrowDown);
        page.key(Key::Tab);
        page.frame(vec![]);
        assert!(
            page.picker.open.is_none(),
            "leaving the search closes the list"
        );
        assert_eq!((page.changes, page.reads), (1, 1));
    }

    #[test]
    fn an_input_method_keeps_its_keys() {
        let mut page = Page::new(&SOME);
        page.arrow();
        let ime = |event| vec![Event::Ime(event)];
        page.frame(ime(ImeEvent::Enabled));
        page.frame(ime(ImeEvent::Preedit("ㄏㄟ".into())));
        for key in [Key::ArrowDown, Key::Enter] {
            page.key(key);
        }
        assert_eq!(
            (page.changes, page.picker.open.as_ref().unwrap().cursor),
            (0, 0)
        );
        // The key that commits the text arrives with it.
        let mut commit = ime(ImeEvent::Commit("黑".into()));
        commit.push(Event::Key {
            key: Key::Enter,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        });
        page.frame(commit);
        assert_eq!(page.hits(), ["思源黑體", "文泉驛正黑"]);
        assert_eq!(page.changes, 0);
        page.key(Key::Enter);
        assert_eq!(page.text, "思源黑體");
    }

    /// The ordered list on an otherwise empty page.
    struct Order {
        ctx: egui::Context,
        picker: Picker,
        values: Vec<Value>,
        changes: usize,
        shapes: Vec<(String, Pos2)>,
    }
    impl Order {
        fn new(names: &[&str]) -> Self {
            let mut order = Self {
                ctx: egui::Context::default(),
                picker: Picker::default(),
                values: names.iter().map(|s| Value::from(*s)).collect(),
                changes: 0,
                shapes: vec![],
            };
            order.frame(vec![]);
            order
        }
        fn frame(&mut self, events: Vec<Event>) {
            let input = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(500., 500.))),
                events,
                ..Default::default()
            };
            let ctx = self.ctx.clone();
            let out = ctx.run(input, |ctx| {
                self.picker.tidy(ctx);
                egui::CentralPanel::default().show(ctx, |ui| {
                    let changed = self.picker.ordered(ui, &mut self.values, Lang(false));
                    self.changes += usize::from(changed);
                });
                self.picker.load(ctx, || SOME.map(String::from).to_vec());
            });
            self.shapes = (out.shapes.iter())
                .filter_map(|s| match &s.shape {
                    egui::Shape::Text(t) => {
                        Some((t.galley.text().into(), t.visual_bounding_rect().center()))
                    }
                    _ => None,
                })
                .collect();
        }
        /// Press the button that shows `text`, counted from the top.
        fn press(&mut self, text: &str, row: usize) {
            let found = self.shapes.iter().filter(|s| s.0 == text).nth(row);
            let pos = found.unwrap_or_else(|| panic!("{text} {row}")).1;
            for pressed in [true, false] {
                let button = Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed,
                    modifiers: Modifiers::NONE,
                };
                self.frame(vec![Event::PointerMoved(pos), button]);
            }
            self.frame(vec![]);
        }
        fn names(&self) -> Vec<&str> {
            self.values.iter().map(|v| v.as_str().unwrap()).collect()
        }
        fn write(&mut self, text: &str) {
            self.frame(vec![Event::Text(text.into())]);
        }
        fn key(&mut self, key: Key) {
            for pressed in [true, false] {
                self.frame(vec![Event::Key {
                    key,
                    physical_key: None,
                    pressed,
                    repeat: false,
                    modifiers: Modifiers::NONE,
                }]);
            }
        }
    }

    #[test]
    fn rows_move_and_leave_with_their_own_state() {
        let mut order = Order::new(&[]);
        assert!(order.names().is_empty());
        for name in ["A", "B", "A"] {
            order.press("Add font", 0);
            order.write(name);
        }
        assert_eq!(order.names(), ["A", "B", "A"]);
        // The last row still has the focus. It keeps it while moving up.
        order.changes = 0;
        for expected in [["A", "A", "B"], ["A", "A", "B"]] {
            let ids = order.picker.rows.clone();
            order
                .ctx
                .memory_mut(|m| m.request_focus(name_id(row_id(ids[2]))));
            order.press("↑", 2);
            assert_eq!(order.names(), expected);
            order.press("↓", 1);
            assert_eq!(order.names(), ["A", "B", "A"]);
            assert_eq!(order.picker.rows, ids);
        }
        assert_eq!(order.changes, 4);
        // The ends do not move any further.
        order.press("↑", 0);
        order.press("↓", 2);
        assert_eq!((order.changes, order.names()), (4, vec!["A", "B", "A"]));
        // Typing after a move reaches the row it started in, even among equal names.
        let moving = order.picker.rows[2];
        order.press("↑", 2);
        order.press("↑", 1);
        assert_eq!(order.picker.rows[0], moving);
        order
            .ctx
            .memory_mut(|m| m.request_focus(name_id(row_id(moving))));
        order.frame(vec![]);
        order.key(Key::End);
        order.write("1");
        assert_eq!(order.names(), ["A1", "A", "B"]);
        // Removing a row does not hand its state to the next one.
        order.press("Remove", 0);
        assert_eq!(order.names(), ["A", "B"]);
        order.write("lost");
        assert_eq!(order.names(), ["A", "B"]);
        order.press("Remove", 1);
        order.press("Remove", 0);
        assert!(order.names().is_empty() && order.picker.rows.is_empty());
        // A list changed elsewhere, such as by a reset, gets new rows.
        order.values = vec!["C".into(), "D".into()];
        order.frame(vec![]);
        assert_eq!(order.picker.rows.len(), 2);
        assert!(!order.picker.rows.contains(&moving));
    }

    #[test]
    fn keyboard_moves_keep_a_button_focused_at_the_ends() {
        let mut order = Order::new(&["A", "B"]);
        let focus = |order: &Order| order.ctx.memory(|m| m.focused());
        order
            .ctx
            .memory_mut(|m| m.request_focus(name_id(row_id(order.picker.rows[1]))));
        order.frame(vec![]);
        for _ in 0..2 {
            order.key(Key::Tab);
        }
        order.key(Key::Space);
        assert_eq!(order.names(), ["B", "A"]);
        order.frame(vec![]);
        assert!(focus(&order).is_some(), "the other button takes the focus");
        order.key(Key::Space);
        assert_eq!(order.names(), ["A", "B"]);
    }

    #[test]
    fn a_row_shares_the_list_and_changes_only_itself() {
        let mut order = Order::new(&["Arial", "Arial"]);
        let second = name_id(row_id(order.picker.rows[1]));
        order.ctx.memory_mut(|m| m.request_focus(second));
        order.frame(vec![]);
        order.key(Key::ArrowDown);
        order.write("noto");
        order.key(Key::Enter);
        assert_eq!(order.names(), ["Arial", "Noto Sans CJK TC"]);
        assert!(order.ctx.memory(|m| m.has_focus(second)));
        assert_eq!(order.changes, 1);
    }

    #[test]
    fn long_lists_lay_out_only_visible_rows() {
        let names: Vec<_> = (0..12_000).map(|i| format!("Family {i:05}")).collect();
        let mut page = Page::new(&[]);
        page.installed = names;
        page.installed[7] = "Long name ".repeat(40);
        page.arrow();
        assert_eq!(page.hits().len(), 12_000);
        assert!(
            (1..=10).contains(&page.picker.drawn),
            "{}",
            page.picker.drawn
        );
        for _ in 0..30 {
            page.key(Key::ArrowDown);
        }
        let open = page.picker.open.as_ref().unwrap();
        assert_eq!(open.cursor, 30);
        let top = 30. * ROW - open.offset;
        assert!((0. ..=(VISIBLE - 1.) * ROW + 1.).contains(&top), "{top}");
        for _ in 0..50 {
            page.write("1");
            page.key(Key::Backspace);
        }
        assert_eq!(page.hits().len(), 12_000);
        assert!(page.picker.drawn <= 10);
        page.key(Key::Enter);
        assert_eq!(page.text, "Family 00000");
        // An empty library still accepts typing.
        let mut page = Page::new(&[]);
        page.arrow();
        assert!(page.hits().is_empty());
        page.key(Key::Escape);
        page.write("Mine");
        assert_eq!(page.text, "Mine");
    }
}
