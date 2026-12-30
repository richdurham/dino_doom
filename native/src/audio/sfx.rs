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

/// Slice into the real recorded dinosaur roar with optional pitch-bend glide,
/// biquad vocal-tract shaping, amplitude modulation, and click-free raised-cosine envelope.
#[allow(clippy::too_many_arguments)]
fn roar_slice(
    spawn: &mut dyn FnMut(VoiceParams),
    bus: BusTarget,
    rate: f32,
    glide_ratio: f32,
    offset_s: f32,
    dur: f32,
    att: f32,
    hold: f32,
    vol: f32,
    delay: f32,
    cut0: f32,
    cut1: f32,
    q: f32,
    ft: FilterType,
    am_rate: f32,
    am_depth: f32,
    wet: f32,
    echo: f32,
    drive: bool,
) {
    spawn(VoiceParams {
        src: VoiceSource::RoarSample,
        sample_rate_mult: rate.max(0.2),
        f0: 100.0,
        f1: if (glide_ratio - 1.0).abs() > 0.01 { 100.0 * glide_ratio.clamp(0.25, 3.0) } else { 0.0 },
        gl_dur: dur.max(0.03),
        noise_offset: offset_s.clamp(0.0, 1.35),
        dur: dur.max(0.03),
        att: att.max(0.004),
        hold: hold.max(0.0),
        vol,
        delay,
        cut0: cut0.max(0.0),
        cut1: cut1.max(0.0),
        cg_dur: dur.max(0.03),
        q: q.max(0.2),
        ft,
        am_rate,
        am_depth: am_depth.clamp(0.0, 0.9),
        wet,
        echo,
        drive,
        bus,
        smooth_release: true,
        ..Default::default()
    });
}

/// Warm wooden marimba note (triangle body + sine fundamental + gentle lowpass + room send).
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
    spawn(VoiceParams {
        src: VoiceSource::Osc(Wave::Triangle),
        f0: freq.max(20.0),
        dur: dur.max(0.02),
        att: 0.003,
        vol,
        delay,
        cut0: cut,
        cut1: (freq * 1.1).max(80.0),
        cg_dur: dur.max(0.02),
        q: 0.8,
        ft: FilterType::Lowpass,
        echo,
        wet: (echo * 0.55).max(0.08),
        bus,
        ..Default::default()
    });
    spawn(VoiceParams {
        src: VoiceSource::Osc(Wave::Sine),
        f0: freq.max(20.0),
        dur: (dur * 1.1).max(0.02),
        att: 0.004,
        vol: vol * 0.65,
        delay,
        echo: echo * 0.6,
        wet: (echo * 0.4).max(0.06),
        bus,
        ..Default::default()
    });
}

/// Warm hollow prehistoric brass/horn note (soft filtered saw + triangle).
/// `vib_depth` is fractional (e.g. 0.008 = 0.8% vibrato).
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
    let vd = vib_depth.clamp(0.0, 0.06);
    spawn(VoiceParams {
        src: VoiceSource::Osc(Wave::Sawtooth),
        f0: f0.max(20.0),
        f1: if f1 != 0.0 && f1 != f0 { f1.max(20.0) } else { 0.0 },
        gl_dur: dur,
        dur: dur.max(0.03),
        att: 0.025,
        hold: dur * 0.45,
        vol: vol * 0.65,
        delay,
        cut0: (f0 * 2.8).max(160.0),
        cut1: (f0 * 1.6).max(120.0),
        cg_dur: dur,
        q: 0.9,
        ft: FilterType::Lowpass,
        vib_rate,
        vib_depth: vd,
        echo: 0.14,
        wet: 0.18,
        bus,
        smooth_release: true,
        ..Default::default()
    });
    spawn(VoiceParams {
        src: VoiceSource::Osc(Wave::Triangle),
        f0: f0.max(20.0),
        f1: if f1 != 0.0 && f1 != f0 { f1.max(20.0) } else { 0.0 },
        gl_dur: dur,
        dur: dur.max(0.03),
        att: 0.02,
        hold: dur * 0.45,
        vol: vol * 0.75,
        delay,
        cut0: (f0 * 3.0).max(160.0),
        cut1: (f0 * 1.8).max(120.0),
        cg_dur: dur,
        q: 0.8,
        ft: FilterType::Lowpass,
        vib_rate,
        vib_depth: vd,
        echo: 0.12,
        wet: 0.15,
        bus,
        smooth_release: true,
        ..Default::default()
    });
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
        // Subtle terrain-aware footsteps (low-mix, panned left/right per stride)
        SfxKind::Step(surface, side) => {
            let s = side as f32 * 0.12;
            let j = jitter(r(), 0.09);
            match surface {
                1 => {
                    // Shallow water wading splash
                    noise_fx(spawn, bus, 0.11, 0.012, 0.085, 820.0 * j, 1950.0 * j, 1.0, FilterType::Bandpass, 0.0, s, r());
                    tone_fx(spawn, bus, Wave::Sine, 145.0 * j, 75.0, 0.055, 0.002, 0.055, 0.0, 0.0, 0.0, 0.7, 0.0, 0.0, 0.0, 0.0, s, 0.0, false);
                }
                2 => {
                    // Volcanic ash / basalt crunch
                    noise_fx(spawn, bus, 0.075, 0.004, 0.075, 1100.0 * j, 480.0 * j, 1.2, FilterType::Bandpass, 0.0, s, r());
                    tone_fx(spawn, bus, Wave::Sine, 92.0 * j, 48.0, 0.055, 0.002, 0.065, 0.0, 0.0, 0.0, 0.7, 0.0, 0.0, 0.0, 0.0, s, 0.0, false);
                }
                3 => {
                    // Temple stone/tile crisp tap
                    noise_fx(spawn, bus, 0.036, 0.001, 0.070, 1450.0 * j, 620.0 * j, 2.2, FilterType::Bandpass, 0.0, s, r());
                    tone_fx(spawn, bus, Wave::Sine, 128.0 * j, 62.0, 0.05, 0.002, 0.062, 0.0, 0.0, 0.0, 0.7, 0.0, 0.0, 0.0, 0.0, s, 0.05, false);
                }
                4 => {
                    // Iron forge metal plate step
                    noise_fx(spawn, bus, 0.052, 0.001, 0.075, 920.0 * j, 360.0 * j, 2.6, FilterType::Bandpass, 0.0, s, r());
                    tone_fx(spawn, bus, Wave::Triangle, 165.0 * j, 115.0 * j, 0.065, 0.001, 0.065, 0.0, 520.0, 220.0, 1.8, 0.0, 0.0, 0.0, 0.0, s, 0.06, false);
                }
                5 => {
                    // Warm hollow wooden floorboard knock
                    noise_fx(spawn, bus, 0.042, 0.002, 0.068, 680.0 * j, 290.0 * j, 1.9, FilterType::Bandpass, 0.0, s, r());
                    tone_fx(spawn, bus, Wave::Triangle, 185.0 * j, 108.0 * j, 0.048, 0.002, 0.062, 0.0, 0.0, 0.0, 0.7, 0.0, 0.0, 0.0, 0.0, s, 0.03, false);
                }
                6 => {
                    // Damp earthy mud squelch
                    noise_fx(spawn, bus, 0.095, 0.014, 0.072, 420.0 * j, 960.0 * j, 1.25, FilterType::Bandpass, 0.0, s, r());
                    tone_fx(spawn, bus, Wave::Sine, 95.0 * j, 52.0 * j, 0.062, 0.004, 0.058, 0.0, 0.0, 0.0, 0.7, 0.0, 0.0, 0.0, 0.0, s, 0.0, false);
                }
                _ => {
                    // Soft grass / turf thud + faint brush
                    noise_fx(spawn, bus, 0.065, 0.008, 0.052, 520.0 * j, 220.0 * j, 0.9, FilterType::Lowpass, 0.0, s, r());
                    tone_fx(spawn, bus, Wave::Sine, 84.0 * j, 46.0, 0.052, 0.003, 0.058, 0.0, 0.0, 0.0, 0.7, 0.0, 0.0, 0.0, 0.0, s, 0.0, false);
                }
            }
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
        // Species-distinct organic parry telegraphs (voice 0..=7)
        // Each species has unmistakable vocal anatomy + syllable rhythm.
        SfxKind::Tell(v) => {
            let j = jitter(r(), 0.05);
            match v.min(7) {
                0 => {
                    // Raptor: crisp double-syllable yip-YIP!
                    noise_fx(spawn, bus, 0.022, 0.001, 0.16, 2200.0 * j, 1100.0 * j, 3.0, FilterType::Bandpass, 0.0, 0.0, r());
                    roar_slice(spawn, bus, 2.30 * j, 1.28, 0.12, 0.095, 0.006, 0.03, 0.28, 0.0, 1550.0 * j, 2500.0 * j, 1.5, FilterType::Bandpass, 0.0, 0.0, 0.08, 0.0, false);
                    roar_slice(spawn, bus, 2.45 * j, 1.32, 0.30, 0.115, 0.006, 0.04, 0.34, 0.095, 1650.0 * j, 2800.0 * j, 1.5, FilterType::Bandpass, 0.0, 0.0, 0.10, 0.0, false);
                }
                1 => {
                    // Triceratops: sharp forceful double-puff nostril flare (pure breath/snort!)
                    noise_fx(spawn, bus, 0.095, 0.008, 0.28, 560.0 * j, 290.0 * j, 1.7, FilterType::Bandpass, 0.0, 0.0, r());
                    noise_fx(spawn, bus, 0.085, 0.006, 0.18, 1500.0 * j, 760.0 * j, 1.5, FilterType::Bandpass, 0.0, 0.0, r());
                    noise_fx(spawn, bus, 0.12, 0.010, 0.32, 500.0 * j, 250.0 * j, 1.6, FilterType::Bandpass, 0.10, 0.0, r());
                    noise_fx(spawn, bus, 0.10, 0.008, 0.20, 1380.0 * j, 680.0 * j, 1.4, FilterType::Bandpass, 0.10, 0.0, r());
                }
                2 => {
                    // Pterosaur: razor-sharp diving hawk/pterodactyl SCREE!
                    roar_slice(spawn, bus, 3.20 * j, 0.78, 0.18, 0.22, 0.008, 0.08, 0.28, 0.0, 2600.0 * j, 1500.0 * j, 1.7, FilterType::Bandpass, 30.0, 0.30, 0.18, 0.08, false);
                    tone_fx(spawn, bus, Wave::Sine, 2350.0 * j, 1600.0 * j, 0.18, 0.010, 0.048, 0.0, 0.0, 0.0, 0.7, 14.0, 0.032, 26.0, 0.25, 0.0, 0.12, false);
                    noise_fx(spawn, bus, 0.16, 0.012, 0.12, 3200.0 * j, 1900.0 * j, 1.1, FilterType::Highpass, 0.0, 0.0, r());
                }
                3 => {
                    // Carnotaurus: explosive bull-predator chest BARK!
                    tone_fx(spawn, bus, Wave::Sine, 84.0 * j, 38.0 * j, 0.18, 0.006, 0.22, 0.0, 0.0, 0.0, 0.7, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, false);
                    roar_slice(spawn, bus, 1.08 * j, 0.80, 0.28, 0.24, 0.008, 0.09, 0.36, 0.0, 480.0 * j, 220.0 * j, 1.25, FilterType::Bandpass, 0.0, 0.0, 0.14, 0.0, false);
                    noise_fx(spawn, bus, 0.19, 0.012, 0.16, 620.0 * j, 260.0 * j, 1.2, FilterType::Lowpass, 0.0, 0.0, r());
                }
                4 => {
                    // Borealosuchus: coiled sharp crocodile TSSSS-K! hiss + jaw click
                    noise_fx(spawn, bus, 0.24, 0.010, 0.24, 2600.0 * j, 1500.0 * j, 1.4, FilterType::Bandpass, 0.0, 0.0, r());
                    noise_fx(spawn, bus, 0.22, 0.010, 0.18, 4400.0 * j, 2400.0 * j, 1.3, FilterType::Bandpass, 0.0, 0.0, r());
                    roar_slice(spawn, bus, 0.58 * j, 0.86, 0.80, 0.22, 0.010, 0.08, 0.26, 0.01, 290.0 * j, 150.0 * j, 1.2, FilterType::Lowpass, 16.0, 0.52, 0.08, 0.0, false);
                    noise_fx(spawn, bus, 0.025, 0.001, 0.22, 1650.0 * j, 780.0 * j, 3.0, FilterType::Bandpass, 0.18, 0.0, r());
                }
                5 => {
                    // Mosasaurus: deep underwater WHOOOMP surge + bubble pop
                    roar_slice(spawn, bus, 0.50 * j, 0.78, 0.45, 0.30, 0.022, 0.10, 0.36, 0.0, 290.0 * j, 130.0 * j, 1.1, FilterType::Lowpass, 0.0, 0.0, 0.26, 0.12, false);
                    tone_fx(spawn, bus, Wave::Sine, 108.0 * j, 52.0 * j, 0.28, 0.018, 0.18, 0.0, 0.0, 0.0, 0.7, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, false);
                    tone_fx(spawn, bus, Wave::Sine, 460.0 * j, 980.0 * j, 0.05, 0.004, 0.06, 0.08, 0.0, 0.0, 0.7, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, false);
                    tone_fx(spawn, bus, Wave::Sine, 580.0 * j, 1220.0 * j, 0.05, 0.004, 0.055, 0.15, 0.0, 0.0, 0.7, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, false);
                }
                6 => {
                    // Bone King: dry jaw-clack double tap + cavernous ancient bark
                    noise_fx(spawn, bus, 0.024, 0.001, 0.26, 1520.0 * j, 760.0 * j, 3.8, FilterType::Bandpass, 0.0, -0.08, r());
                    noise_fx(spawn, bus, 0.024, 0.001, 0.24, 1880.0 * j, 920.0 * j, 3.8, FilterType::Bandpass, 0.055, 0.08, r());
                    roar_slice(spawn, bus, 0.68 * j, 0.84, 0.10, 0.28, 0.012, 0.10, 0.36, 0.03, 500.0 * j, 240.0 * j, 1.5, FilterType::Bandpass, 0.0, 0.0, 0.28, 0.18, false);
                }
                _ => {
                    // Robo-Spino: hydraulic servo lock-on chirp + steam valve burst
                    noise_fx(spawn, bus, 0.09, 0.004, 0.20, 3800.0 * j, 1900.0 * j, 1.3, FilterType::Highpass, 0.0, 0.0, r());
                    tone_fx(spawn, bus, Wave::Triangle, 280.0 * j, 740.0 * j, 0.14, 0.008, 0.14, 0.02, 1300.0, 2200.0, 2.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.08, false);
                    roar_slice(spawn, bus, 0.85 * j, 0.90, 0.22, 0.24, 0.008, 0.10, 0.26, 0.04, 980.0 * j, 460.0 * j, 2.0, FilterType::Bandpass, 58.0, 0.68, 0.12, 0.06, true);
                }
            }
        }
        // Quick breathy raptor/ptero leap bark + rush of air (fractional vib_depth!)
        SfxKind::Pounce => {
            let j = jitter(r(), 0.06);
            noise_fx(spawn, bus, 0.16, 0.012, 0.18, 600.0 * j, 2200.0 * j, 1.2, FilterType::Bandpass, 0.0, 0.0, r());
            tone_fx(spawn, bus, Wave::Sawtooth, 310.0 * j, 620.0 * j, 0.14, 0.01, 0.10, 0.0, 720.0, 1300.0, 1.6, 11.0, 0.030, 32.0, 0.35, 0.0, 0.0, false);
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
        // Searing lava-wall hiss/sizzle layered with Hurt
        SfxKind::LavaBurn => {
            let j = jitter(r(), 0.07);
            noise_fx(spawn, bus, 0.30, 0.008, 0.22, 4200.0 * j, 1400.0 * j, 1.2, FilterType::Highpass, 0.0, 0.0, r());
            noise_fx(spawn, bus, 0.22, 0.004, 0.16, 2200.0 * j, 900.0 * j, 2.0, FilterType::Bandpass, 0.03, -0.15, r());
            noise_fx(spawn, bus, 0.18, 0.004, 0.14, 3100.0 * j, 1100.0 * j, 2.2, FilterType::Bandpass, 0.08, 0.15, r());
        }
        // Warm wooden marimba pickup plink + subtle woody tap
        SfxKind::Pick => {
            noise_fx(spawn, bus, 0.014, 0.001, 0.10, 2200.0, 1200.0, 2.8, FilterType::Bandpass, 0.0, 0.0, r());
            marimba(spawn, bus, 587.33, 0.11, 0.14, 0.0, 0.12);
            marimba(spawn, bus, 880.0, 0.18, 0.15, 0.065, 0.18);
        }
        // Warm marimba + horn treasure arpeggio (legacy generic fallback)
        SfxKind::Big => {
            let notes = [523.25f32, 659.25, 783.99, 1046.5];
            for (i, &f) in notes.iter().enumerate() {
                let d = i as f32 * 0.085;
                let last = i == notes.len() - 1;
                marimba(spawn, bus, f, if last { 0.30 } else { 0.13 }, 0.14, d, if last { 0.22 } else { 0.14 });
            }
            horn(spawn, bus, 261.63, 261.63, 0.38, 0.10, 0.22, 5.0, 0.010);
        }
        // Heart Container (+1 max heart): warm triumphant major-9th swell + sparkle
        SfxKind::HeartContainer => {
            tone_fx(spawn, bus, Wave::Sine, 110.0, 58.0, 0.22, 0.008, 0.20, 0.0, 0.0, 0.0, 0.7, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, false);
            let notes = [392.0f32, 493.88, 587.33, 739.99, 880.0];
            for (i, &f) in notes.iter().enumerate() {
                let d = 0.04 + i as f32 * 0.095;
                let last = i == notes.len() - 1;
                marimba(spawn, bus, f, if last { 0.62 } else { 0.22 }, 0.15, d, if last { 0.28 } else { 0.16 });
            }
            horn(spawn, bus, 196.0, 196.0, 0.90, 0.12, 0.08, 4.8, 0.009);
            horn(spawn, bus, 293.66, 293.66, 0.85, 0.11, 0.26, 4.8, 0.009);
            horn(spawn, bus, 392.0, 392.0, 0.78, 0.11, 0.42, 5.0, 0.010);
            tone_fx(spawn, bus, Wave::Sine, 1567.98, 1567.98, 0.48, 0.012, 0.06, 0.50, 0.0, 0.0, 0.7, 0.0, 0.0, 0.0, 0.0, 0.2, 0.26, false);
        }
        // Star Container (+1 max roar): bright heroic primal horn fifth + shimmering marimba cascade
        SfxKind::StarContainer => {
            tone_fx(spawn, bus, Wave::Sine, 98.0, 46.0, 0.24, 0.006, 0.22, 0.0, 0.0, 0.0, 0.7, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, false);
            let notes = [523.25f32, 659.25, 783.99, 1046.5, 1318.5];
            for (i, &f) in notes.iter().enumerate() {
                let d = 0.03 + i as f32 * 0.085;
                let last = i == notes.len() - 1;
                marimba(spawn, bus, f, if last { 0.58 } else { 0.18 }, 0.15, d, if last { 0.28 } else { 0.18 });
            }
            horn(spawn, bus, 261.63, 261.63, 0.82, 0.13, 0.06, 5.2, 0.010);
            horn(spawn, bus, 392.0, 392.0, 0.76, 0.13, 0.24, 5.2, 0.010);
            horn(spawn, bus, 523.25, 523.25, 0.72, 0.11, 0.40, 5.4, 0.011);
            tone_fx(spawn, bus, Wave::Sine, 1567.98, 2093.0, 0.36, 0.010, 0.055, 0.46, 0.0, 0.0, 0.7, 0.0, 0.0, 0.0, 0.0, -0.2, 0.26, false);
        }
        // Bone Key: hollow fossil bone clack-rattle + warm resonant major chord
        SfxKind::BoneKey => {
            for (i, &d) in [0.0f32, 0.045, 0.095].iter().enumerate() {
                let f = 1480.0 + i as f32 * 360.0;
                noise_fx(spawn, bus, 0.026, 0.001, 0.20, f, f * 0.55, 3.8, FilterType::Bandpass, d, (i as f32 - 1.0) * 0.2, r());
            }
            marimba(spawn, bus, 440.0, 0.24, 0.13, 0.06, 0.18);
            marimba(spawn, bus, 554.37, 0.24, 0.13, 0.11, 0.20);
            marimba(spawn, bus, 659.25, 0.34, 0.14, 0.16, 0.24);
        }
        // Star Refill: crisp snappy 2-note wooden chime
        SfxKind::StarRefill => {
            marimba(spawn, bus, 783.99, 0.12, 0.14, 0.0, 0.16);
            marimba(spawn, bus, 1174.66, 0.22, 0.14, 0.06, 0.22);
        }
        // Roar meter auto-recharge: quick bright upward sparkle
        SfxKind::RoarReady => {
            marimba(spawn, bus, 659.25, 0.10, 0.12, 0.0, 0.14);
            marimba(spawn, bus, 987.77, 0.18, 0.13, 0.05, 0.18);
        }
        // Exit footprint revealed / all eggs collected: deep earth-thump + open-fifth signal call
        SfxKind::ExitOpen => {
            tone_fx(spawn, bus, Wave::Sine, 92.0, 38.0, 0.38, 0.004, 0.26, 0.0, 0.0, 0.0, 0.7, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, false);
            noise_fx(spawn, bus, 0.24, 0.01, 0.14, 420.0, 140.0, 0.9, FilterType::Lowpass, 0.0, 0.0, r());
            horn(spawn, bus, 293.66, 293.66, 0.56, 0.13, 0.08, 4.8, 0.009);
            horn(spawn, bus, 440.0, 440.0, 0.58, 0.13, 0.20, 4.8, 0.009);
            marimba(spawn, bus, 587.33, 0.26, 0.13, 0.22, 0.22);
            marimba(spawn, bus, 880.0, 0.34, 0.14, 0.30, 0.26);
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
        // Heavy wood/stone door auto-close slide + settle thump
        SfxKind::DoorClose => {
            if is_outdoor {
                noise_fx(spawn, bus, 0.26, 0.02, 0.16, 980.0, 380.0, 1.1, FilterType::Bandpass, 0.0, 0.0, r());
                tone_fx(spawn, bus, Wave::Sine, 118.0, 56.0, 0.11, 0.002, 0.15, 0.20, 0.0, 0.0, 0.7, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, false);
            } else {
                noise_fx(spawn, bus, 0.36, 0.025, 0.18, 280.0, 110.0, 0.9, FilterType::Lowpass, 0.0, 0.0, r());
                tone_fx(spawn, bus, Wave::Sine, 90.0, 40.0, 0.16, 0.002, 0.19, 0.26, 0.0, 0.0, 0.7, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, false);
            }
        }
        // Tight bone/gate double-rattle when bumping a locked door
        SfxKind::DoorLocked => {
            for (i, &d) in [0.0f32, 0.085].iter().enumerate() {
                noise_fx(spawn, bus, 0.042, 0.001, 0.18 - i as f32 * 0.03, 1250.0, 620.0, 3.0, FilterType::Bandpass, d, 0.0, r());
                tone_fx(spawn, bus, Wave::Triangle, 160.0 - i as f32 * 22.0, 95.0, 0.055, 0.001, 0.14, d, 480.0, 220.0, 1.4, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, false);
            }
        }
        // Centered on the real embedded MP3 dinosaur roar
        SfxKind::Roar => {
            spawn(VoiceParams {
                src: VoiceSource::RoarSample,
                dur: 2.2,
                vol: 0.23,
                sample_rate_mult: 1.0,
                bus,
                ..Default::default()
            });
            tone_fx(spawn, bus, Wave::Sine, 76.0, 30.0, 0.65, 0.015, 0.13, 0.0, 0.0, 0.0, 0.7, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, false);
            noise_fx(spawn, bus, 0.50, 0.025, 0.11, 480.0, 170.0, 0.85, FilterType::Lowpass, 0.0, 0.0, r());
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
                vol: 0.20,
                sample_rate_mult: 0.72,
                bus,
                ..Default::default()
            });
            tone_fx(spawn, bus, Wave::Square, 108.0, 38.0, 0.85, 0.015, 0.075, 0.0, 820.0, 200.0, 1.8, 0.0, 0.0, 42.0, 0.50, 0.0, 0.0, false);
            tone_fx(spawn, bus, Wave::Sawtooth, 111.0, 40.0, 0.85, 0.015, 0.065, 0.0, 980.0, 220.0, 1.6, 0.0, 0.0, 38.0, 0.42, 0.0, 0.0, true);
            noise_fx(spawn, bus, 0.65, 0.02, 0.11, 480.0, 160.0, 0.9, FilterType::Lowpass, 0.0, 0.0, r());
        }
        // The Bone King: deep hollow skeletal cavernous roar (organic, NOT robotic!)
        SfxKind::KingRoar => {
            spawn(VoiceParams {
                src: VoiceSource::RoarSample,
                dur: 2.6,
                vol: 0.26,
                sample_rate_mult: 0.78,
                wet: 0.22,
                bus,
                ..Default::default()
            });
            tone_fx(spawn, bus, Wave::Sawtooth, 86.0, 44.0, 0.95, 0.025, 0.14, 0.0, 420.0, 160.0, 1.8, 5.5, 0.022, 18.0, 0.38, 0.0, 0.14, false);
            tone_fx(spawn, bus, Wave::Sine, 64.0, 26.0, 0.85, 0.020, 0.20, 0.0, 0.0, 0.0, 0.7, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, false);
            noise_fx(spawn, bus, 0.68, 0.025, 0.16, 520.0, 190.0, 1.3, FilterType::Bandpass, 0.0, 0.0, r());
            for (i, &d) in [0.06f32, 0.13, 0.21].iter().enumerate() {
                noise_fx(spawn, bus, 0.036, 0.001, 0.09, 1380.0 - i as f32 * 180.0, 620.0, 3.0, FilterType::Bandpass, d, (i as f32 - 1.0) * 0.2, r());
            }
        }
        // The Bone King Royal Stomp: massive seismic earth-shatter (replaces Robo-Spino Cannon!)
        SfxKind::KingStomp => {
            tone_fx(spawn, bus, Wave::Sine, 98.0, 24.0, 0.58, 0.002, 0.38, 0.0, 0.0, 0.0, 0.7, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, false);
            noise_fx(spawn, bus, 0.44, 0.003, 0.30, 360.0, 75.0, 0.9, FilterType::Lowpass, 0.0, 0.0, r());
            for (i, &d) in [0.03f32, 0.09, 0.16, 0.24].iter().enumerate() {
                let f = 920.0 + (i as f32) * 260.0;
                noise_fx(spawn, bus, 0.06, 0.001, 0.16 - i as f32 * 0.025, f, f * 0.38, 1.6, FilterType::Bandpass, d, (i as f32 - 1.5) * 0.28, r());
            }
        }
        // Brief comical woozy wobble when Roar stuns nearby dinosaurs
        SfxKind::Dizzy => {
            for (i, &f) in [523.25f32, 466.16, 587.33, 440.0].iter().enumerate() {
                let d = 0.22 + i as f32 * 0.07;
                tone_fx(spawn, bus, Wave::Triangle, f, f * 0.88, 0.09, 0.004, 0.08, d, 1400.0, 620.0, 1.0, 10.0, 0.035, 0.0, 0.0, (i as f32 - 1.5) * 0.2, 0.10, false);
            }
        }
        // Immediate crisp aquatic/croc jaw-snap (zero 0.20s inhale lag!)
        SfxKind::DinoSnap => {
            let j = jitter(r(), 0.06);
            noise_fx(spawn, bus, 0.024, 0.001, 0.28, 1850.0 * j, 820.0, 2.8, FilterType::Bandpass, 0.0, -0.08, r());
            noise_fx(spawn, bus, 0.034, 0.001, 0.24, 880.0 * j, 360.0, 2.2, FilterType::Bandpass, 0.006, 0.08, r());
            tone_fx(spawn, bus, Wave::Sine, 130.0 * j, 48.0, 0.11, 0.001, 0.26, 0.0, 0.0, 0.0, 0.7, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, false);
            noise_fx(spawn, bus, 0.16, 0.006, 0.16, 980.0 * j, 340.0, 1.0, FilterType::Bandpass, 0.01, 0.0, r());
        }
        SfxKind::Flame(ms) => {
            let dur = (ms as f32 / 1000.0).max(0.1);
            noise_fx(spawn, bus, dur, 0.03, 0.28, 1200.0, 400.0, 1.0, FilterType::Lowpass, 0.0, 0.0, r());
            noise_fx(spawn, bus, dur * 0.9, 0.04, 0.14, 2600.0, 1300.0, 1.3, FilterType::Bandpass, 0.05, 0.0, r());
            noise_fx(spawn, bus, dur, 0.02, 0.14, 180.0, 95.0, 0.8, FilterType::Lowpass, 0.0, 0.0, r());
        }
        SfxKind::Charge => {
            tone_fx(spawn, bus, Wave::Triangle, 180.0, 960.0, 0.56, 0.02, 0.10, 0.0, 900.0, 2600.0, 1.4, 9.0, 0.020, 0.0, 0.0, 0.0, 0.0, false);
            noise_fx(spawn, bus, 0.52, 0.18, 0.12, 420.0, 1900.0, 1.6, FilterType::Bandpass, 0.0, 0.0, r());
        }
        SfxKind::Cannon => {
            for d in [0.0f32, 0.07f32] {
                noise_fx(spawn, bus, 0.50, 0.002, 0.36, 680.0, 130.0, 0.9, FilterType::Lowpass, d, 0.0, r());
                tone_fx(spawn, bus, Wave::Sine, 122.0, 28.0, 0.44, 0.002, 0.34, d, 0.0, 0.0, 0.7, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, false);
                noise_fx(spawn, bus, 0.11, 0.001, 0.22, 2900.0, 820.0, 1.2, FilterType::Highpass, d, 0.0, r());
            }
        }
        // 8 unmistakable anatomy-driven creature voices (voice 0..=7)
        // Built from sliced real roar vocal-cord texture, breath/snort foley, clicks, bubbles, and bone rattles.
        SfxKind::Growl(v) => {
            let j = jitter(r(), 0.05);
            match v.min(7) {
                0 => {
                    // Raptor: two rapid palate/beak clicks into sharp upward bird-reptile chirp-bark
                    noise_fx(spawn, bus, 0.020, 0.001, 0.22, 2100.0 * j, 1100.0 * j, 3.2, FilterType::Bandpass, 0.0, -0.06, r());
                    noise_fx(spawn, bus, 0.020, 0.001, 0.24, 2700.0 * j, 1300.0 * j, 3.2, FilterType::Bandpass, 0.058, 0.06, r());
                    roar_slice(spawn, bus, 2.15 * j, 1.32, 0.14, 0.18, 0.008, 0.06, 0.34, 0.09, 1600.0 * j, 2600.0 * j, 1.5, FilterType::Bandpass, 0.0, 0.0, 0.12, 0.0, false);
                    noise_fx(spawn, bus, 0.11, 0.006, 0.14, 2900.0 * j, 1500.0 * j, 1.6, FilterType::Bandpass, 0.095, 0.0, r());
                }
                1 => {
                    // Triceratops: forceful double nostril snort into low rhino chest-huff (zero synth tone!)
                    noise_fx(spawn, bus, 0.12, 0.010, 0.30, 540.0 * j, 310.0 * j, 1.6, FilterType::Bandpass, 0.0, -0.08, r());
                    noise_fx(spawn, bus, 0.10, 0.008, 0.19, 1450.0 * j, 820.0 * j, 1.5, FilterType::Bandpass, 0.0, -0.08, r());
                    noise_fx(spawn, bus, 0.13, 0.012, 0.32, 480.0 * j, 260.0 * j, 1.6, FilterType::Bandpass, 0.16, 0.08, r());
                    noise_fx(spawn, bus, 0.11, 0.009, 0.20, 1350.0 * j, 740.0 * j, 1.5, FilterType::Bandpass, 0.16, 0.08, r());
                    roar_slice(spawn, bus, 0.64 * j, 0.82, 0.45, 0.25, 0.018, 0.09, 0.30, 0.30, 320.0 * j, 180.0 * j, 1.2, FilterType::Lowpass, 0.0, 0.0, 0.10, 0.0, false);
                }
                2 => {
                    // Pterosaur: piercing hawk/pterodactyl aerial shriek + wing-gust whisper
                    roar_slice(spawn, bus, 3.10 * j, 0.74, 0.20, 0.36, 0.010, 0.14, 0.30, 0.0, 2400.0 * j, 1450.0 * j, 1.7, FilterType::Bandpass, 30.0, 0.32, 0.22, 0.10, false);
                    tone_fx(spawn, bus, Wave::Sine, 2050.0 * j, 2550.0 * j, 0.09, 0.010, 0.042, 0.0, 0.0, 0.0, 0.7, 12.0, 0.025, 24.0, 0.25, 0.0, 0.12, false);
                    tone_fx(spawn, bus, Wave::Sine, 2450.0 * j, 1480.0 * j, 0.24, 0.012, 0.045, 0.08, 0.0, 0.0, 0.7, 12.0, 0.030, 28.0, 0.28, 0.0, 0.14, false);
                    noise_fx(spawn, bus, 0.30, 0.025, 0.14, 2800.0 * j, 1750.0 * j, 1.0, FilterType::Highpass, 0.0, 0.0, r());
                }
                3 => {
                    // Carnotaurus: lion/bull coughing pre-bark into heavy menacing chest roar
                    tone_fx(spawn, bus, Wave::Sine, 88.0 * j, 44.0 * j, 0.11, 0.005, 0.22, 0.0, 0.0, 0.0, 0.7, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, false);
                    roar_slice(spawn, bus, 1.15 * j, 0.88, 0.10, 0.11, 0.006, 0.03, 0.26, 0.0, 620.0 * j, 260.0 * j, 1.3, FilterType::Lowpass, 0.0, 0.0, 0.08, 0.0, false);
                    roar_slice(spawn, bus, 1.00 * j, 0.76, 0.32, 0.42, 0.014, 0.18, 0.38, 0.10, 440.0 * j, 230.0 * j, 1.2, FilterType::Bandpass, 0.0, 0.0, 0.16, 0.0, false);
                    tone_fx(spawn, bus, Wave::Sine, 76.0 * j, 38.0 * j, 0.38, 0.016, 0.20, 0.10, 0.0, 0.0, 0.7, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, false);
                }
                4 => {
                    // Borealosuchus: prolonged sibilant crocodile HISS over low wet glottal croak
                    noise_fx(spawn, bus, 0.46, 0.020, 0.24, 2400.0 * j, 1500.0 * j, 1.3, FilterType::Bandpass, 0.0, -0.05, r());
                    noise_fx(spawn, bus, 0.44, 0.022, 0.18, 4200.0 * j, 2500.0 * j, 1.2, FilterType::Bandpass, 0.0, 0.05, r());
                    roar_slice(spawn, bus, 0.56 * j, 0.85, 0.85, 0.46, 0.022, 0.18, 0.28, 0.0, 270.0 * j, 140.0 * j, 1.2, FilterType::Lowpass, 15.0, 0.55, 0.10, 0.0, false);
                }
                5 => {
                    // Mosasaurus: colossal submerged whale-like hydro-moan + rising bubbles
                    roar_slice(spawn, bus, 0.48 * j, 0.76, 0.50, 0.58, 0.036, 0.24, 0.36, 0.0, 280.0 * j, 135.0 * j, 1.1, FilterType::Lowpass, 0.0, 0.0, 0.32, 0.18, false);
                    tone_fx(spawn, bus, Wave::Sine, 112.0 * j, 54.0 * j, 0.52, 0.035, 0.20, 0.0, 0.0, 0.0, 0.7, 0.0, 0.0, 0.0, 0.0, 0.0, 0.12, false);
                    noise_fx(spawn, bus, 0.48, 0.050, 0.16, 420.0 * j, 190.0 * j, 0.9, FilterType::Lowpass, 0.02, 0.0, r());
                    for (i, &d) in [0.11f32, 0.23, 0.36].iter().enumerate() {
                        let bf = 380.0 + i as f32 * 140.0;
                        tone_fx(spawn, bus, Wave::Sine, bf * j, bf * 2.15 * j, 0.055, 0.004, 0.065, d, 0.0, 0.0, 0.7, 0.0, 0.0, 0.0, 0.0, (i as f32 - 1.0) * 0.22, 0.10, false);
                    }
                }
                6 => {
                    // Bone King: 3 dry clacking skeletal jaw-bone rattles + cavernous ancient roar
                    for (i, &(d, f)) in [(0.0f32, 1450.0f32), (0.055, 1920.0), (0.115, 1180.0)].iter().enumerate() {
                        noise_fx(spawn, bus, 0.028, 0.001, 0.28 - i as f32 * 0.03, f * j, f * 0.48 * j, 3.8, FilterType::Bandpass, d, (i as f32 - 1.0) * 0.14, r());
                    }
                    roar_slice(spawn, bus, 0.66 * j, 0.82, 0.08, 0.54, 0.022, 0.22, 0.36, 0.04, 480.0 * j, 240.0 * j, 1.5, FilterType::Bandpass, 0.0, 0.0, 0.32, 0.20, false);
                }
                _ => {
                    // Robo-Spino: pneumatic valve hiss + hydraulic servo whine + metallic ring-mod snarl
                    noise_fx(spawn, bus, 0.13, 0.006, 0.22, 3600.0 * j, 1900.0 * j, 1.3, FilterType::Highpass, 0.0, 0.0, r());
                    tone_fx(spawn, bus, Wave::Triangle, 230.0 * j, 640.0 * j, 0.15, 0.010, 0.14, 0.02, 1200.0, 2100.0, 2.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.08, false);
                    tone_fx(spawn, bus, Wave::Triangle, 640.0 * j, 290.0 * j, 0.16, 0.008, 0.12, 0.16, 1600.0, 820.0, 2.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.08, false);
                    roar_slice(spawn, bus, 0.82 * j, 0.88, 0.24, 0.40, 0.012, 0.16, 0.28, 0.06, 960.0 * j, 420.0 * j, 2.0, FilterType::Bandpass, 58.0, 0.68, 0.14, 0.08, true);
                }
            }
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
            horn(spawn, bus, 174.61, 148.0, 0.52, 0.20, 0.40, 5.5, 0.014);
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
            horn(spawn, bus, 261.63, 261.63, 0.42, 0.14, 0.48, 5.0, 0.010);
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
                    horn(spawn, bus, 261.63, 261.63, 0.42, 0.13, 0.14, 5.0, 0.010);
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
                    horn(spawn, bus, 185.0, 146.83, 0.34, 0.18, 0.28, 5.5, 0.014);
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
