pub mod connectivity;
pub mod db;
pub mod error;
pub mod firefox;
pub mod importer;
pub mod media_tools;
pub mod models;
pub mod network;
pub mod paths;
pub mod queue;
pub mod server;
pub mod ytdlp;

use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};

use tokio::sync::{broadcast, Mutex};
use tokio::task::JoinHandle;

use crate::db::Db;
use crate::error::CoreResult;
use crate::models::*;
use crate::paths::app_thumbnails_dir;

pub use crate::ytdlp::extract_youtube_id;

#[derive(Clone)]
pub(crate) struct CoreRuntime {
    pub app_data_dir: PathBuf,
    pub db: Db,
    pub base_url: String,
    pub token: String,
    pub library_dir: Arc<RwLock<PathBuf>>,
    pub event_tx: broadcast::Sender<CoreEvent>,
    pub network_status: Arc<RwLock<Option<NetworkStatus>>>,
    pub network_probe: network::NetworkProbe,
    #[allow(dead_code)]
    pub server_handle: Arc<Mutex<Option<JoinHandle<()>>>>,
}

impl CoreRuntime {
    pub async fn settings(&self) -> Settings {
        // Settings were validated on write. Falling back is preferable to losing an in-flight download
        // if a user edited the SQLite database with an external tool.
        self.db.get_settings().unwrap_or_else(|error| {
            tracing::warn!(%error, "Einstellungen konnten nicht gelesen werden");
            db::default_settings()
        })
    }

    pub async fn urls(&self) -> (String, String) {
        (self.base_url.clone(), self.token.clone())
    }

    pub async fn video(&self, id: &str) -> CoreResult<Video> {
        let settings = self.settings().await;
        self.db.get_video(
            id,
            &PathBuf::from(settings.library_dir),
            &self.base_url,
            &self.token,
        )
    }

    pub async fn job(&self, id: &str) -> CoreResult<DownloadJob> {
        self.db.get_download(id, &self.base_url, &self.token)
    }

    pub fn emit(&self, event: CoreEvent) {
        let _ = self.event_tx.send(event);
    }

    pub fn network_status(&self) -> Option<NetworkStatus> {
        self.network_status.read().ok().and_then(|status| status.clone())
    }

    pub fn set_network_status(&self, status: NetworkStatus) {
        if let Ok(mut current) = self.network_status.write() {
            *current = Some(status);
        }
    }

    pub async fn current_network_status(&self) -> NetworkStatus {
        let detected = (self.network_probe)().await;
        let settings = self.settings().await;
        let rules = self.db.list_known_networks().unwrap_or_default();
        network::evaluate_policy(&detected, &settings, &rules)
    }
}

#[derive(Clone)]
pub struct TubeVaultCore {
    pub app_data_dir: PathBuf,
    event_tx: broadcast::Sender<CoreEvent>,
    runtime: CoreRuntime,
    queue: queue::DownloadQueue,
}

impl TubeVaultCore {
    pub async fn init(app_data_dir: PathBuf) -> CoreResult<Arc<Self>> {
        std::fs::create_dir_all(&app_data_dir)?;
        let thumbnails_dir = app_thumbnails_dir(&app_data_dir);
        std::fs::create_dir_all(&thumbnails_dir)?;
        let db = Db::open(&app_data_dir)?;
        let settings = db.get_settings()?;
        let library_dir_path = PathBuf::from(&settings.library_dir);
        std::fs::create_dir_all(&library_dir_path)?;
        let shared_library_dir = Arc::new(RwLock::new(library_dir_path));
        let (base_url, token, server_handle) =
            server::start_server(db.clone(), Arc::clone(&shared_library_dir), thumbnails_dir)
                .await?;
        let (event_tx, _) = broadcast::channel(256);
        let runtime = CoreRuntime {
            app_data_dir: app_data_dir.clone(),
            db,
            base_url,
            token,
            library_dir: shared_library_dir,
            event_tx: event_tx.clone(),
            network_status: Arc::new(RwLock::new(None)),
            network_probe: std::sync::Arc::new(|| Box::pin(network::detect_network())),
            server_handle: Arc::new(Mutex::new(Some(server_handle))),
        };
        let queue = queue::DownloadQueue::new(runtime.clone());
        network::spawn_network_monitor(runtime.clone(), queue.clone());
        Ok(Arc::new(Self {
            app_data_dir,
            event_tx,
            runtime,
            queue,
        }))
    }

    pub fn subscribe_events(&self) -> broadcast::Receiver<CoreEvent> {
        self.event_tx.subscribe()
    }

    pub fn extract_youtube_id(url: &str) -> Option<String> {
        ytdlp::extract_youtube_id(url)
    }

    pub async fn bootstrap(&self) -> CoreResult<AppBootstrap> {
        let settings = self.runtime.db.get_settings()?;
        let binary_health = media_tools::check_binaries(&settings);
        let disk_usage = self.get_disk_usage().await?;
        Ok(AppBootstrap {
            server_base_url: self.runtime.base_url.clone(),
            server_token: self.runtime.token.clone(),
            settings,
            binary_health,
            disk_usage,
        })
    }

    pub async fn check_connectivity(&self) -> bool {
        connectivity::check_connectivity().await
    }

    pub async fn get_network_status(&self) -> CoreResult<NetworkStatus> {
        let status = self.runtime.current_network_status().await;
        self.runtime.set_network_status(status.clone());
        Ok(status)
    }

    pub async fn list_known_networks(&self) -> CoreResult<Vec<KnownNetworkRule>> {
        self.runtime.db.list_known_networks()
    }

    pub async fn upsert_known_network(
        &self,
        rule: KnownNetworkRule,
    ) -> CoreResult<KnownNetworkRule> {
        self.runtime.db.upsert_known_network(&rule)
    }

    pub async fn delete_known_network(&self, id: String) -> CoreResult<()> {
        self.runtime.db.delete_known_network(&id)
    }

    pub async fn list_videos(&self, query: ListVideosQuery) -> CoreResult<Vec<Video>> {
        let settings = self.runtime.settings().await;
        self.runtime.db.list_videos(
            &query,
            &PathBuf::from(settings.library_dir),
            &self.runtime.base_url,
            &self.runtime.token,
        )
    }

    pub async fn get_video(&self, id: &str) -> CoreResult<Video> {
        self.runtime.video(id).await
    }

    pub async fn find_videos_by_youtube_id(&self, youtube_id: &str) -> CoreResult<Vec<Video>> {
        let settings = self.runtime.settings().await;
        self.runtime.db.find_videos_by_youtube_id(
            youtube_id,
            &PathBuf::from(settings.library_dir),
            &self.runtime.base_url,
            &self.runtime.token,
        )
    }

    pub async fn update_watch_progress(&self, id: &str, position_sec: f64) -> CoreResult<Video> {
        self.runtime.db.update_watch_progress(id, position_sec)?;
        self.get_video(id).await
    }

    pub async fn set_video_watched(&self, id: &str, watched: bool) -> CoreResult<Video> {
        self.runtime.db.set_video_watched(id, watched)?;
        self.get_video(id).await
    }

    pub async fn delete_video(&self, id: &str) -> CoreResult<()> {
        importer::delete_video(&self.runtime, id).await
    }

    pub async fn delete_videos_bulk(&self, ids: Vec<String>) -> CoreResult<u64> {
        importer::delete_videos_bulk(&self.runtime, ids).await
    }

    pub async fn list_watched_for_cleanup(&self) -> CoreResult<Vec<Video>> {
        let settings = self.runtime.settings().await;
        self.runtime.db.list_watched_for_cleanup(
            &PathBuf::from(settings.library_dir),
            &self.runtime.base_url,
            &self.runtime.token,
        )
    }

    pub async fn list_collections(&self) -> CoreResult<Vec<Collection>> {
        self.runtime.db.list_collections()
    }

    pub async fn create_collection(&self, name: String) -> CoreResult<Collection> {
        self.runtime.db.create_collection(&name)
    }

    pub async fn rename_collection(&self, id: String, name: String) -> CoreResult<Collection> {
        self.runtime.db.rename_collection(&id, &name)
    }

    pub async fn delete_collection(&self, id: String) -> CoreResult<()> {
        self.runtime.db.delete_collection(&id)
    }

    pub async fn set_video_collections(
        &self,
        video_id: String,
        collection_ids: Vec<String>,
    ) -> CoreResult<Video> {
        self.runtime
            .db
            .set_video_collections(&video_id, &collection_ids)?;
        self.get_video(&video_id).await
    }

    pub async fn probe_url(&self, url: String) -> CoreResult<ProbeResult> {
        if url.trim().is_empty() {
            return Err(crate::error::CoreError::InvalidInput("URL darf nicht leer sein".into()));
        }
        let settings = self.runtime.db.get_settings()?;
        let url_for_probe = url.clone();
        let info = tokio::task::spawn_blocking(move || ytdlp::probe_url(&settings, &url_for_probe))
            .await
            .map_err(|error| crate::error::CoreError::ExternalTool(error.to_string()))??;
        let youtube_id = info.youtube_id.clone().or_else(|| extract_youtube_id(&url));
        let existing_videos = match youtube_id.as_deref() {
            Some(youtube_id) => self.find_videos_by_youtube_id(youtube_id).await?,
            None => Vec::new(),
        };
        Ok(ProbeResult {
            url,
            youtube_id: info.youtube_id,
            title: info.title,
            channel: info.channel,
            duration_sec: info.duration_sec,
            thumbnail_url: info.thumbnail_url,
            chapters: info.chapters,
            presets: info.presets,
            formats: info.formats,
            existing_videos,
        })
    }

    pub async fn start_download(&self, req: StartDownloadRequest) -> CoreResult<DownloadJob> {
        self.queue.start_download(req).await
    }

    pub async fn list_downloads(&self) -> CoreResult<Vec<DownloadJob>> {
        self.runtime
            .db
            .list_downloads(&self.runtime.base_url, &self.runtime.token)
    }

    pub async fn pause_download(&self, id: String) -> CoreResult<DownloadJob> {
        self.queue.pause_download(&id).await
    }

    pub async fn resume_download(&self, id: String) -> CoreResult<DownloadJob> {
        self.queue.resume_download(&id).await
    }

    pub async fn resume_pending_downloads_on_startup(&self) -> CoreResult<usize> {
        self.queue.resume_pending_downloads_on_startup().await
    }

    pub async fn cancel_download(&self, id: String) -> CoreResult<()> {
        self.queue.cancel_download(&id).await
    }

    pub async fn retry_download(&self, id: String) -> CoreResult<DownloadJob> {
        self.queue.retry_download(&id).await
    }

    pub async fn override_download_network(&self, id: String) -> CoreResult<DownloadJob> {
        self.queue.override_download_network(&id).await
    }

    pub async fn resume_all_downloads(&self) -> CoreResult<usize> {
        self.queue.resume_all_downloads().await
    }

    pub async fn clear_finished_downloads(&self) -> CoreResult<u64> {
        self.queue.clear_finished_downloads().await
    }

    pub async fn import_local_file(&self, req: ImportFileRequest) -> CoreResult<Video> {
        importer::import_local_file(&self.runtime, req).await
    }

    pub async fn enrich_video_from_url(&self, video_id: String, url: String) -> CoreResult<Video> {
        importer::enrich_video_from_url(&self.runtime, &video_id, &url).await
    }

    pub async fn optimize_video_to_mp4(&self, video_id: String) -> CoreResult<Video> {
        importer::optimize_video_to_mp4(&self.runtime, &video_id).await
    }

    pub async fn get_settings(&self) -> CoreResult<Settings> {
        self.runtime.db.get_settings()
    }

    pub async fn update_settings(&self, settings: Settings) -> CoreResult<Settings> {
        let previous = self.runtime.db.get_settings()?;
        let updated = self.runtime.db.save_settings(&settings)?;
        if previous.library_dir != updated.library_dir {
            let next_dir = PathBuf::from(&updated.library_dir);
            std::fs::create_dir_all(&next_dir)?;
            if let Ok(mut guard) = self.runtime.library_dir.write() {
                *guard = next_dir;
            }
            self.runtime.emit(CoreEvent::LibraryChanged);
        }
        Ok(updated)
    }

    pub async fn verify_known_media_path(&self, path: &str) -> Result<PathBuf, String> {
        let target = std::fs::canonicalize(Path::new(path))
            .map_err(|_| "Mediendatei wurde nicht gefunden.".to_string())?;
        if !target.is_file() {
            return Err("Pfad verweist nicht auf eine gültige Datei.".to_string());
        }
        let videos = self
            .list_videos(ListVideosQuery::default())
            .await
            .map_err(|e| e.to_string())?;
        let is_known = videos.iter().any(|video| {
            std::fs::canonicalize(&video.resolved_path)
                .map(|known| known == target)
                .unwrap_or(false)
        });
        if is_known {
            Ok(target)
        } else {
            Err("Datei gehört nicht zu einem Eintrag der Mediathek.".to_string())
        }
    }

    pub async fn check_binaries(&self) -> CoreResult<BinaryHealth> {
        Ok(media_tools::check_binaries(&self.runtime.db.get_settings()?))
    }

    pub async fn get_disk_usage(&self) -> CoreResult<DiskUsage> {
        let settings = self.runtime.db.get_settings()?;
        self.runtime.db.get_disk_usage(
            &PathBuf::from(settings.library_dir),
            &app_thumbnails_dir(&self.app_data_dir),
        )
    }

    pub fn check_firefox_access(&self, profile_override: Option<&str>) -> FirefoxAccessStatus {
        let settings = self.runtime.db.get_settings().unwrap_or_default();
        firefox::check_firefox_access(profile_override.or(settings.firefox_profile.as_deref()))
    }

    pub fn list_firefox_profiles(&self) -> CoreResult<Vec<FirefoxProfile>> {
        firefox::read_profiles_from_dir(&firefox::default_firefox_dir())
    }

    pub fn read_firefox_youtube_cookies(
        &self,
        profile_override: Option<&str>,
    ) -> CoreResult<Vec<BrowserCookie>> {
        let settings = self.runtime.db.get_settings().unwrap_or_default();
        firefox::read_firefox_youtube_cookies(profile_override.or(settings.firefox_profile.as_deref()))
    }
}

impl Default for Settings {
    fn default() -> Self {
        db::default_settings()
    }
}

impl Default for ListVideosQuery {
    fn default() -> Self {
        Self {
            search: None,
            filter: LibraryFilter::All,
            sort: LibrarySort::Newest,
            collection_id: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn core_is_send_and_sync() {
        fn assert_send_sync<T: Send + Sync>() {}
        assert_send_sync::<TubeVaultCore>();
    }

    #[tokio::test]
    async fn initializes_a_persistent_core_and_bootstrap() {
        let directory = tempfile::tempdir().unwrap();
        let app_data = directory.path().join("app-data");
        let library = directory.path().join("library");
        // Use a test-owned default before constructing any downloads.
        std::fs::create_dir_all(&app_data).unwrap();
        let db = Db::open(&app_data).unwrap();
        let mut settings = db.get_settings().unwrap();
        settings.library_dir = library.to_string_lossy().into_owned();
        settings.ytdlp_path = "/missing/yt-dlp".into();
        settings.ffmpeg_path = "/missing/ffmpeg".into();
        settings.ffprobe_path = "/missing/ffprobe".into();
        db.save_settings(&settings).unwrap();
        drop(db);
        let core = TubeVaultCore::init(app_data).await.unwrap();
        let bootstrap = core.bootstrap().await.unwrap();
        assert!(bootstrap.server_base_url.starts_with("http://127.0.0.1:"));
        assert!(!bootstrap.server_token.is_empty());
        assert!(!bootstrap.binary_health.ytdlp_ok);
        assert_eq!(bootstrap.settings.library_dir, library.to_string_lossy());
        assert!(core.list_videos(ListVideosQuery::default()).await.unwrap().is_empty());
        assert_eq!(TubeVaultCore::extract_youtube_id("https://youtu.be/dQw4w9WgXcQ").as_deref(), Some("dQw4w9WgXcQ"));
        let first = core.create_collection("Tests".into()).await.unwrap();
        let collections = core.list_collections().await.unwrap();
        assert_eq!(collections.len(), 1);
        assert_eq!(collections[0].id, first.id);
        let duplicate = core.create_collection("Tests".into()).await;
        assert!(duplicate.is_err());
    }

    #[test]
    fn resolves_paths_with_the_same_public_contract() {
        assert_eq!(crate::paths::resolve_video_path(std::path::Path::new("/library"), "x/video.mp4", true), PathBuf::from("/library/x/video.mp4"));
    }

    #[tokio::test]
    #[ignore = "real network probe and download test"]
    async fn real_probe_and_download_work_end_to_end() {
        use std::time::Duration;

        let directory = tempfile::tempdir().unwrap();
        let app_data = directory.path().join("app-data");
        let library = directory.path().join("library");
        std::fs::create_dir_all(&app_data).unwrap();
        std::fs::create_dir_all(&library).unwrap();

        let db = Db::open(&app_data).unwrap();
        let mut settings = db.get_settings().unwrap();
        settings.library_dir = library.to_string_lossy().into_owned();
        settings.cookie_source = CookieSource::Firefox;
        settings.firefox_profile = Some("default-release".into());
        settings.ytdlp_path = "/opt/homebrew/bin/yt-dlp".into();
        settings.ffmpeg_path = "/opt/homebrew/bin/ffmpeg".into();
        settings.ffprobe_path = "/opt/homebrew/bin/ffprobe".into();
        db.save_settings(&settings).unwrap();
        drop(db);

        let core = TubeVaultCore::init(app_data).await.unwrap();

        // 1. Probe the reported video SEzKvOl67cU with Firefox cookies (run via `env -i HOME="$HOME" PATH="/usr/bin:/bin:/usr/sbin:/sbin"` to test minimal launchd PATH).
        let reported = core
            .probe_url("https://www.youtube.com/watch?v=SEzKvOl67cU".into())
            .await
            .expect("probe_url for SEzKvOl67cU should succeed");
        assert_eq!(reported.youtube_id.as_deref(), Some("SEzKvOl67cU"));
        assert!(!reported.title.trim().is_empty());
        assert!(reported.formats.len() > 5, "expected >5 formats, got {}", reported.formats.len());
        let best_preset = reported
            .presets
            .iter()
            .find(|p| p.preset == QualityPreset::Best4k)
            .expect("Best4k preset missing");
        assert!(best_preset.available, "Best4k preset should be available");
        assert!(!best_preset.needs_transcode, "Best4k VP9 preset must not announce transcode");
        assert!(best_preset.format_selector.contains("vp0?9"));

        // 2. Probe and download a short video ("Me at the zoo", 19s).
        let short_probe = core
            .probe_url("https://www.youtube.com/watch?v=jNQXAC9IVRw".into())
            .await
            .expect("probe_url for jNQXAC9IVRw should succeed");
        let video_preset = short_probe
            .presets
            .iter()
            .find(|p| p.media_type == MediaType::Video && p.available)
            .expect("at least one available video preset");

        let mut events = core.subscribe_events();
        let started_job = core
            .start_download(StartDownloadRequest {
                url: short_probe.url.clone(),
                youtube_id: short_probe.youtube_id.clone(),
                title: Some(short_probe.title.clone()),
                channel: Some(short_probe.channel.clone()),
                thumbnail_url: short_probe.thumbnail_url.clone(),
                format_selector: video_preset.format_selector.clone(),
                quality_label: video_preset.quality_label.clone(),
                media_type: video_preset.media_type,
                keep_original_codec: false,
                needs_transcode: video_preset.needs_transcode,
                allow_deferred_probe: false,
                chapters: short_probe.chapters.clone(),
                collection_ids: Vec::new(),
            })
            .await
            .expect("start_download should succeed");

        let completed_job = tokio::time::timeout(Duration::from_secs(120), async {
            loop {
                while let Ok(evt) = events.try_recv() {
                    if let CoreEvent::DownloadStatus(DownloadStatusEvent { job }) = evt {
                        if job.id == started_job.id {
                            match job.status {
                                DownloadStatus::Completed => return job,
                                DownloadStatus::Failed => {
                                    panic!("download failed: {:?}", job.error_message);
                                }
                                _ => {}
                            }
                        }
                    }
                }
                let jobs = core.list_downloads().await.unwrap();
                if let Some(job) = jobs.into_iter().find(|j| j.id == started_job.id) {
                    match job.status {
                        DownloadStatus::Completed => return job,
                        DownloadStatus::Failed => {
                            panic!("download failed: {:?}", job.error_message);
                        }
                        _ => {}
                    }
                }
                tokio::time::sleep(Duration::from_millis(250)).await;
            }
        })
        .await
        .expect("download timed out after 120s");

        assert!((completed_job.progress_pct - 100.0).abs() < 0.01);
        assert!(completed_job.downloaded_bytes > 0, "completed job must preserve downloaded_bytes");
        let video_id = completed_job
            .video_id
            .expect("completed job must reference a library video_id");
        let video = core.get_video(&video_id).await.unwrap();
        assert!(video.file_exists);
        assert!(video.file_size_bytes > 0);
        assert!(video.duration_sec > 0.0);
        assert!(video.is_managed_file);
        let canonical_lib = std::fs::canonicalize(&library).unwrap();
        let canonical_file = std::fs::canonicalize(&video.resolved_path).unwrap();
        assert!(
            canonical_file.starts_with(&canonical_lib),
            "downloaded file {} must reside inside {}",
            canonical_file.display(),
            canonical_lib.display()
        );

        // 3. Verify local HTTP range server responses and auth.
        let client = reqwest::Client::new();
        let full_resp = client.get(&video.stream_url).send().await.unwrap();
        assert_eq!(full_resp.status(), reqwest::StatusCode::OK);

        let range_resp = client
            .get(&video.stream_url)
            .header(reqwest::header::RANGE, "bytes=0-1023")
            .send()
            .await
            .unwrap();
        assert_eq!(range_resp.status(), reqwest::StatusCode::PARTIAL_CONTENT);
        let range_bytes = range_resp.bytes().await.unwrap();
        assert!(!range_bytes.is_empty() && range_bytes.len() <= 1024);

        let unauth_url = video
            .stream_url
            .split('?')
            .next()
            .unwrap()
            .to_string();
        let unauth_resp = client.get(&unauth_url).send().await.unwrap();
        assert!(
            matches!(
                unauth_resp.status(),
                reqwest::StatusCode::UNAUTHORIZED | reqwest::StatusCode::FORBIDDEN
            ),
            "expected 401/403 without token, got {}",
            unauth_resp.status()
        );

        let thumb_url = video
            .thumbnail_url
            .as_deref()
            .expect("downloaded video should provide a local thumbnail URL");
        let thumb_resp = client.get(thumb_url).send().await.unwrap();
        assert_eq!(thumb_resp.status(), reqwest::StatusCode::OK);

        // 4. Verify watch progress & watched status persistence.
        let progressed = core.update_watch_progress(&video.id, 7.5).await.unwrap();
        assert!((progressed.watch_position_sec - 7.5).abs() < 0.01);
        let watched = core.set_video_watched(&video.id, true).await.unwrap();
        assert!(watched.watched);
    }
}
