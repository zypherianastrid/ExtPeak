//! Worker thread: semua operasi arsip berjalan di sini, bukan di
//! UI thread. Progress, jeda, batal, dan konflik melewati channel.

use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Condvar, Mutex};

use extpeak_core::{
    backend_for, detect_format, ArchiveEntry, ArchiveError, ArchiveFormat, ConflictDecision,
    ConflictInfo, CreateOptions, ExtractOptions, ExtractReport, Password, Progress, TestReport,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WorkerError {
    PasswordRequired,
    WrongPassword,
    ZipBomb(String),
    Cancelled,
    Other(String),
}

impl From<&ArchiveError> for WorkerError {
    fn from(e: &ArchiveError) -> Self {
        match e {
            ArchiveError::PasswordRequired => WorkerError::PasswordRequired,
            ArchiveError::WrongPassword => WorkerError::WrongPassword,
            ArchiveError::ZipBomb(m) => WorkerError::ZipBomb(m.clone()),
            ArchiveError::Cancelled => WorkerError::Cancelled,
            other => WorkerError::Other(other.to_string()),
        }
    }
}

impl std::fmt::Display for WorkerError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            WorkerError::PasswordRequired => write!(f, "arsip membutuhkan password"),
            WorkerError::WrongPassword => write!(f, "password salah"),
            WorkerError::ZipBomb(m) => write!(f, "arsip mencurigakan: {m}"),
            WorkerError::Cancelled => write!(f, "operasi dibatalkan"),
            WorkerError::Other(m) => write!(f, "{m}"),
        }
    }
}

pub enum WorkerEvent {
    Listed {
        archive: PathBuf,
        format: ArchiveFormat,
        entries: Vec<ArchiveEntry>,
    },
    Progress(Progress),
    Conflict {
        info: ConflictInfo,
        reply: Sender<ConflictDecision>,
    },
    Extracted {
        archive: PathBuf,
        report: ExtractReport,
    },
    Created {
        archive: PathBuf,
    },
    Tested {
        archive: PathBuf,
        report: TestReport,
    },
    Failed {
        archive: PathBuf,
        error: WorkerError,
    },
}

impl std::fmt::Debug for WorkerEvent {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            WorkerEvent::Listed {
                archive, entries, ..
            } => {
                write!(f, "Listed({archive:?}, {} entri)", entries.len())
            }
            WorkerEvent::Progress(p) => write!(f, "Progress({p:?})"),
            WorkerEvent::Conflict { info, .. } => write!(f, "Conflict({info:?})"),
            WorkerEvent::Extracted { archive, report } => {
                write!(f, "Extracted({archive:?}, {})", report.extracted)
            }
            WorkerEvent::Created { archive } => write!(f, "Created({archive:?})"),
            WorkerEvent::Tested { archive, report } => {
                write!(f, "Tested({archive:?}, {})", report.tested)
            }
            WorkerEvent::Failed { archive, error } => {
                write!(f, "Failed({archive:?}, {error})")
            }
        }
    }
}

enum WorkerCommand {
    List {
        archive: PathBuf,
        password: Option<Password>,
    },
    Extract {
        archive: PathBuf,
        options: ExtractOptions,
    },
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

#[derive(Default)]
struct ControlState {
    paused: bool,
    cancelled: bool,
}

type SharedControl = Arc<(Mutex<ControlState>, Condvar)>;

pub struct Worker {
    commands: Option<Sender<WorkerCommand>>,
    events: Receiver<WorkerEvent>,
    control: SharedControl,
    handle: Option<std::thread::JoinHandle<()>>,
}

impl Worker {
    pub fn spawn() -> Self {
        let (cmd_tx, cmd_rx) = mpsc::channel::<WorkerCommand>();
        let (ev_tx, ev_rx) = mpsc::channel::<WorkerEvent>();
        let control: SharedControl =
            Arc::new((Mutex::new(ControlState::default()), Condvar::new()));
        let worker_control = Arc::clone(&control);
        let handle = std::thread::spawn(move || run_loop(cmd_rx, ev_tx, worker_control));
        Worker {
            commands: Some(cmd_tx),
            events: ev_rx,
            control,
            handle: Some(handle),
        }
    }

    /// Batalkan pekerjaan berjalan, tutup kanal perintah, dan tunggu
    /// thread selesai. File parsial dibersihkan core sebelum thread
    /// berhenti, jadi menutup jendela tidak meninggalkan sisa.
    pub fn shutdown(&mut self) {
        self.cancel();
        self.commands = None;
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }

    #[cfg(test)]
    pub fn is_running(&self) -> bool {
        self.handle
            .as_ref()
            .map(|h| !h.is_finished())
            .unwrap_or(false)
    }

    pub fn list(&self, archive: PathBuf, password: Option<Password>) {
        if let Some(tx) = &self.commands {
            let _ = tx.send(WorkerCommand::List { archive, password });
        }
    }

    pub fn extract(&self, archive: PathBuf, options: ExtractOptions) {
        self.reset_control();
        if let Some(tx) = &self.commands {
            let _ = tx.send(WorkerCommand::Extract { archive, options });
        }
    }

    pub fn create(
        &self,
        dest: PathBuf,
        format: ArchiveFormat,
        sources: Vec<PathBuf>,
        options: CreateOptions,
    ) {
        self.reset_control();
        if let Some(tx) = &self.commands {
            let _ = tx.send(WorkerCommand::Create {
                dest,
                format,
                sources,
                options,
            });
        }
    }

    pub fn test(&self, archive: PathBuf, password: Option<Password>) {
        self.reset_control();
        if let Some(tx) = &self.commands {
            let _ = tx.send(WorkerCommand::Test { archive, password });
        }
    }

    pub fn pause(&self) {
        self.set_control(true, None);
    }

    pub fn resume(&self) {
        self.set_control(false, None);
    }

    pub fn cancel(&self) {
        self.set_control(false, Some(true));
    }

    fn reset_control(&self) {
        // Jeda yang diminta sebelum extract (mis. antrean UI) dipertahankan;
        // hanya flag batal lama yang dibersihkan.
        let (lock, cvar) = &*self.control;
        if let Ok(mut state) = lock.lock() {
            state.cancelled = false;
        }
        cvar.notify_all();
    }

    fn set_control(&self, paused: bool, cancelled: Option<bool>) {
        let (lock, cvar) = &*self.control;
        if let Ok(mut state) = lock.lock() {
            state.paused = paused;
            if let Some(c) = cancelled {
                state.cancelled = c;
            }
        }
        cvar.notify_all();
    }

    pub fn try_recv(&self) -> Option<WorkerEvent> {
        self.events.try_recv().ok()
    }
}

fn is_cancelled(control: &SharedControl) -> bool {
    let (lock, _) = &**control;
    lock.lock().map(|s| s.cancelled).unwrap_or(true)
}

fn wait_if_paused(control: &SharedControl) -> bool {
    let (lock, cvar) = &**control;
    let mut state = match lock.lock() {
        Ok(s) => s,
        Err(_) => return false,
    };
    while state.paused && !state.cancelled {
        state = match cvar.wait(state) {
            Ok(s) => s,
            Err(_) => return false,
        };
    }
    !state.cancelled
}

fn run_loop(
    commands: Receiver<WorkerCommand>,
    events: Sender<WorkerEvent>,
    control: SharedControl,
) {
    while let Ok(cmd) = commands.recv() {
        match cmd {
            WorkerCommand::List { archive, password } => {
                let outcome = detect_format(&archive).and_then(|format| {
                    backend_for(format).and_then(|b| {
                        b.list(&archive, password.as_ref())
                            .map(|entries| (format, entries))
                    })
                });
                match outcome {
                    Ok((format, entries)) => {
                        let _ = events.send(WorkerEvent::Listed {
                            archive,
                            format,
                            entries,
                        });
                    }
                    Err(e) => {
                        let _ = events.send(WorkerEvent::Failed {
                            archive,
                            error: WorkerError::from(&e),
                        });
                    }
                }
            }
            WorkerCommand::Create {
                dest,
                format,
                sources,
                options,
            } => {
                let ev = events.clone();
                let ctl = Arc::clone(&control);
                let mut progress = |p: &Progress| {
                    if !wait_if_paused(&ctl) {
                        return false;
                    }
                    ev.send(WorkerEvent::Progress(p.clone())).is_ok()
                };
                let outcome = backend_for(format)
                    .and_then(|b| b.create(&dest, &sources, &options, &mut progress));
                match outcome {
                    Ok(()) => {
                        let _ = events.send(WorkerEvent::Created { archive: dest });
                    }
                    Err(e) => {
                        let _ = events.send(WorkerEvent::Failed {
                            archive: dest,
                            error: WorkerError::from(&e),
                        });
                    }
                }
            }
            WorkerCommand::Test { archive, password } => {
                let ev = events.clone();
                let ctl = Arc::clone(&control);
                let mut progress = |p: &Progress| {
                    if !wait_if_paused(&ctl) {
                        return false;
                    }
                    ev.send(WorkerEvent::Progress(p.clone())).is_ok()
                };
                let outcome = detect_format(&archive).and_then(|format| {
                    backend_for(format)
                        .and_then(|b| b.test(&archive, password.as_ref(), &mut progress))
                });
                match outcome {
                    Ok(report) => {
                        if is_cancelled(&control) {
                            let _ = events.send(WorkerEvent::Failed {
                                archive,
                                error: WorkerError::Cancelled,
                            });
                        } else {
                            let _ = events.send(WorkerEvent::Tested { archive, report });
                        }
                    }
                    Err(e) => {
                        let _ = events.send(WorkerEvent::Failed {
                            archive,
                            error: WorkerError::from(&e),
                        });
                    }
                }
            }
            WorkerCommand::Extract { archive, options } => {
                let ev = events.clone();
                let ctl = Arc::clone(&control);
                let mut progress = |p: &Progress| {
                    if !wait_if_paused(&ctl) {
                        return false;
                    }
                    ev.send(WorkerEvent::Progress(p.clone())).is_ok()
                };
                let ev2 = events.clone();
                let ctl2 = Arc::clone(&control);
                let mut conflict = |info: &ConflictInfo| {
                    let (tx, rx) = mpsc::channel::<ConflictDecision>();
                    if ev2
                        .send(WorkerEvent::Conflict {
                            info: info.clone(),
                            reply: tx,
                        })
                        .is_err()
                    {
                        return ConflictDecision::Skip;
                    }
                    // Tunggu jawaban UI, tetapi batal harus tetap berlaku
                    // selagi dialog konflik terbuka (review I4).
                    loop {
                        match rx.recv_timeout(std::time::Duration::from_millis(50)) {
                            Ok(decision) => return decision,
                            Err(mpsc::RecvTimeoutError::Timeout) => {
                                if is_cancelled(&ctl2) {
                                    return ConflictDecision::Skip;
                                }
                            }
                            Err(mpsc::RecvTimeoutError::Disconnected) => {
                                return ConflictDecision::Skip;
                            }
                        }
                    }
                };
                let outcome = detect_format(&archive).and_then(|format| {
                    backend_for(format)
                        .and_then(|b| b.extract(&archive, &options, &mut progress, &mut conflict))
                });
                match outcome {
                    Ok(report) => {
                        // Batal yang datang saat entri terakhir diproses
                        // (mis. dialog konflik) tidak terlihat callback
                        // progress berikutnya; hormati di sini.
                        if is_cancelled(&control) {
                            let _ = events.send(WorkerEvent::Failed {
                                archive,
                                error: WorkerError::Cancelled,
                            });
                        } else {
                            let _ = events.send(WorkerEvent::Extracted { archive, report });
                        }
                    }
                    Err(e) => {
                        let _ = events.send(WorkerEvent::Failed {
                            archive,
                            error: WorkerError::from(&e),
                        });
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use extpeak_core::{ArchiveBackend, CreateOptions, ZipBackend};
    use std::fs;
    use std::path::PathBuf;
    use std::time::{Duration, Instant};

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("extpeak-worker-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("buat temp");
        dir
    }

    fn make_archive(dir: &std::path::Path, size: usize) -> PathBuf {
        let src = dir.join("data.bin");
        let mut data = Vec::with_capacity(size);
        let mut x: u32 = 0x1234_5678;
        while data.len() < size {
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            data.extend_from_slice(&x.to_le_bytes());
        }
        data.truncate(size);
        fs::write(&src, data).expect("tulis sumber");
        let archive = dir.join("uji.zip");
        ZipBackend
            .create(
                &archive,
                std::slice::from_ref(&src),
                &CreateOptions::default(),
                &mut |_| true,
            )
            .expect("create");
        archive
    }

    fn wait_event(worker: &Worker, timeout: Duration) -> WorkerEvent {
        let deadline = Instant::now() + timeout;
        loop {
            match worker.try_recv() {
                Some(ev) => return ev,
                None => {
                    assert!(Instant::now() < deadline, "timeout menunggu event worker");
                    std::thread::sleep(Duration::from_millis(5));
                }
            }
        }
    }

    #[test]
    fn worker_lists_and_extracts() {
        let dir = temp_dir("list");
        let archive = make_archive(&dir, 4096);
        let worker = Worker::spawn();
        worker.list(archive.clone(), None);
        match wait_event(&worker, Duration::from_secs(10)) {
            WorkerEvent::Listed { entries, .. } => {
                assert_eq!(entries.len(), 1);
                assert_eq!(entries[0].path, "data.bin");
            }
            other => panic!("event tak terduga: {other:?}"),
        }
        let dest = dir.join("out");
        worker.extract(archive, ExtractOptions::new(dest.clone()));
        loop {
            match wait_event(&worker, Duration::from_secs(10)) {
                WorkerEvent::Progress(_) => {}
                WorkerEvent::Extracted { report, .. } => {
                    assert_eq!(report.extracted, 1);
                    break;
                }
                other => panic!("event tak terduga: {other:?}"),
            }
        }
        assert_eq!(
            fs::metadata(dest.join("data.bin")).expect("meta").len(),
            4096
        );
    }

    #[test]
    fn pause_holds_and_resume_continues() {
        let dir = temp_dir("pause");
        let archive = make_archive(&dir, 8 * 1024 * 1024);
        let worker = Worker::spawn();
        worker.pause();
        worker.extract(archive, ExtractOptions::new(dir.join("out")));
        std::thread::sleep(Duration::from_millis(300));
        assert!(
            worker.try_recv().is_none(),
            "worker ter-jeda tidak boleh mengirim progress/selesai"
        );
        worker.resume();
        loop {
            match wait_event(&worker, Duration::from_secs(20)) {
                WorkerEvent::Progress(_) => {}
                WorkerEvent::Extracted { .. } => break,
                other => panic!("event tak terduga: {other:?}"),
            }
        }
    }

    #[test]
    fn cancel_stops_extraction() {
        let dir = temp_dir("cancel");
        let archive = make_archive(&dir, 8 * 1024 * 1024);
        let worker = Worker::spawn();
        worker.pause();
        worker.extract(archive, ExtractOptions::new(dir.join("out")));
        worker.cancel();
        worker.resume();
        loop {
            match wait_event(&worker, Duration::from_secs(20)) {
                WorkerEvent::Progress(_) => {}
                WorkerEvent::Failed { error, .. } => {
                    assert_eq!(error, WorkerError::Cancelled);
                    break;
                }
                other => panic!("event tak terduga: {other:?}"),
            }
        }
    }

    #[test]
    fn conflict_round_trip_rename() {
        let dir = temp_dir("conflict");
        let archive = make_archive(&dir, 1024);
        let dest = dir.join("out");
        fs::create_dir_all(&dest).expect("out");
        fs::write(dest.join("data.bin"), b"lama").expect("file lama");
        let worker = Worker::spawn();
        worker.extract(archive, ExtractOptions::new(dest.clone()));
        loop {
            match wait_event(&worker, Duration::from_secs(10)) {
                WorkerEvent::Progress(_) => {}
                WorkerEvent::Conflict { info, reply } => {
                    assert_eq!(info.entry_path, "data.bin");
                    reply.send(ConflictDecision::Rename).expect("balas");
                }
                WorkerEvent::Extracted { report, .. } => {
                    assert_eq!(report.extracted, 1);
                    assert_eq!(report.renamed.len(), 1);
                    break;
                }
                other => panic!("event tak terduga: {other:?}"),
            }
        }
        assert_eq!(fs::read(dest.join("data.bin")).expect("baca"), b"lama");
        assert!(dest.join("data (1).bin").exists());
    }

    #[test]
    fn cancel_during_conflict_cancels_extraction() {
        // Review I4: batal saat dialog konflik terbuka (entri terakhir)
        // harus menghasilkan Cancelled, bukan Extracted.
        let dir = temp_dir("conflict-cancel");
        let archive = make_archive(&dir, 1024);
        let dest = dir.join("out");
        fs::create_dir_all(&dest).expect("out");
        fs::write(dest.join("data.bin"), b"lama").expect("file lama");
        let worker = Worker::spawn();
        worker.extract(archive, ExtractOptions::new(dest.clone()));
        loop {
            match wait_event(&worker, Duration::from_secs(10)) {
                WorkerEvent::Progress(_) => {}
                WorkerEvent::Conflict { reply, .. } => {
                    worker.cancel();
                    reply.send(ConflictDecision::Skip).expect("balas");
                }
                WorkerEvent::Failed { error, .. } => {
                    assert_eq!(error, WorkerError::Cancelled);
                    break;
                }
                other => panic!("event tak terduga: {other:?}"),
            }
        }
        assert_eq!(fs::read(dest.join("data.bin")).expect("baca"), b"lama");
    }

    #[test]
    fn shutdown_joins_worker_thread() {
        // Review I5: shutdown membatalkan pekerjaan dan menunggu
        // thread selesai, bukan membunuh proses di tengah penulisan.
        let dir = temp_dir("shutdown");
        let archive = make_archive(&dir, 8 * 1024 * 1024);
        let mut worker = Worker::spawn();
        worker.pause();
        worker.extract(archive, ExtractOptions::new(dir.join("out")));
        let started = Instant::now();
        worker.shutdown();
        assert!(
            started.elapsed() < Duration::from_secs(10),
            "shutdown tidak boleh menggantung"
        );
        assert!(!worker.is_running(), "thread worker harus sudah selesai");
    }
}
