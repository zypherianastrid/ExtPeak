//! Perhitungan hash file (fitur NanaZip/7-Zip `h`).
//! Semua algoritma pure Rust (RustCrypto), streaming per chunk.

use std::fs::File;
use std::io::Read;
use std::path::Path;

use blake2::{Blake2b512, Digest as _};
use md5::Md5;
use sha1::Sha1;
use sha2::{Sha256, Sha512};

use crate::error::Result;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HashAlgorithm {
    Crc32,
    Md5,
    Sha1,
    Sha256,
    Sha512,
    Blake2b,
}

impl HashAlgorithm {
    pub fn name(self) -> &'static str {
        match self {
            HashAlgorithm::Crc32 => "CRC32",
            HashAlgorithm::Md5 => "MD5",
            HashAlgorithm::Sha1 => "SHA-1",
            HashAlgorithm::Sha256 => "SHA-256",
            HashAlgorithm::Sha512 => "SHA-512",
            HashAlgorithm::Blake2b => "BLAKE2b",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        match text.trim().to_ascii_lowercase().as_str() {
            "crc32" => Some(HashAlgorithm::Crc32),
            "md5" => Some(HashAlgorithm::Md5),
            "sha1" | "sha-1" => Some(HashAlgorithm::Sha1),
            "sha256" | "sha-256" => Some(HashAlgorithm::Sha256),
            "sha512" | "sha-512" => Some(HashAlgorithm::Sha512),
            "blake2b" | "blake2b512" => Some(HashAlgorithm::Blake2b),
            _ => None,
        }
    }

    pub fn all() -> [HashAlgorithm; 6] {
        [
            HashAlgorithm::Crc32,
            HashAlgorithm::Md5,
            HashAlgorithm::Sha1,
            HashAlgorithm::Sha256,
            HashAlgorithm::Sha512,
            HashAlgorithm::Blake2b,
        ]
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HashResult {
    pub algorithm: HashAlgorithm,
    pub hex: String,
}

const CRC_TABLE: [u32; 256] = {
    let mut table = [0u32; 256];
    let mut i = 0usize;
    while i < 256 {
        let mut crc = i as u32;
        let mut bit = 0;
        while bit < 8 {
            crc = if crc & 1 != 0 {
                0xEDB8_8320 ^ (crc >> 1)
            } else {
                crc >> 1
            };
            bit += 1;
        }
        table[i] = crc;
        i += 1;
    }
    table
};

fn to_hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push_str(&format!("{byte:02x}"));
    }
    out
}

struct Hashers {
    crc: Option<u32>,
    md5: Option<Md5>,
    sha1: Option<Sha1>,
    sha256: Option<Sha256>,
    sha512: Option<Sha512>,
    blake2b: Option<Blake2b512>,
}

impl Hashers {
    fn new(algos: &[HashAlgorithm]) -> Self {
        let want = |a: HashAlgorithm| algos.contains(&a);
        Hashers {
            crc: want(HashAlgorithm::Crc32).then_some(!0u32),
            md5: want(HashAlgorithm::Md5).then(Md5::new),
            sha1: want(HashAlgorithm::Sha1).then(Sha1::new),
            sha256: want(HashAlgorithm::Sha256).then(Sha256::new),
            sha512: want(HashAlgorithm::Sha512).then(Sha512::new),
            blake2b: want(HashAlgorithm::Blake2b).then(Blake2b512::new),
        }
    }

    fn update(&mut self, chunk: &[u8]) {
        if let Some(crc) = &mut self.crc {
            for byte in chunk {
                let index = ((*crc ^ u32::from(*byte)) & 0xFF) as usize;
                *crc = CRC_TABLE[index] ^ (*crc >> 8);
            }
        }
        if let Some(h) = &mut self.md5 {
            h.update(chunk);
        }
        if let Some(h) = &mut self.sha1 {
            h.update(chunk);
        }
        if let Some(h) = &mut self.sha256 {
            h.update(chunk);
        }
        if let Some(h) = &mut self.sha512 {
            h.update(chunk);
        }
        if let Some(h) = &mut self.blake2b {
            h.update(chunk);
        }
    }

    fn finish(self, algos: &[HashAlgorithm]) -> Vec<HashResult> {
        algos
            .iter()
            .map(|algo| {
                let hex = match algo {
                    HashAlgorithm::Crc32 => {
                        format!("{:08x}", !self.crc.unwrap_or(0))
                    }
                    HashAlgorithm::Md5 => self
                        .md5
                        .as_ref()
                        .map(|h| to_hex(&h.clone().finalize()))
                        .unwrap_or_default(),
                    HashAlgorithm::Sha1 => self
                        .sha1
                        .as_ref()
                        .map(|h| to_hex(&h.clone().finalize()))
                        .unwrap_or_default(),
                    HashAlgorithm::Sha256 => self
                        .sha256
                        .as_ref()
                        .map(|h| to_hex(&h.clone().finalize()))
                        .unwrap_or_default(),
                    HashAlgorithm::Sha512 => self
                        .sha512
                        .as_ref()
                        .map(|h| to_hex(&h.clone().finalize()))
                        .unwrap_or_default(),
                    HashAlgorithm::Blake2b => self
                        .blake2b
                        .as_ref()
                        .map(|h| to_hex(&h.clone().finalize()))
                        .unwrap_or_default(),
                };
                HashResult {
                    algorithm: *algo,
                    hex,
                }
            })
            .collect()
    }
}

/// Hash stream apa pun secara streaming (tidak memuat utuh ke RAM).
pub fn hash_reader<R: Read>(mut reader: R, algos: &[HashAlgorithm]) -> Result<Vec<HashResult>> {
    let mut hashers = Hashers::new(algos);
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        let n = reader.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hashers.update(&buf[..n]);
    }
    Ok(hashers.finish(algos))
}

/// Hash satu file di disk.
pub fn hash_file(path: &Path, algos: &[HashAlgorithm]) -> Result<Vec<HashResult>> {
    hash_reader(File::open(path)?, algos)
}
