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
SIGN_IDENTITY="TubeVault Local Signing"
KEYCHAIN="$HOME/Library/Keychains/login.keychain-db"

ensure_signing_identity() {
  if security find-identity -v -p codesigning "$KEYCHAIN" 2>/dev/null | grep -Fq "\"$SIGN_IDENTITY\""; then
    return 0
  fi

  echo "Creating local code-signing certificate '$SIGN_IDENTITY' (one-time setup so macOS Full Disk Access survives rebuilds)..."
  local tmp_dir
  tmp_dir="$(mktemp -d)"
  trap 'rm -rf "$tmp_dir"' RETURN

  cat > "$tmp_dir/cert.cnf" <<EOF
[req]
distinguished_name = req_distinguished_name
x509_extensions = v3_codesign
prompt = no

[req_distinguished_name]
CN = $SIGN_IDENTITY

[v3_codesign]
keyUsage = digitalSignature
extendedKeyUsage = codeSigning
basicConstraints = CA:false
EOF

  openssl req -x509 -newkey rsa:2048 -nodes -days 3650 \
    -keyout "$tmp_dir/key.pem" -out "$tmp_dir/cert.pem" \
    -config "$tmp_dir/cert.cnf" >/dev/null 2>&1

  openssl pkcs12 -export -legacy -inkey "$tmp_dir/key.pem" -in "$tmp_dir/cert.pem" \
    -out "$tmp_dir/cert.p12" -passout pass:tubevault >/dev/null 2>&1

  security import "$tmp_dir/cert.p12" -k "$KEYCHAIN" -P tubevault -T /usr/bin/codesign
  security add-trusted-cert -d -r trustRoot -p codeSign -k "$KEYCHAIN" "$tmp_dir/cert.pem"
}

rm -rf "$DEST_APP"
ditto "$APP_BUNDLE" "$DEST_APP"

ensure_signing_identity
codesign --force --deep --sign "$SIGN_IDENTITY" "$DEST_APP"

/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister -f "$DEST_APP"

echo "Installed $APP_BUNDLE -> $DEST_APP (signed with '$SIGN_IDENTITY') and refreshed LaunchServices."
