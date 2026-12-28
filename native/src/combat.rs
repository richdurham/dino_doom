use std::f32::consts::{PI, TAU};

use crate::constants::{DinoType, ItemType, MW};
use crate::events::SfxKind;
use crate::levels::ExitGoal;
use crate::math::clamp;
use crate::world::{AttackKind, AttackState, DinoState, GameMode, GameState, ThingKind, World};

pub fn goal_done(w: &World) -> bool {
    match w.goal {
        ExitGoal::Boss => !w.things.iter().any(|t| {
            t.kind == ThingKind::Dino && t.is_boss && t.alive && t.state != DinoState::Poof
        }),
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
            if sx < MW && sy < MW {
                w.seen[sy * MW + sx] = 1;
            }
            true
        } else {
            false
        }
    };
    if reveal {
        gs.push_sfx(SfxKind::Big);
        gs.say("The exit footprint has appeared — check the map!", true);
    }
}

pub fn attack(gs: &mut GameState, kind: AttackKind) {
    if gs.mode != GameMode::Play || gs.player.atk.is_some() {
        return;
    }
    let is_bite = kind == AttackKind::Bite;
    gs.player.atk = Some(AttackState {
        kind,
        t: 0.0,
        done: false,
        dur: if is_bite { 0.70 } else { 0.36 },
        at: if is_bite { 0.26 } else { 0.13 },
        reach: if is_bite { 2.05 } else { 1.55 },
        arc: if is_bite { 0.76 } else { 0.52 },
        dmg: if is_bite { 46.0 } else { 24.0 },
        max_targets: if is_bite { 2 } else { 3 },
    });
    gs.push_sfx(if is_bite { SfxKind::Bite } else { SfxKind::Claw });
}

pub fn resolve_attack(gs: &mut GameState, a: AttackState) {
    let mut targets = Vec::new();
    if let Some(ref w) = gs.world {
        for (i, t) in w.things.iter().enumerate() {
            if t.kind != ThingKind::Dino || !t.alive || t.state == DinoState::Poof {
                continue;
            }
            let dx = t.x - gs.player.x;
            let dy = t.y - gs.player.y;
            let d = dx.hypot(dy);
            if d > a.reach + t.scale * 0.35 {
                continue;
            }
            let denom = if d > 0.0 { d } else { 1.0 };
            if (dx * gs.player.dir_x + dy * gs.player.dir_y) / denom < a.arc {
                continue;
            }
            if !w.los_clear(gs.player.x, gs.player.y, t.x, t.y) {
                continue;
            }
            targets.push(i);
            if targets.len() >= a.max_targets {
                break;
            }
        }
    }

    let mut hits = 0usize;
    let mut punished = false;
    for idx in targets {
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
            10.0
        } else if a.kind == AttackKind::Bite {
            7.0
        } else {
            3.5
        };
        gs.shake = gs.shake.max(amt);
    } else {
        gs.push_sfx(SfxKind::Bonk);
    }
}

pub fn hurt_dino(gs: &mut GameState, idx: usize, dmg: f32, kind: AttackKind, punish: bool) {
    let (dtype, was_sleep, is_boss, hp_after, voice, interrupt, push_vec) = {
        let Some(ref mut w) = gs.world else {
            return;
        };
        let t = &mut w.things[idx];
        let Some(dt) = t.dino_type else {
            return;
        };
        let mut final_dmg = dmg;
        if dt == DinoType::Trike {
            let mut diff = (gs.player.y - t.y).atan2(gs.player.x - t.x) - t.angle;
            while diff <= -PI {
                diff += TAU;
            }
            while diff > PI {
                diff -= TAU;
            }
            if diff.abs() < PI * 0.35 {
                final_dmg = dmg * 0.6;
            }
        } else if dt == DinoType::Borealosuchus {
            let mut diff = (gs.player.y - t.y).atan2(gs.player.x - t.x) - t.angle;
            while diff <= -PI {
                diff += TAU;
            }
            while diff > PI {
                diff -= TAU;
            }
            if diff.abs() <= PI * 0.65 {
                final_dmg = dmg * 0.65;
            }
        }
        let hp_before = t.hp.max(0.0);
        t.hp -= final_dmg;
        t.flash = 0.16;
        let actual_dmg = final_dmg.min(hp_before);

        let was_sleep = t.state == DinoState::Sleep;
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
            t.tell = 0.0;
            t.hit_done = true;
            t.pawing = 0.0;
            t.crouch = 0.0;
            t.coil = 0.0;
            t.rearing = 0.0;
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
            t.t = -0.2;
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
            is_boss,
            hp_after,
            voice,
            interrupt,
            (kx / kd * push, ky / kd * push),
        )
    };

    crate::ai::hit_sparks(gs, idx, kind == AttackKind::Bite);
    if was_sleep {
        crate::ai::wake(gs, idx);
    }
    if kind == AttackKind::Bite {
        gs.push_sfx(SfxKind::Chomp(punish));
        if punish {
            gs.push_rumble(0.6, 0.3, 140);
            if hp_after > 0.0 {
                gs.tip("punish", "Caught it mid-swing — double damage!");
            }
        }
    } else {
        gs.push_sfx(SfxKind::Hit);
    }
    if interrupt {
        gs.push_sfx(SfxKind::Parry);
        gs.tip("stagger", "Clawed it off its strike!");
    }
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

pub fn scare_off(gs: &mut GameState, idx: usize) {
    let (dtype, is_boss, tx, ty, drop_key, drop_meat, no_active_boss) = {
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
        w.dinos_pts += d.pts;
        gs.total_score += d.pts;
        let is_boss = t.is_boss;
        let tx = t.x;
        let ty = t.y;
        let no_active_boss = w.active_boss_idx().is_none();
        if is_boss && no_active_boss {
            w.boss_quiet = w.time + 3.0;
        }
        let drop_key = is_boss
            && w.boss_key
            && !w.things.iter().any(|o| {
                o.kind == ThingKind::Dino && o.is_boss && o.alive && o.state != DinoState::Poof
            });
        if drop_key {
            w.spawn_item(ItemType::Key, tx, ty, &mut gs.rng);
        }
        let drop_meat = gs.rng.next_f32() < 0.34;
        if drop_meat {
            w.spawn_item(ItemType::Meat, tx + 0.3, ty, &mut gs.rng);
        }
        (dt, is_boss, tx, ty, drop_key, drop_meat, no_active_boss)
    };
    let _ = (tx, ty, drop_meat, no_active_boss);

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
    gs.player.roar_meter = 0.0;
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
    check_goal(gs);
}

pub fn do_roar(gs: &mut GameState) {
    if gs.mode != GameMode::Play {
        return;
    }
    if gs.player.roars <= 0 {
        gs.say("No roars left — find a star!", false);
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
                    1.6
                } else {
                    3.2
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
            w.eggs_pts += 50;
            gs.player.eggs += 1;
            gs.total_score += 50;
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
                gs.push_sfx(SfxKind::Big);
            }
            check_goal(gs);
        }
        ItemType::Meat => {
            if gs.player.hp >= gs.player.max_hp {
                if let Some(ref mut w) = gs.world {
                    w.meat_pts += 30;
                }
                gs.total_score += 30;
                gs.say("+30 (already stuffed)", false);
            } else {
                gs.player.hp = (gs.player.hp + 28.0).min(gs.player.max_hp);
                gs.heal_fx = 1.0;
                gs.say("Snack! Feeling better.", false);
            }
            gs.push_sfx(SfxKind::Pick);
        }
        ItemType::Key => {
            gs.player.keys = 1;
            gs.push_sfx(SfxKind::Big);
            gs.say("Bone key! Big doors, open up.", true);
        }
        ItemType::Star => {
            gs.player.roars = (gs.player.roars + 1).min(gs.player.max_roars);
            gs.push_sfx(SfxKind::Big);
            gs.say("Roar charged up!", false);
        }
    }
}
