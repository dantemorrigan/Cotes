use crate::{google, model::*};
use anyhow::{Context as _, Result};
use eframe::egui::{self, *};
use egui_commonmark::{CommonMarkCache, CommonMarkViewer};
use std::{
    fs,
    path::PathBuf,
    sync::mpsc::{self, Receiver},
    time::{Duration, Instant},
};

pub fn run() -> Result<()> {
    let exe = std::env::current_exe()?;
    let dir = if exe.with_file_name("portable.flag").is_file() {
        exe.with_file_name("CotesData")
    } else {
        PathBuf::from(std::env::var_os("LOCALAPPDATA").context("Нет LOCALAPPDATA")?).join("Cotes")
    };
    fs::create_dir_all(&dir)?;
    let lock = fs::File::create(dir.join("instance.lock"))?;
    fs2::FileExt::try_lock_exclusive(&lock).context("Cotes уже запущен")?;
    let path = dir.join("notes.json");
    let book = Book::load(&path).with_context(|| {
        format!(
            "Не удалось открыть {}. Файл сохранён без изменений.",
            path.display()
        )
    })?;
    let token = dir.join("account.dat");
    let online = token.exists() && book.owner.is_some();
    let mut app = App {
        book,
        path,
        token,
        online,
        active: String::new(),
        query: String::new(),
        rows: vec![],
        status: String::new(),
        preview: false,
        cache: Default::default(),
        undo: None,
        save_at: None,
        sync_at: Instant::now(),
        worker: None,
        focus: false,
        confirm: false,
    };
    app.refresh();
    let icon = eframe::icon_data::from_png_bytes(include_bytes!(
        "../../fastlane/metadata/android/ru-RU/images/icon.png"
    ))?;
    let options = eframe::NativeOptions {
        viewport: ViewportBuilder::default()
            .with_icon(icon)
            .with_inner_size([1060., 700.])
            .with_min_inner_size([770., 470.]),
        ..Default::default()
    };
    eframe::run_native(
        "Cotes",
        options,
        Box::new(move |cc| {
            cc.egui_ctx.style_mut(|s| {
                s.spacing.item_spacing = vec2(8., 8.);
                s.spacing.button_padding = vec2(10., 6.);
                s.text_styles
                    .insert(TextStyle::Body, FontId::proportional(17.));
                s.text_styles
                    .insert(TextStyle::Button, FontId::proportional(15.));
            });
            Ok(Box::new(app))
        }),
    )
    .map_err(|e| anyhow::anyhow!("{e}"))
}

enum Event {
    Login(Result<String>),
    Sync(Book, Book, Result<()>),
}
struct App {
    book: Book,
    path: PathBuf,
    token: PathBuf,
    online: bool,
    active: String,
    query: String,
    rows: Vec<String>,
    status: String,
    preview: bool,
    cache: CommonMarkCache,
    undo: Option<Note>,
    save_at: Option<Instant>,
    sync_at: Instant,
    worker: Option<Receiver<Event>>,
    focus: bool,
    confirm: bool,
}
impl App {
    fn refresh(&mut self) {
        let q = self.query.trim().to_lowercase();
        self.rows = self
            .book
            .notes
            .values()
            .filter(|n| {
                q.is_empty()
                    || n.title.to_lowercase().contains(&q)
                    || n.content.to_lowercase().contains(&q)
            })
            .map(|n| n.id.clone())
            .collect();
        self.rows.sort_by_key(|k| {
            let n = &self.book.notes[k];
            std::cmp::Reverse((n.pinned, n.updated))
        });
        if !self.book.notes.contains_key(&self.active) {
            self.active = self.rows.first().cloned().unwrap_or_default();
            self.preview = false;
            self.confirm = false;
        }
    }
    fn dirty(&mut self) {
        self.save_at = Some(Instant::now() + Duration::from_millis(300));
        self.sync_at = Instant::now() + Duration::from_secs(3);
        self.refresh();
    }
    fn flush(&mut self) -> bool {
        let result = serde_json::to_vec(&self.book)
            .map_err(anyhow::Error::from)
            .and_then(|v| atomic(&self.path, &v));
        match result {
            Ok(()) => {
                self.save_at = None;
                if self.status.starts_with("Ошибка записи") {
                    self.status.clear()
                }
                true
            }
            Err(e) => {
                self.status = format!("Ошибка записи: {e}");
                self.save_at = Some(Instant::now() + Duration::from_secs(2));
                false
            }
        }
    }
    fn select(&mut self, k: String) {
        if self.active != k && self.book.notes.get(&self.active).is_some_and(Note::blank) {
            self.book.delete(&self.active);
            self.dirty();
        }
        self.active = k;
        self.preview = false;
        self.confirm = false;
    }
    fn new_note(&mut self) {
        self.query.clear();
        let n = Note::new();
        self.select(n.id.clone());
        self.book.add(n);
        self.refresh();
        self.focus = true;
    }
    fn start(&mut self, ctx: &Context, config: Option<PathBuf>) {
        if self.worker.is_some() || !self.flush() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.worker = Some(rx);
        let token = self.token.clone();
        let start = self.book.clone();
        let ctx = ctx.clone();
        self.status = if config.is_some() {
            "Войдите в браузере…"
        } else {
            "Синхронизация…"
        }
        .into();
        std::thread::spawn(move || {
            let event = if let Some(file) = config {
                Event::Login(google::login(&file, &token, start.owner.as_deref()))
            } else {
                let mut end = start.clone();
                let result = google::sync(&token, &mut end);
                Event::Sync(start, end, result)
            };
            let _ = tx.send(event);
            ctx.request_repaint();
        });
    }
    fn tick(&mut self, ctx: &Context) {
        let now = Instant::now();
        let result = self.worker.as_ref().map(|rx| rx.try_recv());
        if matches!(result, Some(Err(mpsc::TryRecvError::Disconnected))) {
            self.worker = None;
            self.status = "Обмен прерван".into();
            self.sync_at = now + Duration::from_secs(60);
        }
        if let Some(Ok(event)) = result {
            self.worker = None;
            match event {
                Event::Login(Ok(email)) => {
                    self.book.owner = Some(email);
                    self.online = true;
                    self.sync_at = now;
                    self.flush();
                }
                Event::Login(Err(e)) => self.status = format!("Вход: {e}"),
                Event::Sync(start, end, result) => {
                    let pending =
                        start.notes != self.book.notes || start.deleted != self.book.deleted;
                    self.book.apply(&start, end);
                    self.refresh();
                    self.status = match result {
                        Ok(()) => format!(
                            "Синхронизировано в {}",
                            chrono::Local::now().format("%H:%M")
                        ),
                        Err(e) => format!("Ошибка обмена: {e}"),
                    };
                    self.sync_at = now + Duration::from_secs(if pending { 3 } else { 60 });
                    self.flush();
                }
            }
        }
        if self.save_at.is_some_and(|t| now >= t) {
            self.flush();
        }
        if self.online && self.worker.is_none() && self.save_at.is_none() && now >= self.sync_at {
            self.start(ctx, None)
        }
        if let Some(t) = self.save_at {
            ctx.request_repaint_after(t.saturating_duration_since(now))
        } else if self.online && self.worker.is_none() {
            ctx.request_repaint_after(self.sync_at.saturating_duration_since(now))
        }
    }
    fn account(&mut self, ui: &mut Ui, ctx: &Context) {
        if self.online {
            ui.label(self.book.owner.as_deref().unwrap_or_default());
            if ui.button("Обновить").clicked() {
                self.start(ctx, None)
            }
            if self.worker.is_none() && ui.button("Выйти").clicked() {
                match fs::remove_file(&self.token) {
                    Ok(()) => {
                        self.online = false;
                        self.status = "Локальные заметки сохранены".into()
                    }
                    Err(e) => self.status = e.to_string(),
                }
            }
        } else if ui
            .button("Войти через Google")
            .on_hover_text("После входа заметки объединятся с Google Drive.")
            .clicked()
        {
            let config = self.path.with_file_name("google-client.json");
            let file = if config.exists() {
                Some(config)
            } else {
                rfd::FileDialog::new()
                    .set_title("Cotes — OAuth Desktop app")
                    .add_filter("Google OAuth", &["json"])
                    .pick_file()
            };
            if let Some(path) = file {
                self.start(ctx, Some(path))
            }
        }
    }
    fn files(&mut self, ui: &mut Ui) {
        ui.menu_button("Файл", |ui| {
            if ui.button("Создать копию JSON").clicked() {
                ui.close_menu();
                if let Some(p) = rfd::FileDialog::new()
                    .set_file_name("Cotes-backup.json")
                    .save_file()
                {
                    self.status = match self.book.backup().and_then(|data| atomic(&p, &data)) {
                        Ok(()) => "Копия сохранена".into(),
                        Err(e) => e.to_string(),
                    };
                }
            }
            if ui.button("Импорт Cotes, MD, TXT").clicked() {
                ui.close_menu();
                if let Some(p) = rfd::FileDialog::new()
                    .add_filter("Заметки", &["json", "md", "txt"])
                    .pick_file()
                {
                    let result = fs::read_to_string(&p)
                        .map_err(anyhow::Error::from)
                        .and_then(|data| {
                            if p.extension()
                                .is_some_and(|e| e.eq_ignore_ascii_case("json"))
                            {
                                self.book.import(data.as_bytes())
                            } else {
                                let mut n = Note::new();
                                n.content = data;
                                n.title = p
                                    .file_stem()
                                    .unwrap_or_default()
                                    .to_string_lossy()
                                    .into_owned();
                                self.book.add(n);
                                Ok(1)
                            }
                        });
                    self.status = match result {
                        Ok(count) => {
                            self.dirty();
                            format!("Добавлено: {count}")
                        }
                        Err(e) => e.to_string(),
                    };
                }
            }
            if let Some(n) = self.book.notes.get(&self.active) {
                if ui.button("Экспорт заметки .md").clicked() {
                    ui.close_menu();
                    if let Some(p) = rfd::FileDialog::new().set_file_name("Cotes.md").save_file() {
                        let text = if n.title.is_empty() {
                            n.content.clone()
                        } else {
                            format!("# {}\n\n{}", n.title, n.content)
                        };
                        if let Err(e) = atomic(&p, text.as_bytes()) {
                            self.status = e.to_string()
                        }
                    }
                }
            }
            ui.separator();
            ui.horizontal(|ui| {
                ui.label("Тема");
                egui::widgets::global_theme_preference_buttons(ui);
            });
        });
    }
    fn sidebar(&mut self, ui: &mut Ui, accent: Color32) {
        ui.add_space(10.);
        ui.horizontal(|ui| {
            ui.label(RichText::new("Cotes").size(28.).strong().color(accent));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| self.files(ui));
        });
        ui.add_space(6.);
        if ui
            .add_sized(
                [ui.available_width(), 38.],
                Button::new(RichText::new("+    Новая заметка").color(Color32::WHITE))
                    .fill(Color32::from_rgb(106, 63, 181)),
            )
            .clicked()
        {
            self.new_note()
        }
        let search = ui.add(
            TextEdit::singleline(&mut self.query)
                .hint_text("Поиск     Ctrl+F")
                .desired_width(f32::INFINITY),
        );
        if ui.input_mut(|i| i.consume_key(Modifiers::CTRL, Key::F)) {
            search.request_focus()
        }
        if search.changed() {
            self.refresh()
        }
        ui.separator();
        let mut clicked = None;
        ScrollArea::vertical().show_rows(ui, 52., self.rows.len(), |ui, range| {
            for i in range {
                let k = &self.rows[i];
                let n = &self.book.notes[k];
                let (rect, r) =
                    ui.allocate_exact_size(vec2(ui.available_width(), 52.), Sense::click());
                let active = k == &self.active;
                if active || r.hovered() {
                    ui.painter().rect_filled(
                        rect,
                        7.,
                        if active {
                            accent.gamma_multiply(0.2)
                        } else {
                            ui.visuals().widgets.hovered.bg_fill
                        },
                    );
                }
                let painter = ui.painter_at(rect.shrink(4.));
                let title = format!(
                    "{}{}",
                    if n.pinned { "★  " } else { "" },
                    n.label().chars().take(80).collect::<String>()
                );
                painter.text(
                    rect.min + vec2(8., 6.),
                    Align2::LEFT_TOP,
                    title,
                    FontId::proportional(16.),
                    ui.visuals().text_color(),
                );
                let excerpt = n
                    .content
                    .lines()
                    .map(str::trim)
                    .find(|s| !s.is_empty() && *s != n.label())
                    .unwrap_or("");
                painter.text(
                    rect.min + vec2(8., 29.),
                    Align2::LEFT_TOP,
                    excerpt.chars().take(70).collect::<String>(),
                    FontId::proportional(13.),
                    ui.visuals().weak_text_color(),
                );
                if r.clicked() {
                    clicked = Some(k.clone())
                }
            }
        });
        if let Some(k) = clicked {
            self.select(k)
        }
    }
    fn editor(&mut self, ui: &mut Ui) {
        let Some(n) = self.book.notes.get_mut(&self.active) else {
            ui.vertical_centered(|ui| {
                ui.add_space(ui.available_height() * 0.35);
                ui.heading("Заметок пока нет");
                ui.label("Нажмите Ctrl+N или импортируйте копию через «Файл».");
            });
            return;
        };
        let mut changed = false;
        let mut remove = false;
        ui.horizontal(|ui| {
            if ui
                .selectable_label(
                    self.preview,
                    if self.preview {
                        "Редактировать"
                    } else {
                        "Читать"
                    },
                )
                .clicked()
            {
                self.preview = !self.preview
            }
            if ui
                .selectable_label(
                    n.pinned,
                    if n.pinned {
                        "Открепить"
                    } else {
                        "Закрепить"
                    },
                )
                .clicked()
            {
                n.pinned = !n.pinned;
                n.touch(false);
                changed = true;
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if self.confirm {
                    if ui.button("Отмена").clicked() {
                        self.confirm = false
                    }
                    remove = ui.button("Да, удалить").clicked();
                } else if ui.button("Удалить").clicked() {
                    self.confirm = true
                }
            });
        });
        ui.separator();
        let mut edited = false;
        ui.push_id((&n.id, self.preview), |ui| {
            ScrollArea::vertical().show(ui, |ui| {
                if self.preview {
                    if !n.title.is_empty() {
                        ui.heading(&n.title);
                    }
                    let before = n.content.clone();
                    CommonMarkViewer::new().show_mut(ui, &mut self.cache, &mut n.content);
                    edited = before != n.content;
                } else {
                    let title = ui.add(
                        TextEdit::singleline(&mut n.title)
                            .font(FontId::proportional(26.))
                            .hint_text("Заголовок")
                            .frame(false)
                            .desired_width(f32::INFINITY),
                    );
                    if self.focus {
                        title.request_focus();
                        self.focus = false
                    }
                    let body = ui.add(
                        TextEdit::multiline(&mut n.content)
                            .hint_text("Текст заметки…")
                            .frame(false)
                            .desired_width(f32::INFINITY)
                            .desired_rows(24),
                    );
                    if title.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                        body.request_focus()
                    }
                    edited = title.changed() || body.changed();
                }
            });
        });
        if edited {
            n.touch(true);
            changed = true
        }
        if remove {
            self.undo = self.book.delete(&self.active);
            self.confirm = false;
            changed = true
        }
        if changed {
            // Typing only moves this note to the top of its pin group.
            if edited && !remove && self.query.is_empty() {
                self.save_at = Some(Instant::now() + Duration::from_millis(300));
                self.sync_at = Instant::now() + Duration::from_secs(3);
                self.rows.retain(|k| k != &self.active);
                let pos = if self.book.notes[&self.active].pinned {
                    0
                } else {
                    self.rows.partition_point(|k| self.book.notes[k].pinned)
                };
                self.rows.insert(pos, self.active.clone());
            } else {
                self.dirty()
            }
        }
    }
}
impl eframe::App for App {
    fn update(&mut self, ctx: &Context, _: &mut eframe::Frame) {
        self.tick(ctx);
        if ctx.input_mut(|i| i.consume_key(Modifiers::CTRL, Key::N)) {
            self.new_note()
        }
        let accent = if ctx.style().visuals.dark_mode {
            Color32::from_rgb(206, 177, 255)
        } else {
            Color32::from_rgb(106, 63, 181)
        };
        TopBottomPanel::bottom("account").show(ctx, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.add_enabled_ui(self.worker.is_none(), |ui| self.account(ui, ctx));
                if self.worker.is_some() {
                    ui.spinner();
                }
                ui.small(if self.status.starts_with("Ошибка записи") {
                    &self.status
                } else if self.save_at.is_some() {
                    "Сохранение…"
                } else if self.status.is_empty() {
                    "На этом компьютере"
                } else {
                    &self.status
                });
                if self.undo.is_some() && ui.button("Вернуть удалённую").clicked() {
                    let mut n = self.undo.take().unwrap();
                    n.changed = self.book.time(&n.id).unwrap_or(n.changed);
                    n.touch(false);
                    self.select(n.id.clone());
                    self.book.add(n);
                    self.dirty();
                }
            });
        });
        SidePanel::left("notes")
            .default_width(285.)
            .width_range(220.0..=420.)
            .show(ctx, |ui| self.sidebar(ui, accent));
        CentralPanel::default()
            .frame(Frame::central_panel(&ctx.style()).inner_margin(20))
            .show(ctx, |ui| self.editor(ui));
        ctx.output_mut(|o| {
            o.commands.retain(|cmd| match cmd {
                OutputCommand::OpenUrl(u) => {
                    u.url.starts_with("https://") || u.url.starts_with("http://")
                }
                _ => true,
            })
        });
        if self.save_at.is_some() {
            ctx.request_repaint_after(Duration::from_millis(310))
        }
        if ctx.input(|i| i.viewport().close_requested()) && self.save_at.is_some() && !self.flush()
        {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose)
        }
    }
    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) {
        if self.save_at.is_some() {
            self.flush();
        }
    }
}
