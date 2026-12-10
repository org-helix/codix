//! Application state, window layout, commands, menus and saved preferences.
//!
//! Layout (as in VS Code): title bar on top (with the search box that opens the command
//! palette); the side panel, full height, on the left or the right; the terminal panel
//! under the editor; the tabs (files, Settings, Extensions) in the middle.
//!
//! Every action is a [`Command`]: the menus, the palette and the keyboard shortcuts
//! (rebindable on the Settings page) all run them through [`App::run`].

use crate::commands::{self, Command, Keymap};
use crate::editor::tabs::{self, TabAction};
use crate::editor::{Editor, Page, Tab, view};
use crate::extensions::{Extensions, format};
use crate::extensions_page::ExtensionsPage;
use crate::i18n::{self, Lang, tr};
use crate::palette::{self, Palette};
use crate::settings::{self, Settings};
use crate::settings_page::SettingsPage;
use crate::sidebar::{self, Action, Side, Sidebar};
use crate::terminal::{self, Terminals};
use crate::workspace::Workspace;
use crate::{extensions_page, motion, settings_page, tf, theme, titlebar, welcome};
use eframe::egui::{
    self, Align, Align2, CentralPanel, CornerRadius, Frame, Id, Key, Layout, Margin, Panel, Rect,
    RichText, Ui, UiBuilder, ViewportCommand, pos2, vec2,
};
use lucide_icons::Icon;
use std::path::{Path, PathBuf};
use std::sync::mpsc::Receiver;

const PREFS_KEY: &str = "codix-prefs";
const SETTINGS_KEY: &str = "codix-settings";
const MAX_RECENT: usize = 8;
const TERMINAL_BAR: f32 = 36.0;
const TAB_BAR: f32 = tabs::HEIGHT + 6.0;
const TOAST_SECONDS: f64 = 4.0;

/// A name to type, or a deletion to confirm (side panel and File menu).
#[derive(Clone, Debug)]
pub enum Prompt {
    NewFile { dir: PathBuf, name: String },
    NewFolder { dir: PathBuf, name: String },
    Rename { path: PathBuf, name: String },
    Delete { path: PathBuf },
}

/// An action that waits for the user to decide about unsaved changes.
#[derive(Clone, Debug)]
enum Pending {
    CloseTab(usize),
    OpenFolder(PathBuf),
    CloseFolder,
    Quit,
}

struct Toast {
    text: String,
    error: bool,
    at: f64,
}

type FormatResult = Result<Option<(String, format::By)>, String>;

/// Formatting running on a worker thread.
struct FormatJob {
    /// Document (its serial) and the text version that was sent.
    serial: u64,
    version: u64,
    save_after: bool,
    rx: Receiver<FormatResult>,
}

pub struct App {
    pub workspace: Option<Workspace>,
    pub editor: Editor,
    pub terminals: Terminals,
    pub sidebar: Sidebar,
    pub dark: bool,
    pub settings: Settings,
    /// Settings in effect (to apply changes once, when they happen).
    applied: Option<Settings>,
    pub keymap: Keymap,
    pub extensions: Extensions,
    pub palette: Palette,
    /// The find / replace / go to line bar above the editor.
    pub find: crate::findbar::FindBar,
    /// The Search tab.
    pub search: crate::search::Search,
    prompt: Option<Prompt>,
    prompt_error: Option<String>,
    pub settings_page: SettingsPage,
    pub ext_page: ExtensionsPage,
    pub recent: Vec<PathBuf>,
    toast: Option<Toast>,
    pending: Option<Pending>,
    formats: Vec<FormatJob>,
    /// Ctrl+Space: open the suggestions on the next editor frame.
    suggest_now: bool,
    allow_close: bool,
    last_title: String,
    /// Give the keyboard focus to this widget on the next frame.
    focus_next: Option<Id>,
    /// Put the cursor in the search field of the Settings or Extensions page.
    pub focus_page_search: bool,
    /// Auto save: the edits last seen (sum of dirty versions) and when to save them.
    auto_save: (u64, Option<f64>),
    now: f64,
}

/// A name typed in the new / rename prompt. `nested` allows `folder/name`, never `..`
/// nor an absolute path: the file stays inside the folder it is created in.
fn valid_name(name: &str, nested: bool) -> bool {
    let name = name.trim();
    if !nested && name.contains(['/', '\\']) {
        return false;
    }
    name.split(['/', '\\'])
        .all(|part| !part.trim().is_empty() && part != "." && part != "..")
}

pub fn editor_id(path: &Path) -> Id {
    Id::unique(("codix-editor", path))
}

pub fn terminal_id(session: u64) -> Id {
    Id::unique(("codix-terminal", session))
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, open: Option<PathBuf>) -> Self {
        let ctx = &cc.egui_ctx;
        let stored: Option<Prefs> = cc.storage.and_then(|s| eframe::get_value(s, PREFS_KEY));
        let first_launch = stored.is_none();
        let mut prefs = stored.unwrap_or_default();
        if first_launch {
            prefs.lang = i18n::system_lang();
        }
        let mut settings: Settings = cc
            .storage
            .and_then(|s| eframe::get_value(s, SETTINGS_KEY))
            .unwrap_or_else(|| Settings {
                // The animation choice used to live with the preferences.
                animations: prefs.animations,
                ..Settings::default()
            });
        settings.sanitize();
        i18n::set_lang(prefs.lang);
        // codix zooms through its own shortcuts and setting.
        ctx.options_mut(|o| o.zoom_with_keyboard = false);
        theme::install(ctx, prefs.dark);
        let extensions = Extensions::load(&settings);
        let mut app = Self {
            workspace: None,
            editor: Editor::default(),
            terminals: Terminals::default(),
            sidebar: Sidebar::new(prefs.side, prefs.sidebar_visible),
            dark: prefs.dark,
            keymap: Keymap::new(&settings.keybindings),
            applied: None,
            extensions,
            settings,
            palette: Palette::default(),
            find: Default::default(),
            search: Default::default(),
            prompt: None,
            prompt_error: None,
            settings_page: SettingsPage::default(),
            ext_page: ExtensionsPage::default(),
            recent: prefs.recent.into_iter().filter(|p| p.is_dir()).collect(),
            toast: None,
            pending: None,
            formats: Vec::new(),
            suggest_now: false,
            allow_close: false,
            last_title: String::new(),
            auto_save: (0, None),
            focus_page_search: false,
            focus_next: None,
            now: 0.0,
        };
        app.apply_settings(ctx);
        match open {
            Some(path) => app.open_path(path, ctx),
            None => {
                if app.settings.restore_folder
                    && let Some(last) = prefs.last_folder.filter(|p| p.is_dir())
                {
                    app.set_workspace(last, ctx);
                }
            }
        }
        app
    }

    /// Put the settings into effect when they changed (Settings page, palette, menus).
    fn apply_settings(&mut self, ctx: &egui::Context) {
        if self.applied.as_ref() == Some(&self.settings) {
            return;
        }
        self.settings.sanitize();
        theme::set_code_size(self.settings.font_size);
        motion::set_enabled(
            ctx,
            self.settings
                .animations
                .unwrap_or_else(motion::system_allows_motion),
        );
        theme::apply(ctx, self.dark);
        if ctx.zoom_factor() != self.settings.zoom {
            ctx.set_zoom_factor(self.settings.zoom);
        }
        self.keymap = Keymap::new(&self.settings.keybindings);
        self.extensions.apply(&self.settings);
        self.applied = Some(self.settings.clone());
    }

    // ── State helpers ──────────────────────────────────────────────────────

    /// Text centred in the title bar, and whether the active file is unsaved.
    pub fn title(&self) -> (String, bool) {
        let tab = self.editor.active();
        let dirty = tab.is_some_and(Tab::is_dirty);
        let text = match (tab, &self.workspace) {
            (Some(t), Some(ws)) => format!("{} — {}", t.title(), ws.name),
            (Some(t), None) => t.title().to_owned(),
            (None, Some(ws)) => ws.name.clone(),
            (None, None) => String::new(),
        };
        (text, dirty)
    }

    pub fn notify(&mut self, text: impl Into<String>, error: bool) {
        self.toast = Some(Toast {
            text: text.into(),
            error,
            at: self.now,
        });
    }

    pub fn set_language(&mut self, lang: Lang) {
        i18n::set_lang(lang);
    }

    pub fn set_dark(&mut self, ctx: &egui::Context, dark: bool) {
        self.dark = dark;
        theme::apply(ctx, dark);
    }

    fn active_is_markdown(&self) -> bool {
        self.editor
            .active_doc()
            .is_some_and(|d| d.language == Some("markdown"))
    }

    /// A link clicked in a Markdown preview: web links go to the browser, relative
    /// paths open the file in codix.
    fn follow_link(&mut self, ctx: &egui::Context, url: &str, from: &Path) {
        if url.contains("://") || url.starts_with("mailto:") {
            ctx.open_url(egui::OpenUrl::new_tab(url));
            return;
        }
        let file = url.split('#').next().unwrap_or("");
        if file.is_empty() {
            return; // shortcut: anchors within the page do not scroll the preview yet.
        }
        let path = from.parent().unwrap_or(Path::new("")).join(file);
        if path.is_file() {
            self.open_file(&path);
        } else {
            self.notify(
                tf!("Fichier introuvable : {file}", "File not found: {file}"),
                true,
            );
        }
    }

    fn focus_active(&mut self) {
        if let Some(doc) = self.editor.active_doc() {
            self.focus_next = Some(editor_id(&doc.path));
        }
    }

    pub fn open_folder_dialog(&mut self, ctx: &egui::Context) {
        let mut dialog = rfd::FileDialog::new().set_title(tr("Ouvrir un dossier", "Open folder"));
        if let Some(ws) = &self.workspace {
            dialog = dialog.set_directory(&ws.root);
        }
        if let Some(path) = dialog.pick_folder() {
            self.request(Pending::OpenFolder(path), ctx);
        }
    }

    pub fn open_recent(&mut self, path: PathBuf, ctx: &egui::Context) {
        self.request(Pending::OpenFolder(path), ctx);
    }

    /// Run an action now, or ask first when it would lose unsaved changes.
    fn request(&mut self, action: Pending, ctx: &egui::Context) {
        let dirty = match &action {
            Pending::CloseTab(i) => self.editor.tabs.get(*i).is_some_and(Tab::is_dirty),
            _ => self.editor.dirty_count() > 0,
        };
        if dirty {
            self.pending = Some(action);
        } else {
            self.perform(action, ctx);
        }
    }

    fn perform(&mut self, action: Pending, ctx: &egui::Context) {
        match action {
            Pending::CloseTab(i) => {
                self.editor.close(i);
                self.focus_active();
            }
            Pending::OpenFolder(path) => self.set_workspace(path, ctx),
            Pending::CloseFolder => {
                self.workspace = None;
                self.editor = Editor::default();
            }
            Pending::Quit => {
                self.allow_close = true;
                ctx.send_viewport_cmd(ViewportCommand::Close);
            }
        }
    }

    fn set_workspace(&mut self, path: PathBuf, ctx: &egui::Context) {
        self.editor = Editor::default();
        let ws = Workspace::open(path, ctx);
        self.recent.retain(|p| p != &ws.root);
        self.recent.insert(0, ws.root.clone());
        self.recent.truncate(MAX_RECENT);
        self.workspace = Some(ws);
        self.focus_next = Some(sidebar::focus_id());
    }

    /// A path from the command line or dropped on the window: a folder becomes the
    /// workspace; a file opens in a tab (with its folder as the workspace if none is
    /// open); a `.codixext` bundle is imported.
    pub fn open_path(&mut self, path: PathBuf, ctx: &egui::Context) {
        let path = std::path::absolute(&path).unwrap_or(path);
        if path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("codixext"))
        {
            self.import_extension(&path);
        } else if path.is_dir() {
            self.request(Pending::OpenFolder(path), ctx);
        } else if path.is_file() {
            if self.workspace.is_none()
                && let Some(parent) = path.parent()
            {
                self.set_workspace(parent.to_path_buf(), ctx);
            }
            self.open_file(&path);
        } else {
            let name = path.display().to_string();
            self.notify(tf!("Introuvable : {name}", "Not found: {name}"), true);
        }
    }

    fn open_file(&mut self, path: &Path) {
        match self.editor.open(path) {
            Ok(()) => {
                self.focus_next = Some(editor_id(path));
                if let Some(ws) = &mut self.workspace
                    && let Ok(rel) = path.strip_prefix(&ws.root)
                {
                    ws.reveal(rel);
                    self.sidebar.reveal_selected();
                }
            }
            Err(err) => {
                let name = path
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                self.notify(
                    tf!(
                        "Impossible d'ouvrir {name} : {err}",
                        "Cannot open {name}: {err}"
                    ),
                    true,
                );
            }
        }
    }

    /// Open a file and select `start..end` (char columns) on `line` (0-based).
    pub fn open_at(&mut self, path: &Path, line: usize, start: usize, end: usize) {
        self.open_file(path);
        if let Some(doc) = self.editor.active_doc_mut()
            && doc.path == path
        {
            let line = line.min(doc.line_count().saturating_sub(1));
            let len = doc.line_len(line);
            let (a, b) = (doc.pos(line, start.min(len)), doc.pos(line, end.min(len)));
            doc.move_to(a, false);
            doc.move_to(b, true);
        }
    }

    // ── New, rename, delete ────────────────────────────────────────────────

    /// Run what the prompt asked for. Returns an error to show, or None when done.
    fn apply_prompt(&mut self, prompt: &Prompt) -> Result<(), String> {
        let check = |name: &str, nested: bool| -> Result<(), String> {
            if valid_name(name, nested) {
                Ok(())
            } else if nested {
                Err(tr(
                    "Saisissez un nom, ou dossier/nom.",
                    "Type a name, or folder/name.",
                )
                .to_owned())
            } else {
                Err(tr(
                    "Saisissez un nom, sans / ni \\.",
                    "Type a name, without / or \\.",
                )
                .to_owned())
            }
        };
        let exists = |p: &Path| {
            let name = file_name(p);
            tf!("{name} existe déjà.", "{name} already exists.")
        };
        match prompt {
            Prompt::NewFile { dir, name } => {
                check(name, true)?;
                let path = dir.join(name.trim());
                if path.exists() {
                    return Err(exists(&path));
                }
                if let Some(parent) = path.parent() {
                    std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
                }
                std::fs::File::create_new(&path).map_err(|e| e.to_string())?;
                self.refresh_tree();
                self.open_file(&path);
            }
            Prompt::NewFolder { dir, name } => {
                check(name, true)?;
                let path = dir.join(name.trim());
                if path.exists() {
                    return Err(exists(&path));
                }
                std::fs::create_dir_all(&path).map_err(|e| e.to_string())?;
                self.refresh_tree();
            }
            Prompt::Rename { path, name } => {
                check(name, false)?;
                let to = path.with_file_name(name.trim());
                if to == *path {
                    return Ok(());
                }
                // A case-only rename is the same file on Windows and macOS, but two files on
                // Linux: only let it through when both names lead to the same file.
                let same = to.to_string_lossy().to_lowercase()
                    == path.to_string_lossy().to_lowercase()
                    && std::fs::canonicalize(&to).ok() == std::fs::canonicalize(path).ok();
                if to.exists() && !same {
                    return Err(exists(&to));
                }
                std::fs::rename(path, &to).map_err(|e| e.to_string())?;
                // Open tabs follow the file, or the files inside the folder.
                for doc in self.editor.docs_mut() {
                    if let Ok(rest) = doc.path.strip_prefix(path) {
                        let moved = if rest.as_os_str().is_empty() {
                            to.clone()
                        } else {
                            to.join(rest)
                        };
                        doc.retarget(&moved);
                    }
                }
                self.refresh_tree();
            }
            Prompt::Delete { path } => {
                trash::delete(path).map_err(|e| e.to_string())?;
                // Tabs of the deleted file (or of files inside the deleted folder) close.
                let gone: Vec<usize> = self
                    .editor
                    .tabs
                    .iter()
                    .enumerate()
                    .filter(|(_, t)| t.doc().is_some_and(|d| d.path.starts_with(path)))
                    .map(|(i, _)| i)
                    .collect();
                for i in gone.into_iter().rev() {
                    self.editor.close(i);
                }
                self.refresh_tree();
                let name = file_name(path);
                self.notify(
                    tf!("{name} est dans la corbeille.", "{name} is in the trash."),
                    false,
                );
            }
        }
        Ok(())
    }

    /// Name a new file or folder in a row of the tree (see `Sidebar::start_create`).
    fn start_create(&mut self, dir: &Path, folder: bool) {
        if let Some(ws) = &mut self.workspace {
            self.sidebar.start_create(ws, dir, folder);
        }
    }

    fn refresh_tree(&mut self) {
        if let Some(ws) = &mut self.workspace {
            ws.refresh();
        }
    }

    /// The name to type (new file, new folder, rename) or the deletion to confirm.
    fn prompt_modal(&mut self, ctx: &egui::Context) {
        let Some(mut prompt) = self.prompt.take() else {
            return;
        };
        let mut done = false;
        let mut cancel = false;
        let id = Id::unique("codix-prompt");
        egui::Modal::new(id).show(ctx, |ui| {
            ui.set_width(380.0);
            let renaming = matches!(prompt, Prompt::Rename { .. });
            let hint = if renaming {
                tr("nouveau nom", "new name")
            } else {
                tr("nom, ou dossier/nom", "name, or folder/name")
            };
            let (title, field) = match &mut prompt {
                Prompt::NewFile { name, .. } => (tr("Nouveau fichier", "New file"), Some(name)),
                Prompt::NewFolder { name, .. } => (tr("Nouveau dossier", "New folder"), Some(name)),
                Prompt::Rename { name, .. } => (tr("Renommer", "Rename"), Some(name)),
                Prompt::Delete { .. } => (tr("Supprimer ?", "Delete?"), None),
            };
            ui.label(theme::title(title));
            ui.add_space(8.0);
            match field {
                Some(name) => {
                    let resp = ui.add(
                        egui::TextEdit::singleline(name)
                            .hint_text(hint)
                            .desired_width(f32::INFINITY),
                    );
                    // Enter in the field (not an Enter that opened the prompt this frame).
                    if resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                        done = true;
                    }
                    // The only field of the modal: it keeps the keyboard, even when the tree
                    // or the editor had it when the prompt opened.
                    if !resp.has_focus() {
                        resp.request_focus();
                        // Rename: select the name without its extension, ready to retype.
                        if renaming
                            && let Some(mut state) =
                                egui::text_edit::TextEditState::load(ui.ctx(), resp.id)
                        {
                            let stem = name.rfind('.').filter(|&i| i > 0).unwrap_or(name.len());
                            state
                                .cursor
                                .set_char_range(Some(egui::text::CCursorRange::two(
                                    egui::text::CCursor::new(0),
                                    egui::text::CCursor::new(name[..stem].chars().count()),
                                )));
                            state.store(ui.ctx(), resp.id);
                        }
                    }
                }
                None => {
                    if let Prompt::Delete { path } = &prompt {
                        let name = file_name(path);
                        ui.label(theme::muted(tf!(
                            "{name} ira dans la corbeille du système : vous pourrez le récupérer.",
                            "{name} goes to the system trash: you can get it back from there."
                        )));
                    }
                }
            }
            if let Some(err) = &self.prompt_error {
                ui.label(RichText::new(err).color(theme::pal().error));
            }
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                let ok = if matches!(prompt, Prompt::Delete { .. }) {
                    tr("Supprimer", "Delete")
                } else {
                    tr("Valider", "OK")
                };
                done |= theme::primary_button(ui, ok).clicked();
                cancel |= theme::ghost_button(ui, tr("Annuler", "Cancel")).clicked();
            });
            if ui.input(|i| i.key_pressed(Key::Escape)) {
                cancel = true;
            }
        });
        if cancel {
            self.prompt_error = None;
            return;
        }
        if done {
            match self.apply_prompt(&prompt) {
                Ok(()) => {
                    self.prompt_error = None;
                    return;
                }
                Err(e) => self.prompt_error = Some(e),
            }
        }
        self.prompt = Some(prompt);
    }

    /// Save the active file, formatting it first when "Format on save" is on.
    fn save_active(&mut self, ctx: &egui::Context) {
        let Some(doc) = self.editor.active_doc() else {
            return;
        };
        let serial = doc.serial;
        if self.settings.format_on_save && self.extensions.can_format() {
            self.start_format(ctx, serial, true, false);
        } else {
            self.save_serials(&[serial]);
        }
    }

    /// Open files changed by another program (git, a formatter…) show the new text, unless
    /// they have edits of their own: those are kept, and auto-save will not overwrite.
    fn reload_changed(&mut self) {
        let mut failed = None;
        for doc in self.editor.docs_mut() {
            // A deleted file stays open with its text: closing it would lose it.
            if !doc.is_dirty()
                && doc.path.exists()
                && doc.changed_on_disk()
                && let Err(err) = doc.reload()
            {
                let name = &doc.name;
                failed = Some(tf!(
                    "Impossible de relire {name} : {err}",
                    "Cannot reload {name}: {err}"
                ));
            }
        }
        if let Some(text) = failed {
            self.notify(text, true);
        }
    }

    /// Save edited files once typing has paused for a second, or when the window loses focus.
    /// No formatting here: it would move the text under the cursor while typing.
    fn auto_save(&mut self, ctx: &egui::Context) {
        const DELAY: f64 = 1.0;
        if !self.settings.auto_save {
            return;
        }
        let edits = self
            .editor
            .docs()
            .filter(|d| d.is_dirty())
            .fold(0u64, |sum, d| {
                sum.wrapping_add(d.version).wrapping_add(d.serial)
            });
        if edits == 0 {
            self.auto_save = (0, None);
            return;
        }
        if edits != self.auto_save.0 {
            self.auto_save = (edits, Some(self.now + DELAY));
        }
        let Some(at) = self.auto_save.1 else {
            return; // already tried these edits (a failed save waits for the next edit)
        };
        let unfocused = ctx.input(|i| i.viewport().focused == Some(false));
        if self.now < at && !unfocused {
            ctx.request_repaint_after(std::time::Duration::from_secs_f64(at - self.now));
            return;
        }
        self.auto_save.1 = None;
        let mut dirty = Vec::new();
        let mut conflict = None;
        for d in self
            .editor
            .docs()
            .filter(|d| d.is_dirty() && d.read_only.is_none())
        {
            if d.changed_on_disk() {
                conflict = Some(d.name.clone());
            } else {
                dirty.push(d.serial);
            }
        }
        self.save_serials(&dirty);
        // Never overwrite another program's changes silently: Ctrl+S is the explicit choice.
        if let Some(name) = conflict {
            self.notify(
                tf!(
                    "{name} a changé sur le disque : pas d'enregistrement automatique. Ctrl+S pour l'écraser.",
                    "{name} changed on disk: not auto-saved. Ctrl+S to overwrite it."
                ),
                true,
            );
        }
    }

    /// Save documents (by serial); false (with a message) if one could not be written.
    fn save_serials(&mut self, serials: &[u64]) -> bool {
        for doc in self
            .editor
            .docs_mut()
            .filter(|d| serials.contains(&d.serial))
        {
            if let Err(err) = doc.save() {
                let name = doc.name.clone();
                self.toast = Some(Toast {
                    text: tf!(
                        "Impossible d'enregistrer {name} : {err}",
                        "Cannot save {name}: {err}"
                    ),
                    error: true,
                    at: self.now,
                });
                return false;
            }
        }
        true
    }

    // ── Formatting ─────────────────────────────────────────────────────────

    /// Format a document on a worker thread. `loud`: say when nothing can format it.
    fn start_format(&mut self, ctx: &egui::Context, serial: u64, save_after: bool, loud: bool) {
        let Some(doc) = self.editor.docs().find(|d| d.serial == serial) else {
            return;
        };
        if doc.read_only.is_some() {
            return;
        }
        let language = doc.language.unwrap_or("text");
        let formatters = self.extensions.formatters(language);
        let fallback = self.extensions.has_fallback_formatter();
        if formatters.is_empty() && !fallback {
            if save_after {
                self.save_serials(&[serial]);
            }
            if loud {
                self.notify(
                    tr(
                        "Aucun formateur : activez l'extension Formatage (Ctrl+Maj+X).",
                        "No formatter: turn on the Formatting extension (Ctrl+Shift+X).",
                    ),
                    false,
                );
            }
            return;
        }
        let text = doc.rope.to_string();
        let path = doc.path.clone();
        let version = doc.version;
        let (tx, rx) = std::sync::mpsc::channel();
        let wake = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(format::format(&text, &path, &formatters, fallback));
            wake.request_repaint();
        });
        self.formats.push(FormatJob {
            serial,
            version,
            save_after,
            rx,
        });
    }

    /// Apply finished formatting (unless the file changed meanwhile).
    fn poll_formats(&mut self) {
        let mut done = Vec::new();
        self.formats.retain(|job| match job.rx.try_recv() {
            Ok(result) => {
                done.push((job.serial, job.version, job.save_after, result));
                false
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => true,
            Err(_) => false,
        });
        for (serial, version, save_after, result) in done {
            let Some(doc) = self.editor.docs_mut().find(|d| d.serial == serial) else {
                continue;
            };
            match result {
                Ok(Some((text, _by))) if doc.version == version => doc.replace_all(&text),
                Ok(_) => {}
                Err(err) => {
                    let name = doc.name.clone();
                    self.notify(
                        tf!(
                            "Formatage de {name} impossible : {err}",
                            "Cannot format {name}: {err}"
                        ),
                        true,
                    );
                }
            }
            if save_after {
                self.save_serials(&[serial]);
            }
        }
    }

    // ── Terminal and side panel ────────────────────────────────────────────

    pub fn open_terminal(&mut self, cwd: Option<PathBuf>, ctx: &egui::Context) {
        let cwd = cwd
            .or_else(|| self.workspace.as_ref().map(|w| w.root.clone()))
            .or_else(std::env::home_dir)
            .unwrap_or_else(|| PathBuf::from("."));
        let shell = self.settings.shell.clone();
        match self.terminals.open(&cwd, ctx, &shell) {
            Ok(()) => {
                if let Some(s) = self.terminals.active_mut() {
                    self.focus_next = Some(terminal_id(s.id));
                }
            }
            Err(err) => self.notify(
                tf!(
                    "Impossible de lancer le terminal : {err}",
                    "Cannot start the terminal: {err}"
                ),
                true,
            ),
        }
    }

    pub fn toggle_terminal(&mut self, ctx: &egui::Context) {
        if self.terminals.sessions.is_empty() {
            self.open_terminal(None, ctx);
            return;
        }
        self.terminals.visible = !self.terminals.visible;
        if self.terminals.visible {
            if let Some(s) = self.terminals.active_mut() {
                self.focus_next = Some(terminal_id(s.id));
            }
        } else {
            self.focus_active();
        }
    }

    fn dock(&mut self, side: Side) {
        self.sidebar.side = side;
        self.sidebar.visible = true;
    }

    fn sidebar_actions(&mut self, actions: Vec<Action>, ctx: &egui::Context) {
        for action in actions {
            match action {
                Action::Open(path) => self.open_file(&path),
                Action::TerminalHere(dir) => self.open_terminal(Some(dir), ctx),
                Action::Reveal(path) => sidebar::reveal_in_os(&path),
                Action::OpenFolder => self.open_folder_dialog(ctx),
                Action::Dock(side) => self.dock(side),
                Action::Hide => self.sidebar.visible = false,
                Action::NewFile(dir) => self.start_create(&dir, false),
                Action::NewFolder(dir) => self.start_create(&dir, true),
                Action::Create {
                    dir,
                    name,
                    folder,
                    retry,
                } => {
                    let prompt = if folder {
                        Prompt::NewFolder { dir, name }
                    } else {
                        Prompt::NewFile { dir, name }
                    };
                    let result = self.apply_prompt(&prompt);
                    match (result, &mut self.sidebar.creating) {
                        (Ok(()), _) | (Err(_), None) => self.sidebar.creating = None,
                        (Err(err), Some(new)) => {
                            // Enter: keep the name to fix it; a click elsewhere: drop it.
                            if retry {
                                new.focus = true;
                            } else {
                                self.sidebar.creating = None;
                            }
                            self.notify(err, true);
                        }
                    }
                }
                Action::Rename(path) => {
                    let name = file_name(&path);
                    self.prompt = Some(Prompt::Rename { path, name });
                }
                Action::Delete(path) => self.prompt = Some(Prompt::Delete { path }),
            }
        }
    }

    // ── Extensions ─────────────────────────────────────────────────────────

    pub fn import_extension_dialog(&mut self, _ctx: &egui::Context) {
        if let Some(path) = rfd::FileDialog::new()
            .set_title(tr("Importer une extension", "Import an extension"))
            .add_filter(
                tr("Bundle codix", "codix bundle"),
                &["codixext", "zip", "toml"],
            )
            .pick_file()
        {
            self.import_extension(&path);
        }
    }

    pub fn import_extension(&mut self, path: &Path) {
        match self.extensions.import(path) {
            Ok(id) => {
                let name = self
                    .extensions
                    .get(&id)
                    .map(|e| e.manifest.display_name().to_owned())
                    .unwrap_or_else(|| id.clone());
                self.ext_page.selected = Some(id);
                self.editor.open_page(Page::Extensions);
                self.notify(
                    tf!(
                        "Extension « {name} » importée. Activez-la pour l'utiliser.",
                        "Extension \"{name}\" imported. Turn it on to use it."
                    ),
                    false,
                );
            }
            Err(err) => self.notify(
                tf!("Import impossible : {err}", "Cannot import: {err}"),
                true,
            ),
        }
    }

    pub fn set_extension_enabled(&mut self, id: &str, on: bool) {
        self.settings.extensions.insert(id.to_owned(), on);
    }

    pub fn remove_extension(&mut self, id: &str) {
        match self.extensions.remove(id) {
            Ok(()) => {
                self.settings.extensions.remove(id);
                self.ext_page.selected = None;
                self.notify(tr("Extension supprimée.", "Extension removed."), false);
            }
            Err(err) => self.notify(err, true),
        }
    }

    // ── Commands ───────────────────────────────────────────────────────────

    pub fn run(&mut self, command: Command, ctx: &egui::Context) {
        let now = self.now;
        match command {
            Command::ShowCommands => {
                if self.palette.open {
                    self.palette.close();
                } else {
                    self.palette.open_with(ctx, ">");
                }
            }
            Command::QuickOpen => self.palette.open_with(ctx, ""),
            Command::OpenFolder => self.open_folder_dialog(ctx),
            Command::CloseFolder => self.request(Pending::CloseFolder, ctx),
            Command::Save => self.save_active(ctx),
            Command::CloseTab => {
                if !self.editor.tabs.is_empty() {
                    self.request(Pending::CloseTab(self.editor.active), ctx);
                }
            }
            Command::NextTab | Command::PreviousTab => {
                self.editor.cycle(command == Command::NextTab);
                self.focus_active();
            }
            Command::ToggleSidebar => self.sidebar.visible = !self.sidebar.visible,
            Command::MoveSidebar => {
                let other = match self.sidebar.side {
                    Side::Left => Side::Right,
                    Side::Right => Side::Left,
                };
                self.dock(other);
            }
            Command::ToggleTerminal => self.toggle_terminal(ctx),
            Command::NewTerminal => self.open_terminal(None, ctx),
            Command::OpenSettings => {
                self.editor.open_page(Page::Settings);
                self.focus_page_search = true;
            }
            Command::OpenShortcuts => {
                self.editor.open_page(Page::Settings);
                self.settings_page.focus(settings::Key::Keybindings, now);
            }
            Command::OpenExtensions => {
                self.editor.open_page(Page::Extensions);
                self.focus_page_search = true;
            }
            Command::ImportExtension => self.import_extension_dialog(ctx),
            Command::FormatDocument => {
                if let Some(serial) = self.editor.active_doc().map(|d| d.serial) {
                    self.start_format(ctx, serial, false, true);
                }
            }
            Command::TriggerSuggest => {
                let language = self.editor.active_doc().and_then(|d| d.language);
                match language {
                    Some(l) if !self.extensions.completions(l).is_empty() => self.suggest_now = true,
                    Some(_) | None if self.editor.active_doc().is_some() => self.notify(
                        tr(
                            "Pas de suggestions pour ce fichier : activez l'extension Suggestions (Ctrl+Maj+X).",
                            "No suggestions for this file: turn on the Suggestions extension (Ctrl+Shift+X).",
                        ),
                        false,
                    ),
                    _ => {}
                }
            }
            Command::ToggleWordWrap => self.settings.word_wrap = !self.settings.word_wrap,
            Command::TogglePreview | Command::PreviewToSide => {
                use crate::markdown::View;
                let side = command == Command::PreviewToSide;
                match self.editor.active_doc_mut() {
                    Some(doc) if doc.language == Some("markdown") => {
                        doc.preview = match (doc.preview, side) {
                            (View::Side, true) | (View::Preview, false) => View::Source,
                            (_, true) => View::Side,
                            (_, false) => View::Preview,
                        };
                        if doc.preview != View::Preview {
                            self.focus_active();
                        }
                    }
                    Some(_) => self.notify(
                        tr(
                            "L'aperçu est réservé aux fichiers Markdown.",
                            "The preview is for Markdown files only.",
                        ),
                        false,
                    ),
                    None => {}
                }
            }
            Command::ToggleTheme => self.set_dark(ctx, !self.dark),
            Command::ToggleAnimations => self.settings.animations = Some(!motion::enabled()),
            Command::ZoomIn => {
                self.settings.zoom = (self.settings.zoom + 0.1).min(*settings::ZOOMS.end())
            }
            Command::ZoomOut => {
                self.settings.zoom = (self.settings.zoom - 0.1).max(*settings::ZOOMS.start())
            }
            Command::ZoomReset => self.settings.zoom = 1.0,
            Command::Find | Command::Replace | Command::GoToLine => {
                let mode = match command {
                    Command::Find => crate::findbar::Mode::Find,
                    Command::Replace => crate::findbar::Mode::Replace,
                    _ => crate::findbar::Mode::GoTo,
                };
                let doc = self.editor.active_doc();
                if doc.is_some() {
                    self.find.show_mode(mode, doc);
                } else if matches!(
                    self.editor.active(),
                    Some(Tab::Page(Page::Settings | Page::Extensions))
                ) {
                    self.focus_page_search = true;
                }
            }
            Command::FindNext | Command::FindPrevious => {
                if let Some(doc) = self.editor.active_doc_mut() {
                    if self.find.query.is_empty() {
                        self.find.show_mode(crate::findbar::Mode::Find, Some(doc));
                    } else {
                        self.find.step(doc, command == Command::FindNext);
                    }
                }
            }
            Command::SearchFolder => {
                let selection = self
                    .editor
                    .active_doc()
                    .filter(|d| !d.sel.is_empty())
                    .map(|d| d.selected_text());
                self.search.focus(selection);
                self.editor.open_page(Page::Search);
            }
            Command::NewFile | Command::NewFolder => {
                let Some(ws) = &self.workspace else {
                    self.notify(
                        tr("Ouvrez d'abord un dossier.", "Open a folder first."),
                        true,
                    );
                    return;
                };
                let dir = match &ws.selected {
                    Some(rel) if ws.abs(rel).is_dir() => ws.abs(rel),
                    Some(rel) => ws
                        .abs(rel)
                        .parent()
                        .map_or(ws.root.clone(), |p| p.to_path_buf()),
                    None => ws.root.clone(),
                };
                self.start_create(&dir, command == Command::NewFolder);
            }
            Command::Rename => {
                let path = self
                    .editor
                    .active_doc()
                    .map(|d| d.path.clone())
                    .or_else(|| {
                        let ws = self.workspace.as_ref()?;
                        ws.selected.as_ref().map(|rel| ws.abs(rel))
                    });
                if let Some(path) = path {
                    let name = file_name(&path);
                    self.prompt = Some(Prompt::Rename { path, name });
                }
            }
            Command::Quit => self.request(Pending::Quit, ctx),
        }
    }

    // ── Input ──────────────────────────────────────────────────────────────

    fn handle_close(&mut self, ctx: &egui::Context) {
        if ctx.input(|i| i.viewport().close_requested())
            && self.editor.dirty_count() > 0
            && !self.allow_close
        {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            self.pending = Some(Pending::Quit);
        }
    }

    fn dropped_files(&mut self, ctx: &egui::Context) {
        let dropped: Vec<PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .map(|f| f.path().to_path_buf())
                .collect()
        });
        for path in dropped {
            self.open_path(path, ctx);
        }
    }

    /// Run the commands whose shortcuts were pressed this frame.
    fn shortcuts(&mut self, ctx: &egui::Context) {
        // A modal waits for an answer; the shortcut editor wants the raw keys.
        if self.pending.is_some() || self.prompt.is_some() || self.settings_page.capturing.is_some()
        {
            return;
        }
        let terminal_focused = self
            .terminals
            .sessions
            .iter()
            .any(|s| ctx.memory(|m| m.has_focus(terminal_id(s.id))));
        let keymap = &self.keymap;
        let run = ctx.input_mut(|i| keymap.take(&mut i.events, terminal_focused));
        for command in run {
            self.run(command, ctx);
        }
    }

    fn update_title(&mut self, ctx: &egui::Context) {
        let (name, dirty) = self.title();
        let title = if name.is_empty() {
            "codix".to_owned()
        } else {
            format!("{name}{} — codix", if dirty { " •" } else { "" })
        };
        if title != self.last_title {
            ctx.send_viewport_cmd(ViewportCommand::Title(title.clone()));
            self.last_title = title;
        }
    }

    // ── Menus ──────────────────────────────────────────────────────────────

    /// File / Edit / View / Terminal / Help, laid out by the title bar.
    pub fn menus(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        let mut chosen: Option<Command> = None;
        let mut recent_choice: Option<PathBuf> = None;
        let mut close_terminal = false;
        let keymap = &self.keymap;
        let item = |ui: &mut Ui, command: Command, enabled: bool, chosen: &mut Option<Command>| {
            let button = egui::Button::new(commands::info(command).title())
                .shortcut_text(keymap.label(command));
            if ui.add_enabled(enabled, button).clicked() {
                *chosen = Some(command);
            }
        };
        let has_doc = self.editor.active_doc().is_some();
        let has_tab = !self.editor.tabs.is_empty();
        let is_markdown = self.active_is_markdown();

        ui.menu_button(tr("Fichier", "File"), |ui| {
            item(ui, Command::NewFile, self.workspace.is_some(), &mut chosen);
            item(
                ui,
                Command::NewFolder,
                self.workspace.is_some(),
                &mut chosen,
            );
            ui.separator();
            item(ui, Command::OpenFolder, true, &mut chosen);
            item(
                ui,
                Command::QuickOpen,
                self.workspace.is_some(),
                &mut chosen,
            );
            let recent = self.recent.clone();
            ui.add_enabled_ui(!recent.is_empty(), |ui| {
                ui.menu_button(tr("Dossiers récents", "Recent folders"), |ui| {
                    for path in recent {
                        if ui.button(path.display().to_string()).clicked() {
                            recent_choice = Some(path);
                            ui.close();
                        }
                    }
                });
            });
            ui.separator();
            let dirty = self.editor.active_doc().is_some_and(|d| d.is_dirty());
            item(ui, Command::Save, dirty, &mut chosen);
            item(ui, Command::CloseTab, has_tab, &mut chosen);
            item(
                ui,
                Command::CloseFolder,
                self.workspace.is_some(),
                &mut chosen,
            );
            ui.separator();
            item(ui, Command::OpenSettings, true, &mut chosen);
            item(ui, Command::OpenExtensions, true, &mut chosen);
            ui.separator();
            item(ui, Command::Quit, true, &mut chosen);
        });

        ui.menu_button(tr("Édition", "Edit"), |ui| {
            item(ui, Command::Find, has_doc, &mut chosen);
            item(ui, Command::Replace, has_doc, &mut chosen);
            item(ui, Command::GoToLine, has_doc, &mut chosen);
            item(
                ui,
                Command::SearchFolder,
                self.workspace.is_some(),
                &mut chosen,
            );
            ui.separator();
            item(ui, Command::FormatDocument, has_doc, &mut chosen);
            item(ui, Command::TriggerSuggest, has_doc, &mut chosen);
            ui.separator();
            let mut wrap = self.settings.word_wrap;
            if ui
                .add(egui::Checkbox::new(
                    &mut wrap,
                    tr("Retour à la ligne", "Word wrap"),
                ))
                .on_hover_text(keymap.label(Command::ToggleWordWrap))
                .changed()
            {
                chosen = Some(Command::ToggleWordWrap);
            }
        });

        ui.menu_button(tr("Affichage", "View"), |ui| {
            item(ui, Command::ShowCommands, true, &mut chosen);
            ui.separator();
            let mut visible = self.sidebar.visible;
            if ui
                .add(egui::Checkbox::new(
                    &mut visible,
                    tr("Panneau latéral", "Side panel"),
                ))
                .on_hover_text(keymap.label(Command::ToggleSidebar))
                .changed()
            {
                chosen = Some(Command::ToggleSidebar);
            }
            item(ui, Command::MoveSidebar, true, &mut chosen);
            let mut terminal = self.terminals.visible && !self.terminals.sessions.is_empty();
            if ui
                .add(egui::Checkbox::new(
                    &mut terminal,
                    tr("Terminal", "Terminal"),
                ))
                .on_hover_text(keymap.label(Command::ToggleTerminal))
                .changed()
            {
                chosen = Some(Command::ToggleTerminal);
            }
            ui.separator();
            item(ui, Command::TogglePreview, is_markdown, &mut chosen);
            item(ui, Command::PreviewToSide, is_markdown, &mut chosen);
            ui.separator();
            let mut dark = self.dark;
            if ui
                .checkbox(&mut dark, tr("Mode sombre", "Dark mode"))
                .changed()
            {
                chosen = Some(Command::ToggleTheme);
            }
            let mut animations = motion::enabled();
            if ui
                .checkbox(&mut animations, tr("Animations", "Animations"))
                .changed()
            {
                chosen = Some(Command::ToggleAnimations);
            }
            ui.separator();
            item(ui, Command::ZoomIn, true, &mut chosen);
            item(ui, Command::ZoomOut, true, &mut chosen);
            item(ui, Command::ZoomReset, true, &mut chosen);
            ui.separator();
            ui.menu_button(tr("Langue", "Language"), |ui| {
                for lang in Lang::ALL {
                    if ui.radio(i18n::lang() == lang, lang.native_name()).clicked() {
                        i18n::set_lang(lang);
                        ui.close();
                    }
                }
            });
        });

        ui.menu_button(tr("Terminal", "Terminal"), |ui| {
            item(ui, Command::NewTerminal, true, &mut chosen);
            item(ui, Command::ToggleTerminal, true, &mut chosen);
            if ui
                .add_enabled(
                    !self.terminals.sessions.is_empty(),
                    egui::Button::new(tr("Fermer le terminal", "Close terminal")),
                )
                .clicked()
            {
                close_terminal = true;
            }
        });

        ui.menu_button(tr("Aide", "Help"), |ui| {
            ui.label(theme::muted(tr(
                "codix — éditeur de code",
                "codix — code editor",
            )));
            ui.label(theme::muted(format!(
                "Version {}",
                env!("CARGO_PKG_VERSION")
            )));
            ui.separator();
            item(ui, Command::ShowCommands, true, &mut chosen);
            item(ui, Command::OpenShortcuts, true, &mut chosen);
        });

        if let Some(path) = recent_choice {
            self.open_recent(path, &ctx);
        }
        if close_terminal {
            let active = self.terminals.active;
            self.terminals.close(active);
        }
        if let Some(command) = chosen {
            self.run(command, &ctx);
        }
    }

    // ── Panels ─────────────────────────────────────────────────────────────

    fn terminal_panel(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        let c = theme::pal();
        let full = ui.max_rect();
        let bar = Rect::from_min_size(full.min, vec2(full.width(), TERMINAL_BAR));
        let (mut activate, mut close, mut new, mut hide) = (None, None, false, false);
        let hide_tip = tf!(
            "Masquer ({})",
            "Hide ({})",
            self.keymap.label(Command::ToggleTerminal)
        );
        let new_tip = tf!(
            "Nouveau terminal ({})",
            "New terminal ({})",
            self.keymap.label(Command::NewTerminal)
        );
        ui.scope_builder(
            UiBuilder::new()
                .max_rect(bar.shrink2(vec2(12.0, 4.0)))
                .layout(Layout::left_to_right(Align::Center)),
            |ui| {
                ui.label(theme::icon(Icon::SquareTerminal, 14.0, c.muted));
                ui.spacing_mut().item_spacing.x = 2.0;
                for (i, s) in self.terminals.sessions.iter().enumerate() {
                    let active = i == self.terminals.active;
                    let name = RichText::new(&s.title).family(theme::medium()).size(13.0);
                    let tab = ui
                        .selectable_label(active, name)
                        .on_hover_text(s.cwd.display().to_string());
                    if tab.clicked() {
                        activate = Some(i);
                    }
                    if theme::icon_button(ui, Icon::X, tr("Fermer le terminal", "Close terminal"))
                        .clicked()
                    {
                        close = Some(i);
                    }
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if theme::icon_button(ui, Icon::ChevronDown, &hide_tip).clicked() {
                        hide = true;
                    }
                    if theme::icon_button(ui, Icon::Plus, &new_tip).clicked() {
                        new = true;
                    }
                });
            },
        );
        let body = Rect::from_min_max(pos2(full.left(), bar.bottom()), full.max);
        if let Some(s) = self.terminals.active_mut() {
            let id = terminal_id(s.id);
            ui.scope_builder(UiBuilder::new().max_rect(body), |ui| {
                terminal::view::show(s, ui, id);
            });
        }
        if let Some(i) = activate {
            self.terminals.active = i;
            if let Some(s) = self.terminals.active_mut() {
                self.focus_next = Some(terminal_id(s.id));
            }
        }
        if let Some(i) = close {
            self.terminals.close(i);
        }
        if hide {
            self.toggle_terminal(&ctx);
        }
        if new {
            self.open_terminal(None, &ctx);
        }
    }

    fn central(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        let c = theme::pal();
        let full = ui.max_rect();
        ui.painter().rect_filled(full, CornerRadius::ZERO, c.canvas);
        if self.editor.tabs.is_empty() {
            if self.workspace.is_none() {
                welcome::show(self, ui);
            } else {
                empty_hint(ui, full, &self.keymap);
            }
            return;
        }

        let bar = Rect::from_min_size(full.min, vec2(full.width(), TAB_BAR));
        ui.painter().rect_filled(bar, CornerRadius::ZERO, c.panel);
        let mut tabs_rect = Rect::from_min_max(pos2(bar.left() + 6.0, bar.top() + 6.0), bar.max);
        let mut preview_action = None;
        if self.active_is_markdown() {
            tabs_rect.max.x -= 72.0;
            let view = self
                .editor
                .active_doc()
                .map(|d| d.preview)
                .unwrap_or_default();
            let buttons = Rect::from_min_max(pos2(tabs_rect.right(), bar.top()), bar.max);
            ui.scope_builder(
                UiBuilder::new()
                    .max_rect(buttons.shrink2(vec2(6.0, 0.0)))
                    .layout(Layout::right_to_left(Align::Center)),
                |ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    let side_tip = match view {
                        crate::markdown::View::Side => {
                            tr("Fermer l'aperçu à côté", "Close the side preview")
                        }
                        _ => tr("Afficher l'aperçu à côté", "Open preview to the side"),
                    };
                    let side_tip =
                        format!("{side_tip} ({})", self.keymap.label(Command::PreviewToSide));
                    if theme::icon_button(ui, Icon::Columns2, &side_tip).clicked() {
                        preview_action = Some(Command::PreviewToSide);
                    }
                    let (glyph, tip) = match view {
                        crate::markdown::View::Preview => {
                            (Icon::Code, tr("Afficher la source", "Show the source"))
                        }
                        _ => (Icon::Eye, tr("Afficher l'aperçu", "Show the preview")),
                    };
                    let tip = format!("{tip} ({})", self.keymap.label(Command::TogglePreview));
                    if theme::icon_button(ui, glyph, &tip).clicked() {
                        preview_action = Some(Command::TogglePreview);
                    }
                },
            );
        }
        let action = ui
            .scope_builder(UiBuilder::new().max_rect(tabs_rect), |ui| {
                tabs::show(&self.editor, ui)
            })
            .inner;
        match action {
            Some(TabAction::Activate(i)) => {
                self.editor.active = i;
                self.focus_active();
            }
            Some(TabAction::Close(i)) => self.request(Pending::CloseTab(i), &ctx),
            None => {}
        }
        if let Some(command) = preview_action {
            self.run(command, &ctx);
        }

        let area = Rect::from_min_max(pos2(full.left(), bar.bottom()), full.max);
        let page = match self.editor.active() {
            Some(Tab::Page(p)) => Some(*p),
            _ => None,
        };
        match page {
            Some(Page::Settings) => {
                ui.scope_builder(UiBuilder::new().max_rect(area), |ui| {
                    settings_page::show(self, ui)
                });
            }
            Some(Page::Extensions) => {
                ui.scope_builder(UiBuilder::new().max_rect(area), |ui| {
                    extensions_page::show(self, ui)
                });
            }
            Some(Page::Search) => {
                ui.scope_builder(UiBuilder::new().max_rect(area), |ui| {
                    crate::search::show(self, ui)
                });
            }
            None => {
                let suggest_now = std::mem::take(&mut self.suggest_now);
                let settings = &self.settings;
                let extensions = &self.extensions;
                let find = &mut self.find;
                let mut refocus = None;
                let mut link = None;
                if let Some(doc) = self.editor.active_doc_mut() {
                    let id = editor_id(&doc.path);
                    let mut area = area;
                    if find.open && !doc.hidden {
                        let bar = Rect::from_min_size(area.min, vec2(area.width(), find.height()));
                        let outcome = ui
                            .scope_builder(UiBuilder::new().max_rect(bar), |ui| find.show(ui, doc))
                            .inner;
                        if matches!(outcome, crate::findbar::Outcome::Closed) {
                            refocus = Some(id);
                        }
                        area.min.y = bar.bottom();
                    }
                    let options = view::Options {
                        settings,
                        completions: doc
                            .language
                            .map(|l| extensions.completions(l))
                            .unwrap_or_default(),
                        suggest_now,
                        matches: find.matches(doc),
                    };
                    use crate::markdown::View;
                    let markdown = doc.language == Some("markdown") && !doc.hidden;
                    let view = if markdown { doc.preview } else { View::Source };
                    let (source, preview) = match view {
                        View::Source => (Some(area), None),
                        View::Preview => (None, Some(area)),
                        View::Side => {
                            let x = area.center().x;
                            let (l, r) = (area.with_max_x(x), area.with_min_x(x));
                            (Some(l), Some(r))
                        }
                    };
                    if let Some(rect) = source {
                        ui.scope_builder(UiBuilder::new().max_rect(rect), |ui| {
                            view::show(doc, ui, id, &options)
                        });
                    }
                    if let Some(rect) = preview {
                        let preview_id = id.with("preview");
                        let blocks = crate::markdown::cached(
                            ui,
                            preview_id,
                            (doc.serial, doc.version),
                            || doc.rope.to_string(),
                        );
                        let clicked = ui
                            .scope_builder(UiBuilder::new().max_rect(rect), |ui| {
                                let follow = (view == View::Side).then_some(doc.top_line);
                                crate::markdown::show(ui, preview_id, &blocks, follow)
                            })
                            .inner;
                        if view == View::Side {
                            let stroke = egui::Stroke::new(1.0, c.hairline);
                            ui.painter().vline(rect.left(), rect.y_range(), stroke);
                        }
                        link = clicked.map(|url| (url, doc.path.clone()));
                    }
                }
                if refocus.is_some() {
                    self.focus_next = refocus;
                }
                if let Some((url, from)) = link {
                    self.follow_link(&ctx, &url, &from);
                }
            }
        }
    }

    fn show_palette(&mut self, ctx: &egui::Context, window: Rect) {
        let action = self.palette.show(
            ctx,
            &self.keymap,
            self.workspace.as_mut(),
            window.center().x,
            window.top() + titlebar::HEIGHT,
        );
        match action {
            Some(palette::Action::Run(command)) => self.run(command, ctx),
            Some(palette::Action::OpenSetting(key)) => {
                self.editor.open_page(Page::Settings);
                self.settings_page.focus(key, self.now);
            }
            Some(palette::Action::OpenFile(rel)) => {
                if let Some(path) = self.workspace.as_ref().map(|ws| ws.abs(&rel)) {
                    self.open_file(&path);
                }
            }
            None => {}
        }
    }

    fn show_toast(&mut self, ctx: &egui::Context) {
        let Some(toast) = &self.toast else { return };
        let age = self.now - toast.at;
        if age > TOAST_SECONDS {
            self.toast = None;
            return;
        }
        ctx.request_repaint_after(std::time::Duration::from_secs_f64(TOAST_SECONDS - age));
        let c = theme::pal();
        let (fill, text) = if toast.error {
            (c.error, c.on_status)
        } else {
            (c.inverse, c.on_inverse)
        };
        // Rises in (Dusk tooltip: 200 ms, 4 px → 0 here 8 px), fades out at the end.
        let enter = motion::entering(ctx, toast.at, 0.0, motion::PANEL);
        let left = (TOAST_SECONDS - age) as f32;
        let exit = if motion::enabled() {
            (left / motion::PANEL).clamp(0.0, 1.0)
        } else {
            1.0
        };
        if exit < 1.0 {
            ctx.request_repaint();
        }
        egui::Area::new(Id::unique("codix-toast"))
            .anchor(
                Align2::CENTER_BOTTOM,
                vec2(0.0, -24.0 + (1.0 - enter) * 8.0),
            )
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                ui.multiply_opacity(enter * motion::standard(exit));
                Frame::new()
                    .fill(fill)
                    .corner_radius(CornerRadius::same(16))
                    .inner_margin(Margin::symmetric(16, 8))
                    .show(ui, |ui| {
                        ui.set_max_width(560.0);
                        ui.label(RichText::new(&toast.text).color(text));
                    });
            });
    }

    fn pending_modal(&mut self, ctx: &egui::Context) {
        let Some(action) = self.pending.clone() else {
            return;
        };
        let involved: Vec<u64> = match &action {
            Pending::CloseTab(i) => self
                .editor
                .tabs
                .get(*i)
                .and_then(Tab::doc)
                .map(|d| vec![d.serial])
                .unwrap_or_default(),
            _ => self
                .editor
                .docs()
                .filter(|d| d.is_dirty())
                .map(|d| d.serial)
                .collect(),
        };
        let names: Vec<String> = self
            .editor
            .docs()
            .filter(|d| involved.contains(&d.serial))
            .map(|d| d.name.clone())
            .collect();
        let mut choice = None;
        egui::Modal::new(Id::unique("codix-unsaved")).show(ctx, |ui| {
            ui.set_max_width(380.0);
            ui.label(theme::title(tr(
                "Enregistrer les modifications ?",
                "Save changes?",
            )));
            ui.add_space(4.0);
            let list = names.join(", ");
            ui.label(theme::muted(if names.len() > 1 {
                tf!(
                    "{list} contiennent des modifications non enregistrées. Elles seront perdues \
                     si vous ne les enregistrez pas.",
                    "{list} have unsaved changes. They will be lost if you don't save them."
                )
            } else {
                tf!(
                    "{list} contient des modifications non enregistrées. Elles seront perdues si \
                     vous ne les enregistrez pas.",
                    "{list} has unsaved changes. They will be lost if you don't save them."
                )
            }));
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                if theme::primary_button(ui, tr("Enregistrer", "Save")).clicked() {
                    choice = Some(true);
                }
                if ui
                    .add(
                        egui::Button::new(tr("Ne pas enregistrer", "Don't save"))
                            .min_size(vec2(0.0, 36.0)),
                    )
                    .clicked()
                {
                    choice = Some(false);
                }
                if theme::ghost_button(ui, tr("Annuler", "Cancel")).clicked()
                    || ui.input(|i| i.key_pressed(Key::Escape))
                {
                    self.pending = None;
                }
            });
        });
        match choice {
            Some(true) => {
                self.pending = None;
                if self.save_serials(&involved) {
                    self.perform(action, ctx);
                }
            }
            Some(false) => {
                self.pending = None;
                self.perform(action, ctx);
            }
            None => {}
        }
    }
}

/// The editor area with no file open.
/// The last part of a path, for messages and the rename field.
fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn empty_hint(ui: &mut Ui, full: Rect, keymap: &Keymap) {
    let c = theme::pal();
    let column = Rect::from_center_size(
        full.center(),
        vec2(380.0_f32.min(full.width() - 32.0), 260.0),
    );
    ui.scope_builder(
        UiBuilder::new()
            .max_rect(column)
            .layout(Layout::top_down(Align::Min)),
        |ui| {
            ui.label(theme::title(tr("Aucun fichier ouvert", "No file open")));
            ui.add_space(4.0);
            ui.label(theme::muted(tr(
                "Choisissez un fichier dans le panneau latéral.",
                "Pick a file in the side panel.",
            )));
            ui.add_space(16.0);
            for command in [
                Command::QuickOpen,
                Command::ShowCommands,
                Command::ToggleTerminal,
                Command::ToggleSidebar,
                Command::OpenSettings,
                Command::OpenExtensions,
            ] {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(keymap.label(command))
                            .family(egui::FontFamily::Monospace)
                            .color(c.text),
                    );
                    ui.label(RichText::new(commands::info(command).title()).color(c.body));
                });
                ui.add_space(6.0);
            }
        },
    );
}

/// Window and panel preferences kept between sessions (eframe's app storage).
/// Behaviour settings are kept apart, in [`Settings`].
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(default)]
struct Prefs {
    lang: Lang,
    dark: bool,
    side: Side,
    sidebar_visible: bool,
    /// Moved to the settings; read once to keep an older choice.
    animations: Option<bool>,
    recent: Vec<PathBuf>,
    last_folder: Option<PathBuf>,
}

impl Default for Prefs {
    fn default() -> Self {
        Self {
            lang: Lang::Fr,
            dark: true,
            side: Side::Left,
            sidebar_visible: true,
            animations: None,
            recent: Vec::new(),
            last_folder: None,
        }
    }
}

impl eframe::App for App {
    /// Opaque, in the theme's colour: hairlines drawn between panels blend into it
    /// (eframe's default is a dark grey, which turns them black in the light theme).
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        theme::pal().panel.to_normalized_gamma_f32()
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        let prefs = Prefs {
            lang: i18n::lang(),
            dark: self.dark,
            side: self.sidebar.side,
            sidebar_visible: self.sidebar.visible,
            animations: None,
            recent: self.recent.clone(),
            last_folder: self.workspace.as_ref().map(|w| w.root.clone()),
        };
        eframe::set_value(storage, PREFS_KEY, &prefs);
        eframe::set_value(storage, SETTINGS_KEY, &self.settings);
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.now = ctx.input(|i| i.time);
        self.apply_settings(&ctx);
        self.handle_close(&ctx);
        self.dropped_files(&ctx);
        let disk_changed = self.workspace.as_mut().is_some_and(|ws| ws.poll(&ctx));
        if disk_changed {
            self.reload_changed();
        }
        self.terminals.poll(&ctx);
        self.poll_formats();
        self.auto_save(&ctx);
        self.shortcuts(&ctx);
        self.update_title(&ctx);
        // egui ignores widgets under a modal until the frame after it closes: wait for it.
        if ctx.memory(|m| m.top_modal_layer().is_none())
            && let Some(id) = self.focus_next.take()
        {
            ctx.memory_mut(|m| m.request_focus(id));
        }

        let c = theme::pal();
        let window = ui.max_rect();
        Panel::top("codix-titlebar")
            .exact_size(titlebar::HEIGHT)
            .frame(Frame::new().fill(c.panel))
            .show(ui, |ui| titlebar::show(self, ui));

        // Side panel: both edges always get a panel that slides in or out, so moving it
        // to the other side slides the old one away while the new one comes in. Only
        // the panel on the chosen side holds the tree.
        let has_folder = self.workspace.is_some();
        for side in [Side::Left, Side::Right] {
            let here = self.sidebar.side == side;
            let mut open = here && self.sidebar.visible && has_folder;
            let panel = match side {
                Side::Left => Panel::left("codix-sidebar-left"),
                Side::Right => Panel::right("codix-sidebar-right"),
            };
            let out = panel
                .resizable(true)
                .drag_to_open(false)
                .default_size(272.0)
                .min_size(180.0)
                .max_size(640.0)
                .frame(Frame::new().fill(c.panel))
                .show_collapsible(ui, &mut open, |ui| {
                    if here {
                        self.sidebar.show(self.workspace.as_mut(), ui, window)
                    } else {
                        Vec::new()
                    }
                });
            if here {
                // Dragging the edge past the minimum width closes the panel.
                if !open && self.sidebar.visible && has_folder {
                    self.sidebar.visible = false;
                }
                if let Some(out) = out {
                    self.sidebar_actions(out.inner, &ctx);
                }
            }
        }

        let mut terminal_open = self.terminals.visible && !self.terminals.sessions.is_empty();
        let was_open = terminal_open;
        Panel::bottom("codix-terminal")
            .resizable(true)
            .drag_to_open(false)
            .default_size(260.0)
            .min_size(120.0)
            .max_size((window.height() - 200.0).max(160.0))
            .frame(Frame::new().fill(c.panel))
            .show_collapsible(ui, &mut terminal_open, |ui| {
                if !self.terminals.sessions.is_empty() {
                    self.terminal_panel(ui);
                }
            });
        if was_open && !terminal_open {
            self.terminals.visible = false;
        }

        CentralPanel::no_frame().show(ui, |ui| self.central(ui));
        titlebar::resize_edges(ui, window);
        self.show_palette(&ctx, window);
        self.show_toast(&ctx);
        self.pending_modal(&ctx);
        self.prompt_modal(&ctx);
    }
}

#[cfg(test)]
mod tests {
    use super::valid_name;

    #[test]
    fn prompt_names() {
        assert!(valid_name("main.rs", false));
        assert!(!valid_name("src/main.rs", false));
        assert!(valid_name("src/main.rs", true));
        for bad in [
            "",
            " ",
            ".",
            "..",
            "/etc/x",
            "../x",
            "a//b",
            "a/",
            "a/../b",
            "C:\\x\\..\\y",
        ] {
            assert!(!valid_name(bad, true), "{bad:?}");
        }
    }
}
