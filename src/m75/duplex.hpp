#pragma once

#include "bridge.hpp"
#include "route.hpp"
#include "timing.hpp"

#include <array>
#include <string>

namespace m75 {

std::uint64_t now_ns() noexcept;
bool supported(Route route) noexcept;

// One serialized attempt. Device, clock and stop request outlive this object.
// Construction, destruction and reporting belong outside the service loop.
class Duplex final {
public:
    using Cancel = bool (*)() noexcept;
    Duplex(Device& device, Route route, unsigned block, m2::Mode mode,
           Cancel cancel, m2::Bridge::Clock clock = now_ns) noexcept;
    ~Duplex() noexcept;
    bool arm(bool isolated, bool verified) noexcept;
    // At most one read and one write. Wait for readiness only if both stall.
    bool service() noexcept;
    bool stop() noexcept;
    m2::Fault fault() const noexcept { return bridge_.fault(); }
    std::uint64_t running_ns() const noexcept;
    std::string report() const;

private:
    static bool observe(void* self, std::uint64_t elapsed) noexcept;
    bool fail(m2::Fault reason, const char* side, int error = 0) noexcept;
    bool check(std::uint64_t now) noexcept;
    bool capture(unsigned frames) noexcept;
    bool stage() noexcept;

    Device& device_;
    const Route route_;
    const unsigned block_;
    const m2::Mode mode_;
    const Cancel cancel_;
    const m2::Bridge::Clock clock_;
    m2::Bridge bridge_;
    m2::Timing blocks_, services_;
    // A short write retains the protected PCM and offset until completion.
    // The next read and conversion never touch the unsubmitted suffix.
    std::array<std::int16_t, 2048> input_{}, output_{};
    std::array<float, 2048> scratch_{};
    unsigned pending_ = 0;
    std::uint64_t origin_ = 0, live_ = 0, last_in_ = 0, last_out_ = 0, end_ = 0;
    std::uint64_t captured_ = 0, submitted_ = 0, short_in_ = 0, short_out_ = 0;
    bool armed_ = false, running_ = false, stopped_ = false, dropped_ = false;
    const char* side_ = "none";
    int error_ = 0;
};

} // namespace m75
