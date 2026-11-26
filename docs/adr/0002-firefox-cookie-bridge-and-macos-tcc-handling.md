---
status: accepted
date: 2026-11-26
decision-makers: [Simon]
---

# Firefox-Cookie-Bridge und explizite macOS-TCC-Behandlung

## Context and Problem Statement

Für den **Online-Modus** soll YouTube eingeloggt nutzbar sein, und `yt-dlp` soll eingeloggte/altersbeschränkte Inhalte laden können. Google blockiert jedoch häufig den direkten Login innerhalb eingebetteter `WKWebView`-Instanzen, und macOS TCC verweigert ohne **Festplattenvollzugriff (Full Disk Access)** den Zugriff auf `~/Library/Application Support/Firefox/` mit `Operation not permitted`.

## Decision Drivers

- Eingeloggt auf YouTube im Online-Modus und bei `yt-dlp`-Downloads mit Simons Standard-Browser (Firefox)
- Kein stilles Versagen bei fehlenden macOS-TCC-Berechtigungen
- Keine Lock-Konflikte, wenn Firefox gleichzeitig geöffnet ist
- Berechtigungsfreier Fallback für Nutzer ohne Full Disk Access

## Considered Options

- **Option A:** **Firefox-Cookie-Bridge** (temporäre Kopie von `cookies.sqlite` + WAL/SHM → Injektion in `WKHTTPCookieStore`) mit expliziter TCC-Prüfung + 1-Klick-Deep-Link zu macOS Full Disk Access + `cookies.txt`-Fallback
- **Option B:** Nur eingebetteter WebView-Login ohne Browser-Cookie-Import
- **Option C:** Nur manuell exportierte `cookies.txt` ohne Browser-Integration

## Decision Outcome

Chosen option: "**Option A: Firefox-Cookie-Bridge mit expliziter TCC-Behandlung**", because it leverages Firefox's unencrypted local cookie store when Full Disk Access is granted, avoids SQLite locks via temp copies, and still provides a zero-privilege `cookies.txt` fallback.

### Consequences

- Good: Nahtlos eingeloggtes YouTube im Online-Modus und konsistente `yt-dlp`-Authentifizierung ohne ständiges Cookie-Exportieren.
- Bad: Erfordert macOS-spezifischen `objc2-web-kit`-Code in `src-tauri/src/macos_cookies.rs` sowie einmalige Full-Disk-Access-Freigabe durch den Benutzer.
- Neutral / follow-ups: Temporäre Kopien von `cookies.sqlite` müssen sofort nach dem Auslesen wieder gelöscht werden; `youtube`-WebView darf nie Tauri-IPC erhalten.

### Confirmation

- Unit-Tests in `crates/tubevault-core/src/firefox.rs` testen `profiles.ini`-Parsing, temporäre SQLite-Kopie und strukturierte `FirefoxAccessStatus::PermissionDenied`-Rückgabe.
- `src-tauri` kompiliert sauber gegen macOS `WKHTTPCookieStore`.

## More Information

- Siehe `docs/superpowers/specs/2026-11-26-tubevault-design.md` und [ADR-0001](0001-tauri-v2-with-local-http-range-server.md).
