---
status: accepted
date: 2026-11-26
decision-makers: [Simon]
---

# Tauri v2 mit lokalem HTTP-Range-Server statt Pure-Rust-GUI

## Context and Problem Statement

TubeVault soll als natives macOS-Desktop-Fenster laufen, eine flüssige Mediathek- und Player-UX bieten, Videos direkt im Fenster abspielen und gleichzeitig einen eingebetteten YouTube-Browser (**Online-Modus**) bereitstellen. Eine reine Rust-GUI (`iced`/`egui`) müsste Videowiedergabe und Web-Browsing per C-FFI (`libmpv` + externes Browser-Fenster) mühsam einbetten, während Tauri v2 `WKWebView` nutzt, bei dem direkte `file://`- oder Custom-Protocol-Streams oft kein zuverlässiges HTTP-Range-Seeking liefern.

## Decision Drivers

- Natives macOS-Fenster (~15 MB Bundle) ohne Electron-Overhead
- Komplette Kernlogik in Rust (`crates/tubevault-core`), testbar ohne GUI-Shell
- Sofortiges, ruckelfreies Seeking im integrierten Player (`206 Partial Content`)
- Eingebetteter YouTube-Online-Modus im selben Fenster ohne Tauri-IPC-Risiko für Drittseiten

## Considered Options

- **Option A:** Tauri v2 (Multi-Webview) + entkoppeltes `tubevault-core` + lokaler `axum`-HTTP-Range-Server (`127.0.0.1:0` mit Session-Token)
- **Option B:** 100 % Pure-Rust-GUI (`iced` / `egui`) + `libmpv` FFI
- **Option C:** Reine lokale Web-App (`axum` + System-Browser)

## Decision Outcome

Chosen option: "**Option A: Tauri v2 + lokaler HTTP-Range-Server**", because it combines native macOS window ergonomics and Multi-Webview Online Mode with rapid Vue 3 UI polish and reliable HTTP Range streaming, while keeping all business logic portable inside `crates/tubevault-core`.

### Consequences

- Good: Saubere Trennung zwischen `tubevault-core` (reines Rust) und `src-tauri` (Shell); `206 Partial Content` funktioniert deterministisch in `WKWebView`; `Option C` bleibt bei Bedarf leicht ableitbar.
- Bad: Abhängigkeit von Tauri v2 `unstable` Multi-Webview-API und `WKWebView`-Codec-Grenzen (gelöst über ADR-0003).
- Neutral / follow-ups: Der Range-Server darf nur Dateien aus der SQLite-Mediathek über deren `video_id` + gültigen Session-Token ausliefern (keine beliebigen Dateipfade).

### Confirmation

- `cargo test -p tubevault-core` prüft HTTP `206 Partial Content` Range-Antworten und Token-Ablehnung (`401`/`403`) gegen den laufenden `axum`-Router.
- `src-tauri/capabilities/default.json` erlaubt Tauri-IPC ausschließlich für `"main"`, niemals für `"youtube"`.

## More Information

- Siehe `docs/superpowers/specs/2026-11-26-tubevault-design.md` und [ADR-0003](0003-wkwebview-codec-and-videotoolbox-strategy.md).
