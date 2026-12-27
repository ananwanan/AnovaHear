#include "bridge.hpp"

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <limits>
#include <vector>

namespace {
using m2::Mode;
using Pcm = std::vector<float>;

void check(bool ok, const char* condition, int line) {
    if (!ok) {
        std::fprintf(stderr, "m75_dsp.cpp line %d failed: %s\n", line, condition);
        std::exit(EXIT_FAILURE);
    }
}
#define CHECK(condition) check((condition), #condition, __LINE__)

constexpr unsigned delay = 32;

Pcm fixture(unsigned channels, unsigned active, bool impulse) {
    const unsigned frames = impulse ? 96 : 48000;
    Pcm input((frames + 96) * channels);
    if (impulse) {
        input[47 * channels + active] = 1.0f;
        return input;
    }
    // M0 xorshift32, one draw per frame. The inactive lane stays silent.
    std::uint32_t state = 0x41480001u;
    for (unsigned frame = 0; frame < frames; ++frame) {
        state ^= state << 13;
        state ^= state >> 17;
        state ^= state << 5;
        input[frame * channels + active] =
            static_cast<float>(static_cast<int>(state >> 16) - 32768) / 32768.0f;
    }
    input[active] = -0.0f;
    input[channels + active] = +0.0f;
    input[2 * channels + active] = -1.0f;
    input[3 * channels + active] = +1.0f;
    return input;
}

Pcm run(ah_stream* stream, unsigned channels, unsigned block, const Pcm& input) {
    const unsigned count = block * channels;
    CHECK(input.size() % count == 0);
    Pcm output(input.size(), 2.0f);
    for (std::size_t i = 0; i < input.size(); i += count) {
        // The exclusive handle borrows disjoint initialized blocks only.
        const auto result = ah_process(stream, block, input.data() + i, count,
                                       output.data() + i, count);
        CHECK(result.status == AH_OK && result.frames == block);
    }
    return output;
}

void compare(unsigned channels, unsigned active, bool impulse) {
    const auto input = fixture(channels, active, impulse);
    const auto bytes = input.size() * sizeof(float);
    const auto bypass = ah_create(48000, channels);
    const auto unity = ah_create_unity(48000, channels);
    CHECK(bypass.status == AH_OK && bypass.stream);
    CHECK(unity.status == AH_OK && unity.stream);
    Pcm reference;
    for (unsigned block : {48u, 96u}) {
        const auto copy = run(bypass.stream, channels, block, input);
        CHECK(std::memcmp(copy.data(), input.data(), bytes) == 0);
        const auto output = run(unity.stream, channels, block, input);
        if (reference.empty()) {
            reference = output;
        }
        CHECK(std::memcmp(reference.data(), output.data(), bytes) == 0);
        // Dirty the filter history immediately before reset.
        run(unity.stream, channels, block, Pcm(block * channels, 0.5f));
        CHECK(ah_reset(unity.stream) == AH_OK);
        const auto repeat = run(unity.stream, channels, block, input);
        CHECK(std::memcmp(output.data(), repeat.data(), bytes) == 0);
        CHECK(ah_reset(unity.stream) == AH_OK);
    }
    ah_destroy(unity.stream);
    ah_destroy(bypass.stream);

    double peak = 0.0, squared = 0.0;
    unsigned lag = 0;
    const auto frames = input.size() / channels;
    for (unsigned frame = 0; frame < frames; ++frame) {
        const auto i = frame * channels + active;
        if (channels == 2) {
            CHECK(reference[i ^ 1u] == 0.0f);
        }
        const double expected = frame < delay ? 0.0 : input[i - delay * channels];
        const double error = reference[i] - expected;
        CHECK(std::isfinite(error));
        peak = std::max(peak, std::abs(error));
        squared += error * error;
        if (impulse && reference[i] > 0.5f) {
            CHECK(lag == 0 && frame > 47);
            lag = frame - 47;
        }
    }
    const double rms = std::sqrt(squared / static_cast<double>(frames));
    std::printf("channels=%u active=%u fixture=%s frames=%zu bypass=exact "
                "unity_peak_error_fs=%.9g unity_rms_error_fs=%.9g\n",
                channels, active, impulse ? "impulse" : "xorshift32", frames, peak, rms);
    CHECK(peak <= 1e-6 && rms <= 1e-7);
    if (impulse) {
        CHECK(lag == delay);
        std::printf("unity_peak_lag_frames=%u\n", lag);
    }
}

std::uint64_t frozen_clock() noexcept { return 0; }

void guarded(Mode mode, unsigned block) {
    m2::Bridge bridge(2, block, block, nullptr, nullptr, frozen_clock, mode);
    CHECK(bridge.arm());
    Pcm input(block * 2), output(block * 2);
    for (unsigned i = 0; i < block; ++i) {
        input[i * 2] = 1.0f;
    }
    const unsigned startup = mode == Mode::unity ? delay : 0;
    const unsigned trip = startup + 4800;
    for (unsigned frame = 0; frame < trip; frame += block) {
        CHECK(bridge.capture(input.data(), block, false));
        if (frame + block >= trip) {
            CHECK(!bridge.render(output.data(), block));
            CHECK(bridge.fault() == m2::Fault::overload && !bridge.queued());
            CHECK(!bridge.arm());
            CHECK(std::all_of(output.begin(), output.end(),
                              [](float x) { return x == 0.0f && !std::signbit(x); }));
        } else {
            CHECK(bridge.render(output.data(), block));
            for (unsigned i = 0; i < block; ++i) {
                CHECK(output[i * 2] == (frame + i < startup ? 0.0f : 0.125f));
                CHECK(output[i * 2 + 1] == 0.0f);
            }
        }
    }
    m2::Bridge invalid(2, block, block, nullptr, nullptr, frozen_clock, mode);
    CHECK(invalid.arm());
    input.back() = std::numeric_limits<float>::infinity();
    CHECK(!invalid.capture(input.data(), block, false));
    CHECK(invalid.fault() == m2::Fault::invalid && !invalid.arm());
}
} // namespace

int main() {
    CHECK(ah_abi_version() == AH_ABI_VERSION);
    CHECK(ah_create_unity(48000, 3).status == AH_UNSUPPORTED_CHANNELS);
    CHECK(ah_create_unity(44100, 0).status == AH_UNSUPPORTED_RATE);
    m2::Bridge invalid(1, 48, 48, nullptr, nullptr, frozen_clock, static_cast<Mode>(42));
    CHECK(!invalid.arm() && invalid.fault() == m2::Fault::config);
    for (unsigned channels : {1u, 2u}) {
        for (unsigned active = 0; active < channels; ++active) {
            compare(channels, active, true);
            compare(channels, active, false);
        }
    }
    for (unsigned block : {48u, 96u}) {
        guarded(Mode::bypass, block);
        guarded(Mode::unity, block);
    }
}
