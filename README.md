# codix

A fast, plain code editor for Windows, Linux and macOS. Open a folder, browse its files, edit them, and run a terminal in it. It is a single native binary written in Rust with [egui](https://github.com/emilk/egui), with no account, no telemetry and no network access.

It does the essentials: a folder tree, an editor with syntax colouring, find and replace, search across the folder, a terminal, a command palette, settings, and extensions for formatting and completion. Language servers will come later.

## Download

| System | File | Install |
|---|---|---|
| Windows 10 and 11 | [`codix-windows-setup.exe`](https://github.com/org-helix/codix/releases/latest/download/codix-windows-setup.exe) | Run it: codix installs for the current user, no administrator rights. |
| macOS 11 or later (Apple Silicon and Intel) | [`codix-macos.dmg`](https://github.com/org-helix/codix/releases/latest/download/codix-macos.dmg) | Open it and drag codix to Applications. |
| Linux (x86-64) | [`codix-linux.AppImage`](https://github.com/org-helix/codix/releases/latest/download/codix-linux.AppImage) | `chmod +x codix-linux.AppImage`, then run it. |
| Debian, Ubuntu and derivatives (x86-64) | [`codix-linux.deb`](https://github.com/org-helix/codix/releases/latest/download/codix-linux.deb) | `sudo apt install ./codix-linux.deb` |

codix is not code-signed yet: the first time, Windows SmartScreen asks to confirm (**More info → Run anyway**) and macOS asks you to allow it in **System Settings → Privacy & Security → Open Anyway**. All releases: [github.com/org-helix/codix/releases](https://github.com/org-helix/codix/releases).

## Features

- **Folder**: open a folder with **File → Open folder…** (`Ctrl+O`), from the recent list, by dropping it on the window, or from the command line (`codix path/to/folder`). The last folder reopens at startup.
- **Side panel**: the open folder as a tree, read lazily (a folder is listed only when expanded, off the UI thread) and kept up to date when files change on disk. It can be resized, hidden (`Ctrl+B`), and docked on the left or the right: drag its header to the other side of the window, use the ⇄ button, or **View → Move side panel**. Its place is remembered.
  - Keyboard: arrows to move, `→`/`←` to expand and collapse, `Enter` to open.
  - Right-click: open a terminal here, copy the path or the relative path, show in the file manager, **new file**, **new folder**, **rename** and **delete**. A deleted file or folder goes to the system's trash, and its tabs close; a renamed one keeps its tabs open. The + buttons of the header create a file or a folder in the selected folder; `Ctrl+N` creates a file there too, and `F2` renames the open file. A name like `src/util.rs` creates the missing folders.
- **File icons**: each kind of file has its own glyph (Rust, C/C++, Go, Java, C#, Python, JavaScript, TypeScript, React, HTML, CSS, JSON, TOML, YAML, Markdown, images, fonts, archives, binaries, lock files, `.env`, `Cargo.toml`, `Dockerfile`, `.gitignore`, `LICENSE`, `README`…) and a colour for its family. Special folders (`src`, `.github`, `tests`, `assets`, `target`, `node_modules`…) have their own icons; generated folders are dimmed.
- **Editor**: files open in tabs (a dot marks unsaved ones). Typing, selection with the mouse and keyboard, word moves (`Ctrl+←/→`), undo/redo (`Ctrl+Z`, `Ctrl+Y`), copy/cut/paste, `Tab`/`Shift+Tab` to indent, `Enter` keeps the indentation, `Ctrl+S` to save, `Ctrl+W` to close, `Ctrl+Tab` to switch. Long lines can wrap (`Alt+Z`); Up and Down then move by screen rows. Only the visible lines are laid out, so large files scroll as smoothly as small ones. Line endings (`\n` or `\r\n`) and a UTF-8 BOM are kept as found. Binary files are not shown, and files that are not UTF-8 open read-only.
- **Find and replace**: `Ctrl+F` opens a bar above the file (with the selection as query). Every match is outlined; `Enter` and `Shift+Enter`, `F3` and `Shift+F3` go to the next and previous one, wrapping around, and the bar counts them ("3 of 12"). Options: match case, whole word. `Ctrl+H` adds the replace field: **Replace** changes the selected match and goes to the next, **Replace all** changes them all as one undo step. `Ctrl+G` goes to a line. `Escape` closes the bar.
- **Search in folder**: `Ctrl+Shift+F` opens a Search tab. Every file of the folder is searched on a worker thread (generated folders, binary files and files over 4 MB are skipped), and the matching lines are listed by file, with the match highlighted. A click opens the file with the match selected.
- **Syntax colouring**: keywords, functions and methods, types, variables, fields and keys, strings and escapes, numbers and constants, comments, macros and attributes, each in its own colour. Rust, C, C++, C#, Java, Kotlin, Go, Swift, JavaScript, TypeScript, PHP, Python, Ruby, Lua, shell, PowerShell, SQL, HTML/XML (and Vue, Svelte), CSS/SCSS, Markdown, JSON, YAML, TOML, Makefile and Dockerfile. A small lexer per language reads only the lines on screen; the state between lines (block comments, multi-line strings) is cached and, after an edit, read again only until it matches. It can be turned off in Settings.
- **Command palette**: `Ctrl+Shift+P` (or `F1`), or `>` typed in the search box at the top of the window, lists every command and every setting by name (fuzzy, accents ignored). Enter runs the command or opens the setting on the Settings page. Without `>` (`Ctrl+P`, or a click on the search box) it finds files of the folder.
- **Settings** (`Ctrl+,`, a tab): font size, interface zoom, tab size, word wrap, line numbers, current-line highlight, syntax colouring, smooth cursor and cursor animation while typing, suggestions while typing, theme, language, animations (system, on, off), terminal program, format on save, reopening the last folder. Changes apply at once and are remembered.
- **Keyboard shortcuts**: every command can be rebound on the Settings page. Click a shortcut and press the new keys: they are only shown, and can be pressed again until right, then **Apply** (or Enter) sets them and **Cancel** (or Escape) leaves the old ones. While choosing, the keys do nothing else. A clash with another command is pointed out before applying, and each shortcut can be reset or removed.
- **Extensions** (`Ctrl+Shift+X`, a tab): bundles that add formatters and completion data. Two come with codix and are turned on there:
  - **Formatting** formats the file (`Shift+Alt+F`, or on every save) with the usual tool of its language when it is installed (rustfmt, ruff or Black, Prettier, clang-format, gofmt, taplo, shfmt, StyLua). Every other file gets its trailing spaces removed and a single final line break. The page shows which tools were found.
  - **Suggestions** completes Python, JavaScript/TypeScript, Java, Rust, PHP and C/C++ while typing (or with `Ctrl+Space`): keywords, common built-ins, code templates (snippets with a first placeholder selected) and the words of the file. Tab or Enter accepts.
  - Other bundles are imported with **Import a bundle…**, or dropped on the window: a `.codixext` (a zip of the bundle's folder), a `.zip`, a folder, or a bare `codix-extension.toml`. They are copied into the app's data folder and start disabled; the page lists the programs they may run. Downloading from an online catalogue will come later.
- **Terminal**: a real terminal in the bottom panel (`Ctrl+`` ` or `Ctrl+J`; on AZERTY keyboards `Ctrl+²`), started in the open folder: PowerShell 7 if installed, otherwise Windows PowerShell on Windows, your `$SHELL` elsewhere. Several terminals can be open (`Ctrl+Shift+`` `). Colours, cursor keys, full-screen programs, scrollback (mouse wheel) and selection work; `Ctrl+C` copies a selection and otherwise interrupts, `Ctrl+V` pastes.
- **Title bar**: codix draws its own, with the menus, the search box (file and folder names) and the window buttons.
- **Themes and languages**: dark (default) or light, French (default) or English, under **View** or in Settings. Both apply at once and are remembered.
- **Animations**: panels slide, tabs rise, the tree's selection and the text cursor glide, lists fade in (Dusk tempos: 150 ms for states, 200 ms for panels). They follow the system's "show animations" setting and can be turned off.

## Shortcuts

Defaults; all can be changed on the Settings page.

| Shortcut | Action |
|---|---|
| `Ctrl+Shift+P`, `F1` | Command palette (commands and settings) |
| `Ctrl+P` | Go to file |
| `Ctrl+,` | Settings |
| `Ctrl+Shift+X` | Extensions |
| `Shift+Alt+F` | Format the document |
| `Ctrl+Space` | Show suggestions |
| `Alt+Z` | Word wrap |
| `Ctrl+=`, `Ctrl+-`, `Ctrl+0` | Zoom in, out, reset |
| `Ctrl+O` | Open a folder |
| `Ctrl+B` | Show or hide the side panel |
| `Ctrl+`` ` / `Ctrl+J` | Show or hide the terminal |
| `Ctrl+Shift+`` ` | New terminal |
| `Ctrl+S` | Save |
| `Ctrl+W` | Close the tab |
| `Ctrl+Tab`, `Ctrl+Shift+Tab` | Next, previous tab |
| `Ctrl+Z`, `Ctrl+Y` | Undo, redo |
| `Ctrl+F`, `Ctrl+H` | Find, find and replace |
| `F3`, `Shift+F3` | Next, previous match |
| `Ctrl+G` | Go to line |
| `Ctrl+Shift+F` | Search in folder |
| `Ctrl+N` | New file |
| `F2` | Rename |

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

The app icon is drawn in `assets/icon/codix.svg`; `cargo run --manifest-path tools/make-icons/Cargo.toml` regenerates `codix.png`, `codix.ico`, `codix.icns` and the installer images from it.

Code map: `app.rs` (state, layout, menus, running commands, preferences), `commands.rs` (every command and its shortcuts), `settings.rs` (settings and their descriptions), `palette.rs` (command palette and go to file), `find.rs` (text search shared by the find bar and the Search tab), `findbar.rs` (find, replace and go to line), `search.rs` (search in folder), `settings_page.rs` and `extensions_page.rs` (the two pages), `controls.rs` (switch, segmented choice, stepper, search field), `motion.rs` (animation tempos and curves), `workspace.rs` (the folder tree, lazy listing, file watcher, file index), `sidebar.rs` (the side panel), `icons.rs` (file-type icons), `languages.rs` (language of a file), `editor/` (`buffer.rs` text and editing commands, `history.rs` undo/redo, `wrap.rs` visual rows, `view.rs` the editor widget and suggestions, `tabs.rs` the tab bar), `extensions/` (`mod.rs` bundles and their manifest, `format.rs` formatting, `suggest.rs` completion), `syntax/` (`mod.rs` line states and their cache, `code.rs` the lexer of programming and data languages, `langs.rs` their keywords and habits, `markup.rs` HTML, Markdown and CSS), `terminal/` (`mod.rs` sessions and the shell, `view.rs` drawing and input, `keys.rs` key codes), `theme.rs` (Helix look), `titlebar.rs` (custom title bar and search box), `welcome.rs` (screen without a folder), `i18n.rs` (French and English).

### Writing an extension

A bundle is a folder with a `codix-extension.toml`; the built-in ones in `extensions/format/` and `extensions/suggest/` are complete, commented examples. In short:

```toml
id = "acme.go"              # lowercase letters, digits, . _ -
name = "Go tools"
name_fr = "Outils Go"       # optional
version = "1.0.0"
publisher = "Acme"
icon = "rabbit"             # a Lucide icon name
description = "…"

[[formatters]]              # source on stdin, result on stdout; first one installed wins
languages = ["go"]
command = "gofmt"
args = []                   # "{file}" is replaced by the file's path

[[completions]]
languages = ["go"]
keywords = ["func", "package", "import"]
builtins = ["fmt", "Println"]

[[completions.snippets]]
prefix = "func"
description = "Function"
body = "func ${1:name}(${2}) {\n\t$0\n}"
```

Zip the folder and rename it `.codixext` to share it. Language ids are those of `src/languages.rs`.

## Releasing

1. Raise `version` in `Cargo.toml` and write `docs/releases/vX.Y.Z.md`.
2. Push a `vX.Y.Z` tag. `.github/workflows/release.yml` tests, then builds one file per system and publishes the release with those notes: `codix-windows-setup.exe` (Inno Setup, `packaging/windows/codix.iss`), `codix-macos.dmg` (universal app, `packaging/macos/build-dmg.sh`), `codix-linux.AppImage` (built on Ubuntu 22.04, `packaging/linux/build-appimage.sh`) and `codix-linux.deb` (same binary, `packaging/linux/build-deb.sh`). File names carry no version, so `releases/latest/download/<file>` always serves the newest.

Pull requests that touch the packaging, and manual runs, build the same files as workflow artifacts without publishing. `cargo run --manifest-path tools/make-icons/Cargo.toml` regenerates the icons (`codix.png`, `.ico`, `.icns`) and the installer images from `assets/icon/codix.svg`.

## Design

codix follows the Helix design: the Helix colour palette on the Dusk DS structure, as in [netlix](https://github.com/org-helix/netlix). Bricolage Grotesque titles, Geist text, Geist Mono code, a 4 px grid, 8/12/16 radii, and no drop shadows. The dark theme uses a deepened ink canvas (`#1E1914`), Pale Amber text, Red `#B24E30` as the only action colour and Blush for focus.

All colours live in `src/theme.rs`. File icons use a tint per family of files, taken from the palette; the terminal needs yellow, blue and cyan, which Helix does not have, so warm versions were added and marked as extrapolated. Code colours keep the same hues in both themes (Red keywords, amber functions, teal types, blue variables, sage strings). Unit tests check WCAG AA contrast for the text, the code and the terminal colours, and 3:1 for the icons, in both themes.

Icons are glyphs of [Lucide](https://lucide.dev) (ISC licence), never third-party logos. Fonts are bundled under the SIL Open Font License (`assets/fonts/OFL-*.txt`).

## Licence

codix is free software, released under the [GNU General Public License, version 3](LICENSE). You may use, study, share and change it; versions you distribute must stay under the same licence. The bundled fonts keep their own licence (SIL Open Font License).

Questions, ideas and bug reports are welcome in the [issues](https://github.com/org-helix/codix/issues). Before sending a change, read the [Helix contributing guide](https://github.com/org-helix/.github/blob/main/CONTRIBUTING.md); to report a security problem, follow the [security policy](https://github.com/org-helix/.github/blob/main/SECURITY.md).
