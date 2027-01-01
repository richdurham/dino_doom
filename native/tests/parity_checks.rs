use std::collections::HashSet;
use std::f32::consts::{PI, TAU};

use rex_rumble::ai::{swim_on, update_dino};
use rex_rumble::assets::ArtBank;
use rex_rumble::combat::{hurt_dino, pickup, scare_off};
use rex_rumble::constants::{
    DEEP, DRY, DinoType, ItemType, MOSA_OVERSHOOT, MOSA_R, MOSA_RANGE_MAX, MOSA_SPIN,
    MOSA_STRIKE, MOSA_TELL, MOSA_TURN, MW, RH, RW, SHALLOW,
};
use rex_rumble::events::{AudioEvent, SfxKind};
use rex_rumble::levels::{load_factory_levels, ExitGoal};
use rex_rumble::math::{wrap_angle, Rng};
use rex_rumble::render::{camera, render_world, render_world_sized};
use rex_rumble::storage::Settings;
use rex_rumble::validation::get_editor_validation;
use rex_rumble::world::{AttackKind, DinoState, GameMode, GameState, ThingKind};

fn make_game() -> GameState {
    let mut gs = GameState::new(load_factory_levels(), Settings::default(), 42);
    gs.persist_saves = false;
    gs
}

#[test]
fn level_goals_and_boss_key() {
    let mut gs = make_game();
    let count = gs.levels.len();
    assert_eq!(count, 7);

    for i in 0..count {
        gs.load_level(i, false);
        let goal = gs.world.as_ref().unwrap().goal;
        let exit_idx = gs.world.as_ref().unwrap().exit_idx.expect("floor must have exit");
        let hidden_at_start = !gs.world.as_ref().unwrap().things[exit_idx].alive;

        if goal == ExitGoal::None {
            assert!(!hidden_at_start, "floor {i} exit should be visible at start");
            continue;
        }
        assert!(hidden_at_start, "floor {i} exit should be hidden before goal");

        // Standing on hidden exit must not end floor
        let (ex, ey) = {
            let w = gs.world.as_ref().unwrap();
            (w.things[exit_idx].x, w.things[exit_idx].y)
        };
        gs.player.x = ex;
        gs.player.y = ey;
        gs.player.inv_t = 1e9;
        for t in &mut gs.world.as_mut().unwrap().things {
            if t.kind == ThingKind::Dino {
                t.state = DinoState::Sleep;
            }
        }
        for _ in 0..10 {
            gs.update(1.0 / 60.0);
        }
        assert_eq!(gs.mode, GameMode::Play, "floor {i} hidden exit ended floor");

        // Gather all goal targets except last
        let todo: Vec<usize> = gs
            .world
            .as_ref()
            .unwrap()
            .things
            .iter()
            .enumerate()
            .filter(|(_, t)| match goal {
                ExitGoal::Eggs => t.kind == ThingKind::Item && t.item_type == Some(ItemType::Egg),
                ExitGoal::Boss => t.kind == ThingKind::Dino && t.is_boss,
                _ => t.kind == ThingKind::Dino,
            })
            .map(|(idx, _)| idx)
            .collect();
        assert!(!todo.is_empty(), "floor {i} has no goal targets");
        for &idx in &todo[..todo.len() - 1] {
            if goal == ExitGoal::Eggs {
                pickup(&mut gs, idx);
            } else {
                scare_off(&mut gs, idx);
            }
        }
        assert!(
            !gs.world.as_ref().unwrap().things[exit_idx].alive,
            "floor {i} exit appeared one short"
        );
        let last = *todo.last().unwrap();
        if goal == ExitGoal::Eggs {
            pickup(&mut gs, last);
        } else {
            scare_off(&mut gs, last);
        }
        let w = gs.world.as_ref().unwrap();
        assert!(w.goal_met && w.things[exit_idx].alive, "floor {i} exit did not appear");
    }

    // Iron Forge bossKey test
    let bk_idx = gs
        .levels
        .iter()
        .rposition(|l| l.boss_key)
        .expect("a shipped floor must use bossKey");
    let lvl = gs.levels[bk_idx].clone();
    assert!(!get_editor_validation(&lvl.grid, lvl.goal_enum(), false, false).valid);
    assert!(get_editor_validation(&lvl.grid, lvl.goal_enum(), true, false).valid);

    gs.load_level(bk_idx, false);
    gs.player.inv_t = 1e9;
    let keys_before = gs
        .world
        .as_ref()
        .unwrap()
        .things
        .iter()
        .filter(|t| t.item_type == Some(ItemType::Key) && t.alive)
        .count();
    assert_eq!(keys_before, 0);
    let (boss_idx, bx, by) = gs
        .world
        .as_ref()
        .unwrap()
        .things
        .iter()
        .enumerate()
        .find(|(_, t)| t.kind == ThingKind::Dino && t.is_boss)
        .map(|(i, t)| (i, t.x, t.y))
        .unwrap();
    scare_off(&mut gs, boss_idx);
    let (key_idx, kx, ky) = gs
        .world
        .as_ref()
        .unwrap()
        .things
        .iter()
        .enumerate()
        .find(|(_, t)| t.item_type == Some(ItemType::Key) && t.alive)
        .map(|(i, t)| (i, t.x, t.y))
        .expect("boss must drop key");
    assert!((kx - bx).hypot(ky - by) < 0.01);
    pickup(&mut gs, key_idx);
    assert_eq!(gs.player.keys, 1);

    // Gate adjacent to exit opens
    let (ex, ey, gw) = {
        let w = gs.world.as_ref().unwrap();
        let ei = w.exit_idx.unwrap();
        (w.things[ei].x, w.things[ei].y, w.width)
    };
    let gate_cell = gs
        .world
        .as_ref()
        .unwrap()
        .doors
        .iter()
        .find(|(&idx, d)| {
            d.locked
                && ((idx % gw) as f32 + 0.5 - ex).abs() + ((idx / gw) as f32 + 0.5 - ey).abs()
                    <= 1.01
        })
        .map(|(&idx, _)| idx)
        .expect("locked gate next to exit");
    gs.player.x = (gate_cell % gw) as f32 + 0.5;
    gs.player.y = (gate_cell / gw) as f32 + 1.5;
    // Face north and bump into the locked gate (doors no longer auto-open just standing nearby).
    gs.player.ang = -PI / 2.0;
    gs.player.update_basis();
    gs.input.fwd = 1.0;
    for _ in 0..90 {
        gs.update(1.0 / 60.0);
    }
    gs.input.fwd = 0.0;
    let w = gs.world.as_ref().unwrap();
    assert!(w.doors.get(&gate_cell).unwrap().open >= 1.0);
    assert!(!w.solid_at((gate_cell % gw) as f32 + 0.5, (gate_cell / gw) as f32 + 0.5));
}

#[test]
fn smoke_all_seven_floors_and_render() {
    let art = ArtBank::load_embedded().unwrap();
    let mut gs = make_game();
    let mut buf = vec![0u32; RW * RH];
    let mut zbuf = [0.0f32; RW];

    for i in 0..gs.levels.len() {
        gs.load_level(i, false);
        for t in &mut gs.world.as_mut().unwrap().things {
            if t.kind == ThingKind::Dino {
                t.state = DinoState::Chase;
            }
        }
        let mut rng = Rng::new(1000 + i as u32 * 37);
        for f in 0..900 {
            gs.input.fwd = (if rng.next_f32() < 0.5 { 1.0 } else { 0.0 })
                - (if rng.next_f32() < 0.12 { 1.0 } else { 0.0 });
            gs.input.strafe = (if rng.next_f32() < 0.2 { 1.0 } else { 0.0 })
                - (if rng.next_f32() < 0.2 { 1.0 } else { 0.0 });
            gs.input.look_dx = (rng.next_f32() - 0.5) * 40.0;
            gs.input.look_dy = (rng.next_f32() - 0.5) * 20.0;
            if rng.next_f32() < 0.06 {
                rex_rumble::combat::attack(
                    &mut gs,
                    if rng.next_f32() < 0.5 {
                        AttackKind::Claw
                    } else {
                        AttackKind::Bite
                    },
                );
            }
            if rng.next_f32() < 0.005 {
                rex_rumble::combat::do_roar(&mut gs);
            }
            let dt = if rng.next_f32() < 0.1 { 0.05 } else { 1.0 / 60.0 };
            gs.update(dt);
            assert!(
                gs.player.x.is_finite() && gs.player.y.is_finite() && gs.player.ang.is_finite(),
                "floor {i} frame {f} player NaN"
            );
            let (gw, gh) = {
                let w = gs.world.as_ref().unwrap();
                (w.width as f32, w.height as f32)
            };
            assert!(
                gs.player.x > 0.2 && gs.player.x < gw - 0.2 && gs.player.y > 0.2 && gs.player.y < gh - 0.2,
                "floor {i} frame {f} player out of bounds"
            );
            assert!(
                !gs.world.as_ref().unwrap().solid_at(gs.player.x, gs.player.y),
                "floor {i} frame {f} player inside wall"
            );
            for t in &gs.world.as_ref().unwrap().things {
                if t.kind != ThingKind::Dino || !t.alive {
                    continue;
                }
                assert!(
                    t.x.is_finite() && t.y.is_finite() && t.angle.is_finite(),
                    "floor {i} frame {f} dino NaN"
                );
                assert!(
                    t.x > 0.2 && t.x < gw - 0.2 && t.y > 0.2 && t.y < gh - 0.2,
                    "floor {i} frame {f} dino out of bounds"
                );
            }
            if gs.player.hp <= 0.0 {
                gs.player.hp = gs.player.max_hp;
                gs.mode = GameMode::Play;
            }
            gs.mode = GameMode::Play;
            gs.audio_events.clear();
        }
        let cam = camera(&gs.player, gs.world.as_ref().unwrap(), gs.roar_fx);
        render_world(
            gs.world.as_ref().unwrap(),
            &gs.player,
            &cam,
            &art,
            (&mut buf[..]).try_into().unwrap(),
            &mut zbuf,
        );
    }
}

#[test]
fn croc_armor_and_recovery() {
    let mut gs = make_game();
    gs.load_level(2, false);
    let croc_idx = {
        let w = gs.world.as_mut().unwrap();
        let kept = w
            .things
            .iter()
            .position(|t| t.dino_type == Some(DinoType::Borealosuchus))
            .unwrap();
        let mut t = w.things[kept].clone();
        w.things.clear();
        w.solid_indices.clear();
        w.doors.clear();
        for y in 1..(w.height - 1) {
            for x in 1..(w.width - 1) {
                w.tiles[y * w.width + x] = 0;
            }
        }
        t.x = 12.0;
        t.y = 12.0;
        t.state = DinoState::Chase;
        w.things.push(t);
        0usize
    };
    let frame = 1.0 / 60.0;
    let claw_facing = |gs: &mut GameState, ang: f32| -> f32 {
        let t = &mut gs.world.as_mut().unwrap().things[croc_idx];
        t.x = 12.0;
        t.y = 12.0;
        t.angle = ang;
        t.state = DinoState::Chase;
        t.t = 0.0;
        gs.player.x = 15.0;
        gs.player.y = 12.0;
        let hp = t.hp;
        hurt_dino(gs, croc_idx, 24.0, AttackKind::Claw, false);
        hp - gs.world.as_ref().unwrap().things[croc_idx].hp
    };
    assert!((claw_facing(&mut gs, 0.0) - 15.6).abs() < 1e-4);
    assert!((claw_facing(&mut gs, PI / 2.0) - 15.6).abs() < 1e-4);
    assert!((claw_facing(&mut gs, PI) - 24.0).abs() < 1e-4);

    // Lunge & miss
    {
        let t = &mut gs.world.as_mut().unwrap().things[croc_idx];
        t.x = 12.0;
        t.y = 12.0;
        t.angle = 0.0;
        t.state = DinoState::Chase;
        t.t = 0.0;
        t.coil = 0.01;
        gs.player.x = 15.0;
        gs.player.y = 12.0;
        gs.player.inv_t = 0.0;
        gs.player.hp = gs.player.max_hp;
    }
    update_dino(&mut gs, croc_idx, frame);
    assert!(gs.world.as_ref().unwrap().things[croc_idx].lunging > 0.0);

    gs.player.y += 2.2;
    for _ in 0..120 {
        if !(gs.world.as_ref().unwrap().things[croc_idx].lunging > 0.0) {
            break;
        }
        update_dino(&mut gs, croc_idx, frame);
    }
    assert!(gs.world.as_ref().unwrap().things[croc_idx].recover > 0.0);
    assert_eq!(gs.world.as_ref().unwrap().things[croc_idx].state, DinoState::Chase);

    let (ang0, cx0, cy0) = {
        let t = &gs.world.as_ref().unwrap().things[croc_idx];
        (t.angle, t.x, t.y)
    };
    for _ in 0..30 {
        update_dino(&mut gs, croc_idx, frame);
    }
    let (ang1, cx1, cy1) = {
        let t = &gs.world.as_ref().unwrap().things[croc_idx];
        (t.angle, t.x, t.y)
    };
    assert!((ang1 - ang0).abs() < 0.35);
    assert!((cx1 - cx0).hypot(cy1 - cy0) < 0.001);

    // One tile behind while recovering: does not bite
    let hp_before = gs.player.hp;
    {
        let t = &gs.world.as_ref().unwrap().things[croc_idx];
        gs.player.x = t.x - t.angle.cos();
        gs.player.y = t.y - t.angle.sin();
    }
    for _ in 0..12 {
        update_dino(&mut gs, croc_idx, frame);
    }
    assert!(gs.world.as_ref().unwrap().things[croc_idx].recover > 0.0);
    assert_eq!(gs.world.as_ref().unwrap().things[croc_idx].state, DinoState::Chase);
    assert_eq!(gs.player.hp, hp_before);

    // One tile in front: bites immediately
    {
        let t = &gs.world.as_ref().unwrap().things[croc_idx];
        gs.player.x = t.x + t.angle.cos();
        gs.player.y = t.y + t.angle.sin();
    }
    update_dino(&mut gs, croc_idx, frame);
    assert_eq!(gs.world.as_ref().unwrap().things[croc_idx].state, DinoState::Wind);
}

#[test]
fn water_bands_behavior() {
    let mut gs = make_game();
    gs.load_level(3, false);
    {
        let w = gs.world.as_mut().unwrap();
        w.things.clear();
        w.solid_indices.clear();
        w.doors.clear();
        for i in 0..(w.width * w.height) {
            let x = i % w.width;
            let y = i / w.width;
            w.tiles[i] = if x == 0 || y == 0 || x == w.width - 1 || y == w.height - 1 { 2 } else { 0 };
            w.depth[i] = if y < 8 { DRY } else if y < 16 { SHALLOW } else { DEEP };
        }
    }

    let walk = |gs: &mut GameState, row: usize, held: bool| -> (f32, f32, f32, usize, usize) {
        gs.player.x = 2.0;
        gs.player.y = row as f32 + 0.5;
        gs.player.ang = 0.0;
        gs.player.look_pitch = 0.0;
        gs.player.atk = None;
        gs.shake = 0.0;
        gs.input.fwd = if held { 1.0 } else { 0.0 };
        for _ in 0..90 {
            gs.update(1.0 / 60.0);
        }
        gs.player.x = 2.0;
        gs.audio_events.clear();
        let mut lo = f32::MAX;
        let mut hi = f32::MIN;
        let mut turns = 0usize;
        let mut last = 0.0f32;
        for f in 0..240 {
            gs.update(1.0 / 60.0);
            let b = gs.player.pitch - gs.player.look_pitch;
            lo = lo.min(b);
            hi = hi.max(b);
            if f > 0 && (b > 0.0) != (last > 0.0) {
                turns += 1;
            }
            last = b;
        }
        let swishes = gs
            .audio_events
            .iter()
            .filter(|e| matches!(e, AudioEvent::Sfx(SfxKind::Swish(_))))
            .count();
        gs.input.fwd = 0.0;
        ((gs.player.x - 2.0) / 4.0, gs.player.eye, (hi - lo) / 2.0, turns, swishes)
    };

    let dry = walk(&mut gs, 4, true);
    let shallow = walk(&mut gs, 12, true);
    let deep = walk(&mut gs, 20, true);
    let tread = walk(&mut gs, 20, false);

    assert!((shallow.0 - dry.0).abs() < 0.05);
    assert!((deep.0 - dry.0 / 2.0).abs() < 0.05);
    assert!((dry.1 - 0.5).abs() < 1e-4 && (shallow.1 - 0.5).abs() < 1e-4 && deep.1 < 0.22);
    assert!(deep.2 > dry.2 * 2.5);
    assert!((deep.3 as f32) < (dry.3 as f32) * 0.6);
    assert!((4..=9).contains(&deep.4), "swishes = {}", deep.4);
    assert_eq!(dry.4, 0);
    assert_eq!(shallow.4, 0);
    assert_eq!(tread.4, 0);
}

#[test]
fn mosasaurus_mechanics_and_shapes() {
    let mut gs = make_game();
    let frame = 1.0 / 60.0;

    let sea = |gs: &mut GameState| -> usize {
        gs.load_level(3, false);
        let w = gs.world.as_mut().unwrap();
        w.things.clear();
        w.solid_indices.clear();
        w.doors.clear();
        for i in 0..(w.width * w.height) {
            let x = i % w.width;
            let y = i / w.width;
            w.tiles[i] = if x == 0 || y == 0 || x == w.width - 1 || y == w.height - 1 { 2 } else { 0 };
            w.depth[i] = DEEP;
        }
        w.spawn_dino(DinoType::Mosasaurus, 4.5, 12.5, false, &mut gs.rng);
        w.things[0].state = DinoState::Chase;
        w.things[0].angle = 0.0;
        assert!(rex_rumble::constants::MOSA_SINK >= 0.30, "Mosasaurus should sit low in water");
        assert!(w.things[0].sink >= 0.30, "Mosasaurus should spawn seated in water");
        0
    };

    // Pass hits stationary player once, never stops, overshoots
    let idx = sea(&mut gs);
    gs.player.x = 9.0;
    gs.player.y = 12.5;
    gs.player.hp = gs.player.max_hp;
    gs.player.inv_t = 0.0;
    gs.world.as_mut().unwrap().things[idx].coil = MOSA_TELL;
    let mut hits = 0usize;
    let mut slowest = 99.0f32;
    let mut px = gs.world.as_ref().unwrap().things[idx].x;
    let mut py = gs.world.as_ref().unwrap().things[idx].y;
    let mut hp = gs.player.hp;
    for i in 0..180 {
        let t = &gs.world.as_ref().unwrap().things[idx];
        if i > 30 && !(t.lunging > 0.0) && !(t.coil > 0.0) {
            break;
        }
        update_dino(&mut gs, idx, frame);
        let (nx, ny) = {
            let t = &gs.world.as_ref().unwrap().things[idx];
            (t.x, t.y)
        };
        slowest = slowest.min((nx - px).hypot(ny - py) / frame);
        px = nx;
        py = ny;
        if gs.player.hp < hp {
            hits += 1;
            hp = gs.player.hp;
        }
        if gs.player.inv_t > 0.0 {
            gs.player.inv_t -= frame;
        }
    }
    assert_eq!(hits, 1);
    assert!(slowest > 1.0);
    assert!(gs.world.as_ref().unwrap().things[idx].x - gs.player.x > 2.0);
    assert!(gs.world.as_ref().unwrap().things[idx].recover > 0.0);

    // Dodgeable once it flashes
    let idx = sea(&mut gs);
    gs.player.x = 8.5;
    gs.player.y = 12.5;
    gs.player.hp = gs.player.max_hp;
    gs.player.inv_t = 0.0;
    gs.world.as_mut().unwrap().things[idx].coil = MOSA_TELL;
    for i in 0..180 {
        let t = &gs.world.as_ref().unwrap().things[idx];
        if i > 30 && !(t.lunging > 0.0) && !(t.coil > 0.0) {
            break;
        }
        gs.player.y += 1.575 * frame;
        update_dino(&mut gs, idx, frame);
    }
    assert_eq!(gs.player.hp, gs.player.max_hp);

    // Claw interrupt knocks it off and it swims away
    let idx = sea(&mut gs);
    gs.player.x = 6.0;
    gs.player.y = 12.5;
    gs.player.inv_t = 1e9;
    gs.world.as_mut().unwrap().things[idx].coil = MOSA_TELL;
    update_dino(&mut gs, idx, frame);
    hurt_dino(&mut gs, idx, 24.0, AttackKind::Claw, false);
    let (px, py) = (
        gs.world.as_ref().unwrap().things[idx].x,
        gs.world.as_ref().unwrap().things[idx].y,
    );
    update_dino(&mut gs, idx, frame);
    let t = &gs.world.as_ref().unwrap().things[idx];
    assert!(t.coil <= 0.0 && t.lunging <= 0.0 && t.state == DinoState::Chase);
    assert!((t.x - px).hypot(t.y - py) > 0.0);

    // Turn per tile limit
    let idx = sea(&mut gs);
    {
        let t = &mut gs.world.as_mut().unwrap().things[idx];
        t.x = 12.0;
        t.y = 12.0;
    }
    let mut worst = 0.0f32;
    for _ in 0..120 {
        let (a0, x0, y0) = {
            let t = &gs.world.as_ref().unwrap().things[idx];
            (t.angle, t.x, t.y)
        };
        swim_on(
            gs.world.as_mut().unwrap(),
            idx,
            a0 + PI,
            DinoType::Mosasaurus.def().speed,
            MOSA_TURN,
            frame,
        );
        let t = &gs.world.as_ref().unwrap().things[idx];
        let d = (t.x - x0).hypot(t.y - y0).max(1e-9);
        worst = worst.max(wrap_angle(t.angle - a0).abs() / d);
    }
    assert!(worst <= MOSA_TURN + 1e-4);

    // Strike time fits 2s limit
    let need = (MOSA_RANGE_MAX + MOSA_OVERSHOOT) / (DinoType::Mosasaurus.def().speed * MOSA_STRIKE);
    assert!(need <= 2.0);

    // Shapes test (never leaves water or gets stuck)
    let max_pivot = TAU / MOSA_SPIN + 0.05;
    let shapes: [(&str, &[&str]); 6] = [
        ("a small pond", &["%..P...................%", "%...DDDD...............%", "%...DvDD...............%", "%...DDDD...............%", "%...DDDD...............%"]),
        ("a one-wide channel", &["%..P...................%", "%......................%", "%.vDDDDDDDDDDDDDDDDDDD.%", "%......................%"]),
        ("a dead-end bay", &["%..P...................%", "%.DDDDDDDD.............%", "%.DDvDDDDDDDDDDDDDDD...%", "%.DDDDDDDD.............%"]),
        ("an L-shaped lake", &["%..P...................%", "%.DDDDDDDDDDDD.........%", "%.DvDDDDDDDDDD.........%", "%.DDDDDDDDDDDD.........%", "%.DDD..................%", "%.DDD..................%", "%.DDD..................%", "%.DDDDDDDDDDDDDDD......%", "%.DDDDDDDDDDDDDDD......%"]),
        ("the shallows", &["%..P...................%", "%.~~~~~~~~~~~~~~~~~~~~.%", "%.~~~~~~~~v~~~~~~~~~~~.%", "%.~~~~~~~~~~~~~~~~~~~~.%"]),
        ("a swamp full of trees", &["%..P....T...T...T......%", "%...T.......T.....T....%", "%.T.......v........T...%", "%.....T.....T...T......%", "%..T....T..........T...%", "%......................%"]),
    ];
    let spots = [(2.5f32, 1.5f32), (20.5, 1.5), (22.5, 9.5), (2.5, 22.5), (12.5, 1.5)];
    let saved = gs.levels[3].clone();
    for (name, body) in shapes {
        let mut rows = vec!["%".repeat(24)];
        for &r in body {
            rows.push(r.to_string());
        }
        while rows.len() < 24 {
            rows.push("%".repeat(24));
        }
        let mut lvl = saved.clone();
        lvl.grid = rows;
        lvl.floor = if name.contains("swamp") { "water" } else { "grass" }.to_string();
        gs.levels[3] = lvl;
        gs.load_level(3, false);
        let m_idx = gs
            .world
            .as_ref()
            .unwrap()
            .things
            .iter()
            .position(|t| t.dino_type == Some(DinoType::Mosasaurus))
            .unwrap();
        gs.world.as_mut().unwrap().things[m_idx].state = DinoState::Chase;
        let mut longest = 0.0f32;
        let mut still = 0.0f32;
        let mut off = 0usize;
        let mut win_start = 0usize;
        let mut win_path = 0.0f32;
        let mut worst_win = 1e9f32;
        let mut cells = HashSet::new();
        let (mut px, mut py) = (
            gs.world.as_ref().unwrap().things[m_idx].x,
            gs.world.as_ref().unwrap().things[m_idx].y,
        );
        for f in 0..(40 * 60) {
            let sp = spots[(f / 480) % spots.len()];
            gs.player.x = sp.0;
            gs.player.y = sp.1;
            gs.player.inv_t = 1e9;
            update_dino(&mut gs, m_idx, frame);
            let w = gs.world.as_mut().unwrap();
            if w.mosa_hold > 0.0 {
                w.mosa_hold -= frame;
            }
            let t = &w.things[m_idx];
            let m = (t.x - px).hypot(t.y - py);
            px = t.x;
            py = t.y;
            win_path += m;
            if f - win_start >= 180 {
                worst_win = worst_win.min(win_path);
                win_start = f;
                win_path = 0.0;
            }
            still = if m < 1e-4 { still + frame } else { 0.0 };
            longest = longest.max(still);
            cells.insert((t.y as usize) * MW + (t.x as usize));
            for (cx, cy) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
                let bx = t.x + cx * MOSA_R * 0.98;
                let by = t.y + cy * MOSA_R * 0.98;
                if w.solid_at(bx, by) || w.depth_at(bx, by) == DRY {
                    off += 1;
                }
            }
        }
        assert_eq!(off, 0, "{name} left water");
        assert!(longest < max_pivot, "{name} stopped for {longest}s");
        assert!(worst_win > 0.5, "{name} worst 3s win {worst_win}");
        assert!(cells.len() >= 5, "{name} visited only {} cells", cells.len());
    }
    gs.levels[3] = saved;
}

#[test]
fn save_continue_and_settings_roundtrip() {
    let mut gs = make_game();
    gs.start_game(false);
    assert!(gs.set.run.is_none());

    gs.total_score = 420;
    gs.player.max_roars = 2;
    gs.player.roars = 2;
    gs.load_level(2, false);
    let saved = gs.set.run.clone().expect("reaching floor 2 saves run");
    assert_eq!(saved.floor, 2);
    assert_eq!(saved.score, 420);
    assert_eq!(saved.roars, 2);
    assert_eq!(saved.max_roars, 2);

    // Playtesting leaves saved run alone
    gs.playtesting = true;
    gs.total_score = 9999;
    gs.load_level(4, false);
    assert_eq!(gs.set.run.as_ref().unwrap().floor, 2);
    assert_eq!(gs.set.run.as_ref().unwrap().score, 420);
    gs.playtesting = false;

    // Continuing restores state
    gs.total_score = 0;
    gs.player.roars = 0;
    gs.continue_game();
    assert_eq!(gs.cur_level, 2);
    assert_eq!(gs.total_score, 420);
    assert_eq!(gs.player.roars, 2);

    // Damaged settings JSON is ignored cleanly
    let bad = Settings::from_json_str("{not valid json", 7, 3);
    assert_eq!(bad.music_vol, 1.0);
    assert!(bad.run.is_none());
}

#[test]
fn keybindings_rebind_swap_reset_and_persist() {
    use rex_rumble::storage::{BindAction, KeyBindings};

    let mut kb = KeyBindings::default();
    assert_eq!(kb.get(BindAction::MoveForward), "W");
    assert_eq!(kb.get(BindAction::Claw), "Shift");
    assert_eq!(kb.get(BindAction::Bite), "Space");
    assert_eq!(kb.get(BindAction::Roar), "R");
    assert!(kb.matches_key(BindAction::Claw, "LShift"));
    assert!(kb.matches_key(BindAction::Claw, "RShift"));
    assert!(kb.matches_key(BindAction::Claw, "Shift"));
    assert_eq!(KeyBindings::display_key("Shift"), "Shift");
    assert_eq!(KeyBindings::display_key("LCtrl"), "L Ctrl");
    assert_eq!(KeyBindings::display_key("RCtrl"), "R Ctrl");
    assert_eq!(KeyBindings::display_key("LAlt"), "L Alt");
    assert_eq!(KeyBindings::display_key("RAlt"), "R Alt");

    // Rebind to a free key
    kb.set_or_swap(BindAction::Claw, "J".to_string());
    assert_eq!(kb.get(BindAction::Claw), "J");
    assert!(!kb.is_bound("Shift"));

    // Binding LShift or RShift normalizes to unified "Shift"
    kb.set_or_swap(BindAction::Claw, "RShift".to_string());
    assert_eq!(kb.get(BindAction::Claw), "Shift");
    assert!(kb.is_bound("LShift"));

    // Swap when binding to an already-used key (case-insensitive)
    kb.set_or_swap(BindAction::Claw, "J".to_string());
    kb.set_or_swap(BindAction::Roar, "j".to_string());
    assert_eq!(kb.get(BindAction::Roar), "j");
    assert_eq!(kb.get(BindAction::Claw), "R");

    // Legacy JSON without `keys` loads defaults cleanly
    let legacy = Settings::from_json_str(r#"{"music":false,"best":100}"#, 7, 3);
    assert_eq!(legacy.keys, KeyBindings::default());
    assert!(!legacy.music);
    assert_eq!(legacy.best, 100);

    // Round-trip custom bindings through JSON
    let mut custom = Settings::default();
    custom.keys = kb.clone();
    let json = serde_json::to_string(&custom).unwrap();
    let restored = Settings::from_json_str(&json, 7, 3);
    assert_eq!(restored.keys, kb);

    // Empty bindings sanitize back to defaults
    let mut dirty = custom;
    dirty.keys.move_forward = "   ".to_string();
    dirty.sanitize(7, 3);
    assert_eq!(dirty.keys.get(BindAction::MoveForward), "W");

    // Reset restores full defaults
    dirty.keys.reset_defaults();
    assert_eq!(dirty.keys, KeyBindings::default());
}

#[test]
fn per_level_scoring_and_rank_breakdown() {
    let mut gs = make_game();
    gs.load_level(0, false);
    gs.total_score = 100;
    gs.floor_start_score = 100;

    // 1. Collect 2 eggs (+100 pts)
    let egg_idxs: Vec<usize> = gs
        .world
        .as_ref()
        .unwrap()
        .things
        .iter()
        .enumerate()
        .filter(|(_, t)| t.kind == ThingKind::Item && t.item_type == Some(ItemType::Egg))
        .map(|(i, _)| i)
        .take(2)
        .collect();
    for ei in egg_idxs {
        pickup(&mut gs, ei);
    }

    // 2. Claw interrupt on a telegraphing raptor (+24 dmg, +1 interrupt)
    let r_idx = gs
        .world
        .as_ref()
        .unwrap()
        .things
        .iter()
        .position(|t| t.dino_type == Some(DinoType::Raptor))
        .expect("floor 0 has raptor");
    {
        let w = gs.world.as_mut().unwrap();
        let t = &mut w.things[r_idx];
        t.state = DinoState::Wind;
        t.tell = 0.35;
        t.int_cd = 0.0;
        t.hp = 100.0;
        gs.player.x = t.x - 0.8;
        gs.player.y = t.y;
    }
    hurt_dino(&mut gs, r_idx, 24.0, AttackKind::Claw, false);
    // 3. Punish bite (+40 dmg, +1 punish_bite)
    hurt_dino(&mut gs, r_idx, 40.0, AttackKind::Bite, true);

    // 4. Roar stun nearby raptor
    {
        let w = gs.world.as_mut().unwrap();
        let t = &mut w.things[r_idx];
        t.state = DinoState::Chase;
        t.stun = 0.0;
    }
    gs.player.roars = 1;
    gs.mode = GameMode::Play;
    rex_rumble::combat::do_roar(&mut gs);

    // 5. Controlled player damage (20 dmg) & clear time
    gs.player.inv_t = 0.0;
    rex_rumble::combat::hurt_player(&mut gs, 20.0);
    gs.world.as_mut().unwrap().time = 50.0;

    gs.level_clear();
    let r = gs.last_report.clone().expect("last_report must be set on clear");
    assert_eq!(r.eggs, 2);
    assert_eq!(r.eggs_pts, 100);
    assert_eq!(r.all_eggs_bonus, 0);
    assert_eq!(r.dmg_dealt, 64);
    assert_eq!(r.dmg_dealt_pts, 32);
    assert_eq!(r.dmg_taken, 20);
    assert_eq!(r.dmg_taken_pen, 100);
    assert_eq!(r.no_hit_bonus, 0);
    assert_eq!(r.interrupts, 1);
    assert_eq!(r.interrupt_pts, 75);
    assert_eq!(r.punish_bites, 1);
    assert_eq!(r.punish_pts, 50);
    assert!(r.roar_stuns >= 1);
    assert_eq!(r.roar_stun_pts, r.roar_stuns * 40);
    assert_eq!(gs.total_score, gs.floor_start_score + r.floor_total);
    assert!(r.is_new_best);
    assert_eq!(gs.set.floor_best[0].score, r.floor_total);
    assert_eq!(gs.set.floor_best[0].rank, r.rank);

    // Backwards-compatible settings JSON without `floorBest`
    let legacy = Settings::from_json_str(r#"{"music":true}"#, 7, 3);
    assert_eq!(legacy.floor_best.len(), 7);
    let json = serde_json::to_string(&gs.set).unwrap();
    let restored = Settings::from_json_str(&json, 7, 3);
    assert_eq!(restored.floor_best[0].score, r.floor_total);

    // Untouched clear awards no-hit bonus and zero damage penalty, but rushing with 0 clears
    // must NOT earn A or S under the tightened benchmark.
    gs.load_level(0, false);
    gs.world.as_mut().unwrap().time = 10.0;
    gs.level_clear();
    let r2 = gs.last_report.clone().unwrap();
    assert_eq!(r2.dmg_taken, 0);
    assert_eq!(r2.dmg_taken_pen, 0);
    assert_eq!(r2.no_hit_bonus, 300);
    assert!(
        matches!(r2.rank, "D" | "C"),
        "rushing Floor 0 untouched with no clears should be D or C, got {}",
        r2.rank
    );

    // Beating ONLY the boss on Floor 6 (Iron Forge) without clearing the rest must NOT yield A or S
    gs.load_level(6, false);
    let boss_i = gs
        .world
        .as_ref()
        .unwrap()
        .things
        .iter()
        .position(|t| t.kind == ThingKind::Dino && t.is_boss)
        .unwrap();
    scare_off(&mut gs, boss_i);
    gs.world.as_mut().unwrap().time = 60.0;
    gs.level_clear();
    let r_forge = gs.last_report.clone().unwrap();
    assert!(
        !matches!(r_forge.rank, "A" | "S"),
        "boss-only clear on Iron Forge should not get A or S, got {}",
        r_forge.rank
    );

    // Taking > 25 damage caps even a high-scoring full clear at A (cannot get S)
    gs.load_level(0, false);
    let all_eggs: Vec<usize> = gs
        .world
        .as_ref()
        .unwrap()
        .things
        .iter()
        .enumerate()
        .filter(|(_, t)| t.kind == ThingKind::Item && t.item_type == Some(ItemType::Egg))
        .map(|(i, _)| i)
        .collect();
    for ei in all_eggs {
        pickup(&mut gs, ei);
    }
    let all_dinos: Vec<usize> = gs
        .world
        .as_ref()
        .unwrap()
        .things
        .iter()
        .enumerate()
        .filter(|(_, t)| t.kind == ThingKind::Dino)
        .map(|(i, _)| i)
        .collect();
    let total_hp: f32 = {
        let w = gs.world.as_ref().unwrap();
        all_dinos.iter().map(|&i| w.things[i].max_hp).sum()
    };
    for &di in &all_dinos {
        scare_off(&mut gs, di);
    }
    {
        let w = gs.world.as_mut().unwrap();
        w.dmg_dealt = total_hp;
        w.interrupts = 4;
        w.punish_bites = 4;
        w.roar_stuns = 6;
        w.time = 20.0;
    }
    gs.level_clear();
    let r_s = gs.last_report.clone().unwrap();
    assert_eq!(r_s.rank, "S", "fast clean full clear on Floor 0 should earn S");

    // Same full clear but with 26 dmg taken must be capped below S
    gs.load_level(0, false);
    let all_eggs2: Vec<usize> = gs
        .world
        .as_ref()
        .unwrap()
        .things
        .iter()
        .enumerate()
        .filter(|(_, t)| t.kind == ThingKind::Item && t.item_type == Some(ItemType::Egg))
        .map(|(i, _)| i)
        .collect();
    for ei in all_eggs2 {
        pickup(&mut gs, ei);
    }
    let all_dinos2: Vec<usize> = gs
        .world
        .as_ref()
        .unwrap()
        .things
        .iter()
        .enumerate()
        .filter(|(_, t)| t.kind == ThingKind::Dino)
        .map(|(i, _)| i)
        .collect();
    for &di in &all_dinos2 {
        scare_off(&mut gs, di);
    }
    {
        let w = gs.world.as_mut().unwrap();
        w.dmg_dealt = total_hp;
        w.dmg_taken = 26.0;
        w.interrupts = 6;
        w.punish_bites = 6;
        w.roar_stuns = 8;
        w.time = 10.0;
    }
    gs.level_clear();
    let r_cap = gs.last_report.clone().unwrap();
    assert_ne!(r_cap.rank, "S", "taking > 25 damage must cap rank below S");
}

#[test]
fn clear_tally_animation_emits_sfx_and_skips_cleanly() {
    let mut gs = make_game();
    gs.load_level(0, false);

    // Give every row non-zero interesting stats
    let egg_idxs: Vec<usize> = gs
        .world
        .as_ref()
        .unwrap()
        .things
        .iter()
        .enumerate()
        .filter(|(_, t)| t.kind == ThingKind::Item && t.item_type == Some(ItemType::Egg))
        .map(|(i, _)| i)
        .take(3)
        .collect();
    for ei in egg_idxs {
        pickup(&mut gs, ei);
    }
    let w = gs.world.as_mut().unwrap();
    w.dmg_dealt = 120.0;
    w.interrupts = 1;
    w.punish_bites = 1;
    w.roar_stuns = 2;
    w.time = 45.0;

    gs.level_clear();
    gs.audio_events.clear();
    let final_score = gs.last_report.as_ref().unwrap().floor_total;
    assert!(!gs.clear_tally.done);
    assert_eq!(gs.clear_tally.shown_floor_score, 0);

    let mut saw_tick = false;
    let mut saw_row = false;
    let mut saw_rank = false;
    let mut saw_new_best = false;
    let mut prev_shown = 0u32;
    for _ in 0..420 {
        gs.tick_clear(1.0 / 60.0);
        assert!(
            gs.clear_tally.shown_floor_score >= prev_shown,
            "score must climb monotonically when no damage taken"
        );
        prev_shown = gs.clear_tally.shown_floor_score;
        for ev in gs.audio_events.drain(..) {
            if let AudioEvent::Sfx(kind) = ev {
                match kind {
                    SfxKind::TallyTick(_) => saw_tick = true,
                    SfxKind::TallyRow(_) => saw_row = true,
                    SfxKind::RankSlam(_) => saw_rank = true,
                    SfxKind::NewBest => saw_new_best = true,
                    _ => {}
                }
            }
        }
        if gs.clear_tally.done {
            break;
        }
    }
    assert!(gs.clear_tally.done, "tally should finish well within 7 seconds");
    assert!(gs.clear_tally.rank_shown);
    assert_eq!(gs.clear_tally.shown_floor_score, final_score);
    assert!(saw_tick && saw_row && saw_rank && saw_new_best);

    // Mid-animation skip snaps immediately to final values and emits RankSlam
    gs.load_level(0, false);
    gs.world.as_mut().unwrap().dmg_dealt = 80.0;
    gs.world.as_mut().unwrap().time = 30.0;
    gs.level_clear();
    gs.audio_events.clear();
    for _ in 0..10 {
        gs.tick_clear(1.0 / 60.0);
    }
    assert!(!gs.clear_tally.done);
    let skip_target = gs.last_report.as_ref().unwrap().floor_total;
    gs.skip_clear_tally();
    assert!(gs.clear_tally.done);
    assert!(gs.clear_tally.rank_shown);
    assert_eq!(gs.clear_tally.shown_floor_score, skip_target);
    assert!(gs
        .audio_events
        .iter()
        .any(|e| matches!(e, AudioEvent::Sfx(SfxKind::RankSlam(_)))));
}

#[test]
fn third_person_spring_arm_stays_outside_walls_and_corners() {
    let mut gs = make_game();
    let art = ArtBank::load_embedded().expect("art bank");
    gs.load_level(1, false); // Fernback Ruins
    gs.player.view = 1.0;

    // 1. Exact Fernback Ruins NW corner scenario + flat walls + corridors
    let cases: &[(f32, f32, f32, &str)] = &[
        (1.6, 2.3, 0.72, "fernback NW corner SE"),
        (5.5, 24.5, -0.55, "fernback south wall NE"),
        (5.5, 24.2, -0.55, "fernback south wall inner NE"),
        (4.5, 24.4, -0.55, "fernback south-west NE"),
        (6.5, 24.4, -2.5, "fernback south-east NW"),
        (2.5, 12.5, 0.0, "fernback corridor E"),
    ];
    let mut buf = vec![0u32; RW * RH];
    let mut zbuf = [0.0f32; RW];
    for &(px, py, ang, label) in cases {
        gs.player.x = px;
        gs.player.y = py;
        gs.player.ang = ang;
        gs.player.update_basis();
        gs.player.cam_back = gs.set.behind_dist;
        let w = gs.world.as_ref().unwrap();
        let cam = camera(&gs.player, w, 0.0);
        assert!(!w.solid_at(cam.x, cam.y), "{label}: camera entered solid wall at ({:.2}, {:.2})", cam.x, cam.y);
        assert!(w.walls_clear(cam.x, cam.y, gs.player.x, gs.player.y), "{label}: wall blocks camera->Rex LOS");
        assert!(cam.back <= gs.set.behind_dist + 1e-4, "{label}: cam.back exceeded desired distance");
        render_world(w, &gs.player, &cam, &art, (&mut buf[..]).try_into().unwrap(), &mut zbuf);
        for (i, &z) in zbuf.iter().enumerate() {
            assert!(z.is_finite() && z > 0.01, "{label}: bad zbuf[{i}] = {z}");
        }
    }

    // 2. Backing flat against a wall compresses boom and fades Rex smoothly out
    {
        let w = gs.world.as_mut().unwrap();
        for y in 1..(w.height - 1) {
            for x in 1..(w.width - 1) {
                w.tiles[y * w.width + x] = 0;
            }
        }
        w.doors.clear();
        w.things.clear();
        w.solid_indices.clear();
    }
    gs.player.ang = 0.0;
    gs.player.update_basis();
    gs.player.cam_back = gs.set.behind_dist;

    // Open space -> full configured 1.55 boom, opaque Rex
    gs.player.x = 6.0;
    gs.player.y = 6.0;
    let cam_open = camera(&gs.player, gs.world.as_ref().unwrap(), 0.0);
    assert!((cam_open.back - 1.55).abs() < 0.09, "expected ~1.55 open boom, got {}", cam_open.back);
    assert_eq!(cam_open.rex_alpha, 255);

    // Mid-compression (~0.62 behind Rex) -> Rex partially faded
    gs.player.x = 1.88;
    let cam_mid = camera(&gs.player, gs.world.as_ref().unwrap(), 0.0);
    assert!(cam_mid.back < 0.75 && cam_mid.back > 0.35, "expected mid compression, got {}", cam_mid.back);
    assert!(cam_mid.rex_alpha > 0 && cam_mid.rex_alpha < 255, "expected smooth Rex fade, got {}", cam_mid.rex_alpha);

    // Pressed flat against wall -> boom < 0.35, Rex hidden cleanly so his back never fills the screen
    gs.player.x = 1.32;
    let cam_tight = camera(&gs.player, gs.world.as_ref().unwrap(), 0.0);
    assert!(cam_tight.back < 0.35, "expected tight compression, got {}", cam_tight.back);
    assert_eq!(cam_tight.rex_alpha, 0);
    assert!(cam_tight.rex.is_none());
}

#[test]
fn spring_arm_closeup_raises_fp_claws_and_jaws() {
    use rex_rumble::render::is_first_person_effective;
    use rex_rumble::ui::hud::draw_hud;
    use rex_rumble::ui::{Canvas, FontCache, UH, UW};

    let art = ArtBank::load_embedded().expect("art bank");
    let mut fonts = FontCache::new();
    let mut gs = make_game();
    gs.load_level(1, false);
    gs.set.behind = true;
    gs.player.view = 1.0;
    {
        let w = gs.world.as_mut().unwrap();
        for y in 1..(w.height - 1) {
            for x in 1..(w.width - 1) {
                w.tiles[y * w.width + x] = 0;
            }
        }
        w.doors.clear();
        w.things.clear();
        w.solid_indices.clear();
    }
    gs.player.ang = 0.0;
    gs.player.update_basis();
    gs.player.cam_back = gs.set.behind_dist;
    gs.player.inv_t = 0.0;

    // 1. Mid-compression (0.35 < back < 0.75): Rex is still partially visible -> NO 1st-person arms
    gs.player.x = 1.88;
    gs.player.y = 6.0;
    gs.player.fp_arms = 0.0;
    assert!(!is_first_person_effective(&gs.player, gs.world.as_ref().unwrap()));
    for _ in 0..15 {
        gs.update(1.0 / 60.0);
    }
    assert_eq!(gs.player.fp_arms, 0.0);
    let mut cv_no_arms = Canvas::new(UW, UH);
    draw_hud(&mut cv_no_arms, &mut fonts, &art, &gs);

    // 2. Backed flat against wall (back <= 0.35): Rex gone -> 1st-person claws smoothly rise to 1.0
    gs.player.x = 1.32;
    gs.player.y = 6.0;
    assert!(is_first_person_effective(&gs.player, gs.world.as_ref().unwrap()));
    for _ in 0..15 {
        gs.update(1.0 / 60.0);
    }
    assert!((gs.player.fp_arms - 1.0).abs() < 1e-4, "expected fp_arms=1.0, got {}", gs.player.fp_arms);
    let mut cv_arms = Canvas::new(UW, UH);
    draw_hud(&mut cv_arms, &mut fonts, &art, &gs);
    let bottom_diff = (420..UH)
        .flat_map(|y| (0..UW).map(move |x| y * UW + x))
        .filter(|&i| cv_arms.buf[i] != cv_no_arms.buf[i])
        .count();
    assert!(
        bottom_diff > 5000,
        "expected 1st-person claws to render visibly at bottom (diff={bottom_diff})"
    );

    // 3. Bite attack while compressed into 1st-person slams Bite jaws visibly
    rex_rumble::combat::attack(&mut gs, AttackKind::Bite);
    for _ in 0..10 {
        gs.update(1.0 / 60.0);
    }
    let mut cv_bite = Canvas::new(UW, UH);
    draw_hud(&mut cv_bite, &mut fonts, &art, &gs);
    let top_diff = (0..180)
        .flat_map(|y| (160..800).map(move |x| y * UW + x))
        .filter(|&i| cv_bite.buf[i] != cv_arms.buf[i])
        .count();
    assert!(top_diff > 3000, "expected 1st-person Bite jaws to render visibly (diff={top_diff})");

    // 4. Stepping back out into open space tucks 1st-person claws cleanly away
    gs.player.x = 6.0;
    gs.player.y = 6.0;
    gs.player.atk = None;
    for _ in 0..20 {
        gs.update(1.0 / 60.0);
    }
    assert!(!is_first_person_effective(&gs.player, gs.world.as_ref().unwrap()));
    assert_eq!(gs.player.fp_arms, 0.0);
}

#[test]
fn third_person_claw_swipe_renders_behind_rex() {
    let mut gs = make_game();
    let art = ArtBank::load_embedded().expect("art bank");
    gs.load_level(1, false);
    gs.player.view = 1.0;
    gs.player.x = 18.0;
    gs.player.y = 21.0;
    gs.player.ang = 0.0;
    gs.player.update_basis();

    // Baseline: mid-claw pose WITHOUT swipe arc (via manual attack-free render using same rex frame).
    // Compare directly against mid-claw render with swipe enabled:
    // First render with swipe off (atk = None) to know empty background, and check Rex's center body pixels.
    let mut buf_idle = vec![0u32; RW * RH];
    let mut zbuf_idle = [0.0f32; RW];
    let mut buf_claw = vec![0u32; RW * RH];
    let mut zbuf_claw = [0.0f32; RW];

    gs.player.atk = None;
    let cam_idle = camera(&gs.player, gs.world.as_ref().unwrap(), 0.0);
    render_world(
        gs.world.as_ref().unwrap(),
        &gs.player,
        &cam_idle,
        &art,
        (&mut buf_idle[..]).try_into().unwrap(),
        &mut zbuf_idle,
    );

    gs.player.atk = Some(rex_rumble::world::AttackState {
        kind: AttackKind::Claw,
        t: 0.14,
        done: false,
        dur: 0.28,
        at: 0.1,
        reach: 1.8,
        arc: 0.9,
        dmg: 18.0,
        max_targets: 3,
    });
    let cam_claw = camera(&gs.player, gs.world.as_ref().unwrap(), 0.0);
    render_world(
        gs.world.as_ref().unwrap(),
        &gs.player,
        &cam_claw,
        &art,
        (&mut buf_claw[..]).try_into().unwrap(),
        &mut zbuf_claw,
    );

    // Verify swipe actually drew visible cream/gold pixels ahead/beside Rex.
    let mut swipe_pixels = 0usize;
    for i in 0..(RW * RH) {
        if buf_claw[i] != buf_idle[i] {
            let r = buf_claw[i] & 0xff;
            let g = (buf_claw[i] >> 8) & 0xff;
            let b = (buf_claw[i] >> 16) & 0xff;
            if r > 220 && g > 200 && b < 240 {
                swipe_pixels += 1;
            }
        }
    }
    assert!(swipe_pixels > 20, "expected visible 3rd-person swipe pixels, got {swipe_pixels}");

    // Verify every opaque pixel of Rex's sprite (`rex_5`, since u = 0.5) matches the rendered buffer
    // exactly (not tinted/overwritten by the swipe arc).
    let rex_frame = &art.sprites.get("rex").unwrap()[5];
    let sw = rex_frame.w;
    let mut rex_t = cam_claw.rex.as_ref().unwrap().clone();
    rex_t.frame = 5;
    let det = cam_claw.plane_x * cam_claw.dir_y - cam_claw.dir_x * cam_claw.plane_y;
    let inv_det = 1.0 / det;
    let sx = rex_t.x - cam_claw.x;
    let sy = rex_t.y - cam_claw.y;
    let tx_p = inv_det * (cam_claw.dir_y * sx - cam_claw.dir_x * sy);
    let ty_p = inv_det * (-cam_claw.plane_y * sx + cam_claw.plane_x * sy);
    let horizon = (((RH / 2) as f32 + cam_claw.pitch) as i32).clamp(24, RH as i32 - 24) as f32;
    let size = ((RH as f32 / ty_p) * rex_t.scale).abs() as i32;
    let v_move = (-(rex_t.scale - 1.0) * 0.5 + rex_t.v_off + rex_t.sink + cam_claw.eye_h - 0.5)
        * RH as f32
        / ty_p;
    let screen_x = ((RW as f32 / 2.0) * (1.0 + tx_p / ty_p)) as i32;
    let x0 = screen_x - size / 2;
    let y0 = (horizon + v_move - size as f32 / 2.0) as i32;
    let tstep = sw as f32 / size as f32;
    let tint = &art.spr_shade[7];
    let mut checked = 0usize;
    for xi in x0.max(0)..(x0 + size).min(RW as i32) {
        let tx = ((xi - x0) as f32 * tstep) as usize;
        for yi in y0.max(0)..(y0 + size).min(RH as i32) {
            let ty = ((yi - y0) as f32 * tstep) as usize;
            let c = rex_frame.px[ty * sw + tx];
            if c != 0 {
                let r = tint[0][(c & 0xff) as usize];
                let g = tint[1][((c >> 8) & 0xff) as usize];
                let b = tint[2][((c >> 16) & 0xff) as usize];
                let expected = rex_rumble::constants::rgba(r, g, b, 255);
                assert_eq!(
                    buf_claw[yi as usize * RW + xi as usize],
                    expected,
                    "opaque Rex pixel at ({xi},{yi}) was overwritten by swipe!"
                );
                checked += 1;
            }
        }
    }
    assert!(checked > 200, "expected to verify >200 opaque Rex pixels, checked {checked}");
}

#[test]
#[ignore]
fn export_bugfix_verify_png() {
    let mut gs = make_game();
    let art = ArtBank::load_embedded().expect("art bank");
    let mut fonts = rex_rumble::ui::FontCache::new();
    gs.load_level(1, false);
    gs.player.view = 1.0;
    gs.player.x = 18.0;
    gs.player.y = 21.0;
    gs.player.ang = 0.0;
    gs.player.update_basis();
    gs.player.atk = Some(rex_rumble::world::AttackState {
        kind: AttackKind::Claw,
        t: 0.14,
        done: false,
        dur: 0.28,
        at: 0.1,
        reach: 1.8,
        arc: 0.9,
        dmg: 18.0,
        max_targets: 3,
    });
    let w = gs.world.as_ref().unwrap();
    let cam = camera(&gs.player, w, 0.0);
    let mut buf = vec![0u32; RW * RH];
    let mut zbuf = [0.0f32; RW];
    render_world(w, &gs.player, &cam, &art, (&mut buf[..]).try_into().unwrap(), &mut zbuf);

    let mut ui = rex_rumble::ui::Canvas::new(rex_rumble::ui::UW, rex_rumble::ui::UH);
    // Upscale 480x270 -> 960x540 nearest
    for y in 0..rex_rumble::ui::UH {
        let sy = y / 2;
        for x in 0..rex_rumble::ui::UW {
            let sx = x / 2;
            ui.buf[y * rex_rumble::ui::UW + x] = buf[sy * RW + sx];
        }
    }
    rex_rumble::ui::hud::draw_hud(&mut ui, &mut fonts, &art, &gs);

    // Save raw RGB PPM then convert via sips
    let ppm_path = "/Users/richdurham/.gemini/antigravity/brain/23255535-7081-40c0-90d9-67b2e0eb0539/scratch/bugfix_verify.ppm";
    let mut data = format!("P6\n{} {}\n255\n", rex_rumble::ui::UW, rex_rumble::ui::UH).into_bytes();
    for &p in &ui.buf {
        data.push((p & 0xff) as u8);
        data.push(((p >> 8) & 0xff) as u8);
        data.push(((p >> 16) & 0xff) as u8);
    }
    std::fs::write(ppm_path, data).expect("write ppm");
}

#[test]
#[ignore]
fn export_fp_hud_verify_pngs() {
    let mut gs = make_game();
    let art = ArtBank::load_embedded().expect("art bank");
    let mut fonts = rex_rumble::ui::FontCache::new();
    gs.load_level(0, false);
    gs.player.view = 0.0;

    let cases: &[(&str, Option<rex_rumble::world::AttackState>)] = &[
        ("fp_verify_idle", None),
        (
            "fp_verify_claw",
            Some(rex_rumble::world::AttackState {
                kind: AttackKind::Claw,
                t: 0.11,
                done: false,
                dur: 0.28,
                at: 0.1,
                reach: 1.8,
                arc: 0.9,
                dmg: 18.0,
                max_targets: 3,
            }),
        ),
        (
            "fp_verify_bite",
            Some(rex_rumble::world::AttackState {
                kind: AttackKind::Bite,
                t: 0.14,
                done: false,
                dur: 0.45,
                at: 0.14,
                reach: 1.6,
                arc: 0.7,
                dmg: 32.0,
                max_targets: 1,
            }),
        ),
    ];

    for (name, atk) in cases {
        gs.player.atk = *atk;
        let w = gs.world.as_ref().unwrap();
        let cam = camera(&gs.player, w, 0.0);
        let mut buf = vec![0u32; RW * RH];
        let mut zbuf = [0.0f32; RW];
        render_world(w, &gs.player, &cam, &art, (&mut buf[..]).try_into().unwrap(), &mut zbuf);
        let mut ui = rex_rumble::ui::Canvas::new(rex_rumble::ui::UW, rex_rumble::ui::UH);
        ui.blit_world_2x((&buf[..]).try_into().unwrap());
        rex_rumble::ui::hud::draw_hud(&mut ui, &mut fonts, &art, &gs);
        let ppm_path = format!(
            "/Users/richdurham/.gemini/antigravity/brain/23255535-7081-40c0-90d9-67b2e0eb0539/scratch/fp_hud/{name}.ppm"
        );
        let mut data = format!("P6\n{} {}\n255\n", rex_rumble::ui::UW, rex_rumble::ui::UH).into_bytes();
        for &p in &ui.buf {
            data.push((p & 0xff) as u8);
            data.push(((p >> 8) & 0xff) as u8);
            data.push(((p >> 16) & 0xff) as u8);
        }
        std::fs::write(&ppm_path, data).expect("write ppm");
    }
}

#[test]
#[ignore]
fn export_cutaway_verify_pngs() {
    let mut gs = make_game();
    let art = ArtBank::load_embedded().expect("art bank");
    let mut fonts = rex_rumble::ui::FontCache::new();
    gs.load_level(1, false);
    gs.player.view = 1.0;

    let cases: &[(usize, &str, f32, f32, f32)] = &[
        (1, "cutaway_back_wall", 5.5, 21.5, -0.55),
        (1, "cutaway_pillar", 4.5, 15.6, -PI * 0.5),
        (4, "cutaway_basalt_corner", 11.2, 7.6, PI * 0.92),
    ];
    for &(floor, name, px, py, ang) in cases {
        gs.load_level(floor, false);
        gs.player.view = 1.0;
        gs.player.x = px;
        gs.player.y = py;
        gs.player.ang = ang;
        gs.player.update_basis();
        let w = gs.world.as_ref().unwrap();
        let cam = camera(&gs.player, w, 0.0);
        let mut buf = vec![0u32; RW * RH];
        let mut zbuf = [0.0f32; RW];
        render_world(w, &gs.player, &cam, &art, (&mut buf[..]).try_into().unwrap(), &mut zbuf);
        let mut ui = rex_rumble::ui::Canvas::new(rex_rumble::ui::UW, rex_rumble::ui::UH);
        ui.blit_world_2x((&buf[..]).try_into().unwrap());
        rex_rumble::ui::hud::draw_hud(&mut ui, &mut fonts, &art, &gs);
        let ppm_path = format!(
            "/Users/richdurham/.gemini/antigravity/brain/23255535-7081-40c0-90d9-67b2e0eb0539/scratch/cutaway_verify/{name}.ppm"
        );
        std::fs::create_dir_all(
            "/Users/richdurham/.gemini/antigravity/brain/23255535-7081-40c0-90d9-67b2e0eb0539/scratch/cutaway_verify",
        )
        .unwrap();
        let mut data = format!("P6\n{} {}\n255\n", rex_rumble::ui::UW, rex_rumble::ui::UH).into_bytes();
        for &p in &ui.buf {
            data.push((p & 0xff) as u8);
            data.push(((p >> 8) & 0xff) as u8);
            data.push(((p >> 16) & 0xff) as u8);
        }
        std::fs::write(&ppm_path, data).expect("write ppm");
    }
}

#[test]
fn lava_wall_hurts_and_lightly_repels_player() {
    let mut gs = make_game();
    gs.load_level(4, false); // Bubbling Basalt (lava walls)
    for t in &mut gs.world.as_mut().unwrap().things {
        if t.kind == ThingKind::Dino {
            t.state = DinoState::Sleep;
        }
    }

    // Press right up against west lava wall at x=1.0 (player center at 1.27, radius 0.26 -> dist 0.27 <= 0.285)
    gs.player.x = 1.27;
    gs.player.y = 2.5;
    gs.player.inv_t = 0.0;
    gs.player.hp = gs.player.max_hp;
    gs.input.fwd = 0.0;
    gs.input.strafe = 0.0;
    let start_x = gs.player.x;
    let start_hp = gs.player.hp;

    gs.update(1.0 / 60.0);
    assert!(gs.player.hp < start_hp, "lava wall must damage player on contact");
    assert!(gs.player.lava_push_x > 0.0, "lava wall must push player east away from wall");

    // Let the gentle repel settle for 0.5s
    for _ in 0..30 {
        gs.update(1.0 / 60.0);
    }
    let moved = gs.player.x - start_x;
    assert!(
        (0.08..=0.24).contains(&moved),
        "repel should be very light (0.08..=0.24 tiles), got {moved:.3}"
    );
    assert!(
        gs.world
            .as_ref()
            .unwrap()
            .lava_touch_normal(gs.player.x, gs.player.y, 0.285)
            .is_none(),
        "player should no longer be touching lava wall after repel settles"
    );

    // Synthetic 1-tile double-lava corridor (keeps shipped F5 free of 1-tile lava traps
    // while verifying the physics nudge settles cleanly clear of both walls).
    {
        let w = gs.world.as_mut().unwrap();
        let gw = w.width;
        w.tiles[2 * gw + 0] = 4; // 'L' lava wall
        w.tiles[2 * gw + 1] = 0;
        w.tiles[2 * gw + 2] = 4; // 'L' lava wall
    }
    gs.player.x = 1.27;
    gs.player.y = 2.5;
    gs.player.inv_t = 0.0;
    gs.player.lava_push_x = 0.0;
    gs.player.lava_push_y = 0.0;
    gs.player.hp = gs.player.max_hp;
    gs.update(1.0 / 60.0);
    for _ in 0..30 {
        gs.update(1.0 / 60.0);
    }
    assert!(
        gs.player.x > 1.35 && gs.player.x < 1.65,
        "1-tile corridor repel should nudge near center without hitting opposite wall: x={:.3}",
        gs.player.x
    );
    assert!(
        gs.world
            .as_ref()
            .unwrap()
            .lava_touch_normal(gs.player.x, gs.player.y, 0.285)
            .is_none(),
        "player in 1-tile lava corridor should settle cleanly clear of both walls"
    );
}

#[test]
fn glassmere_lake_water_boss_gate_and_hidden_carno() {
    let mut gs = make_game();
    gs.load_level(3, false); // Glassmere Lake
    let w = gs.world.as_ref().unwrap();
    let water_tiles = w.depth.iter().filter(|&&d| d == SHALLOW || d == DEEP).count();
    assert!(
        water_tiles >= 260,
        "Glassmere Lake should have >= 260 water tiles, got {water_tiles}"
    );
    assert_eq!(w.goal, ExitGoal::Boss);
    assert!(w.boss_key);
    assert!(
        w.doors.values().any(|d| d.locked),
        "Glassmere Lake exit must be locked behind a key gate"
    );
    let ei = w.exit_idx.expect("exit exists");
    assert!(!w.things[ei].alive, "exit must stay hidden until Carnotaurus is defeated");

    let carno_idx = w
        .things
        .iter()
        .position(|t| t.kind == ThingKind::Dino && t.is_boss && t.dino_type == Some(DinoType::Carnotaurus))
        .expect("Glassmere Lake must have Carnotaurus boss");
    let (cx, cy) = (w.things[carno_idx].x, w.things[carno_idx].y);

    // Hidden from spawn, lake center, NE gate approach, SW sandbar, Central Atoll, and cove entrance
    for (px, py, label) in [
        (w.spawn.0, w.spawn.1, "spawn"),
        (10.5, 10.5, "lake center"),
        (21.5, 3.5, "NE gate approach"),
        (11.5, 26.5, "SW sandbar"),
        (15.5, 13.5, "Central Atoll"),
        (28.5, 29.5, "SE cove entrance"),
    ] {
        assert!(
            !w.los_clear(px, py, cx, cy),
            "Carnotaurus should be hidden from {label}"
        );
    }

    // Early ticks near spawn keep Carnotaurus asleep
    for _ in 0..30 {
        gs.update(1.0 / 60.0);
    }
    assert_eq!(
        gs.world.as_ref().unwrap().things[carno_idx].state,
        DinoState::Sleep,
        "Carnotaurus should remain asleep while player is far away"
    );

    // Rounding the inner baffle inside the SE cove wakes it up
    gs.player.x = 28.5;
    gs.player.y = 24.5;
    gs.player.inv_t = 1e9;
    for _ in 0..10 {
        update_dino(&mut gs, carno_idx, 1.0 / 60.0);
    }
    assert_ne!(
        gs.world.as_ref().unwrap().things[carno_idx].state,
        DinoState::Sleep,
        "Carnotaurus should wake once player rounds the SE cove corner"
    );
}

#[test]
fn trees_render_multi_angle_and_animate_sway() {
    let mut gs = make_game();
    let art = ArtBank::load_embedded().expect("art bank");
    gs.load_level(0, false); // Verdant Canopy (has plenty of trees)

    // Pick a tree and clear surrounding cells so our orbit view is unobstructed
    let (tx, ty) = {
        let w = gs.world.as_mut().unwrap();
        for y in 1..(w.height - 1) {
            for x in 1..(w.width - 1) {
                w.tiles[y * w.width + x] = 0;
            }
        }
        w.doors.clear();
        let ti = w
            .things
            .iter()
            .position(|t| t.kind == ThingKind::Tree)
            .expect("floor 0 must have a tree");
        let mut tree = w.things[ti].clone();
        w.things.clear();
        w.solid_indices.clear();
        tree.x = 12.5;
        tree.y = 12.5;
        tree.angle = 0.0;
        tree.bob = 0.0;
        w.things.push(tree);
        w.solid_indices.push(0);
        (12.5f32, 12.5f32)
    };

    let render_from = |gs: &mut GameState, ang: f32, time: f32| -> Vec<u32> {
        gs.world.as_mut().unwrap().time = time;
        gs.player.x = tx + ang.cos() * 3.2;
        gs.player.y = ty + ang.sin() * 3.2;
        gs.player.ang = (ty - gs.player.y).atan2(tx - gs.player.x);
        gs.player.update_basis();
        let w = gs.world.as_ref().unwrap();
        let cam = camera(&gs.player, w, 0.0);
        let mut buf = vec![0u32; RW * RH];
        let mut zbuf = [0.0f32; RW];
        render_world(w, &gs.player, &cam, &art, (&mut buf[..]).try_into().unwrap(), &mut zbuf);
        buf
    };

    let front0 = render_from(&mut gs, 0.0, 0.0);
    let side0 = render_from(&mut gs, PI * 0.5, 0.0);
    let back0 = render_from(&mut gs, PI, 0.0);
    let front1 = render_from(&mut gs, 0.0, 0.8); // flips sway frame 0 -> 1

    let diff = |a: &[u32], b: &[u32]| -> usize {
        a.iter().zip(b.iter()).filter(|(x, y)| x != y).count()
    };
    assert!(diff(&front0, &side0) > 100, "side tree view should differ from front");
    assert!(diff(&front0, &back0) > 100, "back tree view should differ from front");
    assert!(diff(&front0, &front1) > 100, "tree sway frame 1 should differ from frame 0");
}

#[test]
fn third_person_behind_dist_setting_and_slider() {
    use rex_rumble::constants::{BEHIND_BACK, BEHIND_BACK_MAX, BEHIND_BACK_MIN};
    use rex_rumble::ui::menus::{draw_menu, MenuState, UiAction};
    use rex_rumble::ui::{Canvas, FontCache, UH, UW};

    assert!((BEHIND_BACK - 1.55).abs() < 1e-4);
    assert!((BEHIND_BACK_MIN - 1.20).abs() < 1e-4);
    assert!((BEHIND_BACK_MAX - 1.90).abs() < 1e-4);

    let mut set = Settings::default();
    assert!((set.behind_dist - 1.55).abs() < 1e-4);
    set.behind_dist = 9.0;
    set.sanitize(7, 3);
    assert!((set.behind_dist - 1.90).abs() < 1e-4);
    set.behind_dist = 0.2;
    set.sanitize(7, 3);
    assert!((set.behind_dist - 1.20).abs() < 1e-4);

    let mut fonts = FontCache::new();
    let mut gs = make_game();
    gs.mode = GameMode::Settings;

    // 1st-person: slider widget and 4 behind-camera mode widgets are inactive (not focusable)
    gs.set.behind = false;
    let mut ms_fp = MenuState::default();
    let mut cv_fp = Canvas::new(UW, UH);
    draw_menu(&mut cv_fp, &mut fonts, &gs, &mut ms_fp);
    assert!(!ms_fp.widgets.iter().any(|w| matches!(w.action, UiAction::AdjustBehindDist(_))));
    assert!(!ms_fp.widgets.iter().any(|w| matches!(w.action, UiAction::SetBehindCamMode(_))));

    // 3rd-person: slider widget + 4 mode widgets are active and increase widget count by 5
    gs.set.behind = true;
    let mut ms_tp = MenuState::default();
    let mut cv_tp = Canvas::new(UW, UH);
    draw_menu(&mut cv_tp, &mut fonts, &gs, &mut ms_tp);
    assert!(ms_tp.widgets.iter().any(|w| matches!(w.action, UiAction::AdjustBehindDist(_))));
    let mode_count = ms_tp
        .widgets
        .iter()
        .filter(|w| matches!(w.action, UiAction::SetBehindCamMode(_)))
        .count();
    assert_eq!(mode_count, 4);
    assert_eq!(ms_tp.widgets.len(), ms_fp.widgets.len() + 5);

    // Every Settings widget fits inside the canvas and none overlap each other.
    for (i, a) in ms_tp.widgets.iter().enumerate() {
        let ra = a.rect;
        assert!(ra.x >= 0 && ra.y >= 0 && ra.x + ra.w <= UW as i32 && ra.y + ra.h <= UH as i32,
            "widget {i} out of bounds: {ra:?}");
        for (j, b) in ms_tp.widgets.iter().enumerate().skip(i + 1) {
            let rb = b.rect;
            let overlap_x = ra.x < rb.x + rb.w && ra.x + ra.w > rb.x;
            let overlap_y = ra.y < rb.y + rb.h && ra.y + ra.h > rb.y;
            assert!(!(overlap_x && overlap_y), "Settings widgets {i} ({ra:?}) and {j} ({rb:?}) overlap");
        }
    }
}

#[test]
fn third_person_wall_blocks_hidden_enemies_solidly() {
    let mut gs = make_game();
    let art = ArtBank::load_embedded().expect("art bank");

    // 1. On Bubbling Basalt, an enemy and an egg hidden behind a solid lava wall from Rex
    //    must render ZERO differing pixels.
    gs.load_level(4, false);
    gs.player.view = 1.0;
    gs.player.x = 5.5;
    gs.player.y = 5.5;
    gs.player.ang = PI * 0.25;
    gs.player.update_basis();
    gs.player.cam_back = gs.set.behind_dist;

    let (hidden_raptor_idx, hidden_egg_idx) = {
        let w = gs.world.as_mut().unwrap();
        w.things.clear();
        w.solid_indices.clear();
        let rx = 11.5f32;
        let ry = 10.5f32;
        assert!(!w.walls_clear(rx, ry, gs.player.x, gs.player.y), "test raptor must be hidden");
        w.spawn_dino(DinoType::Raptor, rx, ry, false, &mut gs.rng);
        w.spawn_item(ItemType::Egg, 12.5, 10.5, &mut gs.rng);
        assert!(!w.walls_clear(12.5, 10.5, gs.player.x, gs.player.y), "test egg must be hidden");
        (0usize, 1usize)
    };

    let render = |gs: &GameState| -> Vec<u32> {
        let w = gs.world.as_ref().unwrap();
        let cam = camera(&gs.player, w, 0.0);
        let mut buf = vec![0u32; RW * RH];
        let mut zbuf = [0.0f32; RW];
        render_world(w, &gs.player, &cam, &art, (&mut buf[..]).try_into().unwrap(), &mut zbuf);
        buf
    };

    let buf_with = render(&gs);
    {
        let w = gs.world.as_mut().unwrap();
        w.things[hidden_raptor_idx].alive = false;
        w.things[hidden_egg_idx].alive = false;
    }
    let buf_without = render(&gs);
    assert_eq!(buf_with, buf_without, "hidden enemies/eggs behind a solid wall must never leak");

    // 2. Adjacent-room enemy behind a wall behind Rex cannot be seen because the spring arm stays in Rex's room.
    gs.load_level(1, false);
    gs.player.view = 1.0;
    {
        let w = gs.world.as_mut().unwrap();
        for y in 1..(w.height - 1) {
            for x in 1..(w.width - 1) {
                w.tiles[y * w.width + x] = 0;
            }
        }
        w.doors.clear();
        w.things.clear();
        w.solid_indices.clear();
        let gw = w.width;
        for y in 1..(w.height - 1) {
            w.tiles[y * gw + 2] = 1;
        }
        w.spawn_dino(DinoType::Raptor, 1.5, 10.5, false, &mut gs.rng);
    }
    gs.player.x = 3.4;
    gs.player.y = 10.5;
    gs.player.ang = 0.0;
    gs.player.update_basis();
    gs.player.cam_back = gs.set.behind_dist;
    let cam = camera(&gs.player, gs.world.as_ref().unwrap(), 0.0);
    assert!(cam.x > 3.0, "spring-arm camera must stay on Rex's side of wall x=2..3 (cam.x={})", cam.x);
    let buf_adj_with = render(&gs);
    gs.world.as_mut().unwrap().things[0].alive = false;
    let buf_adj_without = render(&gs);
    assert_eq!(buf_adj_with, buf_adj_without, "adjacent-room enemy behind solid wall must leak 0 pixels");
}

#[test]
#[ignore]
fn export_spring_arm_preview_png() {
    let art = ArtBank::load_embedded().expect("art bank");
    let mut gs = make_game();
    gs.load_level(1, false); // Fernback Ruins NW corner
    gs.set.behind = true;
    gs.player.view = 1.0;
    gs.player.x = 1.65;
    gs.player.y = 2.25;
    gs.player.ang = 0.68;
    gs.player.update_basis();
    gs.player.cam_back = gs.set.behind_dist;
    let w = gs.world.as_ref().unwrap();
    let cam = camera(&gs.player, w, 0.0);
    let mut buf = vec![0u32; RW * RH];
    let mut zbuf = [0.0f32; RW];
    render_world(w, &gs.player, &cam, &art, (&mut buf[..]).try_into().unwrap(), &mut zbuf);

    let out_dir = "/Users/richdurham/.gemini/antigravity/brain/23255535-7081-40c0-90d9-67b2e0eb0539/scratch";
    std::fs::create_dir_all(out_dir).unwrap();
    let out_path = format!("{out_dir}/spring_arm_preview.png");
    let file = std::fs::File::create(&out_path).unwrap();
    let mut enc = png::Encoder::new(std::io::BufWriter::new(file), RW as u32, RH as u32);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    let mut writer = enc.write_header().unwrap();
    let mut rgba = Vec::with_capacity(RW * RH * 4);
    for &px in &buf {
        rgba.push((px & 0xff) as u8);
        rgba.push(((px >> 8) & 0xff) as u8);
        rgba.push(((px >> 16) & 0xff) as u8);
        rgba.push(255);
    }
    writer.write_image_data(&rgba).unwrap();
    println!("Wrote {out_path} (cam=({:.2},{:.2}), back={:.2}, rex_alpha={})", cam.x, cam.y, cam.back, cam.rex_alpha);
}

#[test]
fn ultrawide_render_world_sized_fills_full_width() {
    let mut gs = make_game();
    let art = ArtBank::load_embedded().expect("art bank");
    gs.load_level(0, false);
    gs.player.view = 1.0;

    let rw = 640usize;
    let mut buf = vec![0u32; rw * RH];
    let mut zbuf = vec![0.0f32; rw];
    let w = gs.world.as_ref().unwrap();
    let cam = camera(&gs.player, w, 0.0);
    render_world_sized(w, &gs.player, &cam, &art, &mut buf, &mut zbuf, rw);

    assert!(zbuf.iter().all(|&z| z.is_finite() && z > 0.01));
    assert!(buf[200 * rw + 2] != 0 && buf[200 * rw + (rw - 3)] != 0);
}

#[test]
fn third_person_rex_casts_animated_floor_and_wall_shadow() {
    let mut gs = make_game();
    let art = ArtBank::load_embedded().expect("art bank");
    gs.load_level(1, false);
    gs.player.view = 1.0;
    {
        let w = gs.world.as_mut().unwrap();
        for y in 1..(w.height - 1) {
            for x in 1..(w.width - 1) {
                w.tiles[y * w.width + x] = 0;
            }
        }
        w.doors.clear();
        w.things.clear();
        w.solid_indices.clear();
    }
    gs.player.x = 10.0;
    gs.player.y = 10.5;
    gs.player.ang = 0.0;
    gs.player.update_basis();

    let lum = |c: u32| -> u32 {
        (c & 0xff) + ((c >> 8) & 0xff) + ((c >> 16) & 0xff)
    };
    let render_pair = |gs: &GameState| -> (Vec<u32>, Vec<u32>) {
        let w = gs.world.as_ref().unwrap();
        let cam = camera(&gs.player, w, gs.roar_fx);
        let mut cam_no_rex = cam.clone();
        cam_no_rex.rex = None;
        let mut b_with = vec![0u32; RW * RH];
        let mut z_with = [0.0f32; RW];
        let mut b_without = vec![0u32; RW * RH];
        let mut z_without = [0.0f32; RW];
        render_world(w, &gs.player, &cam, &art, (&mut b_with[..]).try_into().unwrap(), &mut z_with);
        render_world(w, &gs.player, &cam_no_rex, &art, (&mut b_without[..]).try_into().unwrap(), &mut z_without);
        (b_with, b_without)
    };

    // 1. Open floor: darkened shadow pixels appear to the right/ahead of Rex's sprite.
    gs.player.moving = 0.0;
    gs.player.bob_phase = 0.0;
    let (idle_with, open_bg) = render_pair(&gs);
    let mut darkened_right = 0usize;
    for y in 110..240 {
        for x in 260..340 {
            let idx = y * RW + x;
            if idle_with[idx] != open_bg[idx] && lum(idle_with[idx]) + 20 < lum(open_bg[idx]) {
                darkened_right += 1;
            }
        }
    }
    assert!(
        darkened_right > 40,
        "expected skewed ground shadow pixels right of Rex, got {darkened_right}"
    );

    // 2. Shadow changes when Rex's animation frame changes (idle vs roaring).
    gs.roar_fx = 0.8;
    let (roar_with, _) = render_pair(&gs);
    let mut anim_shadow_diff = 0usize;
    for y in 110..240 {
        for x in 255..350 {
            let idx = y * RW + x;
            let a_dark = idle_with[idx] != open_bg[idx] && lum(idle_with[idx]) + 15 < lum(open_bg[idx]);
            let b_dark = roar_with[idx] != open_bg[idx] && lum(roar_with[idx]) + 15 < lum(open_bg[idx]);
            if a_dark != b_dark {
                anim_shadow_diff += 1;
            }
        }
    }
    assert!(
        anim_shadow_diff > 10,
        "expected shadow silhouette to animate with Rex's frame, got diff={anim_shadow_diff}"
    );
    gs.roar_fx = 0.0;

    // 3. Swimming fades out the shadow.
    gs.player.swim = 1.0;
    let (swim_with, swim_bg) = render_pair(&gs);
    let mut swim_dark = 0usize;
    for y in 110..240 {
        for x in 275..340 {
            let idx = y * RW + x;
            if swim_with[idx] != swim_bg[idx] && lum(swim_with[idx]) + 15 < lum(swim_bg[idx]) {
                swim_dark += 1;
            }
        }
    }
    assert!(
        swim_dark < darkened_right / 2,
        "expected shadow to fade when swimming (swim={swim_dark}, dry={darkened_right})"
    );
    gs.player.swim = 0.0;

    // 4. Wall directly in front of Rex catches the upper shadow (climbing vertically).
    // Camera is at x=8.7, wall face at x=11.0 (wd=2.3); wall_base_y ~= 232, so scan 140..230.
    let gw = gs.world.as_ref().unwrap().width;
    gs.world.as_mut().unwrap().tiles[10 * gw + 11] = 1;
    gs.player.x = 10.6;
    let (wall_with, wall_bg) = render_pair(&gs);
    let mut wall_shadow = 0usize;
    for y in 140..230 {
        for x in 255..340 {
            let idx = y * RW + x;
            if wall_with[idx] != wall_bg[idx] && lum(wall_with[idx]) + 15 < lum(wall_bg[idx]) {
                wall_shadow += 1;
            }
        }
    }
    assert!(
        wall_shadow > 20,
        "expected shadow climbing the wall directly ahead of Rex, got {wall_shadow}"
    );

    // 5. Shadow maintains a fixed global world orientation as Rex turns.
    gs.world.as_mut().unwrap().tiles[10 * gw + 11] = 0;
    gs.player.x = 10.0;
    gs.player.y = 10.5;
    let count_sides = |gs: &GameState| -> (usize, usize) {
        let (with_s, without_s) = render_pair(gs);
        let mut left = 0usize;
        let mut right = 0usize;
        let mid = RW / 2;
        for y in 110..245 {
            for x in 100..(RW - 100) {
                let idx = y * RW + x;
                if with_s[idx] != without_s[idx] && lum(with_s[idx]) + 18 < lum(without_s[idx]) {
                    if x < mid {
                        left += 1;
                    } else if x > mid {
                        right += 1;
                    }
                }
            }
        }
        (left, right)
    };
    gs.player.ang = 0.0; // Facing East: sun_right = +0.6247 -> shadow falls to the right.
    gs.player.update_basis();
    let (east_l, east_r) = count_sides(&gs);
    assert!(
        east_r > east_l,
        "facing East should cast shadow predominantly right (left={east_l}, right={east_r})"
    );
    gs.player.ang = std::f32::consts::PI * 0.5; // Facing South: sun_right = -0.7809 -> shadow falls to the left.
    gs.player.update_basis();
    let (south_l, south_r) = count_sides(&gs);
    assert!(
        south_l > south_r,
        "facing South should cast shadow predominantly left (left={south_l}, right={south_r})"
    );
}

#[test]
fn combat_triangle_parry_punish_lunge_and_buffer() {
    let mut gs = make_game();
    gs.load_level(0, false);
    gs.mode = GameMode::Play;
    {
        let w = gs.world.as_mut().unwrap();
        for y in 1..(w.height - 1) {
            for x in 1..(w.width - 1) {
                w.tiles[y * w.width + x] = 0;
            }
        }
        w.doors.clear();
        w.things.clear();
        w.solid_indices.clear();
        w.spawn_dino(DinoType::Raptor, 10.0, 10.5, false, &mut gs.rng);
        w.things[0].hp = 200.0;
        w.things[0].max_hp = 200.0;
        w.things[0].state = DinoState::Wind;
        w.things[0].tell = 0.35;
    }
    gs.player.x = 8.9;
    gs.player.y = 10.5;
    gs.player.ang = 0.0;
    gs.player.update_basis();

    // 1. Claw parry sets parry_t, hitstop, and impact_fx
    hurt_dino(&mut gs, 0, 22.0, AttackKind::Claw, false);
    assert!(gs.world.as_ref().unwrap().things[0].parry_t > 0.5);
    assert!(gs.hitstop > 0.02);
    assert!(gs.impact_fx > 0.5);
    assert!(rex_rumble::ai::dino_committed(&gs.world.as_ref().unwrap().things[0]));

    // 2. Bite punish during parry_t deals 2x damage (96)
    gs.hitstop = 0.0;
    let hp_before = gs.world.as_ref().unwrap().things[0].hp;
    let atk = rex_rumble::world::AttackState {
        kind: AttackKind::Bite,
        t: 0.24,
        done: true,
        dur: 0.64,
        at: 0.24,
        reach: 1.45,
        arc: 0.72,
        dmg: 48.0,
        max_targets: 2,
    };
    rex_rumble::combat::resolve_attack(&mut gs, atk);
    assert_eq!(hp_before - gs.world.as_ref().unwrap().things[0].hp, 96.0);

    // 3. Empty-air swing does NOT emit Bonk
    gs.hitstop = 0.0;
    gs.audio_events.clear();
    gs.player.ang = PI;
    gs.player.update_basis();
    rex_rumble::combat::resolve_attack(&mut gs, atk);
    assert!(
        !gs.audio_events
            .iter()
            .any(|e| matches!(e, AudioEvent::Sfx(SfxKind::Bonk))),
        "empty whiff must not emit Bonk"
    );

    // 4. Armor clank SFX on Trike front hit
    let trike_idx = {
        let w = gs.world.as_mut().unwrap();
        w.spawn_dino(DinoType::Trike, 6.0, 10.5, false, &mut gs.rng);
        let idx = w.things.len() - 1;
        w.things[idx].angle = 0.0;
        idx
    };
    gs.audio_events.clear();
    hurt_dino(&mut gs, trike_idx, 22.0, AttackKind::Claw, false);
    assert!(
        gs.audio_events
            .iter()
            .any(|e| matches!(e, AudioEvent::Sfx(SfxKind::Armor))),
        "front Trike hit must emit SfxKind::Armor"
    );

    // 5. Bite forward lunge & 140ms attack input buffer
    gs.player.atk = None;
    gs.player.atk_buf = None;
    gs.player.ang = 0.0;
    gs.player.update_basis();
    let x0 = gs.player.x;
    rex_rumble::combat::attack(&mut gs, AttackKind::Bite);
    // Queue a Claw immediately while Bite is active
    rex_rumble::combat::attack(&mut gs, AttackKind::Claw);
    assert!(matches!(gs.player.atk_buf, Some((AttackKind::Claw, _))));
    gs.update(0.1);
    assert!(gs.player.x > x0 + 0.1, "Bite should lunge player forward slightly");
    for _ in 0..45 {
        gs.update(1.0 / 60.0);
    }
    // Buffered claw should have fired or cleared cleanly after Bite ended
    assert!(gs.player.atk_buf.is_none());
}

#[test]
fn roar_meter_and_star_expansion() {
    let mut gs = make_game();
    gs.start_game(false);
    assert_eq!(gs.player.max_roars, 1);
    assert_eq!(gs.player.roars, 1);
    assert_eq!(gs.player.roar_meter, 0.0);

    // Spend roar -> combat meter refills it
    rex_rumble::combat::do_roar(&mut gs);
    assert_eq!(gs.player.roars, 0);
    rex_rumble::combat::charge_roar(&mut gs, 0.6);
    assert_eq!(gs.player.roars, 0);
    assert!((gs.player.roar_meter - 0.6).abs() < 1e-4);
    rex_rumble::combat::charge_roar(&mut gs, 0.5);
    assert_eq!(gs.player.roars, 1);
    assert_eq!(gs.player.roar_meter, 0.0);

    // Player starts a new game with 3 hearts (60 HP) and 1 Roar
    gs.start_game(false);
    assert_eq!(gs.player.max_hp, 60.0);
    assert_eq!(gs.player.hp, 60.0);
    assert_eq!(gs.player.max_roars, 1);

    // Star ('s') is strictly a Roar Refill and does NOT expand max_roars
    let star_pos = (gs.player.x, gs.player.y);
    gs.player.roars = 0;
    gs.world
        .as_mut()
        .unwrap()
        .spawn_item(ItemType::Star, star_pos.0, star_pos.1, &mut gs.rng);
    let idx_refill = gs.world.as_ref().unwrap().things.len() - 1;
    pickup(&mut gs, idx_refill);
    assert_eq!(gs.player.max_roars, 1);
    assert_eq!(gs.player.roars, 1);

    // Star Container ('U') pickups expand max_roars 1 -> 2 -> 3 with filled charge
    gs.world
        .as_mut()
        .unwrap()
        .spawn_item(ItemType::StarContainer, star_pos.0, star_pos.1, &mut gs.rng);
    let idx1 = gs.world.as_ref().unwrap().things.len() - 1;
    pickup(&mut gs, idx1);
    assert_eq!(gs.player.max_roars, 2);
    assert_eq!(gs.player.roars, 2);

    gs.world
        .as_mut()
        .unwrap()
        .spawn_item(ItemType::StarContainer, star_pos.0, star_pos.1, &mut gs.rng);
    let idx2 = gs.world.as_ref().unwrap().things.len() - 1;
    pickup(&mut gs, idx2);
    assert_eq!(gs.player.max_roars, 3);
    assert_eq!(gs.player.roars, 3);

    // Extra star at full 3/3 awards bonus points
    let s0 = gs.total_score;
    gs.world
        .as_mut()
        .unwrap()
        .spawn_item(ItemType::Star, star_pos.0, star_pos.1, &mut gs.rng);
    let idx3 = gs.world.as_ref().unwrap().things.len() - 1;
    pickup(&mut gs, idx3);
    assert_eq!(gs.player.max_roars, 3);
    assert_eq!(gs.total_score, s0 + 50);

    // Heart Container ('H') expands max_hp 60 -> 80 -> 100 with filled heart
    gs.world
        .as_mut()
        .unwrap()
        .spawn_item(ItemType::HeartContainer, star_pos.0, star_pos.1, &mut gs.rng);
    let ih1 = gs.world.as_ref().unwrap().things.len() - 1;
    pickup(&mut gs, ih1);
    assert_eq!(gs.player.max_hp, 80.0);
    assert_eq!(gs.player.hp, 80.0);

    // Retrying the same floor reverts an in-floor Heart Container pickup
    gs.load_level(0, true);
    assert_eq!(gs.player.max_hp, 60.0);

    // Earning a Heart Container and advancing to the next floor persists it
    gs.world
        .as_mut()
        .unwrap()
        .spawn_item(ItemType::HeartContainer, gs.player.x, gs.player.y, &mut gs.rng);
    let ih2 = gs.world.as_ref().unwrap().things.len() - 1;
    pickup(&mut gs, ih2);
    assert_eq!(gs.player.max_hp, 80.0);
    gs.load_level(1, false);
    assert_eq!(gs.player.max_hp, 80.0);
    assert_eq!(gs.player.hp, 80.0);
}

#[test]
fn bone_king_boss_attacks() {
    let mut gs = make_game();
    gs.load_level(5, false);
    gs.mode = GameMode::Play;
    {
        let w = gs.world.as_mut().unwrap();
        for y in 1..(w.height - 1) {
            for x in 1..(w.width - 1) {
                w.tiles[y * w.width + x] = 0;
            }
        }
        w.doors.clear();
        w.things.clear();
        w.solid_indices.clear();
        w.spawn_dino(DinoType::King, 12.0, 12.0, true, &mut gs.rng);
        w.things[0].state = DinoState::Chase;
        w.things[0].angle = 0.0;
    }
    gs.player.x = 14.5;
    gs.player.y = 12.0;
    gs.player.hp = gs.player.max_hp;
    gs.player.inv_t = 0.0;

    // 1. Enrage triggers below 60% HP
    gs.world.as_mut().unwrap().things[0].hp = gs.world.as_ref().unwrap().things[0].max_hp * 0.55;
    update_dino(&mut gs, 0, 1.0 / 60.0);
    assert!(gs.world.as_ref().unwrap().things[0].overheat);

    // 2. Royal Stomp shockwave hurts nearby player and opens recover window
    gs.world.as_mut().unwrap().things[0].stomp_t = 0.01;
    gs.world.as_mut().unwrap().things[0].rearing = 0.0;
    gs.world.as_mut().unwrap().things[0].charging = 0.0;
    let hp0 = gs.player.hp;
    update_dino(&mut gs, 0, 1.0 / 60.0);
    assert!(gs.player.hp < hp0, "Royal Stomp should damage nearby player");
    assert!(gs.world.as_ref().unwrap().things[0].recover > 0.0);

    // 3. Crown Charge wall-bonk stuns the Bone King
    {
        let w = gs.world.as_mut().unwrap();
        let gw = w.width;
        w.tiles[12 * gw + 13] = 1;
        let t = &mut w.things[0];
        t.x = 12.6;
        t.y = 12.5;
        t.state = DinoState::Chase;
        t.stomp_t = 0.0;
        t.charging = 0.8;
        t.charge_x = 1.0;
        t.charge_y = 0.0;
    }
    update_dino(&mut gs, 0, 1.0 / 60.0);
    assert_eq!(gs.world.as_ref().unwrap().things[0].state, DinoState::Stun);
}

#[test]
fn variable_grid_sizes_and_spawn_triggers() {
    use rex_rumble::levels::{SpawnAt, SpawnTrigger, TriggerCond};
    use rex_rumble::validation::get_editor_validation_with_triggers;

    let mut gs = make_game();
    // All 7 shipped floors pass validation with 0 errors and 0 warnings!
    for (i, lvl) in gs.levels.iter().enumerate() {
        let res = get_editor_validation_with_triggers(
            &lvl.grid,
            lvl.goal_enum(),
            lvl.boss_key,
            lvl.floor == "water",
            &lvl.triggers,
        );
        assert!(
            res.valid && res.errors.is_empty() && res.warnings.is_empty(),
            "floor {i} '{}' failed audit: errors={:?}, warnings={:?}",
            lvl.name,
            res.errors,
            res.warnings
        );
    }

    // Chained KillEnemy -> AfterTrigger test on a 28x28 map
    let mut lvl = gs.levels[1].clone();
    lvl.goal = Some("boss".to_string());
    lvl.triggers = vec![
        SpawnTrigger {
            id: 1,
            cond: TriggerCond::KillEnemy,
            target_x: 17,
            target_y: 20,
            target_ch: None,
            after_id: None,
            delay: 0.0,
            spawn_ch: 'r',
            count: 1,
            at: SpawnAt::Tile,
            spawn_x: 17,
            spawn_y: 19,
            msg: "Backup!".to_string(),
        },
        SpawnTrigger {
            id: 2,
            cond: TriggerCond::AfterTrigger,
            target_x: 0,
            target_y: 0,
            target_ch: None,
            after_id: Some(1),
            delay: 0.0,
            spawn_ch: 'C',
            count: 1,
            at: SpawnAt::NearPlayer,
            spawn_x: 0,
            spawn_y: 0,
            msg: "Boss arrives!".to_string(),
        },
    ];
    gs.levels[1] = lvl;
    gs.load_level(1, false);
    assert!(!gs.world.as_ref().unwrap().goal_met, "exit waits for triggered boss");

    let trike_i = gs
        .world
        .as_ref()
        .unwrap()
        .things
        .iter()
        .position(|t| t.spawn_tile == Some((17, 20)))
        .expect("trike spawn tile");
    scare_off(&mut gs, trike_i);
    rex_rumble::combat::tick_triggers(&mut gs, 0.05); // fires T1, arms T2
    rex_rumble::combat::tick_triggers(&mut gs, 0.05); // fires T2 (boss)
    let boss_i = gs
        .world
        .as_ref()
        .unwrap()
        .things
        .iter()
        .position(|t| t.is_boss && t.alive)
        .expect("chained boss should have spawned");
    scare_off(&mut gs, boss_i);
    assert!(gs.world.as_ref().unwrap().goal_met, "exit opens after chained boss dies");
}

#[test]
fn easier_mode_score_scaling_and_rank_calibration() {
    let run_full_clear = |easy: bool| -> rex_rumble::world::FloorScoreReport {
        let mut gs = make_game();
        gs.start_game(easy);
        let eggs: Vec<usize> = gs
            .world
            .as_ref()
            .unwrap()
            .things
            .iter()
            .enumerate()
            .filter(|(_, t)| t.kind == ThingKind::Item && t.item_type == Some(ItemType::Egg))
            .map(|(i, _)| i)
            .collect();
        for ei in eggs {
            pickup(&mut gs, ei);
        }
        let dinos: Vec<usize> = gs
            .world
            .as_ref()
            .unwrap()
            .things
            .iter()
            .enumerate()
            .filter(|(_, t)| t.kind == ThingKind::Dino)
            .map(|(i, _)| i)
            .collect();
        let total_hp: f32 = {
            let w = gs.world.as_ref().unwrap();
            dinos.iter().map(|&i| w.things[i].max_hp).sum()
        };
        for di in dinos {
            scare_off(&mut gs, di);
        }
        let w = gs.world.as_mut().unwrap();
        w.dmg_dealt = total_hp;
        w.interrupts = 4;
        w.punish_bites = 4;
        w.roar_stuns = 6;
        w.time = 20.0;
        gs.level_clear();
        gs.last_report.clone().unwrap()
    };

    let normal = run_full_clear(false);
    let easy = run_full_clear(true);
    assert_eq!(normal.rank, "S");
    assert!(!normal.easy);
    assert!(easy.easy);
    assert!(
        easy.floor_total < normal.floor_total,
        "easy score ({}) must be below normal ({})",
        easy.floor_total,
        normal.floor_total
    );
    let ratio = easy.floor_total as f32 / normal.floor_total as f32;
    assert!(
        (0.58..=0.62).contains(&ratio),
        "easy score should be ~0.6x of normal, got {ratio:.3}"
    );
    assert!(
        !matches!(easy.rank, "S" | "A"),
        "easy mode must cap below A/S, got {}",
        easy.rank
    );
}

#[test]
fn hud_advice_message_durations_are_readable() {
    let mut gs = make_game();
    gs.say("Short tip", false);
    let short_life = gs.msgs.last().unwrap().life;
    assert!(short_life >= 4.0, "normal HUD advice too brief: {short_life}");

    gs.say("A much longer gameplay hint explaining how to flank the boss!", false);
    let long_life = gs.msgs.last().unwrap().life;
    assert!(
        long_life > short_life,
        "longer advice should stay up longer: long={long_life}, short={short_life}"
    );

    gs.say("Big banner", true);
    let big_life = gs.msgs.last().unwrap().life;
    assert!(
        big_life >= 5.0,
        "big HUD banner too brief: {big_life}"
    );
}

#[test]
fn elite_carno_stats_and_roar_repeat_guard() {
    let mut gs = make_game();
    gs.load_level(0, false);
    gs.mode = GameMode::Play;
    {
        let w = gs.world.as_mut().unwrap();
        w.things.clear();
        w.solid_indices.clear();
        w.spawn_dino(DinoType::Carnotaurus, 5.5, 5.5, false, &mut gs.rng);
        w.spawn_dino(DinoType::Carnotaurus, 7.5, 5.5, true, &mut gs.rng);
        assert_eq!(w.things[0].max_hp, 205.0);
        assert!((w.things[0].scale - 1.16).abs() < 1e-4);
        assert_eq!(w.things[1].max_hp, (DinoType::Carnotaurus.def().hp * 1.4).floor());
    }

    // Roar repeat guard prevents immediate accidental double-spend
    gs.player.max_roars = 3;
    gs.player.roars = 3;
    gs.roar_fx = 0.0;
    rex_rumble::combat::do_roar(&mut gs);
    assert_eq!(gs.player.roars, 2);
    rex_rumble::combat::do_roar(&mut gs);
    assert_eq!(gs.player.roars, 2, "repeat guard should block double roar during roar_fx");
}

#[test]
fn pause_music_toggle_label_reflects_state() {
    use rex_rumble::ui::menus::{draw_menu, MenuState};
    use rex_rumble::ui::{Canvas, FontCache, UH, UW};

    let mut fonts = FontCache::new();
    let mut gs = make_game();
    gs.load_level(0, false);
    gs.mode = GameMode::Paused;

    let mut ms_on = MenuState::default();
    let mut c_on = Canvas::new(UW, UH);
    gs.set.music = true;
    draw_menu(&mut c_on, &mut fonts, &gs, &mut ms_on);

    let mut ms_off = MenuState::default();
    let mut c_off = Canvas::new(UW, UH);
    gs.set.music = false;
    draw_menu(&mut c_off, &mut fonts, &gs, &mut ms_off);
    assert_ne!(c_on.buf, c_off.buf, "Pause screen music toggle label should change with state");

    let menus_src = include_str!("../src/ui/menus.rs");
    assert!(menus_src.contains(r#"if gs.set.music { "Music: ON" } else { "Music: OFF" }"#));
    assert!(!menus_src.contains(r#"if gs.set.music { "Music off" } else { "Music on" }"#));
}

#[test]
fn doors_require_bump_or_strike_and_auto_close() {
    let mut gs = make_game();
    gs.load_level(1, false); // Fernback Ruins (has normal '=' doors)
    gs.mode = GameMode::Play;
    let gw = gs.world.as_ref().unwrap().width;
    let door_idx = gs
        .world
        .as_ref()
        .unwrap()
        .doors
        .iter()
        .find(|(_, d)| !d.locked)
        .map(|(&i, _)| i)
        .expect("unlocked door");
    let dx = (door_idx % gw) as f32 + 0.5;
    let dy = (door_idx / gw) as f32 + 0.5;
    let w = gs.world.as_ref().unwrap();
    let (ox, oy, ang) = if !w.solid_at(dx, dy + 1.0) {
        (dx, dy + 1.35, -PI / 2.0)
    } else if !w.solid_at(dx, dy - 1.0) {
        (dx, dy - 1.35, PI / 2.0)
    } else if !w.solid_at(dx + 1.0, dy) {
        (dx + 1.35, dy, PI)
    } else {
        (dx - 1.35, dy, 0.0)
    };

    // 1. Passing nearby without bumping or striking must NOT open the door.
    gs.player.x = ox;
    gs.player.y = oy;
    gs.player.ang = ang;
    gs.player.update_basis();
    for _ in 0..45 {
        gs.update(1.0 / 60.0);
    }
    assert_eq!(gs.world.as_ref().unwrap().doors[&door_idx].open, 0.0);

    // 2. Claw strike opens the door.
    rex_rumble::combat::attack(&mut gs, AttackKind::Claw);
    for _ in 0..60 {
        gs.update(1.0 / 60.0);
    }
    assert!(
        gs.world.as_ref().unwrap().doors[&door_idx].open >= 1.0,
        "striking a door with Claw should open it"
    );

    // 3. Moving away lets the door auto-close cleanly.
    gs.player.x = 1.5;
    gs.player.y = 2.5;
    for _ in 0..240 {
        gs.update(1.0 / 60.0);
    }
    assert_eq!(
        gs.world.as_ref().unwrap().doors[&door_idx].open,
        0.0,
        "door should auto-close after Rex leaves"
    );
}

#[test]
fn mosasaurus_actively_turns_and_strikes_instead_of_circling() {
    let mut gs = make_game();
    gs.load_level(3, false); // Glassmere Lake
    gs.mode = GameMode::Play;
    let idx = {
        let w = gs.world.as_mut().unwrap();
        for y in 1..(w.height - 1) {
            for x in 1..(w.width - 1) {
                w.tiles[y * w.width + x] = 0;
                w.depth[y * w.width + x] = DEEP;
            }
        }
        w.doors.clear();
        w.things.clear();
        w.solid_indices.clear();
        w.mosa_hold = 0.0;
        w.spawn_dino(DinoType::Mosasaurus, 12.5, 12.5, false, &mut gs.rng);
        w.things[0].state = DinoState::Chase;
        w.things[0].angle = PI * 0.65; // start angled away/sideways
        0
    };
    gs.player.x = 15.5;
    gs.player.y = 12.5;
    gs.player.inv_t = 1e9;
    let mut initiated = false;
    for _ in 0..300 {
        update_dino(&mut gs, idx, 1.0 / 60.0);
        let t = &gs.world.as_ref().unwrap().things[idx];
        if t.coil > 0.0 || t.lunging > 0.0 {
            initiated = true;
            break;
        }
    }
    assert!(initiated, "Mosasaurus should line up and initiate a strike within 5s");
}

#[test]
fn bite_lunge_does_not_phase_through_spino() {
    let mut gs = make_game();
    gs.load_level(6, false); // The Iron Forge
    gs.mode = GameMode::Play;
    {
        let w = gs.world.as_mut().unwrap();
        for y in 1..(w.height - 1) {
            for x in 1..(w.width - 1) {
                w.tiles[y * w.width + x] = 0;
            }
        }
        w.doors.clear();
        w.things.clear();
        w.solid_indices.clear();
        w.spawn_dino(DinoType::Spino, 15.5, 15.5, true, &mut gs.rng);
        w.things[0].state = DinoState::Stun;
        w.things[0].stun = 10.0;
    }
    gs.player.x = 15.5;
    gs.player.y = 17.0;
    gs.player.ang = -PI / 2.0; // face straight north at Robo-Spino
    gs.player.update_basis();
    gs.player.inv_t = 1e9;
    for _ in 0..6 {
        rex_rumble::combat::attack(&mut gs, AttackKind::Bite);
        for _ in 0..40 {
            gs.update(1.0 / 60.0);
        }
    }
    let spino = &gs.world.as_ref().unwrap().things[0];
    let dist = (gs.player.x - spino.x).hypot(gs.player.y - spino.y);
    assert!(
        dist >= 0.78,
        "Rex should stay blocked by Robo-Spino body (dist={dist:.3})"
    );
    assert!(
        gs.player.y > spino.y,
        "Rex must never phase behind Robo-Spino via Bite lunge (py={}, sy={})",
        gs.player.y,
        spino.y
    );
}

#[test]
fn forest_wall_loads_and_f1_verdant_canopy_uses_grass_and_forest() {
    let art = ArtBank::load_embedded().expect("art bank");
    let forest = art.textures.get("forest").expect("forest texture");
    assert_eq!((forest.w, forest.h), (256, 256));
    assert_eq!(art.wall_tex_keys[13], Some("forest"));
    assert_eq!(rex_rumble::constants::char_to_wall_tile('O'), 13);

    let factory = load_factory_levels();
    let f1 = &factory[0];
    assert_eq!(f1.name, "Verdant Canopy");
    assert_eq!(f1.floor, "grass");
    assert_eq!(f1.ceil, "sky");
    assert!(f1.grid[0].chars().all(|c| c == 'O'), "F1 north border should use Forest wall 'O'");
    assert!(
        f1.grid[f1.grid.len() - 1].chars().all(|c| c == 'O'),
        "F1 south border should use Forest wall 'O'"
    );
    assert!(
        !f1.grid.iter().any(|r| r.contains('%')),
        "F1 Verdant Canopy should not use vine-covered stone brick walls '%'"
    );

    // Forest texture has true alpha=0 sky cutouts ONLY along the jagged treetop skyline,
    // while the canopy body, trunks, bushes, and meadow base (rows 96..256) are 100% opaque.
    let bank = &forest.shades[rex_rumble::constants::SHADES - 1];
    let top_transparent = (0..56)
        .flat_map(|y| (0..forest.w).map(move |x| (x, y)))
        .filter(|&(x, y)| bank[y * forest.w + x] == 0)
        .count();
    let body_opaque = (96..forest.h)
        .flat_map(|y| (0..forest.w).map(move |x| (x, y)))
        .filter(|&(x, y)| bank[y * forest.w + x] != 0)
        .count();
    assert!(
        top_transparent > 400 && top_transparent < 56 * forest.w / 2,
        "expected treetop-only sky cutouts in rows 0..56, got {top_transparent}"
    );
    assert_eq!(
        body_opaque,
        (forest.h - 96) * forest.w,
        "forest canopy body, trunks, bushes, and meadow base (rows 96..256) must stay 100% opaque"
    );

    // Single-layer 'O' wall lets sky cylinder show above the jagged pine tips; double-layer 'OO' reveals deeper staggered treetops!
    let mut gs = make_game();
    gs.load_level(0, false);
    gs.mode = GameMode::Play;
    gs.player.view = 0.0;
    {
        let w = gs.world.as_mut().unwrap();
        for y in 0..w.height {
            for x in 0..w.width {
                w.tiles[y * w.width + x] = 0;
            }
        }
        w.things.clear();
        w.solid_indices.clear();
        for x in 0..w.width {
            w.tiles[8 * w.width + x] = 13; // single-layer Forest wall at y=8
        }
        gs.player.x = 12.5;
        gs.player.y = 17.0;
        gs.player.ang = -PI * 0.5;
        gs.player.update_basis();
    }
    let render_once = |gs: &GameState| -> Vec<u32> {
        let w = gs.world.as_ref().unwrap();
        let cam = camera(&gs.player, w, 0.0);
        let mut buf = vec![0u32; RW * RH];
        let mut zbuf = [0.0f32; RW];
        render_world(w, &gs.player, &cam, &art, (&mut buf[..]).try_into().unwrap(), &mut zbuf);
        buf
    };
    let single_buf = render_once(&gs);
    let sky_band_blue = (18..85usize)
        .flat_map(|y| (120..360usize).map(move |x| (x, y)))
        .filter(|&(x, y)| {
            let px = single_buf[y * RW + x];
            let r = (px & 0xff) as i32;
            let g = ((px >> 8) & 0xff) as i32;
            let b = ((px >> 16) & 0xff) as i32;
            b > r + 40 && b > g
        })
        .count();
    assert!(sky_band_blue > 200, "expected blue sky cylinder above jagged pine tips, got {sky_band_blue}");

    // Confirm the dense canopy & trunk band has zero sky leaks (no "cardboard" trunk gaps).
    let mid_body_sky_leaks = (95..130usize)
        .flat_map(|y| (120..360usize).map(move |x| (x, y)))
        .filter(|&(x, y)| {
            let px = single_buf[y * RW + x];
            let r = (px & 0xff) as i32;
            let g = ((px >> 8) & 0xff) as i32;
            let b = ((px >> 16) & 0xff) as i32;
            b > r + 40 && b > g
        })
        .count();
    assert_eq!(mid_body_sky_leaks, 0, "dense forest canopy/trunks must not leak sky pixels");

    // Add a second staggered 'O' forest layer right behind it at y=7 and verify deeper treetop notches fill in.
    {
        let w = gs.world.as_mut().unwrap();
        for x in 0..w.width {
            w.tiles[7 * w.width + x] = 13;
        }
    }
    let double_buf = render_once(&gs);
    let diff = single_buf.iter().zip(double_buf.iter()).filter(|(a, b)| a != b).count();
    assert!(diff > 0, "double-layer 'OO' forest wall should peek deeper staggered treetops through notches, diff={diff}");
}

#[test]
fn verdant_canopy_safe_opening_with_single_visible_raptor() {
    for seed in [1u32, 7, 42, 99, 1337] {
        let mut gs = make_game();
        gs.rng = Rng::new(seed);
        gs.load_level(0, false);
        gs.mode = GameMode::Play;

        assert!(
            (gs.player.ang - PI * 0.5).abs() < 0.01,
            "seed {seed}: Rex should spawn facing South down the glade (ang={})",
            gs.player.ang
        );

        let visible: Vec<(DinoType, f32)> = {
            let w = gs.world.as_ref().unwrap();
            w.things
                .iter()
                .filter(|t| t.alive && t.kind == ThingKind::Dino)
                .filter(|t| w.los_clear(t.x, t.y, gs.player.x, gs.player.y))
                .map(|t| (t.dino_type.unwrap(), (t.x - gs.player.x).hypot(t.y - gs.player.y)))
                .collect()
        };
        assert_eq!(
            visible.len(),
            1,
            "seed {seed}: expected exactly 1 dino with LOS from spawn, got {visible:?}"
        );
        assert_eq!(visible[0].0, DinoType::Raptor, "seed {seed}: visible dino must be a Raptor");
        assert!(
            visible[0].1 > 15.0,
            "seed {seed}: lone scout Raptor must start beyond sight range 15.0, got {:.2}",
            visible[0].1
        );

        // Standing still at spawn for 10s must not wake any dino or hurt Rex.
        for _ in 0..600 {
            gs.update(1.0 / 60.0);
        }
        {
            let w = gs.world.as_ref().unwrap();
            let awake = w
                .things
                .iter()
                .filter(|t| t.alive && t.kind == ThingKind::Dino && t.state != DinoState::Sleep)
                .count();
            assert_eq!(awake, 0, "seed {seed}: no dinos should wake while Rex stands at spawn");
            assert_eq!(gs.player.hp, gs.player.max_hp, "seed {seed}: Rex should take no damage at spawn");
        }

        // Moving to the first Egg (9.5, 2.5) and waiting 3s must stay calm.
        gs.player.x = 9.5;
        gs.player.y = 2.5;
        for _ in 0..180 {
            gs.update(1.0 / 60.0);
        }
        {
            let w = gs.world.as_ref().unwrap();
            let awake = w
                .things
                .iter()
                .filter(|t| t.alive && t.kind == ThingKind::Dino && t.state != DinoState::Sleep)
                .count();
            assert_eq!(awake, 0, "seed {seed}: no dinos should wake at the first Egg");
            assert_eq!(gs.player.hp, gs.player.max_hp, "seed {seed}: Rex should take no damage at the first Egg");
        }
    }
}

#[test]
fn new_shore_and_container_assets_load_and_f4_uses_shore() {
    let art = ArtBank::load_embedded().expect("art bank");
    let shore = art.textures.get("shore").expect("shore texture");
    assert_eq!((shore.w, shore.h), (256, 256));
    assert!(art.sprites.contains_key("star_container"));
    assert!(art.sprites.contains_key("heart_container"));
    assert_eq!(art.wall_tex_keys[12], Some("shore"));

    let mut gs = make_game();
    let f4 = &gs.levels[3];
    assert!(f4.grid[0].chars().all(|c| c == 'F'), "F4 north border should use shore wall 'F'");
    assert!(f4.grid[f4.grid.len() - 1].chars().all(|c| c == 'F'), "F4 south border should use shore wall 'F'");

    // Render Glassmere Lake facing straight north at the 'F' forest wall (ceilH=2.9)
    gs.load_level(3, false);
    gs.set.behind = true;
    gs.player.view = 1.0;
    gs.player.x = 5.5;
    gs.player.y = 4.5;
    gs.player.ang = -PI / 2.0;
    gs.player.update_basis();
    let mut buf = vec![0u32; RW * RH];
    let mut zbuf = [0.0f32; RW];
    let w = gs.world.as_ref().unwrap();
    let cam = camera(&gs.player, w, 0.0);
    render_world(w, &gs.player, &cam, &art, (&mut buf[..]).try_into().unwrap(), &mut zbuf);

    // Sample across the forest wall span (x=200..440) along the upper half (y=25..110):
    // individual vertical pine trunks are thin, whereas a tiled earth bank spans every column of a row!
    let mut green_total = 0usize;
    let mut max_brown_row = 0usize;
    let span = 200..440usize;
    for y in 25..110 {
        let mut row_brown = 0usize;
        for x in span.clone() {
            let px = buf[y * RW + x];
            let r = (px & 0xff) as i32;
            let g = ((px >> 8) & 0xff) as i32;
            let b = ((px >> 16) & 0xff) as i32;
            if g > r + 4 && g > b + 4 {
                green_total += 1;
            } else if r > g + 8 && r > b + 8 {
                row_brown += 1;
            }
        }
        if row_brown > max_brown_row {
            max_brown_row = row_brown;
        }
    }
    let span_w = span.len();
    assert!(
        green_total > span_w * 50,
        "upper forest wall should be predominantly green foliage (green={green_total})"
    );
    assert!(
        max_brown_row < span_w / 3,
        "upper forest wall must not contain a horizontal tiled brown bank band (max_brown_row={max_brown_row}/{span_w})"
    );
}

#[test]
fn tight_melee_hitboxes_and_flank_dodge() {
    let mut gs = make_game();
    gs.load_level(0, false);
    gs.mode = GameMode::Play;
    let clear_arena = |gs: &mut GameState| {
        let w = gs.world.as_mut().unwrap();
        for y in 1..(w.height - 1) {
            for x in 1..(w.width - 1) {
                w.tiles[y * w.width + x] = 0;
            }
        }
        w.doors.clear();
        w.things.clear();
        w.solid_indices.clear();
    };

    // 1. Rex cannot air-hit a Raptor from 2.2 tiles away with Claw or Bite, but hits cleanly at 1.25 tiles.
    clear_arena(&mut gs);
    gs.world.as_mut().unwrap().spawn_dino(DinoType::Raptor, 10.0, 10.5, false, &mut gs.rng);
    gs.world.as_mut().unwrap().things[0].hp = 200.0;
    gs.world.as_mut().unwrap().things[0].max_hp = 200.0;
    gs.world.as_mut().unwrap().things[0].state = DinoState::Stun;
    gs.world.as_mut().unwrap().things[0].stun = 10.0;
    gs.player.x = 7.8; // 2.2 tiles away
    gs.player.y = 10.5;
    gs.player.ang = 0.0;
    gs.player.update_basis();
    let claw_far = rex_rumble::world::AttackState {
        kind: AttackKind::Claw,
        t: 0.12,
        done: true,
        dur: 0.34,
        at: 0.12,
        reach: 1.15,
        arc: 0.56,
        dmg: 22.0,
        max_targets: 3,
    };
    let bite_far = rex_rumble::world::AttackState {
        kind: AttackKind::Bite,
        t: 0.24,
        done: true,
        dur: 0.64,
        at: 0.24,
        reach: 1.45,
        arc: 0.72,
        dmg: 48.0,
        max_targets: 2,
    };
    rex_rumble::combat::resolve_attack(&mut gs, claw_far);
    rex_rumble::combat::resolve_attack(&mut gs, bite_far);
    assert_eq!(gs.world.as_ref().unwrap().things[0].hp, 200.0, "far air-swings must miss");

    gs.player.x = 8.75; // 1.25 tiles away
    rex_rumble::combat::resolve_attack(&mut gs, claw_far);
    assert!(gs.world.as_ref().unwrap().things[0].hp < 200.0, "close Claw must connect");
    let hp_after_claw = gs.world.as_ref().unwrap().things[0].hp;
    rex_rumble::combat::resolve_attack(&mut gs, bite_far);
    assert!(gs.world.as_ref().unwrap().things[0].hp < hp_after_claw, "close Bite must connect");

    // 2. Winding-up Raptor misses when Rex circles behind its flank (dist=1.0), hits when Rex stands in front.
    clear_arena(&mut gs);
    gs.world.as_mut().unwrap().spawn_dino(DinoType::Raptor, 10.0, 10.5, false, &mut gs.rng);
    {
        let t = &mut gs.world.as_mut().unwrap().things[0];
        t.state = DinoState::Wind;
        t.angle = 0.0; // facing east (+X)
        t.t = DinoType::Raptor.def().wind;
        t.hit_done = false;
    }
    gs.player.x = 9.0; // directly behind (-X), dist = 1.0
    gs.player.y = 10.5;
    gs.player.hp = gs.player.max_hp;
    gs.player.inv_t = 0.0;
    update_dino(&mut gs, 0, 1.0 / 60.0);
    assert_eq!(gs.player.hp, gs.player.max_hp, "flanking behind winding-up Raptor must dodge its bite");

    {
        let t = &mut gs.world.as_mut().unwrap().things[0];
        t.state = DinoState::Wind;
        t.angle = 0.0;
        t.t = DinoType::Raptor.def().wind;
        t.hit_done = false;
    }
    gs.player.x = 11.0; // directly in front (+X), dist = 1.0 <= 0.98 + 0.16
    gs.player.y = 10.5;
    gs.player.inv_t = 0.0;
    update_dino(&mut gs, 0, 1.0 / 60.0);
    assert!(gs.player.hp < gs.player.max_hp, "standing directly in front within melee reach must get hit");

    // 3. Charging Trike misses when Rex sidesteps 1.1 tiles laterally off its charge line.
    clear_arena(&mut gs);
    gs.world.as_mut().unwrap().spawn_dino(DinoType::Trike, 10.0, 10.5, false, &mut gs.rng);
    {
        let t = &mut gs.world.as_mut().unwrap().things[0];
        t.state = DinoState::Chase;
        t.trike_charging = 0.6;
        t.charge_x = 1.0;
        t.charge_y = 0.0;
    }
    gs.player.x = 10.5;
    gs.player.y = 11.6; // 1.1 tiles lateral (> 0.88 charge hit radius)
    gs.player.hp = gs.player.max_hp;
    gs.player.inv_t = 0.0;
    for _ in 0..25 {
        update_dino(&mut gs, 0, 1.0 / 60.0);
    }
    assert_eq!(gs.player.hp, gs.player.max_hp, "sidestepping a Trike charge must cleanly dodge it");
}

#[test]
#[ignore]
fn export_shore_wall_preview_png() {
    let art = ArtBank::load_embedded().expect("art bank");
    let mut gs = make_game();
    gs.load_level(3, false);
    gs.set.behind = true;
    gs.player.view = 1.0;
    gs.player.x = 5.5;
    gs.player.y = 4.5;
    gs.player.ang = -PI / 2.0;
    gs.player.update_basis();
    let mut buf = vec![0u32; RW * RH];
    let mut zbuf = [0.0f32; RW];
    let w = gs.world.as_ref().unwrap();
    let cam = camera(&gs.player, w, 0.0);
    render_world(w, &gs.player, &cam, &art, (&mut buf[..]).try_into().unwrap(), &mut zbuf);

    let out_dir = "/Users/richdurham/.gemini/antigravity/brain/23255535-7081-40c0-90d9-67b2e0eb0539/scratch";
    std::fs::create_dir_all(out_dir).unwrap();
    let out_path = format!("{out_dir}/shore_wall_preview.png");
    let file = std::fs::File::create(&out_path).unwrap();
    let mut enc = png::Encoder::new(std::io::BufWriter::new(file), RW as u32, RH as u32);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    let mut writer = enc.write_header().unwrap();
    let mut rgba = Vec::with_capacity(RW * RH * 4);
    for &px in &buf {
        rgba.push((px & 0xff) as u8);
        rgba.push(((px >> 8) & 0xff) as u8);
        rgba.push(((px >> 16) & 0xff) as u8);
        rgba.push(255);
    }
    writer.write_image_data(&rgba).unwrap();
    println!("Wrote {out_path}");
}

#[test]
#[ignore]
fn export_mosa_tree_grounding_pngs() {
    let art = ArtBank::load_embedded().expect("art bank");
    let out_dir = "/Users/richdurham/.gemini/antigravity/brain/23255535-7081-40c0-90d9-67b2e0eb0539/scratch";
    std::fs::create_dir_all(out_dir).unwrap();

    let save_png = |path: &str, buf: &[u32]| {
        let file = std::fs::File::create(path).unwrap();
        let mut enc = png::Encoder::new(std::io::BufWriter::new(file), RW as u32, RH as u32);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        let mut writer = enc.write_header().unwrap();
        let mut rgba = Vec::with_capacity(RW * RH * 4);
        for &px in buf {
            rgba.push((px & 0xff) as u8);
            rgba.push(((px >> 8) & 0xff) as u8);
            rgba.push(((px >> 16) & 0xff) as u8);
            rgba.push(255);
        }
        writer.write_image_data(&rgba).unwrap();
        println!("Wrote {path}");
    };

    // 1. Tree grounding check with a bright Egg placed directly behind its root base.
    let mut gs = make_game();
    gs.load_level(0, false);
    {
        let w = gs.world.as_mut().unwrap();
        for y in 1..(w.height - 1) {
            for x in 1..(w.width - 1) {
                w.tiles[y * w.width + x] = 0;
            }
        }
        w.things.clear();
        w.solid_indices.clear();
        w.spawn_tree(10.5, 10.5);
        assert!(w.things[0].sink > 0.15, "tree should be grounded into floor");
        w.spawn_item(rex_rumble::constants::ItemType::Egg, 12.2, 10.5, &mut gs.rng);
        w.spawn_item(rex_rumble::constants::ItemType::Egg, 12.2, 10.2, &mut gs.rng);
        w.spawn_item(rex_rumble::constants::ItemType::Egg, 12.2, 10.8, &mut gs.rng);
    }
    gs.set.behind = false;
    gs.player.view = 0.0;
    gs.player.x = 7.2;
    gs.player.y = 10.5;
    gs.player.ang = 0.0;
    gs.player.look_pitch = -8.0;
    gs.player.update_basis();
    let mut buf = vec![0u32; RW * RH];
    let mut zbuf = [0.0f32; RW];
    let cam = camera(&gs.player, gs.world.as_ref().unwrap(), 0.0);
    render_world(gs.world.as_ref().unwrap(), &gs.player, &cam, &art, (&mut buf[..]).try_into().unwrap(), &mut zbuf);
    save_png(&format!("{out_dir}/tree_roots_grounded.png"), &buf);

    // 2. Mosasaurus front & side views in deep water on Glassmere Lake.
    gs.load_level(3, false);
    {
        let w = gs.world.as_mut().unwrap();
        for y in 1..(w.height - 1) {
            for x in 1..(w.width - 1) {
                w.tiles[y * w.width + x] = 0;
                w.depth[y * w.width + x] = DEEP;
            }
        }
        w.things.clear();
        w.solid_indices.clear();
        w.spawn_dino(DinoType::Mosasaurus, 10.5, 10.5, false, &mut gs.rng);
        w.things[0].angle = PI; // facing player at -X
        w.things[0].frame = 0;
    }
    gs.set.behind = false;
    gs.player.view = 0.0;
    gs.player.x = 7.3;
    gs.player.y = 10.5;
    gs.player.ang = 0.0;
    gs.player.look_pitch = -4.0;
    gs.player.eye = rex_rumble::constants::SWIM_EYE;
    gs.player.update_basis();
    let cam = camera(&gs.player, gs.world.as_ref().unwrap(), 0.0);
    render_world(gs.world.as_ref().unwrap(), &gs.player, &cam, &art, (&mut buf[..]).try_into().unwrap(), &mut zbuf);
    save_png(&format!("{out_dir}/mosa_water_front.png"), &buf);

    // Side angle
    gs.world.as_mut().unwrap().things[0].angle = PI / 2.0;
    let cam = camera(&gs.player, gs.world.as_ref().unwrap(), 0.0);
    render_world(gs.world.as_ref().unwrap(), &gs.player, &cam, &art, (&mut buf[..]).try_into().unwrap(), &mut zbuf);
    save_png(&format!("{out_dir}/mosa_water_side.png"), &buf);
}

#[test]
fn auto_litter_follows_floor_type_and_depth_not_floor_index() {
    use rex_rumble::constants::SHALLOW;

    let factory = load_factory_levels();
    let mut rng = rex_rumble::math::Rng::new(12345);

    // 1. Default Floor 0 ("grass") spawns grass tufts/wildflowers, including clustered near trees.
    let w_grass = rex_rumble::world::build_level(0, &factory[0], &mut rng);
    let grass_decor: Vec<&rex_rumble::world::Thing> =
        w_grass.things.iter().filter(|t| t.kind == ThingKind::Decor).collect();
    assert!(!grass_decor.is_empty(), "grass floor should spawn auto litter");
    assert!(
        grass_decor.iter().any(|t| t.spr == "tuft" || t.spr == "wildflower"),
        "grass floor should include tuft/wildflower litter"
    );
    assert!(
        grass_decor.iter().all(|t| matches!(t.spr, "tuft" | "wildflower" | "fern" | "stump")),
        "grass floor should only spawn grass biome litter"
    );
    let trees: Vec<(f32, f32)> = w_grass
        .things
        .iter()
        .filter(|t| t.kind == ThingKind::Tree)
        .map(|t| (t.x, t.y))
        .collect();
    if !trees.is_empty() {
        let near_tree = grass_decor.iter().any(|d| {
            matches!(d.spr, "tuft" | "wildflower")
                && trees.iter().any(|&(tx, ty)| (d.x - tx).hypot(d.y - ty) < 0.6)
        });
        assert!(near_tree, "grass tufts/wildflowers should cluster around tree bases");
    }

    // 2. Editing Floor 0 to "ash" switches ALL litter to volcanic biome (zero grass/ferns/stumps).
    let mut ash_lvl = factory[0].clone();
    ash_lvl.floor = "ash".to_string();
    let w_ash = rex_rumble::world::build_level(0, &ash_lvl, &mut rng);
    let ash_decor: Vec<&str> = w_ash
        .things
        .iter()
        .filter(|t| t.kind == ThingKind::Decor)
        .map(|t| t.spr)
        .collect();
    assert!(!ash_decor.is_empty(), "ash floor should spawn litter");
    assert!(
        ash_decor.iter().all(|&s| matches!(s, "cinder" | "bones" | "torch")),
        "ash-edited Floor 0 must never spawn grass/ferns/stumps: {ash_decor:?}"
    );
    assert!(ash_decor.contains(&"cinder"), "ash floor should spawn cinder chunks");

    // 3. Editing Floor 0 to "plate" switches ALL litter to forge biome.
    let mut plate_lvl = factory[0].clone();
    plate_lvl.floor = "plate".to_string();
    let w_plate = rex_rumble::world::build_level(0, &plate_lvl, &mut rng);
    let plate_decor: Vec<&str> = w_plate
        .things
        .iter()
        .filter(|t| t.kind == ThingKind::Decor)
        .map(|t| t.spr)
        .collect();
    assert!(!plate_decor.is_empty(), "plate floor should spawn litter");
    assert!(
        plate_decor.iter().all(|&s| matches!(s, "scrap" | "cinder" | "torch")),
        "plate-edited Floor 0 must only spawn forge litter: {plate_decor:?}"
    );
    assert!(plate_decor.contains(&"scrap"), "plate floor should spawn iron scrap");

    // 4. Glassmere Lake (mixed water): reeds/lilypads ONLY on SHALLOW water, never DEEP or dry grass.
    let w_lake = rex_rumble::world::build_level(3, &factory[3], &mut rng);
    for d in w_lake.things.iter().filter(|t| t.kind == ThingKind::Decor) {
        let dp = w_lake.depth_at(d.x, d.y);
        assert_ne!(dp, DEEP, "decor {} spawned on DEEP water at ({}, {})", d.spr, d.x, d.y);
        if matches!(d.spr, "lilypad" | "reeds") {
            assert_eq!(dp, SHALLOW, "{} should only spawn on SHALLOW water", d.spr);
        } else {
            assert!(
                matches!(d.spr, "tuft" | "wildflower" | "fern" | "stump"),
                "unexpected dry shore decor {} on Glassmere Lake",
                d.spr
            );
        }
    }
}

#[test]
#[ignore]
fn export_biome_litter_preview_pngs() {
    let art = ArtBank::load_embedded().expect("art bank");
    let out_dir = "/Users/richdurham/.gemini/antigravity/brain/23255535-7081-40c0-90d9-67b2e0eb0539/scratch";
    std::fs::create_dir_all(out_dir).unwrap();
    let save_png = |path: &str, buf: &[u32]| {
        let file = std::fs::File::create(path).unwrap();
        let mut enc = png::Encoder::new(std::io::BufWriter::new(file), RW as u32, RH as u32);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        let mut writer = enc.write_header().unwrap();
        let mut rgba = Vec::with_capacity(RW * RH * 4);
        for &px in buf {
            rgba.push((px & 0xff) as u8);
            rgba.push(((px >> 8) & 0xff) as u8);
            rgba.push(((px >> 16) & 0xff) as u8);
            rgba.push(255);
        }
        writer.write_image_data(&rgba).unwrap();
    };

    let mut gs = make_game();
    let mut buf = vec![0u32; RW * RH];
    let mut zbuf = [0.0f32; RW];

    // 1. Grass meadow tree with tufts & wildflowers nestled at its roots
    gs.load_level(0, false);
    {
        let w = gs.world.as_mut().unwrap();
        for y in 1..(w.height - 1) {
            for x in 1..(w.width - 1) {
                w.tiles[y * w.width + x] = 0;
            }
        }
        w.things.clear();
        w.solid_indices.clear();
        w.spawn_tree(10.5, 10.5);
        let decor = [("tuft", 10.12, 10.30, 0.42), ("wildflower", 10.42, 10.10, 0.42), ("tuft", 9.6, 9.2, 0.42), ("wildflower", 9.2, 11.4, 0.42)];
        for (spr, x, y, sc) in decor {
            let id = w.alloc_id();
            let mut th = w.things[0].clone();
            th.id = id; th.kind = ThingKind::Decor; th.spr = spr; th.x = x; th.y = y; th.scale = sc; th.v_off = 0.02; th.sink = 0.0; th.solid = false; th.col_r = 0.0;
            w.things.push(th);
        }
    }
    gs.set.behind = false;
    gs.player.view = 0.0;
    gs.player.x = 7.4;
    gs.player.y = 10.5;
    gs.player.ang = 0.0;
    gs.player.look_pitch = -10.0;
    gs.player.update_basis();
    let cam = camera(&gs.player, gs.world.as_ref().unwrap(), 0.0);
    render_world(gs.world.as_ref().unwrap(), &gs.player, &cam, &art, (&mut buf[..]).try_into().unwrap(), &mut zbuf);
    save_png(&format!("{out_dir}/litter_grass_tree.png"), &buf);

    // 2. Iron Forge (plate) with scrap + cinder
    gs.load_level(6, false);
    {
        let w = gs.world.as_mut().unwrap();
        for y in 1..12 {
            for x in 1..14 {
                w.tiles[y * w.width + x] = 0;
            }
        }
        w.things.clear();
        w.solid_indices.clear();
        for (spr, x, y, sc) in [("scrap", 9.5, 6.2, 0.46), ("cinder", 10.4, 7.3, 0.44), ("scrap", 10.8, 5.6, 0.46)] {
            let id = w.alloc_id();
            let mut template = rex_rumble::world::build_level(0, &load_factory_levels()[0], &mut gs.rng).things.into_iter().find(|t| t.kind == ThingKind::Decor).unwrap();
            template.id = id; template.spr = spr; template.x = x; template.y = y; template.scale = sc; template.v_off = 0.02; template.sink = 0.0;
            w.things.push(template);
        }
    }
    gs.player.x = 7.2;
    gs.player.y = 6.5;
    gs.player.ang = 0.0;
    gs.player.look_pitch = -12.0;
    gs.player.update_basis();
    let cam = camera(&gs.player, gs.world.as_ref().unwrap(), 0.0);
    render_world(gs.world.as_ref().unwrap(), &gs.player, &cam, &art, (&mut buf[..]).try_into().unwrap(), &mut zbuf);
    save_png(&format!("{out_dir}/litter_forge_scrap.png"), &buf);
}

#[test]
fn double_doors_open_together_and_factory_levels_have_no_door_gaps() {
    let factory = load_factory_levels();
    for (li, lvl) in factory.iter().enumerate() {
        let val = rex_rumble::validation::get_editor_validation_with_triggers(
            &lvl.grid,
            rex_rumble::levels::goal_of(lvl),
            lvl.boss_key,
            lvl.floor == "water",
            &lvl.triggers,
        );
        assert!(
            !val.warnings.iter().any(|w| w.contains("gap")),
            "Floor {} ({}) has gapped door warnings: {:?}",
            li + 1,
            lvl.name,
            val.warnings
        );
        assert!(
            !val.errors.iter().any(|e| e.contains("solid wall")),
            "Floor {} ({}) has blocked door errors: {:?}",
            li + 1,
            lvl.name,
            val.errors
        );
    }

    // Floor 5 (Bubbling Basalt) row 8 now has a linked double door '==' at x=24,25.
    let mut gs = make_game();
    gs.load_level(4, false);
    gs.mode = GameMode::Play;
    let gw = gs.world.as_ref().unwrap().width;
    let left_d = 8 * gw + 24;
    let right_d = 8 * gw + 25;
    assert!(gs.world.as_ref().unwrap().doors.contains_key(&left_d));
    assert!(gs.world.as_ref().unwrap().doors.contains_key(&right_d));
    rex_rumble::ai::try_open_door_cell(&mut gs, left_d);
    assert!(gs.world.as_ref().unwrap().doors[&left_d].moving, "left half should start opening");
    assert!(gs.world.as_ref().unwrap().doors[&right_d].moving, "right half should open in unison");
}

#[test]
fn factory_levels_have_no_unreachable_dinos_or_pickups() {
    let factory = load_factory_levels();
    for (li, lvl) in factory.iter().enumerate() {
        let val = rex_rumble::validation::get_editor_validation_with_triggers(
            &lvl.grid,
            rex_rumble::levels::goal_of(lvl),
            lvl.boss_key,
            lvl.floor == "water",
            &lvl.triggers,
        );
        assert!(val.valid, "Floor {} ({}) failed validation: {:?}", li + 1, lvl.name, val.errors);
        assert!(
            !val.warnings.iter().any(|w| w.contains("can't be reached")),
            "Floor {} ({}) has unreachable warnings: {:?}",
            li + 1,
            lvl.name,
            val.warnings
        );
        assert!(
            !val.issue_tiles.values().any(|m| m.contains("cannot be reached")),
            "Floor {} ({}) has unreachable issue_tiles: {:?}",
            li + 1,
            lvl.name,
            val.issue_tiles
        );
    }

    // Synthetic sealed-room level with goal=none still emits an unreachable dino warning.
    let sealed = vec![
        "########".to_string(),
        "#P..#p.#".to_string(),
        "#...#..#".to_string(),
        "#.$E####".to_string(),
        "########".to_string(),
    ];
    let val = rex_rumble::validation::get_editor_validation_with_triggers(
        &sealed,
        rex_rumble::levels::ExitGoal::None,
        false,
        false,
        &[],
    );
    assert!(
        val.warnings.iter().any(|w| w == "1 dino(s) can't be reached"),
        "expected unreachable dino warning, got: {:?}",
        val.warnings
    );
}

#[test]
fn third_person_camera_option_toggles_behave_distinctly() {
    use rex_rumble::constants::{BEHIND_EYE, BEHIND_TILT};
    use rex_rumble::storage::BehindCamMode;

    // JSON round-trip and backwards compatibility when behindCamMode is absent.
    let old = Settings::from_json_str(r#"{"behind":true}"#, 7, 3);
    assert_eq!(old.behind_cam_mode, BehindCamMode::SpringArm);

    for mode in [
        BehindCamMode::SpringArm,
        BehindCamMode::SteadyArm,
        BehindCamMode::Translucent,
        BehindCamMode::Peephole,
    ] {
        let mut set = Settings::default();
        set.behind_cam_mode = mode;
        let json = serde_json::to_string(&set).expect("serialize settings");
        let loaded = Settings::from_json_str(&json, 7, 3);
        assert_eq!(loaded.behind_cam_mode, mode);
    }

    let art = ArtBank::load_embedded().expect("art bank");
    let mut gs = make_game();
    gs.load_level(0, false);
    gs.mode = GameMode::Play;
    gs.set.behind = true;
    {
        let w = gs.world.as_mut().unwrap();
        w.def.ceil_h = 3.0;
        for y in 1..w.height - 1 {
            for x in 1..w.width - 1 {
                w.tiles[y * w.width + x] = 0;
            }
        }
        w.things.clear();
        w.solid_indices.clear();
    }
    gs.player.x = 12.5;
    gs.player.y = 12.5;
    gs.player.ang = 0.0;
    gs.player.update_basis();
    gs.player.cam_ang = 0.0;
    gs.player.view = 1.0;
    gs.player.swim = 0.0;
    gs.player.look_pitch = 4.0;
    gs.player.pitch = 4.0;
    gs.player.eye = 0.5;
    gs.player.cam_back = gs.set.behind_dist;

    // 1. SpringArm pulls in and lowers height/tilt when backed tightly against a wall.
    let gw = gs.world.as_ref().unwrap().width;
    let wall_behind = 12 * gw + 11;
    gs.world.as_mut().unwrap().tiles[wall_behind] = 1;
    gs.set.behind_cam_mode = BehindCamMode::SpringArm;
    gs.sync_cam_opts();
    gs.player.cam_back = 1.55;
    gs.update(0.016);
    let cam_spring = camera(&gs.player, gs.world.as_ref().unwrap(), 0.0);
    assert!(cam_spring.back < 0.5, "SpringArm should compress tightly near wall: {}", cam_spring.back);
    assert!(cam_spring.eye_h < BEHIND_EYE - 0.5, "SpringArm should lower near wall: {}", cam_spring.eye_h);

    // 2. SteadyArm stays outside walls, keeps BEHIND_EYE & -BEHIND_TILT, holds zoom 0.55s,
    //    soft-follows turns (<= 0.261 rad lag, instant aim), and strips walk bob.
    gs.set.behind_cam_mode = BehindCamMode::SteadyArm;
    gs.sync_cam_opts();
    gs.player.cam_back = 1.55;
    gs.update(0.016);
    let pulled = gs.player.cam_back;
    let cam_steady_wall = camera(&gs.player, gs.world.as_ref().unwrap(), 0.0);
    assert!(cam_steady_wall.back < 0.5, "SteadyArm stays outside wall: {}", cam_steady_wall.back);
    assert!((cam_steady_wall.eye_h - BEHIND_EYE).abs() < 1e-4, "SteadyArm locks eye_h");
    assert!(
        (cam_steady_wall.pitch - (gs.player.look_pitch - BEHIND_TILT)).abs() < 1e-4,
        "SteadyArm locks pitch & strips walk bob"
    );

    // Open wall behind and verify hold window then gentle ease-out.
    gs.world.as_mut().unwrap().tiles[wall_behind] = 0;
    for _ in 0..18 {
        gs.update(0.016);
    }
    assert!(
        (gs.player.cam_back - pulled).abs() < 1e-4,
        "SteadyArm holds zoom during hold window: before={pulled} now={}",
        gs.player.cam_back
    );
    for _ in 0..30 {
        gs.update(0.016);
    }
    assert!(
        gs.player.cam_back > pulled + 0.05,
        "SteadyArm eases out gently after hold expires: pulled={pulled} now={}",
        gs.player.cam_back
    );

    // Soft-follow lag clamped <= 0.261 rad with instant aim.
    gs.player.cam_back = 1.55;
    gs.player.ang = 1.0;
    gs.player.update_basis();
    gs.player.cam_ang = 0.0;
    gs.update(0.016);
    let lag = (gs.player.ang - gs.player.cam_ang).abs();
    assert!(lag > 0.05 && lag <= 0.261, "SteadyArm lag clamped: {lag}");
    let cam_soft = camera(&gs.player, gs.world.as_ref().unwrap(), 0.0);
    assert!((cam_soft.dir_x - gs.player.dir_x).abs() < 1e-5);
    assert!((cam_soft.dir_y - gs.player.dir_y).abs() < 1e-5);
    assert!(!gs.world.as_ref().unwrap().solid_at(cam_soft.x, cam_soft.y));

    // Walk bob stripped while combat shake preserved.
    gs.player.look_pitch = 2.0;
    gs.player.pitch = gs.player.look_pitch + 2.6;
    gs.player.shake_off = 0.0;
    let cam_nobob = camera(&gs.player, gs.world.as_ref().unwrap(), 0.0);
    assert!((cam_nobob.pitch - (gs.player.look_pitch - BEHIND_TILT)).abs() < 1e-4);
    gs.player.shake_off = 5.0;
    let cam_shake = camera(&gs.player, gs.world.as_ref().unwrap(), 0.0);
    assert!(cam_shake.pitch > cam_nobob.pitch + 1.0);

    // 3 & 4. Translucent and Peephole: fixed camera behind Rex when backed against a solid wall,
    //        distinct cutaway overlay output, and STRICT hidden-enemy occlusion (0 leaking pixels).
    gs.player.ang = 0.0;
    gs.player.update_basis();
    gs.player.cam_ang = 0.0;
    gs.player.shake_off = 0.0;
    gs.player.look_pitch = 0.0;
    gs.player.pitch = 0.0;
    gs.world.as_mut().unwrap().tiles[wall_behind] = 1;
    // Also place a distant wall ahead with a hidden raptor behind it (blocked from Rex).
    for y in 9..=15 {
        gs.world.as_mut().unwrap().tiles[y * gw + 16] = 1;
    }
    let hidden_idx = {
        let w = gs.world.as_mut().unwrap();
        w.spawn_dino(DinoType::Raptor, 18.5, 12.5, false, &mut gs.rng);
        assert!(!w.walls_clear(18.5, 12.5, gs.player.x, gs.player.y));
        0usize
    };

    let render_mode = |gs: &mut GameState, mode: BehindCamMode| -> (rex_rumble::render::Camera, Vec<u32>) {
        gs.set.behind_cam_mode = mode;
        gs.sync_cam_opts();
        let w = gs.world.as_ref().unwrap();
        let cam = camera(&gs.player, w, 0.0);
        let mut buf = vec![0u32; RW * RH];
        let mut zbuf = [0.0f32; RW];
        render_world(w, &gs.player, &cam, &art, (&mut buf[..]).try_into().unwrap(), &mut zbuf);
        (cam, buf)
    };

    let (cam_tr, buf_tr_with) = render_mode(&mut gs, BehindCamMode::Translucent);
    let (cam_ph, buf_ph_with) = render_mode(&mut gs, BehindCamMode::Peephole);
    assert!((cam_tr.back - gs.set.behind_dist).abs() < 1e-4, "Translucent keeps fixed back");
    assert!((cam_tr.eye_h - BEHIND_EYE).abs() < 1e-4, "Translucent keeps fixed eye_h");
    assert_eq!(cam_tr.rex_alpha, 255);
    assert!((cam_ph.back - gs.set.behind_dist).abs() < 1e-4, "Peephole keeps fixed back");
    assert!((cam_ph.eye_h - BEHIND_EYE).abs() < 1e-4, "Peephole keeps fixed eye_h");
    assert_eq!(cam_ph.rex_alpha, 255);
    assert_ne!(buf_tr_with, buf_ph_with, "Translucent and Peephole must render distinctly");

    gs.world.as_mut().unwrap().things[hidden_idx].alive = false;
    let (_, buf_tr_without) = render_mode(&mut gs, BehindCamMode::Translucent);
    let (_, buf_ph_without) = render_mode(&mut gs, BehindCamMode::Peephole);
    assert_eq!(buf_tr_with, buf_tr_without, "Translucent must never leak hidden enemies");
    assert_eq!(buf_ph_with, buf_ph_without, "Peephole must never leak hidden enemies");
}

#[test]
#[ignore]
fn export_settings_camera_toggles_png() {
    use rex_rumble::storage::BehindCamMode;
    use rex_rumble::ui::menus::{draw_menu, MenuState};
    use rex_rumble::ui::{Canvas, FontCache, UH, UW};

    let write_png = |path: &str, px: &[u32], w: usize, h: usize| {
        let file = std::fs::File::create(path).expect("create preview png");
        let mut enc = png::Encoder::new(std::io::BufWriter::new(file), w as u32, h as u32);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        let mut wr = enc.write_header().expect("png header");
        let mut rgba_bytes = Vec::with_capacity(w * h * 4);
        for &p in px {
            rgba_bytes.push((p & 0xff) as u8);
            rgba_bytes.push(((p >> 8) & 0xff) as u8);
            rgba_bytes.push(((p >> 16) & 0xff) as u8);
            rgba_bytes.push(255);
        }
        wr.write_image_data(&rgba_bytes).expect("write png");
    };

    let mut fonts = FontCache::new();
    let mut gs = make_game();
    gs.mode = GameMode::Settings;
    gs.set.behind = true;
    gs.set.behind_cam_mode = BehindCamMode::Peephole;
    let mut ms = MenuState::default();
    ms.focus = 8; // highlight Peephole cell
    let mut cv = Canvas::new(UW, UH);
    cv.buf.fill(rex_rumble::constants::rgba(0x0b, 0x18, 0x12, 255));
    draw_menu(&mut cv, &mut fonts, &gs, &mut ms);
    write_png(
        "/Users/richdurham/.gemini/antigravity/brain/23255535-7081-40c0-90d9-67b2e0eb0539/scratch/settings_camera_toggles.png",
        &cv.buf,
        UW,
        UH,
    );

    // Render Floor 2 (Fernback Ruins) backed right up against a brick wall in both cutaway modes.
    let art = ArtBank::load_embedded().expect("art bank");
    gs.load_level(1, false);
    gs.mode = GameMode::Play;
    gs.set.behind = true;
    gs.player.view = 1.0;
    // Pick a floor tile on Floor 2 that has a solid brick wall 1 tile behind Rex (west).
    let gw = gs.world.as_ref().unwrap().width;
    let gh = gs.world.as_ref().unwrap().height;
    let mut placed = false;
    for y in 2..gh - 2 {
        for x in 2..gw - 4 {
            let w = gs.world.as_ref().unwrap();
            if w.tiles[y * gw + x - 1] != 0
                && w.tiles[y * gw + x] == 0
                && w.tiles[y * gw + x + 1] == 0
                && w.tiles[y * gw + x + 2] == 0
            {
                gs.player.x = x as f32 + 0.45;
                gs.player.y = y as f32 + 0.5;
                gs.player.ang = 0.0;
                gs.player.update_basis();
                gs.player.cam_ang = 0.0;
                placed = true;
                break;
            }
        }
        if placed {
            break;
        }
    }
    assert!(placed, "found wall-backed spot on Floor 2");
    for (mode, name) in [
        (BehindCamMode::Translucent, "preview_translucent.png"),
        (BehindCamMode::Peephole, "preview_peephole.png"),
    ] {
        gs.set.behind_cam_mode = mode;
        gs.sync_cam_opts();
        gs.player.cam_back = gs.set.behind_dist;
        let w = gs.world.as_ref().unwrap();
        let cam = camera(&gs.player, w, 0.0);
        let mut buf = vec![0u32; RW * RH];
        let mut zbuf = [0.0f32; RW];
        render_world(w, &gs.player, &cam, &art, (&mut buf[..]).try_into().unwrap(), &mut zbuf);
        let path = format!(
            "/Users/richdurham/.gemini/antigravity/brain/23255535-7081-40c0-90d9-67b2e0eb0539/scratch/{name}"
        );
        write_png(&path, &buf, RW, RH);
    }
}

#[test]
fn visual_juice_biome_moods_shadows_and_surface_motes() {
    use rex_rumble::levels::resolved_mood;

    // 1. Mood resolves strictly from explicit preset or floor/ceil (never floor index).
    let mut lvl = load_factory_levels()[0].clone();
    lvl.mood = "auto".to_string();
    lvl.floor = "ash".to_string();
    assert_eq!(resolved_mood(&lvl), "magma");
    lvl.floor = "plate".to_string();
    assert_eq!(resolved_mood(&lvl), "forge");
    lvl.floor = "water".to_string();
    lvl.ceil = "canopy".to_string();
    assert_eq!(resolved_mood(&lvl), "bayou");
    lvl.mood = "temple".to_string();
    assert_eq!(resolved_mood(&lvl), "temple");

    // 2. Self-lit landmarks (Exit, Key, StarContainer, HeartContainer, torch).
    let mut gs = make_game();
    gs.load_level(1, false);
    {
        let w = gs.world.as_mut().unwrap();
        if let Some(ei) = w.exit_idx {
            assert!(w.things[ei].bright, "Exit must be self-lit");
        }
        w.spawn_item(ItemType::Key, 5.5, 5.5, &mut gs.rng);
        w.spawn_item(ItemType::StarContainer, 6.5, 5.5, &mut gs.rng);
        w.spawn_item(ItemType::HeartContainer, 7.5, 5.5, &mut gs.rng);
        for t in w.things.iter().rev().take(3) {
            assert!(t.bright, "landmark item {:?} must be self-lit", t.item_type);
        }
    }

    // 3. Bite micro-hitstop, Parry/Punish boom FX, Armor glint sparks, Robo-Spino inhale tell.
    gs.load_level(0, false);
    gs.mode = GameMode::Play;
    {
        let w = gs.world.as_mut().unwrap();
        w.things.clear();
        w.solid_indices.clear();
        gs.player.x = 5.5;
        gs.player.y = 5.5;
        gs.player.ang = 0.0;
        gs.player.update_basis();
        w.spawn_dino(DinoType::Raptor, 6.5, 5.5, false, &mut gs.rng);
        w.things[0].hp = 500.0;
        w.things[0].max_hp = 500.0;
        w.things[0].state = DinoState::Chase;
    }
    gs.hitstop = 0.0;
    rex_rumble::combat::hurt_dino(&mut gs, 0, 20.0, AttackKind::Bite, false);
    assert!(gs.hitstop >= 0.020, "regular Bite adds light micro-hitstop: {}", gs.hitstop);

    // Parry spawns boom starburst FX
    gs.world.as_mut().unwrap().things[0].state = DinoState::Wind;
    gs.world.as_mut().unwrap().things[0].tell = 0.2;
    gs.world.as_mut().unwrap().things[0].int_cd = 0.0;
    rex_rumble::combat::hurt_dino(&mut gs, 0, 10.0, AttackKind::Claw, false);
    assert!(
        gs.world.as_ref().unwrap().things.iter().any(|t| t.kind == ThingKind::Fx && t.spr == "boom"),
        "parry must spawn boom starburst FX"
    );

    // Armored frontal hit on Trike spawns glint sparks
    {
        let w = gs.world.as_mut().unwrap();
        w.things.clear();
        w.spawn_dino(DinoType::Trike, 6.5, 5.5, false, &mut gs.rng);
        w.things[0].angle = PI; // facing player at (5.5, 5.5)
        w.things[0].state = DinoState::Chase;
    }
    rex_rumble::combat::hurt_dino(&mut gs, 0, 15.0, AttackKind::Claw, false);
    assert!(
        gs.world.as_ref().unwrap().things.iter().any(|t| t.kind == ThingKind::Fx && t.spr == "glint"),
        "armored deflect must spawn metallic glint sparks"
    );

    // 4. Contact shadows darken pixels below a grounded dino, not a swimming Mosasaurus.
    let art = ArtBank::load_embedded().expect("art bank");
    gs.load_level(3, false); // Glassmere Lake (open grass + water)
    gs.mode = GameMode::Play;
    gs.set.behind = false;
    gs.player.view = 0.0;
    {
        let w = gs.world.as_mut().unwrap();
        for y in 1..w.height - 1 {
            for x in 1..w.width - 1 {
                w.tiles[y * w.width + x] = 0;
                w.depth[y * w.width + x] = rex_rumble::constants::DRY;
            }
        }
        w.things.clear();
        w.solid_indices.clear();
        gs.player.x = 10.5;
        gs.player.y = 10.5;
        gs.player.ang = 0.0;
        gs.player.update_basis();
    }
    let render_once = |gs: &GameState| -> Vec<u32> {
        let w = gs.world.as_ref().unwrap();
        let cam = camera(&gs.player, w, 0.0);
        let mut buf = vec![0u32; RW * RH];
        let mut zbuf = [0.0f32; RW];
        render_world(w, &gs.player, &cam, &art, (&mut buf[..]).try_into().unwrap(), &mut zbuf);
        buf
    };
    let empty_buf = render_once(&gs);
    gs.world.as_mut().unwrap().spawn_dino(DinoType::Raptor, 13.5, 10.5, false, &mut gs.rng);
    let raptor_buf = render_once(&gs);
    let ground_y = (RH / 2) + ((0.5 * RH as f32) / 3.0).round() as usize;
    let sample_idx = ground_y.min(RH - 1) * RW + (RW / 2);
    let luma = |px: u32| -> u32 { (px & 0xff) + ((px >> 8) & 0xff) + ((px >> 16) & 0xff) };
    assert!(
        luma(raptor_buf[sample_idx]) < luma(empty_buf[sample_idx]),
        "contact shadow should darken floor directly under raptor: empty={} raptor={}",
        luma(empty_buf[sample_idx]),
        luma(raptor_buf[sample_idx])
    );

    // 5. Surface-driven ambient motes: changing Floor 1's floor to "ash" spawns "ember" motes.
    let mut ash_levels = load_factory_levels();
    ash_levels[0].floor = "ash".to_string();
    let mut gs_ash = GameState::new(ash_levels, Default::default(), 7);
    gs_ash.persist_saves = false;
    gs_ash.load_level(0, false);
    gs_ash.mode = GameMode::Play;
    for _ in 0..45 {
        gs_ash.update(0.05);
    }
    assert!(
        gs_ash
            .world
            .as_ref()
            .unwrap()
            .things
            .iter()
            .any(|t| t.kind == ThingKind::Fx && t.mote && t.spr == "ember"),
        "ash floor must spawn ambient ember motes regardless of floor index"
    );
}

#[test]
#[ignore]
fn export_visual_polish_previews() {
    let write_png = |path: &str, px: &[u32], w: usize, h: usize| {
        let file = std::fs::File::create(path).expect("create png");
        let mut enc = png::Encoder::new(std::io::BufWriter::new(file), w as u32, h as u32);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        let mut wr = enc.write_header().expect("header");
        let mut rgba = Vec::with_capacity(w * h * 4);
        for &p in px {
            rgba.push((p & 0xff) as u8);
            rgba.push(((p >> 8) & 0xff) as u8);
            rgba.push(((p >> 16) & 0xff) as u8);
            rgba.push(255);
        }
        wr.write_image_data(&rgba).expect("write");
    };
    let out_dir = "/Users/richdurham/.gemini/antigravity/brain/23255535-7081-40c0-90d9-67b2e0eb0539/scratch";
    let art = ArtBank::load_embedded().expect("art bank");
    let mut gs = make_game();
    gs.set.behind = false;

    for (idx, name) in [
        (0, "vis_f1_canopy.png"),
        (2, "vis_f3_bayou.png"),
        (3, "vis_f4_lake.png"),
        (4, "vis_f5_magma.png"),
        (5, "vis_f6_temple.png"),
        (6, "vis_f7_forge.png"),
    ] {
        gs.load_level(idx, false);
        gs.mode = GameMode::Play;
        gs.player.view = 0.0;
        for _ in 0..25 {
            gs.update(0.05);
        }
        let w = gs.world.as_ref().unwrap();
        let cam = camera(&gs.player, w, 0.0);
        let mut buf = vec![0u32; RW * RH];
        let mut zbuf = [0.0f32; RW];
        render_world(w, &gs.player, &cam, &art, (&mut buf[..]).try_into().unwrap(), &mut zbuf);
        write_png(&format!("{out_dir}/{name}"), &buf, RW, RH);
    }

    // Combat juice frame: parried raptor + orbiting stars + boom starburst + sparks + contact shadow
    gs.load_level(0, false);
    gs.mode = GameMode::Play;
    {
        let w = gs.world.as_mut().unwrap();
        for y in 1..w.height - 1 {
            for x in 1..w.width - 1 {
                w.tiles[y * w.width + x] = 0;
            }
        }
        w.things.clear();
        w.solid_indices.clear();
        w.time = 0.5;
        gs.player.x = 8.5;
        gs.player.y = 8.5;
        gs.player.ang = 0.0;
        gs.player.update_basis();
        gs.player.view = 0.0;
        w.spawn_dino(DinoType::Raptor, 10.6, 8.5, false, &mut gs.rng);
        w.things[0].state = DinoState::Stun;
        w.things[0].parry_t = 0.8;
        w.things[0].stun = 1.0;
        w.things[0].frame = 3;
        w.things[0].angle = PI;
    }
    rex_rumble::ai::hit_sparks(&mut gs, 0, rex_rumble::ai::HitSparkStyle::Parry);
    let w = gs.world.as_ref().unwrap();
    let cam = camera(&gs.player, w, 0.0);
    let mut buf = vec![0u32; RW * RH];
    let mut zbuf = [0.0f32; RW];
    render_world(w, &gs.player, &cam, &art, (&mut buf[..]).try_into().unwrap(), &mut zbuf);
    write_png(&format!("{out_dir}/vis_combat_juice.png"), &buf, RW, RH);

    // 8-dino scale & grounding lineup
    gs.load_level(5, false); // Temple floor for warm lighting
    gs.mode = GameMode::Play;
    {
        let w = gs.world.as_mut().unwrap();
        for y in 1..w.height - 1 {
            for x in 1..w.width - 1 {
                w.tiles[y * w.width + x] = 0;
            }
        }
        w.things.clear();
        w.solid_indices.clear();
        w.time = 0.1;
        gs.player.x = 15.5;
        gs.player.y = 20.0;
        gs.player.ang = -PI * 0.5;
        gs.player.update_basis();
        gs.player.view = 0.0;
        let types = [
            DinoType::Raptor,
            DinoType::Trike,
            DinoType::Ptero,
            DinoType::Carnotaurus,
            DinoType::Borealosuchus,
            DinoType::King,
            DinoType::Spino,
        ];
        for (i, dt) in types.iter().enumerate() {
            let x = 9.2 + i as f32 * 2.1;
            let boss = matches!(dt, DinoType::King | DinoType::Spino);
            w.spawn_dino(*dt, x, 11.5, boss, &mut gs.rng);
            let idx = w.things.len() - 1;
            w.things[idx].angle = PI * 0.5;
            w.things[idx].state = DinoState::Chase;
            if *dt == DinoType::King || *dt == DinoType::Spino {
                w.things[idx].overheat = true;
            }
        }
    }
    let w = gs.world.as_ref().unwrap();
    let cam = camera(&gs.player, w, 0.0);
    let mut buf = vec![0u32; RW * RH];
    let mut zbuf = [0.0f32; RW];
    render_world(w, &gs.player, &cam, &art, (&mut buf[..]).try_into().unwrap(), &mut zbuf);
    write_png(&format!("{out_dir}/vis_dino_lineup.png"), &buf, RW, RH);

    // Forest alpha-cutout depth comparison: single-layer 'O' wall on left half vs double-layer 'OO' on right half!
    gs.load_level(0, false);
    gs.mode = GameMode::Play;
    {
        let w = gs.world.as_mut().unwrap();
        for y in 0..w.height {
            for x in 0..w.width {
                w.tiles[y * w.width + x] = 0;
            }
        }
        w.things.clear();
        w.solid_indices.clear();
        for x in 0..w.width {
            w.tiles[9 * w.width + x] = 13; // front forest layer across full width
            if x >= 12 {
                w.tiles[8 * w.width + x] = 13; // second staggered forest layer behind right half
            }
        }
        gs.player.x = 12.0;
        gs.player.y = 17.5;
        gs.player.ang = -PI * 0.5;
        gs.player.update_basis();
        gs.player.view = 0.0;
    }
    let w = gs.world.as_ref().unwrap();
    let cam = camera(&gs.player, w, 0.0);
    let mut buf = vec![0u32; RW * RH];
    let mut zbuf = [0.0f32; RW];
    render_world(w, &gs.player, &cam, &art, (&mut buf[..]).try_into().unwrap(), &mut zbuf);
    write_png(&format!("{out_dir}/vis_forest_depth.png"), &buf, RW, RH);
}

#[test]
fn victory_summary_floor_select_rank_chase_and_shared_level() {
    use rex_rumble::levels::encode_share_code;
    use rex_rumble::storage::{FloorBest, SavedRun};

    let factory = load_factory_levels();
    let mut gs = make_game();
    gs.set.sanitize(factory.len(), 3);

    // Loadout scales by prior H/U containers in factory campaign
    let (hp0, r0) = GameState::floor_select_loadout(&factory, 0);
    assert_eq!((hp0, r0), (60.0, 1));
    let (hp6, r6) = GameState::floor_select_loadout(&factory, 6);
    assert!(hp6 >= hp0 && r6 >= r0);

    // Campaign mode records run_floors & independently tracks best score / best rank
    gs.start_game(false);
    gs.set.floor_best[0] = FloorBest { score: 9999, rank: "B".to_string() };
    {
        let w = gs.world.as_mut().unwrap();
        w.eggs = w.eggs_total;
        w.eggs_pts = w.eggs_total as u32 * 50;
        w.dinos_pts = 999;
        w.dmg_dealt = 600.0;
        w.dmg_taken = 0.0;
        w.interrupts = 8;
        w.punish_bites = 8;
        w.roar_stuns = 6;
        w.time = 10.0;
    }
    gs.level_clear();
    // Score stays 9999 (higher), but rank upgrades from B -> S independently!
    assert_eq!(gs.set.floor_best[0].score, 9999);
    assert_eq!(gs.set.floor_best[0].rank, "S");
    assert_eq!(gs.s_rank_count(), 1);
    assert_eq!(gs.set.unlocked_floor, 1);
    assert!(gs.run_floors[0].is_some());

    // Single-floor replay mode must NOT clobber an active SavedRun
    let saved = SavedRun {
        floor: 2,
        score: 4321,
        roars: 2,
        max_roars: 2,
        max_hp: 80.0,
        easy: false,
        run_floors: vec![None; factory.len()],
    };
    gs.set.run = Some(saved.clone());
    gs.start_floor_select(1);
    assert!(gs.single_floor_mode);
    gs.level_clear();
    assert_eq!(gs.set.run.as_ref().unwrap().floor, 2);
    assert_eq!(gs.set.run.as_ref().unwrap().score, 4321);

    // Campaign overall rank calculation
    gs.set.easy = false;
    gs.run_floors = vec![Some(FloorBest { score: 2000, rank: "S".to_string() }); factory.len()];
    assert_eq!(gs.campaign_overall_rank(), "S");
    gs.run_floors[0] = Some(FloorBest { score: 1000, rank: "C".to_string() });
    gs.run_floors[1] = Some(FloorBest { score: 1000, rank: "C".to_string() });
    assert_ne!(gs.campaign_overall_rank(), "S");

    // Shared level loads & plays cleanly without touching campaign levels or SavedRun
    let mut custom = factory[0].clone();
    custom.name = "Friend Arena".to_string();
    let code = encode_share_code(&custom);
    assert!(gs.load_shared_level(&code));
    gs.start_shared_level();
    assert!(gs.playing_shared);
    assert_eq!(gs.world.as_ref().unwrap().def.name, "Friend Arena");
    assert_eq!(gs.levels[0].name, factory[0].name);
    assert_eq!(gs.set.run.as_ref().unwrap().score, 4321);
}

#[test]
fn vertical_three_slice_walls_and_doors_render_without_midwall_repeats() {
    let art = ArtBank::load_embedded().expect("art bank");
    // wood_floor is distinct from 'W' wood wall
    assert_ne!(
        art.tex("wood_floor").shades[rex_rumble::constants::SHADES - 1],
        art.tex("wood").shades[rex_rumble::constants::SHADES - 1],
        "wood_floor should be distinct from wood wall"
    );

    let render_facing_wall = |floor_idx: usize, tile: u8, px: f32, py: f32, ang: f32, ceil_h_override: Option<f32>| -> Vec<u32> {
        let mut gs = make_game();
        gs.load_level(floor_idx, false);
        gs.mode = GameMode::Play;
        gs.player.view = 0.0;
        {
            let w = gs.world.as_mut().unwrap();
            if let Some(ch) = ceil_h_override {
                w.def.ceil_h = ch;
            }
            for y in 0..w.height {
                for x in 0..w.width {
                    w.tiles[y * w.width + x] = 0;
                }
            }
            w.things.clear();
            w.solid_indices.clear();
            w.doors.clear();
            for x in 0..w.width {
                w.tiles[6 * w.width + x] = tile;
            }
            gs.player.x = px;
            gs.player.y = py;
            gs.player.ang = ang;
            gs.player.update_basis();
        }
        let w = gs.world.as_ref().unwrap();
        let cam = camera(&gs.player, w, 0.0);
        let mut buf = vec![0u32; RW * RH];
        let mut zbuf = [0.0f32; RW];
        render_world(w, &gs.player, &cam, &art, (&mut buf[..]).try_into().unwrap(), &mut zbuf);
        buf
    };

    // 1. Mud wall on Floor 3 (ceilH = 3.0): green grass pixels ONLY at the very top cap, ZERO mid-wall!
    let mud_buf = render_facing_wall(2, 10, 12.5, 11.5, -PI * 0.5, Some(3.0));
    let mud_mid_green = (75..155usize)
        .flat_map(|y| (120..360usize).map(move |x| (x, y)))
        .filter(|&(x, y)| {
            let px = mud_buf[y * RW + x];
            let r = (px & 0xff) as i32;
            let g = ((px >> 8) & 0xff) as i32;
            let b = ((px >> 16) & 0xff) as i32;
            g > r + 15 && g > b + 15
        })
        .count();
    assert_eq!(mud_mid_green, 0, "mud wall mid/bottom body must not repeat green grass overhang");

    // 2. Iron wall on Floor 7 (ceilH = 3.5): yellow hazard stripe ONLY at bottom baseboard, ZERO in upper 70%!
    let iron_buf = render_facing_wall(6, 11, 12.5, 12.5, -PI * 0.5, Some(3.5));
    let iron_upper_yellow = (20..140usize)
        .flat_map(|y| (120..360usize).map(move |x| (x, y)))
        .filter(|&(x, y)| {
            let px = iron_buf[y * RW + x];
            let r = (px & 0xff) as i32;
            let g = ((px >> 8) & 0xff) as i32;
            let b = ((px >> 16) & 0xff) as i32;
            r > 110 && g > 70 && b < 55 && r > b + 65
        })
        .count();
    assert_eq!(iron_upper_yellow, 0, "iron wall upper 70% must not repeat yellow hazard stripe");
    let iron_bot_yellow = (140..175usize)
        .flat_map(|y| (120..360usize).map(move |x| (x, y)))
        .filter(|&(x, y)| {
            let px = iron_buf[y * RW + x];
            let r = (px & 0xff) as i32;
            let g = ((px >> 8) & 0xff) as i32;
            let b = ((px >> 16) & 0xff) as i32;
            r > 100 && g > 65 && b < 55 && r > b + 55
        })
        .count();
    assert!(iron_bot_yellow > 80, "iron wall should show hazard stripe baseboard near floor, got {iron_bot_yellow}");

    // 3. Doors (door, keydoor, vinedoor, bonegate) render cleanly at both short (1.0) and tall (3.4) ceilH
    for (fl, tile, ch) in [(2, 7, 1.0), (2, 7, 3.0), (5, 7, 3.4), (6, 6, 3.5), (1, 6, 2.3)] {
        let b = render_facing_wall(fl, tile, 12.5, 11.5, -PI * 0.5, Some(ch));
        assert!(b.iter().any(|&p| p != 0));
    }
}

#[test]
#[ignore]
fn render_3slice_verification_previews() {
    let out_dir = "/Users/richdurham/.gemini/antigravity/brain/23255535-7081-40c0-90d9-67b2e0eb0539/scratch";
    let art = ArtBank::load_embedded().expect("art bank");
    let write_png = |path: &str, buf: &[u32], w: usize, h: usize| {
        let file = std::fs::File::create(path).expect("create png");
        let mut enc = png::Encoder::new(std::io::BufWriter::new(file), w as u32, h as u32);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        let mut writer = enc.write_header().expect("png header");
        let bytes: Vec<u8> = buf.iter().flat_map(|p| p.to_le_bytes()).collect();
        writer.write_image_data(&bytes).expect("png write");
    };

    let render = |gs: &GameState, name: &str| {
        let w = gs.world.as_ref().unwrap();
        let cam = camera(&gs.player, w, 0.0);
        let mut buf = vec![0u32; RW * RH];
        let mut zbuf = [0.0f32; RW];
        render_world(w, &gs.player, &cam, &art, (&mut buf[..]).try_into().unwrap(), &mut zbuf);
        write_png(&format!("{out_dir}/{name}.png"), &buf, RW, RH);
    };

    // 1. Floor 1: tightened Forest skirt + wood_floor inside a 'W' cabin + mud patch next to 'O'
    {
        let mut gs = make_game();
        gs.load_level(0, false);
        gs.mode = GameMode::Play;
        gs.player.view = 0.0;
        {
            let w = gs.world.as_mut().unwrap();
            for y in 1..23 {
                for x in 1..23 {
                    w.tiles[y * w.width + x] = 0;
                    w.floor_tex[y * w.width + x] = 0;
                }
            }
            w.things.clear();
            w.solid_indices.clear();
            // Wood cabin with open doorway + wood_floor interior
            for x in 7..=12 {
                w.tiles[10 * w.width + x] = 8;
                w.tiles[14 * w.width + x] = 8;
            }
            for y in 10..=14 {
                w.tiles[y * w.width + 7] = 8;
                w.tiles[y * w.width + 12] = 8;
            }
            w.tiles[14 * w.width + 9] = 0;
            w.tiles[14 * w.width + 10] = 0;
            for y in 11..=14 {
                for x in 8..=11 {
                    w.floor_tex[y * w.width + x] = 4; // wood_floor
                }
            }
            for y in 14..=17 {
                for x in 13..=20 {
                    w.floor_tex[y * w.width + x] = 5; // mud_floor right up to 'O' border
                }
            }
            w.mixed_floor = true;
            gs.player.x = 11.2;
            gs.player.y = 18.2;
            gs.player.ang = -PI * 0.42;
            gs.player.update_basis();
        }
        render(&gs, "slice_f1_wood_forest");
    }

    // 2. Floor 3: Mud wall (ceilH=3.0) + Bone Gate (key door)
    {
        let mut gs = make_game();
        gs.load_level(2, false);
        gs.mode = GameMode::Play;
        gs.player.view = 0.0;
        {
            let w = gs.world.as_mut().unwrap();
            for y in 1..20 {
                for x in 1..20 {
                    w.tiles[y * w.width + x] = 0;
                }
            }
            w.things.clear();
            w.solid_indices.clear();
            w.doors.clear();
            for x in 1..20 {
                w.tiles[6 * w.width + x] = 10; // Mud
            }
            w.tiles[6 * w.width + 10] = 7; // Bone Gate
            w.tiles[6 * w.width + 13] = 6; // Vine Door
            gs.player.x = 11.2;
            gs.player.y = 11.2;
            gs.player.ang = -PI * 0.5;
            gs.player.update_basis();
        }
        render(&gs, "slice_f3_mud_gates");
    }

    // 3. Floor 4: tightened Shore skirt on Glassmere Lake
    {
        let mut gs = make_game();
        gs.load_level(3, false);
        gs.mode = GameMode::Play;
        gs.player.view = 0.0;
        gs.player.x = 6.5;
        gs.player.y = 14.5;
        gs.player.ang = -PI * 0.35;
        gs.player.update_basis();
        render(&gs, "slice_f4_shore");
    }

    // 4. Floor 6: Gold wall floor-anchored + Key Door (ceilH=3.4)
    {
        let mut gs = make_game();
        gs.load_level(5, false);
        gs.mode = GameMode::Play;
        gs.player.view = 0.0;
        gs.player.x = 15.5;
        gs.player.y = 17.5;
        gs.player.ang = -PI * 0.5;
        gs.player.update_basis();
        render(&gs, "slice_f6_temple_keydoor");
    }

    // 5. Floor 7: Iron wall with single hazard baseboard + Door (ceilH=3.5)
    {
        let mut gs = make_game();
        gs.load_level(6, false);
        gs.mode = GameMode::Play;
        gs.player.view = 0.0;
        {
            let w = gs.world.as_mut().unwrap();
            for y in 1..20 {
                for x in 1..20 {
                    w.tiles[y * w.width + x] = 0;
                }
            }
            w.things.clear();
            w.solid_indices.clear();
            w.doors.clear();
            for x in 1..20 {
                w.tiles[6 * w.width + x] = 11; // Iron
            }
            w.tiles[6 * w.width + 10] = 6; // Door
            gs.player.x = 10.5;
            gs.player.y = 11.5;
            gs.player.ang = -PI * 0.5;
            gs.player.update_basis();
        }
        render(&gs, "slice_f7_iron_door");
    }
}

#[test]
fn level_goal_objective_text_tracks_all_floor_states() {
    let mut gs = make_game();

    // Floor 1: open exit
    gs.load_level(0, false);
    assert_eq!(
        gs.world.as_ref().unwrap().objective_text(0),
        ("Goal: Reach the exit!".to_string(), true)
    );

    // Floor 3: ExitGoal::Boss + closed key door
    gs.load_level(2, false);
    assert_eq!(
        gs.world.as_ref().unwrap().objective_text(0),
        ("Goal: Defeat boss to unlock exit".to_string(), false)
    );
    {
        let w = gs.world.as_mut().unwrap();
        w.goal_met = true;
        assert_eq!(
            w.objective_text(0),
            ("Goal: Find the key to unlock the gate".to_string(), false)
        );
        assert_eq!(
            w.objective_text(1),
            ("Goal: Unlock the gate & reach the exit!".to_string(), true)
        );
        for d in w.doors.values_mut() {
            d.locked = false;
            d.open = 1.0;
        }
        assert_eq!(w.objective_text(0), ("Goal: Reach the exit!".to_string(), true));
        // Auto-closing an already-unlocked gate must NOT revert the objective to "Find the key"
        for d in w.doors.values_mut() {
            d.open = 0.0;
        }
        assert_eq!(w.objective_text(0), ("Goal: Reach the exit!".to_string(), true));
    }

    // Floor 4: ExitGoal::Boss + bossKey
    gs.load_level(3, false);
    assert_eq!(
        gs.world.as_ref().unwrap().objective_text(0),
        ("Goal: Defeat boss to unlock exit & gate".to_string(), false)
    );

    // Floor 5: open exit goal behind a normal key door
    gs.load_level(4, false);
    assert_eq!(
        gs.world.as_ref().unwrap().objective_text(0),
        ("Goal: Find the key to unlock the gate".to_string(), false)
    );
    assert_eq!(
        gs.world.as_ref().unwrap().objective_text(1),
        ("Goal: Unlock the gate & reach the exit!".to_string(), true)
    );

    // Floor 7: bossKey: true + goal: "none"
    gs.load_level(6, false);
    assert_eq!(
        gs.world.as_ref().unwrap().objective_text(0),
        ("Goal: Defeat boss for the gate key".to_string(), false)
    );
    assert_eq!(
        gs.world.as_ref().unwrap().objective_text(1),
        ("Goal: Unlock the gate & reach the exit!".to_string(), true)
    );

    // Custom Dinos & Eggs live counters
    {
        let w = gs.world.as_mut().unwrap();
        w.goal_met = false;
        w.goal = ExitGoal::Dinos;
        w.scared = 2;
        w.dinos_total = 5;
        assert_eq!(
            w.objective_text(0),
            ("Goal: Scare all dinos (2/5) to unlock exit".to_string(), false)
        );
        w.goal = ExitGoal::Eggs;
        w.eggs = 3;
        w.eggs_total = 7;
        assert_eq!(
            w.objective_text(0),
            ("Goal: Collect all eggs (3/7) to unlock exit".to_string(), false)
        );
    }
}

#[test]
#[ignore]
fn render_goal_hud_and_pause_previews() {
    use rex_rumble::ui::hud::draw_hud;
    use rex_rumble::ui::menus::{draw_menu, MenuState};
    use rex_rumble::ui::{Canvas, FontCache, UH, UW};

    let out_dir = "/Users/richdurham/.gemini/antigravity/brain/23255535-7081-40c0-90d9-67b2e0eb0539/scratch";
    let art = ArtBank::load_embedded().expect("art bank");
    let mut fc = FontCache::new();
    let write_png = |path: &str, c: &Canvas| {
        let file = std::fs::File::create(path).expect("create png");
        let mut enc = png::Encoder::new(std::io::BufWriter::new(file), c.w as u32, c.h as u32);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        let mut writer = enc.write_header().expect("png header");
        let bytes: Vec<u8> = c.buf.iter().flat_map(|p| p.to_le_bytes()).collect();
        writer.write_image_data(&bytes).expect("png write");
    };

    // 1. Floor 3 normal HUD with persistent Goal pill + subtitle toast
    {
        let mut gs = make_game();
        gs.load_level(2, false);
        gs.mode = GameMode::Play;
        let mut buf = vec![0u32; RW * RH];
        let mut zbuf = [0.0f32; RW];
        let w = gs.world.as_ref().unwrap();
        let cam = camera(&gs.player, w, 0.0);
        render_world(w, &gs.player, &cam, &art, (&mut buf[..]).try_into().unwrap(), &mut zbuf);
        let mut c = Canvas::new(UW, UH);
        c.blit_world_2x((&buf[..]).try_into().unwrap());
        draw_hud(&mut c, &mut fc, &art, &gs);
        write_png(&format!("{out_dir}/goal_hud_normal.png"), &c);
    }

    // 2. Floor 6 active boss HUD with Boss Bar + Goal pill + toast
    {
        let mut gs = make_game();
        gs.load_level(5, false);
        gs.mode = GameMode::Play;
        {
            let w = gs.world.as_mut().unwrap();
            for t in &mut w.things {
                if t.is_boss {
                    t.state = DinoState::Chase;
                }
            }
        }
        gs.say("The Bone King awakens!", true);
        let mut buf = vec![0u32; RW * RH];
        let mut zbuf = [0.0f32; RW];
        let w = gs.world.as_ref().unwrap();
        let cam = camera(&gs.player, w, 0.0);
        render_world(w, &gs.player, &cam, &art, (&mut buf[..]).try_into().unwrap(), &mut zbuf);
        let mut c = Canvas::new(UW, UH);
        c.blit_world_2x((&buf[..]).try_into().unwrap());
        draw_hud(&mut c, &mut fc, &art, &gs);
        write_png(&format!("{out_dir}/goal_hud_boss.png"), &c);
    }

    // 3. Floor 4 Pause screen showing Floor + Progress + prominent Goal
    {
        let mut gs = make_game();
        gs.load_level(3, false);
        gs.mode = GameMode::Paused;
        let mut buf = vec![0u32; RW * RH];
        let mut zbuf = [0.0f32; RW];
        let w = gs.world.as_ref().unwrap();
        let cam = camera(&gs.player, w, 0.0);
        render_world(w, &gs.player, &cam, &art, (&mut buf[..]).try_into().unwrap(), &mut zbuf);
        let mut c = Canvas::new(UW, UH);
        c.blit_world_2x((&buf[..]).try_into().unwrap());
        let mut ms = MenuState::default();
        draw_menu(&mut c, &mut fc, &gs, &mut ms);
        write_png(&format!("{out_dir}/goal_pause_screen.png"), &c);
    }
}

#[test]
#[ignore]
fn export_website_media() {
    use rex_rumble::ui::editor::{draw_editor, EditorState};
    use rex_rumble::ui::hud::draw_hud;
    use rex_rumble::ui::{Canvas, FontCache, UH, UW};

    let out_dir = "/Users/richdurham/.gemini/antigravity/brain/23255535-7081-40c0-90d9-67b2e0eb0539/scratch/web_media";
    std::fs::create_dir_all(out_dir).expect("mkdir web_media");
    let art = ArtBank::load_embedded().expect("art bank");
    let mut fc = FontCache::new();
    let write_png = |path: &str, c: &Canvas| {
        let file = std::fs::File::create(path).expect("create png");
        let mut enc = png::Encoder::new(std::io::BufWriter::new(file), c.w as u32, c.h as u32);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        let mut writer = enc.write_header().expect("png header");
        let bytes: Vec<u8> = c.buf.iter().flat_map(|p| p.to_le_bytes()).collect();
        writer.write_image_data(&bytes).expect("png write");
    };

    let mut snap = |gs: &GameState, name: &str| {
        let mut buf = vec![0u32; RW * RH];
        let mut zbuf = [0.0f32; RW];
        let w = gs.world.as_ref().unwrap();
        let cam = camera(&gs.player, w, 0.0);
        render_world(w, &gs.player, &cam, &art, (&mut buf[..]).try_into().unwrap(), &mut zbuf);
        let mut c = Canvas::new(UW, UH);
        c.blit_world_2x((&buf[..]).try_into().unwrap());
        draw_hud(&mut c, &mut fc, &art, gs);
        write_png(&format!("{out_dir}/{name}.png"), &c);
    };

    // 1. Verdant Canopy — safe pine glade facing South in 3rd-person view
    {
        let mut gs = make_game();
        gs.load_level(0, false);
        gs.mode = GameMode::Play;
        gs.msgs.clear();
        gs.set.behind = true;
        gs.player.view = 1.0;
        gs.player.fp_arms = 0.0;
        gs.player.x = 6.2;
        gs.player.y = 14.5;
        gs.player.ang = PI * 0.5;
        gs.player.update_basis();
        {
            let w = gs.world.as_mut().unwrap();
            w.time = 12.0; // hide desktop bottom control hint for clean screenshots
            for t in &mut w.things {
                if t.dino_type == Some(DinoType::Raptor) {
                    t.angle = -PI * 0.5;
                }
            }
        }
        snap(&gs, "biome-verdant-canopy");
    }

    // 2. Fernback Ruins — mossy stone ruins + Triceratops in view
    {
        let mut gs = make_game();
        gs.load_level(1, false);
        gs.mode = GameMode::Play;
        gs.msgs.clear();
        gs.set.behind = false;
        gs.player.view = 0.0;
        gs.player.x = 11.2;
        gs.player.y = 7.0;
        gs.player.ang = 0.08;
        gs.player.update_basis();
        {
            let w = gs.world.as_mut().unwrap();
            w.time = 12.0;
            w.spawn_dino(DinoType::Trike, 16.2, 7.2, false, &mut gs.rng);
            if let Some(t) = w.things.last_mut() {
                t.angle = PI;
            }
        }
        snap(&gs, "biome-fernback-ruins");
    }

    // 3. Murky Bayou — 3-slice mud walls, shimmering water, cypress trees, croc & bone gate
    {
        let mut gs = make_game();
        gs.load_level(2, false);
        gs.mode = GameMode::Play;
        gs.msgs.clear();
        gs.set.behind = false;
        gs.player.view = 0.0;
        gs.player.x = 5.5;
        gs.player.y = 24.5;
        gs.player.ang = 0.28;
        gs.player.update_basis();
        {
            let w = gs.world.as_mut().unwrap();
            w.time = 12.0;
        }
        snap(&gs, "biome-murky-bayou");
    }

    // 4. Glassmere Lake — wide open lake, tightened shore pines, Mosasaurus swimming in frame
    {
        let mut gs = make_game();
        gs.load_level(3, false);
        gs.mode = GameMode::Play;
        gs.msgs.clear();
        gs.set.behind = false;
        gs.player.view = 0.0;
        gs.player.x = 8.5;
        gs.player.y = 8.2;
        gs.player.ang = 0.05;
        gs.player.update_basis();
        {
            let w = gs.world.as_mut().unwrap();
            w.time = 12.0;
            w.spawn_dino(DinoType::Mosasaurus, 15.0, 8.6, false, &mut gs.rng);
            if let Some(t) = w.things.last_mut() {
                t.angle = PI;
                t.state = DinoState::Chase;
            }
        }
        snap(&gs, "biome-glassmere-lake");
    }

    // 5. Bubbling Basalt — lava walls, ash floor, raptor/trike pack
    {
        let mut gs = make_game();
        gs.load_level(4, false);
        gs.mode = GameMode::Play;
        gs.msgs.clear();
        gs.set.behind = false;
        gs.player.view = 0.0;
        gs.player.x = 12.5;
        gs.player.y = 14.5;
        gs.player.ang = 0.0;
        gs.player.update_basis();
        {
            let w = gs.world.as_mut().unwrap();
            w.time = 12.0;
        }
        snap(&gs, "biome-bubbling-basalt");
    }

    // 6. The Bone Throne — floor-anchored gold walls, Bone King boss awake + boss HP bar
    {
        let mut gs = make_game();
        gs.load_level(5, false);
        gs.mode = GameMode::Play;
        gs.msgs.clear();
        gs.set.behind = false;
        gs.player.view = 0.0;
        gs.player.x = 15.5;
        gs.player.y = 11.6;
        gs.player.ang = -PI * 0.5;
        gs.player.update_basis();
        {
            let w = gs.world.as_mut().unwrap();
            w.time = 12.0;
            for t in &mut w.things {
                if t.is_boss {
                    t.state = DinoState::Chase;
                    t.angle = PI * 0.5;
                }
            }
        }
        snap(&gs, "biome-bone-throne");
    }

    // 7. The Iron Forge — 3-slice iron walls + hazard baseboard, Robo-Spinosaurus boss awake
    {
        let mut gs = make_game();
        gs.load_level(6, false);
        gs.mode = GameMode::Play;
        gs.msgs.clear();
        gs.set.behind = false;
        gs.player.view = 0.0;
        gs.player.x = 15.5;
        gs.player.y = 12.2;
        gs.player.ang = -PI * 0.5;
        gs.player.update_basis();
        {
            let w = gs.world.as_mut().unwrap();
            w.time = 12.0;
            for t in &mut w.things {
                if t.is_boss {
                    t.state = DinoState::Chase;
                    t.angle = PI * 0.5;
                }
            }
        }
        snap(&gs, "biome-iron-forge");
    }

    // 8. Level Editor screenshot on Floor 1 (Verdant Canopy) with Floors tab — vibrant & spoiler-free
    {
        use rex_rumble::ui::editor::EditorPanel;
        let mut gs = make_game();
        let mut ed = EditorState::default();
        ed.open(&mut gs, 0);
        ed.panel = EditorPanel::Floors;
        let mut c = Canvas::new(UW, UH);
        draw_editor(&mut c, &mut fc, &gs, &mut ed);
        write_png(&format!("{out_dir}/editor.png"), &c);
    }
}

#[test]
fn third_person_wide_boss_stays_visible_behind_single_pillar() {
    use rex_rumble::constants::{DinoType, RH, RW};
    use rex_rumble::render::{camera, render_world};
    use rex_rumble::storage::BehindCamMode;

    let art = ArtBank::load_embedded().expect("art");
    // Open room with a single 1-tile pillar at (8, 5)
    let mut grid = vec!["OOOOOOOOOOOOOO".to_string(); 11];
    grid[0] = "OOOOOOOOOOOOOO".to_string();
    for y in 1..10 {
        let mut r = String::from("O");
        for x in 1..13 {
            if x == 8 && y == 5 {
                r.push('#');
            } else if x == 3 && y == 5 {
                r.push('P');
            } else {
                r.push('.');
            }
        }
        r.push('O');
        grid[y] = r;
    }
    let mut lvl = load_factory_levels()[0].clone();
    lvl.grid = grid;
    lvl.floors.clear();
    lvl.triggers.clear();
    lvl.mood = "neutral".to_string();

    let mut gs = GameState::new(vec![lvl], Settings::default(), 7);
    gs.set.behind = true;
    gs.set.behind_dist = 1.55;
    gs.set.behind_cam_mode = BehindCamMode::SpringArm;
    gs.load_level(0, false);
    {
        let p = &mut gs.player;
        p.x = 3.5;
        p.y = 5.5;
        p.ang = 0.0;
        p.dir_x = 1.0;
        p.dir_y = 0.0;
        p.plane_x = 0.0;
        p.plane_y = 0.72;
        p.view = 1.0;
    }

    let mut buf_empty = vec![0u32; RW * RH];
    let mut zbuf = [0.0f32; RW];
    let base_things = gs.world.as_ref().unwrap().things.len();
    let cam = camera(&gs.player, gs.world.as_ref().unwrap(), 0.0);
    render_world(
        gs.world.as_ref().unwrap(),
        &gs.player,
        &cam,
        &art,
        (&mut buf_empty[..]).try_into().unwrap(),
        &mut zbuf,
    );

    // Place Bone King (scale 2.3) behind the 1-tile pillar so center ray is blocked
    // (hits pillar at x=8, y=5.74) while his wide body clearly sticks out past y=6.0.
    let _ = gs.world.as_mut().unwrap().spawn_dino_triggered(
        DinoType::King,
        10.2,
        5.85,
        true,
        &mut gs.rng,
    );
    assert!(!gs.world.as_ref().unwrap().walls_clear(10.2, 5.85, gs.player.x, gs.player.y));

    let mut buf_king = vec![0u32; RW * RH];
    let cam2 = camera(&gs.player, gs.world.as_ref().unwrap(), 0.0);
    render_world(
        gs.world.as_ref().unwrap(),
        &gs.player,
        &cam2,
        &art,
        (&mut buf_king[..]).try_into().unwrap(),
        &mut zbuf,
    );
    let diff_king = buf_empty
        .iter()
        .zip(buf_king.iter())
        .filter(|(a, b)| a != b)
        .count();
    assert!(
        diff_king > 100,
        "Bone King behind 1-tile pillar should still show visible side pixels in 3rd-person, got {diff_king} changed px"
    );

    // Now test a small dino tucked close behind the same 1-tile pillar (fully occluded)
    {
        let w = gs.world.as_mut().unwrap();
        w.things.truncate(base_things);
        w.spawn_dino_triggered(DinoType::Raptor, 9.2, 5.5, false, &mut gs.rng);
    }
    let mut buf_raptor = vec![0u32; RW * RH];
    let cam3 = camera(&gs.player, gs.world.as_ref().unwrap(), 0.0);
    render_world(
        gs.world.as_ref().unwrap(),
        &gs.player,
        &cam3,
        &art,
        (&mut buf_raptor[..]).try_into().unwrap(),
        &mut zbuf,
    );
    let diff_raptor = buf_empty
        .iter()
        .zip(buf_raptor.iter())
        .filter(|(a, b)| a != b)
        .count();
    assert!(
        diff_raptor == 0,
        "Fully occluded Raptor behind pillar should remain culled in 3rd-person, got {diff_raptor} changed px"
    );
}
