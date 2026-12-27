#pragma once

#include "Callback.hpp"

namespace ios_bench {

inline OSStatus render(void* context, AudioUnitRenderActionFlags* flags,
                       const AudioTimeStamp* time, UInt32 bus, UInt32 frames,
                       AudioBufferList* data) noexcept {
    const auto start = m7::now_ns();
    // Registered only on output bus 0. The context is heap-stable through
    // AudioOutputUnitStop and AudioComponentInstanceDispose.
    auto& stream = *static_cast<Callback*>(context);
    return stream.render(flags, time, bus, frames, data, start, AudioUnitRender);
}

inline bool configure(Callback& stream) {
    const AudioComponentDescription desc{kAudioUnitType_Output, kAudioUnitSubType_RemoteIO,
                                         kAudioUnitManufacturer_Apple, 0, 0};
    AudioComponent component = AudioComponentFindNext(nullptr, &desc);
    if (!component || AudioComponentInstanceNew(component, &stream.unit) != noErr) {
        return false;
    }
    const auto unit = stream.unit;
    const UInt32 enable = 1;
    const AudioStreamBasicDescription format{
        48000, kAudioFormatLinearPCM, kAudioFormatFlagsNativeFloatPacked,
        sizeof(float), 1, sizeof(float), 1, 32, 0};
    // Bus 1 exposes microphone data. Bus 0 consumes protected mono output.
    // The hardware channel counts are reported separately by AVAudioSession.
    const AURenderCallbackStruct callback{render, &stream};
    if (AudioUnitSetProperty(unit, kAudioOutputUnitProperty_EnableIO, kAudioUnitScope_Input,
                             1, &enable, sizeof(enable)) ||
        AudioUnitSetProperty(unit, kAudioUnitProperty_StreamFormat, kAudioUnitScope_Output,
                             1, &format, sizeof(format)) ||
        AudioUnitSetProperty(unit, kAudioUnitProperty_StreamFormat, kAudioUnitScope_Input,
                             0, &format, sizeof(format)) ||
        AudioUnitSetProperty(unit, kAudioUnitProperty_SetRenderCallback, kAudioUnitScope_Input,
                             0, &callback, sizeof(callback)) ||
        AudioUnitInitialize(unit)) {
        return false;
    }
    const auto matches = [&](AudioUnitScope scope, UInt32 bus) {
        AudioStreamBasicDescription actual{};
        UInt32 size = sizeof(actual);
        return AudioUnitGetProperty(unit, kAudioUnitProperty_StreamFormat, scope, bus,
                                    &actual, &size) == noErr && size == sizeof(actual) &&
               actual.mSampleRate == format.mSampleRate && actual.mFormatID == format.mFormatID &&
               actual.mFormatFlags == format.mFormatFlags &&
               actual.mChannelsPerFrame == 1 && actual.mFramesPerPacket == 1 &&
               actual.mBytesPerFrame == sizeof(float) && actual.mBytesPerPacket == sizeof(float) &&
               actual.mBitsPerChannel == 32;
    };
    return matches(kAudioUnitScope_Output, 1) && matches(kAudioUnitScope_Input, 0);
}

} // namespace ios_bench
