//! The command palette, under the title bar (as VS Code's command center).
//!
//! - `Ctrl+Shift+P` / `F1`, or `>` typed in the search box: commands and settings,
//!   found by name; Enter runs a command or opens the setting on the Settings page.
//! - `Ctrl+P`, or a click on the search box in the title bar: the folder's files.
//!
//! Matching is fuzzy (the typed letters in order), with matched letters highlighted.

use crate::commands::{self, Command, Keymap};
use crate::i18n::tr;
use crate::motion;
use crate::settings;
use crate::theme::{self, pal};
use crate::workspace::Workspace;
use eframe::egui::{
    self, Align2, CornerRadius, FontId, Id, Key, Modifiers, Rect, Sense, Stroke, StrokeKind,
    TextFormat, pos2, text::LayoutJob, vec2,
};
use lucide_icons::Icon;
use std::path::PathBuf;

const WIDTH: f32 = 620.0;
const ROW: f32 = 32.0;
const ROWS: usize = 12;

pub enum Action {
    Run(Command),
    OpenSetting(settings::Key),
    OpenFile(PathBuf),
}

#[derive(Clone)]
enum Entry {
    Command(Command),
    Setting(settings::Key),
    File(PathBuf),
}

#[derive(Default)]
pub struct Palette {
    pub open: bool,
    pub query: String,
    selected: usize,
    opened_at: f64,
    /// Frame it opened in: the click that opened it must not close it.
    opened_frame: u64,
    focus: bool,
}

impl Palette {
    /// Open with `">"` for commands, `""` for files.
    pub fn open_with(&mut self, ctx: &egui::Context, query: &str) {
        self.open = true;
        self.query = query.to_owned();
        self.selected = 0;
        self.opened_at = ctx.input(|i| i.time);
        self.opened_frame = ctx.cumulative_frame_nr();
        self.focus = true;
    }

    pub fn close(&mut self) {
        self.open = false;
    }

    /// Draw the palette (if open) below `top`, centred on `center_x`.
    pub fn show(
        &mut self,
        ctx: &egui::Context,
        keymap: &Keymap,
        ws: Option<&mut Workspace>,
        center_x: f32,
        top: f32,
    ) -> Option<Action> {
        if !self.open {
            return None;
        }
        let c = pal();
        let commands_mode = self.query.starts_with('>');
        let needle = self.query.trim_start_matches('>').trim().to_owned();

        // Entries matching the query, best first.
        let mut found: Vec<(i32, Entry, String, String, Vec<usize>)> = Vec::new();
        let mut indexing = false;
        if commands_mode {
            for info in commands::ALL {
                if let Some((score, shown, hits)) =
                    fuzzy_titled(&needle, info.category.title(), info.title())
                {
                    found.push((
                        score + 5,
                        Entry::Command(info.command),
                        shown,
                        keymap.label(info.command),
                        hits,
                    ));
                }
            }
            for info in settings::ALL {
                if let Some((score, shown, hits)) =
                    fuzzy_titled(&needle, tr("Réglages", "Settings"), info.title())
                {
                    found.push((
                        score,
                        Entry::Setting(info.key),
                        shown,
                        info.section.title().to_owned(),
                        hits,
                    ));
                }
            }
        } else if let Some(ws) = ws {
            match ws.file_index(ctx) {
                Some(files) => {
                    for rel in files.iter() {
                        let path = rel.to_string_lossy().replace('\\', "/");
                        if let Some((score, hits)) = fuzzy_path(&needle, &path) {
                            found.push((
                                score,
                                Entry::File(rel.clone()),
                                path,
                                String::new(),
                                hits,
                            ));
                            if needle.is_empty() && found.len() >= 200 {
                                break;
                            }
                        }
                    }
                }
                None => indexing = true,
            }
        }
        found.sort_by(|a, b| b.0.cmp(&a.0).then(a.2.len().cmp(&b.2.len())));
        found.truncate(500);
        if self.selected >= found.len() {
            self.selected = found.len().saturating_sub(1);
        }

        // Keys: arrows choose, Enter runs, Escape closes (taken before the text field).
        let (down, up, enter, escape) = ctx.input_mut(|i| {
            (
                i.consume_key(Modifiers::NONE, Key::ArrowDown),
                i.consume_key(Modifiers::NONE, Key::ArrowUp),
                i.consume_key(Modifiers::NONE, Key::Enter),
                i.consume_key(Modifiers::NONE, Key::Escape),
            )
        });
        let n = found.len();
        if n > 0 {
            if down {
                self.selected = (self.selected + 1) % n;
            }
            if up {
                self.selected = (self.selected + n - 1) % n;
            }
        }
        if escape {
            self.close();
            return None;
        }
        let mut chosen = enter.then_some(self.selected).filter(|&i| i < n);

        let enter_t = motion::entering(ctx, self.opened_at, 0.0, motion::PANEL);
        let shown = n.min(ROWS);
        let list_h = if n == 0 { ROW } else { shown as f32 * ROW };
        let height = 8.0 + 36.0 + 8.0 + list_h + 8.0;
        let width = WIDTH.min(ctx.content_rect().width() - 32.0);
        let rect = Rect::from_min_size(
            pos2(center_x - width / 2.0, top + 6.0 - (1.0 - enter_t) * 6.0),
            vec2(width, height),
        );

        // First visible row, keeping the selection in view.
        let first_id = Id::unique("codix-palette-first");
        let mut first: usize = ctx.data_mut(|d| *d.get_temp_mut_or_insert_with(first_id, || 0));
        if self.selected < first {
            first = self.selected;
        } else if self.selected >= first + shown {
            first = self.selected + 1 - shown;
        }
        first = first.min(n.saturating_sub(shown));
        ctx.data_mut(|d| d.insert_temp(first_id, first));

        let mut close = false;
        egui::Area::new(Id::unique("codix-palette"))
            .order(egui::Order::Foreground)
            .fixed_pos(rect.min)
            .show(ctx, |ui| {
                ui.multiply_opacity(enter_t);
                let p = ui.painter().clone();
                p.rect_filled(rect, CornerRadius::same(12), c.panel);
                p.rect_stroke(
                    rect,
                    CornerRadius::same(12),
                    Stroke::new(1.0, c.hairline),
                    StrokeKind::Inside,
                );

                // Search field (Dusk input: no border, translucent fill, focus ring).
                let field =
                    Rect::from_min_size(rect.min + vec2(8.0, 8.0), vec2(width - 16.0, 36.0));
                p.rect_filled(field, CornerRadius::same(8), c.fill_hover);
                p.text(
                    pos2(field.left() + 16.0, field.center().y),
                    Align2::CENTER_CENTER,
                    if commands_mode {
                        Icon::ChevronRight
                    } else {
                        Icon::Search
                    }
                    .unicode(),
                    FontId::new(14.0, theme::icons()),
                    c.muted,
                );
                let hint = if commands_mode {
                    tr("Commande ou réglage…", "Command or setting…")
                } else {
                    tr(
                        "Nom de fichier… (> pour les commandes et réglages)",
                        "File name… (> for commands and settings)",
                    )
                };
                let edit = ui.put(
                    field
                        .shrink2(vec2(14.0, 6.0))
                        .with_min_x(field.left() + 30.0),
                    egui::TextEdit::singleline(&mut self.query)
                        .frame(egui::Frame::NONE)
                        .hint_text(hint)
                        .font(FontId::new(14.0, egui::FontFamily::Proportional))
                        .text_color(c.text),
                );
                if std::mem::take(&mut self.focus) {
                    edit.request_focus();
                }
                if edit.changed() {
                    self.selected = 0;
                }
                if edit.has_focus() {
                    p.rect_stroke(
                        field,
                        CornerRadius::same(8),
                        Stroke::new(2.0, c.ring),
                        StrokeKind::Outside,
                    );
                }

                let list_top = field.bottom() + 8.0;
                if n == 0 {
                    let msg = if indexing {
                        tr("Liste des fichiers en cours…", "Listing files…")
                    } else if !commands_mode && needle.is_empty() {
                        tr(
                            "Ouvrez un dossier, ou tapez > pour les commandes.",
                            "Open a folder, or type > for commands.",
                        )
                    } else {
                        tr("Aucun résultat", "No results")
                    };
                    p.text(
                        pos2(rect.left() + 20.0, list_top + ROW / 2.0),
                        Align2::LEFT_CENTER,
                        msg,
                        FontId::new(13.0, egui::FontFamily::Proportional),
                        c.muted,
                    );
                }
                for (row_i, (_, entry, title, right, hits)) in
                    found.iter().enumerate().skip(first).take(shown)
                {
                    let row = Rect::from_min_size(
                        pos2(rect.left() + 8.0, list_top + (row_i - first) as f32 * ROW),
                        vec2(width - 16.0, ROW),
                    );
                    let resp = ui.interact(
                        row,
                        Id::unique(("codix-palette-row", row_i)),
                        Sense::click(),
                    );
                    if resp.hovered() && ui.input(|i| i.pointer.delta() != egui::Vec2::ZERO) {
                        self.selected = row_i;
                    }
                    if row_i == self.selected {
                        p.rect_filled(row, CornerRadius::same(8), c.selected);
                    }
                    let (glyph, color) = match entry {
                        Entry::Command(_) => (Icon::SquareTerminal, c.muted),
                        Entry::Setting(_) => (Icon::Settings, c.muted),
                        Entry::File(rel) => {
                            let icon = crate::icons::for_file(
                                &rel.file_name().unwrap_or_default().to_string_lossy(),
                            );
                            (icon.glyph, icon.color())
                        }
                    };
                    p.text(
                        pos2(row.left() + 16.0, row.center().y),
                        Align2::CENTER_CENTER,
                        glyph.unicode(),
                        FontId::new(15.0, theme::icons()),
                        color,
                    );
                    let galley = p.layout_job(highlighted(title, hits));
                    let text_clip = Rect::from_min_max(
                        pos2(row.left() + 34.0, row.top()),
                        pos2(row.right() - 150.0_f32.min(row.width() / 3.0), row.bottom()),
                    );
                    p.with_clip_rect(text_clip).galley(
                        pos2(text_clip.left(), row.center().y - galley.size().y / 2.0),
                        galley,
                        c.text,
                    );
                    if !right.is_empty() {
                        p.text(
                            pos2(row.right() - 12.0, row.center().y),
                            Align2::RIGHT_CENTER,
                            right,
                            FontId::new(12.0, theme::medium()),
                            c.muted,
                        );
                    }
                    if resp.clicked() {
                        chosen = Some(row_i);
                    }
                }
                // A click elsewhere closes the palette (not the click that opened it).
                if ui.input(|i| i.pointer.any_pressed())
                    && ctx.cumulative_frame_nr() > self.opened_frame
                    && let Some(pos) = ui.input(|i| i.pointer.interact_pos())
                    && !rect.contains(pos)
                {
                    close = true;
                }
            });
        if close {
            self.close();
            return None;
        }
        let entry = found.into_iter().nth(chosen?)?.1;
        self.close();
        Some(match entry {
            Entry::Command(c) => Action::Run(c),
            Entry::Setting(k) => Action::OpenSetting(k),
            Entry::File(p) => Action::OpenFile(p),
        })
    }
}

/// Text with the matched chars in the accent colour (bold-ish via the medium font).
fn highlighted(text: &str, hits: &[usize]) -> LayoutJob {
    let c = pal();
    let normal = TextFormat::simple(FontId::new(14.0, egui::FontFamily::Proportional), c.text);
    let hit = TextFormat::simple(
        FontId::new(14.0, theme::semibold()),
        if c.dark { c.link } else { c.accent },
    );
    let mut job = LayoutJob::default();
    for (i, ch) in text.chars().enumerate() {
        let fmt = if hits.contains(&i) {
            hit.clone()
        } else {
            normal.clone()
        };
        job.append(&ch.to_string(), 0.0, fmt);
    }
    job.wrap.max_rows = 1;
    job
}

/// Lower case without accents, one char for one char (so indices stay valid):
/// "Réglages" and "reglages" match.
fn fold(c: char) -> char {
    let c = c.to_lowercase().next().unwrap_or(c);
    match c {
        'à' | 'â' | 'ä' | 'á' | 'ã' => 'a',
        'é' | 'è' | 'ê' | 'ë' => 'e',
        'î' | 'ï' | 'í' => 'i',
        'ô' | 'ö' | 'ó' | 'õ' => 'o',
        'ù' | 'û' | 'ü' | 'ú' => 'u',
        'ç' => 'c',
        'ñ' => 'n',
        _ => c,
    }
}

fn word_start(hay: &[char], i: usize) -> bool {
    i == 0 || matches!(hay[i - 1], ' ' | '/' | '_' | '-' | '.' | ':' | '\'')
}

/// How well `needle` matches `text` (ignoring case and accents), and the matched char
/// indices. The typed text in one piece ranks first (better at the start of a word,
/// better earlier), then the typed chars in order with bonuses for runs and word starts.
pub fn fuzzy(needle: &str, text: &str) -> Option<(i32, Vec<usize>)> {
    let n: Vec<char> = needle.chars().filter(|c| *c != ' ').map(fold).collect();
    if n.is_empty() {
        return Some((0, Vec::new()));
    }
    let hay: Vec<char> = text.chars().map(fold).collect();
    let length_penalty = hay.len() as i32 / 4;

    // In one piece: best occurrence.
    let best = (0..hay.len().saturating_sub(n.len() - 1))
        .filter(|&i| hay[i..i + n.len()] == n[..])
        .max_by_key(|&i| i32::from(word_start(&hay, i)) * 500 - i as i32);
    if let Some(i) = best {
        let score = 1000 + i32::from(word_start(&hay, i)) * 500 - i as i32 - length_penalty;
        return Some((score, (i..i + n.len()).collect()));
    }

    // In order.
    let mut hits = Vec::new();
    let mut score = 0;
    let mut at = 0;
    let mut last: Option<usize> = None;
    for &c in &n {
        let i = (at..hay.len()).find(|&i| hay[i] == c)?;
        score += 1;
        if last.is_some_and(|l| l + 1 == i) {
            score += 5;
        }
        if word_start(&hay, i) {
            score += 8;
        }
        hits.push(i);
        last = Some(i);
        at = i + 1;
    }
    Some((score * 10 - length_penalty, hits))
}

/// Match an entry shown as "prefix : title" on its title first (the prefix only when the
/// title alone does not match, ranked lower). Hits are in the shown text.
fn fuzzy_titled(needle: &str, prefix: &str, title: &str) -> Option<(i32, String, Vec<usize>)> {
    let shown = format!("{prefix} : {title}");
    let offset = prefix.chars().count() + 3;
    if let Some((score, hits)) = fuzzy(needle, title) {
        return Some((score, shown, hits.into_iter().map(|h| h + offset).collect()));
    }
    let (score, hits) = fuzzy(needle, &shown)?;
    Some((score - 300, shown, hits))
}

/// Fuzzy match on a path, preferring matches in the file name.
fn fuzzy_path(needle: &str, path: &str) -> Option<(i32, Vec<usize>)> {
    let (mut score, hits) = fuzzy(needle, path)?;
    let name_start = path.rfind('/').map_or(0, |i| path[..=i].chars().count());
    score += hits.iter().filter(|&&h| h >= name_start).count() as i32 * 6;
    Some((score, hits))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fuzzy_matches_letters_in_order() {
        assert!(fuzzy("opf", "Fichier : Ouvrir un dossier").is_none());
        let (_, hits) = fuzzy("ouv", "Fichier : Ouvrir un dossier").unwrap();
        assert_eq!(hits, [10, 11, 12]);
        assert!(fuzzy("xyz", "Settings").is_none());
    }

    #[test]
    fn a_word_typed_in_one_piece_ranks_first_and_accents_do_not_matter() {
        let wrap = fuzzy_titled("ret", "Réglages", "Retour à la ligne automatique").unwrap();
        let theme =
            fuzzy_titled("ret", "Réglages", "Thème").unwrap_or((i32::MIN, String::new(), vec![]));
        assert!(wrap.0 > theme.0);
        assert_eq!(wrap.2, [11, 12, 13], "highlights \"Ret\" after the prefix");
        assert!(fuzzy("reglages", "Réglages").is_some());
        assert!(
            fuzzy("theme", "Thème").unwrap().0
                > fuzzy("theme", "The terminal home").map_or(0, |m| m.0)
        );
    }

    #[test]
    fn word_starts_and_file_names_rank_higher() {
        let a = fuzzy_path("main", "src/main.rs").unwrap().0;
        let b = fuzzy_path("main", "docs/maintenance/index.md").unwrap().0;
        assert!(a > b);
        let s = fuzzy("ww", "Editor : Toggle word wrap").unwrap().0;
        let t = fuzzy("ww", "Window : swallow").unwrap().0;
        assert!(s > t);
    }
}
