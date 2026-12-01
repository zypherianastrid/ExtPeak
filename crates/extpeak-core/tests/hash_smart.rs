//! Test Fase 8: hash + Smart Extraction.
use std::path::{Path, PathBuf};

use extpeak_core::{hash_reader, smart_dest, ArchiveEntry, HashAlgorithm};

fn entry(path: &str, is_dir: bool) -> ArchiveEntry {
    ArchiveEntry {
        path: path.into(),
        is_dir,
        size: 0,
        compressed_size: None,
        modified: None,
        crc32: None,
        encrypted: false,
        method: "uji".into(),
        unsafe_path: false,
    }
}

#[test]
fn hash_abc_vectors() {
    let results = hash_reader(&b"abc"[..], &HashAlgorithm::all()).expect("hash");
    let get = |algo: HashAlgorithm| {
        results
            .iter()
            .find(|r| r.algorithm == algo)
            .expect("hasil")
            .hex
            .clone()
    };
    assert_eq!(get(HashAlgorithm::Crc32), "352441c2");
    assert_eq!(get(HashAlgorithm::Md5), "900150983cd24fb0d6963f7d28e17f72");
    assert_eq!(
        get(HashAlgorithm::Sha1),
        "a9993e364706816aba3e25717850c26c9cd0d89d"
    );
    assert_eq!(
        get(HashAlgorithm::Sha256),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    assert_eq!(
        get(HashAlgorithm::Sha512),
        "ddaf35a193617abacc417349ae20413112e6fa4e89a97ea20a9eeee64b55d39a2192992a274fc1a836ba3c23a3feebbd454d4423643ce80e2a9ac94fa54ca49f"
    );
    assert_eq!(
        get(HashAlgorithm::Blake2b),
        "ba80a53f981c4d0d6a2797b69f12f6e94c212f14685ac4b74b12bb6fdbffa2d17d87c5392aab792dc252d5de4533cc9518d38aa8dbf1925ab92386edd4009923"
    );
}

#[test]
fn hash_empty_and_parse() {
    let results = hash_reader(&b""[..], &[HashAlgorithm::Sha256]).expect("hash");
    assert_eq!(
        results[0].hex,
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    );
    assert_eq!(HashAlgorithm::parse("SHA-256"), Some(HashAlgorithm::Sha256));
    assert_eq!(HashAlgorithm::parse("tidak-ada"), None);
}

#[test]
fn smart_dest_single_root_folder_extracts_direct() {
    let base = PathBuf::from("/tmp/dasar");
    let entries = vec![
        entry("proyek/src/main.rs", false),
        entry("proyek/README.md", false),
    ];
    assert_eq!(smart_dest(&base, "arsip", &entries), base);
}

#[test]
fn smart_dest_single_file_extracts_direct() {
    let base = PathBuf::from("/tmp/dasar");
    let entries = vec![entry("data.txt", false)];
    assert_eq!(smart_dest(&base, "arsip", &entries), base);
}

#[test]
fn smart_dest_multi_root_uses_archive_folder() {
    let base = PathBuf::from("/tmp/dasar");
    let entries = vec![entry("a.txt", false), entry("b/c.txt", false)];
    assert_eq!(smart_dest(&base, "arsip", &entries), base.join("arsip"));
    assert_eq!(smart_dest(&base, "arsip", &[]), base.join("arsip"));
}

#[test]
fn smart_dest_sanitizes_stem() {
    let base = Path::new("/tmp/dasar");
    let entries = vec![entry("a.txt", false), entry("b.txt", false)];
    assert_eq!(smart_dest(base, "../jahat", &entries), base.join("jahat"));
    assert_eq!(smart_dest(base, "..", &entries), base.join("arsip"));
}
