#!/usr/bin/env node
// Pure-Node generator for multi-angle, breeze-animated tree sprites derived directly
// from canonical native/assets/sprites/tree_0.png (128x128).
// Outputs: tree_1.png, tree_back_0.png, tree_back_1.png, tree_side_0.png, tree_side_1.png
// plus a 3x2 contact sheet at the path passed via argv[2] (optional).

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
// Helpers
// ---------------------------------------------------------------------------
const W = 128;
const H = 128;

function getPx(buf, x, y) {
  if (x < 0 || y < 0 || x >= W || y >= H) return [0, 0, 0, 0];
  const i = (y * W + x) * 4;
  return [buf[i], buf[i + 1], buf[i + 2], buf[i + 3]];
}

function setPx(buf, x, y, p) {
  if (x < 0 || y < 0 || x >= W || y >= H) return;
  const i = (y * W + x) * 4;
  buf[i] = p[0];
  buf[i + 1] = p[1];
  buf[i + 2] = p[2];
  buf[i + 3] = p[3];
}

function isGreenish(p) {
  return p[3] >= 128 && p[1] > p[0] * 1.05 && p[1] > p[2] * 1.2;
}

function isBrownish(p) {
  return p[3] >= 128 && p[0] >= p[1] && p[1] >= p[2] && p[0] > 38 && !isGreenish(p);
}

function isOutline(p) {
  return p[3] >= 128 && p[0] + p[1] + p[2] < 95;
}

function clampByte(v) {
  return Math.max(0, Math.min(255, Math.round(v)));
}

function scaleColor(p, f) {
  return [clampByte(p[0] * f), clampByte(p[1] * f), clampByte(p[2] * f), p[3]];
}

function flipX(src) {
  const out = Buffer.alloc(W * H * 4);
  for (let y = 0; y < H; y++) {
    for (let x = 0; x < W; x++) {
      setPx(out, W - 1 - x, y, getPx(src, x, y));
    }
  }
  return out;
}

// Keep dark outline clean & crisp after geometric pixel transforms.
function enforceOutline(buf, ink = [28, 22, 16, 255]) {
  const copy = Buffer.from(buf);
  for (let y = 1; y < H - 1; y++) {
    for (let x = 1; x < W - 1; x++) {
      const p = getPx(copy, x, y);
      if (p[3] >= 128) continue;
      // Only add outline on empty pixels touching an opaque non-outline pixel? No:
      // just remove isolated single orphan pixels outside the main silhouette.
      let solidN = 0;
      for (const [dx, dy] of [[-1, 0], [1, 0], [0, -1], [0, 1]]) {
        if (getPx(copy, x + dx, y + dy)[3] >= 128) solidN++;
      }
      if (solidN >= 3) setPx(buf, x, y, ink);
    }
  }
  // Drop detached single-pixel speckles
  const copy2 = Buffer.from(buf);
  for (let y = 1; y < H - 1; y++) {
    for (let x = 1; x < W - 1; x++) {
      if (getPx(copy2, x, y)[3] < 128) continue;
      let solidN = 0;
      for (const [dx, dy] of [[-1, 0], [1, 0], [0, -1], [0, 1]]) {
        if (getPx(copy2, x + dx, y + dy)[3] >= 128) solidN++;
      }
      if (solidN === 0) setPx(buf, x, y, [0, 0, 0, 0]);
    }
  }
}

// Apply gentle breeze sway to canopy pixels above the anchored trunk/roots.
// Uses smooth integer horizontal shear + subtle vertical leaf-tip flutter,
// never shifting the trunk or roots below y >= 78.
function applySway(src, dir = 1) {
  const out = Buffer.alloc(W * H * 4);
  for (let y = 0; y < H; y++) {
    for (let x = 0; x < W; x++) {
      const p = getPx(src, x, y);
      if (p[3] < 128) continue;

      let sx = 0;
      let sy = 0;
      const inCanopy = y < 78;
      if (inCanopy) {
        // Graduated sway matching wind force from upper crown down to lower boughs
        let mag = 0;
        if (y < 24) mag = 3;
        else if (y < 48) mag = 2;
        else if (y < 68) mag = 1;
        else if (y < 76 && (isGreenish(p) || x < 42 || x > 86)) mag = 1;

        // Avoid shifting central trunk bark & fork interior directly where it attaches to the crown
        if (y >= 58 && x >= 48 && x <= 80 && (isBrownish(p) || y >= 62)) {
          mag = 0;
        }
        sx = mag * dir;

        // Subtle flutter wave on outer crown tips
        const edgeDist = Math.abs(x - 64);
        if (y < 52 && edgeDist > 36 && ((x + y) & 15) < 6) {
          sy = -1;
        } else if (y < 30 && edgeDist > 18 && dir < 0) {
          sy = -1;
        }
      }

      const nx = x + sx;
      const ny = y + sy;
      if (nx >= 0 && nx < W && ny >= 0 && ny < H) {
        setPx(out, nx, ny, p);
      }
    }
  }
  // Fill any 1-px vertical/horizontal seams created by shear transitions from source neighbor
  const filled = Buffer.from(out);
  for (let y = 1; y < 78; y++) {
    for (let x = 1; x < W - 1; x++) {
      if (getPx(out, x, y)[3] >= 128) continue;
      const l = getPx(out, x - 1, y);
      const r = getPx(out, x + 1, y);
      const u = getPx(out, x, y - 1);
      const d = getPx(out, x, y + 1);
      if ((l[3] >= 128 && r[3] >= 128) || (u[3] >= 128 && d[3] >= 128)) {
        const pick = l[3] >= 128 && !isOutline(l) ? l
          : r[3] >= 128 && !isOutline(r) ? r
          : u[3] >= 128 ? u : d;
        setPx(filled, x, y, pick);
      }
    }
  }
  enforceOutline(filled);
  return filled;
}

// Build Back view from tree_0: mirror horizontally, remove front knothole and paint
// shaded mossy bark ridges, deepen lower canopy shadows, and shift upper highlight clusters.
function buildBack(front) {
  const out = flipX(front);

  // Sample authentic dark/mid trunk bark colors from the trunk region
  const barkMid = [98, 60, 26, 255];
  const barkDark = [66, 39, 18, 255];
  const barkDeep = [46, 28, 14, 255];
  const mossDark = [48, 78, 30, 255];
  const mossMid = [72, 108, 40, 255];

  for (let y = 58; y < 116; y++) {
    for (let x = 44; x < 84; x++) {
      const p = getPx(out, x, y);
      if (p[3] < 128 || isGreenish(p)) continue;

      // Replace the mirrored knothole cavity (around x=56..68, y=82..98) with shaded bark ridges
      const inHole = x >= 52 && x <= 71 && y >= 78 && y <= 102;
      if (inHole && (p[0] + p[1] + p[2] < 110 || p[0] < 72)) {
        const ridge = ((x * 3 + Math.floor(y / 5)) % 5);
        const col = ridge === 0 ? barkDeep : ridge === 1 || ridge === 3 ? barkDark : barkMid;
        setPx(out, x, y, col);
      } else if (!isOutline(p) && isBrownish(p)) {
        // Slightly cooler/darker bark shading on the back side + vertical bark crevices
        let col = scaleColor(p, 0.86);
        if (y >= 84 && y <= 108 && ((x === 58 && y % 3 !== 0) || (x === 68 && y > 88))) {
          col = barkDeep;
        }
        // Organic clustered moss speckles only near the lower left root flare
        const dRoot = Math.hypot((x - 53) * 0.9, y - 106);
        if (dRoot < 4.5 && ((x * 13 + y * 29) & 3) !== 0 && !isOutline(p)) {
          col = dRoot < 2.2 ? mossMid : mossDark;
        }
        setPx(out, x, y, col);
      }
    }
  }

  // Re-light canopy subtly so the back reads distinctly as the shaded reverse side
  for (let y = 0; y < 80; y++) {
    for (let x = 0; x < W; x++) {
      const p = getPx(out, x, y);
      if (p[3] < 128 || isOutline(p) || !isGreenish(p)) continue;
      // Slightly deeper shade on lower/right canopy, muted top highlights
      let factor = 0.88;
      if (y < 24 && x < 76) factor = 0.94;
      else if (y > 46) factor = 0.82;
      else if (x > 84) factor = 0.86;
      setPx(out, x, y, scaleColor(p, factor));
    }
  }
  enforceOutline(out);
  return out;
}

// Build Side profile view from tree_0: noticeably narrower horizontal profile (~80% canopy,
// ~78% trunk), bold overhanging right bough, tighter rear left foliage, asymmetric root flare,
// and small bark bump/knot on the right edge so orbiting the tree clearly shows a 3D silhouette.
function buildSide(front) {
  const out = Buffer.alloc(W * H * 4);
  const ink = [26, 20, 14, 255];

  for (let y = 0; y < H; y++) {
    for (let x = 0; x < W; x++) {
      // Horizontal profile compression + organic lean toward the overhanging right bough
      let srcX;
      if (y < 76) {
        // Canopy: lean right up top, overhanging bough around y=34..56
        const lean = y < 56 ? (56 - y) * 0.14 : (y - 56) * 0.04;
        const bough = (y >= 30 && y <= 58 && x >= 68) ? 0.92 : 0.80;
        const scaleX = x < 64 ? 0.72 : bough;
        srcX = Math.round(64 + (x - 64 - lean) / scaleX);
      } else {
        // Trunk & roots: narrower side trunk with jutting right root flare
        const trunkScale = y < 100 ? 0.74 : 0.84;
        const lean = (y - 76) * -0.05;
        srcX = Math.round(64 + (x - 64 - lean) / trunkScale);
      }

      if (srcX < 0 || srcX >= W) continue;
      const p = getPx(front, srcX, y);
      if (p[3] < 128) continue;

      // Subtle bark highlight on the left-facing side & deeper shade under the right overhang
      let col = p;
      if (!isOutline(p)) {
        if (isGreenish(p) && y >= 48 && y <= 76 && x >= 76) {
          col = scaleColor(p, 0.85);
        } else if (isGreenish(p) && y < 32 && x < 56) {
          col = scaleColor(p, 0.92);
        } else if (isBrownish(p) && x > 68 && y >= 72 && y <= 108) {
          col = scaleColor(p, 0.86);
        }
      }
      setPx(out, x, y, col);
    }
  }

  // Add a small side bark-knot bump / stubby branch nub on the right trunk edge (~y=86..94)
  for (let y = 84; y <= 95; y++) {
    for (let x = 70; x <= 79; x++) {
      if (getPx(out, x - 1, y)[3] < 128) continue;
      const dy = y - 89.5;
      const reach = Math.round(4.0 - (dy * dy) * 0.22);
      if (reach <= 0) continue;
      if (x >= 72 && x <= 72 + reach && getPx(out, x, y)[3] < 128) {
        if (x === 72 + reach || Math.abs(dy) > 3.2) {
          setPx(out, x, y, ink);
        } else if (dy < 0) {
          setPx(out, x, y, [118, 76, 36, 255]);
        } else {
          setPx(out, x, y, [72, 44, 20, 255]);
        }
      }
    }
  }

  // Erase the centered front knothole on the side view so the profile feels clean
  for (let y = 80; y <= 98; y++) {
    for (let x = 56; x <= 70; x++) {
      const p = getPx(out, x, y);
      if (p[3] >= 128 && isBrownish(p) && p[0] < 76 && p[1] < 52) {
        setPx(out, x, y, ((x + y) & 1) === 0 ? [98, 62, 28, 255] : [82, 50, 22, 255]);
      }
    }
  }

  // Ensure crisp dark outline on the side silhouette
  const snap = Buffer.from(out);
  for (let y = 1; y < H - 1; y++) {
    for (let x = 1; x < W - 1; x++) {
      const p = getPx(snap, x, y);
      if (p[3] < 128) continue;
      let touchesEmpty = false;
      for (const [dx, dy] of [[-1, 0], [1, 0], [0, -1], [0, 1]]) {
        if (getPx(snap, x + dx, y + dy)[3] < 128) {
          touchesEmpty = true;
          break;
        }
      }
      if (touchesEmpty && !isOutline(p)) {
        setPx(out, x, y, ink);
      }
    }
  }
  enforceOutline(out, ink);
  return out;
}

// Composite 3x2 contact sheet for visual review
function writeContactSheet(outPath, panels) {
  const cols = 3;
  const rows = 2;
  const pad = 12;
  const cw = cols * W + (cols + 1) * pad;
  const ch = rows * H + (rows + 1) * pad;
  const canvas = Buffer.alloc(cw * ch * 4);
  for (let y = 0; y < ch; y++) {
    for (let x = 0; x < cw; x++) {
      const chk = ((x >> 4) + (y >> 4)) & 1;
      const bg = chk ? [126, 136, 130, 255] : [112, 122, 116, 255];
      const i = (y * cw + x) * 4;
      canvas[i] = bg[0];
      canvas[i + 1] = bg[1];
      canvas[i + 2] = bg[2];
      canvas[i + 3] = 255;
    }
  }
  panels.forEach((buf, idx) => {
    const col = idx % cols;
    const row = Math.floor(idx / cols);
    const ox = pad + col * (W + pad);
    const oy = pad + row * (H + pad);
    for (let y = 0; y < H; y++) {
      for (let x = 0; x < W; x++) {
        const p = getPx(buf, x, y);
        if (p[3] < 16) continue;
        const i = ((oy + y) * cw + (ox + x)) * 4;
        canvas[i] = p[0];
        canvas[i + 1] = p[1];
        canvas[i + 2] = p[2];
        canvas[i + 3] = 255;
      }
    }
  });
  writePng(outPath, cw, ch, canvas);
}

// ---------------------------------------------------------------------------
// Main
// ---------------------------------------------------------------------------
const sprDir = path.resolve(__dirname, '../native/assets/sprites');
const front0Path = path.join(sprDir, 'tree_0.png');
const front0Png = readPng(front0Path);
if (front0Png.width !== W || front0Png.height !== H) {
  throw new Error(`Expected ${W}x${H} tree_0.png, got ${front0Png.width}x${front0Png.height}`);
}

const front0 = front0Png.rgba;
const front1 = applySway(front0, 1);
const back0 = buildBack(front0);
const back1 = applySway(back0, -1);
const side0 = buildSide(front0);
const side1 = applySway(side0, 1);

writePng(path.join(sprDir, 'tree_1.png'), W, H, front1);
writePng(path.join(sprDir, 'tree_back_0.png'), W, H, back0);
writePng(path.join(sprDir, 'tree_back_1.png'), W, H, back1);
writePng(path.join(sprDir, 'tree_side_0.png'), W, H, side0);
writePng(path.join(sprDir, 'tree_side_1.png'), W, H, side1);

console.log('Generated tree_1, tree_back_0/1, tree_side_0/1 (128x128)');

const previewPath = process.argv[2];
if (previewPath) {
  writeContactSheet(previewPath, [front0, side0, back0, front1, side1, back1]);
  console.log(`Wrote contact sheet: ${previewPath}`);
}
