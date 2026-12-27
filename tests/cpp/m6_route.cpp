#include "session.hpp"

#include <chrono>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <fstream>
#include <iterator>
#include <limits>
#include <string>

namespace {
using namespace m2;
namespace fs = std::filesystem;

void check(bool ok, const char* condition, int line) {
    if (!ok) {
        std::fprintf(stderr, "m6_route.cpp line %d failed: %s\n", line, condition);
        std::exit(EXIT_FAILURE);
    }
}
#define CHECK(condition) check((condition), #condition, __LINE__)

constexpr std::uint64_t ms = 1'000'000;
std::uint64_t tick = 0;
std::uint64_t now() noexcept { return tick; }

// The port provides nonzero output storage even on priming and fault paths.
// Check both the bytes and the separate endpoint silence flag at release.
struct Load final : Port {
    std::atomic<bool> cancel{false};
    std::array<float, 960> input{}, output{};
    unsigned pending = 0, releases = 0;
    std::uint64_t position = 0, write_delay = 0, release_delay = 0;
    bool silent = false, mute_on_write = false;
    Session session;

    explicit Load(unsigned block = 48)
        : session({2, block, 1, 480, 960, 480, 10 * ms, 10 * ms}, *this, now, cancel) {}

    Error read(Packet& packet) noexcept override {
        if (pending) {
            packet = {reinterpret_cast<const unsigned char*>(input.data()), pending, 0, position};
        }
        return 0;
    }
    Error release_input(unsigned frames) noexcept override {
        CHECK(frames && frames == pending);
        position += frames;
        pending = 0;
        return 0;
    }
    Error padding(unsigned& frames) noexcept override {
        frames = 480;
        return 0;
    }
    Error write(unsigned frames, unsigned char*& data) noexcept override {
        CHECK(frames == 480);
        output.fill(-1.0f);
        data = reinterpret_cast<unsigned char*>(output.data());
        tick += write_delay;
        if (mute_on_write) {
            cancel.store(true);
        }
        return 0;
    }
    Error release_output(unsigned frames, bool silence) noexcept override {
        CHECK(frames == 480);
        silent = silence;
        ++releases;
        if (silent) {
            const std::array<float, 960> zeros{};
            CHECK(std::memcmp(output.data(), zeros.data(), sizeof(output)) == 0);
        }
        tick += release_delay;
        return 0;
    }
    bool feed(unsigned frames = 480) {
        pending = frames;
        return session.service(true);
    }
    void latched(Fault fault) {
        const auto count = releases;
        cancel.store(false);
        CHECK(!session.service(false) && !session.service(true) && !session.start());
        CHECK(releases == count && session.wait_ms() == 0);
        CHECK(!session.bridge().queued() && session.bridge().fault() == fault);
        session.stop();
    }
};

void trace(const Load& load, const char* event) {
    const auto stamp = std::chrono::steady_clock::now().time_since_epoch().count();
    const auto dir = fs::temp_directory_path() / ("m6-trace-" + std::to_string(stamp));
    const auto& session = load.session;
    CHECK(session.trace().save(dir, "simulation", session.running_ns(), session.bridge()));
    {
        std::ifstream file(dir / "summary.txt");
        const std::string summary(std::istreambuf_iterator<char>{file}, {});
        for (const auto* field : {event, "latched_faults=1", "frame_balance_ok=0"}) {
            check(summary.find(std::string("\n") + field + "\n") != std::string::npos,
                  field, __LINE__);
        }
    }
    for (const char* file : {"summary.txt", "events.csv", "blocks.csv"}) {
        CHECK(fs::remove(dir / file));
    }
    CHECK(fs::remove(dir));
}

void sustained(unsigned block, unsigned active) {
    Load load(block);
    auto& s = load.session;
    CHECK(s.start() && s.service(false) && load.silent);
    load.input.fill(0.0625f);
    CHECK(load.feed() && s.service(false) && load.output == load.input);
    for (unsigned i = 0; i < 480; ++i) {
        load.input[2 * i + active] = i % 2 ? -1.0f : 1.0f;
    }
    for (unsigned n = 0; n < 10; ++n) {
        tick += 10 * ms;
        CHECK(load.feed());
        CHECK(s.service(false) == (n < 9));
        CHECK(load.silent == (n == 9));
        if (n < 9) {
            for (unsigned i = 0; i < 480; ++i) {
                CHECK(load.output[2 * i + active] == (i % 2 ? -0.125f : 0.125f));
                CHECK(load.output[2 * i + 1 - active] == 0.0625f);
            }
        }
    }
    CHECK(load.releases == 12 && s.bridge().limited() == 4320);
    CHECK(s.bridge().protected_frames() == 4800);
    load.latched(Fault::overload);
    trace(load, "overload_trips=1");
}

void watchdog() {
    for (bool capture : {false, true}) {
        Load load;
        auto& s = load.session;
        CHECK(s.start() && s.wait_ms() == 100);
        tick += 60 * ms;
        CHECK(capture ? load.feed() : s.service(false));
        CHECK(s.service(true)); // Empty read is not progress.
        CHECK(s.wait_ms() == 40);
        tick += 40 * ms - 1;
        CHECK(s.wait_ms() == 1);
        ++tick;
        CHECK(s.wait_ms() == 0);
        load.latched(Fault::timeout);
        trace(load, capture ? "fault_direction=render" : "fault_direction=capture");
    }
    // Keep both directions alive at low throughput, never reaching prefill.
    Load slow;
    CHECK(slow.session.start());
    for (unsigned i = 0; i < 40; ++i) {
        CHECK(slow.feed(1) && slow.session.service(false) && slow.silent);
        tick += 50 * ms;
    }
    --tick;
    CHECK(slow.session.wait_ms() == 1);
    ++tick;
    CHECK(!slow.session.service(false) && slow.releases == 40);
    slow.latched(Fault::timeout);
    trace(slow, "watchdog_trips=1");
}

void delivery_boundary() {
    for (bool late : {false, true}) {
        Load load;
        load.input.fill(-0.03125f);
        CHECK(load.session.start() && load.feed() && load.feed());
        tick += 60 * ms;
        CHECK(load.session.service(false) && !load.silent);
        tick += 40 * ms - 1;
        (late ? load.release_delay : load.write_delay) = 1;
        CHECK(!load.session.service(false));
        // A timeout discovered inside the release cannot retract the bytes.
        CHECK(load.silent == !late && load.releases == 2);
        load.latched(Fault::timeout);
        trace(load, "fault_direction=capture");
    }
    for (auto delay : {10 * ms - 1, 10 * ms}) {
        Load load;
        CHECK(load.session.start() && load.feed());
        load.write_delay = delay;
        CHECK(load.session.service(false) == (delay < 10 * ms));
        CHECK(load.silent == (delay == 10 * ms));
        load.session.stop();
        load.latched(delay == 10 * ms ? Fault::deadline : Fault::none);
    }
}

void abort_and_recover() {
    // Discard a complete marker and a partial block on every failure.
    for (auto fault : {Fault::none, Fault::invalid, Fault::device, Fault::protection,
                       Fault::timeout, Fault::trace}) {
        Load old;
        old.input.fill(0.0625f);
        auto& s = old.session;
        CHECK(s.start() && old.feed() && old.feed(1));
        switch (fault) {
        case Fault::none:
            old.mute_on_write = true;
            CHECK(!s.service(false) && old.silent && old.releases == 1);
            break;
        case Fault::invalid:
            old.input.back() = std::numeric_limits<float>::infinity();
            CHECK(!old.feed());
            break;
        case Fault::device:
            s.fail(Side::duplex, Fault::device);
            break;
        case Fault::protection:
            CHECK(!s.start()); // A duplicate arm must close the gate.
            break;
        case Fault::timeout:
            tick += 100 * ms;
            CHECK(!s.service(false));
            break;
        case Fault::trace:
            // 676 event slots. Detect a full trace before lending any output.
            for (unsigned i = 2; i < 676; ++i) {
                CHECK(s.service(true));
            }
            CHECK(!s.service(false) && old.releases == 0);
            break;
        default: CHECK(false);
        }
        old.latched(fault);
        Load fresh(96);
        fresh.input[1] = -0.03125f;
        CHECK(fresh.session.start() && fresh.session.service(false) && fresh.silent);
        CHECK(fresh.feed() && fresh.session.service(false) && !fresh.silent);
        CHECK(fresh.output == fresh.input);
        fresh.session.stop();
    }
}
} // namespace

int main() {
    for (unsigned block : {48u, 96u}) {
        sustained(block, 0);
        sustained(block, 1);
    }
    watchdog();
    delivery_boundary();
    abort_and_recover();
}
