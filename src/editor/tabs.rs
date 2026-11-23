//! The tab bar above the editor: file icon, name, and a Red dot while unsaved that
//! turns into a close button under the pointer. Middle-click also closes a tab.

use super::Editor;
use crate::i18n::tr;
use crate::theme::{self, pal};
use eframe::egui::{
    self, Align2, CornerRadius, FontId, Id, Rect, Sense, Ui, pos2,
    scroll_area::ScrollBarVisibility, vec2,
};
use lucide_icons::Icon;

pub const HEIGHT: f32 = 36.0;
const PAD: f32 = 12.0;
const ICON: f32 = 14.0;
const GAP: f32 = 8.0;
const CLOSE: f32 = 20.0;

pub enum TabAction {
    Activate(usize),
    Close(usize),
}

pub fn show(editor: &Editor, ui: &mut Ui) -> Option<TabAction> {
    let c = pal();
    let mut action = None;
    egui::ScrollArea::horizontal()
        .id_salt("codix-tabs")
        .scroll_bar_visibility(ScrollBarVisibility::AlwaysHidden)
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = vec2(2.0, 0.0);
                for (i, doc) in editor.docs.iter().enumerate() {
                    let active = i == editor.active;
                    let name_font = FontId::new(13.0, theme::medium());
                    let name_color = if active { c.text } else { c.muted };
                    let galley =
                        ui.painter()
                            .layout_no_wrap(doc.name.clone(), name_font, name_color);
                    let width = PAD + ICON + GAP + galley.size().x + GAP + CLOSE + PAD / 2.0;
                    let (rect, resp) = ui.allocate_exact_size(vec2(width, HEIGHT), Sense::click());
                    let close_rect = Rect::from_center_size(
                        pos2(rect.right() - PAD / 2.0 - CLOSE / 2.0, rect.center().y),
                        vec2(CLOSE, CLOSE),
                    );
                    let close = ui
                        .interact(
                            close_rect,
                            Id::unique(("codix-tab-close", i)),
                            Sense::click(),
                        )
                        .on_hover_text(tr("Fermer (Ctrl+W)", "Close (Ctrl+W)"));
                    let hot = resp.hovered() || close.hovered();

                    let fill = if active {
                        c.canvas
                    } else if hot {
                        c.fill_hover
                    } else {
                        egui::Color32::TRANSPARENT
                    };
                    let p = ui.painter();
                    p.rect_filled(
                        rect,
                        CornerRadius {
                            nw: 8,
                            ne: 8,
                            sw: 0,
                            se: 0,
                        },
                        fill,
                    );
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
                    let name_pos = pos2(
                        rect.left() + PAD + ICON + GAP,
                        rect.center().y - galley.size().y / 2.0,
                    );
                    p.galley(name_pos, galley, name_color);

                    if doc.is_dirty() && !hot {
                        p.circle_filled(close_rect.center(), 4.0, c.accent);
                    } else if active || hot {
                        if close.hovered() {
                            p.rect_filled(close_rect, CornerRadius::same(8), c.fill_hover);
                        }
                        p.text(
                            close_rect.center(),
                            Align2::CENTER_CENTER,
                            Icon::X.unicode(),
                            FontId::new(14.0, theme::icons()),
                            if close.hovered() { c.text } else { c.muted },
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
