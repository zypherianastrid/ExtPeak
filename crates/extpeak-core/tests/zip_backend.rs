use std::collections::HashSet;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use extpeak_core::{
    ArchiveBackend, ArchiveError, ConflictDecision, CreateOptions, ExtractOptions, Password,
    ZipBackend,
};

fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("extpeak-test-{}-{}", std::process::id(), tag));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("buat temp dir");
    dir
}

fn write_file(path: &Path, content: &[u8]) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).expect("buat parent");
    }
    let mut f = fs::File::create(path).expect("buat file");
    f.write_all(content).expect("tulis file");
}

fn no_progress(_: &extpeak_core::Progress) -> bool {
    true
}

fn overwrite_all(_: &extpeak_core::ConflictInfo) -> ConflictDecision {
    ConflictDecision::Overwrite
}

#[test]
fn roundtrip_create_list_extract_test() {
    let dir = temp_dir("roundtrip");
    let src = dir.join("src");
    write_file(&src.join("halo.txt"), b"Halo ExtPeak\n");
    write_file(&src.join("sub").join("data.bin"), &[7u8; 4096]);
    let archive = dir.join("arsip.zip");

    let backend = ZipBackend;
    backend
        .create(
            &archive,
            std::slice::from_ref(&src),
            &CreateOptions::default(),
            &mut no_progress,
        )
        .expect("create");

    let entries = backend.list(&archive, None).expect("list");
    let names: Vec<&str> = entries.iter().map(|e| e.path.as_str()).collect();
    assert!(names.contains(&"src/halo.txt"), "entries: {names:?}");
    assert!(names.contains(&"src/sub/data.bin"), "entries: {names:?}");
    let halo = entries
        .iter()
        .find(|e| e.path == "src/halo.txt")
        .expect("halo");
    assert_eq!(halo.size, 13);
    assert!(halo.crc32.is_some());
    assert!(!halo.encrypted);
    assert!(!halo.unsafe_path);

    let report = backend
        .test(&archive, None, &mut no_progress)
        .expect("test");
    assert!(
        report.failures.is_empty(),
        "failures: {:?}",
        report.failures
    );
    assert!(report.tested >= 2);

    let out = dir.join("out");
    let opts = ExtractOptions::new(out.clone());
    let rep = backend
        .extract(&archive, &opts, &mut no_progress, &mut overwrite_all)
        .expect("extract");
    assert_eq!(rep.extracted, 2);
    assert!(rep.skipped.is_empty(), "skipped: {:?}", rep.skipped);
    assert_eq!(
        fs::read(out.join("src/halo.txt")).expect("baca"),
        b"Halo ExtPeak\n"
    );
    assert_eq!(
        fs::read(out.join("src/sub/data.bin")).expect("baca"),
        vec![7u8; 4096]
    );
}

#[test]
fn extract_selection_only() {
    let dir = temp_dir("selection");
    let src = dir.join("src");
    write_file(&src.join("a.txt"), b"a");
    write_file(&src.join("b.txt"), b"b");
    let archive = dir.join("a.zip");
    let backend = ZipBackend;
    backend
        .create(
            &archive,
            &[src],
            &CreateOptions::default(),
            &mut no_progress,
        )
        .expect("create");

    let out = dir.join("out");
    let mut opts = ExtractOptions::new(out.clone());
    opts.selection = Some(HashSet::from(["src/a.txt".to_string()]));
    let rep = backend
        .extract(&archive, &opts, &mut no_progress, &mut overwrite_all)
        .expect("extract");
    assert_eq!(rep.extracted, 1);
    assert!(out.join("src/a.txt").exists());
    assert!(!out.join("src/b.txt").exists());
}

#[test]
fn password_roundtrip_and_wrong_password() {
    let dir = temp_dir("password");
    let src = dir.join("rahasia.txt");
    write_file(&src, b"isi rahasia");
    let archive = dir.join("kunci.zip");
    let backend = ZipBackend;
    let opts = CreateOptions {
        compression_level: 6,
        password: Some(Password::new("sandi-kuat")),
        ..Default::default()
    };
    backend
        .create(&archive, &[src], &opts, &mut no_progress)
        .expect("create");

    let entries = backend.list(&archive, None).expect("list tanpa password");
    assert!(entries.iter().any(|e| e.encrypted));

    let out = dir.join("out");
    let no_pw = ExtractOptions::new(out.clone());
    let err = backend.extract(&archive, &no_pw, &mut no_progress, &mut overwrite_all);
    assert!(
        matches!(err, Err(ArchiveError::PasswordRequired)),
        "got: {err:?}"
    );

    let mut wrong = ExtractOptions::new(out.clone());
    wrong.password = Some(Password::new("salah"));
    let err = backend.extract(&archive, &wrong, &mut no_progress, &mut overwrite_all);
    assert!(
        matches!(err, Err(ArchiveError::WrongPassword)),
        "got: {err:?}"
    );
    assert!(
        !out.join("rahasia.txt").exists(),
        "file parsial harus terhapus"
    );

    let mut good = ExtractOptions::new(out.clone());
    good.password = Some(Password::new("sandi-kuat"));
    backend
        .extract(&archive, &good, &mut no_progress, &mut overwrite_all)
        .expect("extract benar");
    assert_eq!(
        fs::read(out.join("rahasia.txt")).expect("baca"),
        b"isi rahasia"
    );
}

#[test]
fn traversal_entries_are_skipped_not_written() {
    let dir = temp_dir("traversal");
    let archive = dir.join("jahat.zip");
    {
        let file = fs::File::create(&archive).expect("buat zip");
        let mut w = zip::ZipWriter::new(file);
        let opts = zip::write::SimpleFileOptions::default();
        w.start_file("../evil.txt", opts).expect("start");
        w.write_all(b"jahat").expect("tulis");
        w.start_file("aman.txt", opts).expect("start");
        w.write_all(b"aman").expect("tulis");
        w.finish().expect("finish");
    }
    let backend = ZipBackend;
    let entries = backend.list(&archive, None).expect("list");
    assert!(entries
        .iter()
        .any(|e| e.path == "../evil.txt" && e.unsafe_path));

    let out = dir.join("out");
    let rep = backend
        .extract(
            &archive,
            &ExtractOptions::new(out.clone()),
            &mut no_progress,
            &mut overwrite_all,
        )
        .expect("extract");
    assert_eq!(rep.extracted, 1);
    assert_eq!(rep.skipped.len(), 1);
    assert!(
        !dir.join("evil.txt").exists(),
        "traversal tidak boleh menulis keluar"
    );
    assert!(out.join("aman.txt").exists());
}

#[test]
fn reserved_windows_names_are_renamed() {
    let dir = temp_dir("reserved");
    let archive = dir.join("nama.zip");
    {
        let file = fs::File::create(&archive).expect("buat zip");
        let mut w = zip::ZipWriter::new(file);
        let opts = zip::write::SimpleFileOptions::default();
        w.start_file("CON.txt", opts).expect("start");
        w.write_all(b"x").expect("tulis");
        w.finish().expect("finish");
    }
    let out = dir.join("out");
    let rep = ZipBackend
        .extract(
            &archive,
            &ExtractOptions::new(out.clone()),
            &mut no_progress,
            &mut overwrite_all,
        )
        .expect("extract");
    assert_eq!(rep.extracted, 1);
    assert_eq!(rep.renamed.len(), 1);
    assert!(out.join("CON_.txt").exists());
}

#[test]
fn corrupt_archive_errors_without_panic() {
    let dir = temp_dir("corrupt");
    let archive = dir.join("rusak.zip");
    write_file(&archive, b"PK\x03\x04ini bukan zip yang valid sama sekali");
    let err = ZipBackend.list(&archive, None);
    assert!(
        matches!(err, Err(ArchiveError::InvalidArchive(_))),
        "got: {err:?}"
    );
}

#[test]
fn cancel_removes_partial_output() {
    let dir = temp_dir("cancel");
    let src = dir.join("besar.bin");
    write_file(&src, &vec![9u8; 2_000_000]);
    let archive = dir.join("besar.zip");
    let backend = ZipBackend;
    backend
        .create(
            &archive,
            &[src],
            &CreateOptions::default(),
            &mut no_progress,
        )
        .expect("create");

    let out = dir.join("out");
    let mut calls = 0usize;
    let mut cancel_after_first = |_: &extpeak_core::Progress| {
        calls += 1;
        calls < 2
    };
    let err = backend.extract(
        &archive,
        &ExtractOptions::new(out.clone()),
        &mut cancel_after_first,
        &mut overwrite_all,
    );
    assert!(matches!(err, Err(ArchiveError::Cancelled)), "got: {err:?}");
    assert!(
        !out.join("besar.bin").exists(),
        "parsial harus terhapus saat batal"
    );
}

#[test]
fn conflict_skip_and_rename() {
    let dir = temp_dir("conflict");
    let src = dir.join("f.txt");
    write_file(&src, b"baru");
    let archive = dir.join("f.zip");
    let backend = ZipBackend;
    backend
        .create(
            &archive,
            &[src],
            &CreateOptions::default(),
            &mut no_progress,
        )
        .expect("create");

    let out = dir.join("out");
    write_file(&out.join("f.txt"), b"lama");
    let rep = backend
        .extract(
            &archive,
            &ExtractOptions::new(out.clone()),
            &mut no_progress,
            &mut |_| ConflictDecision::Skip,
        )
        .expect("extract skip");
    assert_eq!(rep.extracted, 0);
    assert_eq!(fs::read(out.join("f.txt")).expect("baca"), b"lama");

    let rep = backend
        .extract(
            &archive,
            &ExtractOptions::new(out.clone()),
            &mut no_progress,
            &mut |_| ConflictDecision::Rename,
        )
        .expect("extract rename");
    assert_eq!(rep.extracted, 1);
    assert_eq!(fs::read(out.join("f.txt")).expect("baca"), b"lama");
    assert_eq!(fs::read(out.join("f (1).txt")).expect("baca"), b"baru");
}

#[test]
fn partial_symlink_attack_cannot_escape() {
    // C1: symlink ditanam di nama parsial lama yang dapat ditebak.
    let dir = temp_dir("partial-attack");
    let archive = dir.join("a.zip");
    {
        let file = fs::File::create(&archive).expect("buat zip");
        let mut w = zip::ZipWriter::new(file);
        let opts = zip::write::SimpleFileOptions::default();
        w.start_file("isi.txt", opts).expect("start");
        w.write_all(b"PWNED").expect("tulis");
        w.finish().expect("finish");
    }
    let out = dir.join("out");
    fs::create_dir_all(&out).expect("out");
    let outside = dir.join("outside.txt");
    write_file(&outside, b"asli");
    #[cfg(unix)]
    {
        let planted = out.join(format!(".extpeak-part-{}-0", std::process::id()));
        std::os::unix::fs::symlink(&outside, &planted).expect("tanam symlink");
    }
    let rep = ZipBackend
        .extract(
            &archive,
            &ExtractOptions::new(out.clone()),
            &mut no_progress,
            &mut overwrite_all,
        )
        .expect("extract");
    assert_eq!(rep.extracted, 1);
    assert_eq!(
        fs::read(&outside).expect("baca"),
        b"asli",
        "file luar tidak boleh tertimpa"
    );
    assert_eq!(fs::read(out.join("isi.txt")).expect("baca"), b"PWNED");
}

#[test]
fn long_component_skipped_and_extraction_continues() {
    // I2: nama komponen >255 byte dilewati, entri berikut tetap diekstrak,
    // tidak ada file parsial tertinggal.
    let dir = temp_dir("long-name");
    let archive = dir.join("panjang.zip");
    {
        let file = fs::File::create(&archive).expect("buat zip");
        let mut w = zip::ZipWriter::new(file);
        let opts = zip::write::SimpleFileOptions::default();
        let long = format!("{}.txt", "a".repeat(300));
        w.start_file(long, opts).expect("start");
        w.write_all(b"x").expect("tulis");
        w.start_file("after.txt", opts).expect("start");
        w.write_all(b"sesudah").expect("tulis");
        w.finish().expect("finish");
    }
    let out = dir.join("out");
    let rep = ZipBackend
        .extract(
            &archive,
            &ExtractOptions::new(out.clone()),
            &mut no_progress,
            &mut overwrite_all,
        )
        .expect("extract tidak boleh batal total");
    assert_eq!(rep.extracted, 1);
    assert_eq!(rep.skipped.len(), 1);
    assert!(out.join("after.txt").exists());
    let leftovers: Vec<_> = fs::read_dir(&out)
        .expect("baca out")
        .filter_map(|e| e.ok())
        .filter(|e| e.file_name().to_string_lossy().contains("extpeak-part"))
        .collect();
    assert!(leftovers.is_empty(), "parsial bocor: {leftovers:?}");
}

#[test]
fn cancel_observed_for_empty_files() {
    // I3: file 0 byte tetap memanggil progress dan menghormati batal.
    let dir = temp_dir("empty-cancel");
    let archive = dir.join("kosong.zip");
    {
        let file = fs::File::create(&archive).expect("buat zip");
        let mut w = zip::ZipWriter::new(file);
        let opts = zip::write::SimpleFileOptions::default();
        for name in ["a.txt", "b.txt", "c.txt"] {
            w.start_file(name, opts).expect("start");
        }
        w.finish().expect("finish");
    }
    let out = dir.join("out");
    let mut calls = 0usize;
    let mut always_cancel = |_: &extpeak_core::Progress| {
        calls += 1;
        false
    };
    let err = ZipBackend.extract(
        &archive,
        &ExtractOptions::new(out.clone()),
        &mut always_cancel,
        &mut overwrite_all,
    );
    assert!(matches!(err, Err(ArchiveError::Cancelled)), "got: {err:?}");
    assert!(calls >= 1, "progress harus terpanggil untuk file kosong");
}

#[cfg(unix)]
#[test]
fn create_stores_symlink_without_following() {
    // I4: symlink di pohon sumber disimpan sebagai symlink, isi target
    // di luar pohon tidak ikut terarsip.
    let dir = temp_dir("symlink-create");
    let src = dir.join("src");
    write_file(&src.join("nyata.txt"), b"nyata");
    let secret = dir.join("rahasia.txt");
    write_file(&secret, b"RAHASIA");
    std::os::unix::fs::symlink(&secret, src.join("tautan.txt")).expect("symlink");
    let archive = dir.join("s.zip");
    ZipBackend
        .create(
            &archive,
            std::slice::from_ref(&src),
            &CreateOptions::default(),
            &mut no_progress,
        )
        .expect("create");
    let out = dir.join("out");
    let rep = ZipBackend
        .extract(
            &archive,
            &ExtractOptions::new(out.clone()),
            &mut no_progress,
            &mut overwrite_all,
        )
        .expect("extract");
    assert!(out.join("src/nyata.txt").exists());
    assert!(
        !out.join("src/tautan.txt").exists(),
        "symlink tidak diekstrak sebagai file"
    );
    assert!(rep.skipped.iter().any(|s| s.path.contains("tautan")));
}
