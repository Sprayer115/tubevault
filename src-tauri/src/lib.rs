mod commands;
mod macos_cookies;
mod online_webview;

use std::sync::Arc;
use tauri::{
    window::WindowBuilder, Emitter, LogicalPosition, LogicalSize, Manager, WebviewBuilder,
    WebviewUrl, WindowEvent,
};
use tracing_subscriber::EnvFilter;
use tubevault_core::models::CoreEvent;
use tubevault_core::TubeVaultCore;

use crate::commands::AppState;
use crate::online_webview::{OnlineWebviewState, MAIN_WEBVIEW_LABEL};

#[cfg(target_os = "macos")]
fn set_macos_dock_icon() {
    use objc2::AnyThread;
    use objc2_app_kit::{NSApplication, NSImage};
    use objc2_foundation::{MainThreadMarker, NSData};

    if let Some(mtm) = MainThreadMarker::new() {
        let bytes: &[u8] = include_bytes!("../icons/icon.png");
        let data = NSData::with_bytes(bytes);
        if let Some(image) = NSImage::initWithData(NSImage::alloc(), &data) {
            let ns_app = NSApplication::sharedApplication(mtm);
            unsafe { ns_app.setApplicationIconImage(Some(&image)) };
        }
    }
}

pub fn run() {
    let _ = tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .try_init();

    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            #[cfg(target_os = "macos")]
            set_macos_dock_icon();

            let app_data_dir = app
                .path()
                .app_data_dir()
                .unwrap_or_else(|_| std::env::temp_dir().join("com.tubevault.app"));

            let core = tauri::async_runtime::block_on(TubeVaultCore::init(app_data_dir))
                .expect("TubeVaultCore initialization failed");
            let online = Arc::new(OnlineWebviewState::default());

            app.manage(AppState {
                core: Arc::clone(&core),
                online: Arc::clone(&online),
            });

            let initial_w = 1280.0_f64;
            let initial_h = 820.0_f64;

            let window = WindowBuilder::new(app, "main")
                .title("TubeVault")
                .inner_size(initial_w, initial_h)
                .min_inner_size(960.0, 640.0)
                .build()?;

            let main_webview = window.add_child(
                WebviewBuilder::new(MAIN_WEBVIEW_LABEL, WebviewUrl::App("index.html".into())),
                LogicalPosition::new(0.0, 0.0),
                LogicalSize::new(initial_w, initial_h),
            )?;

            let main_wv_resize = main_webview.clone();
            let win_resize = window.clone();
            window.on_window_event(move |event| {
                if let WindowEvent::Resized(physical_size) = event {
                    let scale = win_resize.scale_factor().unwrap_or(1.0);
                    let logical = physical_size.to_logical::<f64>(scale);
                    let _ = main_wv_resize.set_position(LogicalPosition::new(0.0, 0.0));
                    let _ = main_wv_resize.set_size(LogicalSize::new(
                        logical.width.max(1.0),
                        logical.height.max(1.0),
                    ));
                }
            });

            // Forward core events strictly to the trusted `main` UI webview.
            let mut rx = core.subscribe_events();
            let app_events = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                let target = tauri::EventTarget::webview(MAIN_WEBVIEW_LABEL);
                while let Ok(evt) = rx.recv().await {
                    match evt {
                        CoreEvent::DownloadProgress(payload) => {
                            let _ = app_events.emit_to(target.clone(), "download-progress", payload);
                        }
                        CoreEvent::DownloadStatus(payload) => {
                            let _ = app_events.emit_to(target.clone(), "download-status", payload);
                        }
                        CoreEvent::OptimizeProgress(payload) => {
                            let _ = app_events.emit_to(target.clone(), "optimize-progress", payload);
                        }
                        CoreEvent::LibraryChanged => {
                            let _ = app_events.emit_to(target.clone(), "library-changed", ());
                        }
                        CoreEvent::NetworkStatusChanged(payload) => {
                            let _ = app_events.emit_to(target.clone(), "network-status-changed", payload);
                        }
                    }
                }
            });

            online_webview::spawn_url_poller(
                app.handle().clone(),
                Arc::clone(&core),
                Arc::clone(&online),
            );

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_bootstrap,
            commands::check_connectivity,
            commands::resume_pending_downloads_on_startup,
            commands::list_videos,
            commands::get_video,
            commands::update_watch_progress,
            commands::set_video_watched,
            commands::delete_video,
            commands::delete_videos_bulk,
            commands::list_watched_for_cleanup,
            commands::list_collections,
            commands::create_collection,
            commands::rename_collection,
            commands::delete_collection,
            commands::set_video_collections,
            commands::probe_url,
            commands::start_download,
            commands::list_downloads,
            commands::pause_download,
            commands::resume_download,
            commands::cancel_download,
            commands::retry_download,
            commands::clear_finished_downloads,
            commands::import_local_file,
            commands::enrich_video_from_url,
            commands::optimize_video_to_mp4,
            commands::get_settings,
            commands::update_settings,
            commands::check_binaries,
            commands::get_disk_usage,
            commands::check_firefox_access,
            commands::list_firefox_profiles,
            commands::open_full_disk_access_settings,
            commands::reveal_in_finder,
            commands::open_in_external_player,
            commands::online_set_visible,
            commands::online_set_bounds,
            commands::online_navigate,
            commands::online_go_back,
            commands::online_go_forward,
            commands::online_reload,
            commands::online_sync_firefox_cookies,
            commands::get_network_status,
            commands::list_known_networks,
            commands::upsert_known_network,
            commands::delete_known_network,
            commands::override_download_network,
            commands::resume_all_downloads,
        ])
        .run(tauri::generate_context!())
        .expect("error while running TubeVault");
}
