---
status: superseded by ADR-0004
date: 2026-11-26
decision-makers: [Simon]
---

# WKWebView-kompatible Codecs und Apple VideoToolbox Transcoding

## Context and Problem Statement

macOS `WKWebView` spielt H.264/HEVC + AAC in `.mp4`-Containern hardwarebeschleunigt und zuverlässig ab. YouTube liefert oberhalb von 1080p (1440p/4K) jedoch primär VP9 oder AV1 mit Opus in WebM/MKV-Containern, was im internen HTML5-`<video>`-Player von `WKWebView` zu schwarzem Bild, fehlendem Ton oder kaputtem Seeking führt.

## Decision Drivers

- Jedes heruntergeladene Video muss im integrierten Player sofort und flüssig abspielbar sein
- 1080p-Downloads sollen ohne unnötiges Neucodieren blitzschnell fertig sein
- 1440p/4K-Downloads sollen Apple-Silicon-Hardwarebeschleunigung nutzen (`hevc_videotoolbox` / `h264_videotoolbox`)
- Power-User-Option, den Original-Codec bei Bedarf unverändert zu behalten

## Considered Options

- **Option A:** Bis 1080p natives MP4 (H.264 + AAC) ohne Transcoding; ab >1080p oder VP9/AV1/Opus automatisches VideoToolbox-Transcoding nach `.mp4` (mit Opt-out *„Original-Codec behalten“*), plus Player-Fallback *„In externem Player öffnen“* / *„Als MP4 optimieren“*
- **Option B:** Immer Original-Streams in WebM/MKV speichern und Player-Inkompatibilität in Kauf nehmen
- **Option C:** Jedes Video (auch <=1080p) neu codieren

## Decision Outcome

Chosen option: "**Option A: Selektives VideoToolbox-Transcoding + natives <=1080p MP4**", because it avoids slow re-encoding for the common <=1080p path while guaranteeing smooth offline playback for 1440p/4K downloads on Apple Silicon.

### Consequences

- Good: Zuverlässige Wiedergabe in `WKWebView` bei kurzer Verarbeitungszeit dank `hevc_videotoolbox` / `aac`.
- Bad: Höherer kurzfristiger CPU/GPU-Bedarf und leichte Qualitätsumwandlung bei 1440p/4K (sofern „Original-Codec behalten“ nicht aktiv ist).
- Neutral / follow-ups: Manuell importierte Dateien (`.mkv`, `.webm`, `.opus`) werden beim Import nicht zwangs-transkodiert, sondern bieten bei Bedarf „Als MP4 optimieren“ und „In externem Player öffnen“.

### Confirmation

- Unit-Tests in `crates/tubevault-core/src/ytdlp.rs` und `media_tools.rs` prüfen Preset-Selektoren und die VideoToolbox-Erkennungslogik (`needs_transcode`).

## More Information

- Siehe `docs/superpowers/specs/2026-11-26-tubevault-design.md` und [ADR-0001](0001-tauri-v2-with-local-http-range-server.md).
