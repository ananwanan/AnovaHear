#include "alsa.hpp"

#include <array>
#include <cerrno>
#include <cstdio>

namespace {

bool exercise(unsigned channels, unsigned period) {
    m75::Alsa io;
    m75::Route actual;
    std::array<std::int16_t, 2048> samples{};
    if (io.start() || io.read(samples.data(), 1) >= 0 || io.write(samples.data(), 1) >= 0 ||
        io.open("", 0, channels, period, actual) || io.open("0", 0, channels, period, actual) ||
        io.open("hw:0,0", 0, channels, period, actual) ||
        io.open("abcdefghijklmnop", 0, channels, period, actual) ||
        io.open("USB", 32, channels, period, actual) || io.open("USB", 0, 3, period, actual) ||
        io.open("USB", 0, channels, 1025, actual) ||
        !io.open_null(channels, period, actual) || io.write(samples.data(), 1) >= 0) {
        return false;
    }
    for (const auto& side : {actual.capture, actual.playback}) {
        if (side.rate != 48000 || side.channels != channels ||
            side.period != period || side.buffer != 4 * period) {
            return false;
        }
    }
    if (!io.start() || io.start() || io.read(nullptr, 1) >= 0 || io.write(nullptr, 1) >= 0 ||
        io.read(samples.data(), 0) >= 0 || io.write(samples.data(), 1025) >= 0 ||
        io.wait(false) < 0 || io.read(samples.data(), period) != static_cast<int>(period) ||
        io.write(samples.data(), period) != static_cast<int>(period) || io.wait(true) < 0 ||
        io.write(samples.data(), 1) != 1) {
        return false;
    }
    // The null sink consumes every write immediately. Two periods spread over
    // multiple writes never fill its queue. Detect failure to start playback.
    if (io.write(samples.data() + channels, period - 1) != -EIO) {
        return false;
    }
    return io.drop() && !io.start() && io.wait(true) < 0 &&
           io.read(samples.data(), 1) < 0 && io.write(samples.data(), 1) < 0;
}

} // namespace

int main() {
    // One transfer at the threshold makes ALSA null enter RUNNING.
    m75::Alsa io;
    m75::Route actual;
    std::array<std::int16_t, 256> silence{};
    if (!io.open_null(1, 128, actual) || !io.start() || io.write(silence.data(), 256) != 256 ||
        io.wait(false) < 0 || !io.drop()) {
        std::fputs("ALSA null start failed\n", stderr);
        return 1;
    }
    for (auto channels : {1u, 2u}) {
        for (auto period : {48u, 96u, 128u, 1024u}) {
            if (!exercise(channels, period)) {
                std::fprintf(stderr, "ALSA null failed at %u channel(s), %u frames\n", channels, period);
                return 1;
            }
        }
    }
    return 0;
}
