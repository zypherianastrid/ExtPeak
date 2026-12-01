# Ledger Fase 3 ExtPeak

Mulai: 2026-11-30 22:36 WIB (user: "lanjut ke fase 3"). Klasifikasi: Sangat Berat, rekomendasi 4–6 jam, target ±04:36 WIB.

Baseline rollback: ZIP Fase 2 `~/workspace/your_files/ExtPeak-Fase2-Source.zip` (SHA256 c8fec8e9…). Backup file yang diubah: `*.bak-2026-11-30-fase3` (Cargo.toml, crates/extpeak-core/Cargo.toml, backend.rs, lib.rs, format.rs, tests/test_extpeak.py, plan).

Ruling: `create` untuk format baru adalah Fase 4 sesuai peta fase user; backend Fase 3 fokus list/extract/test + password + multi-volume. Biaya bila salah: create 7Z/TAR ditambah di Fase 4 tanpa mengubah trait.

Implementasi selesai: writer.rs (pipeline aman bersama), tar_backend (TAR + 4 varian + stream tunggal dengan hitung ukuran), sevenz_backend (password + header terenkripsi, symlink skip), rar_backend (rars: thread scope + channel agar progress/batal di tengah entri tetap responsif; multivolume native rars), volumes.rs (rantai .001/.z01 untuk ZIP/7Z/TAR). Fixture RAR nyata dari rars (Apache-2.0): RAR5 stored/solid/password/header-encrypted/multivolume terenkripsi + RAR4 password.
Verifikasi awal: syntax Linux+MSVC 0 error, Python 151/151, cargo test 60/60, clippy bersih, tree MSVC 244 crate tanpa C (libbz2-rs-sys + zlib-rs = port Rust murni; windows-sys = binding API). GUI Xvfb: screenshot explorer 7Z/TAR.GZ/RAR.
Menunggu: review independen.

Review independen Fase 3: verdict awal TIDAK LAYAK — 4 Critical (pemetaan callback 7Z salah urutan; RAR redirection menggeser pemetaan; TAR panic mtime ekstrem; GZIP/BZIP2 multi-member terpotong) + Important (spanned ZIP asli, bomb saat list, jeda RAR, cap bomb ditelan jadi skip, volume hilang generik). Semua diperbaiki dengan test regresi: meta 7Z dari entri callback, pemetaan RAR berdasarkan nama meta, checked_add mtime, MultiGz/MultiBzDecoder, spanned ZIP -> Unsupported jelas, cap enumerasi TAR, flag paused writer RAR, ZipBomb diteruskan dari writer/RAR, deteksi celah volume. Verifikasi ulang: syntax 0 error, Python 151/151, cargo test 65/65, clippy bersih, tree MSVC tanpa C.
Keterbatasan tercatat: ZIP spanned multi-disk asli belum didukung (pesan jelas; gabungkan volume dulu); TAR v7 tanpa ustar/SFX tidak terdeteksi; long path prefix hanya di rename (Fase 5); list TAR tetap mendekompresi untuk enumerasi (dibatasi cap bomb).
