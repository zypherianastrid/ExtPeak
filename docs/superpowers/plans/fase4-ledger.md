# Ledger Fase 4 ExtPeak

Mulai: 2026-11-30 23:21 WIB. Klasifikasi: Sangat Berat, rekomendasi 4–6 jam, target ±05:21 WIB.
Baseline rollback: ZIP Fase 3 (`ExtPeak-Fase3-Source.zip`, SHA256 7ebc6bc9…).
Backup `.bak-2026-11-30-fase4`: backend.rs, tar_backend.rs, sevenz_backend.rs, writer.rs, worker.rs, app.rs, cli.rs, main.rs, tests/test_extpeak.py, plan.

Implementasi selesai: create TAR family + 7Z (LZMA2/COPY, AES-256 + header), worker create/test, antrean job (Extract/Create/Test berurutan, blocked saat password/bomb), dialog Buat/Uji/Antrean, CLI x/a (teruji manual: a 7z/tar.gz/zip-password + x + test).
Verifikasi awal: syntax 0 error, Python 168/168, cargo test 70/70, clippy bersih, tree MSVC tanpa C, GUI Xvfb screenshot Buat/Uji/Antrean. Catatan lingkungan: /tmp 512MB penuh oleh temp test lama menyebabkan 1 test gagal sesaat (ENOSPC) — dibersihkan, hijau lagi.
Menunggu: review independen.

Review independen: TIDAK LAYAK — 3 Critical (BZ2 level 0 panic+partial; antrean blocked macet permanen via open_archive/Esc/test-password-retry; dispatch hilang sesudah Listed + Failed listing menyelesaikan record salah) + 8 Important (ZIP level 0 gagal, dest ikut terarsip, finalize tidak atomik+partial, symlink 7Z/FIFO hilang diam-diam, progress create/test per entri, CLI flag tanpa nilai ditelan, password/header tak divalidasi per format, timpa dest tanpa konfirmasi + nama path) + minor. SEMUA diperbaiki: level clamp/Stored tanpa level, antrean (current_job_archive+current_is_test, Listed->dispatch, Failed non-job diabaikan record-nya, open_archive/Esc menyelesaikan job blocked, retry test terblokir, PendingExtract membawa password snapshot, run_pending tanpa explorer), collect_sources_excluding(dest) + ZIP exclusion, finalize rename-dulu + cleanup partial, symlink 7Z->Unsupported jelas + collect_dir error khusus, ProgressReader TAR per chunk, CLI flag ketat, validasi password/header GUI+core, konfirmasi timpa dua-klik + nama tanpa separator, mtime 7Z, combo nonaktif saat creating, create Ok->Created. Test regresi baru: create_level_zero_works, create_excludes_destination_inside_source, sevenz_encrypt_header_requires_password.
Verifikasi akhir segar: syntax 0 error, Python 168/168, cargo test 73/73, clippy bersih, tree MSVC tanpa C, GUI Xvfb screenshot Buat/Uji/Antrean diambil ulang.
Keterbatasan jujur: progress 7Z create/test masih per entri (writer sevenz menulis per entri; batal di tengah entri besar 7Z belum sehalus TAR); label "Tanpa kompresi" TAR.XZ memakai preset 0 (tetap mengompresi ringan); .exe Windows asli belum teruji.
