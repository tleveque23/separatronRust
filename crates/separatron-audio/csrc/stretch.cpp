// A small C interface to Signalsmith Stretch for Separatron (src/stretch.rs).
// Buffers are interleaved: frame i, channel c is at [i * channels + c].
#include "signalsmith-stretch/signalsmith-stretch.h"

#include <cstddef>
#include <memory>

namespace {

struct Interleaved {
    float *data;
    int channels;

    struct Channel {
        float *data;
        int channel;
        int channels;
        float &operator[](int index) { return data[std::size_t(index) * channels + channel]; }
    };

    Channel operator[](int channel) { return Channel{data, channel, channels}; }
};

struct ConstInterleaved {
    const float *data;
    int channels;

    struct Channel {
        const float *data;
        int channel;
        int channels;
        float operator[](int index) const { return data[std::size_t(index) * channels + channel]; }
    };

    Channel operator[](int channel) const { return Channel{data, channel, channels}; }
};

}  // namespace

struct separatron_stretch {
    // Fixed seed avoids std::random_device{}() throwing std::system_error in restricted environments.
    signalsmith::stretch::SignalsmithStretch<float> stretch{0};
    int channels = 0;
};

extern "C" {

separatron_stretch *separatron_stretch_new(int channels, float sample_rate) noexcept {
    if (channels <= 0 || sample_rate < 100.0f) return nullptr;
    try {
        auto handle = std::make_unique<separatron_stretch>();
        handle->channels = channels;
        handle->stretch.presetDefault(channels, sample_rate);
        return handle.release();
    } catch (...) {
        return nullptr;
    }
}

void separatron_stretch_free(separatron_stretch *handle) noexcept { delete handle; }

void separatron_stretch_reset(separatron_stretch *handle) noexcept {
    if (!handle) return;
    try {
        handle->stretch.reset();
    } catch (...) {
    }
}

int separatron_stretch_input_latency(const separatron_stretch *handle) noexcept {
    if (!handle) return 0;
    try {
        return handle->stretch.inputLatency();
    } catch (...) {
        return 0;
    }
}

int separatron_stretch_output_latency(const separatron_stretch *handle) noexcept {
    if (!handle) return 0;
    try {
        return handle->stretch.outputLatency();
    } catch (...) {
        return 0;
    }
}

void separatron_stretch_seek(separatron_stretch *handle, const float *input, int frames, double rate) noexcept {
    if (!handle || !input || frames < 0) return;
    try {
        handle->stretch.seek(ConstInterleaved{input, handle->channels}, frames, rate);
    } catch (...) {
    }
}

void separatron_stretch_set_transpose(separatron_stretch *handle, float semitones) noexcept {
    if (!handle) return;
    try {
        handle->stretch.setTransposeSemitones(semitones);
    } catch (...) {
    }
}

void separatron_stretch_process(separatron_stretch *handle, const float *input, int input_frames, float *output,
                                int output_frames) noexcept {
    if (!handle || !input || !output || input_frames < 0 || output_frames < 0) return;
    try {
        handle->stretch.process(ConstInterleaved{input, handle->channels}, input_frames,
                                Interleaved{output, handle->channels}, output_frames);
    } catch (...) {
    }
}

}  // extern "C"
