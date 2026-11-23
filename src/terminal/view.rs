//! Drawing the terminal grid and sending it the keyboard, the mouse wheel and selections.
//!
//! Cells are drawn in runs: consecutive ASCII cells with the same colour become one text
//! shape, so a full screen is a few dozen shapes, not thousands.

use super::{GridSize, Session, index_color, keys};
use crate::theme::{self, pal};
use alacritty_terminal::grid::{Dimensions, Scroll};
use alacritty_terminal::index::{Column, Line, Point, Side};
use alacritty_terminal::selection::{Selection, SelectionType};
use alacritty_terminal::term::TermMode;
use alacritty_terminal::term::cell::Flags;
use alacritty_terminal::vte::ansi::{Color, CursorShape, NamedColor};
use eframe::egui::{
    self, Align2, Color32, CornerRadius, CursorIcon, Event, EventFilter, Id, Pos2, Rect, Sense,
    Stroke, StrokeKind, Ui, pos2, vec2,
};

/// Height of a terminal row for the current code size.
fn cell_height() -> f32 {
    (theme::code_size() * 1.4).round()
}
const PADDING: egui::Vec2 = egui::Vec2::new(12.0, 8.0);

pub fn show(session: &mut Session, ui: &mut Ui, id: Id) {
    let font = theme::code_font();
    let cell_w = ui.ctx().fonts_mut(|f| f.glyph_width(&font, '0'));
    let (_, rect) = ui.allocate_space(ui.available_size());
    let resp = ui.interact(rect, id, Sense::click_and_drag());
    let inner = rect.shrink2(PADDING);
    let size = GridSize {
        cols: ((inner.width() / cell_w).floor() as usize).max(2),
        lines: ((inner.height() / cell_height()).floor() as usize).max(1),
    };
    session.resize(size, (cell_w.round() as u16, cell_height() as u16));

    let focused = ui.memory(|m| m.has_focus(id));
    if focused {
        // Tab, arrows and Escape belong to the shell.
        ui.memory_mut(|m| {
            m.set_focus_lock_filter(
                id,
                EventFilter {
                    tab: true,
                    horizontal_arrows: true,
                    vertical_arrows: true,
                    escape: true,
                },
            );
        });
    }
    if resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::Text);
    }

    // Point under the pointer, in grid coordinates.
    let display_offset = session.term.lock().grid().display_offset();
    let point_at = |p: Pos2| -> (Point, Side) {
        let x = ((p.x - inner.left()) / cell_w).max(0.0);
        let col = (x.floor() as usize).min(size.cols - 1);
        let row =
            (((p.y - inner.top()) / cell_height()).floor().max(0.0) as usize).min(size.lines - 1);
        let side = if x.fract() < 0.5 {
            Side::Left
        } else {
            Side::Right
        };
        let line = Line(row as i32 - display_offset as i32);
        (Point::new(line, Column(col)), side)
    };

    // ── Mouse: focus, selection, wheel ─────────────────────────────────────
    let (pressed, hover) = ui.input(|i| (i.pointer.primary_pressed(), i.pointer.interact_pos()));
    if pressed
        && resp.contains_pointer()
        && let Some(p) = hover
    {
        resp.request_focus();
        let (point, side) = point_at(p);
        session.term.lock().selection = Some(Selection::new(SelectionType::Simple, point, side));
    } else if resp.dragged_by(egui::PointerButton::Primary)
        && let Some(p) = resp.interact_pointer_pos()
    {
        let (point, side) = point_at(p);
        if let Some(sel) = &mut session.term.lock().selection {
            sel.update(point, side);
        }
    } else if resp.clicked() {
        // A click without a drag clears the selection.
        session.term.lock().selection = None;
    }
    if resp.double_clicked()
        && let Some(p) = resp.interact_pointer_pos()
    {
        let (point, side) = point_at(p);
        session.term.lock().selection = Some(Selection::new(SelectionType::Semantic, point, side));
    }

    if resp.contains_pointer() {
        let dy = ui.input(|i| i.smooth_scroll_delta.y);
        if dy != 0.0 {
            session.scroll_rest += dy / cell_height();
            let lines = session.scroll_rest.trunc() as i32;
            session.scroll_rest -= lines as f32;
            if lines != 0 {
                let mut term = session.term.lock();
                if term.mode().contains(TermMode::ALT_SCREEN) {
                    // Full-screen programs (less, vim): the wheel becomes arrow keys.
                    let key = if lines > 0 { b"\x1bOA" } else { b"\x1bOB" };
                    drop(term);
                    for _ in 0..lines.unsigned_abs() {
                        session.write(key.to_vec());
                    }
                } else {
                    term.scroll_display(Scroll::Delta(lines));
                }
            }
        }
    }

    // ── Keyboard ───────────────────────────────────────────────────────────
    if focused {
        let events = ui.input(|i| i.events.clone());
        for event in events {
            handle_event(session, ui.ctx(), event);
        }
    }

    paint(session, ui, rect, inner, cell_w, focused);
}

fn handle_event(session: &mut Session, ctx: &egui::Context, event: Event) {
    let mode = *session.term.lock().mode();
    let typed = |s: &Session, bytes: Vec<u8>| {
        // Typing brings the view back to the prompt and clears the selection.
        let mut term = s.term.lock();
        term.scroll_display(Scroll::Bottom);
        term.selection = None;
        drop(term);
        s.write(bytes);
    };
    match event {
        Event::Text(text) => typed(session, text.into_bytes()),
        Event::Ime(egui::ImeEvent::Commit(text)) if !text.is_empty() => {
            typed(session, text.into_bytes());
        }
        Event::Paste(text) => {
            let text = text.replace("\r\n", "\r").replace('\n', "\r");
            let bytes = if mode.contains(TermMode::BRACKETED_PASTE) {
                format!("\x1b[200~{text}\x1b[201~").into_bytes()
            } else {
                text.into_bytes()
            };
            typed(session, bytes);
        }
        // Ctrl+C copies a selection; without one it interrupts, as in VS Code.
        Event::Copy => {
            let selected = session.term.lock().selection_to_string();
            match selected.filter(|s| !s.is_empty()) {
                Some(text) => {
                    ctx.copy_text(text);
                    session.term.lock().selection = None;
                }
                None => typed(session, vec![0x03]),
            }
        }
        Event::Cut => typed(session, vec![0x18]),
        Event::Key {
            key,
            pressed: true,
            modifiers,
            ..
        } => {
            // Ctrl+Shift+C copies, as in most terminals.
            if modifiers.ctrl && modifiers.shift && key == egui::Key::C {
                if let Some(text) = session.term.lock().selection_to_string() {
                    ctx.copy_text(text);
                }
                return;
            }
            if let Some(bytes) =
                keys::key_bytes(key, modifiers, mode.contains(TermMode::APP_CURSOR))
            {
                typed(session, bytes);
            }
        }
        _ => {}
    }
}

fn paint(session: &Session, ui: &Ui, rect: Rect, inner: Rect, cell_w: f32, focused: bool) {
    let c = pal();
    let painter = ui.painter_at(rect);
    let font = theme::code_font();
    let default_bg = c.panel;
    let term = session.term.lock();
    let content = term.renderable_content();
    let offset = content.display_offset as i32;
    let lines = term.screen_lines();
    let cell_rect = |row: usize, col: usize, width: usize| {
        Rect::from_min_size(
            pos2(
                inner.left() + col as f32 * cell_w,
                inner.top() + row as f32 * cell_height(),
            ),
            vec2(cell_w * width as f32, cell_height()),
        )
    };

    // Current run of same-coloured ASCII text on one row.
    struct Run {
        row: usize,
        col: usize,
        color: Color32,
        text: String,
    }
    let flush = |run: &mut Option<Run>| {
        if let Some(r) = run.take() {
            let at = cell_rect(r.row, r.col, 1).left_center();
            painter.text(at, Align2::LEFT_CENTER, r.text, font.clone(), r.color);
        }
    };
    let mut run: Option<Run> = None;

    for cell in content.display_iter {
        let row = cell.point.line.0 + offset;
        if row < 0 || row as usize >= lines {
            continue;
        }
        let row = row as usize;
        let col = cell.point.column.0;
        let flags = cell.flags;
        if flags.contains(Flags::WIDE_CHAR_SPACER) {
            continue;
        }
        let mut fg = resolve(cell.fg, flags, true);
        let mut bg = resolve(cell.bg, Flags::empty(), false);
        if flags.contains(Flags::INVERSE) {
            std::mem::swap(&mut fg, &mut bg);
        }
        if flags.contains(Flags::DIM) {
            fg = fg.lerp_to_gamma(bg, 0.35);
        }
        let selected = content.selection.is_some_and(|s| s.contains(cell.point));
        if selected {
            bg = c.selected;
            fg = c.text;
        }
        let width = if flags.contains(Flags::WIDE_CHAR) {
            2
        } else {
            1
        };
        if bg != default_bg {
            painter.rect_filled(cell_rect(row, col, width), CornerRadius::ZERO, bg);
        }
        let ch = cell.c;
        if ch == ' ' || ch == '\0' || flags.contains(Flags::HIDDEN) {
            flush(&mut run);
            continue;
        }
        if ch.is_ascii() && width == 1 {
            match &mut run {
                Some(r) if r.row == row && r.color == fg && r.col + r.text.len() == col => {
                    r.text.push(ch);
                }
                _ => {
                    flush(&mut run);
                    run = Some(Run {
                        row,
                        col,
                        color: fg,
                        text: ch.to_string(),
                    });
                }
            }
        } else {
            // Wide or non-ASCII: drawn alone, centred in its cells.
            flush(&mut run);
            painter.text(
                cell_rect(row, col, width).center(),
                Align2::CENTER_CENTER,
                ch,
                font.clone(),
                fg,
            );
        }
        if flags.intersects(Flags::ALL_UNDERLINES) {
            let r = cell_rect(row, col, width);
            painter.hline(r.x_range(), r.bottom() - 2.0, Stroke::new(1.0, fg));
        }
    }
    flush(&mut run);

    // Cursor: a Blush block when focused, an outline otherwise.
    let cursor = content.cursor;
    let row = cursor.point.line.0 + offset;
    if cursor.shape != CursorShape::Hidden && row >= 0 && (row as usize) < lines {
        let r = cell_rect(row as usize, cursor.point.column.0, 1);
        let color = c.ansi.cursor;
        match cursor.shape {
            CursorShape::Beam => {
                painter.rect_filled(
                    Rect::from_min_size(r.min, vec2(2.0, r.height())),
                    CornerRadius::ZERO,
                    color,
                );
            }
            CursorShape::Underline => {
                painter.rect_filled(
                    Rect::from_min_max(pos2(r.left(), r.bottom() - 2.0), r.max),
                    CornerRadius::ZERO,
                    color,
                );
            }
            _ if focused => {
                painter.rect_filled(r, CornerRadius::ZERO, color);
                let under = term.grid()[cursor.point].c;
                if under != ' ' && under != '\0' {
                    painter.text(
                        r.center(),
                        Align2::CENTER_CENTER,
                        under,
                        font.clone(),
                        c.panel,
                    );
                }
            }
            _ => {
                painter.rect_stroke(
                    r,
                    CornerRadius::ZERO,
                    Stroke::new(1.0, color),
                    StrokeKind::Inside,
                );
            }
        }
    }
}

/// Screen colour of a cell colour. Bold text in one of the 8 normal colours is brightened.
fn resolve(color: Color, flags: Flags, foreground: bool) -> Color32 {
    let p = pal();
    match color {
        Color::Spec(rgb) => Color32::from_rgb(rgb.r, rgb.g, rgb.b),
        Color::Indexed(i) => {
            let i = usize::from(i);
            if foreground && flags.contains(Flags::BOLD) && i < 8 {
                index_color(i + 8)
            } else {
                index_color(i)
            }
        }
        Color::Named(named) => {
            let i = named_index(named);
            if foreground && flags.contains(Flags::BOLD) && i < 8 {
                return index_color(i + 8);
            }
            match named {
                NamedColor::Background => p.panel,
                NamedColor::Foreground | NamedColor::BrightForeground => p.ansi.foreground,
                NamedColor::DimForeground => p.ansi.foreground.lerp_to_gamma(p.panel, 0.35),
                NamedColor::Cursor => p.ansi.cursor,
                _ if i < 16 => index_color(i),
                // Dim colours: the normal colour, faded toward the background.
                _ => index_color(i.saturating_sub(259) % 8).lerp_to_gamma(p.panel, 0.35),
            }
        }
    }
}

fn named_index(named: NamedColor) -> usize {
    named as usize
}
