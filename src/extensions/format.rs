//! Formatting a file with the formatters of enabled extensions.
//!
//! For the file's language, the first formatter whose program is installed (on the
//! PATH) is run: the text goes to its stdin, the formatted text comes back on stdout.
//! Without one, an extension with `fallback_formatter` cleans up whitespace, which works
//! for any language. Formatting runs on a worker thread; the app applies the result as
//! one undoable edit if the file did not change meanwhile.

use super::Formatter;
use crate::i18n::tr;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const TIMEOUT: Duration = Duration::from_secs(15);

/// What formatted the text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum By {
    Program(String),
    Whitespace,
}

/// Format `text` (the file at `path`). `Ok(None)` when nothing can format it.
pub fn format(
    text: &str,
    path: &Path,
    formatters: &[Formatter],
    fallback: bool,
) -> Result<Option<(String, By)>, String> {
    for f in formatters {
        let Some(program) = find_program(&f.command) else {
            continue;
        };
        let out = run(&program, &f.args, path, text)?;
        return Ok(Some((out, By::Program(f.command.clone()))));
    }
    Ok(fallback.then(|| (whitespace(text), By::Whitespace)))
}

/// Remove trailing spaces and tabs, and end the text with exactly one line break.
pub fn whitespace(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for line in text.split('\n') {
        out.push_str(line.trim_end_matches([' ', '\t', '\r']));
        out.push('\n');
    }
    let trimmed = out.trim_end_matches('\n').len();
    out.truncate(trimmed);
    if !out.is_empty() {
        out.push('\n');
    }
    out
}

/// Full path of a program found on the PATH (with the Windows executable extensions).
pub fn find_program(name: &str) -> Option<PathBuf> {
    let direct = Path::new(name);
    if direct.components().count() > 1 {
        return direct.is_file().then(|| direct.to_path_buf());
    }
    let exts: Vec<String> = if cfg!(windows) {
        std::env::var("PATHEXT")
            .unwrap_or_else(|_| ".EXE;.CMD;.BAT;.COM".into())
            .split(';')
            .map(|e| e.to_ascii_lowercase())
            .collect()
    } else {
        vec![String::new()]
    };
    let paths = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&paths) {
        for ext in &exts {
            let candidate = dir.join(format!("{name}{ext}"));
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}

fn run(program: &Path, args: &[String], path: &Path, text: &str) -> Result<String, String> {
    let file = path.display().to_string();
    let mut command = Command::new(program);
    command
        .args(args.iter().map(|a| a.replace("{file}", &file)))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    // Run next to the file, so formatters find its project configuration
    // (rustfmt.toml, .prettierrc…). A bare file name has an empty parent: keep ours.
    if let Some(dir) = path.parent().filter(|d| d.is_dir()) {
        command.current_dir(dir);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let name = program
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let mut child = command.spawn().map_err(|e| format!("{name}: {e}"))?;
    // Write stdin and read stdout/stderr on their own threads: a formatter may fill its
    // output pipe before it has read all its input.
    let mut stdin = child.stdin.take().expect("piped");
    let input = text.to_owned();
    let writer = std::thread::spawn(move || {
        let _ = stdin.write_all(input.as_bytes());
    });
    let mut stdout = child.stdout.take().expect("piped");
    let reader = std::thread::spawn(move || {
        let mut out = Vec::new();
        let _ = stdout.read_to_end(&mut out);
        out
    });
    let mut stderr = child.stderr.take().expect("piped");
    let errors = std::thread::spawn(move || {
        let mut out = String::new();
        let _ = stderr.read_to_string(&mut out);
        out
    });
    let start = Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait().map_err(|e| e.to_string())? {
            break status;
        }
        if start.elapsed() > TIMEOUT {
            let _ = child.kill();
            return Err(format!(
                "{name}: {}",
                tr("trop long, arrêté", "took too long, stopped")
            ));
        }
        std::thread::sleep(Duration::from_millis(10));
    };
    let _ = writer.join();
    let out = reader.join().unwrap_or_default();
    let err = errors.join().unwrap_or_default();
    if !status.success() {
        let first = err.lines().find(|l| !l.trim().is_empty()).unwrap_or("");
        return Err(format!("{name}: {}", first.trim()));
    }
    let out = String::from_utf8(out)
        .map_err(|_| format!("{name}: {}", tr("sortie non UTF-8", "output is not UTF-8")))?;
    Ok(out.replace("\r\n", "\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cleans_up_whitespace() {
        assert_eq!(whitespace("a  \nb\t\n\n\n"), "a\nb\n");
        assert_eq!(whitespace("x"), "x\n");
        assert_eq!(whitespace("  keep indent  \n"), "  keep indent\n");
        assert_eq!(whitespace(""), "");
    }

    #[test]
    fn falls_back_when_no_formatter_is_installed() {
        let missing = Formatter {
            languages: vec!["rust".into()],
            command: "codix-no-such-formatter".into(),
            args: vec![],
        };
        let path = Path::new("x.rs");
        assert_eq!(
            format("a  \n", path, std::slice::from_ref(&missing), false).unwrap(),
            None
        );
        assert_eq!(
            format("a  \n", path, &[missing], true).unwrap(),
            Some(("a\n".to_owned(), By::Whitespace))
        );
    }

    #[test]
    fn formats_rust_with_rustfmt_through_the_built_in_manifest() {
        // rustfmt comes with Rust (and is installed in CI); the arguments are those of
        // the built-in Formatting extension.
        if find_program("rustfmt").is_none() {
            return;
        }
        let mut settings = crate::settings::Settings::default();
        settings.extensions.insert("codix.format".into(), true);
        let ext = crate::extensions::Extensions::load_from(None, &settings);
        let formatters = ext.formatters("rust");
        let (out, by) = format(
            "fn main(){let x=1;}",
            Path::new("main.rs"),
            &formatters,
            true,
        )
        .unwrap()
        .unwrap();
        assert_eq!(out, "fn main() {\n    let x = 1;\n}\n");
        assert_eq!(by, By::Program("rustfmt".into()));
    }
}
