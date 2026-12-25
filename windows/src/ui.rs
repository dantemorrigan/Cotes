mod editor;
mod fluent;
mod icons;
mod navigation;
use crate::{google, model::*};
use anyhow::{Context as _, Result};
use eframe::egui::{self, *};
use egui_commonmark::{CommonMarkCache, CommonMarkViewer};
use fluent::*;
use icons as ic;
use std::collections::{BTreeMap, BTreeSet};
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
    let make_app = move |google_mark| App {
        google_mark,
        logo: None,
        settings: false,
        confirm_merge: false,
        drawer: false,
        scope: String::new(),
        tags: Default::default(),
        alpha: false,
        zen: false,
        motion: true,
        opened: Instant::now(),
        book,
        path,
        token,
        online,
        display_name: String::new(),
        avatar: None,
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
    // Same mark as Android res/drawable/ic_google.xml, bundled for offline use.
    let google = eframe::icon_data::from_png_bytes(include_bytes!("../assets/google-g.png"))?;
    let google_image = ColorImage::from_rgba_unmultiplied(
        [google.width as usize, google.height as usize],
        &google.rgba,
    );

    let icon = eframe::icon_data::from_png_bytes(include_bytes!(
        "../../fastlane/metadata/android/ru-RU/images/icon.png"
    ))?;
    let mask = ColorImage::from_rgba_unmultiplied(
        [icon.width as usize, icon.height as usize],
        &icon
            .rgba
            .chunks_exact(4)
            .flat_map(|rgba| [255, 255, 255, 255 - rgba[0]])
            .collect::<Vec<_>>(),
    );
    let options = eframe::NativeOptions {
        viewport: ViewportBuilder::default()
            .with_icon(icon)
            .with_inner_size([1230., 790.])
            .with_min_inner_size([780., 520.]),
        ..Default::default()
    };
    eframe::run_native(
        "Cotes",
        options,
        Box::new(move |cc| {
            install(&cc.egui_ctx);
            let mut app = make_app(cc.egui_ctx.load_texture(
                "Google G",
                google_image,
                TextureOptions::LINEAR,
            ));
            if app.online {
                match google::restore(&app.token, app.book.owner.as_deref()) {
                    Ok(profile) => app.set_profile(&cc.egui_ctx, profile),
                    Err(_) => {
                        app.online = false;
                        app.status = "Войдите в Google снова".into();
                    }
                }
            }
            app.reindex();
            app.refresh();
            if let Ok(bytes) = fs::read(app.path.with_file_name("appearance.json")) {
                if let Ok((theme, motion)) = serde_json::from_slice::<(String, bool)>(&bytes) {
                    app.motion = motion;
                    cc.egui_ctx.set_theme(match theme.as_str() {
                        "dark" => ThemePreference::Dark,
                        "light" => ThemePreference::Light,
                        _ => ThemePreference::System,
                    });
                }
            }
            app.logo = Some(
                cc.egui_ctx
                    .load_texture("Cotes", mask, TextureOptions::LINEAR),
            );
            Ok(Box::new(app))
        }),
    )
    .map_err(|e| anyhow::anyhow!("{e}"))
}

enum Event {
    Login(Result<google::Profile>),
    Sync(Book, Book, Result<()>),
}
struct App {
    google_mark: TextureHandle,
    logo: Option<TextureHandle>,
    settings: bool,
    confirm_merge: bool,
    drawer: bool,
    scope: String,
    tags: BTreeMap<String, BTreeSet<String>>,
    alpha: bool,
    zen: bool,
    motion: bool,
    opened: Instant,
    book: Book,
    path: PathBuf,
    token: PathBuf,
    online: bool,
    display_name: String,
    avatar: Option<TextureHandle>,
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
    fn reindex(&mut self) {
        self.tags = self
            .book
            .notes
            .iter()
            .map(|(key, n)| (key.clone(), navigation::tags(n)))
            .collect();
    }
    fn refresh(&mut self) {
        let q = self.query.trim().to_lowercase();
        self.rows = self
            .book
            .notes
            .values()
            .filter(|n| match self.scope.as_str() {
                "" => true,
                "*" => n.pinned,
                tag => self.tags.get(&n.id).is_some_and(|set| set.contains(tag)),
            })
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
        if self.alpha {
            self.rows
                .sort_by_cached_key(|key| self.book.notes[key].label().to_lowercase());
        }
        if !self.book.notes.contains_key(&self.active) {
            self.active = self.rows.first().cloned().unwrap_or_default();
            self.preview = false;
            self.confirm = false;
        }
    }
    fn dirty(&mut self) {
        if let Some(n) = self.book.notes.get(&self.active) {
            self.tags.insert(n.id.clone(), navigation::tags(n));
        } else {
            self.tags.remove(&self.active);
        }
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
        self.opened = Instant::now();
        self.preview = false;
        self.confirm = false;
    }
    fn new_note(&mut self) {
        self.scope.clear();
        self.query.clear();
        let n = Note::new();
        self.select(n.id.clone());
        self.book.add(n);
        self.refresh();
        self.focus = true;
    }
    fn set_profile(&mut self, ctx: &Context, profile: google::Profile) {
        self.book.owner = Some(profile.email);
        self.display_name = profile.name;
        self.avatar = profile.avatar.map(|image| {
            let size = [image.width() as usize, image.height() as usize];
            ctx.load_texture(
                "Google profile",
                ColorImage::from_rgba_unmultiplied(size, image.as_raw()),
                TextureOptions::LINEAR,
            )
        });
        self.online = true;
    }
    fn start(&mut self, ctx: &Context, config: Option<google::Client>) {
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
            let event = if let Some(client) = config {
                Event::Login(google::login(client, &token, start.owner.as_deref()))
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
                Event::Login(Ok(profile)) => {
                    // A deletion made before the first sign-in must never delete a phone note.
                    if self.book.owner.is_none() {
                        self.book.deleted.clear();
                        self.undo = None;
                    }
                    self.set_profile(ctx, profile);
                    self.sync_at = now;
                    self.flush();
                }
                Event::Login(Err(e)) => self.status = format!("Вход: {e}"),
                Event::Sync(start, end, result) => {
                    let pending =
                        start.notes != self.book.notes || start.deleted != self.book.deleted;
                    self.book.apply(&start, end);
                    self.reindex();
                    self.refresh();
                    self.status = match result {
                        Ok(()) => format!(
                            "Синхронизировано в {}",
                            chrono::Local::now().format("%H:%M")
                        ),
                        Err(e) if e.is::<google::Reconnect>() => {
                            self.online = false;
                            self.avatar = None;
                            self.display_name.clear();
                            e.to_string()
                        }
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
    fn sign_in_button(&self, ui: &mut Ui) -> Response {
        let (rect, response) = ui.allocate_exact_size(vec2(206., 40.), Sense::click());
        let dark = ui.visuals().dark_mode;
        let (base, ink, outline) = if dark {
            (rgb(0x131314), rgb(0xe3e3e3), rgb(0x8e918f))
        } else {
            (Color32::WHITE, rgb(0x1f1f1f), rgb(0x747775))
        };
        let state = if response.is_pointer_button_down_on() {
            0.12
        } else {
            0.08 * hover(ui, &response)
        };
        ui.painter().rect(
            rect,
            6.,
            mix(base, ink, state),
            Stroke::new(1., outline),
            StrokeKind::Inside,
        );
        let left = rect.left_center();
        google_icon(ui, left + vec2(22., 0.), self.google_mark.id());
        caption(
            ui,
            left + vec2(42., 0.),
            "Войти через Google",
            FontId::proportional(14.),
            ink,
            rect.width() - 54.,
        );
        response.on_hover_cursor(CursorIcon::PointingHand)
    }
    fn account(&mut self, ui: &mut Ui, ctx: &Context) {
        if self.online {
            ui.horizontal(|ui| {
                if let Some(photo) = &self.avatar {
                    ui.add(egui::Image::new((photo.id(), Vec2::splat(40.))).corner_radius(20));
                }
                ui.vertical(|ui| {
                    if !self.display_name.is_empty() {
                        ui.strong(&self.display_name);
                    }
                    ui.label(self.book.owner.as_deref().unwrap_or_default());
                });
            });
            if ui.button("Обновить").clicked() {
                self.start(ctx, None)
            }
            if self.worker.is_none() && ui.button("Выйти").clicked() {
                match fs::remove_file(&self.token) {
                    Ok(()) => {
                        self.online = false;
                        self.avatar = None;
                        self.display_name.clear();
                        self.status = "Локальные заметки сохранены".into()
                    }
                    Err(e) => self.status = e.to_string(),
                }
            }
        } else if self.confirm_merge {
            ui.label("После входа локальные заметки объединятся с записями в Google Drive. Правки с ПК станут доступны на телефоне.");
            ui.horizontal(|ui| {
                if ui.button("Продолжить вход").clicked() {
                    self.confirm_merge = false;
                    self.begin_login(ctx);
                }
                if ui.button("Отмена").clicked() {
                    self.confirm_merge = false;
                }
            });
        } else if self
            .sign_in_button(ui)
            .on_hover_text("После входа заметки объединятся с Google Drive.")
            .clicked()
        {
            if self.book.notes.values().any(|n| !n.blank()) || !self.book.deleted.is_empty() {
                self.confirm_merge = true;
            } else {
                self.begin_login(ctx);
            }
        }
        if !self.status.is_empty() {
            ui.small(&self.status);
        }
    }
    fn begin_login(&mut self, ctx: &Context) {
        match google::desktop_client(&self.path.with_file_name("google-client.json")) {
            Ok(client) => self.start(ctx, Some(client)),
            Err(e) => self.status = e.to_string(),
        }
    }
    fn import(&mut self) {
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
                    self.reindex();
                    self.scope.clear();
                    self.query.clear();
                    self.dirty();
                    format!("Добавлено: {count}")
                }
                Err(e) => e.to_string(),
            };
        }
    }
    fn files(&mut self, ui: &mut Ui) {
        if ui.button("Импорт Cotes, MD, TXT").clicked() {
            self.import();
        }
        if ui.button("Создать копию JSON").clicked() {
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
        if let Some(n) = self.book.notes.get(&self.active) {
            if ui.button("Экспорт заметки .md").clicked() {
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
    }
    fn view(&mut self, ctx: &Context) {
        let c = Colors::new(ctx.style().visuals.dark_mode);
        let compact = ctx.screen_rect().width() < 1000.;
        let duration = if self.motion { 0.18 } else { 0. };
        if ctx.style().animation_time != duration {
            ctx.style_mut(|s| s.animation_time = duration)
        }
        if !self.confirm && !self.settings && !self.drawer {
            if ctx.input_mut(|i| i.consume_key(Modifiers::CTRL | Modifiers::SHIFT, Key::F)) {
                self.zen = !self.zen
            }
            if ctx.input_mut(|i| i.consume_key(Modifiers::CTRL, Key::F)) {
                self.zen = false;
                ctx.memory_mut(|m| m.request_focus(Id::new("search")))
            }
            if ctx.input_mut(|i| i.consume_key(Modifiers::CTRL, Key::N)) {
                self.new_note()
            }
        }
        TopBottomPanel::bottom("status")
            .frame(
                Frame::NONE
                    .fill(c.list)
                    .inner_margin(Margin::symmetric(12, 4)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().interact_size.y = 22.;
                    if self.worker.is_some() {
                        ui.spinner();
                    } else {
                        ui.label(
                            RichText::new(if self.online {
                                ic::CLOUD
                            } else {
                                ic::CHECKMARK
                            })
                            .font(glyph(16.))
                            .color(c.muted),
                        );
                    }
                    let status = if self.status.starts_with("Ошибка записи") {
                        &self.status
                    } else if self.save_at.is_some() {
                        "Сохранение…"
                    } else if self.status.is_empty() {
                        "Сохранено на устройстве"
                    } else {
                        &self.status
                    };
                    let (r, resp) = ui.allocate_exact_size(
                        vec2((ui.available_width() - 270.).max(170.), 22.),
                        Sense::hover(),
                    );
                    caption(
                        ui,
                        r.left_center(),
                        status,
                        FontId::proportional(12.),
                        c.muted,
                        r.width(),
                    );
                    resp.on_hover_text(status);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if (compact || self.zen)
                            && ui
                                .link(RichText::new("Настройки").size(12.).color(c.muted))
                                .clicked()
                        {
                            self.settings = true
                        }
                        if self.undo.is_some()
                            && ui
                                .link(RichText::new("Отменить удаление").size(12.).color(c.accent))
                                .clicked()
                        {
                            let mut n = self.undo.take().unwrap();
                            n.changed = self.book.time(&n.id).unwrap_or(n.changed);
                            n.touch(false);
                            self.select(n.id.clone());
                            self.book.add(n);
                            self.dirty();
                        }
                    });
                });
            });
        pane(ctx, "nav", 213., !compact && !self.zen, c.rail, |ui| {
            self.navigation(ui, c)
        });
        pane(
            ctx,
            "list",
            if compact { 272. } else { 300. },
            !self.zen,
            c.list,
            |ui| self.list(ui, c, compact),
        );
        CentralPanel::default()
            .frame(Frame::NONE.fill(c.paper))
            .show(ctx, |ui| {
                ui.painter().vline(
                    ui.max_rect().left(),
                    ui.max_rect().y_range(),
                    Stroke::new(1., c.line),
                );
                self.editor(ui, c);
            });
        if self.drawer {
            let modal = Modal::new(Id::new("nav-drawer"))
                .frame(Frame::NONE.fill(c.rail).inner_margin(12).corner_radius(10))
                .show(ctx, |ui| {
                    ui.set_width(210.);
                    ui.set_height(420.);
                    self.navigation(ui, c);
                });
            if modal.should_close()
                || self.settings
                || (ctx.input(|i| i.pointer.any_click()) && modal.response.contains_pointer())
            {
                self.drawer = false
            }
        }
        if !self.settings {
            self.confirm_merge = false;
        }
        if self.settings {
            let old = (ctx.options(|o| o.theme_preference), self.motion);
            let modal = Modal::new(Id::new("settings"))
                .frame(Frame::NONE.fill(c.paper).inner_margin(24).corner_radius(12))
                .show(ctx, |ui| {
                    ui.set_width(410.);
                    ui.horizontal(|ui| {
                        ui.heading("Настройки");
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if tool(ui, c, ic::DISMISS, "Закрыть", false) {
                                self.settings = false
                            }
                        });
                    });
                    ui.add_space(10.);
                    ui.label(RichText::new("Оформление").font(bold(16.)));
                    ui.horizontal(|ui| {
                        ui.label("Тема");
                        for (pref, title) in [
                            (ThemePreference::System, "Системная"),
                            (ThemePreference::Light, "Светлая"),
                            (ThemePreference::Dark, "Тёмная"),
                        ] {
                            if ui.selectable_label(old.0 == pref, title).clicked() {
                                ctx.set_theme(pref)
                            }
                        }
                    });
                    ui.checkbox(&mut self.motion, "Плавные анимации");
                    ui.separator();
                    ui.horizontal(|ui| {
                        if self.online {
                            let (area, _) =
                                ui.allocate_exact_size(Vec2::splat(20.), Sense::hover());
                            google_icon(ui, area.center(), self.google_mark.id());
                        }
                        ui.label(RichText::new("Google Drive").font(bold(16.)));
                    });
                    ui.add_enabled_ui(self.worker.is_none(), |ui| self.account(ui, ctx));
                    ui.separator();
                    ui.label(RichText::new("Файлы и резервные копии").font(bold(16.)));
                    self.files(ui);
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
                    self.status = e.to_string()
                }
            }
            if modal.should_close() {
                self.settings = false
            }
        }
    }
}
fn stamp(time: i64, long: bool) -> String {
    let Some(dt) = chrono::DateTime::from_timestamp_millis(time) else {
        return String::new();
    };
    let t = dt.with_timezone(&chrono::Local);
    let today = chrono::Local::now().date_naive();
    let day = match (today - t.date_naive()).num_days() {
        0 => "Сегодня".into(),
        1 => "Вчера".into(),
        _ => t.format("%d.%m.%Y").to_string(),
    };
    if long || t.date_naive() == today {
        format!("{day}, {}", t.format("%H:%M"))
    } else {
        day
    }
}
impl eframe::App for App {
    fn update(&mut self, ctx: &Context, _: &mut eframe::Frame) {
        self.tick(ctx);
        self.view(ctx);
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
