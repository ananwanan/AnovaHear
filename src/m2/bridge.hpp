#pragma once

#include <anovahear.h>

#include <array>
#include <cstddef>
#include <cstdint>

namespace m2 {

enum class Mode { bypass, unity };
enum class State { muted, priming, running, fault };
enum class Fault {
    none, config, invalid, dsp, overflow, overrun, underrun, discontinuity, deadline, device,
    timeout, trace, protection, overload
};

const char* name(State state) noexcept;
const char* name(Fault fault) noexcept;

// One 48 kHz route, serialized by its owner. Construct and destroy off the
// audio path. Optional callbacks must be bounded, nonblocking, non-reentrant
// and valid for the session. Returning false from the observer stops the run.
class Bridge final {
public:
    static constexpr unsigned max_packet = AH_MAX_RENDER_FRAMES;
    static constexpr unsigned capacity = 16384;
    using Observer = bool (*)(void* context, std::uint64_t elapsed_ns) noexcept;
    using Clock = std::uint64_t (*)() noexcept;

    Bridge(unsigned channels, unsigned block_frames, unsigned prefill_frames,
           void* context = nullptr, Observer on_block = nullptr, Clock now_ns = nullptr,
           Mode mode = Mode::bypass) noexcept;
    ~Bridge() noexcept;
    Bridge(const Bridge&) = delete;
    Bridge& operator=(const Bridge&) = delete;

    // Arm once, after both endpoints have been validated. Mute is terminal.
    bool arm() noexcept;
    void mute(Fault reason) noexcept;

    // Borrow frames * channels interleaved floats for the call only. Supply
    // readable input (ignored if silent) and exclusive writable output. The
    // caller must suppress the device buffer on false. A missing/misaligned
    // buffer, invalid channel count or frame count outside [1, max_packet]
    // cannot be cleared safely. Priming silence is a successful render.
    bool capture(const float* data, std::size_t frames, bool silent) noexcept;
    bool render(float* data, std::size_t frames) noexcept;

    State state() const noexcept { return state_; }
    Fault fault() const noexcept { return fault_; }
    unsigned queued() const noexcept { return queued_; } // Processed frames only.
    std::uint64_t blocks() const noexcept { return blocks_; } // ABI calls attempted.
    std::uint64_t limited() const noexcept { return limited_; } // Successful guard calls only.
    std::uint64_t protected_frames() const noexcept { return protected_frames_; }

private:
    bool fail(Fault reason) noexcept;
    bool process() noexcept;

    const unsigned channels_;
    const unsigned block_;
    const unsigned prefill_;
    void* const context_;
    const Observer on_block_;
    const Clock now_ns_;
    const Mode mode_;
    ah_stream* stream_ = nullptr;
    ah_protection* protection_ = nullptr;
    State state_ = State::muted;
    Fault fault_ = Fault::none;
    bool stopped_ = false;
    std::array<float, AH_MAX_SAMPLES> input_{};
    std::array<float, AH_MAX_SAMPLES> output_{};
    std::array<float, capacity * 2> fifo_{};
    unsigned pending_ = 0; // Unprocessed samples.
    unsigned head_ = 0; // Frame index.
    unsigned queued_ = 0;
    std::uint64_t blocks_ = 0;
    std::uint64_t limited_ = 0;
    std::uint64_t protected_frames_ = 0;
};

} // namespace m2
