//! Backend ISO 9660 (hadris-iso, pure Rust): lihat isi dan ekstrak.
//! ISO tidak dibuat ExtPeak.

use std::collections::HashSet;
use std::io::{self, BufReader, Read};
use std::path::{Path, PathBuf};

use hadris_iso::read::{DirEntry, FileChunkIterator, IsoImage};

use crate::backend::{ArchiveBackend, ConflictFn, CreateOptions, ExtractOptions, ProgressFn};
use crate::entry::{ArchiveEntry, ExtractReport, Progress, SkippedEntry, TestReport};
use crate::error::{ArchiveError, Result};
use crate::format::ArchiveFormat;
use crate::password::Password;
use crate::security;
use crate::volumes::VolumeReader;
use crate::writer::{saturating_total, ExtractSession};

pub struct IsoBackend;

type Image = IsoImage<BufReader<VolumeReader>>;

fn open_image(archive: &Path) -> Result<Image> {
    let reader = VolumeReader::open(archive)?;
    IsoImage::open(BufReader::new(reader)).map_err(|e| ArchiveError::InvalidArchive(e.to_string()))
}

fn clean_name(raw: &str) -> String {
    let mut name = raw.trim_end_matches('\0').to_string();
    // Buang sufiks versi ISO9660 ";1".
    if let Some(pos) = name.rfind(';') {
        if name[pos + 1..].chars().all(|c| c.is_ascii_digit()) && pos + 1 < name.len() {
            name.truncate(pos);
        }
    }
    name
}

struct Walked {
    entry: ArchiveEntry,
    dir_entry: DirEntry,
}

fn walk(image: &Image) -> Result<Vec<Walked>> {
    fn recurse(
        image: &Image,
        dir: hadris_iso::read::IsoDir<'_, BufReader<VolumeReader>>,
        prefix: &str,
        out: &mut Vec<Walked>,
        depth: usize,
        visited: &mut HashSet<usize>,
    ) -> Result<()> {
        if depth > 32 {
            return Err(ArchiveError::InvalidArchive(
                "struktur folder ISO terlalu dalam".into(),
            ));
        }
        if out.len() > 1_000_000 {
            return Err(ArchiveError::InvalidArchive(
                "jumlah entri ISO melebihi batas".into(),
            ));
        }
        for item in dir.entries() {
            let dir_entry = item.map_err(|e| ArchiveError::InvalidArchive(e.to_string()))?;
            if dir_entry.is_special() {
                continue;
            }
            let name = clean_name(&dir_entry.display_name());
            if name.is_empty() || name == "." || name == ".." {
                continue;
            }
            let path = if prefix.is_empty() {
                name.clone()
            } else {
                format!("{prefix}/{name}")
            };
            let is_dir = dir_entry.is_directory();
            out.push(Walked {
                entry: ArchiveEntry {
                    unsafe_path: security::validate_entry_path(&path).is_err(),
                    path: path.clone(),
                    is_dir,
                    size: if is_dir { 0 } else { dir_entry.total_size() },
                    compressed_size: Some(dir_entry.total_size()),
                    modified: None,
                    crc32: None,
                    encrypted: false,
                    method: "ISO 9660".to_string(),
                },
                dir_entry: dir_entry.clone(),
            });
            if is_dir {
                // Siklus extent folder (ISO rekayasa/korup) ditolak:
                // satu sektor folder hanya boleh diekspansi sekali.
                if let Some(sector) = dir_entry.extents().next().map(|e| e.sector.0) {
                    if !visited.insert(sector) {
                        return Err(ArchiveError::InvalidArchive(
                            "siklus folder ISO terdeteksi".into(),
                        ));
                    }
                }
                let dir_ref = dir_entry
                    .as_dir_ref(image)
                    .map_err(|e| ArchiveError::InvalidArchive(e.to_string()))?;
                recurse(image, image.open_dir(dir_ref), &path, out, depth + 1, visited)?;
            }
        }
        Ok(())
    }
    let mut out = Vec::new();
    let mut visited = HashSet::new();
    let root = image.root_dir();
    recurse(image, root.iter(image), "", &mut out, 0, &mut visited)?;
    Ok(out)
}

/// Adapter Read di atas iterator chunk ISO.
struct ChunkReader<'a> {
    iter: FileChunkIterator<'a, BufReader<VolumeReader>, 65536>,
    buf: Vec<u8>,
    pos: usize,
}

impl Read for ChunkReader<'_> {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        if self.pos >= self.buf.len() {
            match self.iter.next_chunk().map_err(io::Error::other)? {
                Some(chunk) => {
                    self.buf = chunk;
                    self.pos = 0;
                }
                None => return Ok(0),
            }
        }
        let n = (self.buf.len() - self.pos).min(out.len());
        out[..n].copy_from_slice(&self.buf[self.pos..self.pos + n]);
        self.pos += n;
        Ok(n)
    }
}

impl ArchiveBackend for IsoBackend {
    fn format(&self) -> ArchiveFormat {
        ArchiveFormat::Iso
    }

    fn list(&self, archive: &Path, _password: Option<&Password>) -> Result<Vec<ArchiveEntry>> {
        let image = open_image(archive)?;
        Ok(walk(&image)?.into_iter().map(|w| w.entry).collect())
    }

    fn extract(
        &self,
        archive: &Path,
        opts: &ExtractOptions,
        progress: ProgressFn<'_>,
        conflict: ConflictFn<'_>,
    ) -> Result<ExtractReport> {
        let image = open_image(archive)?;
        let walked = walk(&image)?;
        let selected: Vec<&Walked> = walked
            .iter()
            .filter(|w| opts.selection.as_ref().is_none_or(|s| s.contains(&w.entry.path)))
            .collect();
        if !opts.allow_suspicious {
            let archive_size = std::fs::metadata(archive).map(|m| m.len()).unwrap_or(0);
            let owned: Vec<ArchiveEntry> = selected.iter().map(|w| w.entry.clone()).collect();
            security::check_bomb(&owned, archive_size, &opts.bomb_limits)?;
        }
        let bytes_total = saturating_total(selected.iter().map(|w| &w.entry));
        let mut session = ExtractSession::new(archive, opts, selected.len(), bytes_total)?;
        for (i, w) in selected.iter().enumerate() {
            if w.entry.is_dir {
                let mut empty: &[u8] = &[];
                session.extract_entry(&w.entry, i + 1, &mut empty, progress, conflict)?;
                continue;
            }
            let iter = match image.read_file_chunked::<65536>(&w.dir_entry) {
                Ok(iter) => iter,
                Err(e) => {
                    session.skip_entry(&w.entry, None, e.to_string());
                    continue;
                }
            };
            let mut reader = ChunkReader {
                iter,
                buf: Vec::new(),
                pos: 0,
            };
            session.extract_entry(&w.entry, i + 1, &mut reader, progress, conflict)?;
        }
        Ok(session.report)
    }

    fn test(
        &self,
        archive: &Path,
        _password: Option<&Password>,
        progress: ProgressFn<'_>,
    ) -> Result<TestReport> {
        let image = open_image(archive)?;
        let walked = walk(&image)?;
        let bytes_total = saturating_total(walked.iter().map(|w| &w.entry));
        let mut report = TestReport::default();
        let mut bytes_done = 0u64;
        for (i, w) in walked.iter().enumerate() {
            if !progress(&Progress {
                files_done: i,
                files_total: walked.len(),
                bytes_done,
                bytes_total,
                current: w.entry.path.clone(),
            }) {
                return Err(ArchiveError::Cancelled);
            }
            if w.entry.is_dir {
                continue;
            }
            let iter = match image.read_file_chunked::<65536>(&w.dir_entry) {
                Ok(iter) => iter,
                Err(e) => {
                    report.failures.push(SkippedEntry {
                        path: w.entry.path.clone(),
                        reason: e.to_string(),
                    });
                    continue;
                }
            };
            let mut reader = ChunkReader {
                iter,
                buf: Vec::new(),
                pos: 0,
            };
            match io::copy(&mut reader, &mut io::sink()) {
                Ok(n) => {
                    bytes_done = bytes_done.saturating_add(n);
                    report.tested += 1;
                }
                Err(e) => report.failures.push(SkippedEntry {
                    path: w.entry.path.clone(),
                    reason: e.to_string(),
                }),
            }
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
        Err(ArchiveError::Unsupported(
            "ExtPeak tidak membuat image ISO".into(),
        ))
    }
}
