# TubeVault — Agent & Contributor Guide

## Workspace-Struktur

- `crates/tubevault-core/` — Reine Rust-Kernbibliothek (SQLite, `yt-dlp`, `ffmpeg`/`ffprobe`, Download-Queue, Manueller Import, Firefox-Cookie-Bridge, lokaler `axum`-HTTP-Range-Server, Konnektivitätsprüfung). **Keine Tauri-Abhängigkeit.**
- `src-tauri/` — Dünne macOS-Tauri-v2-Shell (IPC-Commands, Event-Forwarding, Multi-Webview-Steuerung für `"youtube"`, `WKHTTPCookieStore`-Injektion via `objc2-web-kit`).
- `src/` — Vue 3 + TypeScript + Tailwind CSS v4 Frontend.
- `docs/superpowers/specs/2026-11-26-tubevault-design.md` — Verbindliche Design-Spezifikation.
- `GLOSSARY.md` — Verbindliche Fachbegriffe für UI, Code und Doku.
- `docs/adr/` — Architektur-Entscheidungen im MADR-4-Format (für betroffene Bereiche bindend).

## Build- & Test-Kommandos

Rust liegt unter `~/.cargo/bin`:

```bash
export PATH="$HOME/.cargo/bin:$PATH"
cargo test --workspace
cargo build --manifest-path src-tauri/Cargo.toml
pnpm test -- --run
pnpm build
```

## Modul- & Sicherheitsgrenzen

1. **Vertragstreue:** Alle JSON-DTOs in `crates/tubevault-core/src/models.rs` nutzen `#[serde(rename_all = "camelCase")]` und müssen 1:1 zu `src/types/tubevault.ts` und `src/api/client.ts` passen.
2. **Untrusted Webview Isolation:** Die `"youtube"`-Child-WebView erhält **niemals** Tauri-IPC-Capabilities (`src-tauri/capabilities/default.json` gilt nur für `"main"`). URL-Tracking läuft ausschließlich in Rust über `WKWebView.URL`.
3. **Range-Server-Sicherheit:** Der lokale `axum`-Server bindet nur an `127.0.0.1:0`, prüft das Session-Token per Query/Header und löst Dateipfade ausschließlich über `video_id` aus SQLite auf (niemals rohe Pfadparameter).
4. **Sicheres Löschen:** Verwaltete Dateien (`is_managed_file = true`) landen im macOS-Papierkorb (`trash`); verlinkte Imports (`is_managed_file = false`) entfernen nur den DB-Eintrag + gecachte Thumbnails, niemals die Quelldatei.
5. **UI-Sprache:** Einheitlich Deutsch gemäß `GLOSSARY.md`.
