use eframe::egui;
use egui::{
    Response, TextEdit, Ui, Widget,
    text::{CCursor, CCursorRange},
};
use unicode_segmentation::UnicodeSegmentation;

/// egui 0.31 treats entire Cyrillic sentences as runs of non-word characters.
pub(super) struct WordEdit<'a>(pub TextEdit<'a>);

impl Widget for WordEdit<'_> {
    fn ui(self, ui: &mut Ui) -> Response {
        let output = self.0.show(ui);
        fix_selection(&output);
        output.response
    }
}

fn fix_selection(output: &egui::text_edit::TextEditOutput) {
    let r = &output.response;
    if !r.double_clicked() {
        return;
    }
    let Some(pointer) = r.interact_pointer_pos() else {
        return;
    };
    let galley = &output.galley;
    let pos = pointer - output.galley_pos;
    let cursor = galley.cursor_from_pos(pos);
    let mut range = CCursorRange::one(cursor.ccursor);
    if let Some(row) = galley.rows.get(cursor.rcursor.row) {
        // A caret is between characters. Use the actual glyph, including
        // its right half, so clicking a final letter never picks the space.
        if row.rect.contains(pos.to_pos2()) {
            let col = row
                .glyphs
                .partition_point(|g| g.logical_rect().right() <= pos.x);
            if col < row.glyphs.len() {
                let index = cursor.ccursor.index - cursor.rcursor.column + col;
                range = word_range(galley.text(), index);
            }
        }
    }
    if output.state.cursor.char_range() != Some(range) {
        let mut state = output.state.clone();
        state.cursor.set_char_range(Some(range));
        state.store(&r.ctx, r.id);
        r.ctx.request_discard("Unicode word selection");
    }
}

fn word_range(text: &str, index: usize) -> CCursorRange {
    let mut start = 0;
    for part in text.split_word_bounds() {
        let end = start + part.chars().count();
        if index < end {
            // Keep internal underscores in identifiers, exclude Markdown emphasis.
            let left = start + part.chars().take_while(|&c| c == '_').count();
            let right = end - part.chars().rev().take_while(|&c| c == '_').count();
            if (left..right).contains(&index) {
                return CCursorRange::two(CCursor::new(left), CCursor::new(right));
            }
            return CCursorRange::two(CCursor::new(index), CCursor::new(index + 1));
        }
        start = end;
    }
    CCursorRange::one(CCursor::new(start))
}

#[test]
fn cyrillic_word_between_markup_and_punctuation() {
    let text = "🍵 Вот **пример**, ещё";
    for i in 8..14 {
        let [a, b] = word_range(text, i).sorted();
        assert_eq!(
            text.chars()
                .skip(a.index)
                .take(b.index - a.index)
                .collect::<String>(),
            "пример"
        );
    }
}
