use super::*;
use std::collections::{BTreeMap, BTreeSet};
pub fn tags(n: &Note) -> BTreeSet<String> {
    n.title
        .split_whitespace()
        .chain(n.content.split_whitespace())
        .filter_map(|word| {
            let tag = word
                .strip_prefix('#')?
                .trim_end_matches(['.', ',', ';', ':', ')', '!', '?']);
            (!tag.is_empty()
                && tag
                    .chars()
                    .all(|ch| ch.is_alphanumeric() || ch == '_' || ch == '-'))
            .then(|| tag.to_lowercase())
        })
        .collect()
}
enum EntryIcon {
    Fluent(&'static str),
    Google(TextureId),
}
fn entry(
    ui: &mut Ui,
    c: Colors,
    code: EntryIcon,
    name: &str,
    count: Option<usize>,
    active: bool,
) -> bool {
    let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), 36.), Sense::click());
    let t = hover(ui, &r);
    let sel =
        ui.ctx()
            .animate_bool_with_time(r.id.with("selected"), active, ui.style().animation_time);
    ui.painter()
        .rect_filled(rect, 6., mix(mix(c.rail, c.hover, t), c.tint, sel));
    let mid = rect.left_center();
    if sel > 0. {
        ui.painter().rect_filled(
            Rect::from_center_size(mid + vec2(2., 0.), vec2(3., sel * 18.)),
            2.,
            c.accent,
        );
    }
    let ink = if active { c.accent } else { c.ink };
    let center = mid + vec2(20., 0.);
    match code {
        EntryIcon::Fluent(symbol) => icon(ui, center, symbol, 19., ink),
        EntryIcon::Google(texture) => google_icon(ui, center, texture),
    }
    caption(
        ui,
        mid + vec2(38., 0.),
        name,
        if active {
            bold(13.)
        } else {
            FontId::proportional(13.)
        },
        ink,
        rect.width() - if count.is_some() { 70. } else { 45. },
    );
    if let Some(v) = count {
        ui.painter().text(
            rect.right_center() - vec2(9., 0.),
            Align2::RIGHT_CENTER,
            v,
            FontId::proportional(12.),
            c.muted,
        );
    }
    r.on_hover_cursor(CursorIcon::PointingHand).clicked()
}
impl App {
    fn filter(&mut self, name: &str) {
        self.scope = name.into();
        self.query.clear();
        self.refresh();
        if let Some(k) = self.rows.first().cloned() {
            self.select(k)
        }
    }
    pub(super) fn navigation(&mut self, ui: &mut Ui, c: Colors) {
        ui.add_space(4.);
        ui.spacing_mut().item_spacing.y = 3.;
        let (head, _) = ui.allocate_exact_size(vec2(ui.available_width(), 55.), Sense::hover());
        let center = head.left_center() + vec2(18., 0.);
        if let Some(logo) = &self.logo {
            let tile = Rect::from_center_size(center, Vec2::splat(36.));
            let cat = ui
                .interact(tile, Id::new("cat"), Sense::click())
                .on_hover_cursor(CursorIcon::PointingHand);
            if cat.clicked() {
                Sound::Meow.play(self.workspace.muted);
            }
            let bounce = ui.ctx().animate_bool_with_time(
                cat.id.with("press"),
                cat.is_pointer_button_down_on(),
                ui.style().animation_time * 0.5,
            );
            egui::Image::new((logo.id(), tile.size())).paint_at(ui, tile.shrink(2. * bounce));
        }
        caption(ui, center + vec2(27., 0.), "Cotes", bold(22.), c.ink, 130.);
        ui.add_space(8.);
        if primary(ui, c, ui.available_width()) {
            self.new_note()
        }
        ui.add_space(16.);
        let pinned = self.book.notes.values().filter(|n| n.pinned).count();
        if entry(
            ui,
            c,
            EntryIcon::Fluent(ic::DOCUMENT_TEXT),
            tr!("Все заметки", "All notes"),
            Some(self.book.notes.len()),
            self.scope.is_empty(),
        ) {
            self.filter("")
        }
        if entry(
            ui,
            c,
            EntryIcon::Fluent(ic::PIN),
            tr!("Закреплённые", "Pinned"),
            Some(pinned),
            self.scope == "*",
        ) {
            self.filter("*")
        }
        ui.add_space(19.);
        let (section, _) = ui.allocate_exact_size(vec2(ui.available_width(), 26.), Sense::hover());
        caption(
            ui,
            section.left_center() + vec2(11., 0.),
            tr!("Теги", "Tags"),
            bold(13.),
            c.muted,
            120.,
        );
        let mut counts = BTreeMap::new();
        for set in self.tags.values() {
            for tag in set {
                *counts.entry(tag.clone()).or_insert(0) += 1;
            }
        }
        if counts.is_empty() {
            ui.add_space(3.);
            ui.horizontal_wrapped(|ui| {
                ui.add_space(6.);
                ui.label(
                    RichText::new(tr!("Добавьте #тег в текст", "Add a #tag to a note"))
                        .size(12.)
                        .color(c.muted),
                );
            });
        } else {
            ScrollArea::vertical()
                .id_salt("tags")
                .max_height((ui.available_height() - 110.).max(45.))
                .show(ui, |ui| {
                    for (tag, count) in counts {
                        if entry(
                            ui,
                            c,
                            EntryIcon::Fluent(ic::TAG),
                            &tag,
                            Some(count),
                            self.scope == tag,
                        ) {
                            self.filter(&tag)
                        }
                    }
                });
        }
        ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
            ui.add_space(8.);
            if entry(
                ui,
                c,
                EntryIcon::Fluent(ic::SETTINGS),
                tr!("Настройки", "Settings"),
                None,
                false,
            ) {
                Sound::Gear.play(self.workspace.muted);
                self.page = Page::Appearance;
                self.settings = true
            }
            if entry(
                ui,
                c,
                EntryIcon::Google(self.google_mark.id()),
                if self.online {
                    "Google Drive"
                } else {
                    tr!("Аккаунт Google", "Google account")
                },
                None,
                false,
            ) {
                self.page = Page::Account;
                self.settings = true
            }
            ui.add_space(5.);
            ui.separator();
        });
    }
    pub(super) fn list(&mut self, ui: &mut Ui, c: Colors, compact: bool) {
        ui.spacing_mut().item_spacing = vec2(3., 4.);
        ui.add_space(12.);
        ui.horizontal(|ui| {
            if compact && tool(ui, c, ic::PANEL_LEFT, tr!("Навигация", "Navigation"), false)
            {
                self.drawer = true
            }
            let label = match self.scope.as_str() {
                "" => tr!("Все заметки", "All notes"),
                "*" => tr!("Закреплённые", "Pinned"),
                tag => tag,
            };
            let width = ui.available_width() - if compact { 34. } else { 0. };
            let (rect, _) = ui.allocate_exact_size(vec2(width, 36.), Sense::hover());
            caption(
                ui,
                rect.left_center() + vec2(4., 0.),
                label,
                bold(if compact { 16. } else { 19. }),
                c.ink,
                width - 4.,
            );
            if compact
                && tool(
                    ui,
                    c,
                    ic::COMPOSE,
                    tr!("Новая заметка   Ctrl+N", "New note   Ctrl+N"),
                    false,
                )
            {
                self.new_note()
            }
        });
        ui.add_space(5.);
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 35.), Sense::hover());
        ui.painter().rect(
            rect,
            6.,
            c.paper,
            Stroke::new(1., c.line),
            StrokeKind::Inside,
        );
        icon(
            ui,
            rect.left_center() + vec2(17., 0.),
            ic::SEARCH,
            17.,
            c.muted,
        );
        let search = ui.put(
            rect.shrink2(vec2(32., 5.)),
            WordEdit(
                TextEdit::singleline(&mut self.query)
                    .id(Id::new("search"))
                    .frame(false)
                    .font(FontId::proportional(14.))
                    .hint_text(RichText::new(tr!("Поиск", "Search")).color(c.faint))
                    .desired_width(f32::INFINITY),
            ),
        );
        if search.has_focus() {
            ui.painter().line_segment(
                [
                    rect.left_bottom() + vec2(3., -1.),
                    rect.right_bottom() - vec2(3., 1.),
                ],
                Stroke::new(2., c.accent),
            );
        }
        if self.query.is_empty() {
            ui.painter().text(
                rect.right_center() - vec2(9., 0.),
                Align2::RIGHT_CENTER,
                "Ctrl+F",
                FontId::proportional(11.),
                c.faint,
            );
        } else {
            let at = rect.right_center() - vec2(15., 0.);
            icon(ui, at, ic::DISMISS, 16., c.muted);
            if ui
                .interact(
                    Rect::from_center_size(at, Vec2::splat(24.)),
                    Id::new("clear"),
                    Sense::click(),
                )
                .clicked()
            {
                self.query.clear();
                self.refresh()
            }
        }
        if search.changed() {
            self.refresh()
        }
        ui.add_space(2.);
        self.sort_menu(ui, c);
        ui.add_space(2.);
        if self.rows.is_empty() {
            ui.vertical_centered(|ui| {
                ui.add_space(24.);
                ui.label(
                    RichText::new(if !self.query.is_empty() {
                        tr!("Ничего не найдено", "No results")
                    } else {
                        tr!("Здесь пока пусто", "No notes yet")
                    })
                    .size(14.)
                    .color(c.muted),
                );
            });
        }
        struct Pin(String);
        let mut dropped = None;
        let mut select = None;
        ScrollArea::vertical()
            .id_salt((
                "notes",
                &self.scope,
                &self.query,
                self.workspace.sort,
                self.workspace.auto_pins,
            ))
            .show_rows(ui, 78., self.rows.len(), |ui, range| {
                if DragAndDrop::has_payload_of_type::<Pin>(ui.ctx()) {
                    let clip = ui.clip_rect();
                    if let Some(p) = ui
                        .ctx()
                        .pointer_interact_pos()
                        .filter(|p| clip.contains(*p))
                    {
                        let speed =
                            (clip.top() + 32. - p.y).max(0.) - (p.y - clip.bottom() + 32.).max(0.);
                        if speed != 0. {
                            ui.scroll_with_delta_animation(
                                vec2(0., speed * ui.input(|i| i.stable_dt.min(0.05)) * 15.),
                                egui::style::ScrollAnimation::none(),
                            );
                            ui.ctx().request_repaint();
                        }
                    }
                }
                for idx in range {
                    let key = &self.rows[idx];
                    let n = &self.book.notes[key];
                    let (rect, _) =
                        ui.allocate_exact_size(vec2(ui.available_width(), 78.), Sense::hover());
                    let id = Id::new(("row", key));
                    let r = if n.pinned {
                        let row = ui
                            .interact(
                                rect.expand2(vec2(0., ui.spacing().item_spacing.y * 0.5)),
                                id,
                                Sense::click_and_drag(),
                            )
                            .on_hover_cursor(CursorIcon::Grab);
                        if row.drag_started() {
                            DragAndDrop::set_payload(ui.ctx(), Pin(key.clone()));
                        }
                        row
                    } else {
                        ui.interact(rect, id, Sense::click())
                            .on_hover_cursor(CursorIcon::PointingHand)
                    };
                    let selected = key == &self.active;
                    let t = ui.ctx().animate_bool_with_time(
                        r.id.with("active"),
                        selected,
                        ui.style().animation_time,
                    );
                    let fill = mix(mix(c.list, c.hover, hover(ui, &r)), c.tint, t);
                    ui.painter().rect_filled(rect, 8., fill);
                    if n.pinned {
                        if r.dragged() {
                            ui.painter().rect_stroke(
                                rect.shrink(1.),
                                8.,
                                Stroke::new(1.5, c.accent),
                                StrokeKind::Inside,
                            );
                        }
                        if let Some(source) = r.dnd_hover_payload::<Pin>() {
                            if let Some(old) = self
                                .rows
                                .iter()
                                .position(|id| id == &source.0)
                                .filter(|old| *old != idx)
                            {
                                let y = if old < idx {
                                    rect.bottom() - 1.
                                } else {
                                    rect.top() + 1.
                                };
                                ui.painter().hline(
                                    rect.shrink(4.).x_range(),
                                    y,
                                    Stroke::new(2., c.accent),
                                );
                                ui.painter()
                                    .circle_filled(pos2(rect.left() + 4., y), 3., c.accent);
                                if ui.input(|i| i.pointer.primary_released()) {
                                    dropped = Some((source.0.clone(), key.clone()));
                                }
                            }
                        }
                    }
                    let x = rect.left() + 13.;
                    let y = rect.top();
                    let w = rect.width() - 26.;
                    caption(
                        ui,
                        pos2(x, y + 18.),
                        &n.label().chars().take(90).collect::<String>(),
                        bold(14.5),
                        c.ink,
                        w - if n.pinned { 22. } else { 0. },
                    );
                    if n.pinned {
                        icon(
                            ui,
                            pos2(rect.right() - 21., y + 18.),
                            ic::PIN,
                            16.,
                            c.accent,
                        )
                    }
                    let excerpt = n
                        .content
                        .lines()
                        .map(str::trim)
                        .find(|s| !s.is_empty() && s.trim_start_matches('#').trim() != n.label())
                        .unwrap_or("");
                    let text = excerpt
                        .chars()
                        .take(110)
                        .collect::<String>()
                        .replace("**", "")
                        .replace('“', "«");
                    caption(
                        ui,
                        pos2(x, y + 39.),
                        if text.is_empty() {
                            tr!("Нет текста", "No text")
                        } else {
                            &text
                        },
                        FontId::proportional(13.),
                        c.muted,
                        w,
                    );
                    caption(
                        ui,
                        pos2(x, y + 60.),
                        &stamp(
                            if matches!(self.workspace.sort, Sort::Newest | Sort::Oldest) {
                                n.created
                            } else {
                                n.updated
                            },
                            false,
                        ),
                        FontId::proportional(11.5),
                        if selected { c.accent } else { c.faint },
                        w,
                    );
                    if r.clicked() {
                        select = Some(key.clone())
                    }
                }
            });
        if let Some(source) = DragAndDrop::payload::<Pin>(ui.ctx()) {
            if let (Some(note), Some(pos)) = (
                self.book.notes.get(&source.0),
                ui.ctx().pointer_interact_pos(),
            ) {
                ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
                let paint = ui
                    .ctx()
                    .layer_painter(LayerId::new(Order::Tooltip, Id::new("moving-pin")));
                let label = note.label().chars().take(80).collect::<String>();
                let mut job =
                    egui::text::LayoutJob::simple_singleline(label, bold(13.), c.on_accent);
                job.wrap.max_width = 200.;
                job.wrap.max_rows = 1;
                job.wrap.break_anywhere = true;
                let text = ui.fonts(|f| f.layout_job(job));
                let at = pos + vec2(24., 20.);
                paint.rect_filled(
                    Rect::from_min_size(at, text.size()).expand2(vec2(10., 6.)),
                    7.,
                    c.accent,
                );
                paint.galley(at, text, c.on_accent);
            }
        }
        if let Some((from, to)) = dropped {
            self.move_pin(&from, &to);
        }
        if let Some(k) = select {
            self.select(k)
        }
    }
}
impl Sort {
    fn label(self) -> &'static str {
        match self {
            Self::RecentlyEdited => tr!("Сначала новые правки", "Recently edited first"),
            Self::LeastRecentlyEdited => {
                tr!("Сначала старые правки", "Least recently edited first")
            }
            Self::Newest => tr!("От новых к старым", "Newest first"),
            Self::Oldest => tr!("От старых к новым", "Oldest first"),
            Self::Title => tr!("По алфавиту · А–Я", "Alphabetical · A–Z"),
            Self::TitleReverse => tr!("По алфавиту · Я–А", "Alphabetical · Z–A"),
        }
    }
}

impl App {
    fn sort_menu(&mut self, ui: &mut Ui, c: Colors) {
        let id = ui.make_persistent_id("sort-notes");
        let (bar, r) = ui.allocate_exact_size(vec2(ui.available_width(), 31.), Sense::click());
        if r.clicked() {
            ui.memory_mut(|m| m.toggle_popup(id));
        }
        let open = ui.memory(|m| m.is_popup_open(id));
        let r = r.on_hover_cursor(CursorIcon::PointingHand);
        let t = hover(ui, &r);
        let ink = if open { c.accent } else { c.muted };
        ui.painter().rect_filled(
            bar,
            6.,
            if open {
                c.tint
            } else {
                mix(c.list, c.hover, t)
            },
        );
        icon(
            ui,
            bar.left_center() + vec2(15., 0.),
            ic::ARROW_SORT,
            17.,
            ink,
        );
        caption(
            ui,
            bar.left_center() + vec2(31., 0.),
            self.workspace.sort.label(),
            bold(13.),
            ink,
            bar.width() - 57.,
        );
        let tip = bar.right_center() - vec2(15., 0.);
        let dy = if open { -2. } else { 2. };
        ui.painter().add(Shape::line(
            vec![
                tip + vec2(-4., -dy),
                tip + vec2(0., dy),
                tip + vec2(4., -dy),
            ],
            Stroke::new(1.5, ink),
        ));
        if !open {
            return;
        }
        let before = (self.workspace.sort, self.workspace.auto_pins);
        ui.scope(|ui| {
            ui.visuals_mut().window_fill = c.paper;
            ui.visuals_mut().window_stroke = Stroke::new(1., c.line);
            ui.visuals_mut().window_corner_radius = 10.into();
            egui::popup::popup_below_widget(
                ui,
                id,
                &r,
                egui::popup::PopupCloseBehavior::CloseOnClick,
                |ui| {
                    ui.set_min_width(246.);
                    ui.spacing_mut().item_spacing.y = 2.;
                    for (section, choices) in [
                        (
                            tr!("Дата создания", "Date created"),
                            [Sort::Newest, Sort::Oldest],
                        ),
                        (
                            tr!("Последняя правка", "Last edited"),
                            [Sort::RecentlyEdited, Sort::LeastRecentlyEdited],
                        ),
                        (tr!("Название", "Title"), [Sort::Title, Sort::TitleReverse]),
                    ] {
                        let (head, _) =
                            ui.allocate_exact_size(vec2(ui.available_width(), 26.), Sense::hover());
                        caption(
                            ui,
                            head.left_center() + vec2(10., 0.),
                            section,
                            bold(12.),
                            c.muted,
                            195.,
                        );
                        for mode in choices {
                            if sort_option(ui, c, mode.label(), mode == self.workspace.sort) {
                                self.workspace.sort = mode;
                            }
                        }
                    }
                    if !self.workspace.pins.is_empty() {
                        ui.separator();
                        let mut manual = !self.workspace.auto_pins;
                        let label =
                            RichText::new(tr!("Свой порядок закреплённых", "Custom pin order"))
                                .size(14.)
                                .color(c.ink);
                        if ui.checkbox(&mut manual, label).changed() {
                            self.workspace.auto_pins = !manual;
                        }
                    }
                },
            );
        });
        if before != (self.workspace.sort, self.workspace.auto_pins) {
            self.refresh();
            self.save_layout();
        }
    }
}

fn sort_option(ui: &mut Ui, c: Colors, label: &str, current: bool) -> bool {
    let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), 31.), Sense::click());
    let t = hover(ui, &r);
    ui.painter().rect_filled(
        rect,
        6.,
        mix(if current { c.tint } else { c.paper }, c.hover, t),
    );
    caption(
        ui,
        rect.left_center() + vec2(10., 0.),
        label,
        FontId::proportional(14.),
        if current { c.accent } else { c.ink },
        rect.width() - 40.,
    );
    if current {
        icon(
            ui,
            rect.right_center() - vec2(15., 0.),
            ic::CHECKMARK,
            17.,
            c.accent,
        )
    }
    r.on_hover_cursor(CursorIcon::PointingHand).clicked()
}
