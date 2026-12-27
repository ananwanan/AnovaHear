#include "trace.hpp"

#include <chrono>
#include <cstdio>
#include <cstdlib>
#include <fstream>
#include <iterator>
#include <stdexcept>
#include <string>

namespace {
using namespace m2;
namespace fs = std::filesystem;

void check(bool ok, const char* condition, int line) {
    if (!ok) {
        std::fprintf(stderr, "m2_trace.cpp line %d failed: %s\n", line, condition);
        std::exit(EXIT_FAILURE);
    }
}
#define CHECK(condition) check((condition), #condition, __LINE__)

constexpr Route route{1, 48, 1, 480, 480, 48, 10'000'000, 10'000'000};

// Give 100 consecutive calls descending durations from 100 through 1 ns.
std::uint64_t clock_ns() noexcept {
    static unsigned tick = 0;
    const auto n = tick++;
    return (n / 2) * 1000 + (n % 2) * (100 - n / 2);
}

std::string read(const fs::path& path) {
    std::ifstream file(path);
    CHECK(file.good());
    return {std::istreambuf_iterator<char>(file), {}};
}

void reports(const fs::path& directory) {
    Trace trace(route);
    Bridge bridge(1, 48, 48, &trace, Trace::on_block, clock_ns);
    CHECK(bridge.arm());
    for (unsigned i = 0; i < 100; ++i) {
        CHECK(bridge.capture(nullptr, 48, true));
    }
    CHECK(trace.record({0, 10, 0, 0, 0, 0, 0, Side::capture, State::priming, Fault::none, 0}));
    CHECK(trace.record({1, 30, 0, 480, 0, 480, 3, Side::capture, State::priming, Fault::none, 0}));
    CHECK(trace.record({2, 20, 490, 480, 0, 960, 0, Side::capture, State::running, Fault::none, 0}));
    CHECK(trace.record({3, 15, 9999, 480, 0, 0, 4, Side::capture, State::running, Fault::none, 0}));
    CHECK(trace.record({4, 10'000'000, 0, 48, 0, 0, 2, Side::render, State::fault, Fault::underrun, 7}));
    bridge.mute(Fault::underrun);
    CHECK(trace.record({5, 0, 0, 0, 0, 0, 0, Side::capture, State::fault, Fault::underrun, 8, true}));
    CHECK(!trace.save(directory, "private", 0, bridge));
    CHECK(trace.save(directory, "simulation", 1234, bridge));
    CHECK(!trace.save(directory, "wasapi", 0, bridge));
    const auto summary = read(directory / "summary.txt");
    for (const char* field : {"mode=simulation", "running_ns=1234", "block_count=100",
                              "block_median_ns=50", "block_p95_ns=95", "block_p99_ns=99",
                              "block_max_ns=100", "block_deadline_misses=0", "capture_count=4",
                              "capture_median_ns=15", "capture_p95_ns=30", "capture_gap_frames=10",
                              "capture_discontinuities=1", "startup_discontinuities=1",
                              "capture_silent_events=1", "capture_timestamp_errors=1",
                              "render_silent_frames=48", "render_deadline_misses=1",
                              "queue_peak_frames=960", "trace_exhausted=0", "abi_calls=100",
                              "fault_direction=render", "render_underruns=1", "frame_balance_ok=0"}) {
        check(summary.find(std::string(field) + '\n') != std::string::npos, field, __LINE__);
    }
    const auto blocks = read(directory / "blocks.csv");
    CHECK(blocks.find("index,elapsed_ns\n0,100\n1,99\n") == 0);
    CHECK(blocks.find("\n99,1\n") != std::string::npos);
    const auto events = read(directory / "events.csv");
    CHECK(events.find("4,render,10000000,0,48,0,0,2,fault,underrun,7,0\n") != std::string::npos);
    CHECK(events.find("5,capture,0,0,0,0,0,0,fault,underrun,8,1\n") != std::string::npos);
    for (const char* filename : {"summary.txt", "events.csv", "blocks.csv"}) {
        CHECK(fs::remove(directory / filename));
    }
    CHECK(fs::remove(directory));
}

void clean_stop(const fs::path& directory) {
    Trace trace(route);
    auto now = []() noexcept -> std::uint64_t { return 0; };
    Bridge bridge(1, 48, 48, &trace, Trace::on_block, now);
    float output[48]{};
    CHECK(bridge.arm() && bridge.capture(nullptr, 97, true));
    CHECK(trace.record({0, 1, 0, 97, 0, 96, 2, Side::capture, State::priming, Fault::none, 0}));
    CHECK(bridge.render(output, 48));
    CHECK(trace.record({2, 1, 0, 48, 432, 48, 0, Side::render, State::running, Fault::none, 0}));
    bridge.mute(Fault::none);
    CHECK(trace.save(directory, "simulation", 3, bridge));
    const auto summary = read(directory / "summary.txt");
    CHECK(summary.find("frame_balance_ok=1\nlast_queue_frames=48\ncapture_remainder_frames=1\n") !=
          std::string::npos);
    for (const char* filename : {"summary.txt", "events.csv", "blocks.csv"}) {
        CHECK(fs::remove(directory / filename));
    }
    CHECK(fs::remove(directory));
}

void bounds() {
    auto bad = route;
    bad.capture_period_ns = 0;
    try {
        Trace invalid(bad);
        CHECK(false);
    } catch (const std::invalid_argument&) {
    }
    Trace trace(route);
    CHECK(!Trace::on_block(nullptr, 1));
    for (unsigned i = 0; i < 3375; ++i) {
        CHECK(Trace::on_block(&trace, i));
    }
    CHECK(!Trace::on_block(&trace, 0));
    for (unsigned i = 0; i < 676; ++i) {
        CHECK(trace.record({}));
    }
    CHECK(!trace.record({}));
}
} // namespace

int main() {
    const auto stamp = std::chrono::steady_clock::now().time_since_epoch().count();
    const auto directory = fs::temp_directory_path() / ("m2-trace-" + std::to_string(stamp));
    reports(directory);
    clean_stop(directory);
    bounds();
}
