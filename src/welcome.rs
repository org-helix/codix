//! The screen shown while no folder is open: open one, reopen a recent one, and choose
//! the language and the theme (both apply live; they stay in the View menu too).

use crate::app::App;
use crate::i18n::{self, Lang, tr};
use crate::theme::{self, pal};
use eframe::egui::{
    self, Align, Align2, CornerRadius, FontId, Layout, Rect, RichText, Sense, Stroke, StrokeKind,
    Ui, UiBuilder, pos2, vec2,
};
use lucide_icons::Icon;

const WIDTH: f32 = 560.0;

pub fn show(app: &mut App, ui: &mut Ui) {
    let area = ui.max_rect();
    let width = WIDTH.min(area.width() - 48.0);
    let height = 300.0 + 44.0 * app.recent.len().min(5) as f32;
    let top = area.top() + ((area.height() - height) / 2.0).max(24.0);
    let column = Rect::from_min_size(
        pos2(area.center().x - width / 2.0, top),
        vec2(width, height),
    );
    ui.scope_builder(
        UiBuilder::new()
            .max_rect(column)
            .layout(Layout::top_down(Align::Min)),
        |ui| content(app, ui, width),
    );
}

fn content(app: &mut App, ui: &mut Ui, width: f32) {
    let ctx = ui.ctx().clone();
    let c = pal();
    ui.spacing_mut().item_spacing = vec2(8.0, 0.0);

    ui.label(theme::eyebrow(format!(
        "codix {}",
        env!("CARGO_PKG_VERSION")
    )));
    ui.add_space(8.0);
    ui.label(
        RichText::new(tr("Bienvenue dans codix", "Welcome to codix"))
            .family(theme::display())
            .size(34.0)
            .color(c.text)
            .extra_letter_spacing(-0.8),
    );
    ui.add_space(10.0);
    ui.label(
        RichText::new(tr(
            "Un éditeur de code rapide et sobre. Ouvrez un dossier pour parcourir ses fichiers, \
             les modifier et lancer un terminal dedans.",
            "A fast, plain code editor. Open a folder to browse its files, edit them and run a \
             terminal in it.",
        ))
        .size(15.0)
        .color(c.body),
    );

    ui.add_space(24.0);
    ui.horizontal(|ui| {
        if theme::primary_button(ui, tr("Ouvrir un dossier…", "Open folder…")).clicked() {
            app.open_folder_dialog(&ctx);
        }
        if theme::ghost_button(
            ui,
            RichText::new(tr("Ouvrir un terminal", "Open a terminal")).color(c.link),
        )
        .clicked()
        {
            app.open_terminal(None, &ctx);
        }
    });
    ui.add_space(8.0);
    ui.label(theme::muted(tr(
        "Ou déposez un dossier sur la fenêtre. Ctrl+O à tout moment.",
        "Or drop a folder on the window. Ctrl+O at any time.",
    )));

    if !app.recent.is_empty() {
        ui.add_space(28.0);
        ui.label(theme::eyebrow(tr("Récents", "Recent")));
        ui.add_space(8.0);
        let mut open = None;
        for path in app.recent.iter().take(5) {
            if recent_row(ui, width, path).clicked() {
                open = Some(path.clone());
            }
            ui.add_space(4.0);
        }
        if let Some(path) = open {
            app.open_recent(path, &ctx);
        }
    }

    ui.add_space(28.0);
    ui.horizontal(|ui| {
        ui.label(theme::eyebrow("Langue · Language"));
        ui.add_space(4.0);
        for lang in Lang::ALL {
            if ui
                .selectable_label(i18n::lang() == lang, lang.native_name())
                .clicked()
            {
                app.set_language(lang);
            }
        }
        ui.add_space(16.0);
        ui.label(theme::eyebrow(tr("Apparence", "Appearance")));
        ui.add_space(4.0);
        for (dark, name) in [(true, tr("Sombre", "Dark")), (false, tr("Clair", "Light"))] {
            if ui.selectable_label(app.dark == dark, name).clicked() && app.dark != dark {
                app.set_dark(&ctx, dark);
            }
        }
    });
}

/// A recent folder: icon, name, and its path in muted text.
fn recent_row(ui: &mut Ui, width: f32, path: &std::path::Path) -> egui::Response {
    let c = pal();
    let (rect, resp) = ui.allocate_exact_size(vec2(width, 40.0), Sense::click());
    let p = ui.painter();
    let fill = if resp.hovered() { c.fill_hover } else { c.fill };
    p.rect_filled(rect, CornerRadius::same(12), fill);
    if resp.has_focus() {
        p.rect_stroke(
            rect.expand(2.0),
            CornerRadius::same(14),
            Stroke::new(2.0, c.ring),
            StrokeKind::Outside,
        );
    }
    let folder = crate::icons::for_folder("");
    p.text(
        pos2(rect.left() + 20.0, rect.center().y),
        Align2::CENTER_CENTER,
        Icon::FolderClosed.unicode(),
        FontId::new(16.0, theme::icons()),
        folder.color(),
    );
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string());
    let name_galley = p.layout_no_wrap(name, FontId::new(14.0, theme::medium()), c.text);
    let name_w = name_galley.size().x;
    p.galley(
        pos2(
            rect.left() + 40.0,
            rect.center().y - name_galley.size().y / 2.0,
        ),
        name_galley,
        c.text,
    );
    let clip = Rect::from_min_max(
        pos2(rect.left() + 52.0 + name_w, rect.top()),
        pos2(rect.right() - 12.0, rect.bottom()),
    );
    ui.painter_at(clip).text(
        pos2(clip.left(), rect.center().y),
        Align2::LEFT_CENTER,
        path.display().to_string(),
        FontId::new(12.0, egui::FontFamily::Proportional),
        c.muted,
    );
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp.on_hover_text(path.display().to_string())
}
