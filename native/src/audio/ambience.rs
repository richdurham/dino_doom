use crate::audio::dsp::{BusTarget, Biquad, FilterType, VoiceParams, VoiceSource, Wave, SR};
use crate::constants::{AMB_RANGE, DRY};
use crate::math::{clamp, Rng};
use crate::world::{Player, ThingKind, World};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AmbKind {
    Lava,
    Iron,
    Mud,
    Leaves,
    Gold,
    Water,
}

impl AmbKind {
    pub const ALL: [AmbKind; 6] = [
        AmbKind::Lava,
        AmbKind::Iron,
        AmbKind::Mud,
        AmbKind::Leaves,
        AmbKind::Gold,
        AmbKind::Water,
    ];

    pub const fn name(self) -> &'static str {
        match self {
            AmbKind::Lava => "lava",
            AmbKind::Iron => "iron",
            AmbKind::Mud => "mud",
            AmbKind::Leaves => "leaves",
            AmbKind::Gold => "gold",
            AmbKind::Water => "water",
        }
    }

    pub const fn vol(self) -> f32 {
        match self {
            AmbKind::Lava => 0.3,
            AmbKind::Iron => 0.2,
            AmbKind::Mud => 0.28,
            AmbKind::Leaves => 0.055,
            AmbKind::Gold => 0.25,
            AmbKind::Water => 0.16,
        }
    }

    pub const fn pop(self) -> f32 {
        match self {
            AmbKind::Lava => 1.8,
            AmbKind::Iron => 1.2,
            AmbKind::Mud => 1.2,
            AmbKind::Leaves => 0.8,
            AmbKind::Gold => 1.0,
            AmbKind::Water => 2.0,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct AmbPoint {
    pub x: f32,
    pub y: f32,
    pub h: f32,
}

#[derive(Debug, Clone, Copy)]
pub struct AmbHear {
    pub level: f32,
    pub pan: f32,
    pub clear: f32,
}

#[derive(Debug, Clone)]
pub struct AmbSource {
    pub kind: AmbKind,
    pub pts: Option<Vec<AmbPoint>>, // None = all around (water floor)
    pub heard: AmbHear,
}

pub fn amb_start(w: &World) -> Vec<AmbSource> {
    let open = |x: isize, y: isize| -> bool {
        if x < 0 || y < 0 || x >= w.width as isize || y >= w.height as isize {
            return false;
        }
        let t = w.tiles[y as usize * w.width + x as usize];
        t == 0 || t == 6 || t == 7
    };

    let mut out = Vec::new();
    for kind in AmbKind::ALL {
        if kind == AmbKind::Water {
            if w.def.floor == "water" {
                out.push(AmbSource {
                    kind,
                    pts: None,
                    heard: AmbHear { level: 0.0, pan: 0.0, clear: 1.0 },
                });
                continue;
            }
            let mut wet = Vec::new();
            for y in 0..w.height {
                for x in 0..w.width {
                    if w.depth[y * w.width + x] != DRY && w.tiles[y * w.width + x] == 0 {
                        wet.push(AmbPoint { x: x as f32 + 0.5, y: y as f32 + 0.5, h: 0.5 });
                    }
                }
            }
            if !wet.is_empty() {
                out.push(AmbSource {
                    kind,
                    pts: Some(wet),
                    heard: AmbHear { level: 0.0, pan: 0.0, clear: 1.0 },
                });
            }
            continue;
        }

        let target_tile = match kind {
            AmbKind::Lava => 4,
            AmbKind::Iron => 11,
            AmbKind::Mud => 10,
            AmbKind::Leaves => 2,
            AmbKind::Gold => 5,
            AmbKind::Water => unreachable!(),
        };
        let mut pts = Vec::new();
        for y in 0..w.height {
            for x in 0..w.width {
                let tile = w.tiles[y * w.width + x];
                let hit = tile == target_tile || (kind == AmbKind::Leaves && (tile == 12 || tile == 13));
                if !hit {
                    continue;
                }
                let ix = x as isize;
                let iy = y as isize;
                if open(ix + 1, iy) || open(ix - 1, iy) || open(ix, iy + 1) || open(ix, iy - 1) {
                    pts.push(AmbPoint { x: x as f32 + 0.5, y: y as f32 + 0.5, h: 0.5 });
                }
            }
        }
        if kind == AmbKind::Leaves {
            for t in &w.things {
                if t.kind == ThingKind::Tree && t.alive {
                    pts.push(AmbPoint { x: t.x, y: t.y, h: 0.35 });
                }
            }
        }
        if !pts.is_empty() {
            out.push(AmbSource {
                kind,
                pts: Some(pts),
                heard: AmbHear { level: 0.0, pan: 0.0, clear: 1.0 },
            });
        }
    }
    out
}

pub fn amb_hear(p: &Player, w: &World, src: &AmbSource) -> AmbHear {
    let Some(ref pts) = src.pts else {
        return AmbHear { level: 1.0, pan: 0.0, clear: 1.0 };
    };
    let mut sum = 0.0f32;
    let mut seen = 0.0f32;
    let mut near = 0.0f32;
    let mut vx = 0.0f32;
    let mut vy = 0.0f32;
    for pt in pts {
        let nx = clamp(p.x, pt.x - pt.h, pt.x + pt.h);
        let ny = clamp(p.y, pt.y - pt.h, pt.y + pt.h);
        let dx = nx - p.x;
        let dy = ny - p.y;
        let dist = dx.hypot(dy);
        if dist >= AMB_RANGE {
            continue;
        }
        let mut wgt = 1.0 / (1.0 + dist * dist / 2.25);
        if dist < 0.8 || w.walls_clear(p.x, p.y, nx, ny) {
            seen += wgt;
        } else {
            wgt *= 0.35;
        }
        sum += wgt;
        if dist > 0.01 {
            let w2 = wgt * wgt;
            near += w2;
            vx += dx / dist * w2;
            vy += dy / dist * w2;
        }
    }
    if sum == 0.0 {
        return AmbHear { level: 0.0, pan: 0.0, clear: 1.0 };
    }
    let vl = vx.hypot(vy);
    let pl = {
        let h = p.plane_x.hypot(p.plane_y);
        if h > 0.0 { h } else { 1.0 }
    };
    let side = if vl > 1e-6 {
        (vx * p.plane_x + vy * p.plane_y) / (vl * pl)
    } else {
        0.0
    };
    let pan = clamp(side * if near > 0.0 { vl / near } else { 0.0 }, -1.0, 1.0) * 0.85;
    AmbHear {
        level: sum / (sum + 2.0),
        pan,
        clear: seen / sum,
    }
}

/// Looping bed generator for a single ambience kind (fixed zero-alloc state).
pub struct AmbBed {
    pub kind: AmbKind,
    pub gain: f32,
    pub target_gain: f32,
    pub pan: f32,
    pub target_pan: f32,
    pub lp: Biquad,
    pub target_cut: f32,
    pub cut: f32,
    b1: Biquad,
    b2: Biquad,
    noise_pos: usize,
    phase: f32,
    upd: u8,
}

impl AmbBed {
    pub fn new(kind: AmbKind, noise_offset: usize) -> Self {
        let mut lp = Biquad::default();
        lp.set(FilterType::Lowpass, 8000.0, 0.707);
        let mut b1 = Biquad::default();
        let mut b2 = Biquad::default();
        match kind {
            AmbKind::Lava => {
                b1.set(FilterType::Lowpass, 200.0, 0.7);
                b2.set(FilterType::Bandpass, 2600.0, 0.6);
            }
            AmbKind::Iron => {
                b1.set(FilterType::Lowpass, 175.0, 0.9);
                b2.set(FilterType::Bandpass, 520.0, 1.6);
            }
            AmbKind::Mud => {
                b1.set(FilterType::Lowpass, 380.0, 1.0);
                b2.set(FilterType::Lowpass, 8000.0, 0.7);
            }
            AmbKind::Leaves => {
                b1.set(FilterType::Bandpass, 2800.0, 0.5);
                b2.set(FilterType::Lowpass, 8000.0, 0.7);
            }
            AmbKind::Gold => {
                b1.set(FilterType::Lowpass, 8000.0, 0.7);
                b2.set(FilterType::Lowpass, 8000.0, 0.7);
            }
            AmbKind::Water => {
                b1.set(FilterType::Lowpass, 650.0, 0.7);
                b2.set(FilterType::Bandpass, 1400.0, 1.0);
            }
        }
        Self {
            kind,
            gain: 0.0,
            target_gain: 0.0,
            pan: 0.0,
            target_pan: 0.0,
            lp,
            target_cut: 8000.0,
            cut: 8000.0,
            b1,
            b2,
            noise_pos: noise_offset,
            phase: 0.0,
            upd: 0,
        }
    }

    #[inline]
    pub fn tick(&mut self, noise: &[f32]) -> (f32, f32) {
        self.gain += (self.target_gain - self.gain) * 0.0002;
        self.pan += (self.target_pan - self.pan) * 0.0002;
        if self.gain < 1e-4 {
            return (0.0, 0.0);
        }
        self.cut += (self.target_cut - self.cut) * 0.0005;
        if self.upd == 0 {
            self.lp.set(FilterType::Lowpass, self.cut, 0.707);
        }
        self.upd = (self.upd + 1) & 31;

        let n = noise[self.noise_pos];
        self.noise_pos += 1;
        if self.noise_pos >= noise.len() {
            self.noise_pos = 0;
        }
        self.phase += 1.0 / SR;
        let t = self.phase;

        let raw = match self.kind {
            AmbKind::Lava => {
                let swell = 0.65 + 0.35 * (std::f32::consts::TAU * 0.13 * t).sin();
                self.b1.tick(n) * swell + self.b2.tick(n) * 0.1
            }
            AmbKind::Iron => {
                // Warm muffled furnace rumble + slow piston pulse (replaces raw electric sawtooth buzz)
                let swell = 0.62 + 0.38 * (std::f32::consts::TAU * 0.32 * t).sin();
                let drone = (std::f32::consts::TAU * 55.0 * t).sin() * 0.14
                    + (std::f32::consts::TAU * 82.41 * t).sin() * 0.06;
                (self.b1.tick(n) * 0.65 + drone) * swell + self.b2.tick(n) * 0.14
            }
            AmbKind::Mud => {
                let swell = 0.4 + 0.6 * (std::f32::consts::TAU * 0.25 * t).sin();
                self.b1.tick(n) * swell
            }
            AmbKind::Leaves => {
                let swell = 0.3 + 0.7 * (std::f32::consts::TAU * 0.11 * t).sin();
                self.b1.tick(n) * swell
            }
            AmbKind::Gold => {
                // Gentle faint crystal air shimmer (intermittent chimes live in pops — no continuous ringing!)
                let swell = 0.25 + 0.75 * (std::f32::consts::TAU * 0.09 * t).sin();
                self.b1.tick(n) * 0.08 * swell
            }
            AmbKind::Water => {
                let sw1 = 0.3 + 0.7 * (std::f32::consts::TAU * 0.21 * t).sin();
                let sw2 = 0.2 + 0.8 * (std::f32::consts::TAU * 0.33 * t).sin();
                self.b1.tick(n) * sw1 + self.b2.tick(n) * 0.25 * sw2
            }
        };

        let y = self.lp.tick(raw) * self.gain;
        let (pl, pr) = crate::audio::dsp::pan_gains(self.pan);
        (y * pl, y * pr)
    }
}

pub fn trigger_amb_pops(
    kind: AmbKind,
    span: f32,
    heard: AmbHear,
    rng: &mut Rng,
    spawn: &mut dyn FnMut(VoiceParams),
) {
    let gain = heard.level * (0.5 + 0.5 * heard.clear) * kind.pop();
    let pan = heard.pan;
    let pops: &[(f32, u8)] = match kind {
        AmbKind::Lava => &[(2.2, 0), (3.0, 1), (0.2, 2)],
        AmbKind::Iron => &[(0.3, 3), (0.12, 2), (0.08, 4)],
        AmbKind::Mud => &[(0.7, 5), (0.15, 6)],
        AmbKind::Leaves => &[(0.35, 7), (0.25, 8)],
        AmbKind::Gold => &[(0.28, 9)],
        AmbKind::Water => &[(0.5, 10)],
    };
    for &(rate, id) in pops {
        if rng.next_f32() < rate * span * heard.level {
            match id {
                0 => {
                    let f = rng.range(70.0, 130.0);
                    let m = rng.range(2.0, 3.4);
                    spawn(VoiceParams { src: VoiceSource::Osc(Wave::Sine), f0: f, f1: f * m, gl_dur: 0.11, dur: 0.15, vol: 0.08 * gain, pan, bus: BusTarget::Amb, ..Default::default() });
                }
                1 => {
                    for _ in 0..(1 + rng.index(3)) {
                        let f = rng.range(2500.0, 6000.0);
                        let v = rng.range(0.02, 0.06);
                        let d = rng.range(0.0, 0.3);
                        spawn(VoiceParams { src: VoiceSource::Noise, cut0: f, ft: FilterType::Highpass, dur: 0.025, att: 0.001, vol: v * gain, delay: d, pan, bus: BusTarget::Amb, noise_offset: rng.next_f32(), ..Default::default() });
                    }
                }
                2 => spawn(VoiceParams { src: VoiceSource::Noise, cut0: 5200.0, cut1: 2600.0, ft: FilterType::Highpass, dur: 0.8, att: 0.04, hold: 0.25, vol: 0.05 * gain, pan, bus: BusTarget::Amb, noise_offset: rng.next_f32(), ..Default::default() }),
                3 => {
                    // Distant muffled forge hammer clang (warm ring instead of square pop)
                    spawn(VoiceParams { src: VoiceSource::Noise, cut0: 950.0, cut1: 420.0, q: 2.8, ft: FilterType::Bandpass, dur: 0.09, vol: 0.14 * gain, pan, bus: BusTarget::Amb, noise_offset: rng.next_f32(), ..Default::default() });
                    spawn(VoiceParams { src: VoiceSource::Osc(Wave::Triangle), f0: 210.0, f1: 145.0, gl_dur: 0.08, dur: 0.18, vol: 0.09 * gain, cut0: 760.0, pan, bus: BusTarget::Amb, smooth_release: true, ..Default::default() });
                }
                4 => spawn(VoiceParams { src: VoiceSource::Osc(Wave::Triangle), f0: 660.0, dur: 0.55, att: 0.015, vol: 0.045 * gain, cut0: 1400.0, pan, bus: BusTarget::Amb, smooth_release: true, ..Default::default() }),
                5 => {
                    spawn(VoiceParams { src: VoiceSource::Osc(Wave::Sine), f0: 55.0, f1: 150.0, gl_dur: 0.18, dur: 0.24, vol: 0.14 * gain, cut0: 600.0, pan, bus: BusTarget::Amb, ..Default::default() });
                }
                6 => {
                    let f = rng.range(80.0, 105.0);
                    for i in 0..2 {
                        spawn(VoiceParams { src: VoiceSource::Osc(Wave::Sawtooth), f0: f, dur: 0.3, att: 0.03, delay: i as f32 * 0.42, vol: 0.14 * gain, cut0: 520.0, q: 4.0, ft: FilterType::Bandpass, pan, bus: BusTarget::Amb, ..Default::default() });
                    }
                }
                7 => spawn(VoiceParams { src: VoiceSource::Noise, cut0: rng.range(2600.0, 4200.0), q: 0.7, ft: FilterType::Bandpass, dur: 0.7, att: 0.08, hold: 0.12, vol: 0.07 * gain, pan, bus: BusTarget::Amb, noise_offset: rng.next_f32(), ..Default::default() }),
                8 => {
                    // Natural pitch-swept woodland bird call (replaces 4600 Hz watch beep!)
                    let base = rng.range(1650.0, 2450.0);
                    let d0 = rng.range(0.0, 0.12);
                    spawn(VoiceParams { src: VoiceSource::Osc(Wave::Sine), f0: base, f1: base * 1.32, gl_dur: 0.08, dur: 0.11, att: 0.012, delay: d0, vol: 0.036 * gain, pan, wet: 0.25, bus: BusTarget::Amb, smooth_release: true, ..Default::default() });
                    spawn(VoiceParams { src: VoiceSource::Osc(Wave::Sine), f0: base * 1.24, f1: base * 0.92, gl_dur: 0.10, dur: 0.14, att: 0.012, delay: d0 + 0.14, vol: 0.032 * gain, pan, wet: 0.25, bus: BusTarget::Amb, smooth_release: true, ..Default::default() });
                }
                9 => {
                    // Soft shimmering temple crystal chime (pentatonic, gentle fade)
                    const GOLD_NOTES: [f32; 5] = [587.33, 659.25, 880.0, 1174.66, 1318.5];
                    let f = GOLD_NOTES[rng.index(GOLD_NOTES.len())];
                    spawn(VoiceParams { src: VoiceSource::Osc(Wave::Sine), f0: f, dur: 2.2, att: 0.03, hold: 0.15, vol: 0.038 * gain, pan, wet: 0.45, bus: BusTarget::Amb, smooth_release: true, ..Default::default() });
                }
                10 => {
                    let f = rng.range(900.0, 1500.0);
                    spawn(VoiceParams { src: VoiceSource::Osc(Wave::Sine), f0: f, f1: f * 2.2, gl_dur: 0.04, dur: 0.1, vol: 0.05 * gain, pan, bus: BusTarget::Amb, ..Default::default() });
                }
                _ => {}
            }
        }
    }
}
