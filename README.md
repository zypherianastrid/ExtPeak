# ExtPeak

<p align="center">
  <strong>A modern, fast, and secure archive manager & extractor for 64-bit Windows 10/11 — written in pure Rust.</strong><br>
  Portable & Installer · 100% Offline · Zero Telemetry · No C/C++ Libraries or Third-Party DLLs
</p>

<p align="center">
  <a href="https://github.com/zypherianastrid/ExtPeak/releases"><img src="https://img.shields.io/github/v/release/zypherianastrid/ExtPeak?style=flat-square&color=0067C0" alt="Release"></a>
  <img src="https://img.shields.io/badge/Platform-Windows%2010%2F11%20x64-0078D4?style=flat-square" alt="Platform">
  <img src="https://img.shields.io/badge/Language-Rust%20(eframe%2Fegui)-DEA584?style=flat-square" alt="Rust">
  <img src="https://img.shields.io/badge/License-MIT-green?style=flat-square" alt="License">
</p>

---

## Overview

**ExtPeak** is a modern archive and file extraction utility for **Windows 10 and Windows 11 (64-bit)**. Built from the ground up in **pure Rust** (`eframe`/`egui`), it pairs a clean **Windows 11 Fluent-inspired interface** with strong security defaults, high performance on large archives, and a full-featured command-line interface (CLI).

Unlike traditional archive tools that rely on external C/C++ DLLs or bundle telemetry, ExtPeak ships as a self-contained binary that works **100% offline**—available both as a **64-bit Windows Installer** and a **single-file Portable `.exe`**.

### Key Highlights
- **Pure Rust & Self-Contained**: No external runtime, no third-party DLLs, and zero telemetry.
- **Windows 11 Design**: Clean Light, Dark, and System-following themes with instant switching, **Segoe UI** typography, and smooth transitions.
- **Built-In Safety**: Protects against **Zip Slip**, **Zip Bombs**, unsafe symlinks/junctions, and keeps passwords cleared in memory using `zeroize`.
- **Fast on Large Archives**: Smoothly browses and filters archives with **100,000+ entries**.
- **GUI + CLI**: Use the visual Explorer-style interface or automate tasks from PowerShell/CMD with 7-Zip-style shortcuts (`l`, `t`, `x`, `a`, `h`).

---

## Screenshots

### Home & Recent Archives
![ExtPeak Home](docs/screenshots/beranda.png)

### Archive Explorer (Dark & Light Themes)
| Dark Theme | Light Theme |
| :---: | :---: |
| ![Explorer Dark](docs/screenshots/explorer-dark.png) | ![Explorer Light](docs/screenshots/explorer-light.png) |

### Settings
![ExtPeak Settings](docs/screenshots/pengaturan.png)

---

## Download & Installation

Download the latest release from **[GitHub Releases](https://github.com/zypherianastrid/ExtPeak/releases)**:

| Package | Description |
| :--- | :--- |
| **`ExtPeak-Setup-0.1.0-x64.exe`** *(Recommended)* | **64-bit Windows Installer** (Inno Setup). Installs ExtPeak to Program Files, optionally creates a desktop shortcut, and configures Windows Explorer context menu & file associations. |
| **`extpeak.exe`** | **Portable 64-bit executable**. Run directly from any folder or USB drive with zero installation required. |

> **Tip:** You can toggle Windows Explorer context menu integration and archive file associations at any time in **Settings** (per-user `HKCU` registration, without forcing default app overrides).

---

## Supported Formats

| Format | Extract | Create | Notes |
| :--- | :---: | :---: | :--- |
| **ZIP** | Yes | Yes | Supports AES-256 encryption & split volumes (`.z01` / `.001`) |
| **7Z** | Yes | Yes | LZMA2 compression, AES-256 encryption, and header encryption |
| **TAR / TAR.GZ / TAR.XZ / TAR.BZ2 / TAR.ZST** | Yes | Yes | Supports split `.001` chains |
| **GZ / XZ / BZ2 / ZST** | Yes | Yes | Single-file compression streams |
| **RAR4 / RAR5** | Yes | Yes (RAR5) | Supports password-protected & native multi-volume archives |
| **LZIP** | Yes | Yes | Single-file compressed stream |
| **CAB** | Yes | No | MSZIP, LZX, and uncompressed |
| **ISO 9660** | Yes | No | Optical disc image extraction |
| **ARJ / LZH / LHA / Z / JAR / ZIPX / UUE** | Yes | No | Legacy & specialized archive formats |
| **Self-Extracting `.exe`** | Yes | No | Embedded ZIP / 7Z / RAR archives |

> Formats are detected primarily by magic bytes; file extensions are only used to distinguish single streams from compressed TAR archives (e.g., `.gz` vs `.tar.gz`).

---

## Features

- **Fast Archive Explorer**: Nested folder navigation, breadcrumb bar, sortable columns (Name, Size, Compressed, Date, CRC), real-time search (`Ctrl+F`), and multi-selection — tested to stay responsive with **100,000+ entries**.
- **Smart & Flexible Extraction**: Extract all or selected items to the archive folder, current folder, or a custom destination. Includes **Smart Extraction** (prevents duplicate nested folders), conflict resolution (Overwrite / Skip / Rename), and an option to **automatically open the destination folder** once extraction finishes.
- **Archive Creation & Split Volumes**: Create ZIP, RAR5, 7Z, TAR (+ GZ/XZ/BZ2/ZST), or single-file compressed streams with configurable compression levels, password protection, header encryption, and split volumes (`.001`, `.002`, ...).
- **Integrity Testing & Job Queue**: Verify archive integrity before extracting, queue multiple jobs sequentially with per-file and overall progress, transfer speed, ETA, pause/resume, and cancel controls.
- **Built-In File Hashing**: Compute **CRC32, MD5, SHA-1, SHA-256, SHA-512, and BLAKE2b** checksums from both the GUI dialog and the CLI.
- **Bilingual & Auto-Saving Settings**: Instant switching between **English** and **Indonesian**, **Light / Dark / System** themes, and automatic saving of all settings.

---

## Security

- **Anti Zip Slip**: Rejects absolute paths, `..` traversal, and drive letters inside archive entries.
- **Symlink & Junction Protection**: Prevents symlinks/junctions from escaping the extraction target directory.
- **Zip Bomb Detection**: Flags suspicious compression ratios and prompts for explicit user confirmation.
- **Windows Path Sanitization**: Safely handles reserved Windows filenames and Alternate Data Streams (ADS), and propagates *Mark-of-the-Web (MotW)*.
- **Memory-Safe Secrets**: Passwords are never written to disk or logs and are wiped from memory with `zeroize`.
- **Resilient Error Handling**: Partial output files are cleaned up on failure or cancellation, and malformed archives never crash the application.

---

## CLI Usage

```text
extpeak                              Launch GUI
extpeak <archive>                    Open an archive in the GUI
extpeak list <archive>               List archive contents (alias: l)
extpeak test <archive>               Test archive integrity (alias: t)
extpeak x <archive> [-o <dir>] [-p <password>] [--allow-suspicious] [--here] [--to-folder] [--smart]
extpeak a <archive> <files...> [-p <password>] [--level N] [--encrypt-header] [-v <size>]
extpeak hash <file> [--algo crc32,md5,sha1,sha256,sha512,blake2b]   (alias: h)
extpeak --unregister-integration     Remove Windows Explorer context menu & file associations
extpeak --set-integration-toggles context-menu=on/off associations=on/off
```

---

## Building from Source

Requires **Rust stable** (MSRV 1.93+) and the `x86_64-pc-windows-msvc` target:

```bash
rustup target add x86_64-pc-windows-msvc
cargo build --release --target x86_64-pc-windows-msvc
```

To build both the **portable package** and the **64-bit Inno Setup installer** in `dist\`, run:

```bat
build.bat
```

`build.bat` compiles the release binary, stages `dist\ExtPeak-Portable-x64\`, installs Inno Setup 6 via `winget` if missing, and outputs `dist\ExtPeak-Setup-0.1.0-x64.exe` along with its SHA-256 checksum.

---

## License

Released under the [MIT License](Cargo.toml).
