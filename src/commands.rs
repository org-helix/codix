//! Every action of the app as a named command with its keyboard shortcuts.
//!
//! The command palette lists them, the Settings page rebinds them, and the app runs the
//! one whose shortcut was pressed. Shortcuts are stored as text (`"Ctrl+Shift+P"`);
//! `Ctrl` means Cmd on macOS.

use crate::i18n::tr;
use eframe::egui::{Event, Key, Modifiers};
use std::collections::BTreeMap;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Command {
    ShowCommands,
    QuickOpen,
    OpenFolder,
    CloseFolder,
    Save,
    CloseTab,
    NextTab,
    PreviousTab,
    ToggleSidebar,
    MoveSidebar,
    ToggleTerminal,
    NewTerminal,
    OpenSettings,
    OpenShortcuts,
    OpenExtensions,
    ImportExtension,
    FormatDocument,
    TriggerSuggest,
    Find,
    Replace,
    FindNext,
    FindPrevious,
    GoToLine,
    SearchFolder,
    NewFile,
    NewFolder,
    Rename,
    ToggleWordWrap,
    TogglePreview,
    PreviewToSide,
    ToggleTheme,
    ToggleAnimations,
    ZoomIn,
    ZoomOut,
    ZoomReset,
    Quit,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Category {
    General,
    File,
    View,
    Terminal,
    Editor,
    Extensions,
}

impl Category {
    pub fn title(self) -> &'static str {
        match self {
            Category::General => tr("Général", "General"),
            Category::File => tr("Fichier", "File"),
            Category::View => tr("Affichage", "View"),
            Category::Terminal => tr("Terminal", "Terminal"),
            Category::Editor => tr("Éditeur", "Editor"),
            Category::Extensions => tr("Extensions", "Extensions"),
        }
    }
}

pub struct Info {
    pub command: Command,
    /// Stable name, used to save rebinding.
    pub id: &'static str,
    pub category: Category,
    title: (&'static str, &'static str),
    /// Default shortcuts, as text.
    pub defaults: &'static [&'static str],
    /// Also runs while the terminal has the keyboard (otherwise the keys go to the shell).
    pub global: bool,
}

impl Info {
    pub fn title(&self) -> &'static str {
        tr(self.title.0, self.title.1)
    }
}

const fn cmd(
    command: Command,
    id: &'static str,
    category: Category,
    title: (&'static str, &'static str),
    defaults: &'static [&'static str],
    global: bool,
) -> Info {
    Info {
        command,
        id,
        category,
        title,
        defaults,
        global,
    }
}

use Category as C;
use Command as K;

pub const ALL: &[Info] = &[
    cmd(
        K::ShowCommands,
        "palette.commands",
        C::General,
        ("Afficher toutes les commandes", "Show all commands"),
        &["Ctrl+Shift+P", "F1"],
        true,
    ),
    cmd(
        K::QuickOpen,
        "palette.files",
        C::General,
        ("Aller au fichier…", "Go to file…"),
        &["Ctrl+P"],
        true,
    ),
    cmd(
        K::OpenFolder,
        "file.openFolder",
        C::File,
        ("Ouvrir un dossier…", "Open folder…"),
        &["Ctrl+O"],
        true,
    ),
    cmd(
        K::CloseFolder,
        "file.closeFolder",
        C::File,
        ("Fermer le dossier", "Close folder"),
        &[],
        false,
    ),
    cmd(
        K::Save,
        "file.save",
        C::File,
        ("Enregistrer", "Save"),
        &["Ctrl+S"],
        false,
    ),
    cmd(
        K::CloseTab,
        "file.closeTab",
        C::File,
        ("Fermer l'onglet", "Close tab"),
        &["Ctrl+W"],
        false,
    ),
    cmd(
        K::NextTab,
        "view.nextTab",
        C::View,
        ("Onglet suivant", "Next tab"),
        &["Ctrl+Tab", "Ctrl+PageDown"],
        false,
    ),
    cmd(
        K::PreviousTab,
        "view.previousTab",
        C::View,
        ("Onglet précédent", "Previous tab"),
        &["Ctrl+Shift+Tab", "Ctrl+PageUp"],
        false,
    ),
    cmd(
        K::ToggleSidebar,
        "view.toggleSidebar",
        C::View,
        (
            "Afficher ou masquer le panneau latéral",
            "Show or hide the side panel",
        ),
        &["Ctrl+B"],
        true,
    ),
    cmd(
        K::MoveSidebar,
        "view.moveSidebar",
        C::View,
        (
            "Déplacer le panneau latéral de l'autre côté",
            "Move the side panel to the other side",
        ),
        &[],
        true,
    ),
    cmd(
        K::ToggleTerminal,
        "terminal.toggle",
        C::Terminal,
        (
            "Afficher ou masquer le terminal",
            "Show or hide the terminal",
        ),
        &["Ctrl+Backtick", "Ctrl+J"],
        true,
    ),
    cmd(
        K::NewTerminal,
        "terminal.new",
        C::Terminal,
        ("Nouveau terminal", "New terminal"),
        &["Ctrl+Shift+Backtick"],
        true,
    ),
    cmd(
        K::OpenSettings,
        "settings.open",
        C::General,
        ("Ouvrir les réglages", "Open settings"),
        &["Ctrl+Comma"],
        true,
    ),
    cmd(
        K::OpenShortcuts,
        "settings.shortcuts",
        C::General,
        ("Modifier les raccourcis clavier", "Edit keyboard shortcuts"),
        &[],
        true,
    ),
    cmd(
        K::OpenExtensions,
        "extensions.open",
        C::Extensions,
        ("Afficher les extensions", "Show extensions"),
        &["Ctrl+Shift+X"],
        true,
    ),
    cmd(
        K::ImportExtension,
        "extensions.import",
        C::Extensions,
        ("Importer une extension…", "Import an extension…"),
        &[],
        true,
    ),
    cmd(
        K::FormatDocument,
        "editor.format",
        C::Editor,
        ("Formater le document", "Format document"),
        &["Shift+Alt+F"],
        false,
    ),
    cmd(
        K::TriggerSuggest,
        "editor.suggest",
        C::Editor,
        ("Afficher les suggestions", "Show suggestions"),
        &["Ctrl+Space"],
        false,
    ),
    cmd(
        K::ToggleWordWrap,
        "editor.toggleWordWrap",
        C::Editor,
        (
            "Activer ou désactiver le retour à la ligne",
            "Toggle word wrap",
        ),
        &["Alt+Z"],
        false,
    ),
    cmd(
        K::TogglePreview,
        "markdown.togglePreview",
        C::View,
        (
            "Markdown : basculer entre source et aperçu",
            "Markdown: toggle source and preview",
        ),
        &["Ctrl+Shift+V"],
        false,
    ),
    cmd(
        K::PreviewToSide,
        "markdown.previewToSide",
        C::View,
        (
            "Markdown : afficher l'aperçu à côté",
            "Markdown: open preview to the side",
        ),
        // Ctrl+K V in VS Code; codix has no two-key shortcuts.
        &["Ctrl+Alt+V"],
        false,
    ),
    cmd(
        K::ToggleTheme,
        "view.toggleTheme",
        C::View,
        ("Basculer thème sombre / clair", "Toggle dark / light theme"),
        &[],
        true,
    ),
    cmd(
        K::ToggleAnimations,
        "view.toggleAnimations",
        C::View,
        ("Activer ou désactiver les animations", "Toggle animations"),
        &[],
        true,
    ),
    cmd(
        K::ZoomIn,
        "view.zoomIn",
        C::View,
        ("Zoom avant", "Zoom in"),
        &["Ctrl+Equals", "Ctrl+Plus"],
        true,
    ),
    cmd(
        K::ZoomOut,
        "view.zoomOut",
        C::View,
        ("Zoom arrière", "Zoom out"),
        &["Ctrl+Minus"],
        true,
    ),
    cmd(
        K::ZoomReset,
        "view.zoomReset",
        C::View,
        ("Réinitialiser le zoom", "Reset zoom"),
        &["Ctrl+0"],
        true,
    ),
    cmd(
        K::Find,
        "edit.find",
        C::Editor,
        ("Rechercher dans le fichier", "Find in file"),
        &["Ctrl+F"],
        false,
    ),
    cmd(
        K::Replace,
        "edit.replace",
        C::Editor,
        ("Rechercher et remplacer", "Find and replace"),
        &["Ctrl+H"],
        false,
    ),
    cmd(
        K::FindNext,
        "edit.findNext",
        C::Editor,
        ("Résultat suivant", "Next match"),
        &["F3"],
        false,
    ),
    cmd(
        K::FindPrevious,
        "edit.findPrevious",
        C::Editor,
        ("Résultat précédent", "Previous match"),
        &["Shift+F3"],
        false,
    ),
    cmd(
        K::GoToLine,
        "edit.goToLine",
        C::Editor,
        ("Aller à la ligne…", "Go to line…"),
        &["Ctrl+G"],
        false,
    ),
    cmd(
        K::SearchFolder,
        "search.folder",
        C::General,
        ("Rechercher dans le dossier", "Search in folder"),
        &["Ctrl+Shift+F"],
        true,
    ),
    cmd(
        K::NewFile,
        "file.newFile",
        C::File,
        ("Nouveau fichier…", "New file…"),
        &["Ctrl+N"],
        true,
    ),
    cmd(
        K::NewFolder,
        "file.newFolder",
        C::File,
        ("Nouveau dossier…", "New folder…"),
        &[],
        true,
    ),
    cmd(
        K::Rename,
        "file.rename",
        C::File,
        ("Renommer…", "Rename…"),
        &["F2"],
        false,
    ),
    cmd(
        K::Quit,
        "app.quit",
        C::General,
        ("Quitter", "Quit"),
        &[],
        true,
    ),
];

pub fn info(command: Command) -> &'static Info {
    ALL.iter()
        .find(|i| i.command == command)
        .expect("every command is described")
}

// ── Shortcuts ──────────────────────────────────────────────────────────────

/// A key with modifiers. `ctrl` is Cmd on macOS.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Shortcut {
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
    pub key: Key,
}

impl Shortcut {
    /// `"Ctrl+Shift+P"`, `"Shift+Alt+F"`, `"Ctrl+Backtick"`. Key names are egui's
    /// (`Comma`, `Equals`, `PageDown`…); single symbols work too.
    pub fn parse(text: &str) -> Option<Self> {
        let mut s = Shortcut {
            ctrl: false,
            shift: false,
            alt: false,
            key: Key::Escape,
        };
        let mut key = None;
        for part in text.split('+').map(str::trim) {
            match part.to_ascii_lowercase().as_str() {
                "ctrl" | "cmd" | "control" | "⌘" => s.ctrl = true,
                "shift" | "⇧" => s.shift = true,
                "alt" | "option" | "⌥" => s.alt = true,
                "" => return None,
                _ => key = Some(Key::from_name(part)?),
            }
        }
        s.key = key?;
        Some(s)
    }

    /// Text that [`Self::parse`] reads back.
    pub fn to_text(self) -> String {
        let mut out = String::new();
        if self.ctrl {
            out.push_str("Ctrl+");
        }
        if self.shift {
            out.push_str("Shift+");
        }
        if self.alt {
            out.push_str("Alt+");
        }
        out.push_str(self.key.name());
        out
    }

    /// For people: `Ctrl+Shift+P`, `Ctrl+,` (`⌘` on macOS).
    pub fn label(self) -> String {
        let mut out = String::new();
        if self.ctrl {
            out.push_str(if cfg!(target_os = "macos") {
                "⌘"
            } else {
                "Ctrl+"
            });
        }
        if self.shift {
            out.push_str("Shift+");
        }
        if self.alt {
            out.push_str(if cfg!(target_os = "macos") {
                "⌥"
            } else {
                "Alt+"
            });
        }
        out.push_str(match self.key {
            Key::Backtick => "`",
            Key::Space => tr("Espace", "Space"),
            k => k.symbol_or_name(),
        });
        out
    }

    /// From a key press. Modifier-only presses give nothing.
    pub fn from_press(key: Key, m: Modifiers) -> Self {
        Self {
            ctrl: m.command,
            shift: m.shift,
            alt: m.alt,
            key,
        }
    }

    /// The key of the event and exactly these modifiers. The key left of 1 counts by
    /// position (` on QWERTY, ² on AZERTY), as VS Code does for its terminal shortcut.
    pub fn matches(self, key: Key, physical: Option<Key>, m: Modifiers) -> bool {
        let same_key =
            key == self.key || (self.key == Key::Backtick && physical == Some(Key::Backtick));
        same_key && m.command == self.ctrl && m.shift == self.shift && m.alt == self.alt
    }
}

/// Shortcuts in effect: defaults, replaced per command by the user's choices.
pub struct Keymap {
    bindings: Vec<(Command, Shortcut)>,
}

impl Keymap {
    pub fn new(overrides: &BTreeMap<String, String>) -> Self {
        let mut bindings = Vec::new();
        for info in ALL {
            match overrides.get(info.id) {
                Some(text) => bindings.extend(Shortcut::parse(text).map(|s| (info.command, s))),
                None => bindings.extend(
                    info.defaults
                        .iter()
                        .filter_map(|t| Shortcut::parse(t))
                        .map(|s| (info.command, s)),
                ),
            }
        }
        Self { bindings }
    }

    /// Main shortcut of a command, for menus and the palette.
    pub fn shortcut(&self, command: Command) -> Option<Shortcut> {
        self.bindings
            .iter()
            .find(|(c, _)| *c == command)
            .map(|(_, s)| *s)
    }

    pub fn label(&self, command: Command) -> String {
        self.shortcut(command)
            .map(Shortcut::label)
            .unwrap_or_default()
    }

    /// Other commands already on `shortcut`.
    pub fn conflicts(&self, shortcut: Shortcut, except: Command) -> Vec<Command> {
        self.bindings
            .iter()
            .filter(|(c, s)| *s == shortcut && *c != except)
            .map(|(c, _)| *c)
            .collect()
    }

    /// Take the key presses bound to commands out of `events` and return those commands.
    /// With `terminal` (the terminal has the keyboard), only global commands are taken.
    pub fn take(&self, events: &mut Vec<Event>, terminal: bool) -> Vec<Command> {
        let mut run = Vec::new();
        events.retain(|e| {
            let Event::Key {
                key,
                physical_key,
                pressed,
                modifiers,
                ..
            } = e
            else {
                return true;
            };
            let hit = self.bindings.iter().find(|(c, s)| {
                s.matches(*key, *physical_key, *modifiers) && (!terminal || info(*c).global)
            });
            match hit {
                Some((c, _)) => {
                    if *pressed {
                        run.push(*c);
                    }
                    false
                }
                None => true,
            }
        });
        run
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_default_shortcut_parses_and_reads_back() {
        for info in ALL {
            for text in info.defaults {
                let s = Shortcut::parse(text).unwrap_or_else(|| panic!("{text} does not parse"));
                assert_eq!(Shortcut::parse(&s.to_text()), Some(s), "{text}");
            }
        }
    }

    #[test]
    fn ids_are_unique_and_defaults_do_not_clash() {
        let keymap = Keymap::new(&BTreeMap::new());
        for (i, a) in ALL.iter().enumerate() {
            assert!(ALL[i + 1..].iter().all(|b| b.id != a.id), "{} twice", a.id);
        }
        for (c, s) in &keymap.bindings {
            assert!(
                keymap.conflicts(*s, *c).is_empty(),
                "{} clashes",
                s.to_text()
            );
        }
    }

    #[test]
    fn user_bindings_replace_defaults_and_can_remove_them() {
        let mut overrides = BTreeMap::new();
        overrides.insert("palette.commands".to_owned(), "Shift+Alt+P".to_owned());
        overrides.insert("file.save".to_owned(), String::new());
        let keymap = Keymap::new(&overrides);
        // The stored text, not the label: labels use ⌘ and ⌥ on macOS.
        assert_eq!(
            keymap
                .shortcut(Command::ShowCommands)
                .map(Shortcut::to_text),
            Some("Shift+Alt+P".to_owned())
        );
        assert_eq!(keymap.shortcut(Command::Save), None);
    }

    #[test]
    fn takes_bound_presses_and_leaves_the_rest() {
        let keymap = Keymap::new(&BTreeMap::new());
        let press = |key, modifiers| Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        };
        let ctrl_shift = Modifiers::COMMAND | Modifiers::SHIFT;
        let mut events = vec![
            press(Key::P, ctrl_shift),
            press(Key::P, Modifiers::NONE),
            press(Key::S, Modifiers::COMMAND),
        ];
        let run = keymap.take(&mut events, false);
        assert_eq!(run, [Command::ShowCommands, Command::Save]);
        assert_eq!(events.len(), 1, "typing P stays for the editor");

        // In the terminal, Ctrl+S goes to the shell; the palette still opens.
        let mut events = vec![press(Key::S, Modifiers::COMMAND), press(Key::P, ctrl_shift)];
        assert_eq!(keymap.take(&mut events, true), [Command::ShowCommands]);
        assert_eq!(events.len(), 1);
    }

    #[test]
    fn the_terminal_key_works_by_position() {
        let s = Shortcut::parse("Ctrl+Backtick").unwrap();
        // AZERTY: the key left of 1 is ², which egui reports with physical Backtick.
        assert!(s.matches(Key::Quote, Some(Key::Backtick), Modifiers::COMMAND));
        assert!(!s.matches(Key::Backtick, None, Modifiers::NONE));
    }
}
