//! Backend 7Z (sevenz-rust2). List/extract/test streaming;
//! password AES-256 termasuk header terenkripsi. Membuat arsip 7Z
//! adalah Fase 4.

use std::path::Path;
use std::time::SystemTime;

use sevenz_rust2::{ArchiveReader, EntryDecision, Error as SzError, Password as SzPassword};

use crate::backend::{ArchiveBackend, ConflictFn, CreateOptions, ExtractOptions, ProgressFn};
use crate::entry::{ArchiveEntry, ExtractReport, Progress, SkippedEntry, TestReport};
use crate::error::{ArchiveError, Result};
use crate::format::ArchiveFormat;
use crate::password::Password;
use crate::security;
use crate::writer::{saturating_total, ExtractSession};

fn sz_password(password: Option<&Password>) -> SzPassword {
    match password.and_then(|p| p.as_str()) {
        Some(s) => SzPassword::from(s),
        None => SzPassword::empty(),
    }
}

fn map_sz_err(err: SzError, had_password: bool) -> ArchiveError {
    match err {
        SzError::PasswordRequired => ArchiveError::PasswordRequired,
        SzError::MaybeBadPassword(_) => {
            if had_password {
                ArchiveError::WrongPassword
            } else {
                ArchiveError::PasswordRequired
            }
        }
        SzError::Io(e, _) | SzError::FileOpen(e, _) => ArchiveError::Io(e),
        SzError::UnsupportedCompressionMethod(m) => {
            ArchiveError::Unsupported(format!("metode kompresi 7Z tidak didukung: {m}"))
        }
        other => ArchiveError::InvalidArchive(format!("arsip 7Z tidak valid: {other}")),
    }
}

fn open_reader(
    archive: &Path,
    password: Option<&Password>,
) -> Result<ArchiveReader<crate::volumes::VolumeReader>> {
    let reader = match crate::format::sfx_offset(archive, ArchiveFormat::SevenZip) {
        Some(off) if off > 0 => crate::volumes::VolumeReader::open_skipping(archive, off)?,
        _ => crate::volumes::VolumeReader::open(archive)?,
    };
    ArchiveReader::new(reader, sz_password(password)).map_err(|e| map_sz_err(e, password.is_some()))
}

fn is_symlink(entry: &sevenz_rust2::ArchiveEntry) -> bool {
    if !entry.has_windows_attributes {
        return false;
    }
    let attrs = entry.windows_attributes;
    // FILE_ATTRIBUTE_REPARSE_POINT, atau mode Unix symlink pada
    // 16 bit atas (konvensi arsip dibuat di Unix).
    attrs & 0x400 != 0 || (attrs >> 16) & 0o170_000 == 0o120_000
}

fn entry_from_sz(
    reader: &ArchiveReader<crate::volumes::VolumeReader>,
    index: usize,
    entry: &sevenz_rust2::ArchiveEntry,
) -> ArchiveEntry {
    let path = entry.name.replace('\\', "/");
    let path = path.trim_end_matches('/').to_string();
    ArchiveEntry {
        unsafe_path: security::validate_entry_path(&path).is_err(),
        path,
        is_dir: entry.is_directory,
        size: entry.size,
        compressed_size: Some(entry.compressed_size),
        modified: entry
            .has_last_modified_date
            .then(|| SystemTime::from(entry.last_modified_date)),
        crc32: entry.has_crc.then_some(entry.crc as u32),
        encrypted: reader.archive().is_file_encrypted(index),
        method: if reader.archive().is_file_encrypted(index) {
            "AES-256".to_string()
        } else {
            "7Z".to_string()
        },
    }
}

fn list_entries(reader: &ArchiveReader<crate::volumes::VolumeReader>) -> Vec<ArchiveEntry> {
    reader
        .archive()
        .files
        .iter()
        .enumerate()
        .filter(|(_, e)| !e.is_anti_item)
        .map(|(i, e)| entry_from_sz(reader, i, e))
        .collect()
}

/// Semua entri termasuk anti-item, sejajar indeks `archive.files`.
/// Meta dari entri yang diberikan callback sevenz. Urutan callback
/// BUKAN urutan archive.files (entri ber-stream dulu), jadi meta
/// dibangun dari entri callback itu sendiri; status enkripsi dicari
/// lewat pencocokan nama+ukuran dengan kemunculan ke-n.
fn meta_for_callback(
    archive: &sevenz_rust2::Archive,
    sz: &sevenz_rust2::ArchiveEntry,
    seen: &mut std::collections::HashMap<(String, u64), usize>,
) -> ArchiveEntry {
    let key = (sz.name.clone(), sz.size);
    let occ = {
        let n = seen.entry(key).or_insert(0);
        let v = *n;
        *n += 1;
        v
    };
    let encrypted = archive
        .files
        .iter()
        .enumerate()
        .filter(|(_, f)| f.name == sz.name && f.size == sz.size)
        .nth(occ)
        .map(|(i, _)| archive.is_file_encrypted(i))
        .unwrap_or(false);
    let mut entry = entry_from_sz_fields(sz, encrypted);
    entry.encrypted = encrypted;
    entry
}

fn entry_from_sz_fields(sz: &sevenz_rust2::ArchiveEntry, encrypted: bool) -> ArchiveEntry {
    let name = sz.name.replace('\\', "/");
    let modified = if sz.has_last_modified_date {
        Some(SystemTime::from(sz.last_modified_date))
    } else {
        None
    };
    let unsafe_path = security::validate_entry_path(&name).is_err();
    ArchiveEntry {
        path: name.trim_end_matches('/').to_string(),
        size: sz.size,
        compressed_size: Some(sz.compressed_size),
        crc32: if sz.has_crc {
            Some((sz.crc & 0xFFFF_FFFF) as u32)
        } else {
            None
        },
        modified,
        is_dir: sz.is_directory,
        encrypted,
        method: if encrypted {
            "AES-256".to_string()
        } else {
            "7Z".to_string()
        },
        unsafe_path,
    }
}

/// Backend 7Z.
pub struct SevenZipBackend;

impl ArchiveBackend for SevenZipBackend {
    fn format(&self) -> ArchiveFormat {
        ArchiveFormat::SevenZip
    }

    fn list(&self, archive: &Path, password: Option<&Password>) -> Result<Vec<ArchiveEntry>> {
        let reader = open_reader(archive, password)?;
        Ok(list_entries(&reader))
    }

    fn extract(
        &self,
        archive: &Path,
        opts: &ExtractOptions,
        progress: ProgressFn<'_>,
        conflict: ConflictFn<'_>,
    ) -> Result<ExtractReport> {
        let mut reader = open_reader(archive, opts.password.as_ref())?;
        let entries = list_entries(&reader);
        let selected: Vec<&ArchiveEntry> = entries
            .iter()
            .filter(|e| opts.selection.as_ref().is_none_or(|s| s.contains(&e.path)))
            .collect();
        if selected.iter().any(|e| e.encrypted && !e.is_dir) && opts.password.is_none() {
            return Err(ArchiveError::PasswordRequired);
        }
        if !opts.allow_suspicious {
            let archive_size = crate::volumes::total_size(archive);
            let owned: Vec<ArchiveEntry> = selected.iter().map(|e| (*e).clone()).collect();
            security::check_bomb(&owned, archive_size, &opts.bomb_limits)?;
        }
        let bytes_total = saturating_total(selected.iter().copied());
        let mut session = ExtractSession::new(archive, opts, selected.len(), bytes_total)?;
        let had_password = opts.password.is_some();
        let mut fatal: Option<ArchiveError> = None;
        let mut index = 0usize;

        let archive_meta = reader.archive().clone();
        let mut seen: std::collections::HashMap<(String, u64), usize> = Default::default();
        let result = reader.for_each_entries_with_decision(|sz_entry, entry_reader| {
            let meta = meta_for_callback(&archive_meta, sz_entry, &mut seen);
            index += 1;
            if sz_entry.is_anti_item {
                return Ok(EntryDecision::Continue);
            }
            if let Some(selection) = &opts.selection {
                if !selection.contains(&meta.path) {
                    return Ok(EntryDecision::Continue);
                }
            }
            if !meta.is_dir && is_symlink(sz_entry) {
                if let Err(e) =
                    session.note_skipped(&meta, "symlink di dalam arsip tidak diekstrak", progress)
                {
                    fatal = Some(e);
                    return Ok(EntryDecision::Stop);
                }
                return Ok(EntryDecision::Continue);
            }
            match session.extract_entry(&meta, index, entry_reader, progress, conflict) {
                Ok(()) => Ok(EntryDecision::Continue),
                Err(e) => {
                    fatal = Some(e);
                    Ok(EntryDecision::Stop)
                }
            }
        });
        if let Some(e) = fatal {
            return Err(e);
        }
        result.map_err(|e| map_sz_err(e, had_password))?;
        Ok(session.report)
    }

    fn test(
        &self,
        archive: &Path,
        password: Option<&Password>,
        progress: ProgressFn<'_>,
    ) -> Result<TestReport> {
        let mut reader = open_reader(archive, password)?;
        let entries = list_entries(&reader);
        if entries.iter().any(|e| e.encrypted && !e.is_dir) && password.is_none() {
            return Err(ArchiveError::PasswordRequired);
        }
        let bytes_total = saturating_total(entries.iter());
        let mut report = TestReport::default();
        let mut bytes_done: u64 = 0;
        let mut index = 0usize;
        let mut fatal: Option<ArchiveError> = None;
        let had_password = password.is_some();

        let archive_meta = reader.archive().clone();
        let mut seen: std::collections::HashMap<(String, u64), usize> = Default::default();
        let result = reader.for_each_entries_with_decision(|sz_entry, entry_reader| {
            let meta = meta_for_callback(&archive_meta, sz_entry, &mut seen);
            index += 1;
            if sz_entry.is_anti_item {
                return Ok(EntryDecision::Continue);
            }
            if !progress(&Progress {
                files_done: index - 1,
                files_total: entries.len(),
                bytes_done,
                bytes_total,
                current: meta.path.clone(),
            }) {
                fatal = Some(ArchiveError::Cancelled);
                return Ok(EntryDecision::Stop);
            }
            if meta.is_dir {
                report.tested += 1;
                return Ok(EntryDecision::Continue);
            }
            let mut read_total: u64 = 0;
            let mut buf = [0u8; 64 * 1024];
            let mut failed: Option<String> = None;
            loop {
                match entry_reader.read(&mut buf) {
                    Ok(0) => break,
                    Ok(n) => {
                        read_total = read_total.saturating_add(n as u64);
                        bytes_done = bytes_done.saturating_add(n as u64);
                    }
                    Err(e) => {
                        failed = Some(e.to_string());
                        break;
                    }
                }
            }
            if failed.is_none() && read_total != meta.size {
                failed = Some(format!(
                    "ukuran terbaca {read_total} != deklarasi {}",
                    meta.size
                ));
            }
            match failed {
                None => report.tested += 1,
                Some(reason) => report.failures.push(SkippedEntry {
                    path: meta.path.clone(),
                    reason,
                }),
            }
            Ok(EntryDecision::Continue)
        });
        if let Some(e) = fatal {
            return Err(e);
        }
        result.map_err(|e| map_sz_err(e, had_password))?;
        Ok(report)
    }

    fn create(
        &self,
        dest: &Path,
        sources: &[std::path::PathBuf],
        opts: &CreateOptions,
        progress: ProgressFn<'_>,
    ) -> Result<()> {
        let items = crate::writer::collect_sources_excluding(sources, Some(dest))?;
        let bytes_total = crate::writer::sources_total(&items);
        let (partial, file) = crate::writer::create_partial_archive(dest)?;
        let outcome = write_sevenz(file, &items, opts, bytes_total, progress);
        match outcome {
            Ok(()) => {
                match crate::writer::finalize_create_split(&partial, dest, opts.volume_size) {
                    Ok(_) => Ok(()),
                    Err(e) => {
                        let _ = std::fs::remove_file(&partial);
                        Err(e)
                    }
                }
            }
            Err(e) => {
                let _ = std::fs::remove_file(&partial);
                Err(e)
            }
        }
    }
}

fn write_sevenz(
    file: std::fs::File,
    items: &[crate::writer::CreateItem],
    opts: &CreateOptions,
    bytes_total: u64,
    progress: ProgressFn<'_>,
) -> Result<()> {
    use sevenz_rust2::encoder_options::{AesEncoderOptions, Lzma2Options};
    use sevenz_rust2::{
        ArchiveEntry as SzEntry, ArchiveWriter, EncoderConfiguration, EncoderMethod,
    };
    if opts.encrypt_header && opts.password.is_none() {
        return Err(ArchiveError::Unsupported(
            "enkripsi header membutuhkan password".into(),
        ));
    }
    let mut writer = ArchiveWriter::new(file).map_err(|e| map_sz_err(e, false))?;
    let level = opts.compression_level.min(9);
    let mut methods = if level == 0 {
        vec![EncoderConfiguration::new(EncoderMethod::COPY)]
    } else {
        vec![EncoderConfiguration::new(EncoderMethod::LZMA2)
            .with_options(Lzma2Options::from_level(level).into())]
    };
    if let Some(pw) = &opts.password {
        let pw_str = pw
            .as_str()
            .ok_or_else(|| ArchiveError::Unsupported("password harus UTF-8".into()))?;
        methods.push(
            EncoderConfiguration::new(EncoderMethod::AES256_SHA256)
                .with_options(AesEncoderOptions::new(sevenz_rust2::Password::from(pw_str)).into()),
        );
        writer.set_encrypt_header(opts.encrypt_header);
    }
    writer.set_content_methods(methods);
    let mut bytes_done: u64 = 0;
    for (index, item) in items.iter().enumerate() {
        if !progress(&crate::entry::Progress {
            files_done: index,
            files_total: items.len(),
            bytes_done,
            bytes_total,
            current: item.archive_name.clone(),
        }) {
            return Err(ArchiveError::Cancelled);
        }
        match &item.kind {
            crate::writer::CreateKind::Dir => {
                writer
                    .push_archive_entry(SzEntry::new_directory(&item.archive_name), None::<&[u8]>)
                    .map_err(|e| map_sz_err(e, false))?;
            }
            crate::writer::CreateKind::Symlink(_) => {
                return Err(ArchiveError::Unsupported(format!(
                    "symlink tidak didukung format 7Z: {}",
                    item.archive_name
                )));
            }
            crate::writer::CreateKind::File => {
                let mut entry = SzEntry::new_file(&item.archive_name);
                let meta = std::fs::metadata(&item.path)?;
                entry.size = meta.len();
                if let Ok(modified) = meta.modified() {
                    if let Ok(nt) = sevenz_rust2::NtTime::try_from(modified) {
                        entry.last_modified_date = nt;
                        entry.has_last_modified_date = true;
                    }
                }
                let f = std::fs::File::open(&item.path)?;
                writer
                    .push_archive_entry(entry, Some(f))
                    .map_err(|e| map_sz_err(e, false))?;
                bytes_done = bytes_done.saturating_add(meta.len());
            }
        }
    }
    writer.finish()?;
    Ok(())
}
