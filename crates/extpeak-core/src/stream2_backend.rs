//! Backend stream satu file tambahan: UUE (decode uuencode) dan
//! LZIP (lzma-rust2). LZIP bisa dibuat; UUE hanya didekode.

use std::fs::{self, File};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};

use crate::backend::{ArchiveBackend, ConflictFn, CreateOptions, ExtractOptions, ProgressFn};
use crate::entry::{ArchiveEntry, ExtractReport, Progress, TestReport};
use crate::error::{ArchiveError, Result};
use crate::format::ArchiveFormat;
use crate::password::Password;
use crate::security;
use crate::volumes::VolumeReader;
use crate::writer::ExtractSession;

pub struct Stream2Backend {
    format: ArchiveFormat,
}

impl Stream2Backend {
    pub fn new(format: ArchiveFormat) -> Self {
        Stream2Backend { format }
    }

    fn entry_name(&self, archive: &Path) -> Result<String> {
        match self.format {
            ArchiveFormat::Uue => {
                let reader = VolumeReader::open(archive)?;
                let mut reader = BufReader::new(reader);
                let mut line = String::new();
                reader.read_line(&mut line)?;
                // Nama file boleh mengandung spasi: ambil sisa baris
                // sesudah token mode oktal.
                let name = line
                    .trim_end()
                    .strip_prefix("begin ")
                    .and_then(|rest| rest.split_once(char::is_whitespace))
                    .map(|(_, name)| name.trim())
                    .unwrap_or("data")
                    .replace('\\', "/");
                let base = name.rsplit('/').next().unwrap_or("data").to_string();
                Ok(if base.is_empty() { "data".into() } else { base })
            }
            _ => {
                let mut name = archive
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| "data".into());
                if name.len() > 4 {
                    let tail = &name[name.len() - 4..];
                    if tail.starts_with('.') && tail[1..].chars().all(|c| c.is_ascii_digit()) {
                        name.truncate(name.len() - 4);
                    }
                }
                let lower = name.to_lowercase();
                let stem = if lower.ends_with(".lzip") {
                    &name[..name.len() - 5]
                } else if lower.ends_with(".lz") {
                    &name[..name.len() - 3]
                } else {
                    &name
                };
                Ok(if stem.is_empty() {
                    "data".into()
                } else {
                    stem.to_string()
                })
            }
        }
    }

    fn single_entry(&self, archive: &Path) -> Result<ArchiveEntry> {
        let name = self.entry_name(archive)?;
        let mut reader = open_reader(archive, self.format)?;
        let size = io::copy(&mut reader, &mut io::sink())?;
        Ok(ArchiveEntry {
            unsafe_path: security::validate_entry_path(&name).is_err(),
            path: name,
            is_dir: false,
            size,
            compressed_size: Some(fs::metadata(archive).map(|m| m.len()).unwrap_or(0)),
            modified: fs::metadata(archive).and_then(|m| m.modified()).ok(),
            crc32: None,
            encrypted: false,
            method: self.format.name().to_string(),
        })
    }
}

fn open_reader(archive: &Path, format: ArchiveFormat) -> Result<Box<dyn Read>> {
    let reader = VolumeReader::open(archive)?;
    match format {
        ArchiveFormat::Uue => Ok(Box::new(UueReader::new(BufReader::new(reader))?)),
        _ => Ok(Box::new(lzma_rust2::LzipReader::new(reader))),
    }
}

/// Decoder uuencode streaming per baris.
struct UueReader<R: BufRead> {
    inner: R,
    out: Vec<u8>,
    pos: usize,
    done: bool,
    saw_zero: bool,
}

impl<R: BufRead> UueReader<R> {
    fn new(mut inner: R) -> Result<Self> {
        let mut line = String::new();
        inner.read_line(&mut line)?;
        if !line.starts_with("begin ") {
            return Err(ArchiveError::InvalidArchive(
                "file UUE tidak diawali baris 'begin'".into(),
            ));
        }
        Ok(UueReader {
            inner,
            out: Vec::new(),
            pos: 0,
            done: false,
            saw_zero: false,
        })
    }

    fn fill(&mut self) -> io::Result<()> {
        self.out.clear();
        self.pos = 0;
        fn invalid(msg: &str) -> io::Error {
            io::Error::new(io::ErrorKind::InvalidData, msg.to_string())
        }
        loop {
            // Baris uuencode sah maks ~62 byte; batasi 1024 agar satu
            // baris raksasa tidak mengalokasikan memori tak terbatas.
            let mut raw = Vec::new();
            let n = self
                .inner
                .by_ref()
                .take(1025)
                .read_until(b'\n', &mut raw)?;
            if raw.len() > 1024 {
                return Err(invalid("baris UUE terlalu panjang"));
            }
            if n == 0 {
                return Err(invalid("file UUE terpotong: baris 'end' tidak ditemukan"));
            }
            while matches!(raw.last(), Some(b'\n' | b'\r')) {
                raw.pop();
            }
            let bytes = &raw[..];
            if bytes.is_empty() {
                continue;
            }
            if self.saw_zero {
                if bytes == b"end" {
                    self.done = true;
                    return Ok(());
                }
                return Err(invalid("file UUE rusak: 'end' diharapkan sesudah baris nol"));
            }
            if bytes == b"end" {
                return Err(invalid("file UUE rusak: 'end' tanpa baris nol"));
            }
            let count = (bytes[0].wrapping_sub(32) & 63) as usize;
            if count == 0 {
                self.saw_zero = true;
                continue;
            }
            if count > 45 {
                return Err(invalid("file UUE rusak: panjang baris melebihi 45"));
            }
            let expected = count.div_ceil(3) * 4;
            if bytes.len() - 1 < expected {
                return Err(invalid("file UUE terpotong: grup data tidak lengkap"));
            }
            let mut produced = 0usize;
            for group in bytes[1..1 + expected].chunks(4) {
                if produced >= count {
                    break;
                }
                let mut vals = [0u8; 4];
                for (i, b) in group.iter().enumerate() {
                    vals[i] = b.wrapping_sub(32) & 63;
                }
                let triple = [
                    (vals[0] << 2) | (vals[1] >> 4),
                    (vals[1] << 4) | (vals[2] >> 2),
                    (vals[2] << 6) | vals[3],
                ];
                for byte in triple {
                    if produced < count {
                        self.out.push(byte);
                        produced += 1;
                    }
                }
            }
            return Ok(());
        }
    }
}

impl<R: BufRead> Read for UueReader<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.pos >= self.out.len() {
            if self.done {
                return Ok(0);
            }
            self.fill()?;
            if self.out.is_empty() {
                return Ok(0);
            }
        }
        let n = (self.out.len() - self.pos).min(buf.len());
        buf[..n].copy_from_slice(&self.out[self.pos..self.pos + n]);
        self.pos += n;
        Ok(n)
    }
}

impl ArchiveBackend for Stream2Backend {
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
            security::check_bomb(std::slice::from_ref(&entry), archive_size, &opts.bomb_limits)?;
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
        sources: &[PathBuf],
        opts: &CreateOptions,
        progress: ProgressFn<'_>,
    ) -> Result<()> {
        if self.format != ArchiveFormat::Lzip {
            return Err(ArchiveError::Unsupported(
                "ExtPeak tidak membuat file UUE".into(),
            ));
        }
        if opts.password.is_some() {
            return Err(ArchiveError::Unsupported(
                "format LZIP tidak mendukung password".into(),
            ));
        }
        if sources.len() != 1 || !fs::metadata(&sources[0])?.is_file() {
            return Err(ArchiveError::Unsupported(
                "format LZIP membutuhkan tepat satu file sumber".into(),
            ));
        }
        let source = &sources[0];
        let bytes_total = fs::metadata(source)?.len();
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
        let (partial, file) = crate::writer::create_partial_archive(dest)?;
        let outcome = (|| -> Result<()> {
            let options = lzma_rust2::LzipOptions::with_preset(opts.compression_level.min(9));
            let mut writer = lzma_rust2::LzipWriter::new(file, options);
            let mut input = File::open(source)?;
            let mut buf = vec![0u8; 64 * 1024];
            let mut done: u64 = 0;
            loop {
                let n = input.read(&mut buf)?;
                if n == 0 {
                    break;
                }
                writer.write_all(&buf[..n])?;
                done = done.saturating_add(n as u64);
                if !progress(&Progress {
                    files_done: 0,
                    files_total: 1,
                    bytes_done: done,
                    bytes_total,
                    current: current.clone(),
                }) {
                    return Err(ArchiveError::Cancelled);
                }
            }
            writer.finish()?;
            Ok(())
        })();
        match outcome {
            Ok(()) => match crate::writer::finalize_create_split(&partial, dest, opts.volume_size) {
                Ok(_) => Ok(()),
                Err(e) => {
                    let _ = fs::remove_file(&partial);
                    Err(e)
                }
            },
            Err(e) => {
                let _ = fs::remove_file(&partial);
                Err(e)
            }
        }
    }
}
