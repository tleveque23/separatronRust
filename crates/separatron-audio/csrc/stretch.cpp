// A small C interface to Signalsmith Stretch for Separatron (src/stretch.rs).
// Buffers are interleaved: frame i, channel c is at [i * channels + c].
#include "signalsmith-stretch/signalsmith-stretch.h"

#include <cstddef>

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

}  // namespace

struct separatron_stretch {
    signalsmith::stretch::SignalsmithStretch<float> stretch;
    int channels;
};

extern "C" {

separatron_stretch *separatron_stretch_new(int channels, float sample_rate) {
    auto *handle = new separatron_stretch;
    handle->channels = channels;
    handle->stretch.presetDefault(channels, sample_rate);
    return handle;
}

void separatron_stretch_free(separatron_stretch *handle) { delete handle; }

void separatron_stretch_reset(separatron_stretch *handle) { handle->stretch.reset(); }

int separatron_stretch_input_latency(const separatron_stretch *handle) {
    return handle->stretch.inputLatency();
}

int separatron_stretch_output_latency(const separatron_stretch *handle) {
    return handle->stretch.outputLatency();
}

void separatron_stretch_seek(separatron_stretch *handle, float *input, int frames, double rate) {
    handle->stretch.seek(Interleaved{input, handle->channels}, frames, rate);
}

void separatron_stretch_process(separatron_stretch *handle, float *input, int input_frames, float *output,
                                int output_frames) {
    handle->stretch.process(Interleaved{input, handle->channels}, input_frames,
                            Interleaved{output, handle->channels}, output_frames);
}

}  // extern "C"
