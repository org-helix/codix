//! The bar above the editor: find (Ctrl+F), find and replace (Ctrl+H) and go to line
//! (Ctrl+G) in the active file. Matches are highlighted in the editor; Enter goes to the
//! next one, Shift+Enter to the previous one, Escape closes the bar.

use crate::editor::buffer::Document;
use crate::find::{self, Options};
use crate::i18n::tr;
use crate::tf;
use crate::theme::{self, pal};
use eframe::egui::{self, Button, Key, RichText, TextEdit, Ui, vec2};
use lucide_icons::Icon;

/// Matches past this many are not counted or highlighted (huge files, one-letter queries).
const MAX_MATCHES: usize = 10_000;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Mode {
    #[default]
    Find,
    Replace,
    GoTo,
}

struct Cache {
    serial: u64,
    version: u64,
    query: String,
    opt: Options,
    matches: Vec<(usize, usize)>,
}

#[derive(Default)]
pub struct FindBar {
    pub open: bool,
    pub mode: Mode,
    pub query: String,
    pub replacement: String,
    line: String,
    pub opt: Options,
    /// Give the first field the keyboard on the next frame.
    focus: bool,
    cache: Option<Cache>,
}

/// What the bar asks the app to do after a frame.
pub enum Outcome {
    /// Still open (or nothing to do).
    Stay,
    /// Closed: give the keyboard back to the editor.
    Closed,
}

impl FindBar {
    /// Open in `mode`. A selection on one line becomes the query.
    pub fn show_mode(&mut self, mode: Mode, doc: Option<&Document>) {
        self.open = true;
        self.mode = mode;
        self.focus = true;
        if mode != Mode::GoTo
            && let Some(doc) = doc
            && !doc.sel.is_empty()
        {
            let text = doc.selected_text();
            if !text.contains('\n') {
                self.query = text;
            }
        }
        if mode == Mode::GoTo {
            self.line.clear();
        }
    }

    pub fn height(&self) -> f32 {
        if self.mode == Mode::Replace {
            88.0
        } else {
            48.0
        }
    }

    /// Matches of the query in `doc`, recomputed only when the text or the query changed.
    pub fn matches(&mut self, doc: &Document) -> &[(usize, usize)] {
        if !self.open || self.mode == Mode::GoTo {
            return &[];
        }
        let fresh = self.cache.as_ref().is_some_and(|c| {
            c.serial == doc.serial
                && c.version == doc.version
                && c.query == self.query
                && c.opt == self.opt
        });
        if !fresh {
            let text = doc.rope.to_string();
            self.cache = Some(Cache {
                serial: doc.serial,
                version: doc.version,
                query: self.query.clone(),
                opt: self.opt,
                matches: find::find_all(&text, &self.query, self.opt, MAX_MATCHES),
            });
        }
        self.cache.as_ref().map_or(&[], |c| &c.matches)
    }

    /// Go to the next (or previous) match from the cursor, wrapping around.
    pub fn step(&mut self, doc: &mut Document, forward: bool) {
        let matches = self.matches(doc).to_vec();
        let cursor = if forward {
            doc.sel.end()
        } else {
            doc.sel.start()
        };
        if let Some(i) = find::next_from(&matches, cursor, forward) {
            let (s, e) = matches[i];
            doc.move_to(s, false);
            doc.move_to(e, true);
        }
    }

    /// Replace the selected match, then go to the next one.
    fn replace_one(&mut self, doc: &mut Document) {
        let selected = (doc.sel.start(), doc.sel.end());
        if self.matches(doc).contains(&selected) {
            doc.insert(&self.replacement.clone());
        }
        self.step(doc, true);
    }

    /// Replace every match as one undoable edit. Returns how many were replaced.
    fn replace_all(&mut self, doc: &mut Document) -> usize {
        let (text, n) = find::replace_all(
            &doc.rope.to_string(),
            &self.query,
            &self.replacement,
            self.opt,
        );
        if n > 0 {
            doc.replace_all(&text);
        }
        n
    }

    pub fn show(&mut self, ui: &mut Ui, doc: &mut Document) -> Outcome {
        let c = pal();
        let rect = ui.max_rect();
        ui.painter().rect_filled(rect, 0.0, c.panel);
        ui.painter()
            .hline(rect.x_range(), rect.bottom() - 0.5, (1.0, c.hairline));
        let mut close = false;
        let mut replaced = None;
        let read_only = doc.read_only.is_some();

        let inner = rect.shrink2(vec2(12.0, 8.0));
        ui.scope_builder(egui::UiBuilder::new().max_rect(inner), |ui| {
            ui.horizontal(|ui| {
                if self.mode == Mode::GoTo {
                    let lines = doc.line_count();
                    ui.label(theme::muted(tr("Aller à la ligne", "Go to line")));
                    let resp = ui.add(
                        TextEdit::singleline(&mut self.line)
                            .hint_text(tf!("1 à {lines}", "1 to {lines}"))
                            .desired_width(120.0),
                    );
                    self.take_focus(&resp);
                    if resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                        if let Ok(n) = self.line.trim().parse::<usize>() {
                            let line = n.clamp(1, lines) - 1;
                            let pos = doc.pos(line, 0);
                            doc.move_to(pos, false);
                        }
                        close = true;
                    }
                } else {
                    let toggle = if self.mode == Mode::Replace {
                        Icon::ChevronDown
                    } else {
                        Icon::ChevronRight
                    };
                    if ui
                        .add(Button::new(theme::icon(toggle, 14.0, c.muted)).frame(false))
                        .on_hover_text(tr("Remplacer", "Replace"))
                        .clicked()
                    {
                        self.mode = if self.mode == Mode::Replace {
                            Mode::Find
                        } else {
                            Mode::Replace
                        };
                    }
                    let resp = ui.add(
                        TextEdit::singleline(&mut self.query)
                            .hint_text(tr("Rechercher", "Find"))
                            .desired_width(260.0),
                    );
                    self.take_focus(&resp);
                    if resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                        let back = ui.input(|i| i.modifiers.shift);
                        self.step(doc, !back);
                        resp.request_focus();
                    }
                    option(
                        ui,
                        &mut self.opt.case_sensitive,
                        "Aa",
                        tr("Respecter la casse", "Match case"),
                    );
                    option(
                        ui,
                        &mut self.opt.whole_word,
                        "ab|",
                        tr("Mot entier", "Whole word"),
                    );

                    let selected = (doc.sel.start(), doc.sel.end());
                    let matches = self.matches(doc);
                    let n = matches.len();
                    let at = matches.iter().position(|m| *m == selected);
                    let count = match (n, at) {
                        _ if self.query.is_empty() => String::new(),
                        (0, _) => tr("Aucun résultat", "No results").to_owned(),
                        (n, Some(i)) if n >= MAX_MATCHES => tf!("{} sur {n}+", "{} of {n}+", i + 1),
                        (n, Some(i)) => tf!("{} sur {n}", "{} of {n}", i + 1),
                        (n, None) => tf!("{n} résultat(s)", "{n} result(s)"),
                    };
                    ui.label(
                        RichText::new(count).color(if n == 0 && !self.query.is_empty() {
                            c.error
                        } else {
                            c.muted
                        }),
                    );
                    if theme::icon_button(
                        ui,
                        Icon::ArrowUp,
                        tr("Précédent (Maj+Entrée)", "Previous (Shift+Enter)"),
                    )
                    .clicked()
                    {
                        self.step(doc, false);
                    }
                    if theme::icon_button(
                        ui,
                        Icon::ArrowDown,
                        tr("Suivant (Entrée)", "Next (Enter)"),
                    )
                    .clicked()
                    {
                        self.step(doc, true);
                    }
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if theme::icon_button(ui, Icon::X, tr("Fermer (Échap)", "Close (Esc)"))
                        .clicked()
                    {
                        close = true;
                    }
                });
            });
            if self.mode == Mode::Replace {
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.add_space(26.0);
                    ui.add_enabled(
                        !read_only,
                        TextEdit::singleline(&mut self.replacement)
                            .hint_text(tr("Remplacer par", "Replace with"))
                            .desired_width(260.0),
                    );
                    if ui
                        .add_enabled(!read_only, Button::new(tr("Remplacer", "Replace")))
                        .clicked()
                    {
                        self.replace_one(doc);
                    }
                    if ui
                        .add_enabled(!read_only, Button::new(tr("Tout remplacer", "Replace all")))
                        .clicked()
                    {
                        replaced = Some(self.replace_all(doc));
                    }
                    if let Some(n) = replaced {
                        ui.label(theme::muted(tf!("{n} remplacé(s)", "{n} replaced")));
                    }
                });
            }
        });
        if ui.input(|i| i.key_pressed(Key::Escape)) && ui.memory(|m| m.focused().is_some()) {
            close = true;
        }
        if close {
            self.open = false;
            Outcome::Closed
        } else {
            Outcome::Stay
        }
    }

    fn take_focus(&mut self, resp: &egui::Response) {
        if std::mem::take(&mut self.focus) {
            resp.request_focus();
        }
    }
}

/// A small toggle button for a search option.
fn option(ui: &mut Ui, on: &mut bool, label: &str, tip: &str) {
    let c = pal();
    let text = RichText::new(label)
        .monospace()
        .color(if *on { c.on_accent } else { c.muted });
    let resp = ui
        .add(
            Button::new(text)
                .fill(if *on { c.accent } else { c.fill })
                .min_size(vec2(32.0, 28.0)),
        )
        .on_hover_text(tip);
    if resp.clicked() {
        *on = !*on;
    }
}
