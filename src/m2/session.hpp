#pragma once

#include "trace.hpp"

#include <atomic>

namespace m2 {

// Only the adapter owns endpoint memory. A non-empty read or successful
// write lends frames * channels * sizeof(float) bytes until the matching
// release on the same thread. Silence permits a null capture pointer.
struct Packet {
    const unsigned char* data;
    unsigned frames, flags;
    std::uint64_t position;
};

struct Port {
    // Return zero on success (including an empty read), otherwise an HRESULT.
    using Error = std::uint32_t;
    virtual Error read(Packet& packet) noexcept = 0;
    virtual Error release_input(unsigned frames) noexcept = 0;
    virtual Error padding(unsigned& frames) noexcept = 0;
    virtual Error write(unsigned frames, unsigned char*& data) noexcept = 0;
    virtual Error release_output(unsigned frames, bool silent) noexcept = 0;

protected:
    ~Port() = default;
};

// One owner, one event loop. The mute request is the only concurrent input.
class Session {
public:
    Session(Route route, Port& port, Bridge::Clock clock, const std::atomic<bool>& cancel);
    bool start() noexcept;
    // Upper bound for the next event wait in whole milliseconds, rounded
    // up. Zero latches timeout before any more endpoint work.
    unsigned wait_ms() noexcept;
    bool service(bool capture) noexcept;
    void fail(Side side, Fault reason, Port::Error error = 0) noexcept;
    void stop() noexcept;
    std::uint64_t running_ns() const noexcept;
    const Bridge& bridge() const noexcept { return bridge_; }
    const Trace& trace() const noexcept { return trace_; }

private:
    std::uint64_t remaining_ns(std::uint64_t now) const noexcept;
    Side stalled_side(std::uint64_t now) const noexcept;
    void check_progress(std::uint64_t now) noexcept;
    void capture(Event& event) noexcept;
    void render(Event& event, std::uint64_t start) noexcept;
    void record(Event& event) noexcept;
    bool ok(Event& event, Port::Error error) noexcept;

    const Route route_;
    Port& port_;
    const Bridge::Clock now_;
    const std::atomic<bool>& cancel_;
    Trace trace_;
    Bridge bridge_;
    std::array<float, Bridge::max_packet * 2> scratch_{};
    std::uint64_t origin_ = 0, last_capture_ = 0, last_render_ = 0;
    std::uint64_t expected_ = 0, submitted_ = 0, running_since_ = 0;
    std::uint64_t stopped_at_ = 0;
    bool received_ = false, running_ = false, stopped_ = false;
};

} // namespace m2
