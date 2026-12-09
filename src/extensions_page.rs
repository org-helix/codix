//! The Extensions page (a tab, `Ctrl+Shift+X`): the built-in and imported bundles,
//! each with a switch, and the details of the selected one — what it does, for which
//! languages, and which programs it may run (with whether they are installed).
//!
//! Bundles are imported from a `.codixext`/`.zip` archive, a manifest file or a folder,
//! with the buttons here or by dropping them on the window. The online catalogue will
//! come later.

use crate::app::App;
use crate::controls;
use crate::extensions::{Extension, Source, format};
use crate::i18n::tr;
use crate::languages;
use crate::theme::{self, pal};
use crate::{motion, tf};
use eframe::egui::{
    self, Align, Align2, CornerRadius, FontId, Id, Layout, Margin, Rect, RichText, Sense, Stroke,
    StrokeKind, Ui, pos2, vec2,
};
use lucide_icons::Icon;
use std::collections::HashMap;

const COLUMN: f32 = 1000.0;
const LIST: f32 = 380.0;

#[derive(Default)]
pub struct ExtensionsPage {
    pub filter: String,
    pub selected: Option<String>,
    /// Formatter programs found on the PATH (looked up once per program).
    installed: HashMap<String, bool>,
}

pub fn show(app: &mut App, ui: &mut Ui) {
    let c = pal();
    egui::ScrollArea::vertical()
        .id_salt("codix-extensions")
        .auto_shrink(false)
        .show(ui, |ui| {
            let width = COLUMN.min(ui.available_width() - 48.0);
            let side = ((ui.available_width() - width) / 2.0).max(24.0);
            egui::Frame::new()
                .inner_margin(Margin {
                    left: side as i8,
                    right: 0,
                    top: 32,
                    bottom: 64,
                })
                .show(ui, |ui| {
                    ui.set_width(width);
                    ui.spacing_mut().item_spacing = vec2(8.0, 0.0);
                    header(app, ui, width);
                    ui.add_space(20.0);
                    let mut filter = std::mem::take(&mut app.ext_page.filter);
                    let resp = controls::search(
                        ui,
                        &mut filter,
                        tr("Rechercher une extension", "Search extensions"),
                        width,
                    );
                    if std::mem::take(&mut app.focus_page_search) {
                        resp.request_focus();
                    }
                    app.ext_page.filter = filter;
                    ui.add_space(20.0);

                    let f = app.ext_page.filter.trim().to_lowercase();
                    let visible: Vec<usize> = (0..app.extensions.list.len())
                        .filter(|&i| {
                            let m = &app.extensions.list[i].manifest;
                            f.is_empty()
                                || [
                                    m.display_name(),
                                    m.display_description(),
                                    m.id.as_str(),
                                    m.publisher.as_str(),
                                ]
                                .iter()
                                .any(|t| t.to_lowercase().contains(&f))
                        })
                        .collect();
                    if app.ext_page.selected.is_none() {
                        app.ext_page.selected = visible
                            .first()
                            .map(|&i| app.extensions.list[i].manifest.id.clone());
                    }

                    let wide = width >= 820.0;
                    if wide {
                        ui.horizontal_top(|ui| {
                            ui.vertical(|ui| {
                                ui.set_width(LIST);
                                list(app, ui, &visible);
                            });
                            ui.add_space(16.0);
                            ui.vertical(|ui| {
                                ui.set_width(width - LIST - 24.0);
                                details(app, ui);
                            });
                        });
                    } else {
                        list(app, ui, &visible);
                        ui.add_space(16.0);
                        details(app, ui);
                    }

                    if !app.extensions.broken.is_empty() {
                        ui.add_space(24.0);
                        ui.label(theme::eyebrow(tr(
                            "Bundles illisibles",
                            "Unreadable bundles",
                        )));
                        for (folder, err) in &app.extensions.broken {
                            ui.add_space(4.0);
                            ui.label(
                                RichText::new(format!("{} — {err}", folder.display()))
                                    .size(12.0)
                                    .color(c.error),
                            );
                        }
                    }
                });
        });
}

fn header(app: &mut App, ui: &mut Ui, width: f32) {
    let c = pal();
    let ctx = ui.ctx().clone();
    ui.horizontal(|ui| {
        ui.set_width(width);
        ui.vertical(|ui| {
            ui.label(theme::eyebrow("codix"));
            ui.add_space(6.0);
            ui.label(
                RichText::new(tr("Extensions", "Extensions"))
                    .family(theme::display())
                    .size(30.0)
                    .color(c.text)
                    .extra_letter_spacing(-0.6),
            );
            ui.add_space(6.0);
            ui.label(theme::muted(tr(
                "Activez les extensions fournies avec codix, ou importez un bundle (.codixext, .zip, dossier).",
                "Turn on the extensions shipped with codix, or import a bundle (.codixext, .zip, folder).",
            )));
        });
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.add_enabled_ui(false, |ui| {
                theme::ghost_button(ui, tr("Catalogue en ligne — bientôt", "Online catalogue — soon"))
                    .on_disabled_hover_text(tr(
                        "Le téléchargement d'extensions en ligne arrivera plus tard.",
                        "Downloading extensions online will come later.",
                    ));
            });
            ui.add_enabled_ui(app.extensions.can_import(), |ui| {
                if theme::ghost_button(ui, RichText::new(tr("Depuis un dossier…", "From a folder…")).color(c.link)).clicked()
                    && let Some(dir) = rfd::FileDialog::new()
                        .set_title(tr("Importer le dossier d'une extension", "Import an extension folder"))
                        .pick_folder()
                {
                    app.import_extension(&dir);
                }
                if theme::primary_button(ui, tr("Importer un bundle…", "Import a bundle…")).clicked() {
                    app.import_extension_dialog(&ctx);
                }
            });
        });
    });
}

fn icon_of(ext: &Extension) -> Icon {
    ext.manifest
        .icon
        .as_deref()
        .and_then(|name| Icon::try_from(name).ok())
        .unwrap_or(Icon::Puzzle)
}

fn list(app: &mut App, ui: &mut Ui, visible: &[usize]) {
    let c = pal();
    if visible.is_empty() {
        ui.label(theme::muted(tr(
            "Aucune extension ne correspond.",
            "No extension matches.",
        )));
        return;
    }
    let width = ui.available_width();
    let mut toggled = None;
    for &i in visible {
        let ext = &app.extensions.list[i];
        let id = ext.manifest.id.clone();
        let selected = app.ext_page.selected.as_deref() == Some(id.as_str());
        let (rect, resp) = ui.allocate_exact_size(vec2(width, 84.0), Sense::click());
        let hover = motion::fade(
            ui.ctx(),
            Id::unique(("codix-ext-hover", &id)),
            resp.hovered(),
            motion::FAST,
        );
        let on = motion::fade(
            ui.ctx(),
            Id::unique(("codix-ext-selected", &id)),
            selected,
            motion::FAST,
        );
        let fill = c
            .fill
            .lerp_to_gamma(c.fill_hover, hover)
            .lerp_to_gamma(c.selected, on);
        let p = ui.painter();
        p.rect_filled(rect, CornerRadius::same(12), fill);
        if resp.has_focus() {
            p.rect_stroke(
                rect.expand(2.0),
                CornerRadius::same(14),
                Stroke::new(2.0, c.ring),
                StrokeKind::Outside,
            );
        }
        // Icon on a tinted square.
        let tile = Rect::from_min_size(rect.min + vec2(14.0, 14.0), vec2(40.0, 40.0));
        p.rect_filled(tile, CornerRadius::same(10), c.fill_hover);
        p.text(
            tile.center(),
            Align2::CENTER_CENTER,
            icon_of(ext).unicode(),
            FontId::new(20.0, theme::icons()),
            if ext.enabled { c.accent } else { c.muted },
        );
        let x = tile.right() + 14.0;
        p.text(
            pos2(x, rect.top() + 22.0),
            Align2::LEFT_CENTER,
            ext.manifest.display_name(),
            FontId::new(15.0, theme::medium()),
            c.text,
        );
        let origin = match ext.source {
            Source::BuiltIn => tr("Intégrée", "Built-in"),
            Source::Imported(_) => tr("Importée", "Imported"),
        };
        let meta = format!(
            "{} · v{} · {origin}",
            if ext.manifest.publisher.is_empty() {
                "—"
            } else {
                &ext.manifest.publisher
            },
            ext.manifest.version
        );
        p.text(
            pos2(x, rect.top() + 42.0),
            Align2::LEFT_CENTER,
            meta,
            FontId::new(12.0, egui::FontFamily::Proportional),
            c.muted,
        );
        let desc_clip = Rect::from_min_max(
            pos2(x, rect.top() + 52.0),
            pos2(rect.right() - 60.0, rect.bottom() - 8.0),
        );
        let galley = p.layout(
            ext.manifest.display_description().to_owned(),
            FontId::new(12.0, egui::FontFamily::Proportional),
            c.body,
            desc_clip.width(),
        );
        p.with_clip_rect(desc_clip)
            .galley(desc_clip.min, galley, c.body);

        // Switch on the right.
        let switch_rect = Rect::from_min_size(
            pos2(rect.right() - 52.0, rect.top() + 14.0),
            vec2(36.0, 20.0),
        );
        let mut enabled = ext.enabled;
        // A child that does not move the list's layout cursor.
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(switch_rect));
        let flipped = controls::switch(&mut child, &mut enabled, ext.manifest.display_name());
        if flipped {
            toggled = Some((id.clone(), enabled));
        } else if resp.clicked() {
            app.ext_page.selected = Some(id.clone());
        }
        ui.add_space(8.0);
    }
    if let Some((id, on)) = toggled {
        app.set_extension_enabled(&id, on);
        app.ext_page.selected = Some(id);
    }
}

fn details(app: &mut App, ui: &mut Ui) {
    let c = pal();
    let Some(id) = app.ext_page.selected.clone() else {
        return;
    };
    let Some(ext) = app.extensions.get(&id) else {
        app.ext_page.selected = None;
        return;
    };
    let m = ext.manifest.clone();
    let source = ext.source.clone();
    let enabled = ext.enabled;
    let mut remove = false;
    egui::Frame::new()
        .fill(c.faint)
        .corner_radius(CornerRadius::same(16))
        .inner_margin(Margin::same(20))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(theme::icon(icon_of(app.extensions.get(&id).expect("selected")), 22.0, if enabled { c.accent } else { c.muted }));
                ui.add_space(4.0);
                ui.label(theme::title(m.display_name()));
                ui.add_space(4.0);
                controls::chip(ui, &format!("v{}", m.version));
                if enabled {
                    controls::chip(ui, tr("Activée", "Enabled"));
                }
            });
            ui.add_space(4.0);
            ui.label(RichText::new(&m.id).family(egui::FontFamily::Monospace).size(12.0).color(c.muted));
            ui.add_space(12.0);
            ui.label(RichText::new(m.display_description()).color(c.body));

            let langs = m.languages();
            if !langs.is_empty() {
                ui.add_space(18.0);
                ui.label(theme::eyebrow(tr("Langages", "Languages")));
                ui.add_space(8.0);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                    for l in &langs {
                        controls::chip(ui, languages::display_name(l));
                    }
                });
            }

            if !m.formatters.is_empty() || m.fallback_formatter {
                ui.add_space(18.0);
                ui.label(theme::eyebrow(tr("Formateurs", "Formatters")));
                ui.add_space(8.0);
                for f in &m.formatters {
                    let installed = *app
                        .ext_page
                        .installed
                        .entry(f.command.clone())
                        .or_insert_with(|| format::find_program(&f.command).is_some());
                    ui.horizontal_wrapped(|ui| {
                        let (glyph, color, tip) = if installed {
                            (Icon::CircleCheck, c.success, tr("Installé", "Installed"))
                        } else {
                            (Icon::CircleX, c.muted, tr("Introuvable dans le PATH : la langue utilise le formateur suivant, ou le nettoyage des espaces", "Not found on the PATH: the language uses the next formatter, or the whitespace clean-up"))
                        };
                        ui.label(theme::icon(glyph, 14.0, color)).on_hover_text(tip);
                        ui.label(RichText::new(&f.command).family(egui::FontFamily::Monospace).color(c.text));
                        let names: Vec<&str> = f.languages.iter().map(|l| languages::display_name(l)).collect();
                        ui.label(theme::muted(names.join(", ")));
                    });
                    ui.add_space(4.0);
                }
                if m.fallback_formatter {
                    ui.add_space(4.0);
                    ui.label(theme::muted(tr(
                        "Tous les autres fichiers : espaces de fin de ligne retirés, un seul saut de ligne final.",
                        "Every other file: trailing spaces removed, a single final line break.",
                    )));
                }
                ui.add_space(6.0);
                ui.label(RichText::new(tr(
                    "Formater : Maj+Alt+F, ou à chaque Ctrl+S (Réglages › Fichiers).",
                    "Format: Shift+Alt+F, or on every Ctrl+S (Settings › Files).",
                )).size(12.0).color(c.muted));
            }

            if !m.completions.is_empty() {
                ui.add_space(18.0);
                ui.label(theme::eyebrow(tr("Suggestions", "Suggestions")));
                ui.add_space(8.0);
                for set in &m.completions {
                    let names: Vec<&str> = set.languages.iter().map(|l| languages::display_name(l)).collect();
                    ui.label(RichText::new(tf!(
                        "{} — {} mots-clés, {} fonctions courantes, {} modèles de code",
                        "{} — {} keywords, {} built-ins, {} snippets",
                        names.join(", "),
                        set.keywords.len(),
                        set.builtins.len(),
                        set.snippets.len()
                    )).color(c.body));
                    ui.add_space(4.0);
                }
                ui.add_space(6.0);
                ui.label(RichText::new(tr(
                    "Pendant la frappe, ou Ctrl+Espace. Tab ou Entrée pour accepter.",
                    "While typing, or Ctrl+Space. Tab or Enter to accept.",
                )).size(12.0).color(c.muted));
            }

            if let Source::Imported(folder) = &source {
                ui.add_space(18.0);
                let commands = m.commands();
                if !commands.is_empty() {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(theme::icon(Icon::Info, 14.0, c.muted));
                        ui.label(RichText::new(tf!(
                            "Cette extension peut lancer : {}. N'activez que des bundles de confiance.",
                            "This extension may run: {}. Only enable bundles you trust.",
                            commands.join(", ")
                        )).size(12.0).color(c.muted));
                    });
                    ui.add_space(8.0);
                }
                ui.label(RichText::new(folder.display().to_string()).size(12.0).color(c.muted));
                ui.add_space(12.0);
                if theme::ghost_button(ui, RichText::new(tr("Supprimer l'extension", "Remove the extension")).color(c.error)).clicked() {
                    remove = true;
                }
            }
        });
    if remove {
        app.remove_extension(&id);
    }
}
