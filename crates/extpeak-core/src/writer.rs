//! Pipeline penulisan hasil ekstraksi yang aman, dipakai bersama
//! backend format Fase 3 (TAR, 7Z, RAR, stream tunggal).
//! Semantiknya sama dengan backend ZIP Fase 1: validasi path,
//! file parsial `create_new`, dialog konflik, batas zip bomb per
//! chunk, rename terverifikasi, Mark-of-the-Web, dan file parsial
//! selalu dibersihkan bila entri gagal/batal.

use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::backend::{ConflictFn, ExtractOptions, ProgressFn};
use crate::entry::{
    ArchiveEntry, ConflictDecision, ConflictInfo, ExtractReport, Progress, SkippedEntry,
};
use crate::error::{ArchiveError, Result};
use crate::security;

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

fn parent_still_within(dest_root: &Path, final_path: &Path) -> bool {
    match final_path.parent() {
        Some(parent) => fs::canonicalize(parent)
            .map(|c| c.starts_with(dest_root))
            .unwrap_or(false),
        None => false,
    }
}

/// Satu sesi ekstraksi: memegang laporan, progres, dan batas bomb.
pub struct ExtractSession {
    dest_root: PathBuf,
    motw: Option<Vec<u8>>,
    pub report: ExtractReport,
    files_total: usize,
    bytes_total: u64,
    bytes_done: u64,
    written_total: u64,
    byte_cap: u64,
    processed: usize,
}

/// Hasil memulai satu entri.
pub enum EntryStart {
    /// Tulis data entri ke file parsial ini, lalu panggil finish_entry.
    Write {
        partial: PathBuf,
        file: File,
        final_path: PathBuf,
        renamed_to: Option<String>,
    },
    /// Entri dilewati (sudah tercatat di laporan) atau folder selesai.
    Done,
}

impl ExtractSession {
    pub fn new(
        archive: &Path,
        opts: &ExtractOptions,
        files_total: usize,
        bytes_total: u64,
    ) -> Result<Self> {
        fs::create_dir_all(&opts.dest_dir)?;
        let dest_root = fs::canonicalize(&opts.dest_dir)?;
        Ok(ExtractSession {
            dest_root,
            motw: security::read_motw(archive),
            report: ExtractReport::default(),
            files_total,
            bytes_total,
            bytes_done: 0,
            written_total: 0,
            byte_cap: if opts.allow_suspicious {
                u64::MAX
            } else {
                opts.bomb_limits.max_total_bytes
            },
            processed: 0,
        })
    }

    pub fn byte_cap(&self) -> u64 {
        self.byte_cap
    }

    pub fn written_total(&self) -> u64 {
        self.written_total
    }

    pub fn bytes_done(&self) -> u64 {
        self.bytes_done
    }

    pub fn add_bytes_done(&mut self, n: u64) {
        self.bytes_done = self.bytes_done.saturating_add(n);
    }

    fn progress(&self, current: &str) -> Progress {
        Progress {
            files_done: self.processed.saturating_sub(1),
            files_total: self.files_total,
            bytes_done: self.bytes_done,
            bytes_total: self.bytes_total,
            current: current.to_string(),
        }
    }

    /// Mulai entri: progress awal (batal teramati), validasi path,
    /// folder, konflik, file parsial.
    pub fn begin_entry(
        &mut self,
        entry: &ArchiveEntry,
        index: usize,
        progress: ProgressFn<'_>,
        conflict: ConflictFn<'_>,
    ) -> Result<EntryStart> {
        self.processed += 1;
        if !progress(&self.progress(&entry.path)) {
            return Err(ArchiveError::Cancelled);
        }
        let safe = match security::validate_entry_path(&entry.path) {
            Ok(s) => s,
            Err(e) => {
                self.report.skipped.push(SkippedEntry {
                    path: entry.path.clone(),
                    reason: e.to_string(),
                });
                return Ok(EntryStart::Done);
            }
        };
        if entry.is_dir {
            let dummy = safe.relative.join(".extpeak-dir");
            if let Err(e) = security::ensure_parent_within(&self.dest_root, &dummy) {
                self.report.skipped.push(SkippedEntry {
                    path: entry.path.clone(),
                    reason: e.to_string(),
                });
            }
            return Ok(EntryStart::Done);
        }
        let mut final_path = match security::ensure_parent_within(&self.dest_root, &safe.relative) {
            Ok(p) => p,
            Err(e) => {
                self.report.skipped.push(SkippedEntry {
                    path: entry.path.clone(),
                    reason: e.to_string(),
                });
                return Ok(EntryStart::Done);
            }
        };
        let mut renamed_to: Option<String> = if safe.renamed {
            Some(safe.relative.to_string_lossy().into_owned())
        } else {
            None
        };
        if final_path.exists() {
            let existing = fs::metadata(&final_path).ok();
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
                    self.report.skipped.push(SkippedEntry {
                        path: entry.path.clone(),
                        reason: "file sudah ada, dilewati".into(),
                    });
                    return Ok(EntryStart::Done);
                }
                ConflictDecision::Rename => match unique_rename(&final_path) {
                    Some(p) => {
                        renamed_to = Some(
                            p.strip_prefix(&self.dest_root)
                                .map(|r| r.to_string_lossy().into_owned())
                                .unwrap_or_else(|_| p.to_string_lossy().into_owned()),
                        );
                        final_path = p;
                    }
                    None => {
                        self.report.skipped.push(SkippedEntry {
                            path: entry.path.clone(),
                            reason: "tidak ada nama pengganti yang bebas".into(),
                        });
                        return Ok(EntryStart::Done);
                    }
                },
                ConflictDecision::Overwrite => {}
            }
        }
        let parent = final_path
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(|| self.dest_root.clone());
        match create_partial(&parent, index) {
            Ok((partial, file)) => Ok(EntryStart::Write {
                partial,
                file,
                final_path,
                renamed_to,
            }),
            Err(e) => {
                self.report.skipped.push(SkippedEntry {
                    path: entry.path.clone(),
                    reason: e.to_string(),
                });
                Ok(EntryStart::Done)
            }
        }
    }

    /// Salin data entri dari reader ke file parsial dengan batas bomb
    /// dan progress per chunk. Mengembalikan byte tertulis.
    pub fn copy_entry(
        &mut self,
        entry: &ArchiveEntry,
        reader: &mut dyn Read,
        file: &mut File,
        progress: ProgressFn<'_>,
    ) -> Result<u64> {
        let mut written: u64 = 0;
        let mut buf = [0u8; 64 * 1024];
        loop {
            let n = reader.read(&mut buf)?;
            if n == 0 {
                break;
            }
            let chunk = &buf[..n];
            if self
                .written_total
                .saturating_add(written)
                .saturating_add(n as u64)
                > self.byte_cap
            {
                return Err(ArchiveError::ZipBomb(
                    "total byte hasil melewati batas saat menulis".into(),
                ));
            }
            file.write_all(chunk)?;
            written = written.saturating_add(n as u64);
            self.bytes_done = self.bytes_done.saturating_add(n as u64);
            if !progress(&self.progress(&entry.path)) {
                return Err(ArchiveError::Cancelled);
            }
        }
        Ok(written)
    }

    /// Selesaikan entri: verifikasi parent, rename parsial ke tujuan,
    /// set waktu, teruskan MOTW.
    pub fn finish_entry(
        &mut self,
        entry: &ArchiveEntry,
        partial: &Path,
        final_path: &Path,
        renamed_to: Option<String>,
        written: u64,
    ) {
        self.written_total = self.written_total.saturating_add(written);
        if !parent_still_within(&self.dest_root, final_path) {
            let _ = fs::remove_file(partial);
            self.report.skipped.push(SkippedEntry {
                path: entry.path.clone(),
                reason: "folder tujuan berubah keluar folder tujuan".into(),
            });
            return;
        }
        if final_path.exists() {
            let _ = fs::remove_file(final_path);
        }
        let target = security::long_path(final_path);
        match fs::rename(partial, &target) {
            Ok(()) => {
                if let Some(modified) = entry.modified {
                    if let Ok(file) = fs::OpenOptions::new().write(true).open(&target) {
                        let _ = file.set_times(fs::FileTimes::new().set_modified(modified));
                    }
                }
                if !security::propagate_motw(&self.motw, &target) {
                    self.report.warnings.push(SkippedEntry {
                        path: entry.path.clone(),
                        reason: "Mark-of-the-Web gagal diteruskan".into(),
                    });
                }
                if let Some(to) = renamed_to {
                    self.report.renamed.push((entry.path.clone(), to));
                }
                self.report.extracted += 1;
            }
            Err(e) => {
                let _ = fs::remove_file(partial);
                self.report.skipped.push(SkippedEntry {
                    path: entry.path.clone(),
                    reason: ArchiveError::Io(e).to_string(),
                });
            }
        }
    }

    /// Catat entri dilewati dan bersihkan parsialnya.
    pub fn skip_entry(&mut self, entry: &ArchiveEntry, partial: Option<&Path>, reason: String) {
        if let Some(p) = partial {
            let _ = fs::remove_file(p);
        }
        self.report.skipped.push(SkippedEntry {
            path: entry.path.clone(),
            reason,
        });
    }

    /// Catat entri dilewati tanpa menulis (mis. symlink/hardlink),
    /// tetap dengan progress awal agar batal teramati.
    pub fn note_skipped(
        &mut self,
        entry: &ArchiveEntry,
        reason: &str,
        progress: ProgressFn<'_>,
    ) -> Result<()> {
        self.processed += 1;
        if !progress(&self.progress(&entry.path)) {
            return Err(ArchiveError::Cancelled);
        }
        self.report.skipped.push(SkippedEntry {
            path: entry.path.clone(),
            reason: reason.to_string(),
        });
        Ok(())
    }

    /// Jalur lengkap satu entri dari reader.
    pub fn extract_entry(
        &mut self,
        entry: &ArchiveEntry,
        index: usize,
        reader: &mut dyn Read,
        progress: ProgressFn<'_>,
        conflict: ConflictFn<'_>,
    ) -> Result<()> {
        match self.begin_entry(entry, index, progress, conflict)? {
            EntryStart::Done => Ok(()),
            EntryStart::Write {
                partial,
                mut file,
                final_path,
                renamed_to,
            } => match self.copy_entry(entry, reader, &mut file, progress) {
                Ok(written) => {
                    drop(file);
                    self.finish_entry(entry, &partial, &final_path, renamed_to, written);
                    Ok(())
                }
                Err(ArchiveError::Cancelled) => {
                    drop(file);
                    let _ = fs::remove_file(&partial);
                    Err(ArchiveError::Cancelled)
                }
                Err(e) => {
                    drop(file);
                    self.skip_entry(entry, Some(&partial), e.to_string());
                    Ok(())
                }
            },
        }
    }
}

/// Total ukuran saturating (ukuran deklarasi bohong tidak overflow).
pub fn saturating_total<'a>(entries: impl Iterator<Item = &'a ArchiveEntry>) -> u64 {
    entries.fold(0u64, |acc, e| acc.saturating_add(e.size))
}

/// Item sumber untuk pembuatan arsip (dipakai backend TAR/7Z).
#[derive(Debug, Clone)]
pub enum CreateKind {
    File,
    Dir,
    Symlink(PathBuf),
}

#[derive(Debug, Clone)]
pub struct CreateItem {
    pub path: PathBuf,
    pub archive_name: String,
    pub kind: CreateKind,
}

/// Kumpulkan sumber secara rekursif; symlink tidak diikuti.
/// `exclude` (file tujuan arsip) tidak ikut terarsip.
pub fn collect_sources(sources: &[PathBuf]) -> Result<Vec<CreateItem>> {
    collect_sources_excluding(sources, None)
}

pub fn collect_sources_excluding(
    sources: &[PathBuf],
    exclude: Option<&Path>,
) -> Result<Vec<CreateItem>> {
    let excluded = exclude.and_then(|dest| {
        let parent = dest.parent().filter(|p| !p.as_os_str().is_empty());
        let canon_parent = parent
            .and_then(|p| fs::canonicalize(p).ok())
            .unwrap_or_else(|| PathBuf::from("."));
        dest.file_name().map(|n| canon_parent.join(n))
    });
    let mut items = Vec::new();
    for source in sources {
        collect_source(source, &mut items)?;
    }
    if let Some(excluded) = &excluded {
        let dest_name = excluded
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        items.retain(|it| {
            fs::canonicalize(&it.path)
                .map(|c| {
                    if &c == excluded {
                        return false;
                    }
                    let name = c
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    let is_volume = name
                        .strip_prefix(&format!("{dest_name}."))
                        .map(|suffix| {
                            suffix.len() == 3 && suffix.chars().all(|ch| ch.is_ascii_digit())
                        })
                        .unwrap_or(false);
                    !is_volume
                })
                .unwrap_or(true)
        });
    }
    let mut seen = std::collections::HashSet::new();
    for item in &items {
        if !seen.insert(item.archive_name.clone()) {
            return Err(ArchiveError::InvalidArchive(format!(
                "nama entri duplikat: {}",
                item.archive_name
            )));
        }
    }
    Ok(items)
}

fn collect_source(source: &Path, items: &mut Vec<CreateItem>) -> Result<()> {
    let meta = fs::symlink_metadata(source)?;
    let name = source
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .or_else(|| {
            fs::canonicalize(source)
                .ok()
                .and_then(|c| c.file_name().map(|n| n.to_string_lossy().into_owned()))
        })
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
        .collect::<std::io::Result<_>>()?;
    entries.sort();
    for path in entries {
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let archive_name = format!("{prefix}/{name}");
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
        } else {
            return Err(ArchiveError::Unsupported(format!(
                "bukan file/folder biasa: {}",
                path.display()
            )));
        }
    }
    Ok(())
}

/// File parsial untuk arsip baru di folder tujuan (create_new).
pub fn create_partial_archive(dest: &Path) -> Result<(PathBuf, File)> {
    if fs::metadata(dest).map(|m| m.is_dir()).unwrap_or(false) {
        return Err(ArchiveError::InvalidArchive(format!(
            "tujuan arsip adalah folder: {}",
            dest.display()
        )));
    }
    let parent = dest
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from("."));
    create_partial(&parent, 0)
}

/// Ganti tujuan dengan file parsial sesudah penulisan sukses.
/// Rename langsung dulu (atomik di Unix); bila tujuan sudah ada
/// (Windows menolak rename menimpa), hapus tujuan lalu rename.
/// Pada kegagalan apa pun file parsial dibersihkan pemanggil.
pub fn finalize_create(partial: &Path, dest: &Path) -> Result<()> {
    match fs::rename(partial, dest) {
        Ok(()) => Ok(()),
        Err(_) if dest.exists() => {
            fs::remove_file(dest)?;
            fs::rename(partial, dest)?;
            Ok(())
        }
        Err(e) => Err(ArchiveError::Io(e)),
    }
}

/// Finalize lalu belah menjadi volume bila `volume_size` diset.
pub fn finalize_create_split(
    partial: &Path,
    dest: &Path,
    volume_size: Option<u64>,
) -> Result<Vec<PathBuf>> {
    finalize_create(partial, dest)?;
    match volume_size {
        None => Ok(vec![dest.to_path_buf()]),
        Some(size) => split_archive(dest, size),
    }
}

/// Belah file arsip `dest` menjadi `dest.001`, `dest.002`, …
/// sebesar `size` byte per volume (volume terakhir boleh lebih
/// kecil; kelipatan tepat tidak menghasilkan volume kosong).
/// Volume ditulis ke file sementara dulu; `dest` utuh dan volume
/// lama baru diganti sesudah semua volume baru selesai ditulis.
pub fn split_archive(dest: &Path, size: u64) -> Result<Vec<PathBuf>> {
    if size == 0 {
        return Err(ArchiveError::InvalidArchive(
            "ukuran volume harus lebih dari 0".into(),
        ));
    }
    let total = fs::metadata(dest)?.len();
    let count = total.div_ceil(size).max(1);
    if count > 999 {
        return Err(ArchiveError::Unsupported(format!(
            "arsip membutuhkan {count} volume, maksimum 999"
        )));
    }
    let parent = dest
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from("."));
    let dest_name = dest
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "arsip".into());
    let mut source = File::open(dest)?;
    let mut temps: Vec<PathBuf> = Vec::new();
    let outcome = (|| -> Result<()> {
        let mut buf = vec![0u8; 64 * 1024];
        for index in 0..count {
            let (temp, mut out) = create_partial(&parent, 1000 + index as usize)?;
            temps.push(temp);
            let mut remaining = size.min(total - index * size);
            while remaining > 0 {
                let want = remaining.min(buf.len() as u64) as usize;
                let n = source.read(&mut buf[..want])?;
                if n == 0 {
                    return Err(ArchiveError::InvalidArchive(
                        "arsip berubah saat dibelah menjadi volume".into(),
                    ));
                }
                out.write_all(&buf[..n])?;
                remaining -= n as u64;
            }
            out.flush()?;
        }
        Ok(())
    })();
    if let Err(e) = outcome {
        for temp in &temps {
            let _ = fs::remove_file(temp);
        }
        return Err(e);
    }
    drop(source);
    // Hapus volume lama dari split sebelumnya (nama sama), lalu
    // rename volume baru dan hapus file utuh.
    let cleanup_temps = |temps: &[PathBuf]| {
        for temp in temps {
            let _ = fs::remove_file(temp);
        }
    };
    match fs::read_dir(&parent) {
        Ok(entries) => {
            for entry in entries.flatten() {
                let name = entry.file_name().to_string_lossy().into_owned();
                if let Some(suffix) = name.strip_prefix(&format!("{dest_name}.")) {
                    if suffix.len() == 3 && suffix.chars().all(|c| c.is_ascii_digit()) {
                        if let Err(e) = fs::remove_file(entry.path()) {
                            cleanup_temps(&temps);
                            return Err(ArchiveError::Io(e));
                        }
                    }
                }
            }
        }
        Err(e) => {
            cleanup_temps(&temps);
            return Err(ArchiveError::Io(e));
        }
    }
    let mut volumes = Vec::new();
    for (index, temp) in temps.iter().enumerate() {
        let volume = parent.join(format!("{dest_name}.{:03}", index + 1));
        if let Err(e) = fs::rename(temp, &volume) {
            cleanup_temps(&temps);
            for done in &volumes {
                let _ = fs::remove_file(done);
            }
            return Err(ArchiveError::Io(e));
        }
        volumes.push(volume);
    }
    fs::remove_file(dest)?;
    Ok(volumes)
}

/// Total byte sumber file (untuk progress create).
pub fn sources_total(items: &[CreateItem]) -> u64 {
    items.iter().fold(0u64, |acc, it| {
        acc.saturating_add(fs::metadata(&it.path).map(|m| m.len()).unwrap_or(0))
    })
}
