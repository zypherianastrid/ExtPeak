# ExtPeak

<p align="center">
  <strong>Aplikasi pengelola arsip dan ekstraksi modern untuk Windows 10/11 64-bit — ditulis murni dengan Rust.</strong><br>
  Portable · 100% Offline · Tanpa Telemetri · Tanpa Library C/C++ atau DLL Pihak Ketiga
</p>

<p align="center">
  <a href="https://github.com/zypherianastrid/ExtPeak/releases"><img src="https://img.shields.io/github/v/release/zypherianastrid/ExtPeak?style=flat-square&color=0067C0" alt="Release"></a>
  <img src="https://img.shields.io/badge/Platform-Windows%2010%2F11%20x64-0078D4?style=flat-square" alt="Platform">
  <img src="https://img.shields.io/badge/Language-Rust%20(eframe%2Fegui)-DEA584?style=flat-square" alt="Rust">
  <img src="https://img.shields.io/badge/License-MIT-green?style=flat-square" alt="License">
</p>

---

## Pengenalan

**ExtPeak** adalah software arsip dan ekstraksi file modern untuk **Windows 10/11 64-bit** yang dirancang dengan antarmuka minimalis ala **Windows 11 (Fluent / WinUI 3)** dan dibangun sepenuhnya menggunakan **Rust murni** (`eframe`/`egui`).

ExtPeak hadir sebagai satu file `.exe` portable yang ringan, cepat, aman, dan bekerja **100% offline** tanpa telemetri, tanpa iklan, serta tanpa ketergantungan pada library C/C++ atau DLL eksternal.

### Mengapa ExtPeak?
- **Pure Rust & Portable**: Satu binary `extpeak.exe` yang siap dijalankan di mana saja tanpa instalasi wajib.
- **Tampilan Modern Windows 11**: Mendukung tema **Terang**, **Gelap**, dan **Ikuti Sistem**, tipografi **Segoe UI**, serta transisi antarmuka yang halus.
- **Keamanan Ketat**: Dilengkapi proteksi anti **Zip Slip**, deteksi **Zip Bomb**, perlindungan symlink/junction, pembersihan password di memori dengan `zeroize`, serta penerusan *Mark-of-the-Web (MotW)*.
- **GUI & CLI Lengkap**: Nyaman dipakai melalui antarmuka grafis maupun skrip/terminal dengan alias ala 7-Zip (`l`, `t`, `x`, `a`, `h`).

---

## Tangkapan Layar

### Beranda & Riwayat Arsip
![Beranda ExtPeak](docs/screenshots/beranda.png)

### Penjelajah Arsip (Tema Gelap & Terang)
| Tema Gelap | Tema Terang |
| :---: | :---: |
| ![Explorer Dark](docs/screenshots/explorer-dark.png) | ![Explorer Light](docs/screenshots/explorer-light.png) |

### Pengaturan
![Pengaturan ExtPeak](docs/screenshots/pengaturan.png)

---

## Unduh & Instalasi

Unduh binary `extpeak.exe` siap pakai dari halaman **[GitHub Releases](https://github.com/zypherianastrid/ExtPeak/releases)**:

1. Unduh `extpeak.exe` dari release terbaru.
2. Jalankan langsung sebagai aplikasi **portable** (tidak perlu instalasi).
3. *(Opsional)* Aktifkan integrasi menu konteks Windows Explorer dan asosiasi file langsung dari tab **Pengaturan** di dalam aplikasi.

---

## Format yang Didukung

| Format | Ekstrak | Buat | Keterangan |
| :--- | :---: | :---: | :--- |
| **ZIP** | Ya | Ya | Termasuk enkripsi AES-256 & multi-volume `.z01` / `.001` |
| **7Z** | Ya | Ya | LZMA2, AES-256, dan enkripsi header |
| **TAR / TAR.GZ / TAR.XZ / TAR.BZ2 / TAR.ZST** | Ya | Ya | Termasuk rantai volume `.001` |
| **GZ / XZ / BZ2 / ZST** | Ya | Ya | Stream kompresi satu file |
| **RAR4 / RAR5** | Ya | Ya (RAR5) | Mendukung arsip berpassword dan multi-volume native |
| **LZIP** | Ya | Ya | Stream terkompresi |
| **CAB** | Ya | Tidak | MSZIP, LZX, tanpa kompresi |
| **ISO 9660** | Ya | Tidak | Image disk ISO |
| **ARJ / LZH / LHA / Z / JAR / ZIPX / UUE** | Ya | Tidak | Berbagai format arsip klasik & khusus |
| **Self-extracting `.exe`** | Ya | Tidak | Arsip ZIP/7Z/RAR tertanam |

> Format dideteksi terutama dari *magic bytes*; ekstensi hanya dipakai untuk membedakan stream tunggal dari TAR terkompresi (misalnya `.gz` vs `.tar.gz`).

---

## Fitur Utama

- **Penjelajah Isi Arsip Cepat**: Navigasi folder bertingkat, *breadcrumb*, kolom Nama/Ukuran/Terkompresi/Tanggal/CRC, pengurutan (*sort*), pencarian real-time (`Ctrl+F`), dan *multi-select* — tetap responsif untuk **100.000+ entri**.
- **Ekstraksi Fleksibel & Cerdas**: Ekstrak semua atau item terpilih dengan mode *Smart Extraction* (menghindari folder ganda otomatis), dialog konflik (Timpa / Lewati / Ganti Nama), serta opsi **buka folder otomatis** setelah ekstraksi selesai.
- **Pembuatan Arsip & Split Volume**: Buat arsip ZIP, RAR5, 7Z, TAR (+ GZ/XZ/BZ2/ZST), maupun stream tunggal dengan pilihan level kompresi, proteksi password, enkripsi header, dan pembelahan multi-volume (`.001`, `.002`, ...).
- **Uji Integritas & Antrean Job**: Verifikasi integritas arsip sebelum ekstrak, antrean beberapa pekerjaan berurutan dengan progress per file + total, kecepatan, ETA, jeda (*pause*), dan batal (*cancel*).
- **Hash File Terintegrasi**: Hitung checksum **CRC32, MD5, SHA-1, SHA-256, SHA-512, dan BLAKE2b** melalui dialog GUI maupun CLI.
- **Bilingual & Adaptif**: Mendukung bahasa **Indonesia** dan **English**, tema **Terang / Gelap / Ikuti Sistem** dengan pergantian instan, serta penyimpanan pengaturan otomatis.
- **Integrasi Windows Explorer**: Menu konteks dan asosiasi file opsional per-user (`HKCU`) yang tidak memaksa mengubah aplikasi default Anda.

---

## Keamanan

- **Anti Zip Slip**: Path absolut, traversal `..`, dan *drive letter* di dalam entri arsip ditolak.
- **Perlindungan Symlink/Junction**: Tautan tidak diikuti keluar dari direktori tujuan ekstraksi.
- **Deteksi Zip Bomb**: Mendeteksi rasio kompresi mencurigakan dan meminta konfirmasi pengguna sebelum melanjutkan.
- **Sanitasi Path Windows**: Menangani nama file terlarang Windows dan *Alternate Data Streams (ADS)*.
- **Proteksi Password**: Password tidak pernah ditulis ke disk atau log, dan dihapus dari memori menggunakan `zeroize`.
- **Ketahanan Error**: File parsial dibersihkan saat proses gagal/dibatalkan, dan arsip rusak tidak menyebabkan aplikasi crash.

---

## Penggunaan CLI

```text
extpeak                              Buka GUI
extpeak <arsip>                      Buka GUI dengan arsip tertentu
extpeak list <arsip>                 Tampilkan daftar isi arsip (alias: l)
extpeak test <arsip>                 Uji integritas arsip (alias: t)
extpeak x <arsip> [-o <folder>] [-p <password>] [--allow-suspicious] [--here] [--to-folder] [--smart]
extpeak a <arsip> <file...> [-p <password>] [--level N] [--encrypt-header] [-v <ukuran>]
extpeak hash <file> [--algo crc32,md5,sha1,sha256,sha512,blake2b]   (alias: h)
extpeak --unregister-integration     Hapus menu konteks & asosiasi Explorer
extpeak --set-integration-toggles context-menu=on/off associations=on/off
```

---

## Build dari Source

Membutuhkan **Rust stable** (MSRV 1.93+) dan target `x86_64-pc-windows-msvc`:

```bash
rustup target add x86_64-pc-windows-msvc
cargo build --release --target x86_64-pc-windows-msvc
```

Binary hasil kompilasi akan tersedia di `target/x86_64-pc-windows-msvc/release/extpeak.exe` (atau `target/release/extpeak.exe` bila build tanpa flag `--target`).

Untuk membuat paket portable dan installer Windows (Inno Setup 6), jalankan `build.bat` untuk menghasilkan paket di folder `dist\`.

---

## English Summary

**ExtPeak** is a pure-Rust archive and extraction tool for 64-bit Windows 10/11 featuring a modern Windows 11-inspired UI (`eframe`/`egui`). It supports ZIP, 7Z, TAR (including TAR.ZST), single-file GZ/XZ/BZ2/ZST/LZIP streams, and extraction for RAR4/RAR5, CAB, ISO 9660, ARJ, LZH, and more — with password encryption, split-volume creation, file hashing, smart extraction, integrity testing, a job queue, instant light/dark themes, Indonesian/English UI, per-user Explorer integration, and a full CLI.

---

## Lisensi

Proyek ini dirilis di bawah lisensi [MIT](Cargo.toml).
