# TubeVault — Design-Spezifikation

**Datum:** 2026-11-26  
**Repository:** `Sprayer115/tubevault` (privat)  
**Zielplattform:** macOS (Apple Silicon `arm64`)  
**UI-Sprache:** Deutsch  

---

## 1. Ziel & Motivation

TubeVault ist eine dauerhafte, schnelle, lokale macOS-Desktop-Anwendung für den Offline-Alltag (z. B. unterwegs ohne WLAN). Du lädst YouTube-Einzelvideos in selbst gewählter Qualität herunter, verfolgst den Download-Fortschritt live, schaust sie direkt in der App mit einem intuitiven Player an und verwaltest deine lokale Mediathek sauber.

Wenn eine Internetverbindung besteht, lässt sich im selben Fenster nahtlos in den **Online-Modus** umschalten: Du surfst eingeloggt auf YouTube und startest Downloads direkt vom aktuell angesehenen Video — oder wechselst bei bereits vorhandenen Videos mit einem Klick direkt in die lokale Wiedergabe. Bereits manuell heruntergeladene Dateien lassen sich per Dialog oder Drag & Drop inklusive optionaler YouTube-Link-Verknüpfung in dieselbe Mediathek aufnehmen.

---

## 2. Ziele, Nicht-Ziele & Anti-Ziele

### Ziele (v1)
- **Eigenes macOS-Fenster (Tauri v2):** Komplette Kernlogik in purem Rust (`crates/tubevault-core`), schlanke native Shell (`src-tauri`) und Vue-3/TypeScript-Oberfläche (`src/`).
- **Startverhalten & Konnektivität:**
  - Startet immer im **Online-Modus** mit einem nicht-blockierenden Netzwerk-Check (`<= 1,5 s` gegen `https://www.youtube.com/generate_204`).
  - Ohne Internet schaltet TubeVault automatisch in den **Offline-Modus** mit dezenter Leiste (*„Offline erkannt — Mediathek geöffnet · Erneut prüfen“*).
  - Mit Internet werden persistierte offene/unterbrochene Downloads aus der vorherigen Session automatisch fortgesetzt; startet die App offline, wartet die Warteschlange selbst auf eine erlaubte Verbindung und läuft ohne Nutzereingriff weiter.
- **Einzel-Video-Download mit Custom Quality (`yt-dlp` + `ffmpeg`):**
  - 5 schnelle **Qualitäts-Presets**: *Beste (bis 4K)*, *1080p*, *720p*, *480p*, *Nur Audio (M4A)* — jeweils mit geschätzter Dateigröße und Hinweis, falls Hardware-Transcoding nötig wird.
  - Aufklappbare **Experten-Formatwahl** (Stream-Liste: `format_id`, Auflösung, FPS, Video-/Audio-Codec, Dateigröße).
  - Kapitel-Metadaten via `--embed-chapters` + Speicherung in `videos.chapters_json`.
  - Optionaler **SponsorBlock**-Schalter in den Einstellungen (Standard: aus; aktiviert `--sponsorblock-mark default`).
  - Keine Untertitel-Logik und keine Bulk-Playlist-Downloads in v1.
- **Echtes Pause/Fortsetzen & Live-Warteschlange:**
  - Laufende Downloads laden in den versteckten **Arbeitsordner** `<library_dir>/.tmp/<download_id>/` mit `yt-dlp --continue`.
  - Live-Fortschritt: Prozent, Geschwindigkeit (MB/s), ETA, Phase (`queued`, `probing`, `downloading`, `processing`, `paused`, `completed`, `failed`, `cancelled`) plus `pauseReason` (`manual`, `offline`, `networkBlocked`, `errorBackoff`) und `nextRetryAt`.
  - Aktionen: Pausieren, Fortsetzen, Neu versuchen (setzt aus den vorhandenen `.part`-Dateien fort), Abbrechen & löschen (löscht `.tmp/<download_id>/` sauber), Fertige leeren.
  - **Automatischer Neuversuch:** Netzwerkfehler (DNS, Timeouts, Resets, HTTP 5xx/429) werden unbegrenzt mit wachsender Wartezeit erneut versucht (`retryCount`, `nextRetryAt`; 5 s bis 10 min), ohne den Fortschritt zurückzusetzen; bei fehlender Verbindung pausiert der Job mit `pauseReason = offline` bzw. `networkBlocked` und läuft automatisch weiter, sobald ein erlaubtes Netzwerk verfügbar ist. Nur dauerhafte Fehler (Video nicht verfügbar/privat, Format nicht verfügbar, `ffmpeg`-Fehler, Speicherplatz) führen sofort zu `failed`. `yt-dlp` selbst bekommt nur ein kurzes Retry-Budget (`--retries 3`, `--fragment-retries 3`).
  - Konfigurierbare Parallelität (Standard: `2`).
  - Queue-Thumbnails werden lokal gecacht, sodass die Offline-Ansicht null passive Netzwerkanfragen stellt.
- **Authentifizierung & Firefox-Cookie-Bridge:**
  - Standard-Cookie-Quelle für `yt-dlp` ist **Firefox** (`--cookies-from-browser firefox[:profile]`), umschaltbar auf Chrome, Safari, `cookies.txt` oder Aus.
  - Automatische Erkennung des Standard-Firefox-Profils über `profiles.ini` plus Profil-Dropdown in den Einstellungen.
  - Beim Eintritt in den Online-Modus (und per *„Session neu laden“*) kopiert TubeVault `cookies.sqlite` (+ `-wal`/`-shm`) in ein temporäres Verzeichnis, liest YouTube/Google-Cookies und injiziert sie in den `WKHTTPCookieStore` der eingebetteten YouTube-WebView.
  - Bei macOS-TCC-Sperre (`PermissionDenied` / `Operation not permitted`) zeigt TubeVault einen klaren 1-Klick-Dialog zum Öffnen der macOS-Einstellungen (*Datenschutz & Sicherheit → Festplattenvollzugriff*) plus `cookies.txt`-Fallback.
- **Online-Modus (Tauri v2 Multi-Webview):**
  - Eingebettete `youtube`-Child-WebView über dem Hauptinhaltsbereich mit eigenem persistenten Datenverzeichnis (`~/Library/Application Support/com.tubevault.app/youtube-webview/`) und macOS-Safari-User-Agent.
  - Keine Tauri-IPC-Rechte für `youtube.com`; URL-Erkennung erfolgt sicher in Rust durch Pollen von `WKWebView.URL.absoluteString` (alle 500 ms, nur wenn sichtbar).
  - Schlanke Online-Top-Leiste: Zurück, Vor, Neu laden, erkannter Video-Status, **„▶ Offline abspielen“** (wenn `youtube_id` lokal vorhanden), **„↓ Dieses Video laden“** bzw. **„Weitere Qualität laden“**, **„Session neu laden“**.
  - Beim Wechsel zurück in den Offline-Modus oder beim Öffnen eines Modals pausiert die YouTube-WebView alle `<video>`/`<audio>`-Elemente und wird ausgeblendet (kein Audio-Leak, keine z-Order-Überdeckung).
- **Integrierter Offline-Player & Mini-Player:**
  - Lokaler Rust-HTTP-Range-Server (`axum` auf `127.0.0.1:0` mit zufälligem Session-Token, `206 Partial Content` + Pfad-Whitelist/Traversal-Schutz).
  - Immer dunkle Cinema-Bühne, automatische Fortsetzungsposition (`watch_position_sec`), automatisch als gesehen markiert ab `>= 90 %`.
  - Playback-Speed (`0,5×` bis `2,0×`), Kapitelmarker in der Zeitleiste + klickbare Kapitelliste, Tastenkürzel (`Space`, `J`, `K`, `L`, `←`, `→`, `F`, `M`).
  - Persistenter **Mini-Player** am unteren Rand beim Zurücknavigieren in Mediathek/Queue.
  - Fallback bei nicht abspielbarem Format: *„In externem Player öffnen“* und *„Als MP4 optimieren“*.
- **Mediathek, Sammlungen, Import & Aufräumen:**
  - Mehrere Einträge pro `youtube_id` erlaubt (z. B. 1080p-Video + Nur-Audio-M4A), mit Badge *„Bereits in Mediathek“*.
  - Suche (Titel/Kanal), Filter (*Alle / Ungesehen / Angefangen / Gesehen / Nur Audio / Importiert*), Sortierung (*Neueste / Titel / Dauer / Größe*), Grid/Listen-Ansicht.
  - **Sammlungen** (Many-to-Many) mit Erstellen/Umbenennen/Löschen und Mehrfachzuweisung.
  - **„Gesehene aufräumen“**: Gesehene Videos nach Dateigröße absteigend sortiert, Mehrfachauswahl mit freigebbarem Speicherplatz und Bestätigungsdialog.
  - **Manueller Import** (Dateidialog + Drag & Drop): `.mp4`, `.m4v`, `.mov`, `.mkv`, `.webm`, `.m4a`, `.mp3`, `.opus`, `.wav`. Standard: Kopie in Mediathek-Ordner (optional *Verschieben* oder *Nur verlinken*). Optionale YouTube-URL-Verknüpfung (online Metadaten/Thumbnail abrufbar, ohne bestehende Dateien zu verschieben). `ffprobe` liest Technikdaten, `ffmpeg` erzeugt ein Frame-Thumbnail falls nötig.

### Nicht-Ziele (v1)
- Bulk-Download ganzer YouTube-Playlists oder automatischer Kanal-Sync.
- Untertitel-Download oder WebVTT-Track-Verwaltung.
- Cloud-Sync, Multi-User oder Video-Schnittfunktionen.
- Notizen/Timestamps pro Video (erst v2).

### Anti-Ziele
- Schwarzes Bild, fehlender Ton oder kaputtes Seeking in `WKWebView` durch unpassende Codecs.
- Versehentliches Löschen externer Benutzerdateien bei *verlinkten Imports*.
- Hängender App-Start ohne Internet oder passive Netzwerkanfragen im Offline-Modus.

---

## 3. Rahmenbedingungen, Speicherorte & Codecs

- **Plattform:** macOS Apple Silicon (`arm64`), `yt-dlp`, `ffmpeg`, `ffprobe`, `pnpm`, `rustup`/`cargo`.
- **Daten & Caches:** `~/Library/Application Support/com.tubevault.app/`
  - `tubevault.sqlite` (SQLite mit `WAL` + `foreign_keys = ON`)
  - `thumbnails/` (lokal gecachte Video- & Queue-Thumbnails)
  - `youtube-webview/` (persistenter WebView-Speicher)
- **Verwaltete Mediendateien:** konfigurierbares `library_dir` (Standard: `~/Movies/TubeVault/`):
  - Geladene Videos: `<Kanal>/<Titel> [<youtube_id>] (<Qualität>).<ext>`
  - Kanal-lose Imports: `_Importiert/<Titel> (<Qualität>).<ext>`
  - Laufende Downloads: `.tmp/<download_id>/`
  - Dateinamen & Kanalnamen werden bereinigt (`/ : * ? " < > |` entfernt, führende/abschließende Punkte & Leerzeichen entfernt, max. 120 Zeichen).
  - Verwaltete Pfade werden in SQLite **relativ zu `library_dir`** gespeichert — damit lässt sich der gesamte Ordner später z. B. auf eine externe SSD verschieben.
- **Löschregeln:**
  - **Verwaltete Datei (`is_managed_file = true`):** wird in den macOS-Papierkorb verschoben (`trash`-Crate), Thumbnail + DB-Zeile werden gelöscht.
  - **Verlinkter Import (`is_managed_file = false`):** nur gecachtes Thumbnail + DB-Zeile werden entfernt; die Originaldatei bleibt unberührt.
- **WKWebView-Codec-Strategie:**
  - `<= 1080p`: bevorzugt direkt MP4 (`avc1` H.264 + `mp4a` AAC) ohne Neucodierung.
  - AV1 und andere nicht abspielbare Codecs: automatische Umwandlung nach `.mp4` über Apple Hardware-Encoder (`hevc_videotoolbox` + `aac`, Fallback `h264_videotoolbox`), sofern *„Original-Codec behalten“* nicht aktiviert ist. VP9/H.264/HEVC mit falschem Container oder Opus-Audio werden nur umverpackt (Video-Stream bleibt unverändert), VP9 in MP4 mit AAC läuft nativ; 4K wird bevorzugt als VP9 geladen (siehe ADR-0004, ersetzt ADR-0003).
  - Nur Audio: `.m4a` (AAC).

---

## 4. Architektur & Datenmodell

- **Cargo-Workspace:**
  - `crates/tubevault-core`: Reine Rust-Bibliothek (ohne Tauri-Abhängigkeit) mit `models`, `error`, `paths`, `db`, `media_tools`, `ytdlp`, `queue`, `importer`, `firefox`, `server`, `connectivity`, `lib` (`TubeVaultCore`).
  - `src-tauri`: Dünne Tauri-v2-Desktop-Shell (`commands`, `online_webview`, `macos_cookies`, `lib`).
  - `src/`: Vue 3 + TypeScript + Tailwind CSS v4 Oberfläche.
- **SQLite-Tabellen:**
  - `videos` (inkl. `chapters_json`, `is_managed_file`, relative/absolute `file_path`, `watch_position_sec`, `watched`, `origin`)
  - `downloads` (inkl. `temp_dir`, `local_thumbnail_path`, `include_sponsorblock`, `keep_original_codec`, `status`, `progress_pct`, `speed_bytes_per_sec`, `eta_sec`)
  - `collections` + `video_collections`
  - `settings` (Key-Value-Store)
