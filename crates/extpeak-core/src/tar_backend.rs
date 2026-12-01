//! Backend TAR (polos + GZ/XZ/BZ2/ZST) dan stream tunggal
//! GZ/XZ/BZ2/ZST. Semua streaming; penulisan memakai pipeline
//! aman bersama di [`crate::writer`].

use std::fs;
use std::io::Read;
use std::path::Path;
use std::time::{Duration, UNIX_EPOCH};

use crate::backend::{ArchiveBackend, ConflictFn, CreateOptions, ExtractOptions, ProgressFn};
use crate::entry::{ArchiveEntry, ExtractReport, Progress, SkippedEntry, TestReport};
use crate::error::{ArchiveError, Result};
use crate::format::ArchiveFormat;
use crate::password::Password;
use crate::security;
use crate::writer::{saturating_total, ExtractSession};

fn open_reader(archive: &Path, format: ArchiveFormat) -> Result<Box<dyn Read>> {
    let file = crate::volumes::VolumeReader::open(archive)?;
    let reader: Box<dyn Read> = match format {
        ArchiveFormat::Tar => Box::new(file),
        ArchiveFormat::TarGz | ArchiveFormat::Gzip => {
            Box::new(flate2::read::MultiGzDecoder::new(file))
        }
        ArchiveFormat::TarXz | ArchiveFormat::Xz => Box::new(lzma_rust2::XzReader::new(file, true)),
        ArchiveFormat::TarBz2 | ArchiveFormat::Bzip2 => {
            Box::new(bzip2::read::MultiBzDecoder::new(file))
        }
        ArchiveFormat::TarZst | ArchiveFormat::Zstd => {
            Box::new(ruzstd::decoding::StreamingDecoder::new(file).map_err(|e| {
                ArchiveError::InvalidArchive(format!("stream ZST tidak valid: {e}"))
            })?)
        }
        other => {
            return Err(ArchiveError::Unsupported(format!(
                "format {} bukan TAR/stream",
                other.name()
            )))
        }
    };
    Ok(reader)
}

fn method_name(format: ArchiveFormat) -> &'static str {
    match format {
        ArchiveFormat::Tar => "TAR",
        ArchiveFormat::TarGz | ArchiveFormat::Gzip => "Gzip",
        ArchiveFormat::TarXz | ArchiveFormat::Xz => "XZ",
        ArchiveFormat::TarBz2 | ArchiveFormat::Bzip2 => "BZip2",
        ArchiveFormat::TarZst | ArchiveFormat::Zstd => "Zstandard",
        _ => "TAR",
    }
}

fn entry_from_tar<R: Read>(entry: &tar::Entry<'_, R>, format: ArchiveFormat) -> ArchiveEntry {
    let header = entry.header();
    let raw = String::from_utf8_lossy(&entry.path_bytes()).into_owned();
    let path = raw.trim_end_matches('/').to_string();
    let is_dir = header.entry_type().is_dir() || raw.ends_with('/');
    let mtime = header.mtime().unwrap_or(0);
    ArchiveEntry {
        unsafe_path: security::validate_entry_path(&path).is_err(),
        path,
        is_dir,
        size: header.size().unwrap_or(0),
        compressed_size: None,
        modified: UNIX_EPOCH.checked_add(Duration::from_secs(mtime)),
        crc32: None,
        encrypted: false,
        method: method_name(format).to_string(),
    }
}

fn list_tar(archive: &Path, format: ArchiveFormat) -> Result<Vec<ArchiveEntry>> {
    let reader = open_reader(archive, format)?;
    let mut tar = tar::Archive::new(reader);
    let mut entries = Vec::new();
    let iter = tar
        .entries()
        .map_err(|e| ArchiveError::InvalidArchive(format!("TAR tidak valid: {e}")))?;
    for entry in iter {
        let entry =
            entry.map_err(|e| ArchiveError::InvalidArchive(format!("entri TAR rusak: {e}")))?;
        entries.push(entry_from_tar(&entry, format));
    }
    Ok(entries)
}

/// Backend TAR dan varian terkompresinya.
pub struct TarBackend {
    format: ArchiveFormat,
}

impl TarBackend {
    pub fn new(format: ArchiveFormat) -> Self {
        TarBackend { format }
    }
}

impl ArchiveBackend for TarBackend {
    fn format(&self) -> ArchiveFormat {
        self.format
    }

    fn list(&self, archive: &Path, _password: Option<&Password>) -> Result<Vec<ArchiveEntry>> {
        list_tar(archive, self.format)
    }

    fn extract(
        &self,
        archive: &Path,
        opts: &ExtractOptions,
        progress: ProgressFn<'_>,
        conflict: ConflictFn<'_>,
    ) -> Result<ExtractReport> {
        let entries = self.list(archive, None)?;
        let selected: Vec<&ArchiveEntry> = entries
            .iter()
            .filter(|e| opts.selection.as_ref().is_none_or(|s| s.contains(&e.path)))
            .collect();
        if !opts.allow_suspicious {
            let archive_size = crate::volumes::total_size(archive);
            let owned: Vec<ArchiveEntry> = selected.iter().map(|e| (*e).clone()).collect();
            security::check_bomb(&owned, archive_size, &opts.bomb_limits)?;
        }
        let bytes_total = saturating_total(selected.iter().copied());
        let mut session = ExtractSession::new(archive, opts, selected.len(), bytes_total)?;

        let reader = open_reader(archive, self.format)?;
        let mut tar = tar::Archive::new(reader);
        let iter = tar
            .entries()
            .map_err(|e| ArchiveError::InvalidArchive(format!("TAR tidak valid: {e}")))?;
        for (index, entry) in iter.enumerate() {
            let mut entry =
                entry.map_err(|e| ArchiveError::InvalidArchive(format!("entri TAR rusak: {e}")))?;
            let meta = entry_from_tar(&entry, self.format);
            if let Some(selection) = &opts.selection {
                if !selection.contains(&meta.path) {
                    continue;
                }
            }
            let entry_type = entry.header().entry_type();
            if !meta.is_dir && !entry_type.is_file() {
                session.note_skipped(
                    &meta,
                    "tautan/entri khusus di dalam arsip tidak diekstrak",
                    progress,
                )?;
                continue;
            }
            session.extract_entry(&meta, index, &mut entry, progress, conflict)?;
        }
        Ok(session.report)
    }

    fn test(
        &self,
        archive: &Path,
        _password: Option<&Password>,
        progress: ProgressFn<'_>,
    ) -> Result<TestReport> {
        let entries = self.list(archive, None)?;
        let bytes_total = saturating_total(entries.iter());
        let mut report = TestReport::default();
        let reader = open_reader(archive, self.format)?;
        let mut tar = tar::Archive::new(reader);
        let iter = tar
            .entries()
            .map_err(|e| ArchiveError::InvalidArchive(format!("TAR tidak valid: {e}")))?;
        let mut bytes_done: u64 = 0;
        for (index, entry) in iter.enumerate() {
            let mut entry =
                entry.map_err(|e| ArchiveError::InvalidArchive(format!("entri TAR rusak: {e}")))?;
            let meta = entry_from_tar(&entry, self.format);
            if !progress(&Progress {
                files_done: index,
                files_total: entries.len(),
                bytes_done,
                bytes_total,
                current: meta.path.clone(),
            }) {
                return Err(ArchiveError::Cancelled);
            }
            if meta.is_dir {
                report.tested += 1;
                continue;
            }
            let mut read_total: u64 = 0;
            let mut buf = [0u8; 64 * 1024];
            let mut failed: Option<String> = None;
            loop {
                match entry.read(&mut buf) {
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
        }
        Ok(report)
    }

    fn create(
        &self,
        dest: &Path,
        sources: &[std::path::PathBuf],
        opts: &CreateOptions,
        progress: ProgressFn<'_>,
    ) -> Result<()> {
        if opts.password.is_some() {
            return Err(ArchiveError::Unsupported(
                "format TAR tidak mendukung password".into(),
            ));
        }
        let items = crate::writer::collect_sources_excluding(sources, Some(dest))?;
        let bytes_total = crate::writer::sources_total(&items);
        let (partial, file) = crate::writer::create_partial_archive(dest)?;
        let outcome = write_tar(file, self.format, &items, opts, bytes_total, progress);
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

/// Nama file hasil stream tunggal: nama arsip tanpa ekstensi kompresi.
fn stream_entry_name(archive: &Path) -> String {
    let name = archive
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "data".into());
    let lower = name.to_lowercase();
    for ext in [".gz", ".gzip", ".xz", ".bz2", ".zst", ".zstd"] {
        if lower.ends_with(ext) && name.len() > ext.len() {
            return name[..name.len() - ext.len()].to_string();
        }
    }
    format!("{name}.out")
}

fn count_stream(archive: &Path, format: ArchiveFormat) -> Result<u64> {
    let mut reader = open_reader(archive, format)?;
    let mut total: u64 = 0;
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = reader.read(&mut buf)?;
        if n == 0 {
            break;
        }
        total = total.saturating_add(n as u64);
    }
    Ok(total)
}

/// Backend stream tunggal GZ/XZ/BZ2/ZST (ekstrak saja).
pub struct StreamBackend {
    format: ArchiveFormat,
}

impl StreamBackend {
    pub fn new(format: ArchiveFormat) -> Self {
        StreamBackend { format }
    }

    fn single_entry(&self, archive: &Path) -> Result<ArchiveEntry> {
        let size = count_stream(archive, self.format)?;
        let path = stream_entry_name(archive);
        Ok(ArchiveEntry {
            unsafe_path: security::validate_entry_path(&path).is_err(),
            path,
            is_dir: false,
            size,
            compressed_size: fs::metadata(archive).ok().map(|m| m.len()),
            modified: fs::metadata(archive).ok().and_then(|m| m.modified().ok()),
            crc32: None,
            encrypted: false,
            method: method_name(self.format).to_string(),
        })
    }
}

impl ArchiveBackend for StreamBackend {
    fn format(&self) -> ArchiveFormat {
        self.format
    }

    fn list(&self, archive: &Path, _password: Option<&Password>) -> Result<Vec<ArchiveEntry>> {
        Ok(vec![self.single_entry(archive)?])
    }

    fn extract(
        &self,
        archive: &Path,
        opts: &ExtractOptions,
        progress: ProgressFn<'_>,
        conflict: ConflictFn<'_>,
    ) -> Result<ExtractReport> {
        let entry = self.single_entry(archive)?;
        if let Some(selection) = &opts.selection {
            if !selection.contains(&entry.path) {
                return Ok(ExtractReport::default());
            }
        }
        if !opts.allow_suspicious {
            let archive_size = crate::volumes::total_size(archive);
            security::check_bomb(
                std::slice::from_ref(&entry),
                archive_size,
                &opts.bomb_limits,
            )?;
        }
        let mut session = ExtractSession::new(archive, opts, 1, entry.size)?;
        let mut reader = open_reader(archive, self.format)?;
        session.extract_entry(&entry, 0, &mut reader, progress, conflict)?;
        Ok(session.report)
    }

    fn test(
        &self,
        archive: &Path,
        _password: Option<&Password>,
        progress: ProgressFn<'_>,
    ) -> Result<TestReport> {
        let entry = self.single_entry(archive)?;
        if !progress(&Progress {
            files_done: 0,
            files_total: 1,
            bytes_done: entry.size,
            bytes_total: entry.size,
            current: entry.path.clone(),
        }) {
            return Err(ArchiveError::Cancelled);
        }
        Ok(TestReport {
            tested: 1,
            failures: Vec::new(),
        })
    }

    fn create(
        &self,
        dest: &Path,
        sources: &[std::path::PathBuf],
        opts: &CreateOptions,
        progress: ProgressFn<'_>,
    ) -> Result<()> {
        if opts.password.is_some() {
            return Err(ArchiveError::Unsupported(format!(
                "format {} tidak mendukung password",
                self.format.name()
            )));
        }
        if sources.len() != 1 {
            return Err(ArchiveError::Unsupported(format!(
                "format {} membutuhkan tepat satu file sumber",
                self.format.name()
            )));
        }
        let source = &sources[0];
        let meta = fs::metadata(source)?;
        if !meta.is_file() {
            return Err(ArchiveError::Unsupported(format!(
                "format {} membutuhkan tepat satu file sumber",
                self.format.name()
            )));
        }
        let (partial, file) = crate::writer::create_partial_archive(dest)?;
        let outcome = write_stream(file, self.format, source, meta.len(), opts, progress);
        match outcome {
            Ok(()) => {
                match crate::writer::finalize_create_split(&partial, dest, opts.volume_size) {
                    Ok(_) => Ok(()),
                    Err(e) => {
                        let _ = fs::remove_file(&partial);
                        Err(e)
                    }
                }
            }
            Err(e) => {
                let _ = fs::remove_file(&partial);
                Err(e)
            }
        }
    }
}

fn zstd_level(level: u32) -> ruzstd::encoding::CompressionLevel {
    // ruzstd 0.9.1 baru mengimplementasikan Uncompressed/Fastest.
    if level == 0 {
        ruzstd::encoding::CompressionLevel::Uncompressed
    } else {
        ruzstd::encoding::CompressionLevel::Fastest
    }
}

fn write_stream(
    file: fs::File,
    format: ArchiveFormat,
    source: &Path,
    bytes_total: u64,
    opts: &CreateOptions,
    progress: ProgressFn<'_>,
) -> Result<()> {
    use std::io::Write;
    let level = opts.compression_level.min(9);
    let current = source
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "data".into());
    if !progress(&Progress {
        files_done: 0,
        files_total: 1,
        bytes_done: 0,
        bytes_total,
        current: current.clone(),
    }) {
        return Err(ArchiveError::Cancelled);
    }
    match format {
        ArchiveFormat::Zstd => {
            // ruzstd compress unwrap() error I/O menjadi panic; kompresor
            // berjalan di thread terpisah (panic ditangkap join), thread
            // utama memompa sumber lewat pipe dengan progress + batal.
            let (pipe_reader, mut pipe_writer) = std::io::pipe()?;
            let level = zstd_level(level);
            let handle = std::thread::spawn(move || {
                let mut reader = pipe_reader;
                let mut out = file;
                ruzstd::encoding::compress(&mut reader, &mut out, level);
                out
            });
            let mut source_file = fs::File::open(source)?;
            let mut bytes_done: u64 = 0;
            let mut buf = vec![0u8; 64 * 1024];
            let pump = (|| -> Result<()> {
                loop {
                    let n = source_file.read(&mut buf)?;
                    if n == 0 {
                        break;
                    }
                    pipe_writer.write_all(&buf[..n])?;
                    bytes_done += n as u64;
                    if !progress(&Progress {
                        files_done: 0,
                        files_total: 1,
                        bytes_done,
                        bytes_total,
                        current: current.clone(),
                    }) {
                        return Err(ArchiveError::Cancelled);
                    }
                }
                Ok(())
            })();
            drop(pipe_writer);
            let mut out = handle.join().map_err(|_| {
                ArchiveError::Io(std::io::Error::other(
                    "kompresi ZST gagal (error I/O saat menulis hasil)",
                ))
            })?;
            pump?;
            out.flush()?;
            Ok(())
        }
        ArchiveFormat::Gzip | ArchiveFormat::Xz | ArchiveFormat::Bzip2 => {
            let mut reader = fs::File::open(source)?;
            let mut bytes_done: u64 = 0;
            let mut buf = vec![0u8; 64 * 1024];
            macro_rules! pump {
                ($encoder:expr, $enc:ident, $finish:expr) => {{
                    let mut $enc = $encoder;
                    loop {
                        let n = reader.read(&mut buf)?;
                        if n == 0 {
                            break;
                        }
                        $enc.write_all(&buf[..n])?;
                        bytes_done = bytes_done.saturating_add(n as u64);
                        if !progress(&Progress {
                            files_done: 0,
                            files_total: 1,
                            bytes_done,
                            bytes_total,
                            current: current.clone(),
                        }) {
                            return Err(ArchiveError::Cancelled);
                        }
                    }
                    $finish
                }};
            }
            match format {
                ArchiveFormat::Gzip => {
                    pump!(
                        flate2::write::GzEncoder::new(file, flate2::Compression::new(level)),
                        encoder,
                        {
                            encoder.finish()?;
                        }
                    )
                }
                ArchiveFormat::Xz => pump!(
                    lzma_rust2::XzWriter::new(file, lzma_rust2::XzOptions::with_preset(level))
                        .map_err(|e| ArchiveError::InvalidArchive(format!("XZ: {e}")))?,
                    encoder,
                    {
                        encoder
                            .finish()
                            .map_err(|e| ArchiveError::InvalidArchive(format!("XZ: {e}")))?;
                    }
                ),
                _ => pump!(
                    bzip2::write::BzEncoder::new(file, bzip2::Compression::new(level.clamp(1, 9))),
                    encoder,
                    {
                        encoder.finish()?;
                    }
                ),
            }
            Ok(())
        }
        other => Err(ArchiveError::Unsupported(format!(
            "format {} bukan stream tunggal",
            other.name()
        ))),
    }
}

fn build_tar<W: std::io::Write>(
    writer: W,
    items: &[crate::writer::CreateItem],
    bytes_total: u64,
    progress: ProgressFn<'_>,
) -> Result<W> {
    let mut builder = tar::Builder::new(writer);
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
        let meta = std::fs::symlink_metadata(&item.path)?;
        let mtime = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_secs())
            .unwrap_or(0);
        match &item.kind {
            crate::writer::CreateKind::Dir => {
                let mut header = tar::Header::new_gnu();
                header.set_mode(0o755);
                header.set_size(0);
                header.set_mtime(mtime);
                header.set_entry_type(tar::EntryType::Directory);
                header.set_cksum();
                builder.append_data(&mut header, &item.archive_name, std::io::empty())?;
            }
            crate::writer::CreateKind::Symlink(target) => {
                let mut header = tar::Header::new_gnu();
                header.set_mode(0o777);
                header.set_size(0);
                header.set_mtime(mtime);
                header.set_cksum();
                builder.append_link(&mut header, &item.archive_name, target)?;
            }
            crate::writer::CreateKind::File => {
                let mut header = tar::Header::new_gnu();
                header.set_mode(0o644);
                header.set_mtime(mtime);
                header.set_size(meta.len());
                header.set_cksum();
                let f = std::fs::File::open(&item.path)?;
                let mut reader = ProgressReader {
                    inner: f,
                    done: &mut bytes_done,
                    total: bytes_total,
                    files_done: index,
                    files_total: items.len(),
                    current: item.archive_name.clone(),
                    progress,
                    cancelled: false,
                };
                let result = builder.append_data(&mut header, &item.archive_name, &mut reader);
                if reader.cancelled {
                    return Err(ArchiveError::Cancelled);
                }
                result?;
            }
        }
    }
    Ok(builder.into_inner()?)
}

fn write_tar(
    file: std::fs::File,
    format: ArchiveFormat,
    items: &[crate::writer::CreateItem],
    opts: &CreateOptions,
    bytes_total: u64,
    progress: ProgressFn<'_>,
) -> Result<()> {
    let level = opts.compression_level.min(9);
    match format {
        ArchiveFormat::Tar => {
            build_tar(file, items, bytes_total, progress)?;
        }
        ArchiveFormat::TarGz => {
            let encoder = flate2::write::GzEncoder::new(file, flate2::Compression::new(level));
            build_tar(encoder, items, bytes_total, progress)?.finish()?;
        }
        ArchiveFormat::TarXz => {
            let encoder =
                lzma_rust2::XzWriter::new(file, lzma_rust2::XzOptions::with_preset(level))
                    .map_err(|e| ArchiveError::InvalidArchive(format!("XZ: {e}")))?;
            build_tar(encoder, items, bytes_total, progress)?
                .finish()
                .map_err(|e| ArchiveError::InvalidArchive(format!("XZ: {e}")))?;
        }
        ArchiveFormat::TarBz2 => {
            let encoder =
                bzip2::write::BzEncoder::new(file, bzip2::Compression::new(level.clamp(1, 9)));
            build_tar(encoder, items, bytes_total, progress)?.finish()?;
        }
        ArchiveFormat::TarZst => {
            let (reader, writer) = std::io::pipe()?;
            let zlevel = zstd_level(level);
            let handle = std::thread::spawn(move || {
                let mut out = file;
                ruzstd::encoding::compress(reader, &mut out, zlevel);
            });
            let built = match build_tar(writer, items, bytes_total, progress) {
                Ok(w) => {
                    drop(w);
                    Ok(())
                }
                Err(e) => Err(e),
            };
            if handle.join().is_err() {
                return Err(ArchiveError::InvalidArchive(
                    "encoder ZST gagal menulis".into(),
                ));
            }
            built?;
        }
        _ => {
            return Err(ArchiveError::Unsupported(format!(
                "format {} bukan TAR",
                format.name()
            )))
        }
    }
    Ok(())
}

struct ProgressReader<'a> {
    inner: std::fs::File,
    done: &'a mut u64,
    total: u64,
    files_done: usize,
    files_total: usize,
    current: String,
    progress: ProgressFn<'a>,
    cancelled: bool,
}

impl std::io::Read for ProgressReader<'_> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let n = self.inner.read(buf)?;
        if n > 0 {
            *self.done = self.done.saturating_add(n as u64);
            if !(self.progress)(&crate::entry::Progress {
                files_done: self.files_done,
                files_total: self.files_total,
                bytes_done: *self.done,
                bytes_total: self.total,
                current: self.current.clone(),
            }) {
                self.cancelled = true;
                return Err(std::io::Error::new(
                    std::io::ErrorKind::Interrupted,
                    "dibatalkan",
                ));
            }
        }
        Ok(n)
    }
}
