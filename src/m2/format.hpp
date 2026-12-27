#pragma once

#define NOMINMAX
#include <windows.h>
#include <mmreg.h>
#include <ks.h>
#include <ksmedia.h>

#include <cstring>

namespace m2 {

// The OS supplies a complete WAVEFORMATEX with cbSize following bytes.
// Accept only the core's native format, without remapping or conversion.
inline bool supported(const WAVEFORMATEX& mix) noexcept {
    if (mix.nSamplesPerSec != 48000 || (mix.nChannels != 1 && mix.nChannels != 2) ||
        mix.wBitsPerSample != 32 || mix.nBlockAlign != mix.nChannels * 4 ||
        mix.nAvgBytesPerSec != 48000u * mix.nBlockAlign) {
        return false;
    }
    if (mix.wFormatTag == WAVE_FORMAT_IEEE_FLOAT) {
        return mix.cbSize == 0;
    }
    if (mix.wFormatTag != WAVE_FORMAT_EXTENSIBLE ||
        mix.cbSize < sizeof(WAVEFORMATEXTENSIBLE) - sizeof(WAVEFORMATEX)) {
        return false;
    }
    WAVEFORMATEXTENSIBLE ext{};
    std::memcpy(&ext, &mix, sizeof(ext));
    if (ext.SubFormat != KSDATAFORMAT_SUBTYPE_IEEE_FLOAT || ext.Samples.wValidBitsPerSample != 32) {
        return false;
    }
    return mix.nChannels == 2 ? ext.dwChannelMask == (SPEAKER_FRONT_LEFT | SPEAKER_FRONT_RIGHT)
                              : ext.dwChannelMask == 0 || ext.dwChannelMask == SPEAKER_FRONT_CENTER ||
                                    ext.dwChannelMask == SPEAKER_FRONT_LEFT;
}

} // namespace m2
