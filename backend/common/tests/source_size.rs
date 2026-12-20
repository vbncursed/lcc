//! Same file-length rule as the frontend: at most 300 non-blank, non-comment lines per source file.
#![allow(clippy::unwrap_used)] // why: a test; a panic is the failure report

use std::fs;
use std::path::{Path, PathBuf};

const LIMIT: usize = 300;

/// Collects `*.rs` below every `src` directory, skipping `target` and `tests`.
fn collect(dir: &Path, in_src: bool, out: &mut Vec<PathBuf>) {
    for path in fs::read_dir(dir).unwrap().flatten().map(|e| e.path()) {
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        if path.is_dir() {
            if name != "target" && name != "tests" {
                collect(&path, in_src || name == "src", out);
            }
        } else if in_src && path.extension().is_some_and(|e| e == "rs") && name != "build.rs" {
            out.push(path);
        }
    }
}

fn counted_lines(path: &Path) -> usize {
    let text = fs::read_to_string(path).unwrap();
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with("//"))
        .count()
}

#[test]
fn source_files_stay_within_the_line_limit() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut files = Vec::new();
    collect(&root, false, &mut files);
    let mut over: Vec<String> = files
        .iter()
        .map(|f| (f, counted_lines(f)))
        .filter(|(_, n)| *n > LIMIT)
        .map(|(f, n)| format!("{n} {}", f.strip_prefix(&root).unwrap_or(f).display()))
        .collect();
    over.sort();
    assert!(
        over.is_empty(),
        "files over {LIMIT} lines:\n{}",
        over.join("\n")
    );
}
