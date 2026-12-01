# ExtPeak Fase 8 (NanaZip batch 1 + installer + workflow) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** build.bat menghasilkan installer exe x64 terverifikasi, workflow BuildBinaries ala NanaZip, dan batch fitur NanaZip pertama (stream create, TAR.ZST, split volume, hash, Smart Extraction, open-after, alias CLI).

**Architecture:** Backend format tetap di balik trait `ArchiveBackend`; stream create masuk `StreamBackend`, split volume sebagai langkah pasca-finalize bersama di `writer.rs`, hash sebagai modul core `hash.rs`, Smart Extraction sebagai fungsi murni core. GUI hanya menambah kontrol sesuai mockup Fase 8.

**Tech Stack:** Rust stable, eframe/egui 0.36, ruzstd 0.9 (encode), RustCrypto md-5/sha1/sha2/blake2 (pure), Inno Setup 6, GitHub Actions windows-latest.

**Spec:** `docs/superpowers/specs/2026-12-01-extpeak-nanazip-parity-design.md`

**UI Mockup:** `docs/mockup/extpeak-fase8-mockup.html`

## Global Constraints

- Pure Rust: tanpa library C/C++ yang dibundel, tanpa DLL pihak ketiga.
- Target hanya `x86_64-pc-windows-msvc`; GUI eframe/egui.
- Original ZIP basis tidak diubah; backup `.bak-2026-12-01-fase8` sebelum edit destruktif.
- Verifikasi 3 tahap 2026-11-30 berurutan sebelum serah-terima + semua screenshot + ZIP.
- Password tidak pernah ditulis ke log/disk; `zeroize` dipertahankan.

## Review Focus

- Volume split: arsip tepat kelipatan ukuran volume tidak menghasilkan volume kosong ekstra.
- Stream create: sumber folder / multi-sumber ditolak jelas, bukan arsip korup.
- Smart Extraction: arsip satu folder akar tidak membuat folder ganda; arsip `..zip` memakai fallback stem aman.
- Hash file kosong dan file besar streaming (tidak memuat utuh ke RAM).
- build.bat: ISCC absen + winget absen gagal jelas tanpa mengklaim installer jadi.

---

### Task 1: Rencana + mockup (gerbang UI)

**Files:**
- Create: `docs/superpowers/specs/2026-12-01-extpeak-nanazip-parity-design.md`
- Create: `docs/superpowers/plans/2026-12-01-extpeak-fase8-nanazip.md`
- Create: `docs/mockup/extpeak-fase8-mockup.html`

- [ ] Mockup memuat dialog Buat, Hash, Ekstrak, Pengaturan dengan data nyata.

### Task 2: build.bat installer x64 + workflow NanaZip

**Files:**
- Modify: `build.bat` (CRLF; tahap 1–4; winget auto-install ISCC; portable ke dist; verifikasi installer + SHA256)
- Create: `.github/workflows/BuildBinaries.yml` (name Build Binaries; push/PR paths-ignore Documents/**, **/*.md; windows-latest; upload Installer/Portable/BuildLog/DebugSymbols)

**Interfaces:**
- Produces: `dist\ExtPeak-Setup-0.1.0-x64.exe`, `dist\ExtPeak-Portable-x64\extpeak.exe`

- [ ] Python test memeriksa token build.bat + workflow sebelum/sesudah (RED→GREEN).

### Task 3: Core — stream create + TAR.ZST + split volume

**Files:**
- Modify: `crates/extpeak-core/src/format.rs` (`can_create` += TarZst, Gzip, Xz, Bzip2, Zstd)
- Modify: `crates/extpeak-core/src/backend.rs` (`CreateOptions.volume_size: Option<u64>`)
- Modify: `crates/extpeak-core/src/writer.rs` (`split_archive`, `finalize_create_split`)
- Modify: `crates/extpeak-core/src/tar_backend.rs` (TarZst create via temp+ruzstd; StreamBackend::create satu file)
- Modify: `crates/extpeak-core/src/zip_backend.rs`, `sevenz_backend.rs` (split pasca-finalize)
- Test: `crates/extpeak-core/tests/create_backends.rs`, `format_detect.rs`

**Interfaces:**
- Produces: `split_archive(dest: &Path, size: u64) -> Result<Vec<PathBuf>>`

- [ ] Test RED: create .gz/.xz/.bz2/.zst/.tar.zst roundtrip; split zip 128 B → ≥2 volume → ekstrak dari .001 utuh; split tepat kelipatan tanpa volume kosong.

### Task 4: Core — hash + Smart Extraction

**Files:**
- Create: `crates/extpeak-core/src/hash.rs` (`HashAlgorithm`, `hash_reader`, `hash_file`)
- Create: `crates/extpeak-core/src/smart.rs` (`smart_dest`)
- Modify: `Cargo.toml`, `crates/extpeak-core/Cargo.toml`, `lib.rs`
- Test: `crates/extpeak-core/tests/hash_smart.rs`

- [ ] Test RED: vektor "abc" CRC32/MD5/SHA1/SHA256/SHA512/BLAKE2b; smart_dest satu-folder-akar vs multi-akar vs satu-file.

### Task 5: App — CLI + GUI delta mockup

**Files:**
- Modify: `crates/extpeak-app/src/cli.rs` (`hash`/`h`, alias `l`/`t`, format .gz/.xz/.bz2/.zst/.tar.zst, `-v`, `x --smart`)
- Modify: `crates/extpeak-app/src/settings.rs` (`smart_extraction`, `open_folder_after_extract`)
- Modify: `crates/extpeak-app/src/i18n.rs` (string baru ID/EN)
- Modify: `crates/extpeak-app/src/app.rs` (format stream + field volume di dialog Buat; toggle Smart di dialog Ekstrak; tombol+dialog Hash; toggle Pengaturan; open folder sesudah ekstrak sukses)

- [ ] Screenshot Xvfb: Buat, Hash, Ekstrak, Pengaturan dibandingkan mockup (gate visual).

### Task 6: Verifikasi 3 tahap + serah-terima

- [ ] Tahap 1: `cargo check` Linux+MSVC, `python -m py_compile`, YAML/HTML parse, CRLF build.bat.
- [ ] Tahap 2: `python tests/test_extpeak.py` semua file/skenario/fitur.
- [ ] Tahap 3: `cargo test`, clippy, build release, GUI Xvfb + screenshot.
- [ ] ZIP + SHA256 + `unzip -t`, semua screenshot terlampir.
