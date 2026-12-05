#include "signalsmith-stretch/signalsmith-stretch.h"
#include <cstdint>

struct OpenVoxStretch {
    signalsmith::stretch::SignalsmithStretch<float> stretch;
};

extern "C" {

OpenVoxStretch* openvox_stretch_create(int32_t block_samples, int32_t interval_samples) {
    auto* ctx = new OpenVoxStretch();
    ctx->stretch.configure(1, block_samples, interval_samples, true);
    ctx->stretch.setFormantBase(0.0f);
    return ctx;
}

void openvox_stretch_destroy(OpenVoxStretch* ctx) {
    delete ctx;
}

void openvox_stretch_reset(OpenVoxStretch* ctx) {
    if (ctx) {
        ctx->stretch.reset();
    }
}

void openvox_stretch_set_params(
    OpenVoxStretch* ctx,
    float pitch_semitones,
    float formant_semitones,
    float tonality_limit
) {
    if (!ctx) return;
    ctx->stretch.setTransposeSemitones(pitch_semitones, tonality_limit);
    ctx->stretch.setFormantSemitones(formant_semitones, true);
}

void openvox_stretch_process_mono(
    OpenVoxStretch* ctx,
    const float* input,
    float* output,
    int32_t samples
) {
    if (!ctx || !input || !output || samples <= 0) return;
    const float* in_ptrs[1] = { input };
    float* out_ptrs[1] = { output };
    ctx->stretch.process(in_ptrs, samples, out_ptrs, samples);
}

}
