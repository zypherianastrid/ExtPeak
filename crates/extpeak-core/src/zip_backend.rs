//! Backend ZIP di atas crate `zip` (pure Rust: deflate via
//! flate2/miniz_oxide, bzip2 via libbz2-rs-sys, xz/lzma via
//! lzma-rust2, AES via RustCrypto).
//! Semua baca/tulis streaming per entri; data arsip tidak pernah
//! di-unwrap — kegagalan kembali sebagai ArchiveError.
//! File parsial dibuat dengan create_new + nama acak agar symlink
//! yang ditanam tidak bisa mengarahkan penulisan keluar folder tujuan.

use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use zip::write::SimpleFileOptions;
use zip::{AesMode, CompressionMethod, ZipArchive, ZipWriter};

use crate::backend::{ArchiveBackend, ConflictFn, CreateOptions, ExtractOptions, ProgressFn};
use crate::entry::{
    ArchiveEntry, ConflictDecision, ConflictInfo, ExtractReport, Progress, SkippedEntry, TestReport,
};
use crate::error::{ArchiveError, Result};
use crate::format::ArchiveFormat;
use crate::password::Password;
use crate::security;

pub struct ZipBackend;

fn map_zip_err(err: zip::result::ZipError) -> ArchiveError {
    use zip::result::ZipError;
    match err {
        ZipError::Io(e) => ArchiveError::Io(e),
        ZipError::InvalidPassword => ArchiveError::WrongPassword,
        ZipError::InvalidArchive(msg) => ArchiveError::InvalidArchive(msg.into_owned()),
        ZipError::UnsupportedArchive(msg) => ArchiveError::Unsupported(msg.to_string()),
        ZipError::CompressionMethodNotSupported(m) => {
            ArchiveError::Unsupported(format!("metode kompresi ZIP {m} tidak didukung"))
        }
        ZipError::FileNotFound => ArchiveError::InvalidArchive("entri tidak ditemukan".into()),
        other => ArchiveError::InvalidArchive(other.to_string()),
    }
}

/// Total ukuran deklarasi dengan saturasi: ukuran bohong dari
/// central directory tidak boleh overflow/panic.
fn saturating_total<'a>(entries: impl Iterator<Item = &'a ArchiveEntry>) -> u64 {
    entries.fold(0u64, |acc, e| acc.saturating_add(e.size))
}

fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
    // Algoritme Howard Hinnant: hari sejak 1970-01-01.
    let y = if month <= 2 { year - 1 } else { year };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = (month + 9) % 12;
    let doy = (153 * i64::from(mp) + 2) / 5 + i64::from(day) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn zip_datetime_to_system_time(dt: zip::DateTime) -> Option<SystemTime> {
    let days = days_from_civil(
        i64::from(dt.year()),
        u32::from(dt.month()),
        u32::from(dt.day()),
    );
    let secs = days * 86_400
        + i64::from(dt.hour()) * 3_600
        + i64::from(dt.minute()) * 60
        + i64::from(dt.second());
    if secs >= 0 {
        UNIX_EPOCH.checked_add(Duration::from_secs(secs as u64))
    } else {
        UNIX_EPOCH.checked_sub(Duration::from_secs(secs.unsigned_abs()))
    }
}

fn system_time_to_zip_datetime(time: SystemTime) -> Option<zip::DateTime> {
    let secs = time.duration_since(UNIX_EPOCH).ok()?.as_secs() as i64;
    let days = secs.div_euclid(86_400);
    let tod = secs.rem_euclid(86_400);
    // civil_from_days (Hinnant).
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if month <= 2 { y + 1 } else { y };
    if !(1980..=2107).contains(&year) {
        return None;
    }
    zip::DateTime::from_date_and_time(
        year as u16,
        month as u8,
        day as u8,
        (tod / 3_600) as u8,
        ((tod % 3_600) / 60) as u8,
        (tod % 60) as u8,
    )
    .ok()
}

fn open_archive(archive: &Path) -> Result<ZipArchive<crate::volumes::VolumeReader>> {
    // ZIP spanned asli (.z01 + .zip multi-disk) tidak didukung crate zip;
    // beri pesan jelas, bukan error EOCD generik.
    let mut head = [0u8; 4];
    let first_volume = crate::volumes::discover_volumes(archive)
        .into_iter()
        .next()
        .unwrap_or_else(|| archive.to_path_buf());
    if let Ok(mut f) = File::open(&first_volume) {
        use std::io::Read;
        let _ = f.read_exact(&mut head);
    }
    if head == [0x50, 0x4B, 0x07, 0x08] {
        return Err(ArchiveError::Unsupported(
            "ZIP spanned multi-disk (.z01) belum didukung; gabungkan volume menjadi satu file .zip dulu".into(),
        ));
    }
    let reader = crate::volumes::VolumeReader::open(archive)?;
    ZipArchive::new(reader).map_err(map_zip_err)
}

fn entry_from_data(data: &zip::read::ZipFileEntry<'_>) -> ArchiveEntry {
    let path = match data.name() {
        Ok(name) => name.into_owned(),
        Err(_) => String::from_utf8_lossy(data.name_raw()).into_owned(),
    };
    let unsafe_path = security::validate_entry_path(&path).is_err();
    ArchiveEntry {
        path,
        is_dir: data.is_dir(),
        size: data.size(),
        compressed_size: Some(data.compressed_size()),
        modified: data.last_modified().and_then(zip_datetime_to_system_time),
        crc32: Some(data.crc32()),
        encrypted: data.encrypted(),
        method: format!("{:?}", data.compression()),
        unsafe_path,
    }
}

fn unique_rename(dest: &Path) -> Option<PathBuf> {
    let parent = dest.parent().map(Path::to_path_buf).unwrap_or_default();
    let stem = dest
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let ext = dest.extension().map(|s| s.to_string_lossy().into_owned());
    for n in 1..=9999u32 {
        let name = match &ext {
            Some(e) => format!("{stem} ({n}).{e}"),
            None => format!("{stem} ({n})"),
        };
        let candidate = parent.join(name);
        if !candidate.exists() {
            return Some(candidate);
        }
    }
    None
}

/// Buat file parsial baru di `parent` dengan create_new (O_EXCL):
/// gagal bila path sudah ada (termasuk symlink tanam), lalu coba
/// nama acak berikutnya. Penulisan tidak pernah mengikuti symlink.
fn create_partial(parent: &Path, index: usize) -> Result<(PathBuf, File)> {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    for attempt in 0..16u32 {
        let name = format!(
            ".extpeak-part-{}-{index}-{nanos}-{attempt}",
            std::process::id()
        );
        let path = parent.join(name);
        match fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
        {
            Ok(file) => return Ok((path, file)),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(ArchiveError::Io(e)),
        }
    }
    Err(ArchiveError::Io(io::Error::new(
        io::ErrorKind::AlreadyExists,
        "tidak bisa membuat file parsial unik",
    )))
}

/// Validasi ulang folder induk sesaat sebelum rename (mitigasi TOCTOU):
/// folder induk kanonis harus tetap di dalam dest_root.
fn parent_still_within(dest_root: &Path, final_path: &Path) -> bool {
    match final_path.parent() {
        Some(parent) => fs::canonicalize(parent)
            .map(|c| c.starts_with(dest_root))
            .unwrap_or(false),
        None => false,
    }
}

impl ArchiveBackend for ZipBackend {
    fn format(&self) -> ArchiveFormat {
        ArchiveFormat::Zip
    }

    fn list(&self, archive: &Path, _password: Option<&Password>) -> Result<Vec<ArchiveEntry>> {
        let zip = open_archive(archive)?;
        let mut entries = Vec::with_capacity(zip.len());
        for i in 0..zip.len() {
            let data = zip.by_index_data(i).map_err(map_zip_err)?;
            entries.push(entry_from_data(&data));
        }
        Ok(entries)
    }

    fn extract(
        &self,
        archive: &Path,
        opts: &ExtractOptions,
        progress: ProgressFn<'_>,
        conflict: ConflictFn<'_>,
    ) -> Result<ExtractReport> {
        let entries = self.list(archive, opts.password.as_ref())?;
        let selected: Vec<&ArchiveEntry> = entries
            .iter()
            .filter(|e| opts.selection.as_ref().is_none_or(|s| s.contains(&e.path)))
            .collect();
        let archive_size = crate::volumes::total_size(archive);
        if !opts.allow_suspicious {
            let selected_owned: Vec<ArchiveEntry> = selected.iter().map(|e| (*e).clone()).collect();
            security::check_bomb(&selected_owned, archive_size, &opts.bomb_limits)?;
        }
        if selected.iter().any(|e| e.encrypted && !e.is_dir) && opts.password.is_none() {
            return Err(ArchiveError::PasswordRequired);
        }

        fs::create_dir_all(&opts.dest_dir)?;
        let dest_root = fs::canonicalize(&opts.dest_dir)?;
        let motw = security::read_motw(archive);
        let bytes_total = saturating_total(selected.iter().copied());
        let files_total = selected.len();
        let mut report = ExtractReport::default();
        let mut zip = open_archive(archive)?;
        let mut bytes_done: u64 = 0;
        let mut written_total: u64 = 0;
        let mut processed: usize = 0;

        for (index, entry) in entries.iter().enumerate() {
            if let Some(selection) = &opts.selection {
                if !selection.contains(&entry.path) {
                    continue;
                }
            }
            processed += 1;
            // Progress di awal entri: file 0 byte pun teramati dan bisa dibatalkan.
            let start = Progress {
                files_done: processed - 1,
                files_total,
                bytes_done,
                bytes_total,
                current: entry.path.clone(),
            };
            if !progress(&start) {
                return Err(ArchiveError::Cancelled);
            }

            let safe = match security::validate_entry_path(&entry.path) {
                Ok(s) => s,
                Err(e) => {
                    report.skipped.push(SkippedEntry {
                        path: entry.path.clone(),
                        reason: e.to_string(),
                    });
                    continue;
                }
            };
            if entry.is_dir {
                let dummy = safe.relative.join(".extpeak-dir");
                if let Err(e) = security::ensure_parent_within(&dest_root, &dummy) {
                    report.skipped.push(SkippedEntry {
                        path: entry.path.clone(),
                        reason: e.to_string(),
                    });
                }
                continue;
            }
            // Symlink di dalam arsip tidak pernah dibuat di disk; gagal
            // membaca metadata = fail-closed (entri dilewati).
            let is_symlink = match zip.by_index_data(index) {
                Ok(d) => d.unix_mode().is_some_and(|m| m & 0o170_000 == 0o120_000),
                Err(e) => {
                    report.skipped.push(SkippedEntry {
                        path: entry.path.clone(),
                        reason: map_zip_err(e).to_string(),
                    });
                    continue;
                }
            };
            if is_symlink {
                report.skipped.push(SkippedEntry {
                    path: entry.path.clone(),
                    reason: "symlink di dalam arsip tidak diekstrak".into(),
                });
                continue;
            }

            let mut final_path = match security::ensure_parent_within(&dest_root, &safe.relative) {
                Ok(p) => p,
                Err(e) => {
                    report.skipped.push(SkippedEntry {
                        path: entry.path.clone(),
                        reason: e.to_string(),
                    });
                    continue;
                }
            };
            let mut renamed_to: Option<String> = if safe.renamed {
                Some(safe.relative.to_string_lossy().into_owned())
            } else {
                None
            };
            if final_path.exists() {
                let existing = std::fs::metadata(&final_path).ok();
                let info = ConflictInfo {
                    entry_path: entry.path.clone(),
                    dest: final_path.clone(),
                    new_size: entry.size,
                    existing_size: existing.as_ref().map(|m| m.len()),
                    new_modified: entry.modified,
                    existing_modified: existing.and_then(|m| m.modified().ok()),
                };
                match conflict(&info) {
                    ConflictDecision::Skip => {
                        report.skipped.push(SkippedEntry {
                            path: entry.path.clone(),
                            reason: "file sudah ada, dilewati".into(),
                        });
                        continue;
                    }
                    ConflictDecision::Rename => match unique_rename(&final_path) {
                        Some(p) => {
                            renamed_to = Some(
                                p.strip_prefix(&dest_root)
                                    .map(|r| r.to_string_lossy().into_owned())
                                    .unwrap_or_else(|_| p.to_string_lossy().into_owned()),
                            );
                            final_path = p;
                        }
                        None => {
                            report.skipped.push(SkippedEntry {
                                path: entry.path.clone(),
                                reason: "tidak ada nama pengganti yang bebas".into(),
                            });
                            continue;
                        }
                    },
                    ConflictDecision::Overwrite => {}
                }
            }

            let parent = final_path
                .parent()
                .map(Path::to_path_buf)
                .unwrap_or_else(|| dest_root.clone());
            let (partial, partial_file) = match create_partial(&parent, index) {
                Ok(v) => v,
                Err(e) => {
                    report.skipped.push(SkippedEntry {
                        path: entry.path.clone(),
                        reason: e.to_string(),
                    });
                    continue;
                }
            };
            let byte_cap = if opts.allow_suspicious {
                u64::MAX
            } else {
                opts.bomb_limits.max_total_bytes
            };
            let outcome = extract_one(
                &mut zip,
                index,
                opts.password.as_ref(),
                partial_file,
                &mut bytes_done,
                bytes_total,
                processed - 1,
                files_total,
                entry,
                written_total,
                byte_cap,
                progress,
            );
            match outcome {
                Ok(written) => {
                    written_total = written_total.saturating_add(written);
                    if !parent_still_within(&dest_root, &final_path) {
                        let _ = fs::remove_file(&partial);
                        report.skipped.push(SkippedEntry {
                            path: entry.path.clone(),
                            reason: "folder tujuan berubah keluar folder tujuan".into(),
                        });
                        continue;
                    }
                    if final_path.exists() {
                        let _ = fs::remove_file(&final_path);
                    }
                    let target = security::long_path(&final_path);
                    match fs::rename(&partial, &target) {
                        Ok(()) => {
                            if let Some(modified) = entry.modified {
                                if let Ok(file) = fs::OpenOptions::new().write(true).open(&target) {
                                    let _ =
                                        file.set_times(fs::FileTimes::new().set_modified(modified));
                                }
                            }
                            if !security::propagate_motw(&motw, &target) {
                                report.warnings.push(SkippedEntry {
                                    path: entry.path.clone(),
                                    reason: "Mark-of-the-Web gagal diteruskan".into(),
                                });
                            }
                            if let Some(to) = renamed_to {
                                report.renamed.push((entry.path.clone(), to));
                            }
                            report.extracted += 1;
                        }
                        Err(e) => {
                            let _ = fs::remove_file(&partial);
                            report.skipped.push(SkippedEntry {
                                path: entry.path.clone(),
                                reason: ArchiveError::Io(e).to_string(),
                            });
                        }
                    }
                }
                Err(ArchiveError::Cancelled) => {
                    let _ = fs::remove_file(&partial);
                    return Err(ArchiveError::Cancelled);
                }
                Err(ArchiveError::WrongPassword) => {
                    let _ = fs::remove_file(&partial);
                    return Err(ArchiveError::WrongPassword);
                }
                Err(e) => {
                    let _ = fs::remove_file(&partial);
                    report.skipped.push(SkippedEntry {
                        path: entry.path.clone(),
                        reason: e.to_string(),
                    });
                }
            }
        }
        Ok(report)
    }

    fn test(
        &self,
        archive: &Path,
        password: Option<&Password>,
        progress: ProgressFn<'_>,
    ) -> Result<TestReport> {
        let entries = self.list(archive, password)?;
        let bytes_total = saturating_total(entries.iter());
        let mut report = TestReport::default();
        let mut zip = open_archive(archive)?;
        let mut bytes_done: u64 = 0;
        let mut processed: usize = 0;
        for (index, entry) in entries.iter().enumerate() {
            if entry.is_dir {
                continue;
            }
            processed += 1;
            let start = Progress {
                files_done: processed - 1,
                files_total: entries.len(),
                bytes_done,
                bytes_total,
                current: entry.path.clone(),
            };
            if !progress(&start) {
                return Err(ArchiveError::Cancelled);
            }
            if entry.encrypted && password.is_none() {
                report.failures.push(SkippedEntry {
                    path: entry.path.clone(),
                    reason: "membutuhkan password".into(),
                });
                continue;
            }
            let mut reader = match open_entry(&mut zip, index, password) {
                Ok(r) => r,
                Err(e) => {
                    report.failures.push(SkippedEntry {
                        path: entry.path.clone(),
                        reason: e.to_string(),
                    });
                    continue;
                }
            };
            let mut buf = [0u8; 65_536];
            let mut failure: Option<ArchiveError> = None;
            loop {
                match reader.read(&mut buf) {
                    Ok(0) => break,
                    Ok(n) => {
                        bytes_done = bytes_done.saturating_add(n as u64);
                        let p = Progress {
                            files_done: processed - 1,
                            files_total: entries.len(),
                            bytes_done,
                            bytes_total,
                            current: entry.path.clone(),
                        };
                        if !progress(&p) {
                            return Err(ArchiveError::Cancelled);
                        }
                    }
                    Err(e) => {
                        failure = Some(ArchiveError::Io(e));
                        break;
                    }
                }
            }
            match failure {
                Some(e) => report.failures.push(SkippedEntry {
                    path: entry.path.clone(),
                    reason: e.to_string(),
                }),
                None => report.tested += 1,
            }
        }
        Ok(report)
    }

    fn create(
        &self,
        dest: &Path,
        sources: &[PathBuf],
        opts: &CreateOptions,
        progress: ProgressFn<'_>,
    ) -> Result<()> {
        if fs::metadata(dest).map(|m| m.is_dir()).unwrap_or(false) {
            return Err(ArchiveError::InvalidArchive(format!(
                "tujuan arsip adalah folder: {}",
                dest.display()
            )));
        }
        let mut items: Vec<CreateItem> = Vec::new();
        for source in sources {
            collect_source(source, &mut items)?;
        }
        if let Some(parent) = dest.parent().filter(|p| !p.as_os_str().is_empty()) {
            if let (Ok(canon_parent), Some(name)) = (fs::canonicalize(parent), dest.file_name()) {
                let excluded = canon_parent.join(name);
                let dest_name = name.to_string_lossy().into_owned();
                items.retain(|it| {
                    fs::canonicalize(&it.path)
                        .map(|c| {
                            if c == excluded {
                                return false;
                            }
                            let item_name = c
                                .file_name()
                                .map(|n| n.to_string_lossy().into_owned())
                                .unwrap_or_default();
                            let is_volume = item_name
                                .strip_prefix(&format!("{dest_name}."))
                                .map(|suffix| {
                                    suffix.len() == 3
                                        && suffix.chars().all(|ch| ch.is_ascii_digit())
                                })
                                .unwrap_or(false);
                            !is_volume
                        })
                        .unwrap_or(true)
                });
            }
        }
        let mut seen: HashSet<String> = HashSet::new();
        for item in &items {
            if !seen.insert(item.archive_name.clone()) {
                return Err(ArchiveError::InvalidArchive(format!(
                    "nama entri duplikat: {}",
                    item.archive_name
                )));
            }
        }
        let bytes_total: u64 = items.iter().fold(0u64, |acc, it| {
            acc.saturating_add(fs::metadata(&it.path).map(|m| m.len()).unwrap_or(0))
        });
        let password_str: Option<&str> = match &opts.password {
            Some(pw) => Some(
                pw.as_str()
                    .ok_or_else(|| ArchiveError::Unsupported("password harus UTF-8".into()))?,
            ),
            None => None,
        };

        let parent = dest
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .map(Path::to_path_buf)
            .unwrap_or_else(|| PathBuf::from("."));
        let (partial, partial_file) = create_partial(&parent, 0)?;
        let outcome = write_archive(
            partial_file,
            &items,
            opts,
            password_str,
            bytes_total,
            progress,
        );
        match outcome {
            Ok(()) => {
                if dest.exists() {
                    if let Err(e) = fs::remove_file(dest) {
                        let _ = fs::remove_file(&partial);
                        return Err(ArchiveError::Io(e));
                    }
                }
                if let Err(e) = fs::rename(&partial, dest) {
                    let _ = fs::remove_file(&partial);
                    return Err(ArchiveError::Io(e));
                }
                if let Some(size) = opts.volume_size {
                    crate::writer::split_archive(dest, size)?;
                }
                Ok(())
            }
            Err(e) => {
                let _ = fs::remove_file(&partial);
                Err(e)
            }
        }
    }
}

fn open_entry<'a>(
    zip: &'a mut ZipArchive<crate::volumes::VolumeReader>,
    index: usize,
    password: Option<&Password>,
) -> Result<zip::read::ZipFile<'a, crate::volumes::VolumeReader>> {
    match password {
        Some(pw) => zip
            .by_index_decrypt(index, pw.as_bytes())
            .map_err(map_zip_err),
        None => zip.by_index(index).map_err(map_zip_err),
    }
}

#[allow(clippy::too_many_arguments)]
fn extract_one(
    zip: &mut ZipArchive<crate::volumes::VolumeReader>,
    index: usize,
    password: Option<&Password>,
    mut out: File,
    bytes_done: &mut u64,
    bytes_total: u64,
    files_done: usize,
    files_total: usize,
    entry: &ArchiveEntry,
    written_before: u64,
    byte_cap: u64,
    progress: ProgressFn<'_>,
) -> Result<u64> {
    let mut reader = open_entry(zip, index, password)?;
    let mut buf = [0u8; 65_536];
    let mut written: u64 = 0;
    loop {
        let n = reader.read(&mut buf).map_err(|e| {
            // CRC/HMAC gagal muncul sebagai error I/O dari reader zip.
            ArchiveError::InvalidArchive(format!("{}: {e}", entry.path))
        })?;
        if n == 0 {
            break;
        }
        written = written.saturating_add(n as u64);
        if written_before.saturating_add(written) > byte_cap {
            return Err(ArchiveError::ZipBomb(format!(
                "total byte tertulis melewati batas {byte_cap} byte"
            )));
        }
        out.write_all(&buf[..n])?;
        *bytes_done = bytes_done.saturating_add(n as u64);
        let p = Progress {
            files_done,
            files_total,
            bytes_done: *bytes_done,
            bytes_total,
            current: entry.path.clone(),
        };
        if !progress(&p) {
            return Err(ArchiveError::Cancelled);
        }
    }
    out.flush()?;
    Ok(written)
}

enum CreateKind {
    File,
    Dir,
    Symlink(PathBuf),
}

struct CreateItem {
    path: PathBuf,
    archive_name: String,
    kind: CreateKind,
}

fn collect_source(source: &Path, items: &mut Vec<CreateItem>) -> Result<()> {
    let meta = fs::symlink_metadata(source)?;
    let name = source
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .ok_or_else(|| {
            ArchiveError::InvalidArchive(format!("nama file tidak valid: {}", source.display()))
        })?;
    if meta.file_type().is_symlink() {
        let target = fs::read_link(source)?;
        items.push(CreateItem {
            path: source.to_path_buf(),
            archive_name: name,
            kind: CreateKind::Symlink(target),
        });
        return Ok(());
    }
    if meta.is_file() {
        items.push(CreateItem {
            path: source.to_path_buf(),
            archive_name: name,
            kind: CreateKind::File,
        });
        return Ok(());
    }
    if meta.is_dir() {
        items.push(CreateItem {
            path: source.to_path_buf(),
            archive_name: name.clone(),
            kind: CreateKind::Dir,
        });
        collect_dir(source, &name, items)?;
        return Ok(());
    }
    Err(ArchiveError::Unsupported(format!(
        "bukan file/folder biasa: {}",
        source.display()
    )))
}

fn collect_dir(dir: &Path, prefix: &str, items: &mut Vec<CreateItem>) -> Result<()> {
    let mut entries: Vec<PathBuf> = fs::read_dir(dir)?
        .map(|e| e.map(|e| e.path()))
        .collect::<io::Result<_>>()?;
    entries.sort();
    for path in entries {
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let archive_name = if prefix.is_empty() {
            name.clone()
        } else {
            format!("{prefix}/{name}")
        };
        let meta = fs::symlink_metadata(&path)?;
        if meta.file_type().is_symlink() {
            let target = fs::read_link(&path)?;
            items.push(CreateItem {
                path,
                archive_name,
                kind: CreateKind::Symlink(target),
            });
        } else if meta.is_dir() {
            items.push(CreateItem {
                path: path.clone(),
                archive_name: archive_name.clone(),
                kind: CreateKind::Dir,
            });
            collect_dir(&path, &archive_name, items)?;
        } else if meta.is_file() {
            items.push(CreateItem {
                path,
                archive_name,
                kind: CreateKind::File,
            });
        }
    }
    Ok(())
}

fn write_archive(
    file: File,
    items: &[CreateItem],
    opts: &CreateOptions,
    password: Option<&str>,
    bytes_total: u64,
    progress: ProgressFn<'_>,
) -> Result<()> {
    let mut writer = ZipWriter::new(file);
    let mut bytes_done: u64 = 0;
    for (done, item) in items.iter().enumerate() {
        let start = Progress {
            files_done: done,
            files_total: items.len(),
            bytes_done,
            bytes_total,
            current: item.archive_name.clone(),
        };
        if !progress(&start) {
            return Err(ArchiveError::Cancelled);
        }
        match &item.kind {
            CreateKind::Dir => {
                let options = SimpleFileOptions::default();
                writer
                    .add_directory(&item.archive_name, options)
                    .map_err(map_zip_err)?;
            }
            CreateKind::Symlink(target) => {
                // unix_permissions() memask mode ke 0o777; tipe symlink
                // harus lewat external_attributes (mode << 16).
                let options = SimpleFileOptions::default()
                    .compression_method(CompressionMethod::Stored)
                    .external_attributes(0o120_777 << 16);
                writer
                    .start_file(&item.archive_name, options)
                    .map_err(map_zip_err)?;
                writer
                    .write_all(target.to_string_lossy().as_bytes())
                    .map_err(ArchiveError::Io)?;
            }
            CreateKind::File => {
                let meta = fs::metadata(&item.path)?;
                let method = if opts.compression_level == 0 {
                    CompressionMethod::Stored
                } else {
                    CompressionMethod::Deflated
                };
                let mut options = SimpleFileOptions::default()
                    .compression_method(method)
                    .large_file(meta.len() >= 0xFFFF_FFFF);
                if opts.compression_level > 0 {
                    options =
                        options.compression_level(Some(i64::from(opts.compression_level.min(9))));
                }
                if let Some(modified) = meta.modified().ok().and_then(system_time_to_zip_datetime) {
                    options = options.last_modified_time(modified);
                }
                match password {
                    Some(pw) => {
                        let enc = options.with_aes_encryption(AesMode::Aes256, pw);
                        writer
                            .start_file(&item.archive_name, enc)
                            .map_err(map_zip_err)?;
                    }
                    None => {
                        writer
                            .start_file(&item.archive_name, options)
                            .map_err(map_zip_err)?;
                    }
                }
                let mut input = File::open(&item.path)?;
                let mut buf = [0u8; 65_536];
                loop {
                    let n = input.read(&mut buf)?;
                    if n == 0 {
                        break;
                    }
                    writer.write_all(&buf[..n]).map_err(ArchiveError::Io)?;
                    bytes_done = bytes_done.saturating_add(n as u64);
                    let p = Progress {
                        files_done: done,
                        files_total: items.len(),
                        bytes_done,
                        bytes_total,
                        current: item.archive_name.clone(),
                    };
                    if !progress(&p) {
                        return Err(ArchiveError::Cancelled);
                    }
                }
            }
        }
    }
    writer.finish().map_err(map_zip_err)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(size: u64) -> ArchiveEntry {
        ArchiveEntry {
            path: "x".into(),
            is_dir: false,
            size,
            compressed_size: None,
            modified: None,
            crc32: None,
            encrypted: false,
            method: "Stored".into(),
            unsafe_path: false,
        }
    }

    #[test]
    fn total_size_saturates_instead_of_overflowing() {
        let entries = [entry(1 << 63), entry(1 << 63), entry(7)];
        assert_eq!(saturating_total(entries.iter()), u64::MAX);
    }
}
