#!/usr/bin/env node
// Pure-Node sprite sheet slicer & pixel-art cleaner (zero external dependencies).
// Supports 8-bit PNG (RGB/RGBA, all 5 filter types), border flood-fill magenta removal,
// fringe despill, tight bounding box crop, crisp nearest-neighbor pixel downscale with
// bottom-aligned grounding, uniform #20140f 1px outline, and integer upscale to target size.
//
// Usage:
//   node tools/slice_sprites.js --sheet path.png --cols 4 --rows 3 --grid 48 --scale 2 \
//     --map "0,0:raptor_0;1,0:raptor_1;..." [--out native/assets/sprites] [--flip-rows "1"]

'use strict';

const fs = require('fs');
const path = require('path');
const zlib = require('zlib');

// ---------------------------------------------------------------------------
// Minimal 8-bit PNG decoder (RGB & RGBA, non-interlaced, filters 0..4)
// ---------------------------------------------------------------------------
function paethPredictor(a, b, c) {
  const p = a + b - c;
  const pa = Math.abs(p - a);
  const pb = Math.abs(p - b);
  const pc = Math.abs(p - c);
  if (pa <= pb && pa <= pc) return a;
  if (pb <= pc) return b;
  return c;
}

function readPng(filePath) {
  const data = fs.readFileSync(filePath);
  const sig = [137, 80, 78, 71, 13, 10, 26, 10];
  for (let i = 0; i < 8; i++) {
    if (data[i] !== sig[i]) throw new Error(`${filePath}: not a PNG`);
  }
  let pos = 8;
  let width = 0;
  let height = 0;
  let bitDepth = 0;
  let colorType = 0;
  const idatChunks = [];
  while (pos < data.length) {
    const len = data.readUInt32BE(pos);
    const type = data.toString('ascii', pos + 4, pos + 8);
    const chunk = data.subarray(pos + 8, pos + 8 + len);
    pos += 12 + len;
    if (type === 'IHDR') {
      width = chunk.readUInt32BE(0);
      height = chunk.readUInt32BE(4);
      bitDepth = chunk[8];
      colorType = chunk[9];
      if (bitDepth !== 8) throw new Error(`unsupported bitDepth ${bitDepth}`);
      if (colorType !== 2 && colorType !== 6) throw new Error(`unsupported colorType ${colorType}`);
    } else if (type === 'IDAT') {
      idatChunks.push(chunk);
    } else if (type === 'IEND') {
      break;
    }
  }
  const bpp = colorType === 6 ? 4 : 3;
  const stride = width * bpp;
  const inflated = zlib.inflateSync(Buffer.concat(idatChunks));
  const raw = Buffer.alloc(height * stride);
  for (let y = 0; y < height; y++) {
    const filter = inflated[y * (stride + 1)];
    const srcOff = y * (stride + 1) + 1;
    const dstOff = y * stride;
    for (let x = 0; x < stride; x++) {
      const s = inflated[srcOff + x];
      const a = x >= bpp ? raw[dstOff + x - bpp] : 0;
      const b = y > 0 ? raw[dstOff - stride + x] : 0;
      const c = (y > 0 && x >= bpp) ? raw[dstOff - stride + x - bpp] : 0;
      let v = s;
      if (filter === 1) v = (s + a) & 0xff;
      else if (filter === 2) v = (s + b) & 0xff;
      else if (filter === 3) v = (s + ((a + b) >> 1)) & 0xff;
      else if (filter === 4) v = (s + paethPredictor(a, b, c)) & 0xff;
      raw[dstOff + x] = v;
    }
  }
  const rgba = Buffer.alloc(width * height * 4);
  if (bpp === 4) {
    raw.copy(rgba);
  } else {
    for (let i = 0, j = 0; i < width * height; i++, j += 3) {
      rgba[i * 4] = raw[j];
      rgba[i * 4 + 1] = raw[j + 1];
      rgba[i * 4 + 2] = raw[j + 2];
      rgba[i * 4 + 3] = 255;
    }
  }
  return { width, height, rgba };
}

// ---------------------------------------------------------------------------
// Minimal RGBA PNG encoder
// ---------------------------------------------------------------------------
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

function pngChunk(type, data) {
  const typeBuf = Buffer.from(type, 'ascii');
  const len = Buffer.alloc(4);
  len.writeUInt32BE(data.length, 0);
  const crc = Buffer.alloc(4);
  crc.writeUInt32BE(crc32(Buffer.concat([typeBuf, data])), 0);
  return Buffer.concat([len, typeBuf, data, crc]);
}

function writePng(filePath, width, height, rgba) {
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
  const idat = zlib.deflateSync(raw, { level: 9 });
  const sig = Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]);
  fs.mkdirSync(path.dirname(filePath), { recursive: true });
  fs.writeFileSync(filePath, Buffer.concat([sig, pngChunk('IHDR', ihdr), pngChunk('IDAT', idat), pngChunk('IEND', Buffer.alloc(0))]));
}

// ---------------------------------------------------------------------------
// Sprite cell cleanup, downscale, outline, and upscale
// ---------------------------------------------------------------------------
function colorDist(r, g, b, tr, tg, tb) {
  return Math.hypot(r - tr, g - tg, b - tb);
}

function isBgCandidate(r, g, b, bg, bgMode) {
  const d = colorDist(r, g, b, bg[0], bg[1], bg[2]);
  if (bgMode === 'green') {
    const green = g > 120 && (g - r) > 40 && (g - b) > 40;
    return d < 92 || green;
  }
  const magenta = r > 125 && b > 125 && g < 115 && (r - g) > 45 && (b - g) > 45;
  return d < 92 || magenta;
}

function extractCell(sheet, x0, y0, cw, ch, bgMode) {
  const buf = Buffer.alloc(cw * ch * 4);
  for (let y = 0; y < ch; y++) {
    for (let x = 0; x < cw; x++) {
      const si = ((y0 + y) * sheet.width + (x0 + x)) * 4;
      const di = (y * cw + x) * 4;
      buf[di] = sheet.rgba[si];
      buf[di + 1] = sheet.rgba[si + 1];
      buf[di + 2] = sheet.rgba[si + 2];
      buf[di + 3] = sheet.rgba[si + 3];
    }
  }
  // Sample corner average as background color (fallback to magenta #FF00FF)
  const samples = [
    [1, 1], [cw - 2, 1], [1, ch - 2], [cw - 2, ch - 2],
  ];
  let br = 0, bg = 0, bb = 0;
  for (const [sx, sy] of samples) {
    const i = (sy * cw + sx) * 4;
    br += buf[i]; bg += buf[i + 1]; bb += buf[i + 2];
  }
  const bgCol = [Math.round(br / 4), Math.round(bg / 4), Math.round(bb / 4)];

  // 1. Border flood-fill removal
  const visited = new Uint8Array(cw * ch);
  const stack = [];
  const push = (x, y) => {
    if (x < 0 || y < 0 || x >= cw || y >= ch) return;
    const idx = y * cw + x;
    if (visited[idx]) return;
    visited[idx] = 1;
    const i = idx * 4;
    if (buf[i + 3] === 0 || isBgCandidate(buf[i], buf[i + 1], buf[i + 2], bgCol, bgMode)) {
      buf[i + 3] = 0;
      stack.push(idx);
    }
  };
  for (let x = 0; x < cw; x++) { push(x, 0); push(x, ch - 1); }
  for (let y = 0; y < ch; y++) { push(0, y); push(cw - 1, y); }
  while (stack.length > 0) {
    const idx = stack.pop();
    const x = idx % cw;
    const y = (idx / cw) | 0;
    push(x - 1, y);
    push(x + 1, y);
    push(x, y - 1);
    push(x, y + 1);
  }

  // Also clear enclosed chroma-key holes (e.g. between legs, arms, or fern fronds)
  for (let y = 1; y < ch - 1; y++) {
    for (let x = 1; x < cw - 1; x++) {
      const i = (y * cw + x) * 4;
      if (buf[i + 3] === 0) continue;
      const r = buf[i], g = buf[i + 1], b = buf[i + 2];
      if (bgMode === 'green') {
        if (g > 130 && (g - r) > 38 && (g - b) > 38) buf[i + 3] = 0;
      } else if (r > 130 && b > 130 && g < 125 && (r - g) > 38 && (b - g) > 38) {
        buf[i + 3] = 0;
      }
    }
  }

  // 2. Despill 2 passes of fringe pixels next to transparency
  for (let pass = 0; pass < 2; pass++) {
    const copy = Buffer.from(buf);
    for (let y = 0; y < ch; y++) {
      for (let x = 0; x < cw; x++) {
        const i = (y * cw + x) * 4;
        if (copy[i + 3] === 0) continue;
        const adjTrans =
          (x > 0 && copy[i - 4 + 3] === 0) ||
          (x < cw - 1 && copy[i + 4 + 3] === 0) ||
          (y > 0 && copy[i - cw * 4 + 3] === 0) ||
          (y < ch - 1 && copy[i + cw * 4 + 3] === 0);
        if (!adjTrans) continue;
        const r = copy[i], g = copy[i + 1], b = copy[i + 2];
        const spill = bgMode === 'green'
          ? (g > r + 28 && g > b + 28)
          : (r > g + 28 && b > g + 28);
        if (spill || colorDist(r, g, b, bgCol[0], bgCol[1], bgCol[2]) < 110) {
          buf[i + 3] = 0;
        }
      }
    }
  }

  // 3. Remove tiny isolated noise specks (< 25 px) via simple neighbor check & find bbox
  let minX = cw, minY = ch, maxX = -1, maxY = -1;
  for (let y = 2; y < ch - 2; y++) {
    for (let x = 2; x < cw - 2; x++) {
      const i = (y * cw + x) * 4;
      if (buf[i + 3] === 0) continue;
      let n = 0;
      for (let dy = -2; dy <= 2; dy++) {
        for (let dx = -2; dx <= 2; dx++) {
          if (buf[((y + dy) * cw + (x + dx)) * 4 + 3] > 0) n++;
        }
      }
      if (n < 6) continue;
      if (x < minX) minX = x;
      if (x > maxX) maxX = x;
      if (y < minY) minY = y;
      if (y > maxY) maxY = y;
    }
  }
  if (maxX < minX) throw new Error(`empty sprite cell at (${x0},${y0})`);
  return { buf, cw, ch, minX, minY, maxX, maxY };
}

function downsampleToGrid(cell, gridSize, padBox, bottomY, flipX) {
  const { buf, cw, ch, minX, minY, maxX, maxY } = cell;
  const bw = maxX - minX + 1;
  const bh = maxY - minY + 1;
  const scale = Math.min(padBox / bw, padBox / bh);
  const dw = Math.max(1, Math.round(bw * scale));
  const dh = Math.max(1, Math.round(bh * scale));
  const dstX = Math.floor((gridSize - dw) / 2);
  const dstY = Math.max(1, bottomY - dh + 1);

  const out = Buffer.alloc(gridSize * gridSize * 4);
  for (let y = 0; y < dh; y++) {
    for (let x = 0; x < dw; x++) {
      const srcX0 = minX + (x / dw) * bw;
      const srcX1 = minX + ((x + 1) / dw) * bw;
      const srcY0 = minY + (y / dh) * bh;
      const srcY1 = minY + ((y + 1) / dh) * bh;
      const cx = Math.max(0, Math.min(cw - 1, Math.floor((srcX0 + srcX1) * 0.5)));
      const cy = Math.max(0, Math.min(ch - 1, Math.floor((srcY0 + srcY1) * 0.5)));

      let opaque = 0, total = 0;
      let pickI = -1;
      let bestDist2 = Infinity;
      const sxA = Math.max(0, Math.floor(srcX0));
      const sxB = Math.min(cw - 1, Math.ceil(srcX1));
      const syA = Math.max(0, Math.floor(srcY0));
      const syB = Math.min(ch - 1, Math.ceil(srcY1));
      for (let sy = syA; sy <= syB; sy++) {
        for (let sx = sxA; sx <= sxB; sx++) {
          const i = (sy * cw + sx) * 4;
          total++;
          if (buf[i + 3] >= 128) {
            opaque++;
            const d2 = (sx - cx) * (sx - cx) + (sy - cy) * (sy - cy);
            if (d2 < bestDist2) {
              bestDist2 = d2;
              pickI = i;
            }
          }
        }
      }

      const centerI = (cy * cw + cx) * 4;
      const chosen = buf[centerI + 3] >= 128 ? centerI : (opaque >= total * 0.4 ? pickI : -1);
      if (chosen >= 0) {
        // Crisp nearest-center pixel sampling (no RGB averaging blur)
        const qr = Math.min(255, Math.round(buf[chosen] / 8) * 8);
        const qg = Math.min(255, Math.round(buf[chosen + 1] / 8) * 8);
        const qb = Math.min(255, Math.round(buf[chosen + 2] / 8) * 8);
        const ox = flipX ? (dstX + dw - 1 - x) : (dstX + x);
        const oy = dstY + y;
        if (ox >= 0 && oy >= 0 && ox < gridSize && oy < gridSize) {
          const di = (oy * gridSize + ox) * 4;
          out[di] = qr;
          out[di + 1] = qg;
          out[di + 2] = qb;
          out[di + 3] = 255;
        }
      }
    }
  }

  // Uniform 1px #20140f retro outline
  const copy = Buffer.from(out);
  for (let y = 0; y < gridSize; y++) {
    for (let x = 0; x < gridSize; x++) {
      const i = (y * gridSize + x) * 4;
      if (copy[i + 3] > 0) continue;
      const hit =
        (x > 0 && copy[i - 4 + 3] > 0) ||
        (x < gridSize - 1 && copy[i + 4 + 3] > 0) ||
        (y > 0 && copy[i - gridSize * 4 + 3] > 0) ||
        (y < gridSize - 1 && copy[i + gridSize * 4 + 3] > 0);
      if (hit) {
        out[i] = 0x20;
        out[i + 1] = 0x14;
        out[i + 2] = 0x0f;
        out[i + 3] = 255;
      }
    }
  }
  return out;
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
// CLI
// ---------------------------------------------------------------------------
function parseArgs(argv) {
  const out = {};
  for (let i = 0; i < argv.length; i++) {
    const k = argv[i];
    if (k.startsWith('--')) out[k.slice(2)] = argv[i + 1];
    i++;
  }
  return out;
}

const args = parseArgs(process.argv.slice(2));
const sheetPath = args.sheet;
const cols = parseInt(args.cols || '1', 10);
const rows = parseInt(args.rows || '1', 10);
const gridSize = parseInt(args.grid || '48', 10);
const scale = parseInt(args.scale || '2', 10);
const padBox = parseInt(args.box || String(gridSize - 4), 10);
const bottomY = parseInt(args.bottom || String(gridSize - 2), 10);
const outDir = path.resolve(args.out || path.join(__dirname, '..', 'native', 'assets', 'sprites'));
const bgMode = args.bg === 'green' ? 'green' : 'magenta';
const flipRows = new Set((args['flip-rows'] || '').split(',').filter(Boolean).map((n) => parseInt(n, 10)));

if (!sheetPath || !args.map) {
  console.error('Usage: node tools/slice_sprites.js --sheet path.png --cols C --rows R --map "c,r:name;..."');
  process.exit(1);
}

const sheet = readPng(path.resolve(sheetPath));
const cw = Math.floor(sheet.width / cols);
const ch = Math.floor(sheet.height / rows);
console.log(`loaded ${sheet.width}x${sheet.height} sheet -> ${cols}x${rows} cells (${cw}x${ch} each, bg=${bgMode})`);

for (const entry of args.map.split(';').filter(Boolean)) {
  const [coord, name] = entry.split(':');
  const [col, row] = coord.split(',').map((n) => parseInt(n, 10));
  const cell = extractCell(sheet, col * cw, row * ch, cw, ch, bgMode);
  const grid = downsampleToGrid(cell, gridSize, padBox, bottomY, flipRows.has(row));
  const finalBuf = upscaleNearest(grid, gridSize, gridSize, scale);
  const dst = path.join(outDir, `${name}.png`);
  writePng(dst, gridSize * scale, gridSize * scale, finalBuf);
  console.log(`  wrote ${name}.png (${gridSize * scale}x${gridSize * scale}) from bbox [${cell.minX},${cell.minY}..${cell.maxX},${cell.maxY}]`);
}
