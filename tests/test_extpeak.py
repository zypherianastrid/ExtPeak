#!/usr/bin/env python3
"""Python test ExtPeak Fase 1+2 (tahap 2 metode testing 2026-11-30).

Menguji semua file, skenario, dan fitur Fase 1 dan Fase 2:
inventaris struktur, batasan Cargo (pure Rust, CRT statis, release
profile), larangan unwrap pada data arsip, mockup, dan perilaku
CLI terhadap arsip nyata yang dibuat Python.
Keluar non-zero bila ada yang gagal.
"""
import subprocess
import sys
import tempfile
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
FAILURES = []
PASSES = 0


def check(name, ok, detail=""):
    global PASSES
    if ok:
        PASSES += 1
        print(f"PASS {name}")
    else:
        FAILURES.append(name)
        print(f"FAIL {name} {detail}")


def read(rel):
    return (ROOT / rel).read_text(encoding="utf-8")


# --- Inventaris file Fase 1+2 ---
required_files = [
    "Cargo.toml",
    "Cargo.lock",
    ".cargo/config.toml",
    "docs/superpowers/plans/2026-11-30-extpeak-plan.md",
    "docs/mockup/extpeak-mockup.html",
    "crates/extpeak-core/Cargo.toml",
    "crates/extpeak-core/src/lib.rs",
    "crates/extpeak-core/src/error.rs",
    "crates/extpeak-core/src/format.rs",
    "crates/extpeak-core/src/entry.rs",
    "crates/extpeak-core/src/backend.rs",
    "crates/extpeak-core/src/security.rs",
    "crates/extpeak-core/src/password.rs",
    "crates/extpeak-core/src/zip_backend.rs",
    "crates/extpeak-core/tests/format_detect.rs",
    "crates/extpeak-core/tests/zip_backend.rs",
    "crates/extpeak-app/Cargo.toml",
    "crates/extpeak-app/src/main.rs",
    "crates/extpeak-app/src/app.rs",
    "crates/extpeak-app/src/cli.rs",
    "crates/extpeak-app/src/explorer.rs",
    "crates/extpeak-app/src/worker.rs",
    "docs/superpowers/plans/fase2-ledger.md",
    "tests/test_extpeak.py",
]
for rel in required_files:
    check(f"file:{rel}", (ROOT / rel).is_file())

# --- Batasan Cargo ---
cargo = read("Cargo.toml")
check("cargo:workspace-2-crate", "extpeak-core" in cargo and "extpeak-app" in cargo)
check("cargo:lto", "lto = true" in cargo)
check("cargo:codegen-units-1", "codegen-units = 1" in cargo)
check("cargo:strip", "strip = true" in cargo)
check("cargo:tanpa-panic-abort", 'panic = "abort"' not in cargo and "panic='abort'" not in cargo)
check("cargo:zip-default-features-off", "default-features = false" in cargo)
for banned in ['"zstd"', "unrar", "bzip2-sys", "zlib-ng", "xz2"]:
    check(f"cargo:tanpa-{banned.strip(chr(34))}", banned not in cargo)
check("cargo:flate2-miniz", "rust_backend" in cargo)
check("crt-static", "+crt-static" in read(".cargo/config.toml"))

core_cargo = read("crates/extpeak-core/Cargo.toml")
check("core:thiserror", "thiserror" in core_cargo)
check("core:zeroize", "zeroize" in core_cargo)
check("app:anyhow", "anyhow" in read("crates/extpeak-app/Cargo.toml"))
check("cargo:eframe-0.36.2", 'version = "0.36.2"' in cargo)
check("cargo:phosphor-0.14", 'egui-phosphor = "0.14"' in cargo)
check("cargo:tanpa-wgpu", "wgpu" not in cargo)

# --- GUI Fase 2 ---
app_rs = read("crates/extpeak-app/src/app.rs")
theme_rs = read("crates/extpeak-app/src/theme.rs")
for token in ["TableBuilder", "body.rows", "pick_file", "pick_folder", "dropped_files",
              "Ctrl+O", "request_repaint", "conflict_apply_all",
              "password_dialog", "bomb_message", "ThemePreference::System"]:
    check(f"gui:{token}", token in app_rs)
check("gui:progress_bar", "pub fn progress_bar" in theme_rs)
check("gui:segoeui.ttf", "segoeui.ttf" in theme_rs)
check("gui:aksen-fluent", "0x00, 0x67, 0xC0" in theme_rs)
check("gui:tanpa-backend-langsung", "backend_for" not in app_rs and "detect_format" not in app_rs)
worker_rs = read("crates/extpeak-app/src/worker.rs")
for token in ["thread::spawn", "wait_if_paused", "WorkerEvent::Conflict", "WorkerError::ZipBomb",
              "shutdown", "is_cancelled"]:
    check(f"worker:{token}", token in worker_rs)
for token in ["PendingExtract", "take_for", "Zeroizing", "on_exit"]:
    check(f"app-review:{token}", token in app_rs)
explorer_rs = read("crates/extpeak-app/src/explorer.rs")
for token in ["visible_rows", "select_click", "selected_archive_paths", "format_bytes",
              "rows_cache", "folder_modified"]:
    check(f"explorer:{token}", token in explorer_rs)
main_rs = read("crates/extpeak-app/src/main.rs")
check("main:gui-argumen-arsip", "initial" in main_rs and "run_native" in main_rs)
check("main:cli-tetap", "cli::run" in main_rs)

# --- Backend Fase 3 ---
for rel, tokens in [
    ("crates/extpeak-core/src/tar_backend.rs", ["TarBackend", "StreamBackend", "check_bomb"]),
    ("crates/extpeak-core/src/sevenz_backend.rs", ["SevenZipBackend", "is_file_encrypted", "PasswordRequired"]),
    ("crates/extpeak-core/src/rar_backend.rs", ["RarBackend", "ReadCancellation", "volume_members"]),
    ("crates/extpeak-core/src/writer.rs", ["ExtractSession", "create_new", "check_bomb" if False else "byte_cap"]),
    ("crates/extpeak-core/src/volumes.rs", ["VolumeReader", "discover_volumes"]),
]:
    src = read(rel)
    for token in tokens:
        check(f"fase3:{rel}:{token}", token in src)
backend_rs = read("crates/extpeak-core/src/backend.rs")
for token in ["SevenZip", "Rar", "TarGz", "StreamBackend"]:
    check(f"backend-for:{token}", token in backend_rs)
check("fixture-rar5", (ROOT / "crates/extpeak-core/tests/fixtures/rar/stored_rar50.rar").exists())
check("fixture-rar4", (ROOT / "crates/extpeak-core/tests/fixtures/rar/rar4_password.rar").exists())
check("fixture-rar-multivol", (ROOT / "crates/extpeak-core/tests/fixtures/rar/encrypted_members_multivol.part1.rar").exists())

# --- Fase 4: create + antrean + CLI ---
for rel, tokens in [
    ("crates/extpeak-core/src/tar_backend.rs", ["write_tar", "MultiGzDecoder"]),
    ("crates/extpeak-core/src/sevenz_backend.rs", ["write_sevenz", "encrypt_header"]),
    ("crates/extpeak-core/src/writer.rs", ["collect_sources", "create_partial_archive"]),
    ("crates/extpeak-app/src/worker.rs", ["WorkerCommand::Create", "WorkerCommand::Test"]),
    ("crates/extpeak-app/src/app.rs", ["fn create_window", "fn test_window", "fn queue_window", "dispatch_next"]),
    ("crates/extpeak-app/src/cli.rs", ["extract_cli", "create_cli"]),
    ("crates/extpeak-app/src/main.rs", ['Some("x")', 'Some("a")']),
]:
    src = read(rel)
    for token in tokens:
        check(f"fase4:{rel}:{token}", token in src)
check("fase4:create-test-file", (ROOT / "crates/extpeak-core/tests/create_backends.rs").exists())

# --- Fase 5: tema, pengaturan, riwayat, i18n, integrasi Windows ---
for rel in [
    "crates/extpeak-app/src/settings.rs",
    "crates/extpeak-app/src/i18n.rs",
    "crates/extpeak-app/src/windows_integration.rs",
    "crates/extpeak-app/build.rs",
    "crates/extpeak-app/assets/extpeak.ico",
    "crates/extpeak-app/assets/extpeak.manifest",
    "docs/superpowers/plans/fase5-ledger.md",
]:
    check(f"fase5:file:{rel}", (ROOT / rel).is_file())
for rel, tokens in [
    ("crates/extpeak-app/src/settings.rs", ["ThemeSetting", "LanguageSetting", "DefaultExtract", "History", "write_json_atomic", "EXTPEAK_CONFIG_DIR", "safe_archive_stem", "MAX_JSON_BYTES"]),
    ("crates/extpeak-app/src/i18n.rs", ["pub fn texts", "Pengaturan", "Settings", "extract_files", "custom_folder_required", "settings_load_warning"]),
    ("crates/extpeak-app/src/windows_integration.rs", ["build_plan", "OpenWithProgids", "SystemFileAssociations", "apply_integration", "ExtPeak.Archive", "open_subkey_with_flags", "KEY_SET_VALUE", "--extract-here", "--extract-folder", "SHChangeNotify"]),
    ("crates/extpeak-app/src/app.rs", ["fn settings_window", "settings_draft", "settings_load_warning", "save_history", "clear_history", "ThemePreference::Dark", "effective_encrypt_header", "initial_extract_destination", "ScrollArea::vertical"]),
    ("crates/extpeak-app/src/cli.rs", ["--here", "--to-folder", "folder_stem", "flag_present", "OsString"]),
    ("crates/extpeak-app/src/main.rs", ['windows_subsystem = "windows"', "AttachConsole", "--create", "args_os", "--extract-here", "MessageBoxW"]),
    ("crates/extpeak-app/build.rs", ["winresource", "set_icon", "set_manifest_file", "PRODUCTVERSION"]),
]:
    src = read(rel)
    for token in tokens:
        check(f"fase5:{rel}:{token}", token in src)
check("fase5:serde", "serde" in cargo and "serde_json" in cargo)
check("fase5:winreg-windows", "winreg" in read("crates/extpeak-app/Cargo.toml"))
manifest = read("crates/extpeak-app/assets/extpeak.manifest")
for token in ["PerMonitorV2", "longPathAware", "asInvoker"]:
    check(f"fase5:manifest:{token}", token in manifest)
ico = (ROOT / "crates/extpeak-app/assets/extpeak.ico").read_bytes()
check("fase5:ico-magic", ico[:4] == b"\x00\x00\x01\x00")
winint = read("crates/extpeak-app/src/windows_integration.rs")
check("fase5:tanpa-default-ekstensi", 'Software\\\\Classes\\\\.{ext}", None' not in winint)

# --- Fase 6: installer, build.bat, README ---
for rel in ["installer/extpeak.iss", "build.bat", "README.md", "docs/superpowers/plans/fase6-ledger.md"]:
    check(f"fase6:file:{rel}", (ROOT / rel).is_file())
iss = read("installer/extpeak.iss")
for token in ["ArchitecturesAllowed=x64compatible", "ArchitecturesInstallIn64BitMode=x64compatible", "PrivilegesRequired=admin", "DefaultDirName={autopf}", "desktopicon", "contextmenu", "associations", "[Run]", "[UninstallRun]", "--unregister-integration", "--set-integration-toggles", "runasoriginaluser", "IntegrationParams", "OutputDir=..\\dist", "OutputBaseFilename=ExtPeak-Setup", "Source: \"..\\target\\x86_64-pc-windows-msvc\\release\\"]:
    check(f"fase6:iss:{token}", token in iss)
check("fase6:iss-tanpa-registry-hklm", "[Registry]" not in iss)
import re as _re
check("fase6:iss-appid-guid", _re.search(r"AppId=\{\{[0-9A-Fa-f-]{36}\}", iss) is not None)
check("fase6:iss-tanpa-seed-settings", "SaveStringToFile" not in iss and "settings.json" not in iss)
check("fase6:iss-runonce", "RunOnceId" in iss)
bat_bytes = (ROOT / "build.bat").read_bytes()
check("fase6:bat-crlf", b"\r\n" in bat_bytes and b"\n" not in bat_bytes.replace(b"\r\n", b""))
bat = bat_bytes.decode("ascii")
for token in ["cargo build --release --target x86_64-pc-windows-msvc", "find_iscc", "LocalAppData", "ProgramFiles(x86)", "EnableDelayedExpansion", "installer\\extpeak.iss", '"!ISCC!"']:
    check(f"fase6:bat:{token}", token in bat)
check("fase6:bat-errorlevel", bat.count("if errorlevel 1") >= 3)
readme = read("README.md")
for token in ["ExtPeak", "7Z", "RAR", "--unregister-integration", "build.bat", "Keterbatasan"]:
    check(f"fase6:readme:{token}", token in readme)
check("fase6:cli-unregister", "--unregister-integration" in read("crates/extpeak-app/src/cli.rs"))

# --- Larangan unwrap/expect pada data arsip di core ---
for rel in [
    "crates/extpeak-core/src/zip_backend.rs",
    "crates/extpeak-core/src/security.rs",
    "crates/extpeak-core/src/format.rs",
    "crates/extpeak-core/src/backend.rs",
    "crates/extpeak-core/src/tar_backend.rs",
    "crates/extpeak-core/src/sevenz_backend.rs",
    "crates/extpeak-core/src/rar_backend.rs",
    "crates/extpeak-core/src/writer.rs",
    "crates/extpeak-core/src/volumes.rs",
]:
    src = read(rel)
    prod = src.split("#[cfg(test)]")[0]
    check(f"tanpa-unwrap:{rel}", ".unwrap()" not in prod and ".expect(" not in prod)
    check(f"tanpa-todo:{rel}", "todo!" not in prod and "unimplemented!" not in prod)

# --- Trait + keamanan ada ---
backend = read("crates/extpeak-core/src/backend.rs")
for token in ["trait ArchiveBackend", "fn list", "fn extract", "fn test", "fn create"]:
    check(f"trait:{token}", token in backend)
security = read("crates/extpeak-core/src/security.rs")
for token in ["validate_entry_path", "sanitize_windows_component", "check_bomb", "ensure_parent_within", "read_motw", "propagate_motw", "long_path"]:
    check(f"security:{token}", token in security)
fmt = read("crates/extpeak-core/src/format.rs")
for token in ["detect_format_bytes", "0x37", "0x52", "ustar"]:
    check(f"format:{token}", token in fmt)

# --- Mockup ---
mockup = read("docs/mockup/extpeak-mockup.html")
for screen in ["empty", "explorer", "extract", "conflict", "create", "password", "queue", "settings"]:
    check(f"mockup:{screen}", f'data-screen="{screen}"' in mockup)
check("mockup:teal", "#0F9D8A" in mockup)
check("mockup:tema-gelap", 'data-theme="dark"' in mockup)

# --- Perilaku CLI terhadap arsip nyata ---
binary = ROOT / "target" / "release" / "extpeak"
if not binary.is_file():
    binary = ROOT / "target" / "debug" / "extpeak"
check("cli:biner-ada", binary.is_file(), str(binary))

if binary.is_file():
    with tempfile.TemporaryDirectory() as td:
        td = Path(td)
        good = td / "baik.zip"
        with zipfile.ZipFile(good, "w") as z:
            z.writestr("halo.txt", "Halo ExtPeak\n")
            z.writestr("sub/data.bin", bytes(range(256)) * 8)
        r = subprocess.run([str(binary), "list", str(good)], capture_output=True, text=True)
        check("cli:list-exit-0", r.returncode == 0, r.stderr)
        check("cli:list-halo", "halo.txt" in r.stdout, r.stdout)
        check("cli:list-format", "2 entri (ZIP)" in r.stdout, r.stdout)
        r = subprocess.run([str(binary), "test", str(good)], capture_output=True, text=True)
        check("cli:test-exit-0", r.returncode == 0, r.stderr)
        check("cli:test-ok", "2 file OK, 0 gagal" in r.stdout, r.stdout)

        evil = td / "jahat.zip"
        with zipfile.ZipFile(evil, "w") as z:
            z.writestr("../evil.txt", "jahat")
        r = subprocess.run([str(binary), "list", str(evil)], capture_output=True, text=True)
        check("cli:list-traversal-terlihat", "../evil.txt" in r.stdout, r.stdout)

        rusak = td / "rusak.zip"
        rusak.write_bytes(b"PK\x03\x04bukan zip valid")
        r = subprocess.run([str(binary), "list", str(rusak)], capture_output=True, text=True)
        check("cli:rusak-exit-nonzero", r.returncode != 0)
        check("cli:rusak-pesan-jelas", "error" in r.stderr.lower(), r.stderr)

        r = subprocess.run([str(binary), "--version"], capture_output=True, text=True)
        check("cli:version", r.stdout.startswith("extpeak "), r.stdout)

        here_dir = td / "here"
        here_dir.mkdir()
        here_zip = here_dir / "uji.zip"
        with zipfile.ZipFile(here_zip, "w") as z:
            z.writestr("isi.txt", "di sini")
        r = subprocess.run([str(binary), "x", str(here_zip), "--here"], capture_output=True, text=True)
        check("cli:x-here-exit-0", r.returncode == 0, r.stderr)
        check("cli:x-here-isi", (here_dir / "isi.txt").read_text() == "di sini")
        r = subprocess.run([str(binary), "x", str(here_zip), "--to-folder"], capture_output=True, text=True)
        check("cli:x-to-folder-exit-0", r.returncode == 0, r.stderr)
        check("cli:x-to-folder-isi", (here_dir / "uji" / "isi.txt").read_text() == "di sini")
        r = subprocess.run([str(binary), "x", str(here_zip), "--here", "-o", str(td)], capture_output=True, text=True)
        check("cli:x-here-konflik-flag", r.returncode != 0)
        r = subprocess.run([str(binary), "--unregister-integration"], capture_output=True, text=True)
        check("cli:unregister-integration", r.returncode != 0 and "error" in (r.stderr + r.stdout).lower(), r.stderr)
        r = subprocess.run([str(binary), "--unregister-integration", "argumen-acak"], capture_output=True, text=True)
        check("cli:unregister-argumen-ekstra", r.returncode != 0)
        import os as _os, json as _json
        cfg = td / "cfg-integrasi"
        env = dict(_os.environ, EXTPEAK_CONFIG_DIR=str(cfg))
        r = subprocess.run([str(binary), "--set-integration-toggles", "context-menu=off", "associations=on"], capture_output=True, text=True, env=env)
        saved = _json.loads((cfg / "settings.json").read_text()) if (cfg / "settings.json").is_file() else {}
        check("cli:set-integration-toggles-simpan", saved.get("context_menu") is False and saved.get("file_associations") is True, r.stderr)
        check("cli:set-integration-toggles-nonwindows-error", r.returncode != 0)


# --- Fase 8: installer terverifikasi, workflow NanaZip, fitur batch 1 ---
for rel in [
    ".github/workflows/BuildBinaries.yml",
    "docs/mockup/extpeak-fase8-mockup.html",
    "docs/superpowers/specs/2026-12-01-extpeak-nanazip-parity-design.md",
    "docs/superpowers/plans/2026-12-01-extpeak-fase8-nanazip.md",
    "crates/extpeak-core/src/hash.rs",
    "crates/extpeak-core/src/smart.rs",
    "crates/extpeak-core/tests/hash_smart.rs",
]:
    check(f"fase8:file:{rel}", (ROOT / rel).is_file())
for token in ["[4/4]", "winget install --id JRSoftware.InnoSetup", "ExtPeak-Portable-x64",
              "ExtPeak-Setup-0.1.0-x64.exe", "certutil -hashfile", "installer BELUM dibuat",
              "where ISCC", "rustup target add x86_64-pc-windows-msvc"]:
    check(f"fase8:bat:{token}", token in bat)
workflow = read(".github/workflows/BuildBinaries.yml")
for token in ["name: Build Binaries", "paths-ignore:", "Documents/**", "**/*.md",
              "windows-latest", "actions/checkout@v7", "submodules: 'recursive'",
              "actions/upload-artifact@v7", "ExtPeak_Mainline_Installer",
              "ExtPeak_Mainline_PortableBinaries", "ExtPeak_Mainline_DebugSymbols",
              "ExtPeak_Mainline_BuildLog", "!cancelled()", "choco install innosetup"]:
    check(f"fase8:workflow:{token}", token in workflow)
for rel, tokens in [
    ("crates/extpeak-core/src/format.rs", ["TarZst", "Gzip", "Zstd"]),
    ("crates/extpeak-core/src/backend.rs", ["volume_size"]),
    ("crates/extpeak-core/src/writer.rs", ["split_archive", "finalize_create_split", "div_ceil"]),
    ("crates/extpeak-core/src/tar_backend.rs", ["write_stream", "zstd_level", "TarZst", "std::io::pipe"]),
    ("crates/extpeak-core/src/hash.rs", ["HashAlgorithm", "hash_file", "Blake2b512", "CRC_TABLE"]),
    ("crates/extpeak-core/src/smart.rs", ["smart_dest", "first_component"]),
    ("crates/extpeak-app/src/cli.rs", ["hash_cli", "parse_volume_size", "--smart", "--algo", 'Some("hash") | Some("h")', 'Some("list") | Some("l")']),
    ("crates/extpeak-app/src/settings.rs", ["smart_extraction", "open_folder_after_extract"]),
    ("crates/extpeak-app/src/app.rs", ["hash_window", "open_hash_dialog", "create_volume_mb", "parse_volume_mb", "extract_smart", "open_folder", "FINGERPRINT", "TarZst"]),
    ("crates/extpeak-app/src/i18n.rs", ["smart_extraction", "open_folder_after", "volume_size", "stream_single_file"]),
]:
    src = read(rel)
    for token in tokens:
        check(f"fase8:{rel}:{token}", token in src)
for dep in ['md-5 = "0.10"', 'sha1 = "0.10"', 'sha2 = "0.10"', 'blake2 = "0.10"']:
    check(f"fase8:cargo:{dep}", dep in cargo)
for rel in ["crates/extpeak-core/src/hash.rs", "crates/extpeak-core/src/smart.rs"]:
    prod = read(rel).split("#[cfg(test)]")[0]
    check(f"fase8:tanpa-unwrap:{rel}", ".unwrap()" not in prod and ".expect(" not in prod)
mockup8 = read("docs/mockup/extpeak-fase8-mockup.html")
for token in ["Ukuran volume", "SHA-256", "Ekstraksi cerdas", "Buka folder sesudah ekstraksi", "TAR.ZST"]:
    check(f"fase8:mockup:{token}", token in mockup8)

if binary.is_file():
    with tempfile.TemporaryDirectory() as td:
        td = Path(td)
        abc = td / "abc.txt"
        abc.write_bytes(b"abc")
        r = subprocess.run([str(binary), "hash", str(abc)], capture_output=True, text=True)
        check("fase8:cli-hash-exit-0", r.returncode == 0, r.stderr)
        check("fase8:cli-hash-sha256", "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad" in r.stdout, r.stdout)
        check("fase8:cli-hash-crc32", "352441c2" in r.stdout, r.stdout)
        r = subprocess.run([str(binary), "h", str(abc), "--algo", "md5"], capture_output=True, text=True)
        check("fase8:cli-h-alias", r.returncode == 0 and "900150983cd24fb0d6963f7d28e17f72" in r.stdout, r.stdout + r.stderr)
        data = td / "data.txt"
        data.write_bytes(b"halo stream")
        gz = td / "data.txt.gz"
        r = subprocess.run([str(binary), "a", str(gz), str(data)], capture_output=True, text=True)
        check("fase8:cli-buat-gz", r.returncode == 0 and gz.is_file(), r.stderr)
        out = td / "out-gz"
        r = subprocess.run([str(binary), "x", str(gz), "-o", str(out)], capture_output=True, text=True)
        check("fase8:cli-ekstrak-gz", r.returncode == 0 and (out / "data.txt").read_bytes() == b"halo stream", r.stderr)
        srcdir = td / "proyek"
        srcdir.mkdir()
        (srcdir / "a.txt").write_text("isi proyek")
        split_zip = td / "belah.zip"
        r = subprocess.run([str(binary), "a", str(split_zip), str(srcdir), "-v", "128"], capture_output=True, text=True)
        check("fase8:cli-split", r.returncode == 0 and (td / "belah.zip.001").is_file() and not split_zip.exists(), r.stderr)
        r = subprocess.run([str(binary), "l", str(td / "belah.zip.001")], capture_output=True, text=True)
        check("fase8:cli-list-volume", r.returncode == 0 and "a.txt" in r.stdout, r.stdout + r.stderr)
        smart_zip = td / "satu.zip"
        with zipfile.ZipFile(smart_zip, "w") as z:
            z.writestr("proyek/a.txt", "satu akar")
        r = subprocess.run([str(binary), "x", str(smart_zip), "--smart"], capture_output=True, text=True)
        check("fase8:cli-smart-satu-akar", r.returncode == 0 and (td / "proyek" / "a.txt").read_text() == "satu akar", r.stderr)
        multi_zip = td / "multi.zip"
        with zipfile.ZipFile(multi_zip, "w") as z:
            z.writestr("x.txt", "x")
            z.writestr("y.txt", "y")
        r = subprocess.run([str(binary), "x", str(multi_zip), "--smart"], capture_output=True, text=True)
        check("fase8:cli-smart-multi-akar", r.returncode == 0 and (td / "multi" / "x.txt").read_text() == "x", r.stderr)


# ---------------- Fase 9+10: format baru + UI Windows 11 ----------------
for rel in [
    "crates/extpeak-core/src/legacy_backend.rs",
    "crates/extpeak-core/src/iso_backend.rs",
    "crates/extpeak-core/src/stream2_backend.rs",
    "crates/extpeak-core/tests/fase9_formats.rs",
    "docs/mockup/extpeak-win11-mockup.html",
]:
    check(f"fase9:file:{rel}", (ROOT / rel).is_file())
for rel, tokens in [
    ("crates/extpeak-core/src/format.rs", ["ArchiveFormat::Cab", "ArchiveFormat::Arj", "ArchiveFormat::Lzh", "ArchiveFormat::UnixZ", "ArchiveFormat::Iso", "ArchiveFormat::Jar", "ArchiveFormat::Uue", "ArchiveFormat::Lzip", "ArchiveFormat::Zipx", "sfx_offset", "CD001"]),
    ("crates/extpeak-core/src/backend.rs", ["LegacyBackend", "IsoBackend", "Stream2Backend"]),
    ("crates/extpeak-core/src/rar_backend.rs", ["rars::Builder", "ArchiveVersion::Rar50", "write_to_path"]),
    ("crates/extpeak-app/src/theme.rs", ["0x00, 0x67, 0xC0", "0x4C, 0xC2, 0xFF", "R_CONTROL: u8 = 4", "R_CARD: u8 = 8"]),
    ("crates/extpeak-app/src/app.rs", ["NavView", "nav_item", "home_view", "history_view", "apply_mica_backdrop", "ArchiveFormat::Rar", "ArchiveFormat::Lzip"]),
    ("crates/extpeak-app/src/i18n.rs", ["nav_home", "nav_archive", "home_recent", "home_quick"]),
    ("crates/extpeak-app/src/cli.rs", ["ArchiveFormat::Rar", "ArchiveFormat::Lzip"]),
    ("crates/extpeak-app/src/windows_integration.rs", ['"cab"', '"iso"', '"jar"', '"zipx"']),
    ("README.md", ["RAR5", "CAB", "ISO 9660", "LZIP"]),
]:
    src = read(rel)
    for token in tokens:
        check(f"fase9:{rel}:{token}", token in src)
for dep in ['unarc-rs = { version = "0.8", default-features = false }', 'hadris-iso = { version = "2"', '"encryption", "write"']:
    check(f"fase9:cargo:{dep}", dep in cargo)
for rel in ["crates/extpeak-core/src/legacy_backend.rs", "crates/extpeak-core/src/iso_backend.rs", "crates/extpeak-core/src/stream2_backend.rs"]:
    prod = read(rel).split("#[cfg(test)]")[0]
    check(f"fase9:tanpa-unwrap:{rel}", ".unwrap()" not in prod and ".expect(" not in prod)
mockup9 = read("docs/mockup/extpeak-win11-mockup.html")
for token in ["Beranda", "Riwayat", "Mica", "RAR", "LZIP"]:
    check(f"fase9:mockup:{token}", token in mockup9)
fixtures = ROOT / "crates/extpeak-core/tests/fixtures/fase9"
for name in ["stored.arj", "method1.arj", "license_none.cab", "license_mszip.cab", "license_lzx21.cab", "LICENSE.Z", "LICENSE.txt"]:
    check(f"fase9:fixture:{name}", (fixtures / name).is_file())

if binary.is_file():
    with tempfile.TemporaryDirectory() as td:
        td = Path(td)
        src = td / "isi.txt"
        src.write_bytes(b"isi fase9")
        rar = td / "uji.rar"
        r = subprocess.run([str(binary), "a", str(rar), str(src)], capture_output=True, text=True)
        check("fase9:cli-buat-rar", r.returncode == 0 and rar.is_file(), r.stderr)
        out = td / "out-rar"
        r = subprocess.run([str(binary), "x", str(rar), "-o", str(out)], capture_output=True, text=True)
        check("fase9:cli-ekstrak-rar", r.returncode == 0 and (out / "isi.txt").read_bytes() == b"isi fase9", r.stderr)
        lz = td / "isi.txt.lz"
        r = subprocess.run([str(binary), "a", str(lz), str(src)], capture_output=True, text=True)
        check("fase9:cli-buat-lzip", r.returncode == 0 and lz.is_file(), r.stderr)
        out = td / "out-lz"
        r = subprocess.run([str(binary), "x", str(lz), "-o", str(out)], capture_output=True, text=True)
        check("fase9:cli-ekstrak-lzip", r.returncode == 0 and (out / "isi.txt").read_bytes() == b"isi fase9", r.stderr)
        for fixture, entry in [("license_none.cab", "LICENSE"), ("stored.arj", "LICENSE"), ("LICENSE.Z", "LICENSE")]:
            out = td / f"out-{fixture}"
            r = subprocess.run([str(binary), "x", str(fixtures / fixture), "-o", str(out)], capture_output=True, text=True)
            ok = r.returncode == 0 and (out / entry).read_bytes() == (fixtures / "LICENSE.txt").read_bytes()
            check(f"fase9:cli-ekstrak-{fixture}", ok, r.stderr)
        uue = td / "uji.uue"
        uue.write_bytes(b"begin 644 halo.txt\n#0V%T\n`\nend\n")
        out = td / "out-uue"
        r = subprocess.run([str(binary), "x", str(uue), "-o", str(out)], capture_output=True, text=True)
        check("fase9:cli-ekstrak-uue", r.returncode == 0 and (out / "halo.txt").read_bytes() == b"Cat", r.stderr)
        jar = td / "uji.jar"
        with zipfile.ZipFile(jar, "w") as z:
            z.writestr("isi.txt", "isi jar")
        r = subprocess.run([str(binary), "l", str(jar)], capture_output=True, text=True)
        check("fase9:cli-list-jar", r.returncode == 0 and "isi.txt" in r.stdout, r.stdout + r.stderr)
        sfx = td / "setup.exe"
        sfx.write_bytes(b"MZ" + bytes(510) + jar.read_bytes())
        out = td / "out-sfx"
        r = subprocess.run([str(binary), "x", str(sfx), "-o", str(out)], capture_output=True, text=True)
        check("fase9:cli-ekstrak-sfx", r.returncode == 0 and (out / "isi.txt").read_text() == "isi jar", r.stderr)

print(f"\n{PASSES} PASS, {len(FAILURES)} FAIL")
if FAILURES:
    print("Gagal:", ", ".join(FAILURES))
    sys.exit(1)
