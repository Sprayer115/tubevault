# TubeVault

Lokale macOS-Desktop-Anwendung (Rust + Tauri v2 + Vue 3) zum Herunterladen, Anschauen und Verwalten von YouTube-Videos im Offline-Alltag — inklusive umschaltbarem **Online-Modus** mit Firefox-Session-Cookies.

## Features

- **Custom-Quality-Downloads (`yt-dlp` + `ffmpeg`):** Presets (*Beste bis 4K*, *1080p*, *720p*, *480p*, *Nur Audio M4A*) + aufklappbare Experten-Formatwahl.
- **Echtes Pause/Fortsetzen:** Downloads laufen in `.tmp/<download_id>/` mit `yt-dlp --continue` und werden beim Online-Start automatisch fortgesetzt.
- **Integrierter Player & Mini-Player:** Lokaler Rust-HTTP-Range-Server (`206 Partial Content`), automatische Fortsetzungsposition (*Weiterschauen*), YouTube-Kapitelmarker, Speed-Steuerung (`0,5×–2,0×`), Tastenkürzel.
- **Umschaltbarer Online-/Offline-Modus:** Eingebetteter YouTube-Browser im selben Fenster mit automatischer **Firefox-Cookie-Bridge** und direktem *„▶ Offline abspielen“* / *„↓ Dieses Video laden“*.
- **Verwaltung & manueller Import:** Sammlungen, *Gesehene aufräumen*, Drag-&-Drop-Import (Kopieren / Verschieben / Nur verlinken) mit optionaler YouTube-Link-Verknüpfung.

## Voraussetzungen (macOS Apple Silicon)

- Rust (`rustup` / `cargo`)
- Node.js & `pnpm`
- Homebrew-Tools: `yt-dlp`, `ffmpeg`, `ffprobe`

```bash
brew install yt-dlp ffmpeg
```

## Entwicklung & Build

```bash
export PATH="$HOME/.cargo/bin:$PATH"
pnpm install
pnpm tauri dev
```

Tests & Checks:

```bash
export PATH="$HOME/.cargo/bin:$PATH"
cargo test --workspace
pnpm test -- --run
pnpm build
```

Release-Build:

```bash
export PATH="$HOME/.cargo/bin:$PATH"
pnpm tauri build
```

## Hinweis zu Firefox-Cookies (macOS Full Disk Access)

macOS schützt `~/Library/Application Support/Firefox/` über TCC. Damit TubeVault (und `yt-dlp`) direkt auf deine Firefox-Cookies zugreifen kann, erteile TubeVault (bzw. deinem Terminal bei `pnpm tauri dev`) unter **Systemeinstellungen → Datenschutz & Sicherheit → Festplattenvollzugriff** die Berechtigung — oder nutze die in den Einstellungen integrierte `cookies.txt`-Option als Alternative.

## Architektur & Doku

- Design-Spezifikation: [docs/superpowers/specs/2026-11-26-tubevault-design.md](docs/superpowers/specs/2026-11-26-tubevault-design.md)
- Verbindliches Glossar: [GLOSSARY.md](GLOSSARY.md)
- Architektur-Entscheidungen (ADRs): [docs/adr/README.md](docs/adr/README.md)
