//! Keamanan ekstraksi: anti Zip Slip, nama terlarang Windows,
//! Alternate Data Stream, zip bomb, symlink/junction, long path,
//! dan Mark-of-the-Web. Semua keputusan keamanan terpusat di sini
//! agar setiap backend format memakai aturan yang sama.

use std::fs;
use std::path::{Component, Path, PathBuf};

use crate::entry::ArchiveEntry;
use crate::error::{ArchiveError, Result};

/// Path relatif yang sudah lolos validasi dan aman digabung ke
/// folder tujuan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SafePath {
    pub relative: PathBuf,
    /// True bila ada komponen yang disanitasi (nama terlarang/ADS/dll).
    pub renamed: bool,
}

const RESERVED: [&str; 26] = [
    "CON", "PRN", "AUX", "NUL", "CONIN$", "CONOUT$", "COM0", "COM1", "COM2", "COM3", "COM4",
    "COM5", "COM6", "COM7", "COM8", "COM9", "LPT0", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6",
    "LPT7", "LPT8", "LPT9",
];

/// Sanitasi satu komponen nama file untuk Windows.
/// Mengembalikan (nama aman, berubah?).
pub fn sanitize_windows_component(component: &str) -> (String, bool) {
    let mut changed = false;
    // Alternate Data Stream: "file.txt:stream" -> "file.txt".
    let mut name = match component.split_once(':') {
        Some((before, _)) => {
            changed = true;
            before.to_string()
        }
        None => component.to_string(),
    };
    // Karakter kontrol dan karakter terlarang Windows.
    if name
        .chars()
        .any(|c| (c as u32) < 0x20 || "<>\"|?*".contains(c))
    {
        name = name
            .chars()
            .map(|c| {
                if (c as u32) < 0x20 || "<>\"|?*".contains(c) {
                    '_'
                } else {
                    c
                }
            })
            .collect();
        changed = true;
    }
    // Titik/spasi di akhir tidak valid di Windows.
    let trimmed = name.trim_end_matches(['.', ' ']);
    if trimmed.len() != name.len() {
        name = trimmed.to_string();
        changed = true;
    }
    // Nama perangkat terlarang (termasuk dengan ekstensi: CON.txt).
    let stem = name.split('.').next().unwrap_or("");
    if RESERVED.iter().any(|r| r.eq_ignore_ascii_case(stem)) {
        name = match name.split_once('.') {
            Some((s, ext)) => format!("{s}_.{ext}"),
            None => format!("{name}_"),
        };
        changed = true;
    }
    (name, changed)
}

/// Validasi path entri arsip. Menolak path absolut, drive letter,
/// UNC, dan komponen `..`. Komponen lain disanitasi untuk Windows.
pub fn validate_entry_path(raw: &str) -> Result<SafePath> {
    let reject = |why: &str| ArchiveError::UnsafePath(format!("{raw:?}: {why}"));
    if raw.is_empty() {
        return Err(reject("path kosong"));
    }
    if raw.starts_with('/') || raw.starts_with('\\') {
        return Err(reject("path absolut"));
    }
    let bytes = raw.as_bytes();
    if bytes.len() >= 2 && bytes[1] == b':' && bytes[0].is_ascii_alphabetic() {
        return Err(reject("drive letter"));
    }
    let mut relative = PathBuf::new();
    let mut renamed = false;
    for part in raw.split(['/', '\\']) {
        if part.is_empty() || part == "." {
            continue;
        }
        if part == ".." {
            return Err(reject("komponen .."));
        }
        if part.len() > 255 {
            return Err(reject("komponen nama melebihi 255 byte"));
        }
        let (safe, changed) = sanitize_windows_component(part);
        if safe.is_empty() {
            return Err(reject("komponen nama kosong sesudah sanitasi"));
        }
        renamed |= changed;
        relative.push(safe);
    }
    if relative.as_os_str().is_empty() {
        return Err(reject("tidak ada komponen path"));
    }
    Ok(SafePath { relative, renamed })
}

/// Batas anti zip bomb.
#[derive(Debug, Clone)]
pub struct BombLimits {
    /// Total byte hasil dekompresi maksimum.
    pub max_total_bytes: u64,
    /// Rasio dekompresi maksimum (total keluar / ukuran arsip).
    pub max_ratio: u64,
    /// Jumlah entri maksimum.
    pub max_entries: usize,
}

impl Default for BombLimits {
    fn default() -> Self {
        BombLimits {
            max_total_bytes: 64 * 1024 * 1024 * 1024,
            max_ratio: 1000,
            max_entries: 1_000_000,
        }
    }
}

/// Periksa metadata entri terhadap batas zip bomb sebelum menulis
/// apa pun. Mengembalikan ZipBomb bila melewati batas; pemanggil
/// meminta konfirmasi user lalu mengulang dengan allow_suspicious.
pub fn check_bomb(entries: &[ArchiveEntry], archive_size: u64, limits: &BombLimits) -> Result<()> {
    if entries.len() > limits.max_entries {
        return Err(ArchiveError::ZipBomb(format!(
            "jumlah entri {} melewati batas {}",
            entries.len(),
            limits.max_entries
        )));
    }
    let total: u128 = entries.iter().map(|e| u128::from(e.size)).sum();
    if total > u128::from(limits.max_total_bytes) {
        return Err(ArchiveError::ZipBomb(format!(
            "total ukuran hasil {total} byte melewati batas {} byte",
            limits.max_total_bytes
        )));
    }
    if archive_size > 0 {
        let ratio = total / u128::from(archive_size);
        if ratio > u128::from(limits.max_ratio) {
            return Err(ArchiveError::ZipBomb(format!(
                "rasio dekompresi {ratio}x melewati batas {}x",
                limits.max_ratio
            )));
        }
    }
    Ok(())
}

/// Buat folder induk untuk `dest_root/relative` tanpa mengikuti
/// symlink/junction yang keluar dari `dest_root`. `dest_root`
/// harus sudah kanonis (hasil canonicalize).
pub fn ensure_parent_within(dest_root: &Path, relative: &Path) -> Result<PathBuf> {
    let mut current = dest_root.to_path_buf();
    let components: Vec<_> = relative.components().collect();
    for (i, comp) in components.iter().enumerate() {
        let Component::Normal(part) = comp else {
            return Err(ArchiveError::UnsafePath(format!(
                "komponen path tidak normal: {relative:?}"
            )));
        };
        current.push(part);
        let is_last = i + 1 == components.len();
        if is_last {
            break;
        }
        match fs::symlink_metadata(&current) {
            Ok(meta) => {
                if meta.file_type().is_symlink() {
                    let target = fs::canonicalize(&current).map_err(ArchiveError::Io)?;
                    if !target.starts_with(dest_root) {
                        return Err(ArchiveError::UnsafePath(format!(
                            "symlink/junction keluar folder tujuan: {}",
                            current.display()
                        )));
                    }
                } else if !meta.is_dir() {
                    return Err(ArchiveError::UnsafePath(format!(
                        "komponen path bukan folder: {}",
                        current.display()
                    )));
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                fs::create_dir(&current)?;
            }
            Err(e) => return Err(ArchiveError::Io(e)),
        }
    }
    Ok(current)
}

/// Path ADS Mark-of-the-Web untuk sebuah file (Windows).
pub fn motw_ads_path(path: &Path) -> String {
    format!("{}:Zone.Identifier", path.display())
}

/// Baca Mark-of-the-Web dari file arsip (Windows saja; platform
/// lain selalu None).
#[cfg(windows)]
pub fn read_motw(archive: &Path) -> Option<Vec<u8>> {
    fs::read(motw_ads_path(archive)).ok()
}

#[cfg(not(windows))]
pub fn read_motw(_archive: &Path) -> Option<Vec<u8>> {
    None
}

/// Teruskan Mark-of-the-Web ke file hasil ekstraksi (Windows saja).
/// Mengembalikan false bila penulisan ADS gagal agar pemanggil
/// dapat mencatat peringatan.
#[cfg(windows)]
pub fn propagate_motw(motw: &Option<Vec<u8>>, extracted: &Path) -> bool {
    match motw {
        Some(bytes) => fs::write(motw_ads_path(extracted), bytes).is_ok(),
        None => true,
    }
}

#[cfg(not(windows))]
pub fn propagate_motw(_motw: &Option<Vec<u8>>, _extracted: &Path) -> bool {
    true
}

/// Beri prefix verbatim `\\?\` untuk path absolut panjang di
/// Windows (long path). Platform lain: path apa adanya.
#[cfg(windows)]
pub fn long_path(path: &Path) -> PathBuf {
    let text = path.to_string_lossy();
    if text.len() > 240 && !text.starts_with(r"\\?\") && path.is_absolute() {
        PathBuf::from(format!(r"\\?\{text}"))
    } else {
        path.to_path_buf()
    }
}

#[cfg(not(windows))]
pub fn long_path(path: &Path) -> PathBuf {
    path.to_path_buf()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_traversal_and_absolute() {
        for raw in [
            "../evil.txt",
            "a/../../b",
            "/abs.txt",
            "\\abs.txt",
            "C:\\evil.txt",
            "c:evil",
            "..\\evil",
        ] {
            assert!(validate_entry_path(raw).is_err(), "harus ditolak: {raw}");
        }
    }

    #[test]
    fn accepts_normal_paths() {
        let safe = validate_entry_path("folder/sub/file.txt").expect("valid");
        assert_eq!(safe.relative, PathBuf::from("folder/sub/file.txt"));
        assert!(!safe.renamed);
    }

    #[test]
    fn sanitizes_reserved_and_ads() {
        let safe = validate_entry_path("CON.txt").expect("valid");
        assert_eq!(safe.relative, PathBuf::from("CON_.txt"));
        assert!(safe.renamed);
        let safe = validate_entry_path("file.txt:stream").expect("valid");
        assert_eq!(safe.relative, PathBuf::from("file.txt"));
        let safe = validate_entry_path("nama.").expect("valid");
        assert_eq!(safe.relative, PathBuf::from("nama"));
        let safe = validate_entry_path("CONIN$").expect("valid");
        assert_eq!(safe.relative, PathBuf::from("CONIN$_"));
        assert!(validate_entry_path(&"a".repeat(300)).is_err());
    }

    #[test]
    fn bomb_ratio_detected() {
        let entry = ArchiveEntry {
            path: "bomb".into(),
            is_dir: false,
            size: 10_000_000,
            compressed_size: Some(100),
            modified: None,
            crc32: None,
            encrypted: false,
            method: "Deflate".into(),
            unsafe_path: false,
        };
        let err = check_bomb(&[entry], 1000, &BombLimits::default());
        assert!(matches!(err, Err(ArchiveError::ZipBomb(_))));
    }
}
