//! Helix look for egui: Helix colour palette on Dusk DS structure
//! (Bricolage Grotesque titles, Geist text, Geist Mono code, 4 px grid, radii 8/12/16,
//! no drop shadows, depth from translucent fills instead of borders).
//!
//! Copied from netlix (`org-helix/netlix`, `src/theme.rs`) and extended for an editor:
//! file-type tints for the explorer icons and an ANSI palette for the terminal.
//! This is the only place colours are defined; UI code reads them through [`pal`].
//!
//! Two variants share every rule and differ only in colour:
//! - dark (default): the "dark Helix sky" — deepened ink canvas, Pale Amber text at a
//!   few opacities, Red accent, Blush focus;
//! - light: Pale Amber canvas, ink text, Red accent.

use eframe::egui::{
    self, Button, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Margin,
    Response, RichText, Shadow, Stroke, TextStyle, Ui, vec2,
};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

// ── Helix brand palette ────────────────────────────────────────────────────
const RED: Color32 = Color32::from_rgb(0xB2, 0x4E, 0x30); // the only action accent
const RUST: Color32 = Color32::from_rgb(0x86, 0x3B, 0x24); // Red under the pointer
const INK: Color32 = Color32::from_rgb(0x32, 0x29, 0x21);
const AMBER: Color32 = Color32::from_rgb(0xFA, 0xF6, 0xED);
const PAPER: Color32 = Color32::from_rgb(0xFF, 0xFF, 0xFF);
const DUSTY: Color32 = Color32::from_rgb(0x63, 0x52, 0x42);
const PALE_ORANGE: Color32 = Color32::from_rgb(0xEC, 0xD3, 0xCB);
const BLUSH: Color32 = Color32::from_rgb(0xDC, 0xAF, 0xA2);

const fn ink(alpha: u8) -> Color32 {
    Color32::from_rgba_unmultiplied_const(0x32, 0x29, 0x21, alpha)
}
const fn amber(alpha: u8) -> Color32 {
    Color32::from_rgba_unmultiplied_const(0xFA, 0xF6, 0xED, alpha)
}
const fn rgb(hex: u32) -> Color32 {
    Color32::from_rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

/// Colours of the file-type icons, one per family of files (see `icons.rs`).
/// Every tint reaches 3:1 (WCAG non-text contrast) on the panel and on the selection.
pub struct Tints {
    /// Compiled languages: Rust, C, Go, Java…
    pub lang: Color32,
    /// Scripts and the web: JavaScript, Python, HTML, CSS, shell…
    pub script: Color32,
    /// Configuration and data: TOML, JSON, YAML…
    pub config: Color32,
    /// Documents: Markdown, text, licences.
    pub doc: Color32,
    /// Images, sound, video, fonts.
    pub media: Color32,
    /// Archives, binaries and generated folders.
    pub archive: Color32,
    /// Version control and secrets: Git, lock files, `.env`.
    pub special: Color32,
    /// Plain folders.
    pub folder: Color32,
}

/// The 16 ANSI colours of the terminal, then its default foreground and cursor.
pub struct Ansi {
    pub normal: [Color32; 8],
    pub bright: [Color32; 8],
    pub foreground: Color32,
    pub cursor: Color32,
}

/// Colours of the code, one per [`crate::syntax::Kind`]. Every one reaches WCAG AA on
/// the canvas, and 3:1 on the selection.
pub struct Syntax {
    pub comment: Color32,
    pub keyword: Color32,
    pub string: Color32,
    pub escape: Color32,
    pub number: Color32,
    pub function: Color32,
    pub type_: Color32,
    pub variable: Color32,
    pub property: Color32,
    pub meta: Color32,
    pub tag: Color32,
}

impl Syntax {
    pub fn colour(&self, kind: crate::syntax::Kind, text: Color32) -> Color32 {
        use crate::syntax::Kind;
        match kind {
            Kind::Text => text,
            Kind::Comment => self.comment,
            Kind::Keyword => self.keyword,
            Kind::String => self.string,
            Kind::Escape => self.escape,
            Kind::Number | Kind::Constant => self.number,
            Kind::Function | Kind::Heading => self.function,
            Kind::Type => self.type_,
            Kind::Variable => self.variable,
            Kind::Property => self.property,
            Kind::Meta => self.meta,
            Kind::Tag => self.tag,
        }
    }
}

/// Semantic colours. UI code only ever reads these, through [`pal`].
pub struct Palette {
    pub dark: bool,
    /// Behind the editor and the welcome screen.
    pub canvas: Color32,
    /// Title bar, side panel, tab bar, terminal, menus, dialogs.
    pub panel: Color32,
    /// Raised blocks on the canvas (shared Helix palette; not used by codix yet).
    #[allow(dead_code)]
    pub tile: Color32,
    /// Text fields.
    pub field: Color32,
    /// Titles, labels, icons.
    pub text: Color32,
    /// Running text (the file being edited).
    pub body: Color32,
    /// Secondary text (meta, hints, line numbers).
    pub muted: Color32,
    pub faint: Color32,
    pub fill: Color32,
    pub fill_hover: Color32,
    pub fill_active: Color32,
    pub hairline: Color32,
    /// Selected row, selected text, chosen tile.
    pub selected: Color32,
    /// Selection outline and keyboard-focus ring, text cursor.
    pub ring: Color32,
    pub accent: Color32,
    pub accent_hover: Color32,
    pub on_accent: Color32,
    pub link: Color32,
    pub error: Color32,
    #[allow(dead_code)] // shared Helix palette; checked for contrast
    pub success: Color32,
    /// Text on an `error` / `success` badge or toast.
    pub on_status: Color32,
    /// Floating hints and toasts: the opposite of the canvas.
    pub inverse: Color32,
    pub on_inverse: Color32,
    pub tints: Tints,
    pub ansi: Ansi,
    pub syntax: Syntax,
}

pub const LIGHT: Palette = Palette {
    dark: false,
    canvas: AMBER,
    panel: PAPER,
    tile: PAPER,
    field: AMBER,
    text: INK,
    body: ink(217),
    muted: DUSTY,
    faint: ink(10),
    fill: ink(15),
    fill_hover: ink(26),
    fill_active: ink(31),
    hairline: ink(31),
    selected: PALE_ORANGE,
    ring: INK,
    accent: RED,
    accent_hover: RUST,
    on_accent: PAPER,
    link: RED,
    error: RUST,
    // Helix: extrapolated — the palette has no success colour. Deep green, AA on Paper and Amber.
    success: rgb(0x3E6B48),
    on_status: PAPER,
    inverse: INK,
    on_inverse: AMBER,
    tints: Tints {
        lang: RED,
        script: RUST,
        config: DUSTY,
        doc: INK,
        media: rgb(0x3E6B48),
        archive: rgb(0x7A6A5C), // Helix: extrapolated — Dusty lifted toward Amber
        special: RED,
        folder: DUSTY,
    },
    // Helix: extrapolated — ANSI needs yellow, blue and cyan, which Helix has not.
    // Deep, warm-leaning versions, each AA on Paper.
    ansi: Ansi {
        normal: [
            INK,
            RED,
            rgb(0x3E6B48),
            rgb(0x8A6100),
            rgb(0x2F5D8C),
            RUST,
            rgb(0x2E6E68),
            DUSTY,
        ],
        bright: [
            rgb(0x7A6A5C),
            RUST,
            rgb(0x2F5537),
            rgb(0x6E4D00),
            rgb(0x244A70),
            rgb(0x6B2F1C),
            rgb(0x245752),
            INK,
        ],
        foreground: INK,
        cursor: RED,
    },
    // Helix: extrapolated — the hues of the ANSI colours above, deepened for AA on Amber.
    // Keywords and tags take the Helix Red, functions an amber, types a teal.
    syntax: Syntax {
        comment: rgb(0x7A6A5C),
        keyword: RED,
        string: rgb(0x4F6B2E),
        escape: rgb(0x8A5300),
        number: rgb(0x9A3F6E),
        function: rgb(0x8A5300),
        type_: rgb(0x2E6E68),
        variable: rgb(0x2F5D8C),
        property: DUSTY,
        meta: rgb(0x6E4A9E),
        tag: RED,
    },
};

pub const DARK: Palette = Palette {
    dark: true,
    canvas: rgb(0x1E1914), // ink, deepened (Emufy sky top)
    panel: rgb(0x28201A),  // Emufy floating plate, opaque
    tile: rgb(0x3C332B),   // ink lifted toward Pale Amber
    field: rgb(0x1E1914),
    text: AMBER,
    body: amber(204),
    muted: amber(166),
    faint: amber(10),
    fill: amber(20),
    fill_hover: amber(36),
    fill_active: amber(31),
    hairline: amber(20),
    selected: rgb(0x5C3223), // ink/rust step of the Helix sky
    ring: BLUSH,
    accent: RED,
    accent_hover: RUST,
    on_accent: PAPER,
    link: BLUSH,
    // Helix: extrapolated — same status colours as Emufy's dark variant.
    error: rgb(0xFF8A8A),
    success: rgb(0x4ADE80),
    on_status: INK,
    inverse: AMBER,
    on_inverse: INK,
    tints: Tints {
        lang: rgb(0xE0805F), // Helix: extrapolated — Red lightened to read on the dark panel
        script: BLUSH,
        config: PALE_ORANGE,
        doc: AMBER,
        media: rgb(0x4ADE80),
        archive: rgb(0xA89F95), // Helix: extrapolated — Pale Amber at 60 % on the panel
        special: rgb(0xFF8A8A),
        folder: PALE_ORANGE,
    },
    // Helix: extrapolated — ANSI needs yellow, blue and cyan, which Helix has not.
    // Soft, warm-leaning versions, each AA on the dark panel.
    ansi: Ansi {
        normal: [
            rgb(0x3C332B),
            rgb(0xFF8A8A),
            rgb(0x4ADE80),
            rgb(0xECC27A),
            rgb(0x8FB3E0),
            BLUSH,
            rgb(0x8ED1C6),
            PALE_ORANGE,
        ],
        bright: [
            rgb(0xA89F95),
            rgb(0xFFB0A8),
            rgb(0x86EFAC),
            rgb(0xF6D9A0),
            rgb(0xB5CDEE),
            rgb(0xF0C9BE),
            rgb(0xB4E4DC),
            AMBER,
        ],
        foreground: AMBER,
        cursor: BLUSH,
    },
    // Helix: extrapolated — soft, warm-leaning hues on the ink canvas. Keywords and tags
    // take Red lightened, fields a peach, variables a soft blue.
    syntax: Syntax {
        comment: rgb(0x9A8C7E),
        keyword: rgb(0xE8896A),
        string: rgb(0xB9C98C),
        escape: rgb(0xECC27A),
        number: rgb(0xE3A6C8),
        function: rgb(0xECC27A),
        type_: rgb(0x8ED1C6),
        variable: rgb(0xA9C4E6),
        property: rgb(0xF0B48A),
        meta: rgb(0xC9A3E6),
        tag: rgb(0xE8896A),
    },
};

static IS_DARK: AtomicBool = AtomicBool::new(true);

/// The palette in use.
pub fn pal() -> &'static Palette {
    if IS_DARK.load(Ordering::Relaxed) {
        &DARK
    } else {
        &LIGHT
    }
}

// ── Type ───────────────────────────────────────────────────────────────────
pub fn display() -> FontFamily {
    FontFamily::Name("display".into())
}
pub fn medium() -> FontFamily {
    FontFamily::Name("medium".into())
}
pub fn semibold() -> FontFamily {
    FontFamily::Name("semibold".into())
}
/// Lucide icon font: one glyph per icon, coloured like text.
pub fn icons() -> FontFamily {
    FontFamily::Name("icons".into())
}

/// Size of the code and terminal text.
/// Size of the code and terminal text (Font size setting), stored as f32 bits.
static CODE_SIZE: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0x4150_0000); // 13.0

pub fn code_size() -> f32 {
    f32::from_bits(CODE_SIZE.load(Ordering::Relaxed))
}

pub fn set_code_size(size: f32) {
    CODE_SIZE.store(size.to_bits(), Ordering::Relaxed);
}

pub fn code_font() -> FontId {
    FontId::new(code_size(), FontFamily::Monospace)
}

pub fn install(ctx: &egui::Context, dark: bool) {
    install_fonts(ctx);
    apply(ctx, dark);
}

/// Switch between the dark and light variants. The OS theme is ignored: the app's own
/// setting (dark unless changed in View) wins.
pub fn apply(ctx: &egui::Context, dark: bool) {
    IS_DARK.store(dark, Ordering::Relaxed);
    ctx.set_theme(if dark {
        egui::Theme::Dark
    } else {
        egui::Theme::Light
    });
    ctx.all_styles_mut(style);
}

fn install_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let data = [
        (
            "bricolage",
            &include_bytes!("../assets/fonts/BricolageGrotesqueDisplay-SemiBold.ttf")[..],
        ),
        (
            "geist",
            &include_bytes!("../assets/fonts/Geist-Regular.ttf")[..],
        ),
        (
            "geist-medium",
            &include_bytes!("../assets/fonts/Geist-Medium.ttf")[..],
        ),
        (
            "geist-semibold",
            &include_bytes!("../assets/fonts/Geist-SemiBold.ttf")[..],
        ),
        (
            "geist-mono",
            &include_bytes!("../assets/fonts/GeistMono-Regular.ttf")[..],
        ),
        ("lucide", lucide_icons::LUCIDE_FONT_BYTES),
    ];
    for (name, bytes) in data {
        fonts
            .font_data
            .insert(name.into(), Arc::new(FontData::from_static(bytes)));
    }

    // egui's bundled fonts stay as fallbacks for symbols Geist doesn't have (✓ ✕ …).
    let fallback = fonts
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    let with_fallback = |first: &str| {
        let mut list = vec![first.to_owned()];
        list.extend(fallback.iter().cloned());
        list
    };
    fonts
        .families
        .insert(FontFamily::Proportional, with_fallback("geist"));
    fonts.families.insert(display(), with_fallback("bricolage"));
    fonts
        .families
        .insert(medium(), with_fallback("geist-medium"));
    fonts
        .families
        .insert(semibold(), with_fallback("geist-semibold"));
    fonts.families.insert(icons(), with_fallback("lucide"));
    if let Some(mono) = fonts.families.get_mut(&FontFamily::Monospace) {
        mono.insert(0, "geist-mono".into());
    }
    ctx.set_fonts(fonts);
}

fn style(style: &mut egui::Style) {
    style.text_styles = [
        (
            TextStyle::Small,
            FontId::new(12.0, FontFamily::Proportional),
        ),
        (TextStyle::Body, FontId::new(14.0, FontFamily::Proportional)),
        (TextStyle::Button, FontId::new(14.0, medium())),
        (TextStyle::Heading, FontId::new(20.0, display())),
        (
            TextStyle::Monospace,
            FontId::new(code_size(), FontFamily::Monospace),
        ),
    ]
    .into();

    let s = &mut style.spacing;
    s.item_spacing = vec2(8.0, 8.0);
    s.button_padding = vec2(12.0, 6.0);
    s.interact_size = vec2(32.0, 32.0);
    s.window_margin = Margin::same(16);
    s.menu_margin = Margin::same(8);
    s.combo_width = 160.0;
    s.text_edit_width = 160.0;
    crate::motion::apply_style(style);

    let c = pal();
    let v = &mut style.visuals;
    *v = if c.dark {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };
    v.panel_fill = c.panel;
    v.window_fill = c.panel;
    v.window_stroke = Stroke::new(1.0, c.hairline); // hairline: menus sit on same-colour panels
    v.window_shadow = Shadow::NONE;
    v.popup_shadow = Shadow::NONE;
    v.window_corner_radius = CornerRadius::same(16);
    v.menu_corner_radius = CornerRadius::same(12);
    v.extreme_bg_color = c.field;
    v.text_edit_bg_color = Some(c.field);
    v.faint_bg_color = c.faint;
    v.code_bg_color = c.fill;
    v.hyperlink_color = c.link;
    v.warn_fg_color = c.error;
    v.error_fg_color = c.error;
    v.selection.bg_fill = c.selected;
    v.selection.stroke = Stroke::new(2.0, c.ring); // also the focus outline of text fields
    v.text_cursor.stroke = Stroke::new(2.0, c.ring);

    let w = &mut v.widgets;
    w.noninteractive.bg_fill = c.panel;
    w.noninteractive.weak_bg_fill = c.panel;
    w.noninteractive.bg_stroke = Stroke::new(1.0, c.hairline); // hairline separators
    w.noninteractive.fg_stroke = Stroke::new(1.0, c.body); // body text
    w.noninteractive.corner_radius = CornerRadius::same(8);
    for (wv, fill) in [
        (&mut w.inactive, c.fill),
        (&mut w.hovered, c.fill_hover),
        (&mut w.active, c.fill_active),
        (&mut w.open, c.fill_hover),
    ] {
        wv.bg_fill = fill;
        wv.weak_bg_fill = fill;
        wv.bg_stroke = Stroke::NONE; // no outlined controls
        wv.fg_stroke = Stroke::new(1.5, c.text);
        wv.corner_radius = CornerRadius::same(8);
        wv.expansion = 0.0;
    }
}

// ── Small building blocks ──────────────────────────────────────────────────

/// Section title: Bricolage 600, negative tracking.
pub fn title(text: impl Into<String>) -> RichText {
    RichText::new(text)
        .family(display())
        .size(20.0)
        .color(pal().text)
        .extra_letter_spacing(-0.4)
}

/// Small label above a group (sentence case, never forced capitals).
pub fn eyebrow(text: impl Into<String>) -> RichText {
    RichText::new(text)
        .family(medium())
        .size(12.0)
        .color(pal().muted)
}

pub fn muted(text: impl Into<String>) -> RichText {
    RichText::new(text).color(pal().muted)
}

/// A Lucide glyph as text, so it can be coloured and sized like a label.
pub fn icon(icon: lucide_icons::Icon, size: f32, color: Color32) -> RichText {
    RichText::new(icon.unicode().to_string())
        .family(icons())
        .size(size)
        .color(color)
}

/// The single primary action of a zone: Red fill, Paper text, Rust on hover.
pub fn primary_button(ui: &mut Ui, text: &str) -> Response {
    ui.scope(|ui| {
        let c = pal();
        let w = &mut ui.visuals_mut().widgets;
        for (wv, fill) in [
            (&mut w.inactive, c.accent),
            (&mut w.hovered, c.accent_hover),
            (&mut w.active, c.accent_hover),
        ] {
            wv.bg_fill = fill;
            wv.weak_bg_fill = fill;
            wv.fg_stroke.color = c.on_accent;
        }
        ui.add(Button::new(RichText::new(text).family(medium())).min_size(vec2(0.0, 36.0)))
    })
    .inner
}

/// Text-only action (Dusk "ghost").
pub fn ghost_button(ui: &mut Ui, text: impl Into<RichText>) -> Response {
    ui.add(
        Button::new(text.into())
            .frame(false)
            .min_size(vec2(0.0, 32.0)),
    )
}

/// Square ghost button holding one icon, with a tooltip (used in panel headers).
pub fn icon_button(ui: &mut Ui, glyph: lucide_icons::Icon, tip: &str) -> Response {
    ui.add(
        Button::new(icon(glyph, 16.0, pal().muted))
            .frame(false)
            .min_size(vec2(28.0, 28.0)),
    )
    .on_hover_text(tip)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// WCAG 2 relative luminance (alpha ignored: only opaque pairs are checked).
    fn luminance(c: Color32) -> f64 {
        let ch = |v: u8| {
            let v = f64::from(v) / 255.0;
            if v <= 0.04045 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * ch(c.r()) + 0.7152 * ch(c.g()) + 0.0722 * ch(c.b())
    }

    pub fn contrast(a: Color32, b: Color32) -> f64 {
        let (x, y) = (luminance(a), luminance(b));
        (x.max(y) + 0.05) / (x.min(y) + 0.05)
    }

    fn name(p: &Palette) -> &'static str {
        if p.dark { "dark" } else { "light" }
    }

    #[test]
    fn text_pairs_meet_wcag_aa() {
        for p in [&LIGHT, &DARK] {
            for (fg, bg, what) in [
                (p.text, p.canvas, "text on canvas"),
                (p.text, p.panel, "text on panel"),
                (p.text, p.tile, "text on tile"),
                (p.text, p.selected, "text on selection"),
                (p.on_accent, p.accent, "primary button"),
                (p.on_accent, p.accent_hover, "hovered primary button"),
                (p.error, p.panel, "error text"),
                (p.success, p.panel, "success text"),
                (p.on_inverse, p.inverse, "hint pill"),
                (p.on_status, p.error, "error toast"),
                (p.ring, p.selected, "selected list item"),
                (p.ansi.foreground, p.panel, "terminal text"),
            ] {
                let ratio = contrast(fg, bg);
                assert!(ratio >= 4.5, "{}: {what} is {ratio:.2}:1", name(p));
            }
        }
    }

    #[test]
    fn file_icon_tints_meet_non_text_contrast() {
        for p in [&LIGHT, &DARK] {
            let t = &p.tints;
            for (tint, what) in [
                (t.lang, "lang"),
                (t.script, "script"),
                (t.config, "config"),
                (t.doc, "doc"),
                (t.media, "media"),
                (t.archive, "archive"),
                (t.special, "special"),
                (t.folder, "folder"),
            ] {
                for (bg, on) in [(p.panel, "panel"), (p.selected, "selection")] {
                    let ratio = contrast(tint, bg);
                    assert!(
                        ratio >= 3.0,
                        "{}: {what} icon on {on} is {ratio:.2}:1",
                        name(p)
                    );
                }
            }
        }
    }

    #[test]
    fn code_colours_meet_wcag_aa() {
        for p in [&LIGHT, &DARK] {
            let s = &p.syntax;
            for (colour, what) in [
                (s.comment, "comment"),
                (s.keyword, "keyword"),
                (s.string, "string"),
                (s.escape, "escape"),
                (s.number, "number"),
                (s.function, "function"),
                (s.type_, "type"),
                (s.variable, "variable"),
                (s.property, "property"),
                (s.meta, "meta"),
                (s.tag, "tag"),
            ] {
                let ratio = contrast(colour, p.canvas);
                assert!(ratio >= 4.5, "{}: {what} is {ratio:.2}:1", name(p));
                let ratio = contrast(colour, p.selected);
                assert!(
                    ratio >= 3.0,
                    "{}: {what} on the selection is {ratio:.2}:1",
                    name(p)
                );
            }
        }
    }

    #[test]
    fn terminal_colours_meet_wcag_aa() {
        for p in [&LIGHT, &DARK] {
            // Index 0 (black) is a background colour in the dark variant; skip it there.
            let colours = p.ansi.normal.iter().chain(&p.ansi.bright).enumerate();
            for (i, &colour) in colours {
                if p.dark && i == 0 {
                    continue;
                }
                let ratio = contrast(colour, p.panel);
                assert!(ratio >= 4.5, "{}: ANSI {i} is {ratio:.2}:1", name(p));
            }
        }
    }
}
