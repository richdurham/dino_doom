# Rex Rumble

A retro 1st- and 3rd-person dinosaur action game built in **Rust** (`native/`), compiled to both standalone desktop executables (**SDL2**) and **WebAssembly** (`wasm32-unknown-unknown`) for the browser.

- **Play in your browser:** [richdurham.github.io/dino_doom](https://richdurham.github.io/dino_doom/) (GitHub Pages landing page, controls, roster, and live player)
- **Desktop & mobile builds:** [GitHub Releases](https://github.com/richdurham/dino_doom/releases/latest) (macOS, Linux, Windows, offline Android APK)

![Rex Rumble title screen](screenshot.png)

> This README covers the technical architecture, build pipeline, and contributor workflow. For the player-facing overview, see the [GitHub Pages site](https://richdurham.github.io/dino_doom/).

---

## Architecture overview

The entire game ships from a single Rust crate in `native/`, targeting both desktop SDL2 and browser WebAssembly with zero runtime network dependencies or external media downloads.

### Engine modules (`native/src/`)

| Module | Responsibility |
| :--- | :--- |
| `render.rs` | Software 2.5D raycaster (`480×270` upscaled 2× nearest-neighbor to `960×540`). Supports per-floor ceiling heights, vertical look, seamless sky cylinders, data-driven 3-slice vertical wall strips (`top`/`mid`/`bot`), per-tile floor surface overrides with organic/square transitions, biome `Mood` lighting/fog/motes, ground contact shadows, auto-placed floor-type litter, and 1st-person / 3rd-person spring-arm cameras (plus configurable camera modes in Settings). |
| `world.rs`, `combat.rs`, `ai.rs` | Fixed-step simulation for all 7 campaign floors and 8 creature archetypes (3 bosses). Implements amber wind-up telegraphs, Claw parry/stagger interrupts, high-damage Bite punishes, combat-charged Roar meter, Heart/Star container upgrades, bump/strike doors that auto-close behind the player, swimming physics in deep water, and boss phase transitions. |
| `levels.rs`, `validation.rs`, `ui/editor.rs` | Embedded `levels.json` campaign loader, shared level validator (reachability, single-tile doors, walled-in entities, key/gate softlocks), and the built-in 24×24 level editor with paint/erase tools, `Tiles & Entities` / `Floors` / `Triggers` tabs, spawn triggers, mood/music controls, and compact `REX1` clipboard/URL share codes. |
| `ui/mod.rs`, `ui/menus.rs`, `ui/hud.rs`, `ui/pixel_font.rs` | Integer-scaled 16-bit software UI renderer with stepped pixel-bevel buttons/panels, lime corner focus brackets, persistent live **Goal** HUD pill + Pause summary, Floor Select rank-chase loop, Victory summary, and a custom 10-row proportional bitmap font (`pixel_font.rs`, also exported to `fonts/RexPixel.woff` for the webpage). |
| `audio/` | Pure-Rust real-time procedural DSP synthesizer (`dsp.rs`, `music.rs`, `sfx.rs`, `ambience.rs`, `mod.rs`): 9 dynamic tracks with calm/hunted/boss intensity layers, 8 distinct creature voices, terrain-aware footsteps, 3D spatial panning with wall occlusion, and tile-driven ambience. The T. rex roar MP3 (`sounds/`) is decoded at compile time via `rmp3` in `build.rs`. |
| `assets.rs` | Compile-time embedded sprites, textures, level data, `Fredoka.woff2` fallback font, and roar audio PCM. |
| `storage.rs`, `updater.rs` | Persistent settings, keybindings, custom floors, and per-floor ranks (`dirs` on desktop, `localStorage` bridge on web). Desktop builds include an optional SHA-256-verified GitHub Releases updater (`updater.rs`). |
| `platform/desktop.rs`, `platform/web.rs` | Platform hosts: SDL2 window/audio/gamepad/rumble on desktop; zero-dependency C-ABI Wasm exports on web driven by `web/play.html` and `web/audio-worklet.js`. |

### Web host & PWA (`index.html`, `web/`)

- **`index.html`**: Player-facing GitHub Pages shell featuring the embedded `play.html` game frame, `?level=` / `#level=` share-link forwarding, responsive 16-bit pixel UI with `RexPixel.woff` inlined as a base64 `data:` URI (zero fallback font flash), accessible tabbed controls, and spoiler-free roster/floor previews.
- **`web/play.html` & `web/audio-worklet.js`**: Browser Wasm host with `AudioWorklet` + fallback script-processor audio path, gesture-gated iOS Safari audio unlock (respecting the physical silent switch), touch controls, native Android/iPad `requestFullscreen({ navigationUI: 'hide' })` + landscape lock, and `viewport-fit=cover` / `safe-area-inset-*` handling.
- **`web/manifest.webmanifest` & `web/sw.js`**: PWA manifest referencing opaque 24-bit RGB nearest-neighbor icons generated from `native/packaging/icon.png` (`media/apple-touch-icon.png`, `media/icon-192.png`, `media/icon-512.png`, `media/favicon-32.png`), plus an offline Service Worker (`sw.js`) that precaches the full Wasm runtime so iOS "Add to Home Screen" and Android/desktop PWAs play offline.
- **`android/`**: Minimal offline AndroidX `WebViewAssetLoader` wrapper (`MainActivity.kt`, zero `INTERNET` permission, sticky immersive landscape, native clipboard bridge, Back-to-`Escape` mapping) that packages the Wasm build into `rex-rumble-android.apk`.

---

## Repository layout

```text
.
├── index.html                  # GitHub Pages landing page & game frame host
├── web/                        # Wasm web runtime (play.html, audio-worklet.js, manifest.webmanifest, sw.js)
├── android/                    # Offline Android WebView APK wrapper (zero INTERNET permission)
├── native/                     # Rust + SDL2 / Wasm game crate
│   ├── src/                    # Engine, renderer, audio DSP, UI, editor, platform hosts
│   ├── assets/                 # Embedded sprites, textures, manifest.json, levels.json
│   ├── packaging/              # Desktop icon.png and Linux .desktop / macOS Info.plist
│   └── tests/                  # Integration tests (phase1_assets, audio_checks, editor_checks, parity_checks)
├── fonts/                      # RexPixel.woff (webpage UI font) & Fredoka.woff2 / OFL.txt (embedded fallback)
├── media/                      # Website roster GIFs, biome previews, editor shot, opaque PWA/favicon PNGs
├── sounds/                     # Source roar sample decoded at compile time
├── tools/                      # Build, packaging, font generation, sprite slicing & legacy check scripts
├── .github/workflows/          # deploy-pages.yml, native.yml, checks.yml, dependabot-auto-merge.yml
└── rex-rumble.html             # Archived legacy single-file JS/Canvas prototype
```

---

## Building and running locally

### Native desktop (macOS, Linux, Windows)

Requires Rust (stable) and SDL2 (`brew install sdl2` on macOS, `libsdl2-dev` on Ubuntu/Debian):

```sh
cd native
cargo build --release
./target/release/rex-rumble
```

Optional flags and packaging:

```sh
# Statically bundle SDL2 into a self-contained binary (requires cmake)
cargo build --release --features standalone

# Run headless boot/simulation smoke check
./target/release/rex-rumble --headless-smoke

# Package a signed macOS app bundle (native/target/release/Rex Rumble.app)
bash ../tools/package_macos_app.sh
```

### WebAssembly & local Pages preview

Requires the `wasm32-unknown-unknown` target (`rustup target add wasm32-unknown-unknown`):

```sh
bash tools/build_web.sh
python3 -m http.server 8000 -d _site
```

`tools/build_web.sh` compiles `rex_rumble.wasm` and stages `_site/` matching `.github/workflows/deploy-pages.yml` (`index.html`, `play.html`, `audio-worklet.js`, `manifest.webmanifest`, `sw.js`, root `apple-touch-icon.png`, `fonts/`, and `media/`).

### Offline Android APK

Requires Rust (`wasm32-unknown-unknown`), JDK 17, Android SDK (API 35), and Gradle 8.10+:

```sh
bash tools/build_android.sh
```

---

## Testing and tooling

### Rust test suite

```sh
cd native
cargo test --release
```

Covers unit tests inside `native/src/` plus integration suites in `native/tests/`:
- `phase1_assets.rs` — Embedded asset integrity and manifest checks.
- `audio_checks.rs` — DSP stability, tracks, spatial panning, and creature voices.
- `editor_checks.rs` — 24×24 editor operations, floor-layer painting, triggers, validation, and `REX1` round-trips.
- `parity_checks.rs` — Full campaign floor audits, combat/AI simulations, camera modes, and website media export helpers.

### Scripts (`tools/`)

| Script | Purpose |
| :--- | :--- |
| `tools/build_rex_pixel_font.py` | Zero-dependency Python script that compiles `native/src/ui/pixel_font.rs` (plus extra webpage arrow/UI glyphs) into `fonts/RexPixel.woff`. |
| `tools/build_web.sh` | Builds `rex_rumble.wasm` and stages `_site/` locally. |
| `tools/build_android.sh` | Builds `rex_rumble.wasm`, stages `android/app/src/main/assets/www/`, and runs Gradle `assembleRelease`. |
| `tools/package_macos_app.sh` | Builds `Rex Rumble.app` with nearest-neighbor `.icns` icon, bundled SDL2/SDL3 dylibs, and ad-hoc code signing. |
| `tools/slice_sprites.js` | Pure-Node sprite-sheet slicer (chroma flood-fill, fringe despill, nearest-neighbor downscale, `#20140f` 1px outline). |
| `tools/slice_fp_hud.js` | Slices 1st-person claw/jaw HUD sprites. |
| `tools/gen_pixel_art.js` / `tools/gen_tree_views.js` | Procedural texture/prop generators. |
| `tools/export_assets.js` | Legacy asset extractor from the archived `rex-rumble.html` prototype. |
| `tools/check.js` / `tools/harness.js` | Headless Node check suite for the archived `rex-rumble.html` prototype (run by `.github/workflows/checks.yml`). |

---

## CI/CD and releases

- **`.github/workflows/deploy-pages.yml`** — Builds `rex_rumble.wasm` on pushes to `main` and deploys `_site/` to GitHub Pages.
- **`.github/workflows/native.yml`** — Tests and builds standalone desktop binaries (`macos-arm64`, `linux-x86_64`, `windows-x86_64`) plus the signed offline Android APK (`rex-rumble-android.apk`) on changes to `native/`, `fonts/`, `sounds/`, `web/`, or `android/`. Pushing a `v*` tag publishes a GitHub Release with all archives, the APK, and `SHA256SUMS.txt`.
- **`.github/workflows/checks.yml`** — Runs `node tools/check.js` against the archived single-file JS prototype on PRs and pushes to `main`.

---

## Credits

- **Roar audio sample**: Adapted from [BESTROFLMAN on FreeSound](https://freesound.org/people/BESTROFLMAN/sounds/212433/) (CC BY 3.0).
- **Fredoka font** (embedded fallback in `native/`): [The Fredoka Project Authors](https://github.com/hafontia/Fredoka-One) (SIL Open Font License 1.1, see [fonts/OFL.txt](fonts/OFL.txt)).
- **RexPixel font**: Generated directly from `native/src/ui/pixel_font.rs`.

## License

MIT. Remix it, build custom floors, and expand the dinosaur kingdom.
