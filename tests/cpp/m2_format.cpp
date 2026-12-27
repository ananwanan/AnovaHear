#include "format.hpp"

#include <cstdio>
#include <cstdlib>

namespace {

void check(bool ok, int line) {
    if (!ok) {
        std::fprintf(stderr, "m2_format.cpp line %d failed\n", line);
        std::exit(EXIT_FAILURE);
    }
}

#define CHECK(test) check((test), __LINE__)

} // namespace

int main() {
    using m2::supported;
    WAVEFORMATEXTENSIBLE ext{};
    auto& mix = ext.Format;
    mix = {WAVE_FORMAT_IEEE_FLOAT, 2, 48000, 384000, 8, 32, 0};
    CHECK(supported(mix));
    mix.wFormatTag = WAVE_FORMAT_EXTENSIBLE;
    CHECK(!supported(mix));
    mix.cbSize = sizeof(ext) - sizeof(mix);
    ext.dwChannelMask = SPEAKER_FRONT_LEFT | SPEAKER_FRONT_RIGHT;
    ext.Samples.wValidBitsPerSample = 32;
    ext.SubFormat = KSDATAFORMAT_SUBTYPE_PCM;
    CHECK(!supported(mix));
    ext.SubFormat = KSDATAFORMAT_SUBTYPE_IEEE_FLOAT;
    CHECK(supported(mix));
    ext.dwChannelMask = SPEAKER_FRONT_CENTER;
    CHECK(!supported(mix));
    mix = {WAVE_FORMAT_EXTENSIBLE, 1, 48000, 192000, 4, 32, 22};
    CHECK(supported(mix));
    ext.Samples.wValidBitsPerSample = 24;
    CHECK(!supported(mix));
    mix = {WAVE_FORMAT_IEEE_FLOAT, 1, 48000, 192000, 4, 32, 0};
    CHECK(supported(mix));
    const auto valid = mix;
    mix.nSamplesPerSec = 44100;
    CHECK(!supported(mix));
    mix = valid;
    mix.nChannels = 3;
    CHECK(!supported(mix));
    mix = valid;
    mix.nAvgBytesPerSec = 0;
    CHECK(!supported(mix));
    mix = valid;
    mix.nBlockAlign = 2;
    CHECK(!supported(mix));
    mix = valid;
    mix.wFormatTag = WAVE_FORMAT_PCM;
    CHECK(!supported(mix));
    return 0;
}
