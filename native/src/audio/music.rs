use crate::audio::dsp::{BusTarget, FilterType, VoiceParams, VoiceSource, Wave};
use crate::constants::{DinoType, HUNT_PUSH};
use crate::math::{clamp, Rng};

#[derive(Debug, Clone, Copy)]
pub struct TrackMeta {
    pub id: &'static str,
    pub name: &'static str,
    pub mood: &'static str,
    pub bpm: f64,
    pub sub: u32,
    pub verb: f32,
    pub echo_steps: f32,
    pub fb: f32,
    pub drive: f32,
    pub vol: f32,
}

pub const TRACKS: &[TrackMeta] = &[
    TrackMeta { id: "jungle", name: "Jungle Drums", mood: "Congas, clave and marimba under the canopy, a wooden flute, birds overhead", bpm: 100.0, sub: 4, verb: 0.35, echo_steps: 3.0, fb: 0.3, drive: 0.0, vol: 1.0 },
    TrackMeta { id: "mist", name: "Misty Ferns", mood: "Ambient: slow pads, a kalimba wandering in the echo, wind and crickets", bpm: 60.0, sub: 2, verb: 0.7, echo_steps: 3.0, fb: 0.45, drive: 0.0, vol: 1.0 },
    TrackMeta { id: "bayou", name: "Bayou Haze", mood: "A slow swampy shuffle: upright bass, a dobro noodling, frogs and cicadas", bpm: 76.0, sub: 3, verb: 0.4, echo_steps: 2.0, fb: 0.25, drive: 0.0, vol: 1.12 },
    TrackMeta { id: "temple", name: "Sunken Temple", mood: "Ancient magic: a droning tanpura, bells, a ritual drum, choir and a snake-charmer reed", bpm: 84.0, sub: 4, verb: 0.6, echo_steps: 3.0, fb: 0.4, drive: 0.0, vol: 1.1 },
    TrackMeta { id: "magma", name: "Magma Chamber", mood: "Volcano: a deep rumble, taiko drums, a distorted riff, bubbling lava and steam", bpm: 72.0, sub: 4, verb: 0.45, echo_steps: 4.0, fb: 0.3, drive: 0.05, vol: 0.85 },
    TrackMeta { id: "forge", name: "Iron Forge", mood: "Machinery: pistons, a hammer on the anvil, clockwork, a growling bass", bpm: 116.0, sub: 4, verb: 0.3, echo_steps: 3.0, fb: 0.35, drive: 0.35, vol: 1.0 },
    TrackMeta { id: "boss", name: "Apex Predator", mood: "The boss fight: pounding drums, brass stabs and a horn theme", bpm: 138.0, sub: 4, verb: 0.35, echo_steps: 3.0, fb: 0.25, drive: 0.12, vol: 0.9 },
    TrackMeta { id: "riff", name: "Rex Riff", mood: "The original stomp: a bass riff, a drum kit and a square-wave tune", bpm: 124.0, sub: 2, verb: 0.15, echo_steps: 3.0, fb: 0.2, drive: 0.0, vol: 1.0 },
    TrackMeta { id: "none", name: "Silence", mood: "No music: just the dinos, and your own footsteps", bpm: 60.0, sub: 1, verb: 0.0, echo_steps: 1.0, fb: 0.0, drive: 0.0, vol: 1.0 },
];

pub const TITLE_TRACK: TrackMeta = TrackMeta {
    id: "title",
    name: "Apex Stomp",
    mood: "A minor driving prehistoric stomp with acoustic drums, upright bass, dobro guitar riff & low brass horn section",
    bpm: 114.0,
    sub: 4,
    verb: 0.32,
    echo_steps: 3.0,
    fb: 0.22,
    drive: 0.0,
    vol: 0.92,
};

pub fn track_meta(id: &str) -> Option<&'static TrackMeta> {
    if id == TITLE_TRACK.id {
        return Some(&TITLE_TRACK);
    }
    TRACKS.iter().find(|t| t.id == id)
}

#[inline]
pub fn semi(f: f32, n: i32) -> f32 {
    f * 2.0f32.powf(n as f32 / 12.0)
}

pub fn preview_heat(elapsed_secs: f64) -> f32 {
    let c = (elapsed_secs % 48.0) as f32;
    clamp((c - 20.0) / 6.0, 0.0, 1.0) * clamp((48.0 - c) / 4.0, 0.0, 1.0)
}

#[allow(clippy::too_many_arguments)]
fn osc(
    spawn: &mut dyn FnMut(VoiceParams),
    bus: BusTarget,
    f: f32,
    f1: f32,
    gl: f32,
    wave: Wave,
    vol: f32,
    dur: f32,
    att: f32,
    hold: f32,
    delay: f32,
    cut: f32,
    cut1: f32,
    q: f32,
    ft: FilterType,
    pan: f32,
    wet: f32,
    echo: f32,
    drive: bool,
) {
    spawn(VoiceParams {
        src: VoiceSource::Osc(wave),
        f0: f,
        f1,
        gl_dur: gl,
        dur,
        att,
        hold,
        vol,
        delay,
        cut0: cut,
        cut1,
        cg_dur: dur * 0.6,
        q,
        ft,
        pan,
        wet,
        echo,
        drive,
        bus,
        ..Default::default()
    });
}

#[allow(clippy::too_many_arguments)]
fn noise(
    spawn: &mut dyn FnMut(VoiceParams),
    bus: BusTarget,
    f: f32,
    f1: f32,
    q: f32,
    ft: FilterType,
    vol: f32,
    dur: f32,
    att: f32,
    hold: f32,
    delay: f32,
    pan: f32,
    wet: f32,
    off: f32,
) {
    spawn(VoiceParams {
        src: VoiceSource::Noise,
        dur,
        att,
        hold,
        vol,
        delay,
        cut0: f,
        cut1: f1,
        cg_dur: dur,
        q,
        ft,
        pan,
        wet,
        bus,
        noise_offset: off,
        ..Default::default()
    });
}

#[allow(clippy::too_many_arguments)]
fn smooth_osc(
    spawn: &mut dyn FnMut(VoiceParams),
    bus: BusTarget,
    f: f32,
    f1: f32,
    gl: f32,
    wave: Wave,
    vol: f32,
    dur: f32,
    att: f32,
    hold: f32,
    delay: f32,
    cut: f32,
    cut1: f32,
    q: f32,
    ft: FilterType,
    pan: f32,
    wet: f32,
    echo: f32,
    drive: bool,
) {
    spawn(VoiceParams {
        src: VoiceSource::Osc(wave),
        f0: f,
        f1,
        gl_dur: gl,
        dur,
        att,
        hold,
        vol,
        delay,
        cut0: cut,
        cut1,
        cg_dur: dur * 0.6,
        q,
        ft,
        pan,
        wet,
        echo,
        drive,
        bus,
        smooth_release: true,
        ..Default::default()
    });
}

#[allow(clippy::too_many_arguments)]
fn smooth_noise(
    spawn: &mut dyn FnMut(VoiceParams),
    bus: BusTarget,
    f: f32,
    f1: f32,
    q: f32,
    ft: FilterType,
    vol: f32,
    dur: f32,
    att: f32,
    hold: f32,
    delay: f32,
    pan: f32,
    wet: f32,
    off: f32,
) {
    spawn(VoiceParams {
        src: VoiceSource::Noise,
        dur,
        att,
        hold,
        vol,
        delay,
        cut0: f,
        cut1: f1,
        cg_dur: dur,
        q,
        ft,
        pan,
        wet,
        bus,
        noise_offset: off,
        smooth_release: true,
        ..Default::default()
    });
}

fn kick(s: &mut dyn FnMut(VoiceParams), r: &mut Rng, bus: BusTarget, d: f32, vol: f32) {
    osc(s, bus, 132.0, 38.0, 0.17, Wave::Sine, 0.52 * vol, 0.17, 0.005, 0.0, d, 0.0, 0.0, 0.7, FilterType::Lowpass, 0.0, 0.0, 0.0, false);
    noise(s, bus, 260.0, 90.0, 1.0, FilterType::Lowpass, 0.16 * vol, 0.035, 0.002, 0.0, d, 0.0, 0.0, r.next_f32());
}

fn snare(s: &mut dyn FnMut(VoiceParams), r: &mut Rng, bus: BusTarget, d: f32, vol: f32) {
    noise(s, bus, 1900.0, 665.0, 1.0, FilterType::Bandpass, 0.22 * vol, 0.13, 0.002, 0.0, d, 0.0, 0.0, r.next_f32());
    noise(s, bus, 320.0, 112.0, 1.0, FilterType::Lowpass, 0.14 * vol, 0.05, 0.002, 0.0, d, 0.0, 0.0, r.next_f32());
    osc(s, bus, 210.0, 150.0, 0.09, Wave::Triangle, 0.11 * vol, 0.09, 0.005, 0.0, d, 0.0, 0.0, 0.7, FilterType::Lowpass, 0.0, 0.0, 0.0, false);
}

fn hat(s: &mut dyn FnMut(VoiceParams), r: &mut Rng, bus: BusTarget, d: f32, vol: f32) {
    noise(s, bus, 9000.0, 3150.0, 1.0, FilterType::Highpass, 0.075 * vol, 0.035, 0.002, 0.0, d, 0.0, 0.0, r.next_f32());
}

#[allow(clippy::too_many_arguments)]
fn drum(s: &mut dyn FnMut(VoiceParams), r: &mut Rng, bus: BusTarget, f: f32, vol: f32, d: f32, drop: f32, dur: f32, slap: f32, pan: f32, wet: f32) {
    osc(s, bus, f, f * drop, 0.12, Wave::Sine, vol, dur, 0.005, 0.0, d, 0.0, 0.0, 0.7, FilterType::Lowpass, pan, wet, 0.0, false);
    noise(s, bus, if slap > 0.0 { 2400.0 } else { 900.0 }, 0.0, 1.2, FilterType::Bandpass, if slap > 0.0 { slap } else { vol * 0.3 }, 0.04, 0.002, 0.0, d, pan, 0.0, r.next_f32());
}

fn shaker(s: &mut dyn FnMut(VoiceParams), r: &mut Rng, bus: BusTarget, vol: f32, d: f32, pan: f32) {
    noise(s, bus, 7000.0, 0.0, 1.0, FilterType::Highpass, vol, 0.07, 0.01, 0.0, d, pan, 0.0, r.next_f32());
}

#[allow(clippy::too_many_arguments)]
fn mallet(s: &mut dyn FnMut(VoiceParams), bus: BusTarget, f: f32, vol: f32, d: f32, ov: f32, dur: f32, pan: f32, wet: f32, echo: f32) {
    osc(s, bus, f, 0.0, 0.0, Wave::Sine, vol, dur, 0.005, 0.0, d, 0.0, 0.0, 0.7, FilterType::Lowpass, pan, wet, echo, false);
    osc(s, bus, f * ov, 0.0, 0.0, Wave::Sine, vol * 0.3, 0.09, 0.005, 0.0, d, 0.0, 0.0, 0.7, FilterType::Lowpass, pan, wet, 0.0, false);
}

fn taiko(s: &mut dyn FnMut(VoiceParams), r: &mut Rng, bus: BusTarget, k: u8, d: f32) {
    let f = if k == 3 { 70.0 } else { 88.0 };
    let vol = [0.0, 0.085, 0.16, 0.24][k as usize];
    drum(s, r, bus, f, vol, d, 0.6, 0.4 + k as f32 * 0.2, 0.0, 0.0, 0.35);
}

fn anvil(s: &mut dyn FnMut(VoiceParams), r: &mut Rng, bus: BusTarget, d: f32, pan: f32) {
    for (mul, v, dur) in [(1.0f32, 1.0f32, 0.5f32), (2.76, 0.5, 0.3), (5.4, 0.3, 0.15)] {
        osc(s, bus, 1250.0 * mul, 0.0, 0.0, Wave::Sine, 0.065 * v, dur, 0.005, 0.0, d, 0.0, 0.0, 0.7, FilterType::Lowpass, pan, 0.3, 0.25, false);
    }
    noise(s, bus, 4000.0, 0.0, 1.5, FilterType::Bandpass, 0.07, 0.03, 0.002, 0.0, d, pan, 0.0, r.next_f32());
}

fn clunk(s: &mut dyn FnMut(VoiceParams), r: &mut Rng, bus: BusTarget, d: f32) {
    noise(s, bus, 700.0, 0.0, 4.0, FilterType::Bandpass, 0.14, 0.08, 0.002, 0.0, d, 0.0, 0.0, r.next_f32());
    osc(s, bus, 140.0, 90.0, 0.06, Wave::Square, 0.07, 0.07, 0.005, 0.0, d, 900.0, 0.0, 0.7, FilterType::Lowpass, 0.0, 0.0, 0.0, false);
}

fn bell(s: &mut dyn FnMut(VoiceParams), bus: BusTarget, f: f32, vol: f32, dur: f32, d: f32, wet: f32) {
    for (mul, v, dm, off) in [
        (0.56f32, 1.0f32, 1.0f32, 0.6f32), (0.92, 0.7, 0.8, 1.2), (1.19, 0.9, 0.55, 0.0),
        (1.71, 0.6, 0.4, 0.0), (2.74, 0.45, 0.3, 0.0), (3.76, 0.3, 0.2, 0.0),
    ] {
        osc(s, bus, f * mul + off, 0.0, 0.0, Wave::Sine, vol * v, dur * dm, 0.005, 0.0, d, 0.0, 0.0, 0.7, FilterType::Lowpass, 0.0, wet, 0.0, false);
    }
}

#[allow(clippy::too_many_arguments)]
fn pad(s: &mut dyn FnMut(VoiceParams), bus: BusTarget, notes: &[f32], vol: f32, dur: f32, d: f32, att: f32, cut: f32, cut1: f32, wave: Wave, wet: f32) {
    let n = notes.len().max(1) as f32;
    for (i, &f) in notes.iter().enumerate() {
        let pan = if notes.len() > 1 { (i as f32 / (n - 1.0) - 0.5) * 0.7 } else { 0.0 };
        smooth_osc(s, bus, f, 0.0, 0.0, wave, vol / n, dur, att, dur * 0.45, d, cut, cut1, 0.5, FilterType::Lowpass, pan, wet, 0.0, false);
    }
}

fn choir(s: &mut dyn FnMut(VoiceParams), bus: BusTarget, notes: &[f32], vol: f32, dur: f32, d: f32) {
    let n = notes.len().max(1) as f32;
    for (i, &f) in notes.iter().enumerate() {
        let pan = (i as f32 / (n - 1.0).max(1.0) - 0.5) * 0.8;
        smooth_osc(s, bus, f, 0.0, 0.0, Wave::Sawtooth, vol / n, dur, dur * 0.35, dur * 0.40, d, 850.0, 0.0, 1.1, FilterType::Bandpass, pan, 0.6, 0.0, false);
    }
}

fn bird(s: &mut dyn FnMut(VoiceParams), r: &mut Rng, bus: BusTarget, d: f32, pan: f32) {
    let f = r.range(2200.0, 3600.0);
    let up = r.range(1.15, 1.6);
    let cnt = 2 + r.index(3);
    for i in 0..cnt {
        let step_d = i as f32 * r.range(0.09, 0.14);
        osc(s, bus, f, f * up, 0.06, Wave::Sine, 0.04, 0.08, 0.005, 0.0, d + step_d, 0.0, 0.0, 0.7, FilterType::Lowpass, pan, 0.4, 0.2, false);
    }
}

fn bubble(s: &mut dyn FnMut(VoiceParams), r: &mut Rng, bus: BusTarget, d: f32) {
    let f = r.range(70.0, 130.0);
    let mul = r.range(2.0, 3.4);
    let pan = r.range(-0.8, 0.8);
    osc(s, bus, f, f * mul, 0.11, Wave::Sine, 0.08, 0.15, 0.005, 0.0, d, 0.0, 0.0, 0.7, FilterType::Lowpass, pan, 0.3, 0.0, false);
}

fn drip(s: &mut dyn FnMut(VoiceParams), r: &mut Rng, bus: BusTarget, d: f32) {
    let f = r.range(900.0, 1500.0);
    let pan = r.range(-0.7, 0.7);
    osc(s, bus, f, f * 2.2, 0.04, Wave::Sine, 0.05, 0.1, 0.005, 0.0, d, 0.0, 0.0, 0.7, FilterType::Lowpass, pan, 0.7, 0.3, false);
}

fn steam(s: &mut dyn FnMut(VoiceParams), r: &mut Rng, bus: BusTarget, d: f32) {
    let pan = r.range(-0.8, 0.8);
    noise(s, bus, 5200.0, 2600.0, 1.0, FilterType::Highpass, 0.05, 0.8, 0.04, 0.25, d, pan, 0.3, r.next_f32());
}

// --- Expressive natural-instrument synthesis helpers (zero square waves, organic transients) ---

#[allow(clippy::too_many_arguments)]
fn upright_bass(s: &mut dyn FnMut(VoiceParams), r: &mut Rng, bus: BusTarget, f: f32, vol: f32, dur: f32, d: f32) {
    let sustain = (dur * 1.18).max(dur + 0.08);
    // Warm fundamental triangle
    s(VoiceParams {
        src: VoiceSource::Osc(Wave::Triangle),
        f0: f,
        dur: sustain,
        att: 0.008,
        hold: dur * 0.30,
        vol,
        delay: d,
        bus,
        ..Default::default()
    });
    // Subtle lowpassed woody body resonance
    s(VoiceParams {
        src: VoiceSource::Osc(Wave::Sawtooth),
        f0: f,
        dur: sustain * 0.92,
        att: 0.008,
        hold: dur * 0.25,
        vol: vol * 0.28,
        delay: d,
        cut0: (f * 3.8).max(320.0),
        cut1: (f * 1.4).max(120.0),
        cg_dur: sustain * 0.55,
        q: 0.8,
        ft: FilterType::Lowpass,
        bus,
        ..Default::default()
    });
    // Short finger-pluck thump
    noise(s, bus, 320.0, 160.0, 1.4, FilterType::Bandpass, vol * 0.14, 0.022, 0.002, 0.0, d, 0.0, 0.0, r.next_f32());
}

#[allow(clippy::too_many_arguments)]
fn wood_marimba(s: &mut dyn FnMut(VoiceParams), r: &mut Rng, bus: BusTarget, f: f32, vol: f32, dur: f32, d: f32, pan: f32, wet: f32, echo: f32) {
    // Resonant rosewood fundamental
    s(VoiceParams {
        src: VoiceSource::Osc(Wave::Sine),
        f0: f,
        dur,
        att: 0.003,
        vol,
        delay: d,
        pan,
        wet,
        echo,
        bus,
        ..Default::default()
    });
    // Short woody bar overtone (near 4th harmonic)
    s(VoiceParams {
        src: VoiceSource::Osc(Wave::Sine),
        f0: f * 3.98,
        dur: 0.055,
        att: 0.002,
        vol: vol * 0.22,
        delay: d,
        pan,
        wet,
        bus,
        ..Default::default()
    });
    // Soft felt/wood mallet strike
    noise(s, bus, clamp(f * 2.2, 600.0, 2200.0), 0.0, 2.2, FilterType::Bandpass, vol * 0.16, 0.016, 0.001, 0.0, d, pan, wet * 0.5, r.next_f32());
}

#[allow(clippy::too_many_arguments)]
fn bone_horn(s: &mut dyn FnMut(VoiceParams), r: &mut Rng, bus: BusTarget, f: f32, vol: f32, dur: f32, d: f32, pan: f32, wet: f32, echo: f32) {
    let hold = (dur * 0.62).max(0.04);
    // Two lean detuned warm low brass voices with smooth cosine attack/release
    for (mul, v, p_off) in [(1.0f32, 0.68f32, -0.06f32), (1.0035, 0.50, 0.06)] {
        let ff = f * mul;
        s(VoiceParams {
            src: VoiceSource::Osc(Wave::Sawtooth),
            f0: ff,
            dur,
            att: 0.065,
            hold,
            vol: vol * v,
            delay: d,
            cut0: ff * 1.18,
            cut1: ff * 2.45,
            cg_dur: dur * 0.6,
            q: 0.85,
            ft: FilterType::Lowpass,
            vib_rate: 4.5,
            vib_depth: 0.006,
            pan: clamp(pan + p_off, -1.0, 1.0),
            wet,
            echo: if mul == 1.0 { echo } else { echo * 0.5 },
            bus,
            smooth_release: true,
            ..Default::default()
        });
    }
    // Soft lip/breath onset
    noise(s, bus, clamp(f * 2.0, 300.0, 1800.0), 0.0, 2.5, FilterType::Bandpass, vol * 0.09, 0.045, 0.008, 0.0, d, pan, wet * 0.4, r.next_f32());
}

#[allow(clippy::too_many_arguments)]
fn plucked_dobro(s: &mut dyn FnMut(VoiceParams), r: &mut Rng, bus: BusTarget, f: f32, vol: f32, dur: f32, d: f32, slide: bool, pan: f32, wet: f32, echo: f32) {
    s(VoiceParams {
        src: VoiceSource::Osc(Wave::Sawtooth),
        f0: if slide { f * 0.935 } else { f },
        f1: if slide { f } else { 0.0 },
        gl_dur: if slide { 0.07 } else { 0.0 },
        dur,
        att: 0.004,
        vol,
        delay: d,
        cut0: clamp(f * 5.2, 800.0, 4200.0),
        cut1: clamp(f * 1.35, 240.0, 1100.0),
        cg_dur: dur * 0.55,
        q: 1.5,
        ft: FilterType::Lowpass,
        pan,
        wet,
        echo,
        bus,
        ..Default::default()
    });
    // Acoustic pick transient
    noise(s, bus, 2100.0, 0.0, 2.0, FilterType::Bandpass, vol * 0.12, 0.012, 0.001, 0.0, d, pan, 0.0, r.next_f32());
}

#[allow(clippy::too_many_arguments)]
fn bowed_pad(s: &mut dyn FnMut(VoiceParams), bus: BusTarget, notes: &[f32], vol: f32, dur: f32, d: f32, att: f32, cut0: f32, cut1: f32, wet: f32) {
    let n = notes.len().max(1) as f32;
    let detune_pair = notes.len() <= 2;
    let per = if detune_pair { vol / (n * 2.0) } else { vol / n };
    for (i, &f) in notes.iter().enumerate() {
        let base_pan = if notes.len() > 1 { (i as f32 / (n - 1.0) - 0.5) * 0.65 } else { 0.0 };
        if detune_pair {
            for (mul, p_off) in [(1.0f32, -0.10f32), (1.003, 0.10)] {
                s(VoiceParams {
                    src: VoiceSource::Osc(Wave::Sawtooth),
                    f0: f * mul,
                    dur,
                    att,
                    hold: dur * 0.48,
                    vol: per,
                    delay: d,
                    cut0,
                    cut1,
                    cg_dur: dur * 0.65,
                    q: 0.6,
                    ft: FilterType::Lowpass,
                    pan: clamp(base_pan + p_off, -1.0, 1.0),
                    wet,
                    bus,
                    smooth_release: true,
                    ..Default::default()
                });
            }
        } else {
            s(VoiceParams {
                src: VoiceSource::Osc(Wave::Sawtooth),
                f0: f,
                dur,
                att,
                hold: dur * 0.48,
                vol: per,
                delay: d,
                cut0,
                cut1,
                cg_dur: dur * 0.65,
                q: 0.6,
                ft: FilterType::Lowpass,
                pan: base_pan,
                wet,
                bus,
                smooth_release: true,
                ..Default::default()
            });
        }
    }
}

pub struct MusicSequencer {
    pub track: Option<&'static str>,
    pub step: u64,
    pub next_note: f64,
    pub bpm: f64,
    pub pushed: bool,
    pub echo_at: usize,
    pub retime_events: Vec<(u64, f64, usize)>,
    pub mist_at: i32,
    pub bayou_at: i32,
    rng: Rng,
}

impl MusicSequencer {
    pub fn new() -> Self {
        Self {
            track: None,
            step: 0,
            next_note: 0.0,
            bpm: 100.0,
            pushed: false,
            echo_at: 0,
            retime_events: Vec::new(),
            mist_at: 3,
            bayou_at: 4,
            rng: Rng::new(0xBEEF_CAFE),
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn tick(
        &mut self,
        now: f64,
        wanted: Option<&'static str>,
        heat: f32,
        boss_type: Option<DinoType>,
        spawn: &mut dyn FnMut(VoiceParams),
        on_track_change: &mut dyn FnMut(&'static TrackMeta, f32),
        on_retime: &mut dyn FnMut(&'static TrackMeta, f32, usize),
    ) {
        let Some(id) = wanted else {
            return;
        };
        let Some(meta) = track_meta(id) else {
            return;
        };
        if self.track != Some(meta.id) {
            self.track = Some(meta.id);
            self.step = 0;
            self.next_note = now + 0.05;
            self.bpm = meta.bpm;
            self.pushed = false;
            let spb0 = (60.0 / meta.bpm / meta.sub as f64) as f32;
            on_track_change(meta, spb0);
        }
        if self.next_note < now {
            self.next_note = now + 0.05;
        }
        while self.next_note < now + 0.3 {
            let bar = 4 * meta.sub as u64;
            if self.step % bar == 0 {
                if !self.pushed && heat > 0.6 {
                    self.pushed = true;
                } else if self.pushed && heat < 0.3 {
                    self.pushed = false;
                }
                let want_bpm = meta.bpm * if self.pushed { HUNT_PUSH } else { 1.0 };
                if (want_bpm - self.bpm).abs() > 1e-9 {
                    self.bpm = want_bpm;
                    self.echo_at = 1 - self.echo_at;
                    let spb = (60.0 / want_bpm / meta.sub as f64) as f32;
                    self.retime_events.push((self.step, want_bpm, self.echo_at));
                    if self.retime_events.len() > 256 {
                        self.retime_events.drain(..128);
                    }
                    on_retime(meta, spb, self.echo_at);
                }
            }
            let spb = (60.0 / self.bpm / meta.sub as f64) as f32;
            let delay = (self.next_note - now).max(0.0) as f32;
            self.play_step(meta.id, self.step, delay, heat, spb, boss_type, BusTarget::Music, spawn);
            self.next_note += spb as f64;
            self.step += 1;
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn play_step(
        &mut self,
        id: &str,
        s: u64,
        d: f32,
        heat: f32,
        spb: f32,
        boss_type: Option<DinoType>,
        bus: BusTarget,
        spawn: &mut dyn FnMut(VoiceParams),
    ) {
        let sp = (s % 16) as usize;
        let r = &mut self.rng;

        match id {
            "title" => {
                // Option C: "Apex Stomp" — A minor, 114 BPM.
                // Driving acoustic drum kit, upright bass, dobro blues riff & low brass horn section. Zero square waves.
                let root = 110.0f32; // A2

                if s < 32 {
                    // Heavy floor-tom & taiko stomps
                    if s == 0 || s == 4 || s == 8 || s == 10 {
                        taiko(spawn, r, bus, if s == 0 || s == 8 { 3 } else { 2 }, d);
                        kick(spawn, r, bus, d, 0.65);
                    }
                    // Gritty low dobro blues slides
                    if s == 4 || s == 12 {
                        plucked_dobro(spawn, r, bus, semi(root * 2.0, if s == 4 { -5 } else { 0 }), 0.18, 0.55, d, true, 0.24, 0.28, 0.18);
                        upright_bass(spawn, r, bus, semi(root * 0.5, 0), 0.30, spb * 3.8, d);
                    }
                    // Bold two-voice low bone horn section unison call (A3/A2 -> C4/C3 -> D4/D3 -> E4/E3)
                    const HORN_CALL: &[(u64, i32, f32)] = &[
                        (16, 12, 3.6), // A3 / A2
                        (20, 15, 2.0), // C4 / C3
                        (22, 17, 2.0), // D4 / D3
                        (24, 19, 4.4), // E4 / E3
                    ];
                    for &(st, off, len) in HORN_CALL {
                        if s == st {
                            bone_horn(spawn, r, bus, semi(root, off), 0.175, len * spb + 0.22, d, -0.18, 0.32, 0.14);
                            bone_horn(spawn, r, bus, semi(root, off - 12), 0.145, len * spb + 0.22, d, 0.18, 0.32, 0.14);
                        }
                    }
                    if s == 16 || s == 24 {
                        taiko(spawn, r, bus, 3, d);
                        upright_bass(spawn, r, bus, semi(root * 0.5, if s == 16 { 0 } else { 7 }), 0.30, spb * 3.8, d);
                    }
                    if s >= 28 {
                        let k = (s - 28) as usize;
                        drum(spawn, r, bus, [295.0, 232.0, 186.0, 146.0][k], 0.23, d, 0.72, 0.18, 0.04, 0.45 - k as f32 * 0.30, 0.10);
                        snare(spawn, r, bus, d, 0.25 + k as f32 * 0.08);
                    }
                    return;
                }

                // 8-bar A minor / blues stomp loop
                let ls = (s - 32) % 128;
                let bar = (ls >> 4) as usize;
                let lsp = (ls & 15) as usize;
                const PROG: [i32; 8] = [0, -2, -4, -5, 0, 3, 5, -5]; // Am G F E Am C Dm E
                const CHORD_3: [i32; 8] = [3, 4, 4, 4, 3, 4, 3, 4];
                let ch_root = PROG[bar];
                let third = CHORD_3[bar];

                // Punchy acoustic drum kit (natural, warm snare)
                if lsp == 0 || lsp == 6 || lsp == 8 || lsp == 14 {
                    kick(spawn, r, bus, d, if lsp == 0 || lsp == 8 { 0.80 } else { 0.58 });
                }
                if lsp == 4 || lsp == 12 {
                    snare(spawn, r, bus, d, 0.58);
                }
                if lsp % 2 == 0 {
                    hat(spawn, r, bus, d, if lsp % 4 == 0 { 0.45 } else { 0.28 });
                }
                if lsp == 0 {
                    taiko(spawn, r, bus, if bar % 4 == 0 { 3 } else { 2 }, d);
                }
                if bar == 0 && lsp == 0 {
                    // Subtle natural ride/crash brush shimmer marking the loop return
                    noise(spawn, bus, 4400.0, 2200.0, 1.0, FilterType::Highpass, 0.042, 1.15, 0.008, 0.0, d, -0.15, 0.35, r.next_f32());
                }
                if (bar == 3 || bar == 7) && lsp >= 12 {
                    let k = lsp - 12;
                    drum(spawn, r, bus, [290.0, 232.0, 186.0, 148.0][k], 0.21, d, 0.74, 0.17, 0.04, 0.42 - k as f32 * 0.28, 0.08);
                }

                // Chord-aware upright bass riff + E7 -> Am turnaround walk on bars 3 & 7
                if bar == 3 || bar == 7 {
                    match lsp {
                        0 => upright_bass(spawn, r, bus, semi(root * 0.5, -5), 0.31, spb * 3.8, d),  // E2
                        6 => upright_bass(spawn, r, bus, semi(root * 0.5, 2), 0.25, spb * 2.0, d),   // B2
                        8 => upright_bass(spawn, r, bus, semi(root * 0.5, -5), 0.29, spb * 3.2, d),  // E2
                        12 => upright_bass(spawn, r, bus, semi(root * 0.5, -3), 0.26, spb * 2.0, d), // F#2
                        14 => upright_bass(spawn, r, bus, semi(root * 0.5, -1), 0.29, spb * 2.0, d), // G#2 -> A2
                        _ => {}
                    }
                } else {
                    const BASS_MINOR: [i8; 16] = [0, -1, -1, 3, -1, -1, 5, -1, 7, -1, 6, -1, -1, -1, 5, -1];
                    const BASS_MAJOR: [i8; 16] = [0, -1, -1, 4, -1, -1, 7, -1, 7, -1, 5, -1, -1, -1, 4, -1];
                    let br = if third == 3 { BASS_MINOR[lsp] } else { BASS_MAJOR[lsp] };
                    if br >= 0 {
                        upright_bass(spawn, r, bus, semi(root * 0.5, ch_root + br as i32), 0.30, spb * 2.2, d);
                    }
                }

                // Chord-aware dobro blues/turnaround riff
                if bar == 3 || bar == 7 {
                    const DOBRO_TURN: &[(usize, i32, f32, bool)] = &[
                        (0, 12, 2.2, false),  // E3
                        (3, 16, 1.8, true),   // G#3
                        (6, 19, 1.8, false),  // B3
                        (8, 22, 2.0, true),   // D4
                        (10, 19, 2.0, false), // B3
                        (14, 16, 1.8, true),  // G#3 -> A3
                    ];
                    for &(st, off, len, slide) in DOBRO_TURN {
                        if lsp == st {
                            plucked_dobro(spawn, r, bus, semi(root, ch_root + off), 0.135, len * spb + 0.08, d, slide, 0.28, 0.22, 0.14);
                        }
                    }
                } else if third == 3 {
                    const DOBRO_MINOR: &[(usize, i32, f32, bool)] = &[
                        (0, 12, 2.2, false), (3, 15, 1.8, true), (6, 17, 1.8, false),
                        (8, 18, 1.4, true), (10, 19, 2.2, false), (14, 15, 1.8, true),
                    ];
                    for &(st, off, len, slide) in DOBRO_MINOR {
                        if lsp == st {
                            plucked_dobro(spawn, r, bus, semi(root, ch_root + off), 0.135, len * spb + 0.08, d, slide, 0.28, 0.22, 0.14);
                        }
                    }
                } else {
                    const DOBRO_MAJOR: &[(usize, i32, f32, bool)] = &[
                        (0, 12, 2.2, false), (3, 16, 1.8, true), (6, 19, 1.8, false),
                        (8, 21, 1.6, false), (10, 19, 2.0, false), (14, 16, 1.8, true),
                    ];
                    for &(st, off, len, slide) in DOBRO_MAJOR {
                        if lsp == st {
                            plucked_dobro(spawn, r, bus, semi(root, ch_root + off), 0.135, len * spb + 0.08, d, slide, 0.28, 0.22, 0.14);
                        }
                    }
                }

                if bar < 4 {
                    // Section A: bold low horn section stabs answering the dobro riff
                    if lsp == 0 || lsp == 6 || lsp == 10 {
                        let len = if lsp == 0 { 2.8 } else { 1.8 };
                        let accent = if lsp == 0 { 0.145 } else { 0.115 };
                        if bar == 0 && lsp == 0 {
                            // Solid octave-low anchor landing the loop return onto Am
                            bone_horn(spawn, r, bus, semi(root, 0), 0.105, len * spb + 0.22, d, 0.0, 0.28, 0.12);
                            bone_horn(spawn, r, bus, semi(root, 12), 0.15, len * spb + 0.18, d, -0.22, 0.26, 0.12);
                            bone_horn(spawn, r, bus, semi(root, 15), 0.10, len * spb + 0.18, d, 0.22, 0.26, 0.12);
                        } else {
                            bone_horn(spawn, r, bus, semi(root, ch_root + 12), accent, len * spb + 0.18, d, -0.22, 0.26, 0.12);
                            bone_horn(spawn, r, bus, semi(root, ch_root + 12 + third), accent * 0.72, len * spb + 0.18, d, 0.22, 0.26, 0.12);
                        }
                    }
                } else {
                    // Section B: bowed low strings + bone horn & warm wood marimba heroic A-minor lead
                    if lsp == 0 {
                        // Trim bar 7 tail so E-G#-B fades cleanly before bar 0's Am downbeat
                        let pad_dur = if bar == 7 { spb * 15.2 } else { spb * 18.5 };
                        bowed_pad(
                            spawn,
                            bus,
                            &[semi(root, ch_root + 12), semi(root, ch_root + 12 + third), semi(root, ch_root + 19)],
                            0.18,
                            pad_dur,
                            d,
                            0.25,
                            480.0,
                            880.0,
                            0.38,
                        );
                    }
                    const LEAD_B: &[(u64, i32, f32)] = &[
                        (64, 12, 3.2), (68, 15, 2.0), (70, 17, 2.0), (72, 19, 4.4), (78, 17, 2.0),
                        (80, 15, 3.4), (84, 19, 2.0), (86, 22, 2.0), (88, 19, 4.8),
                        (96, 20, 3.2), (100, 19, 2.0), (102, 17, 2.0), (104, 15, 4.4), (110, 17, 2.0),
                        // Bar 7: E4 -> D4 -> B3 -> G#3 leading-tone resolution into bar 0's A3
                        (112, 19, 3.8), (116, 17, 2.0), (118, 14, 2.0), (120, 11, 6.2),
                    ];
                    for &(st, off, len) in LEAD_B {
                        if ls == st {
                            let f = semi(root, off);
                            bone_horn(spawn, r, bus, f, 0.16, len * spb + 0.20, d, -0.06, 0.30, 0.14);
                            wood_marimba(spawn, r, bus, f * 2.0, 0.08, 0.44, d, 0.24, 0.24, 0.12);
                        }
                    }
                }
            }
            "jungle" => {
                const LOW: [i32; 4] = [0, -2, -4, -2];
                const MARIMBA: [i32; 16] = [12, -1, 7, -1, 10, 12, -1, 7, -1, 5, -1, 7, 3, -1, 5, -1];
                const CONGA: [u8; 16] = [0, 0, 0, 0, 1, 0, 2, 2, 0, 0, 0, 0, 1, 0, 3, 3];
                const CLAVE: [u8; 16] = [1, 0, 0, 1, 0, 0, 1, 0, 0, 0, 1, 0, 1, 0, 0, 0];
                const FLUTE: &[(u64, i32, f32)] = &[
                    (0, 12, 6.0), (6, 15, 2.0), (8, 17, 4.0), (12, 19, 4.0), (16, 22, 6.0),
                    (22, 19, 2.0), (24, 17, 8.0), (32, 19, 6.0), (38, 17, 2.0), (40, 15, 4.0),
                    (44, 12, 4.0), (48, 10, 6.0), (54, 12, 10.0),
                ];
                let root = 146.83f32;
                let bar = ((s >> 4) % 4) as usize;
                let low = LOW[bar];
                let swing = if sp % 2 == 1 { spb * 0.10 } else { 0.0 };
                let vel = 0.90 + r.next_f32() * 0.20;
                let ds = d + swing;
                shaker(spawn, r, bus, (if sp % 4 == 2 { 0.14 + heat * 0.08 } else { 0.06 }) * vel, ds, 0.35);
                if CLAVE[sp] != 0 {
                    osc(spawn, bus, 2350.0, 0.0, 0.0, Wave::Sine, 0.05 * vel, 0.05, 0.005, 0.0, ds, 0.0, 0.0, 0.7, FilterType::Lowpass, -0.4, 0.25, 0.0, false);
                }
                match CONGA[sp] {
                    1 => drum(spawn, r, bus, 340.0, 0.08 * vel, ds, 0.75, 0.08, 0.07, 0.2, 0.0),
                    2 => drum(spawn, r, bus, 262.0, 0.13 * vel, ds, 0.75, 0.32, 0.0, 0.2, 0.0),
                    3 => drum(spawn, r, bus, 196.0, 0.13 * vel, ds, 0.75, 0.32, 0.0, -0.1, 0.0),
                    _ => {}
                }
                if sp == 0 || sp == 10 || (heat > 0.3 && (sp == 7 || sp == 14)) {
                    drum(spawn, r, bus, 98.0, 0.30 * vel, ds, 0.6, 0.35, 0.0, 0.0, 0.15);
                }
                if sp == 0 || sp == 10 {
                    upright_bass(spawn, r, bus, semi(root / 2.0, low), 0.22 * vel, spb * 5.2, ds);
                }
                if sp == 14 {
                    upright_bass(spawn, r, bus, semi(root / 2.0, low + 7), 0.14 * vel, spb * 1.8, ds);
                }
                let m = MARIMBA[sp];
                if m >= 0 {
                    wood_marimba(spawn, r, bus, semi(root * 2.0, m), (0.09 + heat * 0.035) * vel, spb * 2.6, ds, (m - 7) as f32 / 20.0, 0.16, 0.10);
                }
                if (s >> 6) % 2 == 1 {
                    for &(st, semi_off, len) in FLUTE {
                        if st == s % 64 {
                            let f = semi(root * 2.0, semi_off);
                            smooth_osc(spawn, bus, f, 0.0, 0.0, Wave::Triangle, 0.055, len * spb + 0.28, 0.055, len * spb * 0.6, d, 0.0, 0.0, 0.7, FilterType::Lowpass, 0.0, 0.35, 0.25, false);
                            noise(spawn, bus, f * 2.0, 0.0, 4.0, FilterType::Bandpass, 0.016, 0.12, 0.01, 0.0, d, 0.0, 0.2, r.next_f32());
                        }
                    }
                }
                if sp == 0 && r.next_f32() < 0.45 * (1.0 - heat) {
                    let bd = d + r.range(0.0, spb * 12.0);
                    let bp = r.range(-0.8, 0.8);
                    bird(spawn, r, bus, bd, bp);
                }
                if heat > 0.55 && sp % 4 == 0 {
                    drum(spawn, r, bus, 70.0, 0.16 * heat, d, 0.55, 0.6, 0.0, 0.0, 0.3);
                }
                if heat > 0.25 && bar == 3 && sp >= 12 {
                    drum(spawn, r, bus, [330.0, 262.0, 220.0, 175.0][sp - 12], 0.14, d, 0.75, 0.2, 0.0, 0.5 - (sp - 12) as f32 * 0.3, 0.0);
                }
            }
            "mist" => {
                const CHORDS: &[(i32, [i32; 4])] = &[
                    (-12, [15, 19, 22, 26]), (-16, [8, 12, 15, 19]),
                    (-19, [5, 8, 12, 19]), (-17, [7, 12, 14, 17]),
                ];
                const KALIMBA: [i32; 8] = [7, 10, 12, 15, 17, 19, 22, 24];
                let root = 146.83f32;
                let (bass, ch) = CHORDS[((s >> 4) % 4) as usize];
                if sp == 0 {
                    smooth_osc(spawn, bus, semi(root, bass), 0.0, 0.0, Wave::Sine, 0.035, spb * 18.5, 2.0, 4.0, d, 0.0, 0.0, 0.7, FilterType::Lowpass, 0.0, 0.0, 0.0, false);
                    smooth_osc(spawn, bus, semi(root, bass + 12), 0.0, 0.0, Wave::Triangle, 0.035, spb * 18.5, 2.0, 4.0, d, 0.0, 0.0, 0.7, FilterType::Lowpass, 0.0, 0.0, 0.0, false);
                    let freqs: Vec<f32> = ch.iter().map(|&n| semi(root, n)).collect();
                    pad(spawn, bus, &freqs, 0.28, spb * 19.0, d, 3.0, 500.0, 1400.0, Wave::Sawtooth, 0.5);
                }
                if r.next_f32() < 0.2 + heat * 0.2 {
                    let step_delta = [-2, -1, -1, 1, 1, 2][r.index(6)];
                    self.mist_at = (self.mist_at + step_delta).clamp(0, KALIMBA.len() as i32 - 1);
                    let pan = r.range(-0.6, 0.6);
                    mallet(spawn, bus, semi(root * 2.0, KALIMBA[self.mist_at as usize]), 0.1, d, 5.4, 1.4, pan, 0.5, 0.45);
                }
                if sp == 0 && r.next_f32() < 0.4 {
                    let gd = d + r.range(0.0, spb * 4.0);
                    let gdur = r.range(5.0, 9.0);
                    let pan = r.range(-0.6, 0.6);
                    let f0 = r.range(350.0, 600.0);
                    let f1 = r.range(700.0, 1200.0);
                    smooth_noise(spawn, bus, f0, f1, 1.2, FilterType::Bandpass, 0.08, gdur, gdur * 0.4, gdur * 0.1, gd, pan, 0.5, r.next_f32());
                }
                if r.next_f32() < 0.18 * (1.0 - heat) {
                    let pan = r.range(-0.9, 0.9);
                    let cd = d + r.range(0.0, spb);
                    for i in 0..3 {
                        osc(spawn, bus, 4600.0, 0.0, 0.0, Wave::Sine, 0.016, 0.03, 0.005, 0.0, cd + i as f32 * 0.05, 0.0, 0.0, 0.7, FilterType::Lowpass, pan, 0.2, 0.0, false);
                    }
                }
                if r.next_f32() < 0.04 {
                    drip(spawn, r, bus, d);
                }
                if sp == 8 && r.next_f32() < 0.2 * (1.0 - heat) {
                    let bp = r.range(-0.8, 0.8);
                    bird(spawn, r, bus, d, bp);
                }
                if heat > 0.15 && sp % (if heat > 0.5 { 2 } else { 4 }) == 0 {
                    drum(spawn, r, bus, 62.0, 0.26 * heat, d, 0.7, 0.25, 0.0, 0.0, 0.0);
                    drum(spawn, r, bus, 58.0, 0.16 * heat, d + 0.22, 0.7, 0.25, 0.0, 0.0, 0.0);
                }
                if heat > 0.45 {
                    smooth_osc(spawn, bus, semi(root, bass + 12), 0.0, 0.0, Wave::Sawtooth, 0.05 * heat, spb * 0.95, 0.01, spb * 0.3, d, 700.0, 320.0, 0.7, FilterType::Lowpass, 0.0, 0.3, 0.0, false);
                }
            }
            "bayou" => {
                const ROOTS: [i32; 8] = [0, 0, 5, 0, 5, 5, 7, 0];
                const BASS: [i32; 4] = [0, 7, 10, 7];
                const BLUES: [i32; 9] = [0, 3, 5, 6, 7, 10, 12, 15, 17];
                let e = 164.81f32;
                let sp12 = (s % 12) as usize;
                let bar = ((s / 12) % 8) as usize;
                let rr = ROOTS[bar];
                if sp12 == 0 {
                    let ch = match rr {
                        5 => [5, 8, 12, 15],
                        7 => [7, 11, 14, 17],
                        _ => [3, 7, 10, 14],
                    };
                    let freqs: Vec<f32> = ch.iter().map(|&n| semi(e, n)).collect();
                    pad(spawn, bus, &freqs, 0.1, spb * 14.2, d, 0.8, 1200.0, 0.0, Wave::Triangle, 0.4);
                }
                if sp12 % 3 == 0 {
                    upright_bass(spawn, r, bus, semi(e / 2.0, rr + BASS[sp12 / 3]), 0.22, spb * 2.5, d);
                }
                if sp12 == 11 {
                    upright_bass(spawn, r, bus, semi(e / 2.0, rr + 5), 0.12, spb * 1.1, d);
                }
                if sp12 == 0 || sp12 == 6 || (heat > 0.35 && sp12 % 3 == 0) {
                    kick(spawn, r, bus, d, 0.45 + heat * 0.3);
                }
                if sp12 == 3 || sp12 == 9 {
                    noise(spawn, bus, 1800.0, 0.0, 0.6, FilterType::Bandpass, 0.05 + heat * 0.05, 0.2, 0.015, 0.0, d, 0.0, 0.2, r.next_f32());
                }
                if sp12 % 3 != 1 {
                    shaker(spawn, r, bus, if sp12 % 3 == 0 { 0.06 } else { 0.09 }, d, -0.3);
                }
                if sp12 % 3 != 1 && r.next_f32() < 0.3 {
                    let delta = [-2, -1, 1, 1, 2][r.index(5)];
                    self.bayou_at = (self.bayou_at + delta).clamp(0, BLUES.len() as i32 - 1);
                    let f = semi(e, BLUES[self.bayou_at as usize]);
                    let slide = r.next_f32() < 0.35;
                    let dur = r.range(0.6, 1.25);
                    plucked_dobro(spawn, r, bus, f, 0.20, dur, d, slide, 0.3, 0.26, 0.06);
                }
                // Bayou insects only (frogs are owned by ambience.rs to avoid double-layering)
                if sp12 == 0 && r.next_f32() < 0.45 * (1.0 - heat) {
                    let pan = r.range(-0.9, 0.9);
                    let fd = d + r.range(0.0, spb * 10.0);
                    for i in 0..3 {
                        smooth_osc(spawn, bus, 2250.0, 2950.0, 0.05, Wave::Sine, 0.032, 0.075, 0.008, 0.02, fd + i as f32 * 0.16, 0.0, 0.0, 0.7, FilterType::Lowpass, pan, 0.35, 0.0, false);
                    }
                }
                if r.next_f32() < 0.025 {
                    bubble(spawn, r, bus, d);
                }
                if heat > 0.5 && sp12 == 0 && bar % 2 == 0 {
                    smooth_osc(spawn, bus, semi(e / 4.0, rr + 1), semi(e / 4.0, rr), 0.2, Wave::Sawtooth, 0.12 * heat, spb * 10.0, 0.1, 0.0, d, 400.0, 0.0, 0.7, FilterType::Lowpass, 0.0, 0.0, 0.0, false);
                }
            }
            "temple" => {
                const CHORDS: [[i32; 4]; 4] = [[0, 4, 7, 12], [1, 5, 8, 13], [5, 8, 12, 17], [0, 4, 7, 12]];
                const DRONE: [i32; 4] = [-5, 0, 0, -12];
                const DRUM: [u8; 16] = [2, 0, 1, 0, 0, 0, 1, 0, 2, 0, 0, 0, 1, 0, 0, 0];
                const REED: &[(u64, i32, f32)] = &[
                    (0, 0, 4.0), (4, 1, 2.0), (6, 4, 2.0), (8, 5, 4.0), (12, 7, 4.0),
                    (16, 8, 6.0), (22, 7, 2.0), (24, 5, 4.0), (28, 4, 4.0), (32, 7, 4.0),
                    (36, 8, 2.0), (38, 7, 2.0), (40, 5, 2.0), (42, 4, 2.0), (44, 5, 4.0),
                    (48, 4, 4.0), (52, 1, 4.0), (56, 0, 8.0),
                ];
                const SPARKLE: [i32; 7] = [12, 16, 19, 22, 24, 28, 31];
                let root = 146.83f32;
                let bar = ((s >> 4) % 4) as usize;
                let part = (s >> 6) % 4;
                if sp % 4 == 0 {
                    let f = semi(root, DRONE[sp / 4]);
                    osc(spawn, bus, f, 0.0, 0.0, Wave::Sawtooth, 0.08, 3.2, 0.005, 0.0, d, f * 7.0, f * 1.5, 5.0, FilterType::Lowpass, if sp % 8 != 0 { 0.3 } else { -0.3 }, 0.45, 0.0, false);
                }
                if s % 64 == 0 {
                    bell(spawn, bus, semi(root, 12), 0.05, 7.0, d, 0.6);
                }
                if s % 64 == 32 {
                    let f = semi(root, 24);
                    smooth_osc(spawn, bus, f, 0.0, 0.0, Wave::Sine, 0.03, 8.0, 0.2, 0.0, d, 0.0, 0.0, 0.7, FilterType::Lowpass, -0.2, 0.6, 0.0, false);
                    smooth_osc(spawn, bus, f * 1.004, 0.0, 0.0, Wave::Sine, 0.03, 8.0, 0.2, 0.0, d, 0.0, 0.0, 0.7, FilterType::Lowpass, 0.2, 0.6, 0.0, false);
                }
                let k = DRUM[sp];
                if k == 2 {
                    drum(spawn, r, bus, 110.0, 0.2 + heat * 0.12, d, 0.62, 0.45, 0.0, 0.0, 0.35);
                } else if k == 1 && (heat > 0.2 || sp == 12) {
                    noise(spawn, bus, 3200.0, 0.0, 1.5, FilterType::Bandpass, 0.06 + heat * 0.05, 0.06, 0.002, 0.0, d, 0.3, 0.3, r.next_f32());
                } else if heat > 0.6 && sp % 2 == 1 {
                    noise(spawn, bus, 3200.0, 0.0, 1.5, FilterType::Bandpass, 0.025, 0.06, 0.002, 0.0, d, -0.3, 0.3, r.next_f32());
                }
                if part > 0 && sp == 0 {
                    let freqs: Vec<f32> = CHORDS[bar].iter().map(|&n| semi(root, n)).collect();
                    choir(spawn, bus, &freqs, 0.28, spb * 18.0, d);
                }
                if part >= 2 {
                    for &(st, off, len) in REED {
                        if st == s % 64 {
                            let f = semi(root * 2.0, off);
                            smooth_osc(spawn, bus, f * 0.97, f, 0.07, Wave::Sawtooth, 0.05, len * spb + 0.26, 0.04, len * spb * 0.7, d, f * 4.0, 0.0, 2.5, FilterType::Lowpass, 0.0, 0.35, 0.2, false);
                        }
                    }
                }
                if part == 3 && bar == 3 && sp >= 2 && sp % 2 == 0 {
                    let i = sp / 2 - 1;
                    if i < SPARKLE.len() {
                        mallet(spawn, bus, semi(root * 2.0, SPARKLE[i]), 0.035, d, 5.4, 1.6, (i as f32 - 3.0) / 4.0, 0.7, 0.5);
                    }
                }
                if r.next_f32() < 0.02 {
                    drip(spawn, r, bus, d);
                }
                if heat > 0.55 && sp == 0 && bar % 2 == 0 {
                    smooth_osc(spawn, bus, root / 2.0, 0.0, 0.0, Wave::Sawtooth, 0.09 * heat, spb * 26.0, 0.7, spb * 8.0, d, 300.0, 1000.0, 0.7, FilterType::Lowpass, 0.0, 0.4, 0.0, false);
                }
            }
            "magma" => {
                const TAIKO: [u8; 16] = [3, 0, 0, 0, 0, 0, 2, 0, 3, 0, 0, 1, 0, 0, 0, 0];
                const RIFF: &[(u64, i32, f32)] = &[
                    (0, 0, 3.0), (3, 0, 1.0), (4, 1, 2.0), (6, 0, 6.0), (12, 6, 2.0), (14, 5, 2.0),
                    (16, 0, 3.0), (19, 0, 1.0), (20, 1, 2.0), (22, 0, 6.0), (28, 3, 2.0), (30, 1, 2.0),
                ];
                const CHORDS: [[i32; 3]; 4] = [[0, 7, 12], [0, 7, 12], [-4, 3, 8], [1, 8, 13]];
                let e = 82.41f32;
                let bar = s >> 4;
                if s % 32 == 0 {
                    let pan = r.range(-0.4, 0.4);
                    smooth_noise(spawn, bus, 180.0, 90.0, 0.8, FilterType::Lowpass, 0.4, spb * 40.0, spb * 14.0, spb * 8.0, d, pan, 0.2, r.next_f32());
                    let freqs: Vec<f32> = CHORDS[((bar >> 1) % 4) as usize].iter().map(|&n| semi(e * 2.0, n)).collect();
                    pad(spawn, bus, &freqs, 0.18, spb * 36.0, d, 1.6, 350.0, 900.0, Wave::Sawtooth, 0.5);
                }
                let k = if TAIKO[sp] != 0 {
                    TAIKO[sp]
                } else if heat > 0.35 && sp >= 14 {
                    2
                } else if heat > 0.65 && sp % 2 == 0 {
                    1
                } else {
                    0
                };
                if k != 0 {
                    taiko(spawn, r, bus, k, d);
                }
                if sp == 4 || sp == 12 {
                    osc(spawn, bus, 900.0, 0.0, 0.0, Wave::Triangle, 0.05, 0.035, 0.005, 0.0, d, 0.0, 0.0, 0.7, FilterType::Lowpass, -0.2, 0.0, 0.0, false);
                }
                if s >= 32 {
                    for &(st, off, len) in RIFF {
                        if st == s % 32 {
                            smooth_osc(spawn, bus, semi(e, off), 0.0, 0.0, Wave::Sawtooth, 0.4, len * spb + 0.08, 0.005, len * spb * 0.7, d, 900.0, 300.0, 0.7, FilterType::Lowpass, 0.0, 0.0, 0.0, true);
                            smooth_osc(spawn, bus, semi(e / 2.0, off), 0.0, 0.0, Wave::Sine, 0.1, len * spb + 0.08, 0.005, len * spb * 0.7, d, 0.0, 0.0, 0.7, FilterType::Lowpass, 0.0, 0.0, 0.0, false);
                        }
                    }
                }
                if r.next_f32() < 0.07 {
                    bubble(spawn, r, bus, d);
                }
                if sp == 8 && r.next_f32() < 0.3 {
                    steam(spawn, r, bus, d);
                }
                if heat > 0.6 && sp == 12 && bar % 2 == 1 {
                    for n in [0, 6] {
                        osc(spawn, bus, semi(e * 4.0, n), 0.0, 0.0, Wave::Sawtooth, 0.06 * heat, spb * 3.0, 0.02, 0.0, d, 2200.0, 600.0, 0.7, FilterType::Lowpass, 0.0, 0.4, 0.0, false);
                    }
                }
            }
            "forge" => {
                const ROOTS: [i32; 4] = [0, 0, -4, -5];
                const BASS: [i32; 16] = [0, 0, 12, 0, 0, 0, 10, 0, 0, 0, 12, 0, 1, 0, 3, 0];
                const PAD: [[i32; 3]; 4] = [[0, 3, 7], [0, 3, 7], [-4, 0, 3], [-5, -1, 2]];
                const ARP: [i32; 8] = [0, 7, 12, 15, 12, 7, 15, 19];
                let a = 55.0f32;
                let bar = ((s >> 4) % 4) as usize;
                let rr = ROOTS[bar];
                let vel = 0.90 + r.next_f32() * 0.18;
                if sp % (if heat > 0.3 { 4 } else { 8 }) == 0 {
                    kick(spawn, r, bus, d, 0.62 * vel);
                }
                if sp == 4 || sp == 12 {
                    anvil(spawn, r, bus, d, if sp == 12 { 0.3 } else { -0.3 });
                }
                if sp == 6 || sp == 10 {
                    clunk(spawn, r, bus, d);
                }
                if sp == 14 {
                    noise(spawn, bus, 5200.0, 2600.0, 1.0, FilterType::Highpass, 0.045 * vel, 0.22, 0.02, 0.06, d, 0.4, 0.0, r.next_f32());
                }
                if sp % 2 == 0 {
                    shaker(spawn, r, bus, (0.045 + heat * 0.03) * vel, d, if sp % 4 == 0 { -0.45 } else { 0.45 });
                }
                // Warm muscular low industrial brass-bass pulse (replaces piercing q=7 acid saw!)
                let cut = 280.0 + 360.0 * (0.5 + 0.5 * (s as f32 / 64.0 * std::f32::consts::PI).sin()) + heat * 480.0;
                smooth_osc(spawn, bus, semi(a, rr + BASS[sp]), 0.0, 0.0, Wave::Sawtooth, 0.28 * vel, spb * 1.08, 0.008, spb * 0.42, d, cut * 1.7, cut * 0.6, 2.2, FilterType::Lowpass, 0.0, 0.08, 0.0, true);
                upright_bass(spawn, r, bus, semi(a, rr + BASS[sp]), 0.14 * vel, spb * 0.95, d);
                if sp == 0 {
                    let freqs: Vec<f32> = PAD[bar].iter().map(|&n| semi(a * 4.0, n)).collect();
                    bowed_pad(spawn, bus, &freqs, 0.14, spb * 18.5, d, 0.35, 650.0, 1050.0, 0.35);
                }
                if heat > 0.35 {
                    // Struck anvil-bell ostinato + low bone-horn accents (zero raw square waves!)
                    let af = semi(a * 4.0, rr + ARP[sp % 8]);
                    bell(spawn, bus, af, 0.042 * heat * vel, spb * 2.2, d, 0.35);
                    if sp == 0 || sp == 10 {
                        bone_horn(spawn, r, bus, semi(a * 2.0, rr + BASS[sp]), 0.11 * heat, spb * 4.0, d, if sp == 0 { -0.2 } else { 0.2 }, 0.30, 0.12);
                    }
                }
            }
            "boss" => {
                const CHORDS: [[i32; 3]; 8] = [
                    [0, 3, 7], [0, 3, 7], [-4, 0, 3], [-2, 2, 5],
                    [0, 3, 7], [1, 5, 8], [-4, 0, 3], [-5, -1, 2],
                ];
                const BASS: [i32; 16] = [0, 0, 12, 0, 0, 12, 0, 0, 12, 0, 0, 12, 0, 0, 12, 0];
                const STABS: [(usize, f32); 3] = [(0, 5.0), (6, 2.0), (10, 3.0)];
                const HORN: &[(u64, i32, f32)] = &[
                    (0, 0, 4.0), (4, 7, 6.0), (10, 5, 2.0), (12, 3, 4.0), (16, 2, 2.0), (18, 3, 2.0), (20, 7, 8.0), (28, 12, 4.0),
                    (32, 15, 6.0), (38, 14, 2.0), (40, 12, 4.0), (44, 10, 4.0), (48, 14, 8.0), (56, 12, 4.0), (60, 10, 4.0),
                    (64, 12, 8.0), (72, 15, 4.0), (76, 17, 4.0), (80, 20, 8.0), (88, 17, 4.0), (92, 13, 4.0),
                    (96, 15, 8.0), (104, 12, 4.0), (108, 10, 4.0), (112, 11, 8.0), (120, 14, 4.0), (124, 7, 4.0),
                ];
                let root = 146.83f32;
                let bar = ((s >> 4) % 8) as usize;
                let ch = CHORDS[bar];
                let rr = ch[0];
                let swing = if sp % 2 == 1 { spb * 0.06 } else { 0.0 };
                let ds = d + swing;
                let vel = 0.88 + r.next_f32() * 0.22;
                if s == 0 {
                    taiko(spawn, r, bus, 3, d);
                    noise(spawn, bus, 5000.0, 0.0, 1.0, FilterType::Highpass, 0.11, 2.2, 0.005, 0.0, d, 0.0, 0.45, r.next_f32());
                    osc(spawn, bus, 120.0, 30.0, 1.2, Wave::Sine, 0.36, 1.4, 0.005, 0.0, d, 0.0, 0.0, 0.7, FilterType::Lowpass, 0.0, 0.0, 0.0, false);
                }
                if sp % 4 == 0 || (heat > 0.5 && (sp == 10 || sp == 14)) {
                    kick(spawn, r, bus, ds, 0.82 * vel);
                }
                if sp == 4 || sp == 12 {
                    snare(spawn, r, bus, ds, 0.82 * vel);
                }
                // Tribal shaker + tom groove replacing fatiguing relentless 16th hi-hat
                if sp % 2 == 0 {
                    shaker(spawn, r, bus, (if sp % 4 == 2 { 0.11 } else { 0.06 }) * vel, ds, if sp % 4 == 0 { -0.35 } else { 0.35 });
                } else if heat > 0.45 && (sp == 7 || sp == 15) {
                    hat(spawn, r, bus, ds, 0.48 * vel);
                }
                if sp == 0 && bar % 2 == 0 {
                    taiko(spawn, r, bus, 3, ds);
                } else if sp == 6 || sp == 10 {
                    taiko(spawn, r, bus, if sp == 6 { 1 } else { 2 }, ds);
                }
                upright_bass(spawn, r, bus, semi(root / 4.0, rr + BASS[sp]), 0.24 * vel, spb * 1.15, ds);
                smooth_osc(spawn, bus, semi(root / 4.0, rr + BASS[sp]), 0.0, 0.0, Wave::Sawtooth, 0.20 * vel, spb * 0.95, 0.006, spb * 0.35, ds, 920.0, 340.0, 1.8, FilterType::Lowpass, 0.0, 0.0, 0.0, true);
                for &(st, len) in &STABS {
                    if st == sp {
                        let freqs: Vec<f32> = ch.iter().map(|&n| semi(root * 2.0, n)).collect();
                        bowed_pad(spawn, bus, &freqs, 0.15 * vel, len * spb + 0.14, ds, 0.025, 1600.0, 720.0, 0.30);
                    }
                }
                if (s >> 7) % 2 == 1 || heat > 0.5 {
                    for &(st, off, len) in HORN {
                        if st == s % 128 {
                            let f = semi(root * 2.0, off);
                            bone_horn(spawn, r, bus, f, 0.12 * vel, len * spb + 0.26, ds, -0.06, 0.34, 0.14);
                            if heat > 0.5 {
                                let f2 = semi(root, off);
                                bone_horn(spawn, r, bus, f2, 0.09 * heat * vel, len * spb + 0.26, ds, 0.08, 0.34, 0.10);
                            }
                        }
                    }
                }
                if heat > 0.5 && sp == 0 {
                    let freqs: Vec<f32> = ch.iter().map(|&n| semi(root, n)).collect();
                    choir(spawn, bus, &freqs, 0.2 * heat, spb * 17.5, d);
                }
                if bar == 7 && sp >= 12 {
                    drum(spawn, r, bus, [300.0, 240.0, 190.0, 150.0][sp - 12], 0.2, d, 0.75, 0.25, 0.0, 0.6 - (sp - 12) as f32 * 0.4, 0.0);
                }
                match boss_type {
                    Some(DinoType::Carnotaurus) => {
                        if sp % 4 == 3 {
                            drum(spawn, r, bus, 340.0, 0.08, d, 0.75, 0.08, 0.07, 0.3, 0.0);
                        }
                    }
                    Some(DinoType::King) => {
                        if s % 64 == 0 {
                            bell(spawn, bus, root, 0.06, 6.0, d, 0.6);
                        }
                        if sp == 0 && heat <= 0.5 {
                            let freqs: Vec<f32> = ch.iter().map(|&n| semi(root, n)).collect();
                            choir(spawn, bus, &freqs, 0.12, spb * 17.5, d);
                        }
                    }
                    Some(DinoType::Spino) => {
                        if sp == 4 || sp == 12 {
                            anvil(spawn, r, bus, d, if sp == 12 { 0.3 } else { -0.3 });
                        }
                        if sp == 6 {
                            clunk(spawn, r, bus, d);
                        }
                        if sp == 14 && bar % 2 == 1 {
                            steam(spawn, r, bus, d);
                        }
                    }
                    _ => {}
                }
            }
            "riff" => {
                // Fully converted to naturalistic prehistoric adventure instruments (ZERO square waves!)
                const PROG: [[i32; 3]; 4] = [[0, 7, 15], [-2, 5, 12], [3, 10, 15], [-4, 3, 14]];
                const BASS: [i32; 16] = [0, 0, 7, 0, 5, 0, 7, 3, 0, 0, 10, 0, 5, 7, 3, 0];
                const LEAD_A: [i32; 16] = [12, -1, 15, 12, 19, -1, 17, 15, 12, -1, 10, 12, 15, -1, 19, -1];
                const LEAD_B: [i32; 16] = [19, -1, 22, 19, 17, -1, 15, 17, 19, -1, 24, 22, 19, 17, 15, -1];
                const KICK: [u8; 16] = [1, 0, 0, 0, 0, 0, 1, 0, 1, 0, 0, 1, 0, 0, 1, 0];
                const SNARE: [u8; 16] = [0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 1];
                const SHAKER: [u8; 16] = [2, 1, 1, 1, 2, 1, 1, 1, 2, 1, 1, 2, 2, 1, 1, 1];
                let root = 55.0f32;
                let bar = ((s >> 4) % 4) as usize;
                let chord = PROG[bar];
                let swing = if sp % 2 == 1 { spb * 0.08 } else { 0.0 };
                let ds = d + swing;
                let vel = 0.88 + r.next_f32() * 0.22;
                let bf = semi(root, chord[0] + BASS[sp]);
                upright_bass(spawn, r, bus, bf, 0.22 * vel, spb * 1.15, ds);
                if sp % 8 == 0 {
                    smooth_osc(spawn, bus, bf * 0.5, 0.0, 0.0, Wave::Sine, 0.12, spb * 3.8, 0.015, spb * 1.8, ds, 0.0, 0.0, 0.7, FilterType::Lowpass, 0.0, 0.0, 0.0, false);
                }
                if sp == 0 {
                    let freqs: Vec<f32> = chord.iter().map(|&iv| semi(root * 2.0, iv)).collect();
                    bowed_pad(spawn, bus, &freqs, 0.11, spb * 9.2, d, 0.12, 950.0, 520.0, 0.28);
                }
                let l = if bar < 2 { LEAD_A[sp] } else { LEAD_B[sp] };
                if l >= 0 {
                    let f = semi(root * 4.0, l + chord[0]);
                    wood_marimba(spawn, r, bus, f, (0.14 + heat * 0.06) * vel, spb * 1.65, ds, if sp % 2 == 0 { -0.22 } else { 0.22 }, 0.22, 0.14);
                    plucked_dobro(spawn, r, bus, f * 0.5, (0.09 + heat * 0.05) * vel, spb * 1.35, ds + 0.008, sp == 4 || sp == 12, 0.18, 0.18, 0.08);
                    if heat > 0.35 && (sp == 0 || sp == 6 || sp == 12) {
                        bone_horn(spawn, r, bus, semi(root * 2.0, l + chord[0]), 0.09 * heat * vel, spb * 2.6, ds, 0.0, 0.28, 0.10);
                    }
                }
                if KICK[sp] != 0 {
                    kick(spawn, r, bus, ds, 0.85 * vel);
                }
                if SNARE[sp] != 0 {
                    drum(spawn, r, bus, 220.0, 0.20 * vel, ds, 0.72, 0.18, 0.10, -0.1, 0.12);
                }
                if SHAKER[sp] == 2 {
                    shaker(spawn, r, bus, 0.12 * vel, ds, 0.32);
                } else if SHAKER[sp] != 0 && heat > 0.25 {
                    shaker(spawn, r, bus, 0.065 * vel, ds, -0.32);
                }
                if bar == 3 && sp >= 13 {
                    let f = [165.0, 132.0, 98.0][sp - 13];
                    drum(spawn, r, bus, f, 0.24 * vel, ds, 0.65, 0.22, 0.05, (sp - 13) as f32 * 0.25 - 0.25, 0.15);
                }
                if heat > 0.55 && sp % 4 == 0 {
                    bone_horn(spawn, r, bus, semi(root, chord[0] + 7), 0.08 + 0.06 * (heat - 0.55), spb * 3.8, ds, -0.12, 0.26, 0.0);
                }
            }
            _ => {}
        }
    }
}

impl Default for MusicSequencer {
    fn default() -> Self {
        Self::new()
    }
}
