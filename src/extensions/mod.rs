//! Extensions: bundles that add formatters and completion data to codix.
//!
//! A bundle is a folder holding `codix-extension.toml` (see `extensions/*/` in the
//! repository for the two built-in ones, which are bundles like any other). It can be
//! imported as that folder, as the `.toml` file alone, or as a `.codixext` / `.zip`
//! archive of the folder. Imported bundles are copied into the app's data folder and
//! start disabled. Built-in bundles ship inside the app; every bundle is turned on or
//! off on the Extensions page. Downloading from an online catalogue will come later.
//!
//! Bundles hold data, not code: formatters are external programs named in the manifest,
//! which the Extensions page lists before anything runs.

pub mod format;
pub mod suggest;

use crate::i18n::{self, Lang};
use crate::settings::Settings;
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

pub const MANIFEST: &str = "codix-extension.toml";

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Manifest {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub name_fr: Option<String>,
    pub version: String,
    #[serde(default)]
    pub publisher: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub description_fr: Option<String>,
    /// A Lucide icon name (`"sparkles"`, `"wand-sparkles"`…).
    #[serde(default)]
    pub icon: Option<String>,
    #[serde(default)]
    pub formatters: Vec<Formatter>,
    /// Clean up whitespace in files that no formatter handles.
    #[serde(default)]
    pub fallback_formatter: bool,
    #[serde(default)]
    pub completions: Vec<CompletionSet>,
}

/// An external formatter: reads the file on stdin, writes the result on stdout.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Formatter {
    pub languages: Vec<String>,
    pub command: String,
    /// `{file}` is replaced by the path of the file being formatted.
    #[serde(default)]
    pub args: Vec<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct CompletionSet {
    pub languages: Vec<String>,
    #[serde(default)]
    pub keywords: Vec<String>,
    #[serde(default)]
    pub builtins: Vec<String>,
    #[serde(default)]
    pub snippets: Vec<Snippet>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Snippet {
    pub prefix: String,
    pub body: String,
    #[serde(default)]
    pub description: String,
}

impl Manifest {
    pub fn parse(text: &str) -> Result<Self, String> {
        let m: Manifest = toml::from_str(text).map_err(|e| e.message().to_owned())?;
        m.validate()?;
        Ok(m)
    }

    fn validate(&self) -> Result<(), String> {
        let id_ok = !self.id.is_empty()
            && self.id.len() <= 64
            && self
                .id
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || "._-".contains(c));
        if !id_ok {
            return Err(crate::tf!(
                "identifiant invalide « {} » (lettres minuscules, chiffres, . _ -)",
                "invalid id \"{}\" (lowercase letters, digits, . _ -)",
                self.id
            ));
        }
        if self.name.trim().is_empty() || self.version.trim().is_empty() {
            return Err(i18n::tr(
                "il manque le nom ou la version",
                "the name or the version is missing",
            )
            .into());
        }
        Ok(())
    }

    pub fn display_name(&self) -> &str {
        match (i18n::lang(), &self.name_fr) {
            (Lang::Fr, Some(fr)) => fr,
            _ => &self.name,
        }
    }

    pub fn display_description(&self) -> &str {
        match (i18n::lang(), &self.description_fr) {
            (Lang::Fr, Some(fr)) => fr,
            _ => &self.description,
        }
    }

    /// Programs this extension may start.
    pub fn commands(&self) -> Vec<&str> {
        let mut out: Vec<&str> = self.formatters.iter().map(|f| f.command.as_str()).collect();
        out.dedup();
        out
    }

    /// Languages this extension does something for.
    pub fn languages(&self) -> Vec<&str> {
        let mut out: Vec<&str> = self
            .formatters
            .iter()
            .flat_map(|f| f.languages.iter())
            .chain(self.completions.iter().flat_map(|c| c.languages.iter()))
            .map(String::as_str)
            .collect();
        out.sort_unstable();
        out.dedup();
        out
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Source {
    BuiltIn,
    /// Folder it was copied to.
    Imported(PathBuf),
}

pub struct Extension {
    pub manifest: Manifest,
    pub source: Source,
    pub enabled: bool,
}

const BUILT_IN: [&str; 2] = [
    include_str!("../../extensions/format/codix-extension.toml"),
    include_str!("../../extensions/suggest/codix-extension.toml"),
];

pub struct Extensions {
    pub list: Vec<Extension>,
    /// Where imported bundles live (`None`: no data folder, import disabled).
    dir: Option<PathBuf>,
    /// Bundles that could not be read at startup (folder, reason).
    pub broken: Vec<(PathBuf, String)>,
}

impl Extensions {
    /// Built-in bundles and those imported into the app's data folder.
    pub fn load(settings: &Settings) -> Self {
        let dir = eframe::storage_dir("codix").map(|d| d.join("extensions"));
        Self::load_from(dir, settings)
    }

    pub fn load_from(dir: Option<PathBuf>, settings: &Settings) -> Self {
        let mut list: Vec<Extension> = BUILT_IN
            .iter()
            .map(|text| Extension {
                manifest: Manifest::parse(text).expect("built-in manifests are valid"),
                source: Source::BuiltIn,
                enabled: false,
            })
            .collect();
        let mut broken = Vec::new();
        if let Some(dir) = &dir
            && let Ok(entries) = fs::read_dir(dir)
        {
            let mut folders: Vec<PathBuf> = entries
                .flatten()
                .map(|e| e.path())
                .filter(|p| p.is_dir())
                .collect();
            folders.sort();
            for folder in folders {
                match fs::read_to_string(folder.join(MANIFEST))
                    .map_err(|e| e.to_string())
                    .and_then(|t| Manifest::parse(&t))
                {
                    Ok(manifest) if list.iter().all(|e| e.manifest.id != manifest.id) => {
                        list.push(Extension {
                            manifest,
                            source: Source::Imported(folder),
                            enabled: false,
                        });
                    }
                    Ok(_) => {}
                    Err(err) => broken.push((folder, err)),
                }
            }
        }
        let mut ext = Self { list, dir, broken };
        ext.apply(settings);
        ext
    }

    /// Take the on/off choices from the settings (everything is off by default).
    pub fn apply(&mut self, settings: &Settings) {
        for e in &mut self.list {
            e.enabled = settings
                .extensions
                .get(&e.manifest.id)
                .copied()
                .unwrap_or(false);
        }
    }

    pub fn get(&self, id: &str) -> Option<&Extension> {
        self.list.iter().find(|e| e.manifest.id == id)
    }

    fn enabled(&self) -> impl Iterator<Item = &Manifest> {
        self.list.iter().filter(|e| e.enabled).map(|e| &e.manifest)
    }

    /// Formatters of enabled extensions for a language, in manifest order.
    pub fn formatters(&self, language: &str) -> Vec<Formatter> {
        self.enabled()
            .flat_map(|m| m.formatters.iter())
            .filter(|f| f.languages.iter().any(|l| l == language))
            .cloned()
            .collect()
    }

    /// An enabled extension cleans up files without a formatter.
    pub fn has_fallback_formatter(&self) -> bool {
        self.enabled().any(|m| m.fallback_formatter)
    }

    /// Any enabled extension formats anything at all.
    pub fn can_format(&self) -> bool {
        self.enabled()
            .any(|m| m.fallback_formatter || !m.formatters.is_empty())
    }

    /// Completion data of enabled extensions for a language.
    pub fn completions(&self, language: &str) -> Vec<&CompletionSet> {
        self.enabled()
            .flat_map(|m| m.completions.iter())
            .filter(|c| c.languages.iter().any(|l| l == language))
            .collect()
    }

    pub fn can_import(&self) -> bool {
        self.dir.is_some()
    }

    /// Import a bundle (folder, manifest file, or `.codixext`/`.zip` archive). It
    /// replaces an imported bundle with the same id; it never replaces a built-in one.
    /// Returns the bundle's id; it starts disabled.
    pub fn import(&mut self, path: &Path) -> Result<String, String> {
        let dir = self
            .dir
            .clone()
            .ok_or_else(|| i18n::tr("aucun dossier de données", "no data folder").to_owned())?;
        let bundle = read_bundle(path)?;
        let id = bundle.manifest.id.clone();
        if self.get(&id).is_some_and(|e| e.source == Source::BuiltIn) {
            return Err(i18n::tr(
                "une extension intégrée porte déjà cet identifiant",
                "a built-in extension already has this id",
            )
            .into());
        }
        let target = dir.join(&id);
        if target.exists() {
            fs::remove_dir_all(&target).map_err(|e| e.to_string())?;
        }
        for (rel, bytes) in &bundle.files {
            let out = target.join(rel);
            if let Some(parent) = out.parent() {
                fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            fs::write(&out, bytes).map_err(|e| e.to_string())?;
        }
        self.list.retain(|e| e.manifest.id != id);
        self.list.push(Extension {
            manifest: bundle.manifest,
            source: Source::Imported(target),
            enabled: false,
        });
        Ok(id)
    }

    /// Delete an imported bundle from the data folder.
    pub fn remove(&mut self, id: &str) -> Result<(), String> {
        let Some(i) = self.list.iter().position(|e| e.manifest.id == id) else {
            return Ok(());
        };
        if let Source::Imported(folder) = &self.list[i].source {
            fs::remove_dir_all(folder).map_err(|e| e.to_string())?;
            self.list.remove(i);
        }
        Ok(())
    }
}

struct Bundle {
    manifest: Manifest,
    /// Files relative to the bundle's root, the manifest included.
    files: Vec<(PathBuf, Vec<u8>)>,
}

const MAX_BUNDLE_BYTES: u64 = 32 * 1024 * 1024;

fn read_bundle(path: &Path) -> Result<Bundle, String> {
    let mut files = Vec::new();
    if path.is_dir() {
        collect_dir(path, Path::new(""), &mut files)?;
    } else if path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("toml"))
    {
        files.push((
            PathBuf::from(MANIFEST),
            fs::read(path).map_err(|e| e.to_string())?,
        ));
    } else {
        files = read_zip(path)?;
    }
    let manifest_bytes = files
        .iter()
        .find(|(p, _)| p == Path::new(MANIFEST))
        .map(|(_, b)| b)
        .ok_or_else(|| {
            crate::tf!(
                "{} introuvable dans le bundle",
                "{} not found in the bundle",
                MANIFEST
            )
        })?;
    let text = std::str::from_utf8(manifest_bytes).map_err(|e| e.to_string())?;
    Ok(Bundle {
        manifest: Manifest::parse(text)?,
        files,
    })
}

fn collect_dir(root: &Path, rel: &Path, out: &mut Vec<(PathBuf, Vec<u8>)>) -> Result<(), String> {
    for entry in fs::read_dir(root.join(rel))
        .map_err(|e| e.to_string())?
        .flatten()
    {
        let rel = rel.join(entry.file_name());
        let path = root.join(&rel);
        if path.is_dir() {
            collect_dir(root, &rel, out)?;
        } else {
            out.push((rel, fs::read(&path).map_err(|e| e.to_string())?));
        }
    }
    Ok(())
}

/// Files of a zip archive. A single top-level folder (an archive of the bundle's folder
/// rather than of its contents) is stripped. Paths leaving the archive are refused.
fn read_zip(path: &Path) -> Result<Vec<(PathBuf, Vec<u8>)>, String> {
    let file = fs::File::open(path).map_err(|e| e.to_string())?;
    let mut archive = zip::ZipArchive::new(file).map_err(|e| e.to_string())?;
    let mut files = Vec::new();
    let mut total = 0u64;
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).map_err(|e| e.to_string())?;
        if entry.is_dir() {
            continue;
        }
        let Some(rel) = entry.enclosed_name() else {
            return Err(i18n::tr(
                "chemin non sûr dans l'archive",
                "unsafe path in the archive",
            )
            .into());
        };
        total += entry.size();
        if total > MAX_BUNDLE_BYTES {
            return Err(i18n::tr(
                "bundle trop volumineux (32 Mo maximum)",
                "bundle too large (32 MB maximum)",
            )
            .into());
        }
        let mut bytes = Vec::new();
        entry.read_to_end(&mut bytes).map_err(|e| e.to_string())?;
        files.push((rel, bytes));
    }
    let has_root_manifest = files.iter().any(|(p, _)| p == Path::new(MANIFEST));
    if !has_root_manifest {
        let tops: Vec<_> = files
            .iter()
            .filter_map(|(p, _)| p.components().next().map(|c| c.as_os_str().to_owned()))
            .collect();
        if let Some(first) = tops.first()
            && tops.iter().all(|t| t == first)
        {
            for (p, _) in &mut files {
                *p = p
                    .strip_prefix(first)
                    .map(Path::to_path_buf)
                    .unwrap_or_else(|_| p.clone());
            }
        }
    }
    Ok(files)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("codix-ext-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    const SAMPLE: &str = "id = \"acme.go\"\nname = \"Go tools\"\nversion = \"0.1.0\"\n\n[[completions]]\nlanguages = [\"go\"]\nkeywords = [\"func\", \"package\"]\n";

    #[test]
    fn built_ins_load_disabled_and_follow_settings() {
        let mut settings = Settings::default();
        let ext = Extensions::load_from(None, &settings);
        assert!(ext.get("codix.format").is_some_and(|e| !e.enabled));
        assert!(
            ext.completions("python").is_empty(),
            "nothing until enabled"
        );
        settings.extensions.insert("codix.suggest".into(), true);
        let ext = Extensions::load_from(None, &settings);
        for lang in [
            "python",
            "javascript",
            "java",
            "rust",
            "php",
            "c",
            "cpp",
            "go",
            "shell",
            "sql",
            "yaml",
            "compose",
            "dockerfile",
            "toml",
            "makefile",
            "html",
            "css",
            "scss",
            "kotlin",
            "csharp",
            "ruby",
            "lua",
            "swift",
            "powershell",
        ] {
            assert!(!ext.completions(lang).is_empty(), "{lang}");
        }
    }

    #[test]
    fn rejects_bad_manifests() {
        assert!(
            Manifest::parse("name = \"x\"\nversion = \"1\"").is_err(),
            "no id"
        );
        assert!(Manifest::parse("id = \"Bad Id\"\nname = \"x\"\nversion = \"1\"").is_err());
        assert!(Manifest::parse(SAMPLE).is_ok());
    }

    #[test]
    fn imports_a_folder_a_manifest_and_a_zip_and_removes_them() {
        let data = temp("data");
        let mut ext = Extensions::load_from(Some(data.clone()), &Settings::default());

        let src = temp("src");
        fs::write(src.join(MANIFEST), SAMPLE).unwrap();
        assert_eq!(ext.import(&src).unwrap(), "acme.go");
        assert!(data.join("acme.go").join(MANIFEST).is_file());
        assert!(
            !ext.get("acme.go").unwrap().enabled,
            "imported bundles start disabled"
        );

        // A zip of the bundle's folder, replacing the same id.
        let zip_path = src.join("go.codixext");
        {
            let mut zip = zip::ZipWriter::new(fs::File::create(&zip_path).unwrap());
            zip.start_file(
                "go-tools/codix-extension.toml",
                zip::write::SimpleFileOptions::default(),
            )
            .unwrap();
            zip.write_all(SAMPLE.replace("0.1.0", "0.2.0").as_bytes())
                .unwrap();
            zip.finish().unwrap();
        }
        assert_eq!(ext.import(&zip_path).unwrap(), "acme.go");
        assert_eq!(ext.get("acme.go").unwrap().manifest.version, "0.2.0");
        assert_eq!(
            ext.list
                .iter()
                .filter(|e| e.manifest.id == "acme.go")
                .count(),
            1
        );

        // Reloading finds it again.
        let again = Extensions::load_from(Some(data.clone()), &Settings::default());
        assert!(again.get("acme.go").is_some());

        ext.remove("acme.go").unwrap();
        assert!(!data.join("acme.go").exists());

        // A built-in id cannot be taken over.
        fs::write(
            src.join("evil.toml"),
            "id = \"codix.format\"\nname = \"x\"\nversion = \"1\"",
        )
        .unwrap();
        assert!(ext.import(&src.join("evil.toml")).is_err());

        fs::remove_dir_all(&data).unwrap();
        fs::remove_dir_all(&src).unwrap();
    }
}
