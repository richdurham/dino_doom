use std::f32::consts::{PI, TAU};

use crate::math::{clamp, Rng};

pub const SR: f32 = 44100.0;
pub const SR_F64: f64 = 44100.0;
pub const MAX_VOICES: usize = 256;
pub const MAX_DINO_BUSES: usize = 16;
pub const ECHO_BUF_LEN: usize = 88200; // 2.0 s @ 44.1 kHz

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wave {
    Sine,
    Square,
    Sawtooth,
    Triangle,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FilterType {
    Lowpass,
    Highpass,
    Bandpass,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BusTarget {
    Sfx,
    Music,
    Amb,
    Dino(usize),
}

#[derive(Debug, Clone, Copy, Default)]
pub struct Biquad {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
    z1: f32,
    z2: f32,
}

impl Biquad {
    pub fn set(&mut self, ft: FilterType, freq: f32, q: f32) {
        let f = clamp(freq, 20.0, SR * 0.45);
        let q = q.max(0.1);
        let w0 = TAU * f / SR;
        let cos_w0 = w0.cos();
        let sin_w0 = w0.sin();
        let alpha = sin_w0 / (2.0 * q);
        let a0 = 1.0 + alpha;
        let inv_a0 = 1.0 / a0;
        match ft {
            FilterType::Lowpass => {
                self.b0 = ((1.0 - cos_w0) * 0.5) * inv_a0;
                self.b1 = (1.0 - cos_w0) * inv_a0;
                self.b2 = self.b0;
            }
            FilterType::Highpass => {
                self.b0 = ((1.0 + cos_w0) * 0.5) * inv_a0;
                self.b1 = -(1.0 + cos_w0) * inv_a0;
                self.b2 = self.b0;
            }
            FilterType::Bandpass => {
                self.b0 = alpha * inv_a0;
                self.b1 = 0.0;
                self.b2 = -alpha * inv_a0;
            }
        }
        self.a1 = (-2.0 * cos_w0) * inv_a0;
        self.a2 = (1.0 - alpha) * inv_a0;
    }

    #[inline]
    pub fn tick(&mut self, x: f32) -> f32 {
        let y = self.b0 * x + self.z1;
        self.z1 = self.b1 * x - self.a1 * y + self.z2;
        self.z2 = self.b2 * x - self.a2 * y;
        if !y.is_finite() {
            self.z1 = 0.0;
            self.z2 = 0.0;
            return 0.0;
        }
        if self.z1.abs() < 1e-20 { self.z1 = 0.0; }
        if self.z2.abs() < 1e-20 { self.z2 = 0.0; }
        y
    }
}

#[derive(Debug, Clone, Copy)]
pub enum VoiceSource {
    Osc(Wave),
    Noise,
    RoarSample,
}

#[derive(Debug, Clone)]
pub struct VoiceParams {
    pub src: VoiceSource,
    pub f0: f32,
    pub f1: f32,
    pub gl_dur: f32,
    pub delay: f32,
    pub dur: f32,
    pub att: f32,
    pub hold: f32,
    pub vol: f32,
    pub cut0: f32,
    pub cut1: f32,
    pub cg_dur: f32,
    pub q: f32,
    pub ft: FilterType,
    pub vib_rate: f32,
    pub vib_depth: f32,
    pub am_rate: f32,
    pub am_depth: f32,
    pub pan: f32,
    pub wet: f32,
    pub echo: f32,
    pub drive: bool,
    pub bus: BusTarget,
    pub sample_rate_mult: f32,
    pub noise_offset: f32,
    pub linear_start: bool, // true = musicEnv (0 -> vol), false = tone/noiseHit
    pub smooth_release: bool,
}

impl Default for VoiceParams {
    fn default() -> Self {
        Self {
            src: VoiceSource::Osc(Wave::Sine),
            f0: 440.0,
            f1: 0.0,
            gl_dur: 0.0,
            delay: 0.0,
            dur: 0.3,
            att: 0.005,
            hold: 0.0,
            vol: 0.1,
            cut0: 0.0,
            cut1: 0.0,
            cg_dur: 0.0,
            q: 0.7,
            ft: FilterType::Lowpass,
            vib_rate: 0.0,
            vib_depth: 0.0,
            am_rate: 0.0,
            am_depth: 0.0,
            pan: 0.0,
            wet: 0.0,
            echo: 0.0,
            drive: false,
            bus: BusTarget::Sfx,
            sample_rate_mult: 1.0,
            noise_offset: 0.0,
            linear_start: true,
            smooth_release: false,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Voice {
    pub active: bool,
    pub src: VoiceSource,
    pub delay_left: u32,
    pub age: u32,
    pub total: u32,
    pub att_s: u32,
    pub hold_end_s: u32,
    pub vol: f32,
    pub f0: f32,
    pub f_ratio: f32,
    pub gl_s: u32,
    pub phase: f32,
    pub sample_pos: f32,
    pub sample_step: f32,
    pub noise_pos: usize,
    pub use_filter: bool,
    pub ft: FilterType,
    pub cut0: f32,
    pub cut_ratio: f32,
    pub cg_s: u32,
    pub q: f32,
    pub filter: Biquad,
    pub filter_upd: u8,
    pub vib_rate: f32,
    pub vib_depth: f32,
    pub am_rate: f32,
    pub am_depth: f32,
    pub pan_l: f32,
    pub pan_r: f32,
    pub wet: f32,
    pub echo: f32,
    pub drive: bool,
    pub bus: BusTarget,
    pub smooth_release: bool,
}

impl Default for Voice {
    fn default() -> Self {
        Self {
            active: false,
            src: VoiceSource::Osc(Wave::Sine),
            delay_left: 0,
            age: 0,
            total: 0,
            att_s: 1,
            hold_end_s: 1,
            vol: 0.0,
            f0: 440.0,
            f_ratio: 1.0,
            gl_s: 0,
            phase: 0.0,
            sample_pos: 0.0,
            sample_step: 1.0,
            noise_pos: 0,
            use_filter: false,
            ft: FilterType::Lowpass,
            cut0: 1000.0,
            cut_ratio: 1.0,
            cg_s: 0,
            q: 0.7,
            filter: Biquad::default(),
            filter_upd: 0,
            vib_rate: 0.0,
            vib_depth: 0.0,
            am_rate: 0.0,
            am_depth: 0.0,
            pan_l: 0.707,
            pan_r: 0.707,
            wet: 0.0,
            echo: 0.0,
            drive: false,
            bus: BusTarget::Sfx,
            smooth_release: false,
        }
    }
}

#[inline]
pub fn pan_gains(pan: f32) -> (f32, f32) {
    let p = clamp(pan, -1.0, 1.0);
    let ang = (p + 1.0) * 0.25 * std::f32::consts::PI;
    (ang.cos(), ang.sin())
}

#[inline]
fn poly_blep(t: f32, dt: f32) -> f32 {
    if t < dt {
        let u = t / dt;
        u + u - u * u - 1.0
    } else if t > 1.0 - dt {
        let u = (t - 1.0) / dt;
        u * u + u + u + 1.0
    } else {
        0.0
    }
}

impl Voice {
    pub fn init(&mut self, p: &VoiceParams, noise_len: usize, roar_sr: f32) {
        self.active = true;
        self.src = p.src;
        self.delay_left = (p.delay.max(0.0) * SR) as u32;
        self.age = 0;
        let dur = p.dur.max(p.att + 0.02).max(0.005);
        self.total = (dur * SR) as u32;
        self.att_s = ((p.att.max(0.0005) * SR) as u32).max(1);
        let hold = p.hold.max(0.0).min((dur - p.att - 0.01).max(0.0));
        self.hold_end_s = self.att_s + (hold * SR) as u32;
        self.vol = p.vol.max(0.0001);
        self.f0 = if p.f0.is_finite() && p.f0 > 1.0 {
            p.f0
        } else {
            1.0
        };
        if p.f1 > 0.0 && p.f1 != self.f0 {
            let f1 = p.f1.max(15.0);
            self.f_ratio = f1 / self.f0;
            self.gl_s = ((if p.gl_dur > 0.0 { p.gl_dur } else { dur }) * SR) as u32;
        } else {
            self.f_ratio = 1.0;
            self.gl_s = 0;
        }
        self.phase = 0.0;
        self.sample_pos = if matches!(p.src, VoiceSource::RoarSample) {
            (p.noise_offset.max(0.0) * roar_sr).max(0.0)
        } else {
            0.0
        };
        self.sample_step = (roar_sr / SR) * p.sample_rate_mult.max(0.1);
        self.noise_pos = ((p.noise_offset * SR) as usize) % noise_len.max(1);
        if p.cut0 > 0.0 {
            self.use_filter = true;
            self.ft = p.ft;
            self.cut0 = clamp(p.cut0, 20.0, SR * 0.45);
            if p.cut1 > 0.0 && p.cut1 != p.cut0 {
                let c1 = clamp(p.cut1, 20.0, SR * 0.45);
                self.cut_ratio = c1 / self.cut0;
                self.cg_s = ((if p.cg_dur > 0.0 { p.cg_dur } else { dur }) * SR) as u32;
            } else {
                self.cut_ratio = 1.0;
                self.cg_s = 0;
            }
            self.q = p.q.max(0.1);
            self.filter = Biquad::default();
            self.filter.set(self.ft, self.cut0, self.q);
            self.filter_upd = 0;
        } else {
            self.use_filter = false;
        }
        self.vib_rate = p.vib_rate;
        self.vib_depth = p.vib_depth;
        self.am_rate = p.am_rate;
        self.am_depth = p.am_depth;
        let (pl, pr) = pan_gains(p.pan);
        self.pan_l = pl;
        self.pan_r = pr;
        self.wet = p.wet;
        self.echo = p.echo;
        self.drive = p.drive;
        self.bus = p.bus;
        self.smooth_release = p.smooth_release;
    }

    /// Gracefully shorten a running voice so track switches crossfade cleanly.
    pub fn fade_out_within(&mut self, max_rem_secs: f32) {
        if !self.active {
            return;
        }
        let max_rem = (max_rem_secs.max(0.02) * SR) as u32;
        if self.delay_left > 0 {
            self.active = false;
            return;
        }
        let rem = self.total.saturating_sub(self.age);
        if rem > max_rem {
            // Compute current envelope gain so the fade continues seamlessly from the present level
            // instead of jumping back to 1.0 (decaying voices) or ramping up (attacking voices).
            let cur_env = if self.age < self.att_s {
                if self.smooth_release {
                    let u = self.age as f32 / self.att_s.max(1) as f32;
                    0.5 * (1.0 - (PI * u).cos())
                } else {
                    self.age as f32 / self.att_s.max(1) as f32
                }
            } else if self.age < self.hold_end_s {
                1.0
            } else {
                let dec_len = self.total.saturating_sub(self.hold_end_s).max(1) as f32;
                let u = ((self.age - self.hold_end_s) as f32 / dec_len).clamp(0.0, 1.0);
                if self.smooth_release {
                    (0.5 * PI * u).cos().powi(2)
                } else if matches!(self.src, VoiceSource::RoarSample) {
                    if rem < 441 { rem as f32 / 441.0 } else { 1.0 }
                } else {
                    (0.0001f32 / self.vol.max(0.01)).powf(u)
                }
            };
            self.vol *= cur_env.clamp(0.0, 1.0);
            self.att_s = 0;
            self.hold_end_s = self.age;
            self.total = self.age.saturating_add(max_rem);
            self.smooth_release = true;
        }
    }

    #[inline]
    pub fn render_sample(&mut self, noise: &[f32], roar: &[f32]) -> Option<f32> {
        if !self.active {
            return None;
        }
        if self.delay_left > 0 {
            self.delay_left -= 1;
            return None;
        }
        if self.age >= self.total {
            self.active = false;
            return None;
        }

        // Source sample
        let mut s = match self.src {
            VoiceSource::Osc(wave) => {
                let mut f = self.f0;
                if self.gl_s > 0 {
                    let u = (self.age as f32 / self.gl_s as f32).min(1.0);
                    f *= self.f_ratio.powf(u);
                }
                if self.vib_rate > 0.0 && self.vib_depth != 0.0 {
                    let t_s = self.age as f32 / SR;
                    f += self.f0 * self.vib_depth * (TAU * self.vib_rate * t_s).sin();
                }
                let f = f.max(10.0);
                let dt = (f / SR).min(0.45);
                let ph = self.phase;
                self.phase = (ph + dt).fract();
                match wave {
                    Wave::Sine => (ph * TAU).sin(),
                    Wave::Square => {
                        let raw = if ph < 0.5 { 1.0 } else { -1.0 };
                        raw + poly_blep(ph, dt) - poly_blep((ph + 0.5).fract(), dt)
                    }
                    Wave::Sawtooth => {
                        let raw = 2.0 * ph - 1.0;
                        raw - poly_blep(ph, dt)
                    }
                    Wave::Triangle => {
                        if ph < 0.5 {
                            4.0 * ph - 1.0
                        } else {
                            3.0 - 4.0 * ph
                        }
                    }
                }
            }
            VoiceSource::Noise => {
                let v = noise[self.noise_pos];
                self.noise_pos += 1;
                if self.noise_pos >= noise.len() {
                    self.noise_pos = 0;
                }
                v
            }
            VoiceSource::RoarSample => {
                let idx = self.sample_pos as usize;
                if idx + 1 >= roar.len() {
                    self.active = false;
                    return None;
                }
                let frac = self.sample_pos - idx as f32;
                let v = roar[idx] + (roar[idx + 1] - roar[idx]) * frac;
                let glide_mul = if self.gl_s > 0 {
                    let u = (self.age as f32 / self.gl_s as f32).min(1.0);
                    self.f_ratio.powf(u).clamp(0.2, 4.0)
                } else {
                    1.0
                };
                self.sample_pos += self.sample_step * glide_mul;
                v
            }
        };

        // Optional biquad filter (recomputed every 16 samples during sweeps for speed)
        if self.use_filter {
            if self.cg_s > 0 && self.filter_upd == 0 {
                let u = (self.age as f32 / self.cg_s as f32).min(1.0);
                self.filter.set(self.ft, self.cut0 * self.cut_ratio.powf(u), self.q);
            }
            self.filter_upd = (self.filter_upd + 1) & 15;
            s = self.filter.tick(s);
        }

        // Envelope
        let env = match self.src {
            VoiceSource::RoarSample => {
                if self.smooth_release {
                    if self.age < self.att_s {
                        let u = self.age as f32 / self.att_s as f32;
                        0.5 * (1.0 - (PI * u).cos())
                    } else if self.age < self.hold_end_s {
                        1.0
                    } else {
                        let dec_len = self.total.saturating_sub(self.hold_end_s).max(1) as f32;
                        let u = ((self.age - self.hold_end_s) as f32 / dec_len).clamp(0.0, 1.0);
                        (0.5 * PI * u).cos().powi(2)
                    }
                } else {
                    // Fade out the tail slightly
                    let rem = self.total.saturating_sub(self.age);
                    if rem < 441 { rem as f32 / 441.0 } else { 1.0 }
                }
            }
            _ => {
                if self.smooth_release {
                    if self.age < self.att_s {
                        let u = self.age as f32 / self.att_s as f32;
                        0.5 * (1.0 - (PI * u).cos())
                    } else if self.age < self.hold_end_s {
                        1.0
                    } else {
                        let dec_len = self.total.saturating_sub(self.hold_end_s).max(1) as f32;
                        let u = ((self.age - self.hold_end_s) as f32 / dec_len).clamp(0.0, 1.0);
                        (0.5 * PI * u).cos().powi(2)
                    }
                } else if self.age < self.att_s {
                    self.age as f32 / self.att_s as f32
                } else if self.age < self.hold_end_s {
                    1.0
                } else {
                    let dec_len = self.total.saturating_sub(self.hold_end_s).max(1) as f32;
                    let u = (self.age - self.hold_end_s) as f32 / dec_len;
                    // Exponential decay to 0.0001 / vol clamped nicely
                    (0.0001f32 / self.vol.max(0.01)).powf(u.clamp(0.0, 1.0))
                }
            }
        };

        let mut out = s * self.vol * env;
        if self.am_rate > 0.0 && self.am_depth > 0.0 {
            let t_s = self.age as f32 / SR;
            let am = 0.5 + 0.5 * (TAU * self.am_rate * t_s).sin();
            out *= (1.0 - self.am_depth) + self.am_depth * am;
        }
        self.age += 1;
        Some(out)
    }
}

#[derive(Debug, Clone)]
pub struct DinoBus {
    pub active: bool,
    pub dino_id: u32,
    pub x: f32,
    pub y: f32,
    pub gain: f32,
    pub target_gain: f32,
    pub pan: f32,
    pub target_pan: f32,
    pub cutoff: f32,
    pub target_cutoff: f32,
    pub until: f64,
    pub lp: Biquad,
    pub upd: u8,
}

impl Default for DinoBus {
    fn default() -> Self {
        let mut lp = Biquad::default();
        lp.set(FilterType::Lowpass, 14000.0, 0.707);
        Self {
            active: false,
            dino_id: 0,
            x: 0.0,
            y: 0.0,
            gain: 0.0,
            target_gain: 0.0,
            pan: 0.0,
            target_pan: 0.0,
            cutoff: 14000.0,
            target_cutoff: 14000.0,
            until: 0.0,
            lp,
            upd: 0,
        }
    }
}

/// Echo delay line with 2600 Hz lowpass darkening feedback.
pub struct EchoLine {
    buf_l: Vec<f32>,
    buf_r: Vec<f32>,
    idx: usize,
    pub delay_samples: usize,
    pub fb: f32,
    pub target_fb: f32,
    lp_l: Biquad,
    lp_r: Biquad,
}

impl EchoLine {
    pub fn new() -> Self {
        let mut lp_l = Biquad::default();
        let mut lp_r = Biquad::default();
        lp_l.set(FilterType::Lowpass, 2600.0, 0.707);
        lp_r.set(FilterType::Lowpass, 2600.0, 0.707);
        Self {
            buf_l: vec![0.0; ECHO_BUF_LEN],
            buf_r: vec![0.0; ECHO_BUF_LEN],
            idx: 0,
            delay_samples: (0.3 * SR) as usize,
            fb: 0.0,
            target_fb: 0.0,
            lp_l,
            lp_r,
        }
    }

    pub fn set_delay_secs(&mut self, secs: f32) {
        self.delay_samples = ((secs.clamp(0.01, 1.95) * SR) as usize).clamp(1, ECHO_BUF_LEN - 1);
    }

    #[inline]
    pub fn tick(&mut self, in_l: f32, in_r: f32) -> (f32, f32) {
        self.fb += (self.target_fb - self.fb) * 0.0005;
        let read_idx = (self.idx + ECHO_BUF_LEN - self.delay_samples) % ECHO_BUF_LEN;
        let mut yl = self.lp_l.tick(self.buf_l[read_idx]);
        let mut yr = self.lp_r.tick(self.buf_r[read_idx]);
        if !yl.is_finite() || yl.abs() < 1e-20 { yl = 0.0; }
        if !yr.is_finite() || yr.abs() < 1e-20 { yr = 0.0; }
        let mut wl = in_l + yl * self.fb;
        let mut wr = in_r + yr * self.fb;
        if !wl.is_finite() || wl.abs() < 1e-20 { wl = 0.0; }
        if !wr.is_finite() || wr.abs() < 1e-20 { wr = 0.0; }
        self.buf_l[self.idx] = wl;
        self.buf_r[self.idx] = wr;
        self.idx = (self.idx + 1) % ECHO_BUF_LEN;
        (yl, yr)
    }
}

impl Default for EchoLine {
    fn default() -> Self {
        Self::new()
    }
}

/// Lightweight dark Schroeder/Freeverb (4 damped combs + 2 allpasses per channel).
/// Runs in O(1) per sample (~0.2% CPU on old hardware).
struct Comb {
    buf: Vec<f32>,
    idx: usize,
    filter_store: f32,
}

impl Comb {
    fn new(len: usize) -> Self {
        Self {
            buf: vec![0.0; len],
            idx: 0,
            filter_store: 0.0,
        }
    }

    #[inline]
    fn tick(&mut self, input: f32, feedback: f32, damp: f32) -> f32 {
        let mut out = self.buf[self.idx];
        if !out.is_finite() || out.abs() < 1e-20 {
            out = 0.0;
        }
        let mut fs = out * (1.0 - damp) + self.filter_store * damp;
        if !fs.is_finite() || fs.abs() < 1e-20 {
            fs = 0.0;
        }
        self.filter_store = fs;
        let mut w = input + self.filter_store * feedback;
        if !w.is_finite() || w.abs() < 1e-20 {
            w = 0.0;
        }
        self.buf[self.idx] = w;
        self.idx += 1;
        if self.idx >= self.buf.len() {
            self.idx = 0;
        }
        out
    }
}

struct Allpass {
    buf: Vec<f32>,
    idx: usize,
}

impl Allpass {
    fn new(len: usize) -> Self {
        Self {
            buf: vec![0.0; len],
            idx: 0,
        }
    }

    #[inline]
    fn tick(&mut self, input: f32) -> f32 {
        let mut bufout = self.buf[self.idx];
        if !bufout.is_finite() || bufout.abs() < 1e-20 {
            bufout = 0.0;
        }
        let out = -input + bufout;
        let mut w = input + bufout * 0.5;
        if !w.is_finite() || w.abs() < 1e-20 {
            w = 0.0;
        }
        self.buf[self.idx] = w;
        self.idx += 1;
        if self.idx >= self.buf.len() {
            self.idx = 0;
        }
        out
    }
}

pub struct Reverb {
    combs_l: [Comb; 4],
    combs_r: [Comb; 4],
    ap_l: [Allpass; 2],
    ap_r: [Allpass; 2],
}

impl Reverb {
    pub fn new() -> Self {
        Self {
            combs_l: [
                Comb::new(1557),
                Comb::new(1617),
                Comb::new(1491),
                Comb::new(1422),
            ],
            combs_r: [
                Comb::new(1580),
                Comb::new(1640),
                Comb::new(1514),
                Comb::new(1445),
            ],
            ap_l: [Allpass::new(225), Allpass::new(556)],
            ap_r: [Allpass::new(248), Allpass::new(579)],
        }
    }

    #[inline]
    pub fn tick(&mut self, in_l: f32, in_r: f32) -> (f32, f32) {
        let inp = (in_l + in_r) * 0.08;
        let fb = 0.87;
        let damp = 0.35;
        let mut out_l = 0.0f32;
        let mut out_r = 0.0f32;
        for c in &mut self.combs_l {
            out_l += c.tick(inp, fb, damp);
        }
        for c in &mut self.combs_r {
            out_r += c.tick(inp, fb, damp);
        }
        for ap in &mut self.ap_l {
            out_l = ap.tick(out_l);
        }
        for ap in &mut self.ap_r {
            out_r = ap.tick(out_r);
        }
        (out_l, out_r)
    }
}

impl Default for Reverb {
    fn default() -> Self {
        Self::new()
    }
}

pub fn make_noise_buffer(secs: f32, seed: u32) -> Vec<f32> {
    let n = (SR * secs) as usize;
    let mut rng = Rng::new(seed);
    let mut buf = Vec::with_capacity(n);
    for _ in 0..n {
        buf.push(rng.next_f32() * 2.0 - 1.0);
    }
    buf
}
