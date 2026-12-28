use std::f32::consts::TAU;

use crate::assets::ArtBank;
use crate::constants::{rgba, DEEP, INK, MH, MW, SHALLOW};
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

fn draw_heart_px(c: &mut Canvas, x: i32, y: i32, fill_amt: f32) {
    let px = 3i32;
    let empty_outline = rgba(32, 20, 15, 205);
    let fill_hi = rgba(0xff, 0xc2, 0xc8, 255);
    let fill_main = rgba(0xff, 0x4b, 0x5c, 255);
    let fill_sh = rgba(0xc8, 0x28, 0x3e, 255);
    let slot_rim = rgba(0x4a, 0x5c, 0x52, 165);
    let slot_bg = rgba(0x16, 0x26, 0x1e, 165);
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

fn draw_fp_claws(c: &mut Canvas, art: &ArtBank, gs: &GameState) {
    let p = &gs.player;
    let dx = (p.bob_phase * 0.5).cos() * 7.0 * p.moving;
    let dy = p.bob_phase.sin() * 5.0 * (0.4 + p.moving) + p.swim * 56.0;

    let (frame_idx, punch_y) = match p.atk {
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
                (idx, if idx == 2 { -6.0 } else { 0.0 })
            } else {
                let close = (clamp(u / 0.62, 0.0, 1.0) * std::f32::consts::PI).sin();
                (0, close * 76.0)
            }
        }
        None => (0, 0.0),
    };

    if let Some(claws) = art.sprites.get("fp_claw") {
        let frame = &claws[frame_idx % claws.len()];
        let ax = (-18.0 + dx).round() as i32;
        let ay = (-12.0 + (dy + punch_y).max(-8.0)).round() as i32;
        // Slightly oversized so left, right, and bottom edges stay flush while bobbing/swimming.
        c.blit_sprite_nearest(frame, ax, ay, c.w as i32 + 36, 560);
    }
}

fn draw_fp_jaws(c: &mut Canvas, art: &ArtBank, gs: &GameState) {
    let bite_close = match gs.player.atk {
        Some(a) if a.kind == AttackKind::Bite => {
            let u = clamp(a.t / a.dur, 0.0, 1.0);
            (clamp(u / 0.62, 0.0, 1.0) * std::f32::consts::PI).sin()
        }
        _ => 0.0,
    };
    if bite_close > 0.01 {
        let cw = c.w as i32;
        if let Some(top) = art.sprites.get("fp_jaw_top").and_then(|v| v.first()) {
            let ty = lerp(-286.0, 0.0, bite_close).round() as i32;
            c.blit_sprite_nearest(top, 0, ty, cw, 286);
        }
        if let Some(bot) = art.sprites.get("fp_jaw_bot").and_then(|v| v.first()) {
            let by = lerp(540.0, 254.0, bite_close).round() as i32;
            c.blit_sprite_nearest(bot, 0, by, cw, 286);
        }
    }
}

fn draw_minimap(c: &mut Canvas, gs: &GameState) {
    let Some(ref w) = gs.world else {
        return;
    };
    let cs = 6.4f32; // 3.2 * 2
    let size = (MW as f32 * cs) as i32;
    let ox = c.w as i32 - size - 18;
    let oy = 18i32;

    c.fill_rect(ox - 10, oy - 10, size + 20, size + 20, rgba(13, 31, 24, 184));
    c.stroke_rect(ox - 10, oy - 10, size + 20, size + 20, 2, rgba(240, 230, 205, 140));

    for y in 0..MH {
        for x in 0..MW {
            if w.seen[y * MW + x] == 0 {
                continue;
            }
            let t = w.tiles[y * MW + x];
            let wet = if w.mixed_floor { w.depth[y * MW + x] } else { 0 };
            let col = if t == 0 {
                if wet == DEEP {
                    rgba(0x2f, 0x5f, 0xa8, 255)
                } else if wet == SHALLOW {
                    rgba(0x4f, 0x9c, 0xb4, 255)
                } else {
                    rgba(0x6f, 0x9c, 0x7d, 255)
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
        if tx >= MW || ty >= MH || w.seen[ty * MW + tx] == 0 {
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
            ox + (t.x * cs - 2.8) as i32,
            oy + (t.y * cs - 2.8) as i32,
            6,
            6,
            col,
        );
    }

    let px = ox as f32 + gs.player.x * cs;
    let py = oy as f32 + gs.player.y * cs;
    let dx = gs.player.dir_x;
    let dy = gs.player.dir_y;
    c.fill_triangle(
        (px + dx * 10.0, py + dy * 10.0),
        (px - dx * 6.0 - dy * 6.0, py - dy * 6.0 + dx * 6.0),
        (px - dx * 6.0 + dy * 6.0, py - dy * 6.0 - dx * 6.0),
        rgba(255, 255, 255, 255),
    );
}

pub fn draw_hud(c: &mut Canvas, fonts: &mut FontCache, art: &ArtBank, gs: &GameState) {
    let Some(ref w) = gs.world else {
        return;
    };

    // Draw 1st-person claws behind HUD counters/labels so "Roar (R)" and stars stay legible.
    if gs.player.view < 0.4 {
        draw_fp_claws(c, art, gs);
    }

    let cw = c.w as i32;
    let cx = cw as f32 * 0.5;
    // Scrims
    c.fill_gradient_v(0, 0, cw, 92, rgba(10, 22, 17, 108), rgba(10, 22, 17, 0));
    c.fill_gradient_v(0, 420, cw, 120, rgba(10, 22, 17, 0), rgba(10, 22, 17, 115));

    // Pixel-retro heart containers (full / half / empty)
    let hearts = 5;
    let per = gs.player.max_hp / hearts as f32;
    for i in 0..hearts {
        let fill_amt = clamp((gs.player.hp - i as f32 * per) / per, 0.0, 1.0);
        draw_heart_px(c, 24 + i * 46, 20, fill_amt);
    }

    // Eggs, Key, Score
    if let Some(egg) = art.icons.get("egg") {
        c.blit_icon(egg, 24, 80, 48, 48, 1.0);
    }
    c.draw_text_arcade(
        fonts,
        &format!("{}/{}", w.eggs, w.eggs_total),
        78.0,
        106.0,
        30,
        rgba(0xff, 0xff, 0xff, 255),
        rgba(0xff, 0xf6, 0xd8, 255),
        rgba(0xe0, 0xcf, 0xb0, 255),
        INK,
        TextAlign::Left,
        1.0,
    );
    if gs.player.keys > 0 {
        if let Some(key) = art.icons.get("key") {
            c.blit_icon(key, 178, 76, 52, 52, 1.0);
        }
    }
    c.draw_text_arcade(
        fonts,
        &gs.total_score.to_string(),
        26.0,
        156.0,
        30,
        rgba(0xff, 0xf5, 0xb8, 255),
        rgba(0xff, 0xd2, 0x3f, 255),
        rgba(0xe6, 0x9a, 0x1c, 255),
        INK,
        TextAlign::Left,
        1.0,
    );

    // Roar charges
    let roar_x = (cx as i32 + 120).min(cw - 200);
    if let Some(star) = art.icons.get("star") {
        for i in 0..gs.player.max_roars {
            let a = if i < gs.player.roars { 1.0 } else { 0.22 };
            c.blit_icon(star, roar_x + i * 52, 480, 48, 48, a);
        }
    }
    let roar_label = if gs.touch_on {
        "Roar".to_string()
    } else if gs.pad_on {
        "Roar (Y)".to_string()
    } else {
        format!("Roar ({})", KeyBindings::display_key(&gs.set.keys.roar))
    };
    c.draw_text_outlined(
        fonts,
        &roar_label,
        roar_x as f32,
        466.0,
        20,
        rgba(0xff, 0xf6, 0xd8, 255),
        INK,
        2,
        TextAlign::Left,
        1.0,
    );

    if !gs.touch_on {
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
        c.draw_text_outlined(
            fonts,
            &hint,
            cx - 85.0,
            522.0,
            13,
            rgba(247, 240, 221, 225),
            INK,
            1,
            TextAlign::Center,
            1.0,
        );
    }

    // Floor name (arcade outline reads cleanly over bright sky)
    c.draw_text_arcade(
        fonts,
        &w.def.name,
        cx,
        30.0,
        22,
        rgba(0xff, 0xff, 0xff, 255),
        rgba(0xf7, 0xf0, 0xdd, 255),
        rgba(0xc9, 0xd8, 0xcc, 255),
        INK,
        TextAlign::Center,
        1.0,
    );

    // Boss health bar
    if let Some(bi) = w.active_boss_idx() {
        let boss = &w.things[bi];
        let bw = 340i32;
        let bx = cx as i32 - bw / 2;
        let by = 54i32;
        let f = clamp(boss.hp / boss.max_hp.max(1.0), 0.0, 1.0);
        c.fill_rect(bx - 4, by - 4, bw + 8, 20, rgba(10, 22, 17, 184));
        let bar_col = if boss.overheat {
            rgba(0xff, 0x8a, 0x1f, 255)
        } else {
            rgba(0xff, 0x5d, 0x6c, 255)
        };
        c.fill_rect(bx, by, (bw as f32 * f) as i32, 12, bar_col);
        if let Some(def) = boss.dino_def() {
            c.draw_text_arcade(
                fonts,
                def.name,
                cx,
                (by + 34) as f32,
                20,
                rgba(0xff, 0xf0, 0xe6, 255),
                rgba(0xff, 0x9b, 0x8a, 255),
                rgba(0xe0, 0x4f, 0x5f, 255),
                INK,
                TextAlign::Center,
                1.0,
            );
        }
    }

    draw_minimap(c, gs);

    // Fading messages
    for (i, m) in gs.msgs.iter().enumerate() {
        let fade = clamp((m.life - m.t) * 2.5, 0.0, 1.0) * clamp(m.t * 6.0, 0.0, 1.0);
        let y = (if gs.player.view > 0.5 { 96.0 } else { 208.0 } - i as f32 * 18.0) * SCALE;
        let sz = if m.big { 34 } else { 26 };
        if m.big {
            c.draw_text_arcade(
                fonts,
                &m.text,
                cx,
                y,
                sz,
                rgba(0xff, 0xf5, 0xb8, 255),
                rgba(0xff, 0xd2, 0x3f, 255),
                rgba(0xe6, 0x9a, 0x1c, 255),
                INK,
                TextAlign::Center,
                fade,
            );
        } else {
            c.draw_text_arcade(
                fonts,
                &m.text,
                cx,
                y,
                sz,
                rgba(0xff, 0xff, 0xff, 255),
                rgba(0xf7, 0xf0, 0xdd, 255),
                rgba(0xd4, 0xc8, 0xaf, 255),
                INK,
                TextAlign::Center,
                fade,
            );
        }
    }

    // 1st-person chomping jaws slam over the viewport for maximum comic bite impact.
    if gs.player.view < 0.4 {
        draw_fp_jaws(c, art, gs);
    }

    // Full-screen tints
    if gs.hit_fx > 0.0 {
        c.fill_rect(0, 0, cw, UH as i32, rgba(255, 60, 60, (gs.hit_fx * 82.0).clamp(0.0, 255.0) as u8));
    }
    if gs.heal_fx > 0.0 {
        c.fill_rect(0, 0, cw, UH as i32, rgba(120, 255, 150, (gs.heal_fx * 51.0).clamp(0.0, 255.0) as u8));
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
        let a = ((gs.player.inv_t - 0.45) * 0.3 * 255.0).clamp(0.0, 255.0) as u8;
        c.fill_rect(0, 0, cw, UH as i32, rgba(255, 255, 255, a));
    }
    let _ = TAU;
}
