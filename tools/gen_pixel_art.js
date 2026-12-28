#!/usr/bin/env node
// Deterministic Build-engine style 128x128 pixel-retro PNG generator for Rex Rumble.
// Zero external dependencies (uses only Node built-ins: fs, path, zlib).
//
// Usage:
//   node tools/gen_pixel_art.js             # regenerate textures + icons + sprites + packaging icon
//   node tools/gen_pixel_art.js --textures  # regenerate textures + manifest only
//   node tools/gen_pixel_art.js --icons     # regenerate HUD icons only
//   node tools/gen_pixel_art.js --sprites   # regenerate world pickups & VFX sprites (96x96)
//   node tools/gen_pixel_art.js --packaging # regenerate goofy T. rex app icon (.png + .ico)

'use strict';

const fs = require('fs');
const path = require('path');
const zlib = require('zlib');

const ROOT = path.resolve(__dirname, '..');
const TEX_DIR = path.join(ROOT, 'native', 'assets', 'textures');
const ICON_DIR = path.join(ROOT, 'native', 'assets', 'icons');
const SPR_DIR = path.join(ROOT, 'native', 'assets', 'sprites');
const PKG_DIR = path.join(ROOT, 'native', 'packaging');
const TEX_SIZE = 128;

// ---------------------------------------------------------------------------
// Minimal deterministic RGBA PNG encoder
// ---------------------------------------------------------------------------
const CRC_TABLE = new Uint32Array(256);
for (let n = 0; n < 256; n++) {
  let c = n;
  for (let k = 0; k < 8; k++) {
    c = (c & 1) ? (0xedb88320 ^ (c >>> 1)) : (c >>> 1);
  }
  CRC_TABLE[n] = c >>> 0;
}

function crc32(buf) {
  let c = 0xffffffff;
  for (let i = 0; i < buf.length; i++) {
    c = CRC_TABLE[(c ^ buf[i]) & 0xff] ^ (c >>> 8);
  }
  return (c ^ 0xffffffff) >>> 0;
}

function pngChunk(type, data) {
  const typeBuf = Buffer.from(type, 'ascii');
  const len = Buffer.alloc(4);
  len.writeUInt32BE(data.length, 0);
  const crc = Buffer.alloc(4);
  crc.writeUInt32BE(crc32(Buffer.concat([typeBuf, data])), 0);
  return Buffer.concat([len, typeBuf, data, crc]);
}

function encodePng(width, height, rgba) {
  const raw = Buffer.alloc((width * 4 + 1) * height);
  for (let y = 0; y < height; y++) {
    const rowOff = y * (width * 4 + 1);
    raw[rowOff] = 0;
    rgba.copy(raw, rowOff + 1, y * width * 4, (y + 1) * width * 4);
  }
  const ihdr = Buffer.alloc(13);
  ihdr.writeUInt32BE(width, 0);
  ihdr.writeUInt32BE(height, 4);
  ihdr[8] = 8;
  ihdr[9] = 6;
  ihdr[10] = 0;
  ihdr[11] = 0;
  ihdr[12] = 0;

  const idat = zlib.deflateSync(raw, { level: 9 });
  const sig = Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]);
  return Buffer.concat([
    sig,
    pngChunk('IHDR', ihdr),
    pngChunk('IDAT', idat),
    pngChunk('IEND', Buffer.alloc(0)),
  ]);
}

function writePng(filePath, width, height, rgba) {
  fs.mkdirSync(path.dirname(filePath), { recursive: true });
  fs.writeFileSync(filePath, encodePng(width, height, rgba));
}

function downsampleNearest(src, sw, sh, dw, dh) {
  const dst = Buffer.alloc(dw * dh * 4);
  for (let y = 0; y < dh; y++) {
    const sy = Math.min(sh - 1, Math.floor(((y + 0.5) * sh) / dh));
    for (let x = 0; x < dw; x++) {
      const sx = Math.min(sw - 1, Math.floor(((x + 0.5) * sw) / dw));
      const si = (sy * sw + sx) * 4;
      const di = (y * dw + x) * 4;
      dst[di] = src[si];
      dst[di + 1] = src[si + 1];
      dst[di + 2] = src[si + 2];
      dst[di + 3] = src[si + 3];
    }
  }
  return dst;
}

function writeIco(filePath, entries) {
  // Multi-size ICO with PNG payloads (supported natively on Windows Vista+/rc.exe)
  const header = Buffer.alloc(6);
  header.writeUInt16LE(0, 0); // reserved
  header.writeUInt16LE(1, 2); // type: icon
  header.writeUInt16LE(entries.length, 4);

  const dir = Buffer.alloc(16 * entries.length);
  let offset = 6 + dir.length;
  for (let i = 0; i < entries.length; i++) {
    const { size, png } = entries[i];
    const base = i * 16;
    dir[base + 0] = size >= 256 ? 0 : size;
    dir[base + 1] = size >= 256 ? 0 : size;
    dir[base + 2] = 0; // palette count
    dir[base + 3] = 0; // reserved
    dir.writeUInt16LE(1, base + 4); // color planes
    dir.writeUInt16LE(32, base + 6); // bpp
    dir.writeUInt32LE(png.length, base + 8);
    dir.writeUInt32LE(offset, base + 12);
    offset += png.length;
  }

  fs.mkdirSync(path.dirname(filePath), { recursive: true });
  fs.writeFileSync(filePath, Buffer.concat([header, dir, ...entries.map((e) => e.png)]));
}

function upscaleNearest(src, sw, sh, scale) {
  const dw = sw * scale;
  const dh = sh * scale;
  const dst = Buffer.alloc(dw * dh * 4);
  for (let y = 0; y < dh; y++) {
    const sy = (y / scale) | 0;
    for (let x = 0; x < dw; x++) {
      const sx = (x / scale) | 0;
      const si = (sy * sw + sx) * 4;
      const di = (y * dw + x) * 4;
      dst[di] = src[si];
      dst[di + 1] = src[si + 1];
      dst[di + 2] = src[si + 2];
      dst[di + 3] = src[si + 3];
    }
  }
  return dst;
}

// ---------------------------------------------------------------------------
// Pixel-art math, seamless tileable noise, dithering & canvas helpers
// ---------------------------------------------------------------------------
const BAYER4 = [
  [0, 8, 2, 10],
  [12, 4, 14, 6],
  [3, 11, 1, 9],
  [15, 7, 13, 5],
];

function bayer4(x, y) {
  return (BAYER4[y & 3][x & 3] + 0.5) / 16.0;
}

function mod(a, m) {
  return ((a % m) + m) % m;
}

function hash2(x, y, seed = 0) {
  let h = Math.imul(x, 374761393) + Math.imul(y, 668265263) + Math.imul(seed, 1442695041);
  h = (h ^ (h >>> 13)) >>> 0;
  h = Math.imul(h, 1274126177) >>> 0;
  return ((h ^ (h >>> 16)) >>> 0) / 4294967296;
}

function smoothNoise(x, y, period, seed) {
  const xi = Math.floor(x);
  const yi = Math.floor(y);
  const fx = x - xi;
  const fy = y - yi;
  const sx = fx * fx * (3 - 2 * fx);
  const sy = fy * fy * (3 - 2 * fy);
  const x0 = mod(xi, period);
  const x1 = mod(xi + 1, period);
  const y0 = mod(yi, period);
  const y1 = mod(yi + 1, period);
  const n00 = hash2(x0, y0, seed);
  const n10 = hash2(x1, y0, seed);
  const n01 = hash2(x0, y1, seed);
  const n11 = hash2(x1, y1, seed);
  return (n00 * (1 - sx) + n10 * sx) * (1 - sy) + (n01 * (1 - sx) + n11 * sx) * sy;
}

function fbmWrap(x, y, size, baseFreq, octaves, seed) {
  let sum = 0;
  let amp = 0.5;
  let norm = 0;
  let freq = baseFreq;
  for (let o = 0; o < octaves; o++) {
    sum += smoothNoise((x / size) * freq, (y / size) * freq, freq, seed + o * 31) * amp;
    norm += amp;
    amp *= 0.5;
    freq *= 2;
  }
  return sum / norm;
}

function hex(c, a = 255) {
  return [(c >> 16) & 0xff, (c >> 8) & 0xff, c & 0xff, a];
}

function lerpColor(a, b, t) {
  const k = Math.max(0, Math.min(1, t));
  return [
    Math.round(a[0] + (b[0] - a[0]) * k),
    Math.round(a[1] + (b[1] - a[1]) * k),
    Math.round(a[2] + (b[2] - a[2]) * k),
    255,
  ];
}

function pickDither(t, colors, _x, _y) {
  // Smooth cel-stepped quantization (one midpoint stop per pair, zero Bayer checkerboard noise)
  const steps = (colors.length - 1) * 2;
  const clamped = Math.max(0, Math.min(1, t));
  const idx = Math.round(clamped * steps);
  const lo = idx >> 1;
  if ((idx & 1) === 0 || lo >= colors.length - 1) return colors[lo];
  return lerpColor(colors[lo], colors[lo + 1], 0.5);
}

function makeCanvas(w, h) {
  const buf = Buffer.alloc(w * h * 4);
  const set = (x, y, col) => {
    const ix = x | 0;
    const iy = y | 0;
    if (ix < 0 || iy < 0 || ix >= w || iy >= h) return;
    const i = (iy * w + ix) * 4;
    buf[i] = col[0];
    buf[i + 1] = col[1];
    buf[i + 2] = col[2];
    buf[i + 3] = col[3] === undefined ? 255 : col[3];
  };
  const setWrap = (x, y, col) => set(mod(x | 0, w), mod(y | 0, h), col);
  const blendWrap = (x, y, col, a) => {
    const ix = mod(x | 0, w);
    const iy = mod(y | 0, h);
    const i = (iy * w + ix) * 4;
    const ia = 1 - a;
    buf[i] = Math.round(buf[i] * ia + col[0] * a);
    buf[i + 1] = Math.round(buf[i + 1] * ia + col[1] * a);
    buf[i + 2] = Math.round(buf[i + 2] * ia + col[2] * a);
    buf[i + 3] = 255;
  };
  const fill = (fn) => {
    for (let y = 0; y < h; y++) {
      for (let x = 0; x < w; x++) set(x, y, fn(x, y));
    }
  };
  const rect = (x0, y0, rw, rh, col) => {
    for (let y = y0; y < y0 + rh; y++) {
      for (let x = x0; x < x0 + rw; x++) set(x, y, col);
    }
  };
  const ellipse = (cx, cy, rx, ry, col) => {
    for (let y = Math.floor(cy - ry - 1); y <= Math.ceil(cy + ry + 1); y++) {
      for (let x = Math.floor(cx - rx - 1); x <= Math.ceil(cx + rx + 1); x++) {
        const dx = (x + 0.5 - cx) / rx;
        const dy = (y + 0.5 - cy) / ry;
        if (dx * dx + dy * dy <= 1.0) set(x, y, col);
      }
    }
  };
  const ellipseWrap = (cx, cy, rx, ry, col) => {
    for (let dy = Math.floor(-ry - 1); dy <= Math.ceil(ry + 1); dy++) {
      for (let dx = Math.floor(-rx - 1); dx <= Math.ceil(rx + 1); dx++) {
        if ((dx * dx) / (rx * rx) + (dy * dy) / (ry * ry) <= 1.0) {
          setWrap(Math.round(cx + dx), Math.round(cy + dy), col);
        }
      }
    }
  };
  const outline = (col) => {
    const copy = Buffer.from(buf);
    for (let y = 0; y < h; y++) {
      for (let x = 0; x < w; x++) {
        const i = (y * w + x) * 4;
        if (copy[i + 3] > 0) continue;
        const hit =
          (x > 0 && copy[i - 4 + 3] > 0) ||
          (x < w - 1 && copy[i + 4 + 3] > 0) ||
          (y > 0 && copy[i - w * 4 + 3] > 0) ||
          (y < h - 1 && copy[i + w * 4 + 3] > 0);
        if (hit) set(x, y, col);
      }
    }
  };
  return { buf, w, h, set, setWrap, blendWrap, fill, rect, ellipse, ellipseWrap, outline };
}

const INK = hex(0x20140f);

// ---------------------------------------------------------------------------
// 128x128 Build-engine style seamless pixel-retro textures
// ---------------------------------------------------------------------------
function drawAshlar(c, pal, rows, cols, mortarW, seed, mortarCol = pal[0], lichenPal = null) {
  const bh = Math.floor(c.h / rows);
  const bw = Math.floor(c.w / cols);
  c.fill((x, y) => {
    const r = Math.floor(y / bh);
    const ly = y % bh;
    const ox = (r & 1) ? Math.floor(bw / 2) : 0;
    const sx = mod(x + ox, c.w);
    const bi = Math.floor(sx / bw);
    const lx = sx % bw;
    // Slight organic mortar chip wobble
    const wobble = (hash2(sx >> 1, r, seed + 5) > 0.86 ? 1 : 0);
    if (ly < mortarW || lx < mortarW || (ly === mortarW && wobble && lx > 4 && lx < bw - 4)) {
      const mn = hash2(x, y, seed + 9) * 0.25;
      return lerpColor(mortarCol, pal[1], mn);
    }
    const base = 0.28 + hash2(bi, r, seed) * 0.42;
    const fbm = (fbmWrap(x, y, c.w, 8, 3, seed + 17) - 0.5) * 0.34;
    const grain = (hash2(x, y, seed + 29) - 0.5) * 0.1;
    let bevel = 0;
    if (ly === mortarW || lx === mortarW) bevel = 0.32;
    else if (ly === mortarW + 1 || lx === mortarW + 1) bevel = 0.14;
    else if (ly === bh - 1 || lx === bw - 1) bevel = -0.28;
    else if (ly === bh - 2 || lx === bw - 2) bevel = -0.14;
    // Subtle corner wear
    if ((lx < mortarW + 2 && ly < mortarW + 2) || (lx > bw - 3 && ly > bh - 3)) bevel -= 0.1;
    let col = pickDither(base + fbm + grain + bevel, pal, x, y);
    if (lichenPal) {
      const ln = fbmWrap(x, y, c.w, 8, 3, seed + 99);
      const nearMortar = ly < mortarW + 5 || ly > bh - 4;
      if (nearMortar && ln > 0.58) {
        col = pickDither((ln - 0.52) * 2.1, lichenPal, x, y);
      }
    }
    return col;
  });
}

function drawVines128(c, leafPal, seed) {
  const strands = [
    { x: 14, len: 112, phase: 0.2 },
    { x: 38, len: 88, phase: 1.4 },
    { x: 64, len: 128, phase: 2.3 },
    { x: 92, len: 98, phase: 0.9 },
    { x: 114, len: 120, phase: 3.1 },
  ];
  for (let s = 0; s < strands.length; s++) {
    const st = strands[s];
    // Draw drop shadow pass first
    for (let y = 0; y < st.len; y++) {
      const vx = st.x + Math.round(Math.sin(y * 0.08 + st.phase) * 4.5 + Math.cos(y * 0.03) * 2.0);
      c.blendWrap(vx + 3, y + 2, INK, 0.38);
      c.blendWrap(vx + 4, y + 2, INK, 0.32);
      if (y % 9 === 3) {
        const side = ((y / 9) | 0 + s) & 1 ? 1 : -1;
        c.blendWrap(vx + side * 4 + 2, y + 2, INK, 0.3);
        c.blendWrap(vx + side * 6 + 2, y + 3, INK, 0.25);
      }
    }
    // Vine stem + lush leaf clusters
    for (let y = 0; y < st.len; y++) {
      const vx = st.x + Math.round(Math.sin(y * 0.08 + st.phase) * 4.5 + Math.cos(y * 0.03) * 2.0);
      c.setWrap(vx, y, leafPal[0]);
      c.setWrap(vx + 1, y, leafPal[1]);
      c.setWrap(vx + 2, y, leafPal[0]);
      if (y % 9 === 2) {
        const side = (((y / 9) | 0) + s) & 1 ? 1 : -1;
        const lx = vx + side * 5;
        const ly = y + 1;
        for (let dy = -3; dy <= 3; dy++) {
          for (let dx = -4; dx <= 4; dx++) {
            const d = (dx * dx) / 16 + (dy * dy) / 9;
            if (d <= 1.0) {
              const t = 0.65 - dy * 0.14 - dx * side * 0.08 + (hash2(lx + dx, ly + dy, seed) - 0.5) * 0.22;
              c.setWrap(lx + dx, ly + dy, pickDither(t, leafPal, lx + dx, ly + dy));
            }
          }
        }
        // Dark leaf outline vein
        c.setWrap(lx - side * 2, ly, leafPal[0]);
        c.setWrap(lx, ly, leafPal[1]);
        c.setWrap(lx + side * 2, ly - 1, leafPal[4]);
      }
    }
  }
}

function drawRivets(c, coords, hi, mid, dark) {
  for (const [rx, ry] of coords) {
    c.ellipseWrap(rx, ry, 2.2, 2.2, dark);
    c.ellipseWrap(rx - 0.4, ry - 0.4, 1.5, 1.5, mid);
    c.setWrap(rx - 1, ry - 1, hi);
  }
}

function buildTextures() {
  const out = {};
  const make = (name, fn) => {
    const c = makeCanvas(TEX_SIZE, TEX_SIZE);
    fn(c);
    out[name] = c.buf;
  };

  // --- Walls ---
  make('stone', (c) => {
    const pal = [hex(0x212126), hex(0x3a3a42), hex(0x565761), hex(0x757785), hex(0x989ba8), hex(0xbdbfc9)];
    const moss = [hex(0x1f3822), hex(0x355c32), hex(0x568242)];
    drawAshlar(c, pal, 8, 4, 2, 11, hex(0x18171c), moss);
    // Fine hairline fractures
    for (let i = 0; i < 6; i++) {
      let cx = Math.floor(hash2(i, 1, 19) * 128);
      let cy = Math.floor(hash2(i, 2, 19) * 128);
      for (let step = 0; step < 14; step++) {
        c.setWrap(cx, cy, pal[0]);
        c.setWrap(cx + 1, cy, pal[4]);
        cx += hash2(cx, cy, 23) > 0.45 ? 1 : -1;
        cy += 1;
      }
    }
  });

  make('vine', (c) => {
    const stone = [hex(0x1c211e), hex(0x313a34), hex(0x4a574d), hex(0x667567), hex(0x889685), hex(0xacb8a6)];
    const moss = [hex(0x17331e), hex(0x28542e), hex(0x407a3b)];
    const leaves = [hex(0x0f2916), hex(0x1d4d27), hex(0x337a37), hex(0x5cb048), hex(0x97db65)];
    drawAshlar(c, stone, 8, 4, 2, 29, hex(0x121714), moss);
    drawVines128(c, leaves, 37);
  });

  make('brick', (c) => {
    const pal = [hex(0x291311), hex(0x4f211b), hex(0x783226), hex(0xa34634), hex(0xc76246), hex(0xdf8865)];
    drawAshlar(c, pal, 16, 4, 1, 43, hex(0x362a24));
    // Weathered plaster chips
    c.fill((x, y) => {
      const i = (y * c.w + x) * 4;
      const cur = [c.buf[i], c.buf[i + 1], c.buf[i + 2], 255];
      const n = fbmWrap(x, y, 128, 6, 3, 53);
      if (n > 0.72) return lerpColor(cur, hex(0x52453b), (n - 0.72) * 2.2);
      return cur;
    });
  });

  make('lava', (c) => {
    const rock = [hex(0x140e12), hex(0x24191e), hex(0x38272b), hex(0x52393c), hex(0x6e4d4d)];
    const glow = [hex(0x7a1710), hex(0xc93214), hex(0xf26e18), hex(0xffb52b), hex(0xfff599)];
    c.fill((x, y) => {
      const f1 = fbmWrap(x, y, 128, 4, 4, 61);
      const f2 = fbmWrap(x + 37, y + 71, 128, 6, 3, 67);
      const ridge = Math.abs(f1 - 0.5) * 2.0;
      const ridge2 = Math.abs(f2 - 0.5) * 2.0;
      const crack = Math.min(ridge, ridge2 * 1.15);
      if (crack < 0.11) {
        const core = 1.0 - crack / 0.11;
        return pickDither(core, glow, x, y);
      }
      const heat = crack < 0.19 ? (1.0 - (crack - 0.11) / 0.08) : 0;
      let col = pickDither(fbmWrap(x, y, 128, 12, 3, 73) * 0.9 + crack * 0.45, rock, x, y);
      if (heat > 0) col = lerpColor(col, hex(0xa82a14), heat * 0.65);
      return col;
    });
  });

  make('gold', (c) => {
    const pal = [hex(0x3b2007), hex(0x6e3f0e), hex(0xa86c16), hex(0xd99e24), hex(0xf7d04d), hex(0xfff5a8)];
    drawAshlar(c, pal, 4, 2, 2, 79, hex(0x2e1805));
    // Ornate carved Mesoamerican stepped fretwork diamond in center
    for (let y = 0; y < 128; y++) {
      for (let x = 0; x < 128; x++) {
        const dx = Math.abs(x - 63.5);
        const dy = Math.abs(y - 63.5);
        const man = dx + dy;
        const box = Math.max(dx, dy);
        if ((man > 26 && man < 30) || (box > 42 && box < 45)) c.set(x, y, pal[5]);
        else if ((man >= 30 && man < 33) || (box >= 45 && box < 48)) c.set(x, y, pal[0]);
        else if (man > 12 && man < 16) c.set(x, y, pal[4]);
        else if (man >= 16 && man < 18) c.set(x, y, pal[1]);
        // Gleaming diagonal highlight sheen
        const sheen = Math.abs((x + y) - 110);
        if (sheen < 6 && bayer4(x, y) > 0.35 && man < 26) c.blendWrap(x, y, hex(0xffffff), 0.25);
      }
    }
    // Corner turquoise gem studs
    for (const [gx, gy] of [[18, 18], [109, 18], [18, 109], [109, 109]]) {
      c.ellipse(gx, gy, 4.5, 4.5, pal[0]);
      c.ellipse(gx, gy, 3.2, 3.2, hex(0x22b8a4));
      c.set(gx - 1, gy - 1, hex(0xb5fff2));
    }
  });

  make('mud', (c) => {
    const mud = [hex(0x1f150f), hex(0x332217), hex(0x4c3422), hex(0x694830), hex(0x855d3f)];
    const moss = [hex(0x183016), hex(0x2b5222), hex(0x477d30), hex(0x70a843)];
    c.fill((x, y) => {
      const f = fbmWrap(x, y, 128, 6, 4, 89);
      const overhang = 22 + Math.sin((x / 128) * Math.PI * 6) * 6 + f * 12;
      if (y < overhang) {
        const mt = 0.25 + f * 0.65 + (1 - y / overhang) * 0.25;
        return pickDither(mt, moss, x, y);
      }
      if (y < overhang + 4) return mud[0]; // overhang shadow
      const strata = Math.sin((y / 128) * Math.PI * 10 + f * 3.0) * 0.16;
      return pickDither(f * 0.72 + strata + 0.18, mud, x, y);
    });
    // Twisting tangled bayou roots
    for (let r = 0; r < 5; r++) {
      let rx = 14 + r * 26;
      for (let y = 18; y < 118; y++) {
        if (y % 5 === 0) rx += Math.round(Math.sin(y * 0.1 + r * 1.7));
        c.setWrap(rx - 1, y, mud[0]);
        c.setWrap(rx, y, mud[3]);
        c.setWrap(rx + 1, y, mud[4]);
        c.setWrap(rx + 2, y, mud[1]);
      }
    }
    // Embedded river pebbles
    for (let i = 0; i < 16; i++) {
      const px = Math.floor(hash2(i, 1, 97) * 128);
      const py = 36 + Math.floor(hash2(i, 2, 97) * 86);
      c.ellipseWrap(px, py, 3.2, 2.2, mud[0]);
      c.ellipseWrap(px, py - 0.5, 2.5, 1.5, hex(0x7d6d5f));
      c.setWrap(px - 1, py - 1, hex(0xa89787));
    }
  });

  make('crag', (c) => {
    const pal = [hex(0x1a1518), hex(0x2e252a), hex(0x473b40), hex(0x635459), hex(0x827275), hex(0xa39394)];
    c.fill((x, y) => {
      const f = fbmWrap(x, y, 128, 6, 4, 101);
      const strata = Math.sin((y / 128) * Math.PI * 14 + f * 4.5) * 0.24;
      const crack = Math.abs(fbmWrap(x + 20, y, 128, 8, 3, 103) - 0.5);
      if (crack < 0.032) return pal[0];
      let t = f * 0.72 + strata + 0.16;
      if (crack < 0.055) t += 0.22;
      return pickDither(t, pal, x, y);
    });
  });

  make('iron', (c) => {
    const pal = [hex(0x171c21), hex(0x2b343d), hex(0x43515e), hex(0x617385), hex(0x889cad), hex(0xb5c6d4)];
    drawAshlar(c, pal, 2, 2, 2, 109, hex(0x101417));
    // Inner recessed bevel panel frames
    for (let py = 0; py < 2; py++) {
      for (let px = 0; px < 2; px++) {
        const ox = ((py & 1) ? 32 : 0) + px * 64;
        const oy = py * 64;
        for (let i = 9; i <= 55; i++) {
          c.setWrap(ox + i, oy + 9, pal[1]);
          c.setWrap(ox + i, oy + 55, pal[4]);
          c.setWrap(ox + 9, oy + i, pal[1]);
          c.setWrap(ox + 55, oy + i, pal[4]);
        }
        // Subtle vertical oil grime streaks
        for (let g = 0; g < 6; g++) {
          const gx = ox + 12 + Math.floor(hash2(px * 4 + py, g, 113) * 40);
          for (let gy = oy + 12; gy < oy + 32; gy++) {
            c.blendWrap(gx, gy, hex(0x1f1916), (1 - (gy - oy - 12) / 20) * 0.28);
          }
        }
      }
    }
    // Corner rivets
    const rivets = [];
    for (const y of [5, 59, 69, 123]) {
      for (const x of [5, 37, 59, 69, 101, 123]) rivets.push([x, y]);
    }
    drawRivets(c, rivets, pal[5], pal[3], pal[0]);
    // Industrial hazard chevron band at bottom
    for (let y = 114; y < 124; y++) {
      for (let x = 0; x < 128; x++) {
        if (y === 114 || y === 123) {
          c.set(x, y, pal[0]);
        } else {
          const stripe = ((x + y) >> 3) & 1;
          c.set(x, y, stripe ? hex(0xd9961e) : hex(0x1a1e24));
        }
      }
    }
  });

  // --- Doors & Gates ---
  make('door', (c) => {
    const wood = [hex(0x26160b), hex(0x452815), hex(0x663d21), hex(0x87542f), hex(0xa86f42)];
    const iron = [hex(0x1a1e24), hex(0x3a414c), hex(0x606b7a), hex(0x919ead)];
    c.fill((x, y) => {
      const pw = 16;
      const lx = x % pw;
      const pIdx = Math.floor(x / pw);
      if (lx === 0) return wood[0];
      const grain = Math.sin((y / 128) * Math.PI * 12 + fbmWrap(x, y, 128, 8, 2, 127) * 5.0) * 0.14;
      let t = 0.42 + (hash2(pIdx, 0, 127) - 0.5) * 0.25 + grain;
      if (lx === 1) t += 0.24;
      if (lx === pw - 1) t -= 0.2;
      return pickDither(t, wood, x, y);
    });
    // Heavy iron outer frame
    for (let y = 0; y < 128; y++) {
      for (let x = 0; x < 128; x++) {
        if (x < 6 || x > 121 || y < 6 || y > 121) {
          const edge = x === 6 || x === 121 || y === 6 || y === 121 || x === 0 || y === 0 || x === 127 || y === 127;
          c.set(x, y, edge ? iron[0] : ((x === 1 || y === 1) ? iron[3] : iron[1]));
        }
      }
    }
    // Iron cross straps
    for (const by of [28, 92]) {
      for (let y = by; y < by + 10; y++) {
        for (let x = 6; x < 122; x++) {
          const shade = y === by ? iron[3] : (y === by + 9 ? iron[0] : iron[1]);
          c.set(x, y, shade);
        }
      }
      drawRivets(c, [[14, by + 5], [32, by + 5], [56, by + 5], [72, by + 5], [96, by + 5], [114, by + 5]], iron[3], iron[2], iron[0]);
    }
    // Ring pull handle
    c.ellipse(98, 64, 9.5, 9.5, iron[0]);
    c.ellipse(98, 64, 7.2, 7.2, iron[3]);
    c.ellipse(98, 64, 4.5, 4.5, wood[1]);
    c.rect(95, 52, 6, 8, iron[2]);
    c.rect(96, 53, 4, 2, iron[3]);
  });

  make('keydoor', (c) => {
    const bronze = [hex(0x261708), hex(0x4f3312), hex(0x7a521d), hex(0xad7a2d), hex(0xdca944), hex(0xffe07a)];
    c.fill((x, y) => {
      const f = fbmWrap(x, y, 128, 8, 3, 137);
      const border = x < 8 || x > 119 || y < 8 || y > 119;
      if (border) {
        if (x === 0 || y === 0 || x === 127 || y === 127 || x === 8 || x === 119 || y === 8 || y === 119) return bronze[0];
        return x < 4 || y < 4 ? bronze[5] : bronze[2];
      }
      const diag = Math.abs((x - 64) + (y - 64)) < 5 || Math.abs((x - 64) - (y - 64)) < 5;
      if (diag) return bronze[4];
      return pickDither(0.32 + f * 0.34, bronze, x, y);
    });
    // Ornate circular lock shield
    c.ellipse(64, 64, 28, 28, bronze[0]);
    c.ellipse(64, 64, 24, 24, bronze[4]);
    c.ellipse(64, 64, 20, 20, bronze[1]);
    // Recessed golden-glowing keyhole
    c.ellipse(64, 54, 11, 11, bronze[5]);
    c.ellipse(64, 54, 7.5, 7.5, INK);
    c.rect(57, 60, 14, 22, bronze[5]);
    c.rect(60, 60, 8, 19, INK);
    c.ellipse(64, 54, 4, 4, hex(0xffd23f));
    c.rect(62, 57, 4, 14, hex(0xffa929));
  });

  make('vinedoor', (c) => {
    const bark = [hex(0x1f140c), hex(0x3a2515), hex(0x5c3c22), hex(0x7e5430), hex(0x9e6d42)];
    const leaves = [hex(0x0f2916), hex(0x1f5228), hex(0x39873b), hex(0x63ba4c), hex(0x9ce06c)];
    c.fill((x, y) => {
      const lx = x % 14;
      if (lx === 0) return bark[0];
      const f = fbmWrap(x, y, 128, 8, 3, 149);
      let t = 0.4 + f * 0.38;
      if (lx === 1) t += 0.2;
      if (lx === 13) t -= 0.16;
      return pickDither(t, bark, x, y);
    });
    // Cross timber beam
    for (let y = 56; y < 72; y++) {
      for (let x = 8; x < 120; x++) {
        c.set(x, y, y === 56 ? bark[4] : (y === 71 ? bark[0] : bark[2]));
      }
    }
    // Stone arch pilasters left/right
    const stone = [hex(0x222624), hex(0x3b423c), hex(0x5a6659), hex(0x808c7a)];
    for (let y = 0; y < 128; y++) {
      for (let x = 0; x < 12; x++) {
        const s = pickDither(0.35 + fbmWrap(x, y, 128, 8, 2, 151) * 0.4 + (x === 1 ? 0.25 : 0), stone, x, y);
        c.set(x, y, s);
        c.set(127 - x, y, s);
      }
    }
    drawVines128(c, leaves, 157);
  });

  make('bonegate', (c) => {
    const bg = [hex(0x0f0b0b), hex(0x1a1312), hex(0x261c1a)];
    const bone = [hex(0x5c5042), hex(0x8f806b), hex(0xc2b39a), hex(0xe8dcc5), hex(0xfff9eb)];
    const hide = [hex(0x301b10), hex(0x59341d), hex(0x82502c)];
    c.fill((x, y) => pickDither(fbmWrap(x, y, 128, 8, 2, 163), bg, x, y));

    // Horizontal lashed crossbars
    for (const by of [22, 98]) {
      for (let y = by; y < by + 10; y++) {
        for (let x = 0; x < 128; x++) {
          const curve = (y - by) / 9;
          const t = Math.sin(curve * Math.PI) * 0.85 + 0.12;
          c.set(x, y, pickDither(t, bone, x, y));
        }
      }
    }
    // Vertical carved rib-bars with marrow cracks
    for (const bx of [12, 36, 60, 84, 108]) {
      for (let y = 0; y < 128; y++) {
        const sway = Math.round(Math.sin((y / 128) * Math.PI * 2 + bx * 0.1) * 1.6);
        for (let dx = -4; dx <= 4; dx++) {
          const u = (dx + 4) / 8;
          let t = Math.sin(u * Math.PI) * 0.9 + (hash2(bx + dx, y >> 1, 167) - 0.5) * 0.12;
          if (dx === -4 || dx === 4) t = 0.0;
          c.setWrap(bx + sway + dx, y, pickDither(t, bone, bx + dx, y));
        }
      }
      // Leather lashings where ribs meet crossbars
      for (const by of [22, 98]) {
        for (let y = by - 2; y < by + 12; y++) {
          for (let dx = -5; dx <= 5; dx++) {
            const stripe = ((dx + y) & 3) === 0 ? 0 : (((dx - y) & 3) === 0 ? 2 : 1);
            c.setWrap(bx + dx, y, hide[stripe]);
          }
        }
      }
    }
    // Dramatic central horned dino skull medallion
    const cx = 64, cy = 62;
    // Curved horns (outline pass first so ivory fill isn't overwritten)
    for (let pass = 0; pass < 2; pass++) {
      for (let t = 0; t <= 1; t += 0.02) {
        const lx = cx - 14 - t * 20;
        const ly = cy - 10 - Math.sin(t * Math.PI * 0.7) * 16;
        const rx = cx + 14 + t * 20;
        const r = 5.5 * (1 - t * 0.65);
        if (pass === 0) {
          c.ellipse(lx, ly, r + 1.5, r + 1.5, INK);
          c.ellipse(rx, ly, r + 1.5, r + 1.5, INK);
        } else {
          const col = t > 0.7 ? bone[4] : bone[3];
          c.ellipse(lx, ly, r, r, col);
          c.ellipse(rx, ly, r, r, col);
        }
      }
    }
    // Cranium & snout
    c.ellipse(cx, cy - 3, 21, 17, INK);
    c.rect(cx - 14, cy + 6, 28, 17, INK);
    c.ellipse(cx, cy - 3, 18.5, 14.5, bone[3]);
    c.ellipse(cx - 4, cy - 8, 11, 7, bone[4]);
    c.rect(cx - 12, cy + 5, 24, 15, bone[3]);
    // Eye sockets & nostrils
    c.ellipse(cx - 8, cy - 2, 5.2, 4.8, INK);
    c.ellipse(cx + 8, cy - 2, 5.2, 4.8, INK);
    c.ellipse(cx - 4, cy + 12, 2.2, 3.0, INK);
    c.ellipse(cx + 4, cy + 12, 2.2, 3.0, INK);
    // Fang row
    for (let tx = -10; tx <= 10; tx += 5) {
      c.rect(cx + tx - 1, cy + 19, 3, 4, bone[4]);
      c.set(cx + tx, cy + 23, INK);
    }
  });

  // --- Floors ---
  make('grass', (c) => {
    const pal = [hex(0x28542a), hex(0x366d32), hex(0x478739), hex(0x5fa143), hex(0x7cb853), hex(0x9cce68)];
    c.fill((x, y) => {
      const f = fbmWrap(x, y, 128, 4, 3, 173);
      return pickDither(0.2 + f * 0.65, pal, x, y);
    });
    // Calm layered grass blade tufts & sparse wildflowers
    for (let i = 0; i < 65; i++) {
      const gx = Math.floor(hash2(i, 1, 179) * 128);
      const gy = Math.floor(hash2(i, 2, 179) * 128);
      c.setWrap(gx, gy, pal[0]);
      c.setWrap(gx, gy - 1, pal[3]);
      c.setWrap(gx - 1, gy - 2, pal[4]);
      c.setWrap(gx + 1, gy - 2, pal[4]);
      if (i % 15 === 0) {
        c.setWrap(gx, gy - 3, hex(0xffe066));
        c.setWrap(gx + 1, gy - 3, hex(0xfff5c0));
      } else if (i % 21 === 0) {
        c.setWrap(gx, gy - 3, hex(0xf7f0dd));
      }
    }
  });

  make('water', (c) => {
    // Calm, low-contrast submerged shallow riverbed (silt, soft ripples, subtle stones)
    const bed = [hex(0x184757), hex(0x205969), hex(0x2a6d7a), hex(0x37808a)];
    c.fill((x, y) => {
      const f = fbmWrap(x, y, 128, 4, 2, 191);
      const ripple = Math.sin((y / 128) * Math.PI * 6 + f * 2.4) * 0.1;
      return pickDither(0.24 + f * 0.56 + ripple, bed, x, y);
    });
    // Sparse, soft, low-contrast submerged river stones
    for (let i = 0; i < 14; i++) {
      const px = Math.floor(hash2(i, 1, 193) * 128);
      const py = Math.floor(hash2(i, 2, 193) * 128);
      const rx = 2.4 + hash2(i, 3, 193) * 2.4;
      const ry = 1.8 + hash2(i, 4, 193) * 1.8;
      c.ellipseWrap(px, py + 1, rx, ry, hex(0x174150));
      c.ellipseWrap(px, py, rx * 0.85, ry * 0.85, i % 3 === 0 ? hex(0x2b6669) : hex(0x245e6e));
    }
  });

  make('deep', (c) => {
    // Deep cobalt-indigo lake bed/swell (distinctly darker than shallow water)
    const pal = [hex(0x051129), hex(0x0a1e42), hex(0x112f61), hex(0x1a447d), hex(0x295e99)];
    c.fill((x, y) => {
      const f1 = fbmWrap(x, y, 128, 4, 3, 197);
      const swell = Math.sin((y / 128) * Math.PI * 6 + f1 * 3.6) * 0.18;
      return pickDither(0.22 + f1 * 0.56 + swell, pal, x, y);
    });
  });

  make('water_surf', (c) => {
    // Calm, smooth translucent water surface overlay (broad soft wave bands, zero dither stipple)
    c.fill((x, y) => {
      const f1 = fbmWrap(x, y, 128, 4, 2, 307);
      const f2 = fbmWrap(x + 64, y + 32, 128, 4, 2, 311);
      const ridge = 1.0 - Math.abs(f1 - f2) * 3.4;
      const crest = Math.sin((x / 128) * Math.PI * 4 + f1 * 2.6) * Math.cos((y / 128) * Math.PI * 4 - f2 * 2.2);
      if (ridge > 0.84 || crest > 0.90) {
        const bright = ridge > 0.92 || crest > 0.95;
        return bright ? [175, 236, 248, 76] : [132, 214, 232, 52];
      }
      if (ridge > 0.56) {
        const a = Math.round(20 + ((ridge - 0.56) / 0.28) * 22);
        return [96, 194, 218, a];
      }
      return [0, 0, 0, 0];
    });
  });

  make('wood', (c) => {
    const pal = [hex(0x2b180d), hex(0x4a2b17), hex(0x6b4123), hex(0x8d5932), hex(0xb07546)];
    const ph = 16;
    c.fill((x, y) => {
      const row = Math.floor(y / ph);
      const ly = y % ph;
      const ox = (row & 1) ? 64 : 0;
      const sx = mod(x + ox, 128);
      const lx = sx % 64;
      if (ly === 0 || lx === 0) return pal[0];
      const grain = Math.sin((sx / 128) * Math.PI * 6 + fbmWrap(x, y, 128, 8, 2, 211) * 4.5) * 0.16;
      let t = 0.42 + (hash2(sx >> 6, row, 211) - 0.5) * 0.28 + grain;
      if (ly === 1) t += 0.24;
      if (ly === ph - 1) t -= 0.2;
      return pickDither(t, pal, x, y);
    });
    // Iron nail pairs at plank ends
    for (let row = 0; row < 8; row++) {
      const ox = (row & 1) ? 64 : 0;
      for (const nx of [4, 60, 68, 124]) {
        c.setWrap(ox + nx, row * ph + 4, hex(0x1f1916));
        c.setWrap(ox + nx, row * ph + 12, hex(0x1f1916));
        c.setWrap(ox + nx + 1, row * ph + 4, hex(0x6e7880));
        c.setWrap(ox + nx + 1, row * ph + 12, hex(0x6e7880));
      }
    }
  });

  make('ash', (c) => {
    const pal = [hex(0x1a1517), hex(0x2b2325), hex(0x403538), hex(0x594a4c), hex(0x756364)];
    c.fill((x, y) => {
      const f = fbmWrap(x, y, 128, 6, 4, 223);
      return pickDither(0.15 + f * 0.78, pal, x, y);
    });
    for (let i = 0; i < 36; i++) {
      const ex = Math.floor(hash2(i, 1, 227) * 128);
      const ey = Math.floor(hash2(i, 2, 227) * 128);
      const col = i % 3 === 0 ? hex(0xff9c2a) : (i % 3 === 1 ? hex(0xe84b1a) : hex(0x8c2314));
      c.setWrap(ex, ey, col);
      if (i % 5 === 0) c.setWrap(ex + 1, ey, hex(0xffe478));
    }
  });

  make('tile', (c) => {
    const palA = [hex(0x232929), hex(0x3f4745), hex(0x5d6965), hex(0x808f8a), hex(0xa4b3ac)];
    const palB = [hex(0x332419), hex(0x543e2b), hex(0x7a5c40), hex(0xa17d5a), hex(0xc7a379)];
    c.fill((x, y) => {
      const tx = x % 32;
      const ty = y % 32;
      const checker = ((x >> 5) ^ (y >> 5)) & 1;
      const pal = checker ? palB : palA;
      if (tx === 0 || ty === 0) return pal[0];
      const f = (fbmWrap(x, y, 128, 8, 3, 229) - 0.5) * 0.28;
      let t = 0.48 + f;
      if (tx === 1 || ty === 1) t += 0.3;
      else if (tx === 2 || ty === 2) t += 0.14;
      else if (tx === 31 || ty === 31) t -= 0.26;
      else if (tx === 30 || ty === 30) t -= 0.12;
      return pickDither(t, pal, x, y);
    });
  });

  make('plate', (c) => {
    const pal = [hex(0x161b20), hex(0x283038), hex(0x3f4a55), hex(0x5b6976), hex(0x7e8e9d), hex(0xa6b6c4)];
    drawAshlar(c, pal, 2, 2, 2, 233, hex(0x0f1215));
    // Diamond tread pattern
    for (let y = 6; y < 128; y += 12) {
      for (let x = 6; x < 128; x += 12) {
        const horiz = ((x / 12 + y / 12) | 0) & 1;
        if (horiz) {
          c.setWrap(x - 2, y, pal[5]); c.setWrap(x - 1, y, pal[5]); c.setWrap(x, y, pal[4]); c.setWrap(x + 1, y, pal[4]);
          c.setWrap(x - 1, y + 1, pal[1]); c.setWrap(x, y + 1, pal[1]); c.setWrap(x + 1, y + 1, pal[0]); c.setWrap(x + 2, y + 1, pal[0]);
        } else {
          c.setWrap(x, y - 2, pal[5]); c.setWrap(x, y - 1, pal[5]); c.setWrap(x, y, pal[4]); c.setWrap(x, y + 1, pal[4]);
          c.setWrap(x + 1, y - 1, pal[1]); c.setWrap(x + 1, y, pal[1]); c.setWrap(x + 1, y + 1, pal[0]); c.setWrap(x + 1, y + 2, pal[0]);
        }
      }
    }
  });

  // --- Ceilings ---
  make('canopy', (c) => {
    const pal = [hex(0x091a0f), hex(0x13331c), hex(0x1f5229), hex(0x327836), hex(0x52a346), hex(0x82cc5e), hex(0xc6eb8a)];
    c.fill((x, y) => {
      const f = fbmWrap(x, y, 128, 6, 4, 239);
      const leaf = fbmWrap(x + 19, y + 53, 128, 16, 2, 241);
      const t = f * 0.65 + leaf * 0.45 - 0.05;
      return pickDither(t, pal, x, y);
    });
    // Sunlit dappled openings
    for (const [sx, sy, sr] of [[28, 32, 4.5], [92, 64, 5.2], [58, 108, 4.0]]) {
      c.ellipseWrap(sx, sy, sr, sr, hex(0xeafab5));
      c.ellipseWrap(sx, sy, sr * 0.6, sr * 0.6, hex(0xffffff));
    }
  });

  make('cave', (c) => {
    const pal = [hex(0x0d0a0d), hex(0x1d161b), hex(0x30262b), hex(0x47393f), hex(0x635054)];
    c.fill((x, y) => {
      const f = fbmWrap(x, y, 128, 6, 4, 251);
      const ring = Math.sin(f * Math.PI * 5) * 0.14;
      return pickDither(0.18 + f * 0.68 + ring, pal, x, y);
    });
  });

  make('temple', (c) => {
    const pal = [hex(0x21160e), hex(0x3b2818), hex(0x5c4026), hex(0x805a36), hex(0xa87c4b), hex(0xe0b24c)];
    c.fill((x, y) => {
      const mx = x % 64;
      const my = y % 64;
      const dEdge = Math.min(mx, 63 - mx, my, 63 - my);
      const f = (fbmWrap(x, y, 128, 8, 3, 257) - 0.5) * 0.16;
      if (dEdge < 3) return pal[0];
      if (dEdge < 6) return (mx < 6 || my < 6) ? pal[4] : pal[1];
      if (dEdge === 12 || dEdge === 13) return pal[5];
      if (dEdge === 14) return pal[0];
      if (dEdge > 24) return pickDither(0.32 + f, pal.slice(0, 4), x, y);
      return pickDither(0.45 + f - (dEdge < 12 ? 0.1 : 0), pal.slice(0, 5), x, y);
    });
    // Gilded corner rosettes
    for (const [rx, ry] of [[32, 32], [96, 32], [32, 96], [96, 96]]) {
      c.ellipse(rx, ry, 7, 7, pal[0]);
      c.ellipse(rx, ry, 5, 5, pal[5]);
      c.ellipse(rx, ry, 2, 2, hex(0xfff4ad));
    }
  });

  make('sky', (c) => {
    // Smooth panoramic zenith-to-horizon sky gradient (horizontally seamless, zero dithering)
    const skyPal = [
      hex(0x3a89cf), // zenith cerulean
      hex(0x4f9cd9),
      hex(0x6db3e5),
      hex(0x8ecbf0),
      hex(0xb5e4fa), // airy horizon blue
    ];
    c.fill((_x, y) => pickDither(y / 127, skyPal, 0, y));

    // Clean 3-tone cel-shaded cartoon cumulus clouds (wrap X only, strictly inside y = 22..96)
    const cloudShadow = hex(0xc0e0f2);
    const cloudBody = hex(0xe8f6fc);
    const cloudTop = hex(0xffffff);
    const puffGroups = [
      // Main hero bank (left)
      { baseY: 66, puffs: [[14, 62, 13, 10], [28, 54, 17, 13], [43, 60, 14, 10], [54, 64, 9, 7]] },
      // Mid-high wisp
      { baseY: 44, puffs: [[74, 41, 10, 7], [84, 38, 12, 8], [95, 42, 9, 6]] },
      // Right horizon puff
      { baseY: 86, puffs: [[102, 82, 11, 8], [114, 78, 14, 10], [126, 83, 11, 8]] },
    ];
    for (const group of puffGroups) {
      // Mask array on 128x128 so clouds shade cleanly across overlapping puffs (no internal circles)
      const mask = new Uint8Array(128 * 128);
      for (const [px, py, rx, ry] of group.puffs) {
        for (let dy = -Math.ceil(ry); dy <= Math.ceil(ry); dy++) {
          const ty = py + dy;
          if (ty < 22 || ty > 96 || ty > group.baseY) continue;
          for (let dx = -Math.ceil(rx); dx <= Math.ceil(rx); dx++) {
            const nd = (dx * dx) / (rx * rx) + (dy * dy) / (ry * ry);
            if (nd <= 1.0) {
              const tx = mod(px + dx, 128);
              mask[ty * 128 + tx] = 1;
            }
          }
        }
      }
      // Compute clean 3-tone cel shade: top highlight / ice body / flat blue-tinted underside
      for (let y = 22; y <= 96; y++) {
        for (let x = 0; x < 128; x++) {
          if (!mask[y * 128 + x]) continue;
          const underDist = group.baseY - y;
          const nearTop =
            y <= 22 ||
            !mask[(y - 1) * 128 + x] ||
            !mask[(y - 2) * 128 + x] ||
            !mask[(y - 3) * 128 + x];
          let col = cloudBody;
          if (underDist <= 3) col = cloudShadow;
          else if (nearTop) col = cloudTop;
          c.set(x, y, col);
        }
      }
    }
  });

  return out;
}

// ---------------------------------------------------------------------------
// 48x48 pixel-retro HUD icons (upscaled 2x -> 96x96 on transparent background)
// ---------------------------------------------------------------------------
function drawEggIcon(c) {
  const shell = [hex(0xa8680d), hex(0xd99a1e), hex(0xf7c942), hex(0xffe373), hex(0xfff9cc)];
  for (let y = 5; y <= 42; y++) {
    const t = (y - 5) / 37;
    const rx = 5.0 + Math.sin(t * Math.PI * 0.9) * 10.2 + t * 3.0;
    for (let x = 6; x <= 41; x++) {
      const dx = (x + 0.5 - 24.0) / rx;
      if (Math.abs(dx) <= 1.0) {
        let shade = 0.56 - dx * 0.36 - (t - 0.35) * 0.28;
        if (dx < -0.32 && t > 0.14 && t < 0.40) shade = 0.96;
        c.set(x, y, pickDither(shade, shell, x, y));
      }
    }
  }
  // Crisp speckles
  for (const [sx, sy, r] of [[29, 17, 1.8], [23, 27, 2.2], [32, 29, 1.6], [19, 34, 1.8], [28, 36, 1.4]]) {
    c.ellipse(sx, sy, r, r, hex(0x9e5d0c));
  }
  // Gloss sparkle
  c.ellipse(18, 17, 2.0, 3.2, hex(0xffffff));
}

function drawKeyIcon(c) {
  const bone = [hex(0x7d6e58), hex(0xb3a288), hex(0xdcd0b8), hex(0xf5ecda), hex(0xffffff)];
  // Bow loop
  c.ellipse(14.5, 24, 9.5, 9.5, bone[1]);
  c.ellipse(14.5, 22.8, 8.2, 7.6, bone[3]);
  for (let y = 18; y <= 30; y++) {
    for (let x = 10; x <= 20; x++) {
      if ((x - 14.5) ** 2 + (y - 24) ** 2 < 20.0) c.set(x, y, [0, 0, 0, 0]);
    }
  }
  // Shaft
  c.rect(22, 21, 20, 6, bone[2]);
  c.rect(22, 21, 20, 2, bone[4]);
  c.rect(22, 26, 20, 2, bone[0]);
  // Teeth
  c.rect(32, 27, 4, 8, bone[2]);
  c.rect(38, 27, 4, 10, bone[3]);
  c.rect(32, 34, 4, 1, bone[0]);
  c.rect(38, 36, 4, 1, bone[0]);
  // Gold collar band
  c.rect(22, 19, 4, 10, hex(0xf0b224));
  c.rect(22, 19, 4, 3, hex(0xfff099));
  c.rect(22, 27, 4, 2, hex(0x9e670b));
}

function drawMeatIcon(c) {
  // Bone tip
  c.rect(29, 20, 11, 8, hex(0xe8dec5));
  c.rect(29, 20, 11, 2, hex(0xffffff));
  c.rect(29, 26, 11, 2, hex(0xb5a68c));
  c.ellipse(40, 20, 3.6, 3.6, hex(0xfaf4e4));
  c.ellipse(40, 28, 3.6, 3.6, hex(0xd4c6a9));
  // Roast steak body
  c.ellipse(20.5, 24, 13.8, 11.2, hex(0x781f18));
  c.ellipse(19.8, 23.0, 12.2, 9.6, hex(0xb53426));
  c.ellipse(19.0, 21.8, 10.2, 7.6, hex(0xde533d));
  c.ellipse(17.5, 20.0, 7.2, 4.8, hex(0xf2795e));
  // Sear marks
  for (let i = -1; i <= 1; i++) {
    const sx = 12 + i * 5;
    for (let d = 0; d < 4; d++) c.set(sx + d, 27 - d, hex(0x781f18));
  }
  // Marrow center
  c.ellipse(19, 24, 4.6, 3.5, hex(0xfff2d6));
  c.ellipse(19, 24, 2.2, 1.6, hex(0xb8a382));
  // Gloss glint
  c.ellipse(14, 17, 2.6, 1.4, hex(0xffd6c9));
}

function drawStarIcon(c) {
  const gold = [hex(0xa8640d), hex(0xdc981c), hex(0xf7c93e), hex(0xffe670), hex(0xfffce0)];
  const cx = 24.0;
  const cy = 24.6;
  for (let y = 3; y <= 44; y++) {
    for (let x = 3; x <= 44; x++) {
      const dx = x + 0.5 - cx;
      const dy = y + 0.5 - cy;
      const r = Math.hypot(dx, dy);
      let ang = Math.atan2(dy, dx) + Math.PI / 2;
      if (ang < 0) ang += Math.PI * 2;
      const sector = (ang / ((Math.PI * 2) / 5)) % 1;
      const tri = Math.abs(sector - 0.5) * 2.0;
      const maxR = 8.4 + Math.pow(tri, 1.15) * 11.4;
      if (r <= maxR) {
        let shade = 0.72 - (dy / 20.0) * 0.25 - (dx / 24.0) * 0.16;
        if (r < 6.0 && dy < 1.5) shade = 0.98;
        c.set(x, y, pickDither(shade, gold, x, y));
      }
    }
  }
}

function buildIcons() {
  const out = {};
  const make = (name, fn) => {
    const c = makeCanvas(48, 48);
    fn(c);
    c.outline(INK);
    out[name] = upscaleNearest(c.buf, 48, 48, 2);
  };
  make('egg', drawEggIcon);
  make('key', drawKeyIcon);
  make('meat', drawMeatIcon);
  make('star', drawStarIcon);
  return out;
}

// ---------------------------------------------------------------------------
// 48x48 pixel-retro world pickups & VFX sprites (upscaled 2x -> 96x96)
// Binary alpha ONLY (0 or 255) — matches bake_sprite_rgba cutoff cleanly!
// ---------------------------------------------------------------------------
function drawDiamondSpark(c, cx, cy, rOuter, rInner, colOuter, colInner) {
  for (let y = Math.floor(cy - rOuter - 1); y <= Math.ceil(cy + rOuter + 1); y++) {
    for (let x = Math.floor(cx - rOuter - 1); x <= Math.ceil(cx + rOuter + 1); x++) {
      const dx = Math.abs(x + 0.5 - cx);
      const dy = Math.abs(y + 0.5 - cy);
      const d = dx + dy;
      const cross = Math.min(dx, dy);
      // Tapered concave 4-point diamond sparkle (sharp tips, plump center)
      const taper = rInner * 0.95 * Math.pow(Math.max(0, 1 - Math.max(dx, dy) / Math.max(1, rOuter)), 1.6);
      if (Math.max(dx, dy) <= rOuter && (cross <= taper + 0.35 || d <= rInner * 0.95)) {
        const inner = Math.max(dx, dy) <= rOuter * 0.55 && (cross <= taper * 0.55 || d <= rInner * 0.58);
        c.set(x, y, inner ? colInner : colOuter);
      }
    }
  }
}

function drawMiniStar(c, cx, cy, r, colFill, colHi) {
  for (let y = Math.floor(cy - r - 1); y <= Math.ceil(cy + r + 1); y++) {
    for (let x = Math.floor(cx - r - 1); x <= Math.ceil(cx + r + 1); x++) {
      const dx = x + 0.5 - cx;
      const dy = y + 0.5 - cy;
      const dist = Math.hypot(dx, dy);
      let ang = Math.atan2(dy, dx) + Math.PI / 2;
      if (ang < 0) ang += Math.PI * 2;
      const sector = (ang / ((Math.PI * 2) / 5)) % 1;
      const tri = Math.abs(sector - 0.5) * 2.0;
      const maxR = r * 0.42 + Math.pow(tri, 1.15) * (r * 0.62);
      if (dist <= maxR) {
        c.set(x, y, dist < r * 0.38 || dy < -r * 0.15 ? colHi : colFill);
      }
    }
  }
}

function drawSpikyBurst(c, cx, cy, spikes, rOuter, rInner, rot, pal) {
  for (let y = 0; y < c.h; y++) {
    for (let x = 0; x < c.w; x++) {
      const dx = x + 0.5 - cx;
      const dy = y + 0.5 - cy;
      const dist = Math.hypot(dx, dy);
      if (dist > rOuter + 1) continue;
      let ang = Math.atan2(dy, dx) + rot;
      if (ang < 0) ang += Math.PI * 2;
      const sector = (ang / ((Math.PI * 2) / spikes)) % 1;
      const tri = Math.abs(sector - 0.5) * 2.0;
      const maxR = rInner + Math.pow(tri, 1.55) * (rOuter - rInner);
      if (dist <= maxR) {
        const u = dist / Math.max(1, maxR);
        let col = pal[pal.length - 1];
        if (u > 0.72) col = pal[0];
        else if (u > 0.46) col = pal[1];
        else if (u > 0.25) col = pal[2];
        c.set(x, y, col);
      }
    }
  }
}

function buildWorldSprites() {
  const out = {};
  const make = (name, outlineCol, fn) => {
    const c = makeCanvas(48, 48);
    fn(c);
    if (outlineCol) c.outline(outlineCol);
    out[name] = upscaleNearest(c.buf, 48, 48, 2);
  };

  // --- Pickups (synced with HUD icons + extra playful sparkle!) ---
  make('egg_0', INK, (c) => {
    drawEggIcon(c);
    // Cheeky pickup glint dots spaced cleanly off the shell
    drawDiamondSpark(c, 9, 9, 3.4, 1.4, hex(0xffe670), hex(0xffffff));
    c.rect(36, 11, 2, 2, hex(0xfff9cc));
    c.set(37, 11, hex(0xffffff));
  });

  make('meat_0', INK, (c) => {
    drawMeatIcon(c);
    // Cartoon juicy shine pip on steak top
    c.rect(12, 14, 3, 2, hex(0xffffff));
    c.set(16, 14, hex(0xffe0d6));
  });

  make('key_0', INK, (c) => {
    drawKeyIcon(c);
    drawDiamondSpark(c, 10, 11, 3.5, 1.5, hex(0xffe670), hex(0xffffff));
  });

  make('star_0', INK, (c) => {
    drawStarIcon(c);
    // Cheeky shine pips around points
    c.rect(9, 10, 2, 2, hex(0xfffce0));
    c.rect(37, 11, 2, 2, hex(0xffffff));
    c.set(38, 35, hex(0xffe670));
  });

  // --- Exit Portal (glowing 3-toed prehistoric dino footprint medallion) ---
  for (let frame = 0; frame < 2; frame++) {
    const pulse = frame === 1;
    make(`exit_${frame}`, null, (c) => {
      const cx = 24, cy = 24;
      // Opaque Bayer-dithered aura pips (no translucent alpha!)
      for (let y = 1; y < 47; y++) {
        for (let x = 1; x < 47; x++) {
          const d = Math.hypot(x + 0.5 - cx, y + 0.5 - cy);
          const outerLim = pulse ? 22.8 : 21.6;
          if (d >= 16.5 && d <= outerLim) {
            const band = 1.0 - (d - 16.5) / (outerLim - 16.5);
            if (bayer4(x, y) < band * (pulse ? 0.85 : 0.62)) {
              c.set(x, y, pulse ? hex(0xc6ff96) : hex(0x88f08f));
            }
          }
        }
      }
      // Solid bordered medallion disc
      c.ellipse(cx, cy, 17.5, 17.5, INK);
      c.ellipse(cx, cy, 15.8, 15.8, pulse ? hex(0x52c75a) : hex(0x3ba84c));
      c.ellipse(cx, cy - 0.5, 14.0, 14.0, pulse ? hex(0x85f279) : hex(0x69de73));
      c.ellipse(cx, cy, 11.6, 11.6, pulse ? hex(0xe8ffd6) : hex(0xd1f7ce));
      // Bold 3-toed prehistoric dino footprint
      const footCol = hex(0x1f612d);
      const footHi = hex(0x2f8740);
      c.ellipse(cx, cy + 3.8, 4.6, 5.4, footCol);
      c.ellipse(cx - 0.8, cy + 2.6, 2.2, 2.4, footHi);
      // 3 chunky toes
      c.ellipse(cx, cy - 5.2, 2.4, 3.6, footCol);
      c.ellipse(cx - 5.6, cy - 2.4, 2.3, 3.4, footCol);
      c.ellipse(cx + 5.6, cy - 2.4, 2.3, 3.4, footCol);
      c.set(cx - 1, cy - 6, footHi);
      c.set(cx - 6, cy - 3, footHi);
      c.set(cx + 5, cy - 3, footHi);
      // Orbiting diamond sparkles (shift 45 deg between frame 0 and 1)
      const angleBase = pulse ? Math.PI / 4 : 0;
      for (let i = 0; i < 4; i++) {
        const a = angleBase + (i * Math.PI) / 2;
        const sx = cx + Math.cos(a) * 19.2;
        const sy = cy + Math.sin(a) * 19.2;
        drawDiamondSpark(c, sx, sy, pulse ? 3.5 : 3.0, 1.4, hex(0xfff599), hex(0xffffff));
      }
    });
  }

  // --- Dungeon Torch (wooden handle + iron cup + flickering pixel flame) ---
  for (let frame = 0; frame < 2; frame++) {
    const lean = frame === 0 ? -1 : 1;
    make(`torch_${frame}`, INK, (c) => {
      // Wooden handle
      const wood = [hex(0x472814), hex(0x6e4020), hex(0x965b30), hex(0xba7a45)];
      for (let y = 21; y <= 44; y++) {
        const halfW = y < 27 ? 3.2 : 2.6;
        for (let x = 20; x <= 28; x++) {
          const dx = x + 0.5 - 24;
          if (Math.abs(dx) <= halfW) {
            const grain = (y % 5 === 0 && x === 24) ? 0 : (dx < -0.5 ? 3 : (dx > 0.8 ? 0 : 1));
            c.set(x, y, wood[grain]);
          }
        }
      }
      // Iron sconce cup + collar band
      c.rect(19, 20, 10, 4, hex(0x4d5663));
      c.rect(20, 20, 8, 1, hex(0x9aa6b5));
      c.rect(19, 23, 10, 1, hex(0x282e36));
      c.rect(20, 24, 8, 2, hex(0x3a414d));
      c.rect(20, 35, 8, 2, hex(0x4d5663));
      c.set(21, 35, hex(0x9aa6b5));

      // Animated 3-tone flame
      for (let y = 4; y <= 21; y++) {
        const t = (21 - y) / 17; // 0 bottom -> 1 tip
        const sway = Math.sin(t * Math.PI * 1.15) * lean * 2.2;
        const cx = 24 + sway;
        const rx = t < 0.25 ? 4.2 + t * 5.0 : Math.max(0.8, (1.0 - t) * 7.8);
        for (let x = 14; x <= 34; x++) {
          const adx = Math.abs(x + 0.5 - cx);
          if (adx <= rx) {
            const u = adx / rx;
            let col = hex(0xe84215); // outer fiery red-orange
            if (t < 0.80 && u < 0.72) col = hex(0xff9c1f); // bright orange
            if (t < 0.55 && u < 0.48) col = hex(0xffe354); // golden yellow
            if (t < 0.34 && u < 0.28) col = hex(0xfffde6); // white-hot core
            c.set(x, y, col);
          }
        }
      }
      // Rising spark pip
      const sy = frame === 0 ? 5 : 3;
      const sx = frame === 0 ? 28 : 19;
      c.rect(sx, sy, 2, 2, hex(0xffe354));
      c.set(sx, sy, hex(0xffffff));
    });
  }

  // --- Fireball (chunky spinning arcade flame) ---
  for (let frame = 0; frame < 2; frame++) {
    make(`fire_${frame}`, hex(0x421108), (c) => {
      const rot = frame === 0 ? 0.15 : 0.65;
      drawSpikyBurst(c, 24, 24, 7, 19.5, 11.5, rot, [
        hex(0xd93016),
        hex(0xff721c),
        hex(0xffcc33),
        hex(0xfff8c4),
      ]);
      // Hot playful core highlight
      c.ellipse(23, 22, 6.5, 6.0, hex(0xffe66b));
      c.ellipse(22, 21, 3.8, 3.4, hex(0xffffff));
      // Orbiting flame embers
      const ex = frame === 0 ? 9 : 37;
      const ey = frame === 0 ? 14 : 33;
      c.rect(ex, ey, 3, 3, hex(0xff9c1f));
      c.set(ex + 1, ey + 1, hex(0xfff8c4));
    });
  }

  // --- Ember (glowing cinder nugget) ---
  make('ember_0', hex(0x4a1608), (c) => {
    c.ellipse(24, 24, 7.5, 6.8, hex(0xd93b14));
    c.ellipse(23.5, 23.5, 5.4, 4.8, hex(0xff941f));
    c.ellipse(23, 23, 3.0, 2.6, hex(0xfff2a6));
    c.rect(14, 15, 2, 2, hex(0xffb833));
    c.rect(32, 31, 2, 2, hex(0xff721c));
  });

  // --- Spark (punchy comic-book hit-flash star, upright) ---
  make('spark_0', INK, (c) => {
    drawSpikyBurst(c, 24, 24, 5, 20.5, 7.8, Math.PI / 2, [
      hex(0xf59f16),
      hex(0xffd236),
      hex(0xfff08a),
      hex(0xffffff),
    ]);
  });

  // --- Glint (golden item sparkle) ---
  make('glint_0', hex(0x9e630b), (c) => {
    drawDiamondSpark(c, 24, 24, 20.0, 6.8, hex(0xffd43b), hex(0xfffde6));
    c.rect(12, 12, 2, 2, hex(0xfff6a8));
    c.rect(34, 34, 2, 2, hex(0xfff6a8));
  });

  // --- GlintMeat (juicy coral-pink meat sparkle) ---
  make('glintMeat_0', hex(0x872318), (c) => {
    drawDiamondSpark(c, 24, 24, 20.0, 6.8, hex(0xff6b57), hex(0xfff0eb));
    c.rect(12, 34, 2, 2, hex(0xffb8ad));
    c.rect(34, 12, 2, 2, hex(0xffb8ad));
  });

  // --- Water Spray (3-frame frothy cartoon splash bubbles & droplets) ---
  const sprayFrames = [
    [[24, 26, 6.2], [17, 29, 4.0], [31, 28, 4.2], [23, 18, 3.2]],
    [[24, 24, 7.4], [14, 22, 5.4], [34, 21, 5.0], [18, 34, 4.6], [31, 35, 4.2], [26, 12, 3.5]],
    [[11, 15, 4.4], [37, 14, 4.0], [8, 31, 3.8], [39, 30, 4.2], [20, 8, 3.2], [28, 39, 3.6], [23, 25, 2.8]],
  ];
  for (let f = 0; f < 3; f++) {
    make(`spray_${f}`, hex(0x134e63), (c) => {
      for (const [bx, by, r] of sprayFrames[f]) {
        c.ellipse(bx, by, r, r, hex(0x42b4cc));
        c.ellipse(bx - 0.5, by - 0.5, r * 0.78, r * 0.78, hex(0x9be6f5));
        c.ellipse(bx - r * 0.3, by - r * 0.3, Math.max(1.2, r * 0.32), Math.max(1.2, r * 0.32), hex(0xffffff));
      }
    });
  }

  // --- Boom (3-frame chunky 16-bit arcade POW starburst) ---
  make('boom_0', INK, (c) => {
    drawSpikyBurst(c, 24, 24, 8, 16.5, 8.2, 0.2, [
      hex(0xe8481c),
      hex(0xff9f1c),
      hex(0xffe666),
      hex(0xffffff),
    ]);
  });
  make('boom_1', INK, (c) => {
    drawSpikyBurst(c, 24, 24, 10, 21.8, 10.5, 0.0, [
      hex(0xd93814),
      hex(0xff8e1c),
      hex(0xffd94a),
      hex(0xfffde6),
    ]);
  });
  make('boom_2', INK, (c) => {
    // Breaking shock puffs + flying golden shards
    const shards = [
      [11, 13, 3.6], [36, 12, 3.4], [9, 33, 3.2], [38, 34, 3.8],
      [24, 7, 3.0], [23, 40, 3.2],
    ];
    for (const [sx, sy, r] of shards) {
      c.ellipse(sx, sy, r, r, hex(0xff9f1c));
      c.ellipse(sx - 0.5, sy - 0.5, r * 0.55, r * 0.55, hex(0xfff6b8));
    }
    drawSpikyBurst(c, 24, 24, 8, 12.5, 6.0, 0.4, [
      hex(0xffe066),
      hex(0xfff3a8),
      hex(0xffffff),
    ]);
  });

  // --- Poof (3-frame goofy cartoon defeat puff + orbiting dizzy stars!) ---
  make('poof_0', INK, (c) => {
    // Plump comic cloud burst
    const puffs = [[24, 26, 9.0], [16, 27, 6.2], [32, 27, 6.2], [20, 20, 5.8], [29, 21, 5.5]];
    for (const [px, py, r] of puffs) c.ellipse(px, py, r, r, hex(0xdcd3c3));
    for (const [px, py, r] of puffs) c.ellipse(px - 0.8, py - 1.2, r * 0.78, r * 0.78, hex(0xfaf4e8));
    // Crisp dark-bordered dizzy stars popping out the top
    const stars = makeCanvas(48, 48);
    drawMiniStar(stars, 12, 13, 4.4, hex(0xffb300), hex(0xfff59d));
    drawMiniStar(stars, 36, 12, 4.0, hex(0xffb300), hex(0xfff59d));
    stars.outline(hex(0x6b3e06));
    for (let y = 0; y < 48; y++) {
      for (let x = 0; x < 48; x++) {
        const i = (y * 48 + x) * 4;
        if (stars.buf[i + 3] > 0) c.set(x, y, [stars.buf[i], stars.buf[i + 1], stars.buf[i + 2], 255]);
      }
    }
  });
  make('poof_1', INK, (c) => {
    // Expanding fluffy inner puff ring + high-contrast orbiting dizzy stars
    const puffs = [[16, 29, 5.4], [32, 29, 5.2], [24, 17, 5.0], [24, 33, 4.8]];
    for (const [px, py, r] of puffs) c.ellipse(px, py, r, r, hex(0xd4cab8));
    for (const [px, py, r] of puffs) c.ellipse(px - 0.5, py - 0.8, r * 0.76, r * 0.76, hex(0xfaf4e8));
    const stars = makeCanvas(48, 48);
    for (let i = 0; i < 6; i++) {
      const a = (i * Math.PI * 2) / 6 - Math.PI / 2;
      const sx = 24 + Math.cos(a) * 15.8;
      const sy = 24 + Math.sin(a) * 15.8;
      drawMiniStar(stars, sx, sy, i % 2 === 0 ? 4.8 : 4.2, hex(0xffb81c), hex(0xfff5a8));
    }
    stars.outline(hex(0x6b3e06));
    for (let y = 0; y < 48; y++) {
      for (let x = 0; x < 48; x++) {
        const i = (y * 48 + x) * 4;
        if (stars.buf[i + 3] > 0) c.set(x, y, [stars.buf[i], stars.buf[i + 1], stars.buf[i + 2], 255]);
      }
    }
  });
  make('poof_2', INK, (c) => {
    // Scattered drifting cartoon dizzy stars + tiny puff dots
    const stars = makeCanvas(48, 48);
    for (let i = 0; i < 5; i++) {
      const a = (i * Math.PI * 2) / 5 - 0.4;
      const sx = 24 + Math.cos(a) * 16.8;
      const sy = 24 + Math.sin(a) * 16.8;
      drawMiniStar(stars, sx, sy, 3.8, hex(0xffc926), hex(0xfff8c4));
    }
    stars.outline(hex(0x6b3e06));
    for (const [px, py, r] of [[18, 22, 2.6], [30, 26, 2.4], [24, 30, 2.1]]) {
      c.ellipse(px, py, r, r, hex(0xfaf4e8));
    }
    for (let y = 0; y < 48; y++) {
      for (let x = 0; x < 48; x++) {
        const i = (y * 48 + x) * 4;
        if (stars.buf[i + 3] > 0) c.set(x, y, [stars.buf[i], stars.buf[i + 1], stars.buf[i + 2], 255]);
      }
    }
  });

  return out;
}

// ---------------------------------------------------------------------------
// 32x32 goofy pixel-retro T. rex head app icon -> 256x256 PNG + multi-size ICO
// ---------------------------------------------------------------------------
function drawAppIcon32() {
  const c = makeCanvas(32, 32);
  const bgA = hex(0x2a6938);
  const bgB = hex(0x3a8744);
  const rim = hex(0xf5b82e);
  const rimHi = hex(0xffe97d);
  const rimSh = hex(0x9e630b);

  // Rounded badge with retro sunlit radial rays
  for (let y = 1; y < 31; y++) {
    for (let x = 1; x < 31; x++) {
      const dx = Math.max(0, Math.abs(x + 0.5 - 16) - 10.5);
      const dy = Math.max(0, Math.abs(y + 0.5 - 16) - 10.5);
      const d = Math.hypot(dx, dy);
      if (d <= 4.5) {
        if (d > 3.2) {
          c.set(x, y, INK);
        } else if (d > 2.0) {
          c.set(x, y, y < 14 ? rimHi : (y > 20 ? rimSh : rim));
        } else {
          const ang = Math.atan2(y - 16, x - 16);
          const ray = Math.floor((ang + Math.PI) / (Math.PI / 4)) & 1;
          c.set(x, y, ray ? bgB : bgA);
        }
      }
    }
  }

  // Goofy chunky T. rex head silhouette (facing right with big happy overbite!)
  const body = makeCanvas(32, 32);
  const gMain = hex(0x56bd5c);
  const gHi = hex(0x8ee06c);
  const gSh = hex(0x317d3e);
  const gStripe = hex(0x245e30);
  const mouth = hex(0x8f2431);
  const tongue = hex(0xe85a6b);
  const tooth = hex(0xfffbe8);

  // Neck stub (stays cleanly inside the gold badge)
  body.rect(7, 19, 9, 7, gMain);
  body.rect(7, 19, 3, 7, gSh);
  // Cranium + goofy boxy snout
  body.rect(6, 8, 13, 12, gMain);
  body.rect(14, 7, 12, 9, gMain);
  // Lower goofy recessed jaw
  body.rect(12, 20, 10, 4, gMain);
  body.rect(12, 23, 10, 1, gSh);
  // Belly / chin cream highlight
  body.rect(10, 23, 8, 3, hex(0xccf0a8));
  // Upper highlights
  body.rect(7, 8, 10, 2, gHi);
  body.rect(14, 7, 11, 2, gHi);
  body.rect(24, 8, 2, 7, gSh);
  // Cute goofy forehead tiger stripes
  body.rect(7, 10, 3, 2, gStripe);
  body.rect(6, 14, 4, 2, gStripe);
  body.rect(11, 8, 2, 2, gStripe);
  // Nostril
  body.rect(22, 10, 2, 2, gStripe);
  // Wide goofy open grin
  body.rect(15, 16, 10, 4, mouth);
  body.rect(16, 19, 6, 1, tongue);
  // Uneven goofy ivory fangs
  body.rect(16, 16, 2, 2, tooth);
  body.rect(20, 16, 2, 3, tooth); // hero goofy buck-tooth!
  body.rect(23, 16, 2, 2, tooth);
  body.rect(18, 18, 2, 2, tooth);
  // Big goofy cartoon eye (oversized sclera, cheeky slightly crossed/eager pupil)
  body.rect(12, 9, 6, 6, hex(0xffffff));
  body.rect(15, 11, 3, 3, INK);
  body.set(16, 11, hex(0xffffff)); // eye sparkle
  // Cheeky raised eyebrow ridge
  body.rect(11, 7, 7, 2, gHi);
  body.set(12, 6, gHi);
  body.set(13, 6, gHi);
  // Little goofy blush dot on cheek
  body.rect(11, 16, 2, 1, hex(0xf28d8d));

  body.outline(INK);

  // Composite rex head onto badge
  for (let y = 0; y < 32; y++) {
    for (let x = 0; x < 32; x++) {
      const i = (y * 32 + x) * 4;
      if (body.buf[i + 3] > 0) {
        c.set(x, y, [body.buf[i], body.buf[i + 1], body.buf[i + 2], 255]);
      }
    }
  }
  return c.buf;
}

function buildAppIcon() {
  const base32 = drawAppIcon32();
  const icon64 = upscaleNearest(base32, 32, 32, 2);
  const icon256 = upscaleNearest(base32, 32, 32, 8);
  const icon16 = downsampleNearest(base32, 32, 32, 16, 16);
  writePng(path.join(PKG_DIR, 'icon.png'), 256, 256, icon256);
  writeIco(path.join(PKG_DIR, 'icon.ico'), [
    { size: 16, png: encodePng(16, 16, icon16) },
    { size: 32, png: encodePng(32, 32, base32) },
    { size: 64, png: encodePng(64, 64, icon64) },
    { size: 256, png: encodePng(256, 256, icon256) },
  ]);
  return 2;
}

// ---------------------------------------------------------------------------
// CLI entry point
// ---------------------------------------------------------------------------
const args = new Set(process.argv.slice(2));
const wantTex = args.size === 0 || args.has('--textures');
const wantIcons = args.size === 0 || args.has('--icons');
const wantSprites = args.size === 0 || args.has('--sprites');
const wantPkg = args.size === 0 || args.has('--packaging');

let count = 0;
if (wantTex) {
  const textures = buildTextures();
  const manifest = {};
  for (const [name, buf] of Object.entries(textures)) {
    writePng(path.join(TEX_DIR, `${name}.png`), TEX_SIZE, TEX_SIZE, buf);
    manifest[name] = {
      w: TEX_SIZE,
      h: TEX_SIZE,
      unitScale: name === 'sky' ? TEX_SIZE / 6 : TEX_SIZE,
      flatLit: name === 'sky',
    };
    count++;
  }
  fs.writeFileSync(path.join(TEX_DIR, 'manifest.json'), JSON.stringify(manifest, null, 2) + '\n');
  console.log(`wrote ${Object.keys(textures).length} pixel-retro textures (${TEX_SIZE}x${TEX_SIZE}) + manifest.json`);
}
if (wantIcons) {
  const icons = buildIcons();
  for (const [name, buf] of Object.entries(icons)) {
    writePng(path.join(ICON_DIR, `${name}.png`), 96, 96, buf);
    count++;
  }
  console.log(`wrote ${Object.keys(icons).length} pixel-retro icons (48x48 -> 96x96)`);
}
if (wantSprites) {
  const sprites = buildWorldSprites();
  for (const [name, buf] of Object.entries(sprites)) {
    writePng(path.join(SPR_DIR, `${name}.png`), 96, 96, buf);
    count++;
  }
  console.log(`wrote ${Object.keys(sprites).length} pixel-retro world sprites (48x48 -> 96x96)`);
}
if (wantPkg) {
  const n = buildAppIcon();
  count += n;
  console.log('wrote native/packaging/icon.png (256x256) + icon.ico (16/32/64/256)');
}
console.log(`done (${count} files)`);
