//! CLI minimal Fase 1 (dipertahankan di Fase 2; CLI penuh `x`/`a`
//! menyusul di Fase 4).

use std::ffi::OsString;
use std::path::PathBuf;

use anyhow::{bail, Context};
use extpeak_core::{
    backend_for, detect_format, hash_file, smart_dest, ArchiveFormat, ConflictDecision,
    CreateOptions, ExtractOptions, HashAlgorithm, Password, Progress,
};

fn print_progress(p: &Progress) -> bool {
    if let Some(pct) = p.bytes_done.saturating_mul(100).checked_div(p.bytes_total) {
        eprint!("\r{}%  {}", pct, p.current);
    }
    true
}

pub fn run(args: &[OsString]) -> anyhow::Result<()> {
    match args.first().and_then(|a| a.to_str()) {
        Some("--version") | Some("-V") => {
            println!("extpeak {}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        Some("list") | Some("l") => {
            let archive = PathBuf::from(
                args.get(1)
                    .context("pemakaian: extpeak list <arsip>")?
                    .clone(),
            );
            let format = detect_format(&archive)?;
            let backend = backend_for(format)?;
            let entries = backend.list(&archive, None)?;
            for e in &entries {
                println!(
                    "{}\t{}\t{}\t{}",
                    e.size,
                    e.method,
                    if e.encrypted { "terenkripsi" } else { "-" },
                    e.path
                );
            }
            println!("{} entri ({})", entries.len(), format.name());
            Ok(())
        }
        Some("test") | Some("t") => {
            let archive = PathBuf::from(
                args.get(1)
                    .context("pemakaian: extpeak test <arsip>")?
                    .clone(),
            );
            let format = detect_format(&archive)?;
            let backend = backend_for(format)?;
            let report = backend.test(&archive, None, &mut print_progress)?;
            eprintln!();
            for f in &report.failures {
                println!("GAGAL {}: {}", f.path, f.reason);
            }
            println!("{} file OK, {} gagal", report.tested, report.failures.len());
            if report.failures.is_empty() {
                Ok(())
            } else {
                bail!(
                    "uji integritas menemukan {} kegagalan",
                    report.failures.len()
                )
            }
        }
        Some("--unregister-integration") => {
            if args.len() != 1 {
                bail!("--unregister-integration tidak menerima argumen tambahan");
            }
            crate::windows_integration::apply_integration(
                false,
                false,
                crate::settings::LanguageSetting::Indonesian,
            )?;
            println!("Integrasi Explorer ExtPeak dihapus.");
            Ok(())
        }
        Some("--set-integration-toggles") => {
            let (context_menu, file_associations) = parse_integration_toggles(&args[1..])?;
            let (mut settings, _) = crate::settings::load_settings();
            settings.context_menu = context_menu;
            settings.file_associations = file_associations;
            crate::settings::save_settings(&settings)?;
            crate::windows_integration::apply_integration(
                settings.context_menu,
                settings.file_associations,
                settings.language,
            )?;
            println!("Integrasi Explorer ExtPeak diterapkan.");
            Ok(())
        }
        Some("x") => extract_cli(&args[1..]),
        Some("a") => create_cli(&args[1..]),
        Some("hash") | Some("h") => hash_cli(&args[1..]),
        _ => {
            println!("ExtPeak — arsip dan ekstraksi");
            println!("Pemakaian:");
            println!("  extpeak                 buka GUI");
            println!("  extpeak <arsip>         buka GUI dengan arsip");
            println!("  extpeak --version");
            println!("  extpeak list <arsip>");
            println!("  extpeak test <arsip>");
            println!("  extpeak x <arsip> [-o <folder>] [-p <password>] [--allow-suspicious] [--here] [--to-folder]");
            println!(
                "  extpeak a <arsip> <file...> [-p <password>] [--level N] [--encrypt-header] [-v <ukuran>]"
            );
            println!("  extpeak hash <file> [--algo crc32,md5,sha1,sha256,sha512,blake2b]");
            println!("  alias ala 7-Zip: l=list, t=test, h=hash");
            println!("  extpeak --unregister-integration   hapus menu konteks/asosiasi");
            Ok(())
        }
    }
}

fn parse_integration_toggles(args: &[OsString]) -> anyhow::Result<(bool, bool)> {
    let mut context_menu = None;
    let mut file_associations = None;
    for arg in args {
        let text = arg
            .to_str()
            .ok_or_else(|| anyhow::anyhow!("argumen toggle integrasi harus Unicode"))?;
        let (name, value) = text
            .split_once('=')
            .ok_or_else(|| anyhow::anyhow!("format toggle integrasi harus nama=on/off: {text}"))?;
        let parsed = match value {
            "on" => true,
            "off" => false,
            _ => bail!("nilai toggle integrasi harus on/off: {text}"),
        };
        match name {
            "context-menu" => {
                if context_menu.replace(parsed).is_some() {
                    bail!("toggle context-menu tidak boleh diulang");
                }
            }
            "associations" => {
                if file_associations.replace(parsed).is_some() {
                    bail!("toggle associations tidak boleh diulang");
                }
            }
            _ => bail!("toggle integrasi tidak dikenal: {name}"),
        }
    }
    match (context_menu, file_associations) {
        (Some(context_menu), Some(file_associations)) => Ok((context_menu, file_associations)),
        _ => bail!("wajib context-menu=on/off dan associations=on/off"),
    }
}

fn flag_value(args: &[OsString], flag: &str) -> anyhow::Result<Option<OsString>> {
    let positions: Vec<usize> = args
        .iter()
        .enumerate()
        .filter(|(_, a)| a.to_str() == Some(flag))
        .map(|(i, _)| i)
        .collect();
    match positions.as_slice() {
        [] => Ok(None),
        [i] => match args.get(i + 1) {
            Some(v) => Ok(Some(v.clone())),
            None => bail!("flag {flag} membutuhkan nilai"),
        },
        _ => bail!("flag {flag} tidak boleh diulang"),
    }
}

fn flag_present(args: &[OsString], flag: &str) -> anyhow::Result<bool> {
    let count = args.iter().filter(|a| a.to_str() == Some(flag)).count();
    match count {
        0 => Ok(false),
        1 => Ok(true),
        _ => bail!("flag {flag} tidak boleh diulang"),
    }
}

fn flag_password(args: &[OsString]) -> anyhow::Result<Option<Password>> {
    match flag_value(args, "-p")? {
        Some(value) => {
            let text = value.to_str().context("password harus Unicode valid")?;
            Ok(Some(Password::new(text)))
        }
        None => Ok(None),
    }
}

fn extract_cli(args: &[OsString]) -> anyhow::Result<()> {
    let archive = PathBuf::from(
        args.first()
            .context("pemakaian: extpeak x <arsip> [-o <folder>]")?
            .clone(),
    );
    // Tolak argumen posisional ekstra dan flag tak dikenal.
    let mut i = 1;
    while i < args.len() {
        match args[i].to_str() {
            Some("-o") | Some("-p") => i += 2,
            Some("--allow-suspicious") | Some("--here") | Some("--to-folder") | Some("--smart") => {
                i += 1
            }
            _ => bail!(
                "argumen tidak dikenal untuk x: {}",
                args[i].to_string_lossy()
            ),
        }
    }
    let here = flag_present(args, "--here")?;
    let to_folder = flag_present(args, "--to-folder")?;
    let smart = flag_present(args, "--smart")?;
    let explicit = flag_value(args, "-o")?;
    if explicit.is_some() && (here || to_folder || smart) {
        bail!("-o tidak dapat digabung dengan --here/--to-folder/--smart");
    }
    if [here, to_folder, smart].iter().filter(|v| **v).count() > 1 {
        bail!("--here, --to-folder, dan --smart tidak dapat digabung");
    }
    let parent = archive
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .map(|p| p.to_path_buf())
        .unwrap_or_else(|| PathBuf::from("."));
    let format = detect_format(&archive)?;
    let backend = backend_for(format)?;
    let dest = if let Some(dest) = explicit {
        PathBuf::from(dest)
    } else if here {
        parent
    } else if to_folder {
        parent.join(folder_stem(&archive))
    } else if smart {
        let entries = backend.list(&archive, flag_password(args)?.as_ref())?;
        smart_dest(&parent, &folder_stem(&archive), &entries)
    } else {
        PathBuf::from(".")
    };
    let mut opts = ExtractOptions::new(dest);
    opts.password = flag_password(args)?;
    opts.allow_suspicious = flag_present(args, "--allow-suspicious")?;
    let report = backend.extract(&archive, &opts, &mut print_progress, &mut |_| {
        ConflictDecision::Overwrite
    })?;
    eprintln!();
    println!(
        "{} diekstrak, {} dilewati, {} diganti nama",
        report.extracted,
        report.skipped.len(),
        report.renamed.len()
    );
    for s in &report.skipped {
        println!("LEWATI {}: {}", s.path, s.reason);
    }
    Ok(())
}

fn format_from_name(name: &str) -> Option<ArchiveFormat> {
    let lower = name.to_lowercase();
    if lower.ends_with(".tar.gz") || lower.ends_with(".tgz") {
        Some(ArchiveFormat::TarGz)
    } else if lower.ends_with(".tar.xz") || lower.ends_with(".txz") {
        Some(ArchiveFormat::TarXz)
    } else if lower.ends_with(".tar.bz2") || lower.ends_with(".tbz2") {
        Some(ArchiveFormat::TarBz2)
    } else if lower.ends_with(".tar.zst") || lower.ends_with(".tzst") {
        Some(ArchiveFormat::TarZst)
    } else if lower.ends_with(".tar") {
        Some(ArchiveFormat::Tar)
    } else if lower.ends_with(".gz") || lower.ends_with(".gzip") {
        Some(ArchiveFormat::Gzip)
    } else if lower.ends_with(".xz") {
        Some(ArchiveFormat::Xz)
    } else if lower.ends_with(".bz2") {
        Some(ArchiveFormat::Bzip2)
    } else if lower.ends_with(".zst") || lower.ends_with(".zstd") {
        Some(ArchiveFormat::Zstd)
    } else if lower.ends_with(".7z") {
        Some(ArchiveFormat::SevenZip)
    } else if lower.ends_with(".zip") {
        Some(ArchiveFormat::Zip)
    } else if lower.ends_with(".rar") {
        Some(ArchiveFormat::Rar)
    } else if lower.ends_with(".lz") {
        Some(ArchiveFormat::Lzip)
    } else {
        None
    }
}

fn create_cli(args: &[OsString]) -> anyhow::Result<()> {
    let dest = PathBuf::from(
        args.first()
            .context("pemakaian: extpeak a <arsip> <file...>")?
            .clone(),
    );
    let format = format_from_name(&dest.to_string_lossy()).ok_or_else(|| {
        anyhow::anyhow!(
            "ekstensi arsip tidak dikenal (pakai .zip/.rar/.7z/.tar/.tar.gz/.tar.xz/.tar.bz2/.tar.zst/.gz/.xz/.bz2/.zst/.lz)"
        )
    })?;
    let mut sources: Vec<PathBuf> = Vec::new();
    let mut i = 1;
    while i < args.len() {
        match args[i].to_str() {
            Some("-p") | Some("--level") | Some("-v") => i += 2,
            Some("--encrypt-header") => i += 1,
            Some(other) if other.starts_with('-') => {
                bail!("flag tidak dikenal untuk a: {other}")
            }
            _ => {
                sources.push(PathBuf::from(args[i].clone()));
                i += 1;
            }
        }
    }
    if sources.is_empty() {
        bail!("pemakaian: extpeak a <arsip> <file...>");
    }
    let backend = backend_for(format)?;
    let mut opts = CreateOptions {
        password: flag_password(args)?,
        ..Default::default()
    };
    if let Some(level) = flag_value(args, "--level")? {
        let level_text = level.to_str().context("--level harus angka 0-9")?;
        let level: u32 = level_text.parse().context("--level harus angka 0-9")?;
        if level > 9 {
            bail!("--level harus 0-9");
        }
        opts.compression_level = level;
    }
    opts.encrypt_header = flag_present(args, "--encrypt-header")?;
    if let Some(volume) = flag_value(args, "-v")? {
        let text = volume.to_str().context("-v harus teks ukuran")?;
        opts.volume_size = Some(parse_volume_size(text)?);
    }
    backend.create(&dest, &sources, &opts, &mut print_progress)?;
    eprintln!();
    if opts.volume_size.is_some() {
        println!("Arsip dibuat (volume): {}.001", dest.display());
    } else {
        println!("Arsip dibuat: {}", dest.display());
    }
    Ok(())
}

fn parse_volume_size(text: &str) -> anyhow::Result<u64> {
    let trimmed = text.trim().to_ascii_lowercase();
    let (digits, mult) = if let Some(d) = trimmed.strip_suffix('k') {
        (d, 1024u64)
    } else if let Some(d) = trimmed.strip_suffix('m') {
        (d, 1024 * 1024)
    } else if let Some(d) = trimmed.strip_suffix('g') {
        (d, 1024 * 1024 * 1024)
    } else {
        (trimmed.as_str(), 1)
    };
    let value: u64 = digits
        .parse()
        .context("ukuran volume harus angka dengan akhiran k/m/g opsional")?;
    if value == 0 {
        bail!("ukuran volume harus lebih dari 0");
    }
    value
        .checked_mul(mult)
        .context("ukuran volume terlalu besar")
}

fn hash_cli(args: &[OsString]) -> anyhow::Result<()> {
    let file = PathBuf::from(
        args.first()
            .context("pemakaian: extpeak hash <file> [--algo sha256,...]")?
            .clone(),
    );
    let mut i = 1;
    while i < args.len() {
        match args[i].to_str() {
            Some("--algo") => i += 2,
            _ => bail!(
                "argumen tidak dikenal untuk hash: {}",
                args[i].to_string_lossy()
            ),
        }
    }
    let algos = match flag_value(args, "--algo")? {
        Some(value) => {
            let text = value.to_str().context("--algo harus teks")?;
            let mut parsed = Vec::new();
            for name in text.split(',') {
                parsed.push(
                    HashAlgorithm::parse(name)
                        .ok_or_else(|| anyhow::anyhow!("algoritma tidak dikenal: {name}"))?,
                );
            }
            parsed
        }
        None => HashAlgorithm::all().to_vec(),
    };
    for result in hash_file(&file, &algos)? {
        println!("{}\t{}", result.algorithm.name(), result.hex);
    }
    Ok(())
}

fn folder_stem(archive: &std::path::Path) -> String {
    let name = archive
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "arsip".into());
    crate::settings::safe_archive_stem(&name, "arsip")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(not(windows))]
    #[test]
    fn unregister_integration_is_unsupported_off_windows() {
        let args = vec![OsString::from("--unregister-integration")];
        assert!(run(&args).is_err());
    }

    #[test]
    fn integration_toggles_parse_strictly() {
        let args = vec![
            OsString::from("context-menu=off"),
            OsString::from("associations=on"),
        ];
        assert_eq!(parse_integration_toggles(&args).unwrap(), (false, true));
        assert!(parse_integration_toggles(&args[..1]).is_err());
        let bad = vec![
            OsString::from("context-menu=maybe"),
            OsString::from("associations=on"),
        ];
        assert!(parse_integration_toggles(&bad).is_err());
    }

    #[test]
    fn duplicate_flags_are_rejected() {
        let args = vec![OsString::from("--here"), OsString::from("--here")];
        assert!(flag_present(&args, "--here").is_err());
        let args = vec![
            OsString::from("-o"),
            OsString::from("a"),
            OsString::from("-o"),
            OsString::from("b"),
        ];
        assert!(flag_value(&args, "-o").is_err());
    }

    #[test]
    fn volume_size_parses_suffixes() {
        assert_eq!(parse_volume_size("128").unwrap(), 128);
        assert_eq!(parse_volume_size("10k").unwrap(), 10 * 1024);
        assert_eq!(parse_volume_size("2M").unwrap(), 2 * 1024 * 1024);
        assert!(parse_volume_size("0").is_err());
        assert!(parse_volume_size("abc").is_err());
    }

    #[test]
    fn folder_stem_strips_compound_extensions() {
        assert_eq!(folder_stem(&PathBuf::from("proyek.tar.gz")), "proyek");
        assert_eq!(folder_stem(&PathBuf::from("proyek.tar.bz2")), "proyek");
        assert_eq!(folder_stem(&PathBuf::from("foto.7z")), "foto");
        assert_eq!(folder_stem(&PathBuf::from("backup.001")), "backup");
        assert_eq!(folder_stem(&PathBuf::from("backup.7z.001")), "backup");
        assert_eq!(folder_stem(&PathBuf::from("..zip")), "arsip");
        assert_eq!(folder_stem(&PathBuf::from("...zip")), "arsip");
        assert_eq!(folder_stem(&PathBuf::from("CON.zip")), "CON_");
    }
}
