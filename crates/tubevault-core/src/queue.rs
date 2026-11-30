use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use chrono::Utc;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::{Child, Command};
use tokio::sync::{mpsc, oneshot};
use tokio::task::JoinSet;
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

use crate::db::now;
use crate::error::{CoreError, CoreResult};
use crate::media_tools::{
    convert_to_wkwebview_mp4, generate_frame_thumbnail, probe_media, wkwebview_conversion_plan,
    ConversionPlan,
};
use crate::models::*;
use crate::paths::{
    app_thumbnails_dir, build_managed_relative_path, make_unique_path, move_file,
    tmp_download_dir,
};
use crate::ytdlp::{
    cookie_args, extract_youtube_id, js_runtime_args_for_path, parse_progress_line,
    validate_http_url,
};
use crate::CoreRuntime;

const PROGRESS_TEMPLATE: &str = "download:TVPROG|%(progress.status)s|%(progress.downloaded_bytes)s|%(progress.total_bytes)s|%(progress.total_bytes_estimate)s|%(progress.speed)s|%(progress.eta)s";
const RETRY_BASE_DELAY_SECS: u64 = 5;
/// Steady-state retry interval. Long enough to stay power-friendly during a longer outage.
const RETRY_MAX_DELAY_SECS: u64 = 600;

/// Markers in the combined tool output that identify errors worth retrying.
const TRANSIENT_ERROR_MARKERS: &[&str] = &[
    "failed to resolve",
    "nodename nor servname",
    "temporary failure in name resolution",
    "name or service not known",
    "network is unreachable",
    "no route to host",
    "connection reset",
    "connection aborted",
    "connection refused",
    "connection timed out",
    "read timed out",
    "timed out",
    "timeout",
    "incompleteread",
    "incomplete read",
    "eof occurred",
    "remote end closed",
    "unable to download",
    "unable to connect",
    "giving up after",
    "http error 5",
    "http error 429",
    "getaddrinfo",
    "urlopen error",
    "ssl",
];

/// Errors that cannot be fixed by waiting and retrying, so the job fails immediately.
const PERMANENT_ERROR_MARKERS: &[&str] = &[
    "video unavailable",
    "this video is not available",
    "private video",
    "members-only",
    "join this channel",
    "sign in to confirm",
    "requested format is not available",
    "unsupported url",
    "is not a valid url",
    "ffmpeg not found",
    "postprocessing:",
    "no space left",
    "permission denied",
];

#[derive(Debug, Clone, Copy)]
struct ProgressSeed {
    pct: f64,
    downloaded: u64,
    total: Option<u64>,
}

#[derive(Clone)]
pub struct DownloadQueue {
    command_tx: mpsc::UnboundedSender<QueueCommand>,
    runtime: CoreRuntime,
}

struct CancellationHandle {
    token: CancellationToken,
    action: Arc<AtomicU8>,
}

enum QueueCommand {
    Enqueue(String),
    Pause(String, PauseReason, oneshot::Sender<CoreResult<()>>),
    NetworkChanged(NetworkStatus, oneshot::Sender<CoreResult<()>>),
    RetryDue(String, String),
    Cancel(String, oneshot::Sender<CoreResult<()>>),
}

impl DownloadQueue {
    pub(crate) fn new(runtime: CoreRuntime) -> Self {
        let (command_tx, command_rx) = mpsc::unbounded_channel();
        let dispatcher_runtime = runtime.clone();
        let retry_command_tx = command_tx.clone();
        tokio::spawn(async move {
            dispatcher(dispatcher_runtime, command_rx, retry_command_tx).await;
        });
        Self { command_tx, runtime }
    }

    pub async fn start_download(&self, req: StartDownloadRequest) -> CoreResult<DownloadJob> {
        let validated_url = validate_http_url(&req.url)?;
        if req.format_selector.trim().is_empty() {
            return Err(CoreError::InvalidInput(
                "Formatwahl darf nicht leer sein".into(),
            ));
        }
        let settings = self.runtime.settings().await;
        let id = Uuid::new_v4().to_string();
        let temp_dir = tmp_download_dir(Path::new(&settings.library_dir), &id);
        tokio::fs::create_dir_all(&temp_dir).await?;
        let thumbnails_dir = app_thumbnails_dir(&self.runtime.app_data_dir);
        tokio::fs::create_dir_all(&thumbnails_dir).await?;
        let mut local_thumbnail_path = None;
        // Deferred probing must not make putting a URL into the persistent queue depend on the network.
        if !req.allow_deferred_probe {
            if let Some(thumbnail_url) = req.thumbnail_url.as_deref() {
                let destination = thumbnails_dir.join(format!("{}.jpg", id));
                if crate::media_tools::download_thumbnail(thumbnail_url, &destination)
                    .await
                    .is_ok()
                {
                    local_thumbnail_path = Some(destination.to_string_lossy().into_owned());
                }
            }
        }
        let timestamp = now();
        let job = DownloadJob {
            id: id.clone(),
            youtube_id: req.youtube_id.or_else(|| extract_youtube_id(validated_url.as_str())),
            title: req.title.unwrap_or_else(|| "YouTube-Video".into()),
            channel: req.channel.unwrap_or_else(|| "_Importiert".into()),
            url: validated_url.to_string(),
            local_thumbnail_path,
            thumbnail_url: req.thumbnail_url,
            format_selector: req.format_selector,
            quality_label: req.quality_label,
            media_type: req.media_type,
            keep_original_codec: req.keep_original_codec,
            include_sponsorblock: settings.sponsorblock_enabled,
            needs_transcode: req.needs_transcode,
            temp_dir: temp_dir.to_string_lossy().into_owned(),
            status: DownloadStatus::Queued,
            progress_pct: 0.0,
            speed_bytes_per_sec: None,
            eta_sec: None,
            downloaded_bytes: 0,
            total_bytes: None,
            error_message: None,
            video_id: None,
            chapters: req.chapters,
            collection_ids: req.collection_ids,
            pause_reason: None,
            manual_override: false,
            retry_count: 0,
            next_retry_at: None,
            created_at: timestamp.clone(),
            updated_at: timestamp,
        };
        self.runtime.db.insert_download(&job)?;
        self.enqueue(job.id.clone())?;
        self.emit_job(&job.id).await?;
        self.runtime.job(&job.id).await
    }

    pub fn enqueue(&self, id: String) -> CoreResult<()> {
        self.command_tx
            .send(QueueCommand::Enqueue(id))
            .map_err(|_| CoreError::ExternalTool("Download-Warteschlange ist beendet".into()))
    }

    pub async fn pause_download(&self, id: &str) -> CoreResult<DownloadJob> {
        let (response_tx, response_rx) = oneshot::channel();
        self.command_tx
            .send(QueueCommand::Pause(id.into(), PauseReason::Manual, response_tx))
            .map_err(|_| CoreError::ExternalTool("Download-Warteschlange ist beendet".into()))?;
        response_rx
            .await
            .map_err(|_| CoreError::ExternalTool("Download-Warteschlange antwortet nicht".into()))??;
        self.runtime.job(id).await
    }

    pub async fn resume_download(&self, id: &str) -> CoreResult<DownloadJob> {
        let job = self.runtime.job(id).await?;
        if matches!(job.status, DownloadStatus::Completed | DownloadStatus::Downloading | DownloadStatus::Processing) {
            return Err(CoreError::InvalidInput(
                "Dieser Download kann nicht fortgesetzt werden".into(),
            ));
        }
        tokio::fs::create_dir_all(&job.temp_dir).await?;
        self.runtime.db.update_download_pause(id, DownloadStatus::Queued, None, None)?;
        self.runtime.db.update_download_retry(id, job.retry_count, None)?;
        self.enqueue(id.into())?;
        self.emit_job(id).await
    }

    pub async fn cancel_download(&self, id: &str) -> CoreResult<()> {
        let (response_tx, response_rx) = oneshot::channel();
        self.command_tx
            .send(QueueCommand::Cancel(id.into(), response_tx))
            .map_err(|_| CoreError::ExternalTool("Download-Warteschlange ist beendet".into()))?;
        response_rx
            .await
            .map_err(|_| CoreError::ExternalTool("Download-Warteschlange antwortet nicht".into()))?
    }

    pub async fn retry_download(&self, id: &str) -> CoreResult<DownloadJob> {
        let job = self.runtime.job(id).await?;
        if !matches!(
            job.status,
            DownloadStatus::Failed | DownloadStatus::Cancelled | DownloadStatus::Paused
        ) {
            return Err(CoreError::InvalidInput(
                "Nur fehlgeschlagene, abgebrochene oder pausierte Downloads können neu gestartet werden".into(),
            ));
        }
        // Keep the work folder: `yt-dlp --continue` resumes the existing `.part` files,
        // so a retry never starts the download from zero.
        tokio::fs::create_dir_all(&job.temp_dir).await?;
        self.runtime.db.update_download_pause(id, DownloadStatus::Queued, None, None)?;
        self.runtime.db.update_download_retry(id, 0, None)?;
        self.enqueue(id.into())?;
        self.emit_job(id).await
    }

    pub async fn resume_pending_downloads_on_startup(&self) -> CoreResult<usize> {
        let (base_url, token) = self.runtime.urls().await;
        let pending = self.runtime.db.pending_downloads(&base_url, &token)?;
        let mut count = 0;
        for job in pending {
            if tokio::fs::create_dir_all(&job.temp_dir).await.is_err() {
                continue;
            }
            self.runtime
                .db
                .update_status(&job.id, DownloadStatus::Queued, None, None)?;
            self.enqueue(job.id.clone())?;
            self.emit_job(&job.id).await?;
            count += 1;
        }
        Ok(count)
    }

    /// Permit a single job to run in the current network despite its download policy.
    /// The exception remains attached to this job and never changes global policy.
    pub async fn override_download_network(&self, id: &str) -> CoreResult<DownloadJob> {
        let job = self.runtime.job(id).await?;
        if matches!(job.status, DownloadStatus::Completed | DownloadStatus::Cancelled) {
            return Err(CoreError::InvalidInput(
                "Dieser Download kann nicht fortgesetzt werden".into(),
            ));
        }
        self.runtime.db.update_download_manual_override(id, true)?;
        tokio::fs::create_dir_all(&job.temp_dir).await?;
        if job.status == DownloadStatus::Paused {
            self.runtime.db.update_download_pause(id, DownloadStatus::Queued, None, None)?;
            self.runtime.db.update_download_retry(id, job.retry_count, None)?;
        }
        self.enqueue(id.into())?;
        self.emit_job(id).await
    }

    /// Resume all network-paused, backoff-paused, manually paused and failed jobs without deleting partial data.
    pub async fn resume_all_downloads(&self) -> CoreResult<usize> {
        let (base_url, token) = self.runtime.urls().await;
        let jobs = self.runtime.db.list_downloads(&base_url, &token)?;
        let mut count = 0;
        for job in jobs {
            if !matches!(job.status, DownloadStatus::Paused | DownloadStatus::Failed) {
                continue;
            }
            tokio::fs::create_dir_all(&job.temp_dir).await?;
            self.runtime.db.update_download_pause(
                &job.id,
                DownloadStatus::Queued,
                None,
                None,
            )?;
            self.runtime.db.update_download_retry(&job.id, job.retry_count, None)?;
            self.enqueue(job.id.clone())?;
            self.emit_job(&job.id).await?;
            count += 1;
        }
        Ok(count)
    }

    pub async fn on_network_status_changed(&self, status: &NetworkStatus) -> CoreResult<()> {
        self.runtime.set_network_status(status.clone());
        let (response_tx, response_rx) = oneshot::channel();
        self.command_tx
            .send(QueueCommand::NetworkChanged(status.clone(), response_tx))
            .map_err(|_| CoreError::ExternalTool("Download-Warteschlange ist beendet".into()))?;
        response_rx
            .await
            .map_err(|_| CoreError::ExternalTool("Download-Warteschlange antwortet nicht".into()))?
    }

    pub async fn clear_finished_downloads(&self) -> CoreResult<u64> {
        let (base_url, token) = self.runtime.urls().await;
        let finished: Vec<_> = self
            .runtime
            .db
            .list_downloads(&base_url, &token)?
            .into_iter()
            .filter(|job| matches!(job.status, DownloadStatus::Completed | DownloadStatus::Cancelled))
            .collect();
        for job in &finished {
            cleanup_job_files(job).await;
        }
        self.runtime.db.clear_finished()
    }

    async fn emit_job(&self, id: &str) -> CoreResult<DownloadJob> {
        let job = self.runtime.job(id).await?;
        self.runtime.emit(CoreEvent::DownloadStatus(DownloadStatusEvent { job: job.clone() }));
        Ok(job)
    }
}

async fn dispatcher(
    runtime: CoreRuntime,
    mut command_rx: mpsc::UnboundedReceiver<QueueCommand>,
    command_tx: mpsc::UnboundedSender<QueueCommand>,
) {
    let mut active: HashMap<String, CancellationHandle> = HashMap::new();
    let mut pending: VecDeque<String> = VecDeque::new();
    let mut workers: JoinSet<String> = JoinSet::new();
    loop {
        let limit = runtime.settings().await.max_concurrent_downloads.max(1) as usize;
        while active.values().filter(|handle| !handle.token.is_cancelled()).count() < limit {
            let Some(id) = pending.pop_front() else { break };
            if let Some(handle) = active.get(&id) {
                if !handle.token.is_cancelled() {
                    continue;
                }
                // Keep canceled work pending until its worker has been reaped.
                pending.push_front(id);
                break;
            }
            let job = match runtime.job(&id).await {
                Ok(job) => job,
                Err(error) => {
                    tracing::warn!(%error, %id, "Persistierter Download kann nicht gelesen werden");
                    continue;
                }
            };
            if !matches!(job.status, DownloadStatus::Queued | DownloadStatus::Probing | DownloadStatus::Downloading | DownloadStatus::Processing) {
                continue;
            }
            if !network_allows_downloads(&runtime, &job) {
                if let Err(error) = pause_job(
                    &runtime,
                    &id,
                    &active,
                    if runtime.network_status().is_some_and(|status| !status.is_online) {
                        PauseReason::Offline
                    } else {
                        PauseReason::NetworkBlocked
                    },
                ).await {
                    tracing::warn!(%error, %id, "Netzwerkpause konnte nicht gespeichert werden");
                }
                continue;
            }
            let token = CancellationToken::new();
            let action = Arc::new(AtomicU8::new(0));
            active.insert(
                id.clone(),
                CancellationHandle { token: token.clone(), action: action.clone() },
            );
            let worker_runtime = runtime.clone();
            let worker_command_tx = command_tx.clone();
            workers.spawn(async move {
                run_download(worker_runtime, job, token, action, worker_command_tx).await;
                id
            });
        }
        if active.is_empty() {
            let Some(command) = command_rx.recv().await else { break };
            handle_command(&runtime, command, &active, &mut pending).await;
            continue;
        }
        tokio::select! {
            command = command_rx.recv() => {
                let Some(command) = command else { break };
                handle_command(&runtime, command, &active, &mut pending).await;
            }
            result = workers.join_next() => {
                match result {
                    Some(Ok(id)) => { active.remove(&id); }
                    Some(Err(error)) => {
                        tracing::error!(%error, "Download-Worker unerwartet beendet");
                        // Panic paths are rare; completed jobs are reconciled on the next startup.
                        active.retain(|_, handle| !handle.token.is_cancelled());
                    }
                    None => {}
                }
            }
        }
    }
}

async fn handle_command(
    runtime: &CoreRuntime,
    command: QueueCommand,
    active: &HashMap<String, CancellationHandle>,
    pending: &mut VecDeque<String>,
) {
    match command {
        QueueCommand::Enqueue(id) => {
            let active_and_running = active.get(&id).is_some_and(|handle| !handle.token.is_cancelled());
            if !active_and_running && !pending.contains(&id) {
                pending.push_back(id);
            }
        }
        QueueCommand::Pause(id, reason, response) => {
            pending.retain(|pending_id| pending_id != &id);
            let result = pause_job(runtime, &id, active, reason).await;
            let _ = response.send(result);
        }
        QueueCommand::NetworkChanged(status, response) => {
            let result = handle_network_changed(runtime, &status, active, pending).await;
            let _ = response.send(result);
        }
        QueueCommand::RetryDue(id, expected_retry_at) => {
            handle_retry_due(runtime, &id, &expected_retry_at, active, pending).await;
        }
        QueueCommand::Cancel(id, response) => {
            pending.retain(|pending_id| pending_id != &id);
            let result = cancel_job(runtime, &id, active).await;
            let _ = response.send(result);
        }
    }
}

async fn handle_network_changed(
    runtime: &CoreRuntime,
    status: &NetworkStatus,
    active: &HashMap<String, CancellationHandle>,
    pending: &mut VecDeque<String>,
) -> CoreResult<()> {
    runtime.set_network_status(status.clone());
    let (base_url, token) = runtime.urls().await;
    let jobs = runtime.db.list_downloads(&base_url, &token)?;
    if !status.downloads_allowed {
        let reason = network_pause_reason(status);
        let mut pausable = Vec::new();
        for job in &jobs {
            if job.manual_override
                || !matches!(
                    job.status,
                    DownloadStatus::Queued | DownloadStatus::Probing | DownloadStatus::Downloading | DownloadStatus::Processing
                )
            {
                continue;
            }
            pausable.push(job.id.clone());
            if let Err(error) = pause_job(runtime, &job.id, active, reason).await {
                tracing::warn!(%error, job_id = %job.id, "Netzwerkpause konnte nicht angewendet werden");
            }
        }
        pending.retain(|id| !pausable.iter().any(|paused| paused == id));
        return Ok(());
    }

    // A network transition only resumes work explicitly held back by network state.
    // Manual pauses and error backoff retain their own independent scheduling.
    for job in jobs {
        let queued = job.status == DownloadStatus::Queued;
        let network_paused = job.status == DownloadStatus::Paused
            && matches!(job.pause_reason, Some(PauseReason::NetworkBlocked) | Some(PauseReason::Offline));
        if !queued && !network_paused {
            continue;
        }
        if network_paused {
            runtime.db.update_download_pause(&job.id, DownloadStatus::Queued, None, None)?;
            runtime.db.update_download_retry(&job.id, job.retry_count, None)?;
            if let Err(error) = emit_status(runtime, &job.id).await {
                tracing::warn!(%error, job_id = %job.id, "Status konnte nicht gesendet werden");
            }
        }
        if !pending.contains(&job.id) {
            pending.push_back(job.id.clone());
        }
    }
    Ok(())
}

fn network_allows_downloads(runtime: &CoreRuntime, job: &DownloadJob) -> bool {
    job.manual_override
        || runtime.network_status().is_none_or(|status| status.downloads_allowed)
}

fn network_pause_reason(status: &NetworkStatus) -> PauseReason {
    if status.is_online {
        PauseReason::NetworkBlocked
    } else {
        PauseReason::Offline
    }
}

async fn handle_retry_due(
    runtime: &CoreRuntime,
    id: &str,
    expected_retry_at: &str,
    active: &HashMap<String, CancellationHandle>,
    pending: &mut VecDeque<String>,
) {
    let job = match runtime.job(id).await {
        Ok(job) => job,
        Err(error) => {
            tracing::warn!(%error, %id, "Wiederholung kann nicht gelesen werden");
            return;
        }
    };
    if job.status != DownloadStatus::Paused
        || job.pause_reason != Some(PauseReason::ErrorBackoff)
        || job.next_retry_at.as_deref() != Some(expected_retry_at)
        || active.get(id).is_some_and(|handle| !handle.token.is_cancelled())
    {
        return;
    }
    let retry_count = job.retry_count;
    if !network_allows_downloads(runtime, &job) {
        let status = runtime.network_status();
        let reason = status.as_ref().map_or(PauseReason::NetworkBlocked, network_pause_reason);
        if let Err(error) = pause_job(runtime, id, active, reason).await {
            tracing::warn!(%error, %id, "Netzwerkpause konnte nicht gespeichert werden");
        }
        pending.retain(|pending_id| pending_id != id);
        return;
    }
    if let Err(error) = runtime.db.update_download_pause(id, DownloadStatus::Queued, None, None) {
        tracing::warn!(%error, %id, "Wiederholung kann nicht gestartet werden");
        return;
    }
    if let Err(error) = runtime.db.update_download_retry(id, retry_count, None) {
        tracing::warn!(%error, %id, "Wiederholungsstatus kann nicht gespeichert werden");
        return;
    }
    if let Err(error) = emit_status(runtime, id).await {
        tracing::warn!(%error, %id, "Status konnte nicht gesendet werden");
    }
    if !pending.iter().any(|pending_id| pending_id == id) {
        pending.push_back(id.into());
    }
}

async fn pause_job(
    runtime: &CoreRuntime,
    id: &str,
    active: &HashMap<String, CancellationHandle>,
    reason: PauseReason,
) -> CoreResult<()> {
    let job = runtime.job(id).await?;
    let can_convert_scheduled_retry = job.status == DownloadStatus::Paused
        && job.pause_reason == Some(PauseReason::ErrorBackoff)
        && matches!(reason, PauseReason::NetworkBlocked | PauseReason::Offline);
    if matches!(job.status, DownloadStatus::Completed | DownloadStatus::Cancelled | DownloadStatus::Failed)
        || (job.status == DownloadStatus::Paused && !can_convert_scheduled_retry)
    {
        return Err(CoreError::InvalidInput("Dieser Download ist nicht aktiv".into()));
    }
    if let Some(handle) = active.get(id) {
        handle.action.store(1, Ordering::SeqCst);
        handle.token.cancel();
    }
    runtime.db.update_download_pause(id, DownloadStatus::Paused, Some(reason), None)?;
    runtime.db.update_download_retry(id, job.retry_count, None)?;
    emit_status(runtime, id).await
}

async fn cancel_job(
    runtime: &CoreRuntime,
    id: &str,
    active: &HashMap<String, CancellationHandle>,
) -> CoreResult<()> {
    let job = runtime.job(id).await?;
    if job.status == DownloadStatus::Completed {
        return Err(CoreError::InvalidInput("Abgeschlossene Downloads können nicht abgebrochen werden".into()));
    }
    if let Some(handle) = active.get(id) {
        handle.action.store(2, Ordering::SeqCst);
        handle.token.cancel();
    }
    cleanup_job_files(&job).await;
    runtime.db.update_status(id, DownloadStatus::Cancelled, None, None)?;
    emit_status(runtime, id).await
}

async fn emit_status(runtime: &CoreRuntime, id: &str) -> CoreResult<()> {
    let job = runtime.job(id).await?;
    runtime.emit(CoreEvent::DownloadStatus(DownloadStatusEvent { job }));
    Ok(())
}

async fn set_status(runtime: &CoreRuntime, id: &str, status: DownloadStatus, error: Option<&str>) -> CoreResult<()> {
    runtime.db.update_download_pause(id, status, None, error)?;
    emit_status(runtime, id).await
}

async fn run_download(
    runtime: CoreRuntime,
    job: DownloadJob,
    cancellation: CancellationToken,
    action: Arc<AtomicU8>,
    command_tx: mpsc::UnboundedSender<QueueCommand>,
) {
    let result = execute_download(&runtime, &job, &cancellation).await;
    if cancellation.is_cancelled() || action.load(Ordering::SeqCst) != 0 {
        return;
    }
    match result {
        Ok(video_id) => {
            if let Err(error) = finish_job(&runtime, &job, &video_id).await {
                tracing::error!(%error, job_id = %job.id, "Download kann nicht abgeschlossen werden");
            }
        }
        Err(error) => {
            tracing::warn!(%error, job_id = %job.id, "Download fehlgeschlagen");
            let message = error.to_string();
            if is_temporary_error(&error) {
                schedule_retry(&runtime, &job.id, &message, command_tx).await;
            } else if let Err(status_error) = set_status(
                &runtime,
                &job.id,
                DownloadStatus::Failed,
                Some(&message),
            )
            .await
            {
                tracing::error!(%status_error, job_id = %job.id, "Fehlerstatus kann nicht gespeichert werden");
            }
        }
    }
}

fn is_temporary_error(error: &CoreError) -> bool {
    if !matches!(error, CoreError::ExternalTool(_) | CoreError::Network(_) | CoreError::Io(_)) {
        return false;
    }
    let message = error.to_string().to_ascii_lowercase();
    if TRANSIENT_ERROR_MARKERS.iter().any(|marker| message.contains(marker)) {
        return true;
    }
    // Unknown errors are retried: a false retry only costs a backoff, a false failure loses the download.
    !PERMANENT_ERROR_MARKERS.iter().any(|marker| message.contains(marker))
}

async fn schedule_retry(
    runtime: &CoreRuntime,
    id: &str,
    error_message: &str,
    command_tx: mpsc::UnboundedSender<QueueCommand>,
) {
    let current = match runtime.job(id).await {
        Ok(job) => job,
        Err(error) => {
            tracing::warn!(%error, %id, "Fehlerstatus kann nicht gelesen werden");
            return;
        }
    };
    // A concurrent manual pause, cancellation or network pause wins over automatic backoff.
    if matches!(current.status, DownloadStatus::Paused | DownloadStatus::Cancelled | DownloadStatus::Failed) {
        return;
    }
    let retry_count = current.retry_count.saturating_add(1);
    let delay = retry_delay(current.retry_count);
    let chrono_delay = chrono::Duration::from_std(delay).unwrap_or_else(|_| chrono::Duration::seconds(RETRY_MAX_DELAY_SECS as i64));
    let next_retry_at = (Utc::now() + chrono_delay).to_rfc3339();
    if let Err(error) = runtime.db.update_download_pause(
        id,
        DownloadStatus::Paused,
        Some(PauseReason::ErrorBackoff),
        Some(error_message),
    ) {
        tracing::error!(%error, %id, "Backoff-Status kann nicht gespeichert werden");
        return;
    }
    if let Err(error) = runtime.db.update_download_retry(id, retry_count, Some(&next_retry_at)) {
        tracing::error!(%error, %id, "Backoff-Zeitpunkt kann nicht gespeichert werden");
        return;
    }
    if let Err(error) = emit_status(runtime, id).await {
        tracing::warn!(%error, %id, "Backoff-Status kann nicht gesendet werden");
    }
    let retry_tx = command_tx.clone();
    let retry_id = id.to_string();
    tokio::spawn(async move {
        tokio::time::sleep(delay).await;
        if retry_tx.send(QueueCommand::RetryDue(retry_id, next_retry_at)).is_err() {
            tracing::warn!("Download-Warteschlange ist beendet; Wiederholung kann nicht eingereiht werden");
        }
    });
}

/// Exponential backoff with a bounded delay; `retry_count` is the number of failures before this retry.
fn retry_delay(retry_count: u32) -> Duration {
    let factor = 2u64.saturating_pow(retry_count.min(16));
    Duration::from_secs(RETRY_BASE_DELAY_SECS.saturating_mul(factor).min(RETRY_MAX_DELAY_SECS))
}


async fn execute_download(
    runtime: &CoreRuntime,
    job: &DownloadJob,
    cancellation: &CancellationToken,
) -> CoreResult<String> {
    set_status(runtime, &job.id, DownloadStatus::Probing, None).await?;
    let validated_url = validate_http_url(&job.url)?;
    let settings = runtime.settings().await;
    set_status(runtime, &job.id, DownloadStatus::Downloading, None).await?;
    // Seed the live progress with the persisted values so a resumed attempt never jumps backwards.
    let latest = runtime.job(&job.id).await.unwrap_or_else(|_| job.clone());
    let progress_seed = ProgressSeed {
        pct: latest.progress_pct,
        downloaded: latest.downloaded_bytes,
        total: latest.total_bytes,
    };
    let mut final_path = run_ytdlp(runtime, job, validated_url.as_str(), &settings, cancellation, progress_seed).await?;
    if cancellation.is_cancelled() {
        return Err(CoreError::InvalidInput("Download wurde unterbrochen".into()));
    }
    let temp_root = tokio::fs::canonicalize(&job.temp_dir).await?;
    if !final_path.is_absolute() {
        final_path = Path::new(&job.temp_dir).join(final_path);
    }
    let valid_inside_temp = tokio::fs::canonicalize(&final_path)
        .await
        .ok()
        .filter(|resolved| resolved.starts_with(&temp_root) && resolved.is_file());
    final_path = match valid_inside_temp {
        Some(resolved) => resolved,
        None => find_downloaded_media(&temp_root).await?,
    };
    let ffprobe_path = settings.ffprobe_path.clone();
    let probe_path = final_path.clone();
    let mut probe = tokio::task::spawn_blocking(move || {
        probe_media(&ffprobe_path, &probe_path)
    })
    .await
    .map_err(|error| CoreError::ExternalTool(error.to_string()))??;
    let extension = final_path
        .extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or("mp4")
        .to_string();
    // The probe of the real file decides (ADR-0004); the preset estimate is only a hint for the UI.
    let plan = if job.keep_original_codec || job.media_type != MediaType::Video {
        ConversionPlan::None
    } else {
        wkwebview_conversion_plan(
            probe.video_codec.as_deref(),
            probe.audio_codec.as_deref(),
            &extension,
        )
    };
    if plan != ConversionPlan::None {
        set_status(runtime, &job.id, DownloadStatus::Processing, None).await?;
        let output = Path::new(&job.temp_dir).join("tubevault-transcoded.mp4");
        let input = final_path.clone();
        let ffmpeg = settings.ffmpeg_path.clone();
        let output_clone = output.clone();
        let high_resolution = probe.height.unwrap_or(0) > 1080;
        let video_codec = probe.video_codec.clone();
        let duration_sec = Some(probe.duration_sec).filter(|d| *d > 0.0);
        tokio::task::spawn_blocking(move || {
            convert_to_wkwebview_mp4(
                &ffmpeg,
                &input,
                &output_clone,
                plan,
                video_codec.as_deref(),
                high_resolution,
                duration_sec,
                &|_| {},
            )
        })
        .await
        .map_err(|error| CoreError::ExternalTool(error.to_string()))??;
        let _ = tokio::fs::remove_file(&final_path).await;
        final_path = output;
        let ffprobe_path = settings.ffprobe_path.clone();
        let probe_path = final_path.clone();
        probe = tokio::task::spawn_blocking(move || probe_media(&ffprobe_path, &probe_path))
            .await
            .map_err(|error| CoreError::ExternalTool(error.to_string()))??;
    }
    if cancellation.is_cancelled() {
        return Err(CoreError::InvalidInput("Download wurde unterbrochen".into()));
    }
    let extension = final_path
        .extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or("mp4");
    let relative = build_managed_relative_path(
        &job.channel,
        &job.title,
        job.youtube_id.as_deref(),
        &job.quality_label,
        extension,
    );
    let destination = make_unique_path(&Path::new(&settings.library_dir).join(&relative));
    let source_for_move = final_path.clone();
    let destination_for_move = destination.clone();
    tokio::task::spawn_blocking(move || move_file(&source_for_move, &destination_for_move))
        .await
        .map_err(|error| CoreError::ExternalTool(error.to_string()))??;
    let stored_path = destination
        .strip_prefix(&settings.library_dir)
        .map_err(|_| CoreError::InvalidInput("Ziel liegt außerhalb der Mediathek".into()))?
        .to_string_lossy()
        .into_owned();
    let video_id = Uuid::new_v4().to_string();
    let thumbnails_dir = app_thumbnails_dir(&runtime.app_data_dir);
    tokio::fs::create_dir_all(&thumbnails_dir).await?;
    let thumbnail = thumbnails_dir.join(format!("{}.jpg", video_id));
    let mut thumbnail_path = None;
    if let Some(local_thumbnail) = job.local_thumbnail_path.as_deref() {
        if Path::new(local_thumbnail).is_file() && tokio::fs::copy(local_thumbnail, &thumbnail).await.is_ok() {
            thumbnail_path = Some(thumbnail.to_string_lossy().into_owned());
        }
    }
    if thumbnail_path.is_none() && job.media_type == MediaType::Video {
        let thumbnail_clone = thumbnail.clone();
        let media_path = destination.clone();
        let ffmpeg = settings.ffmpeg_path.clone();
        if tokio::task::spawn_blocking(move || {
            generate_frame_thumbnail(&ffmpeg, &media_path, &thumbnail_clone)
        })
        .await
        .is_ok_and(|result| result.is_ok())
        {
            thumbnail_path = Some(thumbnail.to_string_lossy().into_owned());
        }
    }
    let video = Video {
        id: video_id.clone(),
        youtube_id: job.youtube_id.clone(),
        source_url: Some(job.url.clone()),
        title: job.title.clone(),
        channel: job.channel.clone(),
        description: String::new(),
        duration_sec: probe.duration_sec,
        file_path: stored_path,
        resolved_path: String::new(),
        file_exists: true,
        is_managed_file: true,
        file_size_bytes: probe.file_size_bytes,
        width: probe.width,
        height: probe.height,
        fps: probe.fps,
        video_codec: probe.video_codec,
        audio_codec: probe.audio_codec,
        media_type: job.media_type,
        quality_label: job.quality_label.clone(),
        thumbnail_path,
        thumbnail_url: None,
        stream_url: String::new(),
        chapters: if job.chapters.is_empty() {
            probe.chapters
        } else {
            job.chapters.clone()
        },
        watch_position_sec: 0.0,
        watched: false,
        origin: VideoOrigin::Downloaded,
        collection_ids: job.collection_ids.clone(),
        created_at: now(),
        last_watched_at: None,
    };
    runtime.db.insert_video(&video)?;
    let _ = tokio::fs::remove_dir_all(&job.temp_dir).await;
    Ok(video_id)
}

async fn finish_job(runtime: &CoreRuntime, job: &DownloadJob, video_id: &str) -> CoreResult<()> {
    let latest = runtime.job(&job.id).await.unwrap_or_else(|_| job.clone());
    runtime.db.update_status(&job.id, DownloadStatus::Completed, None, Some(video_id))?;
    runtime.db.update_progress(
        &job.id,
        &DownloadProgressEvent {
            id: job.id.clone(),
            status: DownloadStatus::Completed,
            progress_pct: 100.0,
            speed_bytes_per_sec: None,
            eta_sec: Some(0),
            downloaded_bytes: latest.downloaded_bytes,
            total_bytes: latest.total_bytes,
        },
    )?;
    runtime.db.update_download_pause(&job.id, DownloadStatus::Completed, None, None)?;
    runtime.db.update_download_retry(&job.id, 0, None)?;
    emit_status(runtime, &job.id).await?;
    runtime.emit(CoreEvent::LibraryChanged);
    Ok(())
}

fn build_ytdlp_args(
    job: &DownloadJob,
    validated_url: &str,
    settings: &Settings,
    tool_path: &std::ffi::OsStr,
) -> Vec<String> {
    let mut args = vec![
        "--continue".into(),
        "--no-playlist".into(),
        "--newline".into(),
        // Keep yt-dlp's own retry budget short so the queue regains control and can wait
        // for the network with a long, power-friendly backoff instead of hot-looping.
        "--retries".into(),
        "3".into(),
        "--fragment-retries".into(),
        "3".into(),
        "--socket-timeout".into(),
        "20".into(),
        "--retry-sleep".into(),
        "2".into(),
        // `--print` implicitly enables quiet mode in yt-dlp, which suppresses progress output unless `--progress` is set.
        "--progress".into(),
        "--embed-chapters".into(),
        "--paths".into(),
        job.temp_dir.clone(),
        "-o".into(),
        "%(title).100s [%(id)s].%(ext)s".into(),
        "--print".into(),
        "after_move:TVFINAL:%(filepath)s".into(),
        "--progress-template".into(),
        PROGRESS_TEMPLATE.into(),
        "-f".into(),
        job.format_selector.clone(),
        "--ffmpeg-location".into(),
        settings.ffmpeg_path.clone(),
    ];
    args.extend(js_runtime_args_for_path(tool_path));
    args.extend(cookie_args(settings));
    if job.include_sponsorblock {
        args.push("--sponsorblock-mark".into());
        args.push("default".into());
    }
    if job.media_type == MediaType::Audio {
        args.push("-x".into());
        args.push("--audio-format".into());
        args.push("m4a".into());
    } else {
        args.push("--merge-output-format".into());
        args.push("mp4".into());
    }
    args.push("--".into());
    args.push(validated_url.into());
    args
}

fn build_ytdlp_command(job: &DownloadJob, validated_url: &str, settings: &Settings) -> Command {
    let tool_path = crate::media_tools::augmented_tool_path(&[
        &settings.ytdlp_path,
        &settings.ffmpeg_path,
        &settings.ffprobe_path,
    ]);
    let mut command = Command::new(&settings.ytdlp_path);
    command
        .env("PATH", &tool_path)
        .args(build_ytdlp_args(job, validated_url, settings, &tool_path));
    command
}

async fn run_ytdlp(
    runtime: &CoreRuntime,
    job: &DownloadJob,
    validated_url: &str,
    settings: &Settings,
    cancellation: &CancellationToken,
    progress_seed: ProgressSeed,
) -> CoreResult<PathBuf> {
    let mut command = build_ytdlp_command(job, validated_url, settings);
    let mut child = command
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .map_err(|error| CoreError::ExternalTool(format!("yt-dlp kann nicht gestartet werden: {}", error)))?;
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| CoreError::ExternalTool("yt-dlp stdout fehlt".into()))?;
    let stderr = child
        .stderr
        .take()
        .ok_or_else(|| CoreError::ExternalTool("yt-dlp stderr fehlt".into()))?;
    let stderr_task = tokio::spawn(async move {
        let mut reader = BufReader::new(stderr);
        let mut text = String::new();
        let mut buffer = String::new();
        while let Ok(read) = reader.read_line(&mut buffer).await {
            if read == 0 {
                break;
            }
            if text.len() < 32 * 1024 {
                text.push_str(&buffer);
            }
            buffer.clear();
        }
        text
    });
    let reader_task = tokio::spawn(read_download_output(
        runtime.clone(),
        job.id.clone(),
        stdout,
        progress_seed,
    ));
    let status = tokio::select! {
        status = child.wait() => status?,
        _ = cancellation.cancelled() => {
            terminate_child(&mut child).await;
            return Err(CoreError::InvalidInput("Download wurde unterbrochen".into()));
        }
    };
    let (final_path, parse_error) = reader_task
        .await
        .map_err(|error| CoreError::ExternalTool(error.to_string()))?;
    let stderr = stderr_task.await.unwrap_or_default();
    if !status.success() {
        return Err(CoreError::ExternalTool(format!(
            "yt-dlp ({}): {}",
            status,
            stderr.trim()
        )));
    }
    if let Some(error) = parse_error {
        return Err(error);
    }
    final_path.ok_or_else(|| CoreError::ExternalTool("yt-dlp meldete keine Ausgabedatei".into()))
}

async fn read_download_output(
    runtime: CoreRuntime,
    job_id: String,
    stdout: tokio::process::ChildStdout,
    seed: ProgressSeed,
) -> (Option<PathBuf>, Option<CoreError>) {
    let mut lines = BufReader::new(stdout).lines();
    let mut final_path = None;
    let mut last_emit = Instant::now() - Duration::from_secs(1);
    let mut high_water_pct = seed.pct;
    let mut high_water_downloaded = seed.downloaded;
    let mut high_water_total = seed.total;
    loop {
        match lines.next_line().await {
            Ok(Some(line)) => {
                if let Some(path) = line.trim().strip_prefix("TVFINAL:") {
                    final_path = Some(PathBuf::from(path));
                }
                let Some(progress) = parse_progress_line(&line) else { continue };
                if last_emit.elapsed() < Duration::from_millis(150)
                    && progress.status != "finished"
                {
                    continue;
                }
                last_emit = Instant::now();
                // `yt-dlp` reports per-phase counters that restart at zero on resume;
                // clamping to the persisted values keeps the UI bar moving forward only.
                let progress_pct = progress.progress_pct().max(high_water_pct);
                high_water_pct = progress_pct;
                let downloaded_bytes = progress.downloaded_bytes.max(high_water_downloaded);
                high_water_downloaded = downloaded_bytes;
                let total_bytes = progress.total_bytes.or(high_water_total);
                high_water_total = total_bytes;
                let event = DownloadProgressEvent {
                    id: job_id.clone(),
                    status: DownloadStatus::Downloading,
                    progress_pct,
                    speed_bytes_per_sec: progress.speed_bytes_per_sec,
                    eta_sec: progress.eta_sec,
                    downloaded_bytes,
                    total_bytes,
                };
                if let Err(error) = runtime.db.update_progress(&job_id, &event) {
                    return (final_path, Some(error));
                }
                runtime.emit(CoreEvent::DownloadProgress(event));
            }
            Ok(None) => return (final_path, None),
            Err(error) => return (final_path, Some(CoreError::Io(error))),
        }
    }
}

async fn terminate_child(child: &mut Child) {
    if let Some(id) = child.id() {
        // SIGTERM lets yt-dlp finish its current write and retain usable .part files.
        let _ = Command::new("kill").args(["-TERM", &id.to_string()]).status().await;
    }
    let _ = child.wait().await;
}

async fn find_downloaded_media(temp_dir: &Path) -> CoreResult<PathBuf> {
    let mut entries = tokio::fs::read_dir(temp_dir).await?;
    let mut candidates = Vec::new();
    while let Some(entry) = entries.next_entry().await? {
        let path = entry.path();
        if !entry.file_type().await?.is_file() {
            continue;
        }
        let extension = path
            .extension()
            .and_then(|extension| extension.to_str())
            .unwrap_or_default()
            .to_ascii_lowercase();
        if matches!(extension.as_str(), "mp4" | "m4v" | "mov" | "mkv" | "webm" | "m4a" | "mp3" | "opus" | "wav") {
            candidates.push((entry.metadata().await?.len(), path));
        }
    }
    candidates
        .into_iter()
        .max_by_key(|(size, _)| *size)
        .map(|(_, path)| path)
        .ok_or_else(|| CoreError::NotFound("Keine fertige Mediendatei im Arbeitsordner".into()))
}

async fn cleanup_job_files(job: &DownloadJob) {
    let temp = Path::new(&job.temp_dir);
    let library = job
        .temp_dir
        .strip_suffix(&format!(".tmp/{}", job.id))
        .map(PathBuf::from);
    // Only delete a folder whose final component matches the persisted download UUID.
    if temp.file_name().and_then(|name| name.to_str()) == Some(job.id.as_str())
        && library.is_some()
        && tokio::fs::remove_dir_all(temp).await.is_err()
    {
        tracing::warn!(job_id = %job.id, "Arbeitsordner konnte nicht entfernt werden");
    }
    if let Some(path) = job.local_thumbnail_path.as_deref() {
        let path = Path::new(path);
        if path.file_stem().and_then(|name| name.to_str()) == Some(job.id.as_str()) {
            let _ = tokio::fs::remove_file(path).await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn final_path_and_progress_formats_are_distinct() {
        assert!(parse_progress_line("TVFINAL:/tmp/video.mp4").is_none());
        let progress = parse_progress_line("TVPROG|downloading|10|100|NA|NA|NA").unwrap();
        assert_eq!(progress.progress_pct(), 10.0);
    }

    #[test]
    fn ytdlp_args_force_progress_output_despite_print() {
        let job = DownloadJob {
            id: "job-1".into(),
            youtube_id: Some("dQw4w9WgXcQ".into()),
            title: "Test".into(),
            channel: "Kanal".into(),
            url: "https://www.youtube.com/watch?v=dQw4w9WgXcQ".into(),
            local_thumbnail_path: None,
            thumbnail_url: None,
            format_selector: "bestvideo+bestaudio".into(),
            quality_label: "1080p".into(),
            media_type: MediaType::Video,
            keep_original_codec: false,
            include_sponsorblock: false,
            needs_transcode: false,
            temp_dir: "/tmp/tubevault-test".into(),
            status: DownloadStatus::Queued,
            progress_pct: 0.0,
            speed_bytes_per_sec: None,
            eta_sec: None,
            downloaded_bytes: 0,
            total_bytes: None,
            error_message: None,
            video_id: None,
            chapters: Vec::new(),
            collection_ids: Vec::new(),
            pause_reason: None,
            manual_override: false,
            retry_count: 0,
            next_retry_at: None,
            created_at: String::new(),
            updated_at: String::new(),
        };
        let settings = Settings {
            library_dir: "/tmp/library".into(),
            cookie_source: CookieSource::None,
            firefox_profile: None,
            cookies_txt_path: None,
            default_quality: QualityPreset::P1080,
            max_concurrent_downloads: 2,
            sponsorblock_enabled: false,
            theme: ThemeMode::System,
            ytdlp_path: "yt-dlp".into(),
            ffmpeg_path: "ffmpeg".into(),
            ffprobe_path: "ffprobe".into(),
            network_policy_mode: NetworkPolicyMode::AllowAll,
            unknown_network_behavior: UnknownNetworkBehavior::Allow,
        };
        let args = build_ytdlp_args(&job, &job.url, &settings, std::ffi::OsStr::new(""));
        assert!(args.contains(&"--progress".to_string()));
        assert!(args.contains(&"--newline".to_string()));
        assert!(args.contains(&"--print".to_string()));
        assert!(args.contains(&PROGRESS_TEMPLATE.to_string()));
        assert!(args.windows(2).any(|pair| pair == ["--retries", "3"]));
        assert!(args.windows(2).any(|pair| pair == ["--fragment-retries", "3"]));
        assert!(args.windows(2).any(|pair| pair == ["--socket-timeout", "20"]));
    }

    #[test]
    fn network_errors_are_retried_and_permanent_errors_fail() {
        let dns_failure = CoreError::ExternalTool(
            "yt-dlp (exit status: 1): ERROR: [download] Got error: HTTPSConnection(\
             host='rr3---sn-u0g3uxax3-pnuez.googlevideo.com', port=443): Failed to resolve \
             'rr3---sn-u0g3uxax3-pnuez.googlevideo.com' ([Errno 8] nodename nor servname \
             provided, or not known). Giving up after 10 retries"
                .into(),
        );
        assert!(is_temporary_error(&dns_failure));
        assert!(is_temporary_error(&CoreError::ExternalTool(
            "ERROR: unable to download video data: HTTP Error 503: Service Unavailable".into()
        )));
        assert!(!is_temporary_error(&CoreError::ExternalTool(
            "ERROR: [youtube] dQw4w9WgXcQ: Video unavailable".into()
        )));
        assert!(!is_temporary_error(&CoreError::ExternalTool(
            "ERROR: [youtube] dQw4w9WgXcQ: Private video. Sign in if you've been granted access".into()
        )));
        assert!(!is_temporary_error(&CoreError::InvalidInput(
            "Formatwahl darf nicht leer sein".into()
        )));
    }

    #[test]
    fn retry_backoff_grows_and_stays_capped() {
        assert_eq!(retry_delay(0), Duration::from_secs(5));
        assert_eq!(retry_delay(1), Duration::from_secs(10));
        assert_eq!(retry_delay(4), Duration::from_secs(80));
        assert_eq!(retry_delay(99), Duration::from_secs(600));
    }

    #[cfg(unix)]
    #[test]
    fn ytdlp_args_include_js_runtime_when_deno_absent() {
        use std::os::unix::fs::PermissionsExt;

        let dir = tempfile::tempdir().unwrap();
        let node = dir.path().join("node");
        std::fs::write(&node, "#!/bin/sh\n").unwrap();
        let mut perms = std::fs::metadata(&node).unwrap().permissions();
        perms.set_mode(0o755);
        std::fs::set_permissions(&node, perms).unwrap();

        let job = DownloadJob {
            id: "job-1".into(),
            youtube_id: Some("dQw4w9WgXcQ".into()),
            title: "Test".into(),
            channel: "Kanal".into(),
            url: "https://www.youtube.com/watch?v=dQw4w9WgXcQ".into(),
            local_thumbnail_path: None,
            thumbnail_url: None,
            format_selector: "bestvideo+bestaudio".into(),
            quality_label: "1080p".into(),
            media_type: MediaType::Video,
            keep_original_codec: false,
            include_sponsorblock: false,
            needs_transcode: false,
            temp_dir: "/tmp/tubevault-test".into(),
            status: DownloadStatus::Queued,
            progress_pct: 0.0,
            speed_bytes_per_sec: None,
            eta_sec: None,
            downloaded_bytes: 0,
            total_bytes: None,
            error_message: None,
            video_id: None,
            chapters: Vec::new(),
            collection_ids: Vec::new(),
            pause_reason: None,
            manual_override: false,
            retry_count: 0,
            next_retry_at: None,
            created_at: String::new(),
            updated_at: String::new(),
        };
        let settings = Settings {
            library_dir: "/tmp/library".into(),
            cookie_source: CookieSource::None,
            firefox_profile: None,
            cookies_txt_path: None,
            default_quality: QualityPreset::P1080,
            max_concurrent_downloads: 2,
            sponsorblock_enabled: false,
            theme: ThemeMode::System,
            ytdlp_path: "/custom/ytdlp-dir/yt-dlp".into(),
            ffmpeg_path: "/custom/ffmpeg-dir/ffmpeg".into(),
            ffprobe_path: "/custom/ffprobe-dir/ffprobe".into(),
            network_policy_mode: NetworkPolicyMode::AllowAll,
            unknown_network_behavior: UnknownNetworkBehavior::Allow,
        };

        let args = build_ytdlp_args(&job, &job.url, &settings, dir.path().as_os_str());
        assert!(args.windows(2).any(|pair| pair == ["--js-runtimes", &format!("node:{}", node.display())]));

        let command = build_ytdlp_command(&job, &job.url, &settings);
        let cmd_args: Vec<_> = command
            .as_std()
            .get_args()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        assert!(cmd_args.contains(&"--progress".to_string()));
        assert!(cmd_args.windows(2).any(|pair| pair == ["--ffmpeg-location", "/custom/ffmpeg-dir/ffmpeg"]));
        let path_env = command
            .as_std()
            .get_envs()
            .find(|(key, _)| *key == std::ffi::OsStr::new("PATH"))
            .and_then(|(_, val)| val)
            .expect("PATH env must be explicitly set on ytdlp command");
        let dirs: Vec<_> = std::env::split_paths(path_env).collect();
        assert!(dirs.contains(&PathBuf::from("/custom/ytdlp-dir")));
        assert!(dirs.contains(&PathBuf::from("/custom/ffmpeg-dir")));
        assert!(dirs.contains(&PathBuf::from("/custom/ffprobe-dir")));
        assert!(dirs.contains(&PathBuf::from("/opt/homebrew/bin")));
    }
}
