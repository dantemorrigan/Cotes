mod selection;
use selection::WordEdit;
mod dialogs;
use dialogs::Page;
mod editor;
mod fluent;
mod icons;
mod layout;
mod navigation;
use crate::sort::Sort;
use crate::{google, model::*, sound::Sound};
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
    let (_guard, dir, token, migrated) = crate::storage::open(&exe)?;
    crate::tray::refresh_exe_icon(&exe);
    let path = dir.join("notes.json");
    let book = Book::load(&path).with_context(|| {
        tf!(
            "Не удалось открыть {}. Файл сохранён без изменений.",
            "Could not open {}. The original file is unchanged.",
            path.display()
        )
    })?;
    let restored = google::restore(&token, &dir, &book);
    let old = exe.with_file_name("CotesData").join("account.dat");
    let recovery =
        (matches!(restored, Ok(None)) && !token.exists() && book.owner.is_some() && old.is_file())
            .then_some(old);
    // Same mark as Android res/drawable/ic_google.xml, bundled for offline use.
    let google = eframe::icon_data::from_png_bytes(include_bytes!("../assets/google-g.png"))?;
    let google_image = ColorImage::from_rgba_unmultiplied(
        [google.width as usize, google.height as usize],
        &google.rgba,
    );

    let icon = eframe::icon_data::from_png_bytes(include_bytes!("../assets/Cotes.png"))?;
    let logo =
        ColorImage::from_rgba_unmultiplied([icon.width as usize, icon.height as usize], &icon.rgba);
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
            let mut app = App::new(
                cc.egui_ctx
                    .load_texture("Google G", google_image, TextureOptions::LINEAR),
                book,
                path,
                token,
                recovery,
                migrated,
            );
            match restored {
                Ok(Some(profile)) => {
                    let unbound = app.book.owner.is_none();
                    app.set_profile(&cc.egui_ctx, profile);
                    if unbound {
                        app.flush();
                    }
                }
                Ok(None) if app.recovery.is_some() => {
                    app.status = tr!(
                        "Найден прежний сеанс. Откройте настройки Google Drive.",
                        "Previous session found. Open Google Drive settings."
                    )
                    .into();
                }
                Ok(None) => {}
                Err(e) => app.status = format!("Google: {}", crate::lang::error(&e)),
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
                    .load_texture("Cotes", logo, TextureOptions::LINEAR),
            );
            if !crate::tray::attach(cc) {
                app.status = tr!(
                    "Не удалось добавить значок в область уведомлений",
                    "Could not add the notification area icon"
                )
                .into();
            }
            Ok(Box::new(app))
        }),
    )
    .map_err(|_| {
        anyhow::anyhow!(tr!(
            "Не удалось запустить окно Cotes. Проверьте драйвер OpenGL.",
            "Could not open the Cotes window. Check your OpenGL driver."
        ))
    })
}

enum Request {
    Revoke,
    Login(google::Client),
    Manual,
    Background,
}

enum Event {
    Revoked(Result<()>),
    Progress(usize, usize, Vec<Note>),
    Login(Result<google::Profile>),
    Sync(Book, Book, Result<()>, bool),
}
struct App {
    google_mark: TextureHandle,
    logo: Option<TextureHandle>,
    settings: bool,
    page: Page,
    switched: Instant,
    confirm_merge: bool,
    confirm_revoke: bool,
    drawer: bool,
    scope: String,
    tags: BTreeMap<String, BTreeSet<String>>,
    workspace: layout::Workspace,
    zen: bool,
    motion: bool,
    opened: Instant,
    book: Book,
    path: PathBuf,
    token: PathBuf,
    online: bool,
    recovery: Option<PathBuf>,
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
    progress: Option<(usize, usize)>,
    focus: bool,
    confirm: bool,
}
impl App {
    fn new(
        google_mark: TextureHandle,
        book: Book,
        path: PathBuf,
        token: PathBuf,
        recovery: Option<PathBuf>,
        migrated: bool,
    ) -> Self {
        Self {
            google_mark,
            logo: None,
            settings: false,
            page: Page::Appearance,
            switched: Instant::now(),
            confirm_merge: false,
            confirm_revoke: false,
            drawer: false,
            scope: String::new(),
            tags: Default::default(),
            workspace: layout::Workspace::load(&path),
            zen: false,
            motion: true,
            opened: Instant::now(),
            book,
            path,
            token,
            online: false,
            recovery,
            display_name: String::new(),
            avatar: None,
            active: String::new(),
            query: String::new(),
            rows: vec![],
            status: if migrated {
                tr!(
                    "Заметки перенесены в постоянное хранилище",
                    "Notes moved to permanent storage"
                )
                .into()
            } else {
                String::new()
            },
            preview: false,
            cache: Default::default(),
            undo: None,
            save_at: None,
            sync_at: Instant::now(),
            worker: None,
            progress: None,
            focus: false,
            confirm: false,
        }
    }

    fn reindex(&mut self) {
        self.tags = self
            .book
            .notes
            .iter()
            .map(|(key, n)| (key.clone(), navigation::tags(n)))
            .collect();
    }
    fn sort_rows(&self, rows: &mut [String]) {
        self.workspace.sort.apply(rows, &self.book);
        self.workspace.group_pins(rows, &self.book);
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
        let mut rows = std::mem::take(&mut self.rows);
        self.sort_rows(&mut rows);
        self.rows = rows;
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
                if self.status.starts_with(tr!("Ошибка записи", "Save failed")) {
                    self.status.clear()
                }
                true
            }
            Err(e) => {
                self.status = tf!(
                    "Ошибка записи: {}",
                    "Save failed: {}",
                    crate::lang::error(&e)
                );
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
        Sound::Create.play(self.workspace.muted);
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
        self.recovery = None;
        self.online = true;
    }
    fn start(&mut self, ctx: &Context, request: Request) {
        if self.worker.is_some() || !self.flush() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.worker = Some(rx);
        self.progress = None;
        let token = self.token.clone();
        let start = self.book.clone();
        let ctx = ctx.clone();
        self.status = if matches!(request, Request::Revoke) {
            tr!(
                "Отзываем доступ Cotes в Google…",
                "Revoking Google access for Cotes…"
            )
        } else if matches!(request, Request::Login(_)) {
            tr!("Войдите в браузере…", "Sign in using your browser…")
        } else {
            tr!(
                "Получение списка Google Drive…",
                "Listing Google Drive files…"
            )
        }
        .into();
        std::thread::spawn(move || {
            let event = if matches!(request, Request::Revoke) {
                Event::Revoked(google::revoke(&token, start.owner.as_deref()))
            } else if let Request::Login(client) = request {
                Event::Login(google::login(client, &token, start.owner.as_deref()))
            } else {
                let mut end = start.clone();
                let result = google::sync(&token, &mut end, |done, total, notes| {
                    let _ = tx.send(Event::Progress(done, total, notes));
                    ctx.request_repaint();
                });
                Event::Sync(start, end, result, matches!(request, Request::Manual))
            };
            let _ = tx.send(event);
            ctx.request_repaint();
        });
    }
    fn tick(&mut self, ctx: &Context) {
        let now = Instant::now();
        while let Some(result) = self.worker.as_ref().map(|rx| rx.try_recv()) {
            let event = match result {
                Ok(e) => e,
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.worker = None;
                    self.status = tr!("Обмен прерван", "Sync interrupted").into();
                    self.sync_at = now + Duration::from_secs(60);
                    break;
                }
            };
            if !matches!(event, Event::Progress(..)) {
                self.worker = None;
            }
            match event {
                Event::Progress(done, total, notes) => {
                    if total > 0 {
                        self.progress = Some((done, total));
                        self.status = tf!(
                            "Синхронизация · {}%   ({done} из {total})",
                            "Syncing · {}%   ({done} of {total})",
                            done * 100 / total
                        );
                    }
                    if !notes.is_empty() {
                        for note in notes {
                            if self.book.time(&note.id).is_none() {
                                self.tags.insert(note.id.clone(), navigation::tags(&note));
                                self.book.base.insert(note.id.clone(), note.changed);
                                self.book.add(note);
                            }
                        }
                        self.refresh();
                        self.save_at.get_or_insert(now + Duration::from_millis(600));
                    }
                }
                Event::Revoked(Ok(())) => self.sign_out(true),
                Event::Revoked(Err(e)) => {
                    self.status = tf!(
                        "Отзыв не подтверждён. {}. Повторите или проверьте доступ в Google.",
                        "Could not confirm revocation. {}. Try again or check access in Google.",
                        crate::lang::error(&e)
                    );
                    self.sync_at = now + Duration::from_secs(60);
                }
                Event::Login(Ok(profile)) => {
                    // A deletion made before the first sign-in must never delete a phone note.
                    if self.book.owner.is_none() {
                        self.book.deleted.clear();
                        self.undo = None;
                    }
                    self.set_profile(ctx, profile);
                    Sound::SignedIn.play(self.workspace.muted);
                    self.sync_at = now;
                    self.flush();
                }
                Event::Login(Err(e)) => {
                    self.status = tf!("Вход: {}", "Sign-in: {}", crate::lang::error(&e))
                }
                Event::Sync(start, end, result, manual) => {
                    if manual && result.is_ok() {
                        Sound::SyncDone.play(self.workspace.muted);
                    }
                    let pending =
                        self.book.notes.iter().any(|(k, n)| {
                            start.notes.get(k) != Some(n) && end.notes.get(k) != Some(n)
                        }) || start.deleted != self.book.deleted;
                    self.book.apply(&start, end);
                    self.reindex();
                    self.refresh();
                    self.status = match result {
                        Ok(()) if self.book.notes.is_empty() => tr!(
                            "В папке Cotes на Google Drive нет заметок. Проверьте аккаунт.",
                            "The Cotes folder in Google Drive is empty. Check your account."
                        )
                        .into(),
                        Ok(()) => tf!(
                            "100% · Синхронизировано в {} · Заметок: {}",
                            "100% · Synced at {} · Notes: {}",
                            chrono::Local::now().format("%H:%M"),
                            self.book.notes.len()
                        ),
                        Err(e) if e.is::<google::Reconnect>() => {
                            self.online = false;
                            self.avatar = None;
                            self.display_name.clear();
                            crate::lang::error(&e)
                        }
                        Err(e) => tf!(
                            "Ошибка обмена: {}",
                            "Sync failed: {}",
                            crate::lang::error(&e)
                        ),
                    };
                    if pending && self.online && self.status.starts_with("100%") {
                        self.status = tr!(
                            "Новые правки ожидают синхронизации",
                            "New changes waiting to sync"
                        )
                        .into();
                    }
                    self.sync_at = now + Duration::from_secs(if pending { 3 } else { 60 });
                    self.flush();
                }
            }
        }
        if self.save_at.is_some_and(|t| now >= t) {
            self.flush();
        }
        if self.online && self.worker.is_none() && self.save_at.is_none() && now >= self.sync_at {
            self.start(ctx, Request::Background)
        }
        if self.worker.is_some() {
            ctx.request_repaint_after(Duration::from_millis(250));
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
            tr!("Войти через Google", "Sign in with Google"),
            FontId::proportional(14.),
            ink,
            rect.width() - 54.,
        );
        response.on_hover_cursor(CursorIcon::PointingHand)
    }
    fn sign_out(&mut self, revoked: bool) {
        self.confirm_revoke = false;
        self.online = false;
        self.avatar = None;
        self.display_name.clear();
        self.status = match crate::session::sign_out(&self.token) {
            Ok(()) => {
                Sound::SignOut.play(self.workspace.muted);
                if revoked {
                    tr!(
                        "Google принял отзыв доступа. Заметки сохранены на ПК.",
                        "Google accepted the revocation request. Your notes are still on this PC."
                    )
                } else {
                    tr!(
                        "Вы вышли на этом ПК. Разрешение в Google осталось в силе.",
                        "Signed out on this PC. Google access is still granted."
                    )
                }
            }
            Err(_) if revoked => tr!(
                "Google принял отзыв, но файл сеанса не удалось очистить.",
                "Google accepted the request, but the local session could not be cleared."
            ),
            Err(_) => tr!(
                "Не удалось очистить сеанс. При перезапуске вход может восстановиться.",
                "Could not clear the session. You may be signed in again on restart."
            ),
        }
        .into();
    }
    fn begin_login(&mut self, ctx: &Context) {
        match google::desktop_client(&self.path.with_file_name("google-client.json")) {
            Ok(client) => self.start(ctx, Request::Login(client)),
            Err(e) => self.status = crate::lang::error(&e),
        }
    }
    fn import(&mut self) {
        if let Some(paths) = rfd::FileDialog::new()
            .set_title(tr!("Импортировать заметки", "Import notes"))
            .add_filter(
                tr!("Заметки", "Notes"),
                &["json", "md", "markdown", "txt", "zip"],
            )
            .pick_files()
        {
            let result = self.book.import_files(&paths);
            self.status = match result {
                Ok(count) => {
                    if count > 0 {
                        Sound::Import.play(self.workspace.muted);
                    }
                    self.reindex();
                    self.scope.clear();
                    self.query.clear();
                    self.dirty();
                    tf!("Добавлено: {count}", "Notes added: {count}")
                }
                Err(e) => crate::lang::error(&e),
            };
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
                    if let Some((done, total)) = self.progress.filter(|_| self.worker.is_some()) {
                        ui.add(
                            ProgressBar::new(done as f32 / total as f32)
                                .desired_width(84.)
                                .desired_height(5.)
                                .fill(c.accent),
                        );
                    } else if self.worker.is_some() {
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
                    let status = if self.status.starts_with(tr!("Ошибка записи", "Save failed"))
                    {
                        &self.status
                    } else if self.save_at.is_some() && self.worker.is_none() {
                        tr!("Сохранение…", "Saving…")
                    } else if self.status.is_empty() {
                        tr!("Сохранено на устройстве", "Saved on this device")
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
                                .link(
                                    RichText::new(tr!("Настройки", "Settings"))
                                        .size(12.)
                                        .color(c.muted),
                                )
                                .clicked()
                        {
                            Sound::Gear.play(self.workspace.muted);
                            self.page = Page::Appearance;
                            self.settings = true
                        }
                        if self.undo.is_some()
                            && ui
                                .link(
                                    RichText::new(tr!("Отменить удаление", "Undo deletion"))
                                        .size(12.)
                                        .color(c.accent),
                                )
                                .clicked()
                        {
                            let mut n = self.undo.take().unwrap();
                            n.changed = self.book.time(&n.id).unwrap_or(n.changed);
                            n.touch(false);
                            self.select(n.id.clone());
                            self.book.add(n);
                            Sound::Restore.play(self.workspace.muted);
                            self.dirty();
                        }
                    });
                });
            });
        pane(ctx, "nav", 213., !compact && !self.zen, c.rail, |ui| {
            self.navigation(ui, c)
        });
        let remaining = ctx.available_rect();
        let limit = (remaining.width() - 400.).max(236.);
        let width = self
            .workspace
            .width
            .unwrap_or(if compact { 272. } else { 300. });
        pane(
            ctx,
            "list",
            width.clamp(236., limit),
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
                if !self.zen {
                    self.divider(ui, c, remaining.left(), limit);
                }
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
        self.settings_dialog(ctx, c);
    }
}
fn stamp(time: i64, long: bool) -> String {
    let Some(dt) = chrono::DateTime::from_timestamp_millis(time) else {
        return String::new();
    };
    let t = dt.with_timezone(&chrono::Local);
    let today = chrono::Local::now().date_naive();
    let day = match (today - t.date_naive()).num_days() {
        0 => tr!("Сегодня", "Today").into(),
        1 => tr!("Вчера", "Yesterday").into(),
        _ => t.format(tr!("%d.%m.%Y", "%b %e, %Y")).to_string(),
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

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn edit_search_reorder_reopen_and_render_dialogs() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("notes.json");
        let ctx = Context::default();
        install(&ctx);
        let mark = ctx.load_texture(
            "fixture",
            ColorImage::new([2, 2], Color32::WHITE),
            Default::default(),
        );
        let mut app = App::new(
            mark,
            Book::default(),
            path.clone(),
            dir.path().join("google-session.dat"),
            None,
            false,
        );
        app.motion = false;
        app.workspace.muted = true;
        for title in ["Первый", "Второй"] {
            app.new_note();
            let note = app.book.notes.get_mut(&app.active).unwrap();
            note.title = title.into();
            note.content = "**текст** #тест".into();
            note.pinned = true;
            note.touch(true);
            app.dirty();
        }
        let before = app.rows.clone();
        app.move_pin(&before[1], &before[0]);
        assert_eq!(app.rows, [before[1].clone(), before[0].clone()]);
        assert_eq!(layout::Workspace::load(&path).pins, app.rows);
        app.query = "ПЕРВ".into();
        app.refresh();
        assert_eq!(app.rows.len(), 1);
        app.select(app.rows[0].clone());
        assert_eq!(app.book.notes[&app.active].title, "Первый");
        assert!(app.flush());
        assert!(app.export(&path, b"bad").is_err());
        assert_eq!(Book::load(&path)?.notes, app.book.notes);
        app.preview = true;
        for (theme, size) in [
            (Theme::Dark, vec2(780., 520.)),
            (Theme::Light, vec2(1366., 768.)),
        ] {
            ctx.set_theme(theme);
            for page in [
                None,
                Some(Page::Appearance),
                Some(Page::Files),
                Some(Page::Account),
            ] {
                app.settings = page.is_some();
                app.page = page.unwrap_or_default();
                let frame = ctx.run(
                    RawInput {
                        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
                        ..Default::default()
                    },
                    |ctx| app.view(ctx),
                );
                assert!(
                    !ctx.tessellate(frame.shapes, frame.pixels_per_point)
                        .is_empty()
                );
            }
        }
        Ok(())
    }
}
