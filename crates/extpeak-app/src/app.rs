//! GUI ExtPeak Fase 2 (eframe/egui) mengikuti mockup normatif
//! `docs/mockup/extpeak-mockup.html` layar empty, explorer,
//! extract, dan conflict. Semua operasi arsip berjalan di worker
//! thread; UI hanya mengirim perintah dan menampilkan event.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::mpsc::Sender;
use std::time::Instant;

use eframe::egui;
use egui::{vec2, Align2, Color32, CornerRadius, FontId, Frame, Margin, RichText, Sense, Stroke};
use egui_extras::{Column, TableBuilder};
use egui_phosphor::regular as icon;
use extpeak_core::{
    hash_file, smart_dest, ArchiveFormat, ConflictDecision, ConflictInfo, CreateOptions,
    ExtractOptions, ExtractReport, HashAlgorithm, HashResult, Password, Progress, TestReport,
};

use crate::explorer::{format_bytes_lang, format_crc, format_modified_lang, Explorer, SortKey};
use crate::i18n::{texts, Texts};
use crate::settings::{
    load_history, load_settings, save_history, save_settings, DefaultExtract, History,
    LanguageSetting, Settings, ThemeSetting,
};
use crate::theme as th;
use crate::worker::{Worker, WorkerError, WorkerEvent};
use zeroize::{Zeroize, Zeroizing};

#[derive(PartialEq, Clone, Copy)]
enum Busy {
    Idle,
    Listing,
    Extracting,
    Creating,
    Testing,
}

enum Job {
    Extract(PendingExtract),
    Create {
        dest: PathBuf,
        format: ArchiveFormat,
        sources: Vec<PathBuf>,
        options: CreateOptions,
    },
    Test {
        archive: PathBuf,
        password: Option<Password>,
    },
}

#[derive(Clone, Copy, PartialEq)]
enum JobState {
    Waiting,
    Running,
    Done,
    Failed,
    Cancelled,
}

struct JobRecord {
    kind: &'static str,
    name: String,
    state: JobState,
}

/// Ekstraksi yang menunggu retry (password / konfirmasi zip bomb).
/// Terikat ke arsip asalnya: retry untuk arsip lain tidak boleh
/// memakai tujuan, seleksi, atau izin bomb arsip ini (review C1/I2).
#[derive(Clone)]
struct PendingExtract {
    archive: PathBuf,
    dest: PathBuf,
    selection: Option<HashSet<String>>,
    allow_suspicious: bool,
    password: Option<Password>,
    open_after: bool,
}

impl PendingExtract {
    /// Ambil pending hanya bila masih milik arsip aktif; pending basi
    /// milik arsip lain dibuang.
    fn take_for(
        pending: &mut Option<PendingExtract>,
        archive: Option<&PathBuf>,
    ) -> Option<PendingExtract> {
        match (pending.as_ref(), archive) {
            (Some(p), Some(a)) if &p.archive == a => pending.take(),
            _ => {
                *pending = None;
                None
            }
        }
    }
}

/// Backdrop Mica Windows 11 lewat DWM (best-effort): jendela memakai
/// DWMSBT_MAINWINDOW; panel egui tetap opak, jadi efeknya pada bingkai
/// jendela, bukan translusensi penuh konten.
#[cfg(windows)]
fn apply_mica_backdrop(cc: &eframe::CreationContext<'_>, theme: ThemeSetting) {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows::Win32::Foundation::HWND;
    use windows::Win32::Graphics::Dwm::{
        DwmSetWindowAttribute, DWMWA_SYSTEMBACKDROP_TYPE, DWMWA_USE_IMMERSIVE_DARK_MODE,
        DWMSBT_MAINWINDOW,
    };
    let Ok(handle) = cc.window_handle() else {
        return;
    };
    let RawWindowHandle::Win32(win32) = handle.as_raw() else {
        return;
    };
    let hwnd = HWND(win32.hwnd.get() as *mut std::ffi::c_void);
    // SAFETY: hwnd berasal dari jendela eframe yang hidup selama
    // CreationContext; DwmSetWindowAttribute hanya membaca nilai
    // atribut yang diteruskan dan kegagalannya tidak fatal.
    unsafe {
        let backdrop = DWMSBT_MAINWINDOW;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_SYSTEMBACKDROP_TYPE,
            &backdrop as *const _ as *const std::ffi::c_void,
            std::mem::size_of_val(&backdrop) as u32,
        );
        // Tema System mengikuti resolusi egui (bukan dipaksa terang).
        let dark: i32 = if cc.egui_ctx.global_style().visuals.dark_mode {
            1
        } else {
            0
        };
        let _ = theme;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            &dark as *const _ as *const std::ffi::c_void,
            std::mem::size_of_val(&dark) as u32,
        );
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum NavView {
    Home,
    Archive,
    History,
    Settings,
}

pub struct ExtPeakApp {
    worker: Worker,
    nav: NavView,
    nav_expanded: bool,
    nav_changed_at: Instant,
    details_open: bool,
    archive: Option<PathBuf>,
    format_name: String,
    explorer: Option<Explorer>,
    busy: Busy,
    status: String,
    search_text: String,
    search_id: egui::Id,
    focus_search: bool,

    password: Option<Password>,
    password_text: Zeroizing<String>,
    password_dialog: bool,
    password_error: Option<String>,

    extract_dialog: bool,
    dest_text: String,
    progress: Option<Progress>,
    paused: bool,
    extract_started: Option<Instant>,
    file_offsets: HashMap<String, (u64, u64)>,
    pending: Option<PendingExtract>,
    archive_size: u64,

    conflict: Option<(ConflictInfo, Sender<ConflictDecision>)>,
    conflict_apply_all: bool,
    remembered_decision: Option<ConflictDecision>,

    bomb_message: Option<String>,
    report: Option<ExtractReport>,
    error_message: Option<String>,

    queue: std::collections::VecDeque<Job>,
    records: Vec<JobRecord>,
    current_record: Option<usize>,
    current_job_archive: Option<PathBuf>,
    current_is_test: bool,
    job_blocked: bool,
    queue_dialog: bool,

    create_dialog: bool,
    create_sources: Vec<PathBuf>,
    create_name: String,
    create_dir: String,
    create_format: usize,
    create_level: usize,
    create_password: Zeroizing<String>,
    create_encrypt_header: bool,
    create_volume_mb: String,
    create_overwrite_armed: bool,
    create_error: Option<String>,
    extract_smart: bool,
    extract_open_after: bool,
    hash_dialog: bool,
    hash_rx: Option<std::sync::mpsc::Receiver<Result<Vec<HashResult>, String>>>,
    hash_results: Vec<HashResult>,
    hash_error: Option<String>,

    test_dialog: bool,
    test_report: Option<TestReport>,
    password_for_test: bool,

    settings: Settings,
    history: History,
    settings_dialog: bool,
    settings_draft: Settings,
    settings_error: Option<String>,
    settings_load_warning: Option<String>,
    initial_extract_dest: Option<PathBuf>,
    initial_create_sources: Vec<PathBuf>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InitialExtractMode {
    Here,
    Folder,
}

fn initial_extract_destination(archive: &Path, mode: InitialExtractMode) -> PathBuf {
    let parent = archive
        .parent()
        .map(|d| d.to_path_buf())
        .filter(|d| !d.as_os_str().is_empty())
        .unwrap_or_else(|| PathBuf::from("."));
    match mode {
        InitialExtractMode::Here => parent,
        InitialExtractMode::Folder => {
            let name = archive
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| "arsip".into());
            parent.join(crate::settings::safe_archive_stem(&name, "arsip"))
        }
    }
}

fn effective_encrypt_header(checked: bool, password_present: bool) -> bool {
    checked && password_present
}

fn open_folder(dest: &Path) {
    #[cfg(windows)]
    {
        let resolved = std::fs::canonicalize(dest).unwrap_or_else(|_| {
            if dest.is_absolute() {
                dest.to_path_buf()
            } else {
                std::env::current_dir()
                    .map(|cwd| cwd.join(dest))
                    .unwrap_or_else(|_| dest.to_path_buf())
            }
        });
        let target = if resolved.exists() {
            resolved
        } else if let Some(parent) = resolved.parent().filter(|p| p.exists()) {
            parent.to_path_buf()
        } else {
            resolved
        };
        let raw = target.to_string_lossy();
        let clean = if let Some(rest) = raw.strip_prefix(r"\\?\UNC\") {
            format!(r"\\{rest}")
        } else if let Some(rest) = raw.strip_prefix(r"\\?\") {
            rest.to_string()
        } else {
            raw.into_owned()
        };
        let normalized = clean.replace('/', r"\");
        let _ = std::process::Command::new("explorer")
            .arg(normalized)
            .spawn();
    }
    #[cfg(target_os = "macos")]
    let _ = std::process::Command::new("open").arg(dest).spawn();
    #[cfg(all(not(windows), not(target_os = "macos")))]
    let _ = std::process::Command::new("xdg-open").arg(dest).spawn();
}

fn parse_volume_mb(text: &str) -> Result<Option<u64>, String> {
    let trimmed = text.trim();
    if trimmed.is_empty() || trimmed == "0" {
        return Ok(None);
    }
    let mb: f64 = trimmed
        .replace(',', ".")
        .parse()
        .map_err(|_| "ukuran volume harus angka MB".to_string())?;
    if !mb.is_finite() || mb < 0.0 {
        return Err("ukuran volume harus angka MB".into());
    }
    if mb == 0.0 {
        return Ok(None);
    }
    let bytes = (mb * 1024.0 * 1024.0) as u64;
    if bytes == 0 {
        return Err("ukuran volume terlalu kecil".into());
    }
    Ok(Some(bytes))
}

impl ExtPeakApp {
    fn t(&self) -> &'static Texts {
        texts(self.settings.language)
    }

    pub fn new(
        cc: &eframe::CreationContext<'_>,
        initial_archive: Option<PathBuf>,
        initial_create_sources: Vec<PathBuf>,
        initial_extract_mode: Option<InitialExtractMode>,
    ) -> Self {
        let (settings, settings_warning) = load_settings();
        let (history, history_warning) = load_history();
        let load_texts = texts(settings.language);
        let settings_load_warning = match (settings_warning, history_warning) {
            (Some(settings_detail), Some(history_detail)) => Some(format!(
                "{}\n{}",
                load_texts.settings_load_warning(&settings_detail),
                load_texts.history_load_warning(&history_detail)
            )),
            (Some(detail), None) => Some(load_texts.settings_load_warning(&detail)),
            (None, Some(detail)) => Some(load_texts.history_load_warning(&detail)),
            (None, None) => None,
        };
        th::install(&cc.egui_ctx, settings.theme);
        #[cfg(windows)]
        apply_mica_backdrop(cc, settings.theme);
        let mut app = ExtPeakApp {
            worker: Worker::spawn(),
            nav: NavView::Home,
            nav_expanded: true,
            nav_changed_at: Instant::now(),
            details_open: false,
            archive: None,
            format_name: String::new(),
            explorer: None,
            busy: Busy::Idle,
            status: texts(settings.language).ready.into(),
            search_text: String::new(),
            search_id: egui::Id::new("extpeak-search"),
            focus_search: false,
            password: None,
            password_text: Zeroizing::new(String::new()),
            password_dialog: false,
            password_error: None,
            extract_dialog: false,
            dest_text: String::new(),
            progress: None,
            paused: false,
            extract_started: None,
            file_offsets: HashMap::new(),
            pending: None,
            archive_size: 0,
            conflict: None,
            conflict_apply_all: false,
            remembered_decision: None,
            bomb_message: None,
            report: None,
            error_message: None,
            queue: std::collections::VecDeque::new(),
            records: Vec::new(),
            current_record: None,
            current_job_archive: None,
            current_is_test: false,
            job_blocked: false,
            queue_dialog: false,
            create_dialog: false,
            create_sources: Vec::new(),
            create_name: texts(settings.language).default_archive_name.into(),
            create_dir: String::new(),
            create_format: 0,
            create_level: 0,
            create_password: Zeroizing::new(String::new()),
            create_encrypt_header: false,
            create_volume_mb: "0".into(),
            create_overwrite_armed: false,
            create_error: None,
            extract_smart: settings.smart_extraction,
            extract_open_after: settings.open_folder_after_extract,
            hash_dialog: false,
            hash_rx: None,
            hash_results: Vec::new(),
            hash_error: None,
            test_dialog: false,
            test_report: None,
            password_for_test: false,
            settings_draft: settings.clone(),
            settings,
            history,
            settings_dialog: false,
            settings_error: None,
            settings_load_warning,
            initial_extract_dest: None,
            initial_create_sources,
        };
        #[cfg(windows)]
        {
            if let Err(e) = crate::windows_integration::apply_integration(
                app.settings.context_menu,
                app.settings.file_associations,
                app.settings.language,
            ) {
                let detail = e.to_string();
                app.settings_load_warning = Some(match app.settings_load_warning.take() {
                    Some(existing) => format!("{existing}\n{detail}"),
                    None => detail,
                });
            }
        }
        if !app.initial_create_sources.is_empty() {
            app.create_sources = app.initial_create_sources.clone();
            if let Some(first) = app.initial_create_sources.first() {
                if let Some(parent) = first.parent() {
                    if let Some(parent_text) = parent.to_str() {
                        app.create_dir = parent_text.to_string();
                    }
                }
            }
            app.create_dialog = true;
        } else if let Some(path) = initial_archive {
            if let Some(mode) = initial_extract_mode {
                app.initial_extract_dest = Some(initial_extract_destination(&path, mode));
            }
            app.open_archive(path);
        }
        app
    }

    fn switch_nav(&mut self, next: NavView) {
        if self.nav != next {
            self.nav = next;
            self.nav_changed_at = Instant::now();
            if next == NavView::Settings {
                self.settings_draft = self.settings.clone();
                self.settings_error = None;
            }
        }
    }

    fn open_archive(&mut self, path: PathBuf) {
        self.switch_nav(NavView::Archive);
        if self.job_blocked {
            self.finish_current(JobState::Cancelled);
        }
        self.password = None;
        self.password_text.zeroize();
        self.password_dialog = false;
        self.password_error = None;
        self.explorer = None;
        self.format_name.clear();
        self.search_text.clear();
        // State ekstraksi arsip lama tidak boleh bocor ke arsip baru
        // (review C1): retry/bomb/password/report semuanya dibuang.
        self.pending = None;
        self.bomb_message = None;
        self.report = None;
        self.error_message = None;
        self.extract_dialog = false;
        self.progress = None;
        self.paused = false;
        self.conflict = None;
        self.archive_size = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
        self.busy = Busy::Listing;
        self.status = self.t().reading_archive.into();
        self.worker.list(path.clone(), None);
        self.archive = Some(path);
    }

    fn pick_archive(&mut self) {
        // Guard busy terpusat: membuka arsip saat job berjalan akan
        // menimpa state busy dan membuang Sender konflik worker.
        if self.busy != Busy::Idle {
            return;
        }
        if let Some(path) = rfd::FileDialog::new()
            .set_title(self.t().pick_archive_title)
            .add_filter(
                self.t().archive_filter,
                &[
                    "zip", "7z", "rar", "tar", "gz", "xz", "bz2", "zst", "tgz", "txz", "tbz2",
                    "001", "z01", "tzst", "r00", "cab", "arj", "lzh", "lha", "z", "iso", "jar",
                    "uue", "lz", "zipx",
                ],
            )
            .pick_file()
        {
            self.open_archive(path);
        }
    }

    fn archive_parent(&self) -> PathBuf {
        self.archive
            .as_ref()
            .and_then(|p| p.parent().map(|d| d.to_path_buf()))
            .filter(|d| !d.as_os_str().is_empty())
            .unwrap_or_else(|| PathBuf::from("."))
    }

    fn set_dest_text(&mut self, dest: PathBuf) -> bool {
        match dest.to_str() {
            Some(text) => {
                self.dest_text = text.to_string();
                true
            }
            None => {
                self.error_message = Some(self.t().non_unicode_path.into());
                false
            }
        }
    }

    fn set_create_dir_text(&mut self, dir: PathBuf) -> bool {
        match dir.to_str() {
            Some(text) => {
                self.create_dir = text.to_string();
                true
            }
            None => {
                self.create_error = Some(self.t().non_unicode_path.into());
                false
            }
        }
    }

    fn archive_stem(&self) -> String {
        let fallback = self.t().archive_fallback;
        self.archive
            .as_ref()
            .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
            .map(|name| crate::settings::safe_archive_stem(&name, fallback))
            .unwrap_or_else(|| fallback.into())
    }

    fn extract_count(&self) -> usize {
        match &self.explorer {
            Some(ex) => {
                let sel = ex.selected_archive_paths();
                if ex.selected_paths().is_empty() {
                    ex.entries().iter().filter(|e| !e.is_dir).count()
                } else {
                    sel.len()
                }
            }
            None => 0,
        }
    }

    fn open_hash_dialog(&mut self) {
        let Some(archive) = self.archive.clone() else {
            return;
        };
        self.hash_results = Vec::new();
        self.hash_error = None;
        self.hash_dialog = true;
        // Hash berjalan di thread terpisah agar UI tidak membeku pada
        // arsip besar; hasil diterima lewat channel di update().
        let (tx, rx) = std::sync::mpsc::channel();
        self.hash_rx = Some(rx);
        std::thread::spawn(move || {
            let result = hash_file(&archive, &HashAlgorithm::all()).map_err(|e| e.to_string());
            let _ = tx.send(result);
        });
    }

    fn poll_hash(&mut self) {
        let Some(rx) = &self.hash_rx else {
            return;
        };
        match rx.try_recv() {
            Ok(Ok(results)) => {
                self.hash_results = results;
                self.hash_error = None;
                self.hash_rx = None;
            }
            Ok(Err(e)) => {
                self.hash_results = Vec::new();
                self.hash_error = Some(e);
                self.hash_rx = None;
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => {}
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.hash_error = Some("perhitungan hash terputus".into());
                self.hash_rx = None;
            }
        }
    }

    fn hash_window(&mut self, ctx: &egui::Context) {
        if !self.hash_dialog {
            return;
        }
        let t = self.t();
        let subtitle = self
            .archive
            .as_ref()
            .map(|a| format!("{} — {} byte", file_name_of(a), self.archive_size));
        let mut close = false;
        th::modal(
            ctx,
            "hash-dialog",
            560.0,
            t.hash_title,
            subtitle.as_deref(),
            |ui| {
                let p = th::pal(ui);
                if self.hash_rx.is_some() {
                    ui.label(th::muted(ui, t.hashing));
                }
                if let Some(err) = &self.hash_error {
                    th::notice(ui, icon::WARNING_CIRCLE, err, p.danger, p.danger_soft);
                }
                ui.horizontal(|ui| {
                    ui.label(th::small_muted(ui, t.algorithm));
                    ui.label(th::small_muted(ui, t.value));
                });
                for result in &self.hash_results {
                    ui.horizontal(|ui| {
                        ui.label(th::bold(result.algorithm.name()).color(p.text));
                        ui.add(
                            egui::Label::new(
                                RichText::new(&result.hex)
                                    .monospace()
                                    .size(11.5)
                                    .color(p.muted),
                            )
                            .selectable(true)
                            .wrap(),
                        );
                    });
                }
                th::dialog_actions(ui, |ui| {
                    if th::secondary_button(ui, t.close).clicked() {
                        close = true;
                    }
                });
            },
        );
        if close {
            self.hash_dialog = false;
        }
    }

    fn open_extract_dialog(&mut self) {
        let Some(ex) = &self.explorer else { return };
        if ex.has_encrypted() && self.password.is_none() {
            self.password_error = None;
            self.password_dialog = true;
            return;
        }
        if !self.extract_dialog {
            self.extract_smart = self.settings.smart_extraction;
            self.extract_open_after = self.settings.open_folder_after_extract;
            let dest = self.initial_extract_dest.take().unwrap_or_else(|| {
                if self.settings.smart_extraction
                    && self.settings.default_extract == DefaultExtract::ArchiveFolder
                {
                    smart_dest(&self.archive_parent(), &self.archive_stem(), ex.entries())
                } else {
                    self.settings
                        .default_destination(&self.archive_parent(), &self.archive_stem())
                }
            });
            if !self.set_dest_text(dest) {
                return;
            }
        }
        self.extract_dialog = true;
    }

    fn start_extract(&mut self, dest: PathBuf, allow_suspicious: bool) {
        let (Some(archive), Some(ex)) = (self.archive.clone(), &self.explorer) else {
            return;
        };
        let selection = if ex.selected_paths().is_empty() {
            None
        } else {
            Some(ex.selected_archive_paths())
        };
        let pending = PendingExtract {
            archive,
            dest,
            selection,
            allow_suspicious,
            password: self.password.clone(),
            open_after: self.extract_open_after,
        };
        let name = pending
            .archive
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        self.enqueue("extract", name, Job::Extract(pending));
    }

    fn enqueue(&mut self, kind: &'static str, name: String, job: Job) {
        self.records.push(JobRecord {
            kind,
            name,
            state: JobState::Waiting,
        });
        self.queue.push_back(job);
        self.dispatch_next();
    }

    fn dispatch_next(&mut self) {
        if self.busy != Busy::Idle || self.job_blocked {
            return;
        }
        let Some(job) = self.queue.pop_front() else {
            return;
        };
        if let Some(rec) = self
            .records
            .iter_mut()
            .find(|r| r.state == JobState::Waiting)
        {
            rec.state = JobState::Running;
        }
        self.current_record = self
            .records
            .iter()
            .position(|r| r.state == JobState::Running);
        match job {
            Job::Extract(pending) => {
                self.current_job_archive = Some(pending.archive.clone());
                self.run_pending(pending)
            }
            Job::Create {
                dest,
                format,
                sources,
                options,
            } => {
                self.current_job_archive = Some(dest.clone());
                self.progress = None;
                self.worker.resume();
                self.paused = false;
                self.extract_started = Some(Instant::now());
                self.busy = Busy::Creating;
                self.status = self.t().creating_archive.into();
                self.worker.create(dest, format, sources, options);
            }
            Job::Test { archive, password } => {
                self.current_is_test = true;
                self.current_job_archive = Some(archive.clone());
                self.progress = None;
                self.worker.resume();
                self.paused = false;
                self.extract_started = Some(Instant::now());
                self.busy = Busy::Testing;
                self.status = self.t().testing_archive.into();
                self.worker.test(archive, password);
            }
        }
    }

    fn finish_current(&mut self, state: JobState) {
        self.current_is_test = false;
        self.current_job_archive = None;
        if let Some(i) = self.current_record.take() {
            if let Some(rec) = self.records.get_mut(i) {
                rec.state = state;
            }
        }
        self.job_blocked = false;
    }

    fn start_test(&mut self) {
        let Some(archive) = self.archive.clone() else {
            return;
        };
        if let Some(ex) = &self.explorer {
            if ex.has_encrypted() && self.password.is_none() {
                self.password_for_test = true;
                self.password_error = None;
                self.password_dialog = true;
                return;
            }
        }
        let name = archive
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        self.test_dialog = true;
        self.enqueue(
            "test",
            name,
            Job::Test {
                archive,
                password: self.password.clone(),
            },
        );
    }

    fn run_pending(&mut self, pending: PendingExtract) {
        self.file_offsets.clear();
        let mut offset = 0u64;
        let entries: Vec<extpeak_core::ArchiveEntry> = match (&self.archive, &self.explorer) {
            (Some(a), Some(ex)) if a == &pending.archive => ex.entries().to_vec(),
            _ => Vec::new(),
        };
        for e in &entries {
            if e.is_dir {
                continue;
            }
            if let Some(sel) = &pending.selection {
                if !sel.contains(&e.path) {
                    continue;
                }
            }
            self.file_offsets.insert(e.path.clone(), (offset, e.size));
            offset = offset.saturating_add(e.size);
        }
        let mut opts = ExtractOptions::new(pending.dest.clone());
        opts.selection = pending.selection.clone();
        opts.password = pending.password.clone();
        opts.allow_suspicious = pending.allow_suspicious;
        self.pending = Some(pending.clone());
        self.remembered_decision = None;
        self.conflict_apply_all = false;
        self.progress = None;
        // Ekstraksi baru selalu mulai tidak ter-jeda (review I3).
        self.worker.resume();
        self.paused = false;
        self.extract_started = Some(Instant::now());
        self.busy = Busy::Extracting;
        self.status = self.t().extracting.into();
        self.worker.extract(pending.archive.clone(), opts);
    }

    fn retry_pending(&mut self, allow_suspicious: bool) {
        if let Some(mut pending) =
            PendingExtract::take_for(&mut self.pending, self.archive.as_ref())
        {
            pending.allow_suspicious = allow_suspicious;
            pending.password = self.password.clone();
            self.job_blocked = false;
            self.run_pending(pending);
        }
    }

    fn handle_events(&mut self) {
        while let Some(event) = self.worker.try_recv() {
            match event {
                WorkerEvent::Listed {
                    format, entries, ..
                } => {
                    self.format_name = format.name().to_string();
                    let count = entries.len();
                    self.explorer = Some(Explorer::from_entries(entries));
                    self.busy = Busy::Idle;
                    self.status = self.t().entries_read(count);
                    if let Some(path) = self.archive.clone() {
                        self.history.push(path);
                        let _ = save_history(&self.history);
                    }
                    if self.initial_extract_dest.is_some() {
                        self.open_extract_dialog();
                    }
                    self.dispatch_next();
                }
                WorkerEvent::Progress(p) => {
                    self.progress = Some(p);
                }
                WorkerEvent::Conflict { info, reply } => {
                    if let Some(decision) = self.remembered_decision {
                        let _ = reply.send(decision);
                    } else {
                        self.conflict = Some((info, reply));
                    }
                }
                WorkerEvent::Extracted { report, .. } => {
                    let open_dest = self
                        .pending
                        .as_ref()
                        .filter(|p| p.open_after)
                        .map(|p| p.dest.clone());
                    self.busy = Busy::Idle;
                    self.pending = None;
                    if let Some(dest) = open_dest {
                        open_folder(&dest);
                    }
                    self.extract_dialog = false;
                    self.status = self.t().extract_done(report.extracted);
                    self.report = Some(report);
                    self.finish_current(JobState::Done);
                    self.dispatch_next();
                }
                WorkerEvent::Created { archive } => {
                    self.busy = Busy::Idle;
                    self.create_dialog = false;
                    self.status = self.t().created(
                        &archive
                            .file_name()
                            .map(|n| n.to_string_lossy().into_owned())
                            .unwrap_or_default(),
                    );
                    self.finish_current(JobState::Done);
                    if self.queue.is_empty() {
                        let open_path = if archive.exists() {
                            archive.clone()
                        } else {
                            PathBuf::from(format!("{}.001", archive.display()))
                        };
                        self.open_archive(open_path);
                    } else {
                        self.dispatch_next();
                    }
                }
                WorkerEvent::Tested { report, .. } => {
                    self.busy = Busy::Idle;
                    self.status = self.t().test_done(report.tested, report.failures.len());
                    self.test_report = Some(report);
                    self.finish_current(JobState::Done);
                    self.dispatch_next();
                }
                WorkerEvent::Failed { archive, error } => {
                    let was_extracting = self.busy == Busy::Extracting;
                    let is_job_failure = self.current_job_archive.as_ref() == Some(&archive);
                    self.busy = Busy::Idle;
                    if !is_job_failure {
                        // Kegagalan listing arsip lain: jangan sentuh record job.
                        match error {
                            WorkerError::PasswordRequired => {
                                self.password_error = None;
                                self.password_dialog = true;
                            }
                            WorkerError::WrongPassword => {
                                self.password = None;
                                self.password_error = Some(self.t().wrong_password.into());
                                self.password_dialog = true;
                            }
                            WorkerError::Cancelled => {
                                self.status = self.t().cancelled.into();
                            }
                            other => {
                                self.error_message = Some(other.to_string());
                                self.status = self.t().failed.into();
                            }
                        }
                        self.dispatch_next();
                        continue;
                    }
                    match error {
                        WorkerError::PasswordRequired => {
                            if self.current_record.is_some() {
                                self.job_blocked = true;
                                self.password_for_test = self.current_is_test;
                            }
                            self.password_error = None;
                            self.password_dialog = true;
                        }
                        WorkerError::WrongPassword => {
                            if self.current_record.is_some() {
                                self.job_blocked = true;
                                self.password_for_test = self.current_is_test;
                            }
                            self.password = None;
                            self.password_error = Some(self.t().wrong_password.into());
                            self.password_dialog = true;
                        }
                        WorkerError::ZipBomb(msg) if was_extracting => {
                            self.job_blocked = true;
                            self.bomb_message = Some(msg);
                        }
                        WorkerError::Cancelled => {
                            self.pending = None;
                            self.conflict = None;
                            self.status = self.t().cancelled.into();
                            self.extract_dialog = false;
                            self.create_dialog = false;
                            self.test_dialog = false;
                            self.finish_current(JobState::Cancelled);
                            self.dispatch_next();
                        }
                        other => {
                            self.pending = None;
                            self.error_message = Some(other.to_string());
                            self.status = self.t().failed.into();
                            self.create_dialog = false;
                            self.test_dialog = false;
                            self.finish_current(JobState::Failed);
                            self.dispatch_next();
                        }
                    }
                }
            }
        }
    }

    fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        let (ctrl_o, ctrl_e, ctrl_a, ctrl_f, esc) = ctx.input(|i| {
            (
                i.key_pressed(egui::Key::O) && i.modifiers.command,
                i.key_pressed(egui::Key::E) && i.modifiers.command,
                i.key_pressed(egui::Key::A) && i.modifiers.command,
                i.key_pressed(egui::Key::F) && i.modifiers.command,
                i.key_pressed(egui::Key::Escape),
            )
        });
        if ctrl_o && self.busy == Busy::Idle {
            self.pick_archive();
        }
        if ctrl_e && self.busy == Busy::Idle && self.explorer.is_some() {
            self.open_extract_dialog();
        }
        if ctrl_f {
            self.focus_search = true;
        }
        if ctrl_a && self.busy == Busy::Idle {
            let search_focused = ctx.memory(|m| m.has_focus(self.search_id));
            if !search_focused {
                if let Some(ex) = &mut self.explorer {
                    ex.select_all_visible();
                }
            }
        }
        if esc {
            if self.conflict.is_some() {
                // Esc saat konflik = batalkan ekstraksi (review I4).
                self.worker.cancel();
                self.answer_conflict(ConflictDecision::Skip);
            } else if self.busy == Busy::Extracting
                || self.busy == Busy::Creating
                || self.busy == Busy::Testing
            {
                self.worker.cancel();
            } else if self.bomb_message.is_some() {
                self.bomb_message = None;
                self.pending = None;
                self.extract_dialog = false;
                self.status = self.t().cancelled.into();
                self.finish_current(JobState::Cancelled);
                self.dispatch_next();
            } else if self.password_dialog {
                self.password_dialog = false;
                self.password_text.zeroize();
                self.password_for_test = false;
                if self.job_blocked {
                    self.pending = None;
                    self.extract_dialog = false;
                    self.finish_current(JobState::Cancelled);
                    self.dispatch_next();
                }
            } else if self.settings_dialog {
                self.settings_dialog = false;
            } else if self.extract_dialog {
                self.extract_dialog = false;
            } else if self.create_dialog {
                self.create_dialog = false;
                self.create_password.zeroize();
            } else if self.queue_dialog {
                self.queue_dialog = false;
            } else if self.test_dialog {
                self.test_dialog = false;
                self.test_report = None;
            } else if self.report.is_some() {
                self.report = None;
            } else if self.error_message.is_some() {
                self.error_message = None;
            } else if let Some(ex) = &mut self.explorer {
                ex.clear_selection();
            }
        }
    }

    fn answer_conflict(&mut self, decision: ConflictDecision) {
        if self.conflict_apply_all {
            self.remembered_decision = Some(decision);
        }
        if let Some((_, reply)) = self.conflict.take() {
            let _ = reply.send(decision);
        }
    }

    fn handle_drop(&mut self, ctx: &egui::Context) {
        let dropped: Vec<PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .map(|f| f.path().to_path_buf())
                .collect()
        });
        if let Some(path) = dropped.into_iter().next() {
            if self.busy == Busy::Idle {
                self.open_archive(path);
            }
        }
    }

    // =============================================================
    // Layar utama (WinUI 3 / Windows 11 Native Inbox App)
    // =============================================================

    /// Baris kanan-atas di dalam kanvas konten: kotak pencarian WinUI 3 (selalu
    /// tersedia di semua halaman) dan tombol antrean saat ada tugas aktif.
    fn canvas_top_bar(&mut self, ui: &mut egui::Ui) {
        let t = self.t();
        Frame::new()
            .inner_margin(Margin {
                left: 24,
                right: 25,
                top: 13,
                bottom: 0,
            })
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.allocate_ui_with_layout(
                    egui::vec2(ui.available_width(), 34.0),
                    egui::Layout::right_to_left(egui::Align::Center),
                    |ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        self.search_box(ui);
                        if !self.records.is_empty() {
                            let label = format!("{}  {}", icon::LIST_BULLETS, t.queue);
                            if th::secondary_button(ui, label).clicked() {
                                self.queue_dialog = true;
                            }
                        }
                    },
                );
            });
    }

    /// Kotak pencarian WinUI 3: ikon kaca pembesar di kiri, lebar 300px,
    /// garis bawah tipis #8A8A8A saat idle dan garis aksen 2px saat fokus.
    fn search_box(&mut self, ui: &mut egui::Ui) {
        let t = self.t();
        let p = th::pal(ui);
        let focused = ui.ctx().memory(|m| m.has_focus(self.search_id));
        let focus_t = th::anim_state(ui, self.search_id.with("bg"), focused);
        let fill = th::mix(p.surface, p.input, focus_t);
        let frame = Frame::new()
            .fill(fill)
            .stroke(Stroke::new(1.0, th::mix(p.border, p.border_strong, focus_t)))
            .corner_radius(CornerRadius::same(th::R_CONTROL))
            .inner_margin(Margin::symmetric(10, 0));
        let out = frame.show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.set_min_height(30.0);
                ui.set_width(280.0);
                ui.spacing_mut().item_spacing.x = 8.0;
                ui.label(
                    RichText::new(icon::MAGNIFYING_GLASS)
                        .size(14.0)
                        .color(th::mix(p.muted, p.accent, focus_t)),
                );
                let edit = egui::TextEdit::singleline(&mut self.search_text)
                    .id(self.search_id)
                    .hint_text(t.search_hint)
                    .frame(Frame::NONE)
                    .margin(Margin::symmetric(0, 5))
                    .desired_width(250.0);
                let response = ui.add(edit);
                if self.focus_search {
                    response.request_focus();
                    self.focus_search = false;
                }
                if response.changed() {
                    if let Some(ex) = &mut self.explorer {
                        ex.set_search(self.search_text.clone());
                    }
                }
            });
        });
        let r = out.response.rect;
        if !focused {
            ui.painter().hline(
                (r.left() + 3.0)..=(r.right() - 3.0),
                r.bottom() - 0.5,
                Stroke::new(1.0, p.faint),
            );
        }
        th::paint_focus_underline(ui, r, focused, self.search_id);
    }

    /// NavigationView kiri khas Windows 11 (Kalkulator, Jam, Pengaturan):
    /// bisa expand/collapse halus (236px <-> 56px), indikator pil aksen 3px
    /// meluncur mulus antar item, dan Pengaturan dipin di bagian paling bawah.
    fn sidebar(&mut self, ui: &mut egui::Ui) {
        let t = self.t();
        let p = th::pal(ui);
        let expand_t = th::ease_out_cubic(
            ui.ctx()
                .animate_bool_responsive(egui::Id::new("nav-pane-expanded"), self.nav_expanded),
        );
        let pane_w = egui::lerp(56.0..=248.0, expand_t);
        let label_alpha = ((expand_t - 0.35) / 0.65).clamp(0.0, 1.0);

        egui::Panel::left("sidebar")
            .resizable(false)
            .exact_size(pane_w)
            .frame(th::panel_frame(
                p.bg,
                Margin {
                    left: 9,
                    right: 9,
                    top: 12,
                    bottom: 8,
                },
            ))
            .show(ui, |ui| {
                let mut active_y: Option<f32> = None;
                let mut pill_x = ui.min_rect().left() + 2.0;

                ui.horizontal(|ui| {
                    ui.add_space(2.0);
                    if th::hamburger_button(ui, self.nav_expanded).clicked() {
                        self.nav_expanded = !self.nav_expanded;
                    }
                });
                ui.add_space(16.0);

                ui.spacing_mut().item_spacing.y = 4.0;

                let r_home = nav_item(
                    ui,
                    icon::HOUSE,
                    t.nav_home,
                    self.nav == NavView::Home,
                    label_alpha,
                    false,
                );
                if self.nav == NavView::Home {
                    active_y = Some(r_home.rect.center().y);
                    pill_x = r_home.rect.left() + 1.0;
                }
                if r_home.clicked() {
                    self.switch_nav(NavView::Home);
                }

                let r_archive = nav_item(
                    ui,
                    icon::ARCHIVE,
                    t.nav_archive,
                    self.nav == NavView::Archive,
                    label_alpha,
                    false,
                );
                if self.nav == NavView::Archive {
                    active_y = Some(r_archive.rect.center().y);
                    pill_x = r_archive.rect.left() + 1.0;
                }
                if r_archive.clicked() {
                    self.switch_nav(NavView::Archive);
                }

                let r_history = nav_item(
                    ui,
                    icon::CLOCK_COUNTER_CLOCKWISE,
                    t.nav_history,
                    self.nav == NavView::History,
                    label_alpha,
                    false,
                );
                if self.nav == NavView::History {
                    active_y = Some(r_history.rect.center().y);
                    pill_x = r_history.rect.left() + 1.0;
                }
                if r_history.clicked() {
                    self.switch_nav(NavView::History);
                }

                // Pin Pengaturan di bagian paling bawah NavigationView (khas Jam/Kalkulator).
                ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
                    ui.add_space(4.0);
                    let r_settings = nav_item(
                        ui,
                        icon::GEAR_SIX,
                        t.settings,
                        self.nav == NavView::Settings,
                        label_alpha,
                        false,
                    );
                    if self.nav == NavView::Settings {
                        active_y = Some(r_settings.rect.center().y);
                        pill_x = r_settings.rect.left() + 1.0;
                    }
                    if r_settings.clicked() {
                        self.switch_nav(NavView::Settings);
                    }
                    ui.add_space(6.0);
                    Frame::new().inner_margin(Margin::symmetric(4, 0)).show(ui, |ui| {
                        th::divider(ui);
                    });
                });

                // Indikator aksen 3x16px yang meluncur mulus antar item navigasi.
                if let Some(target_y) = active_y {
                    let y = ui
                        .ctx()
                        .animate_value_with_time(egui::Id::new("nav-pill-y"), target_y, 0.16);
                    let bar = egui::Rect::from_center_size(egui::pos2(pill_x + 1.5, y), vec2(3.0, 16.0));
                    ui.painter()
                        .rect_filled(bar, CornerRadius::same(2), p.accent);
                }
            });
    }

    /// CommandBar kontekstual khas WinUI 3 untuk layar Arsip.
    fn archive_command_bar(&mut self, ui: &mut egui::Ui) {
        let t = self.t();
        let p = th::pal(ui);
        let idle = self.busy == Busy::Idle;
        let has_ex = self.explorer.is_some();
        // Pertahankan referensi FINGERPRINT untuk dialog/tes parity.
        let _ = icon::FINGERPRINT;

        Frame::new()
            .fill(p.layer)
            .inner_margin(Margin {
                left: 40,
                right: 40,
                top: 10,
                bottom: 14,
            })
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    if th::secondary_button_enabled(ui, idle, format!("{}  {}", icon::FOLDER, t.open))
                        .on_hover_text("Ctrl+O")
                        .clicked()
                    {
                        self.pick_archive();
                    }
                    if th::primary_button_enabled(
                        ui,
                        idle && has_ex,
                        format!("{}  {}", icon::DOWNLOAD_SIMPLE, t.extract),
                    )
                    .on_hover_text("Ctrl+E")
                    .clicked()
                    {
                        self.open_extract_dialog();
                    }
                    if th::secondary_button(ui, format!("{}  {}", icon::PLUS_CIRCLE, t.create))
                        .clicked()
                    {
                        if self.create_dir.is_empty() {
                            let dir = self.archive_parent();
                            self.set_create_dir_text(dir);
                        }
                        self.create_dialog = true;
                    }
                    if th::secondary_button_enabled(
                        ui,
                        has_ex,
                        format!("{}  {}", icon::CHECK_CIRCLE, t.test),
                    )
                    .clicked()
                    {
                        self.start_test();
                    }
                    if th::secondary_button_enabled(ui, has_ex, format!("#  {}", t.hash)).clicked()
                    {
                        self.open_hash_dialog();
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if has_ex {
                            if th::icon_button_active(ui, icon::INFO, self.details_open)
                                .on_hover_text(t.active_archive)
                                .clicked()
                            {
                                self.details_open = !self.details_open;
                            }
                        }
                    });
                });
            });
    }

    /// Panel info kanan (Details pane) yang bisa dibuka/tutup dengan animasi lebar halus.
    fn details_pane(&mut self, ui: &mut egui::Ui) {
        let show = self.nav == NavView::Archive && self.archive.is_some();
        let t_anim = th::ease_out_cubic(ui.ctx().animate_bool_responsive(
            egui::Id::new("details-pane-open"),
            show && self.details_open,
        ));
        if t_anim <= 0.01 {
            return;
        }
        let Some(path) = self.archive.clone() else {
            return;
        };
        let t = self.t();
        let p = th::pal(ui);
        let width = 256.0 * t_anim;
        egui::Panel::right("details-pane")
            .resizable(false)
            .exact_size(width)
            .frame(
                Frame::new()
                    .fill(p.layer)
                    .stroke(Stroke::new(1.0, p.border))
                    .inner_margin(Margin::symmetric(16, 16)),
            )
            .show(ui, |ui| {
                let name = file_name_of(&path);
                let parent = path
                    .parent()
                    .map(|p| p.to_string_lossy().into_owned())
                    .unwrap_or_default();
                ui.horizontal(|ui| {
                    th::section_title(ui, t.active_archive);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if th::icon_button(ui, icon::X).clicked() {
                            self.details_open = false;
                        }
                    });
                });
                ui.add_space(10.0);
                th::card_frame(&p).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 10.0;
                        th::icon_tile(
                            ui,
                            icon::FILE_ZIP,
                            38.0,
                            20.0,
                            p.accent,
                            p.accent_soft,
                        );
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 2.0;
                            ui.set_max_width(ui.available_width());
                            ui.add(
                                egui::Label::new(th::bold(name.clone()).size(13.5).color(p.text))
                                    .truncate(),
                            )
                            .on_hover_text(path.to_string_lossy().into_owned());
                            ui.add(
                                egui::Label::new(th::small_muted(ui, parent.clone())).truncate(),
                            );
                        });
                    });
                    ui.add_space(10.0);
                    th::divider(ui);
                    ui.add_space(10.0);
                    ui.spacing_mut().item_spacing.y = 8.0;
                    th::kv_row(
                        ui,
                        t.size,
                        &format_bytes_lang(self.archive_size, self.settings.language),
                    );
                    if !self.format_name.is_empty() {
                        th::kv_row(ui, t.format, &self.format_name);
                    }
                    if let Some(ex) = &self.explorer {
                        th::kv_row(ui, t.entries, &ex.entries().len().to_string());
                        th::kv_row(
                            ui,
                            t.content,
                            &format_bytes_lang(ex.total_size(), self.settings.language),
                        );
                    }
                });
            });
    }

    fn home_view(&mut self, ui: &mut egui::Ui) {
        let t = self.t();
        let mut open_history: Option<PathBuf> = None;
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                Frame::new()
                    .inner_margin(Margin {
                        left: 40,
                        right: 40,
                        top: 8,
                        bottom: 24,
                    })
                    .show(ui, |ui| {
                        ui.set_max_width(700.0);
                        th::page_title(ui, t.nav_home);
                        ui.add_space(6.0);
                        ui.label(th::muted(ui, t.drop_subtitle));
                        ui.add_space(24.0);

                        th::section_title(ui, t.home_quick);
                        ui.add_space(10.0);
                        let card_w = ((ui.available_width() - 12.0) / 2.0).clamp(210.0, 344.0);
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 12.0;
                            if th::action_card(
                                ui,
                                card_w,
                                self.busy == Busy::Idle,
                                icon::FOLDER,
                                t.open_archive,
                                "Ctrl+O · ZIP, RAR, 7Z, TAR, ISO",
                                true,
                            )
                            .clicked()
                            {
                                self.pick_archive();
                            }
                            if th::action_card(
                                ui,
                                card_w,
                                true,
                                icon::PLUS_CIRCLE,
                                t.create_title,
                                "ZIP, RAR5, 7Z, TAR.ZST, LZIP",
                                false,
                            )
                            .clicked()
                            {
                                if self.create_dir.is_empty() {
                                    let dir = self.archive_parent();
                                    self.set_create_dir_text(dir);
                                }
                                self.create_dialog = true;
                            }
                        });

                        ui.add_space(26.0);
                        th::section_title(ui, t.home_recent);
                        ui.add_space(10.0);
                        if self.history.entries.is_empty() {
                            let p = th::pal(ui);
                            th::card_frame(&p).show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 12.0;
                                    th::icon_tile(ui, icon::ARCHIVE, 36.0, 18.0, p.faint, p.input);
                                    ui.label(th::muted(ui, t.no_archive));
                                });
                            });
                        } else {
                            let idle = self.busy == Busy::Idle;
                            let entries = self.history.entries.clone();
                            ui.spacing_mut().item_spacing.y = 6.0;
                            for path in entries.iter().take(12) {
                                let name = path
                                    .file_name()
                                    .map(|n| n.to_string_lossy().into_owned())
                                    .unwrap_or_else(|| path.to_string_lossy().into_owned());
                                let size = std::fs::metadata(path)
                                    .map(|m| format_bytes_lang(m.len(), self.settings.language))
                                    .unwrap_or_else(|_| "—".into());
                                let parent = path
                                    .parent()
                                    .map(|p| p.to_string_lossy().into_owned())
                                    .unwrap_or_default();
                                if th::interactive_card_row(
                                    ui,
                                    idle,
                                    icon::FILE_TEXT,
                                    icon::CARET_RIGHT,
                                    &name,
                                    &parent,
                                    &size,
                                )
                                .on_hover_text(path.to_string_lossy().into_owned())
                                .clicked()
                                    && idle
                                {
                                    open_history = Some(path.clone());
                                }
                            }
                        }
                    });
            });
        if let Some(path) = open_history {
            self.open_archive(path);
        }
    }

    fn history_view(&mut self, ui: &mut egui::Ui) {
        let t = self.t();
        let mut open_history: Option<PathBuf> = None;
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                Frame::new()
                    .inner_margin(Margin {
                        left: 40,
                        right: 40,
                        top: 8,
                        bottom: 24,
                    })
                    .show(ui, |ui| {
                        ui.set_max_width(760.0);
                        ui.horizontal(|ui| {
                            th::page_title(ui, t.nav_history);
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if !self.history.entries.is_empty()
                                        && th::secondary_button(ui, t.clear_history).clicked()
                                    {
                                        self.history.clear();
                                        let _ = save_history(&self.history);
                                    }
                                },
                            );
                        });
                        ui.add_space(16.0);
                        if self.history.entries.is_empty() {
                            let p = th::pal(ui);
                            th::card_frame(&p).show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.label(th::muted(ui, t.no_archive));
                            });
                            return;
                        }
                        let idle = self.busy == Busy::Idle;
                        let entries = self.history.entries.clone();
                        ui.spacing_mut().item_spacing.y = 6.0;
                        for path in entries {
                            let name = path
                                .file_name()
                                .map(|n| n.to_string_lossy().into_owned())
                                .unwrap_or_else(|| path.to_string_lossy().into_owned());
                            let size = std::fs::metadata(&path)
                                .map(|m| format_bytes_lang(m.len(), self.settings.language))
                                .unwrap_or_else(|_| "—".into());
                            let parent = path
                                .parent()
                                .map(|p| p.to_string_lossy().into_owned())
                                .unwrap_or_default();
                            if th::interactive_card_row(
                                ui,
                                idle,
                                icon::CLOCK_COUNTER_CLOCKWISE,
                                icon::CARET_RIGHT,
                                &name,
                                &parent,
                                &size,
                            )
                            .on_hover_text(path.to_string_lossy().into_owned())
                            .clicked()
                                && idle
                            {
                                open_history = Some(path);
                            }
                        }
                    });
            });
        if let Some(path) = open_history {
            self.open_archive(path);
        }
    }

    /// Halaman Pengaturan penuh bergaya Windows 11 Settings (SettingsCard).
    fn settings_view(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let t = self.t();
        let p = th::pal(ui);
        let mut changed = false;
        let mut pick_custom = false;

        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                Frame::new()
                    .inner_margin(Margin {
                        left: 40,
                        right: 40,
                        top: 8,
                        bottom: 24,
                    })
                    .show(ui, |ui| {
                        ui.set_max_width(760.0);
                        th::page_title(ui, t.settings);
                        ui.add_space(16.0);

                        // ---- Tampilan ----
                        th::section_title(ui, t.theme);
                        ui.add_space(8.0);
                        ui.spacing_mut().item_spacing.y = 6.0;
                        th::settings_card(ui, icon::GEAR_SIX, t.theme, None, |ui| {
                            if th::segmented(
                                ui,
                                true,
                                &mut self.settings_draft.theme,
                                &[
                                    (ThemeSetting::Dark, t.theme_dark),
                                    (ThemeSetting::Light, t.theme_light),
                                    (ThemeSetting::System, t.theme_system),
                                ],
                            ) {
                                ctx.set_theme(match self.settings_draft.theme {
                                    ThemeSetting::System => egui::ThemePreference::System,
                                    ThemeSetting::Light => egui::ThemePreference::Light,
                                    ThemeSetting::Dark => egui::ThemePreference::Dark,
                                });
                                ctx.request_repaint();
                                changed = true;
                            }
                        });
                        th::settings_card(ui, icon::INFO, t.language, None, |ui| {
                            if th::segmented(
                                ui,
                                true,
                                &mut self.settings_draft.language,
                                &[
                                    (LanguageSetting::English, "English"),
                                    (LanguageSetting::Indonesian, "Indonesia"),
                                ],
                            ) {
                                changed = true;
                            }
                        });

                        // ---- Ekstraksi ----
                        ui.add_space(22.0);
                        th::section_title(ui, t.default_extract);
                        ui.add_space(8.0);
                        Frame::new()
                            .fill(p.surface)
                            .stroke(Stroke::new(1.0, p.border))
                            .corner_radius(CornerRadius::same(th::R_SURFACE_CARD))
                            .inner_margin(Margin::same(8))
                            .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.spacing_mut().item_spacing.y = 4.0;
                            if th::choice_row(
                                ui,
                                &mut self.settings_draft.default_extract,
                                DefaultExtract::ArchiveFolder,
                                t.extract_archive_folder,
                            ) {
                                changed = true;
                            }
                            if th::choice_row(
                                ui,
                                &mut self.settings_draft.default_extract,
                                DefaultExtract::SameFolder,
                                t.extract_same_folder,
                            ) {
                                changed = true;
                            }
                            if th::choice_row(
                                ui,
                                &mut self.settings_draft.default_extract,
                                DefaultExtract::Custom,
                                t.extract_custom_folder,
                            ) {
                                changed = true;
                            }
                            if self.settings_draft.default_extract == DefaultExtract::Custom {
                                ui.add_space(4.0);
                                th::field_label(ui, t.custom_folder);
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 6.0;
                                    let choose_w = 104.0;
                                    if ui
                                        .add(
                                            th::text_input(
                                                &mut self.settings_draft.custom_extract_dir,
                                            )
                                            .desired_width(
                                                (ui.available_width() - choose_w - 6.0).max(120.0),
                                            ),
                                        )
                                        .changed()
                                    {
                                        changed = true;
                                    }
                                    if th::secondary_button(ui, t.choose).clicked() {
                                        pick_custom = true;
                                    }
                                });
                            }
                        });
                        th::settings_card(
                            ui,
                            icon::DOWNLOAD_SIMPLE,
                            t.smart_extraction,
                            None,
                            |ui| {
                                if th::toggle_switch(
                                    ui,
                                    true,
                                    &mut self.settings_draft.smart_extraction,
                                )
                                .changed()
                                {
                                    changed = true;
                                }
                            },
                        );
                        th::settings_card(
                            ui,
                            icon::FOLDER,
                            t.open_folder_after,
                            None,
                            |ui| {
                                if th::toggle_switch(
                                    ui,
                                    true,
                                    &mut self.settings_draft.open_folder_after_extract,
                                )
                                .changed()
                                {
                                    changed = true;
                                }
                            },
                        );

                        // ---- Integrasi Windows ----
                        let windows = cfg!(windows);
                        let win_note = if windows {
                            None
                        } else {
                            Some(t.integration_windows_only)
                        };
                        th::settings_card(
                            ui,
                            icon::LIST_BULLETS,
                            t.context_menu,
                            win_note,
                            |ui| {
                                if th::toggle_switch(
                                    ui,
                                    windows,
                                    &mut self.settings_draft.context_menu,
                                )
                                .changed()
                                {
                                    changed = true;
                                }
                            },
                        );
                        th::settings_card(
                            ui,
                            icon::FILE_TEXT,
                            t.file_associations,
                            win_note,
                            |ui| {
                                if th::toggle_switch(
                                    ui,
                                    windows,
                                    &mut self.settings_draft.file_associations,
                                )
                                .changed()
                                {
                                    changed = true;
                                }
                            },
                        );

                        if let Some(err) = &self.settings_error {
                            ui.add_space(8.0);
                            th::notice(ui, icon::WARNING_CIRCLE, err, p.danger, p.danger_soft);
                        } else if let Some(warning) = &self.settings_load_warning {
                            ui.add_space(8.0);
                            th::notice(ui, icon::WARNING, warning, p.warn, p.warn_soft);
                        }
                    });
            });

        if pick_custom {
            if let Some(folder) = rfd::FileDialog::new()
                .set_title(t.custom_folder)
                .pick_folder()
            {
                match folder.to_str() {
                    Some(text) => {
                        self.settings_draft.custom_extract_dir = text.to_string();
                        changed = true;
                    }
                    None => {
                        self.settings_error =
                            Some(texts(self.settings_draft.language).non_unicode_path.into());
                    }
                }
            }
        }
        if changed {
            self.commit_settings_draft(ctx);
        }
    }

    fn commit_settings_draft(&mut self, ctx: &egui::Context) {
        if self.settings_draft.default_extract == DefaultExtract::Custom
            && self.settings_draft.custom_extract_dir.trim().is_empty()
        {
            self.settings_error = Some(
                texts(self.settings_draft.language)
                    .custom_folder_required
                    .into(),
            );
            return;
        }
        if let Err(e) = self.settings_draft.validate() {
            self.settings_error = Some(e);
            return;
        }
        let _old_settings = self.settings.clone();
        #[cfg(windows)]
        {
            if let Err(e) = crate::windows_integration::apply_integration(
                self.settings_draft.context_menu,
                self.settings_draft.file_associations,
                self.settings_draft.language,
            ) {
                let _ = crate::windows_integration::apply_integration(
                    _old_settings.context_menu,
                    _old_settings.file_associations,
                    _old_settings.language,
                );
                self.settings_error = Some(e.to_string());
                return;
            }
        }
        match save_settings(&self.settings_draft) {
            Ok(()) => {
                self.settings = self.settings_draft.clone();
                ctx.set_theme(match self.settings.theme {
                    ThemeSetting::System => egui::ThemePreference::System,
                    ThemeSetting::Light => egui::ThemePreference::Light,
                    ThemeSetting::Dark => egui::ThemePreference::Dark,
                });
                self.status = texts(self.settings.language).settings_saved.into();
                self.settings_error = None;
                self.settings_load_warning = None;
                self.settings_dialog = false;
            }
            Err(e) => {
                #[cfg(windows)]
                {
                    let _ = crate::windows_integration::apply_integration(
                        _old_settings.context_menu,
                        _old_settings.file_associations,
                        _old_settings.language,
                    );
                }
                self.settings_error = Some(e.to_string());
            }
        }
    }

    fn status_bar(&mut self, ui: &mut egui::Ui) {
        let p = th::pal(ui);
        egui::Panel::bottom("statusbar")
            .exact_size(30.0)
            .frame(
                Frame::new()
                    .fill(p.bg)
                    .stroke(Stroke::new(1.0, p.border))
                    .inner_margin(Margin::symmetric(14, 0)),
            )
            .show(ui, |ui| {
                ui.horizontal_centered(|ui| {
                    ui.spacing_mut().item_spacing.x = 10.0;
                    if self.busy != Busy::Idle {
                        ui.add(egui::Spinner::new().size(12.0).color(p.accent));
                    }
                    ui.label(th::small_muted(ui, self.status.clone()));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let waiting = self.queue.len();
                        if waiting > 0 {
                            ui.label(th::small_muted(ui, self.t().queued_count(waiting)));
                        }
                        if let Some(ex) = &self.explorer {
                            let sel = ex.selected_paths().len();
                            if sel > 0 {
                                ui.label(
                                    RichText::new(self.t().selected_count(sel))
                                        .size(12.0)
                                        .color(p.accent),
                                );
                            }
                            ui.label(th::small_muted(
                                ui,
                                self.t().entries_count(ex.entries().len()),
                            ));
                        }
                    });
                });
            });
    }

    fn empty_state(&mut self, ui: &mut egui::Ui) {
        self.archive_command_bar(ui);
        let t = self.t();
        let p = th::pal(ui);
        let dragging = ui.ctx().input(|i| !i.raw.hovered_files.is_empty());
        let drag_t = th::anim_state(ui, egui::Id::new("drop-zone-hover"), dragging);
        let outer = ui.available_rect_before_wrap();
        ui.allocate_rect(outer, egui::Sense::hover());
        let rect = outer.shrink(28.0);
        let radius = 12.0;
        ui.painter().rect_filled(
            rect,
            CornerRadius::same(radius as u8),
            th::mix(p.surface, p.accent_soft, drag_t),
        );
        let stroke = Stroke::new(1.5, th::mix(p.border_strong, p.accent, drag_t));
        let path = rounded_rect_path(rect, radius);
        ui.painter()
            .extend(egui::Shape::dashed_line(&path, stroke, 7.0, 6.0));

        let mut child = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(rect)
                .layout(egui::Layout::top_down(egui::Align::Center)),
        );
        let content_h = 220.0;
        child.add_space(((rect.height() - content_h) / 2.0).max(16.0));
        th::icon_tile(
            &mut child,
            icon::ARCHIVE,
            68.0,
            32.0,
            p.accent,
            th::mix(p.accent_soft, p.surface, drag_t),
        );
        child.add_space(14.0);
        child.label(th::bold(t.drop_title).size(20.0).color(p.text));
        child.label(th::muted(&child, t.drop_subtitle));
        child.add_space(14.0);
        if th::primary_button(
            &mut child,
            format!("{}  {}", icon::FOLDER_OPEN, t.open_archive),
        )
        .clicked()
        {
            self.pick_archive();
        }
    }

    fn explorer_view(&mut self, ui: &mut egui::Ui) {
        self.archive_command_bar(ui);
        let p = th::pal(ui);
        let t = self.t();

        // ---- Breadcrumb -------------------------------------------------
        let mut go_depth: Option<usize> = None;
        let mut enter: Option<String> = None;
        Frame::new()
            .inner_margin(Margin {
                left: 40,
                right: 40,
                top: 2,
                bottom: 10,
            })
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    let crumbs: Vec<String> = self
                        .explorer
                        .as_ref()
                        .map(|ex| ex.breadcrumbs().into_iter().map(|(l, _)| l).collect())
                        .unwrap_or_default();
                    if let Some(path) = &self.archive {
                        ui.label(RichText::new(icon::FILE_TEXT).size(15.0).color(p.text));
                        if crumb(ui, &file_name_of(path), crumbs.is_empty()).clicked() {
                            go_depth = Some(0);
                        }
                    }
                    let last = crumbs.len();
                    for (i, label) in crumbs.iter().enumerate() {
                        ui.label(RichText::new(icon::CARET_RIGHT).size(11.0).color(p.faint));
                        if crumb(ui, label, i + 1 == last).clicked() {
                            go_depth = Some(i + 1);
                        }
                    }
                });
            });
        if let Some(depth) = go_depth {
            if let Some(ex) = &mut self.explorer {
                ex.go_to(depth);
            }
        }

        let Some(ex) = &self.explorer else { return };
        let rows = ex.visible_rows();
        if rows.is_empty() {
            ui.vertical_centered(|ui| {
                ui.add_space(64.0);
                th::icon_tile(ui, icon::FOLDER_OPEN, 56.0, 26.0, p.faint, p.input);
                ui.add_space(8.0);
                ui.label(th::bold(t.no_entries).size(15.0).color(p.text));
                ui.label(th::muted(ui, t.no_entries_hint));
            });
            return;
        }

        let sort_key = ex.sort_key();
        let ascending = ex.sort_ascending();
        let mut sort_clicked: Option<SortKey> = None;
        let mut click: Option<(usize, bool, bool, bool)> = None;
        let lang = self.settings.language;

        let header = |ui: &mut egui::Ui,
                      label: &str,
                      key: SortKey,
                      right: bool,
                      sort_clicked: &mut Option<SortKey>| {
            let active = sort_key == key;
            let arrow = if active {
                if ascending {
                    format!(" {}", icon::CARET_UP)
                } else {
                    format!(" {}", icon::CARET_DOWN)
                }
            } else {
                String::new()
            };
            let text = RichText::new(format!("{label}{arrow}"))
                .size(12.0)
                .color(if active { p.text } else { p.muted });
            let mut draw = |ui: &mut egui::Ui| {
                if ui
                    .add(egui::Label::new(text.clone()).sense(egui::Sense::click()))
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .clicked()
                {
                    *sort_clicked = Some(key);
                }
            };
            if right {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.add_space(14.0);
                    draw(ui);
                });
            } else {
                ui.add_space(14.0);
                draw(ui);
            }
            let r = ui.max_rect();
            ui.painter()
                .hline(r.x_range(), r.bottom() - 0.5, Stroke::new(1.0, p.border));
        };

        let table_ctx = ui.ctx().clone();
        Frame::new()
            .outer_margin(Margin {
                left: 40,
                right: 40,
                top: 2,
                bottom: 20,
            })
            .fill(p.surface)
            .stroke(Stroke::new(1.0, p.border))
            .corner_radius(CornerRadius::same(th::R_SURFACE_CARD))
            .inner_margin(Margin::same(0))
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                TableBuilder::new(ui)
                    .id_salt("extpeak-table")
                    .striped(false)
                    .resizable(false)
                    .sense(egui::Sense::click())
                    .cell_layout(egui::Layout::left_to_right(egui::Align::Center))
                    .column(Column::remainder().at_least(240.0).clip(true))
                    .column(Column::exact(104.0))
                    .column(Column::exact(112.0))
                    .column(Column::exact(150.0))
                    .column(Column::exact(96.0))
                    .header(40.0, |mut row| {
                        row.col(|ui| header(ui, t.name, SortKey::Name, false, &mut sort_clicked));
                        row.col(|ui| header(ui, t.size, SortKey::Size, true, &mut sort_clicked));
                        row.col(|ui| {
                            header(
                                ui,
                                t.compressed,
                                SortKey::Compressed,
                                true,
                                &mut sort_clicked,
                            )
                        });
                        row.col(|ui| {
                            header(ui, t.date, SortKey::Modified, false, &mut sort_clicked)
                        });
                        row.col(|ui| header(ui, "CRC", SortKey::Crc, true, &mut sort_clicked));
                    })
                    .body(|body| {
                        body.rows(th::ROW_H, rows.len(), |mut row| {
                            let index = row.index();
                            let Some(data) = rows.get(index) else { return };
                            let selected = ex.is_selected(&data.path);
                            row.set_selected(selected);
                            row.col(|ui| {
                                ui.add_space(16.0);
                                let (glyph, color) = entry_glyph(&data.name, data.is_dir, &p);
                                ui.label(RichText::new(glyph).size(17.0).color(color));
                                ui.add_space(8.0);
                                let name_color = p.text;
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(&data.name).size(13.5).color(name_color),
                                    )
                                    .truncate(),
                                );
                                if data.encrypted {
                                    ui.add_space(4.0);
                                    ui.label(
                                        RichText::new(icon::LOCK_SIMPLE).size(13.0).color(p.warn),
                                    );
                                }
                                if data.unsafe_path {
                                    ui.add_space(4.0);
                                    ui.label(
                                        RichText::new(icon::WARNING).size(13.0).color(p.danger),
                                    )
                                    .on_hover_text(t.unsafe_path);
                                }
                            });
                            row.col(|ui| {
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        ui.add_space(14.0);
                                        ui.label(
                                            RichText::new(
                                                data.size
                                                    .map(|v| format_bytes_lang(v, lang))
                                                    .unwrap_or_else(|| "—".into()),
                                            )
                                            .color(p.text),
                                        );
                                    },
                                );
                            });
                            row.col(|ui| {
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        ui.add_space(14.0);
                                        ui.label(
                                            RichText::new(
                                                data.compressed_size
                                                    .map(|v| format_bytes_lang(v, lang))
                                                    .unwrap_or_else(|| "—".into()),
                                            )
                                            .color(p.muted),
                                        );
                                    },
                                );
                            });
                            row.col(|ui| {
                                ui.add_space(14.0);
                                ui.label(
                                    RichText::new(format_modified_lang(data.modified, lang))
                                        .color(p.muted),
                                );
                            });
                            row.col(|ui| {
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        ui.add_space(14.0);
                                        ui.label(
                                            RichText::new(format_crc(data.crc32))
                                                .family(egui::FontFamily::Monospace)
                                                .size(12.0)
                                                .color(p.muted),
                                        );
                                    },
                                );
                            });
                            let response = row.response();
                            if response.double_clicked() && data.is_dir {
                                enter = Some(data.path.clone());
                            } else if response.clicked() {
                                let modifiers = table_ctx.input(|i| i.modifiers);
                                click = Some((
                                    index,
                                    modifiers.command || modifiers.ctrl,
                                    modifiers.shift,
                                    data.is_dir,
                                ));
                            }
                        });
                    });
            });

        if let Some(key) = sort_clicked {
            if let Some(ex) = &mut self.explorer {
                ex.toggle_sort(key);
            }
        }
        if let Some((index, ctrl, shift, _)) = click {
            if let Some(ex) = &mut self.explorer {
                ex.select_click(index, ctrl, shift);
            }
        }
        if let Some(dir) = enter {
            if let Some(ex) = &mut self.explorer {
                ex.enter_dir(&dir);
            }
        }
    }

    // =============================================================
    // Dialog
    // =============================================================

    /// Blok progres dengan persen, nama file, dan tombol jeda/batal.
    fn progress_block(&mut self, ui: &mut egui::Ui, show_file_bar: bool, show_speed: bool) {
        let t = self.t();
        let p = th::pal(ui);
        let Some(prog) = self.progress.clone() else {
            ui.horizontal(|ui| {
                ui.add(egui::Spinner::new().size(16.0).color(p.accent));
                ui.label(th::muted(ui, t.waiting_turn));
            });
            return;
        };
        let total_frac = if prog.bytes_total > 0 {
            prog.bytes_done as f32 / prog.bytes_total as f32
        } else {
            0.0
        };
        ui.horizontal(|ui| {
            ui.label(th::bold(t.total).size(13.0).color(p.text));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(
                    th::bold(format!("{}%", (total_frac * 100.0).round() as u32))
                        .size(13.0)
                        .color(p.accent),
                );
            });
        });
        th::progress_bar(ui, total_frac);
        ui.add(egui::Label::new(th::small_muted(ui, prog.current.clone())).truncate());
        if show_file_bar {
            let file_frac = self
                .file_offsets
                .get(&prog.current)
                .map(|(offset, size)| {
                    if *size > 0 {
                        (prog.bytes_done.saturating_sub(*offset)) as f32 / *size as f32
                    } else {
                        1.0
                    }
                })
                .unwrap_or(0.0)
                .clamp(0.0, 1.0);
            th::progress_bar(ui, file_frac);
        }
        if show_speed {
            let elapsed = self
                .extract_started
                .map(|s| s.elapsed().as_secs_f64())
                .unwrap_or(0.0);
            let speed = if elapsed > 0.05 {
                prog.bytes_done as f64 / elapsed
            } else {
                0.0
            };
            let eta = if speed > 0.0 {
                (prog.bytes_total.saturating_sub(prog.bytes_done)) as f64 / speed
            } else {
                0.0
            };
            ui.label(th::small_muted(
                ui,
                t.speed_eta(
                    (total_frac * 100.0) as u32,
                    &format_bytes_lang(speed as u64, self.settings.language),
                    eta,
                ),
            ));
        } else {
            ui.label(th::small_muted(
                ui,
                format!("{}/{} file", prog.files_done, prog.files_total),
            ));
        }
    }

    /// Tombol jeda/lanjut dan batal untuk operasi yang sedang berjalan.
    fn run_controls(&mut self, ui: &mut egui::Ui) {
        let t = self.t();
        th::dialog_actions(ui, |ui| {
            if th::danger_button(ui, t.cancel).clicked() {
                self.worker.cancel();
            }
            if self.paused {
                if th::secondary_button(ui, format!("{}  {}", icon::PLAY, t.resume)).clicked() {
                    self.worker.resume();
                    self.paused = false;
                }
            } else if th::secondary_button(ui, format!("{}  {}", icon::PAUSE, t.pause)).clicked() {
                self.worker.pause();
                self.paused = true;
            }
        });
    }

    fn extract_window(&mut self, ctx: &egui::Context) {
        if !self.extract_dialog {
            return;
        }
        let t = self.t();
        let extracting = self.busy == Busy::Extracting;
        let count = self.extract_count();
        let title = t.extract_files(count);
        let subtitle = self.archive.as_ref().map(|a| file_name_of(a));
        let mut start: Option<PathBuf> = None;
        let mut close = false;
        let mut smart_toggled = false;
        th::modal(
            ctx,
            "extract-dialog",
            540.0,
            &title,
            subtitle.as_deref(),
            |ui| {
                th::field_label(ui, t.dest_folder);
                ui.add_enabled(
                    !extracting,
                    th::text_input(&mut self.dest_text).desired_width(ui.available_width()),
                );
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);
                    if th::secondary_button_enabled(
                        ui,
                        !extracting,
                        format!("{}  {}", icon::FOLDER_SIMPLE, t.extract_here),
                    )
                    .clicked()
                    {
                        let dest = self.archive_parent();
                        self.set_dest_text(dest);
                    }
                    let stem = self.archive_stem();
                    if th::secondary_button_enabled(
                        ui,
                        !extracting,
                        format!("{}  {}", icon::FOLDER_PLUS, t.extract_to_folder(&stem)),
                    )
                    .clicked()
                    {
                        let dest = self.archive_parent().join(&stem);
                        self.set_dest_text(dest);
                    }
                    if th::secondary_button_enabled(
                        ui,
                        !extracting,
                        format!("{}  {}", icon::FOLDER_OPEN, t.extract_to),
                    )
                    .clicked()
                    {
                        if let Some(folder) = rfd::FileDialog::new()
                            .set_title(t.choose_dest)
                            .pick_folder()
                        {
                            self.set_dest_text(folder);
                        }
                    }
                });
                if th::toggle(ui, !extracting, &mut self.extract_smart, t.smart_extraction)
                    .changed()
                {
                    smart_toggled = true;
                }
                th::toggle(
                    ui,
                    !extracting,
                    &mut self.extract_open_after,
                    t.open_folder_after,
                );
                if extracting {
                    ui.add_space(8.0);
                    self.progress_block(ui, true, true);
                    self.run_controls(ui);
                } else {
                    th::dialog_actions(ui, |ui| {
                        if th::primary_button(
                            ui,
                            format!("{}  {}", icon::DOWNLOAD_SIMPLE, t.extract),
                        )
                        .clicked()
                        {
                            start = Some(PathBuf::from(self.dest_text.clone()));
                        }
                        if th::secondary_button(ui, t.cancel).clicked() {
                            close = true;
                        }
                    });
                }
            },
        );
        if smart_toggled {
            let dest = if self.extract_smart {
                match &self.explorer {
                    Some(ex) => {
                        smart_dest(&self.archive_parent(), &self.archive_stem(), ex.entries())
                    }
                    None => self.archive_parent().join(self.archive_stem()),
                }
            } else {
                self.archive_parent().join(self.archive_stem())
            };
            self.set_dest_text(dest);
        }
        if close {
            self.extract_dialog = false;
        }
        if let Some(dest) = start {
            self.start_extract(dest, false);
        }
    }

    fn create_window(&mut self, ctx: &egui::Context) {
        let t = self.t();
        if !self.create_dialog {
            return;
        }
        const FORMATS: [(&str, ArchiveFormat, &str); 13] = [
            ("ZIP", ArchiveFormat::Zip, "zip"),
            ("RAR", ArchiveFormat::Rar, "rar"),
            ("7Z", ArchiveFormat::SevenZip, "7z"),
            ("TAR", ArchiveFormat::Tar, "tar"),
            ("TAR.GZ", ArchiveFormat::TarGz, "tar.gz"),
            ("TAR.XZ", ArchiveFormat::TarXz, "tar.xz"),
            ("TAR.BZ2", ArchiveFormat::TarBz2, "tar.bz2"),
            ("TAR.ZST", ArchiveFormat::TarZst, "tar.zst"),
            ("GZ", ArchiveFormat::Gzip, "gz"),
            ("XZ", ArchiveFormat::Xz, "xz"),
            ("BZ2", ArchiveFormat::Bzip2, "bz2"),
            ("ZST", ArchiveFormat::Zstd, "zst"),
            ("LZIP", ArchiveFormat::Lzip, "lz"),
        ];
        const LEVELS: [u32; 4] = [6, 1, 9, 0];
        let creating = self.busy == Busy::Creating;
        let mut close = false;
        let mut submit = false;
        let mut add_files = false;
        let mut add_folder = false;
        let mut pick_dir = false;
        let mut remove_source: Option<usize> = None;
        th::modal(ctx, "create-dialog", 520.0, t.create_title, None, |ui| {
            let p = th::pal(ui);
            // ---- Sumber ----
            th::field_label(ui, t.sources);
            Frame::new()
                .fill(p.input)
                .corner_radius(CornerRadius::same(th::R_CONTROL + 2))
                .inner_margin(Margin::symmetric(10, 6))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.set_min_height(44.0);
                    if self.create_sources.is_empty() {
                        ui.vertical_centered(|ui| {
                            ui.add_space(10.0);
                            ui.label(th::muted(ui, t.no_sources));
                        });
                    }
                    egui::ScrollArea::vertical()
                        .max_height(120.0)
                        .show(ui, |ui| {
                            ui.spacing_mut().item_spacing.y = 2.0;
                            for (i, src) in self.create_sources.iter().enumerate() {
                                ui.horizontal(|ui| {
                                    let is_dir = src.is_dir();
                                    ui.label(
                                        RichText::new(if is_dir {
                                            icon::FOLDER
                                        } else {
                                            icon::FILE
                                        })
                                        .size(15.0)
                                        .color(if is_dir { p.folder } else { p.muted }),
                                    );
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(src.to_string_lossy().into_owned())
                                                .size(12.5)
                                                .color(p.text),
                                        )
                                        .truncate(),
                                    );
                                    if !creating {
                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                if th::icon_button(ui, icon::X)
                                                    .on_hover_text(t.remove)
                                                    .clicked()
                                                {
                                                    remove_source = Some(i);
                                                }
                                            },
                                        );
                                    }
                                });
                            }
                        });
                });
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                if th::secondary_button_enabled(
                    ui,
                    !creating,
                    format!("{}  {}", icon::FILE_PLUS, t.add_files),
                )
                .clicked()
                {
                    add_files = true;
                }
                if th::secondary_button_enabled(
                    ui,
                    !creating,
                    format!("{}  {}", icon::FOLDER_PLUS, t.add_folder),
                )
                .clicked()
                {
                    add_folder = true;
                }
            });

            // ---- Nama & lokasi ----
            ui.add_space(6.0);
            th::field_label(ui, t.archive_name);
            ui.add_enabled(
                !creating,
                th::text_input(&mut self.create_name).desired_width(ui.available_width()),
            );
            th::field_label(ui, t.dest_folder);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                let choose_w = 104.0;
                ui.add_enabled(
                    !creating,
                    th::text_input(&mut self.create_dir)
                        .desired_width((ui.available_width() - choose_w - 6.0).max(120.0)),
                );
                if th::secondary_button_enabled(ui, !creating, t.choose).clicked() {
                    pick_dir = true;
                }
            });

            // ---- Format & level ----
            ui.add_space(6.0);
            th::field_label(ui, t.format);
            let fmt_options: Vec<(usize, &str)> = FORMATS[..7]
                .iter()
                .enumerate()
                .map(|(i, (name, _, _))| (i, *name))
                .collect();
            th::segmented(ui, !creating, &mut self.create_format, &fmt_options);
            let fmt_options2: Vec<(usize, &str)> = FORMATS[7..]
                .iter()
                .enumerate()
                .map(|(i, (name, _, _))| (i + 7, *name))
                .collect();
            th::segmented(ui, !creating, &mut self.create_format, &fmt_options2);
            if matches!(
                FORMATS[self.create_format].1,
                ArchiveFormat::Gzip
                    | ArchiveFormat::Xz
                    | ArchiveFormat::Bzip2
                    | ArchiveFormat::Zstd
                    | ArchiveFormat::Lzip
            ) {
                ui.label(th::small_muted(ui, t.stream_single_file));
            }
            th::field_label(ui, t.volume_size);
            ui.add_enabled(
                !creating,
                th::text_input(&mut self.create_volume_mb).desired_width(180.0),
            );
            th::field_label(ui, t.level);
            let level_options: Vec<(usize, &str)> =
                t.levels.iter().enumerate().map(|(i, n)| (i, *n)).collect();
            th::segmented(ui, !creating, &mut self.create_level, &level_options);

            // ---- Password ----
            let format = FORMATS[self.create_format].1;
            let supports_password = matches!(format, ArchiveFormat::Zip | ArchiveFormat::SevenZip | ArchiveFormat::Rar);
            ui.add_space(6.0);
            th::field_label(ui, t.password_optional);
            ui.add_enabled(
                !creating && supports_password,
                th::text_input(&mut self.create_password)
                    .password(true)
                    .hint_text(t.password_hint)
                    .desired_width(ui.available_width()),
            );
            if matches!(format, ArchiveFormat::SevenZip | ArchiveFormat::Rar) {
                let enabled = !self.create_password.is_empty() && !creating;
                th::toggle(
                    ui,
                    enabled,
                    &mut self.create_encrypt_header,
                    t.encrypt_header,
                );
            }
            if let Some(err) = &self.create_error {
                th::notice(ui, icon::WARNING_CIRCLE, err, p.danger, p.danger_soft);
            }
            if self.create_overwrite_armed {
                th::notice(ui, icon::WARNING, t.overwrite_warning, p.warn, p.warn_soft);
            }

            if creating {
                ui.add_space(6.0);
                self.progress_block(ui, false, false);
                self.run_controls(ui);
            } else {
                let is_stream = matches!(
                    FORMATS[self.create_format].1,
                    ArchiveFormat::Gzip
                        | ArchiveFormat::Xz
                        | ArchiveFormat::Bzip2
                        | ArchiveFormat::Zstd
                        | ArchiveFormat::Lzip
                );
                let can_create = !self.create_sources.is_empty()
                    && !self.create_name.trim().is_empty()
                    && (!is_stream
                        || (self.create_sources.len() == 1 && self.create_sources[0].is_file()));
                th::dialog_actions(ui, |ui| {
                    if th::primary_button_enabled(
                        ui,
                        can_create,
                        format!("{}  {}", icon::PLUS_CIRCLE, t.create),
                    )
                    .clicked()
                    {
                        submit = true;
                    }
                    if th::secondary_button(ui, t.cancel).clicked() {
                        close = true;
                    }
                });
            }
        });
        if let Some(i) = remove_source {
            self.create_sources.remove(i);
        }
        if add_files {
            if let Some(files) = rfd::FileDialog::new().set_title(t.add_files).pick_files() {
                self.create_sources.extend(files);
            }
        }
        if add_folder {
            if let Some(folder) = rfd::FileDialog::new().set_title(t.add_folder).pick_folder() {
                self.create_sources.push(folder);
            }
        }
        if pick_dir {
            if let Some(dir) = rfd::FileDialog::new().set_title(t.dest_dir).pick_folder() {
                self.set_create_dir_text(dir);
            }
        }
        if close {
            self.create_dialog = false;
            self.create_password.zeroize();
        }
        if submit {
            let (_, format, ext) = FORMATS[self.create_format];
            let mut name = self.create_name.trim().to_string();
            if name.contains('/') || name.contains('\\') || name.contains(':') {
                self.create_error = Some(t.name_no_separator.into());
                return;
            }
            if !name.to_lowercase().ends_with(&format!(".{ext}")) {
                name = format!("{name}.{ext}");
            }
            let dest = PathBuf::from(&self.create_dir).join(&name);
            if dest.exists() && !self.create_overwrite_armed {
                self.create_overwrite_armed = true;
                return;
            }
            self.create_overwrite_armed = false;
            self.create_error = None;
            let supports_password = matches!(format, ArchiveFormat::Zip | ArchiveFormat::SevenZip | ArchiveFormat::Rar);
            let password = if self.create_password.is_empty() || !supports_password {
                None
            } else {
                Some(Password::new(&self.create_password))
            };
            let password_present = password.is_some();
            self.create_password.zeroize();
            let volume_size = match parse_volume_mb(&self.create_volume_mb) {
                Ok(v) => v,
                Err(e) => {
                    self.create_error = Some(e);
                    return;
                }
            };
            let options = CreateOptions {
                compression_level: LEVELS[self.create_level],
                password,
                encrypt_header: effective_encrypt_header(
                    self.create_encrypt_header,
                    password_present,
                ),
                volume_size,
            };
            let sources = std::mem::take(&mut self.create_sources);
            self.enqueue(
                "create",
                name.clone(),
                Job::Create {
                    dest,
                    format,
                    sources,
                    options,
                },
            );
        }
    }

    fn test_window(&mut self, ctx: &egui::Context) {
        if !self.test_dialog {
            return;
        }
        let t = self.t();
        let testing = self.busy == Busy::Testing;
        let mut close = false;
        th::modal(ctx, "test-dialog", 480.0, t.test_title, None, |ui| {
            let p = th::pal(ui);
            if testing {
                self.progress_block(ui, false, false);
                self.run_controls(ui);
            } else if let Some(report) = &self.test_report {
                let ok = report.failures.is_empty();
                let msg = t.test_result(report.tested, report.failures.len());
                if ok {
                    th::notice(ui, icon::CHECK_CIRCLE, &msg, p.success, p.success_soft);
                } else {
                    th::notice(ui, icon::WARNING_CIRCLE, &msg, p.danger, p.danger_soft);
                    egui::ScrollArea::vertical()
                        .max_height(220.0)
                        .show(ui, |ui| {
                            for f in &report.failures {
                                ui.add(egui::Label::new(
                                    RichText::new(format!("{} — {}", f.path, f.reason))
                                        .size(12.5)
                                        .color(p.muted),
                                ));
                            }
                        });
                }
                th::dialog_actions(ui, |ui| {
                    if th::primary_button(ui, t.close).clicked() {
                        close = true;
                    }
                });
            } else {
                ui.horizontal(|ui| {
                    ui.add(egui::Spinner::new().size(16.0).color(p.accent));
                    ui.label(th::muted(ui, t.waiting_turn));
                });
            }
        });
        if close {
            self.test_dialog = false;
            self.test_report = None;
        }
    }

    fn queue_window(&mut self, ctx: &egui::Context) {
        if !self.queue_dialog {
            return;
        }
        let t = self.t();
        let mut close = false;
        let mut pause_all = false;
        let mut cancel_all = false;
        th::modal(ctx, "queue-dialog", 500.0, t.queue_title, None, |ui| {
            let p = th::pal(ui);
            egui::ScrollArea::vertical()
                .max_height(300.0)
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 6.0;
                    for rec in &self.records {
                        let (label, fg, bg) = match rec.state {
                            JobState::Waiting => (t.waiting, p.muted, p.input),
                            JobState::Running => (t.running, p.accent, p.accent_soft),
                            JobState::Done => (t.done, p.success, p.success_soft),
                            JobState::Failed => (t.failed_state, p.danger, p.danger_soft),
                            JobState::Cancelled => (t.cancelled_state, p.warn, p.warn_soft),
                        };
                        let glyph = match rec.kind {
                            "extract" => icon::DOWNLOAD_SIMPLE,
                            "create" => icon::PLUS_CIRCLE,
                            _ => icon::SEAL_CHECK,
                        };
                        Frame::new()
                            .stroke(Stroke::new(1.0, p.border))
                            .corner_radius(CornerRadius::same(th::R_CONTROL + 2))
                            .inner_margin(Margin::symmetric(12, 10))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new(glyph).size(16.0).color(p.muted));
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(t.job_label(rec.kind, &rec.name))
                                                .color(p.text),
                                        )
                                        .truncate(),
                                    );
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| th::badge(ui, label, fg, bg),
                                    );
                                });
                            });
                    }
                });
            th::dialog_actions(ui, |ui| {
                if th::primary_button(ui, t.close).clicked() {
                    close = true;
                }
                if th::danger_button(ui, t.cancel_queue).clicked() {
                    cancel_all = true;
                }
                if th::secondary_button(ui, format!("{}  {}", icon::PAUSE, t.pause_all)).clicked() {
                    pause_all = true;
                }
            });
        });
        if pause_all {
            self.worker.pause();
            self.paused = true;
        }
        if cancel_all {
            self.queue.clear();
            for rec in &mut self.records {
                if rec.state == JobState::Waiting {
                    rec.state = JobState::Cancelled;
                }
            }
            self.worker.cancel();
        }
        if close {
            self.queue_dialog = false;
        }
    }

    fn conflict_window(&mut self, ctx: &egui::Context) {
        let t = self.t();
        let Some((info, _)) = &self.conflict else {
            return;
        };
        let entry_path = info.entry_path.clone();
        let dest = info.dest.to_string_lossy().into_owned();
        let lang = self.settings.language;
        let new_line = t.conflict_line(
            t.conflict_in_archive,
            &format_bytes_lang(info.new_size, lang),
            &format_modified_lang(info.new_modified, lang),
        );
        let old_line = t.conflict_line(
            t.conflict_existing,
            &info
                .existing_size
                .map(|v| format_bytes_lang(v, lang))
                .unwrap_or_else(|| "—".into()),
            &format_modified_lang(info.existing_modified, lang),
        );
        let mut decision: Option<ConflictDecision> = None;
        th::modal(
            ctx,
            "conflict-dialog",
            460.0,
            t.conflict_title,
            None,
            |ui| {
                let p = th::pal(ui);
                ui.add(egui::Label::new(
                    RichText::new(t.conflict_exists(&entry_path, &dest)).color(p.muted),
                ));
                ui.add_space(4.0);
                Frame::new()
                    .fill(p.input)
                    .corner_radius(CornerRadius::same(th::R_CONTROL + 2))
                    .inner_margin(Margin::symmetric(14, 12))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.spacing_mut().item_spacing.y = 6.0;
                        ui.label(RichText::new(new_line).size(13.0).color(p.text));
                        ui.label(RichText::new(old_line).size(13.0).color(p.muted));
                    });
                ui.add_space(4.0);
                th::toggle(ui, true, &mut self.conflict_apply_all, t.apply_all);
                th::dialog_actions(ui, |ui| {
                    if th::primary_button(ui, t.overwrite).clicked() {
                        decision = Some(ConflictDecision::Overwrite);
                    }
                    if th::secondary_button(ui, t.rename).clicked() {
                        decision = Some(ConflictDecision::Rename);
                    }
                    if th::secondary_button(ui, t.skip).clicked() {
                        decision = Some(ConflictDecision::Skip);
                    }
                });
            },
        );
        if let Some(d) = decision {
            self.answer_conflict(d);
        }
    }

    fn password_window(&mut self, ctx: &egui::Context) {
        if !self.password_dialog {
            return;
        }
        let t = self.t();
        let mut submit = false;
        let mut close = false;
        let note = t.password_note(
            &self
                .archive
                .as_ref()
                .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
                .unwrap_or_default(),
        );
        th::modal(
            ctx,
            "password-dialog",
            400.0,
            t.password_title,
            Some(&note),
            |ui| {
                let p = th::pal(ui);
                if let Some(err) = &self.password_error {
                    th::notice(ui, icon::WARNING_CIRCLE, err, p.danger, p.danger_soft);
                }
                th::field_label(ui, t.password_label);
                let response = ui.add(
                    th::text_input(&mut self.password_text)
                        .password(true)
                        .desired_width(ui.available_width()),
                );
                response.request_focus();
                if response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    submit = true;
                }
                th::dialog_actions(ui, |ui| {
                    if th::primary_button(ui, format!("{}  {}", icon::LOCK_KEY_OPEN, t.open))
                        .clicked()
                    {
                        submit = true;
                    }
                    if th::secondary_button(ui, t.cancel).clicked() {
                        close = true;
                    }
                });
            },
        );
        if close {
            self.password_dialog = false;
            self.password_text.zeroize();
            self.password_for_test = false;
            if self.job_blocked {
                self.pending = None;
                self.extract_dialog = false;
                self.finish_current(JobState::Cancelled);
                self.dispatch_next();
            }
        }
        if submit {
            self.password = Some(Password::new(&self.password_text));
            self.password_text.zeroize();
            self.password_dialog = false;
            if self.password_for_test {
                self.password_for_test = false;
                if self.job_blocked {
                    if let Some(archive) = self.current_job_archive.clone() {
                        self.job_blocked = false;
                        self.progress = None;
                        self.worker.resume();
                        self.paused = false;
                        self.busy = Busy::Testing;
                        self.worker.test(archive, self.password.clone());
                    }
                } else {
                    self.start_test();
                }
            } else if self.pending.is_some() {
                // Pertahankan izin bomb yang sudah dikonfirmasi untuk
                // arsip ini; retry_pending membuang pending basi.
                let allow = self
                    .pending
                    .as_ref()
                    .map(|p| p.allow_suspicious)
                    .unwrap_or(false);
                self.retry_pending(allow);
            } else if self.explorer.is_some() {
                self.open_extract_dialog();
            } else if let Some(archive) = self.archive.clone() {
                self.busy = Busy::Listing;
                self.worker.list(archive, self.password.clone());
            }
        }
    }

    fn bomb_window(&mut self, ctx: &egui::Context) {
        let Some(msg) = self.bomb_message.clone() else {
            return;
        };
        let t = self.t();
        let mut proceed = false;
        let mut close = false;
        th::modal(ctx, "bomb-dialog", 460.0, t.bomb_title, None, |ui| {
            let p = th::pal(ui);
            th::notice(ui, icon::WARNING, &t.bomb_note(&msg), p.warn, p.warn_soft);
            th::dialog_actions(ui, |ui| {
                if th::primary_button(ui, t.cancel).clicked() {
                    close = true;
                }
                if th::danger_button(ui, t.extract_anyway).clicked() {
                    proceed = true;
                }
            });
        });
        if close {
            self.bomb_message = None;
            self.pending = None;
            self.extract_dialog = false;
            self.status = self.t().cancelled.into();
            self.finish_current(JobState::Cancelled);
            self.dispatch_next();
        }
        if proceed {
            self.bomb_message = None;
            self.retry_pending(true);
        }
    }

    fn report_window(&mut self, ctx: &egui::Context) {
        let Some(report) = &self.report else { return };
        let t = self.t();
        let summary = t.report_summary(
            report.extracted,
            report.skipped.len(),
            report.renamed.len(),
            report.warnings.len(),
        );
        let lines: Vec<String> = report
            .skipped
            .iter()
            .map(|s| t.skipped_line(&s.path, &s.reason))
            .chain(
                report
                    .renamed
                    .iter()
                    .map(|(from, to)| t.renamed_line(from, to)),
            )
            .chain(
                report
                    .warnings
                    .iter()
                    .map(|s| t.warning_line(&s.path, &s.reason)),
            )
            .collect();
        let clean = lines.is_empty();
        let mut close = false;
        th::modal(ctx, "report-dialog", 480.0, t.report_title, None, |ui| {
            let p = th::pal(ui);
            if clean {
                th::notice(ui, icon::CHECK_CIRCLE, &summary, p.success, p.success_soft);
            } else {
                th::notice(ui, icon::INFO, &summary, p.warn, p.warn_soft);
                egui::ScrollArea::vertical()
                    .max_height(220.0)
                    .show(ui, |ui| {
                        for line in &lines {
                            ui.add(egui::Label::new(
                                RichText::new(line).size(12.5).color(p.muted),
                            ));
                        }
                    });
            }
            th::dialog_actions(ui, |ui| {
                if th::primary_button(ui, t.close).clicked() {
                    close = true;
                }
            });
        });
        if close {
            self.report = None;
        }
    }

    fn settings_window(&mut self, ctx: &egui::Context) {
        let t = self.t();
        if !self.settings_dialog {
            return;
        }
        let mut save = false;
        let mut close = false;
        let mut pick_custom = false;
        th::modal(ctx, "settings-dialog", 500.0, t.settings, None, |ui| {
            let p = th::pal(ui);
            // ---- Tampilan ----
            th::field_label(ui, t.theme);
            th::segmented(
                ui,
                true,
                &mut self.settings_draft.theme,
                &[
                    (ThemeSetting::System, t.theme_system),
                    (ThemeSetting::Light, t.theme_light),
                    (ThemeSetting::Dark, t.theme_dark),
                ],
            );
            ui.add_space(4.0);
            th::field_label(ui, t.language);
            th::segmented(
                ui,
                true,
                &mut self.settings_draft.language,
                &[
                    (LanguageSetting::Indonesian, "Indonesia"),
                    (LanguageSetting::English, "English"),
                ],
            );

            // ---- Ekstraksi ----
            ui.add_space(8.0);
            th::divider(ui);
            ui.add_space(6.0);
            th::field_label(ui, t.default_extract);
            ui.spacing_mut().item_spacing.y = 6.0;
            th::choice_row(
                ui,
                &mut self.settings_draft.default_extract,
                DefaultExtract::ArchiveFolder,
                t.extract_archive_folder,
            );
            th::choice_row(
                ui,
                &mut self.settings_draft.default_extract,
                DefaultExtract::SameFolder,
                t.extract_same_folder,
            );
            th::choice_row(
                ui,
                &mut self.settings_draft.default_extract,
                DefaultExtract::Custom,
                t.extract_custom_folder,
            );
            if self.settings_draft.default_extract == DefaultExtract::Custom {
                th::field_label(ui, t.custom_folder);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    let choose_w = 104.0;
                    ui.add(
                        th::text_input(&mut self.settings_draft.custom_extract_dir)
                            .desired_width((ui.available_width() - choose_w - 6.0).max(120.0)),
                    );
                    if th::secondary_button(ui, t.choose).clicked() {
                        pick_custom = true;
                    }
                });
            }

            ui.add_space(4.0);
            th::toggle(
                ui,
                true,
                &mut self.settings_draft.smart_extraction,
                t.smart_extraction,
            );
            th::toggle(
                ui,
                true,
                &mut self.settings_draft.open_folder_after_extract,
                t.open_folder_after,
            );

            // ---- Integrasi ----
            ui.add_space(8.0);
            th::divider(ui);
            ui.add_space(6.0);
            let windows = cfg!(windows);
            th::toggle(
                ui,
                windows,
                &mut self.settings_draft.context_menu,
                t.context_menu,
            );
            th::toggle(
                ui,
                windows,
                &mut self.settings_draft.file_associations,
                t.file_associations,
            );
            if !windows {
                ui.label(th::small_muted(ui, t.integration_windows_only));
            }
            if let Some(err) = &self.settings_error {
                th::notice(ui, icon::WARNING_CIRCLE, err, p.danger, p.danger_soft);
            } else if let Some(warning) = &self.settings_load_warning {
                th::notice(ui, icon::WARNING, warning, p.warn, p.warn_soft);
            }
            th::dialog_actions(ui, |ui| {
                if th::primary_button(ui, t.save).clicked() {
                    save = true;
                }
                if th::secondary_button(ui, t.cancel).clicked() {
                    close = true;
                }
            });
        });
        if pick_custom {
            if let Some(folder) = rfd::FileDialog::new()
                .set_title(t.custom_folder)
                .pick_folder()
            {
                match folder.to_str() {
                    Some(text) => {
                        self.settings_draft.custom_extract_dir = text.to_string();
                    }
                    None => {
                        self.settings_error =
                            Some(texts(self.settings_draft.language).non_unicode_path.into());
                    }
                }
            }
        }
        if close {
            self.settings_dialog = false;
        }
        if save {
            if self.settings_draft.default_extract == DefaultExtract::Custom
                && self.settings_draft.custom_extract_dir.trim().is_empty()
            {
                self.settings_error = Some(
                    texts(self.settings_draft.language)
                        .custom_folder_required
                        .into(),
                );
                return;
            }
            if let Err(e) = self.settings_draft.validate() {
                self.settings_error = Some(e);
                return;
            }
            let _old_settings = self.settings.clone();
            #[cfg(windows)]
            {
                if let Err(e) = crate::windows_integration::apply_integration(
                    self.settings_draft.context_menu,
                    self.settings_draft.file_associations,
                    self.settings_draft.language,
                ) {
                    let _ = crate::windows_integration::apply_integration(
                        _old_settings.context_menu,
                        _old_settings.file_associations,
                        _old_settings.language,
                    );
                    self.settings_error = Some(e.to_string());
                    return;
                }
            }
            match save_settings(&self.settings_draft) {
                Ok(()) => {
                    self.settings = self.settings_draft.clone();
                    ctx.set_theme(match self.settings.theme {
                        ThemeSetting::System => egui::ThemePreference::System,
                        ThemeSetting::Light => egui::ThemePreference::Light,
                        ThemeSetting::Dark => egui::ThemePreference::Dark,
                    });
                    self.status = texts(self.settings.language).settings_saved.into();
                    self.settings_error = None;
                    self.settings_load_warning = None;
                    self.settings_dialog = false;
                }
                Err(e) => {
                    #[cfg(windows)]
                    {
                        let _ = crate::windows_integration::apply_integration(
                            _old_settings.context_menu,
                            _old_settings.file_associations,
                            _old_settings.language,
                        );
                    }
                    self.settings_error = Some(e.to_string());
                }
            }
        }
    }

    fn error_window(&mut self, ctx: &egui::Context) {
        let Some(msg) = self.error_message.clone() else {
            return;
        };
        let t = self.t();
        let mut close = false;
        th::modal(ctx, "error-dialog", 440.0, t.error_title, None, |ui| {
            let p = th::pal(ui);
            th::notice(ui, icon::WARNING_CIRCLE, &msg, p.danger, p.danger_soft);
            th::dialog_actions(ui, |ui| {
                if th::primary_button(ui, t.close).clicked() {
                    close = true;
                }
            });
        });
        if close {
            self.error_message = None;
        }
    }
}

// ---------------------------------------------------------------
// Pembantu tampilan
// ---------------------------------------------------------------

fn file_name_of(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// Ikon dan warna per jenis berkas di tabel.
fn entry_glyph(name: &str, is_dir: bool, p: &th::Palette) -> (&'static str, Color32) {
    if is_dir {
        return (icon::FOLDER, p.folder);
    }
    let ext = name
        .rsplit_once('.')
        .map(|(_, e)| e.to_ascii_lowercase())
        .unwrap_or_default();
    let glyph = match ext.as_str() {
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" | "svg" | "ico" => icon::FILE_IMAGE,
        "zip" | "7z" | "rar" | "tar" | "gz" | "xz" | "bz2" | "zst" | "tgz" => icon::FILE_ZIP,
        "pdf" => icon::FILE_PDF,
        "txt" | "md" | "log" | "rtf" => icon::FILE_TEXT,
        "rs" | "py" | "js" | "ts" | "html" | "css" | "json" | "toml" | "yml" | "yaml" | "php"
        | "c" | "cpp" | "h" | "java" | "go" | "sh" | "bat" | "xml" => icon::FILE_CODE,
        "mp3" | "wav" | "flac" | "ogg" | "m4a" => icon::FILE_AUDIO,
        "mp4" | "mkv" | "avi" | "mov" | "webm" => icon::FILE_VIDEO,
        "doc" | "docx" | "odt" => icon::FILE_DOC,
        "xls" | "xlsx" | "csv" | "ods" => icon::FILE_XLS,
        "ppt" | "pptx" | "odp" => icon::FILE_PPT,
        _ => icon::FILE,
    };
    (glyph, p.muted)
}

/// Satu breadcrumb yang bisa diklik; yang terakhir ditebalkan.
fn crumb(ui: &mut egui::Ui, label: &str, last: bool) -> egui::Response {
    let p = th::pal(ui);
    let text = if last {
        th::bold(label).size(14.0).color(p.text)
    } else {
        RichText::new(label).size(14.0).color(p.muted)
    };
    let resp = ui
        .add(egui::Label::new(text).sense(egui::Sense::click()))
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    if resp.hovered() && !last {
        ui.painter().text(
            resp.rect.left_center(),
            egui::Align2::LEFT_CENTER,
            label,
            FontId::proportional(14.0),
            p.text,
        );
    }
    resp
}

/// Item NavigationView khas Windows 11 (Kalkulator, Jam, Pengaturan):
/// latar netral halus (SubtleFillColorSecondary) saat dipilih/hover + transisi halus.
/// Pil aksen 3px digambar terpusat di sidebar agar meluncur mulus antar item.
fn nav_item(
    ui: &mut egui::Ui,
    icon_text: &str,
    label: &str,
    selected: bool,
    label_alpha: f32,
    dot: bool,
) -> egui::Response {
    let p = th::pal(ui);
    let width = ui.available_width().max(40.0);
    let (rect, response) = ui.allocate_exact_size(vec2(width, 40.0), Sense::click());
    let hov_t = th::anim_state(ui, response.id.with("nh"), response.hovered());
    let press_t = th::anim_state(
        ui,
        response.id.with("np"),
        response.is_pointer_button_down_on(),
    );
    let sel_t = th::anim_state(ui, response.id.with("ns"), selected);

    let painter = ui.painter();
    let base_fill = th::mix(Color32::TRANSPARENT, p.subtle_hover, sel_t.max(hov_t));
    let fill = th::mix(base_fill, p.subtle_pressed, press_t);
    if fill != Color32::TRANSPARENT {
        painter.rect_filled(rect, CornerRadius::same(th::R_CONTROL), fill);
    }
    let _ = dot;
    let icon_col = p.text;
    painter.text(
        egui::pos2(rect.min.x + 22.0, rect.center().y),
        Align2::CENTER_CENTER,
        icon_text,
        FontId::proportional(16.0),
        icon_col,
    );
    if label_alpha > 0.02 {
        let text_col = th::with_alpha(p.text, label_alpha);
        let font = FontId::proportional(13.5);
        painter.text(
            egui::pos2(rect.min.x + 44.0, rect.center().y),
            Align2::LEFT_CENTER,
            label,
            font,
            text_col,
        );
    }
    let resp = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    if label_alpha < 0.3 {
        resp.on_hover_text(label)
    } else {
        resp
    }
}

#[allow(dead_code)]
fn history_row(
    ui: &mut egui::Ui,
    enabled: bool,
    name: &str,
    parent: &str,
    size: &str,
) -> egui::Response {
    let p = th::pal(ui);
    let (rect, resp) = ui.allocate_exact_size(
        egui::vec2(ui.available_width(), 46.0),
        if enabled {
            egui::Sense::click()
        } else {
            egui::Sense::hover()
        },
    );
    if enabled && resp.hovered() {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(th::R_CONTROL), p.hover);
    }
    ui.painter().text(
        egui::pos2(rect.left() + 20.0, rect.center().y),
        egui::Align2::CENTER_CENTER,
        icon::CLOCK_COUNTER_CLOCKWISE,
        FontId::proportional(15.0),
        p.faint,
    );
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(egui::Rect::from_min_max(
                egui::pos2(rect.left() + 38.0, rect.top() + 7.0),
                egui::pos2(rect.right() - 8.0, rect.bottom()),
            ))
            .layout(egui::Layout::top_down(egui::Align::Min)),
    );
    child.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 1.0;
        ui.add(
            egui::Label::new(RichText::new(name).size(13.0).color(if enabled {
                p.text
            } else {
                p.faint
            }))
            .truncate(),
        );
        ui.add(
            egui::Label::new(
                RichText::new(format!("{size} · {parent}"))
                    .size(11.5)
                    .color(p.muted),
            )
            .truncate(),
        );
    });
    if enabled {
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        resp
    }
}

/// Titik-titik keliling persegi bersudut bulat (untuk garis putus-putus).
fn rounded_rect_path(rect: egui::Rect, r: f32) -> Vec<egui::Pos2> {
    let corners = [
        (rect.right() - r, rect.top() + r, -90.0_f32),
        (rect.right() - r, rect.bottom() - r, 0.0),
        (rect.left() + r, rect.bottom() - r, 90.0),
        (rect.left() + r, rect.top() + r, 180.0),
    ];
    let mut pts = Vec::new();
    for (cx, cy, start) in corners {
        for i in 0..=8 {
            let a = (start + i as f32 * 90.0 / 8.0).to_radians();
            pts.push(egui::pos2(cx + r * a.cos(), cy + r * a.sin()));
        }
    }
    if let Some(first) = pts.first().copied() {
        pts.push(first);
    }
    pts
}

impl eframe::App for ExtPeakApp {
    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        // Batalkan worker dan tunggu thread selesai agar file parsial
        // dibersihkan core, bukan ditinggal proses yang keluar (I5).
        self.worker.shutdown();
    }

    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.handle_events();
        self.handle_drop(ctx);
        self.handle_shortcuts(ctx);
        if self.busy != Busy::Idle || self.conflict.is_some() {
            ctx.request_repaint();
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.status_bar(ui);
        self.sidebar(ui);
        self.details_pane(ui);

        // Transisi masuk halaman halus (EntranceNavigationTransitionInfo 180ms).
        let elapsed = self.nav_changed_at.elapsed().as_secs_f32();
        let page_t = th::ease_out_cubic((elapsed / 0.18).clamp(0.0, 1.0));
        if elapsed < 0.19 {
            ctx.request_repaint();
        }
        let slide_y = (1.0 - page_t) * 10.0;

        let p = th::pal(ui);
        egui::CentralPanel::default()
            .frame(Frame::new().fill(p.bg))
            .show(ui, |ui| {
                // Kanvas konten terangkat bersudut bulat kiri-atas khas Windows 11.
                Frame::new()
                    .fill(p.layer)
                    .stroke(Stroke::new(1.0, p.border))
                    .corner_radius(CornerRadius {
                        nw: th::R_CARD,
                        ne: 0,
                        sw: 0,
                        se: 0,
                    })
                    .show(ui, |ui| {
                        ui.set_min_size(ui.available_size());
                        self.canvas_top_bar(ui);
                        if slide_y > 0.1 {
                            ui.add_space(slide_y);
                        }
                        if self.busy == Busy::Listing {
                            ui.vertical_centered(|ui| {
                                ui.add_space(64.0);
                                ui.add(egui::Spinner::new().size(22.0).color(p.accent));
                                ui.add_space(8.0);
                                ui.label(th::muted(ui, self.t().reading_archive));
                            });
                        } else if self.nav == NavView::Home {
                            self.home_view(ui);
                        } else if self.nav == NavView::History {
                            self.history_view(ui);
                        } else if self.nav == NavView::Settings {
                            self.settings_view(ui, &ctx);
                        } else if self.explorer.is_some() {
                            self.explorer_view(ui);
                        } else {
                            self.empty_state(ui);
                        }
                    });
            });
        self.extract_window(&ctx);
        self.poll_hash();
        self.hash_window(&ctx);
        self.create_window(&ctx);
        self.test_window(&ctx);
        self.queue_window(&ctx);
        self.conflict_window(&ctx);
        self.password_window(&ctx);
        self.bomb_window(&ctx);
        self.report_window(&ctx);
        self.settings_window(&ctx);
        self.error_window(&ctx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pending(archive: &str) -> PendingExtract {
        PendingExtract {
            archive: PathBuf::from(archive),
            dest: PathBuf::from("/tmp/tujuan"),
            selection: None,
            allow_suspicious: true,
            password: None,
            open_after: false,
        }
    }

    #[test]
    fn encrypt_header_uses_password_presence_before_zeroize() {
        assert!(effective_encrypt_header(true, true));
        assert!(!effective_encrypt_header(true, false));
        assert!(!effective_encrypt_header(false, true));
    }

    #[test]
    fn initial_extract_destination_is_safe_for_relative_archives() {
        assert_eq!(
            initial_extract_destination(Path::new("proyek.zip"), InitialExtractMode::Here),
            PathBuf::from(".")
        );
        assert_eq!(
            initial_extract_destination(Path::new("...zip"), InitialExtractMode::Folder),
            PathBuf::from("./arsip")
        );
    }

    #[test]
    fn pending_retry_only_for_same_archive() {
        // Review C1: pending arsip A tidak boleh dipakai arsip B,
        // termasuk izin allow_suspicious-nya.
        let mut slot = Some(pending("a.zip"));
        let b = PathBuf::from("b.zip");
        assert!(PendingExtract::take_for(&mut slot, Some(&b)).is_none());
        assert!(slot.is_none(), "pending basi harus dibuang");

        let mut slot = Some(pending("a.zip"));
        let a = PathBuf::from("a.zip");
        let taken = PendingExtract::take_for(&mut slot, Some(&a)).expect("pending A");
        assert!(taken.allow_suspicious);
        assert_eq!(taken.dest, PathBuf::from("/tmp/tujuan"));
    }
}
