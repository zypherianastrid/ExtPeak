# Desain Fase 9+10 — Format lengkap + UI Windows 11

Tanggal: 2026-12-01. Basis: ExtPeak Fase 8 (`~/workspace/extpeak-fase8/extpeak_src`).

## Permintaan user
Tambah support: RAR (ekstrak+buat), ZIP (ekstrak+buat), 7Z, CAB, ARJ, LZH, TAR, GZ, TAR.GZ, BZ2, TAR.BZ2, XZ, Z, ISO, JAR, UUE, Zstandard, LZIP, ZIPX, Multipart, Self-extracting .exe. Lalu redesign total UI seperti app bawaan Windows 11, membaca CommunityToolkit/Windows, WinUI-Gallery, dan halaman Microsoft "Build a Windows app".

## Klasifikasi
Sangat Berat. Dipecah dua sub-fase berurutan, satu penyerahan: Fase 9 format core, Fase 10 UI Windows 11. Rekomendasi tiap sub-fase 4–6 jam (kerja + 3 tahap testing + buffer 25%). Deadline final belum dipilih user; rekomendasi dipakai sesuai aturan delegasi 2026-11-18.

## Keputusan
1. **RAR buat diaktifkan.** Batasan lama "RAR tidak boleh dibuat" (2026-11-30) dicabut oleh permintaan user 2026-12-01. Implementasi memakai fitur `write` crate `rars` 0.13 (pure Rust, RAR5), bukan unrar C++. Password + enkripsi header mengikuti opsi yang ada; split memakai `split_archive` yang sama.
2. **UI tetap Rust + egui, bahasa desain WinUI/Fluent.** Referensi user menunjukkan WinUI adalah framework C#/C++ Windows App SDK (CommunityToolkit/Windows: kontrol WinUI 2/3 + Uno; WinUI-Gallery: kontrol WinUI 3 + Fluent; Microsoft: WinUI C#/C++ dengan material Mica/Acrylic). Menulis ulang ke C# WinUI membuang core Rust dan melanggar batasan pure Rust yang dikunci user. Jadi redesign total dilakukan pada lapisan egui: token Fluent Windows 11, NavigationView rail, CommandBar, ContentDialog, InfoBar, Settings cards, ListView, Segoe UI Variable, radius 8/4, aksen Windows blue, backdrop Mica via DWM di Windows (fallback warna Mica solid; egui melukis panel opak sehingga translusensi Mica penuh tidak diklaim).
3. **Format baru pure Rust:**
   - CAB/ARJ/LZH/Z: `unarc-rs` 0.8 `default-features=false` (pure Rust; fitur zstd C dimatikan). CAB Quantum tidak didukung unarc → pesan Unsupported jelas.
   - ISO: `hadris-iso` (pure Rust, ISO9660+Joliet+Rock Ridge), ekstrak/lihat isi saja.
   - LZIP: `lzma-rust2` fitur `lzip` (LzipReader/LzipWriter), stream satu file, ekstrak+buat.
   - UUE: decoder uuencode ditulis sendiri (begin/end, grup 6-bit), satu file hasil.
   - JAR/ZIPX: kontainer ZIP; deteksi magic ZIP + hint ekstensi `.jar`/`.zipx`; metode ZIPX (PPMd/LZMA/XZ/BZip2/Deflate64) sudah aktif di fitur crate `zip`.
   - SFX .exe: deteksi MZ lalu pindai tanda tangan ZIP/7Z/RAR tertanam; ZIP ditangani zip crate (offset EOCD), 7Z seek ke offset tanda tangan, RAR via rars. Membuat SFX (stub exe) = fase lanjutan, tidak diklaim.
   - Multipart `.001` sudah ada sejak Fase 8.
4. Deteksi tetap magic bytes menang; ekstensi hanya hint (JAR/ZIPX/SFX/ISO CD001 di offset 32769).

## Batasan jujur
- CAB Quantum, ARJ GOST-256 (ARJCRYPT), ISO UDF murni (tanpa ISO9660) belum didukung.
- RAR buat = RAR5 via rars; kompatibilitas WinRAR asli belum terverifikasi di Windows.
- Mica translusen penuh tidak diklaim di egui.
