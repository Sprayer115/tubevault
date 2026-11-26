use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MediaType {
    Video,
    Audio,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum VideoOrigin {
    Downloaded,
    Imported,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DownloadStatus {
    Queued,
    Probing,
    Downloading,
    Processing,
    Paused,
    Completed,
    Failed,
    Cancelled,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum QualityPreset {
    Best4k,
    P1080,
    P720,
    P480,
    AudioOnly,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ImportMode {
    Copy,
    Move,
    Link,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CookieSource {
    Firefox,
    Chrome,
    Safari,
    CookiesTxt,
    None,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum NetworkPolicyMode {
    AllowAll,
    Allowlist,
    Blocklist,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum UnknownNetworkBehavior {
    Pause,
    Allow,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PauseReason {
    Manual,
    NetworkBlocked,
    Offline,
    ErrorBackoff,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KnownNetworkRule {
    pub id: String,
    pub name: String,
    pub ssid: Option<String>,
    pub interface_name: Option<String>,
    pub is_hotspot: bool,
    pub allowed: bool,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NetworkStatus {
    pub is_online: bool,
    pub ssid: Option<String>,
    pub ssid_redacted: bool,
    pub interface_name: Option<String>,
    pub is_hotspot: bool,
    pub downloads_allowed: bool,
    pub block_reason: Option<String>,
    pub matched_rule_id: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ThemeMode {
    System,
    Dark,
    Light,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum LibraryFilter {
    All,
    Unwatched,
    InProgress,
    Watched,
    AudioOnly,
    Imported,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum LibrarySort {
    Newest,
    Title,
    Duration,
    Size,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Chapter {
    pub title: String,
    pub start_sec: f64,
    pub end_sec: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Video {
    pub id: String,
    pub youtube_id: Option<String>,
    pub source_url: Option<String>,
    pub title: String,
    pub channel: String,
    pub description: String,
    pub duration_sec: f64,
    pub file_path: String,
    pub resolved_path: String,
    pub file_exists: bool,
    pub is_managed_file: bool,
    pub file_size_bytes: u64,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub fps: Option<f64>,
    pub video_codec: Option<String>,
    pub audio_codec: Option<String>,
    pub media_type: MediaType,
    pub quality_label: String,
    pub thumbnail_path: Option<String>,
    pub thumbnail_url: Option<String>,
    pub stream_url: String,
    pub chapters: Vec<Chapter>,
    pub watch_position_sec: f64,
    pub watched: bool,
    pub origin: VideoOrigin,
    pub collection_ids: Vec<String>,
    pub created_at: String,
    pub last_watched_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Collection {
    pub id: String,
    pub name: String,
    pub video_count: u64,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadJob {
    pub id: String,
    pub url: String,
    pub youtube_id: Option<String>,
    pub title: String,
    pub channel: String,
    pub local_thumbnail_path: Option<String>,
    pub thumbnail_url: Option<String>,
    pub format_selector: String,
    pub quality_label: String,
    pub media_type: MediaType,
    pub keep_original_codec: bool,
    pub include_sponsorblock: bool,
    pub needs_transcode: bool,
    pub temp_dir: String,
    pub status: DownloadStatus,
    pub progress_pct: f64,
    pub speed_bytes_per_sec: Option<u64>,
    pub eta_sec: Option<u64>,
    pub downloaded_bytes: u64,
    pub total_bytes: Option<u64>,
    pub error_message: Option<String>,
    pub video_id: Option<String>,
    #[serde(default)]
    pub chapters: Vec<Chapter>,
    pub collection_ids: Vec<String>,
    pub pause_reason: Option<PauseReason>,
    pub manual_override: bool,
    pub retry_count: u32,
    pub next_retry_at: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QualityPresetOption {
    pub preset: QualityPreset,
    pub label: String,
    pub format_selector: String,
    pub quality_label: String,
    pub media_type: MediaType,
    pub estimated_bytes: Option<u64>,
    pub needs_transcode: bool,
    pub available: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FormatStream {
    pub format_id: String,
    pub ext: String,
    pub resolution: String,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub fps: Option<f64>,
    pub vcodec: Option<String>,
    pub acodec: Option<String>,
    pub filesize_bytes: Option<u64>,
    pub tbr_kbps: Option<f64>,
    pub has_video: bool,
    pub has_audio: bool,
    pub format_note: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProbeResult {
    pub url: String,
    pub youtube_id: Option<String>,
    pub title: String,
    pub channel: String,
    pub duration_sec: f64,
    pub thumbnail_url: Option<String>,
    pub chapters: Vec<Chapter>,
    pub presets: Vec<QualityPresetOption>,
    pub formats: Vec<FormatStream>,
    pub existing_videos: Vec<Video>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StartDownloadRequest {
    pub url: String,
    pub youtube_id: Option<String>,
    pub title: Option<String>,
    pub channel: Option<String>,
    pub thumbnail_url: Option<String>,
    pub format_selector: String,
    pub quality_label: String,
    pub media_type: MediaType,
    pub keep_original_codec: bool,
    pub needs_transcode: bool,
    #[serde(default)]
    pub allow_deferred_probe: bool,
    #[serde(default)]
    pub chapters: Vec<Chapter>,
    pub collection_ids: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportFileRequest {
    pub source_path: String,
    pub mode: ImportMode,
    pub youtube_url: Option<String>,
    pub fetch_online_metadata: bool,
    pub title_override: Option<String>,
    pub channel_override: Option<String>,
    pub collection_ids: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    pub library_dir: String,
    pub cookie_source: CookieSource,
    pub firefox_profile: Option<String>,
    pub cookies_txt_path: Option<String>,
    pub default_quality: QualityPreset,
    pub max_concurrent_downloads: u32,
    pub sponsorblock_enabled: bool,
    pub theme: ThemeMode,
    pub ytdlp_path: String,
    pub ffmpeg_path: String,
    pub ffprobe_path: String,
    pub network_policy_mode: NetworkPolicyMode,
    pub unknown_network_behavior: UnknownNetworkBehavior,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FirefoxProfile {
    pub name: String,
    pub path: String,
    pub is_default: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", tag = "status")]
pub enum FirefoxAccessStatus {
    Ok {
        profiles: Vec<FirefoxProfile>,
        selected_profile: Option<String>,
        cookie_count: usize,
    },
    PermissionDenied {
        message: String,
    },
    NotInstalled {
        message: String,
    },
    Error {
        message: String,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BinaryHealth {
    pub ytdlp_ok: bool,
    pub ytdlp_version: Option<String>,
    pub ytdlp_path: String,
    pub ffmpeg_ok: bool,
    pub ffmpeg_version: Option<String>,
    pub ffmpeg_path: String,
    pub ffprobe_ok: bool,
    pub ffprobe_path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiskUsage {
    pub managed_bytes: u64,
    pub linked_bytes: u64,
    pub temp_bytes: u64,
    pub thumbnail_bytes: u64,
    pub total_videos: u64,
    pub watched_bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppBootstrap {
    pub server_base_url: String,
    pub server_token: String,
    pub settings: Settings,
    pub binary_health: BinaryHealth,
    pub disk_usage: DiskUsage,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadProgressEvent {
    pub id: String,
    pub status: DownloadStatus,
    pub progress_pct: f64,
    pub speed_bytes_per_sec: Option<u64>,
    pub eta_sec: Option<u64>,
    pub downloaded_bytes: u64,
    pub total_bytes: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadStatusEvent {
    pub job: DownloadJob,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct OnlineUrlEvent {
    pub url: String,
    pub youtube_id: Option<String>,
    pub is_video_page: bool,
    pub matching_videos: Vec<Video>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ListVideosQuery {
    pub search: Option<String>,
    pub filter: LibraryFilter,
    pub sort: LibrarySort,
    pub collection_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WebviewBounds {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BrowserCookie {
    pub host: String,
    pub path: String,
    pub name: String,
    pub value: String,
    pub is_secure: bool,
    pub is_http_only: bool,
    pub expiry_epoch: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OptimizeProgressEvent {
    pub video_id: String,
    pub progress_pct: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", tag = "kind", content = "payload")]
pub enum CoreEvent {
    DownloadProgress(DownloadProgressEvent),
    DownloadStatus(DownloadStatusEvent),
    NetworkStatusChanged(NetworkStatus),
    OptimizeProgress(OptimizeProgressEvent),
    LibraryChanged,
}
