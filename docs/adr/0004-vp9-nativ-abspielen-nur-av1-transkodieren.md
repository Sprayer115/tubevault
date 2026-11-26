---
status: accepted
date: 2026-11-26
decision-makers: [Simon]
supersedes: ADR-0003
---

# VP9 nativ abspielen, nur nicht abspielbare Codecs transkodieren

## Context and Problem Statement

ADR-0003 nahm an, dass `WKWebView` oberhalb von 1080p (VP9/AV1/Opus) schwarzes Bild liefert, und transkodierte deshalb jedes Video mit mehr als 1080p sowie jedes VP9/AV1/Opus-Video per VideoToolbox nach MP4. Ein Test mit der echten `WKWebView` auf einem Apple M2 (2026-11-26) widerlegt das für VP9: 4K-H.264, 4K-VP9 in MP4 (AAC) und 4K-VP9 in WebM (Opus) werden abgespielt; **4K-AV1 wird abgelehnt** (`MEDIA_ERR_SRC_NOT_SUPPORTED`, kein AV1-Hardware-Decoder im M2). YouTube-4K ist meist auch als VP9 verfügbar. Das Transkodieren eines 4K-AV1-Videos (54 min) dauert auf dem M2 etwa 25 Minuten, weil die AV1-Software-Dekodierung der Engpass ist.

## Decision Drivers

- 4K soll verfügbar sein, wenn YouTube es anbietet
- Neue Downloads sollen ohne lange Wartezeit abspielbar sein
- Der integrierte Player darf nie ein schwarzes Bild zeigen
- Umwandlung nur dort, wo sie zwingend nötig ist (Zeit, Qualitätsverlust, Plattenplatz)

## Considered Options

- **Option A:** VP9 nativ abspielen; nur AV1 (und andere nicht abspielbare Codecs) transkodieren; nicht passende Container/Audiospuren nur umverpacken
- **Option B:** ADR-0003 unverändert beibehalten (alles über 1080p transkodieren)
- **Option C:** Parallel zum Download transkodieren

## Decision Outcome

Chosen option: "**Option A**", weil sie 4K ohne Wartezeit liefert und die Umwandlung auf AV1 beschränkt, den einzigen im Test abgelehnten Codec. Option C scheidet aus: YouTube liefert Video und Audio als getrennte Streams, die erst am Ende zusammengeführt werden, und die CPU-Dekodierung bleibt der Engpass.

### Consequences

- Good: 4K-Downloads (VP9) sind sofort nach dem Zusammenführen abspielbar; Umverpacken statt Transkodieren dauert Sekunden.
- Good: Das Preset *Beste (bis 4K)* bevorzugt VP9 mit AAC vor AV1.
- Bad: VP9 wird in `WKWebView` per Software dekodiert; die Flüssigkeit bei 4K60 ist nicht gemessen. Bei Rucklern bleibt *Als MP4 optimieren* (VideoToolbox) als Ausweg.
- Bad: Ist nur AV1 verfügbar, wird weiterhin transkodiert (langsam).
- Neutral / follow-ups: Die Regel „> 1080p transkodieren“ entfällt. ADR-0003 ist ersetzt.

### Confirmation

Unit-Tests in `crates/tubevault-core/src/media_tools.rs` (`wkwebview_conversion_plan`) und `crates/tubevault-core/src/ytdlp.rs` (Preset-Selektoren, `needs_transcode`).

## More Information

- Ersetzt [ADR-0003](0003-wkwebview-codec-and-videotoolbox-strategy.md).
- Revisit-Trigger: Wiedergabetest mit echtem 4K60-VP9 auf Apple Silicon ergibt Ruckeln.
