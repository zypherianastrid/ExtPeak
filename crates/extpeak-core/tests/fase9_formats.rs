//! Test Fase 9: RAR buat, CAB, ARJ, LZH, Z, ISO, JAR, UUE, LZIP, ZIPX, SFX.
use std::fs;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use extpeak_core::{
    backend_for, detect_format, ArchiveFormat, ConflictDecision, CreateOptions, ExtractOptions,
    Password,
};

fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("extpeak-fase9-{tag}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("buat temp");
    dir
}

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/fase9")
        .join(name)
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

fn license() -> Vec<u8> {
    fs::read(fixture("LICENSE.txt")).expect("license")
}

#[test]
fn rar_create_roundtrip() {
    let dir = temp_dir("rar");
    let src = dir.join("proyek");
    fs::create_dir_all(src.join("src")).expect("mkdir");
    fs::write(src.join("src/main.rs"), b"fn main() {}").expect("tulis");
    fs::write(src.join("README.md"), b"# Proyek").expect("tulis");
    let dest = dir.join("uji.rar");
    backend_for(ArchiveFormat::Rar)
        .expect("backend")
        .create(&dest, &[src], &CreateOptions::default(), &mut |_| true)
        .expect("create rar");
    assert_eq!(detect_format(&dest).expect("detect"), ArchiveFormat::Rar);
    let out = dir.join("out");
    extract(ArchiveFormat::Rar, &dest, &out, None);
    assert_eq!(
        fs::read(out.join("proyek/src/main.rs")).expect("baca"),
        b"fn main() {}"
    );
    assert_eq!(
        fs::read(out.join("proyek/README.md")).expect("baca"),
        b"# Proyek"
    );
}

#[test]
fn rar_create_password_roundtrip() {
    let dir = temp_dir("rar-pw");
    let src = dir.join("rahasia.txt");
    fs::write(&src, b"isi rahasia").expect("tulis");
    let dest = dir.join("uji.rar");
    let opts = CreateOptions {
        password: Some(Password::new("sandi123")),
        ..Default::default()
    };
    backend_for(ArchiveFormat::Rar)
        .expect("backend")
        .create(&dest, &[src], &opts, &mut |_| true)
        .expect("create rar pw");
    let out = dir.join("out");
    extract(
        ArchiveFormat::Rar,
        &dest,
        &out,
        Some(&Password::new("sandi123")),
    );
    assert_eq!(
        fs::read(out.join("rahasia.txt")).expect("baca"),
        b"isi rahasia"
    );
}

#[test]
fn cab_extract_all_methods() {
    for name in ["license_none.cab", "license_mszip.cab", "license_lzx21.cab"] {
        let dir = temp_dir(name);
        let archive = fixture(name);
        assert_eq!(
            detect_format(&archive).expect("detect"),
            ArchiveFormat::Cab,
            "{name}"
        );
        let out = dir.join("out");
        extract(ArchiveFormat::Cab, &archive, &out, None);
        assert_eq!(fs::read(out.join("LICENSE")).expect("baca"), license(), "{name}");
    }
}

#[test]
fn arj_extract_stored_and_method1() {
    for name in ["stored.arj", "method1.arj"] {
        let dir = temp_dir(name);
        let archive = fixture(name);
        assert_eq!(
            detect_format(&archive).expect("detect"),
            ArchiveFormat::Arj,
            "{name}"
        );
        let out = dir.join("out");
        extract(ArchiveFormat::Arj, &archive, &out, None);
        assert_eq!(fs::read(out.join("LICENSE")).expect("baca"), license(), "{name}");
    }
}

#[test]
fn unix_z_extract() {
    let dir = temp_dir("z");
    let archive = fixture("LICENSE.Z");
    assert_eq!(detect_format(&archive).expect("detect"), ArchiveFormat::UnixZ);
    let out = dir.join("out");
    extract(ArchiveFormat::UnixZ, &archive, &out, None);
    assert_eq!(fs::read(out.join("LICENSE")).expect("baca"), license());
}

fn crc16(data: &[u8]) -> u16 {
    let mut crc: u16 = 0;
    for &b in data {
        crc ^= b as u16;
        for _ in 0..8 {
            crc = if crc & 1 != 0 { (crc >> 1) ^ 0xA001 } else { crc >> 1 };
        }
    }
    crc
}

#[test]
fn lzh_stored_extract() {
    let dir = temp_dir("lzh");
    let data = b"halo lzh dari extpeak";
    let name = b"halo.txt";
    let mut header = Vec::new();
    header.extend_from_slice(b"-lh0-");
    header.extend_from_slice(&(data.len() as u32).to_le_bytes());
    header.extend_from_slice(&(data.len() as u32).to_le_bytes());
    header.extend_from_slice(&0u32.to_le_bytes());
    header.push(0x20);
    header.push(0);
    header.push(name.len() as u8);
    header.extend_from_slice(name);
    header.extend_from_slice(&crc16(data).to_le_bytes());
    let checksum = header.iter().fold(0u8, |a, b| a.wrapping_add(*b));
    let mut archive_bytes = vec![header.len() as u8, checksum];
    archive_bytes.extend_from_slice(&header);
    archive_bytes.extend_from_slice(data);
    archive_bytes.push(0);
    let archive = dir.join("uji.lzh");
    fs::write(&archive, &archive_bytes).expect("tulis");
    assert_eq!(detect_format(&archive).expect("detect"), ArchiveFormat::Lzh);
    let out = dir.join("out");
    extract(ArchiveFormat::Lzh, &archive, &out, None);
    assert_eq!(fs::read(out.join("halo.txt")).expect("baca"), data);
}

#[test]
fn iso_list_and_extract() {
    use hadris_iso::read::PathSeparator;
    use hadris_iso::write::options::{CreationFeatures, IsoFormatOptions};
    use hadris_iso::write::{File as IsoFile, InputFiles, IsoImageWriter};

    let dir = temp_dir("iso");
    let input = InputFiles {
        path_separator: PathSeparator::ForwardSlash,
        files: vec![IsoFile::File {
            name: Arc::new("HALO.TXT".into()),
            contents: b"halo iso".to_vec(),
        }],
    };
    let options = IsoFormatOptions {
        volume_name: "EXTPEAK".to_string(),
        system_id: None,
        volume_set_id: None,
        publisher_id: None,
        preparer_id: None,
        application_id: None,
        sector_size: 2048,
        path_separator: PathSeparator::ForwardSlash,
        features: CreationFeatures::default(),
        strict_charset: false,
    };
    let cursor = Cursor::new(vec![0u8; 1024 * 1024]);
    let output = IsoImageWriter::create(cursor, input, options).expect("buat iso");
    let archive = dir.join("uji.iso");
    fs::write(&archive, output.into_inner()).expect("tulis");
    assert_eq!(detect_format(&archive).expect("detect"), ArchiveFormat::Iso);
    let entries = backend_for(ArchiveFormat::Iso)
        .expect("backend")
        .list(&archive, None)
        .expect("list");
    assert!(entries.iter().any(|e| e.path.contains("HALO")), "{entries:?}");
    let out = dir.join("out");
    extract(ArchiveFormat::Iso, &archive, &out, None);
    let found = fs::read_dir(&out)
        .expect("readdir")
        .filter_map(|e| e.ok())
        .any(|e| fs::read(e.path()).map(|c| c == b"halo iso").unwrap_or(false));
    assert!(found, "file ISO tidak terekstrak");
}

#[test]
fn uue_decode() {
    let dir = temp_dir("uue");
    // "Cat" -> grup uuencode: len 3 ('#'), bytes 0x43 0x61 0x74 -> "0V%T"
    let archive = dir.join("uji.uue");
    fs::write(&archive, b"begin 644 halo.txt\n#0V%T\n`\nend\n").expect("tulis");
    assert_eq!(detect_format(&archive).expect("detect"), ArchiveFormat::Uue);
    let out = dir.join("out");
    extract(ArchiveFormat::Uue, &archive, &out, None);
    assert_eq!(fs::read(out.join("halo.txt")).expect("baca"), b"Cat");
}

#[test]
fn lzip_roundtrip() {
    let dir = temp_dir("lzip");
    let src = dir.join("data.txt");
    fs::write(&src, b"data lzip extpeak").expect("tulis");
    let dest = dir.join("data.txt.lz");
    backend_for(ArchiveFormat::Lzip)
        .expect("backend")
        .create(&dest, &[src], &CreateOptions::default(), &mut |_| true)
        .expect("create lzip");
    assert_eq!(detect_format(&dest).expect("detect"), ArchiveFormat::Lzip);
    let out = dir.join("out");
    extract(ArchiveFormat::Lzip, &dest, &out, None);
    assert_eq!(
        fs::read(out.join("data.txt")).expect("baca"),
        b"data lzip extpeak"
    );
}

#[test]
fn jar_and_zipx_detect_and_extract() {
    let dir = temp_dir("jarzipx");
    let src = dir.join("isi.txt");
    fs::write(&src, b"isi jar").expect("tulis");
    for (name, format) in [("uji.jar", ArchiveFormat::Jar), ("uji.zipx", ArchiveFormat::Zipx)] {
        let dest = dir.join(name);
        backend_for(ArchiveFormat::Zip)
            .expect("backend")
            .create(&dest, std::slice::from_ref(&src), &CreateOptions::default(), &mut |_| true)
            .expect("create zip");
        assert_eq!(detect_format(&dest).expect("detect"), format, "{name}");
        let out = dir.join(format!("out-{name}"));
        extract(format, &dest, &out, None);
        assert_eq!(fs::read(out.join("isi.txt")).expect("baca"), b"isi jar");
    }
}

#[test]
fn sfx_zip_and_7z_extract() {
    let dir = temp_dir("sfx");
    let src = dir.join("isi.txt");
    fs::write(&src, b"isi sfx").expect("tulis");
    for (format, inner) in [(ArchiveFormat::Zip, "dalam.zip"), (ArchiveFormat::SevenZip, "dalam.7z")] {
        let inner_path = dir.join(inner);
        backend_for(format)
            .expect("backend")
            .create(&inner_path, std::slice::from_ref(&src), &CreateOptions::default(), &mut |_| true)
            .expect("create inner");
        let mut sfx = b"MZ".to_vec();
        sfx.extend_from_slice(&[0u8; 510]);
        sfx.extend_from_slice(&fs::read(&inner_path).expect("baca inner"));
        let exe = dir.join(format!("setup-{inner}.exe"));
        fs::write(&exe, &sfx).expect("tulis sfx");
        assert_eq!(detect_format(&exe).expect("detect"), format, "{inner}");
        let out = dir.join(format!("out-{inner}"));
        extract(format, &exe, &out, None);
        assert_eq!(fs::read(out.join("isi.txt")).expect("baca"), b"isi sfx");
    }
}

#[test]
fn rar_split_roundtrip() {
    let dir = temp_dir("rar-split");
    let src = dir.join("data.bin");
    fs::write(&src, vec![7u8; 5000]).expect("tulis");
    let dest = dir.join("belah.rar");
    let opts = CreateOptions {
        volume_size: Some(1024),
        ..Default::default()
    };
    backend_for(ArchiveFormat::Rar)
        .expect("backend")
        .create(&dest, &[src], &opts, &mut |_| true)
        .expect("create rar split");
    assert!(dir.join("belah.rar.001").is_file());
    let out = dir.join("out");
    extract(ArchiveFormat::Rar, &dir.join("belah.rar.001"), &out, None);
    assert_eq!(fs::read(out.join("data.bin")).expect("baca"), vec![7u8; 5000]);
}

#[test]
fn lzip_split_roundtrip() {
    let dir = temp_dir("lz-split");
    let src = dir.join("data.txt");
    fs::write(&src, vec![b'x'; 5000]).expect("tulis");
    let dest = dir.join("data.txt.lz");
    let opts = CreateOptions {
        volume_size: Some(256),
        ..Default::default()
    };
    backend_for(ArchiveFormat::Lzip)
        .expect("backend")
        .create(&dest, &[src], &opts, &mut |_| true)
        .expect("create lzip split");
    assert!(dir.join("data.txt.lz.001").is_file());
    let out = dir.join("out");
    extract(ArchiveFormat::Lzip, &dir.join("data.txt.lz.001"), &out, None);
    assert_eq!(fs::read(out.join("data.txt")).expect("baca"), vec![b'x'; 5000]);
}

#[test]
fn cab_volume_chain_extract() {
    let dir = temp_dir("cab-chain");
    let bytes = fs::read(fixture("license_none.cab")).expect("fixture");
    let half = bytes.len() / 2;
    fs::write(dir.join("uji.cab.001"), &bytes[..half]).expect("tulis");
    fs::write(dir.join("uji.cab.002"), &bytes[half..]).expect("tulis");
    let out = dir.join("out");
    extract(ArchiveFormat::Cab, &dir.join("uji.cab.001"), &out, None);
    assert_eq!(fs::read(out.join("LICENSE")).expect("baca"), license());
}

#[test]
fn uue_truncated_fails() {
    let dir = temp_dir("uue-trunc");
    let archive = dir.join("rusak.uue");
    fs::write(&archive, b"begin 644 halo.txt\n#0V%T\n").expect("tulis");
    let out = dir.join("out");
    let mut opts = ExtractOptions::new(out);
    opts.password = None;
    let result = backend_for(ArchiveFormat::Uue)
        .expect("backend")
        .extract(&archive, &opts, &mut |_| true, &mut |_| {
            ConflictDecision::Overwrite
        });
    assert!(result.is_err(), "UUE terpotong harus gagal");
}

#[test]
fn unix_z_list_reports_real_size() {
    let entries = backend_for(ArchiveFormat::UnixZ)
        .expect("backend")
        .list(&fixture("LICENSE.Z"), None)
        .expect("list");
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].size, license().len() as u64);
}

#[test]
fn tar_named_mscf_detects_as_tar() {
    let dir = temp_dir("tar-mscf");
    let archive = dir.join("uji.tar");
    backend_for(ArchiveFormat::Tar)
        .expect("backend")
        .create(
            &archive,
            &[fixture("LICENSE.txt")],
            &CreateOptions::default(),
            &mut |_| true,
        )
        .expect("create tar");
    let mut bytes = fs::read(&archive).expect("baca");
    bytes[..4].copy_from_slice(b"MSCF");
    fs::write(&archive, &bytes).expect("tulis");
    assert_eq!(detect_format(&archive).expect("detect"), ArchiveFormat::Tar);
}

#[test]
fn iso_cyclic_dir_rejected() {
    use hadris_iso::read::PathSeparator;
    use hadris_iso::write::options::{CreationFeatures, IsoFormatOptions};
    use hadris_iso::write::{File as IsoFile, InputFiles, IsoImageWriter};

    let dir = temp_dir("iso-cyclic");
    let input = InputFiles {
        path_separator: PathSeparator::ForwardSlash,
        files: vec![IsoFile::Directory {
            name: Arc::new("SUB".into()),
            children: vec![IsoFile::File {
                name: Arc::new("A.TXT".into()),
                contents: b"a".to_vec(),
            }],
        }],
    };
    let options = IsoFormatOptions {
        volume_name: "EXTPEAK".to_string(),
        system_id: None,
        volume_set_id: None,
        publisher_id: None,
        preparer_id: None,
        application_id: None,
        sector_size: 2048,
        path_separator: PathSeparator::ForwardSlash,
        features: CreationFeatures::default(),
        strict_charset: false,
    };
    let cursor = Cursor::new(vec![0u8; 1024 * 1024]);
    let output = IsoImageWriter::create(cursor, input, options).expect("buat iso");
    let mut bytes = output.into_inner();
    // Arahkan extent folder SUB ke extent root: siklus.
    let root_record = 16 * 2048 + 156;
    let root_sector = u32::from_le_bytes(bytes[root_record + 2..root_record + 6].try_into().unwrap());
    let mut rec = root_sector as usize * 2048;
    rec += bytes[rec] as usize; // "."
    rec += bytes[rec] as usize; // ".."
    bytes[rec + 2..rec + 6].copy_from_slice(&root_sector.to_le_bytes());
    bytes[rec + 6..rec + 10].copy_from_slice(&root_sector.to_be_bytes());
    let archive = dir.join("siklus.iso");
    fs::write(&archive, &bytes).expect("tulis");
    let result = backend_for(ArchiveFormat::Iso)
        .expect("backend")
        .list(&archive, None);
    assert!(result.is_err(), "ISO siklik harus ditolak, bukan hang");
}
