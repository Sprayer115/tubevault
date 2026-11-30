# TubeVault Glossar

Verbindliche Fachbegriffe für UI-Texte, Rust-Module, TypeScript-Typen und Dokumentation.

| Begriff (DE) | Code-Begriff / Symbol | Bedeutung |
|---|---|---|
| **Mediathek** | `Library`, `videos` | Gesamtheit aller lokal gespeicherten und verlinkten Videos/Audio-Dateien in TubeVault. |
| **Mediathek-Ordner** | `library_dir` | Konfigurierbarer Basisordner auf der Festplatte (Standard: `~/Movies/TubeVault/`), in dem verwaltete Mediendateien liegen. |
| **Verwaltete Datei** | `is_managed_file = true` | Eine durch Download oder Kopie/Verschieben innerhalb von `library_dir` abgelegte Datei mit **relativem Pfad** in SQLite; beim Löschen landet sie im macOS-Papierkorb. |
| **Verlinkter Import** | `is_managed_file = false` | Eine manuell importierte Datei mit **absolutem Pfad** außerhalb von `library_dir`; beim Entfernen aus TubeVault bleibt die Datei unangetastet. |
| **Sammlung** | `Collection`, `collections` | Benutzerdefinierte Liste/Ordner zur Organisation von Videos (Many-to-Many). |
| **Online-Modus** | `Online Mode`, `youtube` Webview | Eingebetteter YouTube-Browser im selben Fenster mit Session-Cookies und Download-Leiste. |
| **Offline-Modus** | `Offline Mode` | Rein lokale Mediathek- und Player-Ansicht ohne passive Netzwerkanfragen. |
| **Firefox-Cookie-Bridge** | `firefox`, `macos_cookies` | Liest YouTube/Google-Cookies aus einer temporären Kopie von Firefox' `cookies.sqlite` und injiziert sie in den `WKHTTPCookieStore` der `youtube`-WebView. |
| **Qualitäts-Preset** | `QualityPreset`, `QualityPresetOption` | Vordefinierte Auswahl (*Beste (bis 4K)*, *1080p*, *720p*, *480p*, *Nur Audio (M4A)*). |
| **Arbeitsordner** | `.tmp/<download_id>/` | Versteckter Zwischenordner unter `<library_dir>/.tmp/` für pausier- und fortsetzbare `yt-dlp --continue`-Downloads. Bleibt bei „Neu versuchen" erhalten, damit die Wiederaufnahme bei der bereits geladenen Stelle beginnt. |
| **Pausengrund** | `pauseReason` | Grund eines pausierten Downloads: `manual`, `offline`, `networkBlocked` oder `errorBackoff`. |
| **Fehler-Backoff** | `pauseReason = errorBackoff`, `retryCount`, `nextRetryAt` | Automatische Wiederholung nach einem temporären Netzwerkfehler mit wachsender Wartezeit (5 s bis 10 min); der Fortschritt bleibt erhalten. |
| **Erlaubtes Netzwerk** | `NetworkStatus`, `known_networks` | Netzwerkregel, die Downloads nur in freigegebenen WLANs erlaubt; sonst pausieren sie mit `pauseReason = networkBlocked`, bis ein erlaubtes Netzwerk verfügbar ist. |
| **Mini-Player** | `MiniPlayer` | Persistente kompakte Wiedergabeleiste am unteren Fensterrand, wenn während der Wiedergabe zurück in Mediathek oder Downloads gewechselt wird. |
| **Kapitel** | `Chapter`, `chapters_json` | Zeitmarken (`title`, `startSec`, `endSec`) eines Videos aus YouTube-Metadaten, sichtbar in Player-Zeitleiste und Kapitelliste. |
| **Weiterschauen** | `InProgress`, `watch_position_sec` | Angefangene, noch nicht als gesehen markierte Videos (`watch_position_sec > 0 && !watched`). |
| **Gesehene aufräumen** | `CleanupView` | Ansicht bereits gesehener Videos, absteigend nach Dateigröße sortiert, zum gezielten Speicherfreigeben. |
