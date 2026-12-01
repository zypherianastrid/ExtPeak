//! Test backend RAR Fase 3 dengan fixture RAR nyata dari rars
//! (Apache-2.0, tests/fixtures di crate rars 0.13.1).
use std::fs;
use std::path::{Path, PathBuf};

use extpeak_core::{
    backend_for, ArchiveBackend, ArchiveError, ArchiveFormat, ConflictDecision, ExtractOptions,
    Password,
};

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/rar")
        .join(name)
}

fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("extpeak-rar-{tag}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("buat temp");
    dir
}

fn backend() -> Box<dyn ArchiveBackend> {
    backend_for(ArchiveFormat::Rar).expect("backend")
}

#[test]
fn rar5_list_extract_test() {
    let dir = temp_dir("rar5");
    let archive = fixture("stored_rar50.rar");
    let entries = backend().list(&archive, None).expect("list");
    assert!(!entries.is_empty());
    let dest = dir.join("out");
    let report = backend()
        .extract(
            &archive,
            &ExtractOptions::new(dest.clone()),
            &mut |_| true,
            &mut |_| ConflictDecision::Overwrite,
        )
        .expect("extract");
    assert_eq!(
        report.extracted,
        entries.iter().filter(|e| !e.is_dir).count()
    );
    let test = backend().test(&archive, None, &mut |_| true).expect("test");
    assert!(test.failures.is_empty());
}

#[test]
fn rar5_solid_extracts() {
    let dir = temp_dir("solid");
    let archive = fixture("solid.rar");
    let dest = dir.join("out");
    let report = backend()
        .extract(
            &archive,
            &ExtractOptions::new(dest.clone()),
            &mut |_| true,
            &mut |_| ConflictDecision::Overwrite,
        )
        .expect("extract solid");
    assert!(report.extracted >= 1);
}

#[test]
fn rar5_password_flows() {
    let dir = temp_dir("password");
    let archive = fixture("password_aes.rar");
    let dest = dir.join("out");

    let err = backend().extract(
        &archive,
        &ExtractOptions::new(dest.clone()),
        &mut |_| true,
        &mut |_| ConflictDecision::Overwrite,
    );
    assert!(matches!(err, Err(ArchiveError::PasswordRequired)));

    let mut wrong = ExtractOptions::new(dest.clone());
    wrong.password = Some(Password::new("salah"));
    let err = backend().extract(&archive, &wrong, &mut |_| true, &mut |_| {
        ConflictDecision::Overwrite
    });
    assert!(matches!(err, Err(ArchiveError::WrongPassword)));

    let mut good = ExtractOptions::new(dest.clone());
    good.password = Some(Password::new("password"));
    let report = backend()
        .extract(&archive, &good, &mut |_| true, &mut |_| {
            ConflictDecision::Overwrite
        })
        .expect("extract password benar");
    assert_eq!(report.extracted, 1);
    assert_eq!(
        fs::read(dest.join("hello.txt")).expect("baca"),
        b"Hello, RAR 5.0 fixture world.\n"
    );
}

#[test]
fn rar4_password_extracts() {
    let dir = temp_dir("rar4");
    let archive = fixture("rar4_password.rar");
    let dest = dir.join("out");
    let mut good = ExtractOptions::new(dest.clone());
    good.password = Some(Password::new("password"));
    let report = backend()
        .extract(&archive, &good, &mut |_| true, &mut |_| {
            ConflictDecision::Overwrite
        })
        .expect("extract rar4");
    assert_eq!(report.extracted, 1);
    assert_eq!(fs::read(dest.join("file1.txt")).expect("baca"), b"file1\n");
}

#[test]
fn rar_header_encrypted_needs_password() {
    let archive = fixture("header_encrypted.rar");
    let err = backend().list(&archive, None);
    assert!(matches!(err, Err(ArchiveError::PasswordRequired)));
}

#[test]
fn rar_multivolume_encrypted_extracts() {
    let dir = temp_dir("multivol");
    let archive = fixture("encrypted_members_multivol.part1.rar");
    let entries = backend()
        .list(&archive, Some(&Password::new("password")))
        .expect("list multivolume");
    assert_eq!(entries.iter().filter(|e| !e.is_dir).count(), 4);
    let dest = dir.join("out");
    let mut opts = ExtractOptions::new(dest.clone());
    opts.password = Some(Password::new("password"));
    let report = backend()
        .extract(&archive, &opts, &mut |_| true, &mut |_| {
            ConflictDecision::Overwrite
        })
        .expect("extract multivolume");
    assert_eq!(report.extracted, 4);
}
