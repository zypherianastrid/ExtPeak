# SDD ledger — plan: docs/superpowers/plans/2026-11-30-extpeak-plan.md

Ruling: project ExtPeak bukan git repository — baseline Fase 1 adalah `~/workspace/your_files/ExtPeak-Fase1-Source.zip`; file lama yang diubah dibackup `.bak-2026-11-30-fase2`. Biaya bila salah: tidak ada riwayat commit per task, tetapi ZIP Fase 1 + backup cukup untuk rollback Fase 2.
Pre-flight: Task 6 menghasilkan `Explorer` yang dikonsumsi Task 8; Task 7 menghasilkan channel worker yang dikonsumsi Task 8; Task 8 mengonsumsi keduanya tanpa mengubah kontrak core Fase 1. Tidak ada konflik antarmuka.
Task 6: complete (explorer TDD RED→GREEN, 7 test)
Task 7: complete (worker TDD RED→GREEN, 4 test: list/extract, pause/resume, cancel, conflict rename)
Task 8: complete (GUI eframe/egui, Xvfb screenshot empty/explorer/extract/conflict/report; gate visual: logo satu kata, breadcrumb tanpa frame, border putus-putus diperbaiki)
Task 9: 3 tahap lolos segar (syntax Linux+MSVC 0 error, Python 112/112, cargo test 37/37, clippy bersih, tree MSVC tanpa C); review independen berjalan
Ruling: sidebar Fase 2 menampilkan arsip aktif, bukan riwayat — riwayat persisten adalah Fase 5 sesuai peta fase. Biaya bila salah: sidebar berubah lagi di Fase 5, tanpa dampak data.
Ruling: tema mengikuti sistem (ThemePreference::System); screenshot Xvfb gelap karena sistem Xvfb gelap — mockup menyediakan varian gelap yang sama. Biaya bila salah: tidak ada, pilihan tema eksplisit Fase 5.
Review independen Fase 2: 1 Critical (C1 retry basi/bypass bomb) + 6 Important (I1 cache baris, I2 seleksi retry, I3 jeda bocor, I4 batal saat konflik, I5 shutdown worker, I6 zeroize password UI) — SEMUA diperbaiki dengan test RED→GREEN (worker cancel_during_conflict, shutdown_joins, explorer visible_rows_fast_at_100k, app pending_retry_only_for_same_archive). Minor ikut diperbaiki: Esc bomb, izin bomb dipertahankan sesudah password, Ctrl+A guard, dest tidak ditimpa Ctrl+E, laporan renamed dirinci, dialog konflik menampilkan ukuran/tanggal pembanding (ConflictInfo diperkaya), pesan "build ini", metadata sidebar di-cache.
Keterbatasan tercatat: tanggal file tujuan pada dialog konflik ditampilkan UTC (mtime epoch), sedangkan tanggal entri ZIP adalah waktu lokal naif DOS — konversi zona waktu lokal menyusul Fase 5 bersama integrasi Windows.
Verifikasi ulang sesudah fix: syntax Linux+MSVC 0 error, Python 120/120, cargo test 41/41, clippy bersih, tree MSVC tanpa C, screenshot GUI segar (empty/explorer/extract/conflict/report).
