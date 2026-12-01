//! The side panel: the open folder as a tree.
//!
//! It docks on the left or the right of the window: drag its header past the middle of
//! the window, use the ⇄ button, or View → Move side panel. Its width is resized from
//! its inner edge and remembered; Ctrl+B hides and shows it.

use crate::i18n::tr;
use crate::motion;
use crate::theme::{self, pal};
use crate::workspace::Workspace;
use eframe::egui::{
    self, Align, Align2, CornerRadius, EventFilter, FontId, Id, Key, Layout, Rect, Sense, Stroke,
    StrokeKind, Ui, UiBuilder, pos2, vec2,
};
use lucide_icons::Icon;
use std::path::PathBuf;

pub const ROW_HEIGHT: f32 = 24.0;
const HEADER_HEIGHT: f32 = 44.0;
const INDENT: f32 = 12.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, serde::Serialize, serde::Deserialize)]
pub enum Side {
    #[default]
    Left,
    Right,
}

/// What the user asked for in the panel; carried out by the app.
pub enum Action {
    /// Open a file (absolute path).
    Open(PathBuf),
    TerminalHere(PathBuf),
    Reveal(PathBuf),
    OpenFolder,
    Dock(Side),
    Hide,
    /// Create a file or a folder in this folder (absolute path).
    NewFile(PathBuf),
    NewFolder(PathBuf),
    Rename(PathBuf),
    Delete(PathBuf),
}

pub struct Sidebar {
    pub side: Side,
    pub visible: bool,
    /// Scroll so the selected row is visible on the next frame.
    reveal: bool,
    offset: f32,
    height: f32,
    /// Selection of the previous frame, to tell a move from a shift.
    last_selected: Option<PathBuf>,
    /// Folder that just opened, and when its rows first appeared.
    unfold: Option<(PathBuf, Option<f64>)>,
    /// Where the dragged panel would land (kept while the preview fades out).
    preview: Option<Rect>,
}

impl Sidebar {
    pub fn new(side: Side, visible: bool) -> Self {
        Self {
            side,
            visible,
            reveal: false,
            offset: 0.0,
            height: 0.0,
            last_selected: None,
            unfold: None,
            preview: None,
        }
    }

    /// Animate the rows of `rel` in, if that folder is now open.
    fn note_unfold(&mut self, ws: &mut Workspace, rel: &std::path::Path) {
        if ws.is_expanded(rel) {
            self.unfold = Some((rel.to_path_buf(), None));
        }
    }
}

/// A chevron pointing right, turned by `turn` × 90° (down when the folder is open).
fn chevron(p: &egui::Painter, center: egui::Pos2, turn: f32, color: egui::Color32) {
    let rot = egui::emath::Rot2::from_angle(turn * std::f32::consts::FRAC_PI_2);
    let points = [vec2(-1.75, -3.5), vec2(1.75, 0.0), vec2(-1.75, 3.5)].map(|v| center + rot * v);
    p.add(egui::Shape::line(points.to_vec(), Stroke::new(1.5, color)));
}

pub fn focus_id() -> Id {
    Id::unique("codix-explorer")
}

impl Sidebar {
    /// Bring the selected row into view (after a file was opened from elsewhere).
    pub fn reveal_selected(&mut self) {
        self.reveal = true;
    }

    pub fn show(&mut self, ws: Option<&mut Workspace>, ui: &mut Ui, window: Rect) -> Vec<Action> {
        let mut actions = Vec::new();
        let c = pal();
        let full = ui.max_rect();
        let header = Rect::from_min_size(full.min, vec2(full.width(), HEADER_HEIGHT));

        // Header: drag it to the other side of the window to move the panel there.
        let drag = ui.interact(header, Id::unique("codix-sidebar-header"), Sense::drag());
        let mut previewing = false;
        if drag.dragged() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
            if let Some(p) = ui.ctx().pointer_interact_pos() {
                let target = self.drop_side(p.x, window);
                if target != self.side {
                    // Preview where the panel will land.
                    let w = full.width();
                    self.preview = Some(match target {
                        Side::Left => Rect::from_min_size(
                            pos2(window.left(), full.top()),
                            vec2(w, full.height()),
                        ),
                        Side::Right => Rect::from_min_size(
                            pos2(window.right() - w, full.top()),
                            vec2(w, full.height()),
                        ),
                    });
                    previewing = true;
                }
            }
        } else if drag.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
        }
        let shown = motion::fade(
            ui.ctx(),
            Id::unique("codix-dock-preview-fade"),
            previewing,
            motion::FAST,
        );
        if shown > 0.0
            && let Some(zone) = self.preview
        {
            let mut painter = ui.ctx().layer_painter(egui::LayerId::new(
                egui::Order::Foreground,
                Id::unique("codix-dock-preview"),
            ));
            painter.multiply_opacity(shown);
            painter.rect_filled(zone, CornerRadius::same(12), c.fill_hover);
            painter.rect_stroke(
                zone.shrink(1.0),
                CornerRadius::same(12),
                Stroke::new(2.0, c.ring),
                StrokeKind::Inside,
            );
        }
        if drag.drag_stopped()
            && let Some(p) = ui.ctx().pointer_interact_pos()
        {
            let target = self.drop_side(p.x, window);
            if target != self.side {
                actions.push(Action::Dock(target));
            }
        }

        ui.scope_builder(
            UiBuilder::new()
                .max_rect(header.shrink2(vec2(12.0, 6.0)))
                .layout(Layout::left_to_right(Align::Center)),
            |ui| {
                let name = ws.as_ref().map_or_else(
                    || tr("Explorateur", "Explorer").to_owned(),
                    |w| w.name.clone(),
                );
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(name)
                            .family(theme::display())
                            .size(16.0)
                            .color(c.text)
                            .extra_letter_spacing(-0.2),
                    )
                    .truncate()
                    .selectable(false),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    if theme::icon_button(ui, Icon::X, tr("Masquer (Ctrl+B)", "Hide (Ctrl+B)"))
                        .clicked()
                    {
                        actions.push(Action::Hide);
                    }
                    let (tip, other) = match self.side {
                        Side::Left => (tr("Déplacer à droite", "Move to the right"), Side::Right),
                        Side::Right => (tr("Déplacer à gauche", "Move to the left"), Side::Left),
                    };
                    if theme::icon_button(ui, Icon::ArrowLeftRight, tip).clicked() {
                        actions.push(Action::Dock(other));
                    }
                });
            },
        );
        let Some(ws) = ws else {
            self.empty(ui, full, &mut actions);
            return actions;
        };
        // Tree commands, under the folder name.
        let tools =
            Rect::from_min_size(pos2(full.left(), header.bottom()), vec2(full.width(), 28.0));
        ui.scope_builder(
            UiBuilder::new()
                .max_rect(tools.shrink2(vec2(12.0, 0.0)))
                .layout(Layout::left_to_right(Align::Center)),
            |ui| {
                ui.label(theme::eyebrow(tr("Dossier en cours", "Current folder")));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    // New entries go into the selected folder, or next to the selected file.
                    let target = match &ws.selected {
                        Some(rel) if ws.abs(rel).is_dir() => ws.abs(rel),
                        Some(rel) => ws
                            .abs(rel)
                            .parent()
                            .map_or(ws.root.clone(), |p| p.to_path_buf()),
                        None => ws.root.clone(),
                    };
                    if theme::icon_button(
                        ui,
                        Icon::ChevronsDownUp,
                        tr("Tout replier", "Collapse all"),
                    )
                    .clicked()
                    {
                        ws.collapse_all();
                    }
                    if theme::icon_button(ui, Icon::RefreshCw, tr("Actualiser", "Refresh"))
                        .clicked()
                    {
                        ws.refresh();
                    }
                    if theme::icon_button(ui, Icon::FolderPlus, tr("Nouveau dossier", "New folder"))
                        .clicked()
                    {
                        actions.push(Action::NewFolder(target.clone()));
                    }
                    if theme::icon_button(ui, Icon::FilePlus, tr("Nouveau fichier", "New file"))
                        .clicked()
                    {
                        actions.push(Action::NewFile(target.clone()));
                    }
                });
            },
        );

        let tree = Rect::from_min_max(pos2(full.left(), tools.bottom() + 4.0), full.max);
        ui.scope_builder(UiBuilder::new().max_rect(tree), |ui| {
            self.tree(ws, ui, tree, &mut actions);
        });
        actions
    }

    fn drop_side(&self, x: f32, window: Rect) -> Side {
        if x < window.center().x {
            Side::Left
        } else {
            Side::Right
        }
    }

    fn empty(&self, ui: &mut Ui, full: Rect, actions: &mut Vec<Action>) {
        let area = full.shrink2(vec2(16.0, 0.0));
        let area = Rect::from_min_max(
            pos2(area.left(), full.top() + HEADER_HEIGHT + 8.0),
            area.max,
        );
        ui.scope_builder(UiBuilder::new().max_rect(area), |ui| {
            ui.label(theme::muted(tr("Aucun dossier ouvert.", "No folder open.")));
            ui.add_space(8.0);
            if theme::primary_button(ui, tr("Ouvrir un dossier…", "Open folder…")).clicked() {
                actions.push(Action::OpenFolder);
            }
        });
    }

    fn tree(&mut self, ws: &mut Workspace, ui: &mut Ui, rect: Rect, actions: &mut Vec<Action>) {
        let c = pal();
        let id = focus_id();
        // The whole tree takes the keyboard focus when clicked.
        let background = ui.interact(rect, id, Sense::click());
        if background.clicked() {
            background.request_focus();
        }
        let focused = ui.memory(|m| m.has_focus(id));
        if focused {
            ui.memory_mut(|m| {
                m.set_focus_lock_filter(
                    id,
                    EventFilter {
                        horizontal_arrows: true,
                        vertical_arrows: true,
                        ..Default::default()
                    },
                );
            });
            self.keyboard(ws, ui, actions);
        }

        if let Some(err) = &ws.error {
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.add_space(16.0);
                ui.label(egui::RichText::new(err.as_str()).color(c.error));
            });
            return;
        }
        if !ws.is_loaded() {
            return;
        }

        // Scroll to the selection when asked (keyboard moves, revealed files).
        let mut scroll = egui::ScrollArea::vertical()
            .id_salt("codix-tree")
            .auto_shrink(false);
        if std::mem::take(&mut self.reveal)
            && let Some(i) = ws.selected.clone().and_then(|s| ws.row_index(&s))
        {
            let top = i as f32 * ROW_HEIGHT;
            let bottom = top + ROW_HEIGHT;
            if top < self.offset {
                scroll = scroll.vertical_scroll_offset(top);
            } else if bottom > self.offset + self.height {
                scroll = scroll.vertical_scroll_offset(bottom - self.height);
            }
        }

        let selected = ws.selected.clone();
        let root = ws.root.clone();
        let mut clicked: Option<(PathBuf, bool)> = None;
        let rows = ws.rows();
        let count = rows.len();
        let ctx = ui.ctx().clone();

        // The selection highlight glides from row to row when the selection moves, and
        // snaps when the same row only shifted (a folder above it opened or closed).
        let selected_index = selected
            .as_ref()
            .and_then(|s| rows.iter().position(|r| &r.rel == s));
        let moved = selected != self.last_selected;
        let highlight_id = Id::unique("codix-tree-highlight");
        let highlight = selected_index.map(|i| {
            let snap = !moved || self.last_selected.is_none();
            motion::glide(&ctx, highlight_id, i as f32, motion::FAST, snap)
        });
        self.last_selected = selected.clone();
        let focus_fill = motion::fade(&ctx, id.with("focus"), focused, motion::FAST);

        // Rows of a folder that just opened fade in and slide down into place.
        let unfold = self.unfold.as_mut().and_then(|(folder, start)| {
            let has_children = rows
                .iter()
                .any(|r| r.rel.parent() == Some(folder.as_path()));
            if !has_children {
                return None;
            }
            let start = *start.get_or_insert(ctx.input(|i| i.time));
            Some((
                folder.clone(),
                motion::entering(&ctx, start, 0.0, motion::PANEL),
            ))
        });
        if unfold.as_ref().is_some_and(|(_, p)| *p >= 1.0) {
            self.unfold = None;
        }

        // show_rows counts the item spacing in each row's height: rows touch, so none.
        ui.spacing_mut().item_spacing.y = 0.0;
        let out = scroll.show_rows(ui, ROW_HEIGHT, count, |ui, range| {
            let top = ui.cursor().top() - range.start as f32 * ROW_HEIGHT;
            let width = ui.available_width();
            if let Some(at) = highlight {
                let r = Rect::from_min_size(
                    pos2(ui.cursor().left(), top + at * ROW_HEIGHT),
                    vec2(width, ROW_HEIGHT),
                )
                .shrink2(vec2(6.0, 1.0));
                let fill = c.fill_active.lerp_to_gamma(c.selected, focus_fill);
                ui.painter().rect_filled(r, CornerRadius::same(8), fill);
                if focus_fill > 0.0 {
                    ui.painter().rect_stroke(
                        r,
                        CornerRadius::same(8),
                        Stroke::new(1.0, c.ring.gamma_multiply(focus_fill)),
                        StrokeKind::Inside,
                    );
                }
            }
            for row in &rows[range] {
                let (r, resp) = ui.allocate_exact_size(vec2(width, ROW_HEIGHT), Sense::click());
                let is_selected = selected.as_ref() == Some(&row.rel);
                let mut p = ui.painter().clone();
                let mut r = r;
                if let Some((folder, t)) = &unfold
                    && row.rel.starts_with(folder)
                    && &row.rel != folder
                {
                    p.multiply_opacity(*t);
                    r = r.translate(vec2(0.0, -(1.0 - t) * ROW_HEIGHT / 3.0));
                }
                let row_rect = r.shrink2(vec2(6.0, 1.0));
                let hover = motion::fade(
                    &ctx,
                    Id::unique(("codix-row-hover", &row.rel)),
                    resp.hovered() && !is_selected,
                    motion::FAST,
                );
                if hover > 0.0 {
                    p.rect_filled(
                        row_rect,
                        CornerRadius::same(8),
                        c.fill_hover.gamma_multiply(hover),
                    );
                }
                let mut x = r.left() + 14.0;
                // Indent guides.
                for _ in 0..row.depth {
                    p.vline(x + 5.0, r.y_range(), Stroke::new(1.0, c.hairline));
                    x += INDENT;
                }
                let y = r.center().y;
                if row.is_dir {
                    let turn = motion::fade(
                        &ctx,
                        Id::unique(("codix-row-chevron", &row.rel)),
                        row.expanded,
                        motion::PANEL,
                    );
                    chevron(&p, pos2(x + 5.0, y), turn, c.muted);
                }
                x += 14.0;
                p.text(
                    pos2(x + 8.0, y),
                    Align2::CENTER_CENTER,
                    row.icon.glyph(row.expanded).unicode(),
                    FontId::new(16.0, theme::icons()),
                    row.icon.color(),
                );
                x += 22.0;
                let name_color = if row.dimmed { c.muted } else { c.text };
                let galley = p.layout_no_wrap(
                    row.name.clone(),
                    FontId::new(13.0, egui::FontFamily::Proportional),
                    name_color,
                );
                let clip =
                    Rect::from_min_max(pos2(x, r.top()), pos2(row_rect.right() - 4.0, r.bottom()));
                p.with_clip_rect(clip.intersect(p.clip_rect())).galley(
                    pos2(x, y - galley.size().y / 2.0),
                    galley,
                    name_color,
                );

                if resp.clicked() {
                    clicked = Some((row.rel.clone(), row.is_dir));
                }
                let abs = root.join(&row.rel);
                let folder = if row.is_dir {
                    abs.clone()
                } else {
                    abs.parent()
                        .map(|p| p.to_path_buf())
                        .unwrap_or(root.clone())
                };
                resp.context_menu(|ui| {
                    if !row.is_dir && ui.button(tr("Ouvrir", "Open")).clicked() {
                        actions.push(Action::Open(abs.clone()));
                    }
                    if ui
                        .button(tr("Ouvrir un terminal ici", "Open a terminal here"))
                        .clicked()
                    {
                        actions.push(Action::TerminalHere(folder.clone()));
                    }
                    ui.separator();
                    if ui.button(tr("Copier le chemin", "Copy path")).clicked() {
                        ui.ctx().copy_text(abs.display().to_string());
                    }
                    if ui
                        .button(tr("Copier le chemin relatif", "Copy relative path"))
                        .clicked()
                    {
                        ui.ctx().copy_text(row.rel.display().to_string());
                    }
                    if ui.button(reveal_label()).clicked() {
                        actions.push(Action::Reveal(abs.clone()));
                    }
                    ui.separator();
                    if ui.button(tr("Nouveau fichier…", "New file…")).clicked() {
                        actions.push(Action::NewFile(folder.clone()));
                    }
                    if ui.button(tr("Nouveau dossier…", "New folder…")).clicked() {
                        actions.push(Action::NewFolder(folder.clone()));
                    }
                    if ui.button(tr("Renommer…", "Rename…")).clicked() {
                        actions.push(Action::Rename(abs.clone()));
                    }
                    if ui
                        .button(egui::RichText::new(tr("Supprimer", "Delete")).color(c.error))
                        .clicked()
                    {
                        actions.push(Action::Delete(abs.clone()));
                    }
                });
            }
        });
        self.offset = out.state.clamped_offset().y;
        self.height = out.inner_rect.height();

        if let Some((rel, is_dir)) = clicked {
            ui.memory_mut(|m| m.request_focus(id));
            ws.selected = Some(rel.clone());
            if is_dir {
                ws.toggle(&rel);
                self.note_unfold(ws, &rel);
            } else {
                actions.push(Action::Open(ws.abs(&rel)));
            }
        }
    }

    /// Arrows move the selection; Right/Left expand and collapse; Enter opens.
    fn keyboard(&mut self, ws: &mut Workspace, ui: &Ui, actions: &mut Vec<Action>) {
        let pressed = |k| ui.input(|i| i.key_pressed(k));
        let selected = ws.selected.clone();
        let rows = ws.rows();
        if rows.is_empty() {
            return;
        }
        let current = selected.and_then(|s| rows.iter().position(|r| r.rel == s));
        let n = rows.len();
        let mut target = None;
        if pressed(Key::ArrowDown) {
            target = Some(current.map_or(0, |i| (i + 1).min(n - 1)));
        }
        if pressed(Key::ArrowUp) {
            target = Some(current.map_or(0, |i| i.saturating_sub(1)));
        }
        if pressed(Key::Home) {
            target = Some(0);
        }
        if pressed(Key::End) {
            target = Some(n - 1);
        }
        if let Some(i) = current {
            let row = &rows[i];
            let (rel, is_dir, expanded, depth) =
                (row.rel.clone(), row.is_dir, row.expanded, row.depth);
            if pressed(Key::ArrowRight) && is_dir {
                if expanded {
                    if rows.get(i + 1).is_some_and(|r| r.depth > depth) {
                        target = Some(i + 1);
                    }
                } else {
                    ws.set_expanded(&rel, true);
                    self.note_unfold(ws, &rel);
                }
            }
            if pressed(Key::ArrowLeft) {
                if is_dir && expanded {
                    ws.set_expanded(&rel, false);
                } else if let Some(parent) = rel.parent().filter(|p| !p.as_os_str().is_empty()) {
                    ws.selected = Some(parent.to_path_buf());
                    self.reveal = true;
                }
            }
            if pressed(Key::Enter) || pressed(Key::Space) {
                if is_dir {
                    ws.toggle(&rel);
                    self.note_unfold(ws, &rel);
                } else {
                    actions.push(Action::Open(ws.abs(&rel)));
                }
            }
        }
        if let Some(i) = target {
            let rel = ws.rows()[i].rel.clone();
            ws.selected = Some(rel);
            self.reveal = true;
        }
    }
}

fn reveal_label() -> &'static str {
    if cfg!(target_os = "macos") {
        tr("Afficher dans le Finder", "Reveal in Finder")
    } else if cfg!(windows) {
        tr("Afficher dans l'Explorateur", "Reveal in File Explorer")
    } else {
        tr("Ouvrir le dossier parent", "Open containing folder")
    }
}

/// Show a file in the system's file manager.
pub fn reveal_in_os(path: &std::path::Path) {
    use std::process::Command;
    #[cfg(windows)]
    let result = {
        use std::os::windows::process::CommandExt;
        // Explorer parses its own command line: the path must be quoted after the comma.
        Command::new("explorer")
            .raw_arg(format!("/select,\"{}\"", path.display()))
            .spawn()
    };
    #[cfg(target_os = "macos")]
    let result = Command::new("open").arg("-R").arg(path).spawn();
    #[cfg(not(any(windows, target_os = "macos")))]
    let result = {
        let dir = if path.is_dir() {
            path
        } else {
            path.parent().unwrap_or(path)
        };
        Command::new("xdg-open").arg(dir).spawn()
    };
    let _ = result;
}
