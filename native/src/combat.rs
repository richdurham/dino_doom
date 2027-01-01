use std::f32::consts::{PI, TAU};

use crate::constants::{is_boss_tile, DinoType, ItemType};
use crate::events::SfxKind;
use crate::levels::{ExitGoal, SpawnAt, TriggerCond};
use crate::math::clamp;
use crate::world::{
    dino_tile_spec, item_tile_spec, AttackKind, AttackState, DinoState, GameMode, GameState,
    ThingKind, World,
};

fn dino_char(dt: DinoType, is_boss: bool) -> char {
    match (dt, is_boss) {
        (DinoType::Raptor, _) => 'r',
        (DinoType::Trike, _) => 't',
        (DinoType::Ptero, _) => 'p',
        (DinoType::Carnotaurus, true) => 'C',
        (DinoType::Carnotaurus, false) => 'c',
        (DinoType::Borealosuchus, _) => 'b',
        (DinoType::Mosasaurus, _) => 'v',
        (DinoType::King, _) => 'X',
        (DinoType::Spino, _) => 'S',
    }
}

pub fn charge_roar(gs: &mut GameState, amt: f32) {
    if amt <= 0.0 || gs.player.roars >= gs.player.max_roars {
        if gs.player.roars >= gs.player.max_roars {
            gs.player.roar_meter = 0.0;
        }
        return;
    }
    gs.player.roar_meter += amt;
    let mut gained = false;
    while gs.player.roar_meter >= 1.0 && gs.player.roars < gs.player.max_roars {
        gs.player.roar_meter -= 1.0;
        gs.player.roars += 1;
        gained = true;
    }
    if gs.player.roars >= gs.player.max_roars {
        gs.player.roar_meter = 0.0;
    }
    if gained {
        gs.push_sfx(SfxKind::RoarReady);
        gs.say("Roar recharged!", false);
    }
}

pub fn goal_done(w: &World) -> bool {
    match w.goal {
        ExitGoal::Boss => {
            let alive_boss = w.things.iter().any(|t| {
                t.kind == ThingKind::Dino && t.is_boss && t.alive && t.state != DinoState::Poof
            });
            let pending_boss = w
                .triggers
                .iter()
                .any(|tr| !tr.fired && is_boss_tile(tr.def.spawn_ch));
            !alive_boss && !pending_boss
        }
        ExitGoal::Dinos => w.scared >= w.dinos_total,
        ExitGoal::Eggs => w.eggs >= w.eggs_total,
        ExitGoal::None => true,
    }
}

pub fn boss_fury(hp: f32, max_hp: f32, overheat: bool) -> f32 {
    if overheat {
        1.0
    } else {
        clamp((0.8 - hp / max_hp.max(1.0)) / 0.4, 0.0, 1.0)
    }
}

pub fn check_goal(gs: &mut GameState) {
    let reveal = {
        let Some(ref mut w) = gs.world else {
            return;
        };
        if w.goal_met || !goal_done(w) {
            return;
        }
        w.goal_met = true;
        if let Some(ei) = w.exit_idx {
            w.things[ei].alive = true;
            let sx = w.things[ei].x as usize;
            let sy = w.things[ei].y as usize;
            if sx < w.width && sy < w.height {
                let idx = sy * w.width + sx;
                w.seen[idx] = 1;
            }
            true
        } else {
            false
        }
    };
    if reveal {
        gs.push_sfx(SfxKind::ExitOpen);
        gs.say("The exit footprint has appeared — check the map!", true);
    }
}

pub fn attack(gs: &mut GameState, kind: AttackKind) {
    if gs.mode != GameMode::Play || gs.upgrade_fx.is_some() {
        return;
    }
    if gs.player.atk.is_some() {
        gs.player.atk_buf = Some((kind, 0.14));
        return;
    }
    let is_bite = kind == AttackKind::Bite;
    gs.player.atk = Some(AttackState {
        kind,
        t: 0.0,
        done: false,
        dur: if is_bite { 0.64 } else { 0.34 },
        at: if is_bite { 0.24 } else { 0.12 },
        reach: if is_bite { 1.45 } else { 1.15 },
        arc: if is_bite { 0.72 } else { 0.56 },
        dmg: if is_bite { 48.0 } else { 22.0 },
        max_targets: if is_bite { 2 } else { 3 },
    });
    gs.push_sfx(if is_bite { SfxKind::Bite } else { SfxKind::Claw });
}

pub fn resolve_attack(gs: &mut GameState, a: AttackState) {
    let mut candidates: Vec<(usize, f32, f32)> = Vec::new();
    if let Some(ref w) = gs.world {
        for (i, t) in w.things.iter().enumerate() {
            if t.kind != ThingKind::Dino || !t.alive || t.state == DinoState::Poof {
                continue;
            }
            let dx = t.x - gs.player.x;
            let dy = t.y - gs.player.y;
            let d = dx.hypot(dy);
            if d > a.reach + t.scale * 0.28 {
                continue;
            }
            let denom = if d > 0.0 { d } else { 1.0 };
            let dot = (dx * gs.player.dir_x + dy * gs.player.dir_y) / denom;
            if dot < a.arc {
                continue;
            }
            if !w.los_clear(gs.player.x, gs.player.y, t.x, t.y) {
                continue;
            }
            candidates.push((i, d, dot));
        }
    }
    // Hit closest, best-centered enemies first regardless of spawn order.
    candidates.sort_by(|x, y| (x.1 - x.2 * 0.45).total_cmp(&(y.1 - y.2 * 0.45)));
    candidates.truncate(a.max_targets);

    let mut hits = 0usize;
    let mut punished = false;
    for (idx, _, _) in candidates {
        let punish = a.kind == AttackKind::Bite
            && gs
                .world
                .as_ref()
                .and_then(|w| w.things.get(idx))
                .map(crate::ai::dino_committed)
                .unwrap_or(false);
        let dmg = if punish { a.dmg * 2.0 } else { a.dmg };
        hurt_dino(gs, idx, dmg, a.kind, punish);
        if punish {
            punished = true;
        }
        hits += 1;
    }

    if hits > 0 {
        let amt = if punished {
            10.5
        } else if a.kind == AttackKind::Bite {
            7.0
        } else {
            3.5
        };
        gs.shake = gs.shake.max(amt);
    }

    // Striking a closed door opens it (or triggers the locked-gate message).
    let mut strike_doors = Vec::new();
    if let Some(ref w) = gs.world {
        let gw = w.width;
        for (&di, d) in &w.doors {
            if d.open >= 1.0 {
                continue;
            }
            let cx = (di % gw) as f32 + 0.5;
            let cy = (di / gw) as f32 + 0.5;
            let dx = cx - gs.player.x;
            let dy = cy - gs.player.y;
            let dist = dx.hypot(dy);
            if dist > a.reach + 0.55 {
                continue;
            }
            let denom = if dist > 0.0 { dist } else { 1.0 };
            let dot = (dx * gs.player.dir_x + dy * gs.player.dir_y) / denom;
            if dot < a.arc {
                continue;
            }
            let check_d = (dist - 0.55).max(0.0);
            if check_d <= 0.0 || w.walls_clear(gs.player.x, gs.player.y, gs.player.x + dx / denom * check_d, gs.player.y + dy / denom * check_d) {
                strike_doors.push(di);
            }
        }
    }
    for di in strike_doors {
        crate::ai::try_open_door_cell(gs, di);
    }
    // Empty-air swings rely on the natural Claw/Bite whoosh (no cartoonish whiff bonk).
}

pub fn hurt_dino(gs: &mut GameState, idx: usize, dmg: f32, kind: AttackKind, punish: bool) {
    let (dtype, was_sleep, was_stunned, is_boss, hp_after, voice, interrupt, armored, push_vec) = {
        let Some(ref mut w) = gs.world else {
            return;
        };
        let t = &mut w.things[idx];
        let Some(dt) = t.dino_type else {
            return;
        };
        let mut final_dmg = dmg;
        if dt == DinoType::Trike {
            let diff = crate::math::wrap_angle((gs.player.y - t.y).atan2(gs.player.x - t.x) - t.angle);
            if diff.abs() < PI * 0.35 {
                final_dmg = dmg * 0.6;
            }
        } else if dt == DinoType::Borealosuchus {
            let diff = crate::math::wrap_angle((gs.player.y - t.y).atan2(gs.player.x - t.x) - t.angle);
            if diff.abs() <= PI * 0.65 {
                final_dmg = dmg * 0.65;
            }
        }
        let armored = final_dmg < dmg - 0.01;
        let hp_before = t.hp.max(0.0);
        t.hp -= final_dmg;
        t.flash = 0.16;
        let actual_dmg = final_dmg.min(hp_before);

        let was_sleep = t.state == DinoState::Sleep;
        let was_stunned = t.state == DinoState::Stun;
        let is_boss = t.is_boss;
        let voice = dt.def().voice;
        let mut interrupt = false;
        if kind == AttackKind::Claw
            && t.hp > 0.0
            && !(t.int_cd > 0.0)
            && t.state != DinoState::Stun
            && crate::ai::dino_telegraphing(t)
        {
            t.int_cd = 1.8;
            t.parry_t = 1.25;
            t.tell = 0.0;
            t.hit_done = true;
            t.pawing = 0.0;
            t.crouch = 0.0;
            t.coil = 0.0;
            t.rearing = 0.0;
            t.stomp_t = 0.0;
            t.inhale = 0.0;
            t.aim = 0.0;
            if dt == DinoType::Spino {
                t.fire_cd = t.fire_cd.max(1.5);
            }
            if dt == DinoType::Ptero {
                t.swoop = 0.0;
                t.v_off = dt.def().v_off;
            }
            t.state = DinoState::Rest;
            t.t = -0.35;
            interrupt = true;
        }
        let kx = t.x - gs.player.x;
        let ky = t.y - gs.player.y;
        let kd = {
            let h = kx.hypot(ky);
            if h > 0.0 { h } else { 1.0 }
        };
        let push = (if kind == AttackKind::Bite { 0.34 } else { 0.16 })
            * if dt == DinoType::King || is_boss {
                0.25
            } else {
                1.0
            };
        let hp_after = t.hp;
        w.dmg_dealt += actual_dmg;
        if interrupt {
            w.interrupts += 1;
        }
        if punish {
            w.punish_bites += 1;
        }
        (
            dt,
            was_sleep,
            was_stunned,
            is_boss,
            hp_after,
            voice,
            interrupt,
            armored,
            (kx / kd * push, ky / kd * push),
        )
    };

    let spark_style = if armored && !punish {
        crate::ai::HitSparkStyle::Armor
    } else if interrupt {
        crate::ai::HitSparkStyle::Parry
    } else if punish {
        crate::ai::HitSparkStyle::Punish
    } else if kind == AttackKind::Bite {
        crate::ai::HitSparkStyle::HeavyBite
    } else {
        crate::ai::HitSparkStyle::Normal
    };
    crate::ai::hit_sparks(gs, idx, spark_style);
    if was_sleep {
        crate::ai::wake(gs, idx);
    }
    if armored && !punish {
        gs.push_sfx(SfxKind::Armor);
        gs.tip("armor", "Armored scales! Flank behind or stun it!");
    } else if kind == AttackKind::Bite {
        gs.push_sfx(SfxKind::Chomp(punish));
        if punish {
            gs.hitstop = gs.hitstop.max(0.060);
            gs.impact_fx = 1.0;
            gs.push_rumble(0.6, 0.3, 140);
            if hp_after > 0.0 {
                gs.tip("punish", "Caught it mid-swing — double damage!");
            }
        } else {
            gs.hitstop = gs.hitstop.max(0.022);
        }
    } else {
        gs.push_sfx(SfxKind::Hit);
    }
    if interrupt {
        gs.hitstop = gs.hitstop.max(0.045);
        gs.impact_fx = 1.0;
        gs.push_sfx(SfxKind::Parry);
        gs.tip("stagger", "Clawed it off its strike — bite now!");
    }
    let gain = if was_stunned {
        0.02
    } else {
        0.04 + if interrupt { 0.18 } else { 0.0 } + if punish { 0.18 } else { 0.0 }
    };
    charge_roar(gs, gain);
    if let Some(ref mut w) = gs.world {
        w.move_dino(idx, push_vec.0, push_vec.1, 0.3);
    }
    if hp_after <= 0.0 {
        scare_off(gs, idx);
    } else if gs.rng.next_f32() < 0.5 {
        gs.emit_dino_sfx(idx, SfxKind::Growl(voice));
    }
    let _ = (dtype, is_boss);
}

pub fn on_dino_scared(
    gs: &mut GameState,
    spawn_tile: Option<(usize, usize)>,
    dino_ch: char,
    pos: (f32, f32),
) {
    let Some(ref mut w) = gs.world else {
        return;
    };
    let alive_dinos = w
        .things
        .iter()
        .any(|t| t.kind == ThingKind::Dino && t.alive && t.state != DinoState::Poof);
    let clear_ids: std::collections::HashSet<u32> = w
        .triggers
        .iter()
        .filter(|tr| !tr.fired && tr.def.cond == TriggerCond::ClearDinos)
        .map(|tr| tr.def.id)
        .collect();
    let mut blocked_ids = clear_ids;
    loop {
        let mut added = false;
        for tr in &w.triggers {
            if tr.fired || tr.def.cond != TriggerCond::AfterTrigger || blocked_ids.contains(&tr.def.id) {
                continue;
            }
            if tr.def.after_id.is_some_and(|aid| blocked_ids.contains(&aid)) {
                blocked_ids.insert(tr.def.id);
                added = true;
            }
        }
        if !added {
            break;
        }
    }
    let pending_non_clear = w.triggers.iter().any(|tr| {
        if tr.fired || tr.def.cond == TriggerCond::ClearDinos || !is_dino_ch(tr.def.spawn_ch) {
            return false;
        }
        if blocked_ids.contains(&tr.def.id) {
            return false;
        }
        // An armed trigger or an AfterTrigger depending on a non-ClearDinos trigger can still fire.
        if tr.def.cond == TriggerCond::KillEnemy {
            if tr.armed {
                return true;
            }
            return w.things.iter().any(|t| {
                t.kind == ThingKind::Dino
                    && t.alive
                    && t.state != DinoState::Poof
                    && t.dino_type.is_some_and(|dt| {
                        let ch = dino_char(dt, t.is_boss);
                        match tr.def.target_ch {
                            Some(tch) => tch == ch,
                            None => t.spawn_tile == Some((tr.def.target_x, tr.def.target_y)),
                        }
                    })
            });
        }
        true
    });
    for tr in &mut w.triggers {
        if tr.fired || tr.armed {
            continue;
        }
        match tr.def.cond {
            TriggerCond::KillEnemy => {
                let matched = match tr.def.target_ch {
                    Some(ch) => ch == dino_ch,
                    None => spawn_tile == Some((tr.def.target_x, tr.def.target_y)),
                };
                if matched {
                    tr.armed = true;
                    tr.timer = tr.def.delay.max(0.0);
                    tr.death_pos = Some(pos);
                }
            }
            TriggerCond::ClearDinos => {
                if !alive_dinos && !pending_non_clear {
                    tr.armed = true;
                    tr.timer = tr.def.delay.max(0.0);
                    tr.death_pos = Some(pos);
                }
            }
            TriggerCond::AfterTrigger => {}
        }
    }
}

fn is_dino_ch(ch: char) -> bool {
    dino_tile_spec(ch).is_some()
}

fn clear_spawn_pos(w: &World, swims: bool, x: f32, y: f32, r: f32) -> bool {
    !w.blocked_at(swims, x, y)
        && !w.blocked_at(swims, x - r, y - r)
        && !w.blocked_at(swims, x + r, y - r)
        && !w.blocked_at(swims, x - r, y + r)
        && !w.blocked_at(swims, x + r, y + r)
        && !w.thing_collides(None, x, y, r)
}

fn find_near_player_spawn(w: &World, px: f32, py: f32, swims: bool, rng: &mut crate::math::Rng) -> (f32, f32) {
    let r_body = 0.35f32;
    let mut fallback: Option<(f32, f32)> = None;
    for &(r_min, r_max) in &[(4.0f32, 7.5f32), (2.5f32, 10.0f32)] {
        for _ in 0..24 {
            let a = rng.next_f32() * TAU;
            let r = r_min + rng.next_f32() * (r_max - r_min);
            let x = (px + a.cos() * r).clamp(1.5, w.width as f32 - 1.5);
            let y = (py + a.sin() * r).clamp(1.5, w.height as f32 - 1.5);
            if clear_spawn_pos(w, swims, x, y, r_body) {
                if w.walls_clear(px, py, x, y) {
                    return (x, y);
                }
                if fallback.is_none() {
                    fallback = Some((x, y));
                }
            }
        }
    }
    if let Some(p) = fallback {
        return p;
    }
    if swims {
        for y in 1..w.height.saturating_sub(1) {
            for x in 1..w.width.saturating_sub(1) {
                let cx = x as f32 + 0.5;
                let cy = y as f32 + 0.5;
                if clear_spawn_pos(w, true, cx, cy, r_body) {
                    return (cx, cy);
                }
            }
        }
    }
    (px.clamp(1.5, w.width as f32 - 1.5), py.clamp(1.5, w.height as f32 - 1.5))
}

pub fn tick_triggers(gs: &mut GameState, dt: f32) {
    let mut ready = Vec::new();
    if let Some(ref mut w) = gs.world {
        for (i, tr) in w.triggers.iter_mut().enumerate() {
            if tr.armed && !tr.fired {
                tr.timer -= dt;
                if tr.timer <= 0.0 {
                    ready.push(i);
                }
            }
        }
    }
    if ready.is_empty() {
        return;
    }

    let mut fired_any = false;
    for ti in ready {
        let (def, death_pos) = {
            let Some(ref mut w) = gs.world else {
                break;
            };
            if w.triggers[ti].fired {
                continue;
            }
            w.triggers[ti].fired = true;
            w.triggers[ti].armed = false;
            (w.triggers[ti].def.clone(), w.triggers[ti].death_pos)
        };
        fired_any = true;
        let is_dino = dino_tile_spec(def.spawn_ch);
        let is_item = item_tile_spec(def.spawn_ch);
        let swims = is_dino.map(|(dt, _)| dt.def().swims).unwrap_or(false);
        let px = gs.player.x;
        let py = gs.player.y;

        let base_pos = {
            let Some(ref w) = gs.world else {
                break;
            };
            match def.at {
                SpawnAt::Tile => (
                    (def.spawn_x as f32 + 0.5).clamp(0.5, w.width as f32 - 0.5),
                    (def.spawn_y as f32 + 0.5).clamp(0.5, w.height as f32 - 0.5),
                ),
                SpawnAt::OnEnemy => death_pos.unwrap_or((px, py)),
                SpawnAt::NearPlayer => find_near_player_spawn(w, px, py, swims, &mut gs.rng),
            }
        };

        let mut spawned_dino_idxs = Vec::new();
        for c in 0..def.count.max(1) {
            let (sx, sy) = if c == 0 {
                base_pos
            } else if def.at == SpawnAt::NearPlayer {
                let w = gs.world.as_ref().unwrap();
                find_near_player_spawn(w, px, py, swims, &mut gs.rng)
            } else {
                let a = c as f32 * 2.399;
                let off = 0.55;
                let cand_x = base_pos.0 + a.cos() * off;
                let cand_y = base_pos.1 + a.sin() * off;
                let w = gs.world.as_ref().unwrap();
                if clear_spawn_pos(w, swims, cand_x, cand_y, 0.35) {
                    (cand_x, cand_y)
                } else {
                    base_pos
                }
            };
            if let Some((dt, is_boss)) = is_dino {
                let idx = gs
                    .world
                    .as_mut()
                    .unwrap()
                    .spawn_dino_triggered(dt, sx, sy, is_boss, &mut gs.rng);
                if def.at == SpawnAt::NearPlayer || def.at == SpawnAt::OnEnemy {
                    spawned_dino_idxs.push(idx);
                }
            } else if let Some(it) = is_item {
                gs.world.as_mut().unwrap().spawn_item(it, sx, sy, &mut gs.rng);
            }
        }

        for idx in spawned_dino_idxs {
            crate::ai::wake(gs, idx);
        }
        gs.push_sfx(if let Some((dt, _)) = is_dino {
            SfxKind::Growl(dt.def().voice)
        } else {
            SfxKind::Big
        });
        if !def.msg.is_empty() {
            gs.say(def.msg.clone(), true);
        }

        // Chain any AfterTrigger waiting on this trigger's id.
        if let Some(ref mut w) = gs.world {
            for other in &mut w.triggers {
                if !other.fired
                    && !other.armed
                    && other.def.cond == TriggerCond::AfterTrigger
                    && other.def.after_id == Some(def.id)
                {
                    other.armed = true;
                    other.timer = other.def.delay.max(0.0);
                    other.death_pos = death_pos;
                }
            }
        }
    }
    if fired_any {
        check_goal(gs);
    }
}

pub fn scare_off(gs: &mut GameState, idx: usize) {
    let dino_pts = gs.scale_pts(
        gs.world
            .as_ref()
            .and_then(|w| w.things.get(idx))
            .and_then(|t| t.dino_type)
            .map(|dt| dt.def().pts)
            .unwrap_or(0),
    );
    let (dtype, is_boss, tx, ty, spawn_tile, drop_key, drop_meat, no_active_boss) = {
        let Some(ref mut w) = gs.world else {
            return;
        };
        let t = &mut w.things[idx];
        let Some(dt) = t.dino_type else {
            return;
        };
        let d = dt.def();
        t.state = DinoState::Poof;
        t.t = 0.0;
        t.spr = "poof";
        t.frame = 0;
        t.scale = d.scale.min(1.3) * 1.05;
        t.v_off = -0.12;
        t.flash = 0.0;
        t.sink = 0.0;
        w.scared += 1;
        w.dinos_pts += dino_pts;
        gs.total_score += dino_pts;
        let is_boss = t.is_boss;
        let tx = t.x;
        let ty = t.y;
        let spawn_tile = t.spawn_tile;
        let no_active_boss = w.active_boss_idx().is_none();
        if is_boss && no_active_boss {
            w.boss_quiet = w.time + 3.0;
        }
        let pending_boss = w
            .triggers
            .iter()
            .any(|tr| !tr.fired && is_boss_tile(tr.def.spawn_ch));
        let drop_key = is_boss
            && w.boss_key
            && !pending_boss
            && !w.things.iter().any(|o| {
                o.kind == ThingKind::Dino && o.is_boss && o.alive && o.state != DinoState::Poof
            });
        if drop_key {
            w.spawn_item(ItemType::Key, tx, ty, &mut gs.rng);
        }
        let drop_meat = gs.rng.next_f32() < 0.34;
        if drop_meat {
            let (mx, my) = if !w.solid_at(tx + 0.3, ty) {
                (tx + 0.3, ty)
            } else if !w.solid_at(tx - 0.3, ty) {
                (tx - 0.3, ty)
            } else {
                (tx, ty)
            };
            w.spawn_item(ItemType::Meat, mx, my, &mut gs.rng);
        }
        (dt, is_boss, tx, ty, spawn_tile, drop_key, drop_meat, no_active_boss)
    };
    let _ = (drop_meat, no_active_boss);

    gs.hitstop = gs.hitstop.max(if is_boss { 0.065 } else { 0.028 });
    crate::ai::ko_burst(gs, tx, ty, is_boss);
    gs.push_sfx(SfxKind::Scare);
    let d = dtype.def();
    if dtype == DinoType::Spino {
        gs.say("The Robo-Spinosaurus sputters and shuts down!", false);
    } else {
        gs.say(
            format!(
                "{}{}",
                d.name,
                if d.swims { " swam off!" } else { " ran off!" }
            ),
            false,
        );
    }
    charge_roar(gs, if is_boss { 0.30 } else { 0.12 });
    if is_boss {
        let msg = match dtype {
            DinoType::King => "The Bone King is gone!",
            DinoType::Spino => "The forge falls quiet.",
            _ => "The Carnotaurus fell!",
        };
        gs.say(msg, true);
    }
    if drop_key {
        gs.say("It dropped the bone key!", true);
    }
    on_dino_scared(gs, spawn_tile, dino_char(dtype, is_boss), (tx, ty));
    check_goal(gs);
}

pub fn do_roar(gs: &mut GameState) {
    if gs.mode != GameMode::Play || gs.upgrade_fx.is_some() {
        return;
    }
    if gs.player.roars <= 0 {
        gs.say("No roars left — fight or find a star!", false);
        return;
    }
    if gs.roar_fx > 0.15 {
        return;
    }
    gs.player.roars -= 1;
    gs.roar_fx = 1.0;
    gs.shake = gs.shake.max(9.0);
    gs.push_sfx(SfxKind::Roar);
    gs.push_rumble(0.3, 0.55, 450);

    let mut frozen = 0usize;
    if let Some(ref mut w) = gs.world {
        let px = gs.player.x;
        let py = gs.player.y;
        let len = w.things.len();
        for i in 0..len {
            let push = {
                let t = &mut w.things[i];
                if t.kind != ThingKind::Dino || !t.alive || t.state == DinoState::Poof {
                    continue;
                }
                let d = (t.x - px).hypot(t.y - py);
                if d > 7.5 || t.state == DinoState::Sleep {
                    continue;
                }
                let dt = t.dino_type.unwrap();
                t.stun = if dt == DinoType::King || t.is_boss {
                    1.3
                } else {
                    2.5
                };
                t.state = DinoState::Stun;
                t.t = 0.0;
                t.frame = 3;
                let denom = if d > 0.0 { d } else { 1.0 };
                ((t.x - px) / denom * 0.5, (t.y - py) / denom * 0.5)
            };
            w.move_dino(i, push.0, push.1, 0.3);
            frozen += 1;
        }
    }

    if frozen > 0 {
        if let Some(ref mut w) = gs.world {
            w.roar_stuns += frozen as u32;
        }
        gs.push_sfx(SfxKind::Dizzy);
        gs.say(
            format!(
                "ROAAAR! {} dino{} frozen stiff",
                frozen,
                if frozen > 1 { "s" } else { "" }
            ),
            true,
        );
    } else {
        gs.say("ROAAAR!", true);
    }
}

pub fn hurt_player(gs: &mut GameState, dmg: f32) {
    if gs.player.inv_t > 0.0 {
        return;
    }
    let applied = if gs.set.easy { dmg * 0.6 } else { dmg };
    let actual = applied.min(gs.player.hp.max(0.0));
    gs.player.hp -= applied;
    if let Some(ref mut w) = gs.world {
        w.dmg_taken += actual;
    }
    gs.player.inv_t = 0.75;
    gs.hit_fx = 1.0;
    gs.shake = gs.shake.max(8.0);
    gs.push_sfx(SfxKind::Hurt);
    gs.push_rumble(0.35, 0.75, 250);
    if gs.player.hp <= 0.0 {
        gs.player.hp = 0.0;
        gs.game_over();
    }
}

pub fn pickup(gs: &mut GameState, idx: usize) {
    let egg_pts = gs.scale_pts(50);
    let meat_pts = gs.scale_pts(30);
    let (item_type, all_eggs) = {
        let Some(ref mut w) = gs.world else {
            return;
        };
        let t = &mut w.things[idx];
        t.alive = false;
        let Some(it) = t.item_type else {
            return;
        };
        let mut all_eggs = false;
        if it == ItemType::Egg {
            w.eggs += 1;
            w.eggs_pts += egg_pts;
            gs.player.eggs += 1;
            gs.total_score += egg_pts;
            all_eggs = w.eggs == w.eggs_total;
        }
        (it, all_eggs)
    };
    crate::ai::pickup_sparkle(gs, idx);
    match item_type {
        ItemType::Egg => {
            gs.push_sfx(SfxKind::Pick);
            if all_eggs {
                gs.say("Every egg on this floor. Nice.", true);
                gs.push_sfx(SfxKind::ExitOpen);
            }
            check_goal(gs);
        }
        ItemType::Meat => {
            if gs.player.hp >= gs.player.max_hp {
                if let Some(ref mut w) = gs.world {
                    w.meat_pts += meat_pts;
                }
                gs.total_score += meat_pts;
                gs.say(format!("+{meat_pts} (already stuffed)"), false);
            } else {
                gs.player.hp = (gs.player.hp + 28.0).min(gs.player.max_hp);
                gs.heal_fx = 1.0;
                gs.say("Snack! Feeling better.", false);
            }
            gs.push_sfx(SfxKind::Pick);
        }
        ItemType::Key => {
            gs.player.keys = 1;
            gs.push_sfx(SfxKind::BoneKey);
            gs.say("Bone key! Big doors, open up.", true);
        }
        ItemType::Star => {
            if gs.player.roars < gs.player.max_roars {
                gs.player.roars += 1;
                if gs.player.roars >= gs.player.max_roars {
                    gs.player.roar_meter = 0.0;
                }
                gs.push_sfx(SfxKind::StarRefill);
                gs.say("Roar refilled!", false);
            } else {
                gs.total_score += egg_pts;
                if let Some(ref mut w) = gs.world {
                    w.meat_pts += egg_pts;
                }
                gs.push_sfx(SfxKind::Pick);
                gs.say(format!("Roar full! +{egg_pts}"), false);
            }
        }
        ItemType::StarContainer => {
            if gs.player.max_roars < 3 {
                gs.player.max_roars += 1;
                gs.player.roars = (gs.player.roars + 1).min(gs.player.max_roars);
                if gs.player.roars >= gs.player.max_roars {
                    gs.player.roar_meter = 0.0;
                }
                gs.upgrade_fx = Some(crate::world::UpgradeFx {
                    kind: crate::world::UpgradeKind::Star,
                    slot_idx: gs.player.max_roars - 1,
                    t: 0.0,
                    dur: 1.35,
                });
                gs.push_sfx(SfxKind::StarContainer);
                gs.push_rumble(0.35, 0.55, 280);
                gs.say("Star Container! +1 max Roar!", true);
            } else if gs.player.roars < gs.player.max_roars {
                gs.player.roars += 1;
                if gs.player.roars >= gs.player.max_roars {
                    gs.player.roar_meter = 0.0;
                }
                gs.push_sfx(SfxKind::StarRefill);
                gs.say("Roar charged up!", false);
            } else {
                let bonus = gs.scale_pts(150);
                gs.total_score += bonus;
                if let Some(ref mut w) = gs.world {
                    w.meat_pts += bonus;
                }
                gs.push_sfx(SfxKind::StarRefill);
                gs.say(format!("Roars maxed! +{bonus}"), false);
            }
        }
        ItemType::HeartContainer => {
            if gs.player.max_hp < 100.0 {
                gs.player.max_hp = (gs.player.max_hp + 20.0).min(100.0);
                gs.player.hp = (gs.player.hp + 20.0).min(gs.player.max_hp);
                gs.heal_fx = 1.0;
                let slot_idx = ((gs.player.max_hp / 20.0).round() as i32 - 1).max(0);
                gs.upgrade_fx = Some(crate::world::UpgradeFx {
                    kind: crate::world::UpgradeKind::Heart,
                    slot_idx,
                    t: 0.0,
                    dur: 1.35,
                });
                gs.push_sfx(SfxKind::HeartContainer);
                gs.push_rumble(0.35, 0.55, 280);
                gs.say("Heart Container! +1 max heart!", true);
            } else {
                let bonus = gs.scale_pts(150);
                gs.player.hp = gs.player.max_hp;
                gs.heal_fx = 1.0;
                gs.total_score += bonus;
                if let Some(ref mut w) = gs.world {
                    w.meat_pts += bonus;
                }
                gs.push_sfx(SfxKind::StarRefill);
                gs.say(format!("Hearts maxed! +{bonus}"), false);
            }
        }
    }
}
