//! Test multi-volume Fase 3: arsip dipecah byte-per-byte menjadi
//! volume .001/.002 atau .z01+.zip, lalu dibuka dari volume pertama.
use std::fs;
use std::io::Cursor;
use std::path::{Path, PathBuf};

use extpeak_core::{backend_for, ArchiveFormat, ConflictDecision, ExtractOptions};
use sevenz_rust2::{ArchiveEntry as SzEntry, ArchiveWriter};

fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("extpeak-vol-{tag}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("buat temp");
    dir
}

fn split_at(dir: &Path, names: &[&str], bytes: &[u8], cut: usize) -> PathBuf {
    fs::write(dir.join(names[0]), &bytes[..cut]).expect("volume 1");
    fs::write(dir.join(names[1]), &bytes[cut..]).expect("volume 2");
    dir.join(names[0])
}

fn extract(format: ArchiveFormat, archive: &Path, dest: &Path) -> extpeak_core::ExtractReport {
    backend_for(format)
        .expect("backend")
        .extract(
            archive,
            &ExtractOptions::new(dest.to_path_buf()),
            &mut |_| true,
            &mut |_| ConflictDecision::Overwrite,
        )
        .expect("extract")
}

#[test]
fn sevenz_split_001() {
    let dir = temp_dir("7z");
    let mut writer = ArchiveWriter::new(Cursor::new(Vec::new())).expect("writer");
    writer
        .push_archive_entry(
            SzEntry::new_file("data.txt"),
            Some(&b"isi volume tujuh"[..]),
        )
        .expect("push");
    let bytes = writer.finish().expect("finish").into_inner();
    let first = split_at(&dir, &["uji.7z.001", "uji.7z.002"], &bytes, bytes.len() / 2);

    let backend = backend_for(ArchiveFormat::SevenZip).expect("backend");
    let entries = backend.list(&first, None).expect("list");
    assert_eq!(entries.len(), 1);
    let dest = dir.join("out");
    let report = extract(ArchiveFormat::SevenZip, &first, &dest);
    assert_eq!(report.extracted, 1);
    assert_eq!(
        fs::read(dest.join("data.txt")).expect("baca"),
        b"isi volume tujuh"
    );
}

#[test]
fn zip_split_z01() {
    let dir = temp_dir("zip");
    let mut buf = Vec::new();
    {
        let mut zip = zip::ZipWriter::new(Cursor::new(&mut buf));
        zip.start_file("halo.txt", zip::write::SimpleFileOptions::default())
            .expect("start");
        std::io::Write::write_all(&mut zip, b"halo volume").expect("tulis");
        zip.finish().expect("finish");
    }
    let first = split_at(&dir, &["uji.z01", "uji.zip"], &buf, buf.len() / 3);
    let dest = dir.join("out");
    let report = extract(ArchiveFormat::Zip, &first, &dest);
    assert_eq!(report.extracted, 1);
    assert_eq!(
        fs::read(dest.join("halo.txt")).expect("baca"),
        b"halo volume"
    );
}

#[test]
fn tar_gz_split_001() {
    let dir = temp_dir("tar");
    let mut builder = tar::Builder::new(Vec::new());
    let mut header = tar::Header::new_gnu();
    header.set_size(5);
    header.set_mode(0o644);
    header.set_cksum();
    builder
        .append_data(&mut header, "a.txt", &b"abcde"[..])
        .expect("append");
    let tar_bytes = builder.into_inner().expect("tar");
    let mut gz = Vec::new();
    std::io::Write::write_all(
        &mut flate2::write::GzEncoder::new(&mut gz, flate2::Compression::default()),
        &tar_bytes,
    )
    .expect("gz");
    let first = split_at(
        &dir,
        &["uji.tar.gz.001", "uji.tar.gz.002"],
        &gz,
        gz.len() / 2,
    );
    let dest = dir.join("out");
    let report = extract(ArchiveFormat::TarGz, &first, &dest);
    assert_eq!(report.extracted, 1);
    assert_eq!(fs::read(dest.join("a.txt")).expect("baca"), b"abcde");
}

#[test]
fn missing_middle_volume_reported() {
    // Regresi review Fase 3 I9: celah volume disebut namanya.
    let dir = temp_dir("gap");
    fs::write(dir.join("uji.7z.001"), b"abc").expect("v1");
    fs::write(dir.join("uji.7z.003"), b"def").expect("v3");
    let backend = backend_for(ArchiveFormat::SevenZip).expect("backend");
    let err = backend
        .list(&dir.join("uji.7z.001"), None)
        .expect_err("harus gagal");
    assert!(err.to_string().contains("volume hilang"), "pesan: {err}");
}

#[test]
fn spanned_zip_clear_unsupported() {
    // Regresi review Fase 3 I5: spanned asli -> Unsupported jelas.
    let dir = temp_dir("spanned");
    fs::write(dir.join("uji.z01"), b"PK\x07\x08sisa").expect("z01");
    fs::write(dir.join("uji.zip"), b"PK\x05\x06").expect("zip");
    let backend = backend_for(ArchiveFormat::Zip).expect("backend");
    let err = backend
        .list(&dir.join("uji.z01"), None)
        .expect_err("harus gagal");
    assert!(
        matches!(err, extpeak_core::ArchiveError::Unsupported(_)),
        "jenis: {err:?}"
    );
}
