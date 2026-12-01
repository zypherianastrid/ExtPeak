# ExtPeak — Paritas NanaZip: Desain

Tanggal: 2026-12-01
Basis: `ExtPeak-Fase7-UI-Redesign.zip` (lampiran user, 140 file)
Referensi: NanaZip (M2Team/NanaZip, commit `ab15fa4`) — fork 7-Zip untuk Windows modern

## Permintaan user

1. `build.bat` hanya menghasilkan exe portable; harus bisa menghasilkan
   installer exe 64-bit.
2. Tambahkan semua fitur NanaZip.
3. Workflow dibuat persis seperti NanaZip.

## Diagnosis build.bat (bukti dari ZIP basis)

`build.bat` basis (44 baris) sebenarnya sudah mencoba installer:
`cargo build --release --target x86_64-pc-windows-msvc`, lalu
`:find_iscc` memeriksa 3 lokasi Inno Setup 6, lalu menjalankan ISCC
ke `installer\extpeak.iss` (OutputDir `..\dist`,
`ExtPeak-Setup-0.1.0-x64.exe`).

Penyebab hasil hanya portable: bila ISCC tidak ditemukan, script
`exit /b 1` sesudah cargo build selesai. Yang tertinggal hanya
`target\x86_64-pc-windows-msvc\release\extpeak.exe` (portable),
tanpa `dist\` installer, dan script tidak memasang Inno Setup
sendiri serta tidak memverifikasi file installer benar-benar ada.
Perbaikan Fase 8: cari ISCC (PATH + 3 lokasi), pasang otomatis via
winget bila belum ada, salin portable ke `dist\`, verifikasi
installer ada + cetak SHA256, exit 0 hanya bila installer terbentuk.

## Klasifikasi kesulitan

```
Tingkat: Sangat Berat (program paritas penuh); Fase 8 Sangat Berat
Alasan: paritas NanaZip = 40+ format unpack, 10+ codec, 40 hash,
  SFX, file-manager ops, MSIX/ARM64 — jauh di atas 6 jam.
  Fase 8 menyentuh ~15 file, 6 fitur, dependensi baru RustCrypto.
Rekomendasi: Fase 8 4–6 jam (selesai ±11:06 WIB); paritas penuh
  dipecah Fase 8–12, masing-masing ≤6 jam.
Deadline pilihan user: belum dipilih; mengikuti aturan delegasi
  2026-11-18, rekomendasi dipakai dan dilaporkan.
Termasuk: kerja + 3 tahap testing 2026-11-30 + buffer 25%
Asumsi: batasan asli tetap — pure Rust, tanpa library C/C++/DLL,
  target x86_64-pc-windows-msvc, GUI eframe/egui.
Risiko: format filesystem/disk-image (NTFS/ISO/VHD/…) tidak punya
  crate pure-Rust matang untuk semuanya; fase format memakai crate
  pure-Rust terverifikasi atau parser sendiri teruji fixture.
```

## Pendekatan yang dipertimbangkan

- **A. Paritas bertahap pure Rust (dipilih).** Pertahankan codebase
  ExtPeak; tambah fitur NanaZip per fase dengan backend/crate
  pure-Rust, test fixture nyata, dan gerbang 3 tahap. Memenuhi
  batasan asli user (pure Rust, tanpa DLL C).
- **B. Bundel engine 7-Zip/NanaZip C++.** Ditolak: melanggar batasan
  pure Rust + tanpa library C/C++ dari spec asli ExtPeak, dan
  lisensi 7-Zip (LGPL + unRAR restriction) membebani distribusi.
- **C. Fork NanaZip.** Ditolak: membuang codebase Rust ExtPeak dan
  UI Fase 7 yang baru diserahkan.

## Peta paritas NanaZip → fase

Sudah ada di ExtPeak (Fase 1–7): ZIP/7Z/TAR/TAR.GZ/XZ/BZ2 buat+ekstrak,
TAR.ZST/GZ/XZ/BZ2/ZST ekstrak, RAR4/5 ekstrak, AES-256 ZIP/7Z,
enkripsi header 7Z, multi-volume ekstrak `.001`/`.z01`, uji
integritas, antrean, progress+ETA+jeda/batal, konflik file,
penjelajah+search+sort, riwayat, tema terang/gelap/sistem, i18n
ID/EN, menu konteks Explorer + asosiasi (HKCU), MOTW, anti zip
slip/bomb, CLI list/test/x/a.

Fase 8 (batch ini):
- build.bat installer x64 yang benar-benar menghasilkan installer
  (winget auto-install ISCC, verifikasi + SHA256, portable ke dist).
- `.github/workflows/BuildBinaries.yml` persis pola NanaZip:
  name "Build Binaries", push/PR paths-ignore Documents/** dan
  **/*.md, windows-latest, checkout submodules recursive, build,
  upload artifact Installer / Portable / BuildLog (!cancelled) /
  DebugSymbols.
- Buat GZIP/BZIP2/XZ/ZSTD stream tunggal + TAR.ZST (NanaZip pack
  XZ/BZIP2/GZIP + Zstandard archiver dari 7-Zip ZS).
- Buat multi-volume terbelah (split size) untuk semua format buat.
- Hash: CRC32, MD5, SHA-1, SHA-256, SHA-512, BLAKE2b-512
  (core + CLI `hash`/`h` + dialog GUI).
- Smart Extraction + Open folder after extraction (pengaturan +
  dialog ekstrak + CLI `--smart`).
- Alias CLI ala 7-Zip: `l`, `t`, `h`; create `-v<ukuran>`.

Fase 9 (format ekstrak batch 1, crate pure-Rust): CPIO, AR/DEB,
LZMA stream, Z (LZW), Brotli, LZ4, asar, WASM (daftar section),
Base64. Fase 10 (format batch 2): CAB, ISO9660/UDF, RPM, XAR,
SquashFS, WIM buat+ekstrak. Fase 11 (file-manager & CLI penuh):
update/delete/rename dalam arsip, SFX 7Z, benchmark, komentar
arsip, mode path ekstrak, switch CLI 7z lengkap. Fase 12
(Windows modern): menu konteks Windows 11 (IExplorerCommand),
Mica, kebijakan (policy), MSIX + ARM64, mitigasi CFG/CET.
Format disk-image (NTFS/FAT/EXT/VHD/VMDK/QCOW2/DMG/MSI/NSIS/CHM/
APFS/UFS/ROMFS/ZealFS/littlefs/.NET bundle) masuk fase lanjutan
per format dengan fixture nyata; tidak diklaim sebelum teruji.

Non-goal Fase 8: mengubah UI Fase 7 selain delta mockup Fase 8;
mengganti Inno Setup dengan MSIX (user meminta installer exe).

## UI Mockup

`docs/mockup/extpeak-fase8-mockup.html` — sumber visual normatif
delta Fase 8: dialog Buat (format stream + ukuran volume), dialog
Hash, dialog Ekstrak (Smart Extraction), Pengaturan (dua toggle
baru). Mengikuti prinsip UI/UX wajib dan sistem desain Fase 7.

## Batasan jujur Fase 8

- ZSTD encode memakai ruzstd pure-Rust: level efektif
  Uncompressed/Fastest (Default/Better/Best belum diimplementasikan
  ruzstd 0.9.1); level 0→Uncompressed, ≥1→Fastest.
- ISCC compile + install/uninstall hanya bisa diverifikasi penuh
  di Windows asli; di VM Linux diverifikasi statis + workflow CI
  windows-latest yang sama.
