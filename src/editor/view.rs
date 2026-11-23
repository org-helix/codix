//! The editor widget. Only the lines inside the scroll viewport are laid out and drawn,
//! so a file of a million lines costs the same per frame as a file of fifty.
//! egui caches the laid-out lines between frames, so an idle editor does no text layout.

use super::buffer::Document;
use crate::motion;
use crate::theme::{self, pal};
use eframe::egui::{
    self, Align2, CornerRadius, CursorIcon, Event, EventFilter, Id, ImeEvent, Key, Pos2, Rect,
    Sense, Ui, epaint::text::cursor::CCursor, pos2, vec2,
};

pub const LINE_HEIGHT: f32 = 20.0;
/// Longer lines are cut when drawn (the text itself is kept whole).
const MAX_DRAWN_CHARS: usize = 4000;
const GUTTER_PAD: f32 = 16.0;
const TEXT_GAP: f32 = 8.0;

pub fn show(doc: &mut Document, ui: &mut Ui, id: Id) {
    let c = pal();
    if let Some(reason) = doc.read_only {
        egui::Frame::new()
            .fill(c.faint)
            .inner_margin(egui::Margin::symmetric(16, 8))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(theme::icon(lucide_icons::Icon::Lock, 14.0, c.muted));
                    ui.label(theme::muted(reason));
                });
            });
    }
    if doc.hidden {
        return;
    }

    let font = theme::code_font();
    let char_w = ui.ctx().fonts_mut(|f| f.glyph_width(&font, '0'));
    let lines = doc.line_count();
    let digits = lines.to_string().len().max(3);
    let gutter_w = GUTTER_PAD * 2.0 + digits as f32 * char_w;
    let text_left = gutter_w + TEXT_GAP;
    let view = ui.available_size();
    let drawn_cols = doc.longest_line.min(MAX_DRAWN_CHARS) as f32 + 4.0;
    // Room to scroll the last line up to the middle of the view, as in VS Code.
    let content = vec2(
        (text_left + drawn_cols * char_w).max(view.x),
        lines as f32 * LINE_HEIGHT + (view.y / 2.0).max(0.0),
    );

    let focused = ui.memory(|m| m.has_focus(id));
    if focused {
        // Tab and the arrows edit the text instead of moving the keyboard focus.
        ui.memory_mut(|m| {
            m.set_focus_lock_filter(
                id,
                EventFilter {
                    tab: true,
                    horizontal_arrows: true,
                    vertical_arrows: true,
                    escape: false,
                },
            );
        });
    }

    egui::ScrollArea::both()
        .id_salt(id)
        .auto_shrink(false)
        .show_viewport(ui, |ui, viewport| {
            let (_, rect) = ui.allocate_space(content);
            let resp = ui.interact(rect, id, Sense::click_and_drag());
            let origin = rect.min;
            let visible = Rect::from_min_size(origin + viewport.min.to_vec2(), viewport.size());
            let text_x = origin.x + text_left;
            let layout = |ui: &Ui, doc: &Document, line: usize| {
                ui.painter()
                    .layout_no_wrap(line_text(doc, line), font.clone(), c.body)
            };

            // ── Pointer ────────────────────────────────────────────────────
            let pos_at = |ui: &Ui, doc: &Document, p: Pos2| -> usize {
                let line = ((p.y - origin.y) / LINE_HEIGHT).floor().max(0.0) as usize;
                if line >= doc.line_count() {
                    return doc.rope.len_chars();
                }
                // Text hidden under the gutter counts as the first visible column.
                let x = p.x.max(visible.left() + text_left) - text_x;
                let col = layout(ui, doc, line).cursor_from_pos(vec2(x, 0.0)).index.0;
                doc.pos(line, col)
            };
            if resp.hovered() {
                ui.ctx().set_cursor_icon(CursorIcon::Text);
            }
            let (pressed, shift, hover) = ui.input(|i| {
                (
                    i.pointer.primary_pressed(),
                    i.modifiers.shift,
                    i.pointer.interact_pos(),
                )
            });
            if pressed
                && resp.contains_pointer()
                && let Some(p) = hover
            {
                let pos = pos_at(ui, doc, p);
                doc.move_to(pos, shift);
                doc.reveal_cursor = false;
                resp.request_focus();
            } else if resp.dragged_by(egui::PointerButton::Primary)
                && let Some(p) = resp.interact_pointer_pos()
            {
                let pos = pos_at(ui, doc, p);
                if pos != doc.sel.head {
                    doc.move_to(pos, true);
                }
            }
            if resp.triple_clicked() {
                let (line, _) = doc.line_col(doc.sel.head);
                doc.select_line(line);
            } else if resp.double_clicked() {
                doc.select_word_at(doc.sel.head);
            }

            // ── Keyboard ───────────────────────────────────────────────────
            if focused {
                let page = (viewport.height() / LINE_HEIGHT).floor().max(1.0) as isize;
                let events = ui.input(|i| i.events.clone());
                for event in &events {
                    handle_event(doc, ui.ctx(), event, page);
                }
            }

            // ── Paint ──────────────────────────────────────────────────────
            let painter = ui.painter_at(visible);
            let lines = doc.line_count();
            let first = (viewport.min.y / LINE_HEIGHT).floor().max(0.0) as usize;
            let last = ((viewport.max.y / LINE_HEIGHT).ceil() as usize).min(lines);
            let (cur_line, cur_col) = doc.line_col(doc.sel.head);
            let (sel_start, sel_end) = (doc.sel.start(), doc.sel.end());

            // The cursor (and the current-line highlight) glide to explicit moves — clicks,
            // arrows, page keys — and snap while typing, like VS Code's "explicit" mode.
            let ctx = ui.ctx().clone();
            let typed = ctx.data_mut(|d| {
                let seen = d.get_temp_mut_or_insert_with(id.with("version"), || doc.version);
                std::mem::replace(seen, doc.version) != doc.version
            });
            let target_x = text_left
                + layout(ui, doc, cur_line)
                    .pos_from_cursor(CCursor::new(cur_col))
                    .min
                    .x;
            let target_y = cur_line as f32 * LINE_HEIGHT;
            let caret_x = motion::glide(&ctx, id.with("caret-x"), target_x, motion::CARET, typed);
            let caret_y = motion::glide(&ctx, id.with("caret-y"), target_y, motion::CARET, typed);
            if doc.sel.is_empty() {
                let y = origin.y + caret_y;
                painter.rect_filled(
                    Rect::from_min_max(
                        pos2(visible.left(), y),
                        pos2(visible.right(), y + LINE_HEIGHT),
                    ),
                    CornerRadius::ZERO,
                    c.faint,
                );
            }

            for line in first..last {
                let y = origin.y + line as f32 * LINE_HEIGHT;
                let galley = layout(ui, doc, line);
                let x_of = |col: usize| text_x + galley.pos_from_cursor(CCursor::new(col)).min.x;
                let start = doc.rope.line_to_char(line);
                let len = doc.line_len(line);
                if sel_start <= start + len && sel_end > start {
                    let a = sel_start.max(start) - start;
                    let b = sel_end.min(start + len) - start;
                    let newline = sel_end > start + len && line + 1 < lines;
                    let x1 = x_of(b) + if newline { char_w * 0.6 } else { 0.0 };
                    let x0 = x_of(a);
                    if x1 > x0 {
                        painter.rect_filled(
                            Rect::from_min_max(pos2(x0, y), pos2(x1, y + LINE_HEIGHT)),
                            CornerRadius::same(2),
                            c.selected,
                        );
                    }
                }
                let text_y = y + (LINE_HEIGHT - galley.size().y) / 2.0;
                painter.galley(pos2(text_x, text_y), galley, c.body);
            }
            let caret = Rect::from_min_size(
                pos2(origin.x + caret_x - 1.0, origin.y + caret_y + 2.0),
                vec2(2.0, LINE_HEIGHT - 4.0),
            );
            if focused && caret.intersects(visible) {
                painter.rect_filled(caret, CornerRadius::ZERO, c.ring);
                ui.ctx().output_mut(|o| {
                    o.ime = Some(egui::output::IMEOutput {
                        purpose: egui::IMEPurpose::Normal,
                        rect: visible,
                        cursor_rect: caret,
                        should_interrupt_composition: false,
                    });
                });
            }

            // Gutter, pinned to the left edge of the view.
            let gutter = Rect::from_min_size(visible.min, vec2(gutter_w, visible.height()));
            painter.rect_filled(gutter, CornerRadius::ZERO, c.canvas);
            for line in first..last {
                let y = origin.y + line as f32 * LINE_HEIGHT + LINE_HEIGHT / 2.0;
                painter.text(
                    pos2(gutter.right() - GUTTER_PAD, y),
                    Align2::RIGHT_CENTER,
                    (line + 1).to_string(),
                    font.clone(),
                    if line == cur_line { c.text } else { c.muted },
                );
            }

            // Keep the cursor in view after keyboard moves and edits.
            if std::mem::take(&mut doc.reveal_cursor) {
                let (line, col) = doc.line_col(doc.sel.head);
                let x = layout(ui, doc, line)
                    .pos_from_cursor(CCursor::new(col))
                    .min
                    .x;
                let target = Rect::from_min_size(
                    pos2(origin.x + x, origin.y + line as f32 * LINE_HEIGHT),
                    vec2(text_left + char_w * 4.0, LINE_HEIGHT),
                );
                ui.scroll_to_rect(target.expand2(vec2(0.0, LINE_HEIGHT)), None);
            }
        });
}

/// The drawn text of a line: without its line break, cut at [`MAX_DRAWN_CHARS`].
fn line_text(doc: &Document, line: usize) -> String {
    let len = doc.line_len(line).min(MAX_DRAWN_CHARS);
    doc.rope.line(line).chars().take(len).collect()
}

fn handle_event(doc: &mut Document, ctx: &egui::Context, event: &Event, page: isize) {
    match event {
        Event::Text(text) => doc.insert(text),
        Event::Ime(ImeEvent::Commit(text)) if !text.is_empty() => doc.insert(text),
        Event::Paste(text) => doc.insert(text),
        Event::Copy => {
            if !doc.sel.is_empty() {
                ctx.copy_text(doc.selected_text());
            }
        }
        Event::Cut => {
            if !doc.sel.is_empty() && doc.read_only.is_none() {
                ctx.copy_text(doc.selected_text());
                doc.delete_selection();
            }
        }
        Event::Key {
            key,
            pressed: true,
            modifiers: m,
            ..
        } => {
            // Word moves: Ctrl on Windows and Linux, Option on macOS.
            let word = if cfg!(target_os = "macos") {
                m.alt
            } else {
                m.ctrl
            };
            let extend = m.shift;
            match key {
                Key::ArrowLeft => doc.left(word, extend),
                Key::ArrowRight => doc.right(word, extend),
                Key::ArrowUp => doc.vertical(-1, extend),
                Key::ArrowDown => doc.vertical(1, extend),
                Key::PageUp => doc.vertical(-page, extend),
                Key::PageDown => doc.vertical(page, extend),
                Key::Home if m.command => doc.move_to(0, extend),
                Key::Home => doc.home(extend),
                Key::End if m.command => doc.move_to(doc.rope.len_chars(), extend),
                Key::End => doc.end(extend),
                Key::Backspace => doc.backspace(word),
                Key::Delete => doc.delete(word),
                Key::Enter => doc.newline(),
                Key::Tab if m.shift => doc.outdent(),
                Key::Tab => doc.tab(),
                Key::A if m.command => doc.select_all(),
                Key::Z if m.command && m.shift => doc.redo(),
                Key::Z if m.command => doc.undo(),
                Key::Y if m.command => doc.redo(),
                Key::Escape => doc.move_to(doc.sel.head, false),
                _ => {}
            }
        }
        _ => {}
    }
}
