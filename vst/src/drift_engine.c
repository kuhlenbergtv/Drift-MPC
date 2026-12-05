/* DRIFT — Open MPC engine shim.
 * The plugin (vendored sampler-core plus the DRIFT layer) is a Rust
 * static library (engine/, built by build.sh into
 * vst/native/libdrift_engine.a); this file only adapts its C ABI
 * to the mpc_engine() contract in wrapper/engine.h. */
#include "engine.h"
#include <stddef.h>

extern void *drift_create(const char *data_dir);
extern void drift_destroy(void *inst);
extern void drift_midi(void *inst, const uint8_t *msg, int len);
extern void drift_set_param(void *inst, const char *key, const char *val);
extern int drift_get_param(void *inst, const char *key, char *buf, int buf_len);
extern void drift_render(void *inst, int16_t *out_lr, int frames);
extern void drift_song_pos(void *inst, double ppq, double bpm, int playing, int frames);

static const mpc_engine_t DRIFT_ENGINE = {
    drift_create,
    drift_destroy,
    drift_midi,
    drift_set_param,
    drift_get_param,
    drift_render,
    NULL, /* process: an instrument, not an effect */
    drift_song_pos,
};

const mpc_engine_t *mpc_engine(void) { return &DRIFT_ENGINE; }
