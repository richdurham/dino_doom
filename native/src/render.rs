use std::cell::RefCell;
use std::f32::consts::{PI, TAU};
use std::sync::OnceLock;

use crate::assets::{ArtBank, Texture};
use crate::constants::{
    rgba, DinoType, BEHIND_EYE, BEHIND_SWIM_EYE, BEHIND_TILT, FOV, MAX_RW,
    REX_BITE, REX_CLAW, REX_HURT, REX_ROAR, REX_SCALE, REX_SNAP, REX_SWIM_SINK, RH, RW, SHADES,
    SWIM_EYE,
};
use crate::levels::LevelDef;
use crate::math::{clamp, lerp, wrap_angle, Rng};
use crate::storage::BehindCamMode;
use crate::world::{build_level, AttackKind, DinoState, Player, Thing, ThingKind, World};

#[derive(Default)]
struct RenderScratch {
    shadow_mask: Vec<u8>,
    draw_list: Vec<(f32, usize, bool)>,
}

thread_local! {
    static RENDER_SCRATCH: RefCell<RenderScratch> = RefCell::new(RenderScratch::default());
}

/// Checks whether a sprite is visible from Rex's position in 3rd-person view.
/// Fast-paths on center ray; for blocked centers, samples across the sprite's body width
/// perpendicular to the sightline so wide bosses (Bone King, Robo-Spino) stay visible around pillars.
fn sprite_visible_from_rex(w: &World, t: &Thing, you_x: f32, you_y: f32) -> bool {
    if w.walls_clear(t.x, t.y, you_x, you_y) {
        return true;
    }
    let vx = t.x - you_x;
    let vy = t.y - you_y;
    let len = vx.hypot(vy);
    if len <= 1e-4 {
        return true;
    }
    let px = -vy / len;
    let py = vx / len;
    let half_w = (t.scale * 0.42).max(t.col_r.max(0.25));
    let check = |off: f32| {
        let ex = t.x + px * off;
        let ey = t.y + py * off;
        !w.solid_at(ex, ey) && w.walls_clear(ex, ey, you_x, you_y)
    };
    if check(-half_w) || check(half_w) {
        return true;
    }
    if t.scale >= 1.6 && (check(-half_w * 0.5) || check(half_w * 0.5)) {
        return true;
    }
    false
}

/// Format `<base><suffix>` into a stack buffer to avoid per-sprite heap Strings.
fn format_spr_key<'a>(buf: &'a mut [u8; 48], base: &str, suffix: &str) -> Option<&'a str> {
    let b = base.as_bytes();
    let s = suffix.as_bytes();
    if b.len() + s.len() > buf.len() {
        return None;
    }
    buf[..b.len()].copy_from_slice(b);
    buf[b.len()..b.len() + s.len()].copy_from_slice(s);
    std::str::from_utf8(&buf[..b.len() + s.len()]).ok()
}

#[derive(Clone, Copy, Default)]
struct CutawayCol {
    dist: f32,
    side: i32,
    tile: u8,
    door_open: Option<f32>,
    alpha: f32,
}

#[derive(Clone, Copy, Default)]
struct WallLayer {
    dist: f32,
    side: i32,
    tile: u8,
    door_open: Option<f32>,
    map_x: isize,
    map_y: isize,
}

#[inline]
fn is_alpha_wall(tile: u8) -> bool {
    tile == 12 || tile == 13
}

/// Map virtual wall texel coordinate `v` in `0.0..total_tex` (ceiling -> floor)
/// to a row index `ty` in `0..tex.h`, handling full-height murals, 3-slice strips,
/// and floor-anchored repeating tiles.
#[inline]
fn sample_wall_ty(tex: &Texture, v: f32, total_tex: f32, lava_v_off: i32) -> usize {
    let h = tex.h;
    if tex.full_height {
        (v as i32).clamp(0, h as i32 - 1) as usize
    } else if tex.is_v_sliced() {
        let top_f = tex.top_px as f32;
        let bot_f = tex.bot_px as f32;
        if total_tex >= top_f + bot_f {
            if v < top_f {
                (v.floor() as i32).clamp(0, tex.top_px.saturating_sub(1) as i32) as usize
            } else if total_tex - v <= bot_f {
                let bot_row = (h as f32 - (total_tex - v)).floor();
                bot_row.clamp((h - tex.bot_px) as f32, (h - 1) as f32) as usize
            } else {
                let mid_h = (h - tex.top_px - tex.bot_px) as f32;
                let dist_above_bot = (total_tex - bot_f) - v;
                let rem = dist_above_bot.rem_euclid(mid_h);
                let mid_off = if rem <= 0.0 {
                    0
                } else {
                    (mid_h - rem).floor() as usize
                };
                tex.top_px + mid_off.min(h - tex.top_px - tex.bot_px - 1)
            }
        } else {
            let split = total_tex * (top_f / (top_f + bot_f));
            if v < split {
                (v.floor() as i32).clamp(0, tex.top_px.saturating_sub(1) as i32) as usize
            } else {
                let bot_row = (h as f32 - (total_tex - v)).floor();
                bot_row.clamp((h - tex.bot_px) as f32, (h - 1) as f32) as usize
            }
        }
    } else {
        let hm = h as i32 - 1;
        (((v - total_tex).floor() as i32 - lava_v_off) & hm) as usize
    }
}

const BAYER4: [f32; 16] = [
    0.03125, 0.53125, 0.15625, 0.65625,
    0.78125, 0.28125, 0.90625, 0.40625,
    0.21875, 0.71875, 0.09375, 0.59375,
    0.96875, 0.46875, 0.84375, 0.34375,
];

#[derive(Debug, Clone)]
pub struct Camera {
    pub x: f32,
    pub y: f32,
    pub dir_x: f32,
    pub dir_y: f32,
    pub plane_x: f32,
    pub plane_y: f32,
    pub pitch: f32,
    pub eye_h: f32,
    pub back: f32,
    pub rex_alpha: u8,
    pub rex: Option<Thing>,
}

fn shore_wobble() -> &'static [f32; 64] {
    static LUT: OnceLock<[f32; 64]> = OnceLock::new();
    LUT.get_or_init(|| {
        let mut out = [0.0f32; 64];
        for (i, v) in out.iter_mut().enumerate() {
            let fi = i as f32;
            *v = (fi * TAU * 3.0 / 64.0).sin() * 0.1 + (fi * TAU * 7.0 / 64.0 + 1.3).sin() * 0.06;
        }
        out
    })
}

fn water_ripple_lut() -> &'static [i32; 64] {
    static LUT: OnceLock<[i32; 64]> = OnceLock::new();
    LUT.get_or_init(|| {
        let mut out = [0i32; 64];
        for (i, v) in out.iter_mut().enumerate() {
            let fi = i as f32;
            *v = ((fi * TAU * 2.0 / 64.0).sin() * 0.85).round() as i32;
        }
        out
    })
}

#[inline]
fn blend_over_alpha(dst: u32, src: u32, a: u32) -> u32 {
    if a == 0 {
        return dst;
    }
    let ia = 255 - a;
    let r = (((dst & 0xff) * ia + (src & 0xff) * a) >> 8).min(255);
    let g = ((((dst >> 8) & 0xff) * ia + ((src >> 8) & 0xff) * a) >> 8).min(255);
    let b = ((((dst >> 16) & 0xff) * ia + ((src >> 16) & 0xff) * a) >> 8).min(255);
    rgba(r as u8, g as u8, b as u8, 255)
}

#[inline]
fn blend_over(dst: u32, src: u32) -> u32 {
    blend_over_alpha(dst, src, src >> 24)
}

#[inline]
fn blend_over_half(dst: u32, src: u32) -> u32 {
    blend_over_alpha(dst, src, src >> 25)
}

#[inline]
fn blend_rgb_alpha(buf: &mut [u32], zbuf: &[f32], rw: usize, gx: i32, gy: i32, col: u32, alpha: f32, swipe_z: f32) {
    let a = (alpha.clamp(0.0, 1.0) * 255.0) as u32;
    if a < 5 {
        return;
    }
    let px0 = gx * 2;
    let py0 = gy * 2;
    for dy in 0..2 {
        let py = py0 + dy;
        if py < 0 || py >= RH as i32 {
            continue;
        }
        for dx in 0..2 {
            let px = px0 + dx;
            if px < 0 || px >= rw as i32 {
                continue;
            }
            let x = px as usize;
            if zbuf[x] < swipe_z {
                continue;
            }
            let o = py as usize * rw + x;
            buf[o] = blend_over_alpha(buf[o], col, a);
        }
    }
}

/// Chunky 16-bit claw swipe arc drawn in world space BEFORE Rex's sprite so it never paints over the avatar.
fn draw_third_person_swipe(
    buf: &mut [u32],
    zbuf: &[f32],
    rw: usize,
    screen_x: i32,
    swing: f32,
    rex_cy: f32,
    swipe_z: f32,
) {
    if swing <= 0.18 {
        return;
    }
    let alpha = ((swing - 0.18) * 1.15).clamp(0.0, 1.0);
    // Work on the half-res grid (2x2 blocks in rw x 270 = 4x4 at HUD scale).
    // Positioned slightly above Rex's head & centered ahead of his swinging claws so it reads
    // as a bold sweeping slash arc without hugging his crown like a halo.
    let cx = screen_x as f32 * 0.5 + 3.0;
    let cy = (rex_cy + 8.0) * 0.5;
    let a0 = -2.42 + swing * 0.46;
    let a1 = -1.32 + swing * 0.46;
    let cream = rgba(0xff, 0xfb, 0xe6, 255);
    let gold = rgba(0xff, 0xe0, 0x66, 255);
    let ink_col = crate::constants::INK;
    let radii = [36.0f32, 40.5f32, 45.0f32];
    for r in radii {
        let steps = 72;
        for i in 0..=steps {
            let t = i as f32 / steps as f32;
            let a = a0 + (a1 - a0) * t;
            // Slightly wider horizontal sweep for a dramatic 3D perspective slash
            let gx = (cx + a.cos() * (r * 1.18)).round() as i32;
            let gy = (cy + a.sin() * (r * 0.92)).round() as i32;
            let thick = if t > 0.16 && t < 0.84 { 1 } else { 0 };
            blend_rgb_alpha(buf, zbuf, rw, gx, gy + 1 + thick, ink_col, alpha * 0.72, swipe_z);
            blend_rgb_alpha(buf, zbuf, rw, gx, gy - thick, gold, alpha * 0.92, swipe_z);
            blend_rgb_alpha(buf, zbuf, rw, gx, gy, cream, alpha, swipe_z);
            if thick > 0 {
                blend_rgb_alpha(buf, zbuf, rw, gx, gy + 1, cream, alpha, swipe_z);
            }
        }
    }
}

/// Comic tooth-flash crunch arc drawn in front of Rex during 3rd-person Bite snap.
fn draw_third_person_chomp(
    buf: &mut [u32],
    zbuf: &[f32],
    rw: usize,
    screen_x: i32,
    snap: f32,
    rex_cy: f32,
    swipe_z: f32,
) {
    if snap <= 0.05 {
        return;
    }
    let alpha = snap.clamp(0.0, 1.0);
    let cx = screen_x as f32 * 0.5;
    let cy = (rex_cy - 6.0) * 0.5;
    let cream = rgba(0xff, 0xfb, 0xe6, 255);
    let gold = rgba(0xff, 0xd2, 0x3f, 255);
    let ink_col = crate::constants::INK;
    let gap = (1.0 - alpha) * 9.0 + 2.5;
    for dir in [-1.0f32, 1.0f32] {
        for i in -12..=12i32 {
            let fi = i as f32;
            let curve = (fi * fi) * 0.025 * dir;
            let gx = (cx + fi * 1.15).round() as i32;
            let gy = (cy + dir * gap - curve).round() as i32;
            blend_rgb_alpha(buf, zbuf, rw, gx, gy + dir as i32, ink_col, alpha * 0.72, swipe_z);
            blend_rgb_alpha(buf, zbuf, rw, gx, gy, if i.abs() % 4 == 0 { cream } else { gold }, alpha, swipe_z);
        }
    }
    // Central crunch diamond star
    for d in -4..=4i32 {
        blend_rgb_alpha(buf, zbuf, rw, cx.round() as i32 + d, cy.round() as i32, cream, alpha, swipe_z);
        blend_rgb_alpha(buf, zbuf, rw, cx.round() as i32, cy.round() as i32 + d, cream, alpha, swipe_z);
    }
}

/// Fast z-buffered elliptical ground contact shadow for dinos, trees, and pickups.
#[allow(clippy::too_many_arguments)]
fn draw_contact_shadow(
    buf: &mut [u32],
    zbuf: &[f32],
    rw: usize,
    screen_x: i32,
    ground_y: i32,
    rx: f32,
    ry: f32,
    t_y: f32,
    peak_alpha: u8,
) {
    if rx < 2.0 || ry < 1.0 || peak_alpha == 0 {
        return;
    }
    let x0 = (screen_x as f32 - rx).floor().max(0.0) as i32;
    let x1 = (screen_x as f32 + rx).ceil().min(rw as f32 - 1.0) as i32;
    let y0 = (ground_y as f32 - ry).floor().max(0.0) as i32;
    let y1 = (ground_y as f32 + ry).ceil().min(RH as f32 - 1.0) as i32;
    let shadow_col = rgba(0x09, 0x10, 0x0c, 255);
    let inv_rx = 1.0 / rx;
    let inv_ry = 1.0 / ry;
    for sy in y0..=y1 {
        let ny = (sy - ground_y) as f32 * inv_ry;
        let ny2 = ny * ny;
        if ny2 >= 1.0 {
            continue;
        }
        let row = sy as usize * rw;
        for sx in x0..=x1 {
            if zbuf[sx as usize] < t_y - 0.12 {
                continue;
            }
            let nx = (sx - screen_x) as f32 * inv_rx;
            let r2 = nx * nx + ny2;
            if r2 < 1.0 {
                let a = ((1.0 - r2) * peak_alpha as f32) as u32;
                if a > 2 {
                    buf[row + sx as usize] = blend_over_alpha(buf[row + sx as usize], shadow_col, a);
                }
            }
        }
    }
}

/// Orbiting 5x5 outlined cartoon stars above stunned or parried dinos.
#[allow(clippy::too_many_arguments)]
fn draw_dizzy_stars(
    buf: &mut [u32],
    zbuf: &[f32],
    rw: usize,
    screen_x: i32,
    head_y: i32,
    size: i32,
    t_y: f32,
    time: f32,
    parried: bool,
) {
    let rx = (size as f32 * 0.24).clamp(6.0, 26.0);
    let ry = (size as f32 * 0.06).clamp(2.0, 7.0);
    let core = if parried {
        rgba(0xff, 0xf6, 0xa8, 255)
    } else {
        rgba(0xff, 0xd2, 0x3f, 255)
    };
    let ink = crate::constants::INK;
    for k in 0..3 {
        let ang = time * 5.2 + k as f32 * (TAU / 3.0);
        let cx = (screen_x as f32 + ang.cos() * rx).round() as i32;
        let cy = (head_y as f32 + ang.sin() * ry).round() as i32;
        if cx < 2 || cx >= rw as i32 - 2 || cy < 2 || cy >= RH as i32 - 2 {
            continue;
        }
        if zbuf[cx as usize] < t_y {
            continue;
        }
        // Dark crisp cross outline + bright gold core diamond
        for &(ox, oy) in &[
            (-2, 0), (2, 0), (0, -2), (0, 2),
            (-1, -1), (1, -1), (-1, 1), (1, 1),
        ] {
            let px = (cx + ox) as usize;
            let py = (cy + oy) as usize;
            if zbuf[px] >= t_y {
                buf[py * rw + px] = ink;
            }
        }
        for &(ox, oy) in &[(0, 0), (-1, 0), (1, 0), (0, -1), (0, 1)] {
            let px = (cx + ox) as usize;
            let py = (cy + oy) as usize;
            if zbuf[px] >= t_y {
                buf[py * rw + px] = if ox == 0 && oy == 0 {
                    rgba(0xff, 0xff, 0xeb, 255)
                } else {
                    core
                };
            }
        }
    }
}

/// Animated perspective ground + wall shadow cast from Rex's active sprite frame in 3rd-person view.
/// Projects along a fixed global world-space sun direction so turning Rex/camera rotates the shadow naturally.
#[allow(clippy::too_many_arguments)]
fn draw_rex_shadow(
    buf: &mut [u32],
    zbuf: &[f32],
    rw: usize,
    frame: &crate::assets::SpriteFrame,
    flip: bool,
    screen_x: i32,
    y0: i32,
    size: i32,
    tstep: f32,
    t_y: f32,
    dir_x: f32,
    dir_y: f32,
    horizon: usize,
    eye_h: f32,
    ceil_h: f32,
    swim: f32,
) {
    let shadow_vis = (1.0 - swim * 1.4).clamp(0.0, 1.0);
    if shadow_vis <= 0.02 || size < 4 || t_y <= 0.05 || tstep <= 0.0 {
        return;
    }
    let sw = frame.w;
    let sh = frame.h;
    if sw == 0 || sh == 0 {
        return;
    }

    // Find the lowest opaque pixel row (Rex's feet) so the shadow anchors cleanly to the ground.
    let mut foot_ty = 0usize;
    let mut found = false;
    for ty in (0..sh).rev() {
        let row = &frame.px[ty * sw..(ty + 1) * sw];
        if row.iter().any(|&c| c != 0) {
            foot_ty = ty;
            found = true;
            break;
        }
    }
    if !found {
        return;
    }
    let foot_y = (y0 as f32 + (foot_ty as f32 + 0.5) / tstep).round() as i32;

    // Project fixed world-space sun cast direction into camera space.
    const SUN_X: f32 = 0.78087; // casts shadow toward East-Southeast in world space
    const SUN_Y: f32 = 0.62470;
    const SHADOW_LEN: f32 = 0.58; // world tiles at Rex's head
    let sun_fwd = SUN_X * dir_x + SUN_Y * dir_y;
    let sun_right = SUN_X * (-dir_y) + SUN_Y * dir_x;

    // Heap-allocated tight bounding-box alpha mask so overlapping silhouette/contact pixels never double-blend.
    let pad_x = (size as f32 * 1.35).ceil() as i32 + 12;
    let bb_x0 = (screen_x - pad_x).max(0);
    let bb_x1 = (screen_x + pad_x).min(rw as i32 - 1);
    let bb_y0 = (y0 - (size as f32 * 0.35).ceil() as i32).max(0);
    let bb_y1 = RH as i32 - 1;
    if bb_x0 > bb_x1 || bb_y0 > bb_y1 {
        return;
    }
    let bw = (bb_x1 - bb_x0 + 1) as usize;
    let bh = (bb_y1 - bb_y0 + 1) as usize;
    let needed = bw * bh;
    RENDER_SCRATCH.with(|cell| {
    let mut scratch = cell.borrow_mut();
    if scratch.shadow_mask.len() < needed {
        scratch.shadow_mask.resize(needed, 0);
    }
    let mask = &mut scratch.shadow_mask[..needed];
    mask.fill(0);

    let stamp = |mask: &mut [u8], sx: i32, sy: i32, a: u8| {
        if a == 0 || sx < bb_x0 || sx > bb_x1 || sy < bb_y0 || sy > bb_y1 {
            return;
        }
        let idx = (sy - bb_y0) as usize * bw + (sx - bb_x0) as usize;
        if a > mask[idx] {
            mask[idx] = a;
        }
    };

    // 1. Soft grounded contact oval under Rex's feet.
    let rx = (size as f32 * 0.28).max(4.0);
    let ry = (size as f32 * 0.055).max(2.0);
    let oy0 = (foot_y - ry.ceil() as i32).max(bb_y0);
    let oy1 = (foot_y + ry.ceil() as i32).min(bb_y1);
    let ox0 = (screen_x - rx.ceil() as i32).max(bb_x0);
    let ox1 = (screen_x + rx.ceil() as i32).min(bb_x1);
    for sy in oy0..=oy1 {
        let ny = (sy - foot_y) as f32 / ry;
        let ny2 = ny * ny;
        if ny2 >= 1.0 {
            continue;
        }
        for sx in ox0..=ox1 {
            if zbuf[sx as usize] < t_y - 0.12 {
                continue;
            }
            let nx = (sx - screen_x) as f32 / rx;
            let r2 = nx * nx + ny2;
            if r2 < 1.0 {
                let a = ((1.0 - r2) * 92.0 * shadow_vis) as u8;
                stamp(mask, sx, sy, a);
            }
        }
    }

    // 2. Animated sprite silhouette skewed along the global sun vector (climbing walls directly ahead).
    let foot_denom = foot_ty.max(1) as f32;
    let half_size = size as f32 * 0.5;
    let sy_end = ((foot_ty as f32 + 1.0) / tstep).ceil() as i32;
    for sy_src in 0..sy_end.min(size) {
        let ty = (sy_src as f32 * tstep) as usize;
        if ty > foot_ty || ty >= sh {
            continue;
        }
        let h_norm = ((foot_ty - ty) as f32 / foot_denom).clamp(0.0, 1.0);
        let d = (t_y + h_norm * SHADOW_LEN * sun_fwd).max(0.35);
        let persp = t_y / d;
        let skew_x = (h_norm * SHADOW_LEN * sun_right) * (RW as f32 * 0.5) / (d * FOV);
        let a = ((94.0 - 46.0 * h_norm) * shadow_vis) as u8;
        if a == 0 {
            continue;
        }
        let row_off = ty * sw;
        let floor_sy = (horizon as f32 + (eye_h * RH as f32) / d).round() as i32;
        for sx_src in 0..size {
            let raw_tx = (sx_src as f32 * tstep) as usize;
            let tx = if flip {
                sw.saturating_sub(1 + raw_tx)
            } else {
                raw_tx.min(sw - 1)
            };
            if frame.px[row_off + tx] == 0 {
                continue;
            }
            let rel_x = (sx_src as f32 - half_size) * persp + skew_x;
            let sx = (screen_x as f32 + rel_x).round() as i32;
            if sx < bb_x0 || sx > bb_x1 {
                continue;
            }
            let wd = zbuf[sx as usize];
            if wd < t_y.min(d) - 0.12 {
                continue;
            }
            let sy = if d <= wd {
                floor_sy
            } else if sun_fwd > -0.15 {
                let wall_base_y = horizon as f32 + (eye_h * RH as f32) / wd;
                let wall_top_y = horizon as f32 - ((ceil_h - eye_h) * RH as f32) / wd;
                let sy_f = wall_base_y - (d - wd) * 1.15 * RH as f32 / wd;
                if sy_f < wall_top_y {
                    continue;
                }
                sy_f.round() as i32
            } else {
                continue;
            };
            if sy < 0 || sy >= RH as i32 {
                continue;
            }
            stamp(mask, sx, sy, a);
            let fill_x = sx + if sun_right >= 0.0 { 1 } else { -1 };
            if fill_x >= bb_x0 && fill_x <= bb_x1 && zbuf[fill_x as usize] >= t_y.min(d) - 0.12 {
                stamp(mask, fill_x, sy, a);
            }
        }
    }

    // 3. Composite masked shadow once with a cool dark tone.
    let shadow_col = rgba(0x0a, 0x10, 0x0d, 255);
    for my in 0..bh {
        let py = (bb_y0 + my as i32) as usize;
        let mrow = &mask[my * bw..(my + 1) * bw];
        let brow = py * rw;
        for mx in 0..bw {
            let a = mrow[mx];
            if a != 0 {
                let px = (bb_x0 + mx as i32) as usize;
                buf[brow + px] = blend_over_alpha(buf[brow + px], shadow_col, a as u32);
            }
        }
    }
    });
}

#[inline]
fn shade_idx(d: f32, shade_from: f32, sky_lit: bool) -> usize {
    let d = d - shade_from;
    let mut g = d * 0.62;
    let mut lo = 0i32;
    if sky_lit {
        let far = 2.0 + d * 0.2;
        if far < g {
            g = far;
        }
        lo = 2;
    }
    let s = (SHADES as i32 - 1) - (g as i32);
    s.clamp(lo, SHADES as i32 - 1) as usize
}

pub fn rex_thing(p: &Player, roar_fx: f32) -> Thing {
    let mut frame = if p.moving > 0.05 || p.swim > 0.5 {
        ((p.bob_phase / TAU * 4.0).floor() as i32 & 3) as usize
    } else {
        0
    };
    let mut lunge = 0.0f32;
    if p.inv_t > 0.45 {
        frame = REX_HURT;
    }
    if roar_fx > 0.15 {
        frame = REX_ROAR;
    }
    if let Some(a) = p.atk {
        let u = a.t / a.dur;
        if a.kind == AttackKind::Claw {
            frame = REX_CLAW + if u > 0.2 && u < 0.75 { 1 } else { 0 };
        } else {
            frame = if a.done { REX_SNAP } else { REX_BITE };
            lunge = (clamp(u, 0.0, 1.0) * PI).sin() * 0.18;
        }
    }
    Thing {
        id: u32::MAX,
        kind: ThingKind::Rex,
        alive: true,
        x: p.x + p.dir_x * lunge,
        y: p.y + p.dir_y * lunge,
        spr: "rex",
        frame,
        scale: REX_SCALE,
        v_off: p.bob_phase.sin() * 0.03 * p.swim,
        sink: if p.swim > 0.05 {
            REX_SWIM_SINK * p.swim
        } else {
            0.0
        },
        bright: false,
        mote: false,
        solid: false,
        col_r: 0.0,
        item_type: None,
        bob: 0.0,
        dino_type: None,
        hp: 0.0,
        max_hp: 0.0,
        state: DinoState::Sleep,
        t: 0.0,
        phase: 0.0,
        flash: if p.inv_t > 0.62 { 1.0 } else { 0.0 },
        stun: 0.0,
        hit_done: false,
        angle: p.ang,
        is_boss: false,
        tell: 0.0,
        int_cd: 0.0,
        parry_t: 0.0,
        stomp_t: 0.0,
        stomp_cd: 0.0,
        spawn_tile: None,
        side: 0.0,
        flank: 0.0,
        orbit: 0.0,
        crouch: 0.0,
        leap: 0.0,
        leap_x: 0.0,
        leap_y: 0.0,
        backoff: 0.0,
        coil: 0.0,
        lunging: 0.0,
        lunge_x: 0.0,
        lunge_y: 0.0,
        recover: 0.0,
        rearing: 0.0,
        charging: 0.0,
        charge_x: 0.0,
        charge_y: 0.0,
        pawing: 0.0,
        trike_charging: 0.0,
        swoop: 0.0,
        swoop_cd: None,
        swoop_x: 0.0,
        swoop_y: 0.0,
        spin: 0.0,
        spun: 0.0,
        spray_t: 0.0,
        overheat: false,
        fire_cd: 0.0,
        gun_cd: 0.0,
        inhale: 0.0,
        ember_t: 0.0,
        roar_t: 0.0,
        breath: 0.0,
        fire_t: 0.0,
        aim: 0.0,
        vx: 0.0,
        vy: 0.0,
        h: 0.0,
        vh: 0.0,
        g: 0.0,
        size: 0.0,
        life: 0.0,
        dur: 0.0,
        from: None,
        to: None,
    }
}

/// Solid spring-arm camera sweep along `(dx, dy)`: returns the furthest safe distance in `0.0..=desired`
/// where a 0.20-tile safety envelope around the camera stays completely outside all solid walls.
pub fn spring_arm_back_dir(p: &Player, w: &World, dx: f32, dy: f32, desired: f32) -> f32 {
    if !desired.is_finite() || desired <= 0.0 {
        return 0.0;
    }
    const OFFSETS: [(f32, f32); 9] = [
        (0.0, 0.0),
        (0.20, 0.0),
        (-0.20, 0.0),
        (0.0, 0.20),
        (0.0, -0.20),
        (0.15, 0.15),
        (-0.15, 0.15),
        (0.15, -0.15),
        (-0.15, -0.15),
    ];
    let step = 0.04f32;
    let mut best = 0.0f32;
    let mut t = step;
    loop {
        let ct = t.min(desired);
        let cx = p.x - dx * ct;
        let cy = p.y - dy * ct;
        let clear = OFFSETS.iter().all(|&(ox, oy)| !w.solid_at(cx + ox, cy + oy));
        if !clear {
            break;
        }
        best = ct;
        if ct >= desired {
            break;
        }
        t += step;
    }
    (best - 0.04).max(0.0)
}

/// Solid spring-arm camera sweep: returns the furthest safe distance in `0.0..=desired`
/// where a 0.20-tile safety envelope around the camera stays completely outside all solid walls.
pub fn spring_arm_back(p: &Player, w: &World, desired: f32) -> f32 {
    spring_arm_back_dir(p, w, p.dir_x, p.dir_y, desired)
}

#[inline]
fn boom_dir(p: &Player) -> (f32, f32) {
    if p.behind_cam_mode == BehindCamMode::SteadyArm {
        (p.cam_ang.cos(), p.cam_ang.sin())
    } else {
        (p.dir_x, p.dir_y)
    }
}

/// Effective boom distance behind Rex (matches `camera().back` exactly).
pub fn effective_back(p: &Player, w: &World) -> f32 {
    let v = p.view * p.view * (3.0 - 2.0 * p.view);
    if v == 0.0 {
        return 0.0;
    }
    if matches!(
        p.behind_cam_mode,
        BehindCamMode::Translucent | BehindCamMode::Peephole
    ) {
        return p.desired_back.max(0.0) * v;
    }
    let (bx, by) = boom_dir(p);
    spring_arm_back_dir(p, w, bx, by, p.cam_back.max(0.0)) * v
}

/// True whenever the player is effectively in first-person view — either toggled to 1st-person
/// or because the 3rd-person spring-arm compressed far enough that Rex completely faded out.
pub fn is_first_person_effective(p: &Player, w: &World) -> bool {
    p.view < 0.4 || effective_back(p, w) <= 0.35
}

pub fn camera(p: &Player, w: &World, roar_fx: f32) -> Camera {
    let v = p.view * p.view * (3.0 - 2.0 * p.view);
    if v == 0.0 {
        return Camera {
            x: p.x,
            y: p.y,
            dir_x: p.dir_x,
            dir_y: p.dir_y,
            plane_x: p.plane_x,
            plane_y: p.plane_y,
            pitch: p.pitch,
            eye_h: p.eye,
            back: 0.0,
            rex_alpha: 0,
            rex: None,
        };
    }
    let (bx, by) = boom_dir(p);
    let back = effective_back(p, w);
    let fixed_cutaway = matches!(
        p.behind_cam_mode,
        BehindCamMode::Translucent | BehindCamMode::Peephole
    );
    let steady = p.behind_cam_mode == BehindCamMode::SteadyArm;
    let ceil_h = if w.def.ceil_h > 0.0 { w.def.ceil_h } else { 1.0 };
    let high = lerp(BEHIND_EYE, BEHIND_SWIM_EYE, p.swim).min((ceil_h - 0.2).max(0.5));
    // Smoothly lower pitch/height when backed tightly against a wall in SpringArm mode only.
    let lift_u = if fixed_cutaway || steady {
        1.0
    } else {
        ((back - 0.25) / 0.50).clamp(0.0, 1.0)
    };
    let eff_v = v * lift_u;
    let pitch_src = if steady {
        p.look_pitch + p.shake_off
    } else {
        p.pitch
    };
    let eye_src = if steady {
        lerp(0.5, SWIM_EYE, p.swim)
    } else {
        p.eye
    };
    let rex_alpha = if fixed_cutaway {
        255
    } else {
        let rex_fade = ((back - 0.35) / 0.40).clamp(0.0, 1.0);
        (rex_fade * 255.0).round() as u8
    };
    let rex = if p.view > 0.6 && rex_alpha > 0 {
        Some(rex_thing(p, roar_fx))
    } else {
        None
    };
    Camera {
        x: p.x - bx * back,
        y: p.y - by * back,
        dir_x: p.dir_x,
        dir_y: p.dir_y,
        plane_x: p.plane_x,
        plane_y: p.plane_y,
        pitch: lerp(pitch_src, p.look_pitch + (pitch_src - p.look_pitch) * 0.3, eff_v)
            - BEHIND_TILT * eff_v,
        eye_h: lerp(eye_src, high, eff_v),
        back,
        rex_alpha,
        rex,
    }
}

pub fn render_world(
    w: &World,
    p: &Player,
    cam: &Camera,
    art: &ArtBank,
    buf: &mut [u32; RW * RH],
    zbuf: &mut [f32; RW],
) {
    render_world_sized(w, p, cam, art, buf, zbuf, RW);
}

pub fn render_world_sized(
    w: &World,
    p: &Player,
    cam: &Camera,
    art: &ArtBank,
    buf: &mut [u32],
    zbuf: &mut [f32],
    rw: usize,
) {
    let rw = rw.clamp(RW, MAX_RW);
    assert!(buf.len() >= rw * RH);
    assert!(zbuf.len() >= rw);
    let aspect_scale = rw as f32 / RW as f32;
    let pos_x = cam.x;
    let pos_y = cam.y;
    let dir_x = cam.dir_x;
    let dir_y = cam.dir_y;
    let plane_x = cam.plane_x * aspect_scale;
    let plane_y = cam.plane_y * aspect_scale;
    let horizon = (((RH / 2) as f32 + cam.pitch) as i32).clamp(24, RH as i32 - 24) as usize;
    let ceil_h = if w.def.ceil_h > 0.0 { w.def.ceil_h } else { 1.0 };
    let eye_h = if cam.eye_h != 0.0 { cam.eye_h } else { 0.5 };
    let back = cam.back;
    let use_cutaway = matches!(
        p.behind_cam_mode,
        BehindCamMode::Translucent | BehindCamMode::Peephole
    ) && back > 0.0;
    let near = if use_cutaway {
        (back - 0.2).max(0.02)
    } else {
        0.0
    };
    let shade_from = back;

    // Ceiling and floor
    let rdx0 = dir_x - plane_x;
    let rdy0 = dir_y - plane_y;
    let rdx1 = dir_x + plane_x;
    let rdy1 = dir_y + plane_y;
    let f_tex = if w.def.floor == "mud" {
        art.tex("mud_floor")
    } else if w.def.floor == "wood" {
        art.tex("wood_floor")
    } else {
        art.tex(&w.def.floor)
    };
    let c_tex = art.tex(&w.def.ceil);
    let c_scale = c_tex.unit_scale;
    let c_flat = c_tex.flat_lit;
    let sky_lit = c_tex.flat_lit;
    let wobble = shore_wobble();
    let ripple = water_ripple_lut();
    let surf_tex = art.textures.get("water_surf");
    let (surf_w, surf_h, surf_wm, surf_hm, surf_sh) = surf_tex
        .map(|t| (t.w, t.h, t.w as i32 - 1, t.h as i32 - 1, t.w.trailing_zeros()))
        .unwrap_or((1, 1, 0, 0, 0));
    let surf_scale = surf_w as f32 / 128.0;
    let s_u1 = (w.time * 6.0 * surf_scale) as i32;
    let s_v1 = (w.time * 2.5 * surf_scale) as i32;
    let s_u2 = (-w.time * 4.0 * surf_scale) as i32;
    let s_v2 = (w.time * 4.5 * surf_scale) as i32;
    let rip_t = (w.time * 7.0) as i32;
    let is_water_floor = w.def.floor == "water" || w.def.floor == "deep";
    let f_by_idx: [&Texture; 8] = [
        art.tex("grass"),
        art.tex("water"),
        art.tex("ash"),
        art.tex("tile"),
        art.tex("wood_floor"),
        art.tex("mud_floor"),
        art.tex("plate"),
        art.tex("deep"),
    ];
    let default_f_idx = crate::constants::floor_key_to_idx(&w.def.floor) as usize;
    let fog_col = rgba(w.mood.fog_r, w.mood.fog_g, w.mood.fog_b, 255);
    let mut fog_a_by_shade = [0u32; SHADES];
    for s in 0..SHADES {
        let t = (1.0 - s as f32 / (SHADES - 1) as f32) * w.mood.fog_strength;
        fog_a_by_shade[s] = (t.clamp(0.0, 0.72) * 255.0).round() as u32;
    }

    for y in (horizon + 1)..RH {
        let p_row = (y - horizon) as f32;
        let row_dist = (eye_h * RH as f32) / p_row;
        let shade = shade_idx(row_dist, shade_from, sky_lit);
        let fog_a = fog_a_by_shade[shade];
        let stx = row_dist * (rdx1 - rdx0) / rw as f32;
        let sty = row_dist * (rdy1 - rdy0) / rw as f32;
        let mut fx = pos_x + row_dist * rdx0;
        let mut fy = pos_y + row_dist * rdy0;
        let o = y * rw;
        if w.mixed_floor {
            let banks: [&[u32]; 8] = [
                f_by_idx[0].shades[shade].as_slice(),
                f_by_idx[1].shades[shade].as_slice(),
                f_by_idx[2].shades[shade].as_slice(),
                f_by_idx[3].shades[shade].as_slice(),
                f_by_idx[4].shades[shade].as_slice(),
                f_by_idx[5].shades[shade].as_slice(),
                f_by_idx[6].shades[shade].as_slice(),
                f_by_idx[7].shades[shade].as_slice(),
            ];
            let dims: [(usize, usize, u32); 8] = [
                (f_by_idx[0].w, f_by_idx[0].h, f_by_idx[0].w.trailing_zeros()),
                (f_by_idx[1].w, f_by_idx[1].h, f_by_idx[1].w.trailing_zeros()),
                (f_by_idx[2].w, f_by_idx[2].h, f_by_idx[2].w.trailing_zeros()),
                (f_by_idx[3].w, f_by_idx[3].h, f_by_idx[3].w.trailing_zeros()),
                (f_by_idx[4].w, f_by_idx[4].h, f_by_idx[4].w.trailing_zeros()),
                (f_by_idx[5].w, f_by_idx[5].h, f_by_idx[5].w.trailing_zeros()),
                (f_by_idx[6].w, f_by_idx[6].h, f_by_idx[6].w.trailing_zeros()),
                (f_by_idx[7].w, f_by_idx[7].h, f_by_idx[7].w.trailing_zeros()),
            ];
            let water_drift = (w.time * 1.0 * (dims[1].0 as f32 / 128.0)) as i32;
            let deep_drift = (w.time * 2.0 * (dims[7].0 as f32 / 128.0)) as i32;
            let surf_bank = surf_tex.map(|t| t.shades[shade].as_slice());
            let ww = w.width;
            let wh = w.height;
            for x in 0..rw {
                let k_exact = if fx >= 0.0 && fy >= 0.0 && fx < ww as f32 && fy < wh as f32 {
                    w.floor_tex[(fy as usize) * ww + (fx as usize)] as usize
                } else {
                    default_f_idx
                }
                .min(7);
                // Smart edges: architectural floors (tile/wood/plate) stay crisp & square;
                // organic surfaces (grass/mud/water/ash/deep) use soft wobbled transitions!
                let k = if !crate::constants::floor_idx_is_organic(k_exact as u8) {
                    k_exact
                } else {
                    let wx = fx + wobble[((fy * 8.0) as i32 & 63) as usize];
                    let wy = fy + wobble[((fx * 8.0) as i32 & 63) as usize];
                    let k_wob = if wx >= 0.0 && wy >= 0.0 && wx < ww as f32 && wy < wh as f32 {
                        w.floor_tex[(wy as usize) * ww + (wx as usize)] as usize
                    } else {
                        default_f_idx
                    }
                    .min(7);
                    if crate::constants::floor_idx_is_organic(k_wob as u8) {
                        k_wob
                    } else {
                        k_exact
                    }
                };
                let (tw, th, tsh) = dims[k];
                let wm = tw as i32 - 1;
                let hm = th as i32 - 1;
                if k == 1 || k == 7 {
                    let is_deep = k == 7;
                    let drift = if is_deep { deep_drift } else { water_drift };
                    let bx = (fx * tw as f32) as i32;
                    let by = (fy * th as f32) as i32;
                    let rx = ripple[((by >> 2) + rip_t) as usize & 63];
                    let ry = ripple[((bx >> 2) - rip_t) as usize & 63];
                    let tx = ((bx + drift + rx) & wm) as usize;
                    let ty = ((by + ry) & hm) as usize;
                    let mut col = banks[k][(ty << tsh) + tx];
                    if let Some(sb) = surf_bank {
                        let sx_base = (fx * surf_w as f32) as i32;
                        let sy_base = (fy * surf_h as f32) as i32;
                        let u1 = if is_deep { (s_u1 * 13) / 20 } else { s_u1 };
                        let v1 = if is_deep { (s_v1 * 13) / 20 } else { s_v1 };
                        let u2 = if is_deep { (s_u2 * 13) / 20 } else { s_u2 };
                        let v2 = if is_deep { (s_v2 * 13) / 20 } else { s_v2 };
                        let s1x = ((sx_base + u1 + rx) & surf_wm) as usize;
                        let s1y = ((sy_base + v1) & surf_hm) as usize;
                        let s2x = ((sx_base + u2) & surf_wm) as usize;
                        let s2y = ((sy_base + v2 + ry) & surf_hm) as usize;
                        col = blend_over(col, sb[(s1y << surf_sh) + s1x]);
                        col = blend_over_half(col, sb[(s2y << surf_sh) + s2x]);
                    }
                    buf[o + x] = if fog_a > 0 { blend_over_alpha(col, fog_col, fog_a) } else { col };
                } else {
                    let tx = ((fx * tw as f32) as i32 & wm) as usize;
                    let ty = ((fy * th as f32) as i32 & hm) as usize;
                    let col = banks[k][(ty << tsh) + tx];
                    buf[o + x] = if fog_a > 0 { blend_over_alpha(col, fog_col, fog_a) } else { col };
                }
                fx += stx;
                fy += sty;
            }
        } else if is_water_floor && surf_tex.is_some() {
            let bank = &f_tex.shades[shade];
            let sb = surf_tex.unwrap().shades[shade].as_slice();
            let tw = f_tex.w;
            let th = f_tex.h;
            let wm = tw as i32 - 1;
            let hm = th as i32 - 1;
            let tsh = tw.trailing_zeros();
            let drift = (w.time * 1.0 * (tw as f32 / 128.0)) as i32;
            for x in 0..rw {
                let bx = (fx * tw as f32) as i32;
                let by = (fy * th as f32) as i32;
                let rx = ripple[((by >> 2) + rip_t) as usize & 63];
                let ry = ripple[((bx >> 2) - rip_t) as usize & 63];
                let tx = ((bx + drift + rx) & wm) as usize;
                let ty = ((by + ry) & hm) as usize;
                let mut col = bank[(ty << tsh) + tx];
                let sx_base = (fx * surf_w as f32) as i32;
                let sy_base = (fy * surf_h as f32) as i32;
                let s1x = ((sx_base + s_u1 + rx) & surf_wm) as usize;
                let s1y = ((sy_base + s_v1) & surf_hm) as usize;
                let s2x = ((sx_base + s_u2) & surf_wm) as usize;
                let s2y = ((sy_base + s_v2 + ry) & surf_hm) as usize;
                col = blend_over(col, sb[(s1y << surf_sh) + s1x]);
                col = blend_over_half(col, sb[(s2y << surf_sh) + s2x]);
                buf[o + x] = if fog_a > 0 { blend_over_alpha(col, fog_col, fog_a) } else { col };
                fx += stx;
                fy += sty;
            }
        } else {
            let bank = &f_tex.shades[shade];
            let tw = f_tex.w;
            let th = f_tex.h;
            let wm = tw as i32 - 1;
            let hm = th as i32 - 1;
            let tsh = tw.trailing_zeros();
            for x in 0..rw {
                let tx = ((fx * tw as f32) as i32 & wm) as usize;
                let ty = ((fy * th as f32) as i32 & hm) as usize;
                let col = bank[(ty << tsh) + tx];
                buf[o + x] = if fog_a > 0 { blend_over_alpha(col, fog_col, fog_a) } else { col };
                fx += stx;
                fy += sty;
            }
        }
    }

    let c_wm = c_tex.w as i32 - 1;
    let c_hm = c_tex.h as i32 - 1;
    let c_sh = c_tex.w.trailing_zeros();
    if c_flat {
        // 360-degree seamless panoramic horizon skybox (no flat overhead tile seams)
        let bank = &c_tex.shades[SHADES - 1];
        let mut sky_tx = [0usize; MAX_RW];
        for x in 0..rw {
            let cam_x = 2.0 * x as f32 / rw as f32 - 1.0;
            let rd_x = dir_x + plane_x * cam_x;
            let rd_y = dir_y + plane_y * cam_x;
            let ang = rd_y.atan2(rd_x);
            let u = (ang / std::f32::consts::TAU) * (c_tex.w as f32 * 4.0) + w.time * 2.0;
            sky_tx[x] = (u.floor() as i32 & c_wm) as usize;
        }
        let span = (RH as f32 * 0.58).max(1.0);
        for y in 0..horizon {
            let v = (1.0 - (horizon - y) as f32 / span).clamp(0.0, 1.0);
            let ty = ((v * c_hm as f32) as usize).min(c_tex.h - 1);
            let row_off = ty << c_sh;
            let o = y * rw;
            for x in 0..rw {
                buf[o + x] = bank[row_off + sky_tx[x]];
            }
        }
    } else {
        for y in 0..horizon {
            let p_row = (horizon - y) as f32;
            let row_dist = ((ceil_h - eye_h) * RH as f32) / p_row;
            let shade = shade_idx(row_dist, shade_from, sky_lit);
            let fog_a = fog_a_by_shade[shade];
            let bank = &c_tex.shades[shade];
            let stx = row_dist * (rdx1 - rdx0) / rw as f32;
            let sty = row_dist * (rdy1 - rdy0) / rw as f32;
            let mut fx = pos_x + row_dist * rdx0;
            let mut fy = pos_y + row_dist * rdy0;
            let o = y * rw;
            for x in 0..rw {
                let tx = ((fx * c_scale) as i32 & c_wm) as usize;
                let ty = ((fy * c_scale) as i32 & c_hm) as usize;
                let col = bank[(ty << c_sh) + tx];
                buf[o + x] = if fog_a > 0 { blend_over_alpha(col, fog_col, fog_a) } else { col };
                fx += stx;
                fy += sty;
            }
        }
    }

    let hline = horizon * rw;
    for x in 0..rw {
        buf[hline + x] = w.mood.horizon;
    }

    // Walls
    let you_x = cam.rex.as_ref().map(|r| r.x).unwrap_or(p.x);
    let you_y = cam.rex.as_ref().map(|r| r.y).unwrap_or(p.y);
    let cam_sees_you = near > 0.0 && w.walls_clear(pos_x, pos_y, you_x, you_y);
    let mut cutaway = [CutawayCol::default(); MAX_RW];
    let mut rock = 0.0f32;
    let mut rock_anchor_dist = 0.0f32;
    let mut last_real_dist = 0.0f32;
    let mut last_real_side = 0i32;
    let mut last_real_plane = 0.0f32;
    let mut last_real_tile = 0u8;
    let mut prev_col_dist = 0.0f32;
    let half_rw = rw / 2;
    for n in 0..rw {
        let x = if near == 0.0 {
            n
        } else if n < half_rw {
            half_rw + n
        } else {
            rw - 1 - n
        };
        if near > 0.0 && (n == 0 || n == half_rw) {
            rock = 0.0;
            rock_anchor_dist = 0.0;
            last_real_dist = 0.0;
            last_real_side = 0;
            last_real_plane = 0.0;
            last_real_tile = 0;
            prev_col_dist = 0.0;
        }
        let cam_x = 2.0 * x as f32 / rw as f32 - 1.0;
        let rd_x = dir_x + plane_x * cam_x;
        let rd_y = dir_y + plane_y * cam_x;
        let mut map_x = pos_x.floor() as isize;
        let mut map_y = pos_y.floor() as isize;
        let dd_x = if rd_x == 0.0 { 1e30 } else { (1.0 / rd_x).abs() };
        let dd_y = if rd_y == 0.0 { 1e30 } else { (1.0 / rd_y).abs() };
        let (step_x, mut sd_x) = if rd_x < 0.0 {
            (-1isize, (pos_x - map_x as f32) * dd_x)
        } else {
            (1isize, (map_x as f32 + 1.0 - pos_x) * dd_x)
        };
        let (step_y, mut sd_y) = if rd_y < 0.0 {
            (-1isize, (pos_y - map_y as f32) * dd_y)
        } else {
            (1isize, (map_y as f32 + 1.0 - pos_y) * dd_y)
        };

        let mut side = 0i32;
        let mut tile = 0u8;
        let mut door_open: Option<f32> = None;
        let mut guard = 0i32;
        let mut dist = -1.0f32;
        let mut used_rock_fallback = false;
        let mut hit_opaque_into = false;
        let mut start_tile = 0u8;
        let mut cut_enter: Option<(f32, i32, u8, Option<f32>)> = None;
        let mut cut_exit: Option<(f32, i32, u8, Option<f32>)> = None;

        if near > 0.0 {
            let mut into = -1.0f32;
            let mut into_side = 0i32;
            let mut first_hit: Option<(f32, i32, u8, Option<f32>)> = None;
            let mut was = w.tile_for(map_x, map_y);
            start_tile = was;
            let mut next = sd_x.min(sd_y);
            while next < near && guard < 96 {
                guard += 1;
                if sd_x < sd_y {
                    sd_x += dd_x;
                    map_x += step_x;
                    side = 0;
                } else {
                    sd_y += dd_y;
                    map_y += step_y;
                    side = 1;
                }
                let t = w.tile_for(map_x, map_y);
                if t == 0 {
                    if was != 0 {
                        let px_cell = if side == 0 { map_x - step_x } else { map_x };
                        let py_cell = if side == 1 { map_y - step_y } else { map_y };
                        let d_open = if (was == 6 || was == 7)
                            && px_cell >= 0
                            && py_cell >= 0
                            && px_cell < w.width as isize
                            && py_cell < w.height as isize
                        {
                            w.doors
                                .get(&(py_cell as usize * w.width + px_cell as usize))
                                .map(|d| d.open)
                        } else {
                            None
                        };
                        if !d_open.is_some_and(|op| op > 0.98) {
                            cut_exit = Some((next, side, was, d_open));
                        }
                    }
                    into = -1.0;
                } else {
                    let d_open = if (t == 6 || t == 7)
                        && map_x >= 0
                        && map_y >= 0
                        && map_x < w.width as isize
                        && map_y < w.height as isize
                    {
                        w.doors
                            .get(&(map_y as usize * w.width + map_x as usize))
                            .map(|d| d.open)
                    } else {
                        None
                    };
                    if start_tile == 0 && first_hit.is_none() && !d_open.is_some_and(|op| op > 0.98)
                    {
                        first_hit = Some((next, side, t, d_open));
                    }
                    if was == 0 {
                        into = next;
                        into_side = side;
                        if start_tile == 0
                            && cut_enter.is_none()
                            && !d_open.is_some_and(|op| op > 0.98)
                        {
                            cut_enter = Some((next, side, t, d_open));
                        }
                    }
                }
                was = t;
                next = sd_x.min(sd_y);
            }
            if start_tile == 0 && cam_sees_you && x != half_rw {
                if let Some((fh_d, fh_side, fh_tile, fh_door)) = first_hit {
                    dist = fh_d;
                    side = fh_side;
                    tile = fh_tile;
                    door_open = fh_door;
                    rock = 0.0;
                    rock_anchor_dist = 0.0;
                    hit_opaque_into = true;
                    cut_enter = None;
                } else {
                    rock = 0.0;
                    rock_anchor_dist = 0.0;
                }
            } else if was != 0 {
                if into > 0.03
                    && w.walls_clear(
                        pos_x + rd_x * (into - 0.02),
                        pos_y + rd_y * (into - 0.02),
                        you_x,
                        you_y,
                    )
                {
                    dist = into;
                    side = into_side;
                    rock = 0.0;
                    rock_anchor_dist = 0.0;
                    hit_opaque_into = true;
                } else {
                    let mut t = was;
                    let mut out = 0.0f32;
                    let mut out_side = side;
                    let mut out_tile = was;
                    while t != 0
                        && guard < 96
                        && map_x >= -3
                        && map_y >= -3
                        && map_x < w.width as isize + 3
                        && map_y < w.height as isize + 3
                    {
                        guard += 1;
                        out_tile = t;
                        if sd_x < sd_y {
                            out = sd_x;
                            sd_x += dd_x;
                            map_x += step_x;
                            out_side = 0;
                        } else {
                            out = sd_y;
                            sd_y += dd_y;
                            map_y += step_y;
                            out_side = 1;
                        }
                        t = w.tile_for(map_x, map_y);
                    }
                    if t == 0
                        && w.walls_clear(
                            pos_x + rd_x * (out + 0.02),
                            pos_y + rd_y * (out + 0.02),
                            you_x,
                            you_y,
                        )
                    {
                        rock = 0.0;
                        rock_anchor_dist = 0.0;
                        if start_tile == 0 {
                            if cut_enter.is_none() {
                                cut_enter = Some((out, out_side, out_tile, None));
                            }
                        } else {
                            cut_exit = Some((out, out_side, out_tile, None));
                        }
                    } else {
                        used_rock_fallback = true;
                        cut_enter = None;
                        cut_exit = None;
                        let t_plane = if last_real_dist > 0.0 {
                            if last_real_side == 0 {
                                if rd_x.abs() > 1e-4 {
                                    (last_real_plane - pos_x) / rd_x
                                } else {
                                    -1.0
                                }
                            } else if rd_y.abs() > 1e-4 {
                                (last_real_plane - pos_y) / rd_y
                            } else {
                                -1.0
                            }
                        } else {
                            -1.0
                        };
                        if t_plane.is_finite()
                            && t_plane > 0.05
                            && prev_col_dist > 0.0
                            && t_plane <= prev_col_dist * 1.35 + 0.5
                            && t_plane >= prev_col_dist * 0.5
                        {
                            dist = t_plane;
                            side = last_real_side;
                            tile = last_real_tile;
                            rock = 0.0;
                            rock_anchor_dist = 0.0;
                        } else {
                            if rock == 0.0 {
                                rock = cam_x.abs().max(0.02);
                                rock_anchor_dist = if prev_col_dist > 0.0 {
                                    prev_col_dist
                                } else {
                                    near
                                };
                            }
                            dist = rock_anchor_dist * rock / rock.max(cam_x.abs());
                            side = 2;
                            tile = if last_real_tile != 0 {
                                last_real_tile
                            } else {
                                was
                            };
                        }
                    }
                }
                if dist >= 0.0 && tile == 0 {
                    tile = was;
                    if (was == 6 || was == 7)
                        && map_x >= 0
                        && map_y >= 0
                        && map_x < w.width as isize
                        && map_y < w.height as isize
                    {
                        let di = map_y as usize * w.width + map_x as usize;
                        door_open = w.doors.get(&di).map(|d| d.open);
                    }
                }
            } else if start_tile != 0 && x != half_rw {
                if let Some((exit_d, _, exit_tile, _)) = cut_exit {
                    if !w.walls_clear(
                        pos_x + rd_x * (exit_d + 0.02),
                        pos_y + rd_y * (exit_d + 0.02),
                        you_x,
                        you_y,
                    ) {
                        used_rock_fallback = true;
                        cut_enter = None;
                        cut_exit = None;
                        let t_plane = if last_real_dist > 0.0 {
                            if last_real_side == 0 {
                                if rd_x.abs() > 1e-4 {
                                    (last_real_plane - pos_x) / rd_x
                                } else {
                                    -1.0
                                }
                            } else if rd_y.abs() > 1e-4 {
                                (last_real_plane - pos_y) / rd_y
                            } else {
                                -1.0
                            }
                        } else {
                            -1.0
                        };
                        if t_plane.is_finite()
                            && t_plane > 0.05
                            && prev_col_dist > 0.0
                            && t_plane <= prev_col_dist * 1.35 + 0.5
                            && t_plane >= prev_col_dist * 0.5
                        {
                            dist = t_plane;
                            side = last_real_side;
                            tile = last_real_tile;
                            rock = 0.0;
                            rock_anchor_dist = 0.0;
                        } else {
                            if rock == 0.0 {
                                rock = cam_x.abs().max(0.02);
                                rock_anchor_dist = if prev_col_dist > 0.0 {
                                    prev_col_dist
                                } else {
                                    near
                                };
                            }
                            dist = rock_anchor_dist * rock / rock.max(cam_x.abs());
                            side = 2;
                            tile = if last_real_tile != 0 {
                                last_real_tile
                            } else {
                                exit_tile
                            };
                        }
                    } else {
                        rock = 0.0;
                        rock_anchor_dist = 0.0;
                    }
                } else {
                    rock = 0.0;
                    rock_anchor_dist = 0.0;
                }
            } else if start_tile == 0 && !cam_sees_you && x != half_rw {
                if let Some((fh_d, fh_side, fh_tile, fh_door)) = first_hit {
                    if !w.walls_clear(pos_x + rd_x * near, pos_y + rd_y * near, you_x, you_y) {
                        dist = fh_d;
                        side = fh_side;
                        tile = fh_tile;
                        door_open = fh_door;
                        rock = 0.0;
                        rock_anchor_dist = 0.0;
                        hit_opaque_into = true;
                        cut_enter = None;
                    } else {
                        rock = 0.0;
                        rock_anchor_dist = 0.0;
                    }
                } else {
                    rock = 0.0;
                    rock_anchor_dist = 0.0;
                }
            } else {
                rock = 0.0;
                rock_anchor_dist = 0.0;
            }
        }

        let mut layers = [WallLayer::default(); 4];
        let mut layer_n = 0usize;
        if dist >= 0.0 {
            layers[0] = WallLayer {
                dist,
                side,
                tile,
                door_open,
                map_x,
                map_y,
            };
            layer_n = 1;
        } else {
            while guard < 96 && layer_n < 4 {
                guard += 1;
                if sd_x < sd_y {
                    sd_x += dd_x;
                    map_x += step_x;
                    side = 0;
                } else {
                    sd_y += dd_y;
                    map_y += step_y;
                    side = 1;
                }
                let hit_d = if side == 0 { sd_x - dd_x } else { sd_y - dd_y };
                if map_x < 0 || map_y < 0 || map_x >= w.width as isize || map_y >= w.height as isize {
                    if layer_n == 0 {
                        layers[0] = WallLayer {
                            dist: hit_d,
                            side,
                            tile: 1,
                            door_open: None,
                            map_x,
                            map_y,
                        };
                        layer_n = 1;
                    }
                    break;
                }
                let di = map_y as usize * w.width + map_x as usize;
                let t = w.tiles[di];
                if t == 0 {
                    continue;
                }
                let mut d_open = None;
                if t == 6 || t == 7 {
                    if let Some(d) = w.doors.get(&di) {
                        if d.open > 0.98 {
                            continue;
                        }
                        d_open = Some(d.open);
                    }
                }
                layers[layer_n] = WallLayer {
                    dist: hit_d,
                    side,
                    tile: t,
                    door_open: d_open,
                    map_x,
                    map_y,
                };
                layer_n += 1;
                if !is_alpha_wall(t) {
                    break;
                }
            }
        }

        if layer_n == 0 {
            let fallback_d = if side == 0 { sd_x - dd_x } else { sd_y - dd_y };
            zbuf[x] = fallback_d.max(0.02);
            prev_col_dist = zbuf[x];
            continue;
        }

        let front = layers[0];
        let pd = front.dist.max(0.02);
        side = front.side;
        tile = front.tile;
        map_x = front.map_x;
        map_y = front.map_y;
        zbuf[x] = pd;
        prev_col_dist = pd;
        if near > 0.0 && !used_rock_fallback && !hit_opaque_into {
            let (cand, base_alpha) = if start_tile == 0 {
                (cut_enter, 0.34f32)
            } else {
                (cut_exit, 0.28f32)
            };
            if let Some((cd, cs, ct, cdoor)) = cand {
                if cd < pd - 0.01 && cd > 0.02 {
                    if p.behind_cam_mode == BehindCamMode::Peephole {
                        cutaway[x] = CutawayCol {
                            dist: cd,
                            side: cs,
                            tile: ct,
                            door_open: cdoor,
                            alpha: ((cd - 0.02) / 0.22).clamp(0.45, 1.0),
                        };
                    } else {
                        let d_fade = ((cd - 0.02) / 0.35).clamp(0.45, 1.0);
                        let dx_center = (x as f32 - rw as f32 * 0.5).abs();
                        let center_mul = if dx_center < 56.0 {
                            lerp(0.68, 1.0, dx_center / 56.0)
                        } else {
                            1.0
                        };
                        cutaway[x] = CutawayCol {
                            dist: cd,
                            side: cs,
                            tile: ct,
                            door_open: cdoor,
                            alpha: base_alpha * d_fade * center_mul,
                        };
                    }
                }
            }
        }
        if near > 0.0 && !used_rock_fallback && (side == 0 || side == 1) {
            last_real_dist = pd;
            last_real_side = side;
            last_real_plane = if side == 0 {
                if step_x > 0 {
                    map_x as f32
                } else {
                    (map_x + 1) as f32
                }
            } else if step_y > 0 {
                map_y as f32
            } else {
                (map_y + 1) as f32
            };
            last_real_tile = if tile == 6 || tile == 7 { 1 } else { tile };
        }

        // Draw collected wall layers back-to-front so alpha-cutout Forest/Shore walls show real 3D depth.
        for li in (0..layer_n).rev() {
            let l = layers[li];
            let lpd = l.dist.max(0.02);
            let orig_y0 = horizon as i32 - (((ceil_h - eye_h) * RH as f32) / lpd).round() as i32;
            let orig_y1 = horizon as i32 + ((eye_h * RH as f32) / lpd).round() as i32;
            let mut y0 = orig_y0;
            let mut y1 = orig_y1;
            let line_h = (y1 - y0).max(1) as f32;
            let mut wall_x = if l.side == 0 {
                pos_y + lpd * rd_y
            } else if l.side == 1 {
                pos_x + lpd * rd_x
            } else {
                dir_x * pos_x + dir_y * pos_y + lpd
            };
            let bank_tex = if l.tile == 6 {
                art.tex(w.door_tex_key)
            } else if l.tile == 7 {
                art.tex(w.key_door_tex_key)
            } else {
                art.wall_tex(l.tile)
            };
            let tw = bank_tex.w;
            let th = bank_tex.h;
            let wm = tw as i32 - 1;
            let tsh = tw.trailing_zeros();

            let full_height = bank_tex.full_height;
            if full_height {
                wall_x /= ceil_h.max(1.0);
                if l.tile == 13 && li > 0 {
                    // Seamless stagger so deeper Forest layers fill the gaps between front trunks.
                    wall_x += li as f32 * 0.37;
                }
            }
            wall_x -= wall_x.floor();
            let mut tex_x = (wall_x * tw as f32) as i32 & wm;
            if l.side == 0 && rd_x > 0.0 {
                tex_x = wm - tex_x;
            }
            if l.side == 1 && rd_y < 0.0 {
                tex_x = wm - tex_x;
            }
            if let Some(op) = l.door_open {
                tex_x = (tex_x + (op * tw as f32) as i32) & wm;
            }
            let tx = tex_x as usize;

            let is_lava = l.tile == 4;
            let sh = if is_lava {
                if (w.time * 3.5 + (l.map_x + l.map_y) as f32 * 0.7).sin() > -0.2 {
                    SHADES - 1
                } else {
                    SHADES - 2
                }
            } else {
                let mut s = shade_idx(lpd, shade_from, sky_lit);
                if l.side != 0 && s > 0 {
                    s -= 1;
                }
                if l.tile == 13 && li > 0 {
                    s = s.saturating_sub(li.min(2));
                }
                if p.keys > 0 && l.tile == 7 && (w.time * 4.5).sin() > 0.1 {
                    s = (s + 1).min(SHADES - 1);
                }
                s
            };
            let fog_a = if is_lava { 0 } else { fog_a_by_shade[sh] };
            let bank = &bank_tex.shades[sh];

            let total_tex = ceil_h * bank_tex.unit_scale;
            let step = if full_height {
                th as f32 / line_h
            } else {
                total_tex / line_h
            };
            let mut tex_pos = (y0 - orig_y0) as f32 * step;
            if y0 < 0 {
                tex_pos += (-y0) as f32 * step;
                y0 = 0;
            }
            if y1 > RH as i32 {
                y1 = RH as i32;
            }
            let lava_v_off = if is_lava { (w.time * 9.0) as i32 } else { 0 };
            let mut o = y0 as usize * rw + x;
            for _ in y0..y1 {
                let ty = sample_wall_ty(bank_tex, tex_pos, total_tex, lava_v_off);
                let col = bank[(ty << tsh) + tx];
                if col != 0 {
                    buf[o] = if fog_a > 0 {
                        blend_over_alpha(col, fog_col, fog_a)
                    } else {
                        col
                    };
                }
                tex_pos += step;
                o += rw;
            }
        }
    }

    // Sprites (creatures, pickups, effects, and player in 3rd-person view)
    let you_x = cam.rex.as_ref().map(|r| r.x).unwrap_or(p.x);
    let you_y = cam.rex.as_ref().map(|r| r.y).unwrap_or(p.y);
    let mut draw_list = RENDER_SCRATCH.with(|cell| {
        let mut s = cell.borrow_mut();
        let mut v = std::mem::take(&mut s.draw_list);
        v.clear();
        v
    });
    for (ti, t) in w.things.iter().enumerate() {
        if !t.alive {
            continue;
        }
        let dx = t.x - pos_x;
        let dy = t.y - pos_y;
        let d2 = dx * dx + dy * dy;
        if d2 > 900.0 {
            continue;
        }
        if back > 0.0 && t.kind != ThingKind::Fx && !sprite_visible_from_rex(w, t, you_x, you_y) {
            let always_cull = matches!(t.kind, ThingKind::Dino | ThingKind::Item | ThingKind::Exit);
            let cut_lim = if near > 0.0 { near } else { back - 0.2 };
            if always_cull || dx * dir_x + dy * dir_y < cut_lim {
                continue;
            }
        }
        draw_list.push((d2, ti, false));
    }
    if let Some(ref rex) = cam.rex {
        let dx = rex.x - pos_x;
        let dy = rex.y - pos_y;
        draw_list.push((dx * dx + dy * dy, usize::MAX, true));
    }
    draw_list.sort_by(|a, b| b.0.total_cmp(&a.0));

    let det = plane_x * dir_y - dir_x * plane_y;
    if det.abs() < 1e-8 {
        RENDER_SCRATCH.with(|cell| cell.borrow_mut().draw_list = draw_list);
        return;
    }
    let inv_det = 1.0 / det;
    let mut key_buf = [0u8; 48];
    for &(_, ti, is_self) in &draw_list {
        let t = if is_self {
            match cam.rex.as_ref() {
                Some(r) => r,
                None => continue,
            }
        } else {
            &w.things[ti]
        };
        let sx = t.x - pos_x;
        let sy = t.y - pos_y;
        let t_x = inv_det * (dir_y * sx - dir_x * sy);
        let t_y = inv_det * (-plane_y * sx + plane_x * sy);
        let min_ty = if back > 1.0 {
            if t.kind == ThingKind::Dino {
                0.6
            } else {
                back - 0.7
            }
        } else {
            0.22
        };
        if t_y < min_ty {
            continue;
        }
        let veil = back > 0.0 && !is_self && t_y < back - 0.15 && !t.mote;

        let mut flip = false;
        let spr_key: &str = if t.kind == ThingKind::Dino || t.kind == ThingKind::Tree {
            let to_px = pos_x - t.x;
            let to_py = pos_y - t.y;
            let ang_to_p = to_py.atan2(to_px);
            let diff = wrap_angle(ang_to_p - t.angle);
            let abs_diff = diff.abs();
            let front_cut = if t.kind == ThingKind::Tree {
                PI * 0.25
            } else {
                PI * 0.22
            };
            let back_cut = if t.kind == ThingKind::Tree {
                PI * 0.75
            } else {
                PI * 0.78
            };
            if abs_diff < front_cut {
                t.spr
            } else if abs_diff > back_cut {
                format_spr_key(&mut key_buf, t.spr, "_back").unwrap_or(t.spr)
            } else {
                if diff < 0.0 {
                    flip = true;
                }
                format_spr_key(&mut key_buf, t.spr, "_side").unwrap_or(t.spr)
            }
        } else {
            t.spr
        };

        let bank_set = art
            .sprites
            .get(spr_key)
            .or_else(|| art.sprites.get(t.spr));
        let Some(bank_set) = bank_set else {
            continue;
        };
        if bank_set.is_empty() {
            continue;
        }
        let frame_idx = if t.kind == ThingKind::Tree && bank_set.len() > 1 {
            ((w.time * 1.45 + t.bob) as usize) % bank_set.len()
        } else {
            t.frame % bank_set.len()
        };
        let frame = &bank_set[frame_idx];
        let sw = frame.w;
        let sh = frame.h;
        if sw == 0 || sh == 0 {
            continue;
        }
        let size = ((RH as f32 / t_y) * t.scale).abs() as i32;
        if size < 2 {
            continue;
        }
        let sink = t.sink;
        let v_move = (-(t.scale - 1.0) * 0.5 + t.v_off + sink + eye_h - 0.5) * RH as f32 / t_y;
        let screen_x = ((rw as f32 / 2.0) * (1.0 + t_x / t_y)) as i32;
        let cy = horizon as f32 + v_move;
        let mut y0 = (cy - size as f32 / 2.0) as i32;
        let y1 = y0 + size;
        let water_line = if sink > 0.0 {
            (horizon as f32 + eye_h * RH as f32 / t_y) as i32
        } else {
            RH as i32
        };
        let x0 = screen_x - size / 2;
        let x1 = x0 + size;

        let tint = if t.flash > 0.0 && frame.can_flash {
            &art.spr_flash
        } else if t.tell > 0.0 && frame.can_flash && (w.time * 34.0).sin() > -0.35 {
            &art.spr_tell
        } else if t.parry_t > 0.0 && frame.can_flash && (w.time * 18.0).sin() > -0.15 {
            &art.spr_parry
        } else if t.overheat && frame.can_flash && (w.time * 10.0).sin() > 0.25 {
            &art.spr_rage
        } else if t.bright {
            &art.spr_shade[SHADES - 1]
        } else {
            &w.spr_shade[shade_idx(t_y, shade_from, sky_lit)]
        };
        let lr = &tint[0];
        let lg = &tint[1];
        let lb = &tint[2];
        let tstep_x = sw as f32 / size as f32;
        let tstep_y = sh as f32 / size as f32;
        let mut ty0 = 0.0f32;
        if y0 < 0 {
            ty0 = (-y0) as f32 * tstep_y;
            y0 = 0;
        }
        let mut y_end = y1.min(RH as i32);
        if y_end > water_line {
            y_end = water_line;
        }
        let foam_y = if t.kind != ThingKind::Tree && sink > 0.0 && water_line >= 0 && water_line < RH as i32 - 1 && y_end == water_line {
            water_line
        } else {
            -1
        };

        let x_start = x0.max(0);
        let x_end = x1.min(rw as i32);
        if is_self {
            if cam.rex_alpha >= 90 {
                draw_rex_shadow(
                    buf, zbuf, rw, frame, flip, screen_x, y0, size, tstep_y, t_y, dir_x, dir_y,
                    horizon, eye_h, ceil_h, p.swim,
                );
            }
            if let Some(a) = p.atk {
                if a.kind == AttackKind::Claw {
                    let sw = (clamp(a.t / a.dur, 0.0, 1.0) * PI).sin();
                    draw_third_person_swipe(buf, zbuf, rw, screen_x, sw, cy, back + 0.35);
                } else {
                    let u = clamp(a.t / a.dur, 0.0, 1.0);
                    if (0.34..=0.72).contains(&u) {
                        let snap = ((u - 0.34) / 0.38 * PI).sin();
                        draw_third_person_chomp(buf, zbuf, rw, screen_x, snap, cy, back + 0.35);
                    }
                }
            }
        } else {
            let ground_y = (horizon as f32 + eye_h * RH as f32 / t_y).round() as i32;
            let sh_spec = match t.kind {
                ThingKind::Dino if t.state != DinoState::Poof && t.sink <= 0.1 => {
                    if t.v_off < -0.15 {
                        Some(((size as f32 * 0.22).clamp(3.0, 48.0), 56u8))
                    } else {
                        Some(((size as f32 * 0.30).clamp(4.0, 72.0), 84u8))
                    }
                }
                ThingKind::Tree => Some(((size as f32 * 0.34).clamp(5.0, 78.0), 76u8)),
                ThingKind::Item => Some(((size as f32 * 0.23).clamp(3.0, 36.0), 62u8)),
                _ => None,
            };
            if let Some((rx, peak_a)) = sh_spec {
                let ry = (rx * 0.24).clamp(1.5, 16.0);
                draw_contact_shadow(buf, zbuf, rw, screen_x, ground_y, rx, ry, t_y, peak_a);
            }
        }
        for xi in x_start..x_end {
            let x = xi as usize;
            let wall_in_front = zbuf[x] < t_y;
            if wall_in_front && !(use_cutaway && is_self) {
                continue;
            }
            let raw_tex_x = ((xi - x0) as f32 * tstep_x) as usize;
            let tex_x = if flip {
                sw.saturating_sub(1 + raw_tex_x)
            } else {
                raw_tex_x.min(sw - 1)
            };
            let mut tex_y = ty0;
            let mut o = y0 as usize * rw + x;
            let mut last_c = 0u32;
            let mut last_out = 0u32;
            for yi in y0..y_end {
                let tyi = tex_y as usize;
                if tyi < sh {
                    let c = frame.px[tyi * sw + tex_x];
                    if c != 0 && !(veil && ((xi + yi) & 1) != 0) {
                        if c != last_c {
                            last_c = c;
                            let r = lr[(c & 0xff) as usize];
                            let g = lg[((c >> 8) & 0xff) as usize];
                            let b = lb[((c >> 16) & 0xff) as usize];
                            last_out = rgba(r, g, b, 255);
                        }
                        if is_self && wall_in_front {
                            buf[o] = blend_over_alpha(buf[o], last_out, 178);
                        } else if is_self && cam.rex_alpha < 255 {
                            buf[o] = blend_over_alpha(buf[o], last_out, cam.rex_alpha as u32);
                        } else {
                            buf[o] = last_out;
                        }
                    }
                }
                tex_y += tstep_y;
                o += rw;
            }
            if foam_y >= 1 {
                let ly = (ty0 + (foam_y - 1 - y0) as f32 * tstep_y) as i32;
                if ly >= 0 && (ly as usize) < sh && frame.px[ly as usize * sw + tex_x] != 0 {
                    let fy2 = (foam_y + if (x as f32 * 0.7 + w.time * 5.0).sin() > 0.2 {
                        1
                    } else {
                        0
                    }) as usize;
                    if fy2 < RH {
                        buf[fy2 * rw + x] = rgba(0xe4, 0xef, 0xf4, 255);
                        buf[(fy2 - 1) * rw + x] = rgba(0xc0, 0xcf, 0xd8, 255);
                    }
                }
            }
        }
        if t.kind == ThingKind::Dino
            && (t.state == DinoState::Stun || t.parry_t > 0.0)
            && t.state != DinoState::Poof
        {
            draw_dizzy_stars(
                buf,
                zbuf,
                rw,
                screen_x,
                (y0 - 4).max(4),
                size,
                t_y,
                w.time,
                t.parry_t > 0.0,
            );
        }
    }
    RENDER_SCRATCH.with(|cell| cell.borrow_mut().draw_list = draw_list);

    // Cutaway overlay pass for Translucent & Peephole 3rd-person modes.
    if near > 0.0 {
        let is_peephole = p.behind_cam_mode == BehindCamMode::Peephole;
        let cx_win = rw as f32 * 0.5;
        let cy_win = RH as f32 * 0.52;
        let rx_win = rw as f32 * 0.35;
        let ry_win = RH as f32 * 0.46;
        for (x, cut) in cutaway[..rw].iter().enumerate() {
            if cut.alpha <= 0.02 {
                continue;
            }
            let cam_x = 2.0 * x as f32 / rw as f32 - 1.0;
            let rd_x = dir_x + plane_x * cam_x;
            let rd_y = dir_y + plane_y * cam_x;
            let pd = cut.dist.max(0.02);
            let tex_pd = pd.max(0.65);
            let orig_y0 = horizon as i32 - (((ceil_h - eye_h) * RH as f32) / pd).round() as i32;
            let orig_y1 = horizon as i32 + ((eye_h * RH as f32) / pd).round() as i32;
            let mut y0 = orig_y0;
            let mut y1 = orig_y1;
            let mut wall_x = if cut.side == 0 {
                pos_y + tex_pd * rd_y
            } else {
                pos_x + tex_pd * rd_x
            };
            let bank_tex = if cut.tile == 6 {
                art.tex(w.door_tex_key)
            } else if cut.tile == 7 {
                art.tex(w.key_door_tex_key)
            } else {
                art.wall_tex(cut.tile)
            };
            let tw = bank_tex.w;
            let th = bank_tex.h;
            let wm = tw as i32 - 1;
            let tsh = tw.trailing_zeros();

            let full_height = bank_tex.full_height;
            if full_height {
                wall_x /= ceil_h.max(1.0);
            }
            wall_x -= wall_x.floor();
            let mut tex_x = (wall_x * tw as f32) as i32 & wm;
            if cut.side == 0 && rd_x > 0.0 {
                tex_x = wm - tex_x;
            }
            if cut.side == 1 && rd_y < 0.0 {
                tex_x = wm - tex_x;
            }
            if let Some(op) = cut.door_open {
                tex_x = (tex_x + (op * tw as f32) as i32) & wm;
            }
            let tx = tex_x as usize;

            let cut_is_lava = cut.tile == 4;
            let mut sh = if cut_is_lava {
                SHADES - 1
            } else {
                shade_idx(tex_pd, shade_from, sky_lit)
            };
            if !cut_is_lava && cut.side != 0 && sh > 0 {
                sh -= 1;
            }
            let bank = &bank_tex.shades[sh];
            let cut_lava_v = if cut_is_lava { (w.time * 9.0) as i32 } else { 0 };

            let tex_y0 = horizon as i32 - (((ceil_h - eye_h) * RH as f32) / tex_pd).round() as i32;
            let tex_y1 = horizon as i32 + ((eye_h * RH as f32) / tex_pd).round() as i32;
            let tex_line_h = (tex_y1 - tex_y0).max(1) as f32;
            let total_tex = ceil_h * bank_tex.unit_scale;
            let step = if full_height {
                th as f32 / tex_line_h
            } else {
                total_tex / tex_line_h
            };
            let mut tex_pos = (y0 - tex_y0) as f32 * step;
            if y0 < 0 {
                tex_pos += (-y0) as f32 * step;
                y0 = 0;
            }
            if y1 > RH as i32 {
                y1 = RH as i32;
            }
            let a = (cut.alpha * 255.0).round() as u32;
            let edge_a = ((cut.alpha * 1.65).min(0.62) * 255.0).round() as u32;
            let mut o = y0 as usize * rw + x;
            for yi in y0..y1 {
                let ty = sample_wall_ty(bank_tex, tex_pos, total_tex, cut_lava_v);
                let col = bank[(ty << tsh) + tx];
                if is_peephole {
                    let nx = (x as f32 - cx_win) / rx_win;
                    let ny = (yi as f32 - cy_win) / ry_win;
                    let r = (nx * nx + ny * ny).sqrt();
                    let solid = if r >= 1.0 {
                        true
                    } else if r > 0.56 {
                        let u = ((r - 0.56) / 0.44) * cut.alpha;
                        u > BAYER4[(((yi & 3) * 4) + (x as i32 & 3)) as usize]
                    } else {
                        false
                    };
                    if solid {
                        if !full_height && (yi == orig_y0 || yi == orig_y1 - 1) {
                            buf[o] = crate::constants::INK;
                        } else if col != 0 {
                            buf[o] = col;
                        }
                    }
                } else if !full_height && (yi == orig_y0 || yi == orig_y1 - 1) {
                    buf[o] = blend_over_alpha(buf[o], crate::constants::INK, edge_a);
                } else if col != 0 {
                    buf[o] = blend_over_alpha(buf[o], col, a);
                }
                tex_pos += step;
                o += rw;
            }
        }
    }
}

struct DemoActor {
    thing_idx: usize,
    cx: f32,
    cy: f32,
    rx: f32,
    ry: f32,
    speed: f32,
    phase: f32,
    anim_fps: f32,
    fly_base: Option<f32>,
}

/// Live animated 3D attract-mode backdrop for the Press, Title, and submenu screens.
pub struct TitleShowcase {
    world: World,
    dummy_player: Player,
    actors: Vec<DemoActor>,
}

impl TitleShowcase {
    pub fn new(level0: &LevelDef) -> Self {
        let mut rng = Rng::new(0x7171_E001);
        let mut world = build_level(0, level0, &mut rng);
        // Replace default sleepy enemies with a lively scenic cast inside the open meadow.
        world.things.retain(|t| t.kind != ThingKind::Dino);

        let cast: &[(DinoType, f32, f32, f32, f32, f32, f32, f32, Option<f32>)] = &[
            (DinoType::Raptor, 8.0, 11.5, 2.2, 0.85, 0.52, 0.4, 5.5, None),
            (DinoType::Raptor, 10.2, 8.4, 1.05, 0.75, -0.46, 2.1, 5.0, None),
            (DinoType::Trike, 6.4, 12.2, 1.35, 0.6, 0.24, 1.2, 3.2, None),
            (DinoType::Ptero, 8.6, 10.8, 3.1, 2.1, 0.44, 0.0, 6.0, Some(-0.34)),
        ];

        let mut actors = Vec::with_capacity(cast.len());
        for &(dtype, cx, cy, rx, ry, speed, phase, anim_fps, fly_base) in cast {
            let x = cx + phase.cos() * rx;
            let y = cy + phase.sin() * ry;
            let thing_idx = world.things.len();
            world.spawn_dino(dtype, x, y, false, &mut rng);
            if let Some(t) = world.things.get_mut(thing_idx) {
                t.state = DinoState::Chase;
                if let Some(base_v) = fly_base {
                    t.v_off = base_v;
                }
            }
            actors.push(DemoActor {
                thing_idx,
                cx,
                cy,
                rx,
                ry,
                speed,
                phase,
                anim_fps,
                fly_base,
            });
        }

        let mut dummy_player = Player::default();
        dummy_player.x = 8.4;
        dummy_player.y = 8.4;
        dummy_player.ang = 1.48;
        dummy_player.update_basis();

        Self {
            world,
            dummy_player,
            actors,
        }
    }

    pub fn update(&mut self, dt: f32) {
        self.world.time += dt;
        let t_now = self.world.time;

        for t in &mut self.world.things {
            if t.alive && t.kind == ThingKind::Item {
                t.v_off = 0.25 + (t_now * 2.4 + t.bob).sin() * 0.05;
            }
        }

        for a in &self.actors {
            let Some(th) = self.world.things.get_mut(a.thing_idx) else {
                continue;
            };
            let u = t_now * a.speed + a.phase;
            let nx = a.cx + u.cos() * a.rx;
            let ny = a.cy + u.sin() * a.ry;
            let vx = -u.sin() * a.rx * a.speed;
            let vy = u.cos() * a.ry * a.speed;
            th.x = nx;
            th.y = ny;
            th.angle = vy.atan2(vx);
            th.frame = ((t_now * a.anim_fps + a.phase).max(0.0) as usize) % 2;
            if let Some(base_v) = a.fly_base {
                th.v_off = base_v + (t_now * 2.6 + a.phase).sin() * 0.07;
            }
        }
    }

    pub fn render(&mut self, art: &ArtBank, world_buf: &mut [u32; RW * RH], zbuf: &mut [f32; RW]) {
        self.render_sized(art, world_buf, zbuf, RW);
    }

    pub fn render_sized(&mut self, art: &ArtBank, world_buf: &mut [u32], zbuf: &mut [f32], rw: usize) {
        let t = self.world.time;
        let cam_x = 8.5 + (t * 0.22).sin() * 1.1;
        let cam_y = 7.5 + (t * 0.16).cos() * 0.35;
        let ang = 1.54 + (t * 0.15).sin() * 0.65;
        let dir_x = ang.cos();
        let dir_y = ang.sin();
        let cam = Camera {
            x: cam_x,
            y: cam_y,
            dir_x,
            dir_y,
            plane_x: -dir_y * FOV,
            plane_y: dir_x * FOV,
            pitch: 12.0 + (t * 0.32).sin() * 2.5,
            eye_h: 0.58 + (t * 0.85).sin() * 0.02,
            back: 0.0,
            rex_alpha: 0,
            rex: None,
        };
        self.dummy_player.x = cam_x;
        self.dummy_player.y = cam_y;
        self.dummy_player.ang = ang;
        self.dummy_player.update_basis();
        render_world_sized(&self.world, &self.dummy_player, &cam, art, world_buf, zbuf, rw);
    }
}
