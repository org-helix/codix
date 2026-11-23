# codix

A fast, plain code editor for Windows, Linux and macOS. Open a folder, browse its files, edit them, and run a terminal in it. It is a single native binary written in Rust with [egui](https://github.com/emilk/egui), with no account, no telemetry and no network access.

This is the first version: it does the essentials and nothing else. Syntax highlighting, search, language servers and extensions will come later.

## Features

- **Folder**: open a folder with **File → Open folder…** (`Ctrl+O`), from the recent list, by dropping it on the window, or from the command line (`codix path/to/folder`). The last folder reopens at startup.
- **Side panel**: the open folder as a tree, read lazily (a folder is listed only when expanded, off the UI thread) and kept up to date when files change on disk. It can be resized, hidden (`Ctrl+B`), and docked on the left or the right: drag its header to the other side of the window, use the ⇄ button, or **View → Move side panel**. Its place is remembered.
  - Keyboard: arrows to move, `→`/`←` to expand and collapse, `Enter` to open.
  - Right-click: open a terminal here, copy the path or the relative path, show in the file manager.
- **File icons**: each kind of file has its own glyph (Rust, C/C++, Go, Java, C#, Python, JavaScript, TypeScript, React, HTML, CSS, JSON, TOML, YAML, Markdown, images, fonts, archives, binaries, lock files, `.env`, `Cargo.toml`, `Dockerfile`, `.gitignore`, `LICENSE`, `README`…) and a colour for its family. Special folders (`src`, `.github`, `tests`, `assets`, `target`, `node_modules`…) have their own icons; generated folders are dimmed.
- **Editor**: files open in tabs (a dot marks unsaved ones). Typing, selection with the mouse and keyboard, word moves (`Ctrl+←/→`), undo/redo (`Ctrl+Z`, `Ctrl+Y`), copy/cut/paste, `Tab`/`Shift+Tab` to indent, `Enter` keeps the indentation, `Ctrl+S` to save, `Ctrl+W` to close, `Ctrl+Tab` to switch. Only the visible lines are laid out, so large files scroll as smoothly as small ones. Line endings (`\n` or `\r\n`) and a UTF-8 BOM are kept as found. Binary files are not shown, and files that are not UTF-8 open read-only.
- **Terminal**: a real terminal in the bottom panel (`Ctrl+`` ` or `Ctrl+J`; on AZERTY keyboards `Ctrl+²`), started in the open folder: PowerShell 7 if installed, otherwise Windows PowerShell on Windows, your `$SHELL` elsewhere. Several terminals can be open (`Ctrl+Shift+`` `). Colours, cursor keys, full-screen programs, scrollback (mouse wheel) and selection work; `Ctrl+C` copies a selection and otherwise interrupts, `Ctrl+V` pastes.
- **Title bar**: codix draws its own, with the menus, the file and folder names and the window buttons.
- **Themes and languages**: dark (default) or light, French (default) or English, under **View**. Both apply at once and are remembered.

## Shortcuts

| Shortcut | Action |
|---|---|
| `Ctrl+O` | Open a folder |
| `Ctrl+B` | Show or hide the side panel |
| `Ctrl+`` ` / `Ctrl+J` | Show or hide the terminal |
| `Ctrl+Shift+`` ` | New terminal |
| `Ctrl+S` | Save |
| `Ctrl+W` | Close the tab |
| `Ctrl+Tab`, `Ctrl+Shift+Tab` | Next, previous tab |
| `Ctrl+Z`, `Ctrl+Y` | Undo, redo |

## Performance

codix only draws when something changes (input, a file read finishing, terminal output): an idle window uses no CPU. The explorer and the editor draw only what is on screen, folders are read on a worker thread, and the terminal is parsed on its own thread. The release build uses LTO.

## Development

```sh
cargo run --release -- path/to/folder
cargo test
cargo clippy --all-targets -- -D warnings
cargo fmt --check
```

On Linux, building needs `libxkbcommon-dev libwayland-dev libgl1-mesa-dev` and the `libxcb-*` headers (see `.github/workflows/ci.yml`).

The app icon is drawn in `assets/icon/codix.svg`; `cargo run --manifest-path tools/make-icons/Cargo.toml` regenerates `codix.png` and `codix.ico` from it.

Code map: `app.rs` (state, layout, menus, shortcuts, preferences), `workspace.rs` (the folder tree, lazy listing, file watcher), `sidebar.rs` (the side panel), `icons.rs` (file-type icons), `editor/` (`buffer.rs` text and editing commands, `history.rs` undo/redo, `view.rs` the editor widget, `tabs.rs` the tab bar), `terminal/` (`mod.rs` sessions and the shell, `view.rs` drawing and input, `keys.rs` key codes), `theme.rs` (Helix look), `titlebar.rs` (custom title bar), `welcome.rs` (screen without a folder), `i18n.rs` (French and English).

## Design

codix follows the Helix design: the Helix colour palette on the Dusk DS structure, as in [netlix](https://github.com/org-helix/netlix). Bricolage Grotesque titles, Geist text, Geist Mono code, a 4 px grid, 8/12/16 radii, and no drop shadows. The dark theme uses a deepened ink canvas (`#1E1914`), Pale Amber text, Red `#B24E30` as the only action colour and Blush for focus.

All colours live in `src/theme.rs`. File icons use a tint per family of files, taken from the palette; the terminal needs yellow, blue and cyan, which Helix does not have, so warm versions were added and marked as extrapolated. Unit tests check WCAG AA contrast for the text and the terminal colours, and 3:1 for the icons, in both themes.

Icons are glyphs of [Lucide](https://lucide.dev) (ISC licence), never third-party logos. Fonts are bundled under the SIL Open Font License (`assets/fonts/OFL-*.txt`).

## Licence

GNU General Public License, version 3.
