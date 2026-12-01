use std::fs::File;
use std::io::Read;
use std::path::Path;

use crate::error::{ArchiveError, Result};

/// Format arsip yang dikenali ExtPeak.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArchiveFormat {
    Zip,
    SevenZip,
    Rar,
    Tar,
    TarGz,
    TarXz,
    TarBz2,
    TarZst,
    Gzip,
    Xz,
    Bzip2,
    Zstd,
    Cab,
    Arj,
    Lzh,
    UnixZ,
    Iso,
    Jar,
    Uue,
    Lzip,
    Zipx,
}

impl ArchiveFormat {
    pub fn name(self) -> &'static str {
        match self {
            ArchiveFormat::Zip => "ZIP",
            ArchiveFormat::SevenZip => "7Z",
            ArchiveFormat::Rar => "RAR",
            ArchiveFormat::Tar => "TAR",
            ArchiveFormat::TarGz => "TAR.GZ",
            ArchiveFormat::TarXz => "TAR.XZ",
            ArchiveFormat::TarBz2 => "TAR.BZ2",
            ArchiveFormat::TarZst => "TAR.ZST",
            ArchiveFormat::Gzip => "GZ",
            ArchiveFormat::Xz => "XZ",
            ArchiveFormat::Bzip2 => "BZ2",
            ArchiveFormat::Zstd => "ZST",
            ArchiveFormat::Cab => "CAB",
            ArchiveFormat::Arj => "ARJ",
            ArchiveFormat::Lzh => "LZH",
            ArchiveFormat::UnixZ => "Z",
            ArchiveFormat::Iso => "ISO",
            ArchiveFormat::Jar => "JAR",
            ArchiveFormat::Uue => "UUE",
            ArchiveFormat::Lzip => "LZIP",
            ArchiveFormat::Zipx => "ZIPX",
        }
    }

    /// Format yang boleh dibuat ExtPeak. RAR dibuat sebagai RAR5
    /// (fitur write rars, diaktifkan permintaan user 2026-12-01).
    /// Stream tunggal (GZ/XZ/BZ2/ZST/LZIP) dibuat dari tepat satu file.
    pub fn can_create(self) -> bool {
        matches!(
            self,
            ArchiveFormat::Zip
                | ArchiveFormat::Rar
                | ArchiveFormat::SevenZip
                | ArchiveFormat::Tar
                | ArchiveFormat::TarGz
                | ArchiveFormat::TarXz
                | ArchiveFormat::TarBz2
                | ArchiveFormat::TarZst
                | ArchiveFormat::Gzip
                | ArchiveFormat::Xz
                | ArchiveFormat::Bzip2
                | ArchiveFormat::Zstd
                | ArchiveFormat::Lzip
        )
    }
}

fn starts_with(bytes: &[u8], magic: &[u8]) -> bool {
    bytes.len() >= magic.len() && &bytes[..magic.len()] == magic
}

fn tar_variant_from_hint(path: &Path, plain: ArchiveFormat) -> ArchiveFormat {
    let mut name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    // Volume pertama multi-volume: "uji.tar.gz.001" -> "uji.tar.gz".
    if let Some(dot) = name.rfind('.') {
        let ext = &name[dot + 1..];
        if ext.len() == 3 && ext.chars().all(|c| c.is_ascii_digit()) {
            name.truncate(dot);
        }
    }
    let is_tar = name.ends_with(".tar.gz")
        || name.ends_with(".tgz")
        || name.ends_with(".tar.xz")
        || name.ends_with(".txz")
        || name.ends_with(".tar.bz2")
        || name.ends_with(".tbz2")
        || name.ends_with(".tar.zst")
        || name.ends_with(".tzst");
    if !is_tar {
        return plain;
    }
    match plain {
        ArchiveFormat::Gzip => ArchiveFormat::TarGz,
        ArchiveFormat::Xz => ArchiveFormat::TarXz,
        ArchiveFormat::Bzip2 => ArchiveFormat::TarBz2,
        ArchiveFormat::Zstd => ArchiveFormat::TarZst,
        other => other,
    }
}

/// Deteksi format dari magic bytes. `path_hint` hanya dipakai untuk
/// membedakan stream tunggal (mis. GZ) dari TAR terkompresi (TAR.GZ);
/// magic bytes selalu menang atas ekstensi.
pub fn detect_format_bytes(bytes: &[u8], path_hint: Option<&Path>) -> Option<ArchiveFormat> {
    // ZIP: local file header, empty archive, spanned archive.
    if starts_with(bytes, &[0x50, 0x4B, 0x03, 0x04])
        || starts_with(bytes, &[0x50, 0x4B, 0x05, 0x06])
        || starts_with(bytes, &[0x50, 0x4B, 0x07, 0x08])
    {
        // JAR/ZIPX adalah kontainer ZIP; ekstensi menjadi hint nama.
        if let Some(path) = path_hint {
            let name = path
                .file_name()
                .map(|n| n.to_string_lossy().to_lowercase())
                .unwrap_or_default();
            if name.ends_with(".jar") {
                return Some(ArchiveFormat::Jar);
            }
            if name.ends_with(".zipx") {
                return Some(ArchiveFormat::Zipx);
            }
        }
        return Some(ArchiveFormat::Zip);
    }
    if starts_with(bytes, &[0x37, 0x7A, 0xBC, 0xAF, 0x27, 0x1C]) {
        return Some(ArchiveFormat::SevenZip);
    }
    // RAR4: 52 61 72 21 1A 07 00 ; RAR5: ... 07 01 00
    if starts_with(bytes, &[0x52, 0x61, 0x72, 0x21, 0x1A, 0x07, 0x00])
        || starts_with(bytes, &[0x52, 0x61, 0x72, 0x21, 0x1A, 0x07, 0x01, 0x00])
    {
        return Some(ArchiveFormat::Rar);
    }
    // TAR: "ustar" pada offset 257 (POSIX ustar / GNU tar).
    if bytes.len() >= 263 && (&bytes[257..262] == b"ustar") {
        return Some(ArchiveFormat::Tar);
    }
    let plain = if starts_with(bytes, &[0x1F, 0x8B]) {
        Some(ArchiveFormat::Gzip)
    } else if starts_with(bytes, &[0xFD, 0x37, 0x7A, 0x58, 0x5A, 0x00]) {
        Some(ArchiveFormat::Xz)
    } else if starts_with(bytes, b"BZh") {
        Some(ArchiveFormat::Bzip2)
    } else if starts_with(bytes, &[0x28, 0xB5, 0x2F, 0xFD]) {
        Some(ArchiveFormat::Zstd)
    } else {
        None
    };
    if let Some(plain) = plain {
        return Some(match path_hint {
            Some(path) => tar_variant_from_hint(path, plain),
            None => plain,
        });
    }
    // Magic lemah (2-4 byte / offset jauh) diperiksa terakhir agar
    // tidak menimpa magic kuat ZIP/7Z/RAR/TAR/stream di atas.
    // CAB: "MSCF" + field reserved nol.
    if starts_with(bytes, b"MSCF") && bytes.len() >= 8 && bytes[4..8] == [0, 0, 0, 0] {
        return Some(ArchiveFormat::Cab);
    }
    // ARJ: 60 EA.
    if starts_with(bytes, &[0x60, 0xEA]) {
        return Some(ArchiveFormat::Arj);
    }
    // LHA/LZH: metode "-lh?-"/"-lz?-"/"-pm?-" pada offset 2.
    if bytes.len() >= 7
        && bytes[2] == b'-'
        && bytes[6] == b'-'
        && (&bytes[3..5] == b"lh" || &bytes[3..5] == b"lz" || &bytes[3..5] == b"pm")
    {
        return Some(ArchiveFormat::Lzh);
    }
    // Unix compress (.Z): 1F 9D.
    if starts_with(bytes, &[0x1F, 0x9D]) {
        return Some(ArchiveFormat::UnixZ);
    }
    // LZIP: "LZIP".
    if starts_with(bytes, b"LZIP") {
        return Some(ArchiveFormat::Lzip);
    }
    // ISO 9660: tipe volume 1 + "CD001" + versi 1 pada sektor 16.
    if bytes.len() >= 32775
        && bytes[32768] == 1
        && &bytes[32769..32774] == b"CD001"
        && bytes[32774] == 1
    {
        return Some(ArchiveFormat::Iso);
    }
    // UUE: baris pertama "begin <mode> <nama>".
    if starts_with(bytes, b"begin ") {
        return Some(ArchiveFormat::Uue);
    }
    None
}

/// Deteksi format file di disk: baca 40000 byte pertama, cocokkan magic bytes.
/// Offset tanda tangan arsip di dalam file SFX (.exe MZ), bila ada.
/// Memindai seluruh file per chunk 64 KiB dengan overlap tanda tangan.
pub fn sfx_offset(path: &Path, format: ArchiveFormat) -> Option<u64> {
    let sig: &[u8] = match format {
        ArchiveFormat::SevenZip => &[0x37, 0x7A, 0xBC, 0xAF, 0x27, 0x1C],
        ArchiveFormat::Rar => &[0x52, 0x61, 0x72, 0x21, 0x1A, 0x07],
        ArchiveFormat::Zip | ArchiveFormat::Jar | ArchiveFormat::Zipx => &[0x50, 0x4B, 0x03, 0x04],
        _ => return None,
    };
    let mut file = File::open(path).ok()?;
    let mut head = [0u8; 2];
    file.read_exact(&mut head).ok()?;
    if &head != b"MZ" {
        return None;
    }
    use std::io::Seek;
    file.seek(std::io::SeekFrom::Start(0)).ok()?;
    let mut buf = vec![0u8; 65536 + 8];
    let mut base: u64 = 0;
    let mut carry = 0usize;
    loop {
        let n = file.read(&mut buf[carry..]).ok()?;
        if n == 0 {
            return None;
        }
        let filled = carry + n;
        if filled >= sig.len() {
            for i in 0..=filled - sig.len() {
                if &buf[i..i + sig.len()] == sig {
                    return Some(base + i as u64);
                }
            }
        }
        carry = (sig.len() - 1).min(filled);
        buf.copy_within(filled - carry..filled, 0);
        base += (filled - carry) as u64;
    }
}

pub fn detect_format(path: &Path) -> Result<ArchiveFormat> {
    let mut file = File::open(path)?;
    let mut buf = [0u8; 40000];
    let mut filled = 0usize;
    while filled < buf.len() {
        let n = file.read(&mut buf[filled..])?;
        if n == 0 {
            break;
        }
        filled += n;
    }
    if let Some(f) = detect_format_bytes(&buf[..filled], Some(path)) {
        return Ok(f);
    }
    // SFX: file .exe MZ dengan arsip tertanam.
    if filled >= 2 && &buf[..2] == b"MZ" {
        let mut best: Option<(u64, ArchiveFormat)> = None;
        for f in [
            ArchiveFormat::SevenZip,
            ArchiveFormat::Rar,
            ArchiveFormat::Zip,
        ] {
            if let Some(off) = sfx_offset(path, f) {
                if best.is_none_or(|(b, _)| off < b) {
                    best = Some((off, f));
                }
            }
        }
        if let Some((_, f)) = best {
            return Ok(f);
        }
    }
    Err(ArchiveError::InvalidArchive(format!(
        "format tidak dikenali dari magic bytes: {}",
        path.display()
    )))
}
