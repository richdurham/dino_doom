use crate::audio::dsp::{BusTarget, FilterType, VoiceParams, VoiceSource, Wave};
use crate::events::SfxKind;
use crate::math::clamp;
use crate::world::{Player, World};

#[derive(Debug, Clone, Copy)]
pub struct DinoHear {
    pub gain: f32,
    pub pan: f32,
    pub cutoff: f32,
}

pub fn dino_hear(p: &Player, w: &World, tx: f32, ty: f32) -> DinoHear {
    let dx = tx - p.x;
    let dy = ty - p.y;
    let dist = {
        let h = dx.hypot(dy);
        if h > 1e-6 { h } else { 1e-6 }
    };
    let plane_len = {
        let h = p.plane_x.hypot(p.plane_y);
        if h > 0.0 { h } else { 1.0 }
    };
    let side = (dx * p.plane_x + dy * p.plane_y) / (dist * plane_len);
    let ahead = (dx * p.dir_x + dy * p.dir_y) / dist;
    let clear = w.walls_clear(p.x, p.y, tx, ty);
    DinoHear {
        gain: (if clear { 1.0 } else { 0.65 }) / (1.0 + dist * dist / 81.0),
        pan: clamp(side * (dist / 0.8).min(1.0), -1.0, 1.0) * 0.85,
        cutoff: (if clear { 14000.0 } else { 1400.0 })
            * if ahead < 0.0 { 1.0 + 0.75 * ahead } else { 1.0 },
    }
}

#[inline]
fn jitter(r: f32, amt: f32) -> f32 {
    1.0 + (r * 2.0 - 1.0) * amt
}

#[allow(clippy::too_many_arguments)]
pub fn tone(
    spawn: &mut dyn FnMut(VoiceParams),
    bus: BusTarget,
    f0: f32,
    f1: f32,
    dur: f32,
    wave: Wave,
    vol: f32,
    delay: f32,
) {
    spawn(VoiceParams {
        src: VoiceSource::Osc(wave),
        f0,
        f1: if f1 != 0.0 && f1 != f0 { f1.max(20.0) } else { 0.0 },
        gl_dur: dur,
        dur: dur.max(0.024),
        att: 0.004,
        vol,
        delay,
        bus,
        ..Default::default()
    });
}

#[allow(clippy::too_many_arguments)]
fn tone_fx(
    spawn: &mut dyn FnMut(VoiceParams),
    bus: BusTarget,
    wave: Wave,
    f0: f32,
    f1: f32,
    dur: f32,
    att: f32,
    vol: f32,
    delay: f32,
    cut0: f32,
    cut1: f32,
    q: f32,
    vib_rate: f32,
    vib_depth: f32,
    am_rate: f32,
    am_depth: f32,
    pan: f32,
    echo: f32,
    drive: bool,
) {
    spawn(VoiceParams {
        src: VoiceSource::Osc(wave),
        f0: f0.max(20.0),
        f1: if f1 != 0.0 && f1 != f0 { f1.max(20.0) } else { 0.0 },
        gl_dur: dur,
        dur: dur.max(0.02),
        att: att.max(0.001),
        vol,
        delay,
        cut0,
        cut1,
        cg_dur: dur,
        q,
        ft: FilterType::Lowpass,
        vib_rate,
        vib_depth,
        am_rate,
        am_depth,
        pan,
        echo,
        drive,
        bus,
        ..Default::default()
    });
}

#[allow(clippy::too_many_arguments)]
pub fn noise_hit(
    spawn: &mut dyn FnMut(VoiceParams),
    bus: BusTarget,
    dur: f32,
    vol: f32,
    freq: f32,
    delay: f32,
    ft: FilterType,
    noise_off: f32,
) {
    spawn(VoiceParams {
        src: VoiceSource::Noise,
        dur: dur.max(0.02),
        att: 0.002,
        vol,
        delay,
        cut0: freq,
        cut1: (freq * 0.35).max(80.0),
        cg_dur: dur,
        q: 1.0,
        ft,
        bus,
        noise_offset: noise_off,
        ..Default::default()
    });
}

#[allow(clippy::too_many_arguments)]
fn noise_fx(
    spawn: &mut dyn FnMut(VoiceParams),
    bus: BusTarget,
    dur: f32,
    att: f32,
    vol: f32,
    cut0: f32,
    cut1: f32,
    q: f32,
    ft: FilterType,
    delay: f32,
    pan: f32,
    noise_off: f32,
) {
    spawn(VoiceParams {
        src: VoiceSource::Noise,
        dur: dur.max(0.02),
        att: att.max(0.001),
        vol,
        delay,
        cut0: cut0.max(40.0),
        cut1: cut1.max(40.0),
        cg_dur: dur.max(0.02),
        q: q.max(0.2),
        ft,
        pan,
        bus,
        noise_offset: noise_off,
        ..Default::default()
    });
}

#[allow(clippy::too_many_arguments)]
pub fn swoosh(
    spawn: &mut dyn FnMut(VoiceParams),
    bus: BusTarget,
    f0: f32,
    f1: f32,
    f2: f32,
    dur: f32,
    vol: f32,
    q: f32,
    delay: f32,
    pan: f32,
    noise_off: f32,
) {
    let mid_d = dur * 0.4;
    spawn(VoiceParams {
        src: VoiceSource::Noise,
        dur,
        att: mid_d,
        vol,
        delay,
        cut0: f0,
        cut1: f1,
        cg_dur: mid_d,
        q,
        ft: FilterType::Bandpass,
        pan,
        bus,
        noise_offset: noise_off,
        ..Default::default()
    });
    let _ = f2;
}

/// Warm wooden marimba note (triangle body + sine fundamental + gentle lowpass).
fn marimba(
    spawn: &mut dyn FnMut(VoiceParams),
    bus: BusTarget,
    freq: f32,
    dur: f32,
    vol: f32,
    delay: f32,
    echo: f32,
) {
    let cut = (freq * 3.0).clamp(500.0, 2400.0);
    tone_fx(spawn, bus, Wave::Triangle, freq, freq, dur, 0.003, vol, delay, cut, freq * 1.1, 0.8, 0.0, 0.0, 0.0, 0.0, 0.0, echo, false);
    tone_fx(spawn, bus, Wave::Sine, freq, freq, dur * 1.1, 0.004, vol * 0.65, delay, 0.0, 0.0, 0.7, 0.0, 0.0, 0.0, 0.0, 0.0, echo * 0.6, false);
}

/// Warm hollow prehistoric brass/horn note (soft filtered saw + triangle).
fn horn(
    spawn: &mut dyn FnMut(VoiceParams),
    bus: BusTarget,
    f0: f32,
    f1: f32,
    dur: f32,
    vol: f32,
    delay: f32,
    vib_rate: f32,
    vib_depth: f32,
) {
    tone_fx(spawn, bus, Wave::Sawtooth, f0, f1, dur, 0.025, vol * 0.65, delay, f0 * 2.8, f0 * 1.6, 0.9, vib_rate, vib_depth, 0.0, 0.0, 0.0, 0.14, false);
    tone_fx(spawn, bus, Wave::Triangle, f0, f1, dur, 0.02, vol * 0.75, delay, f0 * 3.0, f0 * 1.8, 0.8, vib_rate, vib_depth, 0.0, 0.0, 0.0, 0.12, false);
}

pub fn play_sfx(
    kind: SfxKind,
    bus: BusTarget,
    is_outdoor: bool,
    rng_f32: &mut dyn FnMut() -> f32,
    spawn: &mut dyn FnMut(VoiceParams),
) {
    let mut r = || rng_f32();
    match kind {
        SfxKind::Swish(side) => {
            let s = side as f32;
            let j = jitter(r(), 0.06);
            swoosh(spawn, bus, 420.0 * j, 1400.0 * j, 360.0, 0.46, 0.22, 0.85, 0.0, s * 0.45, r());
            swoosh(spawn, bus, 140.0, 290.0, 100.0, 0.52, 0.18, 0.75, 0.04, s * 0.2, r());
            // Soft water bubble pops
            tone_fx(spawn, bus, Wave::Sine, 760.0 * j, 1120.0 * j, 0.04, 0.004, 0.028, 0.30, 0.0, 0.0, 0.7, 0.0, 0.0, 0.0, 0.0, s * 0.3, 0.0, false);
            tone_fx(spawn, bus, Wave::Sine, 620.0 * j, 920.0 * j, 0.04, 0.004, 0.024, 0.41, 0.0, 0.0, 0.7, 0.0, 0.0, 0.0, 0.0, -s * 0.2, 0.0, false);
        }
        SfxKind::Splash(going) => {
            let j = jitter(r(), 0.08);
            if going {
                noise_fx(spawn, bus, 0.44, 0.02, 0.28, 280.0 * j, 2400.0 * j, 0.85, FilterType::Bandpass, 0.0, 0.0, r());
                noise_fx(spawn, bus, 0.46, 0.05, 0.24, 120.0, 250.0, 0.8, FilterType::Lowpass, 0.02, 0.0, r());
                tone_fx(spawn, bus, Wave::Sine, 150.0 * j, 58.0, 0.24, 0.003, 0.16, 0.0, 0.0, 0.0, 0.7, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, false);
            } else {
                noise_fx(spawn, bus, 0.32, 0.04, 0.14, 780.0 * j, 1850.0 * j, 0.95, FilterType::Bandpass, 0.0, 0.0, r());
            }
        }
        SfxKind::Surge => {
            let j = jitter(r(), 0.06);
            noise_fx(spawn, bus, 0.62, 0.18, 0.26, 240.0 * j, 1750.0 * j, 0.85, FilterType::Bandpass, 0.0, 0.0, r());
            noise_fx(spawn, bus, 0.65, 0.22, 0.24, 90.0, 220.0, 0.8, FilterType::Lowpass, 0.0, 0.0, r());
        }
        // Naturalistic foley: pure swift talon air-whoosh (ZERO oscillator / laser pew!)
        SfxKind::Claw => {
            let j = jitter(r(), 0.07);
            // Warm body air rush
            noise_fx(spawn, bus, 0.14, 0.022, 0.24, 240.0 * j, 680.0 * j, 0.85, FilterType::Bandpass, 0.0, -0.25, r());
            // Crisp talon-edge air slice sweeping across stereo field
            noise_fx(spawn, bus, 0.11, 0.014, 0.26, 1350.0 * j, 3100.0 * j, 1.35, FilterType::Bandpass, 0.0, -0.35, r());
            noise_fx(spawn, bus, 0.095, 0.010, 0.20, 2400.0 * j, 950.0 * j, 1.2, FilterType::Bandpass, 0.028, 0.35, r());
            // Subtle high air-shear whisper
            noise_fx(spawn, bus, 0.055, 0.006, 0.10, 3600.0 * j, 1800.0, 0.9, FilterType::Highpass, 0.008, 0.15, r());
        }
        // Naturalistic foley: breathy inhale -> dry enamel/bone CLACK-SNAP!
        SfxKind::Bite => {
            let j = jitter(r(), 0.06);
            // 0.00–0.19s: soft breathy throat inhale + faint low chest swell (NO rising oscillator!)
            noise_fx(spawn, bus, 0.18, 0.055, 0.14, 220.0 * j, 520.0 * j, 0.95, FilterType::Bandpass, 0.0, 0.0, r());
            noise_fx(spawn, bus, 0.17, 0.06, 0.09, 180.0, 260.0, 0.8, FilterType::Lowpass, 0.0, 0.0, r());
            // 0.20s: dry bone/enamel CLACK (tight woody/ivory clicks)
            noise_fx(spawn, bus, 0.024, 0.001, 0.32, 1700.0 * j, 900.0, 3.2, FilterType::Bandpass, 0.20, -0.10, r());
            noise_fx(spawn, bus, 0.030, 0.001, 0.28, 940.0 * j, 420.0, 2.8, FilterType::Bandpass, 0.204, 0.10, r());
            noise_fx(spawn, bus, 0.018, 0.001, 0.20, 3200.0 * j, 1600.0, 2.4, FilterType::Bandpass, 0.20, 0.0, r());
            tone_fx(spawn, bus, Wave::Sine, 180.0 * j, 90.0, 0.032, 0.001, 0.14, 0.20, 0.0, 0.0, 0.7, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, false);
            // Heavy physical skull-slam thud
            tone_fx(spawn, bus, Wave::Sine, 82.0 * j, 36.0, 0.11, 0.001, 0.30, 0.20, 0.0, 0.0, 0.7, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, false);
            noise_fx(spawn, bus, 0.12, 0.002, 0.24, 290.0, 85.0, 0.9, FilterType::Lowpass, 0.20, 0.0, r());
        }
        // Naturalistic foley: visceral meaty scale/bone CRUNCH (zero coin chime!)
        SfxKind::Chomp(big) => {
            let j = jitter(r(), 0.05);
            let v = if big { 1.18 } else { 1.0 };
            // 4-tap organic crunch cluster
            noise_fx(spawn, bus, 0.026, 0.001, 0.28 * v, 2900.0 * j, 1300.0, 1.8, FilterType::Bandpass, 0.0, -0.18, r());
            noise_fx(spawn, bus, 0.032, 0.001, 0.25 * v, 2050.0 * j, 820.0, 1.8, FilterType::Bandpass, 0.022, 0.18, r());
            noise_fx(spawn, bus, 0.038, 0.001, 0.22 * v, 1300.0 * j, 520.0, 1.8, FilterType::Bandpass, 0.048, -0.10, r());
            noise_fx(spawn, bus, 0.042, 0.002, 0.18 * v, 780.0 * j, 320.0, 1.7, FilterType::Bandpass, 0.075, 0.10, r());
            // Heavy visceral body thump
            noise_fx(spawn, bus, 0.22, 0.002, 0.28 * v, 360.0, 90.0, 0.9, FilterType::Lowpass, 0.005, 0.0, r());
            tone_fx(spawn, bus, Wave::Sine, 78.0 * j, 30.0, 0.18, 0.001, 0.32 * v, 0.0, 0.0, 0.0, 0.7, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, false);
            if big {
                // Punish double-damage chomp: deeper bone-cracking snap + chest boom
                noise_fx(spawn, bus, 0.032, 0.001, 0.30, 3400.0 * j, 1200.0, 2.2, FilterType::Bandpass, 0.0, -0.25, r());
                noise_fx(spawn, bus, 0.040, 0.001, 0.28, 1550.0 * j, 480.0, 2.2, FilterType::Bandpass, 0.015, 0.25, r());
                noise_fx(spawn, bus, 0.26, 0.002, 0.24, 520.0, 110.0, 1.0, FilterType::Lowpass, 0.01, 0.0, r());
                tone_fx(spawn, bus, Wave::Sine, 60.0, 24.0, 0.32, 0.002, 0.32, 0.005, 0.0, 0.0, 0.7, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, false);
            }
        }
        // Naturalistic foley: claw raking scaly hide (zero zap!)
        SfxKind::Hit => {
            let j = jitter(r(), 0.07);
            noise_fx(spawn, bus, 0.052, 0.001, 0.28, 1350.0 * j, 580.0, 1.5, FilterType::Bandpass, 0.0, 0.0, r());
            noise_fx(spawn, bus, 0.068, 0.002, 0.20, 2700.0 * j, 1100.0, 1.4, FilterType::Bandpass, 0.006, 0.0, r());
            noise_fx(spawn, bus, 0.095, 0.002, 0.22, 320.0, 110.0, 0.9, FilterType::Lowpass, 0.0, 0.0, r());
            tone_fx(spawn, bus, Wave::Sine, 96.0 * j, 42.0, 0.085, 0.001, 0.24, 0.0, 0.0, 0.0, 0.7, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, false);
        }
        // Crisp dry shell/horn deflect clank (armored Trike front & Borealosuchus scales)
        SfxKind::Armor => {
            let j = jitter(r(), 0.06);
            noise_fx(spawn, bus, 0.032, 0.001, 0.28, 2400.0 * j, 1400.0, 4.2, FilterType::Bandpass, 0.0, -0.1, r());
            noise_fx(spawn, bus, 0.044, 0.001, 0.24, 1350.0 * j, 760.0, 3.8, FilterType::Bandpass, 0.004, 0.1, r());
            tone_fx(spawn, bus, Wave::Sine, 420.0 * j, 280.0, 0.052, 0.001, 0.22, 0.0, 0.0, 0.0, 0.7, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, false);
            tone_fx(spawn, bus, Wave::Triangle, 860.0 * j, 620.0, 0.042, 0.001, 0.10, 0.002, 1800.0, 900.0, 1.2, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, false);
        }
        // Organic breathy animal warning rasp
        SfxKind::Tell(v) => {
            let j = jitter(r(), 0.06);
            let b = [230.0, 135.0, 380.0, 105.0][v.min(3)] * j;
            let cut = [820.0, 460.0, 1150.0, 380.0][v.min(3)] * j;
            let am = [32.0, 24.0, 36.0, 22.0][v.min(3)];
            tone_fx(spawn, bus, Wave::Sawtooth, b * 0.75, b * 1.25, 0.22, 0.018, 0.11, 0.0, cut * 0.7, cut, 1.6, 9.0, 10.0, am, 0.40, 0.0, 0.0, false);
            noise_fx(spawn, bus, 0.21, 0.025, 0.16, cut * 0.85, cut * 1.25, 1.5, FilterType::Bandpass, 0.0, 0.0, r());
        }
        // Quick breathy raptor/ptero leap bark + rush of air
        SfxKind::Pounce => {
            let j = jitter(r(), 0.06);
            noise_fx(spawn, bus, 0.16, 0.012, 0.18, 600.0 * j, 2200.0 * j, 1.2, FilterType::Bandpass, 0.0, 0.0, r());
            tone_fx(spawn, bus, Wave::Sawtooth, 310.0 * j, 620.0 * j, 0.14, 0.01, 0.10, 0.0, 720.0, 1300.0, 1.6, 12.0, 14.0, 32.0, 0.35, 0.0, 0.0, false);
        }
        // Sharp dry horn/bone clash + one clean warm confirmation ring
        SfxKind::Parry => {
            noise_fx(spawn, bus, 0.038, 0.001, 0.28, 2900.0, 1200.0, 3.6, FilterType::Bandpass, 0.0, -0.15, r());
            noise_fx(spawn, bus, 0.052, 0.001, 0.24, 1650.0, 680.0, 3.0, FilterType::Bandpass, 0.005, 0.15, r());
            tone_fx(spawn, bus, Wave::Sine, 105.0, 46.0, 0.09, 0.001, 0.22, 0.0, 0.0, 0.0, 0.7, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, false);
            tone_fx(spawn, bus, Wave::Triangle, 1174.66, 1174.66, 0.13, 0.003, 0.09, 0.02, 2200.0, 1000.0, 0.8, 0.0, 0.0, 0.0, 0.0, 0.0, 0.20, false);
            tone_fx(spawn, bus, Wave::Sine, 1760.0, 1760.0, 0.14, 0.003, 0.06, 0.02, 0.0, 0.0, 0.7, 0.0, 0.0, 0.0, 0.0, 0.0, 0.20, false);
        }
        // Dusty poof + quick fleeing footstep scurry + warm wooden marimba confirm
        SfxKind::Scare => {
            noise_fx(spawn, bus, 0.15, 0.02, 0.22, 420.0, 1150.0, 1.1, FilterType::Bandpass, 0.0, 0.0, r());
            for (i, &d) in [0.09f32, 0.16, 0.23].iter().enumerate() {
                let g = 0.12 - i as f32 * 0.03;
                noise_fx(spawn, bus, 0.045, 0.004, g, 280.0, 120.0, 1.0, FilterType::Lowpass, d, (i as f32 - 1.0) * 0.22, r());
            }
            marimba(spawn, bus, 523.25, 0.10, 0.11, 0.04, 0.08);
            marimba(spawn, bus, 783.99, 0.16, 0.12, 0.11, 0.12);
        }
        // Heavy body slam + short breathy guttural T. rex grunt
        SfxKind::Hurt => {
            let j = jitter(r(), 0.06);
            tone_fx(spawn, bus, Wave::Sine, 92.0 * j, 34.0, 0.16, 0.002, 0.28, 0.0, 0.0, 0.0, 0.7, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, false);
            noise_fx(spawn, bus, 0.16, 0.002, 0.22, 380.0, 110.0, 0.9, FilterType::Lowpass, 0.0, 0.0, r());
            tone_fx(spawn, bus, Wave::Sawtooth, 140.0 * j, 76.0, 0.19, 0.014, 0.16, 0.01, 460.0, 160.0, 1.5, 0.0, 0.0, 28.0, 0.45, 0.0, 0.0, false);
        }
        // Warm wooden marimba pickup plink + subtle woody tap
        SfxKind::Pick => {
            noise_fx(spawn, bus, 0.014, 0.001, 0.10, 2200.0, 1200.0, 2.8, FilterType::Bandpass, 0.0, 0.0, r());
            marimba(spawn, bus, 587.33, 0.11, 0.14, 0.0, 0.12);
            marimba(spawn, bus, 880.0, 0.18, 0.15, 0.065, 0.18);
        }
        // Warm marimba + horn treasure arpeggio
        SfxKind::Big => {
            let notes = [523.25f32, 659.25, 783.99, 1046.5];
            for (i, &f) in notes.iter().enumerate() {
                let d = i as f32 * 0.085;
                let last = i == notes.len() - 1;
                marimba(spawn, bus, f, if last { 0.30 } else { 0.13 }, 0.14, d, if last { 0.22 } else { 0.14 });
            }
            horn(spawn, bus, 261.63, 261.63, 0.38, 0.10, 0.22, 5.0, 3.0);
        }
        SfxKind::Door => {
            if is_outdoor {
                noise_fx(spawn, bus, 0.30, 0.02, 0.22, 1450.0, 560.0, 1.2, FilterType::Bandpass, 0.0, 0.0, r());
                tone_fx(spawn, bus, Wave::Triangle, 145.0, 78.0, 0.15, 0.003, 0.12, 0.0, 500.0, 180.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, false);
            } else {
                noise_fx(spawn, bus, 0.46, 0.03, 0.22, 320.0, 130.0, 0.9, FilterType::Lowpass, 0.0, 0.0, r());
                noise_fx(spawn, bus, 0.12, 0.002, 0.12, 1650.0, 560.0, 1.5, FilterType::Bandpass, 0.02, 0.0, r());
                tone_fx(spawn, bus, Wave::Sawtooth, 88.0, 62.0, 0.38, 0.015, 0.08, 0.0, 340.0, 140.0, 1.1, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, false);
            }
        }
        // Centered on the real embedded MP3 dinosaur roar
        SfxKind::Roar => {
            spawn(VoiceParams {
                src: VoiceSource::RoarSample,
                dur: 2.2,
                vol: 0.90,
                sample_rate_mult: 1.0,
                bus,
                ..Default::default()
            });
            tone_fx(spawn, bus, Wave::Sine, 76.0, 30.0, 0.65, 0.015, 0.20, 0.0, 0.0, 0.0, 0.7, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, false);
            noise_fx(spawn, bus, 0.50, 0.025, 0.18, 480.0, 170.0, 0.85, FilterType::Lowpass, 0.0, 0.0, r());
        }
        SfxKind::Inhale(ms) => {
            let dur = (ms as f32 / 1000.0).max(0.1);
            noise_fx(spawn, bus, dur, dur * 0.35, 0.16, 180.0, 460.0, 0.9, FilterType::Lowpass, 0.0, 0.0, r());
            for i in 0..6 {
                let fi = i as f32;
                noise_fx(spawn, bus, 0.26, 0.04, 0.05 + fi * 0.028, 420.0 + fi * 380.0, 820.0 + fi * 360.0, 1.2, FilterType::Bandpass, fi * dur / 6.0, 0.0, r());
            }
        }
        // Robo-Spinosaurus keeps a mechanical metallic resonance (it's a robot dino!)
        SfxKind::SpinoRoar => {
            spawn(VoiceParams {
                src: VoiceSource::RoarSample,
                dur: 3.0,
                vol: 0.80,
                sample_rate_mult: 0.72,
                bus,
                ..Default::default()
            });
            tone_fx(spawn, bus, Wave::Square, 108.0, 38.0, 0.85, 0.015, 0.12, 0.0, 820.0, 200.0, 1.8, 0.0, 0.0, 42.0, 0.55, 0.0, 0.0, false);
            tone_fx(spawn, bus, Wave::Sawtooth, 111.0, 40.0, 0.85, 0.015, 0.11, 0.0, 980.0, 220.0, 1.6, 0.0, 0.0, 38.0, 0.45, 0.0, 0.0, true);
            noise_fx(spawn, bus, 0.65, 0.02, 0.18, 480.0, 160.0, 0.9, FilterType::Lowpass, 0.0, 0.0, r());
        }
        SfxKind::Flame(ms) => {
            let dur = (ms as f32 / 1000.0).max(0.1);
            noise_fx(spawn, bus, dur, 0.03, 0.28, 1200.0, 400.0, 1.0, FilterType::Lowpass, 0.0, 0.0, r());
            noise_fx(spawn, bus, dur * 0.9, 0.04, 0.14, 2600.0, 1300.0, 1.3, FilterType::Bandpass, 0.05, 0.0, r());
            noise_fx(spawn, bus, dur, 0.02, 0.14, 180.0, 95.0, 0.8, FilterType::Lowpass, 0.0, 0.0, r());
        }
        SfxKind::Charge => {
            tone_fx(spawn, bus, Wave::Triangle, 180.0, 960.0, 0.56, 0.02, 0.10, 0.0, 900.0, 2600.0, 1.4, 10.0, 6.0, 0.0, 0.0, 0.0, 0.0, false);
            noise_fx(spawn, bus, 0.52, 0.18, 0.12, 420.0, 1900.0, 1.6, FilterType::Bandpass, 0.0, 0.0, r());
        }
        SfxKind::Cannon => {
            for d in [0.0f32, 0.07f32] {
                noise_fx(spawn, bus, 0.50, 0.002, 0.36, 680.0, 130.0, 0.9, FilterType::Lowpass, d, 0.0, r());
                tone_fx(spawn, bus, Wave::Sine, 122.0, 28.0, 0.44, 0.002, 0.34, d, 0.0, 0.0, 0.7, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, false);
                noise_fx(spawn, bus, 0.11, 0.001, 0.22, 2900.0, 820.0, 1.2, FilterType::Highpass, d, 0.0, r());
            }
        }
        // Organic breathy chest growl
        SfxKind::Growl(v) => {
            let j = jitter(r(), 0.06);
            let b = [165.0, 125.0, 270.0, 98.0][v.min(3)] * j;
            let cut = [520.0, 410.0, 840.0, 340.0][v.min(3)] * j;
            let am = [30.0, 24.0, 36.0, 22.0][v.min(3)];
            tone_fx(spawn, bus, Wave::Sawtooth, b, b * 0.65, 0.25, 0.015, 0.15, 0.0, cut, cut * 0.5, 1.6, 7.0, 8.0, am, 0.42, 0.0, 0.0, false);
            noise_fx(spawn, bus, 0.24, 0.02, 0.13, cut * 0.9, cut * 0.45, 1.4, FilterType::Bandpass, 0.0, 0.0, r());
        }
        // Dull organic whiff thud
        SfxKind::Bonk => {
            let j = jitter(r(), 0.08);
            noise_fx(spawn, bus, 0.075, 0.002, 0.16, 310.0 * j, 130.0, 1.0, FilterType::Lowpass, 0.0, 0.0, r());
            tone_fx(spawn, bus, Wave::Sine, 105.0 * j, 58.0, 0.055, 0.002, 0.12, 0.0, 0.0, 0.0, 0.7, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, false);
        }
        // Warm muted low horn descending sigh
        SfxKind::Lose => {
            horn(spawn, bus, 330.0, 318.0, 0.22, 0.18, 0.0, 0.0, 0.0);
            horn(spawn, bus, 261.63, 252.0, 0.22, 0.18, 0.20, 0.0, 0.0);
            horn(spawn, bus, 174.61, 148.0, 0.52, 0.20, 0.40, 5.5, 5.0);
        }
        // Tribal tom pickup + warm prehistoric horn/marimba fanfare
        SfxKind::Win => {
            tone_fx(spawn, bus, Wave::Sine, 120.0, 62.0, 0.14, 0.002, 0.26, 0.0, 0.0, 0.0, 0.7, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, false);
            tone_fx(spawn, bus, Wave::Sine, 150.0, 74.0, 0.14, 0.002, 0.24, 0.10, 0.0, 0.0, 0.7, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, false);
            let notes = [392.0f32, 523.25, 659.25, 783.99];
            for (i, &f) in notes.iter().enumerate() {
                let d = 0.18 + i as f32 * 0.11;
                let last = i == notes.len() - 1;
                marimba(spawn, bus, f, if last { 0.34 } else { 0.15 }, 0.14, d, 0.18);
            }
            horn(spawn, bus, 261.63, 261.63, 0.42, 0.14, 0.48, 5.0, 3.0);
        }
        // Crisp wooden stone/abacus click + soft marimba pip
        SfxKind::TallyTick(step) => {
            let s = step.min(15) as f32;
            noise_fx(spawn, bus, 0.018, 0.001, 0.13, 1900.0 + s * 70.0, 1200.0 + s * 40.0, 3.5, FilterType::Bandpass, 0.0, 0.0, r());
            marimba(spawn, bus, 440.0 + s * 28.0, 0.036, 0.08, 0.0, 0.0);
        }
        // Warm 2-note marimba lock (pos) or hollow wood-block drop (neg)
        SfxKind::TallyRow(positive) => {
            if positive {
                noise_fx(spawn, bus, 0.016, 0.001, 0.11, 2100.0, 1100.0, 3.0, FilterType::Bandpass, 0.0, 0.0, r());
                marimba(spawn, bus, 659.25, 0.10, 0.13, 0.0, 0.12);
                marimba(spawn, bus, 987.77, 0.16, 0.14, 0.055, 0.16);
            } else {
                noise_fx(spawn, bus, 0.028, 0.001, 0.16, 680.0, 320.0, 2.6, FilterType::Bandpass, 0.0, 0.0, r());
                marimba(spawn, bus, 246.94, 0.12, 0.14, 0.0, 0.0);
                marimba(spawn, bus, 185.0, 0.16, 0.14, 0.055, 0.0);
            }
        }
        // Deep tribal drum / stone stamp + warm prehistoric horn/marimba fanfare
        SfxKind::RankSlam(grade) => {
            tone_fx(spawn, bus, Wave::Sine, 95.0, 38.0, 0.22, 0.002, 0.34, 0.0, 0.0, 0.0, 0.7, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, false);
            noise_fx(spawn, bus, 0.075, 0.001, 0.24, 980.0, 320.0, 1.4, FilterType::Bandpass, 0.0, 0.0, r());
            match grade {
                0 => {
                    let notes = [523.25f32, 659.25, 783.99, 987.77, 1046.5];
                    for (i, &f) in notes.iter().enumerate() {
                        let d = 0.06 + i as f32 * 0.065;
                        marimba(spawn, bus, f, if i == notes.len() - 1 { 0.36 } else { 0.14 }, 0.13, d, 0.18);
                    }
                    horn(spawn, bus, 261.63, 261.63, 0.42, 0.13, 0.14, 5.0, 3.0);
                }
                1 => {
                    for (i, &f) in [523.25f32, 659.25, 783.99, 1046.5].iter().enumerate() {
                        marimba(spawn, bus, f, if i == 3 { 0.30 } else { 0.13 }, 0.13, 0.06 + i as f32 * 0.075, 0.16);
                    }
                }
                2 => {
                    for (i, &f) in [392.0f32, 493.88, 587.33].iter().enumerate() {
                        marimba(spawn, bus, f, 0.16, 0.13, 0.06 + i as f32 * 0.08, 0.12);
                    }
                }
                3 => {
                    marimba(spawn, bus, 349.23, 0.15, 0.14, 0.06, 0.08);
                    marimba(spawn, bus, 440.0, 0.22, 0.14, 0.15, 0.12);
                }
                _ => {
                    horn(spawn, bus, 233.08, 196.0, 0.22, 0.18, 0.06, 0.0, 0.0);
                    horn(spawn, bus, 185.0, 146.83, 0.34, 0.18, 0.28, 5.5, 5.0);
                }
            }
        }
        // Warm sparkling kalimba/marimba 4-note shimmer
        SfxKind::NewBest => {
            for (i, &f) in [783.99f32, 987.77, 1174.66, 1567.98].iter().enumerate() {
                marimba(spawn, bus, f, if i == 3 { 0.32 } else { 0.12 }, 0.12, i as f32 * 0.06, 0.22);
            }
        }
        // Prehistoric UI SFX: hollow woodblock/bone knock + warm marimba taps
        SfxKind::UiMove => {
            noise_fx(spawn, bus, 0.018, 0.001, 0.16, 1700.0, 1050.0, 3.2, FilterType::Bandpass, 0.0, 0.0, r());
            marimba(spawn, bus, 560.0, 0.048, 0.16, 0.0, 0.0);
        }
        SfxKind::UiConfirm => {
            tone_fx(spawn, bus, Wave::Sine, 150.0, 72.0, 0.08, 0.002, 0.22, 0.0, 0.0, 0.0, 0.7, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, false);
            noise_fx(spawn, bus, 0.022, 0.001, 0.15, 1900.0, 980.0, 2.8, FilterType::Bandpass, 0.0, 0.0, r());
            marimba(spawn, bus, 587.33, 0.09, 0.18, 0.0, 0.08);
            marimba(spawn, bus, 880.0, 0.14, 0.18, 0.048, 0.12);
        }
        SfxKind::UiBack => {
            tone_fx(spawn, bus, Wave::Sine, 115.0, 60.0, 0.09, 0.002, 0.18, 0.0, 0.0, 0.0, 0.7, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, false);
            noise_fx(spawn, bus, 0.022, 0.001, 0.13, 1200.0, 640.0, 2.6, FilterType::Bandpass, 0.0, 0.0, r());
            marimba(spawn, bus, 440.0, 0.09, 0.16, 0.0, 0.06);
            marimba(spawn, bus, 329.63, 0.13, 0.16, 0.048, 0.08);
        }
    }
}
