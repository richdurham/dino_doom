use std::f32::consts::PI;

use rex_rumble::assets::decode_roar_mp3;
use rex_rumble::audio::ambience::{amb_hear, amb_start};
use rex_rumble::audio::music::{track_meta, TRACKS};
use rex_rumble::audio::sfx::dino_hear;
use rex_rumble::audio::AudioEngine;
use rex_rumble::combat::scare_off;
use rex_rumble::constants::HUNT_PUSH;
use rex_rumble::levels::load_factory_levels;
use rex_rumble::storage::Settings;
use rex_rumble::world::{DinoState, GameMode, GameState, ThingKind};

fn make_audio() -> AudioEngine {
    let (roar, sr) = decode_roar_mp3().unwrap();
    AudioEngine::new(roar, sr)
}

fn make_game() -> GameState {
    let mut gs = GameState::new(load_factory_levels(), Settings::default(), 7);
    gs.persist_saves = false;
    gs
}

#[test]
fn all_tracks_play_calm_and_hunted_finite() {
    let gs = make_game();
    for lvl in &gs.levels {
        assert!(track_meta(&lvl.music).is_some(), "floor '{}' unknown track '{}'", lvl.name, lvl.music);
    }

    for meta in TRACKS {
        let mut engine = make_audio();
        let spb = (60.0 / meta.bpm / meta.sub as f64) as f32;
        for heat in [0.0f32, 1.0f32] {
            let mut spawned = Vec::new();
            for s in 0..32u64 {
                engine.music.play_step(
                    meta.id,
                    s,
                    0.0,
                    heat,
                    spb,
                    None,
                    rex_rumble::audio::dsp::BusTarget::Music,
                    &mut |p| spawned.push(p),
                );
            }
            if meta.id == "none" {
                assert!(spawned.is_empty(), "silence track should spawn no voices");
                continue;
            }
            assert!(!spawned.is_empty(), "track '{}' heat {heat} spawned no voices", meta.id);
            for p in spawned.into_iter().take(24) {
                engine.spawn_voice(p);
            }
            let pcm = engine.render_samples(4096);
            assert!(pcm.iter().all(|s| s.is_finite()), "track '{}' produced NaN/Inf", meta.id);
            let peak = pcm.iter().fold(0.0f32, |m, s| m.max(s.abs()));
            assert!(peak > 1e-4, "track '{}' heat {heat} was silent (peak={peak})", meta.id);
        }
    }
}

#[test]
fn hunt_tempo_push_hysteresis_and_boss_theme() {
    let mut engine = make_audio();
    let mut gs = make_game();
    gs.load_level(0, false);
    gs.mode = GameMode::Play;
    let base_bpm = track_meta(&gs.levels[0].music).unwrap().bpm;

    // Calm for 8 seconds
    for _ in 0..(8 * 60) {
        engine.clock += 1.0 / 60.0;
        engine.sync_from_game(&mut gs, 1.0 / 60.0);
    }
    assert_eq!(engine.music.bpm, base_bpm);
    let line0 = engine.music.echo_at;

    // Hunted for 8 seconds -> pushes up on bar line onto spare echo
    gs.music_heat = 1.0;
    for _ in 0..(8 * 60) {
        engine.clock += 1.0 / 60.0;
        engine.sync_from_game(&mut gs, 1.0 / 60.0);
    }
    assert!((engine.music.bpm - base_bpm * HUNT_PUSH).abs() < 1e-6);
    assert_ne!(engine.music.echo_at, line0);
    let bar = 4 * track_meta(&gs.levels[0].music).unwrap().sub as u64;
    assert!(engine.music.retime_events.iter().all(|(s, _, _)| s % bar == 0));

    // In between marks (0.45): holds tempo
    gs.music_heat = 0.45;
    for _ in 0..(8 * 60) {
        engine.clock += 1.0 / 60.0;
        engine.sync_from_game(&mut gs, 1.0 / 60.0);
    }
    assert!((engine.music.bpm - base_bpm * HUNT_PUSH).abs() < 1e-6);

    // Clear (0.0): slows back down
    gs.music_heat = 0.0;
    for _ in 0..(8 * 60) {
        engine.clock += 1.0 / 60.0;
        engine.sync_from_game(&mut gs, 1.0 / 60.0);
    }
    assert!((engine.music.bpm - base_bpm).abs() < 1e-6);

    // Boss takeover and quiet handback on floor 5 (Bone Throne)
    gs.load_level(5, false);
    gs.mode = GameMode::Play;
    gs.player.inv_t = 1e9;
    engine.sync_from_game(&mut gs, 1.0 / 60.0);
    assert_eq!(engine.wanted_track(&gs), Some("temple"));

    let boss_idx = gs
        .world
        .as_ref()
        .unwrap()
        .things
        .iter()
        .position(|t| t.is_boss)
        .unwrap();
    gs.world.as_mut().unwrap().things[boss_idx].state = DinoState::Chase;
    assert_eq!(engine.wanted_track(&gs), Some("boss"));

    scare_off(&mut gs, boss_idx);
    assert_eq!(engine.wanted_track(&gs), None, "quiet right after boss falls");

    let quiet_until = gs.world.as_ref().unwrap().boss_quiet;
    gs.world.as_mut().unwrap().time = quiet_until + 0.1;
    assert_eq!(engine.wanted_track(&gs), Some("temple"), "floor theme returns");

    // Editor Listen works even with music disabled
    gs.set.music = false;
    gs.mode = GameMode::Editor;
    engine.ed_listen_to(Some("temple"));
    assert!(!engine.music_muted(gs.mode));
    assert_eq!(engine.wanted_track(&gs), Some("temple"));
    engine.ed_listen_to(None);
    engine.sync_from_game(&mut gs, 1.0 / 60.0);
    assert!(engine.music_muted(gs.mode));
}

#[test]
fn tile_ambience_spatial_and_pause() {
    let mut engine = make_audio();
    let mut gs = make_game();

    for i in 0..gs.levels.len() {
        gs.load_level(i, false);
        gs.mode = GameMode::Play;
        let sources = amb_start(gs.world.as_ref().unwrap());
        assert!(!sources.is_empty(), "floor {i} has no ambience");

        for src in &sources {
            let Some(ref pts) = src.pts else {
                continue;
            };
            let mut near = (gs.player.x, gs.player.y);
            let mut far = near;
            let mut side = near;
            let mut dn = 99.0f32;
            let mut df = -1.0f32;
            let mut sp = 0.0f32;
            gs.player.ang = -PI / 2.0;
            gs.player.update_basis();
            let w = gs.world.as_ref().unwrap();
            for y in 1..(w.height - 1) {
                for x in 1..(w.width - 1) {
                    if w.tiles[y * w.width + x] != 0 {
                        continue;
                    }
                    let mut d = 99.0f32;
                    for pt in pts {
                        d = d.min((pt.x - x as f32 - 0.5).hypot(pt.y - y as f32 - 0.5));
                    }
                    if d < dn {
                        dn = d;
                        near = (x as f32 + 0.5, y as f32 + 0.5);
                    }
                    if d > df {
                        df = d;
                        far = (x as f32 + 0.5, y as f32 + 0.5);
                    }
                    gs.player.x = x as f32 + 0.5;
                    gs.player.y = y as f32 + 0.5;
                    let h = amb_hear(&gs.player, w, src);
                    if h.pan.abs() > sp.abs() {
                        sp = h.pan;
                        side = (gs.player.x, gs.player.y);
                    }
                }
            }
            gs.player.x = near.0;
            gs.player.y = near.1;
            let ln = amb_hear(&gs.player, w, src).level;
            gs.player.x = far.0;
            gs.player.y = far.1;
            let lf = amb_hear(&gs.player, w, src).level;
            assert!(ln > lf, "floor {i} {:?} not louder near ({ln}) than far ({lf})", src.kind);

            gs.player.x = side.0;
            gs.player.y = side.1;
            gs.player.ang = PI / 2.0;
            gs.player.update_basis();
            let turned = amb_hear(&gs.player, w, src).pan;
            assert!(sp.abs() > 0.3 && turned.signum() == -sp.signum(), "floor {i} {:?} pan did not flip", src.kind);
        }

        // Ambience mutes when paused
        engine.sync_from_game(&mut gs, 0.2);
        assert!(engine.amb_on);
        gs.mode = GameMode::Paused;
        engine.sync_from_game(&mut gs, 0.2);
        assert!(!engine.amb_on);
    }
}

#[test]
fn dino_3d_spatial_audio() {
    let mut gs = make_game();
    gs.load_level(0, false);
    let w = gs.world.as_mut().unwrap();
    for y in 1..23 {
        for x in 1..23 {
            w.tiles[y * 24 + x] = 0;
        }
    }
    w.doors.clear();
    w.solid_indices.clear();
    let dino_id = w.things.iter().find(|t| t.kind == ThingKind::Dino).unwrap().id;
    let _ = dino_id;

    gs.player.x = 12.0;
    gs.player.y = 12.0;
    gs.player.ang = 0.0;
    gs.player.update_basis();

    let w = gs.world.as_ref().unwrap();
    let right = dino_hear(&gs.player, w, 12.0, 15.0);
    let left = dino_hear(&gs.player, w, 12.0, 9.0);
    let ahead = dino_hear(&gs.player, w, 15.0, 12.0);
    let behind = dino_hear(&gs.player, w, 9.0, 12.0);
    let far = dino_hear(&gs.player, w, 21.0, 12.0);

    assert!(right.pan > 0.5 && left.pan < -0.5);
    assert!(ahead.pan.abs() < 0.01 && behind.pan.abs() < 0.01);
    assert!(far.gain < ahead.gain && far.gain > 0.2);
    assert!(behind.cutoff < ahead.cutoff * 0.5);

    // Wall between player and dino muffles cutoff & gain
    gs.world.as_mut().unwrap().tiles[12 * 24 + 13] = 1;
    let walled = dino_hear(&gs.player, gs.world.as_ref().unwrap(), 15.0, 12.0);
    assert!(walled.cutoff < ahead.cutoff * 0.2 && walled.gain < ahead.gain);
}

#[test]
fn all_sfx_variants_render_finite_and_balanced() {
    use rex_rumble::events::SfxKind;

    let kinds = [
        SfxKind::Swish(-1),
        SfxKind::Swish(1),
        SfxKind::Splash(true),
        SfxKind::Splash(false),
        SfxKind::Surge,
        SfxKind::Claw,
        SfxKind::Bite,
        SfxKind::Chomp(false),
        SfxKind::Chomp(true),
        SfxKind::Hit,
        SfxKind::Armor,
        SfxKind::Tell(0),
        SfxKind::Tell(2),
        SfxKind::Pounce,
        SfxKind::Parry,
        SfxKind::Scare,
        SfxKind::Hurt,
        SfxKind::Pick,
        SfxKind::Big,
        SfxKind::Door,
        SfxKind::Roar,
        SfxKind::Inhale(400),
        SfxKind::SpinoRoar,
        SfxKind::Flame(400),
        SfxKind::Charge,
        SfxKind::Cannon,
        SfxKind::Growl(0),
        SfxKind::Growl(3),
        SfxKind::Bonk,
        SfxKind::Lose,
        SfxKind::Win,
        SfxKind::TallyTick(0),
        SfxKind::TallyTick(12),
        SfxKind::TallyRow(true),
        SfxKind::TallyRow(false),
        SfxKind::RankSlam(0),
        SfxKind::RankSlam(1),
        SfxKind::RankSlam(2),
        SfxKind::RankSlam(3),
        SfxKind::RankSlam(4),
        SfxKind::NewBest,
        SfxKind::UiMove,
        SfxKind::UiConfirm,
        SfxKind::UiBack,
    ];
    for kind in kinds {
        let mut engine = make_audio();
        let mut gs = make_game();
        gs.push_sfx(kind);
        engine.sync_from_game(&mut gs, 1.0 / 60.0);
        let mut buf = vec![0.0f32; 4096 * 2];
        let mut peak = 0.0f32;
        for _ in 0..10 {
            engine.render_interleaved(&mut buf);
            assert!(buf.iter().all(|s| s.is_finite()), "{kind:?} produced non-finite sample");
            for &s in &buf {
                peak = peak.max(s.abs());
            }
        }
        assert!(peak > 0.008 && peak <= 1.05, "{kind:?} peak out of range: {peak}");
    }
}

#[test]
#[ignore]
fn export_sfx_preview_wavs() {
    use rex_rumble::events::SfxKind;
    use std::fs;
    use std::io::Write;
    use std::path::Path;

    fn write_wav(path: &Path, interleaved_stereo: &[f32], sample_rate: u32) {
        let num_channels: u16 = 2;
        let bits_per_sample: u16 = 16;
        let data_bytes = (interleaved_stereo.len() * 2) as u32;
        let mut f = fs::File::create(path).expect("create wav");
        f.write_all(b"RIFF").unwrap();
        f.write_all(&(36 + data_bytes).to_le_bytes()).unwrap();
        f.write_all(b"WAVE").unwrap();
        f.write_all(b"fmt ").unwrap();
        f.write_all(&16u32.to_le_bytes()).unwrap();
        f.write_all(&1u16.to_le_bytes()).unwrap();
        f.write_all(&num_channels.to_le_bytes()).unwrap();
        f.write_all(&sample_rate.to_le_bytes()).unwrap();
        let byte_rate = sample_rate * num_channels as u32 * (bits_per_sample as u32 / 8);
        f.write_all(&byte_rate.to_le_bytes()).unwrap();
        let block_align = num_channels * (bits_per_sample / 8);
        f.write_all(&block_align.to_le_bytes()).unwrap();
        f.write_all(&bits_per_sample.to_le_bytes()).unwrap();
        f.write_all(b"data").unwrap();
        f.write_all(&data_bytes.to_le_bytes()).unwrap();
        let mut pcm = Vec::with_capacity(interleaved_stereo.len() * 2);
        for &s in interleaved_stereo {
            let v = (s.clamp(-1.0, 1.0) * 32767.0).round() as i16;
            pcm.extend_from_slice(&v.to_le_bytes());
        }
        f.write_all(&pcm).unwrap();
    }

    fn render_kind(kind: SfxKind, secs: f32) -> Vec<f32> {
        let mut engine = make_audio();
        let mut gs = make_game();
        gs.push_sfx(kind);
        engine.sync_from_game(&mut gs, 1.0 / 60.0);
        let frames = (secs * 44100.0) as usize;
        let mut buf = vec![0.0f32; frames * 2];
        engine.render_interleaved(&mut buf);
        buf
    }

    let out_dir = Path::new("/Users/richdurham/.gemini/antigravity/brain/23255535-7081-40c0-90d9-67b2e0eb0539/scratch/sfx_preview");
    fs::create_dir_all(out_dir).expect("create sfx_preview dir");

    let items: &[(&str, SfxKind, f32)] = &[
        ("01_claw.wav", SfxKind::Claw, 0.35),
        ("02_bite.wav", SfxKind::Bite, 0.55),
        ("03_chomp.wav", SfxKind::Chomp(false), 0.55),
        ("04_chomp_punish.wav", SfxKind::Chomp(true), 0.65),
        ("05_hit.wav", SfxKind::Hit, 0.32),
        ("06_parry.wav", SfxKind::Parry, 0.45),
        ("07_bonk.wav", SfxKind::Bonk, 0.28),
        ("08_scare.wav", SfxKind::Scare, 0.55),
        ("09_hurt.wav", SfxKind::Hurt, 0.40),
        ("10_pick.wav", SfxKind::Pick, 0.38),
        ("11_big.wav", SfxKind::Big, 0.72),
        ("12_roar.wav", SfxKind::Roar, 1.60),
        ("13_spino_roar.wav", SfxKind::SpinoRoar, 2.00),
        ("14_rank_s.wav", SfxKind::RankSlam(0), 0.90),
        ("15_rank_d.wav", SfxKind::RankSlam(4), 0.75),
        ("16_new_best.wav", SfxKind::NewBest, 0.65),
    ];

    let gap = vec![0.0f32; (0.35 * 44100.0) as usize * 2];
    let mut reel = Vec::new();
    for &(name, kind, secs) in items {
        let samples = render_kind(kind, secs);
        write_wav(&out_dir.join(name), &samples, 44100);
        reel.extend_from_slice(&samples);
        reel.extend_from_slice(&gap);
    }
    write_wav(&out_dir.join("all_sfx_reel.wav"), &reel, 44100);
}

#[test]
fn title_startup_music_plays_on_press_and_menus_and_hands_off() {
    let meta = track_meta("title").expect("missing title track meta");
    let spb = (60.0 / meta.bpm / meta.sub as f64) as f32;

    // 1) Startup fanfare (0..32) and full 8-bar loop (32..160) render finite & well-balanced
    let mut engine = make_audio();
    for (range, label) in [(0u64..32, "fanfare"), (32u64..160, "loop")] {
        let mut spawned = Vec::new();
        for s in range {
            engine.music.play_step(
                "title",
                s,
                0.0,
                0.0,
                spb,
                None,
                rex_rumble::audio::dsp::BusTarget::Music,
                &mut |p| spawned.push(p),
            );
        }
        assert!(!spawned.is_empty(), "title {label} spawned no voices");
        for p in spawned.into_iter().take(28) {
            engine.spawn_voice(p);
        }
        let pcm = engine.render_samples(4096);
        assert!(pcm.iter().all(|s| s.is_finite()), "title {label} produced NaN/Inf");
        let peak = pcm.iter().fold(0.0f32, |m, s| m.max(s.abs()));
        assert!(peak > 0.05 && peak <= 1.05, "title {label} bad peak={peak}");
    }

    // 2) Mode routing: Press/Title/ConfirmNew + Title-opened submenus play "title"
    let mut engine = make_audio();
    let mut gs = make_game();
    assert!(gs.world.is_none());
    for mode in [
        GameMode::Press,
        GameMode::Title,
        GameMode::ConfirmNew,
        GameMode::Settings,
        GameMode::Controls,
        GameMode::Credits,
    ] {
        gs.mode = mode;
        assert_eq!(engine.wanted_track(&gs), Some("title"), "expected title on {mode:?}");
    }
    gs.mode = GameMode::Boot;
    assert_eq!(engine.wanted_track(&gs), None);

    // 3) Seamless Press -> Title handoff keeps step advancing without resetting
    gs.mode = GameMode::Press;
    for _ in 0..90 {
        engine.clock += 1.0 / 60.0;
        engine.sync_from_game(&mut gs, 1.0 / 60.0);
    }
    assert_eq!(engine.music.track, Some("title"));
    let step_press = engine.music.step;
    assert!(step_press > 0);
    gs.mode = GameMode::Title;
    engine.clock += 1.0 / 60.0;
    engine.sync_from_game(&mut gs, 1.0 / 60.0);
    assert_eq!(engine.music.track, Some("title"));
    assert!(engine.music.step >= step_press);

    // 4) Toggling music OFF on Title drops target_music_bus_gain to 0.0
    gs.set.music = false;
    engine.clock += 1.0 / 60.0;
    engine.sync_from_game(&mut gs, 1.0 / 60.0);
    assert_eq!(engine.target_music_bus_gain, 0.0);
    gs.set.music = true;

    // 5) Title -> Play switches cleanly to Floor 0 "jungle"; Pause & Pause submenus are quiet
    gs.load_level(0, false);
    gs.mode = GameMode::Play;
    engine.clock += 1.0 / 60.0;
    engine.sync_from_game(&mut gs, 1.0 / 60.0);
    assert_eq!(engine.wanted_track(&gs), Some("jungle"));
    assert_eq!(engine.music.track, Some("jungle"));

    for mode in [GameMode::Paused, GameMode::Clear, GameMode::Dead, GameMode::Settings, GameMode::Controls, GameMode::Credits] {
        gs.mode = mode;
        assert_eq!(engine.wanted_track(&gs), None, "expected silence on in-game {mode:?}");
    }
}

#[test]
#[ignore]
fn export_title_music_wav() {
    use std::fs;
    use std::io::Write;
    use std::path::Path;

    let mut engine = make_audio();
    let mut gs = make_game();
    gs.mode = GameMode::Title;

    let sr = 44100u32;
    let total_secs = 30.0f32;
    let total_frames = (total_secs * sr as f32) as usize;
    let chunk = 735usize; // ~60 Hz ticks
    let mut out = Vec::with_capacity(total_frames * 2);
    let mut frame_done = 0usize;
    let mut max_voices = 0usize;
    while frame_done < total_frames {
        let n = chunk.min(total_frames - frame_done);
        let dt = n as f32 / sr as f32;
        engine.sync_from_game(&mut gs, dt);
        max_voices = max_voices.max(engine.active_voice_count());
        let mut buf = vec![0.0f32; n * 2];
        engine.render_interleaved(&mut buf);
        out.extend_from_slice(&buf);
        frame_done += n;
    }

    let peak = out.iter().fold(0.0f32, |m, s| m.max(s.abs()));
    let rms = (out.iter().map(|s| s * s).sum::<f32>() / out.len().max(1) as f32).sqrt();
    println!("title_music_preview: peak={peak:.3}, rms={rms:.3}, max_voices={max_voices}, frames={total_frames}");
    assert!(peak > 0.12 && peak <= 0.95, "title peak out of range: {peak}");
    assert!(max_voices < 200, "title hit voice ceiling: {max_voices}");

    let path = Path::new("/Users/richdurham/.gemini/antigravity/brain/23255535-7081-40c0-90d9-67b2e0eb0539/scratch/title_music_preview.wav");
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let num_channels: u16 = 2;
    let bits_per_sample: u16 = 16;
    let data_bytes = (out.len() * 2) as u32;
    let mut f = fs::File::create(path).expect("create wav");
    f.write_all(b"RIFF").unwrap();
    f.write_all(&(36 + data_bytes).to_le_bytes()).unwrap();
    f.write_all(b"WAVE").unwrap();
    f.write_all(b"fmt ").unwrap();
    f.write_all(&16u32.to_le_bytes()).unwrap();
    f.write_all(&1u16.to_le_bytes()).unwrap();
    f.write_all(&num_channels.to_le_bytes()).unwrap();
    f.write_all(&sr.to_le_bytes()).unwrap();
    let byte_rate = sr * num_channels as u32 * (bits_per_sample as u32 / 8);
    f.write_all(&byte_rate.to_le_bytes()).unwrap();
    let block_align = num_channels * (bits_per_sample / 8);
    f.write_all(&block_align.to_le_bytes()).unwrap();
    f.write_all(&bits_per_sample.to_le_bytes()).unwrap();
    f.write_all(b"data").unwrap();
    f.write_all(&data_bytes.to_le_bytes()).unwrap();
    let mut pcm = Vec::with_capacity(out.len() * 2);
    for &s in &out {
        let v = (s.clamp(-1.0, 1.0) * 32767.0).round() as i16;
        pcm.extend_from_slice(&v.to_le_bytes());
    }
    f.write_all(&pcm).unwrap();
}

#[test]
fn roar_loudness_matches_combat_sfx_mix() {
    use rex_rumble::events::SfxKind;

    fn measure(kind: SfxKind) -> (f32, f32) {
        let mut engine = make_audio();
        let mut gs = make_game();
        gs.push_sfx(kind);
        engine.sync_from_game(&mut gs, 1.0 / 60.0);
        let frames = (1.6 * 44100.0) as usize;
        let mut buf = vec![0.0f32; frames * 2];
        engine.render_interleaved(&mut buf);
        let peak = buf.iter().fold(0.0f32, |m, s| m.max(s.abs()));
        let win = (0.05 * 44100.0) as usize * 2;
        let step = (0.01 * 44100.0) as usize * 2;
        let mut active_sq = Vec::new();
        let mut i = 0usize;
        while i + win <= buf.len() {
            let seg = &buf[i..i + win];
            let rms = (seg.iter().map(|s| s * s).sum::<f32>() / seg.len() as f32).sqrt();
            if rms > 0.01 {
                active_sq.push(rms * rms);
            }
            i += step;
        }
        let active_rms = if active_sq.is_empty() {
            0.0
        } else {
            (active_sq.iter().sum::<f32>() / active_sq.len() as f32).sqrt()
        };
        (peak, active_rms)
    }

    let (roar_peak, roar_rms) = measure(SfxKind::Roar);
    let (spino_peak, spino_rms) = measure(SfxKind::SpinoRoar);
    let (_bite_peak, bite_rms) = measure(SfxKind::Bite);
    let (_chomp_peak, chomp_punish_rms) = measure(SfxKind::Chomp(true));

    assert!(
        roar_peak <= 0.65 && spino_peak <= 0.65,
        "roar peaks too hot: roar={roar_peak:.3}, spino={spino_peak:.3}"
    );
    assert!(
        roar_rms > bite_rms * 1.05,
        "roar should stay punchier than bite: roar={roar_rms:.4}, bite={bite_rms:.4}"
    );
    assert!(
        roar_rms < chomp_punish_rms * 2.2,
        "roar too loud vs chomp punish: roar={roar_rms:.4}, chomp_punish={chomp_punish_rms:.4}"
    );
    assert!(
        spino_rms < chomp_punish_rms * 2.0,
        "spino roar too loud vs chomp punish: spino={spino_rms:.4}, chomp_punish={chomp_punish_rms:.4}"
    );
}
