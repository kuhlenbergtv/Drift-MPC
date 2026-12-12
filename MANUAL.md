# Pad Magic — Manual

**Pad Magic** is a pad instrument for MPC. 256 presets, 8 categories,
one pool of AC3's own rendered pads.

## Pages

- **HOME** — category circles and sound-bank tiles load real presets.
  Brightness, Shape, Time and Magic macros sit with Chorus, Phaser,
  Delay, Reverb and Master.
- **BROWSER** — category tabs, four page tabs per category, eight
  presets per page, and Load Preset. No scroll slider.
- **TONE** — filter, amp envelope, detune, ensemble, LFO,
  velocity brightness, key tracking, glide, layer mix and sub level.
- **FX** — chorus, phaser, drive, tempo delay in note values,
  reverb with shimmer, width, mono-below, master, movement and power.

## Notes

- Transpose (-12..+12 semitones) is top-right on every page and stays
  put across preset changes.
- Macros are neutral at centre: Brightness scales cutoff and filter
  envelope, Time scales attack and release, Shape pushes detune and
  ensemble depth, Magic pushes LFO and ensemble motion.
- Layer Mix is the preset's authored blend: the same pad detuned and
  darkened underneath itself.
- Glide crossfades between recordings on legato strikes. Chords never glide.
- A/B keeps two sound states per preset.
- Q-Links follow the face. Tone uses two Q-Link banks; FX power is touch-only because its 16 Q-Links carry the knobs, delay time and movement.
- One sample bank is decoded asynchronously at a time, bounding bank
  memory. Per-voice cold-storage streaming is not claimed.
