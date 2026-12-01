#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

//! ExtPeak: GUI eframe/egui (Fase 2) + CLI minimal Fase 1.
//! Tanpa argumen membuka GUI; argumen path arsip membuka GUI
//! langsung pada arsip itu; `list`/`test`/`--version` memakai CLI.

mod app;
mod cli;
mod explorer;
mod i18n;
mod settings;
mod theme;
#[cfg_attr(not(windows), allow(dead_code))]
mod windows_integration;
mod worker;

use std::ffi::OsString;
use std::path::PathBuf;
use std::process::ExitCode;

#[cfg(windows)]
fn attach_console() {
    use windows::Win32::System::Console::{AttachConsole, ATTACH_PARENT_PROCESS};
    // SAFETY: AttachConsole hanya mengambil process id by value;
    // kegagalan berarti tidak ada console induk (mis. output
    // dialihkan ke pipe) dan output tetap berjalan lewat handle
    // yang diwariskan.
    unsafe {
        let _ = AttachConsole(ATTACH_PARENT_PROCESS);
    }
}

#[cfg(not(windows))]
fn attach_console() {}

fn show_gui_error(message: &str) {
    eprintln!("error: GUI gagal dimulai: {message}");
    #[cfg(windows)]
    {
        use windows::core::HSTRING;
        use windows::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONERROR, MB_OK};
        let text = HSTRING::from(message);
        let caption = HSTRING::from("ExtPeak");
        // SAFETY: MessageBoxW hanya membaca HSTRING yang masih hidup
        // selama panggilan; HWND null berarti tanpa pemilik.
        unsafe {
            let _ = MessageBoxW(None, &text, &caption, MB_OK | MB_ICONERROR);
        }
    }
}

fn main() -> ExitCode {
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    match args.first().and_then(|a| a.to_str()) {
        Some("--version")
        | Some("-V")
        | Some("list")
        | Some("l")
        | Some("test")
        | Some("t")
        | Some("hash")
        | Some("h")
        | Some("x")
        | Some("a")
        | Some("--unregister-integration")
        | Some("--set-integration-toggles")
        | Some("--help")
        | Some("-h") => {
            attach_console();
            match cli::run(&args) {
                Ok(()) => ExitCode::SUCCESS,
                Err(e) => {
                    eprintln!("error: {e:#}");
                    ExitCode::FAILURE
                }
            }
        }
        _ => {
            let first = args.first().and_then(|a| a.to_str());
            let (initial, create_sources, extract_mode) = match first {
                Some("--create") => {
                    if args.len() < 2 {
                        attach_console();
                        eprintln!("pemakaian: extpeak --create <file...>");
                        return ExitCode::FAILURE;
                    }
                    (None, args[1..].iter().map(PathBuf::from).collect(), None)
                }
                Some("--extract-here") | Some("--extract-folder") => {
                    let Some(path) = args.get(1) else {
                        attach_console();
                        eprintln!("pemakaian: extpeak --extract-here <arsip>");
                        return ExitCode::FAILURE;
                    };
                    (
                        Some(PathBuf::from(path)),
                        Vec::new(),
                        Some(if first == Some("--extract-here") {
                            app::InitialExtractMode::Here
                        } else {
                            app::InitialExtractMode::Folder
                        }),
                    )
                }
                _ => (args.first().map(PathBuf::from), Vec::new(), None),
            };
            let options = eframe::NativeOptions {
                viewport: eframe::egui::ViewportBuilder::default()
                    .with_title("ExtPeak")
                    .with_inner_size([1200.0, 760.0])
                    .with_min_inner_size([920.0, 580.0]),
                ..Default::default()
            };
            match eframe::run_native(
                "ExtPeak",
                options,
                Box::new(|cc| {
                    Ok(Box::new(app::ExtPeakApp::new(
                        cc,
                        initial,
                        create_sources,
                        extract_mode,
                    )))
                }),
            ) {
                Ok(()) => ExitCode::SUCCESS,
                Err(e) => {
                    show_gui_error(&e.to_string());
                    ExitCode::FAILURE
                }
            }
        }
    }
}
