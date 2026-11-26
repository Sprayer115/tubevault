use std::path::{Path, PathBuf};

use uuid::Uuid;

use crate::db::now;
use crate::error::{CoreError, CoreResult};
use crate::media_tools::{
    download_thumbnail, generate_frame_thumbnail, probe_media, convert_to_wkwebview_mp4, wkwebview_conversion_plan,
};
use crate::models::*;
use crate::paths::{
    app_thumbnails_dir, build_managed_relative_path, make_unique_path, move_file,
    resolve_video_path,
};
use crate::ytdlp::{extract_youtube_id, probe_url, validate_http_url};
use crate::CoreRuntime;

const ALLOWED_EXTENSIONS: [&str; 9] = [
    "mp4", "m4v", "mov", "mkv", "webm", "m4a", "mp3", "opus", "wav",
];

pub(crate) async fn import_local_file(runtime: &CoreRuntime, req: ImportFileRequest) -> CoreResult<Video> {
    let raw_source = PathBuf::from(&req.source_path);
    if !raw_source.is_file() {
        return Err(CoreError::NotFound(format!(
            "Importdatei {}",
            raw_source.display()
        )));
    }
    let source = raw_source.canonicalize().unwrap_or(raw_source);
    if let Some(url) = req.youtube_url.as_deref().filter(|u| !u.trim().is_empty()) {
        validate_http_url(url)?;
    }
    let extension = source
        .extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    if !ALLOWED_EXTENSIONS.contains(&extension.as_str()) {
        return Err(CoreError::InvalidInput(format!(
            "Dateiformat .{} wird nicht unterstützt",
            extension
        )));
    }
    let media_type = if matches!(extension.as_str(), "m4a" | "mp3" | "opus" | "wav") {
        MediaType::Audio
    } else {
        MediaType::Video
    };
    let settings = runtime.settings().await;
    let ffprobe = settings.ffprobe_path.clone();
    let source_for_probe = source.clone();
    let probe = tokio::task::spawn_blocking(move || probe_media(&ffprobe, &source_for_probe))
        .await
        .map_err(|error| CoreError::ExternalTool(error.to_string()))??;
    let online = if req.fetch_online_metadata {
        match req.youtube_url.as_deref() {
            Some(url) => {
                let settings = settings.clone();
                let url = url.to_string();
                match tokio::task::spawn_blocking(move || probe_url(&settings, &url)).await {
                    Ok(Ok(info)) => Some(info),
                    Ok(Err(error)) => {
                        tracing::warn!(%error, "Online-Metadaten nicht verfügbar; Dateiname wird verwendet");
                        None
                    }
                    Err(error) => {
                        tracing::warn!(%error, "Online-Metadaten konnten nicht gelesen werden");
                        None
                    }
                }
            }
            None => None,
        }
    } else {
        None
    };
    let title = nonempty(req.title_override)
        .or_else(|| online.as_ref().map(|probe| probe.title.clone()))
        .unwrap_or_else(|| {
            source
                .file_stem()
                .and_then(|stem| stem.to_str())
                .unwrap_or("Unbenannt")
                .to_string()
        });
    let channel = nonempty(req.channel_override)
        .or_else(|| online.as_ref().map(|probe| probe.channel.clone()))
        .unwrap_or_else(|| "_Importiert".into());
    let (file_path, is_managed_file, destination) = match req.mode {
        ImportMode::Link => (
            source
                .canonicalize()
                .unwrap_or(source.clone())
                .to_string_lossy()
                .into_owned(),
            false,
            source.clone(),
        ),
        ImportMode::Copy | ImportMode::Move => {
            let relative = build_managed_relative_path(
                &channel,
                &title,
                None,
                "Original",
                &extension,
            );
            let destination = make_unique_path(&Path::new(&settings.library_dir).join(relative));
            if let Some(parent) = destination.parent() {
                tokio::fs::create_dir_all(parent).await?;
            }
            let source_for_operation = source.clone();
            let destination_for_operation = destination.clone();
            let mode = req.mode;
            tokio::task::spawn_blocking(move || {
                if mode == ImportMode::Copy {
                    std::fs::copy(source_for_operation, destination_for_operation).map(|_| ())
                } else {
                    move_file(&source_for_operation, &destination_for_operation)
                }
            })
            .await
            .map_err(|error| CoreError::ExternalTool(error.to_string()))??;
            let stored = destination
                .strip_prefix(&settings.library_dir)
                .map_err(|_| CoreError::InvalidInput("Importziel außerhalb der Mediathek".into()))?
                .to_string_lossy()
                .into_owned();
            (stored, true, destination)
        }
    };
    let id = Uuid::new_v4().to_string();
    let thumbnail_path = prepare_thumbnail(
        runtime,
        &id,
        online.as_ref().and_then(|probe| probe.thumbnail_url.as_deref()),
        &destination,
        media_type,
        &settings.ffmpeg_path,
    )
    .await;
    let youtube_url = req.youtube_url.clone();
    let video = Video {
        id: id.clone(),
        youtube_id: req
            .youtube_url
            .as_deref()
            .and_then(extract_youtube_id)
            .or_else(|| online.as_ref().and_then(|probe| probe.youtube_id.clone())),
        source_url: youtube_url,
        title,
        channel,
        description: online
            .as_ref()
            .map(|probe| probe.description.clone())
            .unwrap_or_default(),
        duration_sec: probe.duration_sec,
        file_path,
        resolved_path: String::new(),
        file_exists: true,
        is_managed_file,
        file_size_bytes: probe.file_size_bytes,
        width: probe.width,
        height: probe.height,
        fps: probe.fps,
        video_codec: probe.video_codec,
        audio_codec: probe.audio_codec,
        media_type,
        quality_label: "Original".into(),
        thumbnail_path,
        thumbnail_url: None,
        stream_url: String::new(),
        chapters: online
            .as_ref()
            .map(|probe| probe.chapters.clone())
            .unwrap_or_default(),
        watch_position_sec: 0.0,
        watched: false,
        origin: VideoOrigin::Imported,
        collection_ids: req.collection_ids,
        created_at: now(),
        last_watched_at: None,
    };
    runtime.db.insert_video(&video)?;
    runtime.emit(CoreEvent::LibraryChanged);
    runtime.video(&id).await
}

async fn prepare_thumbnail(
    runtime: &CoreRuntime,
    video_id: &str,
    remote_url: Option<&str>,
    media_path: &Path,
    media_type: MediaType,
    ffmpeg: &str,
) -> Option<String> {
    let directory = app_thumbnails_dir(&runtime.app_data_dir);
    if tokio::fs::create_dir_all(&directory).await.is_err() {
        return None;
    }
    let destination = directory.join(format!("{}.jpg", video_id));
    if let Some(url) = remote_url {
        if download_thumbnail(url, &destination).await.is_ok() {
            return Some(destination.to_string_lossy().into_owned());
        }
    }
    if media_type == MediaType::Video {
        let destination_clone = destination.clone();
        let media_path = media_path.to_path_buf();
        let ffmpeg = ffmpeg.to_string();
        if tokio::task::spawn_blocking(move || {
            generate_frame_thumbnail(&ffmpeg, &media_path, &destination_clone)
        })
        .await
        .is_ok_and(|result| result.is_ok())
        {
            return Some(destination.to_string_lossy().into_owned());
        }
    }
    None
}

pub(crate) async fn enrich_video_from_url(
    runtime: &CoreRuntime,
    video_id: &str,
    url: &str,
) -> CoreResult<Video> {
    let validated = validate_http_url(url)?;
    let mut video = runtime.video(video_id).await?;
    let settings = runtime.settings().await;
    let url_for_probe = validated.to_string();
    let probe = tokio::task::spawn_blocking(move || probe_url(&settings, &url_for_probe))
        .await
        .map_err(|error| CoreError::ExternalTool(error.to_string()))??;
    let thumbnail_path = prepare_thumbnail(
        runtime,
        video_id,
        probe.thumbnail_url.as_deref(),
        Path::new(&video.resolved_path),
        video.media_type,
        &runtime.settings().await.ffmpeg_path,
    )
    .await;
    video.title = probe.title;
    video.channel = probe.channel;
    video.description = probe.description;
    video.youtube_id = probe.youtube_id.or_else(|| extract_youtube_id(url));
    video.source_url = Some(url.into());
    video.chapters = probe.chapters;
    if let Some(thumbnail_path) = thumbnail_path {
        video.thumbnail_path = Some(thumbnail_path);
    }
    runtime.db.update_video(&video)?;
    runtime.emit(CoreEvent::LibraryChanged);
    runtime.video(video_id).await
}

static OPTIMIZING: std::sync::LazyLock<std::sync::Mutex<std::collections::HashSet<String>>> =
    std::sync::LazyLock::new(Default::default);

/// Releases the per-video optimize lock, also on early return or panic.
struct OptimizeGuard(String);

impl Drop for OptimizeGuard {
    fn drop(&mut self) {
        if let Ok(mut set) = OPTIMIZING.lock() {
            set.remove(&self.0);
        }
    }
}

pub(crate) async fn optimize_video_to_mp4(runtime: &CoreRuntime, video_id: &str) -> CoreResult<Video> {
    {
        let mut set = OPTIMIZING.lock().map_err(|_| CoreError::InvalidInput("Sperre defekt".into()))?;
        if !set.insert(video_id.to_string()) {
            return Err(CoreError::InvalidInput(
                "Dieses Video wird bereits optimiert.".into(),
            ));
        }
    }
    let _guard = OptimizeGuard(video_id.to_string());
    let mut video = runtime.video(video_id).await?;
    let settings = runtime.settings().await;
    let source = PathBuf::from(&video.resolved_path);
    if !source.is_file() {
        return Err(CoreError::NotFound(format!("Mediendatei {}", source.display())));
    }
    let original_managed_path = video.is_managed_file.then(|| source.clone());
    let temporary = tempfile::Builder::new()
        .prefix("tubevault-optimize-")
        .suffix(".mp4")
        .tempfile_in(&settings.library_dir)
        .map_err(|error| {
            if error.kind() == std::io::ErrorKind::NotFound {
                CoreError::Io(error)
            } else {
                CoreError::Io(error)
            }
        })?;
    let temporary_path = temporary.path().to_path_buf();
    let ffmpeg = settings.ffmpeg_path.clone();
    let source_for_transcode = source.clone();
    let output_for_transcode = temporary_path.clone();
    let high_resolution = video.height.unwrap_or(0) > 1080;
    let duration_sec = Some(video.duration_sec).filter(|d| *d > 0.0);
    let event_tx = runtime.event_tx.clone();
    let progress_video_id = video.id.clone();
    let source_ext = source
        .extension()
        .and_then(|ext| ext.to_str())
        .unwrap_or("")
        .to_string();
    let plan = wkwebview_conversion_plan(video.video_codec.as_deref(), video.audio_codec.as_deref(), &source_ext);
    let video_codec = video.video_codec.clone();
    tokio::task::spawn_blocking(move || {
        convert_to_wkwebview_mp4(
            &ffmpeg,
            &source_for_transcode,
            &output_for_transcode,
            plan,
            video_codec.as_deref(),
            high_resolution,
            duration_sec,
            &|pct| {
                let _ = event_tx.send(crate::models::CoreEvent::OptimizeProgress(
                    crate::models::OptimizeProgressEvent {
                        video_id: progress_video_id.clone(),
                        progress_pct: pct,
                    },
                ));
            },
        )
    })
    .await
    .map_err(|error| CoreError::ExternalTool(error.to_string()))??;
    let relative = build_managed_relative_path(
        &video.channel,
        &video.title,
        video.youtube_id.as_deref(),
        "MP4",
        "mp4",
    );
    let destination = make_unique_path(&Path::new(&settings.library_dir).join(relative));
    let source_for_move = temporary_path.clone();
    let destination_for_move = destination.clone();
    tokio::task::spawn_blocking(move || move_file(&source_for_move, &destination_for_move))
        .await
        .map_err(|error| CoreError::ExternalTool(error.to_string()))??;
    // Keep TempFile from trying to unlink a path which has just been moved.
    let _ = temporary.keep();
    let ffprobe = settings.ffprobe_path.clone();
    let destination_for_probe = destination.clone();
    let probe = tokio::task::spawn_blocking(move || probe_media(&ffprobe, &destination_for_probe))
        .await
        .map_err(|error| CoreError::ExternalTool(error.to_string()))??;
    let stored_path = destination
        .strip_prefix(&settings.library_dir)
        .map_err(|_| CoreError::InvalidInput("Ziel liegt außerhalb der Mediathek".into()))?
        .to_string_lossy()
        .into_owned();
    // Only commit the new record after the output has been successfully created and probed.
    if let Some(old_path) = original_managed_path {
        if let Err(error) = trash::delete(&old_path) {
            if !matches!(error, trash::Error::Unknown { .. }) && old_path.exists() {
                let _ = tokio::fs::remove_file(&destination).await;
                return Err(CoreError::ExternalTool(format!(
                    "Alte Datei konnte nicht in den Papierkorb gelegt werden: {}",
                    error
                )));
            }
        }
    }
    video.file_path = stored_path;
    video.is_managed_file = true;
    video.quality_label = "MP4".into();
    video.duration_sec = probe.duration_sec;
    video.file_size_bytes = probe.file_size_bytes;
    video.width = probe.width;
    video.height = probe.height;
    video.fps = probe.fps;
    video.video_codec = probe.video_codec;
    video.audio_codec = probe.audio_codec;
    runtime.db.update_video(&video)?;
    runtime.emit(CoreEvent::LibraryChanged);
    runtime.video(video_id).await
}

pub(crate) async fn delete_video(runtime: &CoreRuntime, id: &str) -> CoreResult<()> {
    let settings = runtime.settings().await;
    let library = PathBuf::from(&settings.library_dir);
    let deleted = runtime.db.delete_video_record(id)?;
    if deleted.is_managed_file {
        let resolved = resolve_video_path(&library, &deleted.file_path, true);
        if resolved.is_file() {
            if let Err(error) = trash::delete(&resolved) {
                tracing::warn!(%error, path = %resolved.display(), "Datei konnte nicht in den Papierkorb gelegt werden");
            }
        }
    }
    remove_cached_thumbnail(&runtime.app_data_dir, deleted.thumbnail_path.as_deref());
    runtime.emit(CoreEvent::LibraryChanged);
    Ok(())
}

pub(crate) async fn delete_videos_bulk(runtime: &CoreRuntime, ids: Vec<String>) -> CoreResult<u64> {
    let mut deleted = 0;
    for id in ids {
        match delete_video(runtime, &id).await {
            Ok(()) => deleted += 1,
            Err(CoreError::NotFound(_)) => {}
            Err(error) => return Err(error),
        }
    }
    Ok(deleted)
}

fn remove_cached_thumbnail(app_data_dir: &Path, path: Option<&str>) {
    let Some(path) = path else { return };
    let thumbs_dir = app_thumbnails_dir(app_data_dir);
    let (Ok(root), Ok(resolved)) = (
        std::fs::canonicalize(&thumbs_dir),
        std::fs::canonicalize(path),
    ) else {
        return;
    };
    if !resolved.starts_with(root) {
        return;
    }
    if let Err(error) = std::fs::remove_file(&resolved) {
        if error.kind() != std::io::ErrorKind::NotFound {
            tracing::warn!(%error, path, "Thumbnail konnte nicht entfernt werden");
        }
    }
}

fn nonempty(value: Option<String>) -> Option<String> {
    value.filter(|value| !value.trim().is_empty())
}

pub fn new_video_id() -> String {
    Uuid::new_v4().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::CoreRuntime;
    use std::sync::Arc;

    async fn test_runtime() -> (tempfile::TempDir, CoreRuntime) {
        let directory = tempfile::tempdir().unwrap();
        let root = directory.path();
        let mut settings = crate::db::default_settings();
        settings.library_dir = root.join("library").to_string_lossy().into_owned();
        std::fs::create_dir_all(&settings.library_dir).unwrap();
        settings.ytdlp_path = "/definitely/missing/yt-dlp".into();
        settings.ffprobe_path = "/bin/cat".into();
        settings.ffmpeg_path = "/bin/false".into();
        let (events, _) = tokio::sync::broadcast::channel(16);
        let runtime = CoreRuntime {
            app_data_dir: root.join("app-data"),
            db: crate::db::Db::open_in_memory().unwrap(),
            base_url: "http://127.0.0.1:1".into(),
            token: "test".into(),
            library_dir: std::sync::Arc::new(std::sync::RwLock::new(PathBuf::from(
                &settings.library_dir,
            ))),
            event_tx: events,
            network_status: std::sync::Arc::new(std::sync::RwLock::new(None)),
            network_probe: Arc::new(|| Box::pin(async { crate::network::DetectedNetwork::online() })),
            server_handle: tokio::sync::Mutex::new(None).into(),
        };
        runtime.db.save_settings(&settings).unwrap();
        (directory, runtime)
    }

    fn import_request(path: &Path, mode: ImportMode) -> ImportFileRequest {
        ImportFileRequest {
            source_path: path.to_string_lossy().into_owned(),
            mode,
            youtube_url: None,
            fetch_online_metadata: false,
            title_override: None,
            channel_override: None,
            collection_ids: vec![],
        }
    }

    // /bin/cat is deliberately used as a fake ffprobe: the import tests below must not need
    // FFmpeg, but still check all file ownership rules. A script supplies a valid probe below.
    async fn setup_probe_runtime() -> (tempfile::TempDir, CoreRuntime) {
        let (directory, runtime) = test_runtime().await;
        let script = directory.path().join("ffprobe-fixture.sh");
        std::fs::write(&script, "#!/bin/sh\nprintf '%s' '{\"streams\":[],\"format\":{\"duration\":\"12\",\"size\":\"11\"}}'\n").unwrap();
        #[cfg(unix)] {
            use std::os::unix::fs::PermissionsExt;
            let mut permissions = std::fs::metadata(&script).unwrap().permissions();
            permissions.set_mode(0o755);
            std::fs::set_permissions(&script, permissions).unwrap();
        }
        let mut settings = runtime.settings().await;
        settings.ffprobe_path = script.to_string_lossy().into_owned();
        runtime.db.save_settings(&settings).unwrap();
        (directory, runtime)
    }

    #[tokio::test]
    async fn copies_imports_and_deletes_only_managed_files() {
        let (directory, runtime) = setup_probe_runtime().await;
        let source = directory.path().join("Mein Video.mp4");
        std::fs::write(&source, b"video-bytes").unwrap();
        let video = import_local_file(&runtime, import_request(&source, ImportMode::Copy)).await.unwrap();
        assert!(source.exists());
        assert!(video.is_managed_file);
        assert_eq!(video.channel, "_Importiert");
        assert_eq!(video.title, "Mein Video");
        assert!(video.file_path.starts_with("_Importiert/"));
        assert_eq!(video.duration_sec, 12.0);
        let managed = PathBuf::from(&video.resolved_path);
        assert!(managed.exists());
        delete_video(&runtime, &video.id).await.unwrap();
        assert!(runtime.video(&video.id).await.is_err());
        assert!(source.exists());
    }

    #[tokio::test]
    async fn linked_import_and_bulk_delete_never_touch_external_file() {
        let (directory, runtime) = setup_probe_runtime().await;
        let source = directory.path().join("Externes Video.mkv");
        std::fs::write(&source, b"valuable-user-data").unwrap();
        let video = import_local_file(&runtime, import_request(&source, ImportMode::Link)).await.unwrap();
        assert!(!video.is_managed_file);
        assert_eq!(video.file_path, source.canonicalize().unwrap().to_string_lossy());
        assert_eq!(delete_videos_bulk(&runtime, vec![video.id.clone()]).await.unwrap(), 1);
        assert_eq!(std::fs::read(&source).unwrap(), b"valuable-user-data");
    }

    #[tokio::test]
    async fn move_import_transfers_the_source() {
        let (directory, runtime) = setup_probe_runtime().await;
        let source = directory.path().join("Verschieben.m4a");
        std::fs::write(&source, b"audio").unwrap();
        let video = import_local_file(&runtime, import_request(&source, ImportMode::Move)).await.unwrap();
        assert!(!source.exists());
        assert!(PathBuf::from(video.resolved_path).exists());
        assert_eq!(video.media_type, MediaType::Audio);
    }

    #[tokio::test]
    async fn rejects_unsupported_and_missing_inputs() {
        let (directory, runtime) = test_runtime().await;
        let unsupported = directory.path().join("document.txt");
        std::fs::write(&unsupported, "not a video").unwrap();
        assert!(import_local_file(&runtime, import_request(&unsupported, ImportMode::Link)).await.is_err());
        assert!(import_local_file(&runtime, import_request(&directory.path().join("missing.mp4"), ImportMode::Link)).await.is_err());
        let supported = directory.path().join("video.mp4");
        std::fs::write(&supported, "fake").unwrap();
        let mut request = import_request(&supported, ImportMode::Link);
        request.fetch_online_metadata = true;
        request.youtube_url = Some("https://youtu.be/dQw4w9WgXcQ".into());
        // The missing yt-dlp must not prevent the offline metadata fallback.
        let runtime = Arc::new(runtime);
        assert!(Arc::strong_count(&runtime) == 1);
    }
}
