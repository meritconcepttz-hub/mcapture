#!/bin/bash
# Build mCapture on this Mac and put it in Applications.
#   cd mcapture && ./scripts/install-mac.sh
# Installs Rust if it is missing. Needs Apple's command line tools and Node.js 20 or newer.
set -euo pipefail
cd "$(dirname "$0")/.."

if ! xcode-select -p >/dev/null 2>&1; then
  echo "Apple's command line tools are needed. Follow the window that opens, then run this again."
  xcode-select --install || true
  exit 1
fi
if ! command -v node >/dev/null 2>&1; then
  echo "Node.js is needed. Install it from https://nodejs.org (or: brew install node), then run this again."
  exit 1
fi
if ! command -v cargo >/dev/null 2>&1; then
  echo "Installing Rust…"
  curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y
  # shellcheck disable=SC1091
  source "$HOME/.cargo/env"
fi

echo "Building mCapture (the first build takes several minutes)…"
npm install --no-fund --no-audit
npm --prefix ui install --no-fund --no-audit
npm run build:ui
npx tauri build --bundles app

APP="target/release/bundle/macos/mCapture.app"
[ -d "$APP" ] || { echo "The build did not produce $APP"; exit 1; }
osascript -e 'quit app "mCapture"' >/dev/null 2>&1 || true
rm -rf "/Applications/mCapture.app"
cp -R "$APP" /Applications/
echo "Installed in Applications. Opening mCapture…"
open /Applications/mCapture.app
