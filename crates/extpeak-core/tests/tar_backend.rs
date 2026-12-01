//! Test backend TAR + stream tunggal Fase 3.
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use extpeak_core::{
    backend_for, ArchiveError, ArchiveFormat, ConflictDecision, CreateOptions, ExtractOptions,
};

fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("extpeak-tar-{tag}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("buat temp");
    dir
}

fn make_tar(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut builder = tar::Builder::new(Vec::new());
    for (path, data) in entries {
        let mut header = tar::Header::new_gnu();
        header.set_size(data.len() as u64);
        header.set_mode(0o644);
        header.set_mtime(1_700_000_000);
        header.set_cksum();
        builder
            .append_data(&mut header, path, *data)
            .expect("append tar");
    }
    builder.into_inner().expect("tar selesai")
}

fn write_archive(dir: &Path, name: &str, bytes: &[u8]) -> PathBuf {
    let path = dir.join(name);
    fs::write(&path, bytes).expect("tulis arsip");
    path
}

fn extract_all(format: ArchiveFormat, archive: &Path, dest: &Path) -> extpeak_core::ExtractReport {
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
fn tar_list_extract_test() {
    let dir = temp_dir("basic");
    let tar_bytes = make_tar(&[("src/main.rs", b"fn main() {}"), ("README.md", b"# halo")]);
    let archive = write_archive(&dir, "uji.tar", &tar_bytes);
    let backend = backend_for(ArchiveFormat::Tar).expect("backend");
    let entries = backend.list(&archive, None).expect("list");
    assert_eq!(entries.len(), 2);
    assert_eq!(entries[0].path, "src/main.rs");
    assert_eq!(entries[0].size, 12);

    let dest = dir.join("out");
    let report = extract_all(ArchiveFormat::Tar, &archive, &dest);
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
fn tar_compressed_variants() {
    let dir = temp_dir("variants");
    let tar_bytes = make_tar(&[("data.txt", b"isi data uji")]);

    let mut gz = Vec::new();
    flate2::write::GzEncoder::new(&mut gz, flate2::Compression::default())
        .write_all(&tar_bytes)
        .expect("gz");
    let mut bz = Vec::new();
    bzip2::write::BzEncoder::new(&mut bz, bzip2::Compression::default())
        .write_all(&tar_bytes)
        .expect("bz2");
    let xz = {
        let mut w = lzma_rust2::XzWriter::new(Vec::new(), lzma_rust2::XzOptions::default())
            .expect("xz writer");
        w.write_all(&tar_bytes).expect("xz tulis");
        w.finish().expect("xz selesai")
    };
    let zst = ruzstd::encoding::compress_to_vec(
        &tar_bytes[..],
        ruzstd::encoding::CompressionLevel::Fastest,
    );

    for (format, name, bytes) in [
        (ArchiveFormat::TarGz, "uji.tar.gz", gz),
        (ArchiveFormat::TarBz2, "uji.tar.bz2", bz),
        (ArchiveFormat::TarXz, "uji.tar.xz", xz),
        (ArchiveFormat::TarZst, "uji.tar.zst", zst),
    ] {
        let archive = write_archive(&dir, name, &bytes);
        let dest = dir.join(format!("out-{name}"));
        let report = extract_all(format, &archive, &dest);
        assert_eq!(report.extracted, 1, "{name}");
        assert_eq!(
            fs::read(dest.join("data.txt")).expect("baca"),
            b"isi data uji",
            "{name}"
        );
    }
}

#[test]
fn single_stream_formats() {
    let dir = temp_dir("single");
    let data = b"stream tunggal";
    let mut gz = Vec::new();
    flate2::write::GzEncoder::new(&mut gz, flate2::Compression::default())
        .write_all(data)
        .expect("gz");
    let archive = write_archive(&dir, "catatan.txt.gz", &gz);
    let backend = backend_for(ArchiveFormat::Gzip).expect("backend");
    let entries = backend.list(&archive, None).expect("list");
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].path, "catatan.txt");
    assert_eq!(entries[0].size, data.len() as u64);

    let dest = dir.join("out");
    let report = extract_all(ArchiveFormat::Gzip, &archive, &dest);
    assert_eq!(report.extracted, 1);
    assert_eq!(fs::read(dest.join("catatan.txt")).expect("baca"), data);
}

#[test]
fn tar_traversal_and_symlink_skipped() {
    let dir = temp_dir("evil");
    let mut builder = tar::Builder::new(Vec::new());
    let mut header = tar::Header::new_gnu();
    header.set_size(4);
    header.set_mode(0o644);
    // Tulis nama mentah langsung: set_path menolak "..", padahal
    // arsip jahat di dunia nyata bisa memuatnya.
    header.as_old_mut().name[..11].copy_from_slice(b"../evil.txt");
    header.set_cksum();
    builder.append(&header, &b"evil"[..]).expect("append evil");
    let mut link = tar::Header::new_gnu();
    link.set_entry_type(tar::EntryType::Symlink);
    link.set_size(0);
    link.set_mode(0o777);
    link.set_cksum();
    builder
        .append_link(&mut link, "tautan", "/etc/passwd")
        .expect("append symlink");
    let tar_bytes = builder.into_inner().expect("tar selesai");
    let archive = write_archive(&dir, "jahat.tar", &tar_bytes);

    let dest = dir.join("out");
    let report = extract_all(ArchiveFormat::Tar, &archive, &dest);
    assert_eq!(report.extracted, 0);
    assert_eq!(report.skipped.len(), 2);
    assert!(!dir.join("evil.txt").exists());
    assert!(!dest.join("tautan").exists());
}

#[test]
fn tar_bomb_requires_confirmation() {
    let dir = temp_dir("bomb");
    let big = vec![0u8; 8_000_000];
    let tar_bytes = make_tar(&[("besar.bin", &big)]);
    let mut gz = Vec::new();
    flate2::write::GzEncoder::new(&mut gz, flate2::Compression::best())
        .write_all(&tar_bytes)
        .expect("gz");
    let archive = write_archive(&dir, "bomb.tar.gz", &gz);
    let backend = backend_for(ArchiveFormat::TarGz).expect("backend");
    let dest = dir.join("out");
    let err = backend.extract(
        &archive,
        &ExtractOptions::new(dest.clone()),
        &mut |_| true,
        &mut |_| ConflictDecision::Overwrite,
    );
    assert!(matches!(err, Err(ArchiveError::ZipBomb(_))));
    assert!(!dest.join("besar.bin").exists());

    let mut opts = ExtractOptions::new(dest.clone());
    opts.allow_suspicious = true;
    let report = backend
        .extract(&archive, &opts, &mut |_| true, &mut |_| {
            ConflictDecision::Overwrite
        })
        .expect("extract sesudah konfirmasi");
    assert_eq!(report.extracted, 1);
}

#[test]
fn tar_create_is_fase4() {
    // Fase 8: TAR.ZST kini bisa dibuat (roundtrip di create_backends).
    let dir = temp_dir("create");
    let src = dir.join("a.txt");
    std::fs::write(&src, b"isi").expect("tulis sumber");
    let backend = backend_for(ArchiveFormat::TarZst).expect("backend");
    backend
        .create(
            &dir.join("x.tar.zst"),
            std::slice::from_ref(&src),
            &CreateOptions::default(),
            &mut |_| true,
        )
        .expect("create TAR.ZST");
    assert!(dir.join("x.tar.zst").exists());
}

#[test]
fn tar_extreme_mtime_no_panic() {
    // Regresi review Fase 3 C3: mtime 2^63 tidak boleh panic.
    let dir = temp_dir("mtime");
    let mut builder = tar::Builder::new(Vec::new());
    let mut header = tar::Header::new_gnu();
    header.set_size(1);
    header.set_mode(0o644);
    header.set_mtime(1u64 << 63);
    header.set_cksum();
    builder
        .append_data(&mut header, "a.txt", &b"x"[..])
        .expect("append");
    let bytes = builder.into_inner().expect("tar");
    let archive = dir.join("uji.tar");
    fs::write(&archive, bytes).expect("tulis");
    let entries = backend_for(ArchiveFormat::Tar)
        .expect("backend")
        .list(&archive, None)
        .expect("list");
    assert_eq!(entries.len(), 1);
    assert!(entries[0].modified.is_none());
}

#[test]
fn tar_gz_multi_member() {
    // Regresi review Fase 3 C4: stream tar dibagi dua member gzip.
    let dir = temp_dir("multi");
    let gz_member = |data: &[u8]| -> Vec<u8> {
        let mut out = Vec::new();
        std::io::Write::write_all(
            &mut flate2::write::GzEncoder::new(&mut out, flate2::Compression::default()),
            data,
        )
        .expect("gz");
        out
    };
    // Satu stream tar (a.txt + b.txt) dibagi ke dua member gzip,
    // seperti keluaran pigz/bgzip.
    let tar_bytes = {
        let mut builder = tar::Builder::new(Vec::new());
        for (name, data) in [("a.txt", &b"aaa"[..]), ("b.txt", &b"bbb"[..])] {
            let mut header = tar::Header::new_gnu();
            header.set_size(data.len() as u64);
            header.set_mode(0o644);
            header.set_cksum();
            builder
                .append_data(&mut header, name, data)
                .expect("append");
        }
        builder.into_inner().expect("tar")
    };
    let cut = tar_bytes.len() / 2;
    let mut bytes = gz_member(&tar_bytes[..cut]);
    bytes.extend(gz_member(&tar_bytes[cut..]));
    let archive = dir.join("uji.tar.gz");
    fs::write(&archive, bytes).expect("tulis");
    let entries = backend_for(ArchiveFormat::TarGz)
        .expect("backend")
        .list(&archive, None)
        .expect("list");
    assert_eq!(entries.len(), 2);
    let dest = dir.join("out");
    let report = extract_all(ArchiveFormat::TarGz, &archive, &dest);
    assert_eq!(report.extracted, 2);
    assert_eq!(fs::read(dest.join("b.txt")).expect("baca"), b"bbb");
}
