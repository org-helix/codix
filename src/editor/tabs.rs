//! The tab bar above the editor: file icon, name, and a Red dot while unsaved that
//! turns into a close button under the pointer. Middle-click also closes a tab.
//!
//! Motion: a new tab rises into place, the active fill and the hover fill fade, and the
//! unsaved dot crossfades with the close button (Dusk tempos, see `motion.rs`).

use super::Editor;
use crate::i18n::tr;
use crate::motion;
use crate::theme::{self, pal};
use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontId, Id, Rect, Sense, Ui, pos2,
    scroll_area::ScrollBarVisibility, vec2,
};
use lucide_icons::Icon;

pub const HEIGHT: f32 = 36.0;
const PAD: f32 = 12.0;
const ICON: f32 = 14.0;
const GAP: f32 = 8.0;
const CLOSE: f32 = 20.0;
/// A new tab rises from this far below its place.
const RISE: f32 = 6.0;

pub enum TabAction {
    Activate(usize),
    Close(usize),
}

pub fn show(editor: &Editor, ui: &mut Ui) -> Option<TabAction> {
    let c = pal();
    let ctx = ui.ctx().clone();
    let now = ctx.input(|i| i.time);
    let mut action = None;
    egui::ScrollArea::horizontal()
        .id_salt("codix-tabs")
        .scroll_bar_visibility(ScrollBarVisibility::AlwaysHidden)
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = vec2(2.0, 0.0);
                for (i, doc) in editor.docs.iter().enumerate() {
                    // Animation state follows the file, not its position in the bar.
                    let key = Id::unique(("codix-tab", &doc.path));
                    let active = i == editor.active;
                    let name_font = FontId::new(13.0, theme::medium());
                    let galley = ui.painter().layout_no_wrap(
                        doc.name.clone(),
                        name_font,
                        Color32::PLACEHOLDER,
                    );
                    let width = PAD + ICON + GAP + galley.size().x + GAP + CLOSE + PAD / 2.0;
                    let (rect, resp) = ui.allocate_exact_size(vec2(width, HEIGHT), Sense::click());
                    let close_rect = Rect::from_center_size(
                        pos2(rect.right() - PAD / 2.0 - CLOSE / 2.0, rect.center().y),
                        vec2(CLOSE, CLOSE),
                    );
                    let close = ui
                        .interact(close_rect, key.with("close"), Sense::click())
                        .on_hover_text(tr("Fermer (Ctrl+W)", "Close (Ctrl+W)"));
                    let hot = resp.hovered() || close.hovered();

                    // Entrance: first seen now, then rises and fades in.
                    // Keyed by the opening, so a file closed and reopened rises again.
                    let born = ctx.data_mut(|d| {
                        *d.get_temp_mut_or_insert_with(key.with(("born", doc.serial)), || now)
                    });
                    let enter = motion::entering(&ctx, born, 0.0, motion::PANEL);
                    let mut p = ui.painter().clone();
                    p.multiply_opacity(enter);
                    let rect = rect.translate(vec2(0.0, (1.0 - enter) * RISE));
                    let close_rect = close_rect.translate(vec2(0.0, (1.0 - enter) * RISE));

                    let on = motion::fade(&ctx, key.with("active"), active, motion::FAST);
                    let hover = motion::fade(&ctx, key.with("hover"), hot && !active, motion::FAST);
                    let radius = CornerRadius {
                        nw: 8,
                        ne: 8,
                        sw: 0,
                        se: 0,
                    };
                    if hover > 0.0 {
                        p.rect_filled(
                            rect,
                            radius,
                            c.fill_hover.gamma_multiply(hover * (1.0 - on)),
                        );
                    }
                    if on > 0.0 {
                        p.rect_filled(rect, radius, c.canvas.gamma_multiply(on));
                    }
                    if resp.has_focus() {
                        p.rect_stroke(
                            rect.shrink(1.0),
                            CornerRadius::same(8),
                            egui::Stroke::new(2.0, c.ring),
                            egui::StrokeKind::Inside,
                        );
                    }
                    p.text(
                        pos2(rect.left() + PAD + ICON / 2.0, rect.center().y),
                        Align2::CENTER_CENTER,
                        doc.icon.glyph(false).unicode(),
                        FontId::new(ICON, theme::icons()),
                        doc.icon.color(),
                    );
                    let name_color = c.muted.lerp_to_gamma(c.text, on.max(hover));
                    let name_pos = pos2(
                        rect.left() + PAD + ICON + GAP,
                        rect.center().y - galley.size().y / 2.0,
                    );
                    p.galley(name_pos, galley, name_color);

                    // Unsaved dot ⇄ close button.
                    let dirty = doc.is_dirty();
                    let dot = motion::fade(&ctx, key.with("dot"), dirty && !hot, motion::FAST);
                    let cross = motion::fade(
                        &ctx,
                        key.with("cross"),
                        (active || hot) && !(dirty && !hot),
                        motion::FAST,
                    );
                    let cross_hover =
                        motion::fade(&ctx, key.with("cross-hover"), close.hovered(), motion::FAST);
                    if dot > 0.0 {
                        p.circle_filled(
                            close_rect.center(),
                            4.0 * (0.6 + 0.4 * dot),
                            c.accent.gamma_multiply(dot),
                        );
                    }
                    if cross > 0.0 {
                        if cross_hover > 0.0 {
                            p.rect_filled(
                                close_rect,
                                CornerRadius::same(8),
                                c.fill_hover.gamma_multiply(cross_hover * cross),
                            );
                        }
                        p.text(
                            close_rect.center(),
                            Align2::CENTER_CENTER,
                            Icon::X.unicode(),
                            FontId::new(14.0, theme::icons()),
                            c.muted
                                .lerp_to_gamma(c.text, cross_hover)
                                .gamma_multiply(cross),
                        );
                    }

                    if close.clicked() || resp.middle_clicked() {
                        action = Some(TabAction::Close(i));
                    } else if resp.clicked() {
                        action = Some(TabAction::Activate(i));
                    }
                }
            });
        });
    action
}
