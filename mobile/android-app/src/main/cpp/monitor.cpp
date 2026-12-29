#include "mobile.hpp"
#include "mobile_lab.h"
#include "window.hpp"

#include <aaudio/AAudio.h>
#include <jni.h>

#include <memory>
#include <new>

namespace {

using mobile::Window;
static_assert(std::atomic<std::uint64_t>::is_always_lock_free &&
              std::atomic<bool>::is_always_lock_free);

// No render stream. AAudio lends disjoint mono float input for one callback.
// All control operations run on the main looper. No JNI call from the callback.
struct Monitor {
    AAudioStream* input = nullptr;
    int selected = 0;
    Window samples;
    std::unique_ptr<mobile::SpeechQueue> speech;
    std::atomic<int> failure{0};
    std::atomic<std::uint64_t> last{0}, frames{0}, worst{0}, misses{0};

    aaudio_data_callback_result_t fail(int reason) noexcept {
        int expected = 0;
        failure.compare_exchange_strong(expected, reason);
        return AAUDIO_CALLBACK_RESULT_STOP;
    }

    static void error(AAudioStream*, void* context, aaudio_result_t) noexcept {
        static_cast<Monitor*>(context)->fail(-1);
    }

    static aaudio_data_callback_result_t capture(AAudioStream* stream, void* context,
                                                 void* data, int32_t count) noexcept {
        const auto start = m7::now_ns();
        auto& self = *static_cast<Monitor*>(context);
        if (self.failure || self.input != stream) return self.fail(-1);
        if (mobile::stalled(start - self.last, self.frames != 0)) return self.fail(-2);
        if (!self.samples.append(static_cast<const float*>(data), count, start)) return self.fail(-3);
        if (self.speech && !self.speech->push(static_cast<const float*>(data), count))
            return self.fail(-4);
        self.frames += count;
        const auto end = m7::now_ns();
        const auto elapsed = end - start;
        self.worst = std::max(self.worst.load(), elapsed);
        if (elapsed >= count * 1'000'000'000ULL / 48000) {
            ++self.misses;
            return self.fail(-5);
        }
        self.last = end;
        return AAUDIO_CALLBACK_RESULT_CONTINUE;
    }

    bool open(int id) noexcept {
        selected = id;
        AAudioStreamBuilder* builder = nullptr;
        if (AAudio_createStreamBuilder(&builder) != AAUDIO_OK) return false;
        AAudioStreamBuilder_setDirection(builder, AAUDIO_DIRECTION_INPUT);
        AAudioStreamBuilder_setDeviceId(builder, selected);
        AAudioStreamBuilder_setSampleRate(builder, 48000);
        AAudioStreamBuilder_setChannelCount(builder, 1);
        AAudioStreamBuilder_setFormat(builder, AAUDIO_FORMAT_PCM_FLOAT);
        AAudioStreamBuilder_setPrivacySensitive(builder, true);
        AAudioStreamBuilder_setInputPreset(builder, AAUDIO_INPUT_PRESET_UNPROCESSED);
        AAudioStreamBuilder_setDataCallback(builder, capture, this);
        AAudioStreamBuilder_setErrorCallback(builder, error, this);
        const auto result = AAudioStreamBuilder_openStream(builder, &input);
        AAudioStreamBuilder_delete(builder);
        if (result != AAUDIO_OK || !input ||
            AAudioStream_getDirection(input) != AAUDIO_DIRECTION_INPUT ||
            AAudioStream_getSampleRate(input) != 48000 || AAudioStream_getChannelCount(input) != 1 ||
            AAudioStream_getFormat(input) != AAUDIO_FORMAT_PCM_FLOAT ||
            AAudioStream_getDeviceId(input) != selected) return false;
        last = m7::now_ns();
        return AAudioStream_requestStart(input) == AAUDIO_OK && !failure &&
               AAudioStream_getDeviceId(input) == selected;
    }
};

std::unique_ptr<Monitor> active;
bool quarantined = false;

bool close_monitor() noexcept {
    if (!active) return !quarantined;
    active->fail(-1);
    if (active->input) {
        AAudioStream_requestStop(active->input);
        if (AAudioStream_close(active->input) != AAUDIO_OK) {
            // A callback might still reference this context. Retain it and
            // reject any further capture until process termination.
            quarantined = true;
            active.release();
            return false;
        }
    }
    active.reset();
    return true;
}

} // namespace

extern "C" JNIEXPORT jboolean JNICALL Java_org_anovahear_mobile_Native_openInput(
    JNIEnv*, jobject, jint id, jboolean permission, jboolean captions) noexcept {
    if (!permission || id <= 0 || active || quarantined) return JNI_FALSE;
    active.reset(new (std::nothrow) Monitor);
    if (active && captions) {
        active->speech.reset(new (std::nothrow) mobile::SpeechQueue);
        if (!active->speech) {
            active.reset();
            return JNI_FALSE;
        }
    }
    if (active && active->open(id)) return JNI_TRUE;
    close_monitor();
    return JNI_FALSE;
}

// Main looper only. Copy one complete 100 ms packet to the caller, never a
// partial read. The worker receives its own array, never a native address.
extern "C" JNIEXPORT jboolean JNICALL Java_org_anovahear_mobile_Native_speech(
    JNIEnv* env, jobject, jshortArray pcm) noexcept {
    using mobile::SpeechQueue;
    if (!active || active->failure || !active->speech || !pcm ||
        env->GetArrayLength(pcm) != SpeechQueue::chunk) return JNI_FALSE;
    std::array<float, SpeechQueue::chunk> copy{};
    if (!active->speech->pop(copy)) return JNI_FALSE;
    std::array<jshort, SpeechQueue::chunk> scaled{};
    for (unsigned i = 0; i < copy.size(); ++i) scaled[i] = static_cast<jshort>(copy[i] * 32767);
    env->SetShortArrayRegion(pcm, 0, SpeechQueue::chunk, scaled.data());
    return !env->ExceptionCheck();
}

extern "C" JNIEXPORT jboolean JNICALL Java_org_anovahear_mobile_Native_closeInput(
    JNIEnv*, jobject) noexcept {
    return close_monitor();
}

// Caller provides a 1024-sample display window and five counters. Copy only
// while the slot is ours. Return 1 for fresh input, 0 for no update or a
// negative terminal code translated by the Android controller.
extern "C" JNIEXPORT jint JNICALL Java_org_anovahear_mobile_Native_snapshot(
    JNIEnv* env, jobject, jfloatArray pcm, jlongArray stats) noexcept {
    if (!active || !pcm || !stats || env->GetArrayLength(pcm) != Window::size ||
        env->GetArrayLength(stats) != 5) return -1;
    const auto xruns = AAudioStream_getXRunCount(active->input);
    const jlong values[] = {static_cast<jlong>(active->frames.load()),
        static_cast<jlong>(active->worst.load()), static_cast<jlong>(active->misses.load()),
        xruns, static_cast<jlong>(active->samples.skipped())};
    env->SetLongArrayRegion(stats, 0, 5, values);
    const auto last = active->last.load();
    const auto now = m7::now_ns();
    if (env->ExceptionCheck()) return -1;
    if (active->failure) return active->failure.load();
    if (xruns != 0) return -6;
    if (mobile::stalled(now - last, values[0] != 0)) return -2;
    if (AAudioStream_getDeviceId(active->input) != active->selected) return -7;
    std::array<float, Window::size> copy{};
    if (!active->samples.take(copy, now)) return 0;
    env->SetFloatArrayRegion(pcm, 0, Window::size, copy.data());
    return env->ExceptionCheck() ? -1 : 1;
}

// Worker thread only. The two aligned windows and sample delay are returned
// by value. Neither the JVM nor Rust retains a pointer to the other's storage.
extern "C" JNIEXPORT jfloatArray JNICALL Java_org_anovahear_mobile_Native_compare(
    JNIEnv* env, jobject, jint scene, jint mode) noexcept {
    const auto data = ah_mobile_compare(scene, mode);
    if (data.status != AH_OK) return nullptr;
    auto result = env->NewFloatArray(2 * Window::size + 1);
    if (!result) return nullptr;
    const float delay = static_cast<float>(data.delay);
    env->SetFloatArrayRegion(result, 0, 1, &delay);
    if (!env->ExceptionCheck()) env->SetFloatArrayRegion(result, 1, Window::size, data.reference);
    if (!env->ExceptionCheck())
        env->SetFloatArrayRegion(result, 1 + Window::size, Window::size, data.candidate);
    return env->ExceptionCheck() ? nullptr : result;
}
