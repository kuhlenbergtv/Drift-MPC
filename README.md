![Pad Magic — face](docs/face.png)

# Pad Magic — AC3 Technologies

A pad instrument for the Akai MPC (Live III / Live II, Gen 1
included). 256 presets in 8 categories — Analog, String Machine,
Ambient, Choir, Glass, Dark, Trap, Dirty South — played from AC3's
own engine-rendered pool: 16 instruments sampled on a minor-third
grid (C2–C6) with back-half loops, thick and heavy, seated exactly
as rendered.

- **uid** DRFT · **version** 1.1.0
- Engine: Rust, the family sampler-core (Ace / A.C.3. BASS lineage)
  plus a Pad Magic layer — sub oscillator, resonant filter with
  envelope/key/velocity tracking, ensemble, chorus, phaser, tempo
  delay, reverb with shimmer, and the authored Layer Mix blend
  (same instrument, detuned and darkened; no two-Part Multi in v1).
- Face macros: **Bright** (cutoff ×0.4–×2.2), **Shape** (detune +
  ensemble depth), **Time** (attack/release ×0.3–×2.5), **Magic**
  (LFO/ensemble motion depth) — all neutral at centre.
- Source of truth for the library: `presets/preset_plan.json` in
  the prep tree; `tools/gen_programs.py` regenerates the engine's
  program table and the VST parameter set from it.
- Pool → banks: `tools/make_banks.py` seats
  `~/workspace/analog-pads-build/pool` into `data/<bank>/`
  (byte-for-byte copies; zone gain 1.0, never trimmed).

Build: `./build.sh test | device | package`

Pad Magic v1.1.0: Original AC3 library-style UI (Home/Browser/Tone/FX tabs), preset-safe transpose -12..+12, category/pool/page taps. Uid DRFT kept. One bank is decoded asynchronously at a time (bounded bank memory; per-voice cold-storage streaming not claimed).
