# ExtPeak Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Bangun ExtPeak, software arsip dan ekstraksi Windows sekelas WinRAR, pure Rust (eframe/egui), offline, portable, dalam 6 fase.

**Architecture:** Cargo workspace dua crate: `extpeak-core` (logika arsip tanpa GUI, semua format di balik trait `ArchiveBackend`, streaming I/O, keamanan path terpusat) dan `extpeak-app` (egui, worker thread + channel, CLI). Operasi berat tidak pernah berjalan di UI thread.

**Tech Stack:** Rust stable edition 2021 (rustc 1.100.1 terverifikasi di VM), target `x86_64-pc-windows-msvc`, CRT statis. GUI eframe/egui 0.36.2 + egui_extras 0.36.2 + egui-phosphor 0.14.0 (kombinasi kompatibel terbaru; phosphor 0.14 mensyaratkan egui 0.36).

**Spec:** Permintaan user 2026-11-30 (ExtPeak, 6 fase, batasan teknis/format/fitur/keamanan/desain/integrasi/installer lengkap). Spec user adalah design yang disetujui; fase berikutnya menunggu konfirmasi user di akhir tiap fase.

**UI Mockup:** `docs/mockup/extpeak-mockup.html` — mockup HTML klikabel per layar/state (empty state drag & drop, penjelajah arsip, dialog ekstrak, konflik file, buat arsip, password, antrean, pengaturan; tema terang/gelap). Mockup adalah sumber visual normatif dan mengikuti `ui-ux-fixer-and-improvement/references/ui-ux-principles.md`.

## Klasifikasi & Deadline (project-difficulty-deadline)

```
Tingkat: Sangat Berat (keseluruhan) — dipecah 6 fase, tiap fase ≤6 jam
Alasan: proyek baru dari nol, workspace 2 crate, 7+ format arsip, GUI + CLI + integrasi Windows + installer; Fase 1 sendiri: ~15 file, trait + keamanan + backend ZIP + test
Rekomendasi Fase 1: Berat, 1–2 jam (60–120 menit), selesai ±23:05 WIB (mulai 21:05 WIB)
Deadline pilihan user: user memerintahkan langsung "kerjakan Fase 1" dan menunggu konfirmasi di akhir fase; rekomendasi di atas dipakai sebagai target kerja Fase 1
Termasuk: kerja + 3 tahap testing 2026-11-30 + screenshot + ZIP + buffer 25%
Asumsi: spec user final untuk Fase 1; detail yang tidak disebut diputuskan asisten (aturan 2026-11-18)
Risiko: kematangan crate RAR (Fase 3), multi-volume 7Z/ZIP, verifikasi Windows asli hanya bisa oleh user
```

## Global Constraints

- Pure Rust: tidak ada library C/C++ yang di-bundle, tidak ada DLL pihak ketiga. Binding Windows API (`windows`, `winreg`) diperbolehkan. Setiap crate: `default-features = false` lalu aktifkan hanya fitur pure-Rust; verifikasi `cargo tree` (tidak ada `cc`, tidak ada `*-sys` C).
- Target hanya Windows 10/11 64-bit (`x86_64-pc-windows-msvc`), CRT statis (`+crt-static`), 100% offline, tanpa telemetri.
- Format ekstrak+buat: ZIP, 7Z, TAR, TAR.GZ, TAR.XZ, TAR.BZ2. Ekstrak saja: RAR4/RAR5, TAR.ZST, GZ, XZ, BZ2, ZST. Tidak ada fitur kompres ke RAR. Crate `unrar` dilarang.
- Semua format di balik trait `ArchiveBackend` (list, extract, test, create). Deteksi format dari magic bytes.
- Keamanan wajib: anti Zip Slip (tolak path absolut, `..`, drive letter), jangan ikuti symlink/junction keluar folder tujuan, deteksi zip bomb (rasio + total ukuran, minta konfirmasi), nama terlarang Windows + ADS + long path, teruskan Mark-of-the-Web, password tidak ke log/disk dan di-`zeroize`, file parsial dihapus saat gagal/batal, tanpa `unwrap()` pada data arsip, arsip rusak tidak boleh crash.
- Error: `thiserror` di core, `anyhow` di app. Streaming I/O. Daftar file virtualisasi (egui_extras TableBuilder) untuk 100.000+ entri.
- UI: minimalis, sudut 8px, grid 8px, aksen teal `#0F9D8A`, tema Light/Dark/sistem, font Segoe UI sistem, ikon egui-phosphor, bahasa Indonesia + Inggris, high DPI, shortcut Ctrl+O/Ctrl+E/Ctrl+A/Ctrl+F/Esc.
- Release profile: `lto = true`, `codegen-units = 1`, `strip = true`, tanpa `panic = "abort"`.
- Verifikasi tiap fase: `cargo build`, `cargo clippy`, `cargo test` bersih + 3 tahap testing 2026-11-30 (cek syntax → Python test semua file/skenario/fitur → test adaptif) + screenshot + ZIP sebelum serah-terima fase.

## Dependensi (terverifikasi dari registry lokal + docs.rs, 2026-11-30)

| Crate | Versi | Lisensi | Alasan | Fitur pure-Rust |
|---|---|---|---|---|
| zip | 9.9.0 | MIT | Backend ZIP (baca/tulis, AES-256, Zip64) | `default-features=false`, `aes-crypto`, `deflate-flate2`, `deflate64`, `legacy-zip`, `bzip2` (=`bzip2/default`→libbz2-rs-sys), `lzma`, `xz`, `ppmd`, `zstd-rs` (=zstd/rust-backend), `time`. Fitur `zstd` (C) dan `bzip2-rs` (=`bzip2/bzip2-sys`) TIDAK dipakai |
| flate2 | 1.1.11 | MIT OR Apache-2.0 | Deflate/GZIP | `rust_backend` (miniz_oxide) |
| sevenz-rust2 | 0.27.0 | Apache-2.0 | Backend 7Z (LZMA2, AES-256, header terenkripsi) | default tanpa `zstd` (C); `deflate` memakai flate2/zlib-rs (pure Rust) |
| tar | 0.4.46 | MIT OR Apache-2.0 | Backend TAR | — |
| bzip2 | 0.6.1 | MIT OR Apache-2.0 | Codec BZ2 untuk TAR.BZ2/BZ2 | default = `libbz2-rs-sys` (pure Rust); fitur `bzip2-sys` (C) TIDAK dipakai |
| lzma-rust2 | 0.26.0 | Apache-2.0 | Codec XZ/LZMA untuk TAR.XZ/XZ | `std`, `encoder`, `xz` |
| ruzstd | 0.9.1 | MIT | Decoder ZSTD (TAR.ZST/ZST ekstrak saja) | decoder saja, sesuai scope |
| rars | 0.13.1 | Apache-2.0 | Backend RAR ekstrak/list/test saja | `default-features=false`, `encryption` (tanpa `write`) |
| thiserror | 2.0.21 | MIT OR Apache-2.0 | Error core | — |
| anyhow | 1.0.105 | MIT OR Apache-2.0 | Error app | — |
| zeroize | 1.9.2 | MIT OR Apache-2.0 | Bersihkan password dari memori | — |
| filetime | 0.2.x | MIT OR Apache-2.0 | Pulihkan mtime hasil ekstraksi | bindings OS saja |
| eframe/egui/egui_extras | 0.36.2 | MIT OR Apache-2.0 | GUI (Fase 2) | `glow` renderer |
| egui-phosphor | 0.14.0 | MIT OR Apache-2.0 | Ikon (mensyaratkan egui 0.36) | — |
| rfd | 0.18.0 | MIT | Dialog file/folder (Fase 2) | bindings OS saja |
| serde/serde_json | 1.0.229 / 1.0.154 | MIT OR Apache-2.0 | Pengaturan + riwayat (Fase 5) | — |
| windows | 0.62.2 | MIT OR Apache-2.0 | AttachConsole CLI, API Windows (Fase 4/5) | fitur minimal |
| winreg | 0.56.0 | MIT | Registry context menu/asosiasi (Fase 5) | — |

## Risiko Teknis

1. **RAR (`rars` 0.13.1):** lisensi bersih (Apache-2.0, bukan lisensi unRAR) dan dependensi pure Rust, tetapi crate muda (0.x, rilis 2026). Varian RAR5 solid, filter, enkripsi header, dan multi-volume harus dibuktikan dengan arsip uji nyata di Fase 3; varian yang gagal menampilkan pesan jelas, bukan crash.
2. **Multi-volume:** ZIP spanned dan 7Z split (`.7z.001`) tidak dijamin didukung crate; rencana: reader rantai (concatenated reader) di core + deteksi volume hilang dengan pesan jelas. RAR multi-volume lewat `rars`.
3. **ZIP metode Zstd:** hanya lewat `zstd-rs` (rust-backend libzstd-rs-sys, pure Rust). Diverifikasi dengan `cargo tree`; bila menarik C, fitur dimatikan dan entri Zstd dilaporkan tidak didukung.
4. **egui-phosphor vs egui 0.37:** phosphor 0.14 mensyaratkan egui 0.36, jadi GUI memakai 0.36.2 (stabil, kompatibel). Naik ke 0.37 menunggu phosphor kompatibel.
5. **GUI+CLI satu biner:** mode GUI tanpa console (`windows_subsystem = "windows"`) + mode CLI menampilkan output lewat `AttachConsole` (Fase 4). Build `.exe` MSVC dan installer hanya bisa diverifikasi penuh di Windows asli user; di VM Linux: `cargo check --target x86_64-pc-windows-msvc` + test Linux.
6. **Performa 100k entri:** list ZIP membaca central directory (cepat); 7Z solid dan RAR solid lambat untuk ekstrak terpilih (harus decode blok dari awal) — UI menampilkan progress jujur, bukan janji instan.
7. **Zip bomb berlapis (quine):** batas rasio/total per arsip + batas total byte tertulis saat ekstraksi; arsip bersarang tidak diekstrak rekursif otomatis.

## Review Focus

- Arsip dengan entri `../../evil`, `C:\evil`, `/abs`, `a/../../b` → entri ditolak/dilewati dengan laporan, tidak ada file tertulis di luar folder tujuan.
- Entri bernama `CON`, `NUL.txt`, `file.txt:stream` (ADS), nama berakhir titik/spasi → ditangani (rename aman + laporan), tidak gagal diam-diam.
- Arsip rusak/terpotong, CRC salah, password salah → error jelas per entri, file parsial terhapus, aplikasi tidak crash.
- Zip bomb rasio ekstrem dan total ukuran raksasa → berhenti minta konfirmasi sebelum menulis.
- Symlink/junction di folder tujuan yang menunjuk keluar → ekstraksi tidak mengikuti keluar folder tujuan.
- Nama non-UTF8/CP437 di ZIP lama → ditampilkan dan diekstrak tanpa panic.
- Arsip kosong, arsip berisi 100.000 entri, file >4 GiB (Zip64) → list/ekstrak tetap jalan streaming.

## Struktur Folder

```
extpeak/
├── Cargo.toml                  # workspace + profile.release
├── Cargo.lock
├── .cargo/config.toml          # crt-static untuk target MSVC
├── build.bat                   # Fase 6
├── README.md                   # Fase 6
├── docs/
│   ├── mockup/extpeak-mockup.html
│   └── superpowers/plans/2026-11-30-extpeak-plan.md
├── crates/
│   ├── extpeak-core/
│   │   ├── Cargo.toml
│   │   ├── src/
│   │   │   ├── lib.rs
│   │   │   ├── error.rs        # ArchiveError (thiserror)
│   │   │   ├── format.rs       # ArchiveFormat + deteksi magic bytes
│   │   │   ├── entry.rs        # ArchiveEntry, ExtractReport, Progress
│   │   │   ├── backend.rs      # trait ArchiveBackend + opsi
│   │   │   ├── security.rs     # path aman, nama Windows, zip bomb, MOTW
│   │   │   ├── password.rs     # Password (zeroize)
│   │   │   ├── zip_backend.rs  # Fase 1
│   │   │   ├── sevenz_backend.rs # Fase 3
│   │   │   ├── tar_backend.rs    # Fase 3
│   │   │   └── rar_backend.rs    # Fase 3
│   │   └── tests/
│   └── extpeak-app/
│       ├── Cargo.toml
│       ├── build.rs            # Fase 5 (ikon, version info, manifest)
│       └── src/ (main.rs, app.rs, worker.rs, ui/, i18n.rs, settings.rs, cli.rs)
├── installer/extpeak.iss       # Fase 6
└── tests/test_extpeak.py       # Python test (tahap 2)
```

---

### Task 1: Rencana + UI Mockup (sebelum implementasi)

**Files:**
- Create: `docs/superpowers/plans/2026-11-30-extpeak-plan.md` (file ini)
- Create: `docs/mockup/extpeak-mockup.html`

**Interfaces:**
- Produces: mockup normatif untuk layar Fase 2–5 (empty, penjelajah, ekstrak, konflik, buat arsip, password, antrean, pengaturan; terang/gelap).

- [x] **Step 1: Tulis rencana markdown ini**
- [x] **Step 2: Buat mockup HTML klikabel dengan data nyata**
- [x] **Step 3: Audit mockup terhadap prinsip UI/UX (hierarki, kontras, target klik ≥40px, state kosong/error/loading, shortcut terlihat)**

### Task 2: Scaffold Workspace + Trait + Deteksi Format

**Files:**
- Create: `Cargo.toml`, `.cargo/config.toml`, `crates/extpeak-core/Cargo.toml`, `crates/extpeak-app/Cargo.toml`
- Create: `crates/extpeak-core/src/{lib,error,format,entry,backend,password}.rs`
- Create: `crates/extpeak-app/src/main.rs` (CLI minimal Fase 1: `--version`, `list`, `test`)
- Test: `crates/extpeak-core/tests/format_detect.rs`

**Interfaces:**
- Produces: `ArchiveBackend` trait (`format()`, `list()`, `extract()`, `test()`, `create()`), `ArchiveEntry`, `ExtractOptions`, `ExtractReport`, `Progress`, `detect_format(path) -> Result<ArchiveFormat>`, `ArchiveError`.

- [x] **Step 1: Tulis test deteksi magic bytes yang gagal** (ZIP/7Z/RAR4/RAR5/GZ/XZ/BZ2/ZST/TAR dari byte contoh)
- [x] **Step 2: Jalankan test, pastikan gagal karena API belum ada**
- [x] **Step 3: Implementasi scaffold + trait + deteksi**
- [x] **Step 4: `cargo test` lolos; `cargo tree` membuktikan tanpa `cc`/`*-sys` C**

### Task 3: Keamanan Path

**Files:**
- Create: `crates/extpeak-core/src/security.rs`
- Test: unit test di `security.rs` + `crates/extpeak-core/tests/security_extract.rs`

**Interfaces:**
- Produces: `validate_entry_path(raw) -> Result<SafePath, ArchiveError>`, `sanitize_windows_component(name) -> (String, bool)`, `BombLimits::check(entries)`, `ensure_parent_within(dest, rel)`, `propagate_motw(archive, extracted)` (Windows), `long_path(p)`.

- [x] **Step 1: Tulis test gagal** (traversal, drive letter, absolut, CON/NUL/ADS, rasio bomb, symlink keluar)
- [x] **Step 2: Jalankan, pastikan gagal**
- [x] **Step 3: Implementasi minimal**
- [x] **Step 4: Test lolos**

### Task 4: Backend ZIP

**Files:**
- Create: `crates/extpeak-core/src/zip_backend.rs`
- Test: `crates/extpeak-core/tests/zip_backend.rs`

**Interfaces:**
- Consumes: trait + security dari Task 2–3.
- Produces: `ZipBackend` — list (streaming metadata), extract (terpilih/semua, konflik via callback, progress, batal, hapus parsial, MOTW, mtime), test (CRC penuh), create (level kompresi, AES-256 opsional, Zip64).

- [x] **Step 1: Tulis test gagal** (roundtrip create→list→extract→test; password benar/salah; arsip rusak; traversal; bomb; batal menghapus parsial)
- [x] **Step 2: Jalankan, pastikan gagal**
- [x] **Step 3: Implementasi**
- [x] **Step 4: Test lolos; clippy bersih**

### Task 5: Verifikasi + Serah-Terima Fase 1

- [x] **Step 1: Tahap 1 cek syntax** — `cargo check` (Linux + `--target x86_64-pc-windows-msvc`), `python -m py_compile`, parser HTML mockup
- [x] **Step 2: Tahap 2 Python test** — `python tests/test_extpeak.py` (inventaris semua file/skenario/fitur Fase 1)
- [x] **Step 3: Tahap 3 test adaptif** — `cargo test` + `cargo clippy -- -D warnings` + `cargo build --release` (prasyarat)
- [x] **Step 4: Screenshot keluaran test/CLI + ZIP Fase 1 (`unzip -t`, SHA256)**
- [x] **Step 5: Review independen, lalu serahkan dan tunggu konfirmasi user**

### Fase 2: GUI Dasar (dikonfirmasi user 2026-11-30 21:29 WIB)

```
Tingkat: Berat
Alasan: 10–20 file app baru/diubah, multi-fitur GUI (buka, penjelajah, ekstrak, konflik), integrasi eframe/egui/rfd baru, worker thread + channel, verifikasi GUI Xvfb + gate visual
Rekomendasi: 1–2 jam, selesai ±23:29 WIB (mulai 21:29 WIB)
Deadline pilihan user: user memerintahkan "lanjut fase 2" tanpa angka; rekomendasi dipakai sebagai target kerja sesuai aturan user menyerahkan detail
Termasuk: kerja + 3 tahap testing 2026-11-30 + screenshot GUI + ZIP + buffer 25%
Asumsi: core Fase 1 final; format non-ZIP tetap Unsupported jelas sampai Fase 3; tema/pengaturan/riwayat/i18n penuh tetap Fase 5
Risiko: API eframe 0.36.2, dialog rfd di Xvfb, konflik sinkron dari worker ke UI, gate visual terhadap mockup
```

**Layar mockup yang diimplementasikan Fase 2:** `empty`, `explorer`, `extract`, `conflict`. Layar `create`, `password`, `queue`, `settings` tetap Fase 3–5 sesuai peta fase; tombol Buat/Uji di top bar tampil nonaktif dengan penjelasan fase agar tidak menjadi placeholder fungsional.

**Keputusan Fase 2:**
- `main.rs` mempertahankan CLI Fase 1 (`--version`, `list`, `test`); tanpa subcommand CLI, aplikasi membuka GUI. Argumen path arsip membuka GUI langsung pada arsip itu.
- Semua operasi arsip berjalan di worker thread. Progress, jeda, batal, dan permintaan konflik melewati channel; UI tidak pernah memanggil backend langsung.
- Penjelajah membangun pohon folder dari `ArchiveEntry.path`; folder implisit dari path file ikut ditampilkan. Search menyaring nama/path dalam folder aktif secara rekursif dari root folder aktif; sort folder selalu sebelum file pada sort nama.
- Tabel memakai `egui_extras::TableBuilder` dengan `body.rows` virtualisasi. Multi-select: klik, Ctrl+klik, Shift+klik, Ctrl+A. Double-click folder masuk folder; breadcrumb kembali ke leluhur.
- Ekstrak: semua bila tidak ada seleksi file, terpilih bila ada seleksi. Pilihan tujuan: di sini, ke folder `<nama arsip>`, atau pilih folder. Password ZIP terenkripsi diminta lewat dialog password sederhana Fase 2 agar backend Fase 1 dapat dipakai dari GUI; pengelolaan password format lain tetap Fase 3.
- Zip bomb: `ZipBomb` dari core ditampilkan sebagai dialog konfirmasi; hanya sesudah user menyetujui worker mengulang dengan `allow_suspicious=true`.
- Sidebar Fase 2 menampilkan arsip aktif dan status, bukan riwayat persisten; riwayat + pengaturan adalah Fase 5. Tema mengikuti sistem/terang bawaan egui dengan aksen mockup; pilihan tema eksplisit Fase 5.

#### Task 6: Model Penjelajah (TDD)

**Files:** Create `crates/extpeak-app/src/explorer.rs`; Test unit di file yang sama.
**Interfaces:** `Explorer::from_entries(Vec<ArchiveEntry>)`, `visible_rows()`, `enter_dir(path)`, `go_to(depth)`, `set_search(String)`, `toggle_sort(SortKey)`, `select_click(index, ctrl, shift)`, `select_all_visible()`, `selected_archive_paths()`, `format_bytes`, `format_crc`, `format_modified`.

- [x] **Step 1: Tulis test gagal** untuk folder implisit, breadcrumb, search rekursif, sort, multi-select, seleksi folder mencakup isi, format byte/CRC.
- [x] **Step 2: Jalankan test dan pastikan RED karena API belum ada.**
- [x] **Step 3: Implementasi model murni tanpa egui.**
- [x] **Step 4: Test GREEN.**

#### Task 7: Worker Thread

**Files:** Create `crates/extpeak-app/src/worker.rs`.
**Interfaces:** `WorkerCommand::{List, Extract}`, `WorkerEvent::{Listed, Progress, Conflict, Finished, Failed}`, `Control::{Pause, Resume, Cancel}` lewat channel terpisah; konflik memakai channel balasan satu kali.

- [x] **Step 1: Tulis test gagal** untuk jeda yang menahan progress dan batal yang menghentikan ekstraksi ZIP nyata.
- [x] **Step 2: Jalankan dan pastikan RED.**
- [x] **Step 3: Implementasi worker di atas `backend_for` + `detect_format`.**
- [x] **Step 4: Test GREEN; tidak ada panggilan backend dari UI thread.**

#### Task 8: GUI eframe/egui

**Files:** Modify `Cargo.toml`, `crates/extpeak-app/Cargo.toml`, `crates/extpeak-app/src/main.rs`; Create `crates/extpeak-app/src/app.rs`, `crates/extpeak-app/src/cli.rs`.
**Interfaces:** `ExtPeakApp::new(cc, initial_archive)`; state layar empty/loading/explorer/extracting/conflict/password/bomb/error/report.

- [x] **Step 1: Tambahkan dependensi eframe/egui/egui_extras 0.36.2, egui-phosphor 0.14.0, rfd 0.18.0 dengan fitur minimal; buktikan `cargo tree` target MSVC tanpa library C baru.**
- [x] **Step 2: Implementasi top bar, sidebar, empty state drag&drop, breadcrumb, search, tabel virtual, status bar.**
- [x] **Step 3: Implementasi dialog ekstrak, progress + jeda/batal, konflik + terapkan ke semua, password, konfirmasi zip bomb, laporan hasil.**
- [x] **Step 4: Shortcut Ctrl+O, Ctrl+E, Ctrl+A, Ctrl+F, Esc; argumen CLI path arsip membuka GUI.**
- [x] **Step 5: Jalankan GUI di Xvfb dengan arsip ZIP nyata; screenshot empty, explorer, extract, conflict; bandingkan berdampingan dengan mockup.**

#### Task 9: Verifikasi + Serah-Terima Fase 2

- [x] **Step 1: Tahap 1 cek syntax semua file.**
- [x] **Step 2: Tahap 2 Python test diperluas ke semua file/skenario/fitur Fase 2.**
- [x] **Step 3: Tahap 3 `cargo test` + clippy + build release + GUI Xvfb + gate visual.**
- [x] **Step 4: Review independen; perbaiki Critical/Important dengan RED→GREEN.**
- [x] **Step 5: Screenshot + ZIP Fase 2, lalu tunggu konfirmasi user sebelum Fase 3.**

### Fase 3: Format Lain, Password, Multi-Volume (dikonfirmasi user 2026-11-30 22:36 WIB)

Klasifikasi deadline: **Sangat Berat**, rekomendasi 4–6 jam, target selesai ±04:36 WIB (mulai 22:36 WIB, termasuk verifikasi + buffer 25%). User hanya berkata "lanjut ke fase 3" tanpa angka → rekomendasi dipakai sebagai target kerja.

Keputusan Fase 3 (asisten, sesuai peta fase):
- Scope backend: list/extract/test untuk 7Z, TAR, TAR.GZ, TAR.XZ, TAR.BZ2, TAR.ZST, GZ, XZ, BZ2, ZST, RAR4/RAR5. `create` format baru = Fase 4 (peta fase: buat arsip Fase 4); backend Fase 3 mengembalikan Unsupported jelas untuk create, bukan placeholder.
- Semua backend memakai pipeline keamanan yang sama (validate path, partial create_new, konflik, bomb check + cap per chunk, MOTW, rename terverifikasi) lewat writer bersama di core; backend ZIP Fase 1 tidak diubah.
- Symlink/hardlink di dalam arsip tidak pernah dibuat di disk (konsisten Fase 1): entri dilewati dengan alasan.
- Password: 7Z (AES-256, termasuk header terenkripsi → PasswordRequired saat list), RAR (enkripsi data/header), ZIP sudah Fase 1. Password salah → WrongPassword.
- Multi-volume: reader rantai volume (Read+Seek) untuk pola `nama.001…`, `nama.7z.001…`, `nama.z01…+nama.zip`, `nama.tar.001…`; RAR multi-volume mengikuti kemampuan `rars` (dibuktikan dengan fixture bila tersedia). Deteksi format membaca volume pertama.
- Crate (terkunci Fase 1): sevenz-rust2 0.27 tanpa fitur zstd C, rars 0.13.1 `default-features=false, features=["encryption"]` tanpa write, tar 0.4, lzma-rust2 0.26, bzip2 backend Rust, ruzstd 0.9, flate2 rust_backend. `cargo tree` MSVC wajib bersih dari C.
- GUI Fase 3: tidak ada layar baru; format baru terbuka lewat jalur yang sama (dialog buka, drag&drop, argumen). Layar mockup yang disentuh: explorer/extract/conflict/password yang sudah ada.

#### Task 10: Dependensi + writer bersama
- [x] **Step 1:** Tambah dependensi workspace + core, `cargo fetch`, baca API dari source registry, `cargo tree` MSVC bersih C.
- [x] **Step 2:** `writer.rs` (pipeline tulis aman bersama) + unit test.

#### Task 11: Backend TAR + stream tunggal
- [x] **Step 1:** Test RED tar_backend (list/extract/test TAR, TAR.GZ, TAR.XZ, TAR.BZ2, TAR.ZST, GZ/XZ/BZ2/ZST tunggal, traversal, symlink, bomb).
- [x] **Step 2:** Implementasi sampai GREEN.

#### Task 12: Backend 7Z
- [x] **Step 1:** Test RED sevenz (list/extract/test, password benar/salah/tanpa password, header terenkripsi).
- [x] **Step 2:** Implementasi sampai GREEN.

#### Task 13: Backend RAR
- [x] **Step 1:** Test RED rar dengan fixture RAR nyata (dari aset test rars bila ada; bila tidak ada, catat jujur yang belum terverifikasi).
- [x] **Step 2:** Implementasi sampai GREEN.

#### Task 14: Multi-volume
- [x] **Step 1:** Test RED volume reader (rantai .001, .z01+.zip) + extract 7Z/ZIP multi-volume.
- [x] **Step 2:** Implementasi sampai GREEN.

#### Task 15: Verifikasi Fase 3
- [x] **Step 1:** Metode testing 2026-11-30 (syntax → Python → adaptif) + screenshot GUI format baru + gate visual.
- [x] **Step 2:** Review independen, perbaiki Critical/Important, ZIP Fase 3, serahkan + tunggu konfirmasi Fase 4.

### Fase Berikutnya (ringkasan, dikerjakan sesudah konfirmasi)
- **Fase 4:** Buat arsip (format/level/password), uji integritas UI, antrean multi-arsip, CLI penuh (`x`, `a`).
- **Fase 5:** Tema Light/Dark/sistem, pengaturan, riwayat, i18n ID/EN, integrasi Windows (context menu registry, asosiasi file, ikon/version/manifest via build.rs).
- **Fase 6:** Installer Inno Setup x64, `build.bat`, README, verifikasi akhir + ZIP.

## Self-Review

- Spec coverage Fase 1: struktur project ✓, trait ✓, backend ZIP ✓, keamanan path + unit test ✓. Fitur lain dipetakan ke Fase 2–6 di atas, tidak ada yang hilang.
- Mockup coverage: layar Fase 2–5 ada di mockup; Task UI berikutnya wajib menyebut layar mockup yang diimplementasikan + gate visual.
- Type consistency: nama trait/tipe di Task 2 dipakai konsisten di Task 3–4.

## Fase 4 — Buat arsip, uji, antrean, CLI

Klasifikasi deadline: Sangat Berat, rekomendasi 4–6 jam, target selesai ±05:21 WIB (mulai 23:21 WIB, termasuk verifikasi + buffer 25%). User hanya berkata "lanjut fase 4" tanpa angka → rekomendasi dipakai sebagai target kerja.

Keputusan Fase 4 (asisten):
- Create core: ZIP (Fase 1), TAR/TAR.GZ/TAR.XZ/TAR.BZ2, 7Z (LZMA2 level 0–9, COPY untuk level 0, AES-256 + opsi enkripsi header). TAR.ZST + stream tunggal + RAR: create tetap Unsupported jelas (peta format user: ekstrak saja).
- `CreateOptions` ditambah `encrypt_header: bool` (7Z). Level GUI: Tanpa kompresi=0, Tercepat=1, Normal=6, Maksimum=9.
- Sumber create dikumpulkan rekursif (file + folder + symlink sebagai entri symlink, tidak diikuti), nama duplikat ditolak, tulis ke file parsial lalu rename (pola Fase 1).
- Worker: perintah create + test baru. Antrean di level app: job Extract/Create/Test berjalan berurutan; dialog Ekstrak/Buat/Uji memasukkan job; dialog Antrean (mockup) menampilkan status + Jeda semua/Batalkan antrean.
- GUI: tombol Buat/Uji aktif. Dialog Buat sesuai mockup (nama, format, level, password) + daftar sumber (tambah file/folder) + folder tujuan + checkbox enkripsi header untuk 7Z. Dialog Uji: progress + laporan OK/gagal.
- CLI: `extpeak x <arsip> [-o <folder>] [-p <password>] [--allow-suspicious]`, `extpeak a <arsip> <file...> [-p <password>] [--level N]`; format `a` dari ekstensi; konflik ekstrak CLI = timpa; `list`/`test` Fase 1 dipertahankan.

### Task 16: Create TAR + 7Z di core (TDD)
### Task 17: Worker create/test + antrean job
### Task 18: GUI dialog Buat + Uji + Antrean
### Task 19: CLI x/a
### Task 20: Verifikasi Fase 4 (3 tahap + GUI + review)
### Task 21: Serah-terima Fase 4

## Fase 5 — Tema, pengaturan, riwayat, i18n, integrasi Windows

Klasifikasi deadline: Sangat Berat, rekomendasi 4–6 jam, target selesai ±05:55 WIB (mulai 23:55 WIB, termasuk verifikasi + buffer 25%). User hanya berkata "lanjut ke fase 5" tanpa angka → rekomendasi dipakai sebagai target kerja sesuai aturan user menyerahkan detail. Alasan: app 3.437 baris berubah multi-modul, modul baru settings/i18n/windows_integration/build.rs, refactor string UI ID/EN, registry Windows + resource build, verifikasi GUI dua tema + MSVC.

Keputusan Fase 5 (asisten, mockup `settings` normatif):
- Pengaturan persisten JSON (`serde`/`serde_json` pure Rust) di folder konfigurasi pengguna (`%APPDATA%\ExtPeak` di Windows; `EXTPEAK_CONFIG_DIR` hanya override uji/portabel). Tulis atomik via file sementara + rename. File rusak → bawaan aman + peringatan, tidak crash.
- Field mockup: Tema (Ikuti sistem/Terang/Gelap), Bahasa (Indonesia/English), Folder ekstrak bawaan (Folder arsip/Di sini/Folder khusus), Menu konteks Explorer, Daftarkan asosiasi file arsip (tidak memaksa default). Simpan menerapkan tema/bahasa/folder bawaan dan integrasi Windows; Batal membuang draft.
- Riwayat arsip terakhir (maks 20, dedupe, terbaru dulu) disimpan terpisah, ditampilkan di sidebar bawah arsip aktif, klik membuka arsip, tombol hapus riwayat. Riwayat dicatat hanya sesudah arsip berhasil dibaca.
- i18n: semua string milik app (top bar, sidebar, status, tabel, dialog, antrean, laporan) lewat `i18n.rs`; format byte/tanggal mengikuti bahasa. Detail error dari core tetap apa adanya (pesan teknis core), kategori error app diterjemahkan.
- Integrasi Windows per-user HKCU (tanpa admin): ProgID `ExtPeak.Archive`, `Applications\extpeak.exe` + SupportedTypes, `OpenWithProgids`, RegisteredApplications/Capabilities — tidak pernah menulis nilai default ekstensi (tidak memaksa default). Menu konteks klasik lewat `SystemFileAssociations\<ext>\shell` (Buka, Ekstrak di sini, Ekstrak ke folder arsip) + verb folder "Buat arsip dengan ExtPeak" (`--create`). CLI ditambah `--here`/`--to-folder` untuk verb ekstrak. Menonaktifkan toggle menghapus kunci/nilai milik ExtPeak saja.
- `build.rs` + `winresource` 0.1.34: ikon `.ico` multi-ukuran, version info, manifest (PerMonitorV2 DPI, longPathAware, asInvoker, supportedOS Windows 10/11). Resource hanya dikompilasi saat host+target Windows; cross-check Linux→MSVC memberi warning, bukan gagal.
- Biner GUI tanpa console di Windows (`windows_subsystem="windows"`); jalur CLI memanggil `AttachConsole(ATTACH_PARENT_PROCESS)` lewat crate `windows` 0.62.2 fitur `Win32_System_Console` agar output CLI tetap tampil.

### Task 22: Settings + history persisten (TDD)
### Task 23: i18n ID/EN + tema + folder ekstrak bawaan
### Task 24: Dialog Pengaturan + sidebar riwayat (mockup settings)
### Task 25: Integrasi Windows registry + CLI --here/--to-folder/--create
### Task 26: build.rs resource + subsystem console
### Task 27: Verifikasi Fase 5 (3 tahap + GUI terang/gelap/EN + review)
### Task 28: Serah-terima Fase 5

## Fase 6 — Installer, build.bat, README (mulai 2026-12-01 04:06 WIB)

Klasifikasi: Berat, rekomendasi 1–2 jam, target ±06:06 WIB (termasuk verifikasi + buffer 25%). User berkata "lanjut fase 6" → rekomendasi dipakai sebagai target kerja.

### Task 29: Flag CLI `--unregister-integration`
- `extpeak --unregister-integration` menerapkan integrasi dengan kedua toggle mati (menghapus kunci/nilai HKCU milik ExtPeak). Dipakai uninstaller. Di non-Windows mengembalikan error Unsupported yang jelas.

### Task 30: Installer Inno Setup `installer/extpeak.iss`
- x64, `PrivilegesRequired=admin`, install ke Program Files, task shortcut desktop + menu konteks + asosiasi.
- Ruling: installer tidak menulis registry HKLM langsung; app adalah satu-satunya penulis registry HKCU. Installer menulis seed `settings.json` (hanya bila belum ada) dari pilihan task, app menerapkan integrasi saat startup. Uninstaller menjalankan `--unregister-integration` untuk membersihkan HKCU pengguna yang meng-uninstall.

### Task 31: `build.bat` + README
- `build.bat`: build release target MSVC, cari ISCC (Program Files (x86), Program Files, `%LocalAppData%\Programs\Inno Setup 6`), compile installer ke `dist\`. Delayed expansion, CRLF.
- `README.md`: fitur, format, CLI, cara build, keamanan, keterbatasan jujur.

### Task 32: Verifikasi akhir + ZIP
- 3 tahap testing 2026-11-30, screenshot, review independen, ZIP Fase 6.
