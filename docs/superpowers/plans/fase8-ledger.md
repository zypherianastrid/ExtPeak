# Ledger Fase 8 — Paritas NanaZip batch 1 + installer + workflow

Basis: ZIP Fase7 user (`ExtPeak-Fase7-UI-Redesign.zip`), work dir `~/workspace/extpeak-fase8/extpeak_src`.

## Isi
- `build.bat` 4 tahap: build MSVC x64, portable `dist\ExtPeak-Portable-x64\`, ISCC via PATH + 3 lokasi + winget auto-install, verifikasi installer + SHA256. Penyebab portable-only lama: ISCC tidak ditemukan membuat script berhenti sesudah cargo build.
- `.github/workflows/BuildBinaries.yml` pola NanaZip (name, trigger paths-ignore, windows-latest, checkout submodules recursive, artifact Installer/Portable/BuildLog/DebugSymbols). Deviasi disengaja: step `cargo test --locked` (NanaZip tidak punya step test) dan toolchain Rust menggantikan MSBuild/NuGet.
- Core: buat TAR.ZST + stream GZ/XZ/BZ2/ZST (satu file), split volume `.001` (semua backend create), hash CRC32/MD5/SHA-1/SHA-256/SHA-512/BLAKE2b, `smart_dest`.
- GUI/CLI: dialog Hash (async), toggle Smart Extraction + buka folder sesudah ekstraksi, field volume MB, alias `l`/`t`/`h`, `x --smart`, `a -v`.
- Review independen: 1 Critical (panic ruzstd ZST stream) + 4 Important (error hapus volume lama ditelan, cleanup rename split, volume lama ikut terarsip, hash GUI sinkron) — semua diperbaiki + test regresi.

## Verifikasi akhir segar (2026-12-01)
- Tahap 1: `cargo check` Linux + MSVC 0 error, py_compile OK, YAML workflow OK, HTML mockup OK, build.bat CRLF OK.
- Tahap 2: Python 366 PASS 0 FAIL (termasuk perilaku CLI hash/stream/split/smart terhadap biner release).
- Tahap 3: `cargo test` 104/104, clippy `-D warnings` bersih, build release exit 0, GUI Xvfb screenshot Explorer/Buat/Hash/Ekstrak/Pengaturan.
- Gate visual vs mockup Fase8: sesuai substansi; deviasi tertulis — segmented format dua baris (6+5) agar label terbaca pada lebar minimum, bukan satu baris wrap.
- Jujur belum terverifikasi: compile ISCC + install/uninstall + `build.bat` end-to-end di Windows asli (CI windows-latest yang membuktikannya); encode ZST terbatas level ruzstd Uncompressed/Fastest; workflow belum pernah berjalan di GitHub.

## Roadmap paritas NanaZip berikutnya
Fase 9: ekstrak CPIO, AR/DEB, LZMA stream, Z/LZW, Brotli, LZ4, asar, WASM, Base64. Fase 10: CAB, ISO9660/UDF, RPM, XAR, SquashFS, WIM. Fase 11: update/delete/rename dalam arsip, SFX 7Z, benchmark, komentar arsip, mode path ekstrak, switch CLI 7z penuh. Fase 12: context menu Windows 11, Mica, policy, MSIX + ARM64, CFG/CET. Format disk-image menyusul per format dengan fixture nyata.
