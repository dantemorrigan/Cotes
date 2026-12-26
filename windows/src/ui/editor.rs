use super::*;
use egui::text::{CCursor, CCursorRange};
fn format_selection(ctx: &Context, body: Id, text: &mut String, left: &str, right: &str) {
    let mut state = TextEdit::load_state(ctx, body).unwrap_or_default();
    let range = state
        .cursor
        .char_range()
        .unwrap_or_else(|| CCursorRange::one(CCursor::new(text.chars().count())));
    let [a, b] = range.sorted();
    let mut start = a.index.min(text.chars().count());
    let end = b.index.min(text.chars().count());
    if right.is_empty() {
        start = text
            .chars()
            .take(start)
            .enumerate()
            .filter_map(|(i, ch)| (ch == '\n').then_some(i + 1))
            .last()
            .unwrap_or(0);
    }
    text.insert_text(right, end);
    text.insert_text(left, start);
    let shift = left.chars().count();
    state.cursor.set_char_range(Some(CCursorRange::two(
        CCursor::new(a.index.min(end) + shift),
        CCursor::new(end + shift),
    )));
    state.store(ctx, body);
    ctx.memory_mut(|m| m.request_focus(body));
}
fn separator(ui: &mut Ui, c: Colors) {
    let (rect, _) = ui.allocate_exact_size(vec2(10., 20.), Sense::hover());
    ui.painter()
        .vline(rect.center().x, rect.y_range(), Stroke::new(1., c.line));
}
impl App {
    pub(super) fn editor(&mut self, ui: &mut Ui, c: Colors) {
        let mut changed = false;

        let mut edited = false;
        let width = ui.available_width();
        let body_id = Id::new(("body", &self.active));
        ui.add_space(11.);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 2.;
            ui.add_space(10.);
            if tool(
                ui,
                c,
                if self.zen {
                    ic::PANEL_LEFT_EXPAND
                } else {
                    ic::PANEL_LEFT_CONTRACT
                },
                tr!(
                    "Показать или скрыть панели   Ctrl+Shift+F",
                    "Show or hide panels   Ctrl+Shift+F"
                ),
                self.zen,
            ) {
                self.zen = !self.zen
            }
            if let Some(n) = self.book.notes.get_mut(&self.active) {
                separator(ui, c);
                if !self.preview {
                    if ui.memory(|m| m.has_focus(body_id))
                        && !self.settings
                        && !self.confirm
                        && !self.drawer
                    {
                        for (key, left, right) in [
                            (Key::B, "**", "**"),
                            (Key::I, "*", "*"),
                            (Key::K, "[", "](https://)"),
                        ] {
                            if ui.input_mut(|input| input.consume_key(Modifiers::CTRL, key)) {
                                format_selection(ui.ctx(), body_id, &mut n.content, left, right);
                                edited = true;
                            }
                        }
                    }
                    let items = [
                        (ic::TEXT_HEADER_1, tr!("Заголовок", "Heading"), "# ", ""),
                        (
                            ic::TEXT_BOLD,
                            tr!("Полужирный   Ctrl+B", "Bold   Ctrl+B"),
                            "**",
                            "**",
                        ),
                        (
                            ic::TEXT_ITALIC,
                            tr!("Курсив   Ctrl+I", "Italic   Ctrl+I"),
                            "*",
                            "*",
                        ),
                        (
                            ic::TEXT_STRIKETHROUGH,
                            tr!("Зачёркнутый", "Strikethrough"),
                            "~~",
                            "~~",
                        ),
                        (ic::TEXT_BULLET_LIST_LTR, tr!("Список", "List"), "- ", ""),
                        (ic::CHECKBOX_CHECKED, tr!("Задача", "Task"), "- [ ] ", ""),
                        (ic::TEXT_QUOTE, tr!("Цитата", "Quote"), "> ", ""),
                        (
                            ic::LINK,
                            tr!("Ссылка   Ctrl+K", "Link   Ctrl+K"),
                            "[",
                            "](https://)",
                        ),
                        (ic::CODE, tr!("Код", "Code"), "`", "`"),
                    ];
                    for (code, label, left, right) in items {
                        if ui.available_width() < 160. {
                            break;
                        }
                        if tool(ui, c, code, label, false) {
                            format_selection(ui.ctx(), body_id, &mut n.content, left, right);
                            edited = true;
                        }
                    }
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.add_space(10.);
                    if tool(ui, c, ic::DELETE, tr!("Удалить", "Delete"), false) {
                        self.confirm = true
                    }
                    if tool(
                        ui,
                        c,
                        if n.pinned { ic::PIN_OFF } else { ic::PIN },
                        if n.pinned {
                            tr!("Открепить", "Unpin")
                        } else {
                            tr!("Закрепить", "Pin")
                        },
                        n.pinned,
                    ) {
                        n.pinned = !n.pinned;
                        let sound = if n.pinned { Sound::Pin } else { Sound::Unpin };
                        sound.play(self.workspace.muted);
                        n.touch(false);
                        changed = true;
                    }
                    if tool(
                        ui,
                        c,
                        if self.preview {
                            ic::EDIT
                        } else {
                            ic::BOOK_OPEN
                        },
                        if self.preview {
                            tr!("Редактировать", "Edit")
                        } else {
                            tr!("Читать Markdown", "Preview Markdown")
                        },
                        self.preview,
                    ) {
                        self.preview = !self.preview;
                        self.opened = Instant::now()
                    }
                });
            }
        });
        ui.add_space(5.);
        ui.painter().hline(
            ui.max_rect().x_range(),
            ui.cursor().top(),
            Stroke::new(1., c.line),
        );
        let remove = self.delete_dialog(ui.ctx(), c);
        let Some(n) = self.book.notes.get_mut(&self.active) else {
            ui.vertical_centered(|ui| {
                ui.add_space((ui.available_height() * 0.39 - 65.).max(5.));
                let (rect, _) = ui.allocate_exact_size(Vec2::splat(94.), Sense::hover());
                let center = rect.center();
                ui.painter().circle_filled(center, 44., c.tint);
                icon(ui, center, ic::COMPOSE, 46., c.accent);
                ui.add_space(10.);
                ui.label(
                    RichText::new(tr!("С чего начнём?", "Where would you like to start?"))
                        .font(bold(25.))
                        .color(c.ink),
                );
                ui.label(
                    RichText::new(tr!(
                        "Создайте заметку или перенесите записи с телефона.",
                        "Create a note or bring your notes over from your phone."
                    ))
                    .size(14.)
                    .color(c.muted),
                );
                ui.add_space(14.);
                if primary(ui, c, 180.) {
                    self.new_note()
                }
                if ui
                    .link(
                        RichText::new(tr!("Импортировать заметки", "Import notes")).color(c.accent),
                    )
                    .clicked()
                {
                    self.import();
                }
            });
            return;
        };
        let t = if self.motion {
            ease((self.opened.elapsed().as_secs_f32() / 0.19).min(1.))
        } else {
            1.
        };
        if t < 1. {
            ui.ctx().request_repaint()
        }
        let margin = ((width - 740.) * 0.5).max((width * 0.075).clamp(22., 62.));
        ui.push_id((&n.id, self.preview), |ui| {
            ui.set_opacity(0.35 + 0.65 * t);
            ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.set_max_width(width);
                    ui.spacing_mut().item_spacing.x = 0.;
                    ui.horizontal_top(|ui| {
                        ui.add_space(margin);
                        ui.vertical(|ui| {
                            ui.set_width((width - margin * 2.).max(200.));
                            ui.add_space(34. + (1. - t) * 9.);
                            let mut title_enter = false;
                            if self.preview {
                                if !n.title.is_empty() {
                                    ui.label(RichText::new(&n.title).font(bold(31.)).color(c.ink));
                                }
                            } else {
                                let title = ui.add(WordEdit(
                                    TextEdit::singleline(&mut n.title)
                                        .font(bold(if width > 530. { 31. } else { 26. }))
                                        .hint_text(
                                            RichText::new(tr!("Заголовок", "Heading"))
                                                .color(c.faint),
                                        )
                                        .margin(0)
                                        .text_color(c.ink)
                                        .frame(false)
                                        .desired_width(f32::INFINITY),
                                ));
                                if self.focus {
                                    title.request_focus();
                                    self.focus = false
                                }
                                title_enter =
                                    title.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                                edited |= title.changed();
                            }
                            ui.add_space(2.);
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 8.;
                                ui.label(
                                    RichText::new(stamp(n.updated, true))
                                        .size(12.5)
                                        .color(c.muted),
                                );
                                ui.label(RichText::new("·").color(c.faint));
                                ui.label(
                                    RichText::new(tf!(
                                        "Слов: {}",
                                        "Words: {}",
                                        n.content.split_whitespace().count()
                                    ))
                                    .size(12.5)
                                    .color(c.muted),
                                );
                            });
                            ui.add_space(20.);
                            ui.visuals_mut().override_text_color = Some(c.ink);
                            ui.style_mut()
                                .text_styles
                                .insert(TextStyle::Body, FontId::proportional(17.));
                            if self.preview {
                                let before = n.content.clone();
                                CommonMarkViewer::new().show_mut(
                                    ui,
                                    &mut self.cache,
                                    &mut n.content,
                                );
                                edited |= before != n.content;
                            } else {
                                let mut layout = |ui: &Ui, text: &str, wrap: f32| {
                                    let job = styled_text(text, wrap, c);
                                    ui.fonts(|f| f.layout_job(job))
                                };
                                let body = ui.add(WordEdit(
                                    TextEdit::multiline(&mut n.content)
                                        .id(body_id)
                                        .hint_text(
                                            RichText::new(tr!("Начните писать…", "Start writing…"))
                                                .color(c.faint),
                                        )
                                        .layouter(&mut layout)
                                        .frame(false)
                                        .margin(0)
                                        .desired_width(f32::INFINITY)
                                        .desired_rows(
                                            ((ui.available_height() / 26.).floor() as usize)
                                                .clamp(6, 22),
                                        ),
                                ));
                                if title_enter {
                                    body.request_focus()
                                }
                                edited |= body.changed();
                            }
                        });
                    });
                });
        });
        if edited {
            n.touch(true);
            changed = true
        }
        if remove {
            self.undo = self.book.delete(&self.active);
            if self.undo.is_some() {
                Sound::Delete.play(self.workspace.muted);
            }
            self.confirm = false;
            changed = true
        }
        if edited
            && !remove
            && self.query.is_empty()
            && self.scope.is_empty()
            && self.workspace.sort == Sort::RecentlyEdited
            && !self.book.notes[&self.active].pinned
        {
            // Keep the active row inside its pin group without re-sorting the entire collection.
            let n = &self.book.notes[&self.active];
            self.tags.insert(self.active.clone(), navigation::tags(n));
            self.rows.retain(|key| key != &self.active);
            let pos = self.rows.partition_point(|key| self.book.notes[key].pinned);
            self.rows.insert(pos, self.active.clone());
            self.save_at = Some(Instant::now() + Duration::from_millis(300));
            self.sync_at = Instant::now() + Duration::from_secs(3);
        } else if changed {
            self.dirty()
        }
    }
}

// Keep every source character in the galley so the caret and selections match Markdown.
fn styled_text(text: &str, width: f32, c: Colors) -> egui::text::LayoutJob {
    let mut job = egui::text::LayoutJob::default();
    job.wrap.max_width = width;
    let body = TextFormat {
        font_id: FontId::proportional(17.),
        color: c.ink,
        line_height: Some(26.),
        ..Default::default()
    };
    if text.is_empty() {
        job.append("", 0., body);
        return job;
    }
    for line in text.split_inclusive('\n') {
        let mut format = body.clone();
        if line.starts_with("# ") || line.starts_with("## ") || line.starts_with("### ") {
            format.font_id = bold(20.);
        } else if line.starts_with("> ") {
            format.color = c.muted;
        }
        let mut start = 0;
        let mut offset = 0;
        for word in line.split_inclusive(char::is_whitespace) {
            let key = word.trim_end();
            if (key.starts_with('#') && key.len() > 1 && !key.starts_with("##"))
                || (offset == 0 && matches!(key, "-" | "*" | ">"))
            {
                job.append(&line[start..offset], 0., format.clone());
                job.append(
                    key,
                    0.,
                    TextFormat {
                        color: c.accent,
                        ..format.clone()
                    },
                );
                start = offset + key.len();
            }
            offset += word.len();
        }
        job.append(&line[start..], 0., format);
    }
    job
}
