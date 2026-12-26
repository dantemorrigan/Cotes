use super::*;

#[derive(Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub(super) struct Workspace {
    pub width: Option<f32>,
    pub muted: bool,
    pub sort: Sort,
    pub auto_pins: bool,
    pub pins: Vec<String>,
}

impl Workspace {
    pub fn load(notes: &std::path::Path) -> Self {
        fs::read(notes.with_file_name("layout.json"))
            .ok()
            .and_then(|data| serde_json::from_slice(&data).ok())
            .unwrap_or_default()
    }

    pub fn group_pins(&self, rows: &mut [String], book: &Book) {
        if !rows.iter().any(|id| book.notes[id].pinned) {
            return;
        }
        if self.auto_pins || self.pins.is_empty() {
            rows.sort_by_key(|k| !book.notes[k].pinned);
            return;
        }
        let ranks: BTreeMap<_, _> = self
            .pins
            .iter()
            .enumerate()
            .map(|(i, id)| (id, i))
            .collect();
        // Stable sort preserves the date or title order for unranked notes.
        rows.sort_by_cached_key(|id| {
            (
                !book.notes[id].pinned,
                if book.notes[id].pinned {
                    ranks.get(id).copied().unwrap_or(usize::MAX)
                } else {
                    usize::MAX
                },
            )
        });
    }
}

impl App {
    pub(super) fn save_layout(&mut self) {
        if let Err(e) = atomic(
            &self.path.with_file_name("layout.json"),
            &serde_json::to_vec(&self.workspace).unwrap(),
        ) {
            self.status = tf!(
                "Не удалось сохранить расположение: {}",
                "Could not save layout: {}",
                crate::lang::error(&e)
            );
        }
    }

    pub(super) fn move_pin(&mut self, from: &str, to: &str) {
        // Build the full order even when search or a tag hides some pins.
        let mut pins: Vec<_> = self
            .book
            .notes
            .values()
            .filter(|n| n.pinned)
            .map(|n| n.id.clone())
            .collect();
        self.sort_rows(&mut pins);
        let Some(a) = pins.iter().position(|k| k == from) else {
            return;
        };
        let Some(b) = pins.iter().position(|k| k == to) else {
            return;
        };
        if a == b {
            return;
        }
        let moved = pins.remove(a);
        pins.insert(b, moved);
        self.workspace.auto_pins = false;
        self.workspace.pins = pins;
        Sound::Reorder.play(self.workspace.muted);
        self.refresh();
        self.save_layout();
    }

    pub(super) fn divider(&mut self, ui: &mut Ui, c: Colors, origin: f32, max: f32) {
        let edge = ui.max_rect().left();
        let hit = Rect::from_x_y_ranges(edge - 5.0..=edge + 5.0, ui.max_rect().y_range());
        let clip = ui.clip_rect();
        ui.set_clip_rect(clip.union(hit));
        let r = ui
            .interact(hit, Id::new("list-divider"), Sense::click_and_drag())
            .on_hover_cursor(CursorIcon::ResizeHorizontal);
        ui.set_clip_rect(clip);
        if r.dragged() {
            ui.ctx().set_cursor_icon(CursorIcon::ResizeHorizontal);
        }
        if r.double_clicked() {
            self.workspace.width = None;
            self.save_layout();
        } else if r.dragged() || r.drag_stopped() {
            if let Some(pos) = r.interact_pointer_pos() {
                self.workspace.width = Some((pos.x - origin).round().clamp(236., max));
            }
            if r.drag_stopped() {
                self.save_layout();
            }
        }
        if r.hovered() || r.dragged() {
            ui.painter()
                .vline(edge + 1., hit.y_range(), Stroke::new(2., c.accent));
            ui.painter().rect_filled(
                Rect::from_center_size(hit.center(), vec2(3., 36.)),
                2.,
                c.accent,
            );
        }
        r.on_hover_text(tr!(
            "Изменить ширину · Двойной щелчок для сброса",
            "Drag to resize · Double-click to reset"
        ));
    }
}
