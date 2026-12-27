#include "bridge.hpp"

#include <algorithm>
#include <array>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <limits>
#include <type_traits>

namespace {

using namespace m2;

static_assert(!std::is_copy_constructible_v<Bridge> && !std::is_move_constructible_v<Bridge>);

void check(bool ok, const char* condition, int line) {
    if (!ok) {
        std::fprintf(stderr, "m2_bridge.cpp line %d failed: %s\n", line, condition);
        std::exit(EXIT_FAILURE);
    }
}

#define CHECK(condition) check((condition), #condition, __LINE__)

std::uint64_t tick_ns = 100;

std::uint64_t clock_ns() noexcept {
    static std::uint64_t time = 0;
    return time += tick_ns;
}

void silent_render(Bridge& bridge, bool success, unsigned channels, unsigned frames) {
    std::array<float, 2 * Bridge::max_packet + 2> out;
    out.fill(2.0f);
    CHECK(bridge.render(out.data() + 1, frames) == success);
    CHECK(out.front() == 2.0f && out[1 + channels * frames] == 2.0f);
    CHECK(std::all_of(out.data() + 1, out.data() + 1 + channels * frames,
                      [](float sample) { return sample == 0.0f; }));
}

// Thirty minutes of generated signal per configuration, with a simulated
// clock. This tests ordering and accounting independent of real scheduling.
void sustained(unsigned channels, unsigned block) {
    Bridge bridge(channels, block, 959, nullptr, nullptr, clock_ns);
    CHECK(bridge.state() == State::muted && bridge.fault() == Fault::none);
    CHECK(!bridge.capture(nullptr, 48, true));
    silent_render(bridge, false, channels, 48);
    CHECK(bridge.arm() && !bridge.arm());
    std::array<float, 960 * 2> source{}, out{};
    std::uint32_t seed = 0x41480002u;
    for (unsigned batch = 0; batch < 90'000; ++batch) {
        for (unsigned frame = 0; frame < 960; ++frame) {
            seed = seed * 1664525u + 1013904223u;
            const auto level = static_cast<int>(seed >> 16) - 32768;
            const float sample = static_cast<float>(level) / 262144.0f;
            source[frame * channels] = sample;
            if (channels == 2) {
                source[frame * 2 + 1] = -0.0f;
                if (batch % 2) {
                    std::swap(source[frame * 2], source[frame * 2 + 1]);
                }
            }
        }
        CHECK(bridge.capture(source.data(), 383, false));
        if (batch == 0) {
            CHECK(bridge.queued() == 384 - block);
            silent_render(bridge, true, channels, 144);
            CHECK(bridge.state() == State::priming && bridge.queued() == 384 - block);
        }
        CHECK(bridge.capture(source.data() + 383 * channels, 1, false));
        CHECK(bridge.capture(source.data() + 384 * channels, 576, false));
        CHECK(bridge.queued() == 960);
        CHECK(bridge.render(out.data(), 267));
        CHECK(bridge.render(out.data() + 267 * channels, 693));
        CHECK(std::memcmp(source.data(), out.data(), 960 * channels * sizeof(float)) == 0);
        CHECK(bridge.queued() == 0 && bridge.state() == State::running);
    }
    CHECK(bridge.blocks() == 86'400'000 / block);
    CHECK(bridge.limited() == 0 && bridge.fault() == Fault::none);
}

void protection() {
    Bridge bridge(2, 48, 48, nullptr, nullptr, clock_ns);
    CHECK(bridge.arm());
    std::array<float, 96> input{1.0f, -1.0f, 0.125f, -0.125f, 0.126f, -0.001f};
    CHECK(bridge.capture(input.data(), 48, false));
    silent_render(bridge, true, 2, 49); // Enough for prefill, short of a request.
    CHECK(bridge.queued() == 48 && bridge.limited() == 0);
    CHECK(bridge.capture(nullptr, 48, true));
    std::array<float, 96> out{};
    CHECK(bridge.render(out.data(), 48));
    CHECK(bridge.limited() == 3);
    input[0] = input[4] = 0.125f;
    input[1] = -0.125f;
    CHECK(out == input);
    silent_render(bridge, true, 2, 48);
    CHECK(bridge.capture(input.data(), 48, false));
    silent_render(bridge, false, 2, 49); // No audible prefix on starvation.
    CHECK(bridge.fault() == Fault::underrun && bridge.queued() == 0);
    CHECK(!bridge.capture(input.data(), 48, false) && !bridge.arm());
    silent_render(bridge, false, 2, 48);
}

void invalid_configuration() {
    for (unsigned channels : {0u, 3u}) {
        Bridge bad(channels, 48, 48);
        CHECK(!bad.arm() && bad.fault() == Fault::config);
    }
    for (unsigned block : {0u, 49u, 192u}) {
        Bridge bad(1, block, 48);
        CHECK(!bad.arm() && bad.fault() == Fault::config);
        silent_render(bad, false, 1, 48);
    }
    for (unsigned prefill : {0u, Bridge::capacity - Bridge::max_packet + 1}) {
        Bridge bad(1, 48, prefill);
        CHECK(!bad.arm() && bad.fault() == Fault::config);
    }
}

void invalid_buffers() {
    constexpr auto huge = std::numeric_limits<std::size_t>::max();
    for (std::size_t frames : std::array<std::size_t, 3>{0, Bridge::max_packet + 1, huge}) {
        Bridge bad(1, 48, 48);
        CHECK(bad.arm() && !bad.capture(nullptr, frames, true) && bad.fault() == Fault::invalid);
        Bridge output(1, 48, 48);
        float guard = 2.0f;
        CHECK(output.arm() && !output.render(&guard, frames) && guard == 2.0f);
        CHECK(output.fault() == Fault::invalid);
    }
    {
        Bridge bad(1, 48, 48);
        CHECK(bad.arm() && !bad.capture(nullptr, 48, false) && bad.fault() == Fault::invalid);
        Bridge output(1, 48, 48);
        CHECK(output.arm() && !output.render(nullptr, 48) && output.fault() == Fault::invalid);
    }
}

void invalid_samples() {
    for (float sample : {std::numeric_limits<float>::quiet_NaN(),
                         std::numeric_limits<float>::infinity(), -1.001f, 1.001f}) {
        Bridge bad(2, 48, 48, nullptr, nullptr, clock_ns);
        std::array<float, 98> input{};
        input.back() = sample;
        CHECK(bad.arm() && !bad.capture(input.data(), 49, false));
        CHECK(bad.blocks() == 1 && bad.queued() == 0 && bad.fault() == Fault::invalid);
        silent_render(bad, false, 2, 48);
    }
}

void overflow() {
    Bridge bridge(2, 96, 48, nullptr, nullptr, clock_ns);
    CHECK(bridge.arm());
    for (unsigned i = 0; i < Bridge::capacity / Bridge::max_packet; ++i) {
        CHECK(bridge.capture(nullptr, Bridge::max_packet, true));
    }
    CHECK(bridge.queued() == Bridge::capacity / 96 * 96);
    CHECK(!bridge.capture(nullptr, 96, true));
    CHECK(bridge.fault() == Fault::overflow && bridge.queued() == 0);
    silent_render(bridge, false, 2, Bridge::max_packet);
}

void recovery() {
    for (auto reason : {Fault::device, Fault::discontinuity, Fault::timeout, Fault::overrun,
                        Fault::none}) {
        Bridge old(1, 48, 48, nullptr, nullptr, clock_ns);
        std::array<float, 97> signal{0.0625f};
        signal[48] = signal[96] = 0.0625f;
        CHECK(old.arm() && old.capture(signal.data(), signal.size(), false));
        std::array<float, 48> out{};
        CHECK(old.render(out.data(), 48) && out.front() == signal[0]);
        old.mute(reason); // Discard both queued frames and a partial block.
        old.mute(Fault::none);
        CHECK(old.fault() == reason && old.queued() == 0 && !old.arm());
        CHECK(old.state() == (reason == Fault::none ? State::muted : State::fault));
        silent_render(old, false, 1, 48);
        Bridge fresh(1, 48, 48, nullptr, nullptr, clock_ns);
        silent_render(fresh, false, 1, 48);
        CHECK(fresh.arm() && fresh.capture(nullptr, 48, true));
        silent_render(fresh, true, 1, 48);
        CHECK(fresh.state() == State::running);
    }
}

void timing() {
    auto observer = [](void* context, std::uint64_t elapsed) noexcept {
        CHECK(elapsed == tick_ns);
        return ++*static_cast<unsigned*>(context) <= 2;
    };
    for (unsigned block : {48u, 96u}) {
        unsigned calls = 0;
        Bridge bridge(1, block, block, &calls, observer, clock_ns);
        tick_ns = block * 1'000'000ULL / 48 - 1;
        CHECK(bridge.arm() && bridge.capture(nullptr, block, true));
        ++tick_ns;
        CHECK(!bridge.capture(nullptr, block, true));
        CHECK(calls == 2 && bridge.blocks() == 2 && bridge.fault() == Fault::deadline);
        silent_render(bridge, false, 1, block);
        tick_ns = 100;
        Bridge unrecorded(1, block, block, &calls, observer, clock_ns);
        CHECK(unrecorded.arm() && !unrecorded.capture(nullptr, block, true));
        CHECK(calls == 3 && unrecorded.fault() == Fault::trace);
        silent_render(unrecorded, false, 1, block);
    }
}

} // namespace

int main() {
    invalid_configuration();
    invalid_buffers();
    invalid_samples();
    protection();
    overflow();
    recovery();
    timing();
    sustained(1, 48);
    sustained(2, 96);
    return EXIT_SUCCESS;
}
