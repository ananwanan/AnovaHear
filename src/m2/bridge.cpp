#include "bridge.hpp"

#include <algorithm>
#include <chrono>
#include <cmath>

namespace m2 {
namespace {

std::uint64_t steady_ns() noexcept {
    using namespace std::chrono;
    return static_cast<std::uint64_t>(duration_cast<nanoseconds>(
        steady_clock::now().time_since_epoch()).count());
}

bool valid_pointer(const float* p) noexcept {
    return p && reinterpret_cast<std::uintptr_t>(p) % alignof(float) == 0;
}

bool normalized(float sample) noexcept {
    return sample >= -1.0f && sample <= 1.0f;
}

} // namespace

const char* name(State state) noexcept {
    switch (state) {
    case State::muted: return "muted";
    case State::priming: return "priming";
    case State::running: return "running";
    case State::fault: return "fault";
    }
    return "unknown";
}

const char* name(Fault fault) noexcept {
    switch (fault) {
    case Fault::none: return "none";
    case Fault::config: return "config";
    case Fault::invalid: return "invalid";
    case Fault::dsp: return "dsp";
    case Fault::overflow: return "overflow";
    case Fault::overrun: return "overrun";
    case Fault::underrun: return "underrun";
    case Fault::discontinuity: return "discontinuity";
    case Fault::deadline: return "deadline";
    case Fault::device: return "device";
    case Fault::timeout: return "timeout";
    case Fault::trace: return "trace";
    case Fault::protection: return "protection";
    case Fault::overload: return "overload";
    }
    return "unknown";
}

Bridge::Bridge(unsigned channels, unsigned block_frames, unsigned prefill_frames,
               void* context, Observer on_block, Clock now_ns, Mode mode) noexcept
    : channels_(channels), block_(block_frames), prefill_(prefill_frames),
      context_(context), on_block_(on_block), now_ns_(now_ns ? now_ns : steady_ns), mode_(mode) {
    if ((channels != 1 && channels != 2) || (block_ != 48 && block_ != 96) ||
        (mode_ != Mode::bypass && mode_ != Mode::unity) ||
        prefill_ == 0 || prefill_ > capacity - max_packet || ah_abi_version() != AH_ABI_VERSION) {
        mute(Fault::config);
        return;
    }
    const auto created = mode_ == Mode::unity ? ah_create_unity(48000, channels)
                                               : ah_create(48000, channels);
    if (created.status != AH_OK || !created.stream) {
        mute(Fault::dsp);
        return;
    }
    stream_ = created.stream;
    const auto guard = ah_protection_create(48000, channels);
    if (guard.status != AH_OK || !guard.protection) {
        mute(Fault::protection);
        return;
    }
    protection_ = guard.protection;
}

Bridge::~Bridge() noexcept {
    // This non-copyable owner outlives all serialized calls to both handles.
    ah_protection_destroy(protection_);
    ah_destroy(stream_);
}

bool Bridge::arm() noexcept {
    if (stopped_) {
        return false;
    }
    if (ah_protection_arm(protection_) != AH_OK) {
        return fail(Fault::protection);
    }
    state_ = State::priming;
    return true;
}

void Bridge::mute(Fault reason) noexcept {
    if (state_ == State::fault) {
        return; // Preserve the first failure even during shutdown.
    }
    stopped_ = true;
    state_ = State::muted;
    pending_ = head_ = queued_ = 0;
    // Neither reset nor a second arm may reopen this route.
    if (protection_ && ah_protection_mute(protection_) != AH_OK && reason == Fault::none) {
        reason = Fault::protection;
    }
    if (stream_ && ah_reset(stream_) != AH_OK && reason == Fault::none) {
        reason = Fault::dsp;
    }
    if (reason != Fault::none) {
        fault_ = reason;
        state_ = State::fault;
    }
}

bool Bridge::fail(Fault reason) noexcept {
    mute(reason);
    return false;
}

bool Bridge::capture(const float* data, std::size_t frames, bool silent) noexcept {
    if (state_ == State::muted || state_ == State::fault) {
        return false;
    }
    if (frames == 0 || frames > max_packet || (!silent && !valid_pointer(data))) {
        return fail(Fault::invalid);
    }
    for (std::size_t i = 0; i < frames * channels_; ++i) {
        const float sample = silent ? 0.0f : data[i];
        if (!normalized(sample)) {
            return fail(Fault::invalid); // Reject even an incomplete trailing block.
        }
        input_[pending_++] = sample;
        if (pending_ == block_ * channels_ && !process()) {
            return false;
        }
    }
    return true;
}

bool Bridge::process() noexcept {
    if (capacity - queued_ < block_) {
        return fail(Fault::overflow);
    }
    // pending_ is exactly one validated block (<= 192 samples). The two
    // initialized arrays are aligned, disjoint from each other and separate
    // from the exclusively owned Rust allocation. Rust retains no spans.
    const auto start = now_ns_();
    const auto result = ah_process(stream_, block_, input_.data(), pending_,
                                   output_.data(), pending_);
    const auto elapsed = now_ns_() - start;
    ++blocks_;
    const bool recorded = !on_block_ || on_block_(context_, elapsed);
    if (result.status != AH_OK || result.frames != block_) {
        return fail(Fault::dsp);
    }
    if (elapsed >= block_ * 1'000'000ULL / 48) {
        return fail(Fault::deadline);
    }
    if (!recorded) {
        return fail(Fault::trace);
    }
    unsigned index = ((head_ + queued_) % capacity) * channels_;
    for (unsigned i = 0; i < pending_; ++i) {
        // Unity reconstruction can round across full scale. Preserve finite
        // headroom until the final guard and keep bypass strictly normalized.
        if (mode_ == Mode::unity ? !std::isfinite(output_[i]) : !normalized(output_[i])) {
            return fail(Fault::dsp);
        }
        fifo_[index++] = output_[i];
        if (index == capacity * channels_) {
            index = 0;
        }
    }
    queued_ += block_;
    pending_ = 0;
    return true;
}

bool Bridge::render(float* data, std::size_t frames) noexcept {
    if (frames == 0 || frames > max_packet || !valid_pointer(data) ||
        (channels_ != 1 && channels_ != 2)) {
        return fail(Fault::invalid);
    }
    if (state_ != State::running || queued_ < frames) {
        std::fill_n(data, frames * channels_, 0.0f);
        if (state_ == State::muted || state_ == State::fault) {
            return false;
        }
        if (state_ == State::running) {
            return fail(Fault::underrun);
        }
        if (queued_ < prefill_ || queued_ < frames) {
            return true;
        }
        state_ = State::running;
    }
    // Stage the complete packet before lending it to the final guard. No
    // partial output may escape on a late fault, including across FIFO wrap.
    for (std::size_t i = 0; i < frames; ++i) {
        for (unsigned c = 0; c < channels_; ++c) {
            data[i * channels_ + c] = fifo_[head_ * channels_ + c];
        }
        head_ = (head_ + 1) % capacity;
    }
    queued_ -= static_cast<unsigned>(frames);
    // The initialized, exclusive packet spans at most 8192 aligned floats.
    // It is disjoint from the live guard and is borrowed only for this call.
    const auto result = ah_protection_process(protection_, static_cast<unsigned>(frames),
                                               data, frames * channels_);
    if (result.status != AH_OK) {
        std::fill_n(data, frames * channels_, 0.0f);
        return fail(result.status == AH_OVERLOAD ? Fault::overload : Fault::protection);
    }
    limited_ += result.limited;
    protected_frames_ += frames;
    return true;
}

} // namespace m2
