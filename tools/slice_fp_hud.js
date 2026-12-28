#!/usr/bin/env node
// Pure-Node slicer for 1st-person T. rex claws (2x2 -> 320x180) and jaws (2x1 -> 320x90).
// Reuses PNG codec ideas from slice_sprites.js with zero external dependencies.

'use strict';

const fs = require('fs');
const path = require('path');
const zlib = require('zlib');

// ---------------------------------------------------------------------------
// Minimal 8-bit PNG decoder/encoder (RGB & RGBA, non-interlaced, filters 0..4)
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
// Strict magenta chroma-key that NEVER eats coral-red gums or ivory claws/fangs
// ---------------------------------------------------------------------------
function isMagentaBg(r, g, b) {
  // Pure #FF00FF with generous JPEG edge tolerance, while protecting coral gums (b < 140, r >> b).
  return r > 155 && b > 145 && g < 115 && (b - g) > 55 && (r - g) > 55;
}

function sampleCell(sheet, x0, y0, cw, ch, dw, dh, applyOutline) {
  // 1) Nearest-center downsample directly to target resolution without recentering/padding
  const out = Buffer.alloc(dw * dh * 4);
  for (let y = 0; y < dh; y++) {
    const sy = Math.min(sheet.height - 1, y0 + Math.floor((y + 0.5) * ch / dh));
    for (let x = 0; x < dw; x++) {
      const sx = Math.min(sheet.width - 1, x0 + Math.floor((x + 0.5) * cw / dw));
      const si = (sy * sheet.width + sx) * 4;
      const r = sheet.rgba[si];
      const g = sheet.rgba[si + 1];
      const b = sheet.rgba[si + 2];
      const di = (y * dw + x) * 4;
      if (isMagentaBg(r, g, b)) {
        out[di] = 0;
        out[di + 1] = 0;
        out[di + 2] = 0;
        out[di + 3] = 0;
      } else {
        // Gentle magenta despill on fringe pixels near transparent areas
        let qr = r;
        let qg = g;
        let qb = b;
        if (qb > qg + 35 && qr > qg + 35 && qb > 110) {
          // Only despill genuine purple-pink fringe, not warm coral gums
          if (qb > qr * 0.72) {
            const avg = Math.min(qr, qb);
            qr = Math.min(qr, avg);
            qb = Math.min(qb, qg + 12);
          }
        }
        // Subtle 5-bit quantization to match crisp 16-bit palette feel
        out[di] = Math.min(255, Math.round(qr / 8) * 8);
        out[di + 1] = Math.min(255, Math.round(qg / 8) * 8);
        out[di + 2] = Math.min(255, Math.round(qb / 8) * 8);
        out[di + 3] = 255;
      }
    }
  }

  // 2) Clean isolated 1px magenta-tinted orphan specks touching >=3 transparent neighbors
  const pass = Buffer.from(out);
  for (let y = 1; y < dh - 1; y++) {
    for (let x = 1; x < dw - 1; x++) {
      const i = (y * dw + x) * 4;
      if (pass[i + 3] === 0) continue;
      let empty = 0;
      if (pass[i - 4 + 3] === 0) empty++;
      if (pass[i + 4 + 3] === 0) empty++;
      if (pass[i - dw * 4 + 3] === 0) empty++;
      if (pass[i + dw * 4 + 3] === 0) empty++;
      if (empty >= 4) {
        out[i] = 0; out[i + 1] = 0; out[i + 2] = 0; out[i + 3] = 0;
      } else if (empty >= 1) {
        // Despill any residual pink tint on boundary pixels
        const r = pass[i], g = pass[i + 1], b = pass[i + 2];
        if (b > g + 25 && b > r * 0.7 && r > g + 20) {
          out[i] = 0x20; out[i + 1] = 0x14; out[i + 2] = 0x0f; out[i + 3] = 255;
        }
      }
    }
  }

  if (applyOutline) {
    // 3) Crisp 1px #20140f outline ONLY on interior transparent edges (NOT screen borders)
    const copy = Buffer.from(out);
    for (let y = 0; y < dh; y++) {
      for (let x = 0; x < dw; x++) {
        const i = (y * dw + x) * 4;
        if (copy[i + 3] > 0) continue;
        // Skip pixels along viewport borders so arms/jaws stay flush
        if (x === 0 || x === dw - 1 || y === dh - 1 || y === 0) continue;
        const hit =
          copy[i - 4 + 3] > 0 ||
          copy[i + 4 + 3] > 0 ||
          copy[i - dw * 4 + 3] > 0 ||
          copy[i + dw * 4 + 3] > 0;
        if (hit) {
          out[i] = 0x20;
          out[i + 1] = 0x14;
          out[i + 2] = 0x0f;
          out[i + 3] = 255;
        }
      }
    }
  }
  return out;
}

function fillJawOuterNotches(buf, w, h, isTop) {
  // Fill any magenta arch pockets between the outer viewport edge and the snout/chin scales
  for (let x = 0; x < w; x++) {
    if (isTop) {
      let yTop = -1;
      for (let y = 0; y < h; y++) {
        const i = (y * w + x) * 4;
        if (buf[i + 3] > 0) { yTop = y; break; }
      }
      if (yTop > 0) {
        for (let y = 0; y < yTop; y++) {
          const srcY = Math.min(h - 1, yTop + ((yTop - 1 - y) % 4) + 1);
          const si = (srcY * w + x) * 4;
          const di = (y * w + x) * 4;
          buf[di] = buf[si];
          buf[di + 1] = buf[si + 1];
          buf[di + 2] = buf[si + 2];
          buf[di + 3] = 255;
        }
      }
    } else {
      let yBot = -1;
      for (let y = h - 1; y >= 0; y--) {
        const i = (y * w + x) * 4;
        if (buf[i + 3] > 0) { yBot = y; break; }
      }
      if (yBot >= 0 && yBot < h - 1) {
        for (let y = yBot + 1; y < h; y++) {
          const srcY = Math.max(0, yBot - ((y - yBot) % 4) - 1);
          const si = (srcY * w + x) * 4;
          const di = (y * w + x) * 4;
          buf[di] = buf[si];
          buf[di + 1] = buf[si + 1];
          buf[di + 2] = buf[si + 2];
          buf[di + 3] = 255;
        }
      }
    }
  }
}

function addInnerJawOutline(buf, w, h) {
  const copy = Buffer.from(buf);
  for (let y = 1; y < h - 1; y++) {
    for (let x = 1; x < w - 1; x++) {
      const i = (y * w + x) * 4;
      if (copy[i + 3] > 0) continue;
      const hit =
        copy[i - 4 + 3] > 0 ||
        copy[i + 4 + 3] > 0 ||
        copy[i - w * 4 + 3] > 0 ||
        copy[i + w * 4 + 3] > 0;
      if (hit) {
        buf[i] = 0x20;
        buf[i + 1] = 0x14;
        buf[i + 2] = 0x0f;
        buf[i + 3] = 255;
      }
    }
  }
}

// ---------------------------------------------------------------------------
// Main
// ---------------------------------------------------------------------------
const args = process.argv.slice(2);
const clawPath = args[0];
const jawPath = args[1];
const outDir = path.resolve(args[2] || path.join(__dirname, '..', 'native', 'assets', 'sprites'));

if (!clawPath || !jawPath) {
  console.error('Usage: node tools/slice_fp_hud.js <claw_sheet.png> <jaws_sheet.png> [outDir]');
  process.exit(1);
}

const claws = readPng(path.resolve(clawPath));
const cw = Math.floor(claws.width / 2);
const ch = Math.floor(claws.height / 2);
console.log(`claws: ${claws.width}x${claws.height} -> 2x2 (${cw}x${ch} each)`);
const clawCells = [
  [0, 0, 'fp_claw_0'],
  [1, 0, 'fp_claw_1'],
  [0, 1, 'fp_claw_2'],
  [1, 1, 'fp_claw_3'],
];
for (const [col, row, name] of clawCells) {
  const buf = sampleCell(claws, col * cw, row * ch, cw, ch, 320, 180, true);
  writePng(path.join(outDir, `${name}.png`), 320, 180, buf);
  console.log(`  wrote ${name}.png (320x180)`);
}

const jaws = readPng(path.resolve(jawPath));
const jh = Math.floor(jaws.height / 2);
console.log(`jaws: ${jaws.width}x${jaws.height} -> top (${jaws.width}x${jh}), bot (${jaws.width}x${jaws.height - jh})`);

const topBuf = sampleCell(jaws, 0, 0, jaws.width, jh, 320, 90, false);
fillJawOuterNotches(topBuf, 320, 90, true);
addInnerJawOutline(topBuf, 320, 90);
writePng(path.join(outDir, 'fp_jaw_top_0.png'), 320, 90, topBuf);
console.log('  wrote fp_jaw_top_0.png (320x90)');

const botBuf = sampleCell(jaws, 0, jh, jaws.width, jaws.height - jh, 320, 90, false);
fillJawOuterNotches(botBuf, 320, 90, false);
addInnerJawOutline(botBuf, 320, 90);
writePng(path.join(outDir, 'fp_jaw_bot_0.png'), 320, 90, botBuf);
console.log('  wrote fp_jaw_bot_0.png (320x90)');
