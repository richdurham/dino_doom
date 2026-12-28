#!/usr/bin/env bash
set -euo pipefail

# Build a double-clickable macOS "Rex Rumble.app" bundle with a crisp nearest-neighbor
# pixel-retro .icns icon and optional Homebrew SDL2 dylib bundling for local dev builds.
#
# Usage:
#   tools/package_macos_app.sh [binary_path] [out_dir]

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"
BIN_PATH="${1:-$REPO_ROOT/native/target/release/rex-rumble}"
OUT_DIR="${2:-$REPO_ROOT/native/target/release}"
PKG_DIR="$REPO_ROOT/native/packaging"
APP_NAME="Rex Rumble.app"
APP_DIR="$OUT_DIR/$APP_NAME"

if [ ! -f "$BIN_PATH" ]; then
  echo "error: binary not found at $BIN_PATH" >&2
  exit 1
fi

mkdir -p "$OUT_DIR"
rm -rf "$APP_DIR"
mkdir -p "$APP_DIR/Contents/MacOS" "$APP_DIR/Contents/Resources"

cp "$PKG_DIR/Info.plist" "$APP_DIR/Contents/Info.plist"
cp "$BIN_PATH" "$APP_DIR/Contents/MacOS/rex-rumble"
chmod +x "$APP_DIR/Contents/MacOS/rex-rumble"

# Build crisp nearest-neighbor RexRumble.icns directly (PNG-in-ICNS container, no iconutil needed!)
ICNS_OUT="$APP_DIR/Contents/Resources/RexRumble.icns"
ICON_SRC="$PKG_DIR/icon.png" ICNS_PATH="$ICNS_OUT" node - <<'NODE'
const fs = require('fs');
const zlib = require('zlib');

const srcPath = process.env.ICON_SRC;
const outPath = process.env.ICNS_PATH;

// Minimal RGBA PNG decoder (supports 8-bit RGBA color type 6 written by gen_pixel_art.js)
function decodePng(file) {
  const buf = fs.readFileSync(file);
  let off = 8;
  let w = 0, h = 0;
  const idats = [];
  while (off < buf.length) {
    const len = buf.readUInt32BE(off);
    const type = buf.toString('ascii', off + 4, off + 8);
    const data = buf.subarray(off + 8, off + 8 + len);
    if (type === 'IHDR') {
      w = data.readUInt32BE(0);
      h = data.readUInt32BE(4);
    } else if (type === 'IDAT') {
      idats.push(data);
    } else if (type === 'IEND') {
      break;
    }
    off += 12 + len;
  }
  const raw = zlib.inflateSync(Buffer.concat(idats));
  const rgba = Buffer.alloc(w * h * 4);
  const stride = w * 4;
  for (let y = 0; y < h; y++) {
    const filter = raw[y * (stride + 1)];
    const rowStart = y * (stride + 1) + 1;
    const dstStart = y * stride;
    for (let x = 0; x < stride; x++) {
      const val = raw[rowStart + x];
      const left = x >= 4 ? rgba[dstStart + x - 4] : 0;
      const up = y > 0 ? rgba[dstStart - stride + x] : 0;
      const upLeft = (y > 0 && x >= 4) ? rgba[dstStart - stride + x - 4] : 0;
      let out = val;
      if (filter === 1) out = (val + left) & 0xff;
      else if (filter === 2) out = (val + up) & 0xff;
      else if (filter === 3) out = (val + ((left + up) >> 1)) & 0xff;
      else if (filter === 4) {
        const p = left + up - upLeft;
        const pa = Math.abs(p - left);
        const pb = Math.abs(p - up);
        const pc = Math.abs(p - upLeft);
        const pr = (pa <= pb && pa <= pc) ? left : (pb <= pc ? up : upLeft);
        out = (val + pr) & 0xff;
      }
      rgba[dstStart + x] = out;
    }
  }
  return { w, h, rgba };
}

const CRC_TABLE = new Uint32Array(256);
for (let n = 0; n < 256; n++) {
  let c = n;
  for (let k = 0; k < 8; k++) c = (c & 1) ? (0xedb88320 ^ (c >>> 1)) : (c >>> 1);
  CRC_TABLE[n] = c >>> 0;
}
function crc32(buf) {
  let c = 0xffffffff;
  for (let i = 0; i < buf.length; i++) c = CRC_TABLE[(c ^ buf[i]) & 0xff] ^ (c >>> 8);
  return (c ^ 0xffffffff) >>> 0;
}
function chunk(type, data) {
  const t = Buffer.from(type, 'ascii');
  const len = Buffer.alloc(4);
  len.writeUInt32BE(data.length, 0);
  const crc = Buffer.alloc(4);
  crc.writeUInt32BE(crc32(Buffer.concat([t, data])), 0);
  return Buffer.concat([t, data].length ? [len, t, data, crc] : []);
}
function encodePng(w, h, rgba) {
  const raw = Buffer.alloc((w * 4 + 1) * h);
  for (let y = 0; y < h; y++) {
    raw[y * (w * 4 + 1)] = 0;
    rgba.copy(raw, y * (w * 4 + 1) + 1, y * w * 4, (y + 1) * w * 4);
  }
  const ihdr = Buffer.alloc(13);
  ihdr.writeUInt32BE(w, 0);
  ihdr.writeUInt32BE(h, 4);
  ihdr[8] = 8;
  ihdr[9] = 6;
  const sig = Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]);
  return Buffer.concat([sig, chunk('IHDR', ihdr), chunk('IDAT', zlib.deflateSync(raw, { level: 9 })), chunk('IEND', Buffer.alloc(0))]);
}
function scaleNearest(src, sw, sh, size) {
  const dst = Buffer.alloc(size * size * 4);
  for (let y = 0; y < size; y++) {
    const sy = Math.min(sh - 1, Math.floor(((y + 0.5) * sh) / size));
    for (let x = 0; x < size; x++) {
      const sx = Math.min(sw - 1, Math.floor(((x + 0.5) * sw) / size));
      const si = (sy * sw + sx) * 4;
      const di = (y * size + x) * 4;
      dst[di] = src[si];
      dst[di + 1] = src[si + 1];
      dst[di + 2] = src[si + 2];
      dst[di + 3] = src[si + 3];
    }
  }
  return dst;
}

const { w, h, rgba } = decodePng(srcPath);
// Standard macOS PNG-encoded ICNS element types (16..1024 incl. Retina @2x)
const slots = [
  ['icp4', 16],   // 16x16
  ['icp5', 32],   // 32x32
  ['ic11', 32],   // 16x16@2x
  ['ic12', 64],   // 32x32@2x
  ['ic07', 128],  // 128x128
  ['ic13', 256],  // 128x128@2x
  ['ic08', 256],  // 256x256
  ['ic14', 512],  // 256x256@2x
  ['ic09', 512],  // 512x512
  ['ic10', 1024], // 512x512@2x
];
const parts = [];
for (const [tag, size] of slots) {
  const png = encodePng(size, size, scaleNearest(rgba, w, h, size));
  const hdr = Buffer.alloc(8);
  hdr.write(tag, 0, 'ascii');
  hdr.writeUInt32BE(png.length + 8, 4);
  parts.push(hdr, png);
}
const body = Buffer.concat(parts);
const fileHdr = Buffer.alloc(8);
fileHdr.write('icns', 0, 'ascii');
fileHdr.writeUInt32BE(body.length + 8, 4);
fs.writeFileSync(outPath, Buffer.concat([fileHdr, body]));
NODE

# If built dynamically against Homebrew SDL2, bundle its dylibs into Contents/Frameworks/
BUNDLE_BIN="$APP_DIR/Contents/MacOS/rex-rumble"
if command -v otool >/dev/null 2>&1 && command -v install_name_tool >/dev/null 2>&1; then
  DYLIBS="$(otool -L "$BUNDLE_BIN" | awk '/\/opt\/homebrew\/|\/usr\/local\//{print $1}')"
  if [ -n "$DYLIBS" ]; then
    mkdir -p "$APP_DIR/Contents/Frameworks"
    while IFS= read -r lib; do
      [ -z "$lib" ] && continue
      [ ! -f "$lib" ] && continue
      real_lib="$(python3 -c 'import os,sys; print(os.path.realpath(sys.argv[1]))' "$lib" 2>/dev/null || echo "$lib")"
      base="$(basename "$lib")"
      cp "$real_lib" "$APP_DIR/Contents/Frameworks/$base"
      chmod u+w "$APP_DIR/Contents/Frameworks/$base"
      install_name_tool -id "@executable_path/../Frameworks/$base" "$APP_DIR/Contents/Frameworks/$base"
      install_name_tool -change "$lib" "@executable_path/../Frameworks/$base" "$BUNDLE_BIN"
      # Homebrew sdl2-compat dynamically dlopens @loader_path/libSDL3.dylib at load time
      if [ ! -f "$APP_DIR/Contents/Frameworks/libSDL3.dylib" ]; then
        for sdl3_cand in "$(dirname "$lib")/libSDL3.dylib" "/opt/homebrew/lib/libSDL3.dylib" "/usr/local/lib/libSDL3.dylib"; do
          if [ -f "$sdl3_cand" ]; then
            real_sdl3="$(python3 -c 'import os,sys; print(os.path.realpath(sys.argv[1]))' "$sdl3_cand" 2>/dev/null || echo "$sdl3_cand")"
            cp "$real_sdl3" "$APP_DIR/Contents/Frameworks/libSDL3.dylib"
            chmod u+w "$APP_DIR/Contents/Frameworks/libSDL3.dylib"
            install_name_tool -id "@loader_path/libSDL3.dylib" "$APP_DIR/Contents/Frameworks/libSDL3.dylib"
            break
          fi
        done
      fi
    done <<< "$DYLIBS"
  fi
fi

# Sign bundled frameworks first, strip any FinderInfo/detritus added on ~/Documents,
# then ad-hoc sign the .app bundle so Apple Silicon launches it cleanly.
if command -v codesign >/dev/null 2>&1; then
  if [ -d "$APP_DIR/Contents/Frameworks" ]; then
    for fw in "$APP_DIR/Contents/Frameworks/"*; do
      if [ -f "$fw" ]; then
        command -v xattr >/dev/null 2>&1 && xattr -cr "$fw"
        codesign --force --sign - "$fw"
      fi
    done
  fi
  if command -v xattr >/dev/null 2>&1; then
    xattr -cr "$APP_DIR"
    xattr -d com.apple.FinderInfo "$APP_DIR" 2>/dev/null || true
  fi
  codesign --force --deep --sign - "$APP_DIR"
fi

echo "packaged $APP_DIR"
