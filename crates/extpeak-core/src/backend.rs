use std::collections::HashSet;
use std::path::PathBuf;

use crate::entry::{
    ArchiveEntry, ConflictDecision, ConflictInfo, ExtractReport, Progress, TestReport,
};
use crate::error::Result;
use crate::format::ArchiveFormat;
use crate::password::Password;
use crate::security::BombLimits;

/// Opsi ekstraksi.
#[derive(Debug, Clone)]
pub struct ExtractOptions {
    pub dest_dir: PathBuf,
    /// None = semua entri; Some = hanya path arsip dalam set ini.
    pub selection: Option<HashSet<String>>,
    pub password: Option<Password>,
    pub bomb_limits: BombLimits,
    /// True sesudah user mengonfirmasi arsip mencurigakan.
    pub allow_suspicious: bool,
}

impl ExtractOptions {
    pub fn new(dest_dir: PathBuf) -> Self {
        ExtractOptions {
            dest_dir,
            selection: None,
            password: None,
            bomb_limits: BombLimits::default(),
            allow_suspicious: false,
        }
    }
}

/// Opsi pembuatan arsip.
#[derive(Debug, Clone)]
pub struct CreateOptions {
    /// 0 = tanpa kompresi, 1..=9 = level deflate/LZMA2.
    pub compression_level: u32,
    pub password: Option<Password>,
    /// 7Z: enkripsi header (nama file ikut tersembunyi).
    pub encrypt_header: bool,
    /// Belah arsip hasil menjadi volume `.001`, `.002`, … sebesar
    /// ini (byte). None = satu file utuh.
    pub volume_size: Option<u64>,
}

impl Default for CreateOptions {
    fn default() -> Self {
        CreateOptions {
            compression_level: 6,
            password: None,
            encrypt_header: false,
            volume_size: None,
        }
    }
}

/// Callback progress: kembalikan false untuk membatalkan operasi.
pub type ProgressFn<'a> = &'a mut dyn FnMut(&Progress) -> bool;
/// Callback konflik file.
pub type ConflictFn<'a> = &'a mut dyn FnMut(&ConflictInfo) -> ConflictDecision;

/// Satu backend per format. Semua operasi streaming: arsip tidak
/// pernah dimuat utuh ke RAM.
pub trait ArchiveBackend {
    fn format(&self) -> ArchiveFormat;

    fn list(
        &self,
        archive: &std::path::Path,
        password: Option<&Password>,
    ) -> Result<Vec<ArchiveEntry>>;

    fn extract(
        &self,
        archive: &std::path::Path,
        opts: &ExtractOptions,
        progress: ProgressFn<'_>,
        conflict: ConflictFn<'_>,
    ) -> Result<ExtractReport>;

    fn test(
        &self,
        archive: &std::path::Path,
        password: Option<&Password>,
        progress: ProgressFn<'_>,
    ) -> Result<TestReport>;

    fn create(
        &self,
        dest: &std::path::Path,
        sources: &[PathBuf],
        opts: &CreateOptions,
        progress: ProgressFn<'_>,
    ) -> Result<()>;
}

/// Backend untuk format terdeteksi.
pub fn backend_for(format: ArchiveFormat) -> Result<Box<dyn ArchiveBackend>> {
    match format {
        ArchiveFormat::Zip | ArchiveFormat::Jar | ArchiveFormat::Zipx => {
            Ok(Box::new(crate::zip_backend::ZipBackend))
        }
        ArchiveFormat::SevenZip => Ok(Box::new(crate::sevenz_backend::SevenZipBackend)),
        ArchiveFormat::Rar => Ok(Box::new(crate::rar_backend::RarBackend)),
        ArchiveFormat::Tar
        | ArchiveFormat::TarGz
        | ArchiveFormat::TarXz
        | ArchiveFormat::TarBz2
        | ArchiveFormat::TarZst => Ok(Box::new(crate::tar_backend::TarBackend::new(format))),
        ArchiveFormat::Gzip | ArchiveFormat::Xz | ArchiveFormat::Bzip2 | ArchiveFormat::Zstd => {
            Ok(Box::new(crate::tar_backend::StreamBackend::new(format)))
        }
        ArchiveFormat::Cab | ArchiveFormat::Arj | ArchiveFormat::Lzh | ArchiveFormat::UnixZ => {
            Ok(Box::new(crate::legacy_backend::LegacyBackend::new(format)))
        }
        ArchiveFormat::Iso => Ok(Box::new(crate::iso_backend::IsoBackend)),
        ArchiveFormat::Uue | ArchiveFormat::Lzip => {
            Ok(Box::new(crate::stream2_backend::Stream2Backend::new(format)))
        }
    }
}
