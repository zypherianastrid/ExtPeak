//! Model penjelajah arsip murni (tanpa egui): pohon folder,
//! breadcrumb, pencarian, sortir, dan seleksi.

use std::collections::HashSet;
use std::time::{SystemTime, UNIX_EPOCH};

use extpeak_core::ArchiveEntry;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortKey {
    Name,
    Size,
    Compressed,
    Modified,
    Crc,
}

/// Satu baris tampilan: file arsip atau folder (eksplisit/implisit).
#[derive(Debug, Clone)]
pub struct Row {
    /// Path folder tanpa garis miring akhir, atau path file arsip.
    pub path: String,
    pub name: String,
    pub is_dir: bool,
    pub size: Option<u64>,
    pub compressed_size: Option<u64>,
    pub modified: Option<SystemTime>,
    pub crc32: Option<u32>,
    pub encrypted: bool,
    pub unsafe_path: bool,
}

pub struct Explorer {
    entries: Vec<ArchiveEntry>,
    current_dir: String,
    search: String,
    sort_key: SortKey,
    sort_ascending: bool,
    selected: HashSet<String>,
    anchor: Option<String>,
    /// Semua folder (eksplisit + implisit), dihitung sekali.
    dirs: HashSet<String>,
    /// Tanggal termuda per folder, dihitung sekali (review I1:
    /// sebelumnya dipindai ulang per folder per frame).
    folder_modified: std::collections::HashMap<String, SystemTime>,
    /// Cache baris terlihat; dibuang saat folder/search/sort berubah.
    rows_cache: std::cell::RefCell<Option<Vec<Row>>>,
}

fn trim_dir(path: &str) -> &str {
    path.trim_end_matches('/')
}

fn parent_of(path: &str) -> &str {
    let p = trim_dir(path);
    match p.rfind('/') {
        Some(i) => &p[..i],
        None => "",
    }
}

fn base_name(path: &str) -> &str {
    let p = trim_dir(path);
    match p.rfind('/') {
        Some(i) => &p[i + 1..],
        None => p,
    }
}

impl Explorer {
    pub fn from_entries(entries: Vec<ArchiveEntry>) -> Self {
        let mut dirs = HashSet::new();
        let mut folder_modified: std::collections::HashMap<String, SystemTime> =
            std::collections::HashMap::new();
        for e in &entries {
            if e.unsafe_path {
                continue;
            }
            let mut p = parent_of(&e.path).to_string();
            while !p.is_empty() {
                dirs.insert(p.clone());
                if let Some(m) = e.modified {
                    let slot = folder_modified.entry(p.clone()).or_insert(m);
                    if m > *slot {
                        *slot = m;
                    }
                }
                p = parent_of(&p).to_string();
            }
            if e.is_dir {
                let dir = trim_dir(&e.path).to_string();
                if let Some(m) = e.modified {
                    let slot = folder_modified.entry(dir.clone()).or_insert(m);
                    if m > *slot {
                        *slot = m;
                    }
                }
                dirs.insert(dir);
            }
        }
        Explorer {
            entries,
            current_dir: String::new(),
            search: String::new(),
            sort_key: SortKey::Name,
            sort_ascending: true,
            selected: HashSet::new(),
            anchor: None,
            dirs,
            folder_modified,
            rows_cache: std::cell::RefCell::new(None),
        }
    }

    fn invalidate_rows(&self) {
        *self.rows_cache.borrow_mut() = None;
    }

    pub fn entries(&self) -> &[ArchiveEntry] {
        &self.entries
    }

    #[cfg(test)]
    pub fn current_dir(&self) -> &str {
        &self.current_dir
    }

    pub fn sort_key(&self) -> SortKey {
        self.sort_key
    }

    pub fn sort_ascending(&self) -> bool {
        self.sort_ascending
    }

    /// (label, path) per segmen folder aktif.
    pub fn breadcrumbs(&self) -> Vec<(String, String)> {
        if self.current_dir.is_empty() {
            return Vec::new();
        }
        let mut out = Vec::new();
        let mut acc = String::new();
        for seg in self.current_dir.split('/') {
            if !acc.is_empty() {
                acc.push('/');
            }
            acc.push_str(seg);
            out.push((seg.to_string(), acc.clone()));
        }
        out
    }

    pub fn enter_dir(&mut self, path: &str) {
        self.current_dir = trim_dir(path).to_string();
        self.search.clear();
        self.anchor = None;
        self.invalidate_rows();
    }

    /// depth 0 = root arsip, 1 = segmen pertama, dan seterusnya.
    pub fn go_to(&mut self, depth: usize) {
        if depth == 0 {
            self.current_dir.clear();
        } else {
            let parts: Vec<&str> = self.current_dir.split('/').collect();
            self.current_dir = parts[..depth.min(parts.len())].join("/");
        }
        self.search.clear();
        self.anchor = None;
        self.invalidate_rows();
    }

    pub fn set_search(&mut self, search: String) {
        self.search = search;
        self.anchor = None;
        self.invalidate_rows();
    }

    pub fn toggle_sort(&mut self, key: SortKey) {
        if self.sort_key == key {
            self.sort_ascending = !self.sort_ascending;
        } else {
            self.sort_key = key;
            self.sort_ascending = true;
        }
        self.invalidate_rows();
    }

    fn dir_modified(&self, dir: &str) -> Option<SystemTime> {
        self.folder_modified.get(dir).copied()
    }

    fn dir_row(&self, dir: &str) -> Row {
        Row {
            path: dir.to_string(),
            name: base_name(dir).to_string(),
            is_dir: true,
            size: None,
            compressed_size: None,
            modified: self.dir_modified(dir),
            crc32: None,
            encrypted: false,
            unsafe_path: false,
        }
    }

    fn file_row(entry: &ArchiveEntry) -> Row {
        Row {
            path: entry.path.clone(),
            name: if entry.unsafe_path {
                entry.path.clone()
            } else {
                base_name(&entry.path).to_string()
            },
            is_dir: false,
            size: Some(entry.size),
            compressed_size: entry.compressed_size,
            modified: entry.modified,
            crc32: entry.crc32,
            encrypted: entry.encrypted,
            unsafe_path: entry.unsafe_path,
        }
    }

    fn all_dirs(&self) -> &HashSet<String> {
        &self.dirs
    }

    pub fn visible_rows(&self) -> Vec<Row> {
        if let Some(rows) = self.rows_cache.borrow().as_ref() {
            return rows.clone();
        }
        let rows = self.compute_rows();
        *self.rows_cache.borrow_mut() = Some(rows.clone());
        rows
    }

    fn compute_rows(&self) -> Vec<Row> {
        let query = self.search.trim().to_lowercase();
        let mut rows: Vec<Row> = Vec::new();
        if query.is_empty() {
            for dir in self.all_dirs() {
                if parent_of(dir) == self.current_dir {
                    rows.push(self.dir_row(dir));
                }
            }
            for e in &self.entries {
                if e.is_dir {
                    continue;
                }
                if e.unsafe_path {
                    if self.current_dir.is_empty() {
                        rows.push(Self::file_row(e));
                    }
                } else if parent_of(&e.path) == self.current_dir {
                    rows.push(Self::file_row(e));
                }
            }
        } else {
            let prefix = if self.current_dir.is_empty() {
                String::new()
            } else {
                format!("{}/", self.current_dir)
            };
            for dir in self.all_dirs() {
                if (prefix.is_empty() || dir.starts_with(&prefix))
                    && dir.to_lowercase().contains(&query)
                {
                    rows.push(self.dir_row(dir));
                }
            }
            for e in &self.entries {
                if e.is_dir {
                    continue;
                }
                let in_scope = prefix.is_empty() || e.path.starts_with(&prefix);
                if in_scope && e.path.to_lowercase().contains(&query) {
                    rows.push(Self::file_row(e));
                }
            }
        }
        self.sort_rows(&mut rows);
        rows
    }

    fn sort_rows(&self, rows: &mut [Row]) {
        rows.sort_by(|a, b| {
            let dir_order = b.is_dir.cmp(&a.is_dir);
            if dir_order != std::cmp::Ordering::Equal {
                return dir_order;
            }
            let ord = match self.sort_key {
                SortKey::Name => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
                SortKey::Size => a.size.unwrap_or(0).cmp(&b.size.unwrap_or(0)),
                SortKey::Compressed => a
                    .compressed_size
                    .unwrap_or(0)
                    .cmp(&b.compressed_size.unwrap_or(0)),
                SortKey::Modified => a.modified.cmp(&b.modified),
                SortKey::Crc => a.crc32.unwrap_or(0).cmp(&b.crc32.unwrap_or(0)),
            };
            let ord = ord.then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
            if self.sort_ascending {
                ord
            } else {
                ord.reverse()
            }
        });
    }

    pub fn select_click(&mut self, index: usize, ctrl: bool, shift: bool) {
        let rows = self.visible_rows();
        let Some(row) = rows.get(index) else {
            return;
        };
        let path = row.path.clone();
        if shift {
            if let Some(anchor) = self.anchor.clone() {
                if let Some(anchor_idx) = rows.iter().position(|r| r.path == anchor) {
                    let (lo, hi) = if anchor_idx <= index {
                        (anchor_idx, index)
                    } else {
                        (index, anchor_idx)
                    };
                    if !ctrl {
                        self.selected.clear();
                    }
                    for r in &rows[lo..=hi] {
                        self.selected.insert(r.path.clone());
                    }
                    return;
                }
            }
        }
        if ctrl {
            if !self.selected.insert(path.clone()) {
                self.selected.remove(&path);
            }
        } else {
            self.selected.clear();
            self.selected.insert(path.clone());
        }
        self.anchor = Some(path);
    }

    pub fn select_all_visible(&mut self) {
        self.selected = self.visible_rows().into_iter().map(|r| r.path).collect();
    }

    pub fn clear_selection(&mut self) {
        self.selected.clear();
        self.anchor = None;
    }

    pub fn is_selected(&self, path: &str) -> bool {
        self.selected.contains(path)
    }

    pub fn selected_paths(&self) -> &HashSet<String> {
        &self.selected
    }

    /// Path file arsip hasil ekspansi seleksi (folder mencakup isinya).
    pub fn selected_archive_paths(&self) -> HashSet<String> {
        let dirs = self.all_dirs();
        let mut out = HashSet::new();
        for sel in &self.selected {
            if dirs.contains(sel) {
                let prefix = format!("{sel}/");
                for e in &self.entries {
                    if !e.is_dir && e.path.starts_with(&prefix) {
                        out.insert(e.path.clone());
                    }
                }
            } else {
                out.insert(sel.clone());
            }
        }
        out
    }

    pub fn total_size(&self) -> u64 {
        self.entries
            .iter()
            .filter(|e| !e.is_dir)
            .fold(0u64, |acc, e| acc.saturating_add(e.size))
    }

    pub fn has_encrypted(&self) -> bool {
        self.entries.iter().any(|e| e.encrypted && !e.is_dir)
    }
}

#[cfg(test)]
pub fn format_bytes(bytes: u64) -> String {
    format_bytes_lang(bytes, crate::settings::LanguageSetting::Indonesian)
}

pub fn format_bytes_lang(bytes: u64, language: crate::settings::LanguageSetting) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    let text = format!("{value:.1} {}", UNITS[unit]);
    match language {
        crate::settings::LanguageSetting::Indonesian => text.replace('.', ","),
        crate::settings::LanguageSetting::English => text,
    }
}

pub fn format_crc(crc: Option<u32>) -> String {
    match crc {
        Some(v) => format!("{v:08X}"),
        None => "—".into(),
    }
}

fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let year = if month <= 2 { y + 1 } else { y };
    (year, month, day)
}

#[cfg(test)]
pub fn format_modified(time: Option<SystemTime>) -> String {
    format_modified_lang(time, crate::settings::LanguageSetting::Indonesian)
}

pub fn format_modified_lang(
    time: Option<SystemTime>,
    language: crate::settings::LanguageSetting,
) -> String {
    const MONTHS_ID: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "Mei", "Jun", "Jul", "Agu", "Sep", "Okt", "Nov", "Des",
    ];
    const MONTHS_EN: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let months = match language {
        crate::settings::LanguageSetting::Indonesian => MONTHS_ID,
        crate::settings::LanguageSetting::English => MONTHS_EN,
    };
    let Some(time) = time else {
        return "—".into();
    };
    let secs = match time.duration_since(UNIX_EPOCH) {
        Ok(d) => d.as_secs() as i64,
        Err(e) => -(e.duration().as_secs() as i64),
    };
    let days = secs.div_euclid(86_400);
    let tod = secs.rem_euclid(86_400);
    let (year, month, day) = civil_from_days(days);
    format!(
        "{day} {} {year} {:02}:{:02}",
        months[(month - 1) as usize],
        tod / 3_600,
        (tod % 3_600) / 60
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, UNIX_EPOCH};

    fn entry(path: &str, size: u64) -> ArchiveEntry {
        ArchiveEntry {
            path: path.into(),
            is_dir: path.ends_with('/'),
            size,
            compressed_size: Some(size / 2),
            modified: Some(UNIX_EPOCH + Duration::from_secs(1_000_000)),
            crc32: Some(0x9F3A_C21B),
            encrypted: false,
            method: "Deflate".into(),
            unsafe_path: false,
        }
    }

    fn sample() -> Explorer {
        Explorer::from_entries(vec![
            entry("src/main.rs", 24_000),
            entry("src/komponen/tombol.rs", 3_000),
            entry("src/komponen/panel.rs", 5_000),
            entry("README.md", 4_800),
            entry("laporan.pdf", 2_600_000),
        ])
    }

    #[test]
    fn implicit_folders_appear_at_root() {
        let ex = sample();
        let names: Vec<String> = ex.visible_rows().into_iter().map(|r| r.name).collect();
        assert_eq!(names, ["src", "laporan.pdf", "README.md"].map(String::from));
        assert!(ex.visible_rows()[0].is_dir);
    }

    #[test]
    fn breadcrumb_and_enter_dir() {
        let mut ex = sample();
        ex.enter_dir("src");
        ex.enter_dir("src/komponen");
        let crumbs: Vec<String> = ex.breadcrumbs().into_iter().map(|c| c.0).collect();
        assert_eq!(crumbs, ["src", "komponen"].map(String::from));
        ex.go_to(1);
        assert_eq!(ex.current_dir(), "src");
        let names: Vec<String> = ex.visible_rows().into_iter().map(|r| r.name).collect();
        assert_eq!(names, ["komponen", "main.rs"].map(String::from));
    }

    #[test]
    fn search_is_recursive_within_current_dir() {
        let mut ex = sample();
        ex.enter_dir("src");
        ex.set_search("panel".into());
        let rows = ex.visible_rows();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].path, "src/komponen/panel.rs");
    }

    #[test]
    fn sort_by_size_ascending_then_descending() {
        let mut ex = sample();
        ex.toggle_sort(SortKey::Size);
        let names: Vec<String> = ex.visible_rows().into_iter().map(|r| r.name).collect();
        assert_eq!(names, ["src", "README.md", "laporan.pdf"].map(String::from));
        ex.toggle_sort(SortKey::Size);
        let names: Vec<String> = ex.visible_rows().into_iter().map(|r| r.name).collect();
        assert_eq!(names, ["src", "laporan.pdf", "README.md"].map(String::from));
    }

    #[test]
    fn multi_select_ctrl_shift_and_folder_expansion() {
        let mut ex = sample();
        ex.select_click(1, false, false);
        ex.select_click(2, true, false);
        assert_eq!(ex.selected_archive_paths().len(), 2);
        ex.select_click(0, false, false);
        ex.select_click(2, false, true);
        assert_eq!(ex.selected_paths().len(), 3);
        ex.select_click(0, false, false);
        let expanded = ex.selected_archive_paths();
        assert!(expanded.contains("src/main.rs"));
        assert!(expanded.contains("src/komponen/panel.rs"));
        assert_eq!(expanded.len(), 3);
    }

    #[test]
    fn unsafe_entries_stay_visible_at_root() {
        let mut bad = entry("../evil.txt", 10);
        bad.unsafe_path = true;
        let ex = Explorer::from_entries(vec![bad, entry("aman.txt", 5)]);
        let rows = ex.visible_rows();
        assert!(rows
            .iter()
            .any(|r| r.path == "../evil.txt" && r.unsafe_path));
    }

    #[test]
    fn visible_rows_fast_at_100k_entries() {
        // Review I1: baris root tidak boleh dihitung ulang O(folder×entri)
        // tiap frame. 20 panggilan pada 100k entri harus jauh di bawah
        // 2 detik total (sebelum cache: ±11 detik).
        let mut entries = Vec::with_capacity(100_000);
        for f in 0..1_000 {
            for i in 0..100 {
                entries.push(entry(&format!("folder{f:04}/file{i:03}.bin"), 100));
            }
        }
        let ex = Explorer::from_entries(entries);
        let started = std::time::Instant::now();
        let mut total = 0usize;
        for _ in 0..20 {
            total += ex.visible_rows().len();
        }
        assert_eq!(total, 20 * 1_000);
        assert!(
            started.elapsed() < Duration::from_secs(2),
            "visible_rows 20x terlalu lambat: {:?}",
            started.elapsed()
        );
    }

    #[test]
    fn display_formatters() {
        assert_eq!(format_bytes(512), "512 B");
        assert_eq!(format_bytes(24_100), "23,5 KB");
        assert_eq!(format_crc(Some(0x9F3A_C21B)), "9F3AC21B");
        assert_eq!(format_crc(None), "—");
        assert_eq!(format_modified(Some(UNIX_EPOCH)), "1 Jan 1970 00:00");
        assert_eq!(format_modified(None), "—");
    }
}
