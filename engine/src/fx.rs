//! DRIFT FX chain — original AC3 DSP.
//!
//! Chain: sampler sum (+ authored layer blend, + sub oscillator)
//! -> drive -> resonant ladder filter (cutoff driven per block by the
//! wrapper: base x bright macro x key track x velocity x filter-env
//! follower x LFO) -> tone shelves -> ensemble -> chorus -> phaser
//! -> LFO pan -> tempo feedback delay -> reverb (+ shimmer feed)
//! -> width / mono-below -> output gain -> soft ceiling.
//!
//! The ladder, biquad shelves, drive shape and width/mono blocks are
//! the family's proven DSP (A.C.3. BASS lineage); the modulated
//! delays, phaser, feedback delay and the comb/allpass reverb are
//! written for DRIFT.

pub const SR: f32 = 44_100.0;

// ---------------------------------------------------------------- ladder
/// Four-pole ladder (TPT one-poles + feedback), resonance 0..1.
pub struct Ladder {
    s: [[f32; 4]; 2],
    g: f32,
    k: f32,
}
impl Ladder {
    pub fn new() -> Self { Self { s: [[0.0; 4]; 2], g: 0.5, k: 0.6 } }
    pub fn set(&mut self, hz: f32, resonance: f32) {
        let hz = hz.clamp(30.0, 18_000.0);
        let t = (std::f32::consts::PI * hz / SR).tan();
        self.g = t / (1.0 + t);
        self.k = resonance.clamp(0.0, 1.0) * 3.5;
    }
    #[inline]
    pub fn tick(&mut self, x: f32, ch: usize) -> f32 {
        let s = &mut self.s[ch];
        let inp = x - self.k * s[3];
        let g = self.g;
        s[0] += g * (inp - s[0]);
        s[1] += g * (s[0] - s[1]);
        s[2] += g * (s[1] - s[2]);
        s[3] += g * (s[2] - s[3]);
        s[3]
    }
}

// ---------------------------------------------------------------- biquad
#[derive(Clone, Copy)]
pub struct Biquad { b: [f32; 3], a: [f32; 2], x1: f32, x2: f32, y1: f32, y2: f32 }
impl Biquad {
    pub fn new() -> Self { Self { b: [1.0, 0.0, 0.0], a: [0.0, 0.0], x1: 0.0, x2: 0.0, y1: 0.0, y2: 0.0 } }
    pub fn low_shelf(&mut self, hz: f32, db: f32) { self.shelf(hz, db, true); }
    pub fn high_shelf(&mut self, hz: f32, db: f32) { self.shelf(hz, db, false); }
    fn shelf(&mut self, hz: f32, db: f32, low: bool) {
        let a_ = 10.0f32.powf(db / 40.0);
        let w = 2.0 * std::f32::consts::PI * hz / SR;
        let (sw, cw) = (w.sin(), w.cos());
        let alpha = sw / 2.0 * ((std::f32::consts::LN_2 / 2.0) * (2.0f32).sqrt()).sqrt();
        let tsq = 2.0 * a_.sqrt() * alpha;
        let (b0, b1, b2, a0, a1, a2) = if low {
            (a_ * ((a_ + 1.0) - (a_ - 1.0) * cw + tsq),
             2.0 * a_ * ((a_ - 1.0) - (a_ + 1.0) * cw),
             a_ * ((a_ + 1.0) - (a_ - 1.0) * cw - tsq),
             (a_ + 1.0) + (a_ - 1.0) * cw + tsq,
             -2.0 * ((a_ - 1.0) + (a_ + 1.0) * cw),
             (a_ + 1.0) + (a_ - 1.0) * cw - tsq)
        } else {
            (a_ * ((a_ + 1.0) + (a_ - 1.0) * cw + tsq),
             -2.0 * a_ * ((a_ - 1.0) + (a_ + 1.0) * cw),
             a_ * ((a_ + 1.0) + (a_ - 1.0) * cw - tsq),
             (a_ + 1.0) - (a_ - 1.0) * cw + tsq,
             2.0 * ((a_ - 1.0) - (a_ + 1.0) * cw),
             (a_ + 1.0) + (a_ - 1.0) * cw - tsq)
        };
        self.b = [b0 / a0, b1 / a0, b2 / a0];
        self.a = [a1 / a0, a2 / a0];
    }
    #[inline]
    pub fn tick(&mut self, x: f32) -> f32 {
        let y = self.b[0] * x + self.b[1] * self.x1 + self.b[2] * self.x2
            - self.a[0] * self.y1 - self.a[1] * self.y2;
        self.x2 = self.x1; self.x1 = x; self.y2 = self.y1; self.y1 = y;
        y
    }
}

// ---------------------------------------------------------------- drive
/// Soft-clip drive (the family's tanh shape at fixed mid character).
#[derive(Clone, Copy)]
pub struct DriveCoeffs { d: f32, denom: f32, gain: f32 }
pub fn drive_coeffs(amount: f32) -> Option<DriveCoeffs> {
    if amount <= 0.001 { return None; }
    let d = 1.0 + amount * 22.0;
    Some(DriveCoeffs { d, denom: (d * 0.762).tanh().max(0.2), gain: 1.0 / (1.0 + amount * 0.35) })
}
#[inline]
pub fn drive_apply(x: f32, c: Option<DriveCoeffs>) -> f32 {
    match c { None => x, Some(c) => ((c.d * x).tanh() / c.denom) * c.gain }
}

// ---------------------------------------------------------------- modulated delay (ensemble / chorus)
/// Stereo modulated delay with per-channel LFO phase offset and a
/// touch of feedback. Used twice: the slow, deep ENSEMBLE and the
/// CHORUS proper.
pub struct ModDelay {
    buf: [[f32; 8192]; 2],
    w: usize,
    phase: f32,
}
impl ModDelay {
    pub fn new() -> Self { Self { buf: [[0.0; 8192]; 2], w: 0, phase: 0.0 } }
    #[inline]
    fn read(buf: &[f32; 8192], w: usize, delay: f32) -> f32 {
        let pos = (w as f32 - delay).rem_euclid(8192.0);
        // f32 rem_euclid can return exactly 8192.0 (ulp rounding just
        // below the modulus) — mask the index, never trust the floor.
        let i = (pos.floor() as usize) & 8191;
        let fr = pos - pos.floor();
        buf[i] * (1.0 - fr) + buf[(i + 1) & 8191] * fr
    }
    #[inline]
    pub fn tick(&mut self, l: f32, r: f32, rate_hz: f32, base_ms: f32, depth_ms: f32, fb: f32, mix: f32) -> (f32, f32) {
        self.phase += 2.0 * std::f32::consts::PI * rate_hz / SR;
        if self.phase > 2.0 * std::f32::consts::PI { self.phase -= 2.0 * std::f32::consts::PI; }
        let dl = (base_ms + depth_ms * self.phase.sin()) * SR / 1000.0;
        let dr = (base_ms + depth_ms * (self.phase + 1.9).sin()) * SR / 1000.0;
        let wl = Self::read(&self.buf[0], self.w, dl);
        let wr = Self::read(&self.buf[1], self.w, dr);
        self.buf[0][self.w] = l + wl * fb;
        self.buf[1][self.w] = r + wr * fb;
        self.w = (self.w + 1) & 8191;
        if mix <= 0.001 { (l, r) } else { (l + wl * mix * 0.7, r + wr * mix * 0.7) }
    }
}

// ---------------------------------------------------------------- phaser
/// Four first-order allpass stages per channel, LFO-swept, feedback.
pub struct Phaser {
    x1: [[f32; 4]; 2],
    y1: [[f32; 4]; 2],
    fb: [f32; 2],
    phase: f32,
}
impl Phaser {
    pub fn new() -> Self { Self { x1: [[0.0; 4]; 2], y1: [[0.0; 4]; 2], fb: [0.0; 2], phase: 0.0 } }
    #[inline]
    pub fn tick(&mut self, l: f32, r: f32, rate_hz: f32, mix: f32) -> (f32, f32) {
        self.phase += 2.0 * std::f32::consts::PI * rate_hz / SR;
        if self.phase > 2.0 * std::f32::consts::PI { self.phase -= 2.0 * std::f32::consts::PI; }
        if mix <= 0.001 { return (l, r); }
        let sweep = 0.5 + 0.5 * self.phase.sin(); // 0..1
        let fc = 250.0 * (2400.0f32 / 250.0).powf(sweep);
        let t = (std::f32::consts::PI * fc / SR).tan();
        let a = (1.0 - t) / (1.0 + t);
        let mut out = [l, r];
        for ch in 0..2 {
            let mut x = out[ch] + self.fb[ch] * 0.35;
            for st in 0..4 {
                let y = a * x + self.x1[ch][st] - a * self.y1[ch][st];
                self.x1[ch][st] = x;
                self.y1[ch][st] = y;
                x = y;
            }
            self.fb[ch] = x;
            out[ch] += (x - out[ch]) * mix;
        }
        (out[0], out[1])
    }
}

// ---------------------------------------------------------------- feedback delay
/// Stereo tempo delay: independent lines, gentle low-pass in the
/// feedback path so repeats darken like tape.
pub struct FeedbackDelay {
    buf: [Vec<f32>; 2],
    w: usize,
    lp: [f32; 2],
}
pub const DELAY_MAX: usize = 132_300; // 3 s at 44.1 kHz
impl FeedbackDelay {
    pub fn new() -> Self {
        Self { buf: [vec![0.0; DELAY_MAX], vec![0.0; DELAY_MAX]], w: 0, lp: [0.0; 2] }
    }
    #[inline]
    fn read(buf: &[f32], w: usize, delay: f32) -> f32 {
        let pos = (w as f32 - delay).rem_euclid(DELAY_MAX as f32);
        let i = (pos.floor() as usize).min(DELAY_MAX - 1);
        let fr = pos - pos.floor();
        buf[i] * (1.0 - fr) + buf[(i + 1) % DELAY_MAX] * fr
    }
    #[inline]
    pub fn tick(&mut self, l: f32, r: f32, time_s: f32, fb: f32, mix: f32) -> (f32, f32) {
        let d = (time_s * SR).clamp(32.0, (DELAY_MAX - 2) as f32);
        let wl = Self::read(&self.buf[0], self.w, d);
        let wr = Self::read(&self.buf[1], self.w, d * 0.997);
        self.lp[0] += 0.32 * (wl - self.lp[0]);
        self.lp[1] += 0.32 * (wr - self.lp[1]);
        self.buf[0][self.w] = l + self.lp[0] * fb;
        self.buf[1][self.w] = r + self.lp[1] * fb;
        self.w = (self.w + 1) % DELAY_MAX;
        if mix <= 0.001 { (l, r) } else { (l + wl * mix, r + wr * mix) }
    }
}

// ---------------------------------------------------------------- shimmer pitch shift
/// Cheap octave-up: a 2048-frame windowed delay line read at 2x with
/// two crossfading heads. Fed with the reverb's input signal, its
/// output goes back into the reverb — the classic shimmer halo.
pub struct OctaveUp {
    buf: [f32; 4096],
    w: usize,
    phase: f32, // 0..1 through the window
}
const SHIM_WIN: f32 = 2048.0;
impl OctaveUp {
    pub fn new() -> Self { Self { buf: [0.0; 4096], w: 0, phase: 0.0 } }
    #[inline]
    fn read(&self, pos: f32) -> f32 {
        let p = pos.rem_euclid(4096.0);
        let i = (p.floor() as usize) & 4095;
        let fr = p - p.floor();
        self.buf[i] * (1.0 - fr) + self.buf[(i + 1) & 4095] * fr
    }
    #[inline]
    pub fn tick(&mut self, x: f32) -> f32 {
        self.buf[self.w] = x;
        // Head A reads at 2x starting SHIM_WIN behind; head B offset by
        // half a window; Hann crossfade between them.
        let base = self.w as f32 - SHIM_WIN + self.phase * SHIM_WIN;
        let a = self.read(base);
        let b = self.read(base - SHIM_WIN * 0.5);
        let t = self.phase;
        let wa = 0.5 - 0.5 * (2.0 * std::f32::consts::PI * t).cos();
        let out = a * wa + b * (1.0 - wa);
        self.w = (self.w + 1) & 4095;
        self.phase += 1.0 / SHIM_WIN;
        if self.phase >= 1.0 { self.phase -= 1.0; }
        out
    }
}

// ---------------------------------------------------------------- reverb
/// Freeverb-class reverb: 8 damped combs + 4 allpasses per channel.
/// `size` scales the comb lengths; `decay_s` sets the comb feedback
/// for roughly that T60; a low-pass in each comb damps the tail.
pub struct Reverb {
    comb_y: [[f32; 8]; 2],
    comb_buf: [[Vec<f32>; 8]; 2],
    comb_len: [usize; 8],
    comb_idx: [usize; 8],
    ap_buf: [[Vec<f32>; 4]; 2],
    ap_len: [usize; 4],
    ap_idx: [usize; 4],
}
const COMB_BASE: [usize; 8] = [1116, 1188, 1277, 1356, 1422, 1491, 1557, 1617];
const AP_BASE: [usize; 4] = [556, 441, 341, 225];
impl Reverb {
    pub fn new() -> Self {
        // Every comb / allpass owns its buffer outright — sharing one
        // flat buffer across different lengths cross-couples the
        // loops and the reverb runs away (found by the battery).
        Self {
            comb_y: [[0.0; 8]; 2],
            comb_buf: [
                [vec![0.0; 2600], vec![0.0; 2600], vec![0.0; 2600], vec![0.0; 2600],
                 vec![0.0; 2600], vec![0.0; 2600], vec![0.0; 2600], vec![0.0; 2600]],
                [vec![0.0; 2600], vec![0.0; 2600], vec![0.0; 2600], vec![0.0; 2600],
                 vec![0.0; 2600], vec![0.0; 2600], vec![0.0; 2600], vec![0.0; 2600]],
            ],
            comb_len: COMB_BASE, comb_idx: [0; 8],
            ap_buf: [
                [vec![0.0; 900], vec![0.0; 900], vec![0.0; 900], vec![0.0; 900]],
                [vec![0.0; 900], vec![0.0; 900], vec![0.0; 900], vec![0.0; 900]],
            ],
            ap_len: AP_BASE, ap_idx: [0; 4],
        }
    }
    pub fn set_size(&mut self, size: f32) {
        let f = 0.6 + 0.9 * size.clamp(0.0, 1.0);
        for i in 0..8 { self.comb_len[i] = ((COMB_BASE[i] as f32 * f) as usize).max(64); }
        for i in 0..4 { self.ap_len[i] = ((AP_BASE[i] as f32 * (0.7 + 0.6 * size.clamp(0.0, 1.0))) as usize).max(32); }
    }
    #[inline]
    pub fn tick(&mut self, l: f32, r: f32, decay_s: f32, mix: f32, shim_l: f32, shim_r: f32, shim_amt: f32) -> (f32, f32) {
        if mix <= 0.001 && shim_amt <= 0.001 { return (l, r); }
        // comb feedback for ~decay_s T60 at the mean comb length
        let fb = (1.0 - 0.42 / (1.0 + decay_s.max(0.1) * 0.9)).clamp(0.35, 0.96);
        let inp = [l + shim_l * shim_amt * 0.5, r + shim_r * shim_amt * 0.5];
        let mut comb_idx = [0usize; 8]; let mut ap_idx = [0usize; 4];
        for i in 0..8 { comb_idx[i] = self.comb_idx[i] % self.comb_len[i]; }
        for i in 0..4 { ap_idx[i] = self.ap_idx[i] % self.ap_len[i]; }
        let mut wet = [0.0f32; 2];
        for ch in 0..2 {
            let mut acc = 0.0f32;
            for i in 0..8 {
                let idx = comb_idx[i];
                let buf = &mut self.comb_buf[ch][i];
                let y = buf[idx];
                // damped feedback: one-pole low-pass in the loop
                self.comb_y[ch][i] += 0.28 * (y - self.comb_y[ch][i]);
                buf[idx] = inp[ch] * 0.22 + self.comb_y[ch][i] * fb;
                acc += y;
            }
            wet[ch] = acc * 0.16;
            for i in 0..4 {
                let idx = ap_idx[i];
                let buf = &mut self.ap_buf[ch][i];
                let y = buf[idx];
                buf[idx] = wet[ch] + y * 0.5;
                wet[ch] = y - wet[ch] * 0.5;
            }
        }
        for i in 0..8 { self.comb_idx[i] += 1; }
        for i in 0..4 { self.ap_idx[i] += 1; }
        (l + wet[0] * mix, r + wet[1] * mix)
    }
}

// ---------------------------------------------------------------- chain state
pub struct FxChain {
    pub ladder: Ladder,
    pub layer_lp: [f32; 2],
    pub bass_sh: [Biquad; 2],
    pub treb_sh: [Biquad; 2],
    pub ensemble: ModDelay,
    pub chorus: ModDelay,
    pub phaser: Phaser,
    pub delay: FeedbackDelay,
    pub reverb: Reverb,
    pub shimmer: [OctaveUp; 2],
    side_lp: [f32; 2],
    dc: [f32; 2], dc_a: f32, mono_hz_cache: f32, mono_a: f32,
}

impl FxChain {
    pub fn new() -> Self {
        Self {
            ladder: Ladder::new(),
            layer_lp: [0.0; 2],
            bass_sh: [Biquad::new(), Biquad::new()],
            treb_sh: [Biquad::new(), Biquad::new()],
            ensemble: ModDelay::new(),
            chorus: ModDelay::new(),
            phaser: Phaser::new(),
            delay: FeedbackDelay::new(),
            reverb: Reverb::new(),
            shimmer: [OctaveUp::new(), OctaveUp::new()],
            side_lp: [0.0; 2],
            dc: [0.0; 2], dc_a: 1.0 - (-2.0 * std::f32::consts::PI * 8.0 / SR).exp(), mono_hz_cache: f32::NAN, mono_a: 0.0,
        }
    }
    pub fn set_tone(&mut self, tone: f32) {
        // tone 0..1, 0.5 neutral: treble shelf +/-6 dB, bass shelf -/+3 dB
        let t = (tone - 0.5) * 2.0;
        for ch in 0..2 {
            self.bass_sh[ch].low_shelf(140.0, -t * 3.0);
            self.treb_sh[ch].high_shelf(6200.0, t * 6.0);
        }
    }
    /// One-pole low-pass for the layer blend (sits darker than the main).
    #[inline]
    pub fn layer_coeff(hz: f32) -> f32 { 1.0 - (-2.0 * std::f32::consts::PI * hz.clamp(100.0, 12000.0) / SR).exp() }
    #[inline]
    pub fn layer_tick_a(&mut self, x: f32, ch: usize, a: f32) -> f32 {
        self.layer_lp[ch] += a * (x - self.layer_lp[ch]);
        self.layer_lp[ch]
    }
    /// Width (0..2) + mono-below (Hz; <= 0 bypasses) on a stereo frame.
    #[inline]
    pub fn width_mono(&mut self, l: f32, r: f32, width: f32, mono_hz: f32) -> (f32, f32) {
        let mid = (l + r) * 0.5;
        let mut side = (l - r) * 0.5 * width;
        if mono_hz > 1.0 {
            if mono_hz != self.mono_hz_cache { self.mono_hz_cache = mono_hz; self.mono_a = 1.0 - (-2.0 * std::f32::consts::PI * mono_hz / SR).exp(); }
            let a = self.mono_a;
            self.side_lp[0] += a * (side - self.side_lp[0]);
            side -= self.side_lp[0];
        }
        (mid + side, mid - side)
    }
    #[inline]
    pub fn dc_block(&mut self, x: f32, ch: usize) -> f32 {
        self.dc[ch] += self.dc_a * (x - self.dc[ch]);
        x - self.dc[ch]
    }
}
