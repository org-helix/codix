//! The editor widget. Only the rows inside the scroll viewport are laid out and drawn,
//! so a file of a million lines costs the same per frame as a file of fifty; egui caches
//! laid-out text between frames, so an idle editor does no layout at all.
//!
//! Text is drawn in visual rows: one per line, or several when long lines wrap
//! (`wrap.rs`). Up and Down move by visual rows and keep the cursor's horizontal place.
//! Suggestions (Suggestions extension) open under the cursor.

use super::buffer::{Document, Suggest};
use super::wrap::{MAX_DRAWN_CHARS, MAX_WRAPPED_CHARS};
use crate::extensions::CompletionSet;
use crate::extensions::suggest::{self, Kind};
use crate::i18n::tr;
use crate::motion;
use crate::settings::Settings;
use crate::theme::{self, pal};
use eframe::egui::{
    self, Align2, CornerRadius, CursorIcon, Event, EventFilter, FontId, Id, ImeEvent, Key, Pos2,
    Rect, Sense, Stroke, StrokeKind, Ui, epaint::text::cursor::CCursor, pos2, vec2,
};
use lucide_icons::Icon;
use std::ops::Range;

const GUTTER_PAD: f32 = 16.0;
const TEXT_GAP: f32 = 8.0;
/// Room kept for the vertical scroll bar when wrapping.
const SCROLLBAR: f32 = 14.0;
const SUGGEST_ROWS: usize = 8;
const SUGGEST_ROW_HEIGHT: f32 = 26.0;

/// Row height of the code for a font size.
pub fn line_height(font_size: f32) -> f32 {
    (font_size * 1.55).round()
}

/// What the editor needs besides the document.
pub struct Options<'a> {
    pub settings: &'a Settings,
    /// Completion data for the document's language (empty: no suggestions).
    pub completions: Vec<&'a CompletionSet>,
    /// Ctrl+Space was pressed: open the suggestions now.
    pub suggest_now: bool,
    /// Find bar matches to highlight, as sorted char ranges.
    pub matches: &'a [(usize, usize)],
}

pub fn show(doc: &mut Document, ui: &mut Ui, id: Id, opt: &Options) {
    let c = pal();
    let s = opt.settings;
    let wrap_too_big = s.word_wrap && doc.rope.len_chars() > MAX_WRAPPED_CHARS;
    let banner = doc.read_only.or(wrap_too_big.then(|| {
        tr(
            "Fichier trop gros pour le retour à la ligne : il est affiché sans.",
            "File too large to wrap: it is shown unwrapped.",
        )
    }));
    if let Some(reason) = banner {
        egui::Frame::new()
            .fill(c.faint)
            .inner_margin(egui::Margin::symmetric(16, 8))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(theme::icon(Icon::Info, 14.0, c.muted));
                    ui.label(theme::muted(reason));
                });
            });
    }
    if doc.hidden {
        return;
    }
    if !doc.indent_detected {
        doc.indent = super::buffer::Indent::Spaces(s.tab_size);
    }

    let font = theme::code_font();
    let lh = line_height(font.size);
    let char_w = ui.ctx().fonts_mut(|f| f.glyph_width(&font, '0'));
    let digits = doc.line_count().to_string().len().max(3);
    let gutter_w = if s.line_numbers {
        GUTTER_PAD * 2.0 + digits as f32 * char_w
    } else {
        GUTTER_PAD
    };
    let text_left = gutter_w + TEXT_GAP;
    let view = ui.available_size();
    let wrap_cols = (s.word_wrap && !wrap_too_big)
        .then(|| (((view.x - text_left - SCROLLBAR) / char_w).floor() as usize).max(8));
    doc.rows.update(&doc.rope, doc.version, wrap_cols);
    let total_rows = doc.rows.total(&doc.rope);
    let width = match wrap_cols {
        Some(_) => view.x,
        None => {
            let cols = doc.longest_line.min(MAX_DRAWN_CHARS) as f32 + 4.0;
            (text_left + cols * char_w).max(view.x)
        }
    };
    // Room to scroll the last line up to the middle of the view, as in VS Code.
    let content = vec2(width, total_rows as f32 * lh + (view.y / 2.0).max(0.0));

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
                    escape: doc.suggest.is_some(),
                },
            );
        });
    }

    let scroll = if wrap_cols.is_some() {
        egui::ScrollArea::vertical()
    } else {
        egui::ScrollArea::both()
    };
    scroll
        .id_salt(id)
        .auto_shrink(false)
        .show_viewport(ui, |ui, viewport| {
            let (_, rect) = ui.allocate_space(content);
            let resp = ui.interact(rect, id, Sense::click_and_drag());
            let origin = rect.min;
            let visible = Rect::from_min_size(origin + viewport.min.to_vec2(), viewport.size());
            let row = viewport.min.y.max(0.0) / lh;
            let (line, segment) = doc.rows.line_of(row as usize);
            doc.top_line = line as f32 + if segment == 0 { row.fract() } else { 0.0 };
            let text_x = origin.x + text_left;
            let geo = Geometry {
                font: font.clone(),
                lh,
            };

            // ── Pointer ────────────────────────────────────────────────────
            let pos_at = |ui: &Ui, doc: &Document, p: Pos2| -> usize {
                let row = ((p.y - origin.y) / lh).floor().max(0.0) as usize;
                // Text hidden under the gutter counts as the first visible column.
                let x = p.x.max(visible.left() + text_left) - text_x;
                geo.pos_at(ui, doc, row, x)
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
                doc.suggest = None;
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
            let mut typed_word_char = false;
            if focused {
                let page = (viewport.height() / lh).floor().max(1.0) as isize;
                let events = ui.input(|i| i.events.clone());
                for event in &events {
                    // An earlier event of this frame may have changed the lines.
                    doc.rows.update(&doc.rope, doc.version, wrap_cols);
                    if suggest_key(doc, event) {
                        continue;
                    }
                    if let Some(rows) = vertical_move(event, page) {
                        let extend =
                            matches!(event, Event::Key { modifiers, .. } if modifiers.shift);
                        geo.move_rows(ui, doc, id, rows, extend);
                        doc.suggest = None;
                        continue;
                    }
                    if let Event::Text(t) = event
                        && t.chars().all(suggest::is_word_char)
                    {
                        typed_word_char = true;
                    }
                    handle_event(doc, ui.ctx(), event);
                }
            }
            update_suggestions(doc, opt, typed_word_char);
            doc.rows.update(&doc.rope, doc.version, wrap_cols);
            let total_rows = doc.rows.total(&doc.rope);

            // ── Paint ──────────────────────────────────────────────────────
            let painter = ui.painter_at(visible);
            let first = (viewport.min.y / lh).floor().max(0.0) as usize;
            let last = ((viewport.max.y / lh).ceil() as usize).min(total_rows);
            let (sel_start, sel_end) = (doc.sel.start(), doc.sel.end());

            // The cursor (and the current-line highlight) glide to explicit moves — clicks,
            // arrows, page keys — and, if chosen, while typing too.
            let ctx = ui.ctx().clone();
            let typed = ctx.data_mut(|d| {
                let seen = d.get_temp_mut_or_insert_with(id.with("version"), || doc.version);
                std::mem::replace(seen, doc.version) != doc.version
            });
            let snap = !s.smooth_caret || (typed && !s.caret_while_typing);
            let (caret_row, caret_dx) = geo.locate(ui, doc, doc.sel.head);
            let caret_x = motion::glide(
                &ctx,
                id.with("caret-x"),
                text_left + caret_dx,
                motion::CARET,
                snap,
            );
            let caret_y = motion::glide(
                &ctx,
                id.with("caret-y"),
                caret_row as f32 * lh,
                motion::CARET,
                snap,
            );
            if s.highlight_line && doc.sel.is_empty() {
                let y = origin.y + caret_y;
                painter.rect_filled(
                    Rect::from_min_max(pos2(visible.left(), y), pos2(visible.right(), y + lh)),
                    CornerRadius::ZERO,
                    c.faint,
                );
            }

            let mut numbers = Vec::new();
            let mut spans = Vec::new();
            let colour = s.syntax_colours && doc.syntax.has_language();
            let mut row = first;
            while row < last {
                let (line, seg_index) = doc.rows.line_of(row);
                let segs = doc.rows.segments_of(&doc.rope, line);
                let line_start = doc.rope.line_to_char(line);
                let line_len = doc.line_len(line);
                let coloured = colour && doc.syntax.spans(&doc.rope, line, &mut spans);
                let text = if coloured {
                    crate::syntax::line_text(&doc.rope, line).into_owned()
                } else {
                    String::new()
                };
                for (i, seg) in segs.iter().enumerate().skip(seg_index) {
                    if row >= last {
                        break;
                    }
                    let y = origin.y + row as f32 * lh;
                    if i == 0 {
                        numbers.push((line, y));
                    }
                    let galley = geo.galley(ui, doc, line, seg.clone());
                    let x_of = |col: usize| {
                        text_x + galley.pos_from_cursor(CCursor::new(col - seg.start)).min.x
                    };
                    let (a, b) = (line_start + seg.start, line_start + seg.end);
                    // Find matches on this row, under the selection.
                    let from = opt.matches.partition_point(|m| m.1 <= a);
                    for &(ms, me) in opt.matches[from..].iter().take_while(|m| m.0 < b) {
                        let x0 = x_of(ms.max(a) - line_start);
                        let x1 = x_of(me.min(b) - line_start);
                        if x1 > x0 {
                            let r = Rect::from_min_max(pos2(x0, y + 1.0), pos2(x1, y + lh - 1.0));
                            painter.rect_filled(r, CornerRadius::same(2), c.fill_hover);
                            painter.rect_stroke(
                                r,
                                CornerRadius::same(2),
                                egui::Stroke::new(1.0, c.accent),
                                egui::StrokeKind::Inside,
                            );
                        }
                    }
                    if sel_start <= b && sel_end > a {
                        let from = sel_start.max(a) - line_start;
                        let to = sel_end.min(b) - line_start;
                        let last_seg = i + 1 == segs.len();
                        let newline = sel_end > line_start + line_len
                            && last_seg
                            && line + 1 < doc.line_count();
                        let x1 = x_of(to) + if newline { char_w * 0.6 } else { 0.0 };
                        let x0 = x_of(from);
                        if x1 > x0 {
                            painter.rect_filled(
                                Rect::from_min_max(pos2(x0, y), pos2(x1, y + lh)),
                                CornerRadius::same(2),
                                c.selected,
                            );
                        }
                    }
                    let text_y = y + (lh - galley.size().y) / 2.0;
                    let painted = if coloured {
                        geo.coloured_galley(ui, &text, &spans, seg.clone())
                    } else {
                        galley
                    };
                    painter.galley(pos2(text_x, text_y), painted, c.body);
                    row += 1;
                }
            }
            let caret = Rect::from_min_size(
                pos2(origin.x + caret_x - 1.0, origin.y + caret_y + 2.0),
                vec2(2.0, lh - 4.0),
            );
            if focused && caret.intersects(visible) {
                painter.rect_filled(caret, CornerRadius::ZERO, c.ring);
                ctx.output_mut(|o| {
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
            if s.line_numbers {
                let (cur_line, _) = doc.line_col(doc.sel.head);
                for (line, y) in numbers {
                    painter.text(
                        pos2(gutter.right() - GUTTER_PAD, y + lh / 2.0),
                        Align2::RIGHT_CENTER,
                        (line + 1).to_string(),
                        font.clone(),
                        if line == cur_line { c.text } else { c.muted },
                    );
                }
            }

            // Keep the cursor in view after keyboard moves and edits (smoothly).
            if std::mem::take(&mut doc.reveal_cursor) {
                let target = Rect::from_min_size(
                    pos2(origin.x + caret_dx, origin.y + caret_row as f32 * lh),
                    vec2(text_left + char_w * 4.0, lh),
                );
                ui.scroll_to_rect(target.expand2(vec2(0.0, lh)), None);
            }

            if focused && doc.suggest.is_some() {
                suggestions_popup(ui, doc, id, caret, visible);
            }
        });
}

/// Row ↔ position conversions, through the laid-out segments.
struct Geometry {
    font: FontId,
    lh: f32,
}

impl Geometry {
    fn galley(
        &self,
        ui: &Ui,
        doc: &Document,
        line: usize,
        seg: Range<usize>,
    ) -> std::sync::Arc<egui::Galley> {
        let text: String = doc
            .rope
            .line(line)
            .chars()
            .skip(seg.start)
            .take(seg.end - seg.start)
            .collect();
        ui.painter()
            .layout_no_wrap(text, self.font.clone(), egui::Color32::PLACEHOLDER)
    }

    /// The same segment as [`Self::galley`] (same glyphs, same places), coloured by
    /// syntax `spans` of the whole line `text`.
    fn coloured_galley(
        &self,
        ui: &Ui,
        text: &str,
        spans: &[crate::syntax::Span],
        seg: Range<usize>,
    ) -> std::sync::Arc<egui::Galley> {
        let mut bytes = text.char_indices().map(|(b, _)| b).chain([text.len()]);
        let a = bytes.nth(seg.start).unwrap_or(text.len());
        let b = if seg.end > seg.start {
            bytes.nth(seg.end - seg.start - 1).unwrap_or(text.len())
        } else {
            a
        };
        let c = pal();
        let mut job = egui::text::LayoutJob::default();
        let mut start = 0;
        for &(end, kind) in spans {
            let (x, y) = (start.max(a), end.min(b));
            if x < y {
                job.append(
                    &text[x..y],
                    0.0,
                    egui::TextFormat::simple(self.font.clone(), c.syntax.colour(kind, c.body)),
                );
            }
            start = end;
            if start >= b {
                break;
            }
        }
        ui.painter().layout_job(job)
    }

    /// Visual row and x (from the text's left edge) of a position.
    fn locate(&self, ui: &Ui, doc: &Document, pos: usize) -> (usize, f32) {
        let (line, col) = doc.line_col(pos);
        let segs = doc.rows.segments_of(&doc.rope, line);
        // A position on a wrap point belongs to the next row.
        let i = segs.iter().rposition(|s| s.start <= col).unwrap_or(0);
        let seg = segs[i].clone();
        let col = col.min(seg.end);
        let x = self
            .galley(ui, doc, line, seg.clone())
            .pos_from_cursor(CCursor::new(col - seg.start))
            .min
            .x;
        (doc.rows.row_of(line) + i, x)
    }

    /// Position at a visual row and x.
    fn pos_at(&self, ui: &Ui, doc: &Document, row: usize, x: f32) -> usize {
        if row >= doc.rows.total(&doc.rope) {
            return doc.rope.len_chars();
        }
        let (line, i) = doc.rows.line_of(row);
        let segs = doc.rows.segments_of(&doc.rope, line);
        let i = i.min(segs.len() - 1);
        let seg = segs[i].clone();
        let galley = self.galley(ui, doc, line, seg.clone());
        let idx = galley
            .cursor_from_pos(vec2(x.max(0.0), self.lh / 2.0))
            .index
            .0;
        let mut col = seg.start + idx.min(seg.end - seg.start);
        // On a wrapped row, the end of the row is just before the next row's first char.
        if col == seg.end && i + 1 < segs.len() && col > seg.start {
            col -= 1;
        }
        doc.pos(line, col)
    }

    /// Up/Down/Page moves by visual rows, keeping the x where the moves started.
    fn move_rows(&self, ui: &Ui, doc: &mut Document, id: Id, rows: isize, extend: bool) {
        let (row, x_now) = self.locate(ui, doc, doc.sel.head);
        let key = id.with("preferred-x");
        let x = ui
            .ctx()
            .data_mut(|d| match d.get_temp::<(usize, f32)>(key) {
                Some((head, x)) if head == doc.sel.head => x,
                _ => x_now,
            });
        let total = doc.rows.total(&doc.rope) as isize;
        let target = row as isize + rows;
        let pos = if target < 0 {
            0
        } else if target >= total {
            doc.rope.len_chars()
        } else {
            self.pos_at(ui, doc, target as usize, x)
        };
        doc.move_to(pos, extend);
        ui.ctx().data_mut(|d| d.insert_temp(key, (doc.sel.head, x)));
    }
}

/// Rows to move for Up, Down, Page Up and Page Down (without Ctrl or Alt).
fn vertical_move(event: &Event, page: isize) -> Option<isize> {
    let Event::Key {
        key,
        pressed: true,
        modifiers,
        ..
    } = event
    else {
        return None;
    };
    if modifiers.command || modifiers.alt {
        return None;
    }
    match key {
        Key::ArrowUp => Some(-1),
        Key::ArrowDown => Some(1),
        Key::PageUp => Some(-page),
        Key::PageDown => Some(page),
        _ => None,
    }
}

fn handle_event(doc: &mut Document, ctx: &egui::Context, event: &Event) {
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

// ── Suggestions ────────────────────────────────────────────────────────────

/// Keys the open suggestion list takes: arrows choose, Enter and Tab accept, Escape
/// closes. Returns whether the event was used.
fn suggest_key(doc: &mut Document, event: &Event) -> bool {
    let Some(sug) = &mut doc.suggest else {
        return false;
    };
    let Event::Key {
        key,
        pressed: true,
        modifiers,
        ..
    } = event
    else {
        return false;
    };
    if modifiers.command || modifiers.alt || modifiers.shift {
        return false;
    }
    let n = sug.items.len();
    match key {
        Key::ArrowDown => sug.selected = (sug.selected + 1) % n,
        Key::ArrowUp => sug.selected = (sug.selected + n - 1) % n,
        Key::PageDown => sug.selected = (sug.selected + SUGGEST_ROWS).min(n - 1),
        Key::PageUp => sug.selected = sug.selected.saturating_sub(SUGGEST_ROWS),
        Key::Enter | Key::Tab => {
            let item = sug.items[sug.selected].clone();
            let start = sug.start;
            doc.suggest = None;
            doc.complete(start, &item.insert);
        }
        Key::Escape => doc.suggest = None,
        _ => return false,
    }
    true
}

/// Open, refresh or close the list after this frame's input.
fn update_suggestions(doc: &mut Document, opt: &Options, typed_word_char: bool) {
    if opt.completions.is_empty() && doc.suggest.is_none() && !opt.suggest_now {
        return;
    }
    let head = doc.sel.head;
    let start = doc.word_start(head);
    let explicit = opt.suggest_now || doc.suggest.as_ref().is_some_and(|s| s.explicit);
    let open = doc.suggest.is_some();
    // Closed by moving away from the word (or by a selection).
    if open && (!doc.sel.is_empty() || doc.suggest.as_ref().is_some_and(|s| s.start != start)) {
        doc.suggest = None;
        return;
    }
    let typed: String = doc.rope.slice(start..head).chars().collect();
    let wanted = opt.suggest_now
        || (open && (explicit || !typed.is_empty()))
        || (typed_word_char && opt.settings.suggest_while_typing && typed.chars().count() >= 2);
    if !wanted || opt.completions.is_empty() {
        doc.suggest = None;
        return;
    }
    // Refresh only when something changed (typing, or the list was just asked for).
    let refresh = !open || opt.suggest_now || doc.words.0 != doc.version;
    if !refresh {
        return;
    }
    let previous = doc
        .suggest
        .as_ref()
        .and_then(|s| s.items.get(s.selected).map(|i| i.label.clone()));
    let words = doc.words().to_vec();
    let items = suggest::candidates(&opt.completions, &words, &typed, 60);
    if items.is_empty() {
        doc.suggest = None;
        return;
    }
    let selected = previous
        .and_then(|p| items.iter().position(|i| i.label == p))
        .unwrap_or(0);
    doc.suggest = Some(Suggest {
        start,
        items,
        selected,
        explicit,
    });
}

fn kind_icon(kind: Kind) -> (Icon, egui::Color32) {
    let t = &pal().tints;
    match kind {
        Kind::Snippet => (Icon::SquareCode, t.lang),
        Kind::Keyword => (Icon::Braces, t.script),
        Kind::Builtin => (Icon::Box, t.config),
        Kind::Word => (Icon::Type, pal().muted),
    }
}

/// The list under the cursor (above it near the bottom of the view). Fades and rises in.
fn suggestions_popup(ui: &Ui, doc: &mut Document, id: Id, caret: Rect, visible: Rect) {
    let c = pal();
    let Some(sug) = &mut doc.suggest else { return };
    let ctx = ui.ctx().clone();
    let shown = sug.items.len().min(SUGGEST_ROWS);
    let height = shown as f32 * SUGGEST_ROW_HEIGHT + 8.0;
    let width = 380.0_f32.min(visible.width());
    let below = caret.bottom() + 4.0 + height <= visible.bottom();
    let top = if below {
        caret.bottom() + 4.0
    } else {
        caret.top() - 4.0 - height
    };
    let left = caret
        .left()
        .min(visible.right() - width)
        .max(visible.left());
    let now = ctx.input(|i| i.time);
    let opened = ctx
        .data_mut(|d| *d.get_temp_mut_or_insert_with(id.with(("suggest-open", sug.start)), || now));
    let enter = motion::entering(&ctx, opened, 0.0, motion::FAST);
    let rect = Rect::from_min_size(pos2(left, top + (1.0 - enter) * 4.0), vec2(width, height));

    // Keep the selection inside the visible window of the list.
    let first_key = id.with("suggest-first");
    let mut first: usize = ctx.data_mut(|d| *d.get_temp_mut_or_insert_with(first_key, || 0));
    if sug.selected < first {
        first = sug.selected;
    } else if sug.selected >= first + shown {
        first = sug.selected + 1 - shown;
    }
    first = first.min(sug.items.len().saturating_sub(shown));
    ctx.data_mut(|d| d.insert_temp(first_key, first));

    let mut clicked = None;
    egui::Area::new(id.with("suggest"))
        .order(egui::Order::Foreground)
        .fixed_pos(rect.min)
        .show(&ctx, |ui| {
            ui.multiply_opacity(enter);
            let p = ui.painter();
            p.rect_filled(rect, CornerRadius::same(12), c.panel);
            p.rect_stroke(
                rect,
                CornerRadius::same(12),
                Stroke::new(1.0, c.hairline),
                StrokeKind::Inside,
            );
            for (n, item) in sug.items.iter().enumerate().skip(first).take(shown) {
                let row = Rect::from_min_size(
                    pos2(
                        rect.left() + 4.0,
                        rect.top() + 4.0 + (n - first) as f32 * SUGGEST_ROW_HEIGHT,
                    ),
                    vec2(width - 8.0, SUGGEST_ROW_HEIGHT),
                );
                let resp = ui.interact(row, id.with(("suggest-row", n)), Sense::click());
                if n == sug.selected {
                    p.rect_filled(row, CornerRadius::same(8), c.selected);
                } else if resp.hovered() {
                    p.rect_filled(row, CornerRadius::same(8), c.fill_hover);
                }
                let (glyph, color) = kind_icon(item.kind);
                p.text(
                    pos2(row.left() + 14.0, row.center().y),
                    Align2::CENTER_CENTER,
                    glyph.unicode(),
                    FontId::new(14.0, theme::icons()),
                    color,
                );
                p.text(
                    pos2(row.left() + 30.0, row.center().y),
                    Align2::LEFT_CENTER,
                    &item.label,
                    theme::code_font(),
                    c.text,
                );
                if !item.detail.is_empty() {
                    p.text(
                        pos2(row.right() - 10.0, row.center().y),
                        Align2::RIGHT_CENTER,
                        &item.detail,
                        FontId::new(12.0, egui::FontFamily::Proportional),
                        c.muted,
                    );
                }
                if resp.clicked() {
                    clicked = Some(n);
                }
            }
        });
    if let Some(n) = clicked {
        let item = sug.items[n].clone();
        let start = sug.start;
        doc.suggest = None;
        doc.complete(start, &item.insert);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Frames of the editor with `events` sent on the last one, keyboard focus on it.
    fn run(doc: &mut Document, settings: &Settings, events: Vec<Event>) {
        let ctx = egui::Context::default();
        let id = Id::unique("test-editor");
        ctx.memory_mut(|m| m.request_focus(id));
        let opt = Options {
            settings,
            completions: Vec::new(),
            suggest_now: false,
            matches: &[],
        };
        let screen = Rect::from_min_size(Pos2::ZERO, vec2(800.0, 600.0));
        for events in [Vec::new(), Vec::new(), events] {
            let input = egui::RawInput {
                screen_rect: Some(screen),
                events,
                ..Default::default()
            };
            let mut out = ctx.run_ui(input, |ui| show(doc, ui, id, &opt));
            out.textures_delta.clear();
        }
    }

    fn key(key: egui::Key) -> Event {
        Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }
    }

    #[test]
    fn removing_a_line_then_moving_in_the_same_frame_does_not_crash() {
        for word_wrap in [false, true] {
            let settings = Settings {
                word_wrap,
                ..Settings::default()
            };
            let mut doc = Document::from_bytes("1\n2\n3\n4\n5\n6\n7\n8\n9\n".as_bytes());
            let end = doc.rope.len_chars();
            doc.move_to(end, false);
            run(
                &mut doc,
                &settings,
                vec![key(egui::Key::Backspace), key(egui::Key::ArrowDown)],
            );
            assert_eq!(doc.rope.len_lines(), 9);
        }
    }
}
