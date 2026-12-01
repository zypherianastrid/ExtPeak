# Ledger Fase 5 ExtPeak

Mulai: 2026-11-30 23:55 WIB. Klasifikasi: Sangat Berat, rekomendasi 4–6 jam, target ±05:55 WIB.
Baseline rollback: ZIP Fase 4 (`ExtPeak-Fase4-Source.zip`, SHA256 c86618c7…).
Backup `.bak-2026-11-30-fase5`: Cargo.toml, crates/extpeak-app/Cargo.toml, main.rs, app.rs, cli.rs, explorer.rs, tests/test_extpeak.py, plan.
Pre-flight: settings/i18n adalah fondasi dialog Pengaturan; windows_integration bergantung pada toggle settings + CLI --here/--to-folder/--create; build.rs mandiri. Tidak ada konflik antarmuka yang belum diputuskan.

## Selesai 2026-12-01 00:35 WIB

- Implementasi: settings JSON persisten (`%APPDATA%\ExtPeak`, override `EXTPEAK_CONFIG_DIR`, tulis atomik, batas 1 MiB + cek versi), riwayat maks 20 dedupe path ternormalisasi, i18n ID/EN (`Texts.lang`), tema Light/Dark/sistem, folder ekstrak bawaan, integrasi Windows HKCU (ProgID `ExtPeak.Archive`, OpenWithProgids, RegisteredApplications, verb konteks; tidak pernah menulis default ekstensi), `build.rs` winresource (ikon/manifest PerMonitorV2+longPathAware, versi dari `CARGO_PKG_VERSION`), GUI subsystem + AttachConsole, CLI `--here`/`--to-folder`/`--create`.
- Review independen: 1 Critical (stem arsip titik `...zip` → tujuan keluar folder) + 8 Important (handle delete registry read-only; verb Explorer senyap overwrite; integrasi tidak diterapkan saat startup; warning load terhapus; save tidak transaksional; path non-Unicode panic/lossy; enkripsi header 7Z selalu false sesudah zeroize; tujuan kosong arsip relatif) — semua diperbaiki dengan test regresi. Verb ekstrak Explorer kini membuka GUI (`--extract-here`/`--extract-folder`) agar konflik/password/bomb terlihat. Minor yang diperbaiki: sidebar riwayat scroll+parent·ukuran+40px, i18n enum, batas JSON/versi, SHChangeNotify, nama exe dari `current_exe`, ikon dikutip, `.r00`, flag CLI duplikat ditolak, `--create` kosong error, MessageBox kegagalan GUI, strip prefix verbatim riwayat.
- Verifikasi akhir segar (sesudah semua perbaikan): tahap 1 syntax Linux+MSVC 0 error + py_compile + parser TOML/XML/HTML OK; tahap 2 Python 235 PASS 0 FAIL; tahap 3 `cargo test` 89/89, clippy `-D warnings` bersih, `cargo build --release` exit 0, `cargo tree` MSVC tanpa cc/zstd-sys/bzip2-sys/libz-sys/openssl-sys. Screenshot GUI Xvfb: Riwayat, Pengaturan, Explorer-EN, Settings-Dark-EN + 3 screenshot tahap.
- Jujur belum terverifikasi: perilaku `.exe` di Windows asli (registry HKCU, kompilasi resource rc.exe, AttachConsole/MessageBox, verb Explorer) — di Linux hanya typecheck target MSVC + GUI Xvfb.
