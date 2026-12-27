#include "mobile.hpp"

#include <algorithm>
#include <array>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <limits>
#include <memory>

namespace {

using namespace m7;

void check(bool ok, const char* condition, int line) {
    if (!ok) {
        std::fprintf(stderr, "m7.cpp line %d failed: %s\n", line, condition);
        std::exit(EXIT_FAILURE);
    }
}

#define CHECK(condition) check((condition), #condition, __LINE__)

std::uint64_t time_ns = 0, increment = 0;
Session* cancel = nullptr;

std::uint64_t clock_ns() noexcept {
    if (cancel) {
        cancel->stop(Stop::interruption);
        cancel = nullptr;
    }
    return time_ns += increment;
}

auto start(Route route = Route::usb, unsigned prefill = 48) {
    increment = time_ns = 0;
    auto s = std::make_unique<Session>(route, prefill, clock_ns);
    CHECK(!s->active() && !s->poll());
    CHECK(s->arm(true, true, true, 48000, 1));
    CHECK(s->poll());
    return s;
}

template<std::size_t N>
bool silent(const std::array<float, N>& output) {
    const std::array<float, N> zeros{};
    return std::memcmp(output.data(), zeros.data(), N * sizeof(float)) == 0;
}

void reject() {
    for (unsigned i = 0; i < 9; ++i) {
        auto s = std::make_unique<Session>(i == 7 ? static_cast<Route>(2) : Route::usb,
                                          i == 5 ? 47 : i == 6 ? 4097 : 48,
                                          i == 8 ? nullptr : clock_ns);
        CHECK(!s->arm(i != 0, i != 1, i != 2, i == 3 ? 44100 : 48000, i == 4 ? 2 : 1));
        CHECK(s->reason() == (i == 0 ? Stop::permission :
                              (i == 1 || i == 7) ? Stop::route : Stop::config));
        CHECK(!s->arm(true, true, true, 48000, 1));
        std::array<float, 48> out{1.0f};
        CHECK(!s->process(nullptr, 0, out.data(), 48, 0) && silent(out));
    }
    auto s = start();
    CHECK(!s->arm(true, true, true, 48000, 1) && !s->active());
}

void events() {
    std::array<float, 97> in{0.0625f};
    in[48] = in[96] = 0.0625f;
    std::array<float, 48> out{};
    for (auto reason : {Stop::manual, Stop::remote, Stop::permission, Stop::interruption,
                        Stop::route, Stop::background, Stop::device, Stop::overrun, Stop::underrun}) {
        auto s = start();
        CHECK(s->process(in.data(), 97, out.data(), 48, 0) && out[0] == in[0]);
        s->stop(reason);
        s->stop(Stop::manual);
        CHECK(!s->poll() && !s->process(nullptr, 0, out.data(), 48, 0));
        CHECK(silent(out) && s->reason() == reason && !s->arm(true, true, true, 48000, 1));
    }
    auto s = start();
    cancel = s.get(); // Simulate a notification inside capture, before release.
    CHECK(!s->process(in.data(), 48, out.data(), 48, 0));
    CHECK(silent(out) && s->reason() == Stop::interruption);
    s = start();
    in.fill(0);
    in.back() = -0.03125f;
    CHECK(s->process(in.data(), 47, out.data(), 48, 0) && silent(out));
    CHECK(s->process(in.data() + 47, 2, out.data(), 48, 0) && silent(out));
    CHECK(s->process(in.data() + 49, 48, out.data(), 48, 0) && silent(out));
    CHECK(s->process(in.data(), 47, out.data(), 48, 0) && silent(out));
    CHECK(s->process(in.data(), 48, out.data(), 48, 0));
    CHECK(out[0] == in.back() && std::count(out.begin(), out.end(), 0.0f) == 47);
}

void buffers() {
    std::array<float, 49> in{};
    std::array<float, 48> out{};
    for (const float bad : {1.001f, -1.001f, std::numeric_limits<float>::infinity(),
                            std::numeric_limits<float>::quiet_NaN()}) {
        auto s = start();
        in.back() = bad;
        out.fill(1);
        CHECK(!s->process(in.data(), 49, out.data(), 48, 0));
        CHECK(silent(out) && s->reason() == Stop::invalid);
    }
    auto s = start();
    CHECK(!s->process(nullptr, 1, out.data(), 48, 0) && silent(out));
    s = start();
    out.fill(1);
    CHECK(!s->process(out.data(), 48, out.data() + 1, 47, 0) && out[1] == 1);
    s = start();
    CHECK(!s->process(in.data(), 48, nullptr, 48, 0));
    for (unsigned frames : {0u, 4097u, UINT32_MAX}) {
        s = start();
        CHECK(!s->process(in.data(), 48, out.data(), frames, 0) && out.front() == 1);
    }
    s = start();
    CHECK(!s->process(in.data(), 4097, out.data(), 48, 0) && silent(out));
    s = start();
    CHECK(s->process(in.data(), 48, out.data(), 48, 0));
    CHECK(s->process(in.data(), 48, out.data(), 48, 0));
    CHECK(s->process(nullptr, 0, out.data(), 48, 0));
    CHECK(!s->process(nullptr, 0, out.data(), 48, 0));
    CHECK(s->reason() == Stop::underrun && silent(out));
    s = start();
    std::array<float, 4096> large{};
    for (unsigned i = 0; i < 4; ++i) {
        CHECK(s->process(large.data(), 4096, out.data(), 48, 0));
    }
    CHECK(!s->process(large.data(), 4096, out.data(), 48, 0));
    CHECK(s->reason() == Stop::overrun && silent(out));
}

void overload(Route route) {
    auto s = start(route);
    std::array<float, 480> in{}, out{};
    in.fill(-1.0f);
    CHECK(s->process(in.data(), 480, out.data(), 480, 0) && silent(out));
    for (unsigned i = 0; i < 9; ++i) {
        CHECK(s->process(in.data(), 480, out.data(), 480, 0));
        CHECK(route == Route::usb ? std::count(out.begin(), out.end(), -0.125f) == 480
                                  : silent(out));
    }
    out.fill(1);
    CHECK(!s->process(in.data(), 480, out.data(), 480, 0) && silent(out));
    CHECK(s->reason() == Stop::overload);
    CHECK(s->report().find("protected=4320 limited=4320") != std::string::npos);
}

void variable_first_packet() {
    auto s = start(Route::usb, 176);
    std::array<float, 480> in{0.0625f}, out{};
    CHECK(s->process(in.data(), 480, out.data(), 480, 0) && silent(out));
    CHECK(s->process(in.data(), 128, out.data(), 128, 0) && out[0] == in[0]);
    CHECK(s->process(in.data(), 352, out.data(), 352, 0) && silent(out));
    CHECK(s->process(in.data(), 128, out.data(), 128, 0) && out[0] == in[0]);
}

void timeouts() {
    std::array<float, 480> in{0.0625f}, out{};
    auto s = start();
    time_ns = 99'999'999;
    CHECK(s->poll() && s->process(nullptr, 0, out.data(), 480, time_ns));
    time_ns++;
    CHECK(!s->poll() && s->reason() == Stop::timeout); // Empty reads never renew capture.
    s = start();
    CHECK(s->process(in.data(), 480, out.data(), 480, 0));
    time_ns = 100'000'000;
    CHECK(!s->process(in.data(), 480, out.data(), 480, time_ns) && silent(out));
    CHECK(s->reason() == Stop::timeout);
    s = start(Route::usb, 4096);
    for (time_ns = 0; time_ns < 2'000'000'000; time_ns += 50'000'000) {
        CHECK(s->process(in.data(), 48, out.data(), 480, time_ns) && silent(out));
    }
    --time_ns;
    CHECK(s->poll());
    ++time_ns;
    CHECK(!s->poll() && s->reason() == Stop::timeout);
    s = start();
    time_ns = 999'999;
    CHECK(s->process(in.data(), 48, out.data(), 48, 0));
    time_ns += 1'000'000;
    CHECK(!s->process(in.data(), 48, out.data(), 48, 999'999) && silent(out));
    CHECK(s->reason() == Stop::deadline);
    CHECK(s->report().find("Callback n=2 misses=1 ns p50/p95/p99<=1000000/1000000/1000000 max=1000000") !=
          std::string::npos);
    s = start();
    increment = 1'000'000;
    CHECK(!s->process(in.data(), 48, out.data(), 480, 0));
    CHECK(s->reason() == Stop::deadline && silent(out));
    CHECK(s->report().find("DSP n=1 misses=1") != std::string::npos);
}

// A 480-frame priming packet followed by changing callback partitions.
// Repeat the LCG independently to check FIFO order without a saved trace.
float sample(std::uint32_t& seed) {
    seed = seed * 1664525u + 1013904223u;
    return static_cast<float>(static_cast<int>(seed >> 16) - 32768) / 524288.0f;
}

void replay(Route route, bool timed) {
    time_ns = increment = 0;
    const auto clock = timed ? now_ns : clock_ns;
    auto s = std::make_unique<Session>(route, 528, clock);
    CHECK(s->arm(true, true, true, 48000, 1));
    std::array<float, 480> in{}, out{};
    std::uint32_t source = 0x41480007, expected = source;
    std::uint64_t matched = 0;
    // 1,800 seconds of input. The last 480 frames remain queued at stop.
    for (unsigned n = 0; n < 180'000; ++n) {
        for (auto& value : in) {
            value = sample(source);
        }
        unsigned offset = 0;
        for (unsigned frames : {n ? 128u : 480u, n ? 352u : 0u}) {
            if (!frames) {
                break;
            }
            out.fill(1);
            if (!s->process(in.data() + offset, frames, out.data(), frames, clock())) {
                std::fprintf(stderr, "%s\n", s->report().c_str());
                CHECK(false);
            }
            for (unsigned i = 0; i < frames; ++i) {
                const float reference = n && route == Route::usb ? sample(expected) : 0.0f;
                CHECK(std::memcmp(&reference, &out[i], sizeof(float)) == 0);
                ++matched;
            }
            offset += frames;
            time_ns += frames * 1'000'000'000ULL / 48000;
        }
    }
    CHECK(matched == 86'400'000);
    s->stop(Stop::manual);
    const auto report = s->report();
    CHECK(report.find("in=86400000 out=86400000 priming=480 protected=86399520 limited=0") !=
          std::string::npos);
    CHECK(report.find("DSP n=1800000 misses=0") != std::string::npos);
    CHECK(report.find("Callback n=359999 misses=0") != std::string::npos);
    std::printf("session_bytes=%zu\n%s\n", sizeof(Session), report.c_str());
}

} // namespace

int main(int argc, char** argv) {
    const bool timed = argc == 2 && std::strcmp(argv[1], "--time") == 0;
    CHECK(timed || argc == 1);
    if (!timed) {
        reject();
        events();
        buffers();
        variable_first_packet();
        timeouts();
        overload(Route::usb);
        overload(Route::wireless);
    }
    replay(Route::usb, timed);
    replay(Route::wireless, timed);
}
