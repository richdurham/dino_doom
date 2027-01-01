pub mod ambience;
pub mod dsp;
pub mod music;
pub mod sfx;

use crate::constants::{DinoType, DINO_VOICE_LIFE};
use crate::events::{AudioEvent, SfxKind};
use crate::math::Rng;
use crate::world::{GameMode, GameState};

use self::ambience::{amb_hear, amb_start, trigger_amb_pops, AmbBed, AmbSource};
use self::dsp::{
    make_noise_buffer, Biquad, BusTarget, DinoBus, EchoLine, FilterType, Reverb, Voice,
    VoiceParams, MAX_DINO_BUSES, MAX_VOICES, SR_F64,
};
use self::music::{preview_heat, track_meta, MusicSequencer, TrackMeta};
use self::sfx::{dino_hear, play_sfx};

pub struct AudioEngine {
    pub clock: f64,
    pub master_gain: f32,
    pub sfx_vol: f32,
    pub music_vol: f32,
    sfx_lvl_smooth: f32,
    mus_lvl_smooth: f32,
    pub music_enabled: bool,
    pub sfx_enabled: bool,
    pub music_bus_gain: f32,
    pub target_music_bus_gain: f32,
    pub verb_out: f32,
    pub target_verb_out: f32,
    pub drive_out: f32,
    pub target_drive_out: f32,
    pub amb_bus_gain: f32,
    pub target_amb_bus_gain: f32,
    pub amb_on: bool,
    pub amb_clock: f32,
    pub duck_gain: f32,
    pub duck_target: f32,
    pub duck_timer: f32,
    pub ed_listen: Option<&'static str>,
    pub ed_listen_at: f64,

    pub music: MusicSequencer,
    pub amb_sources: Vec<AmbSource>,
    pub amb_beds: Vec<AmbBed>,
    pub dino_buses: Vec<DinoBus>,
    voices: Vec<Voice>,
    noise: Vec<f32>,
    roar_samples: Vec<f32>,
    roar_sr: f32,
    reverb: Reverb,
    rev_hp_l: f32,
    rev_hp_r: f32,
    rev_hp_in_l: f32,
    rev_hp_in_r: f32,
    echo_lines: [EchoLine; 2],
    drive_lp_l: Biquad,
    drive_lp_r: Biquad,
    rng: Rng,
    last_world_id: Option<u64>,
    last_dino_kind_at: [f64; 16],
}

impl AudioEngine {
    pub fn new(roar_samples: Vec<f32>, roar_sr: u32) -> Self {
        let mut drive_lp_l = Biquad::default();
        let mut drive_lp_r = Biquad::default();
        drive_lp_l.set(FilterType::Lowpass, 1800.0, 0.707);
        drive_lp_r.set(FilterType::Lowpass, 1800.0, 0.707);
        Self {
            clock: 0.0,
            master_gain: 0.80,
            sfx_vol: 1.0,
            music_vol: 1.0,
            sfx_lvl_smooth: 1.0,
            mus_lvl_smooth: 1.0,
            music_enabled: true,
            sfx_enabled: true,
            music_bus_gain: 0.7,
            target_music_bus_gain: 0.7,
            verb_out: 0.4,
            target_verb_out: 0.4,
            drive_out: 0.0,
            target_drive_out: 0.0,
            amb_bus_gain: 0.0,
            target_amb_bus_gain: 0.0,
            amb_on: false,
            amb_clock: 0.0,
            duck_gain: 1.0,
            duck_target: 1.0,
            duck_timer: 0.0,
            ed_listen: None,
            ed_listen_at: 0.0,
            music: MusicSequencer::new(),
            amb_sources: Vec::new(),
            amb_beds: Vec::new(),
            dino_buses: (0..MAX_DINO_BUSES).map(|_| DinoBus::default()).collect(),
            voices: (0..MAX_VOICES).map(|_| Voice::default()).collect(),
            noise: make_noise_buffer(4.3, 0x1234_5678),
            roar_samples,
            roar_sr: roar_sr as f32,
            reverb: Reverb::new(),
            rev_hp_l: 0.0,
            rev_hp_r: 0.0,
            rev_hp_in_l: 0.0,
            rev_hp_in_r: 0.0,
            echo_lines: [EchoLine::new(), EchoLine::new()],
            drive_lp_l,
            drive_lp_r,
            rng: Rng::new(0xA0D1_0123),
            last_world_id: None,
            last_dino_kind_at: [-10.0; 16],
        }
    }

    pub fn spawn_voice(&mut self, p: VoiceParams) {
        for v in &mut self.voices {
            if !v.active {
                v.init(&p, self.noise.len(), self.roar_sr);
                return;
            }
        }
        // Pool full: reuse oldest active non-roar voice
        if let Some(v) = self
            .voices
            .iter_mut()
            .filter(|v| !matches!(v.src, dsp::VoiceSource::RoarSample))
            .max_by_key(|v| v.age)
        {
            v.init(&p, self.noise.len(), self.roar_sr);
        }
    }

    pub fn active_voice_count(&self) -> usize {
        self.voices.iter().filter(|v| v.active).count()
    }

    pub fn music_muted(&self, mode: GameMode) -> bool {
        !self.music_enabled && !(mode == GameMode::Editor && self.ed_listen.is_some())
    }

    pub fn ed_listen_to(&mut self, id: Option<&'static str>) {
        if let Some(track_id) = id {
            if self.ed_listen != Some(track_id) {
                self.ed_listen_at = self.clock;
            }
            self.ed_listen = Some(track_id);
        } else {
            if self.ed_listen.is_some() {
                self.music_hush();
            }
            self.ed_listen = None;
        }
    }

    pub fn trigger_duck(&mut self, level: f32, hold_secs: f32) {
        let lvl = level.clamp(0.25, 1.0);
        if lvl < self.duck_target || self.duck_timer <= 0.0 {
            self.duck_target = lvl;
            self.duck_timer = self.duck_timer.max(hold_secs);
        } else {
            self.duck_timer = self.duck_timer.max(hold_secs);
        }
    }

    pub fn fast_fade_music_voices(&mut self, secs: f32) {
        for v in &mut self.voices {
            if v.active && matches!(v.bus, BusTarget::Music) {
                v.fade_out_within(secs);
            }
        }
    }

    pub fn music_hush(&mut self) {
        self.music.track = None;
        self.target_music_bus_gain = 0.0;
        self.fast_fade_music_voices(0.18);
    }

    pub fn wanted_track(&self, gs: &GameState) -> Option<&'static str> {
        match gs.mode {
            GameMode::Press
            | GameMode::Title
            | GameMode::ConfirmNew
            | GameMode::FloorSelect
            | GameMode::Victory
            | GameMode::SharedPreview => return Some("title"),
            GameMode::Settings | GameMode::Controls | GameMode::Credits => {
                return if gs.world.is_none() {
                    Some("title")
                } else {
                    None
                };
            }
            GameMode::Play => {
                if let Some(ref w) = gs.world {
                    if w.active_boss_idx().is_some() {
                        return Some("boss");
                    }
                    if w.time < w.boss_quiet {
                        return None;
                    }
                    return track_meta(&w.def.music).map(|m| m.id);
                }
            }
            GameMode::Editor => return self.ed_listen,
            _ => {}
        }
        None
    }

    pub fn sync_from_game(&mut self, gs: &mut GameState, dt: f32) {
        self.music_enabled = gs.set.music;
        self.sfx_enabled = gs.set.sfx;
        self.music_vol = gs.set.music_vol;
        self.sfx_vol = gs.set.sfx_vol;

        if gs.music_hush_req {
            gs.music_hush_req = false;
            self.music_hush();
        }

        // Rebuild ambience sources if world changed (hash tiles/depth too for Editor Playtest edits)
        let cur_world_id = gs.world.as_ref().map(|w| {
            let mut h: u64 = (w.index as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
                ^ (w.def.name.len() as u64)
                ^ ((w.dinos_total as u64) << 16);
            for (i, &t) in w.tiles.iter().enumerate() {
                if t == 2 || t == 4 || t == 5 || t == 10 || t == 11 || t == 12 {
                    h = h.wrapping_mul(1099511628211).wrapping_add(i as u64 ^ (t as u64) << 8);
                }
            }
            for (i, &dp) in w.depth.iter().enumerate() {
                if dp != 0 {
                    h = h.wrapping_mul(1099511628211).wrapping_add((i as u64) ^ ((dp as u64) << 12));
                }
            }
            h
        });
        if cur_world_id != self.last_world_id {
            self.last_world_id = cur_world_id;
            self.amb_beds.clear();
            self.amb_sources.clear();
            self.fast_fade_music_voices(0.18);
            self.music.track = None;
            if let Some(ref w) = gs.world {
                self.amb_sources = amb_start(w);
                for (i, src) in self.amb_sources.iter().enumerate() {
                    let off = (i * 17_321) % self.noise.len().max(1);
                    self.amb_beds.push(AmbBed::new(src.kind, off));
                }
            }
        }

        // Drain audio events
        let is_outdoor = gs.world.as_ref().map(|w| w.is_outdoor).unwrap_or(false);
        let events: Vec<AudioEvent> = gs
            .audio_events
            .iter()
            .filter(|e| !matches!(e, AudioEvent::Rumble { .. }))
            .cloned()
            .collect();
        gs.audio_events.retain(|e| matches!(e, AudioEvent::Rumble { .. }));

        for ev in events {
            match ev {
                AudioEvent::Sfx(kind) => self.trigger_sfx(kind, is_outdoor),
                AudioEvent::DinoSfx { dino_id, x, y, kind } => {
                    self.trigger_dino_sfx(gs, dino_id, x, y, kind, is_outdoor);
                }
                AudioEvent::Rumble { .. } => {}
            }
        }

        // Update active spatial dino buses
        if let Some(ref w) = gs.world {
            for bus in &mut self.dino_buses {
                if !bus.active {
                    continue;
                }
                if self.clock > bus.until {
                    bus.target_gain = 0.0;
                    if bus.gain < 1e-4 {
                        bus.active = false;
                    }
                    continue;
                }
                if let Some(t) = w.things.iter().find(|t| t.id == bus.dino_id) {
                    bus.x = t.x;
                    bus.y = t.y;
                }
                let h = dino_hear(&gs.player, w, bus.x, bus.y);
                bus.target_gain = h.gain * std::f32::consts::SQRT_2;
                bus.target_pan = h.pan;
                bus.target_cutoff = h.cutoff;
            }
        }

        // Music tick
        if self.music_muted(gs.mode) {
            self.target_music_bus_gain = 0.0;
        } else {
            let wanted = self.wanted_track(gs);
            if wanted.is_none() && self.music.track.is_some() {
                self.music_hush();
            }
            let (boss_type, boss_heat) = if let Some(ref w) = gs.world {
                if let Some(bi) = w.active_boss_idx() {
                    let b = &w.things[bi];
                    (b.dino_type, Some(crate::combat::boss_fury(b.hp, b.max_hp, b.overheat)))
                } else {
                    (None, None)
                }
            } else {
                (None, None)
            };
            let heat = if gs.mode == GameMode::Editor {
                preview_heat(self.clock - self.ed_listen_at)
            } else if wanted == Some("boss") {
                boss_heat.unwrap_or(0.0)
            } else {
                gs.music_heat
            };

            let mut spawned = Vec::new();
            let mut track_change: Option<(&'static TrackMeta, f32)> = None;
            let mut retimes: Vec<(&'static TrackMeta, f32, usize)> = Vec::new();
            let prev_track = self.music.track;
            self.music.tick(
                self.clock,
                wanted,
                heat,
                boss_type,
                &mut |p| spawned.push(p),
                &mut |meta, spb| track_change = Some((meta, spb)),
                &mut |meta, spb, line| retimes.push((meta, spb, line)),
            );
            if let Some((meta, spb)) = track_change {
                if prev_track.is_some() && prev_track != Some(meta.id) {
                    self.fast_fade_music_voices(0.18);
                }
                self.target_music_bus_gain = 0.7 * meta.vol;
                self.target_verb_out = meta.verb;
                self.target_drive_out = meta.drive;
                self.music.echo_at = 1 - self.music.echo_at;
                let e_idx = self.music.echo_at;
                self.echo_lines[1 - e_idx].target_fb = 0.0;
                self.echo_lines[e_idx].set_delay_secs(meta.echo_steps * spb);
                self.echo_lines[e_idx].target_fb = meta.fb;
            }
            for (meta, spb, line) in retimes {
                self.echo_lines[1 - line].target_fb = 0.0;
                self.echo_lines[line].set_delay_secs(meta.echo_steps * spb);
                self.echo_lines[line].target_fb = meta.fb;
            }
            for p in spawned {
                self.spawn_voice(p);
            }
        }

        // Ambience tick
        let amb_want = gs.mode == GameMode::Play && self.sfx_enabled && !self.amb_sources.is_empty();
        if amb_want != self.amb_on {
            self.amb_on = amb_want;
            self.target_amb_bus_gain = if amb_want { 1.0 } else { 0.0 };
        }
        if self.amb_on {
            self.amb_clock += dt;
            if self.amb_clock >= 0.1 {
                let span = self.amb_clock;
                self.amb_clock = 0.0;
                if let Some(ref w) = gs.world {
                    let mut pops = Vec::new();
                    for (i, src) in self.amb_sources.iter_mut().enumerate() {
                        let h = amb_hear(&gs.player, w, src);
                        src.heard = h;
                        if let Some(bed) = self.amb_beds.get_mut(i) {
                            bed.target_gain = h.level * src.kind.vol();
                            bed.target_pan = h.pan;
                            bed.target_cut = 700.0 + 7300.0 * h.clear * h.clear;
                        }
                        trigger_amb_pops(src.kind, span, h, &mut self.rng, &mut |p| pops.push(p));
                    }
                    for p in pops {
                        self.spawn_voice(p);
                    }
                }
            }
        }
    }

    pub fn trigger_sfx(&mut self, kind: SfxKind, is_outdoor: bool) {
        if !self.sfx_enabled {
            return;
        }
        match kind {
            SfxKind::Roar | SfxKind::SpinoRoar | SfxKind::KingRoar => self.trigger_duck(0.45, 0.75),
            SfxKind::HeartContainer | SfxKind::StarContainer => self.trigger_duck(0.42, 1.25),
            SfxKind::Parry
            | SfxKind::Chomp(true)
            | SfxKind::Hurt
            | SfxKind::LavaBurn
            | SfxKind::KingStomp => self.trigger_duck(0.63, 0.22),
            SfxKind::Win | SfxKind::RankSlam(_) | SfxKind::NewBest | SfxKind::ExitOpen => {
                self.trigger_duck(0.50, 0.55)
            }
            _ => {}
        }
        let mut spawned = Vec::new();
        let mut rng_f = || self.rng.next_f32();
        play_sfx(kind, BusTarget::Sfx, is_outdoor, &mut rng_f, &mut |p| {
            spawned.push(p)
        });
        for p in spawned {
            self.spawn_voice(p);
        }
    }

    pub fn trigger_dino_sfx(
        &mut self,
        gs: &GameState,
        dino_id: u32,
        x: f32,
        y: f32,
        kind: SfxKind,
        is_outdoor: bool,
    ) {
        if !self.sfx_enabled {
            return;
        }
        let Some(ref w) = gs.world else {
            return;
        };
        let h = dino_hear(&gs.player, w, x, y);
        let slot = self
            .dino_buses
            .iter()
            .position(|b| !b.active)
            .unwrap_or_else(|| {
                self.dino_buses
                    .iter()
                    .enumerate()
                    .min_by(|a, b| a.1.until.total_cmp(&b.1.until))
                    .map(|(i, _)| i)
                    .unwrap_or(0)
            });
        let bus = &mut self.dino_buses[slot];
        let reused = bus.active;
        bus.active = true;
        bus.dino_id = dino_id;
        bus.x = x;
        bus.y = y;
        let tgt_gain = h.gain * std::f32::consts::SQRT_2;
        if reused {
            bus.target_gain = tgt_gain;
            bus.target_pan = h.pan;
            bus.target_cutoff = h.cutoff;
        } else {
            bus.gain = tgt_gain;
            bus.target_gain = tgt_gain;
            bus.pan = h.pan;
            bus.target_pan = h.pan;
            bus.cutoff = h.cutoff;
            bus.target_cutoff = h.cutoff;
            bus.lp.set(FilterType::Lowpass, h.cutoff, 0.707);
        }
        bus.until = self.clock + DINO_VOICE_LIFE;

        // Pack voice stagger & subtle pitch variation so simultaneous pack wakes sound organic
        let (stagger_key, stagger_on) = match kind {
            SfxKind::Growl(v) => (Some(v.min(7)), true),
            SfxKind::Tell(v) => (Some((v.min(7)) + 8), true),
            _ => (None, false),
        };
        let mut extra_delay = 0.0f32;
        let mut pitch_jitter = 1.0f32;
        if let (Some(k), true) = (stagger_key, stagger_on) {
            if self.clock - self.last_dino_kind_at[k] < 0.045 {
                extra_delay = 0.032 + self.rng.next_f32() * 0.024;
            }
            self.last_dino_kind_at[k] = self.clock + extra_delay as f64;
            pitch_jitter = 1.0 + (self.rng.next_f32() * 2.0 - 1.0) * 0.04;
        }

        let mut spawned = Vec::new();
        let mut rng_f = || self.rng.next_f32();
        play_sfx(
            kind,
            BusTarget::Dino(slot),
            is_outdoor,
            &mut rng_f,
            &mut |mut p| {
                if extra_delay > 0.0 {
                    p.delay += extra_delay;
                }
                if stagger_on && matches!(p.src, dsp::VoiceSource::Osc(_)) {
                    p.f0 *= pitch_jitter;
                    if p.f1 > 0.0 {
                        p.f1 *= pitch_jitter;
                    }
                }
                spawned.push(p);
            },
        );
        for p in spawned {
            self.spawn_voice(p);
        }
    }

    pub fn force_world_amb_sources(&mut self, w: &crate::world::World) {
        self.amb_sources = amb_start(w);
        self.amb_beds.clear();
        for (i, src) in self.amb_sources.iter().enumerate() {
            let off = (i * 17_321) % self.noise.len().max(1);
            self.amb_beds.push(AmbBed::new(src.kind, off));
        }
    }

    /// Render stereo interleaved f32 PCM samples into `out` (zero heap allocation).
    pub fn render_interleaved(&mut self, out: &mut [f32]) {
        let sfx_lvl_target = self.sfx_vol * self.sfx_vol;
        let mus_lvl_target = self.music_vol * self.music_vol;
        let echo_at = self.music.echo_at;

        for frame in out.chunks_exact_mut(2) {
            self.clock += 1.0 / SR_F64;
            self.sfx_lvl_smooth += (sfx_lvl_target - self.sfx_lvl_smooth) * 0.002;
            self.mus_lvl_smooth += (mus_lvl_target - self.mus_lvl_smooth) * 0.002;
            let sfx_lvl = self.sfx_lvl_smooth;
            let mus_lvl = self.mus_lvl_smooth;
            self.music_bus_gain += (self.target_music_bus_gain - self.music_bus_gain) * 0.0005;
            self.verb_out += (self.target_verb_out - self.verb_out) * 0.0005;
            self.drive_out += (self.target_drive_out - self.drive_out) * 0.0005;
            self.amb_bus_gain += (self.target_amb_bus_gain - self.amb_bus_gain) * 0.0005;

            if self.duck_timer > 0.0 {
                self.duck_timer = (self.duck_timer - 1.0 / SR_F64 as f32).max(0.0);
                if self.duck_timer == 0.0 {
                    self.duck_target = 1.0;
                }
            }
            let duck_coeff = if self.duck_target < self.duck_gain {
                0.0028 // ~8ms attack
            } else {
                0.000081 // ~280ms smooth release
            };
            self.duck_gain += (self.duck_target - self.duck_gain) * duck_coeff;

            let mut sfx_l = 0.0f32;
            let mut sfx_r = 0.0f32;
            let mut sfx_wet_l = 0.0f32;
            let mut sfx_wet_r = 0.0f32;
            let mut sfx_ech_l = 0.0f32;
            let mut sfx_ech_r = 0.0f32;
            let mut amb_l = 0.0f32;
            let mut amb_r = 0.0f32;
            let mut mus_l = 0.0f32;
            let mut mus_r = 0.0f32;
            let mut drv_l = 0.0f32;
            let mut drv_r = 0.0f32;
            let mut wet_l = 0.0f32;
            let mut wet_r = 0.0f32;
            let mut ech_l = 0.0f32;
            let mut ech_r = 0.0f32;
            let mut dino_acc = [0.0f32; MAX_DINO_BUSES];

            for v in &mut self.voices {
                if let Some(s) = v.render_sample(&self.noise, &self.roar_samples) {
                    let sl = s * v.pan_l;
                    let sr = s * v.pan_r;
                    match v.bus {
                        BusTarget::Sfx => {
                            sfx_l += sl;
                            sfx_r += sr;
                            if v.wet > 0.0 {
                                sfx_wet_l += sl * v.wet;
                                sfx_wet_r += sr * v.wet;
                            }
                            if v.echo > 0.0 {
                                sfx_ech_l += sl * v.echo;
                                sfx_ech_r += sr * v.echo;
                            }
                        }
                        BusTarget::Amb => {
                            amb_l += sl;
                            amb_r += sr;
                            if v.wet > 0.0 {
                                sfx_wet_l += sl * v.wet * self.amb_bus_gain;
                                sfx_wet_r += sr * v.wet * self.amb_bus_gain;
                            }
                        }
                        BusTarget::Music => {
                            if v.drive {
                                drv_l += sl;
                                drv_r += sr;
                            } else {
                                mus_l += sl;
                                mus_r += sr;
                            }
                            if v.wet > 0.0 {
                                wet_l += sl * v.wet;
                                wet_r += sr * v.wet;
                            }
                            if v.echo > 0.0 {
                                ech_l += sl * v.echo;
                                ech_r += sr * v.echo;
                            }
                        }
                        BusTarget::Dino(slot) => {
                            if slot < MAX_DINO_BUSES {
                                dino_acc[slot] += s;
                            }
                        }
                    }
                }
            }

            // Spatial dino buses (include subtle room send for world cohesion)
            for (slot, b) in self.dino_buses.iter_mut().enumerate() {
                if !b.active {
                    continue;
                }
                b.gain += (b.target_gain - b.gain) * 0.0008;
                b.pan += (b.target_pan - b.pan) * 0.0008;
                b.cutoff += (b.target_cutoff - b.cutoff) * 0.0008;
                if b.upd == 0 {
                    b.lp.set(FilterType::Lowpass, b.cutoff, 0.707);
                }
                b.upd = (b.upd + 1) & 31;
                let inp = dino_acc[slot];
                if inp != 0.0 || b.gain > 0.001 {
                    let filtered = b.lp.tick(inp) * b.gain;
                    let (pl, pr) = dsp::pan_gains(b.pan);
                    let dl = filtered * pl;
                    let dr = filtered * pr;
                    sfx_l += dl;
                    sfx_r += dr;
                    sfx_wet_l += dl * 0.14;
                    sfx_wet_r += dr * 0.14;
                }
            }

            // Ambience beds
            if self.amb_bus_gain > 1e-4 {
                for bed in &mut self.amb_beds {
                    let (bl, br) = bed.tick(&self.noise);
                    amb_l += bl;
                    amb_r += br;
                }
            }

            // Drive clipper
            let dl = self.drive_lp_l.tick((drv_l * 2.5).tanh()) * self.drive_out;
            let dr = self.drive_lp_r.tick((drv_r * 2.5).tanh()) * self.drive_out;
            mus_l += dl;
            mus_r += dr;

            // Dual echo lines (now also receive SFX/UI echo sends!)
            let ech_in_l = ech_l * self.music_bus_gain * self.duck_gain * mus_lvl
                + sfx_ech_l * sfx_lvl * 0.65;
            let ech_in_r = ech_r * self.music_bus_gain * self.duck_gain * mus_lvl
                + sfx_ech_r * sfx_lvl * 0.65;
            let (e0l, e0r) = self.echo_lines[0].tick(
                if echo_at == 0 { ech_in_l } else { 0.0 },
                if echo_at == 0 { ech_in_r } else { 0.0 },
            );
            let (e1l, e1r) = self.echo_lines[1].tick(
                if echo_at == 1 { ech_in_l } else { 0.0 },
                if echo_at == 1 { ech_in_r } else { 0.0 },
            );
            let echo_sum_l = e0l + e1l;
            let echo_sum_r = e0r + e1r;

            // 1-pole ~180 Hz high-pass filter on reverb send clears sub-bass drum mud
            let rev_raw_l = (wet_l * self.music_bus_gain * self.duck_gain * mus_lvl)
                + (sfx_wet_l * sfx_lvl * 0.85)
                + echo_sum_l * 0.7;
            let rev_raw_r = (wet_r * self.music_bus_gain * self.duck_gain * mus_lvl)
                + (sfx_wet_r * sfx_lvl * 0.85)
                + echo_sum_r * 0.7;
            const HP_R: f32 = 0.97468; // ~180 Hz @ 44.1 kHz
            self.rev_hp_l = HP_R * (self.rev_hp_l + rev_raw_l - self.rev_hp_in_l);
            self.rev_hp_in_l = rev_raw_l;
            self.rev_hp_r = HP_R * (self.rev_hp_r + rev_raw_r - self.rev_hp_in_r);
            self.rev_hp_in_r = rev_raw_r;
            if !self.rev_hp_l.is_finite() || self.rev_hp_l.abs() < 1e-20 { self.rev_hp_l = 0.0; }
            if !self.rev_hp_r.is_finite() || self.rev_hp_r.abs() < 1e-20 { self.rev_hp_r = 0.0; }
            if !self.rev_hp_in_l.is_finite() || self.rev_hp_in_l.abs() < 1e-20 { self.rev_hp_in_l = 0.0; }
            if !self.rev_hp_in_r.is_finite() || self.rev_hp_in_r.abs() < 1e-20 { self.rev_hp_in_r = 0.0; }

            // Shared dark reverb
            let (vl, vr) = self.reverb.tick(self.rev_hp_l, self.rev_hp_r);
            let rev_mix = self.verb_out.max(0.22);

            let mix_l = ((sfx_l + amb_l * self.amb_bus_gain) * sfx_lvl
                + mus_l * self.music_bus_gain * self.duck_gain * mus_lvl
                + echo_sum_l
                + vl * rev_mix)
                * self.master_gain;
            let mix_r = ((sfx_r + amb_r * self.amb_bus_gain) * sfx_lvl
                + mus_r * self.music_bus_gain * self.duck_gain * mus_lvl
                + echo_sum_r
                + vr * rev_mix)
                * self.master_gain;

            frame[0] = if mix_l.is_finite() { mix_l.tanh() } else { 0.0 };
            frame[1] = if mix_r.is_finite() { mix_r.tanh() } else { 0.0 };
        }
    }

    pub fn render_samples(&mut self, frames: usize) -> Vec<f32> {
        let mut out = vec![0.0f32; frames * 2];
        self.render_interleaved(&mut out);
        out
    }

    pub fn boss_type_for_check(&self) -> Option<DinoType> {
        None
    }
}
