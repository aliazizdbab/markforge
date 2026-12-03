use crate::is_supported_extension;
use crate::pipeline::convert_file_to_markdown;
use crate::types::{
    BatchJobRequest, ConversionOptions, FileItemState, FileTaskStatus, JobState, JobStatusKind,
    OutputMode,
};
use chrono::Utc;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, RwLock};
use tokio::sync::Notify;
use walkdir::WalkDir;

struct JobControl {
    paused: AtomicBool,
    cancelled: AtomicBool,
    notify: Notify,
}

#[derive(Clone, Default)]
pub struct JobManager {
    jobs: Arc<RwLock<HashMap<String, JobState>>>,
    controls: Arc<RwLock<HashMap<String, Arc<JobControl>>>>,
}

impl JobManager {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn active_count(&self) -> usize {
        self.jobs
            .read()
            .map(|m| {
                m.values()
                    .filter(|j| {
                        matches!(
                            j.status,
                            JobStatusKind::Queued | JobStatusKind::Running | JobStatusKind::Paused
                        )
                    })
                    .count()
            })
            .unwrap_or(0)
    }

    pub fn get_job(&self, job_id: &str) -> Option<JobState> {
        self.jobs.read().ok()?.get(job_id).cloned()
    }

    pub fn list_jobs(&self) -> Vec<JobState> {
        self.jobs
            .read()
            .map(|m| m.values().cloned().collect())
            .unwrap_or_default()
    }

    pub fn control_job(&self, job_id: &str, action: &str) -> bool {
        let ctrl = {
            let Ok(guard) = self.controls.read() else {
                return false;
            };
            guard.get(job_id).cloned()
        };
        let Some(ctrl) = ctrl else {
            return false;
        };

        match action {
            "pause" => {
                ctrl.paused.store(true, Ordering::SeqCst);
                if let Ok(mut jobs) = self.jobs.write() {
                    if let Some(j) = jobs.get_mut(job_id) {
                        if j.status == JobStatusKind::Running {
                            j.status = JobStatusKind::Paused;
                        }
                    }
                }
                true
            }
            "resume" => {
                ctrl.paused.store(false, Ordering::SeqCst);
                if let Ok(mut jobs) = self.jobs.write() {
                    if let Some(j) = jobs.get_mut(job_id) {
                        if j.status == JobStatusKind::Paused {
                            j.status = JobStatusKind::Running;
                        }
                    }
                }
                ctrl.notify.notify_waiters();
                true
            }
            "cancel" => {
                ctrl.cancelled.store(true, Ordering::SeqCst);
                ctrl.paused.store(false, Ordering::SeqCst);
                ctrl.notify.notify_waiters();
                true
            }
            _ => false,
        }
    }

    pub fn start_batch_job(&self, req: BatchJobRequest) -> JobState {
        let job_id = uuid::Uuid::new_v4().to_string();
        let root_dir = req.folder.as_deref().map(PathBuf::from);
        let collected = collect_target_files(&req.files, root_dir.as_deref(), req.recursive, &req.options);

        let items: Vec<FileTaskStatus> = collected
            .iter()
            .map(|p| FileTaskStatus {
                source_path: p.to_string_lossy().to_string(),
                output_path: None,
                state: FileItemState::Pending,
                used_ocr: false,
                used_local_ai: false,
                error: None,
                duration_ms: 0,
            })
            .collect();

        let initial_state = JobState {
            job_id: job_id.clone(),
            status: JobStatusKind::Queued,
            total_files: items.len(),
            completed_files: 0,
            skipped_files: 0,
            failed_files: 0,
            current_file: None,
            merged_output_path: None,
            items,
            started_at: Utc::now().to_rfc3339(),
            finished_at: None,
            error: None,
        };

        let ctrl = Arc::new(JobControl {
            paused: AtomicBool::new(false),
            cancelled: AtomicBool::new(false),
            notify: Notify::new(),
        });

        if let Ok(mut jobs) = self.jobs.write() {
            jobs.insert(job_id.clone(), initial_state.clone());
        }
        if let Ok(mut ctrls) = self.controls.write() {
            ctrls.insert(job_id.clone(), ctrl.clone());
        }

        let manager = self.clone();
        let options = req.options.clone();
        let jid = job_id.clone();

        tokio::spawn(async move {
            manager
                .execute_job(jid, collected, root_dir, options, ctrl)
                .await;
        });

        initial_state
    }

    pub async fn run_batch_and_wait(&self, req: BatchJobRequest) -> JobState {
        let state = self.start_batch_job(req);
        let jid = state.job_id.clone();
        loop {
            if let Some(current) = self.get_job(&jid) {
                if matches!(
                    current.status,
                    JobStatusKind::Completed | JobStatusKind::Cancelled | JobStatusKind::Failed
                ) {
                    return current;
                }
            }
            tokio::time::sleep(std::time::Duration::from_millis(80)).await;
        }
    }

    async fn execute_job(
        &self,
        job_id: String,
        files: Vec<PathBuf>,
        root_dir: Option<PathBuf>,
        options: ConversionOptions,
        ctrl: Arc<JobControl>,
    ) {
        self.update_job(&job_id, |j| {
            j.status = JobStatusKind::Running;
        });

        let is_merged = options.output_mode == OutputMode::MergedKnowledgeBase;
        let mut merged_sections: Vec<(String, String, String)> = Vec::new();

        for (idx, path) in files.iter().enumerate() {
            if ctrl.cancelled.load(Ordering::SeqCst) {
                self.update_job(&job_id, |j| {
                    for item in j.items.iter_mut().skip(idx) {
                        item.state = FileItemState::Cancelled;
                    }
                    j.status = JobStatusKind::Cancelled;
                    j.current_file = None;
                    j.finished_at = Some(Utc::now().to_rfc3339());
                });
                return;
            }

            while ctrl.paused.load(Ordering::SeqCst) {
                if ctrl.cancelled.load(Ordering::SeqCst) {
                    break;
                }
                ctrl.notify.notified().await;
            }

            if ctrl.cancelled.load(Ordering::SeqCst) {
                continue;
            }

            self.update_job(&job_id, |j| {
                j.current_file = Some(path.to_string_lossy().to_string());
                if let Some(item) = j.items.get_mut(idx) {
                    item.state = FileItemState::Processing;
                }
            });

            let write_individual = !is_merged;
            match convert_file_to_markdown(path, root_dir.as_deref(), &options, write_individual)
                .await
            {
                Ok(res) => {
                    if is_merged {
                        let rel = root_dir
                            .as_deref()
                            .and_then(|r| path.strip_prefix(r).ok())
                            .map(|p| p.to_string_lossy().to_string())
                            .unwrap_or_else(|| path.to_string_lossy().to_string());
                        merged_sections.push((res.title.clone(), rel, res.markdown.clone()));
                    }

                    self.update_job(&job_id, |j| {
                        if res.skipped_unchanged {
                            j.skipped_files += 1;
                        } else {
                            j.completed_files += 1;
                        }
                        if let Some(item) = j.items.get_mut(idx) {
                            item.state = if res.skipped_unchanged {
                                FileItemState::Skipped
                            } else {
                                FileItemState::Done
                            };
                            item.output_path = res.output_path;
                            item.used_ocr = res.used_ocr;
                            item.used_local_ai = res.used_local_ai;
                            item.duration_ms = res.duration_ms;
                        }
                    });
                }
                Err(e) => {
                    self.update_job(&job_id, |j| {
                        j.failed_files += 1;
                        if let Some(item) = j.items.get_mut(idx) {
                            item.state = FileItemState::Failed;
                            item.error = Some(e.to_string());
                        }
                    });
                }
            }
        }

        let mut merged_path_out: Option<String> = None;
        let mut final_error: Option<String> = None;

        if is_merged && !merged_sections.is_empty() && !ctrl.cancelled.load(Ordering::SeqCst) {
            let base_out = options
                .output_dir
                .as_deref()
                .filter(|s| !s.trim().is_empty())
                .map(PathBuf::from)
                .or_else(|| root_dir.clone())
                .or_else(|| files.first().and_then(|p| p.parent().map(PathBuf::from)))
                .unwrap_or_else(std::env::temp_dir);

            let fname = if options.merged_filename.trim().is_empty() {
                "knowledge_base.md"
            } else {
                options.merged_filename.trim()
            };
            let target = base_out.join(fname);

            if let Some(parent) = target.parent() {
                let _ = std::fs::create_dir_all(parent);
            }

            let content = render_merged_knowledge_base(&merged_sections);
            match std::fs::write(&target, content) {
                Ok(_) => merged_path_out = Some(target.to_string_lossy().to_string()),
                Err(e) => final_error = Some(format!("Failed to write merged knowledge base: {}", e)),
            }
        }

        self.update_job(&job_id, |j| {
            j.current_file = None;
            j.merged_output_path = merged_path_out;
            j.finished_at = Some(Utc::now().to_rfc3339());
            if let Some(err) = final_error {
                j.error = Some(err);
                j.status = JobStatusKind::Failed;
            } else if ctrl.cancelled.load(Ordering::SeqCst) {
                j.status = JobStatusKind::Cancelled;
            } else {
                j.status = JobStatusKind::Completed;
            }
        });
    }

    fn update_job<F: FnOnce(&mut JobState)>(&self, job_id: &str, f: F) {
        if let Ok(mut guard) = self.jobs.write() {
            if let Some(job) = guard.get_mut(job_id) {
                f(job);
            }
        }
    }
}

pub fn collect_target_files(
    explicit_files: &[String],
    folder: Option<&Path>,
    recursive: bool,
    options: &ConversionOptions,
) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for f in explicit_files {
        let p = PathBuf::from(f);
        if p.is_file() {
            if let Some(ext) = p.extension().and_then(|s| s.to_str()) {
                if is_supported_extension(ext) {
                    out.push(p);
                }
            }
        }
    }

    let out_dir_canon = options
        .output_dir
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .and_then(|s| std::fs::canonicalize(s).ok());

    if let Some(dir) = folder {
        if dir.is_dir() {
            let max_depth = if recursive { usize::MAX } else { 1 };
            let walker = WalkDir::new(dir)
                .max_depth(max_depth)
                .follow_links(false)
                .into_iter()
                .filter_entry(|entry| {
                    let name = entry.file_name().to_string_lossy();
                    if entry.depth() > 0 && (name.starts_with('.') || name == "assets" || name == "markforge_output") {
                        return false;
                    }
                    if let Some(ref out_c) = out_dir_canon {
                        if let Ok(ec) = std::fs::canonicalize(entry.path()) {
                            if &ec == out_c && entry.depth() > 0 {
                                return false;
                            }
                        }
                    }
                    true
                });

            for entry in walker.flatten() {
                if entry.file_type().is_file() {
                    let p = entry.path();
                    if let Some(ext) = p.extension().and_then(|s| s.to_str()) {
                        if is_supported_extension(ext) && !out.contains(&p.to_path_buf()) {
                            out.push(p.to_path_buf());
                        }
                    }
                }
            }
        }
    }

    out.sort();
    out
}

fn render_merged_knowledge_base(sections: &[(String, String, String)]) -> String {
    let mut out = String::new();
    out.push_str(&format!(
        "---\ntitle: \"MarkForge Knowledge Base\"\ngenerated_at: \"{}\"\ndocuments: {}\n---\n\n",
        Utc::now().to_rfc3339(),
        sections.len()
    ));
    out.push_str("# MarkForge Knowledge Base\n\n## Table of Contents\n\n");
    for (idx, (title, rel, _)) in sections.iter().enumerate() {
        out.push_str(&format!("{}. **{}** (`{}`)\n", idx + 1, title, rel));
    }
    out.push_str("\n---\n\n");

    for (idx, (title, rel, body)) in sections.iter().enumerate() {
        out.push_str(&format!(
            "<!-- Document {}: {} -->\n## {}. {} (`{}`)\n\n",
            idx + 1,
            rel,
            idx + 1,
            title,
            rel
        ));
        // Strip individual YAML frontmatter if present to keep merged file clean
        let stripped = strip_leading_frontmatter(body);
        out.push_str(stripped.trim());
        out.push_str("\n\n---\n\n");
    }

    out
}

fn strip_leading_frontmatter(md: &str) -> &str {
    if !md.starts_with("---\n") && !md.starts_with("---\r\n") {
        return md;
    }
    if let Some(pos) = md[4..].find("\n---") {
        let after = 4 + pos + 4;
        return md[after..].trim_start();
    }
    md
}
