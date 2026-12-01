use extpeak_core::{detect_format_bytes, ArchiveFormat};

#[test]
fn detects_zip_local_header() {
    let bytes = [0x50, 0x4B, 0x03, 0x04, 0, 0, 0, 0];
    assert_eq!(detect_format_bytes(&bytes, None), Some(ArchiveFormat::Zip));
}

#[test]
fn detects_empty_zip() {
    let bytes = [0x50, 0x4B, 0x05, 0x06, 0, 0, 0, 0];
    assert_eq!(detect_format_bytes(&bytes, None), Some(ArchiveFormat::Zip));
}

#[test]
fn detects_7z() {
    let bytes = [0x37, 0x7A, 0xBC, 0xAF, 0x27, 0x1C, 0, 4];
    assert_eq!(
        detect_format_bytes(&bytes, None),
        Some(ArchiveFormat::SevenZip)
    );
}

#[test]
fn detects_rar4_and_rar5() {
    let rar4 = [0x52, 0x61, 0x72, 0x21, 0x1A, 0x07, 0x00];
    let rar5 = [0x52, 0x61, 0x72, 0x21, 0x1A, 0x07, 0x01, 0x00];
    assert_eq!(detect_format_bytes(&rar4, None), Some(ArchiveFormat::Rar));
    assert_eq!(detect_format_bytes(&rar5, None), Some(ArchiveFormat::Rar));
}

#[test]
fn detects_single_stream_codecs() {
    assert_eq!(
        detect_format_bytes(&[0x1F, 0x8B, 8, 0], None),
        Some(ArchiveFormat::Gzip)
    );
    assert_eq!(
        detect_format_bytes(&[0xFD, 0x37, 0x7A, 0x58, 0x5A, 0x00], None),
        Some(ArchiveFormat::Xz)
    );
    assert_eq!(
        detect_format_bytes(b"BZh9", None),
        Some(ArchiveFormat::Bzip2)
    );
    assert_eq!(
        detect_format_bytes(&[0x28, 0xB5, 0x2F, 0xFD], None),
        Some(ArchiveFormat::Zstd)
    );
}

#[test]
fn detects_tar_ustar() {
    let mut bytes = vec![0u8; 512];
    bytes[257..263].copy_from_slice(b"ustar\0");
    assert_eq!(detect_format_bytes(&bytes, None), Some(ArchiveFormat::Tar));
}

#[test]
fn gzip_with_tar_hint_is_tar_gz() {
    let bytes = [0x1F, 0x8B, 8, 0];
    let hint = std::path::Path::new("backup.tar.gz");
    assert_eq!(
        detect_format_bytes(&bytes, Some(hint)),
        Some(ArchiveFormat::TarGz)
    );
    let hint2 = std::path::Path::new("data.tgz");
    assert_eq!(
        detect_format_bytes(&bytes, Some(hint2)),
        Some(ArchiveFormat::TarGz)
    );
}

#[test]
fn unknown_bytes_are_none() {
    assert_eq!(detect_format_bytes(b"halo dunia", None), None);
    assert_eq!(detect_format_bytes(&[], None), None);
}

#[test]
fn create_capability_matches_spec() {
    assert!(ArchiveFormat::Zip.can_create());
    assert!(ArchiveFormat::SevenZip.can_create());
    assert!(ArchiveFormat::TarGz.can_create());
    assert!(ArchiveFormat::Rar.can_create());
    assert!(ArchiveFormat::Lzip.can_create());
    assert!(!ArchiveFormat::Cab.can_create());
    assert!(!ArchiveFormat::Iso.can_create());
    assert!(ArchiveFormat::TarZst.can_create());
    assert!(ArchiveFormat::Gzip.can_create());
    assert!(ArchiveFormat::Xz.can_create());
    assert!(ArchiveFormat::Bzip2.can_create());
    assert!(ArchiveFormat::Zstd.can_create());
}
