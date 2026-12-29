#include "mobile.hpp"

#include <aaudio/AAudio.h>
#include <android/api-level.h>
#include <dlfcn.h>
#include <jni.h>

#include <algorithm>
#include <memory>
#include <new>
#include <sstream>

namespace {

using m7::Stop;
constexpr int packet = 192;

// API 36 can report multiple routes. Resolve its getter once before opening
// on newer systems. Reject missing, duplicate and unexpected destinations.
using DeviceIds = aaudio_result_t (*)(AAudioStream*, int32_t*, int32_t*);

struct Endpoint {
    AAudioStream* stream = nullptr;
    const int selected;

    bool matches(bool multiple, DeviceIds ids) const noexcept {
        if (!multiple) {
            return AAudioStream_getDeviceId(stream) == selected;
        }
        int32_t id = 0, count = 1;
        return ids && ids(stream, &id, &count) == AAUDIO_OK && count == 1 && id == selected;
    }

    void describe(std::ostream& out) const {
        if (!stream) {
            out << " unopened";
            return;
        }
        out << " burst=" << AAudioStream_getFramesPerBurst(stream)
            << " buffer=" << AAudioStream_getBufferSizeInFrames(stream)
            << "/" << AAudioStream_getBufferCapacityInFrames(stream)
            << " xruns=" << AAudioStream_getXRunCount(stream)
            << " hardware_Hz/ch/fmt=" << AAudioStream_getHardwareSampleRate(stream)
            << "/" << AAudioStream_getHardwareChannelCount(stream)
            << "/" << AAudioStream_getHardwareFormat(stream);
    }

    bool close() noexcept {
        if (stream) {
            AAudioStream_requestStop(stream);
            if (AAudioStream_close(stream) != AAUDIO_OK) return false;
            stream = nullptr;
        }
        return true;
    }
};

struct Bench {
    m7::Session session;
    Endpoint input, output;
    const bool multiple = android_get_device_api_level() >= 36;
    const DeviceIds ids = multiple
        ? reinterpret_cast<DeviceIds>(dlsym(RTLD_DEFAULT, "AAudioStream_getDeviceIds")) : nullptr;
    std::atomic<bool> confirmed{false};
    std::array<float, packet> capture{};

    Bench(int in, int out, bool wireless) noexcept
        : session(wireless ? m7::Route::wireless : m7::Route::usb, 2 * packet),
          input{nullptr, in}, output{nullptr, out} {}

    // Only the main looper owns start, poll and teardown. Latch stop first.
    // Close the callback stream before its read source. Both streams close
    // before the callback context, report counters or Rust handles are freed.
    bool close() noexcept {
        session.stop(Stop::manual);
        return output.close() && input.close();
    }

    // Control thread only. Platform route enumeration can copy vectors.
    bool verify() noexcept {
        if (!input.matches(multiple, ids) || !output.matches(multiple, ids)) {
            session.stop(Stop::route);
        }
        return session.reason() == Stop::none;
    }

    static void error(AAudioStream*, void* context, aaudio_result_t code) noexcept {
        static_cast<Bench*>(context)->session.stop(
            code == AAUDIO_ERROR_DISCONNECTED ? Stop::route : Stop::device);
    }

    static aaudio_data_callback_result_t render(AAudioStream* caller, void* context,
                                                void* data, int32_t frames) noexcept {
        const auto start = m7::now_ns();
        auto& run = *static_cast<Bench*>(context);
        auto& session = run.session;
        // AAudio lends a writable, aligned mono float packet until return.
        // Never use a malformed span. Keep capture in a separate fixed array.
        if (caller != run.output.stream || !data || frames <= 0 ||
            frames > AH_MAX_RENDER_FRAMES || reinterpret_cast<uintptr_t>(data) % alignof(float)) {
            session.stop(Stop::invalid);
            return AAUDIO_CALLBACK_RESULT_STOP;
        }
        auto* mono = static_cast<float*>(data);
        if (frames != packet) session.stop(Stop::invalid);
        if (session.active() && run.confirmed) {
            // The output callback owns the only reader of a DIFFERENT
            // stream. One zero-timeout read, no retry or stale tail.
            const auto n = AAudioStream_read(run.input.stream, run.capture.data(), packet, 0);
            const auto over = AAudioStream_getXRunCount(run.input.stream);
            const auto under = AAudioStream_getXRunCount(caller);
            if (AAudioStream_getState(run.input.stream) == AAUDIO_STREAM_STATE_DISCONNECTED ||
                AAudioStream_getState(caller) == AAUDIO_STREAM_STATE_DISCONNECTED) {
                session.stop(Stop::route);
            } else if (n < 0 || n > packet) {
                error(run.input.stream, context, n);
            } else if (over < 0 || under < 0) {
                session.stop(Stop::device);
            } else if (over) {
                session.stop(Stop::overrun);
            } else if (under) {
                session.stop(Stop::underrun);
            } else if (session.process(run.capture.data(), n, mono, packet, start) &&
                       session.active()) {
                return AAUDIO_CALLBACK_RESULT_CONTINUE;
            }
        } else if (session.active() && session.process(nullptr, 0, mono, packet, start)) {
            // The output callback can begin before requestStart returns.
            // Stay in silent priming until post-start verification succeeds.
            std::fill_n(mono, frames, 0.0f);
            if (session.active()) return AAUDIO_CALLBACK_RESULT_CONTINUE;
        }
        std::fill_n(mono, frames, 0.0f);
        return AAUDIO_CALLBACK_RESULT_STOP;
    }

    bool open(Endpoint& port, aaudio_direction_t direction) noexcept {
        AAudioStreamBuilder* builder = nullptr;
        if (AAudio_createStreamBuilder(&builder) != AAUDIO_OK) return false;
        AAudioStreamBuilder_setDirection(builder, direction);
        AAudioStreamBuilder_setDeviceId(builder, port.selected);
        AAudioStreamBuilder_setSampleRate(builder, 48000);
        AAudioStreamBuilder_setChannelCount(builder, 1);
        AAudioStreamBuilder_setFormat(builder, AAUDIO_FORMAT_PCM_FLOAT);
        AAudioStreamBuilder_setPerformanceMode(builder, AAUDIO_PERFORMANCE_MODE_LOW_LATENCY);
        AAudioStreamBuilder_setErrorCallback(builder, error, this);
        if (direction == AAUDIO_DIRECTION_INPUT) {
            AAudioStreamBuilder_setInputPreset(builder, AAUDIO_INPUT_PRESET_UNPROCESSED);
            AAudioStreamBuilder_setPrivacySensitive(builder, true);
        } else {
            AAudioStreamBuilder_setContentType(builder, AAUDIO_CONTENT_TYPE_SPEECH);
            AAudioStreamBuilder_setAllowedCapturePolicy(builder, AAUDIO_ALLOW_CAPTURE_BY_NONE);
            AAudioStreamBuilder_setSpatializationBehavior(builder, AAUDIO_SPATIALIZATION_BEHAVIOR_NEVER);
            AAudioStreamBuilder_setFramesPerDataCallback(builder, packet);
            AAudioStreamBuilder_setDataCallback(builder, render, this);
        }
        const auto result = AAudioStreamBuilder_openStream(builder, &port.stream);
        AAudioStreamBuilder_delete(builder);
        return result == AAUDIO_OK && port.stream &&
               AAudioStream_getDirection(port.stream) == direction &&
               AAudioStream_getSampleRate(port.stream) == 48000 &&
               AAudioStream_getChannelCount(port.stream) == 1 &&
               AAudioStream_getFormat(port.stream) == AAUDIO_FORMAT_PCM_FLOAT &&
               AAudioStream_getFramesPerBurst(port.stream) > 0 &&
               AAudioStream_getBufferCapacityInFrames(port.stream) >= packet;
    }
};

std::unique_ptr<Bench> owner;
bool quarantined = false;

} // namespace

extern "C" JNIEXPORT jboolean JNICALL Java_org_anovahear_bench_BenchAudio_start(
    JNIEnv*, jclass, jint in, jint out, jboolean wireless, jboolean granted, jboolean isolated) noexcept {
    if (owner || quarantined || in <= 0 || out <= 0 || in == out || !granted || !isolated)
        return JNI_FALSE;
    owner.reset(new (std::nothrow) Bench(in, out, wireless));
    if (!owner) return JNI_FALSE;
    auto& run = *owner;
    if (!run.open(run.input, AAUDIO_DIRECTION_INPUT) ||
        !run.open(run.output, AAUDIO_DIRECTION_OUTPUT) ||
        AAudioStream_getFramesPerDataCallback(run.output.stream) != packet) {
        run.session.stop(Stop::config);
        return JNI_FALSE;
    }
    if (!run.session.arm(granted, run.verify(), isolated, 48000, 1)) return JNI_FALSE;
    if (AAudioStream_requestStart(run.input.stream) != AAUDIO_OK || !run.session.active() ||
        AAudioStream_requestStart(run.output.stream) != AAUDIO_OK) {
        run.session.stop(Stop::device);
        return JNI_FALSE;
    }
    run.confirmed = run.verify();
    return run.session.active();
}

extern "C" JNIEXPORT jboolean JNICALL Java_org_anovahear_bench_BenchAudio_poll(JNIEnv*, jclass) noexcept {
    return owner && owner->session.poll() && owner->verify();
}

extern "C" JNIEXPORT jstring JNICALL Java_org_anovahear_bench_BenchAudio_stop(
    JNIEnv* env, jclass, jint reason) noexcept {
    constexpr Stop reasons[] = {Stop::manual, Stop::remote, Stop::permission,
                                Stop::interruption, Stop::route, Stop::background, Stop::device};
    constexpr auto failed = "Close failed. Engage independent mute and terminate the app.";
    if (quarantined) return env->NewStringUTF(failed);
    auto run = std::move(owner);
    if (!run) return env->NewStringUTF("Muted. No valid session.");
    run->session.stop(reason >= 0 && reason < static_cast<int>(std::size(reasons))
                      ? reasons[reason] : Stop::invalid);
    std::string description;
    try {
        std::ostringstream setup;
        setup << "\nInput";
        run->input.describe(setup);
        setup << "\nOutput";
        run->output.describe(setup);
        description = setup.str();
    } catch (...) {
        // A formatting failure must not prevent teardown.
    }
    if (!run->close()) {
        // Quiescence is unknown. Retain this single muted callback context
        // for process lifetime and reject every later start.
        quarantined = true;
        run.release();
        return env->NewStringUTF(failed);
    }
    try {
        return env->NewStringUTF((run->session.report() + description).c_str());
    } catch (...) {
        return env->NewStringUTF("Muted. Report unavailable.");
    }
}
