//! The folder open in codix: its tree of files, listed lazily and kept fresh.
//!
//! - A folder is read (one `read_dir`) only when it is expanded, on a worker thread, so
//!   the window never waits for the disk.
//! - The explorer draws a flat list of visible [`Row`]s, rebuilt only when the tree
//!   changes; with `ScrollArea::show_rows` only the rows on screen are drawn.
//! - A file-system watcher marks changed folders; those that are listed are read again
//!   after a short pause, keeping which subfolders were expanded.

use crate::icons::{self, FileIcon};
use eframe::egui;
use notify::Watcher;
use std::cmp::Ordering;
use std::collections::BTreeSet;
use std::ffi::OsString;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Duration, Instant};

/// Names never shown in the explorer (as in VS Code's default `files.exclude`).
const HIDDEN: [&str; 5] = [".git", ".svn", ".hg", ".DS_Store", "Thumbs.db"];

/// Wait this long after the last change on disk before reading folders again.
const SETTLE: Duration = Duration::from_millis(200);

pub struct Entry {
    // Two different file names can have the same label in the explorer.
    pub name: OsString,
    pub is_dir: bool,
    pub icon: FileIcon,
    /// Generated folders (`target`, `node_modules`…): name drawn muted.
    pub dimmed: bool,
    /// Folders only: `None` until the folder has been read.
    pub children: Option<Vec<Entry>>,
    pub expanded: bool,
}

impl Entry {
    pub fn new(name: OsString, is_dir: bool) -> Self {
        let label = name.to_string_lossy();
        let icon = if is_dir {
            icons::for_folder(&label)
        } else {
            icons::for_file(&label)
        };
        let dimmed = is_dir && icons::is_generated_folder(&label);
        Self {
            name,
            is_dir,
            icon,
            dimmed,
            children: None,
            expanded: false,
        }
    }
}

/// One line of the explorer.
pub struct Row {
    pub depth: u16,
    /// Path relative to the workspace root.
    pub rel: PathBuf,
    pub name: String,
    pub is_dir: bool,
    pub expanded: bool,
    pub icon: FileIcon,
    pub dimmed: bool,
}

struct Request {
    rel: PathBuf,
    abs: PathBuf,
}

struct Listing {
    rel: PathBuf,
    result: io::Result<Vec<Entry>>,
}

pub struct Workspace {
    pub root: PathBuf,
    pub name: String,
    /// Children of the root, `None` until read.
    entries: Option<Vec<Entry>>,
    rows: Vec<Row>,
    rows_dirty: bool,
    /// Selected row (relative path).
    pub selected: Option<PathBuf>,
    /// Folders being read right now.
    pending: BTreeSet<PathBuf>,
    requests: Sender<Request>,
    results: Receiver<Listing>,
    _watcher: Option<notify::RecommendedWatcher>,
    changes: Receiver<PathBuf>,
    /// Folders changed on disk, read again once changes settle.
    stale: BTreeSet<PathBuf>,
    last_change: Option<Instant>,
    /// The root itself could not be read.
    pub error: Option<String>,
    /// Every file of the folder (relative paths), for "Go to file".
    index: Option<std::sync::Arc<Vec<PathBuf>>>,
    indexing: Option<Receiver<Vec<PathBuf>>>,
    index_stale: bool,
}

impl Workspace {
    pub fn open(root: PathBuf, ctx: &egui::Context) -> Self {
        let root = std::path::absolute(&root).unwrap_or(root);
        let name = root
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| root.display().to_string());

        // Worker thread: reads folders in order and wakes the UI. It ends with the
        // workspace, when the request channel closes.
        let (requests, worker_rx) = mpsc::channel::<Request>();
        let (worker_tx, results) = mpsc::channel();
        let wake = ctx.clone();
        std::thread::Builder::new()
            .name("codix-explorer".into())
            .spawn(move || {
                while let Ok(Request { rel, abs }) = worker_rx.recv() {
                    let result = list_dir(&abs);
                    if worker_tx.send(Listing { rel, result }).is_err() {
                        break;
                    }
                    wake.request_repaint();
                }
            })
            .expect("start the explorer thread");

        let (change_tx, changes) = mpsc::channel();
        let wake = ctx.clone();
        let watcher = notify::recommended_watcher(move |res: notify::Result<notify::Event>| {
            let Ok(event) = res else { return };
            if matches!(event.kind, notify::EventKind::Access(_)) {
                return;
            }
            for path in event.paths {
                let _ = change_tx.send(path);
            }
            wake.request_repaint();
        })
        .and_then(|mut w| w.watch(&root, notify::RecursiveMode::Recursive).map(|()| w))
        .ok();

        let mut ws = Self {
            root,
            name,
            entries: None,
            rows: Vec::new(),
            rows_dirty: true,
            selected: None,
            pending: BTreeSet::new(),
            requests,
            results,
            _watcher: watcher,
            changes,
            stale: BTreeSet::new(),
            last_change: None,
            index: None,
            indexing: None,
            index_stale: false,
            error: None,
        };
        ws.request(PathBuf::new());
        ws
    }

    pub fn abs(&self, rel: &Path) -> PathBuf {
        if rel.as_os_str().is_empty() {
            self.root.clone()
        } else {
            self.root.join(rel)
        }
    }

    /// The root has been read (it may be empty).
    pub fn is_loaded(&self) -> bool {
        self.entries.is_some()
    }

    fn request(&mut self, rel: PathBuf) {
        if self.pending.insert(rel.clone()) {
            let abs = self.abs(&rel);
            let _ = self.requests.send(Request { rel, abs });
        }
    }

    /// Apply finished reads and changes on disk. Call once per frame.
    /// Returns true when something changed on disk (open files may need reloading).
    pub fn poll(&mut self, ctx: &egui::Context) -> bool {
        while let Ok(listing) = self.results.try_recv() {
            self.pending.remove(&listing.rel);
            self.apply(listing);
        }
        let mut changed = false;
        let mut touched = false;
        while let Ok(path) = self.changes.try_recv() {
            touched = true;
            // A change may add or remove a file: "Go to file" lists them again, unless it
            // happened in a folder it skips (builds write to `target` all the time).
            let skipped = path.strip_prefix(&self.root).is_ok_and(|rel| {
                rel.components().any(|c| {
                    let name = c.as_os_str().to_string_lossy();
                    HIDDEN.contains(&name.as_ref()) || icons::is_generated_folder(&name)
                })
            });
            if !skipped {
                self.index_stale = true;
            }
            let Some(parent) = path.parent() else {
                continue;
            };
            let Ok(rel) = parent.strip_prefix(&self.root) else {
                continue;
            };
            // Only folders already read matter; the others are read when expanded.
            if matches!(self.children_mut(rel), Some(Some(_))) {
                self.stale.insert(rel.to_path_buf());
                changed = true;
            }
        }
        if changed {
            self.last_change = Some(Instant::now());
        }
        if let Some(at) = self.last_change {
            let waited = at.elapsed();
            if waited >= SETTLE {
                self.last_change = None;
                for rel in std::mem::take(&mut self.stale) {
                    self.request(rel);
                }
            } else {
                ctx.request_repaint_after(SETTLE - waited);
            }
        }
        touched
    }

    fn apply(&mut self, Listing { rel, result }: Listing) {
        let is_root = rel.as_os_str().is_empty();
        let mut fresh = match result {
            Ok(entries) => entries,
            Err(err) if is_root => {
                self.error = Some(err.to_string());
                Vec::new()
            }
            // A subfolder that disappeared: its parent's next read removes it.
            Err(_) => Vec::new(),
        };
        if is_root {
            self.error = None;
        }
        let Some(slot) = self.children_mut(&rel) else {
            return;
        };
        // Keep what was expanded and already read inside the folders still there.
        if let Some(mut old) = slot.take() {
            for entry in fresh.iter_mut().filter(|e| e.is_dir) {
                if let Some(prev) = old.iter_mut().find(|o| o.is_dir && o.name == entry.name) {
                    entry.children = prev.children.take();
                    entry.expanded = prev.expanded;
                }
            }
        }
        *slot = Some(fresh);
        self.rows_dirty = true;
    }

    /// Children of a folder (the root for an empty path), if that folder is in the tree.
    fn children_mut(&mut self, rel: &Path) -> Option<&mut Option<Vec<Entry>>> {
        if rel.as_os_str().is_empty() {
            return Some(&mut self.entries);
        }
        let entry = self.entry_mut(rel)?;
        entry.is_dir.then_some(&mut entry.children)
    }

    fn entry_mut(&mut self, rel: &Path) -> Option<&mut Entry> {
        let mut entries = self.entries.as_mut()?;
        let mut components = rel.components().peekable();
        while let Some(part) = components.next() {
            let name = part.as_os_str();
            let entry = entries.iter_mut().find(|e| e.name == name)?;
            if components.peek().is_none() {
                return Some(entry);
            }
            entries = entry.children.as_mut()?;
        }
        None
    }

    /// The folder is in the tree and open.
    pub fn is_expanded(&mut self, rel: &Path) -> bool {
        self.entry_mut(rel).is_some_and(|e| e.expanded)
    }

    /// Expand or collapse a folder.
    pub fn toggle(&mut self, rel: &Path) {
        let expanded = self.entry_mut(rel).map(|e| e.expanded);
        if let Some(expanded) = expanded {
            self.set_expanded(rel, !expanded);
        }
    }

    pub fn set_expanded(&mut self, rel: &Path, expanded: bool) {
        let Some(entry) = self.entry_mut(rel) else {
            return;
        };
        if !entry.is_dir || entry.expanded == expanded {
            return;
        }
        entry.expanded = expanded;
        let needs_read = expanded && entry.children.is_none();
        self.rows_dirty = true;
        if needs_read {
            self.request(rel.to_path_buf());
        }
    }

    pub fn collapse_all(&mut self) {
        fn walk(entries: &mut [Entry]) {
            for e in entries {
                e.expanded = false;
                if let Some(children) = &mut e.children {
                    walk(children);
                }
            }
        }
        if let Some(entries) = &mut self.entries {
            walk(entries);
        }
        self.rows_dirty = true;
    }

    /// Read again every folder already read.
    pub fn refresh(&mut self) {
        fn walk(entries: &[Entry], rel: &Path, out: &mut Vec<PathBuf>) {
            for e in entries {
                if let Some(children) = &e.children {
                    let path = rel.join(&e.name);
                    walk(children, &path, out);
                    out.push(path);
                }
            }
        }
        let mut dirs = vec![PathBuf::new()];
        if let Some(entries) = &self.entries {
            walk(entries, Path::new(""), &mut dirs);
        }
        for rel in dirs {
            self.request(rel);
        }
    }

    /// Every file of the folder, for "Go to file". Listed on a worker thread the first
    /// time and after changes on disk; `None` until the first list is ready.
    pub fn file_index(&mut self, ctx: &egui::Context) -> Option<std::sync::Arc<Vec<PathBuf>>> {
        if let Some(rx) = &self.indexing
            && let Ok(files) = rx.try_recv()
        {
            self.index = Some(std::sync::Arc::new(files));
            self.indexing = None;
        }
        if self.indexing.is_none() && (self.index.is_none() || self.index_stale) {
            self.index_stale = false;
            let (tx, rx) = mpsc::channel();
            let root = self.root.clone();
            let wake = ctx.clone();
            std::thread::spawn(move || {
                let _ = tx.send(index_files(&root));
                wake.request_repaint();
            });
            self.indexing = Some(rx);
        }
        self.index.clone()
    }

    /// Expand every folder on the way to `rel` (to show a file opened from elsewhere).
    pub fn reveal(&mut self, rel: &Path) {
        let mut path = PathBuf::new();
        if let Some(parent) = rel.parent() {
            for part in parent.components() {
                path.push(part);
                self.set_expanded(&path, true);
            }
        }
        self.selected = Some(rel.to_path_buf());
    }

    /// The visible rows, in display order.
    pub fn rows(&mut self) -> &[Row] {
        if self.rows_dirty {
            self.rows.clear();
            if let Some(entries) = &self.entries {
                flatten(entries, Path::new(""), 0, &mut self.rows);
            }
            self.rows_dirty = false;
        }
        &self.rows
    }

    pub fn row_index(&mut self, rel: &Path) -> Option<usize> {
        self.rows().iter().position(|r| r.rel == rel)
    }
}

fn flatten(entries: &[Entry], rel: &Path, depth: u16, out: &mut Vec<Row>) {
    for e in entries {
        let path = rel.join(&e.name);
        out.push(Row {
            depth,
            rel: path.clone(),
            name: e.name.to_string_lossy().into_owned(),
            is_dir: e.is_dir,
            expanded: e.expanded,
            icon: e.icon,
            dimmed: e.dimmed,
        });
        if e.expanded
            && let Some(children) = &e.children
        {
            flatten(children, &path, depth + 1, out);
        }
    }
}

/// Entries of one folder: folders first, then files, each in natural order.
/// Files listed for "Go to file": at most this many.
pub const MAX_INDEXED: usize = 200_000;

/// Every file under `root` (relative paths), skipping hidden VCS folders and generated
/// folders (`target`, `node_modules`…), breadth first.
pub fn index_files(root: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut queue = std::collections::VecDeque::from([PathBuf::new()]);
    while let Some(rel) = queue.pop_front() {
        let Ok(entries) = fs::read_dir(root.join(&rel)) else {
            continue;
        };
        for item in entries.flatten() {
            let name = item.file_name();
            if name
                .to_str()
                .is_some_and(|n| HIDDEN.contains(&n) || icons::is_generated_folder(n))
            {
                continue;
            }
            let path = rel.join(&name);
            match item.file_type() {
                Ok(t) if t.is_dir() => queue.push_back(path),
                Ok(_) => {
                    out.push(path);
                    if out.len() >= MAX_INDEXED {
                        return out;
                    }
                }
                Err(_) => {}
            }
        }
    }
    out
}

pub fn list_dir(path: &Path) -> io::Result<Vec<Entry>> {
    let mut out = Vec::new();
    for item in fs::read_dir(path)? {
        let Ok(item) = item else { continue };
        let name = item.file_name();
        if name.to_str().is_some_and(|n| HIDDEN.contains(&n)) {
            continue;
        }
        let is_dir = match item.file_type() {
            Ok(t) if t.is_symlink() => item.path().is_dir(),
            Ok(t) => t.is_dir(),
            Err(_) => false,
        };
        out.push(Entry::new(name, is_dir));
    }
    out.sort_by(|a, b| {
        b.is_dir
            .cmp(&a.is_dir)
            .then_with(|| natural_cmp(&a.name.to_string_lossy(), &b.name.to_string_lossy()))
            .then_with(|| a.name.cmp(&b.name))
    });
    Ok(out)
}

/// Case-insensitive order where digit runs compare as numbers: `file2` < `file10`.
pub fn natural_cmp(a: &str, b: &str) -> Ordering {
    let (mut x, mut y) = (a.chars().peekable(), b.chars().peekable());
    loop {
        match (x.peek().copied(), y.peek().copied()) {
            (None, None) => return a.cmp(b),
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(cx), Some(cy)) if cx.is_ascii_digit() && cy.is_ascii_digit() => {
                let take = |it: &mut std::iter::Peekable<std::str::Chars<'_>>| {
                    let mut digits = String::new();
                    while let Some(&c) = it.peek().filter(|c| c.is_ascii_digit()) {
                        digits.push(c);
                        it.next();
                    }
                    digits
                };
                let (dx, dy) = (take(&mut x), take(&mut y));
                let (tx, ty) = (dx.trim_start_matches('0'), dy.trim_start_matches('0'));
                let order = tx.len().cmp(&ty.len()).then_with(|| tx.cmp(ty));
                if order != Ordering::Equal {
                    return order;
                }
            }
            (Some(cx), Some(cy)) => {
                let order = cx.to_lowercase().cmp(cy.to_lowercase());
                if order != Ordering::Equal {
                    return order;
                }
                x.next();
                y.next();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    fn explorer_and_index_keep_distinct_names_with_the_same_label() {
        use std::ffi::OsStr;
        use std::os::unix::ffi::OsStrExt;

        let root = std::env::temp_dir().join(format!("codix-bytes-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let raw = Path::new(OsStr::from_bytes(b"note-\xff"));
        let literal = Path::new("note-\u{fffd}");
        fs::write(root.join(raw), "raw").unwrap();
        fs::write(root.join(literal), "literal").unwrap();

        let mut rows = Vec::new();
        flatten(&list_dir(&root).unwrap(), Path::new(""), 0, &mut rows);
        assert_eq!(rows.len(), 2);
        let expected = BTreeSet::from([raw.to_owned(), literal.to_owned()]);
        let paths: BTreeSet<_> = rows.iter().map(|row| row.rel.clone()).collect();
        assert_eq!(paths, expected);
        assert_eq!(
            index_files(&root).into_iter().collect::<BTreeSet<_>>(),
            expected
        );

        let row = rows.iter().find(|row| row.rel == raw).unwrap();
        fs::rename(root.join(&row.rel), root.join("renamed")).unwrap();
        assert_eq!(fs::read_to_string(root.join("renamed")).unwrap(), "raw");
        assert_eq!(fs::read_to_string(root.join(literal)).unwrap(), "literal");
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn natural_order() {
        let mut names = vec!["file10", "File2", "file1", "a", "B", "file02b"];
        names.sort_by(|a, b| natural_cmp(a, b));
        assert_eq!(names, ["a", "B", "file1", "File2", "file02b", "file10"]);
    }

    #[test]
    fn lists_folders_first_and_hides_vcs_folders() {
        let dir = std::env::temp_dir().join(format!("codix-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("zeta")).unwrap();
        fs::create_dir_all(dir.join(".git")).unwrap();
        fs::write(dir.join("alpha.rs"), "").unwrap();
        fs::write(dir.join("Cargo.toml"), "").unwrap();
        let names: Vec<_> = list_dir(&dir)
            .unwrap()
            .into_iter()
            .map(|e| (e.name.into_string().unwrap(), e.is_dir))
            .collect();
        fs::remove_dir_all(&dir).unwrap();
        assert_eq!(
            names,
            [
                ("zeta".to_owned(), true),
                ("alpha.rs".to_owned(), false),
                ("Cargo.toml".to_owned(), false)
            ]
        );
    }
}
