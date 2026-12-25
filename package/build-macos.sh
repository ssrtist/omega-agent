#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
export PATH="$HOME/.cargo/bin:$PATH"

echo "[1/4] Building Omega Agent.app..."
cd "$ROOT_DIR"
if [[ -x "$ROOT_DIR/ui/node_modules/.bin/tauri" ]]; then
  "$ROOT_DIR/ui/node_modules/.bin/tauri" build --bundles app
else
  npx --prefix ui tauri build --bundles app
fi

echo "[2/4] Building omega-ask companion CLI..."
cargo build --manifest-path "$ROOT_DIR/src-tauri/Cargo.toml" --release --bin omega-ask

APP_BUNDLE="$ROOT_DIR/src-tauri/target/release/bundle/macos/Omega Agent.app"
cp "$ROOT_DIR/src-tauri/target/release/omega-ask" "$APP_BUNDLE/Contents/MacOS/omega-ask"
chmod +x "$APP_BUNDLE/Contents/MacOS/omega-ask"

echo "[3/4] Building macOS Speech fallback helper (omega-speech)..."
swiftc -O \
  -framework AVFoundation \
  -framework Speech \
  "$ROOT_DIR/src-tauri/macos/omega-speech.swift" \
  -o "$APP_BUNDLE/Contents/MacOS/omega-speech"
chmod +x "$APP_BUNDLE/Contents/MacOS/omega-speech"

# Re-sign bundle ad-hoc after copying companion binaries into Contents/MacOS
codesign --force --deep --sign - "$APP_BUNDLE"

echo "[4/4] Bundle ready:"
du -sh "$APP_BUNDLE"

if [[ "${1:-}" == "--install" ]]; then
  DEST="/Applications/Omega Agent.app"
  echo "Installing to $DEST..."
  rm -rf "$DEST"
  cp -R "$APP_BUNDLE" "$DEST"
  echo "Installed: $DEST"
elif [[ "${1:-}" == "--package" ]]; then
  VERSION="$(sed -nE 's/^version[[:space:]]*=[[:space:]]*"([^"]+)"/\1/p' "$ROOT_DIR/src-tauri/Cargo.toml" | head -n 1)"
  if [[ -z "$VERSION" ]]; then
    echo "Could not parse version from src-tauri/Cargo.toml" >&2
    exit 1
  fi
  ARCH="$(uname -m)"
  DIST_DIR="$ROOT_DIR/dist"
  mkdir -p "$DIST_DIR"

  ZIP_PATH="$DIST_DIR/OmegaAgent-v${VERSION}-macos-${ARCH}.zip"
  DMG_PATH="$DIST_DIR/OmegaAgent-v${VERSION}-macos-${ARCH}.dmg"
  rm -f "$ZIP_PATH" "$DMG_PATH"

  echo "Packaging ZIP: $ZIP_PATH"
  ditto -c -k --sequesterRsrc --keepParent "$APP_BUNDLE" "$ZIP_PATH"

  echo "Packaging DMG: $DMG_PATH"
  DMG_STAGE="$(mktemp -d)"
  trap 'rm -rf "$DMG_STAGE"' EXIT
  cp -R "$APP_BUNDLE" "$DMG_STAGE/Omega Agent.app"
  ln -s /Applications "$DMG_STAGE/Applications"
  for attempt in 1 2 3; do
    if hdiutil create -volname "Omega Agent" -srcfolder "$DMG_STAGE" -ov -format UDZO "$DMG_PATH"; then
      break
    fi
    if [[ "$attempt" -eq 3 ]]; then
      echo "hdiutil create failed after 3 attempts" >&2
      exit 1
    fi
    echo "hdiutil busy (attempt $attempt/3), retrying in 3s..."
    sleep 3
  done

  shasum -a 256 "$ZIP_PATH" "$DMG_PATH" | sed "s|$DIST_DIR/||" > "$DIST_DIR/SHA256SUMS-macos.txt"
  cat "$DIST_DIR/SHA256SUMS-macos.txt"
fi
