//! Teks antarmuka ExtPeak dalam Bahasa Indonesia dan Inggris.
//!
//! Semua string milik app melewati modul ini. Detail error teknis
//! dari core ditampilkan apa adanya.

use crate::settings::LanguageSetting;

pub struct Texts {
    pub lang: LanguageSetting,
    pub open: &'static str,
    pub extract: &'static str,
    pub create: &'static str,
    pub test: &'static str,
    pub queue: &'static str,
    pub settings: &'static str,
    pub search_hint: &'static str,
    pub active_archive: &'static str,
    pub size: &'static str,
    pub format: &'static str,
    pub entries: &'static str,
    pub content: &'static str,
    pub no_archive: &'static str,
    pub clear_history: &'static str,
    pub nav_home: &'static str,
    pub nav_archive: &'static str,
    pub nav_history: &'static str,
    pub home_recent: &'static str,
    pub home_quick: &'static str,
    pub ready: &'static str,
    pub reading_archive: &'static str,
    pub extracting: &'static str,
    pub creating_archive: &'static str,
    pub testing_archive: &'static str,
    pub cancelled: &'static str,
    pub failed: &'static str,
    pub drop_title: &'static str,
    pub drop_subtitle: &'static str,
    pub open_archive: &'static str,
    pub name: &'static str,
    pub compressed: &'static str,
    pub date: &'static str,
    pub unsafe_path: &'static str,
    pub no_entries: &'static str,
    pub no_entries_hint: &'static str,
    pub dest_folder: &'static str,
    pub extract_here: &'static str,
    pub extract_to: &'static str,
    pub choose_dest: &'static str,
    pub total: &'static str,
    pub pause: &'static str,
    pub resume: &'static str,
    pub cancel: &'static str,
    pub create_title: &'static str,
    pub sources: &'static str,
    pub add_files: &'static str,
    pub add_folder: &'static str,
    pub remove: &'static str,
    pub no_sources: &'static str,
    pub archive_name: &'static str,
    pub dest_dir: &'static str,
    pub choose: &'static str,
    pub level: &'static str,
    pub levels: [&'static str; 4],
    pub password_optional: &'static str,
    pub password_hint: &'static str,
    pub encrypt_header: &'static str,
    pub overwrite_warning: &'static str,
    pub name_no_separator: &'static str,
    pub test_title: &'static str,
    pub close: &'static str,
    pub queue_title: &'static str,
    pub pause_all: &'static str,
    pub cancel_queue: &'static str,
    pub waiting: &'static str,
    pub waiting_turn: &'static str,
    pub failed_state: &'static str,
    pub cancelled_state: &'static str,
    pub extract_anyway: &'static str,
    pub running: &'static str,
    pub done: &'static str,
    pub conflict_title: &'static str,
    pub conflict_in_archive: &'static str,
    pub conflict_existing: &'static str,
    pub overwrite: &'static str,
    pub skip: &'static str,
    pub rename: &'static str,
    pub apply_all: &'static str,
    pub password_title: &'static str,
    pub password_label: &'static str,
    pub wrong_password: &'static str,
    pub bomb_title: &'static str,
    pub report_title: &'static str,
    pub error_title: &'static str,
    pub theme: &'static str,
    pub theme_system: &'static str,
    pub theme_light: &'static str,
    pub theme_dark: &'static str,
    pub language: &'static str,
    pub default_extract: &'static str,
    pub extract_archive_folder: &'static str,
    pub extract_same_folder: &'static str,
    pub extract_custom_folder: &'static str,
    pub custom_folder: &'static str,
    pub context_menu: &'static str,
    pub file_associations: &'static str,
    pub save: &'static str,
    pub settings_saved: &'static str,
    pub custom_folder_required: &'static str,
    pub integration_windows_only: &'static str,
    pub archive_fallback: &'static str,
    pub pick_archive_title: &'static str,
    pub archive_filter: &'static str,
    pub non_unicode_path: &'static str,
    pub default_archive_name: &'static str,
    pub hash: &'static str,
    pub hash_title: &'static str,
    pub volume_size: &'static str,
    pub stream_single_file: &'static str,
    pub smart_extraction: &'static str,
    pub open_folder_after: &'static str,
    pub algorithm: &'static str,
    pub value: &'static str,
    pub hashing: &'static str,
}

impl Texts {
    pub fn extract_files(&self, count: usize) -> String {
        match self.lang {
            LanguageSetting::English => format!("Extract {count} files"),
            _ => format!("Ekstrak {count} file"),
        }
    }
    pub fn extract_to_folder(&self, stem: &str) -> String {
        match self.lang {
            LanguageSetting::English => format!("Extract to folder {stem}"),
            _ => format!("Ekstrak ke folder {stem}"),
        }
    }
    pub fn entries_read(&self, count: usize) -> String {
        match self.lang {
            LanguageSetting::English => format!("{count} entries read"),
            _ => format!("{count} entri terbaca"),
        }
    }
    pub fn entries_count(&self, count: usize) -> String {
        match self.lang {
            LanguageSetting::English => format!("{count} entries"),
            _ => format!("{count} entri"),
        }
    }
    pub fn selected_count(&self, count: usize) -> String {
        match self.lang {
            LanguageSetting::English => format!("{count} selected"),
            _ => format!("{count} terpilih"),
        }
    }
    pub fn queued_count(&self, count: usize) -> String {
        match self.lang {
            LanguageSetting::English => format!("{count} queued"),
            _ => format!("{count} dalam antrean"),
        }
    }
    pub fn extract_done(&self, count: usize) -> String {
        match self.lang {
            LanguageSetting::English => format!("Done: {count} files extracted"),
            _ => format!("Selesai: {count} file diekstrak"),
        }
    }
    pub fn created(&self, name: &str) -> String {
        match self.lang {
            LanguageSetting::English => format!("Archive created: {name}"),
            _ => format!("Arsip dibuat: {name}"),
        }
    }
    pub fn test_result(&self, tested: usize, failures: usize) -> String {
        match self.lang {
            LanguageSetting::English => format!("{tested} files OK, {failures} failed"),
            _ => format!("{tested} file OK, {failures} gagal"),
        }
    }
    pub fn test_done(&self, tested: usize, failures: usize) -> String {
        match self.lang {
            LanguageSetting::English => {
                format!("Test finished: {}", self.test_result(tested, failures))
            }
            _ => format!("Uji selesai: {}", self.test_result(tested, failures)),
        }
    }
    pub fn job_label(&self, kind: &str, name: &str) -> String {
        match (self.open, kind) {
            ("Open", "extract") => format!("Extract {name}"),
            ("Open", "create") => format!("Create {name}"),
            ("Open", _) => format!("Test {name}"),
            (_, "extract") => format!("Ekstrak {name}"),
            (_, "create") => format!("Buat {name}"),
            _ => format!("Uji {name}"),
        }
    }
    pub fn speed_eta(&self, percent: u32, speed: &str, eta_secs: f64) -> String {
        match self.lang {
            LanguageSetting::English => format!("{percent}% · {speed}/s · ±{eta_secs:.0} s left"),
            _ => format!("{percent}% · {speed}/dtk · sisa ±{eta_secs:.0} dtk"),
        }
    }
    pub fn password_note(&self, name: &str) -> String {
        match self.lang {
            LanguageSetting::English => {
                format!("{name} is encrypted. The password is not saved to disk.")
            }
            _ => format!("{name} terenkripsi. Password tidak disimpan ke disk."),
        }
    }
    pub fn report_summary(
        &self,
        extracted: usize,
        skipped: usize,
        renamed: usize,
        warnings: usize,
    ) -> String {
        match self.lang {
            LanguageSetting::English => format!(
                "{extracted} extracted, {skipped} skipped, {renamed} renamed, {warnings} warnings"
            ),
            _ => format!(
                "{extracted} diekstrak, {skipped} dilewati, {renamed} diganti nama, {warnings} peringatan"
            ),
        }
    }
    pub fn settings_load_warning(&self, detail: &str) -> String {
        match self.lang {
            LanguageSetting::English => {
                format!("Settings could not be read, safe defaults are used: {detail}")
            }
            _ => format!("Pengaturan tidak dapat dibaca, bawaan aman dipakai: {detail}"),
        }
    }
    pub fn history_load_warning(&self, detail: &str) -> String {
        match self.lang {
            LanguageSetting::English => format!("History could not be read: {detail}"),
            _ => format!("Riwayat tidak dapat dibaca: {detail}"),
        }
    }
    pub fn bomb_note(&self, msg: &str) -> String {
        match self.lang {
            LanguageSetting::English => {
                format!("Possible zip bomb: {msg}. Extraction stopped before writing files.")
            }
            _ => format!("Kemungkinan zip bomb: {msg}. Ekstraksi berhenti sebelum menulis file."),
        }
    }
    pub fn conflict_exists(&self, path: &str, dest: &str) -> String {
        match self.lang {
            LanguageSetting::English => {
                format!("{path} already exists in the destination folder ({dest}).")
            }
            _ => format!("{path} sudah ada di folder tujuan ({dest})."),
        }
    }
    pub fn renamed_line(&self, from: &str, to: &str) -> String {
        match self.lang {
            LanguageSetting::English => format!("Renamed: {from} → {to}"),
            _ => format!("Diganti nama: {from} → {to}"),
        }
    }
    pub fn skipped_line(&self, path: &str, reason: &str) -> String {
        match self.lang {
            LanguageSetting::English => format!("Skipped: {path} ({reason})"),
            _ => format!("Dilewati: {path} ({reason})"),
        }
    }
    pub fn warning_line(&self, path: &str, reason: &str) -> String {
        match self.lang {
            LanguageSetting::English => format!("Warning: {path} ({reason})"),
            _ => format!("Peringatan: {path} ({reason})"),
        }
    }
    pub fn conflict_line(&self, label: &str, size: &str, date: &str) -> String {
        format!("{label}: {size} · {date}")
    }
}

const ID: Texts = Texts {
    lang: LanguageSetting::Indonesian,
    open: "Buka",
    extract: "Ekstrak",
    create: "Buat",
    test: "Uji",
    queue: "Antrean",
    settings: "Pengaturan",
    search_hint: "Cari di arsip... (Ctrl+F)",
    active_archive: "ARSIP AKTIF",
    size: "Ukuran",
    format: "Format",
    entries: "Entri",
    content: "Isi",
    no_archive: "Belum ada arsip dibuka.",
    clear_history: "Hapus riwayat",
    nav_home: "Beranda",
    nav_archive: "Arsip",
    nav_history: "Riwayat",
    home_recent: "Arsip terakhir",
    home_quick: "Aksi cepat",
    ready: "Siap",
    reading_archive: "Membaca arsip…",
    extracting: "Mengekstrak…",
    creating_archive: "Membuat arsip…",
    testing_archive: "Menguji arsip…",
    cancelled: "Dibatalkan",
    failed: "Gagal",
    drop_title: "Tarik arsip ke sini",
    drop_subtitle: "ZIP, RAR, 7Z, TAR, CAB, ARJ, LZH, ISO, dan lainnya — atau klik Buka (Ctrl+O).",
    open_archive: "Buka arsip...",
    name: "Nama",
    compressed: "Terkompresi",
    date: "Tanggal",
    unsafe_path: "Path berbahaya: tidak akan diekstrak",
    no_entries: "Tidak ada entri yang cocok.",
    no_entries_hint: "Ubah kata pencarian atau kembali ke folder induk.",
    dest_folder: "Folder tujuan",
    extract_here: "Ekstrak di sini",
    extract_to: "Ekstrak ke…",
    choose_dest: "Pilih folder tujuan",
    total: "Total",
    pause: "Jeda",
    resume: "Lanjutkan",
    cancel: "Batal",
    create_title: "Buat arsip",
    sources: "Sumber",
    add_files: "Tambah file…",
    add_folder: "Tambah folder…",
    remove: "Hapus",
    no_sources: "Belum ada sumber.",
    archive_name: "Nama arsip",
    dest_dir: "Folder tujuan",
    choose: "Pilih…",
    level: "Level kompresi",
    levels: ["Normal", "Tercepat", "Maksimum", "Tanpa kompresi"],
    password_optional: "Password (opsional, AES-256)",
    password_hint: "Kosongkan bila tanpa password",
    encrypt_header: "Enkripsi header (sembunyikan nama file)",
    overwrite_warning: "File tujuan sudah ada. Klik Buat lagi untuk menimpa.",
    name_no_separator: "Nama arsip tidak boleh mengandung pemisah path.",
    test_title: "Uji integritas",
    close: "Tutup",
    queue_title: "Antrean",
    pause_all: "Jeda semua",
    cancel_queue: "Batalkan antrean",
    waiting: "menunggu",
    waiting_turn: "Menunggu giliran…",
    failed_state: "gagal",
    cancelled_state: "dibatalkan",
    extract_anyway: "Tetap ekstrak",
    running: "berjalan",
    done: "selesai",
    conflict_title: "File sudah ada",
    conflict_in_archive: "Di arsip",
    conflict_existing: "Sudah ada",
    overwrite: "Timpa",
    skip: "Lewati",
    rename: "Ganti nama",
    apply_all: "Terapkan ke semua",
    password_title: "Arsip berpassword",
    password_label: "Password",
    wrong_password: "Password salah, coba lagi.",
    bomb_title: "Arsip mencurigakan",
    report_title: "Hasil ekstraksi",
    error_title: "Gagal",
    theme: "Tema",
    theme_system: "Ikuti sistem",
    theme_light: "Terang",
    theme_dark: "Gelap",
    language: "Bahasa",
    default_extract: "Folder ekstrak bawaan",
    extract_archive_folder: "Folder arsip",
    extract_same_folder: "Di sini",
    extract_custom_folder: "Folder khusus",
    custom_folder: "Folder khusus",
    context_menu: "Menu konteks Explorer",
    file_associations: "Daftarkan asosiasi file arsip (tidak memaksa default)",
    save: "Simpan",
    settings_saved: "Pengaturan disimpan.",
    custom_folder_required: "Folder ekstrak khusus belum dipilih.",
    integration_windows_only: "Integrasi Explorer hanya tersedia di Windows.",
    archive_fallback: "arsip",
    pick_archive_title: "Buka arsip",
    archive_filter: "Arsip",
    non_unicode_path: "Path non-Unicode tidak didukung di kolom teks ini; pilih folder lain.",
    default_archive_name: "arsip-baru.zip",
    hash: "Hash",
    hash_title: "Hash",
    volume_size: "Ukuran volume (MB, 0 = tanpa belah)",
    stream_single_file: "Format stream membutuhkan tepat satu file sumber.",
    smart_extraction: "Ekstraksi cerdas (tanpa folder ganda)",
    open_folder_after: "Buka folder sesudah ekstraksi",
    algorithm: "Algoritma",
    value: "Nilai",
    hashing: "Menghitung hash…",
};

const EN: Texts = Texts {
    lang: LanguageSetting::English,
    open: "Open",
    extract: "Extract",
    create: "Create",
    test: "Test",
    queue: "Queue",
    settings: "Settings",
    search_hint: "Search archive... (Ctrl+F)",
    active_archive: "ACTIVE ARCHIVE",
    size: "Size",
    format: "Format",
    entries: "Entries",
    content: "Contents",
    no_archive: "No archive open yet.",
    clear_history: "Clear history",
    nav_home: "Home",
    nav_archive: "Archive",
    nav_history: "History",
    home_recent: "Recent archives",
    home_quick: "Quick actions",
    ready: "Ready",
    reading_archive: "Reading archive…",
    extracting: "Extracting…",
    creating_archive: "Creating archive…",
    testing_archive: "Testing archive…",
    cancelled: "Cancelled",
    failed: "Failed",
    drop_title: "Drop an archive here",
    drop_subtitle: "ZIP, RAR, 7Z, TAR, CAB, ARJ, LZH, ISO, and more — or click Open (Ctrl+O).",
    open_archive: "Open archive...",
    name: "Name",
    compressed: "Compressed",
    date: "Date",
    unsafe_path: "Unsafe path: will not be extracted",
    no_entries: "No matching entries.",
    no_entries_hint: "Change the search text or go back to the parent folder.",
    dest_folder: "Destination folder",
    extract_here: "Extract here",
    extract_to: "Extract to…",
    choose_dest: "Choose destination folder",
    total: "Total",
    pause: "Pause",
    resume: "Resume",
    cancel: "Cancel",
    create_title: "Create archive",
    sources: "Sources",
    add_files: "Add files…",
    add_folder: "Add folder…",
    remove: "Remove",
    no_sources: "No sources yet.",
    archive_name: "Archive name",
    dest_dir: "Destination folder",
    choose: "Choose…",
    level: "Compression level",
    levels: ["Normal", "Fastest", "Maximum", "No compression"],
    password_optional: "Password (optional, AES-256)",
    password_hint: "Leave empty for no password",
    encrypt_header: "Encrypt header (hide file names)",
    overwrite_warning: "The destination file already exists. Click Create again to overwrite.",
    name_no_separator: "The archive name must not contain a path separator.",
    test_title: "Integrity test",
    close: "Close",
    queue_title: "Queue",
    pause_all: "Pause all",
    cancel_queue: "Cancel queue",
    waiting: "waiting",
    waiting_turn: "Waiting for its turn…",
    failed_state: "failed",
    cancelled_state: "cancelled",
    extract_anyway: "Extract anyway",
    running: "running",
    done: "done",
    conflict_title: "File already exists",
    conflict_in_archive: "In archive",
    conflict_existing: "Existing",
    overwrite: "Overwrite",
    skip: "Skip",
    rename: "Rename",
    apply_all: "Apply to all",
    password_title: "Password-protected archive",
    password_label: "Password",
    wrong_password: "Wrong password, try again.",
    bomb_title: "Suspicious archive",
    report_title: "Extraction result",
    error_title: "Failed",
    theme: "Theme",
    theme_system: "Follow system",
    theme_light: "Light",
    theme_dark: "Dark",
    language: "Language",
    default_extract: "Default extraction folder",
    extract_archive_folder: "Archive folder",
    extract_same_folder: "Here",
    extract_custom_folder: "Custom folder",
    custom_folder: "Custom folder",
    context_menu: "Explorer context menu",
    file_associations: "Register archive file associations (does not force default)",
    save: "Save",
    settings_saved: "Settings saved.",
    custom_folder_required: "Choose a custom extraction folder first.",
    integration_windows_only: "Explorer integration is only available on Windows.",
    archive_fallback: "archive",
    pick_archive_title: "Open archive",
    archive_filter: "Archive",
    non_unicode_path:
        "Non-Unicode paths are not supported in this text field; choose another folder.",
    default_archive_name: "new-archive.zip",
    hash: "Hash",
    hash_title: "Hash",
    volume_size: "Volume size (MB, 0 = no split)",
    stream_single_file: "Stream formats need exactly one source file.",
    smart_extraction: "Smart extraction (no double folder)",
    open_folder_after: "Open folder after extraction",
    algorithm: "Algorithm",
    value: "Value",
    hashing: "Computing hashes…",
};

pub fn texts(language: LanguageSetting) -> &'static Texts {
    match language {
        LanguageSetting::Indonesian => &ID,
        LanguageSetting::English => &EN,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::explorer::{format_bytes_lang, format_modified_lang};
    use crate::settings::LanguageSetting;
    use std::time::{Duration, UNIX_EPOCH};

    #[test]
    fn texts_switch_language() {
        let id = texts(LanguageSetting::Indonesian);
        let en = texts(LanguageSetting::English);
        assert_eq!(id.open, "Buka");
        assert_eq!(en.open, "Open");
        assert_eq!(id.settings, "Pengaturan");
        assert_eq!(en.settings, "Settings");
        assert_eq!(id.extract_files(3), "Ekstrak 3 file");
        assert_eq!(en.extract_files(3), "Extract 3 files");
        assert_eq!(en.test_result(2, 0), "2 files OK, 0 failed");
    }

    #[test]
    fn byte_and_date_formats_follow_language() {
        assert_eq!(
            format_bytes_lang(1536, LanguageSetting::Indonesian),
            "1,5 KB"
        );
        assert_eq!(format_bytes_lang(1536, LanguageSetting::English), "1.5 KB");
        let may = UNIX_EPOCH + Duration::from_secs(1_777_593_600);
        assert!(format_modified_lang(Some(may), LanguageSetting::Indonesian).contains("Mei"));
        assert!(format_modified_lang(Some(may), LanguageSetting::English).contains("May"));
    }
}
