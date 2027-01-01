use std::f32::consts::{PI, TAU};

use crate::constants::{
    BEHIND_BACK_MAX, BEHIND_BACK_MIN, CROC_JAWS, CROC_RECOVER, CROC_RECOVER_TURN, DEEP, DRY, FOV,
    MOSA_AFTER, MOSA_AFTER_TURN,
    MOSA_CLEAR, MOSA_FAN, MOSA_HOLD, MOSA_NOSE, MOSA_OVERSHOOT, MOSA_PATROL, MOSA_R,
    MOSA_RANGE_MAX, MOSA_RANGE_MIN, MOSA_SINK, MOSA_SPIN, MOSA_STRIKE, MOSA_TELL, MOSA_TELL_SPEED,
    MOSA_TELL_TURN, MOSA_TURN, MOTES_MAX, PAD_PITCH, PAD_YAW, SPINO_JAW, SWIM_EYE,
    SWIM_EYE_BOB, SWIM_SPEED, WADE_SINK, WADE_SPEED, DinoType, ItemType,
};
use crate::events::SfxKind;
use crate::math::{clamp, lerp, wrap_angle};
use crate::world::{DinoState, GameMode, GameState, Thing, ThingKind, World};

pub fn dino_telegraphing(t: &Thing) -> bool {
    t.state == DinoState::Wind
        || t.pawing > 0.0
        || t.crouch > 0.0
        || t.coil > 0.0
        || t.rearing > 0.0
        || t.stomp_t > 0.0
        || t.inhale > 0.0
        || t.aim > 0.0
        || (t.dino_type == Some(DinoType::Ptero) && t.swoop > 0.65)
}

#[inline]
fn charge_hit_radius(t: &Thing) -> f32 {
    0.26 + crate::world::dino_body_radius(t) + 0.18
}

pub fn dino_committed(t: &Thing) -> bool {
    dino_telegraphing(t)
        || t.state == DinoState::Stun
        || t.parry_t > 0.0
        || t.recover > 0.0
        || t.charging > 0.0
        || t.trike_charging > 0.0
        || t.lunging > 0.0
        || t.leap > 0.0
        || t.swoop > 0.0
        || t.roar_t > 0.0
        || t.breath > 0.0
}

pub fn wake(gs: &mut GameState, idx: usize) {
    let (dtype, tx, ty, voice, pack_wakes) = {
        let Some(ref mut w) = gs.world else {
            return;
        };
        let t = &mut w.things[idx];
        if t.state != DinoState::Sleep {
            return;
        }
        let Some(dt) = t.dino_type else {
            return;
        };
        t.state = DinoState::Chase;
        t.t = 0.0;
        if dt == DinoType::Borealosuchus {
            t.v_off = 0.22;
        }
        if dt == DinoType::Spino {
            t.fire_cd = 1.2;
        }
        let tx = t.x;
        let ty = t.y;
        let screeching = dt == DinoType::Raptor;
        let len = w.things.len();
        let mut pack_wakes = Vec::new();
        for i in 0..len {
            if i == idx {
                continue;
            }
            let o = &w.things[i];
            if o.kind != ThingKind::Dino || !o.alive || o.state != DinoState::Sleep {
                continue;
            }
            let pack_call = screeching && o.dino_type == Some(DinoType::Raptor);
            let rad = if pack_call { 9.0 } else { 5.0 };
            if (o.x - tx).hypot(o.y - ty) >= rad {
                continue;
            }
            if !pack_call && !w.los_clear(tx, ty, o.x, o.y) {
                continue;
            }
            pack_wakes.push(i);
        }
        for i in &pack_wakes {
            let o = &mut w.things[*i];
            o.state = DinoState::Chase;
            o.t = 0.0;
            if o.dino_type == Some(DinoType::Borealosuchus) {
                o.v_off = 0.22;
            }
        }
        (dt, tx, ty, dt.def().voice, pack_wakes)
    };
    let _ = (tx, ty, pack_wakes);
    if dtype == DinoType::Spino {
        gs.emit_dino_sfx(idx, SfxKind::SpinoRoar);
        gs.shake = gs.shake.max(8.0);
        gs.say("The Robo-Spinosaurus powers up!", true);
    } else {
        gs.emit_dino_sfx(idx, SfxKind::Growl(voice));
    }
}

fn telegraph(gs: &mut GameState, idx: usize, dur: f32) {
    let (emit, voice) = {
        let t = &mut gs.world.as_mut().unwrap().things[idx];
        let emit = !(t.tell > 0.0);
        t.tell = dur;
        (emit, t.dino_def().map(|d| d.voice).unwrap_or(0))
    };
    if emit {
        gs.emit_dino_sfx(idx, SfxKind::Tell(voice));
    }
}

pub fn swim_open(w: &World, ignore_id: u32, x: f32, y: f32) -> bool {
    !w.blocked_at(true, x - MOSA_R, y - MOSA_R)
        && !w.blocked_at(true, x + MOSA_R, y - MOSA_R)
        && !w.blocked_at(true, x - MOSA_R, y + MOSA_R)
        && !w.blocked_at(true, x + MOSA_R, y + MOSA_R)
        && !w.thing_collides(Some(ignore_id), x, y, MOSA_R)
}

fn swim_free(w: &mut World, idx: usize) {
    let (tx, ty, id) = {
        let t = &w.things[idx];
        (t.x, t.y, t.id)
    };
    if swim_open(w, id, tx, ty) {
        return;
    }
    let mut r = 0.05f32;
    while r <= 0.75 + 1e-4 {
        for i in 0..8 {
            let a = i as f32 * TAU / 8.0;
            let x = tx + a.cos() * r;
            let y = ty + a.sin() * r;
            if swim_open(w, id, x, y) {
                w.things[idx].x = x;
                w.things[idx].y = y;
                return;
            }
        }
        r += 0.05;
    }
}

pub fn swim_room(w: &World, ignore_id: u32, tx: f32, ty: f32, ang: f32, max: f32) -> f32 {
    let cx = ang.cos();
    let cy = ang.sin();
    let mut d = 0.1f32;
    while d < max {
        if !swim_open(w, ignore_id, tx + cx * d, ty + cy * d) {
            return d - 0.1;
        }
        d += 0.1;
    }
    max
}

fn swim_choose(w: &World, idx: usize, want: f32, look: f32) -> f32 {
    let t = &w.things[idx];
    let mut best = t.angle;
    let mut best_score = f32::NEG_INFINITY;
    let bias_side = if t.side != 0.0 { t.side } else { 1.0 };
    for &off in &MOSA_FAN {
        let ang = t.angle + off;
        let score = 2.2 * swim_room(w, t.id, t.x, t.y, ang, look) / look
            - wrap_angle(want - ang).abs() / PI
            - 0.3 * off.abs() / PI
            + if off * bias_side > 0.0 { 0.08 } else { 0.0 };
        if score > best_score {
            best_score = score;
            best = ang;
        }
    }
    best
}

pub fn swim_on(w: &mut World, idx: usize, want: f32, speed: f32, turn: f32, dt: f32) {
    swim_free(w, idx);
    let look = clamp(speed * 0.7, 1.1, 2.4);
    let (id, tx, ty, tang, tside) = {
        let t = &w.things[idx];
        (t.id, t.x, t.y, t.angle, t.side)
    };
    let ahead = swim_room(w, id, tx, ty, tang, look);
    let steer = wrap_angle(swim_choose(w, idx, want, look) - tang);

    if w.things[idx].spin == 0.0 && ahead < MOSA_NOSE {
        w.things[idx].spin = if steer != 0.0 {
            steer.signum()
        } else if tside != 0.0 {
            tside
        } else {
            1.0
        };
        w.things[idx].spun = 0.0;
    }
    if w.things[idx].spin != 0.0 {
        let cur_ang = w.things[idx].angle;
        let clear = swim_room(w, id, tx, ty, cur_ang, MOSA_CLEAR) >= MOSA_CLEAR;
        if !clear && !(w.things[idx].spun >= TAU && ahead >= MOSA_NOSE) {
            let sp = w.things[idx].spin;
            w.things[idx].angle += sp * MOSA_SPIN * dt;
            w.things[idx].spun += MOSA_SPIN * dt;
            return;
        }
        w.things[idx].spin = 0.0;
    }
    if steer != 0.0 {
        w.things[idx].side = steer.signum();
    }
    let step = speed * clamp(ahead / (look * 0.75), 0.4, 1.0) * dt;
    let delta_ang = steer.signum() * steer.abs().min(turn * step);
    let new_ang = w.things[idx].angle + delta_ang;
    w.things[idx].angle = new_ang;
    w.move_dino(idx, new_ang.cos() * step, new_ang.sin() * step, MOSA_R);
}

fn update_mosa(gs: &mut GameState, idx: usize, dt: f32, dist: f32, to_you: f32, spd: f32) {
    let d = DinoType::Mosasaurus.def();
    let off = {
        let w = gs.world.as_mut().unwrap();
        let t = &mut w.things[idx];
        t.phase += dt * 2.4;
        t.frame = (t.phase as usize) % 2;
        if t.state == DinoState::Rest || t.state == DinoState::Wind {
            t.state = DinoState::Chase;
            t.t = 0.0;
            t.recover = t.recover.max(MOSA_AFTER * 0.7);
        }
        wrap_angle(to_you - t.angle)
    };

    // Pass: flat out and dead straight
    let is_lunging = gs.world.as_ref().unwrap().things[idx].lunging > 0.0;
    if is_lunging {
        bow_wave(gs, idx, dt);
        let (hit_now, ended) = {
            let w = gs.world.as_mut().unwrap();
            let (id, tx, ty, tang, lx, ly, hit_done) = {
                let t = &mut w.things[idx];
                t.lunging -= dt;
                t.frame = 2;
                (t.id, t.x, t.y, t.angle, t.lunge_x, t.lunge_y, t.hit_done)
            };
            if swim_room(w, id, tx, ty, tang, 0.45) < 0.4 {
                w.things[idx].lunging = 0.0;
            } else {
                w.move_dino(
                    idx,
                    lx * spd * MOSA_STRIKE * dt,
                    ly * spd * MOSA_STRIKE * dt,
                    MOSA_R,
                );
            }
            let (nx, ny) = (w.things[idx].x, w.things[idx].y);
            let post_dist = (gs.player.x - nx).hypot(gs.player.y - ny);
            let mut hit_now = false;
            if !hit_done && post_dist <= d.reach && w.los_clear(nx, ny, gs.player.x, gs.player.y) {
                w.things[idx].hit_done = true;
                hit_now = true;
            }
            let ended = !(w.things[idx].lunging > 0.0);
            if ended {
                w.things[idx].lunging = 0.0;
                w.things[idx].recover = MOSA_AFTER;
            }
            (hit_now, ended)
        };
        if hit_now {
            crate::combat::hurt_player(gs, d.dmg);
            gs.emit_dino_sfx(idx, SfxKind::Chomp(false));
        }
        if ended {
            gs.tip(
                "mosaPass",
                "It can't turn on the spot — move while it comes round!",
            );
        }
        return;
    }

    // Tell: red flash while barely adjusting
    let is_coiling = gs.world.as_ref().unwrap().things[idx].coil > 0.0;
    if is_coiling {
        {
            let t = &mut gs.world.as_mut().unwrap().things[idx];
            t.coil -= dt;
            t.frame = 2;
        }
        bow_wave(gs, idx, dt);
        telegraph(gs, idx, 0.2);
        let started_pass = {
            let w = gs.world.as_mut().unwrap();
            swim_on(
                w,
                idx,
                to_you,
                spd * MOSA_TELL_SPEED,
                MOSA_TURN * MOSA_TELL_TURN,
                dt,
            );
            let t = &mut w.things[idx];
            if !(t.coil > 0.0) {
                t.coil = 0.0;
                t.hit_done = false;
                t.lunging = clamp((dist + MOSA_OVERSHOOT) / (spd * MOSA_STRIKE), 0.4, 2.0);
                t.lunge_x = t.angle.cos();
                t.lunge_y = t.angle.sin();
                true
            } else {
                false
            }
        };
        if started_pass {
            gs.emit_dino_sfx(idx, SfxKind::Surge);
            gs.emit_dino_sfx(idx, SfxKind::DinoSnap);
        }
        return;
    }

    // Recover: long lazy arc with no bite
    if gs.world.as_ref().unwrap().things[idx].recover > 0.0 {
        let w = gs.world.as_mut().unwrap();
        w.things[idx].recover -= dt;
        swim_on(w, idx, to_you, spd, MOSA_TURN * MOSA_AFTER_TURN, dt);
        return;
    }

    // Start a strike if clear run
    let start_strike = {
        let w = gs.world.as_ref().unwrap();
        let t = &w.things[idx];
        let need = (dist - d.reach - 0.15).max(0.5);
        !(w.mosa_hold > 0.0)
            && dist >= MOSA_RANGE_MIN
            && dist <= MOSA_RANGE_MAX
            && off.abs() < 0.72
            && gs.rng.next_f32() < dt * 9.0
            && swim_room(w, t.id, t.x, t.y, t.angle, need) >= need - 0.01
            && w.los_clear(t.x, t.y, gs.player.x, gs.player.y)
    };
    if start_strike {
        let w = gs.world.as_mut().unwrap();
        w.things[idx].coil = MOSA_TELL;
        w.mosa_hold = MOSA_HOLD;
        return;
    }

    let w = gs.world.as_mut().unwrap();
    // If too close and misaligned, deliberately turn away to open attack distance instead of circling forever.
    let want = if dist < 2.2 && off.abs() > 0.72 {
        to_you + PI
    } else {
        to_you
    };
    swim_on(w, idx, want, spd, MOSA_TURN, dt);
}

pub fn update_dino(gs: &mut GameState, idx: usize, dt: f32) {
    let (dtype, state, tx, ty, is_boss, lunging) = {
        let w = gs.world.as_mut().unwrap();
        let t = &mut w.things[idx];
        if t.state == DinoState::Poof {
            t.t += dt;
            t.frame = ((t.t / 0.16) as usize).min(2);
            if t.t > 0.5 {
                t.alive = false;
            }
            return;
        }
        if t.flash > 0.0 {
            t.flash -= dt;
        }
        if t.tell > 0.0 {
            t.tell -= dt;
        }
        if t.int_cd > 0.0 {
            t.int_cd -= dt;
        }
        if t.parry_t > 0.0 {
            t.parry_t = (t.parry_t - dt).max(0.0);
        }
        let Some(dt_kind) = t.dino_type else {
            return;
        };
        if dt_kind == DinoType::King && t.recover > 0.0 {
            t.recover = (t.recover - dt).max(0.0);
        }
        (dt_kind, t.state, t.x, t.y, t.is_boss, t.lunging)
    };

    let dx = gs.player.x - tx;
    let dy = gs.player.y - ty;
    let dist = dx.hypot(dy);
    let d = dtype.def();
    let under = gs.world.as_ref().unwrap().depth_at(tx, ty);
    let wading = under == DEEP && !d.swims && dtype != DinoType::Ptero;
    let spd = d.speed * if gs.set.easy { 0.82 } else { 1.0 } * if wading { WADE_SPEED } else { 1.0 };
    let sink_to = if d.swims {
        if lunging > 0.0 {
            MOSA_SINK * 0.68
        } else if under == DEEP {
            MOSA_SINK
        } else {
            MOSA_SINK * 0.80
        }
    } else if wading {
        WADE_SINK
    } else {
        0.0
    };
    {
        let t = &mut gs.world.as_mut().unwrap().things[idx];
        t.sink += (sink_to - t.sink) * (dt * 6.0).min(1.0);
    }

    if state == DinoState::Stun {
        let t = &mut gs.world.as_mut().unwrap().things[idx];
        t.lunging = 0.0;
        t.pawing = 0.0;
        t.trike_charging = 0.0;
        t.swoop = 0.0;
        t.tell = 0.0;
        t.crouch = 0.0;
        t.leap = 0.0;
        t.backoff = 0.0;
        t.coil = 0.0;
        t.recover = 0.0;
        t.rearing = 0.0;
        t.charging = 0.0;
        t.stomp_t = 0.0;
        t.inhale = 0.0;
        t.roar_t = 0.0;
        t.breath = 0.0;
        t.aim = 0.0;
        t.stun -= dt;
        t.frame = 3;
        if t.stun <= 0.0 {
            t.state = DinoState::Chase;
            t.t = 0.0;
        }
        return;
    }

    if state == DinoState::Sleep {
        let should_wake = {
            let w = gs.world.as_mut().unwrap();
            let t = &mut w.things[idx];
            t.frame = 0;
            if dtype == DinoType::Borealosuchus {
                t.v_off = 0.32;
            }
            t.phase += dt * 0.4;
            let phase = t.phase;
            let tang = t.angle;
            let tbob = t.bob;
            let wt = w.time;
            if d.swims {
                swim_on(
                    w,
                    idx,
                    tang + (phase * 2.7).sin() * 0.8,
                    spd * MOSA_PATROL,
                    MOSA_TURN,
                    dt,
                );
                w.things[idx].frame = ((wt * 1.5 + tbob) as usize) % 2;
            } else if phase.sin() > 0.98 {
                t.angle += (phase * 5.0).sin() * 0.04;
            }
            let sight = if dtype == DinoType::Borealosuchus {
                8.0
            } else {
                d.sight
            };
            let t2 = &w.things[idx];
            let diff = wrap_angle((gs.player.y - t2.y).atan2(gs.player.x - t2.x) - t2.angle);
            let in_cone = diff.abs() < PI * 0.38 || (dtype == DinoType::Spino && dist < 10.0);
            dist < sight && (in_cone || dist < 2.0) && w.los_clear(t2.x, t2.y, gs.player.x, gs.player.y)
        };
        if should_wake {
            wake(gs, idx);
        }
        return;
    }

    if d.swims {
        update_mosa(gs, idx, dt, dist, dy.atan2(dx), spd);
        return;
    }

    let target_ang = dy.atan2(dx);
    let da = wrap_angle(target_ang - gs.world.as_ref().unwrap().things[idx].angle);
    let turn_rate = match dtype {
        DinoType::Raptor => 4.5,
        DinoType::Carnotaurus => 2.3,
        DinoType::Trike => 1.9,
        DinoType::Borealosuchus => 2.4,
        DinoType::King => 2.1,
        DinoType::Spino => 1.7,
        _ => 3.2,
    } * if is_boss { 0.9 } else { 1.0 };

    if state == DinoState::Wind {
        let need_tell = {
            let t = &mut gs.world.as_mut().unwrap().things[idx];
            t.t += dt;
            t.frame = 2;
            !t.hit_done
        };
        if need_tell {
            telegraph(gs, idx, 0.2);
        }
        let (do_hit, do_bonk) = {
            let w = gs.world.as_mut().unwrap();
            let t = &mut w.things[idx];
            t.angle += da.signum() * da.abs().min(turn_rate * 0.40 * dt);
            if dtype == DinoType::Ptero {
                t.v_off = -0.05;
            }
            let mut do_hit = false;
            let mut do_bonk = false;
            if !t.hit_done && t.t >= d.wind {
                t.hit_done = true;
                let tx2 = t.x;
                let ty2 = t.y;
                let tang = t.angle;
                let pdx = gs.player.x - tx2;
                let pdy = gs.player.y - ty2;
                let pdist = pdx.hypot(pdy);
                let facing_dot = (tang.cos() * pdx + tang.sin() * pdy) / pdist.max(1e-4);
                let in_arc = facing_dot >= 0.35 || pdist <= 0.65;
                if pdist <= d.reach + 0.16
                    && in_arc
                    && w.los_clear(tx2, ty2, gs.player.x, gs.player.y)
                {
                    do_hit = true;
                } else {
                    do_bonk = true;
                }
            }
            let t = &mut w.things[idx];
            if t.t >= d.wind + 0.18 {
                t.state = DinoState::Rest;
                t.t = 0.0;
                if dtype == DinoType::Raptor {
                    t.backoff = 0.5;
                    t.side = if gs.rng.next_f32() < 0.5 { 1.0 } else { -1.0 };
                }
            }
            (do_hit, do_bonk)
        };
        if do_hit {
            let base_dmg = if !is_boss && dtype == DinoType::Carnotaurus {
                16.0
            } else {
                d.dmg
            };
            crate::combat::hurt_player(gs, base_dmg);
        } else if do_bonk {
            gs.emit_dino_sfx(idx, SfxKind::Bonk);
        }
        return;
    }

    if state == DinoState::Rest {
        let t = &mut gs.world.as_mut().unwrap().things[idx];
        t.t += dt;
        t.frame = 0;
        t.tell = 0.0;
        t.angle += da.signum() * da.abs().min(turn_rate * 0.5 * dt);
        if dtype == DinoType::Ptero {
            t.v_off = -0.42;
        }
        if t.t >= d.rest {
            t.state = DinoState::Chase;
            t.t = 0.0;
        }
        return;
    }

    // Chase frame
    {
        let t = &mut gs.world.as_mut().unwrap().things[idx];
        t.phase += dt * spd * 1.5;
        t.frame = (t.phase as usize) % 2;
    }

    // Carnotaurus special
    if dtype == DinoType::Carnotaurus {
        let start_rear = {
            let w = gs.world.as_ref().unwrap();
            let t = &w.things[idx];
            !(t.charging > 0.0)
                && !(t.rearing > 0.0)
                && dist > 2.5
                && dist < 12.0
                && gs.rng.next_f32() < dt * 2.0
                && w.los_clear(t.x, t.y, gs.player.x, gs.player.y)
        };
        if start_rear {
            gs.world.as_mut().unwrap().things[idx].rearing = 0.5;
            gs.emit_dino_sfx(idx, SfxKind::Growl(d.voice));
        }
        if gs.world.as_ref().unwrap().things[idx].rearing > 0.0 {
            telegraph(gs, idx, 0.2);
            let t = &mut gs.world.as_mut().unwrap().things[idx];
            t.rearing -= dt;
            t.frame = 2;
            t.angle += da.signum() * da.abs().min(turn_rate * 1.2 * dt);
            if t.rearing <= 0.0 {
                t.charging = 1.6;
                t.charge_x = t.angle.cos();
                t.charge_y = t.angle.sin();
            }
            return;
        }
        if gs.world.as_ref().unwrap().things[idx].charging > 0.0 {
            let (bonk, hit) = {
                let w = gs.world.as_mut().unwrap();
                let (cx, cy, pre_x, pre_y) = {
                    let t = &mut w.things[idx];
                    t.charging -= dt;
                    t.angle = t.charge_y.atan2(t.charge_x);
                    (t.charge_x, t.charge_y, t.x, t.y)
                };
                let step_x = cx * spd * 1.7 * dt;
                let step_y = cy * spd * 1.7 * dt;
                let attempted = step_x.hypot(step_y);
                w.move_dino(idx, step_x, step_y, 0.3);
                let (nx, ny, ch_left) = {
                    let t = &w.things[idx];
                    (t.x, t.y, t.charging)
                };
                let post_dist = (gs.player.x - nx).hypot(gs.player.y - ny);
                if attempted > 1e-6 && (nx - pre_x).hypot(ny - pre_y) < attempted * 0.15 {
                    let t = &mut w.things[idx];
                    t.charging = 0.0;
                    t.stun = 0.8;
                    t.state = DinoState::Stun;
                    (true, false)
                } else if post_dist <= charge_hit_radius(&w.things[idx]) && w.los_clear(nx, ny, gs.player.x, gs.player.y) {
                    let t = &mut w.things[idx];
                    t.charging = 0.0;
                    t.state = DinoState::Rest;
                    t.t = 0.0;
                    (false, true)
                } else if ch_left <= 0.0 {
                    let t = &mut w.things[idx];
                    t.state = DinoState::Rest;
                    t.t = -0.4;
                    (false, false)
                } else {
                    (false, false)
                }
            };
            if bonk {
                gs.emit_dino_sfx(idx, SfxKind::Bonk);
            } else if hit {
                let base_dmg = if !is_boss && dtype == DinoType::Carnotaurus {
                    16.0
                } else {
                    d.dmg
                };
                crate::combat::hurt_player(gs, base_dmg * 1.25);
            }
            return;
        }
    }

    // The Bone King boss: Royal Stomp shockwave + Crown Charge + Enrage (<60% HP)
    if dtype == DinoType::King {
        let (raged, just_raged, do_rage_ember, kx0, ky0) = {
            let t = &mut gs.world.as_mut().unwrap().things[idx];
            if t.stomp_cd > 0.0 {
                t.stomp_cd = (t.stomp_cd - dt).max(0.0);
            }
            let raged = t.hp < t.max_hp * 0.60;
            let just = raged && !t.overheat;
            if just {
                t.overheat = true;
            }
            let mut emit = false;
            if raged {
                t.ember_t -= dt;
                if t.ember_t <= 0.0 {
                    t.ember_t = 0.18;
                    emit = true;
                }
            }
            (raged, just, emit, t.x, t.y)
        };
        if do_rage_ember {
            spawn_phase_ember(gs, kx0, ky0, 1.35);
        }
        if just_raged {
            gs.emit_dino_sfx(idx, SfxKind::KingRoar);
            gs.shake = gs.shake.max(10.0);
            gs.impact_fx = 1.0;
            spawn_boom_fx(gs, kx0, ky0, 1.25, 0.95);
            gs.say("The Bone King is enraged!", true);
        }
        // Royal Stomp shockwave
        if gs.world.as_ref().unwrap().things[idx].stomp_t > 0.0 {
            telegraph(gs, idx, 0.2);
            let slammed = {
                let t = &mut gs.world.as_mut().unwrap().things[idx];
                t.stomp_t -= dt;
                t.frame = 2;
                t.angle += da.signum() * da.abs().min(turn_rate * 0.5 * dt);
                t.stomp_t <= 0.0
            };
            if slammed {
                let (kx, ky, hit, push_dir) = {
                    let w = gs.world.as_mut().unwrap();
                    let (kx, ky) = {
                        let t = &w.things[idx];
                        (t.x, t.y)
                    };
                    let pdx = gs.player.x - kx;
                    let pdy = gs.player.y - ky;
                    let post_dist = pdx.hypot(pdy);
                    let denom = if post_dist > 1e-4 { post_dist } else { 1.0 };
                    let hit = post_dist <= 2.9 && w.los_clear(kx, ky, gs.player.x, gs.player.y);
                    let t = &mut w.things[idx];
                    t.stomp_t = 0.0;
                    t.stomp_cd = if raged { 3.2 } else { 4.8 };
                    t.recover = 0.80;
                    t.state = DinoState::Rest;
                    t.t = 0.0;
                    (kx, ky, hit, (pdx / denom, pdy / denom))
                };
                gs.shake = gs.shake.max(12.0);
                gs.emit_dino_sfx(idx, SfxKind::KingStomp);
                burst(gs, "spark", kx, ky, 0.2, 18, 0.16, 0.42, 3.8, 1.4, 3.2);
                spawn_shockwave_ring(gs, kx, ky);
                if hit {
                    crate::combat::hurt_player(gs, if raged { 18.0 } else { 15.0 });
                    if let Some(ref w) = gs.world {
                        for _ in 0..3 {
                            w.move_circle_xy(
                                &mut gs.player.x,
                                &mut gs.player.y,
                                push_dir.0 * 0.23,
                                push_dir.1 * 0.23,
                                0.26,
                                false,
                                None,
                            );
                        }
                    }
                }
            }
            return;
        }
        // Crown Charge wind-up
        if gs.world.as_ref().unwrap().things[idx].rearing > 0.0 {
            telegraph(gs, idx, 0.2);
            let t = &mut gs.world.as_mut().unwrap().things[idx];
            t.rearing -= dt;
            t.frame = 2;
            t.angle += da.signum() * da.abs().min(turn_rate * 1.0 * dt);
            if t.rearing <= 0.0 {
                t.charging = 1.35;
                t.charge_x = t.angle.cos();
                t.charge_y = t.angle.sin();
            }
            return;
        }
        // Crown Charge dash
        if gs.world.as_ref().unwrap().things[idx].charging > 0.0 {
            let (bonk, hit, push_dir) = {
                let w = gs.world.as_mut().unwrap();
                let (cx, cy, pre_x, pre_y) = {
                    let t = &mut w.things[idx];
                    t.charging -= dt;
                    t.angle = t.charge_y.atan2(t.charge_x);
                    (t.charge_x, t.charge_y, t.x, t.y)
                };
                let cmul = if raged { 2.35 } else { 2.10 };
                let step_x = cx * spd * cmul * dt;
                let step_y = cy * spd * cmul * dt;
                let attempted = step_x.hypot(step_y);
                w.move_dino(idx, step_x, step_y, 0.35);
                let (nx, ny, ch_left) = {
                    let t = &w.things[idx];
                    (t.x, t.y, t.charging)
                };
                let pdx = gs.player.x - nx;
                let pdy = gs.player.y - ny;
                let post_dist = pdx.hypot(pdy);
                let denom = if post_dist > 1e-4 { post_dist } else { 1.0 };
                if attempted > 1e-6 && (nx - pre_x).hypot(ny - pre_y) < attempted * 0.15 {
                    let t = &mut w.things[idx];
                    t.charging = 0.0;
                    t.stun = 1.2;
                    t.state = DinoState::Stun;
                    (true, false, (0.0, 0.0))
                } else if post_dist <= charge_hit_radius(&w.things[idx]) && w.los_clear(nx, ny, gs.player.x, gs.player.y) {
                    let t = &mut w.things[idx];
                    t.charging = 0.0;
                    t.state = DinoState::Rest;
                    t.t = 0.0;
                    (false, true, (pdx / denom, pdy / denom))
                } else if ch_left <= 0.0 {
                    let t = &mut w.things[idx];
                    t.charging = 0.0;
                    t.recover = 0.85;
                    t.state = DinoState::Rest;
                    t.t = 0.0;
                    (false, false, (0.0, 0.0))
                } else {
                    (false, false, (0.0, 0.0))
                }
            };
            if bonk {
                gs.emit_dino_sfx(idx, SfxKind::Bonk);
                gs.shake = gs.shake.max(10.0);
            } else if hit {
                crate::combat::hurt_player(gs, d.dmg * 1.25);
                if let Some(ref w) = gs.world {
                    for _ in 0..3 {
                        w.move_circle_xy(
                            &mut gs.player.x,
                            &mut gs.player.y,
                            push_dir.0 * 0.2,
                            push_dir.1 * 0.2,
                            0.26,
                            false,
                            None,
                        );
                    }
                }
            }
            return;
        }
        // Trigger Royal Stomp or Crown Charge
        let (start_stomp, start_charge) = {
            let w = gs.world.as_ref().unwrap();
            let t = &w.things[idx];
            let clear = w.los_clear(t.x, t.y, gs.player.x, gs.player.y);
            let stomp = !(t.stomp_cd > 0.0)
                && dist <= 4.2
                && clear
                && gs.rng.next_f32() < dt * (if raged { 1.4 } else { 0.85 });
            let charge = !stomp
                && dist > 3.2
                && dist < 11.5
                && clear
                && gs.rng.next_f32() < dt * (if raged { 1.9 } else { 1.25 });
            (stomp, charge)
        };
        if start_stomp {
            gs.world.as_mut().unwrap().things[idx].stomp_t = if raged { 0.58 } else { 0.68 };
            gs.emit_dino_sfx(idx, SfxKind::Growl(d.voice));
            gs.tip("kingStomp", "Royal Stomp incoming — back off or claw it!");
            return;
        }
        if start_charge {
            gs.world.as_mut().unwrap().things[idx].rearing = if raged { 0.55 } else { 0.65 };
            gs.emit_dino_sfx(idx, SfxKind::Growl(d.voice));
            gs.tip("kingCharge", "The Bone King lowers his crown — sidestep!");
            return;
        }
    }

    // Robo-Spinosaurus boss
    if dtype == DinoType::Spino {
        let (hot, just_overheated, do_hot_ember, sx0, sy0) = {
            let t = &mut gs.world.as_mut().unwrap().things[idx];
            let hot = t.hp < t.max_hp * 0.5;
            let just = hot && !t.overheat;
            if just {
                t.overheat = true;
            }
            if t.fire_cd > 0.0 {
                t.fire_cd -= dt;
            }
            if t.gun_cd > 0.0 {
                t.gun_cd -= dt;
            }
            let mut emit = false;
            if hot && t.inhale <= 0.0 {
                t.ember_t -= dt;
                if t.ember_t <= 0.0 {
                    t.ember_t = 0.14;
                    emit = true;
                }
            }
            (hot, just, emit, t.x, t.y)
        };
        if do_hot_ember {
            spawn_phase_ember(gs, sx0, sy0, 1.15);
        }
        if just_overheated {
            gs.emit_dino_sfx(idx, SfxKind::SpinoRoar);
            gs.shake = gs.shake.max(9.0);
            gs.impact_fx = 1.0;
            spawn_boom_fx(gs, sx0, sy0, 1.05, 0.90);
            gs.say("The Robo-Spinosaurus is overheating!", true);
        }
        if gs.world.as_ref().unwrap().things[idx].inhale > 0.0 {
            telegraph(gs, idx, 0.2);
            let (do_ember, do_roar) = {
                let t = &mut gs.world.as_mut().unwrap().things[idx];
                t.inhale -= dt;
                t.frame = 4;
                t.angle += da.signum() * da.abs().min(turn_rate * dt);
                t.ember_t -= dt;
                let mut do_ember = false;
                if t.ember_t <= 0.0 {
                    t.ember_t = 0.04;
                    do_ember = true;
                }
                let do_roar = t.inhale <= 0.0;
                if do_roar {
                    t.roar_t = 0.4;
                }
                (do_ember, do_roar)
            };
            if do_ember {
                spawn_ember(gs, idx);
            }
            if do_roar {
                gs.emit_dino_sfx(idx, SfxKind::SpinoRoar);
                gs.shake = gs.shake.max(6.0);
            }
            return;
        }
        if gs.world.as_ref().unwrap().things[idx].roar_t > 0.0 {
            let dur = {
                let t = &mut gs.world.as_mut().unwrap().things[idx];
                t.roar_t -= dt;
                t.frame = 2;
                if t.roar_t <= 0.0 {
                    let b = if hot { 1.4 } else { 1.15 };
                    t.breath = b;
                    t.fire_t = 0.0;
                    Some(b)
                } else {
                    None
                }
            };
            if let Some(b) = dur {
                gs.emit_dino_sfx(idx, SfxKind::Flame((b * 1000.0) as u32));
            }
            return;
        }
        if gs.world.as_ref().unwrap().things[idx].breath > 0.0 {
            let mut flames = 0usize;
            {
                let t = &mut gs.world.as_mut().unwrap().things[idx];
                t.breath -= dt;
                t.frame = 2;
                let sweep = if hot { 0.6 } else { 0.42 };
                t.angle += da.signum() * da.abs().min(sweep * dt);
                t.fire_t -= dt;
                while t.fire_t <= 0.0 {
                    t.fire_t += 0.05;
                    flames += 1;
                }
                if t.breath <= 0.0 {
                    t.state = DinoState::Rest;
                    t.t = 0.0;
                    t.fire_cd = if hot { 1.8 } else { 2.8 } + gs.rng.next_f32();
                }
            }
            for _ in 0..flames {
                spawn_flame(gs, idx);
            }
            return;
        }
        if gs.world.as_ref().unwrap().things[idx].aim > 0.0 {
            let fire = {
                let t = &mut gs.world.as_mut().unwrap().things[idx];
                t.aim -= dt;
                t.frame = 5;
                t.tell = 0.2;
                t.angle += da.signum() * da.abs().min(turn_rate * 0.8 * dt);
                t.aim <= 0.0
            };
            if fire {
                fire_cannons(gs, idx);
            }
            return;
        }
        let (start_gun, start_inhale) = {
            let w = gs.world.as_ref().unwrap();
            let t = &w.things[idx];
            let seen = w.los_clear(t.x, t.y, gs.player.x, gs.player.y);
            let gun = !(t.gun_cd > 0.0) && dist < d.reach && seen;
            let inh = !gun
                && !(t.fire_cd > 0.0)
                && dist > d.reach + 0.3
                && dist < 13.0
                && seen
                && da.abs() < 0.6
                && gs.rng.next_f32() < dt * 1.5;
            (gun, inh)
        };
        if start_gun {
            gs.world.as_mut().unwrap().things[idx].aim = if hot { 0.5 } else { 0.62 };
            gs.emit_dino_sfx(idx, SfxKind::Charge);
            gs.tip("cannon", "Cannons charging — back off or claw it!");
            return;
        }
        if start_inhale {
            let t = &mut gs.world.as_mut().unwrap().things[idx];
            t.inhale = 1.15;
            t.ember_t = 0.0;
            gs.emit_dino_sfx(idx, SfxKind::Inhale(1150));
            gs.tip(
                "inhale",
                "It's breathing in — get behind a pillar or out of the line!",
            );
            return;
        }
    }

    // Borealosuchus snap lunge & soft-back recovery
    if dtype == DinoType::Borealosuchus {
        {
            let t = &mut gs.world.as_mut().unwrap().things[idx];
            t.v_off = 0.22;
        }
        if gs.world.as_ref().unwrap().things[idx].recover > 0.0 {
            let w = gs.world.as_mut().unwrap();
            let (tx2, ty2) = (w.things[idx].x, w.things[idx].y);
            let seen = dist <= d.reach
                && da.abs() < CROC_JAWS
                && w.los_clear(tx2, ty2, gs.player.x, gs.player.y);
            let t = &mut w.things[idx];
            t.recover -= dt;
            t.frame = 0;
            if seen {
                t.recover = 0.0;
            } else {
                t.angle += da.signum() * da.abs().min(turn_rate * CROC_RECOVER_TURN * dt);
                return;
            }
        }
        let start_coil = {
            let w = gs.world.as_ref().unwrap();
            let t = &w.things[idx];
            !(t.lunging > 0.0)
                && !(t.coil > 0.0)
                && dist > 1.8
                && dist < 5.5
                && gs.rng.next_f32() < dt * 2.2
                && w.los_clear(t.x, t.y, gs.player.x, gs.player.y)
        };
        if start_coil {
            gs.world.as_mut().unwrap().things[idx].coil = 0.32;
        }
        if gs.world.as_ref().unwrap().things[idx].coil > 0.0 {
            telegraph(gs, idx, 0.2);
            let launched = {
                let t = &mut gs.world.as_mut().unwrap().things[idx];
                t.coil -= dt;
                t.frame = 2;
                t.angle += da.signum() * da.abs().min(turn_rate * 0.8 * dt);
                if t.coil <= 0.0 {
                    t.lunging = 0.55;
                    t.lunge_x = t.angle.cos();
                    t.lunge_y = t.angle.sin();
                    true
                } else {
                    false
                }
            };
            if launched {
                gs.emit_dino_sfx(idx, SfxKind::DinoSnap);
            }
            return;
        }
        if gs.world.as_ref().unwrap().things[idx].lunging > 0.0 {
            let (bonk, missed) = {
                let w = gs.world.as_mut().unwrap();
                let (lx, ly, pre_x, pre_y) = {
                    let t = &mut w.things[idx];
                    t.lunging -= dt;
                    t.angle = t.lunge_y.atan2(t.lunge_x);
                    (t.lunge_x, t.lunge_y, t.x, t.y)
                };
                let step_x = lx * spd * 2.4 * dt;
                let step_y = ly * spd * 2.4 * dt;
                let attempted = step_x.hypot(step_y);
                w.move_dino(idx, step_x, step_y, 0.3);
                let (tx, ty) = (w.things[idx].x, w.things[idx].y);
                let los = w.los_clear(tx, ty, gs.player.x, gs.player.y);
                let t = &mut w.things[idx];
                let post_dist = (gs.player.x - t.x).hypot(gs.player.y - t.y);
                if attempted > 1e-6 && (t.x - pre_x).hypot(t.y - pre_y) < attempted * 0.15 {
                    t.lunging = 0.0;
                    t.stun = 0.6;
                    t.state = DinoState::Stun;
                    (true, false)
                } else if post_dist <= d.reach && los {
                    t.state = DinoState::Wind;
                    t.t = d.wind * 0.7;
                    t.hit_done = false;
                    t.lunging = 0.0;
                    (false, false)
                } else if t.lunging <= 0.0 {
                    t.recover = CROC_RECOVER;
                    (false, true)
                } else {
                    (false, false)
                }
            };
            if bonk {
                gs.emit_dino_sfx(idx, SfxKind::Bonk);
            } else if missed {
                gs.tip(
                    "crocBack",
                    "It's slow to turn after a miss — get round to its soft back!",
                );
            }
            return;
        }
    }

    // Triceratops pawing & charge
    if dtype == DinoType::Trike {
        let start_paw = {
            let w = gs.world.as_ref().unwrap();
            let t = &w.things[idx];
            !(t.pawing > 0.0)
                && !(t.trike_charging > 0.0)
                && dist > 2.8
                && dist < 9.0
                && gs.rng.next_f32() < dt * 1.8
                && w.los_clear(t.x, t.y, gs.player.x, gs.player.y)
        };
        if start_paw {
            let t = &mut gs.world.as_mut().unwrap().things[idx];
            t.pawing = 0.7;
            let denom = if dist > 0.0 { dist } else { 1.0 };
            t.charge_x = dx / denom;
            t.charge_y = dy / denom;
            t.angle = t.charge_y.atan2(t.charge_x);
            gs.emit_dino_sfx(idx, SfxKind::Growl(1));
        }
        if gs.world.as_ref().unwrap().things[idx].pawing > 0.0 {
            telegraph(gs, idx, 0.2);
            let w = gs.world.as_mut().unwrap();
            let wt = w.time;
            let t = &mut w.things[idx];
            t.pawing -= dt;
            t.frame = if (wt * 14.0).sin() > 0.0 { 0 } else { 1 };
            if t.pawing <= 0.0 {
                t.trike_charging = 1.4;
            }
            return;
        }
        if gs.world.as_ref().unwrap().things[idx].trike_charging > 0.0 {
            let (bonk, hit) = {
                let w = gs.world.as_mut().unwrap();
                let (cx, cy, pre_x, pre_y) = {
                    let t = &mut w.things[idx];
                    t.trike_charging -= dt;
                    t.angle = t.charge_y.atan2(t.charge_x);
                    (t.charge_x, t.charge_y, t.x, t.y)
                };
                let step_x = cx * spd * 1.9 * dt;
                let step_y = cy * spd * 1.9 * dt;
                let attempted = step_x.hypot(step_y);
                w.move_dino(idx, step_x, step_y, 0.3);
                let (nx, ny) = (w.things[idx].x, w.things[idx].y);
                let post_dist = (gs.player.x - nx).hypot(gs.player.y - ny);
                if attempted > 1e-6 && (nx - pre_x).hypot(ny - pre_y) < attempted * 0.15 {
                    let t = &mut w.things[idx];
                    t.trike_charging = 0.0;
                    t.stun = 0.8;
                    t.state = DinoState::Stun;
                    (true, false)
                } else if post_dist <= charge_hit_radius(&w.things[idx]) && w.los_clear(nx, ny, gs.player.x, gs.player.y) {
                    let t = &mut w.things[idx];
                    t.trike_charging = 0.0;
                    t.state = DinoState::Rest;
                    t.t = -0.3;
                    (false, true)
                } else {
                    (false, false)
                }
            };
            if bonk {
                gs.emit_dino_sfx(idx, SfxKind::Bonk);
            } else if hit {
                crate::combat::hurt_player(gs, d.dmg);
            }
            return;
        }
    }

    // Pterosaur swoop
    if dtype == DinoType::Ptero {
        let start_swoop = {
            let w = gs.world.as_mut().unwrap();
            let (cur_swoop, cur_cd, tx2, ty2) = {
                let t = &w.things[idx];
                (t.swoop, t.swoop_cd, t.x, t.y)
            };
            if !(cur_swoop > 0.0) {
                let cd = cur_cd.unwrap_or_else(|| 0.8 + gs.rng.next_f32() * 1.2) - dt;
                w.things[idx].swoop_cd = Some(cd);
                if cd <= 0.0 && dist > 3.2 && dist < 9.0 && w.los_clear(tx2, ty2, gs.player.x, gs.player.y)
                {
                    let t = &mut w.things[idx];
                    t.swoop = 1.05;
                    t.swoop_cd = Some(2.0 + gs.rng.next_f32() * 1.5);
                    true
                } else {
                    false
                }
            } else {
                false
            }
        };
        if start_swoop {
            gs.emit_dino_sfx(idx, SfxKind::Growl(d.voice));
        }
        if gs.world.as_ref().unwrap().things[idx].swoop > 0.0 {
            let aiming = gs.world.as_ref().unwrap().things[idx].swoop > 0.65;
            if aiming {
                telegraph(gs, idx, 0.2);
                let w = gs.world.as_mut().unwrap();
                let wt = w.time;
                let t = &mut w.things[idx];
                t.swoop -= dt;
                t.v_off += (-0.66 - t.v_off) * (dt * 8.0).min(1.0);
                t.frame = if (wt * 22.0).sin() > 0.0 { 0 } else { 1 };
                t.angle = dy.atan2(dx);
                let denom = if dist > 0.0 { dist } else { 1.0 };
                t.swoop_x = dx / denom;
                t.swoop_y = dy / denom;
                return;
            }
            let hit = {
                let w = gs.world.as_mut().unwrap();
                let (sx, sy, pre_x, pre_y) = {
                    let t = &mut w.things[idx];
                    t.swoop -= dt;
                    t.frame = 2;
                    t.v_off += (-0.05 - t.v_off) * (dt * 12.0).min(1.0);
                    (t.swoop_x, t.swoop_y, t.x, t.y)
                };
                let step_x = sx * spd * 2.4 * dt;
                let step_y = sy * spd * 2.4 * dt;
                let attempted = step_x.hypot(step_y);
                w.move_dino(idx, step_x, step_y, 0.3);
                let (nx, ny, sw_left) = {
                    let t = &w.things[idx];
                    (t.x, t.y, t.swoop)
                };
                let post_dist = (gs.player.x - nx).hypot(gs.player.y - ny);
                if post_dist <= charge_hit_radius(&w.things[idx]) && w.los_clear(nx, ny, gs.player.x, gs.player.y) {
                    let t = &mut w.things[idx];
                    t.swoop = 0.0;
                    t.state = DinoState::Rest;
                    t.t = -0.3;
                    true
                } else if sw_left <= 0.0 || (attempted > 1e-6 && (nx - pre_x).hypot(ny - pre_y) < attempted * 0.15) {
                    let t = &mut w.things[idx];
                    t.swoop = 0.0;
                    t.state = DinoState::Rest;
                    t.t = -0.4;
                    false
                } else {
                    false
                }
            };
            if hit {
                crate::combat::hurt_player(gs, d.dmg);
            }
            return;
        }
    }

    // Raptor pack hunter
    if dtype == DinoType::Raptor {
        if gs.world.as_ref().unwrap().things[idx].backoff > 0.0 {
            let w = gs.world.as_mut().unwrap();
            let side = {
                let t = &mut w.things[idx];
                t.backoff -= dt;
                t.frame = (t.phase as usize) % 2;
                if t.side != 0.0 { t.side } else { 1.0 }
            };
            let away = (-dy).atan2(-dx) + side * 0.5;
            w.move_dino(idx, away.cos() * spd * 1.15 * dt, away.sin() * spd * 1.15 * dt, 0.3);
            let t = &mut w.things[idx];
            t.angle += da.signum() * da.abs().min(turn_rate * 0.8 * dt);
            return;
        }
        if gs.world.as_ref().unwrap().things[idx].crouch > 0.0 {
            telegraph(gs, idx, 0.2);
            let pounced = {
                let t = &mut gs.world.as_mut().unwrap().things[idx];
                t.crouch -= dt;
                t.frame = 2;
                t.angle += da.signum() * da.abs().min(turn_rate * 1.4 * dt);
                if t.crouch <= 0.0 {
                    t.leap = 0.34;
                    t.leap_x = t.angle.cos();
                    t.leap_y = t.angle.sin();
                    true
                } else {
                    false
                }
            };
            if pounced {
                gs.emit_dino_sfx(idx, SfxKind::Pounce);
            }
            return;
        }
        if gs.world.as_ref().unwrap().things[idx].leap > 0.0 {
            let hit = {
                let w = gs.world.as_mut().unwrap();
                let (lx, ly, pre_x, pre_y) = {
                    let t = &mut w.things[idx];
                    t.leap -= dt;
                    t.frame = 2;
                    (t.leap_x, t.leap_y, t.x, t.y)
                };
                let step_x = lx * spd * 2.6 * dt;
                let step_y = ly * spd * 2.6 * dt;
                let attempted = step_x.hypot(step_y);
                w.move_dino(idx, step_x, step_y, 0.3);
                let (nx, ny, leap_left) = {
                    let t = &mut w.things[idx];
                    if t.side == 0.0 {
                        t.side = if gs.rng.next_f32() < 0.5 { 1.0 } else { -1.0 };
                    }
                    (t.x, t.y, t.leap)
                };
                let post_dist = (gs.player.x - nx).hypot(gs.player.y - ny);
                if post_dist <= charge_hit_radius(&w.things[idx]) && w.los_clear(nx, ny, gs.player.x, gs.player.y) {
                    let t = &mut w.things[idx];
                    t.leap = 0.0;
                    t.backoff = 0.7;
                    true
                } else if leap_left <= 0.0 || (attempted > 1e-6 && (nx - pre_x).hypot(ny - pre_y) < attempted * 0.15) {
                    let t = &mut w.things[idx];
                    t.leap = 0.0;
                    t.backoff = 0.55;
                    false
                } else {
                    false
                }
            };
            if hit {
                crate::combat::hurt_player(gs, d.dmg);
            }
            return;
        }
        let start_crouch = {
            let w = gs.world.as_ref().unwrap();
            let t = &w.things[idx];
            !(w.pack_pounce > 0.0)
                && dist > 1.6
                && dist < 4.6
                && gs.rng.next_f32() < dt * 1.6
                && w.los_clear(t.x, t.y, gs.player.x, gs.player.y)
        };
        if start_crouch {
            let w = gs.world.as_mut().unwrap();
            let t = &mut w.things[idx];
            t.crouch = 0.38;
            t.side = if gs.rng.next_f32() < 0.5 { 1.0 } else { -1.0 };
            w.pack_pounce = 1.1;
            return;
        }
    }

    // Enter melee wind-up
    let enter_wind = {
        let w = gs.world.as_ref().unwrap();
        let t = &w.things[idx];
        dtype != DinoType::Spino && dist <= d.reach && w.los_clear(t.x, t.y, gs.player.x, gs.player.y)
    };
    if enter_wind {
        let t = &mut gs.world.as_mut().unwrap().things[idx];
        t.state = DinoState::Wind;
        t.t = 0.0;
        t.hit_done = false;
        t.angle += da.signum() * da.abs().min(turn_rate * dt);
        return;
    }

    // Smooth turn and advance with weave / flank / orbit
    let w = gs.world.as_mut().unwrap();
    let (move_ang, bx, by) = {
        let t = &mut w.things[idx];
        t.angle += da.signum() * da.abs().min(turn_rate * dt);
        let mut ma = t.angle;
        if dtype == DinoType::Raptor {
            ma += (t.phase * 4.2).sin() * 0.72;
            if dist > 2.6 {
                ma += t.flank * clamp((dist - 2.6) / 3.0, 0.0, 1.0);
            }
        } else if dtype == DinoType::Ptero {
            if t.orbit == 0.0 {
                t.orbit = if gs.rng.next_f32() < 0.5 { 1.0 } else { -1.0 };
            }
            if dist > 5.5 {
                ma += t.orbit * 0.6;
            } else if dist < 3.6 {
                ma += PI - t.orbit * 0.6;
            } else {
                ma += t.orbit * PI / 2.0;
            }
        }
        (ma, t.x, t.y)
    };
    w.move_dino(idx, move_ang.cos() * spd * dt, move_ang.sin() * spd * dt, 0.3);
    if (w.things[idx].x - bx).abs() < 1e-6 && (w.things[idx].y - by).abs() < 1e-6 {
        let (s, tang) = {
            let t = &mut w.things[idx];
            if t.side == 0.0 {
                t.side = if gs.rng.next_f32() < 0.5 { 1.0 } else { -1.0 };
            }
            (t.side, t.angle)
        };
        let nx = tang.cos();
        let ny = tang.sin();
        w.move_dino(idx, -ny * spd * dt * s, nx * spd * dt * s, 0.3);
        w.things[idx].angle += s * dt * 2.5;
    }

    if d.v_off != 0.0 && dtype != DinoType::Borealosuchus {
        let t = &mut w.things[idx];
        t.bob += dt * 3.0;
        t.v_off = d.v_off + t.bob.sin() * 0.07;
    }
}

pub fn separate(w: &mut World) {
    let len = w.things.len();
    for i in 0..len {
        if w.things[i].kind != ThingKind::Dino
            || !w.things[i].alive
            || w.things[i].state == DinoState::Poof
            || w.things[i].state == DinoState::Stun
        {
            continue;
        }
        for j in (i + 1)..len {
            if w.things[j].kind != ThingKind::Dino
                || !w.things[j].alive
                || w.things[j].state == DinoState::Poof
            {
                continue;
            }
            let dx = w.things[j].x - w.things[i].x;
            let dy = w.things[j].y - w.things[i].y;
            let d2 = dx * dx + dy * dy;
            let want = 0.62f32;
            if d2 > want * want || d2 < 1e-6 {
                continue;
            }
            let d = d2.sqrt();
            let push = (want - d) * 0.5;
            let ra = if w.things[i].dino_def().map(|x| x.swims).unwrap_or(false) {
                MOSA_R
            } else {
                0.28
            };
            let rb = if w.things[j].dino_def().map(|x| x.swims).unwrap_or(false) {
                MOSA_R
            } else {
                0.28
            };
            w.move_dino(i, -dx / d * push, -dy / d * push, ra);
            w.move_dino(j, dx / d * push, dy / d * push, rb);
        }
    }
}

fn spawn_fx(
    w: &mut World,
    spr: &'static str,
    x: f32,
    y: f32,
    h: f32,
    scale: f32,
    dur: f32,
    to: Option<(f32, f32, f32)>,
) {
    let id = w.alloc_id();
    w.things.push(Thing {
        id,
        kind: ThingKind::Fx,
        alive: true,
        x,
        y,
        spr,
        frame: 0,
        scale,
        v_off: scale / 2.0 - h,
        sink: 0.0,
        bright: true,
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
        flash: 0.0,
        stun: 0.0,
        hit_done: false,
        angle: 0.0,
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
        h,
        vh: 0.0,
        g: 0.0,
        size: scale,
        life: 0.0,
        dur,
        from: to.map(|_| (x, y, h)),
        to,
    });
}

#[allow(clippy::too_many_arguments)]
fn spawn_mote(
    w: &mut World,
    rng: &mut crate::math::Rng,
    spr: &'static str,
    x: f32,
    y: f32,
    h: f32,
    scale: f32,
    dur: f32,
    vx: f32,
    vy: f32,
    vh: f32,
    g: f32,
) {
    if w.motes >= MOTES_MAX || w.solid_at(x, y) {
        return;
    }
    w.motes += 1;
    let frame_count = if spr == "spray" { 3 } else { 1 };
    let id = w.alloc_id();
    w.things.push(Thing {
        id,
        kind: ThingKind::Fx,
        alive: true,
        x,
        y,
        spr,
        frame: rng.index(frame_count),
        scale,
        v_off: scale / 2.0 - h,
        sink: 0.0,
        bright: true,
        mote: true,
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
        flash: 0.0,
        stun: 0.0,
        hit_done: false,
        angle: 0.0,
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
        vx,
        vy,
        h,
        vh,
        g,
        size: scale,
        life: 0.0,
        dur,
        from: None,
        to: None,
    });
}

#[allow(clippy::too_many_arguments)]
fn burst(
    gs: &mut GameState,
    spr: &'static str,
    x: f32,
    y: f32,
    h: f32,
    n: usize,
    scale: f32,
    dur: f32,
    spd: f32,
    up: f32,
    g: f32,
) {
    let Some(ref mut w) = gs.world else {
        return;
    };
    for _ in 0..n {
        let a = gs.rng.next_f32() * TAU;
        let v = spd * (0.4 + gs.rng.next_f32() * 0.6);
        let sc = scale * (0.6 + gs.rng.next_f32() * 0.6);
        let dr = dur * (0.7 + gs.rng.next_f32() * 0.5);
        let vh = up * (gs.rng.next_f32() * 1.6 - 0.4);
        spawn_mote(
            w,
            &mut gs.rng,
            spr,
            x,
            y,
            h,
            sc,
            dr,
            a.cos() * v,
            a.sin() * v,
            vh,
            g,
        );
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HitSparkStyle {
    Normal,
    HeavyBite,
    Punish,
    Parry,
    Armor,
}

pub fn spawn_boom_fx(gs: &mut GameState, x: f32, y: f32, h: f32, scale: f32) {
    let Some(ref mut w) = gs.world else {
        return;
    };
    let id = w.alloc_id();
    w.things.push(Thing {
        id,
        kind: ThingKind::Fx,
        alive: true,
        x,
        y,
        spr: "boom",
        frame: 0,
        scale,
        v_off: scale / 2.0 - h,
        sink: 0.0,
        bright: true,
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
        flash: 0.0,
        stun: 0.0,
        hit_done: false,
        angle: 0.0,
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
        h,
        vh: 0.0,
        g: 0.0,
        size: scale,
        life: 0.0,
        dur: 0.24,
        from: None,
        to: None,
    });
}

fn spawn_phase_ember(gs: &mut GameState, bx: f32, by: f32, bh: f32) {
    let Some(ref mut w) = gs.world else {
        return;
    };
    if w.motes >= MOTES_MAX.saturating_sub(20) {
        return;
    }
    let a = gs.rng.next_f32() * TAU;
    let r = 0.25 + gs.rng.next_f32() * 0.40;
    let mh = bh * (0.65 + gs.rng.next_f32() * 0.35);
    let sc = 0.11 + gs.rng.next_f32() * 0.06;
    let vh = 0.75 + gs.rng.next_f32() * 0.45;
    spawn_mote(
        w,
        &mut gs.rng,
        "ember",
        bx + a.cos() * r,
        by + a.sin() * r,
        mh,
        sc,
        0.85,
        a.cos() * 0.22,
        a.sin() * 0.22,
        vh,
        -0.2,
    );
}

fn spawn_shockwave_ring(gs: &mut GameState, x: f32, y: f32) {
    let Some(ref mut w) = gs.world else {
        return;
    };
    for k in 0..16 {
        let a = k as f32 * (TAU / 16.0);
        let spr = if k & 1 == 0 { "spark" } else { "spray" };
        spawn_mote(
            w,
            &mut gs.rng,
            spr,
            x + a.cos() * 0.28,
            y + a.sin() * 0.28,
            0.08,
            0.22,
            0.58,
            a.cos() * 4.0,
            a.sin() * 4.0,
            0.35,
            1.4,
        );
    }
}

pub fn ko_burst(gs: &mut GameState, x: f32, y: f32, is_boss: bool) {
    burst(
        gs,
        "spark",
        x,
        y,
        0.48,
        if is_boss { 16 } else { 8 },
        if is_boss { 0.16 } else { 0.12 },
        if is_boss { 0.55 } else { 0.36 },
        if is_boss { 3.2 } else { 2.0 },
        1.8,
        3.0,
    );
    if is_boss {
        spawn_boom_fx(gs, x, y, 0.72, 1.05);
    }
}

pub fn hit_sparks(gs: &mut GameState, idx: usize, style: HitSparkStyle) {
    let (sx, sy, h) = {
        let Some(ref w) = gs.world else {
            return;
        };
        let t = &w.things[idx];
        let dx = gs.player.x - t.x;
        let dy = gs.player.y - t.y;
        let d = {
            let v = dx.hypot(dy);
            if v > 0.0 { v } else { 1.0 }
        };
        let out = 0.38f32.min(d * 0.42);
        let h = clamp(t.scale / 2.0 - t.v_off - t.sink, 0.15, 0.72);
        (t.x + dx / d * out, t.y + dy / d * out, h)
    };
    let rx = -gs.player.dir_y;
    let ry = gs.player.dir_x;
    match style {
        HitSparkStyle::Armor => {
            if let Some(ref mut w) = gs.world {
                for i in 0..10 {
                    let side = if i & 1 == 0 { 1.0 } else { -1.0 };
                    let v = 2.6 * (0.55 + gs.rng.next_f32() * 0.45);
                    let jitter = (gs.rng.next_f32() - 0.5) * 0.8;
                    let sc = 0.11 + gs.rng.next_f32() * 0.05;
                    let vh = 1.2 * (0.4 + gs.rng.next_f32() * 0.8);
                    spawn_mote(
                        w,
                        &mut gs.rng,
                        "glint",
                        sx,
                        sy,
                        h,
                        sc,
                        0.32,
                        rx * side * v + gs.player.dir_x * jitter,
                        ry * side * v + gs.player.dir_y * jitter,
                        vh,
                        3.2,
                    );
                }
            }
        }
        HitSparkStyle::Punish | HitSparkStyle::Parry => {
            burst(gs, "spark", sx, sy, h, 18, 0.14, 0.36, 2.7, 1.6, 3.0);
            spawn_boom_fx(gs, sx, sy, h, 0.56);
        }
        HitSparkStyle::HeavyBite => {
            burst(gs, "spark", sx, sy, h, 14, 0.14, 0.34, 2.5, 1.5, 3.0);
        }
        HitSparkStyle::Normal => {
            if let Some(ref mut w) = gs.world {
                for _ in 0..8 {
                    let side_v = (0.35 + gs.rng.next_f32() * 0.75) * 1.9;
                    let back_v = (gs.rng.next_f32() - 0.65) * 1.1;
                    let sc = 0.09 + gs.rng.next_f32() * 0.05;
                    let vh = 1.1 * (gs.rng.next_f32() * 1.4 - 0.2);
                    spawn_mote(
                        w,
                        &mut gs.rng,
                        "spark",
                        sx,
                        sy,
                        h,
                        sc,
                        0.30,
                        rx * side_v - gs.player.dir_x * back_v,
                        ry * side_v - gs.player.dir_y * back_v,
                        vh,
                        3.0,
                    );
                }
            }
        }
    }
}

/// Surface-, ceiling-, and tile-driven ambient + landmark particles (never tied to floor index).
fn tick_ambient_and_landmark_motes(gs: &mut GameState, dt: f32) {
    let px = gs.player.x;
    let py = gs.player.y;
    let Some(ref mut w) = gs.world else {
        return;
    };

    // Landmark beacons & torch embers
    w.landmark_mote_t += dt;
    if w.landmark_mote_t >= 0.38 {
        w.landmark_mote_t = 0.0;
        if w.motes < MOTES_MAX.saturating_sub(24) {
            let mut landmarks: Vec<(f32, f32, f32, &'static str, f32, f32, f32, f32)> = Vec::new();
            for t in &w.things {
                if !t.alive {
                    continue;
                }
                let d = (t.x - px).hypot(t.y - py);
                if t.kind == ThingKind::Exit && d < 16.0 {
                    landmarks.push((t.x, t.y, 0.22, "glint", 0.11, 1.2, 0.75, -0.15));
                } else if t.kind == ThingKind::Decor && t.spr == "torch" && d < 10.0 && gs.rng.next_f32() < 0.45 {
                    landmarks.push((t.x, t.y, 0.72, "ember", 0.075, 0.9, 0.55, -0.18));
                } else if t.kind == ThingKind::Item
                    && matches!(
                        t.item_type,
                        Some(ItemType::Key | ItemType::StarContainer | ItemType::HeartContainer)
                    )
                    && d < 10.0
                    && gs.rng.next_f32() < 0.45
                {
                    landmarks.push((t.x, t.y, 0.32, "glint", 0.085, 0.95, 0.32, -0.05));
                }
            }
            for (lx, ly, lh, spr, sc, dur, vh, g) in landmarks {
                if w.motes >= MOTES_MAX.saturating_sub(24) {
                    break;
                }
                let a = gs.rng.next_f32() * TAU;
                let r = gs.rng.next_f32() * 0.22;
                spawn_mote(
                    w,
                    &mut gs.rng,
                    spr,
                    lx + a.cos() * r,
                    ly + a.sin() * r,
                    lh,
                    sc,
                    dur,
                    a.cos() * 0.12,
                    a.sin() * 0.12,
                    vh,
                    g,
                );
            }
        }
    }

    // Surface/tile-driven biome ambient motes
    w.amb_mote_t += dt;
    if w.amb_mote_t >= 0.24 {
        w.amb_mote_t = 0.0;
        if w.motes < MOTES_MAX.saturating_sub(40) {
            let floor_key = w.floor_by_depth_keys[0].as_str();
            let ceil_key = w.def.ceil.as_str();
            let ceil_h = w.def.ceil_h.max(1.0);
            for _ in 0..6 {
                if w.motes >= MOTES_MAX.saturating_sub(40) {
                    break;
                }
                let a = gs.rng.next_f32() * TAU;
                let r = 2.5 + gs.rng.next_f32() * 7.0;
                let sx = px + a.cos() * r;
                let sy = py + a.sin() * r;
                if sx < 1.0 || sy < 1.0 || sx >= w.width as f32 - 1.0 || sy >= w.height as f32 - 1.0 {
                    continue;
                }
                let tx = sx as usize;
                let ty = sy as usize;
                let ti = ty * w.width + tx;
                if w.tiles[ti] != 0 {
                    continue;
                }
                let near_lava = (tx > 0 && w.tiles[ti - 1] == 4)
                    || (tx + 1 < w.width && w.tiles[ti + 1] == 4)
                    || (ty > 0 && w.tiles[ti - w.width] == 4)
                    || (ty + 1 < w.height && w.tiles[ti + w.width] == 4);
                let depth_here = w.depth[ti];
                if near_lava || floor_key == "ash" || floor_key == "plate" {
                    let mh = 0.15 + gs.rng.next_f32() * 0.65;
                    let vx = (gs.rng.next_f32() - 0.5) * 0.25;
                    let vy = (gs.rng.next_f32() - 0.5) * 0.25;
                    spawn_mote(w, &mut gs.rng, "ember", sx, sy, mh, 0.085, 1.5, vx, vy, 0.42, -0.12);
                    break;
                } else if (depth_here != DRY || floor_key == "water") && ceil_key != "sky" {
                    let mh = 0.30 + gs.rng.next_f32() * (ceil_h * 0.45).min(1.1);
                    let vx = (gs.rng.next_f32() - 0.5) * 0.22;
                    let vy = (gs.rng.next_f32() - 0.5) * 0.22;
                    spawn_mote(w, &mut gs.rng, "glint", sx, sy, mh, 0.075, 1.9, vx, vy, 0.10, 0.0);
                    break;
                } else if floor_key == "grass" || ceil_key == "temple" {
                    let mh = 0.55 + gs.rng.next_f32() * (ceil_h * 0.55).min(1.4);
                    let vx = (gs.rng.next_f32() - 0.5) * 0.18;
                    let vy = (gs.rng.next_f32() - 0.5) * 0.18;
                    spawn_mote(w, &mut gs.rng, "glint", sx, sy, mh, 0.065, 2.0, vx, vy, -0.06, 0.0);
                    break;
                }
            }
        }
    }
}

pub fn pickup_sparkle(gs: &mut GameState, idx: usize) {
    let (sx, sy, spr) = {
        let Some(ref w) = gs.world else {
            return;
        };
        let t = &w.things[idx];
        let dx = t.x - gs.player.x;
        let dy = t.y - gs.player.y;
        let d = dx.hypot(dy);
        let k = if d > 0.05 { 1.0 / d } else { 0.0 };
        let mut x = gs.player.x + if k > 0.0 { dx * k } else { gs.player.dir_x } * 0.95;
        let mut y = gs.player.y + if k > 0.0 { dy * k } else { gs.player.dir_y } * 0.95;
        if w.solid_at(x, y) {
            x = t.x;
            y = t.y;
        }
        let spr = if t.item_type == Some(ItemType::Meat) {
            "glintMeat"
        } else {
            "glint"
        };
        (x, y, spr)
    };
    burst(gs, spr, sx, sy, 0.32, 14, 0.09, 0.6, 0.75, 0.8, 0.9);
}

pub fn bow_wave(gs: &mut GameState, idx: usize, dt: f32) {
    let Some(ref mut w) = gs.world else {
        return;
    };
    let (pass, fx, fy, x, y, spd) = {
        let t = &mut w.things[idx];
        t.spray_t -= dt;
        if t.spray_t > 0.0 {
            return;
        }
        let pass = t.lunging > 0.0;
        t.spray_t = if pass { 0.05 } else { 0.1 };
        let fx = t.angle.cos();
        let fy = t.angle.sin();
        (
            pass,
            fx,
            fy,
            t.x + fx * 0.45,
            t.y + fy * 0.45,
            t.dino_def().map(|d| d.speed).unwrap_or(2.3),
        )
    };
    if w.depth_at(x, y) == DRY {
        return;
    }
    let run = spd * if pass { 1.3 } else { 0.4 };
    let wide = if pass { 1.5 } else { 0.8 };
    for side in [-1.0f32, 1.0f32] {
        let wv = side * wide * (0.4 + gs.rng.next_f32() * 0.9);
        let fwd = run * (0.6 + gs.rng.next_f32() * 0.6);
        let sc = (if pass { 0.2 } else { 0.14 }) * (0.6 + gs.rng.next_f32() * 0.7);
        let vh = (if pass { 1.5 } else { 0.9 }) * (0.5 + gs.rng.next_f32() * 0.8);
        spawn_mote(
            w,
            &mut gs.rng,
            "spray",
            x - fy * side * 0.15,
            y + fx * side * 0.15,
            0.02,
            sc,
            0.6,
            fx * fwd - fy * wv,
            fy * fwd + fx * wv,
            vh,
            4.5,
        );
    }
}

fn spawn_ember(gs: &mut GameState, idx: usize) {
    let Some(ref mut w) = gs.world else {
        return;
    };
    let t = &w.things[idx];
    let mx = t.x + t.angle.cos() * 0.9;
    let my = t.y + t.angle.sin() * 0.9;
    let a = gs.rng.next_f32() * TAU;
    let r = 1.4 + gs.rng.next_f32() * 0.9;
    let x = mx + a.cos() * r;
    let y = my + a.sin() * r;
    if w.solid_at(x, y) {
        return;
    }
    let h = SPINO_JAW + (gs.rng.next_f32() - 0.5) * 1.4;
    spawn_fx(w, "ember", x, y, h, 0.22, 0.42, Some((mx, my, SPINO_JAW)));
}

fn spawn_flame(gs: &mut GameState, idx: usize) {
    let Some(ref mut w) = gs.world else {
        return;
    };
    let t = &w.things[idx];
    let mx = t.x + t.angle.cos() * 0.9;
    let my = t.y + t.angle.sin() * 0.9;
    if w.solid_at(mx, my) {
        return;
    }
    let a = t.angle + (gs.rng.next_f32() - 0.5) * 0.12;
    let spd = 7.5;
    let reach = 1.5f32.max((gs.player.x - mx).hypot(gs.player.y - my));
    let id = w.alloc_id();
    w.things.push(Thing {
        id,
        kind: ThingKind::Fire,
        alive: true,
        x: mx,
        y: my,
        spr: "fire",
        frame: 0,
        scale: 0.55,
        v_off: 0.0,
        sink: 0.0,
        bright: true,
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
        flash: 0.0,
        stun: 0.0,
        hit_done: false,
        angle: 0.0,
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
        vx: a.cos() * spd,
        vy: a.sin() * spd,
        h: SPINO_JAW,
        vh: (0.5 - SPINO_JAW) / (reach / spd),
        g: 0.0,
        size: 0.55,
        life: 0.0,
        dur: 1.8,
        from: None,
        to: None,
    });
}

fn fire_cannons(gs: &mut GameState, idx: usize) {
    gs.emit_dino_sfx(idx, SfxKind::Cannon);
    gs.shake = gs.shake.max(12.0);
    let (hit, dx, dy, d) = {
        let Some(ref mut w) = gs.world else {
            return;
        };
        let (tx, ty, tang, hp, max_hp, reach, dmg) = {
            let t = &w.things[idx];
            let def = t.dino_def().unwrap();
            (t.x, t.y, t.angle, t.hp, t.max_hp, def.reach, def.dmg)
        };
        let fx = tang.cos();
        let fy = tang.sin();
        for s in [-1.0f32, 1.0f32] {
            let bx = tx + fx * 1.0 - fy * 0.75 * s;
            let by = ty + fy * 1.0 + fx * 0.75 * s;
            if !w.solid_at(bx, by) {
                spawn_fx(w, "boom", bx, by, 1.2, 1.1, 0.36, None);
            }
        }
        let dx = gs.player.x - tx;
        let dy = gs.player.y - ty;
        let d = {
            let v = dx.hypot(dy);
            if v > 0.0 { v } else { 1.0 }
        };
        let hit = d < reach + 0.6
            && (dx * fx + dy * fy) / d > 0.4
            && w.los_clear(tx, ty, gs.player.x, gs.player.y);
        let t = &mut w.things[idx];
        t.state = DinoState::Rest;
        t.t = 0.0;
        t.gun_cd = if hp < max_hp * 0.5 { 1.2 } else { 1.7 };
        (if hit { Some(dmg) } else { None }, dx, dy, d)
    };
    if let Some(dmg) = hit {
        crate::combat::hurt_player(gs, dmg);
        if let Some(ref w) = gs.world {
            for _ in 0..3 {
                w.move_circle_xy(
                    &mut gs.player.x,
                    &mut gs.player.y,
                    dx / d * 0.3,
                    dy / d * 0.3,
                    0.26,
                    false,
                    None,
                );
            }
        }
    }
}

pub fn update_effect(gs: &mut GameState, idx: usize, dt: f32) {
    let fire_hit = {
        let Some(ref mut w) = gs.world else {
            return;
        };
        let (kind, x, y, life, h, scale, mote, dur, from, to) = {
            let t = &mut w.things[idx];
            t.life += dt;
            if t.kind == ThingKind::Fire {
                t.x += t.vx * dt;
                t.y += t.vy * dt;
                t.h = 0.35f32.max(t.h + t.vh * dt);
                t.scale = 0.55 + (t.life * 0.7).min(0.5);
                t.v_off = t.scale / 2.0 - t.h;
                t.frame = ((t.life * 12.0) as usize) % 2;
            }
            (t.kind, t.x, t.y, t.life, t.h, t.scale, t.mote, t.dur, t.from, t.to)
        };
        if kind == ThingKind::Fire {
            if life > 1.8 || w.solid_at(x, y) || w.thing_collides(None, x, y, 0.08) {
                w.things[idx].alive = false;
                return;
            }
            if h < 1.2 && (x - gs.player.x).hypot(y - gs.player.y) < 0.45 + scale * 0.2 {
                w.things[idx].alive = false;
                true
            } else {
                false
            }
        } else {
            let u = life / dur.max(1e-4);
            if mote {
                let (nx, ny, nh) = {
                    let t = &mut w.things[idx];
                    t.x += t.vx * dt;
                    t.y += t.vy * dt;
                    t.vh -= t.g * dt;
                    t.h += t.vh * dt;
                    (t.x, t.y, t.h)
                };
                if u >= 1.0 || nh < 0.0 || nh > w.def.ceil_h.max(1.0) + 0.5 || w.solid_at(nx, ny) {
                    w.things[idx].alive = false;
                    w.motes = w.motes.saturating_sub(1);
                    return;
                }
                let t = &mut w.things[idx];
                t.scale = t.size * (1.0 - u * 0.75);
                t.v_off = t.scale / 2.0 - t.h;
            } else if u >= 1.0 {
                w.things[idx].alive = false;
            } else if let (Some(f), Some(to_p)) = (from, to) {
                let t = &mut w.things[idx];
                t.x = lerp(f.0, to_p.0, u);
                t.y = lerp(f.1, to_p.1, u);
                t.h = lerp(f.2, to_p.2, u);
                t.v_off = t.scale / 2.0 - t.h;
            } else {
                w.things[idx].frame = ((u * 3.0) as usize).min(2);
            }
            false
        }
    };
    if fire_hit {
        crate::combat::hurt_player(gs, 10.0);
    }
}

impl GameState {
    pub fn update(&mut self, dt: f32) {
        if self.mode != GameMode::Play || !dt.is_finite() || dt <= 0.0 {
            return;
        }
        // Freeze world simulation during Heart/Star Container celebration while HUD highlights the new slot.
        if let Some(ref mut fx) = self.upgrade_fx {
            fx.t += dt;
            self.input.look_dx = 0.0;
            self.input.look_dy = 0.0;
            if fx.t >= fx.dur {
                self.upgrade_fx = None;
            }
            return;
        }
        if self.impact_fx > 0.0 {
            self.impact_fx = (self.impact_fx - dt * 5.0).max(0.0);
        }
        // Brief tactile hitstop on Claw Parry & Punish Bite (keep camera look responsive).
        if self.hitstop > 0.0 {
            self.hitstop = (self.hitstop - dt).max(0.0);
            self.player.ang += self.input.look_dx * self.set.sens
                + self.input.pad_lx * PAD_YAW * self.set.pad_sens * dt;
            self.input.look_dx = 0.0;
            self.input.look_dy = 0.0;
            self.player.update_basis();
            if self.shake > 0.0 {
                self.shake = (self.shake - dt * 10.0).max(0.0);
            }
            return;
        }
        if let Some(ref mut w) = self.world {
            w.time += dt;
            if w.pack_pounce > 0.0 {
                w.pack_pounce -= dt;
            }
            if w.mosa_hold > 0.0 {
                w.mosa_hold -= dt;
            }
        } else {
            return;
        }

        // Look
        self.player.ang += self.input.look_dx * self.set.sens
            + self.input.pad_lx * PAD_YAW * self.set.pad_sens * dt;
        self.input.look_dx = 0.0;
        self.player.ang += self.input.turn_key * 2.8 * dt;
        self.player.update_basis();

        // Pitch look
        let invert_sign = if self.set.invert { -1.0 } else { 1.0 };
        self.player.look_pitch = clamp(
            self.player.look_pitch
                - (self.input.look_dy * self.set.sens
                    + self.input.pad_ly * PAD_PITCH * self.set.pad_sens * dt)
                    * invert_sign
                    * 38.0,
            -80.0,
            80.0,
        );
        self.input.look_dy = 0.0;
        self.player.look_pitch = clamp(
            self.player.look_pitch + self.input.pitch_key * 90.0 * dt,
            -80.0,
            80.0,
        );
        if self.input.pitch_center {
            self.player.look_pitch = 0.0;
            self.input.pitch_center = false;
        }

        // Walk / swim
        let mut fwd = self.input.fwd + self.input.pad_fwd;
        let mut strafe = self.input.strafe + self.input.pad_strafe;
        let mag = fwd.hypot(strafe);
        if mag > 1.0 {
            fwd /= mag;
            strafe /= mag;
        }
        let deep = self
            .world
            .as_ref()
            .unwrap()
            .depth_at(self.player.x, self.player.y)
            == DEEP;
        let bite_state = match self.player.atk {
            Some(a) if a.kind == crate::world::AttackKind::Bite => Some((a.t, a.at)),
            _ => None,
        };
        let bite_slow = match bite_state {
            Some((t, at)) if t < at => 0.72,
            Some(_) => 0.58,
            None => 1.0,
        };
        let speed = 3.15 * bite_slow * if deep { SWIM_SPEED } else { 1.0 };
        let mx = (self.player.dir_x * fwd + self.player.plane_x / FOV * strafe) * speed * dt;
        let my = (self.player.dir_y * fwd + self.player.plane_y / FOV * strafe) * speed * dt;
        if mx != 0.0 || my != 0.0 {
            let w = self.world.as_ref().unwrap();
            w.move_circle_xy(
                &mut self.player.x,
                &mut self.player.y,
                mx,
                my,
                0.26,
                false,
                None,
            );
            w.resolve_player_dino_collision(&mut self.player.x, &mut self.player.y, 0.26, mx, my);
        }
        // Slight forward lunge during Bite pre-snap so 2x punishes connect crisply in 3rd-person,
        // while still respecting living dino/boss bodies so Rex cannot phase through them.
        if let Some((t, at)) = bite_state {
            if t < at {
                let lunge_spd = if deep { 0.95 } else { 1.8 };
                let ldx = self.player.dir_x * lunge_spd * dt;
                let ldy = self.player.dir_y * lunge_spd * dt;
                let w = self.world.as_ref().unwrap();
                w.move_circle_xy(
                    &mut self.player.x,
                    &mut self.player.y,
                    ldx,
                    ldy,
                    0.26,
                    false,
                    None,
                );
                w.resolve_player_dino_collision(&mut self.player.x, &mut self.player.y, 0.26, ldx, ldy);
            }
        }
        // Apply gentle lava-wall repel impulse
        if self.player.lava_push_x.abs() > 0.01 || self.player.lava_push_y.abs() > 0.01 {
            let lpx = self.player.lava_push_x * dt;
            let lpy = self.player.lava_push_y * dt;
            let w = self.world.as_ref().unwrap();
            w.move_circle_xy(
                &mut self.player.x,
                &mut self.player.y,
                lpx,
                lpy,
                0.26,
                false,
                None,
            );
            w.resolve_player_dino_collision(&mut self.player.x, &mut self.player.y, 0.26, lpx, lpy);
            let decay = (-dt * 14.0).exp();
            self.player.lava_push_x *= decay;
            self.player.lava_push_y *= decay;
            if self.player.lava_push_x.hypot(self.player.lava_push_y) < 0.02 {
                self.player.lava_push_x = 0.0;
                self.player.lava_push_y = 0.0;
            }
        }
        // Lava walls hurt on contact and very lightly push the player clear
        if self.mode == GameMode::Play && self.player.inv_t <= 0.0 {
            let lava_norm = self
                .world
                .as_ref()
                .and_then(|w| w.lava_touch_normal(self.player.x, self.player.y, 0.285));
            if let Some((nx, ny)) = lava_norm {
                self.push_sfx(SfxKind::LavaBurn);
                crate::combat::hurt_player(self, 10.0);
                if self.mode != GameMode::Play {
                    return;
                }
                // Very light repel (~2.0 / 14.0 ≈ 0.14 tiles total) — clears the 0.285 touch skin
                // without bouncing the player across a 1-tile lava corridor.
                self.player.lava_push_x = nx * 2.0;
                self.player.lava_push_y = ny * 2.0;
                self.tip("lava_wall", "Searing lava wall!");
            }
        }
        self.player.moving = fwd.hypot(strafe).min(1.0);

        if deep != self.player.was_deep {
            self.player.was_deep = deep;
            self.push_sfx(SfxKind::Splash(deep));
            let swam_yet = {
                let w = self.world.as_mut().unwrap();
                let prev = w.swam_yet;
                if deep && !prev {
                    w.swam_yet = true;
                }
                prev
            };
            if deep && !swam_yet {
                self.say("Deep water: slow going out here.", false);
            }
        }
        let target_swim = if deep { 1.0 } else { 0.0 };
        self.player.swim += (target_swim - self.player.swim) * (dt * 6.0).min(1.0);

        // Head bob & eye height
        self.player.bob_phase += dt
            * lerp(
                4.2 + self.player.moving * 7.0,
                1.9 + self.player.moving * 2.6,
                self.player.swim,
            );
        let bob_amt = lerp(
            self.player.moving * 2.6,
            4.0 + self.player.moving * 6.0,
            self.player.swim,
        );
        let shake_off = if self.shake > 0.0 {
            (self.rng.next_f32() - 0.5) * self.shake
        } else {
            0.0
        };
        self.player.shake_off = shake_off;
        let bob = self.player.bob_phase.sin() * bob_amt + shake_off;
        self.player.pitch = self.player.look_pitch + bob;
        self.player.eye = lerp(
            0.5,
            SWIM_EYE + self.player.bob_phase.sin() * SWIM_EYE_BOB,
            self.player.swim,
        );

        self.sync_cam_opts();
        let view_dir = if self.set.behind { 1.0 } else { -1.0 };
        self.player.view = clamp(self.player.view + view_dir * dt * 3.0, 0.0, 1.0);
        let desired_back = self.set.behind_dist.clamp(BEHIND_BACK_MIN, BEHIND_BACK_MAX);
        match self.set.behind_cam_mode {
            crate::storage::BehindCamMode::Translucent
            | crate::storage::BehindCamMode::Peephole => {
                self.player.cam_ang = self.player.ang;
                self.player.cam_hold_t = 0.0;
                self.player.cam_back = desired_back;
            }
            crate::storage::BehindCamMode::SteadyArm => {
                const MAX_LAG: f32 = 0.26;
                let diff = wrap_angle(self.player.ang - self.player.cam_ang);
                if diff > MAX_LAG {
                    self.player.cam_ang = self.player.ang - MAX_LAG;
                } else if diff < -MAX_LAG {
                    self.player.cam_ang = self.player.ang + MAX_LAG;
                }
                let diff2 = wrap_angle(self.player.ang - self.player.cam_ang);
                let rate = 4.5 + self.player.moving * 3.5;
                self.player.cam_ang += diff2 * (dt * rate).min(1.0);
                let (bx, by) = (self.player.cam_ang.cos(), self.player.cam_ang.sin());
                let target_back = crate::render::spring_arm_back_dir(
                    &self.player,
                    self.world.as_ref().unwrap(),
                    bx,
                    by,
                    desired_back,
                );
                if target_back < self.player.cam_back {
                    if self.player.cam_back - target_back > 0.02 {
                        self.player.cam_hold_t = 0.55;
                    }
                    self.player.cam_back = target_back;
                } else if self.player.cam_hold_t > 0.0 {
                    self.player.cam_hold_t = (self.player.cam_hold_t - dt).max(0.0);
                } else {
                    self.player.cam_back = (self.player.cam_back
                        + (target_back - self.player.cam_back) * (dt * 2.4).min(1.0))
                        .min(target_back);
                }
            }
            crate::storage::BehindCamMode::SpringArm => {
                self.player.cam_ang = self.player.ang;
                let target_back = crate::render::spring_arm_back_dir(
                    &self.player,
                    self.world.as_ref().unwrap(),
                    self.player.dir_x,
                    self.player.dir_y,
                    desired_back,
                );
                if target_back < self.player.cam_back {
                    self.player.cam_back = target_back;
                } else {
                    self.player.cam_back = (self.player.cam_back
                        + (target_back - self.player.cam_back) * (dt * 7.5).min(1.0))
                        .min(target_back);
                }
            }
        }
        let fp_target = if crate::render::is_first_person_effective(
            &self.player,
            self.world.as_ref().unwrap(),
        ) {
            1.0
        } else {
            0.0
        };
        if self.player.fp_arms < fp_target {
            self.player.fp_arms = (self.player.fp_arms + dt * 10.0).min(fp_target);
        } else if self.player.fp_arms > fp_target {
            self.player.fp_arms = (self.player.fp_arms - dt * 10.0).max(fp_target);
        }

        let stroke = (self.player.bob_phase / PI).floor() as i32;
        if stroke != self.player.stroke {
            self.player.stroke = stroke;
            let side = if stroke.rem_euclid(2) != 0 { 1 } else { -1 };
            if deep && self.player.moving > 0.1 && self.player.swim > 0.5 {
                self.push_sfx(SfxKind::Swish(side));
            } else if !deep && self.player.moving > 0.15 {
                let surface = if let Some(ref w) = self.world {
                    match w.floor_key_at(self.player.x, self.player.y) {
                        "water" | "deep" => 1,
                        "ash" => 2,
                        "tile" => 3,
                        "plate" => 4,
                        "wood" => 5,
                        "mud" => 6,
                        _ => 0,
                    }
                } else {
                    0
                };
                self.push_sfx(SfxKind::Step(surface, side));
            }
        }

        if self.shake > 0.0 {
            self.shake = (self.shake - dt * 26.0).max(0.0);
        }
        if self.player.inv_t > 0.0 {
            self.player.inv_t -= dt;
        }
        if self.hit_fx > 0.0 {
            self.hit_fx -= dt * 2.2;
        }
        if self.heal_fx > 0.0 {
            self.heal_fx -= dt * 2.2;
        }
        if self.roar_fx > 0.0 {
            self.roar_fx -= dt * 1.6;
        }

        // Attack timing
        let resolve = if let Some(ref mut a) = self.player.atk {
            a.t += dt;
            let res = if !a.done && a.t >= a.at {
                a.done = true;
                Some(*a)
            } else {
                None
            };
            if a.t >= a.dur {
                self.player.atk = None;
            }
            res
        } else {
            None
        };
        if let Some(a) = resolve {
            crate::combat::resolve_attack(self, a);
        }
        // 140ms attack input buffer
        if let Some((buf_kind, mut ttl)) = self.player.atk_buf {
            if self.player.atk.is_none() {
                self.player.atk_buf = None;
                crate::combat::attack(self, buf_kind);
            } else {
                ttl -= dt;
                self.player.atk_buf = if ttl > 0.0 { Some((buf_kind, ttl)) } else { None };
            }
        }

        // Doors: open only on bump or attack strike, and auto-close after Rex & dinos clear them.
        let mut door_msgs = Vec::new();
        let mut door_sfx = false;
        let mut door_close_sfx = false;
        let mut door_locked_sfx = false;
        let move_mag = mx.hypot(my);
        let (mdx, mdy) = if move_mag > 1e-4 {
            (mx / move_mag, my / move_mag)
        } else {
            (0.0, 0.0)
        };
        {
            let w = self.world.as_mut().unwrap();
            let px = self.player.x;
            let py = self.player.y;
            let gw = w.width;
            let outdoor = w.is_outdoor;
            let boss_key = w.boss_key;
            let has_keys = self.player.keys > 0;
            let has_open_door = w.doors.values().any(|d| d.open > 0.0);
            // Collect living dino positions only when at least one door is open.
            let dino_pos: Vec<(f32, f32)> = if has_open_door {
                w.things
                    .iter()
                    .filter(|t| t.kind == ThingKind::Dino && t.alive && t.state != DinoState::Poof)
                    .map(|t| (t.x, t.y))
                    .collect()
            } else {
                Vec::new()
            };
            let mut bump_open_seeds = Vec::new();
            let mut bump_locked_seeds = Vec::new();
            for (&i, d) in w.doors.iter() {
                let gx = (i % gw) as f32;
                let gy = (i / gw) as f32;
                let dcx = gx + 0.5;
                let dcy = gy + 0.5;
                let dx2 = dcx - px;
                let dy2 = dcy - py;
                let dd = dx2.hypot(dy2);
                let cx = px.clamp(gx, gx + 1.0);
                let cy = py.clamp(gy, gy + 1.0);
                let edge_d = (px - cx).hypot(py - cy);
                let pressing = move_mag > 1e-4
                    && ((mdx * dx2 + mdy * dy2) / dd.max(1e-4) > 0.35 || edge_d < 0.28);
                let bumping = d.open < 1.0 && !d.moving && edge_d < 0.34 && pressing;
                if bumping {
                    if d.locked && !has_keys {
                        if !d.nagged {
                            bump_locked_seeds.push(i);
                        }
                    } else {
                        bump_open_seeds.push((i, d.locked));
                    }
                }
            }

            let gh = w.height;
            for seed in bump_locked_seeds {
                let group = linked_door_group(&w.doors, gw, gh, seed, true);
                let mut any_new = false;
                for gi in group {
                    if let Some(d) = w.doors.get_mut(&gi) {
                        if !d.nagged {
                            d.nagged = true;
                            any_new = true;
                        }
                    }
                }
                if any_new {
                    door_locked_sfx = true;
                    let hint = if boss_key {
                        "The boss has the bone key."
                    } else {
                        "Find the bone key."
                    };
                    door_msgs.push(if outdoor {
                        format!("Locked bone gate. {hint}")
                    } else {
                        format!("Locked. {hint}")
                    });
                }
            }
            for (seed, was_locked) in bump_open_seeds {
                let group = linked_door_group(&w.doors, gw, gh, seed, was_locked);
                let mut unlocked_any = false;
                let mut started_any = false;
                for gi in group {
                    if let Some(d) = w.doors.get_mut(&gi) {
                        if d.open < 1.0 && !d.moving {
                            d.moving = true;
                            d.close_t = 0.0;
                            started_any = true;
                            if d.locked {
                                d.locked = false;
                                unlocked_any = true;
                            }
                        }
                    }
                }
                if started_any {
                    door_sfx = true;
                }
                if unlocked_any {
                    door_msgs.push(
                        if outdoor {
                            "The bone gate unlatches!"
                        } else {
                            "The bone key fits!"
                        }
                        .to_string(),
                    );
                }
            }

            // Compute directly-occupied door tiles, then propagate across linked door groups.
            let mut held_open: std::collections::HashSet<usize> = std::collections::HashSet::new();
            let direct_occ: Vec<(usize, bool)> = w
                .doors
                .iter()
                .filter_map(|(&i, d)| {
                    if d.open <= 0.0 {
                        return None;
                    }
                    let dcx = (i % gw) as f32 + 0.5;
                    let dcy = (i / gw) as f32 + 0.5;
                    let dd = (dcx - px).hypot(dcy - py);
                    let occupied = dd < 1.25
                        || dino_pos
                            .iter()
                            .any(|&(ox, oy)| (ox - dcx).hypot(oy - dcy) < 0.95);
                    if occupied {
                        Some((i, d.locked))
                    } else {
                        None
                    }
                })
                .collect();
            for (oi, locked) in direct_occ {
                for gi in linked_door_group(&w.doors, gw, gh, oi, locked) {
                    held_open.insert(gi);
                }
            }

            for (&i, d) in w.doors.iter_mut() {
                if d.moving {
                    d.open = (d.open + dt * 2.2).min(1.0);
                    if d.open >= 1.0 {
                        d.moving = false;
                        d.close_t = 1.6;
                    }
                } else if d.open > 0.0 {
                    if held_open.contains(&i) {
                        d.close_t = 1.6;
                        if d.open < 1.0 {
                            d.moving = true;
                            door_sfx = true;
                        }
                    } else if d.close_t > 0.0 {
                        d.close_t -= dt;
                    } else {
                        if d.open >= 1.0 {
                            door_close_sfx = true;
                        }
                        d.open = (d.open - dt * 1.6).max(0.0);
                        if d.open == 0.0 {
                            d.nagged = false;
                        }
                    }
                }
            }
        }
        if door_sfx {
            self.push_sfx(SfxKind::Door);
        }
        if door_close_sfx {
            self.push_sfx(SfxKind::DoorClose);
        }
        if door_locked_sfx {
            self.push_sfx(SfxKind::DoorLocked);
        }
        for msg in door_msgs {
            self.say(msg, false);
        }

        // Things
        let count = self.world.as_ref().unwrap().things.len();
        let mut hit_exit = false;
        for i in 0..count {
            let (kind, alive, spr) = {
                let w = self.world.as_ref().unwrap();
                let t = &w.things[i];
                (t.kind, t.alive, t.spr)
            };
            if !alive {
                continue;
            }
            match kind {
                ThingKind::Dino => {
                    update_dino(self, i, dt);
                    if self.mode != GameMode::Play {
                        return;
                    }
                }
                ThingKind::Fire | ThingKind::Fx => {
                    update_effect(self, i, dt);
                    if self.mode != GameMode::Play {
                        return;
                    }
                }
                ThingKind::Item => {
                    let do_pick = {
                        let w = self.world.as_mut().unwrap();
                        let t = &mut w.things[i];
                        t.bob += dt * 3.0;
                        if let Some(it) = t.item_type {
                            t.v_off = it.def().v_off + t.bob.sin() * 0.04;
                        }
                        (t.x - self.player.x).hypot(t.y - self.player.y) < 0.62
                    };
                    if do_pick {
                        crate::combat::pickup(self, i);
                    }
                }
                ThingKind::Exit => {
                    let (wt, tx, ty) = {
                        let w = self.world.as_mut().unwrap();
                        let wt = w.time;
                        let t = &mut w.things[i];
                        t.frame = ((wt * 4.0) as usize) % 2;
                        (wt, t.x, t.y)
                    };
                    let _ = wt;
                    if (tx - self.player.x).hypot(ty - self.player.y) < 0.7 {
                        hit_exit = true;
                    }
                }
                ThingKind::Tree => {
                    let w = self.world.as_mut().unwrap();
                    let wt = w.time;
                    let t = &mut w.things[i];
                    t.frame = ((wt * 1.45 + t.bob) as usize) % 2;
                }
                _ => {
                    if spr == "torch" || spr == "exit" {
                        let w = self.world.as_mut().unwrap();
                        let wt = w.time;
                        w.things[i].frame = ((wt * 6.0) as usize) % 2;
                    }
                }
            }
        }
        if hit_exit && self.mode == GameMode::Play {
            self.level_clear();
        }
        if self.mode == GameMode::Play {
            crate::combat::tick_triggers(self, dt);
            tick_ambient_and_landmark_motes(self, dt);
        }

        if let Some(ref mut w) = self.world {
            separate(w);

            // Music heat
            let mut hunting = 0.0f32;
            let p_depth = w.depth_at(self.player.x, self.player.y);
            for t in &w.things {
                if t.kind == ThingKind::Dino
                    && t.alive
                    && t.state != DinoState::Sleep
                    && t.state != DinoState::Poof
                {
                    let swims = t.dino_def().map(|d| d.swims).unwrap_or(false);
                    let range = if swims && p_depth == DRY { 5.0 } else { 14.0 };
                    if (t.x - self.player.x).hypot(t.y - self.player.y) < range {
                        hunting += if t.is_boss { 2.0 } else { 1.0 };
                    }
                }
            }
            self.music_heat +=
                (clamp(hunting / 3.0, 0.0, 1.0) - self.music_heat) * (dt * 1.5).min(1.0);

            // Fog of war
            let px = self.player.x as isize;
            let py = self.player.y as isize;
            let gw = w.width;
            let gh = w.height;
            for y in (py - 4)..=(py + 4) {
                for x in (px - 4)..=(px + 4) {
                    if x < 0 || y < 0 || x >= gw as isize || y >= gh as isize {
                        continue;
                    }
                    let dx = x as f32 - self.player.x;
                    let dy = y as f32 - self.player.y;
                    if dx * dx + dy * dy < 22.0 {
                        w.seen[y as usize * gw + x as usize] = 1;
                    }
                }
            }

            w.resolve_player_dino_collision(
                &mut self.player.x,
                &mut self.player.y,
                0.26,
                self.player.dir_x,
                self.player.dir_y,
            );
            if !(w.prune_at > w.time) {
                w.prune_at = w.time + 1.0;
                w.prune_effects();
            }
        }

        for i in (0..self.msgs.len()).rev() {
            self.msgs[i].t += dt;
            if self.msgs[i].t > self.msgs[i].life {
                self.msgs.remove(i);
            }
        }
    }
}

/// Attempt to open a door cell (called when the player strikes a door with Claw or Bite).
/// Collect all orthogonally connected door tiles matching `match_locked` so multi-tile doors
/// (`==` or `KK`) open, unlock, hold open, and close together in unison.
fn linked_door_group(
    doors: &std::collections::HashMap<usize, crate::world::Door>,
    gw: usize,
    gh: usize,
    start: usize,
    match_locked: bool,
) -> Vec<usize> {
    let mut group = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let mut stack = vec![start];
    while let Some(idx) = stack.pop() {
        if !seen.insert(idx) {
            continue;
        }
        let Some(d) = doors.get(&idx) else {
            continue;
        };
        if d.locked != match_locked {
            continue;
        }
        group.push(idx);
        let x = idx % gw;
        let y = idx / gw;
        if x > 0 {
            stack.push(idx - 1);
        }
        if x + 1 < gw {
            stack.push(idx + 1);
        }
        if y > 0 {
            stack.push(idx - gw);
        }
        if y + 1 < gh {
            stack.push(idx + gw);
        }
    }
    group
}

pub fn try_open_door_cell(gs: &mut GameState, door_idx: usize) {
    let mut msg: Option<String> = None;
    let mut play_sfx = false;
    let mut locked_sfx = false;
    {
        let Some(ref mut w) = gs.world else {
            return;
        };
        let gw = w.width;
        let gh = w.height;
        let outdoor = w.is_outdoor;
        let boss_key = w.boss_key;
        let has_keys = gs.player.keys > 0;
        let Some(start_d) = w.doors.get(&door_idx).cloned() else {
            return;
        };
        let group = linked_door_group(&w.doors, gw, gh, door_idx, start_d.locked);
        if start_d.open >= 1.0 {
            for gi in group {
                if let Some(d) = w.doors.get_mut(&gi) {
                    d.close_t = 1.6;
                }
            }
            return;
        }
        if start_d.locked && !has_keys {
            let mut any_new = false;
            for gi in group {
                if let Some(d) = w.doors.get_mut(&gi) {
                    if !d.nagged {
                        d.nagged = true;
                        any_new = true;
                    }
                }
            }
            if any_new {
                locked_sfx = true;
                let hint = if boss_key {
                    "The boss has the bone key."
                } else {
                    "Find the bone key."
                };
                msg = Some(if outdoor {
                    format!("Locked bone gate. {hint}")
                } else {
                    format!("Locked. {hint}")
                });
            }
        } else {
            let mut unlocked = false;
            for gi in group {
                if let Some(d) = w.doors.get_mut(&gi) {
                    if !d.moving && d.open < 1.0 {
                        play_sfx = true;
                    }
                    d.moving = true;
                    d.close_t = 0.0;
                    if d.locked {
                        d.locked = false;
                        unlocked = true;
                    }
                }
            }
            if unlocked {
                msg = Some(
                    if outdoor {
                        "The bone gate unlatches!"
                    } else {
                        "The bone key fits!"
                    }
                    .to_string(),
                );
            }
        }
    }
    if play_sfx {
        gs.push_sfx(SfxKind::Door);
    }
    if locked_sfx {
        gs.push_sfx(SfxKind::DoorLocked);
    }
    if let Some(m) = msg {
        gs.say(m, false);
    }
}
