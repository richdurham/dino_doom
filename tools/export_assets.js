#!/usr/bin/env node
/*
 * One-time asset exporter for the native Rust + SDL2 port of Rex Rumble.
 * Runs rex-rumble.html's own procedural art bakery inside headless Chrome
 * and writes unshaded PNGs for every texture, sprite frame, HUD icon, plus
 * the factory level definitions (levels.json) into native/assets/.
 *
 * Zero npm dependencies. Usage: node tools/export_assets.js
 */
'use strict';
const fs = require('fs');
const path = require('path');
const { execFileSync } = require('child_process');

const ROOT = path.join(__dirname, '..');
const SRC = path.join(ROOT, 'rex-rumble.html');
const OUT = path.join(ROOT, 'native', 'assets');
const TMP_HTML = '/tmp/rex_export.html';

const CHROME_CANDIDATES = [
  '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome',
  '/Applications/Chromium.app/Contents/MacOS/Chromium',
  'google-chrome',
  'chromium',
  'chromium-browser',
];

function findChrome() {
  for (const c of CHROME_CANDIDATES) {
    if (path.isAbsolute(c) && fs.existsSync(c)) return c;
    if (!path.isAbsolute(c)) {
      try {
        execFileSync('which', [c], { stdio: 'ignore' });
        return c;
      } catch (_) {}
    }
  }
  throw new Error('Could not find Google Chrome or Chromium for headless asset export.');
}

function saveDataUrl(dataUrl, dest) {
  const prefix = 'data:image/png;base64,';
  if (!dataUrl.startsWith(prefix)) throw new Error('Expected PNG data URL for ' + dest);
  fs.mkdirSync(path.dirname(dest), { recursive: true });
  fs.writeFileSync(dest, Buffer.from(dataUrl.slice(prefix.length), 'base64'));
}

const html = fs.readFileSync(SRC, 'utf8');
const scriptMatch = html.match(/<script>([\s\S]*)<\/script>/);
if (!scriptMatch) throw new Error('Could not find inline <script> in rex-rumble.html');
let js = scriptMatch[1];

const bootMarker = 'setTimeout(boot, 30);';
if (!js.includes(bootMarker)) throw new Error('Could not find boot trigger in rex-rumble.html');

// Replace boot call with an exporter that monkey-patches bake/bakeSprite to capture raw canvases.
const exporterCode = `
(function () {
  const rawTextures = {};
  const rawSprites = [];
  const origBake = bake;
  const origBakeSprite = bakeSprite;
  bake = function (cv) {
    const obj = origBake(cv);
    obj._png = cv.toDataURL('image/png');
    return obj;
  };
  bakeSprite = function (cv, canFlash) {
    const obj = origBakeSprite(cv, canFlash);
    obj._png = cv.toDataURL('image/png');
    return obj;
  };
  buildArt();
  buildIcons();
  const textures = {};
  const texMeta = {};
  for (const k of Object.keys(TEX)) {
    textures[k] = TEX[k]._png;
    texMeta[k] = {
      w: TEX[k].w,
      h: TEX[k].h,
      unitScale: TEX[k].unitScale || 64,
      flatLit: !!TEX[k].flatLit,
    };
  }
  const sprites = {};
  const spriteMeta = {};
  for (const k of Object.keys(SPR)) {
    sprites[k] = SPR[k].map(function (f) { return f._png; });
    spriteMeta[k] = {
      frames: SPR[k].length,
      w: SPR[k][0].w,
      h: SPR[k][0].h,
      canFlash: !!SPR[k][0].canFlash,
    };
  }
  const icons = {};
  for (const k of Object.keys(ICONS)) {
    icons[k] = ICONS[k].toDataURL('image/png');
  }
  const payload = {
    levels: FACTORY_LEVELS,
    textures,
    texMeta,
    sprites,
    spriteMeta,
    icons,
    skyTileUnits: typeof SKY_TILE_UNITS !== 'undefined' ? SKY_TILE_UNITS : null,
  };
  const pre = document.createElement('pre');
  pre.id = 'export-out';
  pre.textContent = JSON.stringify(payload);
  document.body.innerHTML = '';
  document.body.appendChild(pre);
  document.title = 'DONE';
})();
`;

js = js.replace(bootMarker, exporterCode);
const exportHtml = `<!DOCTYPE html><html><head><meta charset="utf-8"><title>Export</title></head><body><script>${js}</script></body></html>`;
fs.writeFileSync(TMP_HTML, exportHtml, 'utf8');

const chrome = findChrome();
console.log('Running headless Chrome:', chrome);
let dom;
try {
  dom = execFileSync(chrome, [
    '--headless=new',
    '--disable-gpu',
    '--no-sandbox',
    '--disable-dev-shm-usage',
    '--dump-dom',
    'file://' + TMP_HTML,
  ], { maxBuffer: 64 * 1024 * 1024, encoding: 'utf8' });
} finally {
  try { fs.unlinkSync(TMP_HTML); } catch (_) {}
}

const m = dom.match(/<pre id="export-out">([\s\S]*?)<\/pre>/);
if (!m) {
  throw new Error('Export failed: could not find <pre id="export-out"> in dumped DOM. Title/snippet: ' + dom.slice(0, 400));
}
const rawJson = m[1]
  .replace(/&amp;/g, '&')
  .replace(/&lt;/g, '<')
  .replace(/&gt;/g, '>')
  .replace(/&quot;/g, '"');
const data = JSON.parse(rawJson);

// Clean and write outputs
fs.rmSync(OUT, { recursive: true, force: true });
fs.mkdirSync(path.join(OUT, 'textures'), { recursive: true });
fs.mkdirSync(path.join(OUT, 'sprites'), { recursive: true });
fs.mkdirSync(path.join(OUT, 'icons'), { recursive: true });

fs.writeFileSync(path.join(OUT, 'levels.json'), JSON.stringify(data.levels, null, 2) + '\n');

let texCount = 0;
for (const k of Object.keys(data.textures).sort()) {
  saveDataUrl(data.textures[k], path.join(OUT, 'textures', k + '.png'));
  texCount++;
}
fs.writeFileSync(path.join(OUT, 'textures', 'manifest.json'), JSON.stringify(data.texMeta, null, 2) + '\n');

let sprCount = 0;
let frameCount = 0;
for (const k of Object.keys(data.sprites).sort()) {
  const frames = data.sprites[k];
  frames.forEach(function (png, i) {
    saveDataUrl(png, path.join(OUT, 'sprites', k + '_' + i + '.png'));
    frameCount++;
  });
  sprCount++;
}
fs.writeFileSync(path.join(OUT, 'sprites', 'manifest.json'), JSON.stringify(data.spriteMeta, null, 2) + '\n');

let iconCount = 0;
for (const k of Object.keys(data.icons).sort()) {
  saveDataUrl(data.icons[k], path.join(OUT, 'icons', k + '.png'));
  iconCount++;
}

console.log(`Exported: ${data.levels.length} levels, ${texCount} textures, ${sprCount} sprites (${frameCount} frames), ${iconCount} icons, skyTileUnits=${data.skyTileUnits}`);
