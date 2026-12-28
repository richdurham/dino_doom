use std::collections::HashSet;
use std::f32::consts::{PI, TAU};

use rex_rumble::ai::{swim_on, update_dino};
use rex_rumble::assets::ArtBank;
use rex_rumble::combat::{hurt_dino, pickup, scare_off};
use rex_rumble::constants::{
    DEEP, DRY, DinoType, ItemType, MH, MOSA_OVERSHOOT, MOSA_R, MOSA_RANGE_MAX, MOSA_SPIN,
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
        .position(|l| l.boss_key)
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
    let (ex, ey) = {
        let w = gs.world.as_ref().unwrap();
        let ei = w.exit_idx.unwrap();
        (w.things[ei].x, w.things[ei].y)
    };
    let gate_cell = gs
        .world
        .as_ref()
        .unwrap()
        .doors
        .iter()
        .find(|(&idx, d)| {
            d.locked
                && ((idx % MW) as f32 + 0.5 - ex).abs() + ((idx / MW) as f32 + 0.5 - ey).abs()
                    <= 1.01
        })
        .map(|(&idx, _)| idx)
        .expect("locked gate next to exit");
    gs.player.x = (gate_cell % MW) as f32 + 0.5;
    gs.player.y = (gate_cell / MW) as f32 + 1.5;
    for _ in 0..90 {
        gs.update(1.0 / 60.0);
    }
    let w = gs.world.as_ref().unwrap();
    assert!(w.doors.get(&gate_cell).unwrap().open >= 1.0);
    assert!(!w.solid_at((gate_cell % MW) as f32 + 0.5, (gate_cell / MW) as f32 + 0.5));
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
            assert!(
                gs.player.x > 0.2 && gs.player.x < 23.8 && gs.player.y > 0.2 && gs.player.y < 23.8,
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
                    t.x > 0.2 && t.x < 23.8 && t.y > 0.2 && t.y < 23.8,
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
        for y in 1..(MH - 1) {
            for x in 1..(MW - 1) {
                w.tiles[y * MW + x] = 0;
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
        for i in 0..(MW * MH) {
            let x = i % MW;
            let y = i / MW;
            w.tiles[i] = if x == 0 || y == 0 || x == MW - 1 || y == MH - 1 { 2 } else { 0 };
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
        for i in 0..(MW * MH) {
            let x = i % MW;
            let y = i / MW;
            w.tiles[i] = if x == 0 || y == 0 || x == MW - 1 || y == MH - 1 { 2 } else { 0 };
            w.depth[i] = DEEP;
        }
        w.spawn_dino(DinoType::Mosasaurus, 4.5, 12.5, false, &mut gs.rng);
        w.things[0].state = DinoState::Chase;
        w.things[0].angle = 0.0;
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
    gs.player.roars = 2;
    gs.load_level(2, false);
    let saved = gs.set.run.clone().expect("reaching floor 2 saves run");
    assert_eq!(saved.floor, 2);
    assert_eq!(saved.score, 420);
    assert_eq!(saved.roars, 2);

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
fn third_person_wall_cutaway_has_no_false_corner_jump() {
    let mut gs = make_game();
    let art = ArtBank::load_embedded().expect("art bank");
    gs.load_level(1, false);
    gs.player.view = 1.0;

    let cases: &[(f32, f32, f32, Option<std::ops::Range<usize>>, &str)] = &[
        (5.5, 21.5, -0.55, Some(300..(RW - 1)), "fernback south wall NE"),
        (5.5, 21.2, -0.55, Some(300..(RW - 1)), "fernback south wall inner NE"),
        (4.5, 21.4, -0.55, Some(300..(RW - 1)), "fernback south-west NE"),
        (6.5, 21.4, -2.5, Some(0..120), "fernback south-east NW"),
        (1.5, 10.5, 0.0, None, "fernback corridor E"),
    ];
    let mut buf = vec![0u32; RW * RH];
    let mut zbuf = [0.0f32; RW];
    for &(px, py, ang, ref range, label) in cases {
        gs.player.x = px;
        gs.player.y = py;
        gs.player.ang = ang;
        gs.player.update_basis();
        let w = gs.world.as_ref().unwrap();
        let cam = camera(&gs.player, w, 0.0);
        render_world(w, &gs.player, &cam, &art, (&mut buf[..]).try_into().unwrap(), &mut zbuf);
        for (i, &z) in zbuf.iter().enumerate() {
            assert!(z.is_finite() && z > 0.01, "{label}: bad zbuf[{i}] = {z}");
        }
        // Check the outer edge where planar continuation kicks in for flat walls.
        if let Some(cols) = range.clone() {
            for i in cols {
                let dz = (zbuf[i + 1] - zbuf[i]).abs();
                assert!(
                    dz < 1.0,
                    "{label}: false corner jump at x={i}->{}: {:.3} -> {:.3} (dz={dz:.3})",
                    i + 1,
                    zbuf[i],
                    zbuf[i + 1]
                );
            }
        }
    }
}

#[test]
fn third_person_claw_swipe_renders_behind_rex() {
    let mut gs = make_game();
    let art = ArtBank::load_embedded().expect("art bank");
    gs.load_level(1, false);
    gs.player.view = 1.0;
    gs.player.x = 5.5;
    gs.player.y = 18.0;
    gs.player.ang = -0.55;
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
    let font = rex_rumble::assets::load_fredoka_font().expect("font");
    let mut fonts = rex_rumble::ui::FontCache::new(font);
    gs.load_level(1, false);
    gs.player.view = 1.0;
    gs.player.x = 5.5;
    gs.player.y = 18.0;
    gs.player.ang = -0.55;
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
    let font = rex_rumble::assets::load_fredoka_font().expect("font");
    let mut fonts = rex_rumble::ui::FontCache::new(font);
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
    let font = rex_rumble::assets::load_fredoka_font().expect("font");
    let mut fonts = rex_rumble::ui::FontCache::new(font);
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

    // Press right up against west lava wall at x=2.0 (player center at 2.27, radius 0.26 -> dist 0.27 <= 0.285)
    gs.player.x = 2.27;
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

    // 1-tile double-lava corridor on Bubbling Basalt: row 9, col 2 (lava at col 1 and col 3)
    gs.player.x = 2.27;
    gs.player.y = 9.5;
    gs.player.inv_t = 0.0;
    gs.player.lava_push_x = 0.0;
    gs.player.lava_push_y = 0.0;
    gs.player.hp = gs.player.max_hp;
    gs.update(1.0 / 60.0);
    for _ in 0..30 {
        gs.update(1.0 / 60.0);
    }
    assert!(
        gs.player.x > 2.35 && gs.player.x < 2.65,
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

    // Hidden from spawn, lake center, and NE gate approach
    for (px, py, label) in [
        (w.spawn.0, w.spawn.1, "spawn"),
        (10.5, 10.5, "lake center"),
        (21.5, 3.5, "NE gate approach"),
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

    // Approaching its SE alcove wakes it up
    gs.player.x = 20.5;
    gs.player.y = 21.5;
    gs.player.inv_t = 1e9;
    for _ in 0..10 {
        update_dino(&mut gs, carno_idx, 1.0 / 60.0);
    }
    assert_ne!(
        gs.world.as_ref().unwrap().things[carno_idx].state,
        DinoState::Sleep,
        "Carnotaurus should wake once player approaches SE alcove entrance"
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
        for y in 1..(MH - 1) {
            for x in 1..(MW - 1) {
                w.tiles[y * MW + x] = 0;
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
fn third_person_wall_obscures_enemies_and_renders_full_cutaway_curtain() {
    let mut gs = make_game();
    let art = ArtBank::load_embedded().expect("art bank");

    // 1. On Bubbling Basalt, an enemy and an egg hidden behind a solid lava wall from Rex
    //    must render ZERO differing pixels (strict Rex-LOS culling).
    gs.load_level(4, false);
    gs.player.view = 1.0;
    gs.player.x = 11.2;
    gs.player.y = 7.6;
    gs.player.ang = PI * 0.92;
    gs.player.update_basis();

    let (hidden_raptor_idx, hidden_egg_idx) = {
        let w = gs.world.as_mut().unwrap();
        w.things.clear();
        w.solid_indices.clear();
        // Place a raptor and an egg inside the walled room north-east/west behind row 8 lava wall
        // Confirm walls_clear(hidden, you) is false!
        let rx = 7.5f32;
        let ry = 10.5f32;
        assert!(!w.walls_clear(rx, ry, gs.player.x, gs.player.y), "test raptor must be hidden");
        w.spawn_dino(DinoType::Raptor, rx, ry, false, &mut gs.rng);
        w.spawn_item(ItemType::Egg, 8.5, 10.5, &mut gs.rng);
        assert!(!w.walls_clear(8.5, 10.5, gs.player.x, gs.player.y), "test egg must be hidden");
        (0usize, 1usize)
    };

    let render = |gs: &GameState| -> (Vec<u32>, [f32; RW]) {
        let w = gs.world.as_ref().unwrap();
        let cam = camera(&gs.player, w, 0.0);
        let mut buf = vec![0u32; RW * RH];
        let mut zbuf = [0.0f32; RW];
        render_world(w, &gs.player, &cam, &art, (&mut buf[..]).try_into().unwrap(), &mut zbuf);
        (buf, zbuf)
    };

    let (buf_with_hidden, _) = render(&gs);
    {
        let w = gs.world.as_mut().unwrap();
        w.things[hidden_raptor_idx].alive = false;
        w.things[hidden_egg_idx].alive = false;
    }
    let (buf_without_hidden, _) = render(&gs);
    assert_eq!(
        buf_with_hidden, buf_without_hidden,
        "hidden enemies/eggs behind a wall from Rex must never leak into 3rd-person render"
    );

    // 2. When an opaque pillar/wall sits between camera and Rex (partially occluding Rex),
    //    the pillar stays solid opaque outside Rex AND Rex blends translucently over the occluded columns.
    gs.load_level(1, false);
    gs.player.view = 1.0;
    {
        let w = gs.world.as_mut().unwrap();
        for y in 1..(MH - 1) {
            for x in 1..(MW - 1) {
                w.tiles[y * MW + x] = 0;
            }
        }
        w.doors.clear();
        w.things.clear();
        w.solid_indices.clear();
        // Solid stone block immediately between camera (x=8.1) and Rex (x=10.0) on y=10..11,
        // shifted slightly south so camera center ray (y=10.5) JUST clears while Rex's right half is occluded!
        w.tiles[11 * MW + 9] = 1;
        // Hidden enemy right behind that stone block from Rex (should be culled)
        w.spawn_dino(DinoType::Raptor, 8.5, 11.5, false, &mut gs.rng);
    }
    gs.player.x = 10.0;
    gs.player.y = 10.92;
    gs.player.ang = 0.0;
    gs.player.update_basis();

    let (buf_occluded, zbuf_occluded) = render(&gs);
    let cam = camera(&gs.player, gs.world.as_ref().unwrap(), 0.0);
    // Confirm at least some columns have zbuf < cam.back (intervening opaque block)
    assert!(
        zbuf_occluded.iter().any(|&z| z < cam.back - 0.1),
        "expected intervening opaque wall columns in front of Rex"
    );

    // Render pure wall (no Rex) by setting view=0 temporarily? No, render same camera with rex=None!
    let mut cam_no_rex = cam.clone();
    cam_no_rex.rex = None;
    let mut buf_wall_only = vec![0u32; RW * RH];
    let mut zbuf_wall = [0.0f32; RW];
    render_world(
        gs.world.as_ref().unwrap(),
        &gs.player,
        &cam_no_rex,
        &art,
        (&mut buf_wall_only[..]).try_into().unwrap(),
        &mut zbuf_wall,
    );
    // Render without the block so we know pure Rex pixels
    let saved_tile = gs.world.as_ref().unwrap().tiles[11 * MW + 9];
    gs.world.as_mut().unwrap().tiles[11 * MW + 9] = 0;
    let (buf_rex_open, _) = render(&gs);
    gs.world.as_mut().unwrap().tiles[11 * MW + 9] = saved_tile;

    // On occluded columns (zbuf < cam.back - 0.05), pixels that changed must be blended (neither pure wall nor pure Rex)
    let mut blended_count = 0usize;
    for y in 0..RH {
        for x in 0..RW {
            if zbuf_occluded[x] >= cam.back - 0.05 {
                continue;
            }
            let idx = y * RW + x;
            if buf_occluded[idx] != buf_wall_only[idx] {
                assert_ne!(
                    buf_occluded[idx], buf_rex_open[idx],
                    "occluded Rex pixel at ({x},{y}) should blend with wall, not overwrite opaquely"
                );
                blended_count += 1;
            }
        }
    }
    assert!(
        blended_count > 15,
        "expected translucent Rex blend pixels through intervening pillar, got {blended_count}"
    );

    // 3. Full-column translucent cutaway curtain renders across the screen (not only over Rex's
    //    silhouette) when backed against a wall, while an enemy in an adjacent walled-off room
    //    behind that wall leaks zero pixels.
    gs.load_level(1, false);
    gs.player.view = 1.0;
    {
        let w = gs.world.as_mut().unwrap();
        for y in 1..(MH - 1) {
            for x in 1..(MW - 1) {
                w.tiles[y * MW + x] = 0;
            }
        }
        w.doors.clear();
        w.things.clear();
        w.solid_indices.clear();
        // Wall at x=2 separating player's room (x>=3) from an adjacent room (x=1) with a partition
        // at y=9 so the camera sits inside the wall at x=2 looking east at Rex (x=3.4, y=10.5).
        for y in 1..(MH - 1) {
            w.tiles[y * MW + 2] = 1;
        }
        w.tiles[9 * MW + 3] = 1;
        w.tiles[9 * MW + 4] = 1;
        w.spawn_dino(DinoType::Raptor, 3.6, 8.2, false, &mut gs.rng);
    }
    gs.player.x = 3.4;
    gs.player.y = 10.5;
    gs.player.ang = 0.0;
    gs.player.update_basis();

    // Adjacent-room enemy hidden behind the wall partition must leak 0 pixels.
    assert!(
        !gs.world.as_ref().unwrap().walls_clear(3.6, 8.2, gs.player.x, gs.player.y),
        "adjacent-room raptor must be blocked from Rex"
    );
    let (buf_adj_with_enemy, _) = render(&gs);
    gs.world.as_mut().unwrap().things[0].alive = false;
    let (buf_adj_without_enemy, _) = render(&gs);
    assert_eq!(
        buf_adj_with_enemy, buf_adj_without_enemy,
        "enemy in adjacent walled-off room must never leak through cutaway wall"
    );

    // Compare full-column cutaway (wall at x=2, cam.rex = None) vs open view (no wall at x=2, cam.rex = None).
    let mut cam_no_rex = camera(&gs.player, gs.world.as_ref().unwrap(), 0.0);
    cam_no_rex.rex = None;
    let mut buf_curtain = vec![0u32; RW * RH];
    let mut zbuf_curtain = [0.0f32; RW];
    render_world(
        gs.world.as_ref().unwrap(),
        &gs.player,
        &cam_no_rex,
        &art,
        (&mut buf_curtain[..]).try_into().unwrap(),
        &mut zbuf_curtain,
    );
    {
        let w = gs.world.as_mut().unwrap();
        for y in 1..(MH - 1) {
            w.tiles[y * MW + 2] = 0;
        }
    }
    let mut buf_open = vec![0u32; RW * RH];
    let mut zbuf_open = [0.0f32; RW];
    render_world(
        gs.world.as_ref().unwrap(),
        &gs.player,
        &cam_no_rex,
        &art,
        (&mut buf_open[..]).try_into().unwrap(),
        &mut zbuf_open,
    );
    let mut curtain_diff = 0usize;
    for y in 30..100 {
        for x in 40..120 {
            if buf_curtain[y * RW + x] != buf_open[y * RW + x] {
                curtain_diff += 1;
            }
        }
    }
    assert!(
        curtain_diff > 500,
        "expected full-column translucent cutaway curtain pixels outside Rex silhouette, got {curtain_diff}"
    );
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
        for y in 1..(MH - 1) {
            for x in 1..(MW - 1) {
                w.tiles[y * MW + x] = 0;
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
    gs.world.as_mut().unwrap().tiles[10 * MW + 11] = 1;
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
    gs.world.as_mut().unwrap().tiles[10 * MW + 11] = 0;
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
