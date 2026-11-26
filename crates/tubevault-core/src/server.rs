use std::ops::RangeInclusive;
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, RwLock};

use axum::body::Body;
use axum::extract::{Path as AxumPath, Query, State};
use axum::http::{header, HeaderMap, HeaderValue, Method, StatusCode};
use axum::response::Response;
use axum::routing::get;
use axum::Router;
use futures_util::TryStreamExt;
use serde::Deserialize;
use tokio::io::{AsyncReadExt, AsyncSeekExt, SeekFrom};
use tokio::task::JoinHandle;
use tokio_util::io::ReaderStream;
use tower_http::cors::CorsLayer;
use uuid::Uuid;

use crate::db::Db;
use crate::error::CoreResult;
use crate::paths::resolve_video_path;

#[derive(Clone)]
struct ServerState {
    db: Arc<Db>,
    library_dir: Arc<RwLock<PathBuf>>,
    thumbnails_dir: Arc<PathBuf>,
    token: Arc<String>,
}

#[derive(Deserialize)]
struct TokenQuery {
    token: Option<String>,
}

pub fn build_router<D, L, T, S>(
    db: D,
    library_dir: L,
    thumbnails_dir: T,
    token: S,
) -> Router
where
    D: Into<Arc<Db>>,
    L: AsRef<Path>,
    T: AsRef<Path>,
    S: Into<String>,
{
    build_router_shared(
        db.into(),
        Arc::new(RwLock::new(library_dir.as_ref().to_path_buf())),
        thumbnails_dir.as_ref().to_path_buf(),
        token.into(),
    )
}

pub fn build_router_shared(
    db: Arc<Db>,
    library_dir: Arc<RwLock<PathBuf>>,
    thumbnails_dir: PathBuf,
    token: String,
) -> Router {
    let state = ServerState {
        db,
        library_dir,
        thumbnails_dir: Arc::new(thumbnails_dir),
        token: Arc::new(token),
    };
    let origins = [
        HeaderValue::from_static("tauri://localhost"),
        HeaderValue::from_static("http://tauri.localhost"),
        HeaderValue::from_static("https://tauri.localhost"),
        HeaderValue::from_static("http://localhost:1420"),
    ];
    Router::new()
        .route("/media/{video_id}", get(media))
        .route("/thumbnails/{filename}", get(thumbnail))
        .layer(
            CorsLayer::new()
                .allow_origin(origins)
                .allow_methods([Method::GET, Method::HEAD, Method::OPTIONS]),
        )
        .with_state(state)
}

pub async fn start_server(
    db: Db,
    library_dir: Arc<RwLock<PathBuf>>,
    thumbnails_dir: PathBuf,
) -> CoreResult<(String, String, JoinHandle<()>)> {
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await?;
    let address = listener.local_addr()?;
    let token = Uuid::new_v4().to_string();
    let base_url = format!("http://{}", address);
    let router = build_router_shared(Arc::new(db), library_dir, thumbnails_dir, token.clone());
    let handle = tokio::spawn(async move {
        if let Err(error) = axum::serve(listener, router).await {
            tracing::error!(%error, "Lokaler Medienserver beendet");
        }
    });
    Ok((base_url, token, handle))
}

fn authorized(query: &TokenQuery, headers: &HeaderMap, expected: &str) -> bool {
    query.token.as_deref() == Some(expected)
        || headers
            .get("x-tubevault-token")
            .and_then(|value| value.to_str().ok())
            == Some(expected)
}

async fn media(
    State(state): State<ServerState>,
    AxumPath(video_id): AxumPath<String>,
    Query(query): Query<TokenQuery>,
    headers: HeaderMap,
) -> Response {
    if !authorized(&query, &headers, &state.token) {
        return empty_response(StatusCode::UNAUTHORIZED);
    }
    let library_dir = match state.library_dir.read() {
        Ok(guard) => guard.clone(),
        Err(_) => return empty_response(StatusCode::INTERNAL_SERVER_ERROR),
    };
    let video = match state.db.get_video(&video_id, &library_dir, "", "") {
        Ok(video) => video,
        Err(_) => return empty_response(StatusCode::NOT_FOUND),
    };
    let path = resolve_video_path(&library_dir, &video.file_path, video.is_managed_file);
    let serve_path = if video.is_managed_file {
        // Canonicalization also blocks a symlink inside the library pointing outside it.
        let (Ok(root), Ok(resolved)) = (
            tokio::fs::canonicalize(&library_dir).await,
            tokio::fs::canonicalize(&path).await,
        ) else {
            return empty_response(StatusCode::NOT_FOUND);
        };
        if !resolved.starts_with(root) {
            return empty_response(StatusCode::NOT_FOUND);
        }
        resolved
    } else {
        path
    };
    serve_file(
        serve_path,
        headers.get(header::RANGE).and_then(|value| value.to_str().ok()),
        false,
    )
    .await
}

async fn thumbnail(
    State(state): State<ServerState>,
    AxumPath(filename): AxumPath<String>,
    Query(query): Query<TokenQuery>,
    headers: HeaderMap,
) -> Response {
    if !authorized(&query, &headers, &state.token) {
        return empty_response(StatusCode::UNAUTHORIZED);
    }
    let mut components = Path::new(&filename).components();
    let valid = matches!(components.next(), Some(Component::Normal(_)))
        && components.next().is_none()
        && !filename.contains(['/', '\\'])
        && filename != ".."
        && !filename.is_empty();
    if !valid {
        return empty_response(StatusCode::BAD_REQUEST);
    }
    let path = state.thumbnails_dir.join(&filename);
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase);
    if !matches!(ext.as_deref(), Some("jpg" | "jpeg" | "png" | "webp")) {
        return empty_response(StatusCode::NOT_FOUND);
    }
    let (Ok(root), Ok(resolved)) = (
        tokio::fs::canonicalize(&*state.thumbnails_dir).await,
        tokio::fs::canonicalize(&path).await,
    ) else {
        return empty_response(StatusCode::NOT_FOUND);
    };
    if !resolved.starts_with(root) {
        return empty_response(StatusCode::NOT_FOUND);
    }
    serve_file(resolved, None, true).await
}

async fn serve_file(path: PathBuf, range: Option<&str>, image: bool) -> Response {
    let mut file = match tokio::fs::File::open(&path).await {
        Ok(file) => file,
        Err(_) => return empty_response(StatusCode::NOT_FOUND),
    };
    let length = match file.metadata().await {
        Ok(metadata) if metadata.is_file() => metadata.len(),
        _ => return empty_response(StatusCode::NOT_FOUND),
    };
    let mut status = StatusCode::OK;
    let mut content_range = None;
    let body_length = if let Some(range) = range {
        match parse_range(range, length) {
            Ok(requested) => {
                let start = *requested.start();
                let end = *requested.end();
                if let Err(_) = file.seek(SeekFrom::Start(start)).await {
                    return empty_response(StatusCode::INTERNAL_SERVER_ERROR);
                }
                status = StatusCode::PARTIAL_CONTENT;
                content_range = Some(format!("bytes {}-{}/{}", start, end, length));
                end - start + 1
            }
            Err(()) => {
                let mut response = empty_response(StatusCode::RANGE_NOT_SATISFIABLE);
                response.headers_mut().insert(
                    header::CONTENT_RANGE,
                    HeaderValue::from_str(&format!("bytes */{}", length))
                        .unwrap_or(HeaderValue::from_static("bytes */0")),
                );
                return response;
            }
        }
    } else {
        length
    };
    let stream = ReaderStream::new(file.take(body_length)).map_err(std::io::Error::other);
    let mut response = Response::new(Body::from_stream(stream));
    *response.status_mut() = status;
    response.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static(content_type(&path)),
    );
    response.headers_mut().insert(
        header::CONTENT_LENGTH,
        HeaderValue::from_str(&body_length.to_string()).unwrap_or(HeaderValue::from_static("0")),
    );
    if !image {
        response.headers_mut().insert(
            header::ACCEPT_RANGES,
            HeaderValue::from_static("bytes"),
        );
    }
    if let Some(content_range) = content_range {
        response.headers_mut().insert(
            header::CONTENT_RANGE,
            HeaderValue::from_str(&content_range).unwrap_or(HeaderValue::from_static("bytes 0-0/0")),
        );
    }
    response
}

fn parse_range(value: &str, file_length: u64) -> Result<RangeInclusive<u64>, ()> {
    let specification = value.trim().strip_prefix("bytes=").ok_or(())?;
    if specification.contains(',') || file_length == 0 {
        return Err(());
    }
    let (start, end) = specification.trim().split_once('-').ok_or(())?;
    if start.trim().is_empty() {
        let suffix = end.trim().parse::<u64>().map_err(|_| ())?;
        if suffix == 0 {
            return Err(());
        }
        let length = suffix.min(file_length);
        return Ok((file_length - length)..=(file_length - 1));
    }
    let start = start.trim().parse::<u64>().map_err(|_| ())?;
    let end = if end.trim().is_empty() {
        file_length - 1
    } else {
        end.trim().parse::<u64>().map_err(|_| ())?.min(file_length - 1)
    };
    if start > end || start >= file_length {
        return Err(());
    }
    Ok(start..=end)
}

fn content_type(path: &Path) -> &'static str {
    match path
        .extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase()
        .as_str()
    {
        "mp4" | "m4v" => "video/mp4",
        "mov" => "video/quicktime",
        "webm" => "video/webm",
        "mkv" => "video/x-matroska",
        "m4a" => "audio/mp4",
        "mp3" => "audio/mpeg",
        "opus" => "audio/ogg",
        "wav" => "audio/wav",
        "jpg" | "jpeg" => "image/jpeg",
        "png" => "image/png",
        "webp" => "image/webp",
        _ => "application/octet-stream",
    }
}

fn empty_response(status: StatusCode) -> Response {
    let mut response = Response::new(Body::empty());
    *response.status_mut() = status;
    response
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::*;
    use axum::http::Request;
    use http_body_util::BodyExt;
    use tower::ServiceExt;

    async fn body(response: Response) -> Vec<u8> {
        response.into_body().collect().await.unwrap().to_bytes().to_vec()
    }

    fn setup() -> (tempfile::TempDir, Router) {
        let directory = tempfile::tempdir().unwrap();
        let library = directory.path().join("library");
        let thumbnails = directory.path().join("thumbnails");
        std::fs::create_dir_all(library.join("Kanal")).unwrap();
        std::fs::create_dir_all(&thumbnails).unwrap();
        std::fs::write(library.join("Kanal/video.mp4"), b"0123456789").unwrap();
        std::fs::write(thumbnails.join("video.jpg"), b"jpeg").unwrap();
        let db = Db::open_in_memory().unwrap();
        db.insert_video(&Video {
            id: "video".into(), youtube_id: None, source_url: None, title: "Video".into(), channel: "Kanal".into(),
            description: String::new(), duration_sec: 10.0, file_path: "Kanal/video.mp4".into(),
            resolved_path: String::new(), file_exists: true, is_managed_file: true, file_size_bytes: 10,
            width: None, height: None, fps: None, video_codec: None, audio_codec: None,
            media_type: MediaType::Video, quality_label: "HD".into(), thumbnail_path: Some("video.jpg".into()),
            thumbnail_url: None, stream_url: String::new(), chapters: vec![], watch_position_sec: 0.0,
            watched: false, origin: VideoOrigin::Imported, collection_ids: vec![], created_at: "now".into(), last_watched_at: None,
        }).unwrap();
        let router = build_router(db, &library, &thumbnails, "secret");
        (directory, router)
    }

    fn request(uri: &str, range: Option<&str>) -> Request<Body> {
        let mut request = Request::builder().uri(uri);
        if let Some(range) = range {
            request = request.header(header::RANGE, range);
        }
        request.body(Body::empty()).unwrap()
    }

    #[tokio::test]
    async fn streams_full_media_and_rejects_invalid_tokens() {
        let (_directory, router) = setup();
        let response = router.clone().oneshot(request("/media/video?token=secret", None)).await.unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(response.headers()[header::CONTENT_TYPE], "video/mp4");
        assert_eq!(response.headers()[header::ACCEPT_RANGES], "bytes");
        assert_eq!(body(response).await, b"0123456789");
        for uri in ["/media/video?token=wrong", "/media/video", "/thumbnails/video.jpg?token=no"] {
            let response = router.clone().oneshot(request(uri, None)).await.unwrap();
            assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
        }
    }

    #[tokio::test]
    async fn supports_all_single_range_forms() {
        let (_directory, router) = setup();
        for (range, expected, content_range) in [
            ("bytes=2-5", &b"2345"[..], "bytes 2-5/10"),
            ("bytes=7-", &b"789"[..], "bytes 7-9/10"),
            ("bytes=-3", &b"789"[..], "bytes 7-9/10"),
            ("bytes=0-100", &b"0123456789"[..], "bytes 0-9/10"),
        ] {
            let response = router.clone().oneshot(request("/media/video?token=secret", Some(range))).await.unwrap();
            assert_eq!(response.status(), StatusCode::PARTIAL_CONTENT);
            assert_eq!(response.headers()[header::CONTENT_RANGE], content_range);
            assert_eq!(response.headers()[header::CONTENT_LENGTH].to_str().unwrap(), expected.len().to_string());
            assert_eq!(body(response).await, expected);
        }
        let response = router.oneshot(request("/media/video?token=secret", Some("bytes=10-"))).await.unwrap();
        assert_eq!(response.status(), StatusCode::RANGE_NOT_SATISFIABLE);
        assert_eq!(response.headers()[header::CONTENT_RANGE], "bytes */10");
    }

    #[tokio::test]
    async fn serves_thumbnails_and_rejects_traversal_and_missing_files() {
        let (_directory, router) = setup();
        let response = router.clone().oneshot(request("/thumbnails/video.jpg?token=secret", None)).await.unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(response.headers()[header::CONTENT_TYPE], "image/jpeg");
        assert_eq!(body(response).await, b"jpeg");
        for uri in [
            "/thumbnails/..%2Fsecret?token=secret",
            "/thumbnails/%2E%2E%5Csecret?token=secret",
            "/thumbnails/%2E%2E?token=secret",
            "/thumbnails/a%2Fb.jpg?token=secret",
        ] {
            let response = router.clone().oneshot(request(uri, None)).await.unwrap();
            assert_eq!(response.status(), StatusCode::BAD_REQUEST, "{}", uri);
        }
        let response = router.clone().oneshot(request("/thumbnails/missing.jpg?token=secret", None)).await.unwrap();
        assert_eq!(response.status(), StatusCode::NOT_FOUND);
        let response = router.oneshot(request("/media/missing?token=secret", None)).await.unwrap();
        assert_eq!(response.status(), StatusCode::NOT_FOUND);
    }

    #[test]
    fn range_parser_rejects_malformed_ranges() {
        for value in ["", "items=0-1", "bytes=one-two", "bytes=1-2,4-5", "bytes=-0"] {
            assert!(parse_range(value, 10).is_err());
        }
        assert_eq!(parse_range("bytes=0-0", 10).unwrap(), 0..=0);
        assert!(parse_range("bytes=0-0", 0).is_err());
    }
}
