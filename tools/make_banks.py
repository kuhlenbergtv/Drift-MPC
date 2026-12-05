#!/usr/bin/env python3
"""Seat the DRIFT pool as sampler-core sidecar banks.

Reads ~/workspace/analog-pads-build/pool/manifest.json and writes
data/<bank>/instrument.json + the WAVs (copied byte-for-byte, exactly
as rendered -- never trimmed, never re-gained; zone gain is 1.0).

Zones: one per rendered note (minor-third grid), key range = root -1
.. root +1 (first zone extends to 0, last to 127), full velocity
range, loop = the manifest's back-half loop with a 4096-frame
equal-power crossfade in the core.
"""
import json, os, shutil, sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
POOL = os.path.expanduser("~/workspace/analog-pads-build/pool")
SR = 44100
XFADE = 4096


def bank_name(inst_name):
    return inst_name.replace(" ", "").lower()


def main():
    man = json.load(open(os.path.join(POOL, "manifest.json")))
    out_root = os.path.join(ROOT, "data")
    total = 0
    for ii, inst in enumerate(man["instruments"]):
        bank = bank_name(inst["name"])
        bdir = os.path.join(out_root, bank)
        os.makedirs(bdir, exist_ok=True)
        files = sorted(inst["files"], key=lambda f: f["midi"])
        zones = []
        for zi, f in enumerate(files):
            root = f["midi"]
            lo = 0 if zi == 0 else root - 1
            hi = 127 if zi == len(files) - 1 else root + 1
            src = os.path.join(POOL, f["file"])
            dst = os.path.join(bdir, os.path.basename(f["file"]))
            shutil.copyfile(src, dst)
            total += os.path.getsize(dst)
            zones.append({
                "key_range": [lo, hi],
                "root_note": root,
                "vel_range": [0, 127],
                "file": os.path.basename(f["file"]),
                "gain": 1.0,
                "loop": {
                    "start": int(round(f["loop_start_s"] * SR)),
                    "end": int(round(f["loop_end_s"] * SR)),
                    "xfade_len": XFADE,
                },
            })
        manifest = {
            "name": inst["name"],
            "zones": zones,
            "behaviour": {
                "one_shot": False,
                "sustain": "simple",
                "release_fade_ms": 30.0,
                "release_gain_divisor": 90.0,
                "release_gain_max": 1.6,
                "release_pitch_follow": True,
                "release_gain_from_on_velocity": False,
                "voice_cap": 24,
                "rng_seed": 0x5EED0001 + ii,
            },
        }
        with open(os.path.join(bdir, "instrument.json"), "w") as fh:
            json.dump(manifest, fh, indent=1)
        print(f"{bank}: {len(zones)} zones")
    print(f"total bytes seated: {total}")


if __name__ == "__main__":
    sys.exit(main())
