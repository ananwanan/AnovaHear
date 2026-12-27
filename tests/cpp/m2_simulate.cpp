#include "session.hpp"

#include <chrono>
#include <cstdio>
#include <cstring>
#include <string_view>

namespace {

using namespace m2;
constexpr unsigned period = 480;
constexpr unsigned seconds = 1800;
using Samples = std::array<float, 2 * period>;

std::uint64_t now_ns() noexcept {
    using namespace std::chrono;
    return static_cast<std::uint64_t>(
        duration_cast<nanoseconds>(steady_clock::now().time_since_epoch()).count());
}

// The application sees one available packet and one render request per
// iteration. No hardware, scheduling waits, OS mixing or simulated timer.
struct MemoryPort final : Port {
    Samples input{}, output{};
    bool ready = false, silent = false;
    unsigned captured = 0;

    Error read(Packet& packet) noexcept override {
        if (ready) {
            packet = {reinterpret_cast<const unsigned char*>(input.data()), period, 0, captured};
            ready = false;
        }
        return 0;
    }
    Error release_input(unsigned frames) noexcept override {
        captured += frames;
        return frames != period;
    }
    Error padding(unsigned& frames) noexcept override {
        frames = period;
        return 0;
    }
    Error write(unsigned frames, unsigned char*& data) noexcept override {
        data = reinterpret_cast<unsigned char*>(output.data());
        return frames != period;
    }
    Error release_output(unsigned frames, bool silence) noexcept override {
        silent = silence;
        return frames != period;
    }
};

int measure(unsigned block, const char* directory) {
    const Route route{2, block, seconds, 960, 960, 960, 10'000'000, 10'000'000};
    MemoryPort port;
    const std::atomic<bool> cancel{false};
    Session session(route, port, now_ns, cancel);
    if (!session.start()) {
        return 1;
    }
    Samples previous{};
    unsigned matched = 0;
    std::uint32_t seed = 0x41480002;
    constexpr auto batches = seconds * 48000 / period;
    for (unsigned i = 0; i <= batches; ++i) {
        // Leave fixture generation and verification outside service timing.
        if (i < batches) {
            for (auto& sample : port.input) {
                seed = seed * 1664525u + 1013904223u;
                sample = static_cast<float>(static_cast<int>(seed >> 16) - 32768) / 262144.0f;
            }
            port.ready = true;
            if (!session.service(true)) {
                break;
            }
        }
        if (!session.service(false) || port.silent != (i == 0) ||
            std::memcmp(port.output.data(), previous.data(), previous.size() * sizeof(float))) {
            break;
        }
        if (i) {
            matched += period;
        }
        previous = port.input;
    }
    const auto& bridge = session.bridge();
    const bool correct = matched == seconds * 48000 && port.captured == matched &&
                         bridge.queued() == 0 && !bridge.limited() && bridge.blocks() == matched / block;
    session.stop();
    const bool saved = session.trace().save(directory, "simulation", session.running_ns(), bridge);
    std::printf("matched_frames=%u fault=%s trace_saved=%d\n", matched, name(bridge.fault()), saved);
    return correct && bridge.fault() == Fault::none && saved ? 0 : 1;
}

} // namespace

int main(int argc, char** argv) {
    const std::string_view block = argc == 3 ? argv[1] : "";
    if (block != "48" && block != "96") {
        std::fputs("Usage: m2_simulate <48|96> <new-directory>\n", stderr);
        return 2;
    }
    try {
        return measure(block == "48" ? 48 : 96, argv[2]);
    } catch (...) {
        std::fputs("Simulation or trace failed\n", stderr);
        return 1;
    }
}
