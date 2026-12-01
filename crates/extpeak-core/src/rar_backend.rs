//! Backend RAR4/RAR5 (rars): ekstrak RAR4/RAR5 dan buat RAR5
//! (Fase 9; kunci lama "RAR tidak dibuat" dicabut user 2026-12-01).
//! Data didorong rars ke writer per entri; writer kami menerapkan
//! batas bomb, progress, dan batal, lalu file parsial di-rename
//! lewat pipeline aman bersama.

use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, UNIX_EPOCH};

use rars::error::ErrorKind;
use rars::{Archive, ArchiveMember, ArchiveReadOptions, ArchiveReader, ExtractedEntryMeta};

use crate::backend::{ArchiveBackend, ConflictFn, CreateOptions, ExtractOptions, ProgressFn};
use crate::entry::{ArchiveEntry, ExtractReport, Progress, SkippedEntry, TestReport};
use crate::error::{ArchiveError, Result};
use crate::format::ArchiveFormat;
use crate::password::Password;
use crate::security;
use crate::volumes::VolumeReader;
use crate::writer::{saturating_total, EntryStart, ExtractSession};

fn map_rar_err(err: rars::error::Error, had_password: bool) -> ArchiveError {
    match err.kind() {
        ErrorKind::PasswordRequired => ArchiveError::PasswordRequired,
        ErrorKind::BadPassword => {
            if had_password {
                ArchiveError::WrongPassword
            } else {
                ArchiveError::PasswordRequired
            }
        }
        ErrorKind::UnsupportedFormat | ErrorKind::UnsupportedFeature => {
            ArchiveError::Unsupported(format!("RAR: {err}"))
        }
        ErrorKind::Io => ArchiveError::InvalidArchive(format!("RAR: {err}")),
        _ => ArchiveError::InvalidArchive(format!("arsip RAR tidak valid: {err}")),
    }
}

fn read_options<'a>(password: Option<&'a Password>) -> ArchiveReadOptions<'a> {
    ArchiveReadOptions::with_optional_password(password.map(|p| p.as_bytes()))
}

/// Baca volume pertama dan volume lanjutan yang ditemukan di
/// folder yang sama (pola nama volume rars).
fn read_volumes(archive: &Path, password: Option<&Password>) -> Result<Vec<Archive>> {
    // Potongan byte mentah .001 hasil split ExtPeak dibaca sebagai
    // satu stream lewat VolumeReader; volume native RAR tetap lewat
    // jalur rars di bawah.
    let is_raw_split = archive
        .file_name()
        .map(|n| n.to_string_lossy().to_lowercase().ends_with(".001"))
        .unwrap_or(false);
    if is_raw_split {
        let reader = VolumeReader::open(archive)?;
        let archive_read = ArchiveReader::read_reader_with_options(reader, read_options(password))
            .map_err(|e| map_rar_err(e, password.is_some()))?;
        return Ok(vec![archive_read]);
    }
    let first = ArchiveReader::read_path_with_options(archive, read_options(password))
        .map_err(|e| map_rar_err(e, password.is_some()))?;
    let mut archives = vec![first];
    if archives[0].is_volume() {
        for index in 1..1000usize {
            let Some(next) = archives[0].volume_path(archive, index) else {
                break;
            };
            if !next.exists() {
                break;
            }
            let vol = ArchiveReader::read_path_with_options(&next, read_options(password))
                .map_err(|e| map_rar_err(e, password.is_some()))?;
            archives.push(vol);
        }
    }
    Ok(archives)
}

fn member_name(member: &ArchiveMember) -> String {
    let unicode = matches!(member.meta.family, rars::ArchiveFamily::Rar50Plus)
        || matches!(
            &member.detail,
            rars::ArchiveMemberDetail::Rar15To40 {
                unicode_name: Some(_),
                ..
            }
        );
    match rars::filename::decoded_name(&member.meta.name, unicode, None) {
        Ok(bytes) => String::from_utf8_lossy(&bytes).into_owned(),
        Err(_) => String::from_utf8_lossy(&member.meta.name).into_owned(),
    }
}

fn entry_from_member(member: &ArchiveMember) -> ArchiveEntry {
    let name = member_name(member).replace('\\', "/");
    let path = name.trim_end_matches('/').to_string();
    let crc32 = match &member.detail {
        rars::ArchiveMemberDetail::Rar15To40 { crc32, .. } => Some(*crc32),
        rars::ArchiveMemberDetail::Rar50Plus { crc32, .. } => *crc32,
        _ => None,
    };
    let modified = member.meta.modification_time().and_then(|ts| {
        let secs = ts.unix_seconds();
        (secs >= 0).then(|| UNIX_EPOCH + Duration::new(secs as u64, ts.nanoseconds()))
    });
    ArchiveEntry {
        unsafe_path: security::validate_entry_path(&path).is_err(),
        path,
        is_dir: member.meta.is_directory,
        size: member.meta.unpacked_size,
        compressed_size: Some(member.meta.packed_size),
        modified,
        crc32,
        encrypted: member.meta.is_encrypted,
        method: if member.meta.is_encrypted {
            "AES".to_string()
        } else if member.meta.is_stored {
            "Store".to_string()
        } else {
            "RAR".to_string()
        },
    }
}

fn list_members(archives: &[Archive]) -> Result<Vec<ArchiveEntry>> {
    let members = rars::volume_members(archives).map_err(|e| map_rar_err(e, false))?;
    Ok(members.iter().map(entry_from_member).collect())
}

/// Keadaan bersama writer satu entri: writer di thread rars
/// menulis, thread utama membaca untuk progress/finalize.
struct EntryState {
    written: std::sync::atomic::AtomicU64,
    discard: std::sync::atomic::AtomicBool,
    cancelled: std::sync::atomic::AtomicBool,
    paused: std::sync::atomic::AtomicBool,
}

impl EntryState {
    fn new() -> Self {
        EntryState {
            written: std::sync::atomic::AtomicU64::new(0),
            discard: std::sync::atomic::AtomicBool::new(false),
            cancelled: std::sync::atomic::AtomicBool::new(false),
            paused: std::sync::atomic::AtomicBool::new(false),
        }
    }
}

/// Writer yang menerima data entri dari rars di thread rars:
/// menegakkan batas bomb (beralih ke buang data) dan batal.
struct RarEntryWriter {
    file: File,
    state: std::sync::Arc<EntryState>,
    cap: u64,
    written_base: u64,
}

impl Write for RarEntryWriter {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        use std::sync::atomic::Ordering::Relaxed;
        while self.state.paused.load(Relaxed) && !self.state.cancelled.load(Relaxed) {
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        if self.state.cancelled.load(Relaxed) {
            return Err(io::Error::new(io::ErrorKind::Interrupted, "dibatalkan"));
        }
        if self.state.discard.load(Relaxed) {
            return Ok(buf.len());
        }
        let written = self.state.written.load(Relaxed);
        if self
            .written_base
            .saturating_add(written)
            .saturating_add(buf.len() as u64)
            > self.cap
        {
            self.state.discard.store(true, Relaxed);
            return Ok(buf.len());
        }
        self.file.write_all(buf)?;
        self.state
            .written
            .store(written.saturating_add(buf.len() as u64), Relaxed);
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        self.file.flush()
    }
}

/// Backend RAR.
pub struct RarBackend;

/// Adapter progress tulis rars ke ProgressFn ExtPeak.
struct RarProgress<'a> {
    cb: *mut (dyn FnMut(&Progress) -> bool + 'a),
    bytes_total: u64,
    files_total: usize,
    cancelled: std::sync::atomic::AtomicBool,
}

// SAFETY: report() dipanggil rars secara sinkron dari thread yang
// sama selama write_to_path berjalan; callback tidak pernah diakses
// dari thread lain.
unsafe impl Send for RarProgress<'_> {}
unsafe impl Sync for RarProgress<'_> {}

impl rars::WriteProgress for RarProgress<'_> {
    fn report(&self, event: rars::WriteProgressEvent<'_>) {
        let (files_done, bytes_done, current) = match event {
            rars::WriteProgressEvent::Advanced {
                completed_bytes, ..
            } => (0, completed_bytes, String::new()),
            rars::WriteProgressEvent::EntryStarted {
                index,
                name,
                input_bytes,
                ..
            } => (
                index,
                input_bytes,
                String::from_utf8_lossy(name).into_owned(),
            ),
            rars::WriteProgressEvent::EntryFinished { index, .. } => {
                (index + 1, self.bytes_total, String::new())
            }
            _ => return,
        };
        let progress = Progress {
            files_done: files_done.min(self.files_total),
            files_total: self.files_total,
            bytes_done: bytes_done.min(self.bytes_total),
            bytes_total: self.bytes_total,
            current,
        };
        // SAFETY: lihat catatan Send/Sync di atas.
        let keep_going = unsafe { (*self.cb)(&progress) };
        if !keep_going {
            self.cancelled
                .store(true, std::sync::atomic::Ordering::SeqCst);
        }
    }
}

impl ArchiveBackend for RarBackend {
    fn format(&self) -> ArchiveFormat {
        ArchiveFormat::Rar
    }

    fn list(&self, archive: &Path, password: Option<&Password>) -> Result<Vec<ArchiveEntry>> {
        let archives = read_volumes(archive, password)?;
        list_members(&archives)
    }

    fn extract(
        &self,
        archive: &Path,
        opts: &ExtractOptions,
        progress: ProgressFn<'_>,
        conflict: ConflictFn<'_>,
    ) -> Result<ExtractReport> {
        let archives = read_volumes(archive, opts.password.as_ref())?;
        let members =
            rars::volume_members(&archives).map_err(|e| map_rar_err(e, opts.password.is_some()))?;
        let entries: Vec<ArchiveEntry> = members.iter().map(entry_from_member).collect();
        let selected: Vec<&ArchiveEntry> = entries
            .iter()
            .filter(|e| opts.selection.as_ref().is_none_or(|s| s.contains(&e.path)))
            .collect();
        if selected.iter().any(|e| e.encrypted && !e.is_dir) && opts.password.is_none() {
            return Err(ArchiveError::PasswordRequired);
        }
        if !opts.allow_suspicious {
            let archive_size: u64 = archives
                .iter()
                .enumerate()
                .filter_map(|(i, a)| {
                    if i == 0 {
                        fs::metadata(archive).ok().map(|m| m.len())
                    } else {
                        a.volume_path(archive, i)
                            .and_then(|p| fs::metadata(p).ok())
                            .map(|m| m.len())
                    }
                })
                .sum();
            let owned: Vec<ArchiveEntry> = selected.iter().map(|e| (*e).clone()).collect();
            security::check_bomb(&owned, archive_size, &opts.bomb_limits)?;
        }
        let bytes_total = saturating_total(selected.iter().copied());
        let files_total = selected.len();
        let mut session = ExtractSession::new(archive, opts, files_total, bytes_total)?;
        let had_password = opts.password.is_some();
        let token = rars::ReadCancellation::new();

        // rars mendorong data ke writer 'static di thread-nya sendiri;
        // thread utama menjalankan sesi (konflik/progress/finalize)
        // dan bertukar pesan lewat channel.
        enum Msg {
            Open(String),
            Done(Result<()>),
        }
        enum Reply {
            Writer(File, std::sync::Arc<EntryState>, u64, u64),
            Sink,
        }
        let (msg_tx, msg_rx) = std::sync::mpsc::channel::<Msg>();
        let (reply_tx, reply_rx) = std::sync::mpsc::channel::<Reply>();

        struct Current {
            files_done: usize,
            entry: ArchiveEntry,
            partial: PathBuf,
            final_path: PathBuf,
            renamed_to: Option<String>,
            state: std::sync::Arc<EntryState>,
        }
        let mut current: Option<Current> = None;
        let mut fatal: Option<ArchiveError> = None;

        let run_result = std::thread::scope(|scope| {
            let token_ref = &token;
            let archives_ref = &archives;
            let password_ref = opts.password.as_ref();
            let handle = scope.spawn(move || {
                let open = |meta: &ExtractedEntryMeta| -> rars::error::Result<Box<dyn Write>> {
                    let name = meta.name_lossy().replace('\\', "/");
                    if msg_tx.send(Msg::Open(name)).is_err() {
                        return Ok(Box::new(io::sink()));
                    }
                    match reply_rx.recv() {
                        Ok(Reply::Writer(file, state, cap, written_base)) => {
                            Ok(Box::new(RarEntryWriter {
                                file,
                                state,
                                cap,
                                written_base,
                            }))
                        }
                        _ => Ok(Box::new(io::sink())),
                    }
                };
                let mut options = read_options(password_ref);
                options.cancellation = Some(token_ref);
                let result = if archives_ref.len() > 1 {
                    rars::extract_volumes_to_with_options(archives_ref, options, open)
                } else {
                    archives_ref[0].extract_to_with_options(options, open)
                };
                let _ = msg_tx.send(Msg::Done(
                    result.map_err(|e| map_rar_err(e, password_ref.is_some())),
                ));
            });

            let finalize = |session: &mut ExtractSession, current: &mut Option<Current>| -> bool {
                use std::sync::atomic::Ordering::Relaxed;
                if let Some(cur) = current.take() {
                    let written = cur.state.written.load(Relaxed);
                    session.add_bytes_done(written);
                    if cur.state.discard.load(Relaxed) {
                        session.skip_entry(
                            &cur.entry,
                            Some(&cur.partial),
                            "total byte hasil melewati batas saat menulis".into(),
                        );
                        return true;
                    }
                    session.finish_entry(
                        &cur.entry,
                        &cur.partial,
                        &cur.final_path,
                        cur.renamed_to,
                        written,
                    );
                }
                false
            };

            let mut done: Option<Result<()>> = None;
            let mut used: std::collections::HashSet<usize> = Default::default();
            let mut selected_done: usize = 0;
            while done.is_none() {
                match msg_rx.recv_timeout(std::time::Duration::from_millis(20)) {
                    Ok(Msg::Open(name)) => {
                        if finalize(&mut session, &mut current) && fatal.is_none() {
                            fatal = Some(ArchiveError::ZipBomb(
                                "total byte hasil melewati batas saat menulis".into(),
                            ));
                            token.cancel();
                        }
                        let idx = entries
                            .iter()
                            .enumerate()
                            .find(|(i, e)| e.path == name && !used.contains(i))
                            .map(|(i, _)| i);
                        if let Some(i) = idx {
                            used.insert(i);
                        }
                        let reply = if fatal.is_some() {
                            Reply::Sink
                        } else {
                            match idx.and_then(|i| members.get(i).map(|m| (i, m))) {
                                None => Reply::Sink,
                                Some((idx, member)) => {
                                    let entry = entries[idx].clone();
                                    let selected = opts
                                        .selection
                                        .as_ref()
                                        .is_none_or(|s| s.contains(&entry.path));
                                    if !selected {
                                        Reply::Sink
                                    } else if member.meta.is_redirection {
                                        selected_done += 1;
                                        if let Err(e) = session.note_skipped(
                                            &entry,
                                            "tautan di dalam arsip tidak diekstrak",
                                            progress,
                                        ) {
                                            fatal = Some(e);
                                            token.cancel();
                                        }
                                        Reply::Sink
                                    } else {
                                        selected_done += 1;
                                        match session.begin_entry(&entry, idx, progress, conflict) {
                                            Ok(EntryStart::Done) => Reply::Sink,
                                            Ok(EntryStart::Write {
                                                partial,
                                                file,
                                                final_path,
                                                renamed_to,
                                            }) => {
                                                let state = std::sync::Arc::new(EntryState::new());
                                                let reply = Reply::Writer(
                                                    file,
                                                    std::sync::Arc::clone(&state),
                                                    session.byte_cap(),
                                                    session.written_total(),
                                                );
                                                current = Some(Current {
                                                    files_done: selected_done,
                                                    entry,
                                                    partial,
                                                    final_path,
                                                    renamed_to,
                                                    state,
                                                });
                                                reply
                                            }
                                            Err(e) => {
                                                fatal = Some(e);
                                                token.cancel();
                                                Reply::Sink
                                            }
                                        }
                                    }
                                }
                            }
                        };
                        let _ = reply_tx.send(reply);
                    }
                    Ok(Msg::Done(result)) => done = Some(result),
                    Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                        // Progress di tengah entri besar + batal responsif.
                        if let Some(cur) = &current {
                            use std::sync::atomic::Ordering::Relaxed;
                            let written = cur.state.written.load(Relaxed);
                            cur.state.paused.store(true, Relaxed);
                            let keep_going = progress(&Progress {
                                files_done: cur.files_done,
                                files_total,
                                bytes_done: session.bytes_done().saturating_add(written),
                                bytes_total,
                                current: cur.entry.path.clone(),
                            });
                            cur.state.paused.store(false, Relaxed);
                            if !keep_going {
                                cur.state.cancelled.store(true, Relaxed);
                                token.cancel();
                                fatal = Some(ArchiveError::Cancelled);
                            }
                        }
                    }
                    Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                        done = Some(Err(ArchiveError::InvalidArchive(
                            "thread ekstraksi RAR berhenti".into(),
                        )));
                    }
                }
            }
            let _ = handle.join();
            done.unwrap_or_else(|| {
                Err(ArchiveError::InvalidArchive(
                    "ekstraksi RAR tidak selesai".into(),
                ))
            })
        });

        if let Some(e) = fatal {
            if let Some(cur) = &current {
                let _ = fs::remove_file(&cur.partial);
            }
            return Err(e);
        }
        match run_result {
            Ok(()) => {
                // finalize terakhir
                use std::sync::atomic::Ordering::Relaxed;
                if let Some(cur) = current.take() {
                    let written = cur.state.written.load(Relaxed);
                    session.add_bytes_done(written);
                    if cur.state.discard.load(Relaxed) {
                        session.skip_entry(
                            &cur.entry,
                            Some(&cur.partial),
                            "total byte hasil melewati batas saat menulis".into(),
                        );
                        return Err(ArchiveError::ZipBomb(
                            "total byte hasil melewati batas saat menulis".into(),
                        ));
                    } else {
                        session.finish_entry(
                            &cur.entry,
                            &cur.partial,
                            &cur.final_path,
                            cur.renamed_to,
                            written,
                        );
                    }
                }
                Ok(session.report)
            }
            Err(e) => {
                if let Some(cur) = &current {
                    let _ = fs::remove_file(&cur.partial);
                }
                if token.is_cancelled() {
                    return Err(ArchiveError::Cancelled);
                }
                let _ = had_password;
                Err(e)
            }
        }
    }

    fn test(
        &self,
        archive: &Path,
        password: Option<&Password>,
        progress: ProgressFn<'_>,
    ) -> Result<TestReport> {
        let archives = read_volumes(archive, password)?;
        let entries = list_members(&archives)?;
        if entries.iter().any(|e| e.encrypted && !e.is_dir) && password.is_none() {
            return Err(ArchiveError::PasswordRequired);
        }
        let bytes_total = saturating_total(entries.iter());
        let mut tested = 0usize;
        let mut bytes_done: u64 = 0;
        let mut index = 0usize;
        let mut cancelled = false;
        let callback = |meta: &ExtractedEntryMeta| -> rars::error::Result<()> {
            let entry = entries.get(index).cloned();
            index += 1;
            if let Some(entry) = entry {
                if !progress(&Progress {
                    files_done: index - 1,
                    files_total: entries.len(),
                    bytes_done,
                    bytes_total,
                    current: entry.path.clone(),
                }) {
                    cancelled = true;
                    return Err(rars::error::Error::InvalidHeader("dibatalkan"));
                }
                bytes_done = bytes_done.saturating_add(entry.size);
                tested += 1;
            }
            let _ = meta;
            Ok(())
        };
        let result = if archives.len() > 1 {
            rars::test_volumes_with_options_and_callback(
                &archives,
                read_options(password),
                callback,
            )
        } else {
            archives[0].test_with_options_and_callback(read_options(password), callback)
        };
        if cancelled {
            return Err(ArchiveError::Cancelled);
        }
        match result {
            Ok(()) => Ok(TestReport {
                tested,
                failures: Vec::new(),
            }),
            Err(e) => {
                let mapped = map_rar_err(e, password.is_some());
                match mapped {
                    ArchiveError::PasswordRequired | ArchiveError::WrongPassword => Err(mapped),
                    other => Ok(TestReport {
                        tested,
                        failures: vec![SkippedEntry {
                            path: String::new(),
                            reason: other.to_string(),
                        }],
                    }),
                }
            }
        }
    }

    fn create(
        &self,
        dest: &Path,
        sources: &[PathBuf],
        opts: &CreateOptions,
        progress: ProgressFn<'_>,
    ) -> Result<()> {
        if opts.encrypt_header && opts.password.is_none() {
            return Err(ArchiveError::Unsupported(
                "enkripsi header membutuhkan password".into(),
            ));
        }
        let items = crate::writer::collect_sources_excluding(sources, Some(dest))?;
        let bytes_total = crate::writer::sources_total(&items);
        let level = if opts.compression_level == 0 {
            0
        } else {
            1 + ((opts.compression_level.min(9) - 1) * 4 / 8) as u8
        };
        let mut builder = rars::Builder::new(rars::ArchiveVersion::Rar50)
            .compression_level(Some(level))
            .store(opts.compression_level == 0)
            .password(opts.password.as_ref().map(|p| p.as_bytes().to_vec()))
            .header_encryption(opts.encrypt_header);
        // add_path rars bersifat lazy (file dibaca saat write), jadi
        // progress byte selama loop add adalah 0; byte nyata
        // dilaporkan adapter WriteProgress pada fase tulis.
        for (index, item) in items.iter().enumerate() {
            if !progress(&crate::entry::Progress {
                files_done: index,
                files_total: items.len(),
                bytes_done: 0,
                bytes_total,
                current: item.archive_name.clone(),
            }) {
                return Err(ArchiveError::Cancelled);
            }
            match &item.kind {
                crate::writer::CreateKind::Dir => {
                    builder
                        .add_directory(item.archive_name.clone().into_bytes(), None, None)
                        .map_err(|e| map_rar_err(e, false))?;
                }
                crate::writer::CreateKind::Symlink(_) => {
                    return Err(ArchiveError::Unsupported(format!(
                        "symlink tidak didukung format RAR: {}",
                        item.archive_name
                    )));
                }
                crate::writer::CreateKind::File => {
                    builder
                        .add_path(&item.path, item.archive_name.as_bytes())
                        .map_err(|e| map_rar_err(e, false))?;
                }
            }
        }
        let (partial, file) = crate::writer::create_partial_archive(dest)?;
        drop(file);
        let adapter = RarProgress {
            cb: progress as *mut dyn FnMut(&Progress) -> bool,
            bytes_total,
            files_total: items.len(),
            cancelled: std::sync::atomic::AtomicBool::new(false),
        };
        let outcome = builder
            .write_to_path(&partial, Some(&adapter))
            .map_err(|e| map_rar_err(e, false));
        if adapter.cancelled.load(std::sync::atomic::Ordering::SeqCst) {
            // rars tidak bisa dibatalkan di tengah tulis; batal
            // dihormati sesudah tulis selesai dengan membuang hasil.
            let _ = std::fs::remove_file(&partial);
            return Err(ArchiveError::Cancelled);
        }
        match outcome {
            Ok(()) => match crate::writer::finalize_create_split(&partial, dest, opts.volume_size) {
                Ok(_) => Ok(()),
                Err(e) => {
                    let _ = std::fs::remove_file(&partial);
                    Err(e)
                }
            },
            Err(e) => {
                let _ = std::fs::remove_file(&partial);
                Err(e)
            }
        }
    }
}
