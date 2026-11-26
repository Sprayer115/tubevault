#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT_DIR"

export PATH="$HOME/.cargo/bin:$PATH"

pnpm tauri build --bundles app

APP_BUNDLE=""
for candidate in \
  "$ROOT_DIR/target/release/bundle/macos/TubeVault.app" \
  "$ROOT_DIR/src-tauri/target/release/bundle/macos/TubeVault.app"; do
  if [[ -d "$candidate" ]]; then
    APP_BUNDLE="$candidate"
    break
  fi
done

if [[ -z "$APP_BUNDLE" ]]; then
  echo "Error: TubeVault.app bundle not found after build." >&2
  exit 1
fi

DEST_APP="/Applications/TubeVault.app"

rm -rf "$DEST_APP"
ditto "$APP_BUNDLE" "$DEST_APP"

/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister -f "$DEST_APP"

echo "Installed $APP_BUNDLE -> $DEST_APP and refreshed LaunchServices."
