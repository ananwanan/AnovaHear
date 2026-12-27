#pragma once

#include "bridge.hpp"

#include <cstddef>
#include <cstdint>
#include <filesystem>
#include <optional>
#include <vector>

namespace m2 {

struct Route {
    unsigned channels, block, seconds, capture_buffer, render_buffer, prefill;
    std::uint64_t capture_period_ns, render_period_ns;
};

enum class Side { capture, render, duplex };

// Relative time from Start. Position is the capture device frame or the
// submitted render frame offset (excluding the initial silent preload).
struct Event {
    std::uint64_t at_ns, elapsed_ns, position;
    unsigned frames, padding, queued, flags;
    Side side;
    State state;
    Fault fault;
    std::uint32_t error;
    bool control = false; // Log control failures without inventing callback timings.
};

// Construct before arming and save only after stopping. Keep the trace alive
// at the same address while the single audio thread owns both recording calls.
class Trace {
public:
    explicit Trace(Route route);
    Trace(const Trace&) = delete;
    Trace& operator=(const Trace&) = delete;

    // Pass this trace as the Bridge observer context. On false latch a fault
    // instead of silently dropping timing evidence or extending the vectors.
    static bool on_block(void* self, std::uint64_t elapsed_ns) noexcept;
    bool can_record() const noexcept { return event_count_ < events_.size(); }
    void watchdog_expired(Side side) noexcept { stalled_ = side; }
    bool record(Event event) noexcept;
    bool save(const std::filesystem::path& new_directory, const char* mode,
              std::uint64_t duration_ns, const Bridge& bridge, bool cancelled = false) const;

private:
    Route route_;
    std::vector<std::uint64_t> blocks_;
    std::vector<Event> events_;
    std::size_t block_count_ = 0, event_count_ = 0;
    bool exhausted_ = false;
    std::optional<Side> stalled_;
};

} // namespace m2
