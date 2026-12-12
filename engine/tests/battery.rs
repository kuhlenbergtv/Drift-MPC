//! DRIFT proof battery — real engine, real pool, real entry path
//! (MIDI in, params by string key, audio out). The full 256-preset
//! census must sound with nothing clipping; every face control must
//! prove it does audible work on a probe preset per category; the
//! browser, stepping and A/B paths must behave.
use drift_engine::Drift;
use std::path::PathBuf;

fn fresh() -> Drift {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..");
    Drift::load(&root).expect("engine loads with its pool")
}
fn set(m: &mut Drift, k: &str, v: &str) { m.set_param_str(k, v); }
fn get(m: &Drift, k: &str) -> String { m.get_param_str(k).unwrap_or_default() }

fn render(m: &mut Drift, secs: f32) -> Vec<[f32; 2]> {
    let blocks = (secs * 44100.0 / 512.0) as usize;
    let mut out = Vec::with_capacity(blocks * 512);
    for _ in 0..blocks { out.extend(m.render_block(512)); }
    out
}
fn rms(x: &[[f32; 2]]) -> f32 {
    (x.iter().map(|v| (v[0] * v[0] + v[1] * v[1]) as f64).sum::<f64>() / (2 * x.len().max(1)) as f64).sqrt() as f32
}
fn peak(x: &[[f32; 2]]) -> f32 {
    x.iter().fold(0.0f32, |a, v| a.max(v[0].abs()).max(v[1].abs()))
}
fn diff_ratio(a: &[[f32; 2]], b: &[[f32; 2]]) -> f32 {
    let n = a.len().min(b.len());
    if n == 0 { return 0.0; }
    let d: f64 = (0..n).map(|i| {
        let dl = (a[i][0] - b[i][0]) as f64;
        let dr = (a[i][1] - b[i][1]) as f64;
        dl * dl + dr * dr
    }).sum();
    (d / (2 * n) as f64).sqrt() as f32 / rms(&a[..n]).max(1e-6)
}
fn note_on(m: &mut Drift, n: u8, v: u8) { m.push_midi(&[0x90, n, v]); }
fn note_off(m: &mut Drift, n: u8) { m.push_midi(&[0x80, n, 0]); }
fn chord(m: &mut Drift) { note_on(m, 48, 100); note_on(m, 52, 96); note_on(m, 55, 92); }
fn chord_off(m: &mut Drift) { note_off(m, 48); note_off(m, 52); note_off(m, 55); }

/// Render (discarding) until the background loader reports the bank
/// seated, or give up after ~45 s of blocks.
fn wait_bank(m: &mut Drift) {
    for _ in 0..4000 {
        if get(m, "pool_status") == "2" { return; }
        m.render_block(512);
    }
    panic!("bank never seated, pool_status={}", get(m, "pool_status"));
}

#[test]
fn census_all_256_presets_sound() {
    let mut m = fresh();
    let mut max_peak = 0.0f32;
    let mut min_rms = f32::MAX;
    let mut quietest = 0usize;
    for i in 0..256 {
        set(&mut m, "preset", &i.to_string());
        wait_bank(&mut m);
        chord(&mut m);
        let a = render(&mut m, 2.5);
        chord_off(&mut m);
        let _ = render(&mut m, 0.3);
        let r = rms(&a);
        let p = peak(&a);
        assert!(r > 0.003, "preset {i} ({}) silent: rms {r}", get(&m, "preset_name"));
        assert!(p <= 0.999, "preset {i} ({}) clips: peak {p}", get(&m, "preset_name"));
        if r < min_rms { min_rms = r; quietest = i; }
        max_peak = max_peak.max(p);
    }
    println!("CENSUS 256/256 sound; max peak {max_peak:.4}; min rms {min_rms:.4} (preset {quietest})");
}

#[test]
fn silence_without_notes() {
    let mut m = fresh();
    let a = render(&mut m, 1.0);
    assert!(peak(&a) == 0.0, "engine must be silent with no notes, peak {}", peak(&a));
}

/// One probe preset per category: every control must change the sound.
/// Modes: "hold" = sustained chord render; "tail" = staccato strike
/// + tail render (time-based FX); "attack" = onset window; "glide" =
/// legato strike while a note is held.
#[test]
fn controls_bite_per_category() {
    let probes: &[(&str, &str, &str, &str)] = &[
        ("macro_bright", "0", "1", "hold"),
        ("macro_shape", "0", "1", "hold"),
        ("macro_time", "0", "1", "attack"),
        ("macro_drift", "0", "1", "hold"),
        ("cutoff", "200", "9000", "hold"),
        ("resonance", "0", "0.95", "hold"),
        ("attack", "0.01", "3", "attack"),
        ("release", "0.2", "8", "tail"),
        ("detune", "-40", "40", "hold"),
        ("ensemble_mix", "0", "1", "hold"),
        ("ensemble_rate", "0.05", "1.5", "hold"),
        ("lfo_filter", "0", "1", "hold"),
        ("lfo_pan", "0", "1", "hold"),
        ("chorus_mix", "0", "1", "hold"),
        ("mod2_mix", "0", "1", "hold"),
        ("delay_mix", "0", "0.8", "tail"),
        ("delay_fb", "0", "0.85", "tail"),
        ("reverb_mix", "0", "1", "tail"),
        ("reverb_decay", "0.5", "11", "tail"),
        ("shimmer", "0", "1", "tail"),
        ("drive", "0", "1", "hold"),
        ("width", "0", "1", "hold"),
        ("sub_level", "0", "1", "hold"),
        ("layer_mix", "0", "1", "hold"),
        ("output_db", "-18", "6", "hold"),
        ("tone", "0", "1", "hold"),
        ("glide", "0", "600", "glide"),
        ("delay_time", "0", "6", "tail"),
        ("movement", "0", "2", "hold"),
    ];
    let mut m = fresh();
    for cat in 0..8usize {
        let probe = cat * 32;
        for (key, va, vb, mode) in probes {
            let render_side = |m: &mut Drift, val: &str| -> Vec<[f32; 2]> {
                set(m, "preset", &probe.to_string());
                wait_bank(m);
                set(m, key, val);
                match *mode {
                    "attack" => {
                        chord(m);
                        let a = render(m, 1.2);
                        chord_off(m);
                        let _ = render(m, 0.2);
                        a
                    }
                    "tail" => {
                        chord(m);
                        let _ = render(m, 0.4);
                        chord_off(m);
                        render(m, 2.2)
                    }
                    "glide" => {
                        note_on(m, 48, 100);
                        let _ = render(m, 0.8);
                        note_on(m, 52, 100); // legato strike while held
                        let a = render(m, 1.2);
                        note_off(m, 48); note_off(m, 52);
                        let _ = render(m, 0.2);
                        a
                    }
                    _ => {
                        chord(m);
                        let a = render(m, 1.6);
                        chord_off(m);
                        let _ = render(m, 0.2);
                        a
                    }
                }
            };
            let a = render_side(&mut m, va);
            let b = render_side(&mut m, vb);
            let d = diff_ratio(&a, &b);
            assert!(d > 0.02, "cat {cat} probe {probe}: control {key} {va} vs {vb} barely differs (ratio {d:.4})");
        }
        println!("controls bite: category {cat} probe preset {probe} OK");
    }
    // power must silence
    set(&mut m, "preset", "0");
    wait_bank(&mut m);
    set(&mut m, "power", "0");
    chord(&mut m);
    let a = render(&mut m, 1.0);
    chord_off(&mut m);
    assert!(rms(&a) < 0.0005, "power off must silence, rms {}", rms(&a));
    set(&mut m, "power", "1");
}

#[test]
fn browser_stepping_and_ab() {
    let mut m = fresh();
    // browser: Trap category, first row is the hero preset
    set(&mut m, "category", "6");
    assert_eq!(get(&m, "row_1"), "Houston Fog I");
    assert_eq!(get(&m, "cat_header"), "TRAP — HOUSTON FOG / MINOR SMOKE");
    set(&mut m, "row_1", "1");
    wait_bank(&mut m);
    assert_eq!(get(&m, "preset"), "192");
    assert_eq!(get(&m, "preset_name"), "Houston Fog I");
    assert_eq!(get(&m, "row_1_on"), "1");
    assert_eq!(get(&m, "preset_cat"), "TRAP · DARK");
    assert_eq!(get(&m, "preset_meta"), "Trap · Dark · Sub Heavy");
    assert_eq!(get(&m, "pool_line"), "POOL HOUSTON FOG · LAYER SINGLE");
    // stepping
    set(&mut m, "preset_next", "1");
    assert_eq!(get(&m, "preset"), "193");
    set(&mut m, "preset_prev", "1");
    assert_eq!(get(&m, "preset"), "192");
    // every category's first row is its first preset
    let firsts = ["Obsidian Stack I", "Venetian Strings I", "Granular Haze I", "Formant Choir I",
                  "Glass Cathedral I", "Midnight Poly I", "Houston Fog I", "Memphis Rain I"];
    for (c, name) in firsts.iter().enumerate() {
        set(&mut m, "category", &c.to_string());
        assert_eq!(get(&m, "row_1"), *name, "category {c} row_1");
    }
    // A/B: tweak, flip (B = program copy), tweak, flip back
    set(&mut m, "preset", "0");
    wait_bank(&mut m);
    let authored = get(&m, "cutoff");
    set(&mut m, "cutoff", "500");
    set(&mut m, "ab", "1");
    assert_eq!(get(&m, "cutoff"), authored, "B slot starts as the program copy");
    set(&mut m, "cutoff", "900");
    set(&mut m, "ab", "0");
    assert_eq!(get(&m, "cutoff"), "500.000", "A slot kept the tweak");
    set(&mut m, "ab", "1");
    assert_eq!(get(&m, "cutoff"), "900.000", "B slot kept its tweak");
}

#[test]
fn every_param_answers() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..");
    let doc: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(root.join("vst/params.json")).unwrap()).unwrap();
    let m = fresh();
    for p in doc["params"].as_array().unwrap() {
        let k = p["key"].as_str().unwrap();
        assert!(m.get_param_str(k).is_some(), "param {k} has no get_param answer");
    }
}

#[test]
fn pad_magic_transpose_and_taps() {
    let mut m=fresh(); set(&mut m,"transpose","12"); assert_eq!(get(&m,"transpose"),"12");
    set(&mut m,"preset","40"); wait_bank(&mut m); assert_eq!(get(&m,"transpose"),"12","preset-safe");
    assert_eq!(get(&m,"category"),"1"); assert_eq!(get(&m,"browser_page"),"1");
    set(&mut m,"cat_tap_6","1"); assert_eq!(get(&m,"preset"),"192");
    set(&mut m,"browser_page","2"); assert_eq!(get(&m,"row_1"),"Minor Smoke I");
    set(&mut m,"pool_tap_5","1"); assert_eq!(get(&m,"preset_name"),"Delta Church I");
    // transposed note sounds and releases via raw note-off
    wait_bank(&mut m); note_on(&mut m,48,110); let a=render(&mut m,1.5); assert!(rms(&a)>0.003);
    note_off(&mut m,48); let _=render(&mut m,0.2);
    set(&mut m,"transpose_prev","1"); assert_eq!(get(&m,"transpose"),"11");
}
