use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tauri::{
    webview::NewWindowResponse, AppHandle, Emitter, EventTarget, LogicalPosition, LogicalSize,
    Manager, WebviewBuilder, WebviewUrl,
};
use tubevault_core::models::{OnlineUrlEvent, WebviewBounds};
use tubevault_core::TubeVaultCore;

use crate::macos_cookies;

pub const YOUTUBE_WEBVIEW_LABEL: &str = "youtube";
pub const MAIN_WEBVIEW_LABEL: &str = "main";
pub const SAFARI_MACOS_UA: &str = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.0 Safari/605.1.15";
const YOUTUBE_DATA_STORE_ID: [u8; 16] = *b"TubeVaultYTStore";

pub fn is_allowed_youtube_nav_url(url: &url::Url) -> bool {
    if url.scheme() != "https" {
        return false;
    }
    let Some(url::Host::Domain(host)) = url.host() else {
        return false;
    };
    let host = host.to_ascii_lowercase();
    matches!(
        host.as_str(),
        "youtube.com"
            | "youtu.be"
            | "youtube-nocookie.com"
            | "google.com"
            | "accounts.google.com"
            | "consent.google.com"
            | "myaccount.google.com"
    ) || host.ends_with(".youtube.com")
        || host.ends_with(".youtube-nocookie.com")
        || host.ends_with(".google.com")
        || host.starts_with("accounts.google.")
        || host.starts_with("consent.google.")
}

pub struct OnlineWebviewState {
    pub visible: AtomicBool,
    pub bounds: Mutex<WebviewBounds>,
    last_emitted: Mutex<Option<(String, Vec<String>)>>,
}

impl Default for OnlineWebviewState {
    fn default() -> Self {
        Self {
            visible: AtomicBool::new(false),
            bounds: Mutex::new(WebviewBounds {
                x: 0.0,
                y: 92.0,
                width: 1280.0,
                height: 728.0,
            }),
            last_emitted: Mutex::new(None),
        }
    }
}

/// The main webview insets its HTML below the title bar; the native YouTube webview does not.
/// All DOM-measured Y coordinates therefore need this offset added.
fn top_inset(app: &AppHandle) -> f64 {
    app.get_webview(MAIN_WEBVIEW_LABEL)
        .map(|main| macos_cookies::top_inset(&main))
        .unwrap_or(0.0)
}

pub fn ensure_youtube_webview(
    app: &AppHandle,
    _core: &Arc<TubeVaultCore>,
    state: &OnlineWebviewState,
) -> Result<tauri::Webview, String> {
    if let Some(wv) = app.get_webview(YOUTUBE_WEBVIEW_LABEL) {
        return Ok(wv);
    }

    let window = app
        .get_window("main")
        .ok_or_else(|| "Hauptfenster nicht gefunden".to_string())?;

    let b = state
        .bounds
        .lock()
        .map_err(|_| "Bounds-Lock fehlgeschlagen".to_string())?
        .clone();

    let url: url::Url = "https://www.youtube.com"
        .parse()
        .map_err(|e| format!("Ungültige Start-URL: {e}"))?;

    let builder = WebviewBuilder::new(YOUTUBE_WEBVIEW_LABEL, WebviewUrl::External(url))
        .user_agent(SAFARI_MACOS_UA)
        .data_store_identifier(YOUTUBE_DATA_STORE_ID)
        .on_navigation(|nav_url| is_allowed_youtube_nav_url(nav_url))
        .on_new_window(|_url, _features| NewWindowResponse::Deny);

    let wv = window
        .add_child(
            builder,
            LogicalPosition::new(b.x.max(0.0), b.y.max(0.0) + top_inset(app)),
            LogicalSize::new(b.width.max(100.0), b.height.max(100.0)),
        )
        .map_err(|e| format!("YouTube-WebView konnte nicht erstellt werden: {e}"))?;

    if !state.visible.load(Ordering::Relaxed) {
        let _ = wv.hide();
    }

    Ok(wv)
}

pub fn set_bounds(app: &AppHandle, state: &OnlineWebviewState, bounds: WebviewBounds) -> Result<(), String> {
    if let Ok(mut guard) = state.bounds.lock() {
        *guard = bounds.clone();
    }
    if let Some(wv) = app.get_webview(YOUTUBE_WEBVIEW_LABEL) {
        wv.set_position(LogicalPosition::new(bounds.x.max(0.0), bounds.y.max(0.0) + top_inset(app)))
            .map_err(|e| e.to_string())?;
        wv.set_size(LogicalSize::new(
            bounds.width.max(1.0),
            bounds.height.max(1.0),
        ))
        .map_err(|e| e.to_string())?;
    }
    Ok(())
}

pub async fn set_visible(
    app: &AppHandle,
    core: &Arc<TubeVaultCore>,
    state: &OnlineWebviewState,
    visible: bool,
) -> Result<(), String> {
    if !visible {
        state.visible.store(false, Ordering::SeqCst);
        if let Some(wv) = app.get_webview(YOUTUBE_WEBVIEW_LABEL) {
            let _ = wv.eval(
                "document.querySelectorAll('video,audio').forEach(el => { try { el.pause(); } catch (_) {} });",
            );
            wv.hide().map_err(|e| e.to_string())?;
        }
        return Ok(());
    }

    let wv = ensure_youtube_webview(app, core, state)?;
    let bounds = state
        .bounds
        .lock()
        .map(|g| g.clone())
        .unwrap_or(WebviewBounds {
            x: 0.0,
            y: 92.0,
            width: 1280.0,
            height: 728.0,
        });

    let was_visible = state.visible.swap(true, Ordering::SeqCst);
    let _ = wv.set_position(LogicalPosition::new(bounds.x.max(0.0), bounds.y.max(0.0) + top_inset(app)));
    let _ = wv.set_size(LogicalSize::new(bounds.width.max(1.0), bounds.height.max(1.0)));
    wv.show().map_err(|e| e.to_string())?;

    if !was_visible {
        let _ = sync_firefox_cookies(app, core, state, true).await;
    }

    Ok(())
}

pub async fn sync_firefox_cookies(
    app: &AppHandle,
    core: &Arc<TubeVaultCore>,
    state: &OnlineWebviewState,
    reload_after: bool,
) -> Result<usize, String> {
    let settings = core.get_settings().await.map_err(|e| e.to_string())?;
    let profile_override = settings.firefox_profile.clone();
    let core_clone = Arc::clone(core);

    let cookies = tokio::task::spawn_blocking(move || {
        core_clone.read_firefox_youtube_cookies(profile_override.as_deref())
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())?;

    let has_yt_login = cookies.iter().any(|c| {
        (c.host == "youtube.com" || c.host == ".youtube.com" || c.host.ends_with(".youtube.com"))
            && matches!(
                c.name.as_str(),
                "LOGIN_INFO" | "SID" | "SAPISID" | "__Secure-1PSID"
            )
    });

    // If Firefox has no authenticated `.youtube.com` session cookies, keep any existing
    // `WKHTTPCookieStore` YouTube session intact instead of overwriting `.youtube.com` cookies.
    let cookies_to_inject = if has_yt_login {
        cookies
    } else {
        cookies
            .into_iter()
            .filter(|c| !(c.host == "youtube.com" || c.host == ".youtube.com" || c.host.ends_with(".youtube.com")))
            .collect()
    };

    let wv = ensure_youtube_webview(app, core, state)?;
    let count = macos_cookies::inject_cookies_into_wkwebview(&wv, cookies_to_inject)?;
    if reload_after {
        let _ = wv.reload();
    }
    Ok(count)
}

pub fn spawn_url_poller(
    app: AppHandle,
    core: Arc<TubeVaultCore>,
    state: Arc<OnlineWebviewState>,
) {
    tauri::async_runtime::spawn(async move {
        let mut interval = tokio::time::interval(Duration::from_millis(500));
        loop {
            interval.tick().await;
            if !state.visible.load(Ordering::Relaxed) {
                continue;
            }
            let Some(yt_wv) = app.get_webview(YOUTUBE_WEBVIEW_LABEL) else {
                continue;
            };
            let Ok(url) = yt_wv.url() else {
                continue;
            };
            let url_str = url.to_string();
            let youtube_id = TubeVaultCore::extract_youtube_id(&url_str);
            let is_video_page = youtube_id.is_some();

            let matching_videos = if let Some(ref yt_id) = youtube_id {
                core.find_videos_by_youtube_id(yt_id)
                    .await
                    .unwrap_or_default()
            } else {
                Vec::new()
            };

            let match_ids: Vec<String> = matching_videos.iter().map(|v| v.id.clone()).collect();

            let changed = state
                .last_emitted
                .lock()
                .map(|mut guard| {
                    let next = (url_str.clone(), match_ids.clone());
                    if guard.as_ref() == Some(&next) {
                        false
                    } else {
                        *guard = Some(next);
                        true
                    }
                })
                .unwrap_or(false);

            if changed {
                let payload = OnlineUrlEvent {
                    url: url_str,
                    youtube_id,
                    is_video_page,
                    matching_videos,
                };
                let _ = app.emit_to(
                    EventTarget::webview(MAIN_WEBVIEW_LABEL),
                    "online-url-changed",
                    payload,
                );
            }
        }
    });
}
