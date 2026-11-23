//! Form controls in the Helix look (Dusk structure: no borders, translucent fills,
//! visible focus ring), used by the Settings and Extensions pages.
//!
//! The switch follows Dusk's extrapolated switch (36 × 20, full radius, white knob
//! sliding in 150 ms), in Helix Red when on.

use crate::motion;
use crate::theme::{self, pal};
use eframe::egui::{
    self, Align2, CornerRadius, FontId, Id, Rect, Response, Role, Sense, Stroke, StrokeKind, Ui,
    WidgetInfo, pos2, vec2,
};
use lucide_icons::Icon;

fn focus_ring(ui: &Ui, resp: &Response, rect: Rect, radius: u8) {
    if resp.has_focus() {
        ui.painter().rect_stroke(
            rect.expand(2.0),
            CornerRadius::same(radius.saturating_add(2)),
            Stroke::new(2.0, pal().ring),
            StrokeKind::Outside,
        );
    }
}

/// On/off switch. Returns whether it was flipped.
pub fn switch(ui: &mut Ui, on: &mut bool, label: &str) -> bool {
    let c = pal();
    let (rect, resp) = ui.allocate_exact_size(vec2(36.0, 20.0), Sense::click());
    resp.widget_info(|| WidgetInfo::selected(Role::CheckBox, true, *on, label));
    let flipped = resp.clicked();
    if flipped {
        *on = !*on;
    }
    let t = motion::fade(ui.ctx(), resp.id.with("switch"), *on, motion::FAST);
    let off_fill = if resp.hovered() {
        c.fill_active
    } else {
        c.fill_hover
    };
    let fill = off_fill.lerp_to_gamma(c.accent, t);
    ui.painter()
        .rect_filled(rect, CornerRadius::same(255), fill);
    let x = egui::lerp(rect.left() + 10.0..=rect.right() - 10.0, t);
    let knob = if c.dark { c.text } else { c.panel };
    ui.painter().circle_filled(
        pos2(x, rect.center().y),
        8.0,
        knob.lerp_to_gamma(c.on_accent, t),
    );
    focus_ring(ui, &resp, rect, 10);
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    flipped
}

/// A row of mutually exclusive choices. Returns the chosen index if it changed.
pub fn segmented(ui: &mut Ui, id: Id, options: &[&str], selected: usize) -> Option<usize> {
    let c = pal();
    let font = FontId::new(13.0, theme::medium());
    let widths: Vec<f32> = options
        .iter()
        .map(|o| {
            ui.painter()
                .layout_no_wrap(o.to_string(), font.clone(), c.text)
                .size()
                .x
                + 24.0
        })
        .collect();
    let total: f32 = widths.iter().sum::<f32>() + 8.0;
    let (rect, _) = ui.allocate_exact_size(vec2(total, 32.0), Sense::hover());
    ui.painter()
        .rect_filled(rect, CornerRadius::same(8), c.fill);
    // The selected pill glides between choices.
    let lefts: Vec<f32> = widths
        .iter()
        .scan(rect.left() + 4.0, |x, w| {
            let l = *x;
            *x += w;
            Some(l)
        })
        .collect();
    let target = lefts[selected.min(options.len() - 1)];
    let x = motion::glide(ui.ctx(), id.with("pill-x"), target, motion::FAST, false);
    let w = motion::glide(
        ui.ctx(),
        id.with("pill-w"),
        widths[selected.min(options.len() - 1)],
        motion::FAST,
        false,
    );
    ui.painter().rect_filled(
        Rect::from_min_size(pos2(x, rect.top() + 4.0), vec2(w, 24.0)),
        CornerRadius::same(6),
        c.selected,
    );
    let mut changed = None;
    for (i, option) in options.iter().enumerate() {
        let r = Rect::from_min_size(pos2(lefts[i], rect.top() + 4.0), vec2(widths[i], 24.0));
        let resp = ui.interact(r, id.with(i), Sense::click());
        resp.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, i == selected, *option));
        let color = if i == selected || resp.hovered() {
            c.text
        } else {
            c.muted
        };
        ui.painter().text(
            r.center(),
            Align2::CENTER_CENTER,
            *option,
            font.clone(),
            color,
        );
        focus_ring(ui, &resp, r, 6);
        if resp.clicked() && i != selected {
            changed = Some(i);
        }
    }
    changed
}

/// − value + for a number. Returns the new value if it changed.
pub fn stepper(
    ui: &mut Ui,
    id: Id,
    value: f32,
    step: f32,
    range: std::ops::RangeInclusive<f32>,
    unit: &str,
) -> Option<f32> {
    let c = pal();
    let (rect, _) = ui.allocate_exact_size(vec2(132.0, 32.0), Sense::hover());
    ui.painter()
        .rect_filled(rect, CornerRadius::same(8), c.fill);
    let mut out = None;
    for (glyph, delta, r) in [
        (
            Icon::Minus,
            -step,
            Rect::from_min_size(rect.min, vec2(32.0, 32.0)),
        ),
        (
            Icon::Plus,
            step,
            Rect::from_min_size(pos2(rect.right() - 32.0, rect.top()), vec2(32.0, 32.0)),
        ),
    ] {
        let resp = ui.interact(r, id.with(glyph.unicode()), Sense::click());
        let enabled = range.contains(&(value + delta));
        if resp.hovered() && enabled {
            ui.painter()
                .rect_filled(r.shrink(2.0), CornerRadius::same(6), c.fill_hover);
        }
        ui.painter().text(
            r.center(),
            Align2::CENTER_CENTER,
            glyph.unicode(),
            FontId::new(14.0, theme::icons()),
            if enabled {
                c.text
            } else {
                c.muted.gamma_multiply(0.35)
            },
        );
        focus_ring(ui, &resp, r, 8);
        if resp.clicked() && enabled {
            out = Some(((value + delta) * 100.0).round() / 100.0);
        }
    }
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        format!("{}{unit}", trim_number(value)),
        FontId::new(14.0, theme::medium()),
        c.text,
    );
    out
}

fn trim_number(v: f32) -> String {
    if (v - v.round()).abs() < 0.001 {
        format!("{}", v.round() as i64)
    } else {
        format!("{v:.2}").trim_end_matches('0').to_owned()
    }
}

/// Dusk search field: translucent fill, magnifier, no border, ring on focus.
pub fn search(ui: &mut Ui, text: &mut String, hint: &str, width: f32) -> Response {
    let c = pal();
    let (rect, _) = ui.allocate_exact_size(vec2(width, 40.0), Sense::hover());
    ui.painter()
        .rect_filled(rect, CornerRadius::same(8), c.fill);
    ui.painter().text(
        pos2(rect.left() + 18.0, rect.center().y),
        Align2::CENTER_CENTER,
        Icon::Search.unicode(),
        FontId::new(14.0, theme::icons()),
        c.muted,
    );
    let resp = ui.put(
        Rect::from_min_max(
            pos2(rect.left() + 36.0, rect.top() + 8.0),
            pos2(rect.right() - 12.0, rect.bottom() - 8.0),
        ),
        egui::TextEdit::singleline(text)
            .frame(egui::Frame::NONE)
            .hint_text(hint)
            .font(FontId::new(14.0, egui::FontFamily::Proportional))
            .text_color(c.text),
    );
    if resp.has_focus() {
        ui.painter().rect_stroke(
            rect,
            CornerRadius::same(8),
            Stroke::new(2.0, c.ring),
            StrokeKind::Outside,
        );
    }
    resp
}

/// A small rounded label (« Intégrée », « fr »…).
pub fn chip(ui: &mut Ui, text: &str) {
    let c = pal();
    let font = FontId::new(12.0, theme::medium());
    let galley = ui.painter().layout_no_wrap(text.to_owned(), font, c.muted);
    let (rect, _) = ui.allocate_exact_size(galley.size() + vec2(16.0, 8.0), Sense::hover());
    ui.painter()
        .rect_filled(rect, CornerRadius::same(255), c.fill);
    ui.painter()
        .galley(rect.min + vec2(8.0, 4.0), galley, c.muted);
}
