//! File-type icons for the explorer and the tabs.
//!
//! Each file gets a Lucide glyph (one per kind of file, never a third-party logo) and a
//! tint for its family, taken from the Helix palette (`theme::Tints`). Special names
//! (`Cargo.toml`, `Dockerfile`, `.gitignore`…) are matched before extensions.
//! The icon is computed once, when a folder is listed, not on every frame.

use crate::theme::pal;
use eframe::egui::Color32;
use lucide_icons::Icon;

/// Family of a file, which decides the icon colour.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tint {
    Lang,
    Script,
    Config,
    Doc,
    Media,
    Archive,
    Special,
    Folder,
    /// Unknown files: the muted text colour.
    Plain,
}

impl Tint {
    pub fn color(self) -> Color32 {
        let p = pal();
        let t = &p.tints;
        match self {
            Tint::Lang => t.lang,
            Tint::Script => t.script,
            Tint::Config => t.config,
            Tint::Doc => t.doc,
            Tint::Media => t.media,
            Tint::Archive => t.archive,
            Tint::Special => t.special,
            Tint::Folder => t.folder,
            Tint::Plain => p.muted,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct FileIcon {
    pub glyph: Icon,
    pub tint: Tint,
}

// `Icon` has no `PartialEq`: compare the glyphs' code points.
impl PartialEq for FileIcon {
    fn eq(&self, other: &Self) -> bool {
        self.glyph.unicode() == other.glyph.unicode() && self.tint == other.tint
    }
}

impl Eq for FileIcon {}

const fn icon(glyph: Icon, tint: Tint) -> FileIcon {
    FileIcon { glyph, tint }
}

impl FileIcon {
    /// The glyph to draw: plain folders open when expanded, special ones keep theirs.
    pub fn glyph(self, expanded: bool) -> Icon {
        match self.glyph {
            Icon::FolderClosed if expanded => Icon::FolderOpen,
            glyph => glyph,
        }
    }

    pub fn color(self) -> Color32 {
        self.tint.color()
    }
}

/// Icon of a file, from its name (case-insensitive).
pub fn for_file(name: &str) -> FileIcon {
    let lower = name.to_ascii_lowercase();
    if let Some(icon) = by_name(&lower) {
        return icon;
    }
    // ".bashrc" has no extension; "archive.tar.gz" has "gz".
    match lower.rfind('.') {
        Some(dot) if dot > 0 => by_extension(&lower[dot + 1..]),
        _ => icon(Icon::File, Tint::Plain),
    }
}

/// Icon of a folder, from its name. Plain folders get [`Icon::FolderClosed`], which
/// [`FileIcon::glyph`] opens when the folder is expanded.
pub fn for_folder(name: &str) -> FileIcon {
    use Tint::*;
    let lower = name.to_ascii_lowercase();
    match lower.as_str() {
        "src" | "lib" | "source" | "sources" | "crates" | "packages" => {
            icon(Icon::FolderCode, Lang)
        }
        ".git" => icon(Icon::FolderGit2, Special),
        ".github" | ".gitlab" | ".forgejo" | ".gitea" => icon(Icon::FolderGit, Special),
        "target" | "node_modules" | "dist" | "build" | "out" | ".next" | ".nuxt"
        | "__pycache__" | ".venv" | "venv" | "vendor" | ".cache" | "obj" => {
            icon(Icon::FolderArchive, Archive)
        }
        "test" | "tests" | "spec" | "specs" | "__tests__" | "benches" | "e2e" => {
            icon(Icon::FolderCheck, Media)
        }
        ".vscode" | ".cargo" | ".idea" | ".zed" | ".config" | "config" | "configs"
        | ".devcontainer" | ".husky" => icon(Icon::FolderCog, Config),
        "docs" | "doc" | "documentation" | "examples" | "example" => icon(Icon::FolderClosed, Doc),
        "assets" | "images" | "img" | "icons" | "fonts" | "public" | "static" | "media" => {
            icon(Icon::FolderClosed, Media)
        }
        "scripts" | "tools" | "packaging" | "ci" => icon(Icon::FolderClosed, Script),
        _ => icon(Icon::FolderClosed, Folder),
    }
}

/// Generated folders that are shown with a dimmed name.
pub fn is_generated_folder(name: &str) -> bool {
    matches!(
        name,
        "target"
            | "node_modules"
            | "dist"
            | "build"
            | "out"
            | ".next"
            | ".nuxt"
            | "__pycache__"
            | ".venv"
            | "venv"
            | ".cache"
    )
}

fn by_name(lower: &str) -> Option<FileIcon> {
    use Tint::*;
    let found = match lower {
        "cargo.toml" => icon(Icon::Package, Lang),
        "package.json" | "deno.json" | "composer.json" | "pyproject.toml" | "gemfile"
        | "go.mod" | "pom.xml" | "build.gradle" | "build.gradle.kts" => icon(Icon::Package, Script),
        "cargo.lock" | "package-lock.json" | "yarn.lock" | "pnpm-lock.yaml" | "bun.lockb"
        | "bun.lock" | "poetry.lock" | "uv.lock" | "composer.lock" | "gemfile.lock"
        | "flake.lock" | "go.sum" => icon(Icon::Lock, Special),
        "dockerfile"
        | "containerfile"
        | "docker-compose.yml"
        | "docker-compose.yaml"
        | "compose.yml"
        | "compose.yaml"
        | ".dockerignore" => icon(Icon::Container, Config),
        "makefile" | "gnumakefile" | "justfile" | "cmakelists.txt" | "meson.build" | "rakefile" => {
            icon(Icon::Hammer, Config)
        }
        "build.rs" => icon(Icon::Hammer, Lang),
        ".gitignore" | ".gitattributes" | ".gitmodules" | ".gitkeep" | ".mailmap" => {
            icon(Icon::GitBranch, Special)
        }
        "license" | "license.md" | "license.txt" | "licence" | "licence.md" | "copying"
        | "copying.md" | "unlicense" => icon(Icon::Scale, Doc),
        "changelog" | "changelog.md" | "changes.md" | "history.md" => icon(Icon::BookText, Doc),
        "rust-toolchain"
        | "rust-toolchain.toml"
        | "rustfmt.toml"
        | ".rustfmt.toml"
        | "clippy.toml"
        | ".editorconfig"
        | ".prettierrc"
        | ".eslintrc"
        | "tsconfig.json"
        | "jsconfig.json"
        | ".npmrc"
        | ".nvmrc" => icon(Icon::FileCog, Config),
        _ if lower == "readme" || lower.starts_with("readme.") => icon(Icon::BookOpen, Doc),
        _ if lower == ".env" || lower.starts_with(".env.") => icon(Icon::KeyRound, Special),
        _ => return None,
    };
    Some(found)
}

fn by_extension(ext: &str) -> FileIcon {
    use Tint::*;
    match ext {
        // Compiled languages.
        "rs" => icon(Icon::Cog, Lang),
        "c" | "h" | "cpp" | "cc" | "cxx" | "hpp" | "hh" | "hxx" | "m" | "mm" => {
            icon(Icon::Cpu, Lang)
        }
        "asm" | "s" | "wasm" | "wat" => icon(Icon::Cpu, Lang),
        "go" => icon(Icon::Rabbit, Lang),
        "java" | "kt" | "kts" | "scala" | "groovy" | "clj" => icon(Icon::Coffee, Lang),
        "cs" | "fs" | "vb" => icon(Icon::Hash, Lang),
        "swift" => icon(Icon::Bird, Lang),
        "zig" => icon(Icon::Zap, Lang),
        "dart" => icon(Icon::Target, Lang),
        "hs" | "ml" | "mli" | "elm" | "purs" => icon(Icon::Lambda, Lang),
        "ex" | "exs" | "erl" | "hrl" | "gleam" => icon(Icon::Droplet, Lang),
        // Scripts and the web.
        "js" | "mjs" | "cjs" => icon(Icon::FileCode, Script),
        "ts" | "mts" | "cts" => icon(Icon::FileType, Script),
        "jsx" | "tsx" => icon(Icon::Atom, Script),
        "vue" => icon(Icon::Triangle, Script),
        "svelte" | "astro" => icon(Icon::Flame, Script),
        "py" | "pyi" | "pyw" => icon(Icon::Worm, Script),
        "ipynb" => icon(Icon::NotebookPen, Script),
        "rb" | "erb" => icon(Icon::Gem, Script),
        "php" => icon(Icon::SquareCode, Script),
        "lua" => icon(Icon::Moon, Script),
        "pl" | "pm" | "r" | "jl" => icon(Icon::ChartLine, Script),
        "sh" | "bash" | "zsh" | "fish" | "nu" | "ps1" | "psm1" | "psd1" | "bat" | "cmd" => {
            icon(Icon::SquareTerminal, Script)
        }
        "html" | "htm" | "xhtml" => icon(Icon::CodeXml, Script),
        "css" => icon(Icon::Palette, Script),
        "scss" | "sass" | "less" | "styl" => icon(Icon::Paintbrush, Script),
        // Configuration and data.
        "json" | "jsonc" | "json5" => icon(Icon::Braces, Config),
        "toml" | "ini" | "cfg" | "conf" | "properties" | "editorconfig" => {
            icon(Icon::FileCog, Config)
        }
        "yaml" | "yml" => icon(Icon::SlidersHorizontal, Config),
        "xml" | "xsd" | "plist" | "xaml" | "csproj" | "iss" => icon(Icon::CodeXml, Config),
        "csv" | "tsv" | "xls" | "xlsx" | "ods" => icon(Icon::Sheet, Config),
        "sql" | "db" | "sqlite" | "sqlite3" | "prisma" => icon(Icon::Database, Config),
        "graphql" | "gql" | "proto" => icon(Icon::Webhook, Config),
        "nix" => icon(Icon::Snowflake, Config),
        // Version control and secrets.
        "lock" => icon(Icon::Lock, Special),
        "env" | "pem" | "key" | "crt" | "cer" | "p12" | "pub" | "gpg" | "asc" => {
            icon(Icon::KeyRound, Special)
        }
        "diff" | "patch" => icon(Icon::GitBranch, Special),
        // Documents.
        "md" | "mdx" | "markdown" | "rst" | "adoc" | "org" | "tex" => icon(Icon::FileText, Doc),
        "txt" | "log" | "rtf" | "doc" | "docx" | "odt" => icon(Icon::FileText, Doc),
        "pdf" | "epub" => icon(Icon::BookText, Doc),
        // Media.
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" | "ico" | "icns" | "avif" | "tif"
        | "tiff" | "heic" => icon(Icon::Image, Media),
        "svg" => icon(Icon::PenTool, Media),
        "psd" | "xcf" | "fig" | "kra" | "blend" => icon(Icon::Palette, Media),
        "mp3" | "wav" | "ogg" | "flac" | "m4a" | "opus" | "aac" => icon(Icon::Music, Media),
        "mp4" | "mov" | "webm" | "mkv" | "avi" | "m4v" => icon(Icon::Film, Media),
        "ttf" | "otf" | "woff" | "woff2" => icon(Icon::Type, Media),
        // Archives and binaries.
        "zip" | "tar" | "gz" | "tgz" | "bz2" | "xz" | "zst" | "7z" | "rar" | "deb" | "rpm"
        | "dmg" | "iso" | "appimage" | "apk" | "jar" | "crate" => icon(Icon::FileArchive, Archive),
        "exe" | "dll" | "so" | "dylib" | "bin" | "o" | "a" | "lib" | "obj" | "pdb" | "msi"
        | "rlib" | "class" | "pyc" => icon(Icon::Binary, Archive),
        _ => icon(Icon::File, Plain),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_special_names_before_extensions() {
        assert_eq!(for_file("Cargo.toml"), icon(Icon::Package, Tint::Lang));
        assert_eq!(for_file("Cargo.lock"), icon(Icon::Lock, Tint::Special));
        assert_eq!(
            for_file("README.md").glyph.unicode(),
            Icon::BookOpen.unicode()
        );
        assert_eq!(for_file("LICENSE").glyph.unicode(), Icon::Scale.unicode());
        assert_eq!(
            for_file("Dockerfile").glyph.unicode(),
            Icon::Container.unicode()
        );
        assert_eq!(
            for_file(".gitignore").glyph.unicode(),
            Icon::GitBranch.unicode()
        );
        assert_eq!(
            for_file(".env.local").glyph.unicode(),
            Icon::KeyRound.unicode()
        );
        assert_eq!(for_file("build.rs").glyph.unicode(), Icon::Hammer.unicode());
    }

    #[test]
    fn matches_extensions_case_insensitively() {
        assert_eq!(for_file("main.rs"), icon(Icon::Cog, Tint::Lang));
        assert_eq!(for_file("App.TSX").glyph.unicode(), Icon::Atom.unicode());
        assert_eq!(for_file("script.py").glyph.unicode(), Icon::Worm.unicode());
        assert_eq!(for_file("data.json").tint, Tint::Config);
        assert_eq!(for_file("photo.JPG").tint, Tint::Media);
        assert_eq!(
            for_file("backup.tar.gz").glyph.unicode(),
            Icon::FileArchive.unicode()
        );
        assert_eq!(for_file("notes.md").tint, Tint::Doc);
    }

    #[test]
    fn unknown_and_dot_files_are_plain() {
        assert_eq!(for_file("mystery.xyz"), icon(Icon::File, Tint::Plain));
        assert_eq!(for_file(".bashrc"), icon(Icon::File, Tint::Plain));
        assert_eq!(for_file("noextension"), icon(Icon::File, Tint::Plain));
    }

    #[test]
    fn folders_have_their_own_icons() {
        assert_eq!(
            for_folder("src").glyph.unicode(),
            Icon::FolderCode.unicode()
        );
        assert_eq!(
            for_folder(".github").glyph.unicode(),
            Icon::FolderGit.unicode()
        );
        assert_eq!(for_folder("target").tint, Tint::Archive);
        assert_eq!(
            for_folder("tests").glyph.unicode(),
            Icon::FolderCheck.unicode()
        );
        let plain = for_folder("whatever");
        assert_eq!(plain.glyph(false).unicode(), Icon::FolderClosed.unicode());
        assert_eq!(plain.glyph(true).unicode(), Icon::FolderOpen.unicode());
        // Special folders keep their glyph when expanded.
        assert_eq!(
            for_folder("src").glyph(true).unicode(),
            Icon::FolderCode.unicode()
        );
    }
}
