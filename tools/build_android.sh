#!/usr/bin/env bash
set -euo pipefail

# Build an offline Android APK wrapping the Rex Rumble WebAssembly build.
# Requires Rust (wasm32-unknown-unknown target), JDK 17, Android SDK, and Gradle.

ROOT_DIR="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT_DIR"

cargo rustc --release --target wasm32-unknown-unknown --lib --manifest-path native/Cargo.toml --crate-type=cdylib

WWW_DIR="$ROOT_DIR/android/app/src/main/assets/www"
mkdir -p "$WWW_DIR"
rm -f "$WWW_DIR"/*
cp web/play.html web/audio-worklet.js web/manifest.webmanifest "$WWW_DIR/"
cp native/target/wasm32-unknown-unknown/release/rex_rumble.wasm "$WWW_DIR/"

GRADLE_BIN="${GRADLE_BIN:-gradle}"
if ! command -v "$GRADLE_BIN" >/dev/null 2>&1; then
  echo "error: Gradle not found (install Gradle 8.10+ or set GRADLE_BIN=/path/to/gradle)" >&2
  exit 1
fi

"$GRADLE_BIN" -p android assembleRelease --no-daemon
echo "Built android/app/build/outputs/apk/release/app-release-unsigned.apk"
