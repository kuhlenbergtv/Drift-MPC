//! DRIFT engine — AC3 Technologies.
//!
//! A pad instrument: 256 categorized presets over AC3's own
//! engine-rendered pool (16 instruments, minor-third grid, back-half
//! loops), played through the vendored sampler-core. One core engine
//! carries the main voice; a second carries the authored Layer Mix
//! blend (the same pool instrument, detuned and darkened — v1 has no
//! two-Part Multi). Around the core: sub oscillator, drive, a
//! resonant ladder filter with envelope/LFO/key/velocity tracking,
//! ensemble + chorus + phaser, tempo feedback delay, a comb/allpass
//! reverb with an octave-up shimmer feed, width/mono-below, and the
//! four face macros (Bright / Shape / Time / Drift).
//!
//! C ABI mirrors the family contract: drift_create / _destroy /
//! _midi / _set_param / _get_param / _render / _song_pos.

mod fx;
mod programs;

use fx::{drive_apply, drive_coeffs, FxChain};
use nih_plug::prelude::NoteEvent;
use programs::{Program, BANKS, CATEGORIES, CAT_INSTRUMENTS, PROGRAMS};
use sampler_core::{CoreParams, Engine, Instrument};
use std::ffi::{c_char, c_int, c_void, CStr};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Condvar, Mutex};

const HOST_RATE: f32 = 44_100.0;
pub const DELAY_DIVS: [&str; 7] = ["1/8", "3/16", "1/4", "3/8", "1/2", "3/4", "1/1"];
const DELAY_BEATS: [f64; 7] = [0.5, 0.75, 1.0, 1.5, 2.0, 3.0, 4.0];
pub const MOVEMENTS: [&str; 3] = ["Slow Swell", "Sub Pulse", "Wide Ensemble"];

// ------------------------------------------------------------ sound state
/// Every user-facing sound value of one preset, in plan units. The
/// A/B slots snapshot this whole struct.
#[derive(Clone, Copy)]
pub struct Sound {
    pub cutoff: f32, pub resonance: f32, pub filter_env: f32,
    pub attack: f32, pub decay: f32, pub sustain: f32, pub release: f32,
    pub detune: f32, pub ensemble_mix: f32, pub ensemble_rate: f32,
    pub lfo_rate: f32, pub lfo_filter: f32, pub lfo_pan: f32,
    pub vel_bright: f32, pub key_track: f32, pub glide: f32, pub tone: f32,
    pub chorus_mix: f32, pub chorus_rate: f32,
    pub mod2_mix: f32, pub mod2_rate: f32,
    pub delay_time: usize, pub delay_fb: f32, pub delay_mix: f32,
    pub reverb_size: f32, pub reverb_decay: f32, pub reverb_mix: f32,
    pub shimmer: f32, pub width: f32, pub mono_below: f32,
    pub drive: f32, pub sub_level: f32, pub output_db: f32, pub layer_mix: f32,
    pub macro_bright: f32, pub macro_shape: f32, pub macro_time: f32, pub macro_drift: f32,
    pub movement: usize,
}

impl Sound {
    fn from_program(p: &Program) -> Sound {
        Sound {
            cutoff: p.cutoff, resonance: p.resonance, filter_env: p.filter_env,
            attack: p.attack, decay: p.decay, sustain: p.sustain, release: p.release,
            detune: p.detune, ensemble_mix: p.ensemble_mix, ensemble_rate: p.ensemble_rate,
            lfo_rate: p.lfo_rate, lfo_filter: p.lfo_filter, lfo_pan: p.lfo_pan,
            vel_bright: p.vel_bright, key_track: p.key_track, glide: p.glide, tone: p.tone,
            chorus_mix: p.chorus_mix, chorus_rate: p.chorus_rate,
            mod2_mix: p.mod2_mix, mod2_rate: p.mod2_rate,
            delay_time: p.delay_time, delay_fb: p.delay_fb, delay_mix: p.delay_mix,
            reverb_size: p.reverb_size, reverb_decay: p.reverb_decay, reverb_mix: p.reverb_mix,
            shimmer: p.shimmer, width: p.width, mono_below: p.mono_below,
            drive: p.drive, sub_level: p.sub_level, output_db: p.output_db, layer_mix: p.layer_mix,
            macro_bright: 0.5, macro_shape: 0.5, macro_time: 0.5, macro_drift: 0.5,
            movement: p.movement,
        }
    }
}

// ---------------- background bank loader (Ace / A.C.3. BASS pattern) ----------------
struct LoadJob { gen: u64, bank: String, dir: PathBuf }
struct LoaderShared { job: Mutex<Option<LoadJob>>, cv: Condvar, shutdown: AtomicBool, alive: AtomicBool }
struct LoadDone { gen: u64, bank: String, result: Result<Instrument, String> }

fn loader_loop(shared: Arc<LoaderShared>, tx: mpsc::Sender<LoadDone>) {
    let mut handled = 0u64;
    loop {
        let job = {
            let mut slot = shared.job.lock().unwrap();
            loop {
                if shared.shutdown.load(Ordering::SeqCst) { shared.alive.store(false, Ordering::SeqCst); return; }
                if let Some(j) = &*slot {
                    if j.gen > handled { break LoadJob { gen: j.gen, bank: j.bank.clone(), dir: j.dir.clone() }; }
                }
                slot = shared.cv.wait(slot).unwrap();
            }
        };
        handled = job.gen;
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            Instrument::load_from_dir(&job.dir)
        })).unwrap_or_else(|_| Err("bank decode panicked".to_string()));
        {
            let slot = shared.job.lock().unwrap();
            if let Some(j) = &*slot {
                if j.gen > job.gen { drop(result); unsafe { libc::malloc_trim(0) }; continue; }
            }
        }
        if shared.shutdown.load(Ordering::SeqCst) { shared.alive.store(false, Ordering::SeqCst); return; }
        if tx.send(LoadDone { gen: job.gen, bank: job.bank, result }).is_err() {
            shared.alive.store(false, Ordering::SeqCst); return;
        }
    }
}

struct QEv { ev: NoteEvent<()>, glide: bool }

pub struct Drift {
    main: Engine,
    layer: Engine,
    data_dir: PathBuf,
    pool_status: i32,
    loaded_bank: String,
    pending_bank: String,
    load_gen: u64,
    loader_shared: Arc<LoaderShared>,
    load_rx: mpsc::Receiver<LoadDone>,
    // library
    preset: usize,
    category: usize,
    browser_page: usize,
    transpose: i32,
    ab: usize,
    ab_slots: [Option<Sound>; 2],
    authored: Sound,
    power: bool,
    snd: Sound,
    // performance state
    held: Vec<(u8, u8)>,
    note_map: Vec<(u8, u8, u8)>,
    bend_cents: f32,
    q: Vec<(u32, QEv)>,
    frame_pos: u64,
    last_on_frame: u64,
    last_note: u8,
    last_vel: f32,
    env_t: f32,
    sub_phase: f32,
    sub_env: f32,
    lfo_phase: f32,
    power_gain: f32,
    last_tone: f32,
    last_rev_size: f32,
    fx: FxChain,
    scratch: [Vec<f32>; 4],
    ppq: f64, bpm: f64, playing: bool, phase: f64,
}

fn load_engine(data_dir: &PathBuf, bank: &str) -> Engine {
    let mut e = Engine::from_sidecar(&data_dir.join("data").join(bank))
        .unwrap_or_else(|_| Engine::new(Instrument::empty(bank)));
    e.set_sample_rate(HOST_RATE);
    e
}

impl Drift {
    pub fn load(data_dir: &std::path::Path) -> Result<Drift, String> {
        let data_dir = data_dir.to_path_buf();
        let p0 = PROGRAMS[0];
        let main = {
            let mut e = Engine::from_sidecar(&data_dir.join("data").join(BANKS[p0.bank]))?;
            e.set_sample_rate(HOST_RATE);
            e
        };
        let layer = load_engine(&data_dir, BANKS[p0.bank]);
        let (_tx, rx) = mpsc::channel::<LoadDone>();
        let mut d = Drift {
            main, layer, data_dir: data_dir.clone(),
            pool_status: 2, loaded_bank: BANKS[p0.bank].to_string(), pending_bank: String::new(),
            load_gen: 0,
            loader_shared: Arc::new(LoaderShared {
                job: Mutex::new(None), cv: Condvar::new(),
                shutdown: AtomicBool::new(false), alive: AtomicBool::new(false),
            }),
            load_rx: rx,
            preset: 0, category: 0, browser_page: 0, transpose: 0, ab: 0, ab_slots: [None, None],
            authored: Sound::from_program(&p0), power: true,
            snd: Sound::from_program(&p0),
            held: Vec::new(), note_map: Vec::new(), bend_cents: 0.0,
            q: Vec::new(), frame_pos: 0, last_on_frame: 0,
            last_note: 60, last_vel: 0.8, env_t: 1e6,
            sub_phase: 0.0, sub_env: 0.0, lfo_phase: 0.0, power_gain: 1.0,
            last_tone: -1.0, last_rev_size: -1.0,
            fx: FxChain::new(),
            scratch: [Vec::new(), Vec::new(), Vec::new(), Vec::new()],
            ppq: 0.0, bpm: 120.0, playing: false, phase: 0.0,
        };
        d.apply_program(0);
        Ok(d)
    }

    // ------------------------------------------------------------ programs
    fn apply_program(&mut self, idx: usize) {
        let p = PROGRAMS[idx];
        self.preset = idx;
        self.category = p.category;
        self.browser_page = ((idx % 32) / 8).min(3);
        self.snd = Sound::from_program(&p);
        self.authored = self.snd;
        self.ab = 0;
        self.ab_slots = [None, None];
        self.power = true;
        self.request_bank();
    }

    fn bank_now(&self) -> &'static str { BANKS[PROGRAMS[self.preset].bank] }

    fn request_bank(&mut self) {
        let want = self.bank_now().to_string();
        if want == self.loaded_bank || want == self.pending_bank { return; }
        self.load_gen += 1;
        {
            let mut slot = self.loader_shared.job.lock().unwrap();
            *slot = Some(LoadJob { gen: self.load_gen, bank: want.clone(),
                dir: self.data_dir.join("data").join(&want) });
        }
        self.pending_bank = want;
        self.loader_shared.cv.notify_all();
        self.ensure_loader();
        self.pool_status = 1;
    }

    fn ensure_loader(&mut self) {
        if self.loader_shared.alive.load(Ordering::SeqCst) { return; }
        unsafe {
            libc::mallopt(libc::M_TRIM_THRESHOLD, 64 * 1024);
            libc::mallopt(libc::M_MMAP_THRESHOLD, 64 * 1024);
        }
        self.loader_shared.alive.store(true, Ordering::SeqCst);
        let shared = self.loader_shared.clone();
        let (tx, rx) = mpsc::channel::<LoadDone>();
        self.load_rx = rx;
        std::thread::spawn(move || loader_loop(shared, tx));
    }

    fn poll_loads(&mut self) {
        let mut processed = false;
        while let Ok(done) = self.load_rx.try_recv() {
            processed = true;
            if done.gen != self.load_gen { continue; }
            self.pending_bank.clear();
            match done.result {
                Ok(inst) => {
                    // The layer engine shares the same decoded
                    // instrument (zones hold Arc'd sample data, so
                    // the clone is cheap) -- never a second decode.
                    let mut e = Engine::new(inst.clone());
                    e.set_sample_rate(HOST_RATE);
                    self.main = e;
                    let mut l = Engine::new(inst);
                    l.set_sample_rate(HOST_RATE);
                    self.layer = l;
                    self.loaded_bank = done.bank;
                    self.pool_status = 2;
                    self.note_map.clear();
                    self.held.clear();
                }
                Err(_) => { self.pool_status = 0; }
            }
        }
        if processed { unsafe { libc::malloc_trim(0) }; }
    }

    // ------------------------------------------------------------ browser
    /// Preset indices of the browser category, in library order.
    fn cat_nth(&self, idx: usize) -> Option<usize> {
        (0..256).filter(|&i| PROGRAMS[i].category == self.category).nth(idx)
    }
    fn window_start(&self) -> usize { self.browser_page.min(3) * 8 }
    fn row_text(&self, n: usize) -> String {
        match self.cat_nth(self.window_start() + n - 1) { Some(i) => PROGRAMS[i].name.to_string(), None => String::new() }
    }
    fn row_on(&self, n: usize) -> String {
        if self.cat_nth(self.window_start() + n - 1) == Some(self.preset) { "1".to_string() } else { "0".to_string() }
    }
    fn activate_row(&mut self, n: usize) {
        if let Some(p) = self.cat_nth(self.window_start() + n - 1) { self.apply_program(p); }
    }

    // ------------------------------------------------------------ midi
    pub fn push_midi(&mut self, msg: &[u8]) {
        if msg.len() < 3 { return; }
        let (status, d1, d2) = (msg[0], msg[1], msg[2]);
        let chan = status & 0x0F;
        match status & 0xF0 {
            0x90 if d2 > 0 => {
                // Legato glide: a note struck while exactly one note
                // is held, more than 30 ms after the previous strike
                // (a chord stab lands inside that window and never
                // glides). The core crossfades the two recordings.
                let held_same = self.held.iter().filter(|&&(c, _)| c == chan).count();
                let glide = held_same == 1
                    && self.frame_pos.saturating_sub(self.last_on_frame) > 1323
                    && self.snd.glide >= 5.0;
                let played_i = d1 as i32 + self.transpose;
                if !(0..=127).contains(&played_i) { return; }
                let played = played_i as u8;
                if !self.held.contains(&(chan, d1)) { self.held.push((chan, d1)); }
                self.note_map.retain(|&(c, r, _)| !(c == chan && r == d1));
                self.note_map.push((chan, d1, played));
                self.last_note = played;
                self.last_vel = d2 as f32 / 127.0;
                self.last_on_frame = self.frame_pos;
                self.env_t = 0.0;
                let on = NoteEvent::NoteOn { timing: 0, voice_id: None, channel: chan, note: played, velocity: d2 as f32 / 127.0 };
                self.q.push((0, QEv { ev: on, glide }));
            }
            0x80 | 0x90 => {
                self.held.retain(|&(c, n)| !(c == chan && n == d1));
                if let Some(pos) = self.note_map.iter().position(|&(c, r, _)| c == chan && r == d1) {
                    let (_, _, played) = self.note_map.remove(pos);
                    let off = NoteEvent::NoteOff { timing: 0, voice_id: None, channel: chan, note: played, velocity: 0.0 };
                    self.q.push((0, QEv { ev: off, glide: false }));
                }
            }
            0xE0 => {
                let raw = (((d2 as u16) << 7) | d1 as u16) as i32 - 8192;
                self.bend_cents = raw as f32 / 8192.0 * 200.0;
            }
            0xB0 => {
                if d1 == 123 || d1 == 120 {
                    self.held.clear();
                    self.note_map.clear();
                }
                let cc = NoteEvent::MidiCC { timing: 0, channel: chan, cc: d1, value: d2 as f32 / 127.0 };
                self.q.push((0, QEv { ev: cc, glide: false }));
            }
            0xC0 => {
                let n = d1 as usize;
                if n < 256 && n != self.preset { self.apply_program(n); }
            }
            _ => {}
        }
    }

    // ------------------------------------------------------------ render
    fn drain(&mut self, frames: usize) -> Vec<(u32, NoteEvent<()>, bool)> {
        let mut events = Vec::new();
        let mut keep = Vec::new();
        for (left, qe) in std::mem::take(&mut self.q) {
            if (left as usize) < frames {
                let mut ev = qe.ev;
                match &mut ev {
                    NoteEvent::NoteOn { timing, .. } => *timing = left,
                    NoteEvent::NoteOff { timing, .. } => *timing = left,
                    NoteEvent::MidiCC { timing, .. } => *timing = left,
                    NoteEvent::Choke { timing, .. } => *timing = left,
                    _ => {}
                }
                events.push((left, ev, qe.glide));
            } else {
                keep.push((left - frames as u32, qe));
            }
        }
        self.q = keep;
        events
    }

    pub fn render_block(&mut self, frames: usize) -> Vec<[f32; 2]> {
        self.poll_loads();
        let s = self.snd;
        for buf in self.scratch.iter_mut() { buf.resize(frames, 0.0); }
        if s.layer_mix <= 0.001 { for buf in self.scratch[2..].iter_mut() { buf.fill(0.0); } }

        // ---- macro-effective values
        let bf = bright_factor(s.macro_bright);
        let tf = time_factor(s.macro_time);
        let shape_sc = (s.macro_shape - 0.5) * 2.0;
        let drift_sc = s.macro_drift * 2.0;
        let eff_attack = (s.attack * tf).clamp(0.01, 12.0);
        let eff_release = (s.release * tf).clamp(0.05, 16.0);
        let eff_detune = s.detune * (1.0 + 0.5 * shape_sc);
        let mut eff_ensemble_mix = (s.ensemble_mix + 0.25 * shape_sc).clamp(0.0, 1.0);
        let eff_ensemble_rate = s.ensemble_rate * (0.25 + 1.5 * s.macro_drift);
        let mut eff_lfo_filter = (s.lfo_filter * drift_sc).clamp(0.0, 1.0);
        let eff_lfo_pan = (s.lfo_pan * drift_sc).clamp(0.0, 1.0);
        let mut eff_width = s.width;
        match s.movement {
            0 => { eff_lfo_filter = (eff_lfo_filter * 1.3).clamp(0.0, 1.0); }        // Slow Swell
            2 => { eff_ensemble_mix = (eff_ensemble_mix * 1.35).clamp(0.0, 1.0);    // Wide Ensemble
                   eff_width = (eff_width * 1.15).clamp(0.0, 1.0); }
            _ => {}
        }

        // ---- per-block core state
        let tau = if s.sustain >= 0.999 { 0.0 } else { s.decay / 3.0 };
        {
            let e = &mut self.main;
            e.set_env_override(Some(eff_attack * 1000.0), Some(eff_release * 1000.0));
            e.set_shape(tau, s.sustain);
            e.set_loops_enabled(true);
            e.set_pitch_offset_cents(self.bend_cents + eff_detune);
        }
        {
            let e = &mut self.layer;
            e.set_env_override(Some(eff_attack * 1000.0), Some(eff_release * 1000.0));
            e.set_shape(tau, s.sustain);
            e.set_loops_enabled(true);
            e.set_pitch_offset_cents(self.bend_cents + eff_detune * 0.5 + 6.0);
        }

        // ---- render main + layer, splitting the block at glide strikes
        let evs = self.drain(frames);
        let layer_on = s.layer_mix > 0.001;
        let mut bounds: Vec<usize> = vec![0];
        for (t, _, g) in &evs { if *g { bounds.push(*t as usize); } }
        bounds.push(frames);
        bounds.sort_unstable();
        bounds.dedup();
        for w in bounds.windows(2) {
            let (a, b) = (w[0], w[1]);
            if b <= a { continue; }
            let glide_on = evs.iter().any(|(t, _, g)| *g && *t as usize == a);
            let gms = if glide_on { s.glide } else { 0.0 };
            self.main.set_glide(gms, true);
            self.layer.set_glide(gms, true);
            let chunk: Vec<NoteEvent<()>> = evs.iter()
                .filter(|(t, _, _)| (*t as usize) >= a && (*t as usize) < b)
                .map(|(t, ev, _)| { let mut e = *ev; match &mut e {
                    NoteEvent::NoteOn { timing, .. } => *timing = *t - a as u32,
                    NoteEvent::NoteOff { timing, .. } => *timing = *t - a as u32,
                    NoteEvent::MidiCC { timing, .. } => *timing = *t - a as u32,
                    NoteEvent::Choke { timing, .. } => *timing = *t - a as u32,
                    _ => {}
                } e }).collect();
            let (s0, rest) = self.scratch.split_at_mut(1);
            let (s1, rest) = rest.split_at_mut(1);
            let (s2, s3) = rest.split_at_mut(1);
            self.main.process_block(&chunk, &mut s0[0][a..b], &mut s1[0][a..b],
                CoreParams { master_gain: 1.0, program: 0 });
            if layer_on {
                self.layer.process_block(&chunk, &mut s2[0][a..b], &mut s3[0][a..b],
                    CoreParams { master_gain: 1.0, program: 0 });
            }
        }

        // ---- filter cutoff for this block (env follower + trackers)
        self.env_t += frames as f32 / HOST_RATE;
        let env_peak = (s.filter_env * bf).clamp(0.0, 1.0) * if s.movement == 0 { 1.4 } else { 1.0 };
        let env = if self.env_t < 0.012 {
            env_peak * (self.env_t / 0.012)
        } else {
            env_peak * (-(self.env_t - 0.012) / (s.decay / 3.0 + 0.03)).exp()
        };
        let lfo_inc = 2.0 * std::f32::consts::PI * s.lfo_rate * frames as f32 / HOST_RATE;
        let key_mult = 2.0f32.powf((self.last_note as f32 - 60.0) / 12.0 * s.key_track);
        let vel_mult = 1.0 + s.vel_bright * self.last_vel;
        let lfo_mult = 2.0f32.powf(self.lfo_phase.sin() * eff_lfo_filter * 1.2);
        let cutoff = (s.cutoff * bf * key_mult * vel_mult * 2.0f32.powf(env * 3.0) * lfo_mult)
            .clamp(40.0, 16_000.0);
        self.fx.ladder.set(cutoff, s.resonance);
        if (s.tone - self.last_tone).abs() > 0.0005 {
            self.fx.set_tone(s.tone);
            self.last_tone = s.tone;
        }
        if (s.reverb_size - self.last_rev_size).abs() > 0.0005 {
            self.fx.reverb.set_size(s.reverb_size);
            self.last_rev_size = s.reverb_size;
        }

        // ---- per-frame chain
        let bpm = if self.bpm > 0.0 { self.bpm } else { 120.0 };
        let delay_s = (DELAY_BEATS[s.delay_time] * 60.0 / bpm) as f32;
        let beat0 = if self.playing { self.ppq } else { self.phase };
        let beat_step = bpm / 60.0 / HOST_RATE as f64;
        let out_gain = 10.0f32.powf(s.output_db / 20.0);
        let sub_freq = 440.0 * 2.0f32.powf((self.last_note as f32 - 69.0) / 12.0);
        let sub_target = if self.held.is_empty() { 0.0 } else { 1.0 };
        let k_atk = 1.0 - (-1.0 / ((eff_attack * 0.5 + 0.01) * HOST_RATE)).exp();
        let k_rel = 1.0 - (-1.0 / ((eff_release * 0.5 + 0.01) * HOST_RATE)).exp();
        let layer_gain = s.layer_mix * 0.8;
        let layer_a = FxChain::layer_coeff(cutoff * 0.55);
        let drive_c = drive_coeffs(s.drive);
        let mut out = Vec::with_capacity(frames);
        for i in 0..frames {
            // layer blend: same instrument, detuned, darkened one-pole
            let lay_l = self.fx.layer_tick_a(self.scratch[2][i], 0, layer_a);
            let lay_r = self.fx.layer_tick_a(self.scratch[3][i], 1, layer_a);
            let mut l = self.scratch[0][i] + lay_l * layer_gain;
            let mut r = self.scratch[1][i] + lay_r * layer_gain;
            // sub oscillator
            if s.sub_level > 0.001 {
                let k = if sub_target > self.sub_env { k_atk } else { k_rel };
                self.sub_env += (sub_target - self.sub_env) * k;
                let mut pulse = 1.0;
                if s.movement == 1 {
                    let beat = beat0 + i as f64 * beat_step;
                    pulse = 0.55 + 0.45 * (2.0 * std::f64::consts::PI * beat / 2.0).sin() as f32;
                }
                let sub = (self.sub_phase * 2.0 * std::f32::consts::PI).sin()
                    * self.sub_env * s.sub_level * 0.5 * pulse;
                self.sub_phase += sub_freq / HOST_RATE;
                if self.sub_phase >= 1.0 { self.sub_phase -= 1.0; }
                l += sub; r += sub;
            }
            // drive + ladder + dc
            l = drive_apply(l, drive_c);
            r = drive_apply(r, drive_c);
            l = self.fx.ladder.tick(l, 0);
            r = self.fx.ladder.tick(r, 1);
            l = self.fx.dc_block(l, 0);
            r = self.fx.dc_block(r, 1);
            // tone shelves
            l = self.fx.treb_sh[0].tick(self.fx.bass_sh[0].tick(l));
            r = self.fx.treb_sh[1].tick(self.fx.bass_sh[1].tick(r));
            // ensemble -> chorus -> phaser
            let (el, er) = self.fx.ensemble.tick(l, r, eff_ensemble_rate, 14.0, 5.0, 0.18, eff_ensemble_mix);
            let (cl, cr) = self.fx.chorus.tick(el, er, s.chorus_rate, 9.0, 2.6, 0.12, s.chorus_mix);
            let (mut pl, mut pr) = self.fx.phaser.tick(cl, cr, s.mod2_rate, s.mod2_mix);
            // LFO pan
            if eff_lfo_pan > 0.001 {
                let ph = self.lfo_phase + lfo_inc * (i as f32 / frames.max(1) as f32);
                let pan = ph.sin() * eff_lfo_pan * 0.5;
                pl *= 1.0 - pan;
                pr *= 1.0 + pan;
            }
            // delay -> shimmer -> reverb
            let (dl, dr) = self.fx.delay.tick(pl, pr, delay_s, s.delay_fb, s.delay_mix);
            let shim = self.fx.shimmer[0].tick((dl + dr) * 0.5);
            let (rl, rr) = self.fx.reverb.tick(dl, dr, s.reverb_decay, s.reverb_mix, shim, shim, s.shimmer);
            // width / mono-below
            let (wl, wr) = self.fx.width_mono(rl, rr, eff_width * 2.0, s.mono_below);
            // power ramp + output
            let target = if self.power { 1.0 } else { 0.0 };
            self.power_gain += (target - self.power_gain) * 0.002;
            out.push([soft_ceiling(wl * out_gain * self.power_gain),
                      soft_ceiling(wr * out_gain * self.power_gain)]);
        }
        self.lfo_phase += lfo_inc;
        if self.lfo_phase > 2.0 * std::f32::consts::PI { self.lfo_phase -= 2.0 * std::f32::consts::PI; }
        if !self.playing { self.phase += frames as f64 * beat_step; }
        self.frame_pos += frames as u64;
        out
    }

    pub fn voices(&self) -> usize { self.main.voices_active() + self.layer.voices_active() }
}

impl Drop for Drift {
    fn drop(&mut self) {
        self.loader_shared.shutdown.store(true, Ordering::SeqCst);
        self.loader_shared.cv.notify_all();
    }
}

#[inline]
fn soft_ceiling(x: f32) -> f32 {
    let a = x.abs();
    if a <= 0.99 { x } else { x.signum() * (0.99 + 0.009 * ((a - 0.99) / (1.0 + (a - 0.99)))) }
}

/// Bright macro law (plan: x0.4..x2.2, neutral 1.0 at 0.5).
fn bright_factor(m: f32) -> f32 {
    if m <= 0.5 { 0.4f32.powf((0.5 - m) * 2.0) } else { 2.2f32.powf((m - 0.5) * 2.0) }
}
/// Time macro law (plan: x0.3..x2.5, neutral 1.0 at 0.5).
fn time_factor(m: f32) -> f32 {
    if m <= 0.5 { 0.3f32.powf((0.5 - m) * 2.0) } else { 2.5f32.powf((m - 0.5) * 2.0) }
}

fn cstr(p: *const c_char) -> String {
    if p.is_null() { return String::new(); }
    unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned()
}
fn pf(v: &str, cur: f32) -> f32 { v.parse().unwrap_or(cur) }
fn pb(v: &str, cur: bool) -> bool { match v { "1" => true, "0" => false, _ => cur } }

// ------------------------------------------------------------ text formatting
fn pct(v: f32) -> String { format!("{}", (v * 100.0).round() as i32) }
fn trim_num(x: f32, dp: usize) -> String {
    let s = format!("{:.*}", dp, x);
    if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.').to_string() } else { s }
}
fn hz(v: f32) -> String {
    if v >= 995.0 { format!("{} kHz", trim_num(v / 1000.0, 2)) } else { format!("{} Hz", v.round() as i32) }
}
fn secs(v: f32) -> String {
    if v >= 0.995 { format!("{} s", trim_num(v, 1)) }
    else { format!("{} ms", (v * 1000.0).round() as i32) }
}
fn rate(v: f32) -> String { format!("{} Hz", trim_num(v, 2)) }
fn db(v: f32) -> String { format!("{} dB", trim_num(v, 1)) }

impl Drift {
    fn val_text(&self, key: &str) -> Option<String> {
        let s = self.snd;
        let v = match key {
            "cutoff" => hz(s.cutoff),
            "resonance" => pct(s.resonance),
            "filter_env" => pct(s.filter_env),
            "attack" => secs(s.attack),
            "decay" => secs(s.decay),
            "sustain" => pct(s.sustain),
            "release" => secs(s.release),
            "detune" => format!("{:+}¢", s.detune.round() as i32),
            "ensemble_rate" => rate(s.ensemble_rate), "ensemble_mix" => pct(s.ensemble_mix), "sub_level" => pct(s.sub_level),
            "lfo_rate" => rate(s.lfo_rate),
            "lfo_filter" => pct(s.lfo_filter),
            "lfo_pan" => pct(s.lfo_pan),
            "vel_bright" => pct(s.vel_bright),
            "key_track" => pct(s.key_track),
            "glide" => format!("{} ms", s.glide.round() as i32),
            "tone" => pct(s.tone),
            "chorus_mix" => pct(s.chorus_mix),
            "chorus_rate" => rate(s.chorus_rate),
            "mod2_mix" => pct(s.mod2_mix),
            "mod2_rate" => rate(s.mod2_rate),
            "delay_time" => DELAY_DIVS[s.delay_time].to_string(),
            "delay_fb" => pct(s.delay_fb),
            "delay_mix" => pct(s.delay_mix),
            "reverb_size" => pct(s.reverb_size),
            "reverb_decay" => secs(s.reverb_decay),
            "reverb_mix" => pct(s.reverb_mix),
            "shimmer" => pct(s.shimmer),
            "width" => pct(s.width),
            "mono_below" => hz(s.mono_below),
            "drive" => pct(s.drive),
            "output_db" => db(s.output_db),
            "layer_mix" => pct(s.layer_mix),
            _ => return None,
        };
        Some(v)
    }
    fn cap_label(key: &str) -> Option<&'static str> {
        Some(match key {
            "cutoff" => "CUTOFF", "resonance" => "RESONANCE", "filter_env" => "FILTER ENV",
            "attack" => "ATTACK", "decay" => "DECAY", "sustain" => "SUSTAIN",
            "release" => "RELEASE", "detune" => "DETUNE", "ensemble_rate" => "ENS RATE", "ensemble_mix" => "ENS MIX", "sub_level" => "SUB LEVEL",
            "lfo_rate" => "LFO RATE", "lfo_filter" => "LFO→FILTER", "lfo_pan" => "LFO→PAN",
            "vel_bright" => "VEL→BRIGHT", "key_track" => "KEY TRACK", "glide" => "GLIDE",
            "tone" => "TONE", "chorus_mix" => "CHORUS MIX", "chorus_rate" => "CHORUS RATE",
            "mod2_mix" => "MOD 2 MIX", "mod2_rate" => "MOD 2 RATE", "delay_time" => "DELAY TIME",
            "delay_fb" => "DELAY FDBK", "delay_mix" => "DELAY MIX", "reverb_size" => "REVERB SIZE",
            "reverb_decay" => "REVERB DECAY", "reverb_mix" => "REVERB MIX", "shimmer" => "SHIMMER",
            "width" => "WIDTH", "mono_below" => "MONO BELOW", "drive" => "DRIVE",
            "output_db" => "OUTPUT", "layer_mix" => "LAYER MIX",
            _ => return None,
        })
    }

    pub fn set_param_str(&mut self, k: &str, v: &str) {
        self.poll_loads();
        if v == "1" {
            match k {
                "preset_prev" => { let n = (self.preset as i32 - 1).rem_euclid(256) as usize; self.apply_program(n); return; }
                "preset_next" => { let n = (self.preset as i32 + 1).rem_euclid(256) as usize; self.apply_program(n); return; }
                "transpose_prev" => { self.transpose = (self.transpose - 1).clamp(-12, 12); return; }
                "transpose_next" => { self.transpose = (self.transpose + 1).clamp(-12, 12); return; }
                "load_preset" => { let n = self.preset; self.apply_program(n); return; }
                _ => {
                    if let Some(r) = k.strip_prefix("cat_tap_").or_else(|| k.strip_prefix("cat_circle_")) {
                        if let Ok(n) = r.parse::<usize>() { if n < 8 { self.apply_program(n * 32); } }
                        return;
                    }
                    if let Some(r) = k.strip_prefix("pool_tap_") {
                        // Home tiles: Obsidian, Velvet, Venetian, Granular, Houston, Delta
                        const POOLS: [usize; 6] = [0, 1, 2, 4, 12, 15];
                        if let Ok(n) = r.parse::<usize>() {
                            if n < 6 { if let Some(i) = PROGRAMS.iter().position(|p| p.instrument == POOLS[n]) { self.apply_program(i); } }
                        }
                        return;
                    }
                }
            }
        }
        // Whole-state arms first (they call methods / touch several
        // fields); the sound-field arms below borrow snd on its own.
        if k == "preset" {
            if let Ok(n) = v.parse::<usize>() { if n < 256 && n != self.preset { self.apply_program(n); } }
            return;
        }
        if k == "category" {
            if let Ok(n) = v.parse::<usize>() { let n=n.min(7); if n != self.category { self.apply_program(n*32); } }
            return;
        }
        if k == "browser_page" {
            if let Ok(n) = v.parse::<usize>() { self.browser_page = n.min(3); }
            return;
        }
        if k == "transpose" {
            if let Ok(n) = v.parse::<i32>() { self.transpose = n.clamp(-12, 12); }
            return;
        }
        if k == "ab" {
            if let Ok(n) = v.parse::<usize>() {
                let n = n.min(1);
                if n != self.ab {
                    self.ab_slots[self.ab] = Some(self.snd);
                    self.ab = n;
                    // A slot never visited starts from the AUTHORED
                    // program sound, so the first flip always compares
                    // your tweak against the preset as written.
                    if let Some(slot) = self.ab_slots[n] { self.snd = slot; }
                    else { self.snd = self.authored; self.ab_slots[n] = Some(self.authored); }
                }
            }
            return;
        }
        if let Some(rest) = k.strip_prefix("row_") {
            if v == "1" {
                if let Ok(n) = rest.parse::<usize>() {
                    if (1..=8).contains(&n) { self.activate_row(n); }
                }
            }
            return;
        }
        let m = self;
        let s = &mut m.snd;
        match k {
            "power" => m.power = pb(v, m.power),
            "movement" => if let Ok(n) = v.parse::<usize>() { s.movement = n.min(2); }
            "delay_time" => if let Ok(n) = v.parse::<usize>() { s.delay_time = n.min(6); }
            "cutoff" => s.cutoff = pf(v, s.cutoff).clamp(60.0, 12000.0),
            "resonance" => s.resonance = pf(v, s.resonance).clamp(0.0, 1.0),
            "filter_env" => s.filter_env = pf(v, s.filter_env).clamp(0.0, 1.0),
            "attack" => s.attack = pf(v, s.attack).clamp(0.01, 10.0),
            "decay" => s.decay = pf(v, s.decay).clamp(0.05, 8.0),
            "sustain" => s.sustain = pf(v, s.sustain).clamp(0.0, 1.0),
            "release" => s.release = pf(v, s.release).clamp(0.1, 12.0),
            "detune" => s.detune = pf(v, s.detune).clamp(-50.0, 50.0),
            "ensemble_mix" => s.ensemble_mix = pf(v, s.ensemble_mix).clamp(0.0, 1.0),
            "ensemble_rate" => s.ensemble_rate = pf(v, s.ensemble_rate).clamp(0.02, 2.0),
            "lfo_rate" => s.lfo_rate = pf(v, s.lfo_rate).clamp(0.01, 5.0),
            "lfo_filter" => s.lfo_filter = pf(v, s.lfo_filter).clamp(0.0, 1.0),
            "lfo_pan" => s.lfo_pan = pf(v, s.lfo_pan).clamp(0.0, 1.0),
            "vel_bright" => s.vel_bright = pf(v, s.vel_bright).clamp(0.0, 1.0),
            "key_track" => s.key_track = pf(v, s.key_track).clamp(0.0, 1.0),
            "glide" => s.glide = pf(v, s.glide).clamp(0.0, 600.0),
            "tone" => s.tone = pf(v, s.tone).clamp(0.0, 1.0),
            "chorus_mix" => s.chorus_mix = pf(v, s.chorus_mix).clamp(0.0, 1.0),
            "chorus_rate" => s.chorus_rate = pf(v, s.chorus_rate).clamp(0.02, 2.0),
            "mod2_mix" => s.mod2_mix = pf(v, s.mod2_mix).clamp(0.0, 1.0),
            "mod2_rate" => s.mod2_rate = pf(v, s.mod2_rate).clamp(0.02, 4.0),
            "delay_fb" => s.delay_fb = pf(v, s.delay_fb).clamp(0.0, 0.9),
            "delay_mix" => s.delay_mix = pf(v, s.delay_mix).clamp(0.0, 1.0),
            "reverb_size" => s.reverb_size = pf(v, s.reverb_size).clamp(0.0, 1.0),
            "reverb_decay" => s.reverb_decay = pf(v, s.reverb_decay).clamp(0.3, 12.0),
            "reverb_mix" => s.reverb_mix = pf(v, s.reverb_mix).clamp(0.0, 1.0),
            "shimmer" => s.shimmer = pf(v, s.shimmer).clamp(0.0, 1.0),
            "width" => s.width = pf(v, s.width).clamp(0.0, 1.0),
            "mono_below" => s.mono_below = pf(v, s.mono_below).clamp(0.0, 400.0),
            "drive" => s.drive = pf(v, s.drive).clamp(0.0, 1.0),
            "sub_level" => s.sub_level = pf(v, s.sub_level).clamp(0.0, 1.0),
            "output_db" => s.output_db = pf(v, s.output_db).clamp(-24.0, 12.0),
            "layer_mix" => s.layer_mix = pf(v, s.layer_mix).clamp(0.0, 1.0),
            "macro_bright" => s.macro_bright = pf(v, s.macro_bright).clamp(0.0, 1.0),
            "macro_shape" => s.macro_shape = pf(v, s.macro_shape).clamp(0.0, 1.0),
            "macro_time" => s.macro_time = pf(v, s.macro_time).clamp(0.0, 1.0),
            "macro_drift" => s.macro_drift = pf(v, s.macro_drift).clamp(0.0, 1.0),
            _ => {}
        }
    }

    pub fn get_param_str(&self, k: &str) -> Option<String> {
        let m = self;
        let s = m.snd;
        let out = match k {
            "preset" => format!("{}", m.preset),
            "category" => format!("{}", m.category),
            "browser_page" => format!("{}", m.browser_page),
            "transpose" => format!("{}", m.transpose),
            "transpose_text" => if m.transpose > 0 { format!("+{}", m.transpose) } else { format!("{}", m.transpose) },
            "pool_sel" => { const POOLS: [usize; 6] = [0,1,2,4,12,15]; format!("{}", POOLS.iter().position(|&x| x==PROGRAMS[m.preset].instrument).map(|i| i+1).unwrap_or(0)) }
            "detail_line" => format!("{} presets", 32),
            "home_line" => format!("{}  \u{00b7}  {}", PROGRAMS[m.preset].name, CATEGORIES[PROGRAMS[m.preset].category]),
            "ab" => format!("{}", m.ab),
            "power" => format!("{}", m.power as i32),
            "movement" => format!("{}", s.movement),
            "delay_time" => format!("{}", s.delay_time),
            "preset_name" => PROGRAMS[m.preset].name.to_string(),
            "preset_cat" => format!("{} · {}",
                CATEGORIES[PROGRAMS[m.preset].category].to_uppercase(),
                PROGRAMS[m.preset].tag.to_uppercase()),
            "preset_meta" => {
                let p = &PROGRAMS[m.preset];
                let sub = if s.sub_level >= 0.55 { "Sub Heavy" }
                    else if s.sub_level >= 0.3 { "Sub Warm" }
                    else if s.sub_level > 0.05 { "Sub Light" } else { "Air" };
                format!("{} · {} · {}", CATEGORIES[p.category], p.tag, sub)
            }
            "pool_line" => format!("POOL {} · LAYER SINGLE",
                programs::INSTRUMENTS[PROGRAMS[m.preset].instrument].to_uppercase()),
            "cat_header" => format!("{} — {} / {}",
                CATEGORIES[m.category].to_uppercase(),
                CAT_INSTRUMENTS[m.category][0].to_uppercase(),
                CAT_INSTRUMENTS[m.category][1].to_uppercase()),
            "pool_status" => format!("{}", m.pool_status),
            "cutoff" => format!("{:.3}", s.cutoff),
            "resonance" => format!("{:.3}", s.resonance),
            "filter_env" => format!("{:.3}", s.filter_env),
            "attack" => format!("{:.3}", s.attack),
            "decay" => format!("{:.3}", s.decay),
            "sustain" => format!("{:.3}", s.sustain),
            "release" => format!("{:.3}", s.release),
            "detune" => format!("{:.3}", s.detune),
            "ensemble_mix" => format!("{:.3}", s.ensemble_mix),
            "ensemble_rate" => format!("{:.3}", s.ensemble_rate),
            "lfo_rate" => format!("{:.3}", s.lfo_rate),
            "lfo_filter" => format!("{:.3}", s.lfo_filter),
            "lfo_pan" => format!("{:.3}", s.lfo_pan),
            "vel_bright" => format!("{:.3}", s.vel_bright),
            "key_track" => format!("{:.3}", s.key_track),
            "glide" => format!("{:.3}", s.glide),
            "tone" => format!("{:.3}", s.tone),
            "chorus_mix" => format!("{:.3}", s.chorus_mix),
            "chorus_rate" => format!("{:.3}", s.chorus_rate),
            "mod2_mix" => format!("{:.3}", s.mod2_mix),
            "mod2_rate" => format!("{:.3}", s.mod2_rate),
            "delay_fb" => format!("{:.3}", s.delay_fb),
            "delay_mix" => format!("{:.3}", s.delay_mix),
            "reverb_size" => format!("{:.3}", s.reverb_size),
            "reverb_decay" => format!("{:.3}", s.reverb_decay),
            "reverb_mix" => format!("{:.3}", s.reverb_mix),
            "shimmer" => format!("{:.3}", s.shimmer),
            "width" => format!("{:.3}", s.width),
            "mono_below" => format!("{:.3}", s.mono_below),
            "drive" => format!("{:.3}", s.drive),
            "sub_level" => format!("{:.3}", s.sub_level),
            "output_db" => format!("{:.3}", s.output_db),
            "layer_mix" => format!("{:.3}", s.layer_mix),
            "macro_bright" => format!("{:.3}", s.macro_bright),
            "macro_shape" => format!("{:.3}", s.macro_shape),
            "macro_time" => format!("{:.3}", s.macro_time),
            "macro_drift" => format!("{:.3}", s.macro_drift),
            "macro_bright_text" => pct(s.macro_bright),
            "macro_shape_text" => pct(s.macro_shape),
            "macro_time_text" => pct(s.macro_time),
            "macro_drift_text" => pct(s.macro_drift),
            "chorus_mix_text" => pct(s.chorus_mix),
            "mod2_mix_text" => pct(s.mod2_mix),
            "delay_mix_text" => pct(s.delay_mix),
            "reverb_mix_text" => pct(s.reverb_mix),
            "volume_cap" => format!("VOLUME  ·  {}", db(s.output_db)),
            _ => {
                if k.ends_with("_prev") || k.ends_with("_next") || k=="load_preset" || k.starts_with("cat_tap_") || k.starts_with("cat_circle_") || k.starts_with("pool_tap_") { return Some("0".to_string()); }
                if let Some(base) = k.strip_suffix("_val") { if let Some(v)=m.val_text(base) { return Some(v); } }
                if let Some(base) = k.strip_suffix("_cap") {
                    if let (Some(lab), Some(val)) = (Self::cap_label(base), m.val_text(base)) {
                        return Some(format!("{}  ·  {}", lab, val));
                    }
                }
                if let Some(rest) = k.strip_prefix("row_") {
                    if let Some(n) = rest.strip_suffix("_on") {
                        if let Ok(n) = n.parse::<usize>() {
                            if (1..=8).contains(&n) { return Some(m.row_on(n)); }
                        }
                        return Some("0".to_string());
                    }
                    if let Ok(n) = rest.parse::<usize>() {
                        if (1..=8).contains(&n) { return Some(m.row_text(n)); }
                    }
                }
                return None;
            }
        };
        Some(out)
    }
}

#[no_mangle]
pub extern "C" fn drift_create(data_dir: *const c_char) -> *mut c_void {
    let dir = PathBuf::from(cstr(data_dir));
    match Drift::load(&dir) {
        Ok(m) => Box::into_raw(Box::new(m)) as *mut c_void,
        Err(_) => std::ptr::null_mut(),
    }
}

#[no_mangle]
pub extern "C" fn drift_destroy(p: *mut c_void) {
    if !p.is_null() { unsafe { drop(Box::from_raw(p as *mut Drift)); } }
}

#[no_mangle]
pub extern "C" fn drift_midi(p: *mut c_void, msg: *const u8, len: c_int) {
    if p.is_null() || msg.is_null() || len <= 0 { return; }
    let m = unsafe { &mut *(p as *mut Drift) };
    let bytes = unsafe { std::slice::from_raw_parts(msg, len as usize) };
    m.push_midi(bytes);
}

#[no_mangle]
pub extern "C" fn drift_set_param(p: *mut c_void, key: *const c_char, val: *const c_char) {
    if p.is_null() { return; }
    let m = unsafe { &mut *(p as *mut Drift) };
    let (k, v) = (cstr(key), cstr(val));
    m.set_param_str(&k, &v);
}

#[no_mangle]
pub extern "C" fn drift_get_param(p: *mut c_void, key: *const c_char, buf: *mut c_char, buf_len: c_int) -> c_int {
    if p.is_null() || buf.is_null() || buf_len <= 0 { return 0; }
    let m = unsafe { &*(p as *const Drift) };
    let s = match m.get_param_str(&cstr(key)) {
        Some(s) => s,
        None => return 0,
    };
    let bytes = s.as_bytes();
    let n = bytes.len().min((buf_len - 1) as usize);
    unsafe {
        std::ptr::copy_nonoverlapping(bytes.as_ptr() as *const c_char, buf, n);
        *buf.add(n) = 0;
    }
    n as c_int
}

#[no_mangle]
pub extern "C" fn drift_render(p: *mut c_void, out: *mut i16, frames: c_int) {
    if p.is_null() || out.is_null() || frames <= 0 { return; }
    let m = unsafe { &mut *(p as *mut Drift) };
    let block = m.render_block(frames as usize);
    let dst = unsafe { std::slice::from_raw_parts_mut(out, frames as usize * 2) };
    for (i, s) in block.iter().enumerate() {
        dst[i * 2] = (s[0].clamp(-1.0, 1.0) * 32767.0) as i16;
        dst[i * 2 + 1] = (s[1].clamp(-1.0, 1.0) * 32767.0) as i16;
    }
}

#[no_mangle]
pub extern "C" fn drift_song_pos(p: *mut c_void, ppq: f64, bpm: f64, playing: c_int, _frames: c_int) {
    if p.is_null() { return; }
    let m = unsafe { &mut *(p as *mut Drift) };
    m.ppq = ppq;
    if bpm > 0.0 { m.bpm = bpm; }
    m.playing = playing != 0;
}
