use std::process::Command;
use std::sync::Arc;
use tauri::{AppHandle, Manager, State};
use tubevault_core::models::*;
use tubevault_core::TubeVaultCore;

use crate::macos_cookies;
use crate::online_webview::{self, OnlineWebviewState, YOUTUBE_WEBVIEW_LABEL};

pub struct AppState {
    pub core: Arc<TubeVaultCore>,
    pub online: Arc<OnlineWebviewState>,
}

#[tauri::command]
pub async fn get_bootstrap(state: State<'_, AppState>) -> Result<AppBootstrap, String> {
    state.core.bootstrap().await.map_err(Into::into)
}

#[tauri::command]
pub async fn check_connectivity(state: State<'_, AppState>) -> Result<bool, String> {
    Ok(state.core.check_connectivity().await)
}

#[tauri::command]
pub async fn resume_pending_downloads_on_startup(state: State<'_, AppState>) -> Result<usize, String> {
    state
        .core
        .resume_pending_downloads_on_startup()
        .await
        .map_err(Into::into)
}

#[tauri::command]
pub async fn list_videos(
    state: State<'_, AppState>,
    query: ListVideosQuery,
) -> Result<Vec<Video>, String> {
    state.core.list_videos(query).await.map_err(Into::into)
}

#[tauri::command]
pub async fn get_video(state: State<'_, AppState>, id: String) -> Result<Video, String> {
    state.core.get_video(&id).await.map_err(Into::into)
}

#[tauri::command]
pub async fn update_watch_progress(
    state: State<'_, AppState>,
    id: String,
    position_sec: f64,
) -> Result<Video, String> {
    state
        .core
        .update_watch_progress(&id, position_sec)
        .await
        .map_err(Into::into)
}

#[tauri::command]
pub async fn set_video_watched(
    state: State<'_, AppState>,
    id: String,
    watched: bool,
) -> Result<Video, String> {
    state
        .core
        .set_video_watched(&id, watched)
        .await
        .map_err(Into::into)
}

#[tauri::command]
pub async fn delete_video(state: State<'_, AppState>, id: String) -> Result<(), String> {
    state.core.delete_video(&id).await.map_err(Into::into)
}

#[tauri::command]
pub async fn delete_videos_bulk(
    state: State<'_, AppState>,
    ids: Vec<String>,
) -> Result<u64, String> {
    state.core.delete_videos_bulk(ids).await.map_err(Into::into)
}

#[tauri::command]
pub async fn list_watched_for_cleanup(state: State<'_, AppState>) -> Result<Vec<Video>, String> {
    state.core.list_watched_for_cleanup().await.map_err(Into::into)
}

#[tauri::command]
pub async fn list_collections(state: State<'_, AppState>) -> Result<Vec<Collection>, String> {
    state.core.list_collections().await.map_err(Into::into)
}

#[tauri::command]
pub async fn create_collection(
    state: State<'_, AppState>,
    name: String,
) -> Result<Collection, String> {
    state.core.create_collection(name).await.map_err(Into::into)
}

#[tauri::command]
pub async fn rename_collection(
    state: State<'_, AppState>,
    id: String,
    name: String,
) -> Result<Collection, String> {
    state
        .core
        .rename_collection(id, name)
        .await
        .map_err(Into::into)
}

#[tauri::command]
pub async fn delete_collection(state: State<'_, AppState>, id: String) -> Result<(), String> {
    state.core.delete_collection(id).await.map_err(Into::into)
}

#[tauri::command]
pub async fn set_video_collections(
    state: State<'_, AppState>,
    video_id: String,
    collection_ids: Vec<String>,
) -> Result<Video, String> {
    state
        .core
        .set_video_collections(video_id, collection_ids)
        .await
        .map_err(Into::into)
}

#[tauri::command]
pub async fn probe_url(state: State<'_, AppState>, url: String) -> Result<ProbeResult, String> {
    state.core.probe_url(url).await.map_err(Into::into)
}

#[tauri::command]
pub async fn start_download(
    state: State<'_, AppState>,
    request: StartDownloadRequest,
) -> Result<DownloadJob, String> {
    state.core.start_download(request).await.map_err(Into::into)
}

#[tauri::command]
pub async fn list_downloads(state: State<'_, AppState>) -> Result<Vec<DownloadJob>, String> {
    state.core.list_downloads().await.map_err(Into::into)
}

#[tauri::command]
pub async fn pause_download(state: State<'_, AppState>, id: String) -> Result<DownloadJob, String> {
    state.core.pause_download(id).await.map_err(Into::into)
}

#[tauri::command]
pub async fn resume_download(state: State<'_, AppState>, id: String) -> Result<DownloadJob, String> {
    state.core.resume_download(id).await.map_err(Into::into)
}

#[tauri::command]
pub async fn cancel_download(state: State<'_, AppState>, id: String) -> Result<(), String> {
    state.core.cancel_download(id).await.map_err(Into::into)
}

#[tauri::command]
pub async fn retry_download(state: State<'_, AppState>, id: String) -> Result<DownloadJob, String> {
    state.core.retry_download(id).await.map_err(Into::into)
}

#[tauri::command]
pub async fn clear_finished_downloads(state: State<'_, AppState>) -> Result<u64, String> {
    state
        .core
        .clear_finished_downloads()
        .await
        .map_err(Into::into)
}

#[tauri::command]
pub async fn import_local_file(
    state: State<'_, AppState>,
    request: ImportFileRequest,
) -> Result<Video, String> {
    state
        .core
        .import_local_file(request)
        .await
        .map_err(Into::into)
}

#[tauri::command]
pub async fn enrich_video_from_url(
    state: State<'_, AppState>,
    video_id: String,
    url: String,
) -> Result<Video, String> {
    state
        .core
        .enrich_video_from_url(video_id, url)
        .await
        .map_err(Into::into)
}

#[tauri::command]
pub async fn optimize_video_to_mp4(
    state: State<'_, AppState>,
    video_id: String,
) -> Result<Video, String> {
    state
        .core
        .optimize_video_to_mp4(video_id)
        .await
        .map_err(Into::into)
}

#[tauri::command]
pub async fn get_settings(state: State<'_, AppState>) -> Result<Settings, String> {
    state.core.get_settings().await.map_err(Into::into)
}

#[tauri::command]
pub async fn update_settings(
    state: State<'_, AppState>,
    settings: Settings,
) -> Result<Settings, String> {
    state.core.update_settings(settings).await.map_err(Into::into)
}

#[tauri::command]
pub async fn check_binaries(state: State<'_, AppState>) -> Result<BinaryHealth, String> {
    state.core.check_binaries().await.map_err(Into::into)
}

#[tauri::command]
pub async fn get_disk_usage(state: State<'_, AppState>) -> Result<DiskUsage, String> {
    state.core.get_disk_usage().await.map_err(Into::into)
}

#[tauri::command]
pub async fn check_firefox_access(
    state: State<'_, AppState>,
    profile_override: Option<String>,
) -> Result<FirefoxAccessStatus, String> {
    let core = Arc::clone(&state.core);
    tokio::task::spawn_blocking(move || core.check_firefox_access(profile_override.as_deref()))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn list_firefox_profiles(
    state: State<'_, AppState>,
) -> Result<Vec<FirefoxProfile>, String> {
    let core = Arc::clone(&state.core);
    tokio::task::spawn_blocking(move || core.list_firefox_profiles())
        .await
        .map_err(|e| e.to_string())?
        .map_err(Into::into)
}

#[tauri::command]
pub async fn open_full_disk_access_settings() -> Result<(), String> {
    Command::new("open")
        .arg("x-apple.systempreferences:com.apple.preference.security?Privacy_AllFiles")
        .status()
        .map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub async fn reveal_in_finder(state: State<'_, AppState>, path: String) -> Result<(), String> {
    let canonical = state.core.verify_known_media_path(&path).await?;
    Command::new("open")
        .arg("-R")
        .arg("--")
        .arg(&canonical)
        .status()
        .map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub async fn open_in_external_player(
    state: State<'_, AppState>,
    path: String,
) -> Result<(), String> {
    let canonical = state.core.verify_known_media_path(&path).await?;
    // QuickTime (macOS-Standard) zeigt bei VP9/AV1 oft nur Ton. Daher zuerst VLC/IINA versuchen.
    for app in ["VLC", "IINA"] {
        let status = Command::new("open")
            .arg("-a")
            .arg(app)
            .arg("--")
            .arg(&canonical)
            .status();
        if matches!(status, Ok(s) if s.success()) {
            return Ok(());
        }
    }
    let status = Command::new("open")
        .arg("--")
        .arg(&canonical)
        .status()
        .map_err(|e| e.to_string())?;
    if status.success() {
        Ok(())
    } else {
        Err("Die Datei konnte nicht geöffnet werden. Installiere VLC oder IINA für alle Formate.".into())
    }
}

#[tauri::command]
pub async fn online_set_visible(
    app: AppHandle,
    state: State<'_, AppState>,
    visible: bool,
) -> Result<(), String> {
    online_webview::set_visible(&app, &state.core, &state.online, visible).await
}

#[tauri::command]
pub async fn online_set_bounds(
    app: AppHandle,
    state: State<'_, AppState>,
    bounds: WebviewBounds,
) -> Result<(), String> {
    online_webview::set_bounds(&app, &state.online, bounds)
}

#[tauri::command]
pub async fn online_navigate(
    app: AppHandle,
    state: State<'_, AppState>,
    url: String,
) -> Result<(), String> {
    let parsed: url::Url = url.parse().map_err(|e| format!("Ungültige URL: {e}"))?;
    if !online_webview::is_allowed_youtube_nav_url(&parsed) {
        return Err("Nur HTTPS-URLs auf YouTube/Google-Login sind erlaubt.".to_string());
    }
    let wv = online_webview::ensure_youtube_webview(&app, &state.core, &state.online)?;
    wv.navigate(parsed).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn online_go_back(app: AppHandle) -> Result<(), String> {
    let wv = app
        .get_webview(YOUTUBE_WEBVIEW_LABEL)
        .ok_or_else(|| "YouTube-WebView ist nicht aktiv".to_string())?;
    macos_cookies::go_back(&wv)
}

#[tauri::command]
pub async fn online_go_forward(app: AppHandle) -> Result<(), String> {
    let wv = app
        .get_webview(YOUTUBE_WEBVIEW_LABEL)
        .ok_or_else(|| "YouTube-WebView ist nicht aktiv".to_string())?;
    macos_cookies::go_forward(&wv)
}

#[tauri::command]
pub async fn online_reload(app: AppHandle) -> Result<(), String> {
    let wv = app
        .get_webview(YOUTUBE_WEBVIEW_LABEL)
        .ok_or_else(|| "YouTube-WebView ist nicht aktiv".to_string())?;
    wv.reload().map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn get_network_status(state: State<'_, AppState>) -> Result<NetworkStatus, String> {
    state.core.get_network_status().await.map_err(Into::into)
}

#[tauri::command]
pub async fn list_known_networks(
    state: State<'_, AppState>,
) -> Result<Vec<KnownNetworkRule>, String> {
    state.core.list_known_networks().await.map_err(Into::into)
}

#[tauri::command]
pub async fn upsert_known_network(
    state: State<'_, AppState>,
    rule: KnownNetworkRule,
) -> Result<KnownNetworkRule, String> {
    state.core.upsert_known_network(rule).await.map_err(Into::into)
}

#[tauri::command]
pub async fn delete_known_network(state: State<'_, AppState>, id: String) -> Result<(), String> {
    state.core.delete_known_network(id).await.map_err(Into::into)
}

#[tauri::command]
pub async fn override_download_network(
    state: State<'_, AppState>,
    id: String,
) -> Result<DownloadJob, String> {
    state.core.override_download_network(id).await.map_err(Into::into)
}

#[tauri::command]
pub async fn resume_all_downloads(state: State<'_, AppState>) -> Result<usize, String> {
    state.core.resume_all_downloads().await.map_err(Into::into)
}

#[tauri::command]
pub async fn online_sync_firefox_cookies(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<usize, String> {
    online_webview::sync_firefox_cookies(&app, &state.core, &state.online, true).await
}
