//! The Settings page (a tab, `Ctrl+,`): every setting with its explanation, grouped by
//! section, filtered by the search field, plus the keyboard shortcut editor.
//!
//! Changes apply at once. Opening a setting from the command palette scrolls to it and
//! rings it briefly.

use crate::app::App;
use crate::commands::{self, Command, Shortcut};
use crate::controls;
use crate::i18n::{self, Lang, tr};
use crate::settings::{self, FONT_SIZES, Key, Section, ZOOMS};
use crate::theme::{self, pal};
use crate::{motion, tf};
use eframe::egui::{
    self, Align, CornerRadius, Event, Id, Layout, Margin, RichText, Stroke, StrokeKind, Ui, vec2,
};
use lucide_icons::Icon;

const COLUMN: f32 = 780.0;
const CONTROL: f32 = 240.0;
/// How long a setting opened from the palette stays ringed.
const SPOTLIGHT: f64 = 1.6;

#[derive(Default)]
pub struct SettingsPage {
    pub filter: String,
    /// Setting to bring into view and ring, with when it was asked.
    pub spotlight: Option<(Key, f64, bool)>,
    /// Command waiting for its new shortcut.
    pub capturing: Option<Capture>,
}

/// A shortcut being chosen: the keys pressed so far are only a preview until validated.
pub struct Capture {
    pub command: Command,
    pub pending: Option<Shortcut>,
}

/// What a key press does while a shortcut is being chosen.
#[derive(Debug, PartialEq, Eq)]
enum CaptureKey {
    Validate,
    Cancel,
    Preview(Shortcut),
}

/// Enter alone validates, Escape alone cancels; anything else is the new combination
/// (Enter and Escape with a modifier can be shortcuts).
fn capture_key(key: egui::Key, modifiers: egui::Modifiers) -> CaptureKey {
    let bare = !modifiers.command && !modifiers.shift && !modifiers.alt;
    match key {
        egui::Key::Enter if bare => CaptureKey::Validate,
        egui::Key::Escape if bare => CaptureKey::Cancel,
        _ => CaptureKey::Preview(Shortcut::from_press(key, modifiers)),
    }
}

impl SettingsPage {
    pub fn focus(&mut self, key: Key, now: f64) {
        self.filter.clear();
        self.spotlight = Some((key, now, true));
    }
}

fn matches(filter: &str, texts: &[&str]) -> bool {
    let f = filter.trim().to_lowercase();
    f.is_empty() || texts.iter().any(|t| t.to_lowercase().contains(&f))
}

pub fn show(app: &mut App, ui: &mut Ui) {
    let ctx = ui.ctx().clone();
    let c = pal();
    let now = ctx.input(|i| i.time);
    egui::ScrollArea::vertical()
        .id_salt("codix-settings")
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
                    ui.label(theme::eyebrow("codix"));
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new(tr("Réglages", "Settings"))
                            .family(theme::display())
                            .size(30.0)
                            .color(c.text)
                            .extra_letter_spacing(-0.6),
                    );
                    ui.add_space(6.0);
                    ui.label(theme::muted(tr(
                        "Les changements s'appliquent tout de suite. Astuce : Ctrl+Maj+P puis > et le nom d'un réglage.",
                        "Changes apply at once. Tip: Ctrl+Shift+P, then > and a setting's name.",
                    )));
                    ui.add_space(20.0);
                    let filter_hint = tr("Rechercher un réglage ou un raccourci", "Search settings and shortcuts");
                    let mut filter = std::mem::take(&mut app.settings_page.filter);
                    let resp = controls::search(ui, &mut filter, filter_hint, width);
                    if std::mem::take(&mut app.focus_page_search) {
                        resp.request_focus();
                    }
                    app.settings_page.filter = filter;

                    let filter = app.settings_page.filter.clone();
                    let mut any = false;
                    for section in Section::ALL {
                        let keys: Vec<Key> = settings::ALL
                            .iter()
                            .filter(|i| i.section == section)
                            .filter(|i| {
                                matches(&filter, &[i.title(), i.help(), section.title()])
                                    || (i.key == Key::Keybindings
                                        && commands::ALL.iter().any(|cmd| matches(&filter, &[cmd.title()])))
                            })
                            .map(|i| i.key)
                            .collect();
                        if keys.is_empty() {
                            continue;
                        }
                        any = true;
                        ui.add_space(32.0);
                        ui.label(theme::title(section.title()));
                        ui.add_space(12.0);
                        egui::Frame::new()
                            .fill(c.faint)
                            .corner_radius(CornerRadius::same(16))
                            .inner_margin(Margin::same(8))
                            .show(ui, |ui| {
                                ui.set_width(width - 16.0);
                                for (n, key) in keys.iter().enumerate() {
                                    if n > 0 {
                                        let y = ui.cursor().top();
                                        ui.painter().hline(
                                            ui.max_rect().x_range().shrink(12.0),
                                            y,
                                            Stroke::new(1.0, c.hairline),
                                        );
                                    }
                                    if *key == Key::Keybindings {
                                        shortcuts(app, ui, &filter);
                                    } else {
                                        row(app, ui, *key, now);
                                    }
                                }
                            });
                    }
                    if !any {
                        ui.add_space(32.0);
                        ui.label(theme::muted(tf!(
                            "Aucun réglage ne correspond à « {filter} ».",
                            "No setting matches \"{filter}\"."
                        )));
                    }
                });
        });
}

/// One setting: title and help on the left, its control on the right.
fn row(app: &mut App, ui: &mut Ui, key: Key, now: f64) {
    let c = pal();
    let ctx = ui.ctx().clone();
    let info = settings::info_of(key);
    let width = ui.available_width();
    let resp = ui
        .horizontal(|ui| {
            ui.add_space(12.0);
            ui.vertical(|ui| {
                ui.set_width(width - CONTROL - 36.0);
                ui.add_space(12.0);
                ui.label(
                    RichText::new(info.title())
                        .family(theme::medium())
                        .color(c.text),
                );
                ui.add_space(4.0);
                ui.label(RichText::new(info.help()).size(13.0).color(c.muted));
                ui.add_space(12.0);
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.add_space(12.0);
                control(app, ui, key);
            });
        })
        .response;

    // Opened from the palette: bring into view, then a ring that fades out.
    if let Some((k, at, scroll)) = &mut app.settings_page.spotlight
        && *k == key
    {
        if std::mem::take(scroll) {
            resp.scroll_to_me(Some(Align::Center));
        }
        let age = now - *at;
        if age > SPOTLIGHT {
            app.settings_page.spotlight = None;
        } else {
            let fade = if motion::enabled() {
                1.0 - motion::standard((age / SPOTLIGHT) as f32)
            } else {
                1.0
            };
            ui.painter().rect_stroke(
                resp.rect.shrink(2.0),
                CornerRadius::same(12),
                Stroke::new(2.0, c.ring.gamma_multiply(fade)),
                StrokeKind::Inside,
            );
            ctx.request_repaint();
        }
    }
}

fn control(app: &mut App, ui: &mut Ui, key: Key) {
    let ctx = ui.ctx().clone();
    let id = Id::unique(("codix-setting", format!("{key:?}")));
    let s = &mut app.settings;
    match key {
        Key::FontSize => {
            if let Some(v) = controls::stepper(ui, id, s.font_size, 1.0, FONT_SIZES, " pt") {
                s.font_size = v;
            }
        }
        Key::TabSize => {
            let range = 1.0..=16.0;
            if let Some(v) = controls::stepper(ui, id, s.tab_size as f32, 1.0, range, "") {
                s.tab_size = v as usize;
            }
        }
        Key::Zoom => {
            let range = (ZOOMS.start() * 100.0)..=(ZOOMS.end() * 100.0);
            if let Some(v) = controls::stepper(ui, id, (s.zoom * 100.0).round(), 10.0, range, " %")
            {
                s.zoom = v / 100.0;
            }
        }
        Key::WordWrap => {
            controls::switch(ui, &mut s.word_wrap, settings::info_of(key).title());
        }
        Key::LineNumbers => {
            controls::switch(ui, &mut s.line_numbers, settings::info_of(key).title());
        }
        Key::HighlightLine => {
            controls::switch(ui, &mut s.highlight_line, settings::info_of(key).title());
        }
        Key::SyntaxColours => {
            controls::switch(ui, &mut s.syntax_colours, settings::info_of(key).title());
        }
        Key::SmoothCaret => {
            controls::switch(ui, &mut s.smooth_caret, settings::info_of(key).title());
        }
        Key::CaretWhileTyping => {
            controls::switch(
                ui,
                &mut s.caret_while_typing,
                settings::info_of(key).title(),
            );
        }
        Key::SuggestWhileTyping => {
            controls::switch(
                ui,
                &mut s.suggest_while_typing,
                settings::info_of(key).title(),
            );
        }
        Key::FormatOnSave => {
            controls::switch(ui, &mut s.format_on_save, settings::info_of(key).title());
        }
        Key::AutoSave => {
            controls::switch(ui, &mut s.auto_save, settings::info_of(key).title());
        }
        Key::RestoreFolder => {
            controls::switch(ui, &mut s.restore_folder, settings::info_of(key).title());
        }
        Key::Animations => {
            let options = [
                tr("Système", "System"),
                tr("Activées", "On"),
                tr("Désactivées", "Off"),
            ];
            let selected = match s.animations {
                None => 0,
                Some(true) => 1,
                Some(false) => 2,
            };
            if let Some(i) = controls::segmented(ui, id, &options, selected) {
                s.animations = [None, Some(true), Some(false)][i];
            }
        }
        Key::Theme => {
            let options = [tr("Sombre", "Dark"), tr("Clair", "Light")];
            if let Some(i) = controls::segmented(ui, id, &options, usize::from(!app.dark)) {
                app.set_dark(&ctx, i == 0);
            }
        }
        Key::Language => {
            let options: Vec<&str> = Lang::ALL.iter().map(|l| l.native_name()).collect();
            let selected = Lang::ALL
                .iter()
                .position(|l| *l == i18n::lang())
                .unwrap_or(0);
            if let Some(i) = controls::segmented(ui, id, &options, selected) {
                app.set_language(Lang::ALL[i]);
            }
        }
        Key::Shell => {
            let c = pal();
            let (rect, _) = ui.allocate_exact_size(vec2(CONTROL, 36.0), egui::Sense::hover());
            ui.painter()
                .rect_filled(rect, CornerRadius::same(8), c.fill);
            let resp = ui.put(
                rect.shrink2(vec2(12.0, 8.0)),
                egui::TextEdit::singleline(&mut s.shell)
                    .frame(egui::Frame::NONE)
                    .hint_text(tr("Automatique", "Automatic"))
                    .font(theme::code_font())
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
        }
        Key::Keybindings => {}
    }
}

/// The shortcut editor: one row per command; click a shortcut, press the new keys.
fn shortcuts(app: &mut App, ui: &mut Ui, filter: &str) {
    let c = pal();
    let ctx = ui.ctx().clone();
    let width = ui.available_width();
    ui.add_space(12.0);
    ui.horizontal(|ui| {
        ui.add_space(12.0);
        ui.vertical(|ui| {
            let info = settings::info_of(Key::Keybindings);
            ui.label(
                RichText::new(info.title())
                    .family(theme::medium())
                    .color(c.text),
            );
            ui.add_space(4.0);
            ui.label(RichText::new(info.help()).size(13.0).color(c.muted));
        });
    });
    ui.add_space(8.0);

    // While a shortcut is being chosen, every key press is taken here: it previews the
    // combination (nothing else reacts to it) until Enter validates or Escape cancels.
    let mut validate = false;
    if app.settings_page.capturing.is_some() {
        let presses: Vec<(egui::Key, egui::Modifiers)> = ctx.input_mut(|i| {
            let mut out = Vec::new();
            i.events.retain(|e| match e {
                Event::Key {
                    key,
                    pressed,
                    modifiers,
                    ..
                } => {
                    if *pressed {
                        out.push((*key, *modifiers));
                    }
                    false
                }
                Event::Text(_) | Event::Copy | Event::Cut | Event::Paste(_) => false,
                _ => true,
            });
            out
        });
        for (key, modifiers) in presses {
            match capture_key(key, modifiers) {
                CaptureKey::Validate => validate = true,
                CaptureKey::Cancel => app.settings_page.capturing = None,
                CaptureKey::Preview(s) => {
                    if let Some(cap) = &mut app.settings_page.capturing {
                        cap.pending = Some(s);
                    }
                }
            }
        }
    }

    let filter_matches_section = matches(filter, &[tr("Raccourcis clavier", "Keyboard shortcuts")]);
    for info in commands::ALL {
        if !filter_matches_section && !matches(filter, &[info.title(), info.category.title()]) {
            continue;
        }
        let capture = app
            .settings_page
            .capturing
            .as_ref()
            .filter(|cap| cap.command == info.command);
        let capturing = capture.is_some();
        let pending = capture.and_then(|cap| cap.pending);
        let clashes: Vec<&str> = pending
            .map(|s| {
                app.keymap
                    .conflicts(s, info.command)
                    .into_iter()
                    .map(|c| commands::info(c).title())
                    .collect()
            })
            .unwrap_or_default();
        let overridden = app.settings.keybindings.contains_key(info.id);
        ui.horizontal(|ui| {
            ui.set_width(width);
            ui.add_space(12.0);
            ui.vertical(|ui| {
                ui.set_width(width - CONTROL - 140.0);
                ui.add_space(6.0);
                ui.label(RichText::new(info.title()).color(c.text));
                ui.label(
                    RichText::new(info.category.title())
                        .size(12.0)
                        .color(c.muted),
                );
                ui.add_space(6.0);
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.add_space(12.0);
                if capturing {
                    if theme::ghost_button(ui, tr("Annuler", "Cancel")).clicked() {
                        app.settings_page.capturing = None;
                    }
                    let ok = ui
                        .add_enabled_ui(pending.is_some(), |ui| {
                            theme::primary_button(ui, tr("Valider", "Apply"))
                        })
                        .inner;
                    if ok.clicked() {
                        validate = true;
                    }
                } else {
                    if overridden
                        && theme::icon_button(
                            ui,
                            Icon::RotateCcw,
                            tr(
                                "Rétablir le raccourci par défaut",
                                "Restore the default shortcut",
                            ),
                        )
                        .clicked()
                    {
                        app.settings.keybindings.remove(info.id);
                    }
                    if app.keymap.shortcut(info.command).is_some()
                        && theme::icon_button(
                            ui,
                            Icon::X,
                            tr("Retirer le raccourci", "Remove the shortcut"),
                        )
                        .clicked()
                    {
                        app.settings
                            .keybindings
                            .insert(info.id.to_owned(), String::new());
                    }
                }
                let text = match (capturing, pending) {
                    (true, Some(s)) => s.label(),
                    (true, None) => tr("Appuyez sur les touches…", "Press the keys…").to_owned(),
                    _ => {
                        let label = app.keymap.label(info.command);
                        if label.is_empty() {
                            "—".to_owned()
                        } else {
                            label
                        }
                    }
                };
                let color = if capturing && pending.is_none() {
                    c.muted
                } else {
                    c.text
                };
                let button = egui::Button::new(
                    RichText::new(text)
                        .family(egui::FontFamily::Monospace)
                        .color(color),
                )
                .min_size(vec2(150.0, 30.0));
                let resp = ui.add(button).on_hover_text(tr(
                    "Cliquez, appuyez sur la nouvelle combinaison, puis validez",
                    "Click, press the new combination, then apply",
                ));
                if capturing {
                    ui.painter().rect_stroke(
                        resp.rect,
                        CornerRadius::same(8),
                        Stroke::new(2.0, c.ring),
                        StrokeKind::Outside,
                    );
                }
                if resp.clicked() {
                    app.settings_page.capturing = if capturing {
                        None
                    } else {
                        Some(Capture {
                            command: info.command,
                            pending: None,
                        })
                    };
                }
            });
        });
        if capturing {
            // Under the row: how to finish, and what the keys are already used for.
            ui.horizontal(|ui| {
                ui.add_space(12.0);
                ui.vertical(|ui| {
                    ui.label(
                        RichText::new(tr(
                            "Entrée pour valider, Échap pour annuler. Le raccourci actuel reste actif jusqu'à la validation.",
                            "Enter to apply, Escape to cancel. The current shortcut keeps working until you apply.",
                        ))
                        .size(12.0)
                        .color(c.muted),
                    );
                    if !clashes.is_empty() {
                        ui.add_space(2.0);
                        ui.label(
                            RichText::new(tf!(
                                "Déjà utilisé par : {}. Valider l'attribue aussi à cette commande.",
                                "Already used by: {}. Applying gives it to this command too.",
                                clashes.join(", ")
                            ))
                            .size(12.0)
                            .color(c.error),
                        );
                    }
                    ui.add_space(8.0);
                });
            });
        }
    }

    // Apply the previewed combination.
    if validate
        && let Some(Capture {
            command,
            pending: Some(shortcut),
        }) = app.settings_page.capturing.take()
    {
        let info = commands::info(command);
        app.settings
            .keybindings
            .insert(info.id.to_owned(), shortcut.to_text());
        let label = shortcut.label();
        let title = info.title();
        app.notify(tf!("{label} : {title}", "{label}: {title}"), false);
    }
    ui.add_space(8.0);
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::{Key as K, Modifiers};

    #[test]
    fn enter_validates_escape_cancels_and_other_keys_only_preview() {
        assert_eq!(capture_key(K::Enter, Modifiers::NONE), CaptureKey::Validate);
        assert_eq!(capture_key(K::Escape, Modifiers::NONE), CaptureKey::Cancel);
        assert_eq!(
            capture_key(K::K, Modifiers::COMMAND),
            CaptureKey::Preview(Shortcut::parse("Ctrl+K").unwrap())
        );
        // With a modifier, Enter is a combination like any other.
        assert_eq!(
            capture_key(K::Enter, Modifiers::COMMAND),
            CaptureKey::Preview(Shortcut::parse("Ctrl+Enter").unwrap())
        );
    }
}
