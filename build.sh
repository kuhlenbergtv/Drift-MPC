#!/usr/bin/env bash
# Build driver for the Pad Magic MPC Live III (Gen2) / Live II (Gen1) port.
#   ./build.sh test     Rust engine (host arch) + proof tests + tools/test_port.sh
#   ./build.sh device   both ARM slices (manual gcc link, build_port.sh's
#                       exact commands — docker is unavailable in this VM)
#   ./build.sh package  device + release.py packages for both slices
#   ./build.sh all      test, then device
set -euo pipefail
cd "$(dirname "$0")"
export MPC_VST="${MPC_VST:-$HOME/workspace/open-mpc-restored/mpc-vst-plugins}"
source ~/workspace/masterplan-clone/rust/env.sh
export RUSTUP_TOOLCHAIN=stable
export PYTHONPATH="$HOME/.local/lib/python3.12/site-packages${PYTHONPATH:+:$PYTHONPATH}"

phase_art() {
  python3 tools/make_pad_magic_art.py
}

phase_test() {
  cargo build --release --offline -p drift-engine
  mkdir -p vst/native
  cp target/release/libdrift_engine.a vst/native/
  cargo test --release --offline -p drift-engine -- --test-threads=1
  cargo test --release --offline -p sampler-core -- --test-threads=1
  # Pool fixture in the on-device layout (dir of the host_test binary
  # + MODULE_SUBDIR "engine"): engine/data/<bank>.
  mkdir -p vst/build/engine
  rm -rf vst/build/engine/data
  cp -rl data vst/build/engine/data
  "$MPC_VST/tools/test_port.sh" vst/vst.json
}

gen_skin() {
  # params.h, the skin and the plugin-list entry (artwork renderer is
  # tools/html_art.py on the host — no docker needed for the skin).
  python3 "$MPC_VST/tools/gen_vst.py" vst/vst.json
}

link_so64_zig() {
  # zig cc caps BOTH slices at glibc 2.31 so they also load on MPC OS 2.x
  # (glibc 2.32); the Ubuntu noble cross gcc stamps 2.39 from its sysroot.
  mkdir -p vst/build/aarch64
  eval "$(python3 "$MPC_VST/tools/gen_vst.py" vst/vst.json --shell)"
  "$HOME/workspace/tools-bin/zig/zig" cc -target aarch64-linux-gnu.2.31 \
    -O2 -Wall -Wextra -Wno-unused-parameter -fPIC -shared -fvisibility=hidden -std=gnu11 \
    $CFLAGS $CFLAGS_A64 -Ivst/build -I"$MPC_VST/wrapper" \
    vst/src/drift_engine.c "$MPC_VST/wrapper/vst2_wrap.c" \
    vst/native/libdrift_engine.a $LIBS -lpthread -ldl -lunwind -Wl,--no-undefined \
    -o vst/build/aarch64/padmagic.so
  "$HOME/workspace/tools-bin/zig/zig" objcopy --strip-all vst/build/aarch64/padmagic.so vst/build/aarch64/padmagic.so.stripped
  mv vst/build/aarch64/padmagic.so.stripped vst/build/aarch64/padmagic.so
  echo "glibc ceiling vst/build/aarch64: $(readelf -V vst/build/aarch64/padmagic.so | grep -o 'GLIBC_[0-9.]*' | sort -uV | tail -1)"
}

phase_device64() {
  cargo build --release --offline -p drift-engine --target aarch64-unknown-linux-gnu
  cp target/aarch64-unknown-linux-gnu/release/libdrift_engine.a vst/native/
  gen_skin
  link_so64_zig
}

link_so32_zig() {
  # zig cc caps the armv7 slice at glibc 2.31 so it also loads on MPC OS 2.x
  # (glibc 2.32); the Ubuntu noble cross gcc stamps 2.39 from its sysroot.
  eval "$(python3 "$MPC_VST/tools/gen_vst.py" vst/vst.json --shell)"
  "$HOME/workspace/tools-bin/zig/zig" cc -target arm-linux-gnueabihf.2.31 \
    -O2 -Wall -Wextra -Wno-unused-parameter -fPIC -shared -fvisibility=hidden -std=gnu11 \
    $CFLAGS $CFLAGS_ARM -Ivst/build -I"$MPC_VST/wrapper" \
    vst/src/drift_engine.c "$MPC_VST/wrapper/vst2_wrap.c" \
    vst/native/libdrift_engine.a $LIBS -lpthread -ldl -lunwind -Wl,--no-undefined \
    -o vst/build/padmagic.so
  "$HOME/workspace/tools-bin/zig/zig" objcopy --strip-all vst/build/padmagic.so vst/build/padmagic.so.stripped
  mv vst/build/padmagic.so.stripped vst/build/padmagic.so
  echo "glibc ceiling vst/build: $(readelf -V vst/build/padmagic.so | grep -o 'GLIBC_[0-9.]*' | sort -uV | tail -1)"
}

phase_device32() {
  cargo build --release --offline -p drift-engine --target armv7-unknown-linux-gnueabihf
  cp target/armv7-unknown-linux-gnueabihf/release/libdrift_engine.a vst/native/
  link_so32_zig
  # restore the aarch64 engine archive for any later phase
  cp target/aarch64-unknown-linux-gnu/release/libdrift_engine.a vst/native/ 2>/dev/null || true
}

phase_package() {
  mkdir -p "$PWD/.tmp-release"
  export TMPDIR="$PWD/.tmp-release"
  phase_art
  phase_device64
  phase_device32
  local skin="vst/build/skin/AC3 Technologies - VST - Pad Magic"
  cp vst/LICENSE.txt "$skin/LICENSE.txt"
  cp README.md MANUAL.md "$skin/"
  python3 - "$skin" <<'PYEOF'
import sys
from PIL import Image
p = sys.argv[1] + "/Plugin Skins/browser_images/soundsmode.png"
im = Image.open(p)
assert im.size == (270, 110), f"browser thumbnail is {im.size}, want (270, 110)"
print("browser thumbnail OK", im.size)
PYEOF
  python3 "$MPC_VST/tools/release.py" \
    --so vst/build/aarch64/padmagic.so \
    --skin "$skin" \
    --entry vst/build/pluginlist-entry.xml \
    --version 1.1.0 \
    --extra data:engine/data \
    --repo kuhlenbergtv/Pad-Magic-MPC \
    --license Proprietary --user-data Presets --id drift --retire "AC3 Technologies - VST - DRIFT" \
    --about "Pad Magic (AC3 Technologies) - pad instrument for MPC: 256 categorized presets in 8 categories (Analog, String Machine, Ambient, Choir, Glass, Dark, Trap, Dirty South) over AC3's own engine-rendered pool of 16 instruments. Bright/Shape/Time/Magic macros, resonant filter with envelope tracking, ensemble, chorus, phaser, tempo delay, reverb with shimmer, authored layer blend and sub oscillator. Original AC3 DSP and sample pool throughout." \
    -o dist
  local z64 z32
  z64="$(ls dist/*-mpc-aarch64.zip)"
  python3 "$MPC_VST/tools/folder_zip.py" "$z64" "${z64%-mpc-aarch64.zip}-folder.zip"
  python3 "$MPC_VST/tools/catalog_check.py" "$z64" || true
  python3 "$MPC_VST/tools/release.py" \
    --so vst/build/padmagic.so \
    --skin "$skin" \
    --entry vst/build/pluginlist-entry.xml \
    --version 1.1.0 \
    --extra data:engine/data \
    --repo kuhlenbergtv/Pad-Magic-MPC \
    --license Proprietary --user-data Presets --id drift --retire "AC3 Technologies - VST - DRIFT" \
    --about "Pad Magic (AC3 Technologies) - pad instrument for MPC: 256 categorized presets in 8 categories (Analog, String Machine, Ambient, Choir, Glass, Dark, Trap, Dirty South) over AC3's own engine-rendered pool of 16 instruments. Bright/Shape/Time/Magic macros, resonant filter with envelope tracking, ensemble, chorus, phaser, tempo delay, reverb with shimmer, authored layer blend and sub oscillator. Original AC3 DSP and sample pool throughout." \
    -o dist
  z32="$(ls dist/*-mpc-armv7.zip)"
  python3 "$MPC_VST/tools/folder_zip.py" "$z32" "${z32%-mpc-armv7.zip}-live2-folder.zip"
  python3 "$MPC_VST/tools/catalog_check.py" "$z32" || true
  ls -la dist/
}

case "${1:-all}" in
  art) phase_art ;;
  test) phase_art; phase_test ;;
  device) phase_art; phase_device64; phase_device32 ;;
  package) phase_package ;;
  all) phase_art; phase_test; phase_device64; phase_device32 ;;
  *) echo "usage: $0 [art|test|device|package|all]" >&2; exit 2 ;;
esac
