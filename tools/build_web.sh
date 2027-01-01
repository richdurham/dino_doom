#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT_DIR"

cargo rustc --release --target wasm32-unknown-unknown --lib --manifest-path native/Cargo.toml --crate-type=cdylib

rm -rf _site
mkdir -p _site
cp index.html _site/
cp web/play.html web/audio-worklet.js web/manifest.webmanifest web/sw.js _site/
BUILD_SHA="$(git rev-parse --short HEAD 2>/dev/null || echo dev)"
sed "s/const CACHE_NAME = 'rex-rumble-[^']*';/const CACHE_NAME = 'rex-rumble-${BUILD_SHA}';/" web/sw.js > _site/sw.js
cp media/apple-touch-icon.png _site/apple-touch-icon.png
cp native/target/wasm32-unknown-unknown/release/rex_rumble.wasm _site/
cp -R fonts media _site/

echo "Built _site/"
ls -lh _site/rex_rumble.wasm
