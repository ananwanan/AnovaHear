#pragma once

#include <cstdint>

namespace m75 {

// Counts are frames per direction. Only interleaved signed PCM16 at 48 kHz.
struct Format {
    unsigned rate = 0, channels = 0, period = 0, buffer = 0;
};

struct Route {
    Format capture{}, playback{};
};

// Single owner. Start capture explicitly, enable playback on two submitted
// periods. Each nonblocking transfer borrows frames * channels samples only
// for this call. Return transferred frames, zero for would-block, negative
// errno for failure. Never retry or substitute endpoints inside a transfer.
class Device {
public:
    virtual ~Device() = default;
    virtual bool start() noexcept = 0;
    virtual int read(std::int16_t* samples, unsigned frames) noexcept = 0;
    virtual int write(const std::int16_t* samples, unsigned frames) noexcept = 0;
    // Poll even without a pending write. -EPIPE here denotes a playback XRUN.
    virtual int wait(bool want_write) noexcept = 0;
    virtual bool drop() noexcept = 0;
};

} // namespace m75
