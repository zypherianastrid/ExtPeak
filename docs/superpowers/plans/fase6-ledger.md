# Ledger Fase 6 ExtPeak

Mulai: 2026-12-01 04:06 WIB. Klasifikasi: Berat, rekomendasi 1–2 jam, target ±06:06 WIB.
Baseline rollback: ZIP Fase 5 (`ExtPeak-Fase5-Source.zip`, SHA256 dd240dda…).
Ruling: registry hanya ditulis app (HKCU); installer menulis seed settings dari task dan uninstaller memanggil `--unregister-integration` — menghindari duplikasi verb HKLM+HKCU; biaya bila salah: HKCU pengguna lain tidak dibersihkan uninstaller (dicatat di README).

## Selesai 2026-12-01 04:19 WIB

- Implementasi: flag CLI `--unregister-integration` (argumen ekstra ditolak) dan `--set-integration-toggles context-menu=on/off associations=on/off` (parse ketat, simpan settings lalu terapkan integrasi); installer Inno Setup x64 (`installer/extpeak.iss`, admin, Program Files, task shortcut/menu konteks/asosiasi, [Run] postinstall `--set-integration-toggles {code:IntegrationParams}` dengan `runasoriginaluser`, [UninstallRun] `--unregister-integration` RunOnceId); `build.bat` CRLF (build MSVC + cari ISCC tiga lokasi); README.md.
- Review independen: 0 Critical, 4 Important (task installer diabaikan saat reinstall karena seed settings; ketidakcocokan akun admin vs HKCU per-user; integrasi belum aktif sebelum GUI pertama dibuka; test Fase 6 lemah token) — diperbaiki: seed settings diganti pemanggilan CLI `--set-integration-toggles` sebagai pengguna asli (`runasoriginaluser`) sehingga pilihan task selalu diterapkan dan langsung aktif; test diperkuat (AppId GUID, path Source/OutputDir, Run flags, skenario CLI menyimpan toggles). Minor yang diperbaiki: argumen ekstra `--unregister-integration`, help `--encrypt-header`, wording README (magic bytes + password ZIP/7Z), versi output build.bat generik, bahasa task installer Inggris konsisten wizard.
- Verifikasi akhir segar: tahap 1 syntax Linux+MSVC 0 error + parser TOML/XML/HTML/ISS/BAT OK; tahap 2 Python 279 PASS 0 FAIL; tahap 3 `cargo test` 91/91, clippy `-D warnings` bersih, `cargo build --release` exit 0, `cargo tree` MSVC tanpa library C. Screenshot: Explorer, Pengaturan, Installer, 3 tahap.
- Jujur belum terverifikasi: compile installer dengan ISCC dan perilaku install/uninstall di Windows asli (di Linux hanya validasi struktur ISS + typecheck MSVC); integrasi per-user bila instalasi dilakukan sepenuhnya dari akun admin lain tetap perlu toggle manual di Pengaturan.
