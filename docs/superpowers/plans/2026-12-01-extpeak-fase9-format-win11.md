# ExtPeak Fase 9+10 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [x]`) syntax for tracking.

**Goal:** Support format RAR buat + CAB/ARJ/LZH/Z/ISO/JAR/UUE/LZIP/ZIPX/SFX dan redesign total UI Windows 11 Fluent.

**Architecture:** Format baru di balik trait `ArchiveBackend` yang sama; backend legacy memakai unarc-rs streaming via pipe ke `ExtractSession`; UI egui direstruktur menjadi NavigationView rail + CommandBar + ContentDialog dengan token Fluent.

**Tech Stack:** Rust stable, eframe/egui 0.36.2, rars 0.13 (write+encryption), unarc-rs 0.8, hadris-iso 2.x, lzma-rust2 (lzip).

**Spec:** docs/superpowers/specs/2026-12-01-extpeak-fase9-format-win11-design.md

**UI Mockup:** docs/mockup/extpeak-win11-mockup.html (normatif)

## Global Constraints
- Pure Rust, tanpa library C/C++ bundle; verifikasi cargo tree MSVC.
- Target Windows 10/11 x86_64-pc-windows-msvc; CRT statis; offline.
- Backup .bak-2026-12-01-fase9 sebelum edit destruktif.
- 3 tahap testing 2026-11-30 berurutan; ZIP + semua screenshot sesudah lolos.

### Task 1: Desain + rencana + mockup Win11
- [x] Spec, plan, mockup HTML (home, explorer, dialog buat/ekstrak/hash, settings, states)

### Task 2: Core format legacy + stream baru
- [x] format.rs: Cab, Arj, Lzh, UnixZ, Iso, Jar, Uue, Lzip, Zipx + deteksi magic/SFX
- [x] legacy_backend.rs (unarc-rs CAB/ARJ/LZH/Z), iso_backend.rs, stream UUE/LZIP
- [x] RAR create via rars Builder; JAR/ZIPX ke ZipBackend; SFX offset 7Z
- [x] Test roundtrip/fixture per format

### Task 3: UI Windows 11
- [x] theme.rs token Fluent Win11 light/dark + DWM Mica (Windows)
- [x] app.rs: NavigationView rail, CommandBar, ListView, ContentDialog, InfoBar, Settings cards, home/recent
- [x] Gate visual vs mockup

### Task 4: Verifikasi + serah-terima
- [x] Tahap 1 syntax, tahap 2 Python, tahap 3 cargo test + GUI screenshot
- [x] ZIP + SHA256 + ledger + MEMORY
