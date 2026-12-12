# Pad Magic CPU and button audit — v1.1.0

## CPU (native desk, interleaved before/after, medians of 3)

Exact hoists/caches only in the measured paths: per-voice pitch-offset
multiplier, drive normalization, layer low-pass and DC/mono coefficients,
reverb indices resolved once per frame, no browser Vec allocation, and
scratch buffers overwritten by the engines instead of re-zeroed.

| scenario | before | after | change |
|---|---:|---:|---:|
| idle | 0.024584 | 0.020129 | -18.1% |
| 3 notes / 6 voices | 0.041240 | 0.036868 | -10.6% |
| 8 notes / 16 voices | 0.065297 | 0.055527 | -15.0% |
| worst 16 notes / 32 voices, all FX | 0.103534 | 0.090182 | -12.9% |

Values are elapsed/audio time on the build host, not device CPU.
All four output hashes were identical before/after in every run:
idle 386b438fa36ca325, chord3 3a1170494de20832,
notes8 fceac297cd786b72, worst16 495cbcc5cc768969.
Bench: `engine/examples/cpu_bench.rs`.

## Proven defects fixed

- Home category circles reused the sidebar button definition: a 160x25
  button inside each 116x130 circle seat. Circles now have distinct
  `cat_circle_0..7` momentary parameters and full-size definitions.
- Sampler-core clamped attack to 4 s and release to 8 s, so the top of
  Pad Magic's controls could not fully bite. Core limits now cover the
  product effective ranges (12 s attack, 16 s release); 4 vs 10 s attack
  and 8 vs 12 s release are tested.
- Q-Links were not in face reading order and FX power was touch-only.
  Header controls now come first left-to-right, then the face rows;
  Tone and FX use two banks and power is bound.
- Duplicate note-ons no longer duplicate the held-note list.

## Button/control proof

The battery now directly exercises all 8 circles, all 8 sidebar
categories, all 6 pool tiles, 4 browser pages x 8 rows, preset wrap,
transpose clamps, all delay-time and movement options, Load Preset,
momentary-zero, A/B and power, plus filter env, decay, sustain, LFO rate,
velocity bright, key track, chorus rate, phaser rate, reverb size,
mono below and Sub Pulse in addition to the existing category battery.

Hardware still owed: Live III and Gen 1 load, touch, big-knob scroll,
Q-Link feel and real device CPU. One bank is decoded asynchronously at
a time; per-voice cold-storage streaming is not claimed.
