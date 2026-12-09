//! User settings: how the editor, the terminal and the window behave.
//!
//! They are edited on the Settings page (a tab, `Ctrl+,`) or found from the command
//! palette by typing `>` and the setting's name. They are saved with the app's other
//! preferences. Each setting is described once in [`ALL`] (title, help, section), which
//! both the Settings page and the palette read.

use crate::i18n::tr;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Code and terminal text size, in points.
    pub font_size: f32,
    /// Zoom of the whole interface (1 = 100 %).
    pub zoom: f32,
    /// Indentation width for files that do not show their own.
    pub tab_size: usize,
    /// Wrap long lines at the edge of the editor.
    pub word_wrap: bool,
    pub line_numbers: bool,
    pub highlight_line: bool,
    /// Colour keywords, functions, strings, comments… by language.
    pub syntax_colours: bool,
    /// The text cursor glides to clicks and arrow moves.
    pub smooth_caret: bool,
    /// …and also while typing.
    pub caret_while_typing: bool,
    /// Animations on or off; `None` follows the system setting.
    pub animations: Option<bool>,
    /// Format a file (Formatting extension) each time it is saved.
    pub format_on_save: bool,
    /// Save edited files a moment after typing stops, and when the window loses focus.
    pub auto_save: bool,
    /// Show suggestions while typing (Suggestions extension); Ctrl+Space always works.
    pub suggest_while_typing: bool,
    /// Reopen the last folder at startup.
    pub restore_folder: bool,
    /// Program of the integrated terminal; empty: PowerShell 7, else Windows PowerShell
    /// (Windows), `$SHELL` elsewhere.
    pub shell: String,
    /// Shortcuts changed by the user: command id → shortcut (empty: none).
    pub keybindings: BTreeMap<String, String>,
    /// Extensions turned on or off by the user: extension id → enabled.
    pub extensions: BTreeMap<String, bool>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            font_size: 13.0,
            zoom: 1.0,
            tab_size: 4,
            word_wrap: false,
            line_numbers: true,
            highlight_line: true,
            syntax_colours: true,
            smooth_caret: true,
            caret_while_typing: false,
            animations: None,
            format_on_save: false,
            auto_save: true,
            suggest_while_typing: true,
            restore_folder: true,
            shell: String::new(),
            keybindings: BTreeMap::new(),
            extensions: BTreeMap::new(),
        }
    }
}

pub const FONT_SIZES: std::ops::RangeInclusive<f32> = 9.0..=28.0;
pub const ZOOMS: std::ops::RangeInclusive<f32> = 0.7..=2.0;

impl Settings {
    /// Keep values in range (settings files can be edited or come from older versions).
    pub fn sanitize(&mut self) {
        self.font_size = self.font_size.clamp(*FONT_SIZES.start(), *FONT_SIZES.end());
        self.zoom = self.zoom.clamp(*ZOOMS.start(), *ZOOMS.end());
        self.tab_size = self.tab_size.clamp(1, 16);
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Section {
    Editor,
    Appearance,
    Terminal,
    Files,
    Shortcuts,
}

impl Section {
    pub const ALL: [Section; 5] = [
        Section::Editor,
        Section::Appearance,
        Section::Terminal,
        Section::Files,
        Section::Shortcuts,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Section::Editor => tr("Éditeur", "Editor"),
            Section::Appearance => tr("Apparence", "Appearance"),
            Section::Terminal => tr("Terminal", "Terminal"),
            Section::Files => tr("Fichiers", "Files"),
            Section::Shortcuts => tr("Raccourcis clavier", "Keyboard shortcuts"),
        }
    }
}

/// Identifies one setting (Settings page row, palette entry).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Key {
    FontSize,
    TabSize,
    WordWrap,
    LineNumbers,
    HighlightLine,
    SyntaxColours,
    SmoothCaret,
    CaretWhileTyping,
    SuggestWhileTyping,
    Theme,
    Language,
    Zoom,
    Animations,
    Shell,
    FormatOnSave,
    AutoSave,
    RestoreFolder,
    Keybindings,
}

pub struct Info {
    pub key: Key,
    pub section: Section,
    title: (&'static str, &'static str),
    help: (&'static str, &'static str),
}

impl Info {
    pub fn title(&self) -> &'static str {
        tr(self.title.0, self.title.1)
    }
    pub fn help(&self) -> &'static str {
        tr(self.help.0, self.help.1)
    }
}

const fn info(
    key: Key,
    section: Section,
    title: (&'static str, &'static str),
    help: (&'static str, &'static str),
) -> Info {
    Info {
        key,
        section,
        title,
        help,
    }
}

/// Every setting, in Settings page order.
pub const ALL: &[Info] = &[
    info(
        Key::FontSize,
        Section::Editor,
        ("Taille de police", "Font size"),
        (
            "Taille du code et du terminal, en points.",
            "Size of the code and the terminal text, in points.",
        ),
    ),
    info(
        Key::TabSize,
        Section::Editor,
        ("Taille des tabulations", "Tab size"),
        (
            "Largeur d'un niveau d'indentation quand le fichier n'en impose pas.",
            "Width of one indentation level when the file does not set one.",
        ),
    ),
    info(
        Key::WordWrap,
        Section::Editor,
        ("Retour à la ligne automatique", "Word wrap"),
        (
            "Coupe les lignes trop longues au bord de l'éditeur (Alt+Z).",
            "Wraps long lines at the edge of the editor (Alt+Z).",
        ),
    ),
    info(
        Key::LineNumbers,
        Section::Editor,
        ("Numéros de ligne", "Line numbers"),
        (
            "Affiche les numéros dans la marge.",
            "Shows numbers in the margin.",
        ),
    ),
    info(
        Key::HighlightLine,
        Section::Editor,
        ("Surligner la ligne courante", "Highlight current line"),
        (
            "Fond léger derrière la ligne du curseur.",
            "A light fill behind the cursor's line.",
        ),
    ),
    info(
        Key::SyntaxColours,
        Section::Editor,
        ("Coloration syntaxique", "Syntax colouring"),
        (
            "Colore les mots-clés, fonctions, types, variables, chaînes et commentaires selon le langage du fichier.",
            "Colours keywords, functions, types, variables, strings and comments by the file's language.",
        ),
    ),
    info(
        Key::SmoothCaret,
        Section::Editor,
        ("Curseur fluide", "Smooth cursor"),
        (
            "Le curseur glisse vers les clics et les déplacements au clavier.",
            "The cursor glides to clicks and keyboard moves.",
        ),
    ),
    info(
        Key::CaretWhileTyping,
        Section::Editor,
        (
            "Animer le curseur pendant la frappe",
            "Animate the cursor while typing",
        ),
        (
            "Le curseur glisse aussi à chaque caractère tapé.",
            "The cursor also glides with each character typed.",
        ),
    ),
    info(
        Key::SuggestWhileTyping,
        Section::Editor,
        ("Suggestions pendant la frappe", "Suggestions while typing"),
        (
            "Propose des complétions en tapant (extension Suggestions). Ctrl+Espace les affiche toujours.",
            "Offers completions as you type (Suggestions extension). Ctrl+Space always shows them.",
        ),
    ),
    info(
        Key::Theme,
        Section::Appearance,
        ("Thème", "Theme"),
        ("Sombre ou clair.", "Dark or light."),
    ),
    info(
        Key::Language,
        Section::Appearance,
        ("Langue", "Language"),
        ("Langue de l'interface.", "Language of the interface."),
    ),
    info(
        Key::Zoom,
        Section::Appearance,
        ("Zoom de l'interface", "Interface zoom"),
        (
            "Agrandit toute la fenêtre (Ctrl+= et Ctrl+-).",
            "Scales the whole window (Ctrl+= and Ctrl+-).",
        ),
    ),
    info(
        Key::Animations,
        Section::Appearance,
        ("Animations", "Animations"),
        (
            "Panneaux, onglets et curseur animés. Par défaut, suit le réglage « Effets d'animation » du système.",
            "Animated panels, tabs and cursor. By default, follows the system's animation effects setting.",
        ),
    ),
    info(
        Key::Shell,
        Section::Terminal,
        ("Programme du terminal", "Terminal program"),
        (
            "Vide : PowerShell 7, sinon Windows PowerShell (Windows), $SHELL ailleurs. Pris en compte au prochain terminal.",
            "Empty: PowerShell 7, else Windows PowerShell (Windows), $SHELL elsewhere. Used by the next terminal.",
        ),
    ),
    info(
        Key::FormatOnSave,
        Section::Files,
        ("Formater à l'enregistrement", "Format on save"),
        (
            "Formate le fichier quand vous l'enregistrez (Ctrl+S), pas à l'enregistrement automatique (extension Formatage).",
            "Formats the file when you save it (Ctrl+S), not on auto save (Formatting extension).",
        ),
    ),
    info(
        Key::AutoSave,
        Section::Files,
        ("Enregistrement automatique", "Auto save"),
        (
            "Enregistre les fichiers modifiés une seconde après la dernière frappe, et quand la fenêtre perd le focus.",
            "Saves edited files one second after you stop typing, and when the window loses focus.",
        ),
    ),
    info(
        Key::RestoreFolder,
        Section::Files,
        ("Rouvrir le dernier dossier", "Reopen the last folder"),
        (
            "Au démarrage, rouvre le dossier de la dernière session.",
            "At startup, reopens the last session's folder.",
        ),
    ),
    info(
        Key::Keybindings,
        Section::Shortcuts,
        ("Raccourcis clavier", "Keyboard shortcuts"),
        (
            "Cliquez sur un raccourci, appuyez sur la nouvelle combinaison, puis validez.",
            "Click a shortcut, press the new key combination, then apply it.",
        ),
    ),
];

pub fn info_of(key: Key) -> &'static Info {
    ALL.iter()
        .find(|i| i.key == key)
        .expect("every key is described")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_setting_is_described_once() {
        let keys: Vec<Key> = ALL.iter().map(|i| i.key).collect();
        for (i, k) in keys.iter().enumerate() {
            assert!(!keys[i + 1..].contains(k), "{k:?} described twice");
        }
        assert_eq!(keys.len(), 18);
    }

    #[test]
    fn out_of_range_values_are_clamped() {
        let mut s = Settings {
            font_size: 200.0,
            zoom: 0.0,
            tab_size: 0,
            ..Settings::default()
        };
        s.sanitize();
        assert_eq!(s.font_size, 28.0);
        assert_eq!(s.zoom, 0.7);
        assert_eq!(s.tab_size, 1);
    }

    #[test]
    fn partial_settings_load_with_defaults_for_the_rest() {
        // Settings saved by an older version miss the newer fields.
        let s: Settings = toml::from_str("font_size = 15.0\nword_wrap = true").unwrap();
        assert_eq!(s.font_size, 15.0);
        assert!(s.word_wrap);
        assert_eq!(s.tab_size, Settings::default().tab_size);
    }
}
