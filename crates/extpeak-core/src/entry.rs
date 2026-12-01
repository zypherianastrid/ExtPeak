use std::path::PathBuf;
use std::time::SystemTime;

/// Satu entri di dalam arsip, sebagaimana ditampilkan penjelajah.
#[derive(Debug, Clone)]
pub struct ArchiveEntry {
    /// Path internal arsip, pemisah `/`.
    pub path: String,
    pub is_dir: bool,
    /// Ukuran sesudah dekompresi (byte).
    pub size: u64,
    /// Ukuran terkompresi bila diketahui format.
    pub compressed_size: Option<u64>,
    pub modified: Option<SystemTime>,
    pub crc32: Option<u32>,
    pub encrypted: bool,
    /// Nama metode kompresi untuk ditampilkan (mis. "Deflate", "AES-256").
    pub method: String,
    /// True bila path entri berbahaya (traversal/drive letter/absolut).
    /// Entri seperti ini ditampilkan tetapi tidak pernah diekstrak.
    pub unsafe_path: bool,
}

/// Kemajuan operasi, dikirim ke UI lewat callback.
#[derive(Debug, Clone)]
pub struct Progress {
    pub files_done: usize,
    pub files_total: usize,
    pub bytes_done: u64,
    pub bytes_total: u64,
    pub current: String,
}

/// Entri yang dilewati beserta alasannya (path berbahaya, konflik
/// dilewati, CRC gagal, dan sebagainya).
#[derive(Debug, Clone)]
pub struct SkippedEntry {
    pub path: String,
    pub reason: String,
}

/// Hasil ekstraksi.
#[derive(Debug, Default)]
pub struct ExtractReport {
    pub extracted: usize,
    pub skipped: Vec<SkippedEntry>,
    /// (path arsip, path relatif hasil di disk) untuk nama yang disanitasi/diganti.
    pub renamed: Vec<(String, String)>,
    /// Peringatan non-fatal (mis. Mark-of-the-Web gagal diteruskan).
    pub warnings: Vec<SkippedEntry>,
}

/// Hasil uji integritas.
#[derive(Debug, Default)]
pub struct TestReport {
    pub tested: usize,
    pub failures: Vec<SkippedEntry>,
}

/// Info konflik file untuk dialog timpa/lewati/ganti nama.
#[derive(Debug, Clone)]
pub struct ConflictInfo {
    pub entry_path: String,
    pub dest: PathBuf,
    /// Ukuran file di arsip (yang akan ditulis).
    pub new_size: u64,
    /// Ukuran file yang sudah ada di tujuan.
    pub existing_size: Option<u64>,
    /// Tanggal file di arsip.
    pub new_modified: Option<SystemTime>,
    /// Tanggal file yang sudah ada di tujuan.
    pub existing_modified: Option<SystemTime>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConflictDecision {
    Overwrite,
    Skip,
    Rename,
}
