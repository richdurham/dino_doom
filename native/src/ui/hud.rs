use std::f32::consts::TAU;

use crate::assets::ArtBank;
use crate::constants::{rgba, DinoType, INK};
use crate::math::{clamp, lerp};
use crate::storage::KeyBindings;
use crate::ui::{Canvas, FontCache, TextAlign, UH};
use crate::world::{AttackKind, DinoState, GameState, ThingKind};

const SCALE: f32 = 2.0; // logical 480x270 coordinates -> 960x540 buffer

const HEART_PIXELS: [&[u8; 13]; 12] = [
    b"..OOO...OOO..",
    b".O###O.O###O.",
    b"O#H###O#####O",
    b"O#H########SO",
    b"O##########SO",
    b"O##########SO",
    b".O########SO.",
    b"..O######SO..",
    b"...O####SO...",
    b"....O##SO....",
    b".....O#O.....",
    b"......O......",
];

fn draw_heart_px(c: &mut Canvas, x: i32, y: i32, fill_amt: f32, pulse: f32) {
    let px = 3i32;
    let empty_outline = rgba(32, 20, 15, 205);
    let boost = (pulse * 40.0).round() as i32;
    let hi_r = (0xff + boost).clamp(0, 255) as u8;
    let hi_g = (0xc2 + boost).clamp(0, 255) as u8;
    let hi_b = (0xc8 + boost).clamp(0, 255) as u8;
    let mn_r = 0xffu8;
    let mn_g = (0x4b + boost).clamp(0, 255) as u8;
    let mn_b = (0x5c + boost).clamp(0, 255) as u8;
    let fill_hi = rgba(hi_r, hi_g, hi_b, 255);
    let fill_main = rgba(mn_r, mn_g, mn_b, 255);
    let fill_sh = rgba(0xc8, 0x28, 0x3e, 255);
    let slot_rim = rgba(0x4a, 0x5c, 0x52, 175);
    let slot_bg = rgba(0x16, 0x26, 0x1e, 175);
    for (row, line) in HEART_PIXELS.iter().enumerate() {
        for (col, &ch) in line.iter().enumerate() {
            if ch == b'.' {
                continue;
            }
            let filled = fill_amt > 0.5 || (fill_amt > 0.0 && col <= 6);
            let color = match ch {
                b'O' => if fill_amt > 0.0 { INK } else { empty_outline },
                b'H' => if filled { fill_hi } else { slot_rim },
                b'S' => if filled { fill_sh } else { slot_bg },
                _ => if filled { fill_main } else { slot_bg },
            };
            c.fill_rect(x + col as i32 * px, y + row as i32 * px, px, px, color);
        }
    }
}

fn draw_fp_claws(c: &mut Canvas, art: &ArtBank, gs: &GameState, rise: f32) {
    let p = &gs.player;
    let dx = (p.bob_phase * 0.5).cos() * 7.0 * p.moving;
    let dy = p.bob_phase.sin() * 5.0 * (0.4 + p.moving) + p.swim * 56.0;
    let ease = 1.0 - (1.0 - clamp(rise, 0.0, 1.0)).powi(2);
    let slide_y = (1.0 - ease) * 260.0;

    let (frame_idx, punch_y, spread_dx) = match p.atk {
        Some(a) => {
            let u = clamp(a.t / a.dur, 0.0, 1.0);
            if a.kind == AttackKind::Claw {
                let idx = if u < 0.18 {
                    1
                } else if u < 0.62 {
                    2
                } else {
                    3
                };
                if idx == 2 {
                    (idx, -14.0, -10.0)
                } else {
                    (idx, 0.0, 0.0)
                }
            } else {
                let close = fp_jaw_close(u);
                (0, close * 76.0, 0.0)
            }
        }
        None => (0, 0.0, 0.0),
    };

    // Preserve exact 16:9 arm proportions on Hor+ ultrawide viewports by splitting left/right arms.
    if let Some(claws) = art.sprites.get("fp_claw") {
        if !claws.is_empty() {
            let frame = &claws[frame_idx % claws.len()];
            let mid = frame.w / 2;
            let half_w = 498i32;
            let ay = (-12.0 + (dy + punch_y).max(-18.0) + slide_y).round() as i32;
            let lx = (-18.0 + dx - spread_dx).round() as i32;
            let rx = c.w as i32 - half_w + 18 + (dx + spread_dx).round() as i32;
            c.blit_sprite_sub_nearest(frame, 0, mid, lx, ay, half_w, 560);
            c.blit_sprite_sub_nearest(frame, mid, frame.w, rx, ay, half_w, 560);
        }
    }
}

/// Snappy comic chomp curve: rapid snap-shut, brief clenched hold, smooth relax.
#[inline]
fn fp_jaw_close(u: f32) -> f32 {
    if u < 0.34 {
        (u / 0.34).max(0.0).powf(0.55)
    } else if u < 0.46 {
        1.0
    } else if u < 0.78 {
        (1.0 - ((u - 0.46) / 0.32)).clamp(0.0, 1.0).powf(1.25)
    } else {
        0.0
    }
}

fn draw_fp_jaws(c: &mut Canvas, art: &ArtBank, gs: &GameState) {
    let bite_close = match gs.player.atk {
        Some(a) if a.kind == AttackKind::Bite => {
            let u = clamp(a.t / a.dur, 0.0, 1.0);
            fp_jaw_close(u)
        }
        _ => 0.0,
    };
    if bite_close > 0.01 {
        let cw = c.w as i32;
        let s = cw as f32 / 960.0;
        let jh = (286.0 * s).round() as i32;
        if let Some(top) = art.sprites.get("fp_jaw_top").and_then(|v| v.first()) {
            let ty = lerp(-jh as f32, (286 - jh) as f32, bite_close).round() as i32;
            c.blit_sprite_nearest(top, 0, ty, cw, jh);
        }
        if let Some(bot) = art.sprites.get("fp_jaw_bot").and_then(|v| v.first()) {
            let by = lerp(540.0, 254.0, bite_close).round() as i32;
            c.blit_sprite_nearest(bot, 0, by, cw, jh);
        }
    }
}

fn draw_edge_vignette(c: &mut Canvas, r: u8, g: u8, b: u8, edge_a: u8, center_a: u8) {
    let cw = c.w as i32;
    let ch = UH as i32;
    if center_a > 0 {
        c.fill_rect(0, 0, cw, ch, rgba(r, g, b, center_a));
    }
    if edge_a == 0 {
        return;
    }
    let band = 40i32;
    c.fill_gradient_v(0, 0, cw, band, rgba(r, g, b, edge_a), rgba(r, g, b, 0));
    c.fill_gradient_v(0, ch - band, cw, band, rgba(r, g, b, 0), rgba(r, g, b, edge_a));
    let strips = 10i32;
    let sw = 4i32;
    for i in 0..strips {
        let t = 1.0 - i as f32 / strips as f32;
        let a = (edge_a as f32 * t) as u8;
        if a > 0 {
            c.fill_rect(i * sw, 0, sw, ch, rgba(r, g, b, a));
            c.fill_rect(cw - (i + 1) * sw, 0, sw, ch, rgba(r, g, b, a));
        }
    }
}

fn draw_minimap(c: &mut Canvas, fonts: &mut FontCache, gs: &GameState) {
    let Some(ref w) = gs.world else {
        return;
    };
    let gw = w.width;
    let gh = w.height;
    let cs = (140.0 / gw.max(gh).max(1) as f32).clamp(3.5, 6.0);
    let size_w = (gw as f32 * cs).round() as i32;
    let size_h = (gh as f32 * cs).round() as i32;
    let ox = c.w as i32 - size_w - 18;
    let oy = 16i32;

    c.fill_pixel_panel(
        ox - 8,
        oy - 8,
        size_w + 16,
        size_h + 16,
        rgba(13, 31, 24, 210),
        rgba(59, 99, 74, 220),
        rgba(8, 20, 14, 240),
        INK,
    );
    // Subtle inner rim
    c.stroke_rect(ox - 2, oy - 2, size_w + 4, size_h + 4, 1, rgba(216, 204, 176, 95));

    for y in 0..gh {
        for x in 0..gw {
            if w.seen[y * gw + x] == 0 {
                continue;
            }
            let t = w.tiles[y * gw + x];
            let fidx = w.floor_tex[y * gw + x];
            let col = if t == 0 {
                match fidx {
                    7 => rgba(0x2f, 0x5f, 0xa8, 255), // deep water
                    1 => rgba(0x4f, 0x9c, 0xb4, 255), // shallow water
                    5 => rgba(0x6e, 0x56, 0x38, 255), // mud
                    4 => rgba(0x88, 0x58, 0x34, 255), // wood
                    3 => rgba(0x8a, 0x82, 0x73, 255), // stone tile
                    2 => rgba(0x56, 0x45, 0x3f, 255), // ash
                    6 => rgba(0x5a, 0x71, 0x90, 255), // iron plate
                    _ => rgba(0x6f, 0x9c, 0x7d, 255), // grass
                }
            } else if t == 6 || t == 7 {
                rgba(0xe0, 0xa4, 0x4a, 255)
            } else {
                rgba(0x2e, 0x4a, 0x38, 255)
            };
            c.fill_rect(
                ox + (x as f32 * cs) as i32,
                oy + (y as f32 * cs) as i32,
                cs.ceil() as i32,
                cs.ceil() as i32,
                col,
            );
        }
    }

    for t in &w.things {
        if !t.alive {
            continue;
        }
        let tx = t.x as usize;
        let ty = t.y as usize;
        if tx >= gw || ty >= gh || w.seen[ty * gw + tx] == 0 {
            continue;
        }
        let col = if t.kind == ThingKind::Dino && t.state != DinoState::Poof {
            t.dino_def().map(|d| d.dot_color).unwrap_or(rgba(0xff, 0x6b, 0x5a, 255))
        } else if t.kind == ThingKind::Exit {
            rgba(0x7d, 0xe0, 0x8a, 255)
        } else if t.kind == ThingKind::Item {
            match t.item_type {
                Some(crate::constants::ItemType::Key) => rgba(0xff, 0xf3, 0xc4, 255),
                Some(crate::constants::ItemType::Egg) => rgba(0xff, 0xd2, 0x3f, 255),
                _ => continue,
            }
        } else {
            continue;
        };
        c.fill_rect(
            ox + (t.x * cs - 2.6) as i32,
            oy + (t.y * cs - 2.6) as i32,
            5,
            5,
            col,
        );
    }

    let px = ox as f32 + gs.player.x * cs;
    let py = oy as f32 + gs.player.y * cs;
    let dx = gs.player.dir_x;
    let dy = gs.player.dir_y;
    c.fill_triangle(
        (px + dx * 9.0, py + dy * 9.0),
        (px - dx * 5.0 - dy * 5.0, py - dy * 5.0 + dx * 5.0),
        (px - dx * 5.0 + dy * 5.0, py - dy * 5.0 - dx * 5.0),
        rgba(255, 255, 255, 255),
    );

    // Compact corner compass marker
    c.draw_text_outlined(
        fonts,
        "N",
        ox as f32 + size_w as f32 * 0.5,
        (oy - 6) as f32,
        11,
        rgba(0xff, 0xd2, 0x3f, 220),
        INK,
        1,
        TextAlign::Center,
        1.0,
    );
}

pub fn draw_hud(c: &mut Canvas, fonts: &mut FontCache, art: &ArtBank, gs: &GameState) {
    let Some(ref w) = gs.world else {
        return;
    };

    let fp_now = crate::render::is_first_person_effective(&gs.player, w);
    // Draw 1st-person claws behind HUD counters/labels so vitals and ticker stay legible.
    if gs.player.fp_arms > 0.01 {
        draw_fp_claws(c, art, gs, gs.player.fp_arms);
    }

    let cw = c.w as i32;
    let cx = cw as f32 * 0.5;
    let upg = gs.upgrade_fx;
    let upg_env = upg.map(|fx| {
        let fade_in = clamp(fx.t / 0.12, 0.0, 1.0);
        let fade_out = clamp((fx.dur - fx.t) / 0.30, 0.0, 1.0);
        fade_in * fade_out
    }).unwrap_or(0.0);
    // Soft dark spotlight veil behind vitals during Heart/Star Container celebration
    if upg_env > 0.01 {
        c.fill_rect(0, 0, cw, UH as i32, rgba(8, 18, 14, (150.0 * upg_env) as u8));
    }

    // Soft edge scrims
    c.fill_gradient_v(0, 0, cw, 92, rgba(10, 22, 17, 108), rgba(10, 22, 17, 0));
    c.fill_gradient_v(0, 460, cw, 80, rgba(10, 22, 17, 0), rgba(10, 22, 17, 92));

    // Safe-zone offset: leaves y=0..64 clear for mobile landscape top utility buttons (II / View / Exit).
    let vy = if gs.touch_on { 62 } else { 16 };

    // Row 1: Pixel-retro heart containers (full / half / empty) with low-HP heartbeat pulse
    let per = 20.0f32;
    let hearts = (gs.player.max_hp / per).round().clamp(1.0, 6.0) as i32;
    let low_hp = gs.player.hp > 0.0 && gs.player.hp <= per * 1.5;
    let pulse = if low_hp {
        0.5 + 0.5 * (w.time * 9.0).sin()
    } else {
        0.0
    };
    for i in 0..hearts {
        let fill_amt = clamp((gs.player.hp - i as f32 * per) / per, 0.0, 1.0);
        let hp_pulse = if fill_amt > 0.0 { pulse } else { 0.0 };
        let hx = 20 + i * 42;
        if let Some(fx) = upg {
            if fx.kind == crate::world::UpgradeKind::Heart && i == fx.slot_idx {
                let hcx = hx as f32 + 19.5;
                let hcy = vy as f32 + 18.0;
                let ring_t = clamp(fx.t / 0.85, 0.0, 1.0);
                let pop = 0.5 + 0.5 * (fx.t * 14.0).sin();
                let glow_r = 24.0 + 10.0 * pop;
                c.stroke_ellipse(hcx, hcy, glow_r, glow_r, 5.0, rgba(255, 110, 130, 255), upg_env * 0.55);
                c.stroke_ellipse(
                    hcx,
                    hcy,
                    18.0 + ring_t * 36.0,
                    18.0 + ring_t * 36.0,
                    3.0,
                    rgba(255, 224, 120, 255),
                    (1.0 - ring_t) * 0.9,
                );
                for k in 0..4 {
                    let ang = fx.t * 5.2 + k as f32 * (TAU * 0.25);
                    let ox = (hcx + ang.cos() * 24.0).round() as i32;
                    let oy = (hcy + ang.sin() * 24.0).round() as i32;
                    c.fill_rect(ox - 2, oy - 2, 5, 5, rgba(255, 244, 170, (240.0 * upg_env) as u8));
                }
                let lift = (-(fx.t * 9.0).sin().abs() * 5.0 * clamp(1.0 - fx.t / fx.dur, 0.0, 1.0)).round() as i32;
                draw_heart_px(c, hx, vy + lift, fill_amt, (0.45 + 0.55 * pop) * upg_env);
                continue;
            }
        }
        draw_heart_px(c, hx, vy, fill_amt, hp_pulse);
    }

    // Row 2: Eggs + Key
    if let Some(egg) = art.icons.get("egg") {
        c.blit_icon(egg, 20, vy + 42, 38, 38, 1.0);
    }
    c.draw_text_arcade(
        fonts,
        &format!("{}/{}", w.eggs, w.eggs_total),
        64.0,
        (vy + 61) as f32,
        22,
        rgba(0xff, 0xff, 0xff, 255),
        rgba(0xff, 0xf6, 0xd8, 255),
        rgba(0xe0, 0xcf, 0xb0, 255),
        INK,
        TextAlign::Left,
        1.0,
    );
    if gs.player.keys > 0 {
        if let Some(key) = art.icons.get("key") {
            c.blit_icon(key, 152, vy + 40, 40, 40, 1.0);
        }
    }

    // Row 3: Clear PTS Score readout
    c.draw_text_outlined(
        fonts,
        "PTS",
        22.0,
        (vy + 98) as f32,
        16,
        rgba(0xd8, 0xc8, 0x98, 255),
        INK,
        2,
        TextAlign::Left,
        1.0,
    );
    c.draw_text_arcade(
        fonts,
        &gs.total_score.to_string(),
        76.0,
        (vy + 98) as f32,
        22,
        rgba(0xff, 0xf5, 0xb8, 255),
        rgba(0xff, 0xd2, 0x3f, 255),
        rgba(0xe6, 0x9a, 0x1c, 255),
        INK,
        TextAlign::Left,
        1.0,
    );

    // Row 4: Roar charges grouped cleanly with vitals (zero clash with 1P claws or touch pad)
    let roar_label = if gs.touch_on {
        "ROAR".to_string()
    } else if gs.pad_on {
        "ROAR (Y)".to_string()
    } else {
        format!("ROAR ({})", KeyBindings::display_key(&gs.set.keys.roar))
    };
    let lw = fonts.measure(&roar_label, 15).ceil() as i32;
    c.draw_text_outlined(
        fonts,
        &roar_label,
        22.0,
        (vy + 128) as f32,
        15,
        rgba(0xff, 0xf6, 0xd8, 255),
        INK,
        2,
        TextAlign::Left,
        1.0,
    );
    if let Some(star) = art.icons.get("star") {
        let stars_w = gs.player.max_roars * 30;
        let (sx0, sy0) = if 22 + lw + 10 + stars_w <= 290 {
            (22 + lw + 10, vy + 114)
        } else {
            (20, vy + 142)
        };
        for i in 0..gs.player.max_roars {
            let sx = sx0 + i * 30;
            if let Some(fx) = upg {
                if fx.kind == crate::world::UpgradeKind::Star && i == fx.slot_idx {
                    let scx = sx as f32 + 14.0;
                    let scy = sy0 as f32 + 14.0;
                    let ring_t = clamp(fx.t / 0.85, 0.0, 1.0);
                    let pop = 0.5 + 0.5 * (fx.t * 14.0).sin();
                    let u_pop = clamp(fx.t / 0.24, 0.0, 1.0);
                    let scale = if u_pop < 1.0 {
                        1.48 - 0.48 * (1.0 - (1.0 - u_pop).powi(3))
                    } else {
                        1.0 + 0.12 * pop * upg_env
                    };
                    let sz = (28.0 * scale).round() as i32;
                    let off = (sz - 28) / 2;
                    c.stroke_ellipse(scx, scy, 20.0 + 8.0 * pop, 20.0 + 8.0 * pop, 5.0, rgba(255, 224, 96, 255), upg_env * 0.65);
                    c.stroke_ellipse(
                        scx,
                        scy,
                        16.0 + ring_t * 36.0,
                        16.0 + ring_t * 36.0,
                        3.0,
                        rgba(255, 250, 190, 255),
                        (1.0 - ring_t) * 0.9,
                    );
                    for k in 0..4 {
                        let ang = fx.t * 5.6 + k as f32 * (TAU * 0.25);
                        let ox = (scx + ang.cos() * 23.0).round() as i32;
                        let oy = (scy + ang.sin() * 23.0).round() as i32;
                        c.fill_rect(ox - 2, oy - 2, 5, 5, rgba(255, 244, 170, (240.0 * upg_env) as u8));
                    }
                    c.blit_icon(star, sx - off, sy0 - off, sz as usize, sz as usize, 1.0);
                    continue;
                }
            }
            if i < gs.player.roars {
                c.blit_icon(star, sx, sy0, 28, 28, 1.0);
            } else if i == gs.player.roars && gs.player.roar_meter > 0.01 {
                c.blit_icon_meter(star, sx, sy0, 28, 28, gs.player.roar_meter, 0.24);
            } else {
                c.blit_icon(star, sx, sy0, 28, 28, 0.24);
            }
        }
    }

    // Desktop bottom control hint (centered, gently fades out after 8.5s of play)
    if !gs.touch_on && w.time < 11.5 {
        let fade = if w.time > 8.5 {
            clamp((11.5 - w.time) / 3.0, 0.0, 1.0)
        } else {
            1.0
        };
        let hint = if gs.pad_on {
            "RT/X Claw  •  LT/A Bite  •  Y Roar  •  L3 View  •  Start Pause".to_string()
        } else {
            format!(
                "LMB/{} Claw  •  RMB/{} Bite  •  {} View  •  Esc Pause",
                KeyBindings::display_key(&gs.set.keys.claw),
                KeyBindings::display_key(&gs.set.keys.bite),
                KeyBindings::display_key(&gs.set.keys.toggle_view),
            )
        };
        let hw = fonts.measure(&hint, 13).ceil() as i32 + 24;
        let hx = (cx as i32 - hw / 2).max(12);
        let bg_a = (150.0 * fade) as u8;
        if bg_a > 4 {
            c.fill_rect(hx, 508, hw, 22, rgba(10, 22, 17, bg_a));
        }
        c.draw_text_outlined(
            fonts,
            &hint,
            cx,
            519.0,
            13,
            rgba(247, 240, 221, 235),
            INK,
            1,
            TextAlign::Center,
            fade,
        );
    }

    // Floor name (arcade outline reads cleanly over bright sky)
    c.draw_text_arcade(
        fonts,
        &w.def.name,
        cx,
        21.0,
        22,
        rgba(0xff, 0xff, 0xff, 255),
        rgba(0xf7, 0xf0, 0xdd, 255),
        rgba(0xc9, 0xd8, 0xcc, 255),
        INK,
        TextAlign::Center,
        1.0,
    );

    // Boss health bar (beveled frame + quarter ticks + overheat badge)
    let has_boss = w.active_boss_idx().is_some();
    if let Some(bi) = w.active_boss_idx() {
        let boss = &w.things[bi];
        let bw = 340i32;
        let bh = 18i32;
        let bx = cx as i32 - bw / 2;
        let by = 40i32;
        let f = clamp(boss.hp / boss.max_hp.max(1.0), 0.0, 1.0);
        c.fill_pixel_bevel_rect(
            bx - 4,
            by - 4,
            bw + 8,
            bh + 8,
            rgba(12, 24, 18, 230),
            rgba(59, 99, 74, 210),
            rgba(8, 16, 12, 245),
            INK,
        );
        let fill_w = (bw as f32 * f) as i32;
        if fill_w > 0 {
            let (hi, mid, lo) = if boss.overheat {
                (
                    rgba(0xff, 0xd4, 0x70, 255),
                    rgba(0xff, 0x8a, 0x1f, 255),
                    rgba(0xb8, 0x45, 0x0c, 255),
                )
            } else {
                (
                    rgba(0xff, 0x9e, 0xa8, 255),
                    rgba(0xff, 0x5d, 0x6c, 255),
                    rgba(0xb8, 0x28, 0x3b, 255),
                )
            };
            c.fill_rect(bx, by, fill_w, 4, hi);
            c.fill_rect(bx, by + 4, fill_w, bh - 8, mid);
            c.fill_rect(bx, by + bh - 4, fill_w, 4, lo);
        }
        // Subtle quarter tick notches
        for q in 1..4 {
            let tx = bx + (bw * q) / 4;
            c.fill_rect(tx, by, 2, bh, rgba(16, 10, 8, 130));
        }
        if let Some(def) = boss.dino_def() {
            let plate_txt = if boss.overheat {
                if boss.dino_type == Some(DinoType::King) {
                    format!("{} • ENRAGED!", def.name)
                } else {
                    format!("{} • OVERHEAT!", def.name)
                }
            } else {
                def.name.to_string()
            };
            let pw = fonts.measure(&plate_txt, 16).ceil() as i32 + 24;
            let px = cx as i32 - pw / 2;
            c.fill_rect(px, by + 22, pw, 20, rgba(12, 24, 18, 200));
            c.stroke_rect(px, by + 22, pw, 20, 1, rgba(255, 140, 120, 110));
            c.draw_text_arcade(
                fonts,
                &plate_txt,
                cx,
                (by + 32) as f32,
                16,
                rgba(0xff, 0xf0, 0xe6, 255),
                if boss.overheat {
                    rgba(0xff, 0xb8, 0x4d, 255)
                } else {
                    rgba(0xff, 0x9b, 0x8a, 255)
                },
                if boss.overheat {
                    rgba(0xd9, 0x5d, 0x16, 255)
                } else {
                    rgba(0xe0, 0x4f, 0x5f, 255)
                },
                INK,
                TextAlign::Center,
                1.0,
            );
        }
    }

    // Persistent compact Goal pill (always visible at top center, updates live)
    let (goal_txt, goal_ready) = w.objective_text(gs.player.keys);
    let goal_y: f32 = if has_boss { 94.0 } else { 44.0 };
    let max_goal_w = (cw - 440).max(200);
    let goal_tw = fonts.measure(&goal_txt, 13).ceil() as i32;
    let goal_pw = (goal_tw + 20).min(max_goal_w);
    let goal_px = cx as i32 - goal_pw / 2;
    let goal_py = goal_y.round() as i32 - 10;
    let goal_border = if goal_ready {
        rgba(142, 228, 120, 125)
    } else {
        rgba(255, 210, 63, 110)
    };
    let goal_fg = if goal_ready {
        rgba(0x9e, 0xe8, 0x7a, 255)
    } else {
        rgba(0xff, 0xd8, 0x6b, 255)
    };
    c.fill_rect(goal_px, goal_py, goal_pw, 20, rgba(10, 22, 17, 150));
    c.stroke_rect(goal_px, goal_py, goal_pw, 20, 1, goal_border);
    let goal_draw_sz = if goal_tw + 20 > max_goal_w { 11 } else { 13 };
    c.draw_text_outlined(
        fonts,
        &goal_txt,
        cx,
        goal_y,
        goal_draw_sz,
        goal_fg,
        INK,
        1,
        TextAlign::Center,
        1.0,
    );

    draw_minimap(c, fonts, gs);

    // Non-blocking upper-center event ticker (max 2 messages, below floor name / boss bar / goal pill)
    let ticker_base_y = if has_boss { 122.0 } else { 72.0 };
    for (i, m) in gs.msgs.iter().rev().take(2).enumerate() {
        let fade = clamp((m.life - m.t) * 2.5, 0.0, 1.0) * clamp(m.t * 6.0, 0.0, 1.0);
        if fade <= 0.02 {
            continue;
        }
        let y = ticker_base_y + i as f32 * 30.0;
        let sz = if m.big { 18 } else { 15 };
        let max_pill_w = (cw - 440).max(220);
        let tw = fonts.measure(&m.text, sz).ceil() as i32;
        let pw = (tw + 26).min(max_pill_w);
        let px = cx as i32 - pw / 2;
        let py = y.round() as i32 - 13;
        c.fill_pixel_panel(
            px,
            py,
            pw,
            26,
            rgba(12, 26, 20, (205.0 * fade) as u8),
            rgba(59, 99, 74, (190.0 * fade) as u8),
            rgba(8, 18, 13, (220.0 * fade) as u8),
            rgba(32, 20, 15, (235.0 * fade) as u8),
        );
        // Clip text cleanly by dropping down to 13px if a long sentence would overflow max_pill_w.
        let draw_sz = if tw + 26 > max_pill_w { 13 } else { sz };
        if m.big {
            c.draw_text_arcade(
                fonts,
                &m.text,
                cx,
                y,
                draw_sz,
                rgba(0xff, 0xf5, 0xb8, 255),
                rgba(0xff, 0xd2, 0x3f, 255),
                rgba(0xe6, 0x9a, 0x1c, 255),
                INK,
                TextAlign::Center,
                fade,
            );
        } else {
            c.draw_text_outlined(
                fonts,
                &m.text,
                cx,
                y,
                draw_sz,
                rgba(0xf7, 0xf0, 0xdd, 255),
                INK,
                1,
                TextAlign::Center,
                fade,
            );
        }
    }

    // 1st-person chomping jaws slam over the viewport for maximum comic bite impact.
    if fp_now || gs.player.fp_arms > 0.25 {
        draw_fp_jaws(c, art, gs);
    }

    // Tactile edge vignettes instead of blinding solid screen washes
    if gs.hit_fx > 0.0 {
        draw_edge_vignette(
            c,
            255,
            52,
            52,
            (gs.hit_fx * 155.0).clamp(0.0, 255.0) as u8,
            (gs.hit_fx * 28.0).clamp(0.0, 255.0) as u8,
        );
    }
    if gs.heal_fx > 0.0 {
        draw_edge_vignette(
            c,
            110,
            255,
            148,
            (gs.heal_fx * 115.0).clamp(0.0, 255.0) as u8,
            (gs.heal_fx * 20.0).clamp(0.0, 255.0) as u8,
        );
    }
    if gs.impact_fx > 0.0 {
        draw_edge_vignette(
            c,
            255,
            210,
            63,
            (gs.impact_fx * 115.0).clamp(0.0, 255.0) as u8,
            (gs.impact_fx * 18.0).clamp(0.0, 255.0) as u8,
        );
    }
    if gs.roar_fx > 0.0 {
        for k in 0..3 {
            let rx = (1.0 - gs.roar_fx) * (340.0 + k as f32 * 60.0) * SCALE;
            let ry = (1.0 - gs.roar_fx) * (200.0 + k as f32 * 40.0) * SCALE;
            c.stroke_ellipse(
                cx,
                270.0,
                rx,
                ry,
                (9 - k * 2) as f32 * SCALE,
                rgba(0xff, 0xe0, 0x66, 255),
                (gs.roar_fx * 0.8).clamp(0.0, 1.0),
            );
        }
    }
    if gs.player.inv_t > 0.45 {
        let a = ((gs.player.inv_t - 0.45) * 0.22 * 255.0).clamp(0.0, 255.0) as u8;
        c.fill_rect(0, 0, cw, UH as i32, rgba(255, 255, 255, a));
    }

    // Celebratory upgrade callout banner during Heart/Star Container freeze
    if let Some(fx) = upg {
        let (title, sub, hi, mid, lo) = match fx.kind {
            crate::world::UpgradeKind::Heart => (
                "+1 MAX HEART!",
                "Vitality expanded!",
                rgba(0xff, 0xd8, 0xdc, 255),
                rgba(0xff, 0x62, 0x73, 255),
                rgba(0xc8, 0x28, 0x3e, 255),
            ),
            crate::world::UpgradeKind::Star => (
                "+1 MAX ROAR!",
                "Roar capacity expanded!",
                rgba(0xff, 0xf6, 0xbf, 255),
                rgba(0xff, 0xd2, 0x3f, 255),
                rgba(0xe0, 0x90, 0x16, 255),
            ),
        };
        let pw = 340i32;
        let ph = 78i32;
        let px = cx as i32 - pw / 2;
        let py = 216i32;
        c.fill_pixel_panel(
            px,
            py,
            pw,
            ph,
            rgba(12, 26, 20, (235.0 * upg_env) as u8),
            rgba(255, 210, 63, (230.0 * upg_env) as u8),
            rgba(8, 18, 13, (245.0 * upg_env) as u8),
            rgba(32, 20, 15, (255.0 * upg_env) as u8),
        );
        c.draw_text_arcade(
            fonts,
            title,
            cx,
            (py + 30) as f32,
            26,
            hi,
            mid,
            lo,
            INK,
            TextAlign::Center,
            upg_env,
        );
        c.draw_text_outlined(
            fonts,
            sub,
            cx,
            (py + 58) as f32,
            15,
            rgba(0xf7, 0xf0, 0xdd, 255),
            INK,
            1,
            TextAlign::Center,
            upg_env,
        );
    }
}
