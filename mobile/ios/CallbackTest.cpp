#include "Callback.hpp"

#include <cassert>
#include <memory>

namespace {

std::uint64_t frozen() noexcept { return 0; }

enum class Event { normal, silence, short_read, error, interrupt };

struct Fixture {
    std::unique_ptr<ios_bench::Callback> stream;
    std::array<float, 48> output{};
    AudioTimeStamp stamp{};
    AudioBufferList data{1, {{1, sizeof(output), output.data()}}};
    AudioUnitRenderActionFlags flags = 0;

    explicit Fixture(m7::Route route = m7::Route::usb)
        : stream(std::make_unique<ios_bench::Callback>(route, 48, frozen)) {
        assert(stream->session.arm(true, true, true, 48000, 1));
        stamp.mFlags = kAudioTimeStampSampleTimeValid;
    }

    OSStatus step(Event event = Event::normal) {
        output.fill(-1.0f);
        flags = 0;
        const auto read = [&](AudioUnit, AudioUnitRenderActionFlags* action, const AudioTimeStamp*,
                              UInt32 bus, UInt32 frames, AudioBufferList* in) {
            assert(bus == 1 && frames == 48 && in->mBuffers[0].mData == stream->input.data());
            stream->input.fill(0.5f);
            switch (event) {
            case Event::silence: *action |= kAudioUnitRenderAction_OutputIsSilence; break;
            case Event::short_read: --in->mBuffers[0].mDataByteSize; break;
            case Event::error: return OSStatus(kAudio_ParamError);
            case Event::interrupt: stream->session.stop(m7::Stop::interruption); break;
            case Event::normal: break;
            }
            return OSStatus(noErr);
        };
        const OSStatus result = stream->render(&flags, &stamp, 0, 48, &data, 0, read);
        stamp.mSampleTime += 48;
        return result;
    }

    void expect(float value) const {
        for (const float x : output) {
            assert(x == value);
        }
    }
};

} // namespace

int main() {
    Fixture wired;
    assert(wired.step() == noErr);
    wired.expect(0);
    assert(wired.step(Event::silence) == noErr && wired.stream->session.active());
    wired.expect(0.125f);
    assert(wired.step(Event::silence) == noErr && wired.stream->session.active());
    wired.expect(0);
    ++wired.stamp.mSampleTime;
    assert(wired.step() == noErr && !wired.stream->session.active());
    wired.expect(0);

    Fixture probe(m7::Route::wireless);
    assert(probe.step() == noErr && probe.stream->session.active());
    probe.expect(0);
    assert(probe.step() == noErr && probe.stream->session.active());
    probe.expect(0);

    for (auto event : {Event::short_read, Event::error, Event::interrupt}) {
        Fixture bad;
        assert(bad.step(event) == noErr && !bad.stream->session.active());
        assert(bad.flags & kAudioUnitRenderAction_OutputIsSilence);
        bad.expect(0);
        assert(bad.step() == noErr);
        bad.expect(0);
    }

    Fixture invalid;
    --invalid.data.mBuffers[0].mDataByteSize;
    assert(invalid.step() != noErr && !invalid.stream->session.active());
    assert(invalid.flags & kAudioUnitRenderAction_OutputIsSilence);
    invalid.expect(-1.0f);
}
