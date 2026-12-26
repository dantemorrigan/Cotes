use super::icons as ic;
use eframe::egui;
use eframe::egui::*;

pub fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("Semibold".into()))
}
pub fn glyph(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("Fluent".into()))
}
pub fn install(ctx: &Context) {
    let mut fonts = FontDefinitions::default();
    for (key, data) in [
        (
            "Inter",
            include_bytes!("../../assets/Inter-400.ttf").as_slice(),
        ),
        (
            "Semibold",
            include_bytes!("../../assets/Inter-600.ttf").as_slice(),
        ),
        (
            "Fluent",
            include_bytes!("../../assets/Fluent.ttf").as_slice(),
        ),
    ] {
        fonts
            .font_data
            .insert(key.into(), FontData::from_static(data).into());
        if key == "Inter" {
            fonts
                .families
                .get_mut(&FontFamily::Proportional)
                .unwrap()
                .insert(0, key.into());
        } else {
            let mut list = fonts.families[&FontFamily::Proportional].clone();
            list.insert(0, key.into());
            fonts.families.insert(FontFamily::Name(key.into()), list);
        }
    }
    ctx.set_fonts(fonts);
    ctx.all_styles_mut(|s| {
        s.spacing.item_spacing = vec2(6., 6.);
        s.spacing.button_padding = vec2(10., 7.);
        s.spacing.scroll = style::ScrollStyle::thin();
        s.text_styles
            .insert(TextStyle::Body, FontId::proportional(15.));
        s.text_styles
            .insert(TextStyle::Button, FontId::proportional(14.));
        s.text_styles.insert(TextStyle::Heading, bold(24.));
        s.visuals.selection.bg_fill = if s.visuals.dark_mode {
            rgb(0x544779)
        } else {
            rgb(0xded4ff)
        };
        s.visuals.widgets.active.bg_stroke = Stroke::NONE;
        s.visuals.widgets.hovered.bg_stroke = Stroke::NONE;
    });
}
pub const fn rgb(v: u32) -> Color32 {
    Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
}
#[derive(Clone, Copy)]
pub struct Colors {
    pub rail: Color32,
    pub list: Color32,
    pub paper: Color32,
    pub ink: Color32,
    pub muted: Color32,
    pub faint: Color32,
    pub line: Color32,
    pub accent: Color32,
    pub tint: Color32,
    pub hover: Color32,
    pub on_accent: Color32,
}
impl Colors {
    pub fn new(dark: bool) -> Self {
        let c = |a, b| rgb(if dark { b } else { a });
        Self {
            rail: c(0xf2f1f8, 0x1c1b22),
            list: c(0xfafafd, 0x222128),
            paper: c(0xffffff, 0x28272f),
            ink: c(0x22212b, 0xf6f5fa),
            muted: c(0x656574, 0xc3c1cd),
            faint: c(0x777684, 0xaaa8b6),
            line: c(0xe5e4ed, 0x38373f),
            accent: c(0x6845c2, 0xbda6ff),
            tint: c(0xebe5fc, 0x403656),
            hover: c(0xecebf2, 0x34333c),
            on_accent: c(0xffffff, 0x251944),
        }
    }
}
pub fn ease(t: f32) -> f32 {
    1. - (1. - t).powi(3)
}
pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let f = |x: u8, y: u8| lerp(x as f32..=y as f32, t) as u8;
    Color32::from_rgb(f(a.r(), b.r()), f(a.g(), b.g()), f(a.b(), b.b()))
}
pub fn icon(ui: &Ui, at: Pos2, code: &str, size: f32, color: Color32) {
    ui.painter()
        .text(at, Align2::CENTER_CENTER, code, glyph(size), color);
}
pub fn caption(ui: &Ui, at: Pos2, text: &str, font: FontId, color: Color32, width: f32) {
    let mut job = egui::text::LayoutJob::simple_singleline(text.to_owned(), font, color);
    job.wrap.max_width = width.max(1.);
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    let galley = ui.fonts(|f| f.layout_job(job));
    ui.painter()
        .galley(at - vec2(0., galley.size().y / 2.), galley, color);
}
pub fn hover(ui: &Ui, r: &Response) -> f32 {
    ui.ctx().animate_bool_with_time_and_easing(
        r.id.with("hover"),
        r.hovered(),
        ui.style().animation_time,
        ease,
    )
}
pub fn tool(ui: &mut Ui, c: Colors, code: &str, label: &str, active: bool) -> bool {
    let (rect, r) = ui.allocate_exact_size(vec2(31., 32.), Sense::click());
    let r = r
        .on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text(label);
    let t = hover(ui, &r);
    if active || t > 0. {
        ui.painter().rect_filled(
            rect,
            5.,
            if active {
                c.tint
            } else {
                c.hover.gamma_multiply(t)
            },
        );
    }
    icon(
        ui,
        rect.center(),
        code,
        if r.is_pointer_button_down_on() {
            17.
        } else {
            20.
        },
        if active { c.accent } else { c.ink },
    );
    r.clicked()
}
pub fn primary(ui: &mut Ui, c: Colors, width: f32) -> bool {
    let (rect, r) = ui.allocate_exact_size(vec2(width, 38.), Sense::click());
    let r = r
        .on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text(tr!("Новая заметка   Ctrl+N", "New note   Ctrl+N"));
    let t = hover(ui, &r);
    let fill = mix(
        c.accent,
        c.paper,
        if r.is_pointer_button_down_on() {
            0.25
        } else {
            t * 0.1
        },
    );
    ui.painter().rect_filled(rect, 7., fill);
    let mid = rect.center();
    icon(ui, mid - vec2(58., 0.), ic::ADD, 20., c.on_accent);
    ui.painter().text(
        mid + vec2(12., 0.),
        Align2::CENTER_CENTER,
        tr!("Новая заметка", "New note"),
        bold(14.),
        c.on_accent,
    );
    r.clicked()
}

// Keep the contents at their full width while the viewport slides over them.
pub fn pane(
    ctx: &Context,
    key: &'static str,
    width: f32,
    visible: bool,
    fill: Color32,
    draw: impl FnOnce(&mut Ui),
) {
    let t = ctx.animate_bool_with_time_and_easing(
        Id::new(("slide", key)),
        visible,
        ctx.style().animation_time,
        |t| t * t * (3. - 2. * t),
    );
    if t <= 0. {
        return;
    }
    SidePanel::left(key)
        .exact_width(width * t)
        .resizable(false)
        .show_separator_line(false)
        .frame(Frame::NONE.fill(fill))
        .show(ctx, |ui| {
            let clip = ui.max_rect();
            let area = Rect::from_min_max(
                pos2(clip.right() - width + 12., clip.top()),
                clip.right_bottom() - vec2(12., 0.),
            );
            let mut panel = ui.new_child(UiBuilder::new().max_rect(area));
            panel.set_clip_rect(clip);
            panel.set_opacity(t);
            draw(&mut panel);
        });
}

pub fn google_icon(ui: &Ui, center: Pos2, texture: TextureId) {
    ui.painter().image(
        texture,
        Rect::from_center_size(center, Vec2::splat(20.)),
        Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
        Color32::WHITE,
    );
}
