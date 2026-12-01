//! "Search in folder" (Ctrl+Shift+F): a tab that searches every file of the open folder
//! on a worker thread and lists the matching lines, grouped by file. A click opens the
//! file with the match selected.

use crate::app::App;
use crate::find::{self, Options};
use crate::i18n::tr;
use crate::icons;
use crate::tf;
use crate::theme::{self, pal};
use eframe::egui::{self, Key, RichText, ScrollArea, Sense, TextEdit, Ui, text::LayoutJob};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, channel};

/// Files larger than this are skipped (minified bundles, data dumps).
const MAX_FILE_BYTES: u64 = 4 * 1024 * 1024;
/// The search stops after this many matching lines.
const MAX_HITS: usize = 5_000;
/// A preview line is cut to this many chars around the match.
const PREVIEW: usize = 160;

#[derive(Clone, Debug)]
pub struct Hit {
    /// 0-based line and char columns of the match in it.
    pub line: usize,
    pub start: usize,
    pub end: usize,
    /// The line, trimmed, and where the match is in that text.
    pub preview: String,
    pub preview_match: (usize, usize),
}

#[derive(Clone, Debug)]
pub struct FileHits {
    pub rel: PathBuf,
    pub hits: Vec<Hit>,
}

struct Done {
    files: Vec<FileHits>,
    searched: usize,
    truncated: bool,
}

#[derive(Default)]
pub struct Search {
    pub query: String,
    pub opt: Options,
    focus: bool,
    running: Option<(Arc<AtomicBool>, Receiver<Done>)>,
    results: Option<Done>,
    /// The query and options the results are for.
    searched: Option<(String, Options)>,
}

impl Search {
    /// Open with the keyboard in the field (and the editor's selection as query).
    pub fn focus(&mut self, selection: Option<String>) {
        self.focus = true;
        if let Some(text) = selection.filter(|t| !t.is_empty() && !t.contains('\n')) {
            self.query = text;
        }
    }

    fn start(&mut self, root: PathBuf, files: Arc<Vec<PathBuf>>, ctx: &egui::Context) {
        if let Some((cancel, _)) = self.running.take() {
            cancel.store(true, Ordering::Relaxed);
        }
        if self.query.is_empty() {
            self.results = None;
            self.searched = None;
            return;
        }
        let (query, opt) = (self.query.clone(), self.opt);
        self.searched = Some((query.clone(), opt));
        let cancel = Arc::new(AtomicBool::new(false));
        let (tx, rx) = channel();
        let stop = cancel.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let done = search(&root, &files, &query, opt, &stop);
            if !stop.load(Ordering::Relaxed) {
                let _ = tx.send(done);
                ctx.request_repaint();
            }
        });
        self.running = Some((cancel, rx));
    }

    fn poll(&mut self) {
        if let Some((_, rx)) = &self.running
            && let Ok(done) = rx.try_recv()
        {
            self.results = Some(done);
            self.running = None;
        }
    }
}

fn search(root: &Path, files: &[PathBuf], query: &str, opt: Options, stop: &AtomicBool) -> Done {
    let mut out = Vec::new();
    let mut total = 0;
    let mut searched = 0;
    for rel in files {
        if stop.load(Ordering::Relaxed) || total >= MAX_HITS {
            break;
        }
        let path = root.join(rel);
        if std::fs::metadata(&path).map_or(true, |m| m.len() > MAX_FILE_BYTES) {
            continue;
        }
        let Ok(bytes) = std::fs::read(&path) else {
            continue;
        };
        if bytes[..bytes.len().min(8192)].contains(&0) {
            continue; // binary
        }
        searched += 1;
        let text = String::from_utf8_lossy(&bytes);
        let mut hits = Vec::new();
        for (line, content) in text.lines().enumerate() {
            for (start, end) in find::find_all(content, query, opt, 50) {
                hits.push(preview(line, content, start, end));
                total += 1;
                if total >= MAX_HITS {
                    break;
                }
            }
            if total >= MAX_HITS {
                break;
            }
        }
        if !hits.is_empty() {
            out.push(FileHits {
                rel: rel.clone(),
                hits,
            });
        }
    }
    out.sort_by(|a, b| a.rel.cmp(&b.rel));
    Done {
        files: out,
        searched,
        truncated: total >= MAX_HITS,
    }
}

/// The line around the match, without its indentation, cut to [`PREVIEW`] chars.
fn preview(line: usize, content: &str, start: usize, end: usize) -> Hit {
    let chars: Vec<char> = content.chars().collect();
    let indent = chars
        .iter()
        .take_while(|c| c.is_whitespace())
        .count()
        .min(start);
    let from = indent.max(start.saturating_sub(PREVIEW / 3));
    let to = chars.len().min(from + PREVIEW).max(end);
    let preview: String = chars[from..to].iter().collect();
    Hit {
        line,
        start,
        end,
        preview: preview.trim_end().to_owned(),
        preview_match: (start - from, end - from),
    }
}

/// The Search tab.
pub fn show(app: &mut App, ui: &mut Ui) {
    let c = pal();
    let ctx = ui.ctx().clone();
    app.search.poll();
    let mut run = false;
    let mut open: Option<(PathBuf, Hit)> = None;

    egui::Frame::new().inner_margin(egui::Margin::same(24)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(theme::title(tr("Rechercher dans le dossier", "Search in folder")));
        ui.add_space(12.0);
        let Some(ws) = app.workspace.as_mut() else {
            ui.label(theme::muted(tr(
                "Ouvrez un dossier pour chercher dans ses fichiers.",
                "Open a folder to search its files.",
            )));
            return;
        };
        let s = &mut app.search;
        ui.horizontal(|ui| {
            let resp = ui.add(
                TextEdit::singleline(&mut s.query)
                    .hint_text(tr("Texte à chercher", "Text to find"))
                    .desired_width(360.0),
            );
            if std::mem::take(&mut s.focus) {
                resp.request_focus();
            }
            if resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                run = true;
            }
            run |= ui.checkbox(&mut s.opt.case_sensitive, tr("Respecter la casse", "Match case")).changed();
            run |= ui.checkbox(&mut s.opt.whole_word, tr("Mot entier", "Whole word")).changed();
            run |= theme::primary_button(ui, tr("Rechercher", "Search")).clicked();
        });
        let files = ws.file_index(&ctx);
        if run {
            match files.clone() {
                Some(files) => s.start(ws.root.clone(), files, &ctx),
                None => s.results = None,
            }
        }
        ui.add_space(8.0);
        if files.is_none() {
            ui.label(theme::muted(tr("Liste des fichiers en cours…", "Listing the files…")));
            if run {
                ctx.request_repaint_after(std::time::Duration::from_millis(200));
            }
            return;
        }
        if s.running.is_some() {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(theme::muted(tr("Recherche…", "Searching…")));
            });
            return;
        }
        let Some(done) = &s.results else {
            ui.label(theme::muted(tr(
                "Entrée lance la recherche dans tous les fichiers du dossier (sauf les dossiers générés et les fichiers binaires).",
                "Enter searches every file of the folder (except generated folders and binary files).",
            )));
            return;
        };
        let hits: usize = done.files.iter().map(|f| f.hits.len()).sum();
        let (n, searched) = (done.files.len(), done.searched);
        let summary = if hits == 0 {
            tf!("Aucun résultat dans {searched} fichiers.", "No results in {searched} files.")
        } else {
            tf!(
                "{hits} résultat(s) dans {n} fichier(s) sur {searched}.",
                "{hits} result(s) in {n} of {searched} files."
            )
        };
        ui.label(theme::muted(summary));
        if done.truncated {
            ui.label(RichText::new(tf!(
                "Arrêté à {MAX_HITS} résultats : précisez la recherche.",
                "Stopped at {MAX_HITS} results: narrow the search."
            )).color(c.error));
        }
        ui.add_space(8.0);
        ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            for file in &done.files {
                let name = file.rel.display().to_string();
                let icon = icons::for_file(&name);
                ui.horizontal(|ui| {
                    ui.label(theme::icon(icon.glyph, 14.0, c.muted));
                    ui.label(RichText::new(&name).color(c.text).strong());
                    ui.label(theme::muted(file.hits.len().to_string()));
                });
                for hit in &file.hits {
                    let mut job = LayoutJob::default();
                    let mono = egui::FontId::monospace(13.0);
                    let fmt = |color| egui::TextFormat::simple(mono.clone(), color);
                    job.append(&format!("{:>5}  ", hit.line + 1), 0.0, fmt(c.muted));
                    let chars: Vec<char> = hit.preview.chars().collect();
                    let (a, b) = (hit.preview_match.0.min(chars.len()), hit.preview_match.1.min(chars.len()));
                    job.append(&chars[..a].iter().collect::<String>(), 0.0, fmt(c.body));
                    let mut strong = fmt(c.text);
                    strong.background = c.selected;
                    job.append(&chars[a..b].iter().collect::<String>(), 0.0, strong);
                    job.append(&chars[b..].iter().collect::<String>(), 0.0, fmt(c.body));
                    let resp = ui
                        .add(egui::Label::new(job).sense(Sense::click()).truncate())
                        .on_hover_cursor(egui::CursorIcon::PointingHand);
                    if resp.clicked() {
                        open = Some((file.rel.clone(), hit.clone()));
                    }
                }
                ui.add_space(6.0);
            }
        });
    });
    if let Some((rel, hit)) = open
        && let Some(root) = app.workspace.as_ref().map(|w| w.root.clone())
    {
        app.open_at(&root.join(rel), hit.line, hit.start, hit.end);
    }
}
