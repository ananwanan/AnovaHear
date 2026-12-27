#pragma once

#include "bridge.hpp"
#include "timing.hpp"

#include <array>
#include <atomic>
#include <cstdint>
#include <string>

namespace m7 {

enum class Route { usb, wireless };
enum class Stop {
    none, manual, remote, permission, interruption, route, background, device,
    overrun, underrun, timeout, deadline, invalid, overload, config
};

std::uint64_t now_ns() noexcept;

// One owner per attempt. Construct off the audio thread and arm once before
// starting I/O. Quiesce callbacks and watchdog before reporting or destruction.
class Session final {
public:
    Session(Route route, unsigned prefill_frames, m2::Bridge::Clock clock = now_ns) noexcept;
    bool arm(bool permission, bool route_verified, bool isolated, unsigned rate,
             unsigned channels) noexcept;

    // One serialized callback. Borrow disjoint, naturally aligned mono floats
    // for this call only. Input has captured readable samples (0..4096),
    // output has frames writable samples (1..4096). Timestamp before capture.
    // On false independently suppress submission and stop both endpoints.
    bool process(const float* input, unsigned captured, float* output, unsigned frames,
                 std::uint64_t start_ns) noexcept;

    // May race the callback. A stop is terminal, including during priming.
    void stop(Stop reason) noexcept;
    bool poll() noexcept;
    bool active() const noexcept { return armed_ && reason() == Stop::none; }
    Stop reason() const noexcept { return reason_.load(); }
    std::string report() const;

private:
    static bool measure_block(void* self, std::uint64_t ns) noexcept;
    bool check_progress(std::uint64_t now) noexcept;

    const Route route_;
    const unsigned prefill_;
    const m2::Bridge::Clock clock_;
    m2::Bridge bridge_;
    std::atomic<Stop> reason_{Stop::none};
    std::atomic<std::uint64_t> last_capture_{0}, last_render_{0};
    std::atomic<bool> running_{false};
    bool armed_ = false;
    std::uint64_t origin_ = 0, end_ = 0, captured_ = 0, rendered_ = 0, primed_ = 0;
    unsigned smallest_ = 0, largest_ = 0;
    m2::Timing blocks_, callbacks_;
    std::array<float, m2::Bridge::max_packet> probe_{};
};

} // namespace m7
