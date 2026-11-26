pub mod connectivity;
pub mod db;
pub mod error;
pub mod firefox;
pub mod importer;
pub mod media_tools;
pub mod models;
pub mod paths;
pub mod queue;
pub mod server;
pub mod ytdlp;

use std::path::PathBuf;
use std::sync::Arc;
use tokio::sync::broadcast;

use crate::error::CoreResult;
use crate::models::*;

#[derive(Clone)]
pub struct TubeVaultCore {
    pub app_data_dir: PathBuf,
    event_tx: broadcast::Sender<CoreEvent>,
}

impl TubeVaultCore {
    pub async fn init(app_data_dir: PathBuf) -> CoreResult<Arc<Self>> {
        let (event_tx, _) = broadcast::channel(256);
        Ok(Arc::new(Self {
            app_data_dir,
            event_tx,
        }))
    }

    pub fn subscribe_events(&self) -> broadcast::Receiver<CoreEvent> {
        self.event_tx.subscribe()
    }

    pub async fn bootstrap(&self) -> CoreResult<AppBootstrap> {
        todo!("Implemented in Step 4")
    }

    pub async fn check_connectivity(&self) -> bool {
        false
    }

    pub async fn list_videos(&self, _query: ListVideosQuery) -> CoreResult<Vec<Video>> {
        todo!("Implemented in Step 4")
    }

    pub async fn get_video(&self, _id: &str) -> CoreResult<Video> {
        todo!("Implemented in Step 4")
    }

    pub async fn find_videos_by_youtube_id(&self, _youtube_id: &str) -> CoreResult<Vec<Video>> {
        todo!("Implemented in Step 4")
    }

    pub async fn update_watch_progress(&self, _id: &str, _position_sec: f64) -> CoreResult<Video> {
        todo!("Implemented in Step 4")
    }

    pub async fn set_video_watched(&self, _id: &str, _watched: bool) -> CoreResult<Video> {
        todo!("Implemented in Step 4")
    }

    pub async fn delete_video(&self, _id: &str) -> CoreResult<()> {
        todo!("Implemented in Step 4")
    }

    pub async fn delete_videos_bulk(&self, _ids: Vec<String>) -> CoreResult<u64> {
        todo!("Implemented in Step 4")
    }

    pub async fn list_watched_for_cleanup(&self) -> CoreResult<Vec<Video>> {
        todo!("Implemented in Step 4")
    }

    pub async fn list_collections(&self) -> CoreResult<Vec<Collection>> {
        todo!("Implemented in Step 4")
    }

    pub async fn create_collection(&self, _name: String) -> CoreResult<Collection> {
        todo!("Implemented in Step 4")
    }

    pub async fn rename_collection(&self, _id: String, _name: String) -> CoreResult<Collection> {
        todo!("Implemented in Step 4")
    }

    pub async fn delete_collection(&self, _id: String) -> CoreResult<()> {
        todo!("Implemented in Step 4")
    }

    pub async fn set_video_collections(
        &self,
        _video_id: String,
        _collection_ids: Vec<String>,
    ) -> CoreResult<Video> {
        todo!("Implemented in Step 4")
    }

    pub async fn probe_url(&self, _url: String) -> CoreResult<ProbeResult> {
        todo!("Implemented in Step 4")
    }

    pub async fn start_download(&self, _req: StartDownloadRequest) -> CoreResult<DownloadJob> {
        todo!("Implemented in Step 4")
    }

    pub async fn list_downloads(&self) -> CoreResult<Vec<DownloadJob>> {
        todo!("Implemented in Step 4")
    }

    pub async fn pause_download(&self, _id: String) -> CoreResult<DownloadJob> {
        todo!("Implemented in Step 4")
    }

    pub async fn resume_download(&self, _id: String) -> CoreResult<DownloadJob> {
        todo!("Implemented in Step 4")
    }

    pub async fn resume_pending_downloads_on_startup(&self) -> CoreResult<usize> {
        todo!("Implemented in Step 4")
    }

    pub async fn cancel_download(&self, _id: String) -> CoreResult<()> {
        todo!("Implemented in Step 4")
    }

    pub async fn retry_download(&self, _id: String) -> CoreResult<DownloadJob> {
        todo!("Implemented in Step 4")
    }

    pub async fn clear_finished_downloads(&self) -> CoreResult<u64> {
        todo!("Implemented in Step 4")
    }

    pub async fn import_local_file(&self, _req: ImportFileRequest) -> CoreResult<Video> {
        todo!("Implemented in Step 4")
    }

    pub async fn enrich_video_from_url(&self, _video_id: String, _url: String) -> CoreResult<Video> {
        todo!("Implemented in Step 4")
    }

    pub async fn optimize_video_to_mp4(&self, _video_id: String) -> CoreResult<Video> {
        todo!("Implemented in Step 4")
    }

    pub async fn get_settings(&self) -> CoreResult<Settings> {
        todo!("Implemented in Step 4")
    }

    pub async fn update_settings(&self, _settings: Settings) -> CoreResult<Settings> {
        todo!("Implemented in Step 4")
    }

    pub async fn check_binaries(&self) -> CoreResult<BinaryHealth> {
        todo!("Implemented in Step 4")
    }

    pub async fn get_disk_usage(&self) -> CoreResult<DiskUsage> {
        todo!("Implemented in Step 4")
    }

    pub fn check_firefox_access(&self, _profile_override: Option<&str>) -> FirefoxAccessStatus {
        FirefoxAccessStatus::NotInstalled {
            message: "Stub".into(),
        }
    }

    pub fn list_firefox_profiles(&self) -> CoreResult<Vec<FirefoxProfile>> {
        Ok(vec![])
    }

    pub fn read_firefox_youtube_cookies(
        &self,
        _profile_override: Option<&str>,
    ) -> CoreResult<Vec<BrowserCookie>> {
        Ok(vec![])
    }
}
