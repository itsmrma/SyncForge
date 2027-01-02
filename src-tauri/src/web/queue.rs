//! Sequential job queue and persistence for the web backend.
//!
//! A single background worker executes one [`JobSpec`] at a time through
//! [`Api::run_module`] with a non-interactive [`WebJobBridge`], streams logs
//! and progress as [`WebEvent`]s, and keeps a bounded, atomically persisted
//! job history (`jobs.json`) plus named presets (`presets.json`) in the
//! config directory. Output jobs with a configured destination are muxed
//! into a staging subdirectory and renamed through the naming engine; all
//! staging directories, staged partial mux files and temporary uploads are
//! removed once a job reaches a terminal state.

use crate::cli::normalize_module_id;
use crate::ui::backend::{Api, FrontendBridge, PathsInput, RunResult};
use crate::web::bridge::{WebJobBridge, WebJobOptions};
use crate::web::naming::{
    atomic_move_file, compute_naming_preview, resolve_collision_path, CollisionPolicy,
    NamingOptions,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{SystemTime, UNIX_EPOCH};
use tokio::sync::{broadcast, Notify};
use uuid::Uuid;

/// Maximum number of jobs kept in the persisted history.
pub const MAX_JOBS: usize = 50;
/// Maximum number of log lines retained per job.
pub const MAX_LOG_LINES: usize = 500;

/// Modules that edit files in-place and never produce muxed output.
const INPLACE_MODULES: [&str; 2] = ["set_default", "edit_metadata"];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum JobStatus {
    Queued,
    Running,
    Completed,
    Failed,
    Cancelled,
    Interrupted,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum WebEvent {
    QueueSnapshot {
        jobs: Vec<JobRecord>,
    },
    JobUpdated {
        job: JobRecord,
    },
    JobProgress {
        job_id: String,
        current_file: String,
        file_index: usize,
        total_files: usize,
        percent: f64,
    },
    JobLog {
        job_id: String,
        line: String,
    },
}

/// One queued job: module, paths, settings, prompt answers and web-library
/// destination/naming configuration.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JobSpec {
    #[serde(default)]
    pub module: String,
    #[serde(default)]
    pub video: String,
    #[serde(default)]
    pub sub: String,
    #[serde(default)]
    pub output: String,
    /// Settings object forwarded verbatim to [`Api::run_module`].
    #[serde(default)]
    pub settings: Value,
    #[serde(default)]
    pub options: WebJobOptions,
    /// Web-library destination folder. When set for an output module, the
    /// job muxes into a staging subdirectory and the results are renamed
    /// through [`crate::web::naming`].
    #[serde(default)]
    pub dest_category: String,
    #[serde(default = "default_naming")]
    pub naming: NamingOptions,
    #[serde(default = "default_collision_policy")]
    pub collision_policy: CollisionPolicy,
    /// Temporary upload paths (inside `<config_dir>/uploads`) removed
    /// once the job reaches a terminal state.
    #[serde(default)]
    pub uploads: Vec<String>,
}

/// Persisted job record with bounded log history and live progress fields.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JobRecord {
    pub id: String,
    pub spec: JobSpec,
    pub status: JobStatus,
    pub created_at: u64,
    pub updated_at: u64,
    #[serde(default)]
    pub logs: Vec<String>,
    #[serde(default)]
    pub current_file: String,
    #[serde(default)]
    pub file_index: usize,
    #[serde(default)]
    pub total_files: usize,
    #[serde(default)]
    pub percent: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output_dir: Option<String>,
}

/// A named, reusable [`JobSpec`].
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Preset {
    pub name: String,
    pub spec: JobSpec,
    #[serde(default)]
    pub created_at: u64,
}

impl Default for JobSpec {
    fn default() -> Self {
        Self {
            module: String::new(),
            video: String::new(),
            sub: String::new(),
            output: String::new(),
            settings: json!({}),
            options: WebJobOptions::default(),
            dest_category: String::new(),
            naming: default_naming(),
            collision_policy: default_collision_policy(),
            uploads: Vec::new(),
        }
    }
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn default_naming() -> NamingOptions {
    NamingOptions {
        enabled: true,
        media_kind: "movie".to_string(),
        title: String::new(),
        year: String::new(),
        season: 1,
        keep_quality_tags: false,
        save_directly: false,
    }
}

fn default_collision_policy() -> CollisionPolicy {
    CollisionPolicy::Suffix
}

pub(crate) fn is_terminal(status: JobStatus) -> bool {
    matches!(
        status,
        JobStatus::Completed | JobStatus::Failed | JobStatus::Cancelled | JobStatus::Interrupted
    )
}

fn status_label(status: JobStatus) -> &'static str {
    match status {
        JobStatus::Queued => "queued",
        JobStatus::Running => "running",
        JobStatus::Completed => "completed",
        JobStatus::Failed => "failed",
        JobStatus::Cancelled => "cancelled",
        JobStatus::Interrupted => "interrupted",
    }
}

// --- atomic JSON persistence -------------------------------------------------

fn write_json_atomic(path: &Path, value: &Value) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("cannot create {}: {}", parent.display(), e))?;
        }
    }
    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("syncforge.json");
    let tmp = path.with_file_name(format!(".{}.{}.tmp", file_name, Uuid::new_v4().simple()));
    let write_result = (|| -> Result<(), String> {
        let mut file =
            fs::File::create(&tmp).map_err(|e| format!("cannot write {}: {}", tmp.display(), e))?;
        serde_json::to_writer(&mut file, value)
            .map_err(|e| format!("cannot serialize {}: {}", path.display(), e))?;
        file.flush()
            .map_err(|e| format!("cannot flush {}: {}", tmp.display(), e))?;
        Ok(())
    })();
    if let Err(e) = write_result {
        let _ = fs::remove_file(&tmp);
        return Err(e);
    }
    fs::rename(&tmp, path).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        format!("cannot replace {}: {}", path.display(), e)
    })
}

fn load_jobs(path: &Path) -> Vec<JobRecord> {
    fs::read_to_string(path)
        .ok()
        .and_then(|raw| serde_json::from_str::<Vec<JobRecord>>(&raw).ok())
        .unwrap_or_default()
}

fn persist_jobs(config_dir: &Path, jobs: &[JobRecord]) -> Result<(), String> {
    let value = serde_json::to_value(jobs).map_err(|e| e.to_string())?;
    write_json_atomic(&config_dir.join("jobs.json"), &value)
}

fn load_presets(path: &Path) -> Vec<Preset> {
    fs::read_to_string(path)
        .ok()
        .and_then(|raw| serde_json::from_str::<Vec<Preset>>(&raw).ok())
        .unwrap_or_default()
}

// --- history bounding ----------------------------------------------------------

/// Keeps at most [`MAX_JOBS`] records, evicting the oldest *terminal* jobs
/// first so queued/running work is never dropped.
pub(crate) fn trim_history(jobs: &mut Vec<JobRecord>) {
    if jobs.len() <= MAX_JOBS {
        return;
    }
    let mut i = 0;
    while jobs.len() > MAX_JOBS && i < jobs.len() {
        if is_terminal(jobs[i].status) {
            jobs.remove(i);
        } else {
            i += 1;
        }
    }
}

// --- filesystem helpers ----------------------------------------------------------

fn list_files_recursive(dir: &Path) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(current) = stack.pop() {
        let Ok(entries) = fs::read_dir(&current) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else {
                out.push(path);
            }
        }
    }
    out.sort();
    out
}

/// Removes leftover staged partial-mux files (`.syncforge-part-*.mkv`)
/// recursively under `dir`.
fn remove_part_files(dir: &Path) {
    let mut stack = vec![dir.to_path_buf()];
    while let Some(current) = stack.pop() {
        let Ok(entries) = fs::read_dir(&current) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let is_part = path
                .file_name()
                .map(|name| {
                    let s = name.to_string_lossy();
                    s.starts_with(".syncforge-part-") && s.ends_with(".mkv")
                })
                .unwrap_or(false);
            if is_part {
                let _ = fs::remove_file(&path);
            } else if path.is_dir() {
                stack.push(path);
            }
        }
    }
}

fn is_within(child: &Path, parent: &Path) -> bool {
    let canon_parent = fs::canonicalize(parent).unwrap_or_else(|_| parent.to_path_buf());
    let canon_child = fs::canonicalize(child).unwrap_or_else(|_| child.to_path_buf());
    canon_child.starts_with(canon_parent)
}

/// Known module output suffixes appended to staged file names. Stripping them
/// recovers the original source file name the naming preview was computed
/// from, so placed outputs match `/api/naming/preview` exactly.
const MODULE_OUTPUT_SUFFIXES: [&str; 5] = ["_mod", "_final", "_merged", "_synced", "_subbed"];

/// Maps a staged output file back to the source name used for naming: the
/// path relative to the staging directory with one known module suffix
/// (`_mod`, `_final`, `_merged`, `_synced`, `_subbed`) stripped from the file
/// stem. Relative structure is preserved so `naming.enabled == false` keeps
/// the original relative file names.
fn unstage_source_name(staging: &Path, staged: &Path) -> String {
    let rel = staged.strip_prefix(staging).unwrap_or(staged);
    let text = rel.to_string_lossy().to_string();
    let path = Path::new(&text);
    let stem = path
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| text.clone());
    let stripped: &str = MODULE_OUTPUT_SUFFIXES
        .iter()
        .find_map(|suffix| stem.strip_suffix(suffix))
        .unwrap_or(&stem);
    let rebuilt = match path.extension() {
        Some(ext) => format!("{}.{}", stripped, ext.to_string_lossy()),
        None => stripped.to_string(),
    };
    match text.rsplit_once('/') {
        Some((dir, _)) => format!("{}/{}", dir, rebuilt),
        None => rebuilt,
    }
}

/// Moves every staged output file into its final library location.
///
/// Each file is previewed individually (via its de-suffixed source name) so
/// multi-season batches land in the right `Season XX` folders and placed file
/// names match `/api/naming/preview`; collisions follow `policy` (`Skip`
/// deletes the staged file, `Overwrite`/`Suffix` place it via
/// [`atomic_move_file`]).
pub(crate) fn apply_naming_outputs(
    staging: &Path,
    dest_category: &str,
    naming: &NamingOptions,
    policy: CollisionPolicy,
) -> Result<usize, String> {
    let files = list_files_recursive(staging);
    let mut moved = 0;
    for file in &files {
        let src = unstage_source_name(staging, file);
        let preview = compute_naming_preview(dest_category, &[src.clone()], naming, policy);
        let entry = preview
            .files
            .first()
            .ok_or_else(|| format!("naming preview produced no entry for {}", src))?;
        let target = Path::new(&preview.folder_path).join(&entry.out_name);
        match resolve_collision_path(&target, policy) {
            None => {
                // Skip policy: the staged file is not written.
                let _ = fs::remove_file(file);
            }
            Some(final_path) => {
                // The naming engine reports folders that may not exist yet
                // (e.g. `Season 01`); create them before moving.
                if let Some(parent) = final_path.parent() {
                    if !parent.as_os_str().is_empty() && !parent.is_dir() {
                        fs::create_dir_all(parent)
                            .map_err(|e| format!("cannot create {}: {}", parent.display(), e))?;
                    }
                }
                atomic_move_file(file, &final_path)?;
                moved += 1;
            }
        }
    }
    Ok(moved)
}

/// Best-effort removal of every artifact a job may leave behind: staged
/// partial mux files, the staging directory itself (handled by the caller)
/// and the job's temporary uploads.
pub(crate) fn cleanup_job_artifacts(config_dir: &Path, spec: &JobSpec, staging: Option<&Path>) {
    if let Some(dir) = staging {
        remove_part_files(dir);
    } else if !spec.output.trim().is_empty() {
        remove_part_files(Path::new(spec.output.trim()));
    }
    // Both the unified `<config_dir>/uploads` directory and the legacy
    // `temp_uploads` directory are cleaned so no upload ever survives a job.
    let uploads_dir = config_dir.join("uploads");
    let temp_dir = config_dir.join("temp_uploads");
    for upload in &spec.uploads {
        let path = Path::new(upload);
        if is_within(path, &uploads_dir) || is_within(path, &temp_dir) {
            let _ = fs::remove_file(path);
        }
    }
}

// --- PresetStore -------------------------------------------------------------------

/// CRUD store for named [`Preset`]s, persisted atomically to
/// `<config_dir>/presets.json`.
#[derive(Clone)]
pub struct PresetStore {
    path: PathBuf,
}

impl PresetStore {
    pub fn new(config_dir: PathBuf) -> Self {
        Self {
            path: config_dir.join("presets.json"),
        }
    }

    pub fn list(&self) -> Vec<Preset> {
        load_presets(&self.path)
    }

    pub fn get(&self, name: &str) -> Option<Preset> {
        load_presets(&self.path)
            .into_iter()
            .find(|p| p.name == name)
    }

    /// Inserts or replaces the preset with the same name.
    pub fn save(&self, preset: Preset) -> Result<(), String> {
        let mut presets = load_presets(&self.path);
        match presets.iter_mut().find(|p| p.name == preset.name) {
            Some(existing) => *existing = preset,
            None => presets.push(preset),
        }
        let value = serde_json::to_value(&presets).map_err(|e| e.to_string())?;
        write_json_atomic(&self.path, &value)
    }

    pub fn delete(&self, name: &str) -> Result<(), String> {
        let mut presets = load_presets(&self.path);
        let before = presets.len();
        presets.retain(|p| p.name != name);
        if presets.len() == before {
            return Err(format!("preset not found: {}", name));
        }
        let value = serde_json::to_value(&presets).map_err(|e| e.to_string())?;
        write_json_atomic(&self.path, &value)
    }
}

// --- JobQueue ------------------------------------------------------------------------

/// Sequential, persistence-backed job queue driven by a single background
/// worker.
#[derive(Clone)]
pub struct JobQueue {
    config_dir: PathBuf,
    api: Api,
    events_tx: broadcast::Sender<WebEvent>,
    state: Arc<Mutex<Vec<JobRecord>>>,
    wake: Arc<Notify>,
    /// Set by [`JobQueue::shutdown`]; the worker exits after its current
    /// job unwinds instead of starting new ones.
    shutdown_flag: Arc<AtomicBool>,
    /// Join handle of the worker thread, stored by [`JobQueue::spawn_worker`]
    /// so graceful shutdown can wait for cancellation and persistence.
    worker: Arc<Mutex<Option<JoinHandle<()>>>>,
}

impl JobQueue {
    /// Loads the persisted history, marks any `running` job as `interrupted`
    /// and cleans up its staging/uploads artifacts.
    pub fn new(config_dir: PathBuf, api: Api, events_tx: broadcast::Sender<WebEvent>) -> Self {
        let _ = fs::create_dir_all(&config_dir);
        let mut jobs = load_jobs(&config_dir.join("jobs.json"));
        let mut recovered = false;
        for job in jobs.iter_mut() {
            if job.status == JobStatus::Running {
                job.status = JobStatus::Interrupted;
                job.message = Some("Interrupted by server restart.".to_string());
                job.updated_at = now_ms();
                recovered = true;
                if !job.spec.dest_category.trim().is_empty() {
                    let staging = Path::new(job.spec.dest_category.trim())
                        .join(format!(".syncforge-staging-{}", job.id));
                    cleanup_job_artifacts(&config_dir, &job.spec, Some(&staging));
                    let _ = fs::remove_dir_all(&staging);
                } else {
                    cleanup_job_artifacts(&config_dir, &job.spec, None);
                }
            }
        }
        if recovered {
            let _ = persist_jobs(&config_dir, &jobs);
        }
        let queue = Self {
            config_dir,
            api,
            events_tx,
            state: Arc::new(Mutex::new(jobs)),
            wake: Arc::new(Notify::new()),
            shutdown_flag: Arc::new(AtomicBool::new(false)),
            worker: Arc::new(Mutex::new(None)),
        };
        let snapshot = queue.list();
        let _ = queue
            .events_tx
            .send(WebEvent::QueueSnapshot { jobs: snapshot });
        queue
    }

    /// Spawns the single background worker (its own tokio runtime on a
    /// dedicated thread) that drains the queue one job at a time, and keeps
    /// its join handle so [`JobQueue::join_worker`] can wait for it during
    /// graceful shutdown.
    pub fn spawn_worker(&self) {
        let queue = self.clone();
        let handle = std::thread::Builder::new()
            .name("syncforge-job-worker".to_string())
            .spawn(move || {
                let Ok(rt) = tokio::runtime::Builder::new_multi_thread()
                    .worker_threads(1)
                    .enable_all()
                    .build()
                else {
                    return;
                };
                rt.block_on(queue.run_worker());
            });
        if let Ok(handle) = handle {
            let mut guard = self.worker.lock().unwrap_or_else(|e| e.into_inner());
            *guard = Some(handle);
        }
    }

    /// Cooperative shutdown hook invoked from `syncforge-web.rs` on
    /// SIGINT/SIGTERM: cancels the currently running job so its worker
    /// unwinds through `check_cancelled` and cleans up partial artifacts,
    /// stops the worker from starting new jobs and wakes it so it exits
    /// promptly. Call [`JobQueue::join_worker`] afterwards to wait for the
    /// worker to finish persisting the queue state.
    pub fn shutdown(&self) {
        self.shutdown_flag.store(true, Ordering::SeqCst);
        self.api.stop_task();
        // `notify_one` stores a permit when the worker has not reached
        // `wake.notified().await` yet, so it always wakes exactly once and
        // `join_worker` can never block forever.
        self.wake.notify_one();
    }

    /// Blocks until the worker thread spawned by [`JobQueue::spawn_worker`]
    /// has exited, so graceful shutdown can finish in-flight cancellation,
    /// artifact cleanup and `jobs.json` persistence before the process exits.
    pub fn join_worker(&self) {
        let handle = {
            let mut guard = self.worker.lock().unwrap_or_else(|e| e.into_inner());
            guard.take()
        };
        if let Some(handle) = handle {
            let _ = handle.join();
        }
    }

    pub fn enqueue(&self, spec: JobSpec) -> Result<JobRecord, String> {
        let canonical = normalize_module_id(&spec.module)
            .ok_or_else(|| format!("unknown module: '{}'", spec.module))?;
        let mut spec = spec;
        spec.module = canonical.to_string();

        let now = now_ms();
        let record = JobRecord {
            id: Uuid::new_v4().to_string(),
            spec,
            status: JobStatus::Queued,
            created_at: now,
            updated_at: now,
            logs: Vec::new(),
            current_file: String::new(),
            file_index: 0,
            total_files: 0,
            percent: 0.0,
            message: None,
            output_dir: None,
        };

        {
            let mut jobs = self.state.lock().unwrap_or_else(|e| e.into_inner());
            jobs.push(record.clone());
            trim_history(&mut jobs);
            let snapshot = jobs.clone();
            if let Err(e) = persist_jobs(&self.config_dir, &snapshot) {
                // Roll the un-persisted job back out of memory.
                if let Some(pos) = jobs.iter().position(|j| j.id == record.id) {
                    jobs.remove(pos);
                }
                return Err(e);
            }
        }
        let _ = self.events_tx.send(WebEvent::JobUpdated {
            job: record.clone(),
        });
        self.wake.notify_one();
        Ok(record)
    }

    pub fn list(&self) -> Vec<JobRecord> {
        self.state.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    pub fn get(&self, id: &str) -> Option<JobRecord> {
        self.state
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .iter()
            .find(|j| j.id == id)
            .cloned()
    }

    /// Cooperative cancel: queued jobs are cancelled immediately; the running
    /// job is stopped through [`Api::stop_task`] and finalized as `cancelled`
    /// by the worker once `run_module` unwinds.
    pub fn cancel(&self, id: &str) -> Result<JobRecord, String> {
        let job = {
            let mut jobs = self.state.lock().unwrap_or_else(|e| e.into_inner());
            let pos = jobs
                .iter()
                .position(|j| j.id == id)
                .ok_or_else(|| format!("job not found: {}", id))?;
            match jobs[pos].status {
                JobStatus::Queued => {
                    jobs[pos].status = JobStatus::Cancelled;
                    jobs[pos].message = Some("Cancelled before start.".to_string());
                    jobs[pos].percent = 100.0;
                    jobs[pos].updated_at = now_ms();
                    let snapshot = jobs.clone();
                    let updated = jobs[pos].clone();
                    drop(jobs);
                    persist_jobs(&self.config_dir, &snapshot)?;
                    updated
                }
                JobStatus::Running => jobs[pos].clone(),
                other => {
                    return Err(format!(
                        "job {} cannot be cancelled: already {}",
                        id,
                        status_label(other)
                    ));
                }
            }
        };
        if job.status == JobStatus::Running {
            self.api.stop_task();
        } else {
            let _ = self
                .events_tx
                .send(WebEvent::JobUpdated { job: job.clone() });
        }
        Ok(job)
    }

    /// Removes all finished (terminal) jobs from the queue history without
    /// deleting any source or output files. Active (`queued` / `running`) jobs
    /// are always preserved.
    pub fn clear_history(&self) -> Result<usize, String> {
        let (removed, snapshot) = {
            let mut jobs = self.state.lock().unwrap_or_else(|e| e.into_inner());
            let before = jobs.len();
            jobs.retain(|j| !is_terminal(j.status));
            let removed = before.saturating_sub(jobs.len());
            let snapshot = jobs.clone();
            drop(jobs);
            if removed > 0 {
                persist_jobs(&self.config_dir, &snapshot)?;
            }
            (removed, snapshot)
        };
        if removed > 0 {
            let _ = self
                .events_tx
                .send(WebEvent::QueueSnapshot { jobs: snapshot });
        }
        Ok(removed)
    }

    /// Appends one terminal line to a job's bounded log history and
    /// broadcasts it.
    pub fn append_log(&self, job_id: &str, line: &str) {
        {
            let mut jobs = self.state.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(job) = jobs.iter_mut().find(|j| j.id == job_id) {
                job.logs.push(line.to_string());
                if job.logs.len() > MAX_LOG_LINES {
                    let drain = job.logs.len() - MAX_LOG_LINES;
                    job.logs.drain(0..drain);
                }
                job.updated_at = now_ms();
            }
        }
        let _ = self.events_tx.send(WebEvent::JobLog {
            job_id: job_id.to_string(),
            line: line.to_string(),
        });
    }

    /// Updates a job's live progress fields and broadcasts them.
    pub fn update_progress(
        &self,
        job_id: &str,
        current_file: &str,
        file_index: usize,
        total_files: usize,
        percent: f64,
    ) {
        {
            let mut jobs = self.state.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(job) = jobs.iter_mut().find(|j| j.id == job_id) {
                job.current_file = current_file.to_string();
                job.file_index = file_index;
                job.total_files = total_files;
                job.percent = percent;
                job.updated_at = now_ms();
            }
        }
        let _ = self.events_tx.send(WebEvent::JobProgress {
            job_id: job_id.to_string(),
            current_file: current_file.to_string(),
            file_index,
            total_files,
            percent,
        });
    }

    // --- worker internals ------------------------------------------------------

    fn take_next_queued(&self) -> Option<JobRecord> {
        let (taken, snapshot) = {
            let mut jobs = self.state.lock().unwrap_or_else(|e| e.into_inner());
            let pos = jobs.iter().position(|j| j.status == JobStatus::Queued)?;
            let mut job = jobs[pos].clone();
            job.status = JobStatus::Running;
            job.updated_at = now_ms();
            jobs[pos] = job.clone();
            (job, jobs.clone())
        };
        if let Err(e) = persist_jobs(&self.config_dir, &snapshot) {
            self.append_log(
                &taken.id,
                &format!("[Queue] cannot persist queue state: {}", e),
            );
        }
        let _ = self
            .events_tx
            .send(WebEvent::JobUpdated { job: taken.clone() });
        Some(taken)
    }

    async fn run_worker(self) {
        loop {
            if self.shutdown_flag.load(Ordering::SeqCst) {
                return;
            }
            let mut processed = false;
            while let Some(job) = self.take_next_queued() {
                // Never start a new job once shutdown was requested; the
                // current job (if any) still unwinds and persists its state.
                if self.shutdown_flag.load(Ordering::SeqCst) {
                    return;
                }
                self.process_job(job).await;
                processed = true;
            }
            if !processed {
                self.wake.notified().await;
            }
        }
    }

    async fn process_job(&self, job: JobRecord) {
        let job_id = job.id.clone();
        let dest_category = job.spec.dest_category.trim().to_string();
        let use_staging =
            !dest_category.is_empty() && !INPLACE_MODULES.contains(&job.spec.module.as_str());

        let staging = if use_staging {
            let dir = Path::new(&dest_category).join(format!(".syncforge-staging-{}", job.id));
            match fs::create_dir_all(&dir) {
                Ok(_) => Some(dir),
                Err(e) => {
                    self.finish(
                        &job_id,
                        JobStatus::Failed,
                        Some(format!("cannot create staging directory: {}", e)),
                        None,
                    );
                    return;
                }
            }
        } else {
            None
        };

        let paths = PathsInput {
            video: job.spec.video.clone(),
            sub: job.spec.sub.clone(),
            output: staging
                .as_ref()
                .map(|p| p.to_string_lossy().to_string())
                .unwrap_or_else(|| job.spec.output.clone()),
        };
        // Normalize the job's settings to a JSON object, merge the persisted
        // shared `config.json` underneath it so `auto_audio`/`auto_subs`/
        // `max_offset`/`opus_*` defaults apply to headless jobs, then drop
        // the `default_output_dir` path override (it would bypass the
        // sandbox-validated output paths) and force GUI-only behaviors off.
        // The stripping runs unconditionally—even without a readable
        // `config.json`—so settings that bypassed route validation (e.g. a
        // non-object blob restored from `jobs.json`) can never smuggle those
        // keys into `Api::run_module`.
        let mut settings = job.spec.settings.clone();
        if !settings.is_object() {
            settings = json!({});
        }
        if let Ok(raw) = fs::read_to_string(self.config_dir.join("config.json")) {
            if let Ok(Value::Object(persisted)) = serde_json::from_str::<Value>(&raw) {
                if let Some(obj) = settings.as_object_mut() {
                    for (key, value) in persisted {
                        obj.entry(key).or_insert(value);
                    }
                }
            }
        }
        if let Some(obj) = settings.as_object_mut() {
            obj.remove("default_output_dir");
            obj.insert("notify_on_finish".to_string(), json!(false));
            obj.insert("preview_mpv".to_string(), json!(false));
        }
        let module = job.spec.module.clone();
        let options = job.spec.options.clone();
        let api = self.api.clone();
        let queue = self.clone();

        let run_job_id = job_id.clone();
        let outcome = tokio::task::spawn_blocking(move || {
            let bridge: Arc<dyn FrontendBridge> = Arc::new(WebJobBridge::new(
                api.clone(),
                options,
                run_job_id,
                queue.clone(),
            ));
            api.set_bridge(Some(bridge));
            api.run_module(&module, &settings, Some(paths), false)
        })
        .await;

        let result = match outcome {
            Ok(r) => r,
            Err(e) => RunResult {
                status: "error".to_string(),
                message: Some(format!("job worker failed: {}", e)),
                output_dir: None,
            },
        };

        let mut status = match result.status.as_str() {
            "ok" | "warning" => JobStatus::Completed,
            "cancelled" => JobStatus::Cancelled,
            _ => JobStatus::Failed,
        };
        let mut message = result.message.clone();
        let mut output_dir = result.output_dir.clone();

        if let Some(staging_dir) = &staging {
            if status == JobStatus::Completed {
                match apply_naming_outputs(
                    staging_dir,
                    &dest_category,
                    &job.spec.naming,
                    job.spec.collision_policy,
                ) {
                    Ok(count) => {
                        output_dir = Some(dest_category.clone());
                        self.append_log(
                            &job_id,
                            &format!("[Naming] {} file(s) placed into the library.", count),
                        );
                    }
                    Err(e) => {
                        status = JobStatus::Failed;
                        message = Some(e);
                    }
                }
            }
            // Terminal: never leave staging remnants (also covers cancelled
            // and failed runs with partial outputs).
            let _ = fs::remove_dir_all(staging_dir);
        }

        cleanup_job_artifacts(&self.config_dir, &job.spec, staging.as_deref());
        self.finish(&job_id, status, message, output_dir);
    }

    fn finish(
        &self,
        job_id: &str,
        status: JobStatus,
        message: Option<String>,
        output_dir: Option<String>,
    ) {
        let updated = {
            let mut jobs = self.state.lock().unwrap_or_else(|e| e.into_inner());
            let Some(job) = jobs.iter_mut().find(|j| j.id == job_id) else {
                return;
            };
            job.status = status;
            job.message = message;
            if output_dir.is_some() {
                job.output_dir = output_dir;
            }
            if status == JobStatus::Completed {
                job.percent = 100.0;
                job.file_index = job.total_files;
            }
            job.updated_at = now_ms();
            job.clone()
        };
        let snapshot = self.state.lock().unwrap_or_else(|e| e.into_inner()).clone();
        if let Err(e) = persist_jobs(&self.config_dir, &snapshot) {
            self.append_log(job_id, &format!("[Queue] cannot persist job state: {}", e));
        }
        let _ = self.events_tx.send(WebEvent::JobUpdated { job: updated });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::mkv_tools::{Track, TrackProperties};
    use crate::core::tasks::{check_cancelled, current_task, TaskError};
    use crate::core::utils::{
        ask_directory, ask_user, log_line, report_file_percent, set_file_progress, AskOptions,
    };
    use crate::web::bridge::tests::api_test_guard;
    use crate::web::bridge::{GroupTrackSelection, MetadataEditSpec};
    use serde_json::json;
    use std::collections::HashMap;
    use std::path::Path;
    use std::sync::mpsc;
    use std::time::{Duration, Instant};
    use tempfile::TempDir;
    use tokio::sync::broadcast;

    fn mkv_track(id: i64, ttype: &str, lang: &str) -> Track {
        Track {
            id,
            track_type: ttype.to_string(),
            codec: Some("codec".to_string()),
            properties: Some(TrackProperties {
                language: Some(lang.to_string()),
                ..Default::default()
            }),
        }
    }

    struct Harness {
        _tmp: TempDir,
        api: Api,
        queue: JobQueue,
        rx: broadcast::Receiver<WebEvent>,
    }

    fn harness() -> Harness {
        let tmp = TempDir::new().unwrap();
        let api = Api::new();
        let (tx, rx) = broadcast::channel::<WebEvent>(4096);
        let queue = JobQueue::new(tmp.path().to_path_buf(), api.clone(), tx);
        Harness {
            _tmp: tmp,
            api,
            queue,
            rx,
        }
    }

    fn base_spec(module: &str) -> JobSpec {
        JobSpec {
            module: module.to_string(),
            settings: json!({ "notify_on_finish": false }),
            ..Default::default()
        }
    }

    fn record(id: &str, status: JobStatus) -> JobRecord {
        JobRecord {
            id: id.to_string(),
            spec: base_spec("stream_manager"),
            status,
            created_at: 1,
            updated_at: 1,
            logs: Vec::new(),
            current_file: String::new(),
            file_index: 0,
            total_files: 0,
            percent: 0.0,
            message: None,
            output_dir: None,
        }
    }

    fn wait_until(timeout: Duration, mut pred: impl FnMut() -> bool) -> bool {
        let start = Instant::now();
        loop {
            if pred() {
                return true;
            }
            if start.elapsed() > timeout {
                return false;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    fn wait_terminal(queue: &JobQueue, id: &str) -> JobRecord {
        assert!(
            wait_until(Duration::from_secs(15), || {
                queue
                    .get(id)
                    .map(|j| is_terminal(j.status))
                    .unwrap_or(false)
            }),
            "job {} did not reach a terminal state",
            id
        );
        queue.get(id).unwrap()
    }

    fn find_part_files(dir: &Path) -> Vec<PathBuf> {
        let mut out = Vec::new();
        let mut stack = vec![dir.to_path_buf()];
        while let Some(current) = stack.pop() {
            let Ok(entries) = fs::read_dir(&current) else {
                continue;
            };
            for entry in entries.flatten() {
                let path = entry.path();
                let name = path.file_name().map(|n| n.to_string_lossy().to_string());
                if name
                    .as_deref()
                    .map(|s| s.starts_with(".syncforge-part-") && s.ends_with(".mkv"))
                    .unwrap_or(false)
                {
                    out.push(path);
                } else if path.is_dir() {
                    stack.push(path);
                }
            }
        }
        out
    }

    // --- restart recovery ------------------------------------------------------

    #[test]
    fn restart_marks_running_jobs_interrupted_and_cleans_staging() {
        let _lock = api_test_guard();
        let tmp = TempDir::new().unwrap();
        let config_dir = tmp.path().join("cfg");
        let dest = tmp.path().join("dest");
        fs::create_dir_all(&config_dir).unwrap();
        fs::create_dir_all(&dest).unwrap();

        let spec = JobSpec {
            module: "stream_manager".to_string(),
            dest_category: dest.to_string_lossy().to_string(),
            ..Default::default()
        };
        let staging = dest.join(".syncforge-staging-jobX");
        fs::create_dir_all(&staging).unwrap();
        fs::write(staging.join(".syncforge-part-abcd1234.mkv"), b"x").unwrap();

        let mut running = record("jobX", JobStatus::Running);
        running.spec = spec;
        let jobs = vec![running];
        fs::write(
            config_dir.join("jobs.json"),
            serde_json::to_string(&jobs).unwrap(),
        )
        .unwrap();

        let (tx, _rx) = broadcast::channel::<WebEvent>(8);
        let queue = JobQueue::new(config_dir.clone(), Api::new(), tx);

        let job = queue.get("jobX").unwrap();
        assert_eq!(job.status, JobStatus::Interrupted);
        assert!(job.message.as_deref().unwrap().contains("restart"));
        // Staging directory and its part file are gone.
        assert!(!staging.exists());
        assert!(find_part_files(&dest).is_empty());
        // The interrupted state is persisted.
        let persisted: Vec<JobRecord> =
            serde_json::from_str(&fs::read_to_string(config_dir.join("jobs.json")).unwrap())
                .unwrap();
        assert_eq!(persisted.len(), 1);
        assert_eq!(persisted[0].status, JobStatus::Interrupted);
    }

    // --- PresetStore -------------------------------------------------------------

    #[test]
    fn preset_store_crud_and_persistence() {
        let _lock = api_test_guard();
        let tmp = TempDir::new().unwrap();
        let store = PresetStore::new(tmp.path().to_path_buf());
        assert!(store.list().is_empty());
        assert!(store.get("nope").is_none());

        let spec = JobSpec {
            module: "stream_manager".to_string(),
            ..Default::default()
        };
        store
            .save(Preset {
                name: "anime-weekly".to_string(),
                spec: spec.clone(),
                created_at: 10,
            })
            .unwrap();
        store
            .save(Preset {
                name: "movie-night".to_string(),
                spec,
                created_at: 11,
            })
            .unwrap();
        assert_eq!(store.list().len(), 2);
        assert_eq!(store.get("anime-weekly").unwrap().created_at, 10);

        // Upsert by name.
        store
            .save(Preset {
                name: "anime-weekly".to_string(),
                spec: JobSpec {
                    module: "injection".to_string(),
                    ..Default::default()
                },
                created_at: 12,
            })
            .unwrap();
        assert_eq!(store.list().len(), 2);
        assert_eq!(store.get("anime-weekly").unwrap().spec.module, "injection");

        store.delete("movie-night").unwrap();
        assert!(store.get("movie-night").is_none());
        assert!(store.delete("movie-night").is_err());
        assert_eq!(store.list().len(), 1);

        // A second store instance sees the same file.
        let store2 = PresetStore::new(tmp.path().to_path_buf());
        assert_eq!(store2.list().len(), 1);
        assert_eq!(store2.get("anime-weekly").unwrap().spec.module, "injection");
    }

    // --- enqueue validation & persistence ------------------------------------------

    #[test]
    fn enqueue_rejects_unknown_module_and_normalizes_aliases() {
        let _lock = api_test_guard();
        let h = harness();
        let err = h
            .queue
            .enqueue(JobSpec {
                module: "not-a-module".to_string(),
                ..Default::default()
            })
            .unwrap_err();
        assert!(err.contains("not-a-module"), "{}", err);
        assert!(h.queue.list().is_empty());

        let rec = h
            .queue
            .enqueue(JobSpec {
                module: "filter".to_string(),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(rec.spec.module, "stream_manager");
        assert_eq!(rec.status, JobStatus::Queued);
    }

    #[test]
    fn jobs_persist_across_queue_instances() {
        let _lock = api_test_guard();
        let tmp = TempDir::new().unwrap();
        let config_dir = tmp.path().join("cfg");
        let (tx, _rx) = broadcast::channel::<WebEvent>(8);
        {
            let queue = JobQueue::new(config_dir.clone(), Api::new(), tx.clone());
            queue.enqueue(base_spec("stream_manager")).unwrap();
            queue.enqueue(base_spec("set_default")).unwrap();
        }
        let queue2 = JobQueue::new(config_dir, Api::new(), tx);
        let jobs = queue2.list();
        assert_eq!(jobs.len(), 2);
        assert_eq!(jobs[0].spec.module, "stream_manager");
        assert_eq!(jobs[1].spec.module, "set_default");
        assert!(jobs.iter().all(|j| j.status == JobStatus::Queued));
    }

    // --- worker end-to-end -----------------------------------------------------------

    #[test]
    fn worker_runs_job_resolving_prompts_logging_and_progress() {
        let _lock = api_test_guard();
        let mut h = harness();

        h.api.set_module_override(
            "stream_manager",
            Some(Arc::new(|| -> Result<(), TaskError> {
                let sel = ask_user(
                    "Choose the audio and subtitle tracks to keep",
                    AskOptions {
                        tracks: vec![
                            mkv_track(1, "audio", "jpn"),
                            mkv_track(2, "audio", "eng"),
                            mkv_track(3, "subtitles", "ita"),
                        ],
                        kind: "multiple".to_string(),
                        allow_empty: false,
                        allow_skip: true,
                        context: Some("Group 1/1 • 2 files".to_string()),
                        files: vec!["a.mkv".to_string(), "b.mkv".to_string()],
                    },
                )?;
                log_line(&format!("[test] keep answer: {}", sel));
                set_file_progress("ep1.mkv", 1, 2);
                report_file_percent(50.0);
                if let Some(task) = current_task() {
                    task.add_output(1);
                }
                Ok(())
            })),
        );

        let mut sel = GroupTrackSelection::default();
        sel.audio = vec!["jpn".to_string()];
        sel.subs = vec!["ita".to_string()];
        let mut groups: HashMap<usize, GroupTrackSelection> = HashMap::new();
        groups.insert(0, sel);
        let spec = JobSpec {
            options: WebJobOptions {
                group_selections: groups,
                ..Default::default()
            },
            ..base_spec("stream_manager")
        };

        let rec = h.queue.enqueue(spec).unwrap();
        h.queue.spawn_worker();
        let job = wait_terminal(&h.queue, &rec.id);

        assert_eq!(
            job.status,
            JobStatus::Completed,
            "message: {:?}",
            job.message
        );
        assert!(
            job.logs.contains(&"[test] keep answer: 1,3".to_string()),
            "{:?}",
            job.logs
        );
        // run_module resets progress at task end; completion forces 100%.
        assert_eq!(job.percent, 100.0);

        // Events were broadcast: log, progress and the final update.
        let mut saw_log = false;
        let mut saw_progress = false;
        let mut saw_completed = false;
        while let Ok(evt) = h.rx.try_recv() {
            match evt {
                WebEvent::JobLog { line, .. } if line == "[test] keep answer: 1,3" => {
                    saw_log = true
                }
                WebEvent::JobProgress { percent, .. } if (percent - 50.0).abs() < 1e-9 => {
                    saw_progress = true
                }
                WebEvent::JobUpdated { job }
                    if job.id == rec.id && job.status == JobStatus::Completed =>
                {
                    saw_completed = true
                }
                _ => {}
            }
        }
        assert!(saw_log && saw_progress && saw_completed);
    }

    #[test]
    fn cancel_queued_job_never_runs() {
        let _lock = api_test_guard();
        let h = harness();
        let rec = h.queue.enqueue(base_spec("stream_manager")).unwrap();
        let cancelled = h.queue.cancel(&rec.id).unwrap();
        assert_eq!(cancelled.status, JobStatus::Cancelled);

        // The worker must skip the cancelled job even if started afterwards.
        h.queue.spawn_worker();
        std::thread::sleep(Duration::from_millis(250));
        assert_eq!(h.queue.get(&rec.id).unwrap().status, JobStatus::Cancelled);
    }

    #[test]
    fn cancel_running_job_stops_task_and_finalizes_cancelled() {
        let _lock = api_test_guard();
        let h = harness();
        let (started_tx, started_rx) = mpsc::channel::<()>();
        let (release_tx, release_rx) = mpsc::channel::<()>();
        // mpsc::Receiver is Send but not Sync; the override must be Sync.
        let release_gate = Arc::new(Mutex::new(release_rx));
        h.api.set_module_override(
            "stream_manager",
            Some(Arc::new(move || -> Result<(), TaskError> {
                let _ = started_tx.send(());
                let _ = release_gate.lock().unwrap().recv();
                check_cancelled()?;
                Ok(())
            })),
        );

        let rec = h.queue.enqueue(base_spec("stream_manager")).unwrap();
        h.queue.spawn_worker();
        started_rx.recv().unwrap();

        let res = h.queue.cancel(&rec.id).unwrap();
        assert_eq!(res.status, JobStatus::Running);

        release_tx.send(()).unwrap();
        let job = wait_terminal(&h.queue, &rec.id);
        assert_eq!(job.status, JobStatus::Cancelled);
    }

    #[test]
    fn cancel_terminal_job_is_rejected() {
        let _lock = api_test_guard();
        let h = harness();
        let rec = h.queue.enqueue(base_spec("stream_manager")).unwrap();
        h.queue.cancel(&rec.id).unwrap();
        let err = h.queue.cancel(&rec.id).unwrap_err();
        assert!(err.contains("already cancelled"), "{}", err);
        let err2 = h.queue.cancel("missing-id").unwrap_err();
        assert!(err2.contains("not found"), "{}", err2);
    }

    // --- naming / staging ------------------------------------------------------------

    #[test]
    fn output_module_renames_into_dest_via_staging() {
        let _lock = api_test_guard();
        let tmp = TempDir::new().unwrap();
        let src = tmp.path().join("src");
        let dest = tmp.path().join("dest");
        fs::create_dir_all(&src).unwrap();
        fs::create_dir_all(&dest).unwrap();

        let api = Api::new();
        api.set_module_override(
            "stream_manager",
            Some(Arc::new(|| -> Result<(), TaskError> {
                let _video = ask_directory("Select Video File or Folder to process")?;
                let out = ask_directory("Select OUTPUT Folder")?;
                fs::write(
                    Path::new(&out).join("Show - S01E01 [1080p].mkv"),
                    b"episode-1",
                )?;
                fs::write(
                    Path::new(&out).join("Show - S01E02 [1080p].mkv"),
                    b"episode-2",
                )?;
                if let Some(task) = current_task() {
                    task.add_output(2);
                }
                Ok(())
            })),
        );

        let (tx, _rx) = broadcast::channel::<WebEvent>(64);
        let queue = JobQueue::new(tmp.path().join("cfg"), api.clone(), tx);

        let spec = JobSpec {
            module: "stream_manager".to_string(),
            video: src.to_string_lossy().to_string(),
            dest_category: dest.to_string_lossy().to_string(),
            naming: NamingOptions {
                enabled: true,
                media_kind: "series".to_string(),
                title: String::new(),
                year: String::new(),
                season: 1,
                keep_quality_tags: true,
                save_directly: false,
            },
            collision_policy: CollisionPolicy::Overwrite,
            settings: json!({ "notify_on_finish": false }),
            ..Default::default()
        };
        let rec = queue.enqueue(spec).unwrap();
        queue.spawn_worker();
        let job = wait_terminal(&queue, &rec.id);

        assert_eq!(
            job.status,
            JobStatus::Completed,
            "message: {:?}",
            job.message
        );
        assert!(dest
            .join("Show")
            .join("Season 01")
            .join("Show - S01E01 [1080p].mkv")
            .is_file());
        assert!(dest
            .join("Show")
            .join("Season 01")
            .join("Show - S01E02 [1080p].mkv")
            .is_file());
        assert_eq!(
            job.output_dir.as_deref(),
            Some(dest.to_string_lossy().as_ref())
        );
        // Only the library folder remains under dest: no staging remnants.
        let entries: Vec<String> = fs::read_dir(&dest)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().to_string())
            .collect();
        assert_eq!(entries, vec!["Show".to_string()]);
    }

    #[test]
    fn failed_job_removes_part_files_staging_and_uploads() {
        let _lock = api_test_guard();
        let tmp = TempDir::new().unwrap();
        let dest = tmp.path().join("dest");
        fs::create_dir_all(&dest).unwrap();
        let config_dir = tmp.path().join("cfg");
        let uploads_dir = config_dir.join("temp_uploads");
        fs::create_dir_all(&uploads_dir).unwrap();
        let upload = uploads_dir.join("uploaded.mkv");
        fs::write(&upload, b"x").unwrap();

        let api = Api::new();
        api.set_module_override(
            "stream_manager",
            Some(Arc::new(|| -> Result<(), TaskError> {
                let _video = ask_directory("Select Video File or Folder to process")?;
                let out = ask_directory("Select OUTPUT Folder")?;
                fs::write(
                    Path::new(&out).join(".syncforge-part-deadbeef.mkv"),
                    b"partial",
                )?;
                fs::write(Path::new(&out).join("partial.mkv"), b"partial")?;
                Err(TaskError::Message("boom".to_string()))
            })),
        );

        let (tx, _rx) = broadcast::channel::<WebEvent>(64);
        let queue = JobQueue::new(config_dir.clone(), api.clone(), tx);
        let spec = JobSpec {
            module: "stream_manager".to_string(),
            video: dest.to_string_lossy().to_string(),
            dest_category: dest.to_string_lossy().to_string(),
            settings: json!({ "notify_on_finish": false }),
            uploads: vec![upload.to_string_lossy().to_string()],
            ..Default::default()
        };
        let rec = queue.enqueue(spec).unwrap();
        queue.spawn_worker();
        let job = wait_terminal(&queue, &rec.id);

        assert_eq!(job.status, JobStatus::Failed);
        assert_eq!(job.message.as_deref(), Some("boom"));
        assert!(!dest.join(format!(".syncforge-staging-{}", rec.id)).exists());
        assert!(find_part_files(&dest).is_empty());
        assert!(!upload.exists());
    }

    // --- bounds ------------------------------------------------------------------------

    #[test]
    fn logs_are_capped_at_max_lines_keeping_the_most_recent() {
        let _lock = api_test_guard();
        let h = harness();
        h.api.set_module_override(
            "stream_manager",
            Some(Arc::new(|| -> Result<(), TaskError> {
                for i in 0..600 {
                    log_line(&format!("line {}", i));
                }
                if let Some(task) = current_task() {
                    task.add_output(1);
                }
                Ok(())
            })),
        );
        let rec = h.queue.enqueue(base_spec("stream_manager")).unwrap();
        h.queue.spawn_worker();
        let job = wait_terminal(&h.queue, &rec.id);
        // The bounded history keeps the 500 most recent lines (the job also
        // accumulates the backend's launch/finish banner lines).
        assert_eq!(job.logs.len(), MAX_LOG_LINES);
        assert!(job.logs.contains(&"line 599".to_string()));
        assert!(!job.logs.contains(&"line 0".to_string()));
    }

    #[test]
    fn trim_history_evicts_oldest_terminal_jobs_only() {
        let mut jobs: Vec<JobRecord> = (0..60)
            .map(|i| {
                record(
                    &format!("j{}", i),
                    if i < 10 {
                        JobStatus::Running
                    } else {
                        JobStatus::Completed
                    },
                )
            })
            .collect();
        trim_history(&mut jobs);
        assert_eq!(jobs.len(), MAX_JOBS);
        // The 10 running jobs survive; the oldest completed ones were evicted.
        assert_eq!(
            jobs.iter()
                .filter(|j| j.status == JobStatus::Running)
                .count(),
            10
        );
        // j10..=j19 (oldest terminal) were evicted; running jobs and the
        // newest records survive.
        assert!(!jobs.iter().any(|j| j.id == "j10"));
        assert!(jobs.iter().any(|j| j.id == "j59"));
    }

    // --- edit_metadata through the queue -------------------------------------------------

    #[test]
    fn edit_metadata_job_applies_configured_metadata_edits() {
        let _lock = api_test_guard();
        let h = harness();

        h.api.set_module_override(
            "edit_metadata",
            Some(Arc::new(|| -> Result<(), TaskError> {
                let sel = ask_user(
                    "Select audio or subtitle tracks to edit metadata",
                    AskOptions {
                        tracks: vec![mkv_track(1, "audio", "jpn"), mkv_track(2, "audio", "eng")],
                        kind: "multiple".to_string(),
                        allow_empty: false,
                        allow_skip: true,
                        context: Some("Group 1/1 • 1 files".to_string()),
                        files: vec!["movie.mkv".to_string()],
                    },
                )?;
                if sel != "2" {
                    return Err(TaskError::Message(format!("unexpected selection: {}", sel)));
                }
                let meta = ask_user(
                    "Edit metadata for [ID: 2] AUDIO (ENG)",
                    AskOptions {
                        tracks: vec![],
                        kind: "metadata".to_string(),
                        allow_empty: true,
                        allow_skip: false,
                        context: Some("Group 1/1 • 1 files".to_string()),
                        files: vec!["movie.mkv".to_string()],
                    },
                )?;
                log_line(&format!("[test] metadata answer: {}", meta));
                if let Some(task) = current_task() {
                    task.add_output(1);
                }
                Ok(())
            })),
        );

        let mut sel = GroupTrackSelection::default();
        sel.keep = vec!["2".to_string()];
        sel.metadata_edits = vec![MetadataEditSpec {
            track_id: Some(2),
            language: Some("ita".to_string()),
            name: Some("Italiano".to_string()),
        }];
        let mut groups: HashMap<usize, GroupTrackSelection> = HashMap::new();
        groups.insert(0, sel);
        let spec = JobSpec {
            options: WebJobOptions {
                group_selections: groups,
                ..Default::default()
            },
            ..base_spec("edit_metadata")
        };

        let rec = h.queue.enqueue(spec).unwrap();
        h.queue.spawn_worker();
        let job = wait_terminal(&h.queue, &rec.id);
        assert_eq!(job.status, JobStatus::Completed);
        assert!(
            job.logs.contains(
                &"[test] metadata answer: {\"language\":\"ita\",\"name\":\"Italiano\"}".to_string()
            ),
            "{:?}",
            job.logs
        );
    }
}
