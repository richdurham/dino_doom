use std::collections::HashMap;
use std::io::Cursor;

use serde::Deserialize;

use crate::constants::{rgba, SHADES};

include!(concat!(env!("OUT_DIR"), "/embedded_assets.rs"));

pub const EMBEDDED_FONT_WOFF2: &[u8] = include_bytes!("../../fonts/Fredoka.woff2");
pub const EMBEDDED_ROAR_MP3: &[u8] =
    include_bytes!("../../sounds/212433__bestroflman__large-dinosaur-roar.mp3");
pub const EMBEDDED_APP_ICON_PNG: &[u8] = include_bytes!("../packaging/icon.png");

#[derive(Debug, Clone)]
pub struct Texture {
    pub w: usize,
    pub h: usize,
    pub shades: Vec<Vec<u32>>, // SHADES pre-shaded copies in 0xAABBGGRR
    pub unit_scale: f32,
    pub flat_lit: bool,
}

#[derive(Debug, Clone)]
pub struct SpriteFrame {
    pub w: usize,
    pub h: usize,
    pub px: Vec<u32>, // 0xAABBGGRR; 0 = transparent
    pub can_flash: bool,
}

#[derive(Debug, Clone)]
pub struct IconImage {
    pub w: usize,
    pub h: usize,
    pub px: Vec<u32>, // 0xAABBGGRR straight alpha
}

/// 256-entry RGB lookup tables for fast sprite shading/tinting: [R, G, B].
pub type TintLut = [[u8; 256]; 3];

#[derive(Debug, Deserialize)]
struct TexManifestEntry {
    #[serde(rename = "unitScale")]
    unit_scale: f32,
    #[serde(rename = "flatLit")]
    flat_lit: bool,
}

#[derive(Debug, Deserialize)]
struct SpriteManifestEntry {
    frames: usize,
    #[serde(rename = "canFlash")]
    can_flash: bool,
}

pub struct ArtBank {
    pub textures: HashMap<String, Texture>,
    pub sprites: HashMap<String, Vec<SpriteFrame>>,
    pub icons: HashMap<String, IconImage>,
    pub spr_shade: [TintLut; SHADES],
    pub spr_flash: TintLut,
    pub spr_tell: TintLut,
    pub wall_tex_keys: [Option<&'static str>; 12],
}

fn decode_png_rgba(bytes: &[u8]) -> Result<(usize, usize, Vec<u8>), String> {
    let mut decoder = png::Decoder::new(Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = decoder.read_info().map_err(|e| format!("png read_info: {e}"))?;
    let mut buf = vec![0u8; reader.output_buffer_size()];
    let info = reader.next_frame(&mut buf).map_err(|e| format!("png next_frame: {e}"))?;
    let w = info.width as usize;
    let h = info.height as usize;
    let data = &buf[..info.buffer_size()];
    let rgba_bytes = match info.color_type {
        png::ColorType::Rgba => data.to_vec(),
        png::ColorType::Rgb => {
            let mut out = Vec::with_capacity(w * h * 4);
            for chunk in data.chunks_exact(3) {
                out.extend_from_slice(&[chunk[0], chunk[1], chunk[2], 255]);
            }
            out
        }
        png::ColorType::GrayscaleAlpha => {
            let mut out = Vec::with_capacity(w * h * 4);
            for chunk in data.chunks_exact(2) {
                out.extend_from_slice(&[chunk[0], chunk[0], chunk[0], chunk[1]]);
            }
            out
        }
        png::ColorType::Grayscale => {
            let mut out = Vec::with_capacity(w * h * 4);
            for &g in data {
                out.extend_from_slice(&[g, g, g, 255]);
            }
            out
        }
        png::ColorType::Indexed => return Err("unexpected indexed PNG".to_string()),
    };
    Ok((w, h, rgba_bytes))
}

fn make_tint(
    fr: impl Fn(u8) -> f32,
    fg: impl Fn(u8) -> f32,
    fb: impl Fn(u8) -> f32,
) -> TintLut {
    let mut t = [[0u8; 256]; 3];
    for v in 0..=255u8 {
        t[0][v as usize] = fr(v).clamp(0.0, 255.0) as u8;
        t[1][v as usize] = fg(v).clamp(0.0, 255.0) as u8;
        t[2][v as usize] = fb(v).clamp(0.0, 255.0) as u8;
    }
    t
}

/// Bake raw RGBA8 pixels into 8 pre-shaded 0xAABBGGRR texture banks (matching `bake()` in JS).
pub fn bake_texture_rgba(
    w: usize,
    h: usize,
    rgba_bytes: &[u8],
    unit_scale: f32,
    flat_lit: bool,
) -> Texture {
    assert_eq!(rgba_bytes.len(), w * h * 4);
    let mut shades = Vec::with_capacity(SHADES);
    for s in 0..SHADES {
        let f = 0.30 + 0.70 * (s as f32 / (SHADES - 1) as f32);
        let mut out = Vec::with_capacity(w * h);
        for chunk in rgba_bytes.chunks_exact(4) {
            if chunk[3] == 0 {
                out.push(0);
            } else {
                let r = (chunk[0] as f32 * f) as u8;
                let g = (chunk[1] as f32 * f) as u8;
                let b = (chunk[2] as f32 * f) as u8;
                out.push(rgba(r, g, b, chunk[3]));
            }
        }
        shades.push(out);
    }
    Texture {
        w,
        h,
        shades,
        unit_scale,
        flat_lit,
    }
}

/// Bake raw RGBA8 pixels into one unshaded 0xAABBGGRR sprite frame (matching `bakeSprite()` in JS).
pub fn bake_sprite_rgba(w: usize, h: usize, rgba_bytes: &[u8], can_flash: bool) -> SpriteFrame {
    assert_eq!(rgba_bytes.len(), w * h * 4);
    let mut px = Vec::with_capacity(w * h);
    for chunk in rgba_bytes.chunks_exact(4) {
        if chunk[3] < 24 {
            px.push(0);
        } else {
            px.push(rgba(chunk[0], chunk[1], chunk[2], 255));
        }
    }
    SpriteFrame {
        w,
        h,
        px,
        can_flash,
    }
}

impl ArtBank {
    pub fn load_embedded() -> Result<Self, String> {
        let tex_manifest: HashMap<String, TexManifestEntry> =
            serde_json::from_str(TEXTURE_MANIFEST_JSON)
                .map_err(|e| format!("texture manifest: {e}"))?;
        let spr_manifest: HashMap<String, SpriteManifestEntry> =
            serde_json::from_str(SPRITE_MANIFEST_JSON)
                .map_err(|e| format!("sprite manifest: {e}"))?;

        let mut spr_shade = [[[0u8; 256]; 3]; SHADES];
        for s in 0..SHADES {
            let f = 0.30 + 0.70 * (s as f32 / (SHADES - 1) as f32);
            spr_shade[s] = make_tint(|v| v as f32 * f, |v| v as f32 * f, |v| v as f32 * f);
        }
        let spr_flash = make_tint(
            |v| 200.0 + v as f32 * 0.22,
            |v| 200.0 + v as f32 * 0.22,
            |v| 190.0 + v as f32 * 0.22,
        );
        let spr_tell = make_tint(
            |v| 190.0 + v as f32 * 0.26,
            |v| 36.0 + v as f32 * 0.26,
            |v| 26.0 + v as f32 * 0.24,
        );

        let mut bank = Self {
            textures: HashMap::new(),
            sprites: HashMap::new(),
            icons: HashMap::new(),
            spr_shade,
            spr_flash,
            spr_tell,
            wall_tex_keys: [
                None,
                Some("stone"),
                Some("vine"),
                Some("brick"),
                Some("lava"),
                Some("gold"),
                Some("door"),
                Some("keydoor"),
                Some("wood"),
                Some("crag"),
                Some("mud"),
                Some("iron"),
            ],
        };

        for (name, bytes) in EMBEDDED_TEXTURES {
            let (w, h, rgba_bytes) = decode_png_rgba(bytes)?;
            let meta = tex_manifest.get(*name);
            let unit_scale = meta.map(|m| m.unit_scale).unwrap_or(w as f32);
            let flat_lit = meta.map(|m| m.flat_lit).unwrap_or(false);
            bank.add_texture_rgba(name, w, h, &rgba_bytes, unit_scale, flat_lit);
        }

        let frame_map: HashMap<&str, &[u8]> = EMBEDDED_SPRITE_FRAMES.iter().copied().collect();
        for (name, meta) in &spr_manifest {
            let mut frames = Vec::with_capacity(meta.frames);
            for i in 0..meta.frames {
                let key = format!("{name}_{i}");
                let bytes = frame_map
                    .get(key.as_str())
                    .ok_or_else(|| format!("missing embedded sprite frame {key}"))?;
                let (w, h, rgba_bytes) = decode_png_rgba(bytes)?;
                frames.push(bake_sprite_rgba(w, h, &rgba_bytes, meta.can_flash));
            }
            bank.sprites.insert(name.clone(), frames);
        }

        for (name, bytes) in EMBEDDED_ICONS {
            let (w, h, rgba_bytes) = decode_png_rgba(bytes)?;
            let mut px = Vec::with_capacity(w * h);
            for chunk in rgba_bytes.chunks_exact(4) {
                px.push(rgba(chunk[0], chunk[1], chunk[2], chunk[3]));
            }
            bank.icons.insert((*name).to_string(), IconImage { w, h, px });
        }

        Ok(bank)
    }

    /// Add or replace a texture from raw RGBA8 pixels (works for both PNGs and procedural generators).
    pub fn add_texture_rgba(
        &mut self,
        name: &str,
        w: usize,
        h: usize,
        rgba_bytes: &[u8],
        unit_scale: f32,
        flat_lit: bool,
    ) {
        self.textures.insert(
            name.to_string(),
            bake_texture_rgba(w, h, rgba_bytes, unit_scale, flat_lit),
        );
    }

    /// Add or replace a single- or multi-frame sprite from raw RGBA8 pixel buffers.
    pub fn add_sprite_rgba(&mut self, name: &str, frames: Vec<(usize, usize, Vec<u8>)>, can_flash: bool) {
        let baked = frames
            .into_iter()
            .map(|(w, h, rgba_bytes)| bake_sprite_rgba(w, h, &rgba_bytes, can_flash))
            .collect();
        self.sprites.insert(name.to_string(), baked);
    }

    pub fn tex(&self, name: &str) -> &Texture {
        self.textures
            .get(name)
            .or_else(|| self.textures.get("stone"))
            .expect("stone texture must exist")
    }

    pub fn wall_tex(&self, tile: u8) -> &Texture {
        let key = self
            .wall_tex_keys
            .get(tile as usize)
            .copied()
            .flatten()
            .unwrap_or("stone");
        self.tex(key)
    }
}

/// Decode the embedded goofy T. rex app icon (256x256 PNG) for the window titlebar/dock.
pub fn load_app_icon() -> Option<IconImage> {
    let (w, h, rgba_bytes) = decode_png_rgba(EMBEDDED_APP_ICON_PNG).ok()?;
    let mut px = Vec::with_capacity(w * h);
    for chunk in rgba_bytes.chunks_exact(4) {
        px.push(rgba(chunk[0], chunk[1], chunk[2], chunk[3]));
    }
    Some(IconImage { w, h, px })
}

/// Decompress embedded Fredoka.woff2 and parse it into a fontdue Font.
pub fn load_fredoka_font() -> Result<fontdue::Font, String> {
    let ttf = wuff::decompress_woff2(EMBEDDED_FONT_WOFF2)
        .map_err(|e| format!("woff2 decompress failed: {e:?}"))?;
    fontdue::Font::from_bytes(ttf, fontdue::FontSettings::default())
        .map_err(|e| format!("fontdue parse failed: {e}"))
}

/// Decode the embedded roar MP3 into interleaved mono/stereo f32 PCM samples + sample rate.
pub fn decode_roar_mp3() -> Result<(Vec<f32>, u32), String> {
    let mut decoder = rmp3::Decoder::new(EMBEDDED_ROAR_MP3);
    let mut out = Vec::new();
    let mut sr = 44100u32;
    while let Some(frame) = decoder.next() {
        if let rmp3::Frame::Audio(audio) = frame {
            sr = audio.sample_rate();
            let ch = audio.channels() as usize;
            let samples = audio.samples();
            if ch == 1 {
                for &s in samples {
                    out.push(s as f32 / 32768.0);
                }
            } else {
                for chunk in samples.chunks_exact(ch) {
                    let sum: f32 = chunk.iter().map(|&s| s as f32 / 32768.0).sum();
                    out.push(sum / ch as f32);
                }
            }
        }
    }
    if out.is_empty() {
        return Err("roar MP3 decoded to 0 samples".to_string());
    }
    Ok((out, sr))
}
