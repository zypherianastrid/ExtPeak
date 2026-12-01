# Ledger Fase 9+10 — Format lengkap + UI Windows 11 (2026-12-01)

## Permintaan user

Tambah support: RAR (ekstrak+buat), ZIP (ekstrak+buat), 7Z, CAB, ARJ,
LZH, TAR, GZIP, TAR.GZ, BZIP2, TAR.BZ2, XZ, Z, ISO, JAR, UUE;
tambahan Zstandard, LZIP, ZIPX, Multipart .001, Self-extracting .exe;
lalu redesign total UI seperti app bawaan Windows 11 (referensi
CommunityToolkit/Windows, WinUI-Gallery, panduan Microsoft).

## Keputusan

1. **Kunci "RAR tidak boleh dibuat" (2026-11-30) dicabut** oleh
   permintaan eksplisit user 2026-12-01. RAR dibuat via fitur `write`
   crate murni-Rust `rars` (output RAR5, password + enkripsi header,
   split via mekanisme volume ExtPeak).
2. **UI tetap Rust+egui; bahasa desain Fluent/WinUI diterapkan di
   egui.** Menulis ulang ke C# WinUI membuang core Rust dan melanggar
   kunci murni-Rust. Token: aksen #0067C0/#4CC2FF, latar Mica
   #F3F3F3/#202020, radius 4/8/8, NavigationView rail
   (Beranda/Arsip/Riwayat/Pengaturan), CommandBar, ContentDialog,
   kartu Settings. Backdrop Mica DWM (DWMSBT_MAINWINDOW) dipasang di
   Windows; panel egui tetap opak sehingga translusensi penuh tidak
   diklaim.
3. Implementasi format murni Rust: CAB/ARJ/LZH/Z via `unarc-rs`
   (default-features=false, fitur zstd C dimatikan), ISO via
   `hadris-iso`, LZIP via `lzma-rust2`, UUE decoder streaming
   tulisan sendiri, JAR/ZIPX via ZipBackend, SFX: pindai tanda
   tangan ZIP/7Z/RAR tertanam sesudah stub MZ (ekstrak saja; membuat
   SFX di luar scope).

## Batasan jujur per format

- CAB Quantum tidak didukung unarc-rs → error Unsupported jelas.
- ARJ GOST-256 (ARJCRYPT) tidak didukung.
- ISO: blok 2048 ISO9660 (+Joliet/Rock Ridge bila ada); UDF tidak.
- RAR buat: RAR5 saja; kompatibilitas WinRAR asli belum teruji.
- SFX: hanya ekstrak; tidak membuat stub .exe.

## Review independen

1 Critical + 7 Important + 9 Minor. Critical (walk ISO siklik) dan
Important 1-7 diperbaiki: visited-set extent ISO + cap entri;
VolumeReader untuk legacy/ISO/stream2 + RAR .001 mentah; batas
finite unarc + ukuran Z aktual; UUE ketat (terminator wajib, baris
pendek/terpotong gagal); urutan deteksi magic kuat dulu; guard busy
pick_archive; filter dialog Buka diperluas; progress tulis RAR via
adapter WriteProgress (batal di tengah tulis rars tidak bisa
diinterupsi — dihormati sesudah tulis dengan membuang hasil).
Minor yang diperbaiki: pemetaan level RAR, ukuran folder ISO 0,
kegagalan baca ISO per entri, nama UUE ber-spasi, strip .lzip,
Mica tema System mengikuti resolusi egui, focus ring nav, dokumen
basi. Test regresi baru: split RAR/LZIP, rantai .001 CAB, UUE
terpotong, ukuran Z, TAR bernama MSCF, ISO siklik.

## Verifikasi (3 tahap 2026-11-30, run segar)

- Tahap 1 syntax: cargo check Linux + MSVC 0 error, py_compile OK,
  YAML workflow OK, HTML mockup OK, build.bat CRLF
  (`verifikasi/fase9/tahap1-syntax.txt`).
- Tahap 2 Python: 441 PASS, 0 FAIL (`tahap2-python.txt`).
- Tahap 3 adaptif: cargo test 122/122 (18 test Fase 9), clippy
  -D warnings bersih, build release exit 0, GUI Xvfb 7 screenshot
  (Beranda, Arsip, Riwayat, Buat, Ekstrak, Hash, Pengaturan).
- cargo tree MSVC: hanya windows-sys (binding Rust) + libbz2-rs-sys
  (implementasi Rust) — tidak ada library C yang dikompilasi.

## Gate visual vs mockup

Sesuai: NavigationView rail + bilah aksen, CommandBar, kartu
Beranda, dialog radius 8, aksen Fluent. Penyimpangan tercatat:
rail 268px (mockup 240px, mengikuti sidebar lama), arsip terakhir
sebagai baris kartu penuh (mockup grid tile), Pengaturan tetap
dialog kartu (mockup halaman penuh).

## Belum terverifikasi

- Semua yang hanya bisa dibuktikan di Windows asli: kompatibilitas
  WinRAR atas RAR5 hasil rars, backdrop Mica DWM, installer/CI.
