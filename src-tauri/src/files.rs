//! A small in-memory index of file names in the usual folders.

use orchard_core::search::score;
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::thread::{park_timeout, Thread};
use std::time::Duration;

#[derive(Clone, Serialize)]
pub struct Hit {
    pub name: String,
    pub path: String,
    pub folder: bool,
}

static INDEX: Mutex<Vec<Hit>> = Mutex::new(vec![]);
const LIMIT: usize = 80_000;
const SKIP: [&str; 6] = ["node_modules", "target", "__pycache__", "venv", "dist", "build"];

fn walk(dir: &Path, depth: u8, out: &mut Vec<Hit>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for e in entries.flatten() {
        if out.len() >= LIMIT {
            return;
        }
        let name = e.file_name().to_string_lossy().into_owned();
        // file_type() doesn't follow links, which keeps us out of loops.
        let folder = e.file_type().is_ok_and(|t| t.is_dir());
        if name.starts_with(['.', '~', '$']) || name.eq_ignore_ascii_case("desktop.ini") {
            continue;
        }
        let path = e.path();
        if folder && depth > 0 && !SKIP.contains(&name.to_lowercase().as_str()) {
            walk(&path, depth - 1, out);
        }
        out.push(Hit { name, path: path.to_string_lossy().into_owned(), folder });
    }
}

static WALKER: OnceLock<Thread> = OnceLock::new();

/// Looks again now. Called as Spotlight opens, so a file saved a moment ago is
/// there to be found.
pub fn refresh() {
    if let Some(t) = WALKER.get() {
        t.unpark();
    }
}

pub fn start(roots: Vec<PathBuf>) {
    let walker = std::thread::spawn(move || loop {
        let mut found = vec![];
        for r in &roots {
            walk(r, 6, &mut found);
        }
        *INDEX.lock().unwrap() = found;
        std::thread::sleep(Duration::from_secs(3));
        park_timeout(Duration::from_secs(300));
    });
    let _ = WALKER.set(walker.thread().clone());
}

pub fn search(query: &str, max: usize) -> Vec<Hit> {
    let index = INDEX.lock().unwrap();
    // Fuzzy matches over thousands of files are mostly noise; want a real hit.
    let mut hits: Vec<(i32, &Hit)> = index.iter().filter_map(|h| Some((score(query, &h.name).filter(|s| *s > 500)?, h))).collect();
    hits.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.path.len().cmp(&b.1.path.len())));
    hits.into_iter().take(max).map(|h| h.1.clone()).collect()
}
