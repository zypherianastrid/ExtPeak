//! Pengaturan dan riwayat persisten ExtPeak (Fase 5).
//!
//! Pengaturan disimpan sebagai JSON di folder konfigurasi pengguna.
//! Penulisan atomik (file sementara + rename) agar kegagalan di tengah
//! tidak merusak file lama. File rusak menghasilkan error jelas;
//! pemanggil memakai bawaan aman, aplikasi tidak crash.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ThemeSetting {
    #[default]
    System,
    Light,
    Dark,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum LanguageSetting {
    #[default]
    Indonesian,
    English,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum DefaultExtract {
    #[default]
    ArchiveFolder,
    SameFolder,
    Custom,
}

fn default_version() -> u32 {
    1
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    #[serde(default = "default_version")]
    pub version: u32,
    pub theme: ThemeSetting,
    pub language: LanguageSetting,
    pub default_extract: DefaultExtract,
    pub custom_extract_dir: String,
    pub context_menu: bool,
    pub file_associations: bool,
    pub smart_extraction: bool,
    pub open_folder_after_extract: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            version: default_version(),
            theme: ThemeSetting::System,
            language: LanguageSetting::Indonesian,
            default_extract: DefaultExtract::ArchiveFolder,
            custom_extract_dir: String::new(),
            context_menu: true,
            file_associations: true,
            smart_extraction: true,
            open_folder_after_extract: false,
        }
    }
}

const ARCHIVE_SUFFIXES: [&str; 17] = [
    ".tar.gz", ".tar.xz", ".tar.bz2", ".tar.zst", ".tgz", ".txz", ".tbz2", ".tar", ".zip", ".7z",
    ".rar", ".gz", ".xz", ".bz2", ".zst", ".001", ".z01",
];

fn is_windows_reserved_name(name: &str) -> bool {
    let upper = name.to_ascii_uppercase();
    matches!(upper.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || ((upper.starts_with("COM") || upper.starts_with("LPT"))
            && upper.len() == 4
            && upper.as_bytes()[3].is_ascii_digit()
            && upper.as_bytes()[3] != b'0')
}

/// Stem folder tujuan yang aman dari nama arsip.
///
/// Stem tidak pernah boleh menjadi `.`/`..` (folder arsip atau
/// induknya), kosong, nama terlarang Windows, atau mengandung
/// pemisah path; nama seperti `..zip` memakai fallback.
pub fn safe_archive_stem(file_name: &str, fallback: &str) -> String {
    let mut stem = file_name.trim().to_string();
    loop {
        let lower = stem.to_lowercase();
        let mut stripped = false;
        for suffix in ARCHIVE_SUFFIXES {
            if lower == suffix {
                return fallback.to_string();
            }
            if lower.ends_with(suffix) && stem.len() > suffix.len() {
                stem.truncate(stem.len() - suffix.len());
                stripped = true;
                break;
            }
        }
        if !stripped {
            break;
        }
    }
    stem = stem
        .chars()
        .map(|c| {
            if matches!(c, '/' | '\\' | ':') {
                '_'
            } else {
                c
            }
        })
        .collect();
    while stem.ends_with(['.', ' ']) {
        stem.pop();
    }
    if stem.is_empty() || stem.chars().all(|c| c == '.') {
        return fallback.to_string();
    }
    if is_windows_reserved_name(&stem) {
        stem.push('_');
    }
    stem
}

impl Settings {
    pub fn validate(&self) -> Result<(), String> {
        if self.default_extract == DefaultExtract::Custom
            && self.custom_extract_dir.trim().is_empty()
        {
            return Err("folder ekstrak khusus belum dipilih".into());
        }
        Ok(())
    }

    pub fn default_destination(&self, archive_parent: &Path, archive_stem: &str) -> PathBuf {
        let archive_parent = if archive_parent.as_os_str().is_empty() {
            Path::new(".")
        } else {
            archive_parent
        };
        let safe_stem = safe_archive_stem(archive_stem, "arsip");
        match self.default_extract {
            DefaultExtract::ArchiveFolder => archive_parent.join(safe_stem),
            DefaultExtract::SameFolder => archive_parent.to_path_buf(),
            DefaultExtract::Custom => {
                let custom = self.custom_extract_dir.trim();
                if custom.is_empty() {
                    archive_parent.join(safe_stem)
                } else {
                    PathBuf::from(custom)
                }
            }
        }
    }
}

pub const HISTORY_LIMIT: usize = 20;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct History {
    pub entries: Vec<PathBuf>,
}

fn normalize_history_path(path: &Path) -> PathBuf {
    if let Ok(canonical) = fs::canonicalize(path) {
        #[cfg(windows)]
        if let Some(text) = canonical.to_str() {
            if let Some(stripped) = text.strip_prefix(r"\\?\") {
                if !stripped.starts_with("UNC\\") {
                    return PathBuf::from(stripped);
                }
            }
        }
        return canonical;
    }
    if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()
            .map(|dir| dir.join(path))
            .unwrap_or_else(|_| path.to_path_buf())
    }
}

impl History {
    pub fn push(&mut self, path: PathBuf) {
        let path = normalize_history_path(&path);
        self.entries.retain(|p| normalize_history_path(p) != path);
        self.entries.insert(0, path);
        self.entries.truncate(HISTORY_LIMIT);
    }

    fn normalize_entries(&mut self) {
        let mut normalized: Vec<PathBuf> = Vec::new();
        for path in self.entries.drain(..) {
            let path = normalize_history_path(&path);
            if !normalized.contains(&path) {
                normalized.push(path);
            }
            if normalized.len() == HISTORY_LIMIT {
                break;
            }
        }
        self.entries = normalized;
    }

    pub fn clear(&mut self) {
        self.entries.clear();
    }
}

pub fn config_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("EXTPEAK_CONFIG_DIR") {
        if !dir.is_empty() {
            return PathBuf::from(dir);
        }
    }
    #[cfg(windows)]
    {
        if let Some(appdata) = std::env::var_os("APPDATA") {
            if !appdata.is_empty() {
                return PathBuf::from(appdata).join("ExtPeak");
            }
        }
    }
    if let Some(xdg) = std::env::var_os("XDG_CONFIG_HOME") {
        if !xdg.is_empty() {
            return PathBuf::from(xdg).join("extpeak");
        }
    }
    if let Some(home) = std::env::var_os("HOME") {
        if !home.is_empty() {
            return PathBuf::from(home).join(".config").join("extpeak");
        }
    }
    PathBuf::from(".extpeak")
}

pub fn settings_path() -> PathBuf {
    config_dir().join("settings.json")
}

pub fn history_path() -> PathBuf {
    config_dir().join("history.json")
}

const MAX_JSON_BYTES: u64 = 1024 * 1024;

fn read_json<T: for<'de> Deserialize<'de> + Default>(path: &Path) -> io::Result<T> {
    if let Ok(meta) = fs::metadata(path) {
        if meta.len() > MAX_JSON_BYTES {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "file konfigurasi terlalu besar",
            ));
        }
    }
    match fs::read_to_string(path) {
        Ok(text) => {
            serde_json::from_str(&text).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(T::default()),
        Err(e) => Err(e),
    }
}

fn write_json_atomic<T: Serialize>(path: &Path, value: &T) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }
    let text = serde_json::to_string_pretty(value)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    let tmp = path.with_extension(format!("tmp-{}", std::process::id()));
    fs::write(&tmp, text)?;
    match fs::rename(&tmp, path) {
        Ok(()) => Ok(()),
        Err(e) => {
            let _ = fs::remove_file(&tmp);
            Err(e)
        }
    }
}

pub fn load_settings_from(path: &Path) -> io::Result<Settings> {
    let settings: Settings = read_json(path)?;
    if settings.version != default_version() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("versi settings {} tidak didukung", settings.version),
        ));
    }
    settings
        .validate()
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    Ok(settings)
}

pub fn save_settings_to(path: &Path, settings: &Settings) -> io::Result<()> {
    settings
        .validate()
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e))?;
    write_json_atomic(path, settings)
}

pub fn load_history_from(path: &Path) -> io::Result<History> {
    let mut history: History = read_json(path)?;
    history.normalize_entries();
    Ok(history)
}

pub fn save_history_to(path: &Path, history: &History) -> io::Result<()> {
    write_json_atomic(path, history)
}

pub fn load_settings() -> (Settings, Option<String>) {
    match load_settings_from(&settings_path()) {
        Ok(settings) => (settings, None),
        Err(e) => (Settings::default(), Some(e.to_string())),
    }
}

pub fn save_settings(settings: &Settings) -> io::Result<()> {
    save_settings_to(&settings_path(), settings)
}

pub fn load_history() -> (History, Option<String>) {
    match load_history_from(&history_path()) {
        Ok(history) => (history, None),
        Err(e) => (History::default(), Some(e.to_string())),
    }
}

pub fn save_history(history: &History) -> io::Result<()> {
    save_history_to(&history_path(), history)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn temp_path(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("extpeak-settings-{}-{name}", std::process::id()))
    }

    #[test]
    fn settings_roundtrip_and_missing_default() {
        let path = temp_path("roundtrip.json");
        let _ = std::fs::remove_file(&path);
        assert_eq!(
            load_settings_from(&path).expect("missing default"),
            Settings::default()
        );
        let settings = Settings {
            theme: ThemeSetting::Dark,
            language: LanguageSetting::English,
            default_extract: DefaultExtract::Custom,
            custom_extract_dir: "C:\\Hasil".into(),
            context_menu: true,
            file_associations: false,
            ..Settings::default()
        };
        save_settings_to(&path, &settings).expect("save");
        assert_eq!(load_settings_from(&path).expect("load"), settings);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn corrupt_settings_is_error_not_panic() {
        let path = temp_path("corrupt.json");
        std::fs::write(&path, "{rusak").expect("write");
        assert!(load_settings_from(&path).is_err());
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn safe_archive_stem_blocks_dot_and_reserved_names() {
        assert_eq!(safe_archive_stem("proyek.tar.gz", "arsip"), "proyek");
        assert_eq!(safe_archive_stem("backup.7z.001", "arsip"), "backup");
        assert_eq!(safe_archive_stem("..zip", "arsip"), "arsip");
        assert_eq!(safe_archive_stem("...zip", "arsip"), "arsip");
        assert_eq!(safe_archive_stem(".zip", "arsip"), "arsip");
        assert_eq!(safe_archive_stem("CON.zip", "arsip"), "CON_");
        let settings = Settings::default();
        assert_eq!(
            settings.default_destination(Path::new("/data"), ".."),
            PathBuf::from("/data/arsip")
        );
    }

    #[test]
    fn load_rejects_unsupported_version_and_oversized_json() {
        let dir =
            std::env::temp_dir().join(format!("extpeak-settings-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("dir");
        let path = dir.join("settings.json");
        fs::write(&path, "{\"version\": 99}").expect("write");
        assert!(load_settings_from(&path).is_err());
        fs::write(&path, "x".repeat((MAX_JSON_BYTES + 1) as usize)).expect("write big");
        assert!(load_settings_from(&path).is_err());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn same_folder_destination_never_empty() {
        let mut settings = Settings {
            default_extract: DefaultExtract::SameFolder,
            ..Default::default()
        };
        assert_eq!(
            settings.default_destination(Path::new(""), "proyek"),
            PathBuf::from(".")
        );
        settings.default_extract = DefaultExtract::ArchiveFolder;
        assert_eq!(
            settings.default_destination(Path::new(""), "proyek"),
            PathBuf::from("./proyek")
        );
    }

    #[test]
    fn custom_extract_requires_folder_and_destination_modes() {
        let mut settings = Settings {
            default_extract: DefaultExtract::Custom,
            ..Settings::default()
        };
        assert!(settings.validate().is_err());
        settings.custom_extract_dir = "/tmp/hasil".into();
        assert!(settings.validate().is_ok());
        assert_eq!(
            settings.default_destination(Path::new("/data"), "proyek"),
            PathBuf::from("/tmp/hasil")
        );
        settings.default_extract = DefaultExtract::SameFolder;
        assert_eq!(
            settings.default_destination(Path::new("/data"), "proyek"),
            PathBuf::from("/data")
        );
        settings.default_extract = DefaultExtract::ArchiveFolder;
        assert_eq!(
            settings.default_destination(Path::new("/data"), "proyek"),
            PathBuf::from("/data/proyek")
        );
    }

    #[test]
    fn history_dedupes_same_file_by_canonical_path() {
        let dir =
            std::env::temp_dir().join(format!("extpeak-history-canonical-{}", std::process::id()));
        let sub = dir.join("sub");
        std::fs::create_dir_all(&sub).expect("create temp dirs");
        let file = dir.join("a.zip");
        std::fs::write(&file, b"zip").expect("write temp archive");
        let mut history = History::default();
        history.push(file.clone());
        history.push(dir.join("./a.zip"));
        history.push(sub.join("../a.zip"));
        assert_eq!(history.entries.len(), 1);
        assert_eq!(
            history.entries[0],
            std::fs::canonicalize(&file).expect("canonical")
        );

        let path = temp_path("history-duplicates.json");
        let duplicate = History {
            entries: vec![file.clone(), dir.join("./a.zip")],
        };
        save_history_to(&path, &duplicate).expect("save duplicate history");
        let loaded = load_history_from(&path).expect("load duplicate history");
        assert_eq!(loaded.entries.len(), 1);
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn history_dedupes_caps_and_roundtrips() {
        let mut history = History::default();
        for i in 0..25 {
            history.push(PathBuf::from(format!("/data/a{i}.zip")));
        }
        history.push(PathBuf::from("/data/a24.zip"));
        assert_eq!(history.entries.len(), 20);
        assert_eq!(history.entries[0], PathBuf::from("/data/a24.zip"));
        assert_eq!(
            history
                .entries
                .iter()
                .filter(|p| *p == &PathBuf::from("/data/a24.zip"))
                .count(),
            1
        );
        let path = temp_path("history.json");
        save_history_to(&path, &history).expect("save history");
        assert_eq!(load_history_from(&path).expect("load history"), history);
        let _ = std::fs::remove_file(&path);
    }
}
