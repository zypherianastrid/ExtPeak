//! Backend format legacy (CAB, ARJ, LZH, Unix Z) via unarc-rs
//! pure Rust (`default-features = false`, tanpa zstd-sys C).
//! Catatan jujur: unarc mendekompresi satu entri ke memori sebelum
//! menulis; pipe di sini hanya menyalurkan hasil itu ke sesi
//! ekstraksi (cap per chunk/progress/cancel tetap berlaku saat
//! menulis), bukan streaming dekompresi penuh.

use std::io::{self, BufReader, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use unarc_rs::error::ArchiveError as UnarcError;
use unarc_rs::unified::{ArchiveEntryKind, ArchiveFormat as UnarcFormat, ArchiveOptions};

use crate::backend::{ArchiveBackend, ConflictFn, CreateOptions, ExtractOptions, ProgressFn};
use crate::entry::{ArchiveEntry, ExtractReport, Progress, SkippedEntry, TestReport};
use crate::error::{ArchiveError, Result};
use crate::format::ArchiveFormat;
use crate::password::Password;
use crate::security;
use crate::security::BombLimits;
use crate::volumes::VolumeReader;
use crate::writer::{saturating_total, EntryStart, ExtractSession};

pub struct LegacyBackend {
    format: ArchiveFormat,
}

impl LegacyBackend {
    pub fn new(format: ArchiveFormat) -> Self {
        LegacyBackend { format }
    }

    fn unarc_format(&self) -> UnarcFormat {
        match self.format {
            ArchiveFormat::Cab => UnarcFormat::Cab,
            ArchiveFormat::Arj => UnarcFormat::Arj,
            ArchiveFormat::Lzh => UnarcFormat::Lha,
            _ => UnarcFormat::Z,
        }
    }
}

fn map_err(err: UnarcError, had_password: bool) -> ArchiveError {
    match err {
        UnarcError::Io(e) => ArchiveError::Io(e),
        UnarcError::UnsupportedFormat(m) => ArchiveError::Unsupported(m),
        UnarcError::UnsupportedMethod { format, method } => {
            ArchiveError::Unsupported(format!("metode {method} pada {format} tidak didukung"))
        }
        UnarcError::PasswordRequired { .. } | UnarcError::EncryptionRequired { .. } => {
            ArchiveError::PasswordRequired
        }
        UnarcError::InvalidPassword { .. } => {
            if had_password {
                ArchiveError::WrongPassword
            } else {
                ArchiveError::PasswordRequired
            }
        }
        UnarcError::SizeLimitExceeded { entry, limit } => ArchiveError::ZipBomb(format!(
            "entri '{entry}' melebihi batas ukuran {limit} byte"
        )),
        other => ArchiveError::InvalidArchive(other.to_string()),
    }
}

fn options(password: Option<&Password>, limits: Option<&BombLimits>) -> ArchiveOptions {
    // Batas finite dari bomb_limits diteruskan ke unarc agar entri
    // raksasa ditolak sebelum alokasi penuh; None hanya saat user
    // mengizinkan arsip mencurigakan.
    let mut opts = match limits {
        Some(l) => ArchiveOptions::new()
            .with_max_entry_size(Some(l.max_total_bytes))
            .with_max_total_size(Some(l.max_total_bytes)),
        None => ArchiveOptions::new().with_max_entry_size(None).with_max_total_size(None),
    };
    if let Some(pw) = password {
        let text = pw
            .as_str()
            .map(|s| s.to_string())
            .unwrap_or_else(|| String::from_utf8_lossy(pw.as_bytes()).into_owned());
        opts = opts.with_password(text);
    }
    opts
}

/// Hari sejak epoch untuk tanggal sipil (algoritma Hinnant).
fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = if m > 2 { m - 3 } else { m + 9 } as i64;
    let doy = (153 * mp + 2) / 5 + d as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

fn dos_to_system_time(dt: unarc_rs::date_time::DosDateTime) -> Option<SystemTime> {
    let (y, m, d) = (dt.year() as i64, dt.month() as u32, dt.day() as u32);
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    let secs = days_from_civil(y, m, d) * 86400
        + dt.hour() as i64 * 3600
        + dt.minute() as i64 * 60
        + dt.second() as i64;
    if secs < 0 {
        return None;
    }
    Some(UNIX_EPOCH + Duration::from_secs(secs as u64))
}

fn convert_entry(entry: &unarc_rs::unified::ArchiveEntry, z_name: Option<&str>) -> ArchiveEntry {
    let path = match z_name {
        Some(name) => name.to_string(),
        None => entry
            .name()
            .replace('\\', "/")
            .trim_end_matches('/')
            .to_string(),
    };
    ArchiveEntry {
        unsafe_path: security::validate_entry_path(&path).is_err(),
        path,
        is_dir: entry.kind() == ArchiveEntryKind::Directory,
        size: entry.original_size(),
        compressed_size: Some(entry.compressed_size()),
        modified: entry.modified_time().and_then(dos_to_system_time),
        crc32: u32::try_from(entry.crc()).ok(),
        encrypted: entry.is_encrypted(),
        method: entry.compression_method().to_string(),
    }
}

type Unified = unarc_rs::unified::UnifiedArchive<BufReader<VolumeReader>>;

/// Nama entri stream Z: nama file arsip tanpa ekstensi .Z.
fn z_name_for(format: ArchiveFormat, archive: &Path) -> Option<String> {
    if format != ArchiveFormat::UnixZ {
        return None;
    }
    let mut name = archive.file_name()?.to_string_lossy().into_owned();
    // Rantai volume .001: buang sufiks volume dulu.
    if name.len() > 4 {
        let tail = &name[name.len() - 4..];
        if tail.starts_with('.') && tail[1..].chars().all(|c| c.is_ascii_digit()) {
            name.truncate(name.len() - 4);
        }
    }
    let lower = name.to_lowercase();
    let stem = if lower.ends_with(".z") {
        &name[..name.len() - 2]
    } else {
        &name
    };
    Some(if stem.is_empty() { "data".into() } else { stem.to_string() })
}

struct CountingWriter(u64);

impl Write for CountingWriter {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.0 = self.0.saturating_add(buf.len() as u64);
        Ok(buf.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn z_actual_size(
    backend: &LegacyBackend,
    archive: &Path,
    password: Option<&Password>,
) -> Result<u64> {
    let mut unified = open_archive(backend, archive, password, Some(&BombLimits::default()))?;
    let mut counter = CountingWriter(0);
    while let Some(entry) = unified
        .next_entry()
        .map_err(|e| map_err(e, password.is_some()))?
    {
        unified
            .read_to(&entry, &mut counter)
            .map_err(|e| map_err(e, password.is_some()))?;
    }
    Ok(counter.0)
}

fn open_archive(
    backend: &LegacyBackend,
    archive: &Path,
    password: Option<&Password>,
    limits: Option<&BombLimits>,
) -> Result<Unified> {
    let reader = VolumeReader::open(archive)?;
    backend
        .unarc_format()
        .open_with_options(BufReader::new(reader), options(password, limits))
        .map_err(|e| map_err(e, password.is_some()))
}

impl ArchiveBackend for LegacyBackend {
    fn format(&self) -> ArchiveFormat {
        self.format
    }

    fn list(&self, archive: &Path, password: Option<&Password>) -> Result<Vec<ArchiveEntry>> {
        let mut unified = open_archive(self, archive, password, Some(&BombLimits::default()))?;
        let mut entries = Vec::new();
        for entry in unified.entries_iter() {
            let entry = entry.map_err(|e| map_err(e, password.is_some()))?;
            entries.push(convert_entry(&entry, z_name_for(self.format, archive).as_deref()));
        }
        // unarc melaporkan ukuran Z sebagai 0 (baru diketahui sesudah
        // dekompresi): hitung ukuran aktual agar listing dan cek bomb
        // memakai angka nyata.
        if self.format == ArchiveFormat::UnixZ {
            if let Ok(actual) = z_actual_size(self, archive, password) {
                for entry in &mut entries {
                    if !entry.is_dir {
                        entry.size = actual;
                    }
                }
            }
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
        let selected: Vec<ArchiveEntry> = entries
            .into_iter()
            .filter(|e| opts.selection.as_ref().is_none_or(|s| s.contains(&e.path)))
            .collect();
        if selected.iter().any(|e| e.encrypted && !e.is_dir) && opts.password.is_none() {
            return Err(ArchiveError::PasswordRequired);
        }
        if !opts.allow_suspicious {
            let archive_size = std::fs::metadata(archive).map(|m| m.len()).unwrap_or(0);
            security::check_bomb(&selected, archive_size, &opts.bomb_limits)?;
        }
        let selected_paths: std::collections::HashSet<&str> =
            selected.iter().map(|e| e.path.as_str()).collect();
        let bytes_total = saturating_total(selected.iter());
        let mut session = ExtractSession::new(archive, opts, selected.len(), bytes_total)?;
        let had_password = opts.password.is_some();
        let limits = if opts.allow_suspicious {
            None
        } else {
            Some(&opts.bomb_limits)
        };
        let mut unified = open_archive(self, archive, opts.password.as_ref(), limits)?;
        let mut index = 0usize;
        while let Some(entry) = unified
            .next_entry()
            .map_err(|e| map_err(e, had_password))?
        {
            let converted = convert_entry(&entry, z_name_for(self.format, archive).as_deref());
            if !selected_paths.contains(converted.path.as_str()) {
                unified.skip(&entry).map_err(|e| map_err(e, had_password))?;
                continue;
            }
            index += 1;
            match session.begin_entry(&converted, index, progress, conflict)? {
                EntryStart::Done => {
                    unified.skip(&entry).map_err(|e| map_err(e, had_password))?;
                }
                EntryStart::Write {
                    partial,
                    mut file,
                    final_path,
                    renamed_to,
                } => {
                    let (mut pipe_reader, pipe_writer) = io::pipe()?;
                    let read_result = std::thread::scope(|scope| {
                        let handle = scope.spawn(|| {
                            let mut writer = pipe_writer;
                            unified.read_to(&entry, &mut writer)
                        });
                        let copy = session.copy_entry(&converted, &mut pipe_reader, &mut file, progress);
                        drop(pipe_reader);
                        let read = handle.join().unwrap_or_else(|_| {
                            Err(UnarcError::Io(io::Error::other("thread baca panik")))
                        });
                        (copy, read)
                    });
                    match read_result {
                        (Ok(written), Ok(_)) => {
                            drop(file);
                            session.finish_entry(
                                &converted,
                                &partial,
                                &final_path,
                                renamed_to,
                                written,
                            );
                        }
                        (Err(ArchiveError::Cancelled), _) => {
                            drop(file);
                            let _ = std::fs::remove_file(&partial);
                            return Err(ArchiveError::Cancelled);
                        }
                        (Err(e), _) => {
                            drop(file);
                            session.skip_entry(&converted, Some(&partial), e.to_string());
                        }
                        (_, Err(e)) => {
                            drop(file);
                            session.skip_entry(
                                &converted,
                                Some(&partial),
                                map_err(e, had_password).to_string(),
                            );
                        }
                    }
                }
            }
        }
        Ok(session.report)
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
        let mut unified = open_archive(self, archive, password, Some(&BombLimits::default()))?;
        let mut done = 0usize;
        let mut bytes_done = 0u64;
        while let Some(entry) = unified
            .next_entry()
            .map_err(|e| map_err(e, password.is_some()))?
        {
            let converted = convert_entry(&entry, z_name_for(self.format, archive).as_deref());
            if !progress(&Progress {
                files_done: done,
                files_total: entries.len(),
                bytes_done,
                bytes_total,
                current: converted.path.clone(),
            }) {
                return Err(ArchiveError::Cancelled);
            }
            if converted.is_dir {
                unified.skip(&entry).map_err(|e| map_err(e, password.is_some()))?;
                done += 1;
                continue;
            }
            match unified.read_to(&entry, &mut io::sink()) {
                Ok(n) => {
                    bytes_done = bytes_done.saturating_add(n);
                    report.tested += 1;
                }
                Err(e) => report.failures.push(SkippedEntry {
                    path: converted.path.clone(),
                    reason: map_err(e, password.is_some()).to_string(),
                }),
            }
            done += 1;
        }
        Ok(report)
    }

    fn create(
        &self,
        _dest: &Path,
        _sources: &[PathBuf],
        _opts: &CreateOptions,
        _progress: ProgressFn<'_>,
    ) -> Result<()> {
        Err(ArchiveError::Unsupported(format!(
            "ExtPeak tidak membuat arsip {}",
            self.format.name()
        )))
    }
}
