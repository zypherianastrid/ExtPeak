//! Test backend 7Z Fase 3.
use std::fs;
use std::io::Cursor;
use std::path::{Path, PathBuf};

use extpeak_core::{
    backend_for, ArchiveError, ArchiveFormat, ConflictDecision, ExtractOptions, Password,
};
use sevenz_rust2::{ArchiveEntry as SzEntry, ArchiveWriter as SevenZWriter};

fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("extpeak-7z-{tag}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("buat temp");
    dir
}

fn make_7z(password: Option<&str>, encrypt_header: bool) -> Vec<u8> {
    let mut writer = SevenZWriter::new(Cursor::new(Vec::new())).expect("writer");
    if let Some(pw) = password {
        writer.set_content_methods(vec![
            sevenz_rust2::EncoderConfiguration::new(sevenz_rust2::EncoderMethod::LZMA2),
            sevenz_rust2::EncoderConfiguration::new(sevenz_rust2::EncoderMethod::AES256_SHA256)
                .with_options(
                    sevenz_rust2::encoder_options::AesEncoderOptions::new(
                        sevenz_rust2::Password::from(pw),
                    )
                    .into(),
                ),
        ]);
        writer.set_encrypt_header(encrypt_header);
    }
    writer
        .push_archive_entry(SzEntry::new_file("src/main.rs"), Some(&b"fn main() {}"[..]))
        .expect("push main");
    writer
        .push_archive_entry(SzEntry::new_file("README.md"), Some(&b"# halo"[..]))
        .expect("push readme");
    writer.finish().expect("finish").into_inner()
}

fn write_archive(dir: &Path, bytes: &[u8]) -> PathBuf {
    let path = dir.join("uji.7z");
    fs::write(&path, bytes).expect("tulis arsip");
    path
}

#[test]
fn sevenz_list_extract_test() {
    let dir = temp_dir("basic");
    let archive = write_archive(&dir, &make_7z(None, false));
    let backend = backend_for(ArchiveFormat::SevenZip).expect("backend");
    let entries = backend.list(&archive, None).expect("list");
    assert_eq!(entries.len(), 2);
    assert!(entries
        .iter()
        .any(|e| e.path == "src/main.rs" && e.size == 12));

    let dest = dir.join("out");
    let report = backend
        .extract(
            &archive,
            &ExtractOptions::new(dest.clone()),
            &mut |_| true,
            &mut |_| ConflictDecision::Overwrite,
        )
        .expect("extract");
    assert_eq!(report.extracted, 2);
    assert_eq!(
        fs::read(dest.join("src/main.rs")).expect("baca"),
        b"fn main() {}"
    );

    let test = backend.test(&archive, None, &mut |_| true).expect("test");
    assert_eq!(test.tested, 2);
    assert!(test.failures.is_empty());
}

#[test]
fn sevenz_password_flows() {
    let dir = temp_dir("password");
    let archive = write_archive(&dir, &make_7z(Some("rahasia"), false));
    let backend = backend_for(ArchiveFormat::SevenZip).expect("backend");
    let dest = dir.join("out");

    let err = backend.extract(
        &archive,
        &ExtractOptions::new(dest.clone()),
        &mut |_| true,
        &mut |_| ConflictDecision::Overwrite,
    );
    assert!(matches!(err, Err(ArchiveError::PasswordRequired)));

    let mut wrong = ExtractOptions::new(dest.clone());
    wrong.password = Some(Password::new("salah"));
    let err = backend.extract(&archive, &wrong, &mut |_| true, &mut |_| {
        ConflictDecision::Overwrite
    });
    assert!(matches!(err, Err(ArchiveError::WrongPassword)));

    let mut good = ExtractOptions::new(dest.clone());
    good.password = Some(Password::new("rahasia"));
    let report = backend
        .extract(&archive, &good, &mut |_| true, &mut |_| {
            ConflictDecision::Overwrite
        })
        .expect("extract password benar");
    assert_eq!(report.extracted, 2);
}

#[test]
fn sevenz_encrypted_header_needs_password_to_list() {
    let dir = temp_dir("header");
    let archive = write_archive(&dir, &make_7z(Some("rahasia"), true));
    let backend = backend_for(ArchiveFormat::SevenZip).expect("backend");
    let err = backend.list(&archive, None);
    assert!(matches!(err, Err(ArchiveError::PasswordRequired)));
    let entries = backend
        .list(&archive, Some(&Password::new("rahasia")))
        .expect("list dengan password");
    assert_eq!(entries.len(), 2);
    assert!(entries.iter().all(|e| e.encrypted));
}

#[test]
fn sevenz_folder_first_extracts_file_content() {
    // Regresi review Fase 3 C1: urutan callback sevenz bukan urutan
    // archive.files; folder di awal tidak boleh mengosongkan file.
    let dir = temp_dir("folder-first");
    let mut writer = sevenz_rust2::ArchiveWriter::new(Cursor::new(Vec::new())).expect("writer");
    writer
        .push_archive_entry(SzEntry::new_directory("dir"), None::<&[u8]>)
        .expect("push dir");
    writer
        .push_archive_entry(SzEntry::new_file("dir/data.txt"), Some(&b"isi data"[..]))
        .expect("push file");
    let bytes = writer.finish().expect("finish").into_inner();
    let archive = dir.join("uji.7z");
    fs::write(&archive, bytes).expect("tulis");
    let dest = dir.join("out");
    let backend = backend_for(ArchiveFormat::SevenZip).expect("backend");
    let report = backend
        .extract(
            &archive,
            &ExtractOptions::new(dest.clone()),
            &mut |_| true,
            &mut |_| ConflictDecision::Overwrite,
        )
        .expect("extract");
    assert_eq!(report.extracted, 1);
    assert_eq!(
        fs::read(dest.join("dir/data.txt")).expect("baca"),
        b"isi data"
    );
    let test = backend.test(&archive, None, &mut |_| true).expect("test");
    assert_eq!(test.tested, 2);
    assert!(test.failures.is_empty());
}
