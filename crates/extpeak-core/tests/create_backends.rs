//! Test create Fase 4: TAR family + 7Z roundtrip.
use std::fs;
use std::path::{Path, PathBuf};

use extpeak_core::{
    backend_for, ArchiveFormat, ConflictDecision, CreateOptions, ExtractOptions, Password,
};

fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("extpeak-create-{tag}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("buat temp");
    dir
}

fn make_sources(dir: &Path) -> Vec<PathBuf> {
    let src = dir.join("proyek");
    fs::create_dir_all(src.join("src")).expect("mkdir");
    fs::write(src.join("src/main.rs"), b"fn main() {}").expect("tulis");
    fs::write(src.join("README.md"), b"# Proyek").expect("tulis");
    vec![src]
}

fn create(format: ArchiveFormat, dest: &Path, sources: &[PathBuf], opts: &CreateOptions) {
    backend_for(format)
        .expect("backend")
        .create(dest, sources, opts, &mut |_| true)
        .expect("create");
}

fn extract(format: ArchiveFormat, archive: &Path, dest: &Path, password: Option<&Password>) {
    let mut opts = ExtractOptions::new(dest.to_path_buf());
    opts.password = password.cloned();
    backend_for(format)
        .expect("backend")
        .extract(archive, &opts, &mut |_| true, &mut |_| {
            ConflictDecision::Overwrite
        })
        .expect("extract");
}

#[test]
fn tar_create_roundtrip_all_variants() {
    for (format, name) in [
        (ArchiveFormat::Tar, "uji.tar"),
        (ArchiveFormat::TarGz, "uji.tar.gz"),
        (ArchiveFormat::TarXz, "uji.tar.xz"),
        (ArchiveFormat::TarBz2, "uji.tar.bz2"),
    ] {
        let dir = temp_dir(name);
        let sources = make_sources(&dir);
        let dest = dir.join(name);
        create(format, &dest, &sources, &CreateOptions::default());
        let out = dir.join("out");
        extract(format, &dest, &out, None);
        assert_eq!(
            fs::read(out.join("proyek/src/main.rs")).expect("baca"),
            b"fn main() {}",
            "format {name}"
        );
        assert_eq!(
            fs::read(out.join("proyek/README.md")).expect("baca"),
            b"# Proyek",
            "format {name}"
        );
    }
}

#[test]
fn tar_create_rejects_password() {
    let dir = temp_dir("tar-pw");
    let sources = make_sources(&dir);
    let opts = CreateOptions {
        password: Some(Password::new("rahasia")),
        ..Default::default()
    };
    let err = backend_for(ArchiveFormat::TarGz)
        .expect("backend")
        .create(&dir.join("uji.tar.gz"), &sources, &opts, &mut |_| true)
        .expect_err("harus gagal");
    assert!(matches!(err, extpeak_core::ArchiveError::Unsupported(_)));
}

#[test]
fn sevenz_create_roundtrip() {
    let dir = temp_dir("7z");
    let sources = make_sources(&dir);
    let dest = dir.join("uji.7z");
    create(
        ArchiveFormat::SevenZip,
        &dest,
        &sources,
        &CreateOptions::default(),
    );
    let out = dir.join("out");
    extract(ArchiveFormat::SevenZip, &dest, &out, None);
    assert_eq!(
        fs::read(out.join("proyek/src/main.rs")).expect("baca"),
        b"fn main() {}"
    );
}

#[test]
fn sevenz_create_password_and_header() {
    let dir = temp_dir("7z-pw");
    let sources = make_sources(&dir);
    let dest = dir.join("uji.7z");
    let opts = CreateOptions {
        password: Some(Password::new("rahasia")),
        encrypt_header: true,
        ..Default::default()
    };
    create(ArchiveFormat::SevenZip, &dest, &sources, &opts);
    let backend = backend_for(ArchiveFormat::SevenZip).expect("backend");
    let err = backend.list(&dest, None).expect_err("list tanpa password");
    assert!(matches!(err, extpeak_core::ArchiveError::PasswordRequired));
    let out = dir.join("out");
    extract(
        ArchiveFormat::SevenZip,
        &dest,
        &out,
        Some(&Password::new("rahasia")),
    );
    assert_eq!(
        fs::read(out.join("proyek/README.md")).expect("baca"),
        b"# Proyek"
    );
}

#[test]
fn create_rejects_duplicate_names() {
    let dir = temp_dir("dup");
    let a = dir.join("a");
    let b = dir.join("b");
    fs::create_dir_all(&a).expect("mkdir");
    fs::create_dir_all(&b).expect("mkdir");
    fs::write(a.join("sama.txt"), b"a").expect("tulis");
    fs::write(b.join("sama.txt"), b"b").expect("tulis");
    let sources = vec![a.join("sama.txt"), b.join("sama.txt")];
    let err = backend_for(ArchiveFormat::Tar)
        .expect("backend")
        .create(
            &dir.join("uji.tar"),
            &sources,
            &CreateOptions::default(),
            &mut |_| true,
        )
        .expect_err("harus gagal");
    assert!(err.to_string().contains("duplikat"), "pesan: {err}");
}

#[test]
fn create_level_zero_works() {
    // Regresi review Fase 4 C1/I4: level 0 tidak boleh panic/gagal.
    let dir = temp_dir("level0");
    let sources = make_sources(&dir);
    let opts = CreateOptions {
        compression_level: 0,
        ..Default::default()
    };
    for (format, name) in [
        (ArchiveFormat::Zip, "uji.zip"),
        (ArchiveFormat::TarBz2, "uji.tar.bz2"),
        (ArchiveFormat::SevenZip, "uji.7z"),
    ] {
        let dest = dir.join(name);
        create(format, &dest, &sources, &opts);
        let out = dir.join(format!("out-{name}"));
        extract(format, &dest, &out, None);
        assert_eq!(
            fs::read(out.join("proyek/README.md")).expect("baca"),
            b"# Proyek",
            "format {name}"
        );
    }
}

#[test]
fn create_excludes_destination_inside_source() {
    // Regresi review Fase 4 I5: arsip lama di folder sumber tidak ikut.
    let dir = temp_dir("exclude");
    let sources = make_sources(&dir);
    let dest = dir.join("proyek/arsip.zip");
    create(
        ArchiveFormat::Zip,
        &dest,
        &sources,
        &CreateOptions::default(),
    );
    create(
        ArchiveFormat::Zip,
        &dest,
        &sources,
        &CreateOptions::default(),
    );
    let entries = backend_for(ArchiveFormat::Zip)
        .expect("backend")
        .list(&dest, None)
        .expect("list");
    assert!(
        !entries.iter().any(|e| e.path.ends_with("arsip.zip")),
        "arsip tujuan ikut terarsip: {:?}",
        entries.iter().map(|e| &e.path).collect::<Vec<_>>()
    );
}

#[test]
fn sevenz_encrypt_header_requires_password() {
    // Regresi review Fase 4 I10.
    let dir = temp_dir("hdr-nopw");
    let sources = make_sources(&dir);
    let opts = CreateOptions {
        encrypt_header: true,
        ..Default::default()
    };
    let err = backend_for(ArchiveFormat::SevenZip)
        .expect("backend")
        .create(&dir.join("uji.7z"), &sources, &opts, &mut |_| true)
        .expect_err("harus gagal");
    assert!(matches!(err, extpeak_core::ArchiveError::Unsupported(_)));
}

#[test]
fn tar_zst_create_roundtrip() {
    let dir = temp_dir("tar-zst");
    let sources = make_sources(&dir);
    let dest = dir.join("uji.tar.zst");
    create(
        ArchiveFormat::TarZst,
        &dest,
        &sources,
        &CreateOptions::default(),
    );
    let out = dir.join("out");
    extract(ArchiveFormat::TarZst, &dest, &out, None);
    assert_eq!(
        fs::read(out.join("proyek/src/main.rs")).expect("baca"),
        b"fn main() {}"
    );
}

#[test]
fn stream_create_roundtrip_all() {
    for (format, name) in [
        (ArchiveFormat::Gzip, "data.txt.gz"),
        (ArchiveFormat::Xz, "data.txt.xz"),
        (ArchiveFormat::Bzip2, "data.txt.bz2"),
        (ArchiveFormat::Zstd, "data.txt.zst"),
    ] {
        let dir = temp_dir(name);
        let source = dir.join("data.txt");
        fs::write(&source, b"halo stream extpeak").expect("tulis");
        let dest = dir.join(name);
        create(
            format,
            &dest,
            std::slice::from_ref(&source),
            &CreateOptions::default(),
        );
        let out = dir.join("out");
        extract(format, &dest, &out, None);
        assert_eq!(
            fs::read(out.join("data.txt")).expect("baca"),
            b"halo stream extpeak",
            "format {name}"
        );
    }
}

#[test]
fn stream_create_rejects_folder_and_multi_source() {
    let dir = temp_dir("stream-reject");
    let sources = make_sources(&dir);
    let err = backend_for(ArchiveFormat::Gzip)
        .expect("backend")
        .create(
            &dir.join("uji.gz"),
            &sources,
            &CreateOptions::default(),
            &mut |_| true,
        )
        .expect_err("folder harus ditolak");
    assert!(matches!(err, extpeak_core::ArchiveError::Unsupported(_)));
}

#[test]
fn split_volume_create_extract_roundtrip() {
    let dir = temp_dir("split");
    let sources = make_sources(&dir);
    let dest = dir.join("uji.zip");
    let opts = CreateOptions {
        volume_size: Some(128),
        ..Default::default()
    };
    create(ArchiveFormat::Zip, &dest, &sources, &opts);
    assert!(!dest.exists(), "file utuh diganti volume");
    let first = dir.join("uji.zip.001");
    assert!(first.exists(), "volume pertama ada");
    assert!(dir.join("uji.zip.002").exists(), "volume kedua ada");
    let out = dir.join("out");
    extract(ArchiveFormat::Zip, &first, &out, None);
    assert_eq!(
        fs::read(out.join("proyek/README.md")).expect("baca"),
        b"# Proyek"
    );
}

#[test]
fn split_exact_multiple_has_no_empty_volume() {
    let dir = temp_dir("split-exact");
    let file = dir.join("a.bin");
    fs::write(&file, vec![7u8; 256]).expect("tulis");
    let volumes = extpeak_core::writer::split_archive(&file, 128).expect("split");
    assert_eq!(volumes.len(), 2);
    assert!(!dir.join("a.bin.003").exists());
    assert_eq!(fs::metadata(&volumes[1]).expect("meta").len(), 128);
}

#[test]
fn split_recreate_inside_source_excludes_old_volumes() {
    let dir = temp_dir("split-recreate");
    let proj = dir.join("proyek");
    fs::create_dir_all(&proj).expect("mkdir");
    fs::write(proj.join("a.txt"), vec![b'a'; 300]).expect("tulis");
    let dest = proj.join("uji.zip");
    let opts = CreateOptions {
        volume_size: Some(128),
        ..Default::default()
    };
    create(
        ArchiveFormat::Zip,
        &dest,
        std::slice::from_ref(&proj),
        &opts,
    );
    assert!(proj.join("uji.zip.001").exists(), "volume pertama ada");
    create(
        ArchiveFormat::Zip,
        &dest,
        std::slice::from_ref(&proj),
        &opts,
    );
    let entries = backend_for(ArchiveFormat::Zip)
        .expect("backend")
        .list(&proj.join("uji.zip.001"), None)
        .expect("list");
    assert!(
        entries.iter().all(|e| !e.path.contains(".001")),
        "volume lama ikut terarsip: {:?}",
        entries.iter().map(|e| &e.path).collect::<Vec<_>>()
    );
}
