#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
export PATH="$HOME/.cargo/bin:$PATH"

echo "[1/4] Building Omega Agent.app..."
cd "$ROOT_DIR"
npx --prefix ui tauri build --bundles app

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

echo "[4/4] Bundle ready:"
du -sh "$APP_BUNDLE"

if [[ "${1:-}" == "--install" ]]; then
  DEST="/Applications/Omega Agent.app"
  echo "Installing to $DEST..."
  rm -rf "$DEST"
  cp -R "$APP_BUNDLE" "$DEST"
  echo "Installed: $DEST"
fi
