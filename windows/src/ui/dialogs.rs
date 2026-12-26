use super::*;

#[derive(Clone, Copy, PartialEq, Default)]
pub(super) enum Page {
    #[default]
    Appearance,
    Account,
    Files,
}

fn dialog(ctx: &Context, id: &str, c: Colors, open: bool) -> Option<Modal> {
    let key = Id::new(id);
    let t = ctx.animate_bool_with_time_and_easing(
        key.with("appear"),
        open,
        ctx.style().animation_time,
        ease,
    );
    if !open {
        return None;
    }
    let frame = Frame::NONE
        .fill(c.paper)
        .stroke(Stroke::new(1., c.line))
        .inner_margin(24)
        .corner_radius(15)
        .shadow(Shadow {
            offset: [0, 12],
            blur: 38,
            spread: 2,
            color: Color32::from_black_alpha(53),
        });
    Some(
        Modal::new(key)
            .area(Modal::default_area(key).anchor(Align2::CENTER_CENTER, vec2(0., 14. * (1. - t))))
            .backdrop_color(Color32::from_black_alpha((123. * t) as u8))
            .frame(frame),
    )
}

fn action(ui: &mut Ui, c: Colors, label: &str, width: f32, fill: Option<Color32>) -> bool {
    let (rect, r) = ui.allocate_exact_size(vec2(width, 37.), Sense::click());
    let ink = match fill {
        None => c.ink,
        Some(color) if color == c.accent => c.on_accent,
        _ => Color32::WHITE,
    };
    let t = hover(ui, &r);
    let bg = match fill {
        Some(color) => mix(color, ink, t * 0.12),
        None => mix(c.paper, c.hover, t),
    };
    ui.painter().rect(
        rect,
        7.,
        bg,
        Stroke::new(1., fill.unwrap_or(c.line)),
        StrokeKind::Inside,
    );
    ui.painter()
        .text(rect.center(), Align2::CENTER_CENTER, label, bold(13.), ink);
    r.on_hover_cursor(CursorIcon::PointingHand).clicked()
}

fn file_row(ui: &mut Ui, c: Colors, mark: &str, title: &str, hint: &str) -> bool {
    let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), 63.), Sense::click());
    let t = hover(ui, &r);
    ui.painter().rect(
        rect,
        9.,
        mix(c.list, c.tint, t),
        Stroke::new(1., c.line),
        StrokeKind::Inside,
    );
    let start = rect.left_center();
    icon(ui, start + vec2(26., 0.), mark, 22., c.accent);
    caption(
        ui,
        start + vec2(52., -10.),
        title,
        bold(14.),
        c.ink,
        rect.width() - 95.,
    );
    caption(
        ui,
        start + vec2(52., 11.),
        hint,
        FontId::proportional(12.5),
        c.muted,
        rect.width() - 95.,
    );
    ui.painter().text(
        rect.right_center() - vec2(23. - t * 3., 0.),
        Align2::CENTER_CENTER,
        "›",
        FontId::proportional(22.),
        c.muted,
    );
    r.on_hover_cursor(CursorIcon::PointingHand).clicked()
}

use crate::lang::Language;

fn language_mark(ui: &Ui, c: Colors, center: Pos2, mode: Language) {
    let rect = Rect::from_center_size(center, vec2(24., 16.));
    let p = ui.painter();
    match mode {
        Language::System => {
            let stroke = Stroke::new(1.45, c.accent);
            p.circle_stroke(center, 9., stroke);
            p.add(egui::epaint::EllipseShape::stroke(
                center,
                vec2(4., 9.),
                stroke,
            ));
            p.hline(center.x - 9. ..=center.x + 9., center.y, stroke);
        }
        Language::Ru => {
            p.rect_filled(rect, 3., Color32::WHITE);
            p.rect_filled(rect.with_min_y(center.y), 3., rgb(0xd52b1e));
            p.rect_filled(rect.shrink2(vec2(0., 16. / 3.)), 0., rgb(0x0039a6));
        }
        Language::En => {
            let red = rgb(0xc8102e);
            p.rect_filled(rect, 3., rgb(0x012169));
            let inner = ui.painter_at(rect.shrink(0.7));
            for corner in [
                rect.left_top(),
                rect.left_bottom(),
                rect.right_top(),
                rect.right_bottom(),
            ] {
                let direction = corner - center;
                let offset = direction.rot90().normalized() * 0.65;
                inner.line_segment([center, corner], Stroke::new(3., Color32::WHITE));
                inner.line_segment([center + offset, corner + offset], Stroke::new(1.2, red));
            }
            for (width, ink) in [(5.2, Color32::WHITE), (3.1, red)] {
                p.hline(rect.x_range(), center.y, Stroke::new(width, ink));
                p.vline(center.x, rect.y_range(), Stroke::new(width, ink));
            }
        }
    }
    if mode != Language::System {
        p.rect_stroke(
            rect,
            3.,
            Stroke::new(0.8, Color32::from_black_alpha(42)),
            StrokeKind::Inside,
        );
    }
}

fn language_tile(ui: &mut Ui, c: Colors, width: f32, mode: Language, label: &str) -> bool {
    let (rect, response) = ui.allocate_exact_size(vec2(width, 42.), Sense::click());
    let selected = mode == Language::current();
    response
        .widget_info(|| WidgetInfo::selected(WidgetType::SelectableLabel, true, selected, label));
    let t = ui
        .ctx()
        .animate_bool(response.id.with("language"), selected);
    let edge = mix(
        mix(c.line, c.muted, hover(ui, &response) * 0.45),
        c.accent,
        t,
    );
    ui.painter().rect(
        rect,
        9.,
        mix(c.list, c.tint, t),
        Stroke::new(1. + t, edge),
        StrokeKind::Inside,
    );
    language_mark(ui, c, rect.left_center() + vec2(24., 0.), mode);
    caption(
        ui,
        rect.left_center() + vec2(46., 0.),
        label,
        bold(13.),
        mix(c.ink, c.accent, t),
        width - 78.,
    );
    if t > 0. {
        let pos = rect.right_center() - vec2(20., 0.);
        ui.painter().circle_filled(pos, 9. * t, c.accent);
        icon(ui, pos, ic::CHECKMARK, 14., c.on_accent.gamma_multiply(t));
    }
    response.on_hover_cursor(CursorIcon::PointingHand).clicked() && !selected
}

fn theme_tile(ui: &mut Ui, c: Colors, width: f32, pref: ThemePreference, title: &str) {
    let (rect, r) = ui.allocate_exact_size(vec2(width, 104.), Sense::click());
    let selected = ui.ctx().options(|o| o.theme_preference == pref);
    let t = ui.ctx().animate_bool(r.id.with("selected"), selected);
    let edge = mix(mix(c.line, c.muted, hover(ui, &r) * 0.45), c.accent, t);
    ui.painter().rect(
        rect,
        9.,
        mix(c.list, c.tint, t),
        Stroke::new(1. + t, edge),
        StrokeKind::Inside,
    );
    let screen = rect.shrink2(vec2(10., 10.)).with_max_y(rect.bottom() - 39.);
    for dark in [false, true] {
        if (pref == ThemePreference::Dark && !dark) || (pref == ThemePreference::Light && dark) {
            continue;
        }
        let clip = match (pref, dark) {
            (ThemePreference::System, false) => screen.with_max_x(screen.center().x),
            (ThemePreference::System, true) => screen.with_min_x(screen.center().x),
            _ => screen,
        };
        let p = ui.painter_at(clip);
        let pal = Colors::new(dark);
        p.rect_filled(screen, 5., pal.paper);
        let rail = screen.with_max_x(screen.left() + screen.width() * 0.29);
        p.rect_filled(
            rail,
            CornerRadius {
                nw: 5,
                sw: 5,
                ..Default::default()
            },
            pal.rail,
        );
        p.rect_filled(
            Rect::from_min_size(rail.min + vec2(5., 8.), vec2(rail.width() - 10., 7.)),
            2.,
            pal.accent,
        );
        for i in 0..3 {
            p.rect_filled(
                Rect::from_min_size(
                    rail.min + vec2(6., 22. + 9. * i as f32),
                    vec2(rail.width() - 15., 3.),
                ),
                2.,
                pal.faint.gamma_multiply(0.4),
            );
        }
        for (i, w) in [0.37, 0.53, 0.44, 0.5].into_iter().enumerate() {
            let y = if i == 0 { 10. } else { 19. + i as f32 * 8. };
            p.rect_filled(
                Rect::from_min_size(
                    pos2(rail.right() + 10., screen.top() + y),
                    vec2(screen.width() * w, if i == 0 { 6. } else { 3. }),
                ),
                2.,
                if i == 0 {
                    pal.ink
                } else {
                    pal.faint.gamma_multiply(0.5)
                },
            );
        }
        p.rect_stroke(screen, 5., Stroke::new(1., pal.line), StrokeKind::Inside);
    }
    let text = rect.left_bottom() + vec2(12., -20.);
    caption(
        ui,
        text,
        title,
        bold(13.),
        if selected { c.accent } else { c.ink },
        width - 36.,
    );
    if t > 0. {
        let pos = rect.right_bottom() - vec2(20., 20.);
        ui.painter().circle_filled(pos, 9. * t, c.accent);
        icon(ui, pos, ic::CHECKMARK, 14., c.on_accent.gamma_multiply(t));
    }
    if r.on_hover_cursor(CursorIcon::PointingHand).clicked() {
        ui.ctx().set_theme(pref)
    }
}

impl App {
    pub(super) fn delete_dialog(&mut self, ctx: &Context, c: Colors) -> bool {
        let Some(modal) = dialog(ctx, "delete", c, self.confirm) else {
            return false;
        };
        let mut remove = false;
        let result = modal.show(ctx, |ui| {
            ui.set_width(382.);
            let danger = rgb(0xc63243);
            let (head, _) = ui.allocate_exact_size(vec2(382., 44.), Sense::hover());
            let at = head.left_center() + vec2(21., 0.);
            ui.painter().rect_filled(
                Rect::from_center_size(at, Vec2::splat(42.)),
                11.,
                mix(c.paper, danger, 0.14),
            );
            icon(
                ui,
                at,
                ic::DELETE,
                24.,
                if ui.visuals().dark_mode {
                    rgb(0xff8592)
                } else {
                    danger
                },
            );
            caption(
                ui,
                at + vec2(36., 0.),
                tr!("Удалить заметку?", "Delete note?"),
                bold(21.),
                c.ink,
                305.,
            );
            ui.add_space(9.);
            if let Some(note) = self.book.notes.get(&self.active) {
                let (r, _) = ui.allocate_exact_size(vec2(382., 24.), Sense::hover());
                caption(ui, r.left_center(), note.label(), bold(15.), c.ink, 375.);
            }
            let hint = if self.online {
                tr!(
                    "Заметка удалится на всех устройствах. Удаление можно отменить.",
                    "This will delete the note on all devices. You can undo this action."
                )
            } else {
                tr!(
                    "Удаление можно отменить в нижней панели.",
                    "You can undo this from the status bar."
                )
            };
            ui.label(RichText::new(hint).size(14.).color(c.muted));
            ui.add_space(18.);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                remove = action(ui, c, tr!("Удалить", "Delete"), 112., Some(danger));
                if action(ui, c, tr!("Отмена", "Cancel"), 104., None) {
                    self.confirm = false
                }
            });
        });
        if result.should_close() {
            self.confirm = false
        }
        remove
    }
    fn appearance(&mut self, ui: &mut Ui, c: Colors) {
        ui.label(
            RichText::new(tr!("Язык", "Language"))
                .font(bold(16.))
                .color(c.ink),
        );
        ui.add_space(4.);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 12.;
            let width = (ui.available_width() - 24.) / 3.;
            for (mode, label) in [
                (Language::System, tr!("Системный", "System")),
                (Language::Ru, "Русский"),
                (Language::En, "English"),
            ] {
                if language_tile(ui, c, width, mode, label) {
                    match mode.save(&self.token.with_file_name("language.txt")) {
                        Ok(()) => {
                            self.status.clear();
                            ui.ctx().request_discard("language");
                        }
                        Err(_) => {
                            self.status =
                                tr!("Не удалось сохранить язык", "Could not save language").into()
                        }
                    }
                }
            }
        });
        ui.add_space(6.);
        ui.label(
            RichText::new(tr!("Тема приложения", "App theme"))
                .font(bold(16.))
                .color(c.ink),
        );
        ui.add_space(4.);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 12.;
            let width = (ui.available_width() - 24.) / 3.;
            for (pref, name) in [
                (ThemePreference::System, tr!("Системная", "System")),
                (ThemePreference::Light, tr!("Светлая", "Light")),
                (ThemePreference::Dark, tr!("Тёмная", "Dark")),
            ] {
                theme_tile(ui, c, width, pref, name)
            }
        });
        ui.add_space(8.);
        Self::switch(
            ui,
            c,
            tr!("Плавные анимации", "Animations"),
            tr!(
                "Переходы между заметками и панелями",
                "Smooth transitions between notes and panels"
            ),
            &mut self.motion,
        );
        let mut sounds = !self.workspace.muted;
        Self::switch(
            ui,
            c,
            tr!("Звуки приложения", "App sounds"),
            tr!(
                "Действия в приложении и ручная синхронизация",
                "Actions and manual sync"
            ),
            &mut sounds,
        );
        if self.workspace.muted == sounds {
            self.workspace.muted = !sounds;
            self.save_layout();
            Sound::Pin.play(self.workspace.muted);
        }
    }
    fn switch(ui: &mut Ui, c: Colors, label: &str, detail: &str, enabled: &mut bool) {
        let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), 54.), Sense::click());
        let hover_t = hover(ui, &r);
        ui.painter().rect(
            rect,
            9.,
            mix(c.list, c.hover, hover_t),
            Stroke::new(1., c.line),
            StrokeKind::Inside,
        );
        caption(
            ui,
            rect.left_center() + vec2(15., -10.),
            label,
            bold(14.),
            c.ink,
            320.,
        );
        caption(
            ui,
            rect.left_center() + vec2(15., 11.),
            detail,
            FontId::proportional(13.),
            c.muted,
            380.,
        );
        if r.clone()
            .on_hover_cursor(CursorIcon::PointingHand)
            .clicked()
        {
            *enabled = !*enabled
        }
        let t = ui
            .ctx()
            .animate_bool_with_time(r.id.with("toggle"), *enabled, 0.15);
        let mid = rect.right_center() - vec2(39., 0.);
        ui.painter().rect_filled(
            Rect::from_center_size(mid, vec2(42., 23.)),
            12.,
            mix(c.faint, c.accent, t),
        );
        ui.painter().circle_filled(
            mid + vec2(lerp(-9.5..=9.5, t), 0.),
            8.,
            mix(Color32::WHITE, c.on_accent, t),
        );
    }
    pub(super) fn settings_dialog(&mut self, ctx: &Context, c: Colors) {
        let Some(modal) = dialog(ctx, "settings", c, self.settings) else {
            self.confirm_merge = false;
            self.confirm_revoke = false;
            return;
        };
        let old = (ctx.options(|o| o.theme_preference), self.motion);
        let result = modal.show(ctx, |ui| {
            ui.set_width(540.);
            ui.visuals_mut().override_text_color = Some(c.ink);
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(tr!("Настройки", "Settings"))
                        .font(bold(24.))
                        .color(c.ink),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if tool(ui, c, ic::DISMISS, tr!("Закрыть", "Close"), false) {
                        self.settings = false
                    }
                });
            });
            ui.add_space(11.);
            let (tabs, _) = ui.allocate_exact_size(vec2(540., 43.), Sense::hover());
            ui.painter()
                .hline(tabs.x_range(), tabs.bottom(), Stroke::new(1., c.line));
            for (i, (page, label)) in [
                (Page::Appearance, tr!("Оформление", "Appearance")),
                (Page::Account, "Google Drive"),
                (Page::Files, tr!("Файлы", "Files")),
            ]
            .into_iter()
            .enumerate()
            {
                let cell =
                    Rect::from_min_size(tabs.min + vec2(i as f32 * 180., 0.), vec2(180., 40.));
                let r = ui
                    .interact(cell, Id::new(("settings-tab", i)), Sense::click())
                    .on_hover_cursor(CursorIcon::PointingHand);
                if r.clicked() && self.page != page {
                    self.page = page;
                    self.confirm_revoke = false;
                    self.confirm_merge = false;
                    self.switched = Instant::now();
                }
                let t = hover(ui, &r);
                ui.painter()
                    .rect_filled(cell, 7., c.hover.gamma_multiply(t));
                let ink = if self.page == page { c.accent } else { c.muted };
                let at = cell.left_center() + vec2(16., 0.);
                match page {
                    Page::Account => google_icon(ui, at, self.google_mark.id()),
                    Page::Files => icon(ui, at, ic::DOCUMENT_TEXT, 19., ink),
                    Page::Appearance => {
                        let disc = Rect::from_center_size(at, Vec2::splat(16.));
                        ui.painter().circle_stroke(at, 7.5, Stroke::new(1.5, ink));
                        ui.painter()
                            .with_clip_rect(Rect::from_min_max(
                                disc.center_top(),
                                disc.right_bottom(),
                            ))
                            .circle_filled(at, 7.5, ink);
                    }
                }
                caption(ui, at + vec2(19., 0.), label, bold(14.), ink, 140.);
            }
            let offset = ctx.animate_value_with_time(
                Id::new("settings-underline"),
                self.page as u8 as f32,
                ctx.style().animation_time.max(0.001),
            );
            ui.painter().rect_filled(
                Rect::from_min_size(
                    tabs.left_bottom() + vec2(180. * offset, -2.),
                    vec2(165., 3.),
                ),
                2.,
                c.accent,
            );
            let t = if self.motion {
                ease((self.switched.elapsed().as_secs_f32() / 0.18).min(1.))
            } else {
                1.
            };
            if t < 1. {
                ctx.request_repaint()
            }
            ui.add_space(11.);
            let height = (ctx.screen_rect().height() - 186.).clamp(120., 370.);
            ui.allocate_ui_with_layout(vec2(540., height), Layout::top_down(Align::Min), |ui| {
                ui.set_opacity(0.25 + 0.75 * t);
                ui.add_space((1. - t) * 7.);
                ScrollArea::vertical()
                    .id_salt(("page", self.page as u8))
                    .max_height(height)
                    .auto_shrink([false, false])
                    .show(ui, |ui| match self.page {
                        Page::Appearance => self.appearance(ui, c),
                        Page::Files => self.files(ui, c),
                        Page::Account => self.account(ui, ctx, c),
                    });
            });
        });
        let theme = ctx.options(|o| o.theme_preference);
        if old != (theme, self.motion) {
            let theme = match theme {
                ThemePreference::Dark => "dark",
                ThemePreference::Light => "light",
                ThemePreference::System => "system",
            };
            if let Err(e) = atomic(
                &self.path.with_file_name("appearance.json"),
                &serde_json::to_vec(&(theme, self.motion)).unwrap(),
            ) {
                self.status = crate::lang::error(&e)
            }
        }
        if result.should_close() {
            self.settings = false
        }
    }
}
impl App {
    pub(super) fn export(&self, target: &std::path::Path, data: &[u8]) -> Result<()> {
        // Saving a backup over notes.json would discard tombstones and ownership.
        let parent = target
            .parent()
            .ok_or_else(|| anyhow::anyhow!(tr!("Выберите папку", "Choose a folder")))?
            .canonicalize()?;
        for protected in [&self.path, &self.token] {
            if parent == protected.parent().unwrap().canonicalize()? {
                anyhow::ensure!(
                    ![
                        "language.txt",
                        "notes.json",
                        "google-session.dat",
                        "account.dat",
                        "appearance.json",
                        "layout.json",
                        "library.id",
                        "instance.lock",
                        "google-client.json"
                    ]
                    .iter()
                    .any(|name| target
                        .file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .trim_end_matches([' ', '.'])
                        .eq_ignore_ascii_case(name)),
                    tr!(
                        "Выберите другое имя. Это файл данных Cotes.",
                        "Choose another name. This file is used by Cotes."
                    )
                );
            }
        }
        atomic(target, data)
    }
    fn files(&mut self, ui: &mut Ui, c: Colors) {
        ui.spacing_mut().item_spacing.y = 10.;
        if file_row(
            ui,
            c,
            ic::ADD,
            tr!("Импортировать заметки", "Import notes"),
            tr!(
                "Копия Cotes, Markdown, TXT или ZIP с текстами",
                "Cotes backup, Markdown, text or ZIP archive"
            ),
        ) {
            self.import();
        }
        if file_row(
            ui,
            c,
            ic::DOCUMENT_TEXT,
            tr!("Создать резервную копию", "Create backup"),
            tr!(
                "Все заметки в одном файле JSON",
                "All notes in a single JSON file"
            ),
        ) {
            if let Some(p) = rfd::FileDialog::new()
                .set_title(tr!("Создать резервную копию", "Create backup"))
                .set_file_name("Cotes-backup.json")
                .save_file()
            {
                self.status = match self.book.backup().and_then(|data| self.export(&p, &data)) {
                    Ok(()) => {
                        Sound::Export.play(self.workspace.muted);
                        tr!("Копия сохранена", "Backup saved").into()
                    }
                    Err(e) => crate::lang::error(&e),
                };
            }
        }
        if file_row(
            ui,
            c,
            ic::DOCUMENT_TEXT,
            tr!("Экспортировать все заметки", "Export all notes"),
            tr!(
                "ZIP с отдельным файлом Markdown для каждой заметки",
                "ZIP archive with a Markdown file for each note"
            ),
        ) {
            if let Some(p) = rfd::FileDialog::new()
                .set_title(tr!("Экспортировать все заметки", "Export all notes"))
                .set_file_name("Cotes.zip")
                .save_file()
            {
                self.status = match self
                    .book
                    .markdown_zip()
                    .and_then(|data| self.export(&p, &data))
                {
                    Ok(()) => {
                        Sound::Export.play(self.workspace.muted);
                        tr!("Архив сохранён", "Archive saved").into()
                    }
                    Err(e) => crate::lang::error(&e),
                };
            }
        }
        if let Some(n) = self.book.notes.get(&self.active) {
            if file_row(
                ui,
                c,
                ic::COMPOSE,
                tr!("Экспортировать заметку", "Export note"),
                tr!(
                    "Открытая заметка в формате Markdown",
                    "Save the current note as Markdown"
                ),
            ) {
                if let Some(p) = rfd::FileDialog::new()
                    .set_title(tr!("Экспортировать заметку", "Export note"))
                    .set_file_name("Cotes.md")
                    .save_file()
                {
                    let text = n.markdown();
                    if let Err(e) = self.export(&p, text.as_bytes()) {
                        self.status = crate::lang::error(&e)
                    } else {
                        Sound::Export.play(self.workspace.muted);
                        self.status =
                            tr!("Заметка сохранена в Markdown", "Markdown file saved").into();
                    }
                }
            }
        }
        if let Some(dir) = self.path.parent() {
            if ui
                .link(tr!("Открыть папку данных", "Open data folder"))
                .on_hover_text(dir.display().to_string())
                .clicked()
            {
                if let Err(e) = std::process::Command::new("explorer.exe").arg(dir).spawn() {
                    self.status = tf!(
                        "Не удалось открыть папку: {}",
                        "Could not open folder: {}",
                        crate::lang::error(&e.into())
                    );
                }
            }
        }
        if !self.status.is_empty() {
            ui.label(RichText::new(&self.status).size(12.).color(c.muted));
        }
    }
    fn account_text(&self, ui: &mut Ui, c: Colors) {
        let busy = self.worker.is_some();
        let (title, detail) = if self.online && self.confirm_revoke {
            (
                tr!(
                    "Отозвать доступ Cotes в Google?",
                    "Revoke Google access for Cotes?"
                ),
                tr!(
                    "Это затронет все устройства этого аккаунта, включая Android. Для синхронизации потребуется новый вход. Заметки сохранятся.",
                    "This affects all devices using this account, including Android. You’ll need to sign in again to sync. Your notes will stay on this PC."
                ),
            )
        } else if self.online {
            let name = if self.display_name.is_empty() {
                tr!("Аккаунт Google", "Google account")
            } else {
                self.display_name.as_str()
            };
            (name, self.book.owner.as_deref().unwrap_or_default())
        } else if self.recovery.is_some() {
            (
                tr!("Восстановить сеанс?", "Restore session?"),
                tr!(
                    "На компьютере сохранились данные входа. Можно продолжить с прежним аккаунтом Google.",
                    "This PC has saved sign-in information. Continue with the previous Google account."
                ),
            )
        } else if self.confirm_merge {
            (
                tr!("Объединить заметки?", "Merge notes?"),
                tr!(
                    "После входа заметки с ПК и из Google Drive объединятся. Правки будут видны на компьютере и телефоне.",
                    "Notes on this PC will merge with Google Drive. Changes will appear on your computer and phone."
                ),
            )
        } else if busy {
            (
                tr!(
                    "Завершите вход в браузере",
                    "Finish signing in using your browser"
                ),
                tr!(
                    "Выберите аккаунт Google и разрешите Cotes синхронизировать заметки.",
                    "Choose a Google account and allow Cotes to sync your notes."
                ),
            )
        } else {
            (
                tr!("Синхронизация заметок", "Sync your notes"),
                tr!(
                    "Войдите в тот же аккаунт, что и на телефоне. Cotes имеет доступ только к своей папке на Google Drive.",
                    "Sign in with the same account as on your phone. Cotes can only access its own folder in Google Drive."
                ),
            )
        };
        ui.add(
            Label::new(
                RichText::new(title)
                    .font(bold(16.))
                    .line_height(Some(22.))
                    .color(c.ink),
            )
            .truncate(),
        );
        ui.add_space(5.);
        ui.label(
            RichText::new(detail)
                .font(FontId::proportional(14.))
                .line_height(Some(21.))
                .color(c.muted),
        );
    }
    fn account_actions(&mut self, ui: &mut Ui, ctx: &Context, c: Colors) {
        if self.online && self.confirm_revoke {
            if action(
                ui,
                c,
                tr!("Отозвать доступ", "Revoke access"),
                160.,
                Some(c.accent),
            ) {
                self.confirm_revoke = false;
                self.start(ctx, Request::Revoke);
            }
            if action(ui, c, tr!("Отмена", "Cancel"), 92., None) {
                self.confirm_revoke = false;
            }
        } else if self.online {
            if action(
                ui,
                c,
                tr!("Синхронизировать", "Sync now"),
                155.,
                Some(c.accent),
            ) {
                self.start(ctx, Request::Manual)
            }
            if action(ui, c, tr!("Выйти на ПК", "Sign out here"), 113., None) {
                self.sign_out(false)
            }
            if action(ui, c, tr!("Отозвать доступ…", "Revoke access…"), 140., None)
            {
                self.confirm_revoke = true;
            }
        } else if let Some(old) = self.recovery.clone() {
            if action(
                ui,
                c,
                tr!("Восстановить сеанс", "Restore session"),
                190.,
                Some(c.accent),
            ) {
                self.recovery = None;
                match google::recover(&self.token, &old, self.book.owner.as_deref()) {
                    Ok(profile) => {
                        self.set_profile(ctx, profile);
                        self.sync_at = Instant::now();
                        Sound::SignedIn.play(self.workspace.muted);
                    }
                    Err(e) => self.status = format!("Google: {}", crate::lang::error(&e)),
                }
            }
            if action(ui, c, tr!("Войти заново", "Sign in again"), 150., None) {
                self.recovery = None;
                self.begin_login(ctx);
            }
        } else if self.confirm_merge {
            if action(
                ui,
                c,
                tr!("Продолжить вход", "Continue"),
                170.,
                Some(c.accent),
            ) {
                self.confirm_merge = false;
                self.begin_login(ctx);
            }
            if action(ui, c, tr!("Отмена", "Cancel"), 92., None) {
                self.confirm_merge = false;
            }
        } else if self
            .sign_in_button(ui)
            .on_hover_text(tr!(
                "После входа заметки объединятся с Google Drive.",
                "Signing in will merge your notes with Google Drive."
            ))
            .clicked()
        {
            if self.book.notes.values().any(|n| !n.blank()) || !self.book.deleted.is_empty() {
                self.confirm_merge = true;
            } else {
                self.begin_login(ctx);
            }
        }
    }
    fn account(&mut self, ui: &mut Ui, ctx: &Context, c: Colors) {
        let busy = self.worker.is_some();
        Frame::NONE
            .fill(c.list)
            .inner_margin(20)
            .corner_radius(12)
            .stroke(Stroke::new(1., c.line))
            .show(ui, |ui| {
                ui.set_width(498.);
                ui.spacing_mut().item_spacing = vec2(14., 0.);
                ui.horizontal_top(|ui| {
                    let (tile, _) = ui.allocate_exact_size(Vec2::splat(40.), Sense::hover());
                    if let Some(photo) = self.avatar.as_ref().filter(|_| self.online) {
                        egui::Image::new((photo.id(), tile.size()))
                            .corner_radius(20)
                            .paint_at(ui, tile);
                    } else {
                        ui.painter().rect_filled(tile, 11., c.tint);
                        icon(ui, tile.center(), ic::CLOUD, 24., c.accent);
                    }
                    ui.vertical(|ui| {
                        ui.set_width(ui.available_width());
                        self.account_text(ui, c);
                        ui.add_space(18.);
                        ui.spacing_mut().item_spacing.x = 10.;
                        ui.add_enabled_ui(!busy, |ui| {
                            ui.horizontal(|ui| self.account_actions(ui, ctx, c));
                        });
                    });
                });
            });
        if self.confirm_merge || self.recovery.is_some() {
            return;
        }
        ui.add_space(8.);
        if let Some((done, total)) = self.progress.filter(|_| busy) {
            ui.add(
                ProgressBar::new(done as f32 / total as f32)
                    .desired_height(6.)
                    .fill(c.accent),
            );
        }
        if !self.status.is_empty() {
            ui.label(
                RichText::new(&self.status)
                    .size(13.)
                    .line_height(Some(19.))
                    .color(c.muted),
            );
        }
    }
}
