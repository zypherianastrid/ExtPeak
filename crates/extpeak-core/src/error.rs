use std::io;

/// Error terpusat extpeak-core. Semua kegagalan dari data arsip
/// (arsip rusak, password salah, path berbahaya) kembali sebagai
/// varian ini — tidak pernah panic.
#[derive(Debug, thiserror::Error)]
pub enum ArchiveError {
    #[error("kesalahan I/O: {0}")]
    Io(#[from] io::Error),

    #[error("arsip tidak valid: {0}")]
    InvalidArchive(String),

    #[error("tidak didukung: {0}")]
    Unsupported(String),

    #[error("arsip membutuhkan password")]
    PasswordRequired,

    #[error("password salah")]
    WrongPassword,

    #[error("path entri tidak aman: {0}")]
    UnsafePath(String),

    #[error("arsip mencurigakan (kemungkinan zip bomb): {0}")]
    ZipBomb(String),

    #[error("operasi dibatalkan")]
    Cancelled,
}

pub type Result<T> = std::result::Result<T, ArchiveError>;
