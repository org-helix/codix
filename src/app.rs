//! Application state, window layout, menus, shortcuts and saved preferences.
//!
//! Layout (as in VS Code): title bar on top; the side panel, full height, on the left or
//! the right; the terminal panel under the editor; the tabs and the editor in the middle.

use crate::editor::tabs::{self, TabAction};
use crate::editor::{Editor, view};
use crate::i18n::{self, Lang, tr};
use crate::sidebar::{self, Action, Side, Sidebar};
use crate::terminal::{self, Terminals};
use crate::workspace::Workspace;
use crate::{motion, tf, theme, titlebar, welcome};
use eframe::egui::{
    self, Align, Align2, CentralPanel, CornerRadius, Event, Frame, Id, Key, KeyboardShortcut,
    Layout, Margin, Modifiers, Panel, Rect, RichText, Ui, UiBuilder, ViewportCommand, pos2, vec2,
};
use lucide_icons::Icon;
use std::path::{Path, PathBuf};

const PREFS_KEY: &str = "codix-prefs";
const MAX_RECENT: usize = 8;
const TERMINAL_BAR: f32 = 36.0;
const TAB_BAR: f32 = tabs::HEIGHT + 6.0;
const TOAST_SECONDS: f64 = 4.0;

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

pub struct App {
    pub workspace: Option<Workspace>,
    pub editor: Editor,
    pub terminals: Terminals,
    pub sidebar: Sidebar,
    pub dark: bool,
    /// Animations chosen in View; `None` follows the system setting.
    animations: Option<bool>,
    pub recent: Vec<PathBuf>,
    toast: Option<Toast>,
    pending: Option<Pending>,
    allow_close: bool,
    last_title: String,
    /// Give the keyboard focus to this widget on the next frame.
    focus_next: Option<Id>,
    now: f64,
}

pub fn editor_id(path: &Path) -> Id {
    Id::unique(("codix-editor", path))
}

pub fn terminal_id(session: u64) -> Id {
    Id::unique(("codix-terminal", session))
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, open: Option<PathBuf>) -> Self {
        let stored: Option<Prefs> = cc.storage.and_then(|s| eframe::get_value(s, PREFS_KEY));
        let first_launch = stored.is_none();
        let mut prefs = stored.unwrap_or_default();
        if first_launch {
            prefs.lang = i18n::system_lang();
        }
        i18n::set_lang(prefs.lang);
        motion::set_enabled(
            &cc.egui_ctx,
            prefs
                .animations
                .unwrap_or_else(motion::system_allows_motion),
        );
        theme::install(&cc.egui_ctx, prefs.dark);
        let mut app = Self {
            workspace: None,
            editor: Editor::default(),
            terminals: Terminals::default(),
            sidebar: Sidebar::new(prefs.side, prefs.sidebar_visible),
            dark: prefs.dark,
            animations: prefs.animations,
            recent: prefs.recent.into_iter().filter(|p| p.is_dir()).collect(),
            toast: None,
            pending: None,
            allow_close: false,
            last_title: String::new(),
            focus_next: None,
            now: 0.0,
        };
        let ctx = &cc.egui_ctx;
        match open {
            Some(path) => app.open_path(path, ctx),
            None => {
                if let Some(last) = prefs.last_folder.filter(|p| p.is_dir()) {
                    app.set_workspace(last, ctx);
                }
            }
        }
        app
    }

    // ── State helpers ──────────────────────────────────────────────────────

    /// Text centred in the title bar, and whether the active file is unsaved.
    pub fn title(&self) -> (String, bool) {
        let file = self.editor.active();
        let dirty = file.is_some_and(|d| d.is_dirty());
        let text = match (file, &self.workspace) {
            (Some(doc), Some(ws)) => format!("{} — {}", doc.name, ws.name),
            (Some(doc), None) => doc.name.clone(),
            (None, Some(ws)) => ws.name.clone(),
            (None, None) => String::new(),
        };
        (text, dirty)
    }

    fn notify(&mut self, text: impl Into<String>, error: bool) {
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
            Pending::CloseTab(i) => self.editor.docs.get(*i).is_some_and(|d| d.is_dirty()),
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
                if let Some(doc) = self.editor.active() {
                    self.focus_next = Some(editor_id(&doc.path));
                }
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
    /// workspace; a file opens in a tab (with its folder as the workspace if none is open).
    pub fn open_path(&mut self, path: PathBuf, ctx: &egui::Context) {
        let path = std::path::absolute(&path).unwrap_or(path);
        if path.is_dir() {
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

    fn save_active(&mut self) {
        if let Some(i) = self
            .editor
            .docs
            .get(self.editor.active)
            .map(|_| self.editor.active)
        {
            self.save_docs(&[i]);
        }
    }

    /// Save some documents; false (with a message) if one could not be written.
    fn save_docs(&mut self, which: &[usize]) -> bool {
        for &i in which {
            let Some(doc) = self.editor.docs.get_mut(i) else {
                continue;
            };
            if let Err(err) = doc.save() {
                let name = doc.name.clone();
                self.notify(
                    tf!(
                        "Impossible d'enregistrer {name} : {err}",
                        "Cannot save {name}: {err}"
                    ),
                    true,
                );
                return false;
            }
        }
        true
    }

    pub fn open_terminal(&mut self, cwd: Option<PathBuf>, ctx: &egui::Context) {
        let cwd = cwd
            .or_else(|| self.workspace.as_ref().map(|w| w.root.clone()))
            .or_else(std::env::home_dir)
            .unwrap_or_else(|| PathBuf::from("."));
        match self.terminals.open(&cwd, ctx) {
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
        } else if let Some(doc) = self.editor.active() {
            self.focus_next = Some(editor_id(&doc.path));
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
            }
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

    fn shortcuts(&mut self, ctx: &egui::Context) {
        if self.pending.is_some() {
            return;
        }
        let terminal_focused = self
            .terminals
            .sessions
            .iter()
            .any(|s| ctx.memory(|m| m.has_focus(terminal_id(s.id))));

        // Ctrl+` toggles the terminal, Ctrl+Shift+` opens another one. The key left of 1
        // counts whatever the layout (² on AZERTY), as in VS Code; Ctrl+J also toggles.
        let (mut toggle_terminal, mut new_terminal) = (false, false);
        ctx.input_mut(|i| {
            i.events.retain(|e| match e {
                Event::Key {
                    key,
                    physical_key,
                    pressed,
                    modifiers,
                    ..
                } if modifiers.command
                    && (*key == Key::Backtick || *physical_key == Some(Key::Backtick)) =>
                {
                    if *pressed {
                        if modifiers.shift {
                            new_terminal = true;
                        } else {
                            toggle_terminal = true;
                        }
                    }
                    false
                }
                _ => true,
            });
        });
        let consume = |m: Modifiers, k: Key| {
            ctx.input_mut(|i| i.consume_shortcut(&KeyboardShortcut::new(m, k)))
        };
        if consume(Modifiers::COMMAND, Key::J) {
            toggle_terminal = true;
        }
        if new_terminal {
            self.open_terminal(None, ctx);
        } else if toggle_terminal {
            self.toggle_terminal(ctx);
        }
        if consume(Modifiers::COMMAND, Key::O) {
            self.open_folder_dialog(ctx);
        }
        if consume(Modifiers::COMMAND, Key::B) {
            self.sidebar.visible = !self.sidebar.visible;
        }
        // Inside the terminal these keys belong to the shell.
        if terminal_focused {
            return;
        }
        if consume(Modifiers::COMMAND, Key::S) {
            self.save_active();
        }
        if consume(Modifiers::COMMAND, Key::W) && !self.editor.docs.is_empty() {
            self.request(Pending::CloseTab(self.editor.active), ctx);
        }
        let back = consume(Modifiers::CTRL | Modifiers::SHIFT, Key::Tab)
            || consume(Modifiers::COMMAND, Key::PageUp);
        let forward =
            consume(Modifiers::CTRL, Key::Tab) || consume(Modifiers::COMMAND, Key::PageDown);
        if back || forward {
            self.editor.cycle(forward);
            if let Some(doc) = self.editor.active() {
                self.focus_next = Some(editor_id(&doc.path));
            }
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

    /// File / View / Terminal / Help, laid out by the title bar.
    pub fn menus(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        let shortcut = |m: Modifiers, k: Key| ctx.format_shortcut(&KeyboardShortcut::new(m, k));
        let item = |text: &str, keys: String| egui::Button::new(text).shortcut_text(keys);

        ui.menu_button(tr("Fichier", "File"), |ui| {
            if ui
                .add(item(
                    tr("Ouvrir un dossier…", "Open folder…"),
                    shortcut(Modifiers::COMMAND, Key::O),
                ))
                .clicked()
            {
                self.open_folder_dialog(&ctx);
            }
            ui.add_enabled_ui(!self.recent.is_empty(), |ui| {
                ui.menu_button(tr("Dossiers récents", "Recent folders"), |ui| {
                    for path in self.recent.clone() {
                        if ui.button(path.display().to_string()).clicked() {
                            self.open_recent(path, &ctx);
                            ui.close();
                        }
                    }
                });
            });
            ui.separator();
            let dirty = self.editor.active().is_some_and(|d| d.is_dirty());
            if ui
                .add_enabled(
                    dirty,
                    item(
                        tr("Enregistrer", "Save"),
                        shortcut(Modifiers::COMMAND, Key::S),
                    ),
                )
                .clicked()
            {
                self.save_active();
            }
            if ui
                .add_enabled(
                    !self.editor.docs.is_empty(),
                    item(
                        tr("Fermer l'onglet", "Close tab"),
                        shortcut(Modifiers::COMMAND, Key::W),
                    ),
                )
                .clicked()
            {
                self.request(Pending::CloseTab(self.editor.active), &ctx);
            }
            if ui
                .add_enabled(
                    self.workspace.is_some(),
                    egui::Button::new(tr("Fermer le dossier", "Close folder")),
                )
                .clicked()
            {
                self.request(Pending::CloseFolder, &ctx);
            }
            ui.separator();
            if ui.button(tr("Quitter", "Quit")).clicked() {
                self.request(Pending::Quit, &ctx);
            }
        });

        ui.menu_button(tr("Affichage", "View"), |ui| {
            let mut visible = self.sidebar.visible;
            if ui
                .add(egui::Checkbox::new(
                    &mut visible,
                    tr("Panneau latéral", "Side panel"),
                ))
                .on_hover_text(shortcut(Modifiers::COMMAND, Key::B))
                .changed()
            {
                self.sidebar.visible = visible;
            }
            let (label, other) = match self.sidebar.side {
                Side::Left => (
                    tr("Placer le panneau à droite", "Move side panel to the right"),
                    Side::Right,
                ),
                Side::Right => (
                    tr("Placer le panneau à gauche", "Move side panel to the left"),
                    Side::Left,
                ),
            };
            if ui.button(label).clicked() {
                self.dock(other);
            }
            let mut terminal = self.terminals.visible && !self.terminals.sessions.is_empty();
            if ui
                .add(egui::Checkbox::new(
                    &mut terminal,
                    tr("Terminal", "Terminal"),
                ))
                .on_hover_text("Ctrl+`")
                .changed()
            {
                self.toggle_terminal(&ctx);
            }
            ui.separator();
            let mut dark = self.dark;
            if ui
                .checkbox(&mut dark, tr("Mode sombre", "Dark mode"))
                .changed()
            {
                self.set_dark(&ctx, dark);
            }
            let mut animations = motion::enabled();
            if ui
                .checkbox(&mut animations, tr("Animations", "Animations"))
                .on_hover_text(tr(
                    "Suit par défaut le réglage « Effets d'animation » du système.",
                    "Follows the system's animation effects setting by default.",
                ))
                .changed()
            {
                self.animations = Some(animations);
                motion::set_enabled(&ctx, animations);
            }
            ui.menu_button(tr("Langue", "Language"), |ui| {
                for lang in Lang::ALL {
                    if ui.radio(i18n::lang() == lang, lang.native_name()).clicked() {
                        self.set_language(lang);
                        ui.close();
                    }
                }
            });
        });

        ui.menu_button(tr("Terminal", "Terminal"), |ui| {
            if ui
                .add(item(
                    tr("Nouveau terminal", "New terminal"),
                    "Ctrl+Shift+`".into(),
                ))
                .clicked()
            {
                self.open_terminal(None, &ctx);
            }
            if ui
                .add_enabled(
                    !self.terminals.sessions.is_empty(),
                    egui::Button::new(tr("Fermer le terminal", "Close terminal")),
                )
                .clicked()
            {
                let active = self.terminals.active;
                self.terminals.close(active);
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
            for line in shortcut_help() {
                ui.label(line);
            }
        });
    }

    // ── Panels ─────────────────────────────────────────────────────────────

    fn terminal_panel(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        let c = theme::pal();
        let full = ui.max_rect();
        let bar = Rect::from_min_size(full.min, vec2(full.width(), TERMINAL_BAR));
        let (mut activate, mut close, mut new, mut hide) = (None, None, false, false);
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
                    if theme::icon_button(
                        ui,
                        Icon::ChevronDown,
                        tr("Masquer (Ctrl+`)", "Hide (Ctrl+`)"),
                    )
                    .clicked()
                    {
                        hide = true;
                    }
                    if theme::icon_button(
                        ui,
                        Icon::Plus,
                        tr(
                            "Nouveau terminal (Ctrl+Shift+`)",
                            "New terminal (Ctrl+Shift+`)",
                        ),
                    )
                    .clicked()
                    {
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
        if self.workspace.is_none() && self.editor.docs.is_empty() {
            welcome::show(self, ui);
            return;
        }
        if self.editor.docs.is_empty() {
            empty_hint(ui, full);
            return;
        }

        let bar = Rect::from_min_size(full.min, vec2(full.width(), TAB_BAR));
        ui.painter().rect_filled(bar, CornerRadius::ZERO, c.panel);
        let tabs_rect = Rect::from_min_max(pos2(bar.left() + 6.0, bar.top() + 6.0), bar.max);
        let action = ui
            .scope_builder(UiBuilder::new().max_rect(tabs_rect), |ui| {
                tabs::show(&self.editor, ui)
            })
            .inner;
        match action {
            Some(TabAction::Activate(i)) => {
                self.editor.active = i;
                if let Some(doc) = self.editor.active() {
                    self.focus_next = Some(editor_id(&doc.path));
                }
            }
            Some(TabAction::Close(i)) => self.request(Pending::CloseTab(i), &ctx),
            None => {}
        }

        let area = Rect::from_min_max(pos2(full.left(), bar.bottom()), full.max);
        if let Some(doc) = self.editor.active_mut() {
            let id = editor_id(&doc.path);
            ui.scope_builder(UiBuilder::new().max_rect(area), |ui| {
                view::show(doc, ui, id)
            });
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
                        ui.label(RichText::new(&toast.text).color(text));
                    });
            });
    }

    fn pending_modal(&mut self, ctx: &egui::Context) {
        let Some(action) = self.pending.clone() else {
            return;
        };
        let involved: Vec<usize> = match &action {
            Pending::CloseTab(i) => vec![*i],
            _ => (0..self.editor.docs.len())
                .filter(|&i| self.editor.docs[i].is_dirty())
                .collect(),
        };
        let names: Vec<String> = involved
            .iter()
            .filter_map(|&i| self.editor.docs.get(i).map(|d| d.name.clone()))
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
                if self.save_docs(&involved) {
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
fn empty_hint(ui: &mut Ui, full: Rect) {
    let c = theme::pal();
    let column = Rect::from_center_size(
        full.center(),
        vec2(360.0_f32.min(full.width() - 32.0), 220.0),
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
            for line in shortcut_help() {
                ui.label(RichText::new(line).color(c.body));
            }
        },
    );
}

fn shortcut_help() -> [&'static str; 6] {
    [
        tr("Ctrl+O   ouvrir un dossier", "Ctrl+O   open a folder"),
        tr(
            "Ctrl+B   afficher le panneau latéral",
            "Ctrl+B   show the side panel",
        ),
        tr("Ctrl+`   ouvrir le terminal", "Ctrl+`   open the terminal"),
        tr("Ctrl+S   enregistrer", "Ctrl+S   save"),
        tr("Ctrl+W   fermer l'onglet", "Ctrl+W   close the tab"),
        tr("Ctrl+Tab   onglet suivant", "Ctrl+Tab   next tab"),
    ]
}

/// Settings kept between sessions (eframe's app storage).
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(default)]
struct Prefs {
    lang: Lang,
    dark: bool,
    side: Side,
    sidebar_visible: bool,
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
            animations: self.animations,
            recent: self.recent.clone(),
            last_folder: self.workspace.as_ref().map(|w| w.root.clone()),
        };
        eframe::set_value(storage, PREFS_KEY, &prefs);
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.now = ctx.input(|i| i.time);
        self.handle_close(&ctx);
        self.dropped_files(&ctx);
        if let Some(ws) = &mut self.workspace {
            ws.poll(&ctx);
        }
        self.terminals.poll(&ctx);
        self.shortcuts(&ctx);
        self.update_title(&ctx);
        if let Some(id) = self.focus_next.take() {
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
        self.show_toast(&ctx);
        self.pending_modal(&ctx);
    }
}
