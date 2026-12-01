//! Smart Extraction (fitur NanaZip): ekstrak langsung ke folder
//! dasar bila arsip sudah punya satu akar (satu folder atau satu
//! file), dan buat folder nama arsip hanya bila isinya menyebar
//! ke banyak akar — tidak ada folder ganda.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use crate::entry::ArchiveEntry;

fn first_component(path: &str) -> &str {
    let normalized = path.trim_start_matches('/');
    match normalized.find(['/', '\\']) {
        Some(index) => &normalized[..index],
        None => normalized,
    }
}

/// Folder tujuan Smart Extraction untuk `entries` di bawah `base`.
pub fn smart_dest(base: &Path, archive_stem: &str, entries: &[ArchiveEntry]) -> PathBuf {
    let stem = archive_stem
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(archive_stem)
        .trim();
    let stem = if stem.is_empty() || stem == "." || stem == ".." {
        "arsip"
    } else {
        stem
    };
    if entries.is_empty() {
        return base.join(stem);
    }
    let roots: HashSet<&str> = entries.iter().map(|e| first_component(&e.path)).collect();
    if roots.len() == 1 {
        if let Some(root) = roots.iter().next() {
            if !root.is_empty() && *root != "." && *root != ".." {
                return base.to_path_buf();
            }
        }
    }
    base.join(stem)
}
