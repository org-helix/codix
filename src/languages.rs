//! Language of a file, from its name: the key extensions use to say what they apply to.

use std::path::Path;

/// Language id of a file (`"rust"`, `"python"`…), or `None` for plain text.
pub fn of_path(path: &Path) -> Option<&'static str> {
    let name = path.file_name()?.to_string_lossy().to_ascii_lowercase();
    if matches!(name.as_str(), "dockerfile" | "containerfile") {
        return Some("dockerfile");
    }
    if matches!(name.as_str(), "makefile" | "gnumakefile") {
        return Some("makefile");
    }
    if (name.starts_with("compose.") || name.starts_with("docker-compose"))
        && (name.ends_with(".yml") || name.ends_with(".yaml"))
    {
        return Some("compose");
    }
    let ext = name.rsplit_once('.').map(|(_, e)| e)?;
    Some(match ext {
        "rs" => "rust",
        "py" | "pyi" | "pyw" => "python",
        "js" | "mjs" | "cjs" | "jsx" => "javascript",
        "ts" | "mts" | "cts" | "tsx" => "typescript",
        "java" => "java",
        "kt" | "kts" => "kotlin",
        "php" => "php",
        "c" | "h" => "c",
        "cpp" | "cc" | "cxx" | "hpp" | "hh" | "hxx" | "ino" => "cpp",
        "cs" => "csharp",
        "go" => "go",
        "rb" => "ruby",
        "lua" => "lua",
        "swift" => "swift",
        "html" | "htm" => "html",
        "css" => "css",
        "scss" | "sass" | "less" => "scss",
        "json" | "jsonc" | "json5" => "json",
        "yaml" | "yml" => "yaml",
        "toml" => "toml",
        "xml" | "xsd" | "csproj" | "plist" => "xml",
        "md" | "markdown" | "mdx" => "markdown",
        "sh" | "bash" | "zsh" => "shell",
        "ps1" | "psm1" | "psd1" => "powershell",
        "sql" => "sql",
        "vue" => "vue",
        "svelte" => "svelte",
        _ => return None,
    })
}

/// Name of a language for people.
pub fn display_name(id: &str) -> &str {
    match id {
        "rust" => "Rust",
        "python" => "Python",
        "javascript" => "JavaScript",
        "typescript" => "TypeScript",
        "java" => "Java",
        "kotlin" => "Kotlin",
        "php" => "PHP",
        "c" => "C",
        "cpp" => "C++",
        "csharp" => "C#",
        "go" => "Go",
        "ruby" => "Ruby",
        "lua" => "Lua",
        "swift" => "Swift",
        "html" => "HTML",
        "css" => "CSS",
        "scss" => "SCSS",
        "json" => "JSON",
        "yaml" => "YAML",
        "compose" => "Docker Compose",
        "toml" => "TOML",
        "xml" => "XML",
        "markdown" => "Markdown",
        "shell" => "Shell",
        "powershell" => "PowerShell",
        "sql" => "SQL",
        "vue" => "Vue",
        "svelte" => "Svelte",
        "dockerfile" => "Dockerfile",
        "makefile" => "Makefile",
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_languages() {
        assert_eq!(of_path(Path::new("src/main.rs")), Some("rust"));
        assert_eq!(of_path(Path::new("App.TSX")), Some("typescript"));
        assert_eq!(of_path(Path::new("core.hpp")), Some("cpp"));
        assert_eq!(of_path(Path::new("Dockerfile")), Some("dockerfile"));
        assert_eq!(of_path(Path::new("notes.txt")), None);
        assert_eq!(of_path(Path::new(".bashrc")), None);
    }

    #[test]
    fn compose_files_have_their_own_language() {
        for name in [
            "compose.yml",
            "compose.yaml",
            "docker-compose.yml",
            "Docker-Compose.prod.yaml",
        ] {
            assert_eq!(of_path(Path::new(name)), Some("compose"), "{name}");
        }
        assert_eq!(of_path(Path::new(".github/workflows/ci.yml")), Some("yaml"));
        assert_eq!(of_path(Path::new("composer.yml")), Some("yaml"));
        assert_eq!(of_path(Path::new("Dockerfile")), Some("dockerfile"));
    }
}
