//! extpeak-core: logika arsip ExtPeak tanpa GUI.
//! Semua format berada di balik trait [`ArchiveBackend`];
//! keamanan ekstraksi terpusat di [`security`].

pub mod backend;
pub mod entry;
pub mod error;
pub mod format;
pub mod hash;
pub mod iso_backend;
pub mod legacy_backend;
pub mod password;
pub mod rar_backend;
pub mod security;
pub mod sevenz_backend;
pub mod smart;
pub mod stream2_backend;
pub mod tar_backend;
pub mod volumes;
pub mod writer;
pub mod zip_backend;

pub use backend::{
    backend_for, ArchiveBackend, ConflictFn, CreateOptions, ExtractOptions, ProgressFn,
};
pub use entry::{
    ArchiveEntry, ConflictDecision, ConflictInfo, ExtractReport, Progress, SkippedEntry, TestReport,
};
pub use error::{ArchiveError, Result};
pub use format::{detect_format, detect_format_bytes, ArchiveFormat};
pub use hash::{hash_file, hash_reader, HashAlgorithm, HashResult};
pub use password::Password;
pub use smart::smart_dest;
pub use zip_backend::ZipBackend;
