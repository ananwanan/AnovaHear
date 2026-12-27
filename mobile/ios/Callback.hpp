#pragma once

#include "mobile.hpp"

#include <AudioToolbox/AudioToolbox.h>

#include <algorithm>
#include <array>
#include <atomic>
#include <cmath>
#include <cstdint>

namespace ios_bench {

// One serialized RemoteIO render thread owns the scratch buffer and timeline.
// The controller keeps this object live until the Audio Unit is disposed.
struct Callback final {
    m7::Session session;
    AudioUnit unit = nullptr;
    std::array<float, m2::Bridge::max_packet> input{};
    bool received = false;
    double expected = 0;

    Callback(m7::Route route, unsigned prefill, m2::Bridge::Clock clock = m7::now_ns)
        : session(route, prefill, clock) {}

    // Used by the real callback and by the device-free AudioToolbox tests.
    template <class Read>
    OSStatus render(AudioUnitRenderActionFlags* flags, const AudioTimeStamp* stamp,
                    UInt32 bus, UInt32 frames, AudioBufferList* data,
                    std::uint64_t start, Read read) noexcept {
        if (!flags || !data || data->mNumberBuffers != 1 || !frames || frames > input.size() ||
            data->mBuffers[0].mNumberChannels != 1 || !data->mBuffers[0].mData ||
            reinterpret_cast<std::uintptr_t>(data->mBuffers[0].mData) % alignof(float) ||
            data->mBuffers[0].mDataByteSize < frames * sizeof(float)) {
            session.stop(m7::Stop::invalid);
            if (flags) {
                *flags |= kAudioUnitRenderAction_OutputIsSilence;
            }
            return kAudio_ParamError; // No trusted span to clear.
        }
        // RemoteIO lends one writable mono client buffer disjoint from our
        // fixed capture storage for this invocation. Retain neither OS span.
        auto* out = static_cast<float*>(data->mBuffers[0].mData);
        const auto mute = [&]() {
            std::fill_n(out, frames, 0.0f);
            *flags |= kAudioUnitRenderAction_OutputIsSilence;
            return noErr;
        };
        if (!session.active()) {
            return mute();
        }
        if (bus != 0 || !stamp || !(stamp->mFlags & kAudioTimeStampSampleTimeValid) ||
            !std::isfinite(stamp->mSampleTime) || (received && stamp->mSampleTime != expected)) {
            session.stop(m7::Stop::device);
            return mute();
        }
        received = true;
        expected = stamp->mSampleTime + frames;
        const auto bytes = static_cast<UInt32>(frames * sizeof(float));
        AudioBufferList capture{1, {{1, bytes, input.data()}}};
        AudioUnitRenderActionFlags action = 0;
        if (read(unit, &action, stamp, 1, frames, &capture) != noErr ||
            capture.mNumberBuffers != 1 || capture.mBuffers[0].mData != input.data() ||
            capture.mBuffers[0].mNumberChannels != 1 || capture.mBuffers[0].mDataByteSize != bytes ||
            (action & kAudioUnitRenderAction_PostRenderError)) {
            session.stop(m7::Stop::device);
            return mute();
        }
        if (action & kAudioUnitRenderAction_OutputIsSilence) {
            std::fill_n(input.data(), frames, 0.0f);
        }
        if (!session.process(input.data(), frames, out, frames, start) || !session.active()) {
            return mute();
        }
        return noErr;
    }
};

} // namespace ios_bench
