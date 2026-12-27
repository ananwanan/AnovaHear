#include "duplex.hpp"

#include <algorithm>
#include <cerrno>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <memory>

namespace {

using namespace m75;
using m2::Fault;
using m2::Mode;

#define CHECK(expr) do { if (!(expr)) { \
    std::fprintf(stderr, "m75_duplex.cpp:%d failed: %s\n", __LINE__, #expr); \
    std::exit(EXIT_FAILURE); \
} } while (false)

std::uint64_t ticks, advance;
bool requested;

std::uint64_t fake_ns() noexcept { return ticks += advance; }
bool cancel() noexcept { return requested; }

constexpr Route standard{{48000, 2, 128, 512}, {48000, 2, 128, 512}};

// Repeat independently at each end. Include isolated excursions on opposite
// lanes and verify the guard after the bank's causal delay.
int sample(std::uint32_t& seed, unsigned frame, unsigned lane) {
    seed = seed * 1664525u + 1013904223u;
    if ((frame + lane) % 997 == 0) {
        return lane ? -32768 : 32767;
    }
    return static_cast<int>(seed >> 20) - 2048;
}

struct Memory final : Device {
    Route route;
    Mode mode;
    unsigned in = 0, out = 0, limit = 86'400'000, waits = 0, drops = 0, calls = 0;
    unsigned max_read = 1024, max_write = 1024;
    std::uint32_t source = 0x41480705, expected = source;
    int read_error = 0, write_error = 0, wait_error = 0;
    bool reject_start = false, reject_drop = false, cancel_read = false, loud = false;
    std::uint64_t read_ns = 0, write_ns = 0;

    explicit Memory(Mode m, Route r = standard) : route(r), mode(m) {
        requested = false;
        ticks = advance = 0;
    }

    bool start() noexcept override { ++calls; return !reject_start; }
    bool drop() noexcept override { ++drops; return !reject_drop; }
    int wait(bool pending) noexcept override {
        if (wait_error == -EPIPE) {
            CHECK(!pending);
        }
        ++waits;
        return wait_error;
    }

    int read(std::int16_t* data, unsigned frames) noexcept override {
        CHECK(!drops && frames == route.capture.period);
        ticks += read_ns;
        requested |= cancel_read;
        if (read_error) {
            return read_error;
        }
        frames = std::min({frames, max_read, limit - in});
        for (unsigned i = 0; i < frames; ++i, ++in) {
            for (unsigned c = 0; c < route.capture.channels; ++c) {
                *data++ = static_cast<std::int16_t>(loud ? -32768 : sample(source, in, c));
            }
        }
        return static_cast<int>(frames);
    }

    int write(const std::int16_t* data, unsigned frames) noexcept override {
        CHECK(!drops && frames == route.playback.period - out % route.playback.period);
        ticks += write_ns;
        if (write_error) {
            return write_error;
        }
        const unsigned offset = route.playback.period + (mode == Mode::unity ? 32 : 0);
        frames = std::min(frames, max_write);
        for (unsigned i = 0; i < frames; ++i, ++out) {
            for (unsigned c = 0; c < route.playback.channels; ++c) {
                const int want = out < offset ? 0 : loud ? -4096 :
                    std::clamp(sample(expected, out - offset, c), -4096, 4096);
                CHECK(*data++ == want);
            }
        }
        return static_cast<int>(frames);
    }
};

auto start(Memory& io, unsigned block = 48, bool timed = false) {
    auto session = std::make_unique<Duplex>(io, io.route, block, io.mode,
                                            cancel, timed ? now_ns : fake_ns);
    CHECK(!session->service() && session->arm(true, true));
    return session;
}

void reject() {
    for (unsigned n = 0; n < 12; ++n) {
        Memory io(Mode::bypass);
        auto& r = io.route;
        if (n == 0) r.capture.rate = 44100;
        if (n == 1) r.playback.channels = 1;
        if (n == 2) r.capture.period = 0;
        if (n == 3) r.playback.period = 1025;
        if (n == 4) r.playback.buffer = 383;
        if (n == 5) r.capture.buffer = 8193;
        if (n == 6) r.playback.rate = 0;
        if (n == 7) r.capture.channels = 3;
        if (n == 11) io.reject_start = true;
        Duplex session(io, r, n == 8 ? 64 : 48, io.mode, cancel, fake_ns);
        CHECK(!session.arm(n != 9, n != 10));
        CHECK(!session.arm(true, true) && !session.service());
        CHECK(io.drops == 1 && !io.out && io.calls == (n == 11 ? 1u : 0u));
    }
}

void faults(Mode mode, unsigned block) {
    for (unsigned n = 0; n < 10; ++n) {
        Memory io(mode);
        auto s = start(io, block);
        CHECK(s->service());
        io.max_write = 7;
        CHECK(s->service() && io.out == 135);
        Fault reason = Fault::device;
        switch (n) {
        case 0: io.read_error = -EPIPE; reason = Fault::overrun; break;
        case 1: io.write_error = -EPIPE; reason = Fault::underrun; break;
        case 2: io.read_error = -ENODEV; break;
        case 3: io.write_error = -ENODEV; break;
        case 4: io.read_error = 129; reason = Fault::invalid; break;
        case 5: io.write_error = 122; reason = Fault::invalid; break;
        case 6: io.cancel_read = true; reason = Fault::none; break;
        case 7: requested = true; reason = Fault::none; break;
        case 8: ticks = 100'000'000; reason = Fault::timeout; break;
        case 9: io.max_write = io.max_read = 0; io.wait_error = -ENODEV; break;
        }
        CHECK(!s->service() && s->fault() == reason && io.out == 135);
        CHECK(!s->arm(true, true) && !s->service() && io.drops == 1);
        Memory fresh(mode);
        fresh.source = fresh.expected = 123;
        auto recovered = start(fresh, block);
        CHECK(recovered->service() && recovered->service() && recovered->stop());
        CHECK(fresh.out == 256 && fresh.drops == 1);
    }
    {
        Memory io(mode);
        auto s = start(io, block);
        io.loud = true;
        while (s->service()) CHECK(io.in < 5300);
        CHECK(s->fault() == Fault::overload && io.drops == 1);
        CHECK(io.out == 128u + ((4799u + (mode == Mode::unity ? 32u : 0u)) / 128) * 128);
    }
    {
        Memory io(mode);
        auto s = start(io, block);
        io.max_write = 0;
        while (s->service()) CHECK(io.in < 17000);
        CHECK(s->fault() == Fault::overflow && io.out == 0 && io.drops == 1);
    }
    {
        Memory io(mode);
        auto s = start(io, block);
        CHECK(s->service() && s->service());
        io.max_read = 0;
        io.wait_error = -EPIPE;
        CHECK(!s->service() && s->fault() == Fault::underrun && io.waits == 1);
    }
    {
        Memory io(mode);
        auto s = start(io, block);
        io.reject_drop = true;
        CHECK(!s->stop() && !s->service() && !s->arm(true, true) && io.drops == 1);
    }
}

void timing(Mode mode, unsigned block) {
    constexpr unsigned budget = 2'666'666;
    for (unsigned n = 0; n < 4; ++n) {
        Memory io(mode);
        auto s = start(io, block);
        io.read_ns = budget - 1;
        CHECK(s->service());
        io.read_ns = n == 0 || n == 2 ? budget : 0;
        io.write_ns = n == 1 ? budget : 0;
        if (n == 2) io.read_error = -EPIPE;
        if (n == 3) advance = block * 1'000'000 / 48;
        CHECK(!s->service() && s->fault() == (n == 2 ? Fault::overrun : Fault::deadline));
        CHECK(io.out == (n == 1 ? 256u : 128u));
        const auto report = s->report();
        CHECK(report.find("Service n=2 misses=1") != std::string::npos);
        if (n == 3) CHECK(report.find("DSP n=") != std::string::npos &&
                          report.rfind("misses=1") > report.find("DSP n="));
    }
    for (unsigned n = 0; n < 2; ++n) {
        Memory io(mode);
        auto s = start(io, block);
        CHECK(s->service() && s->service());
        io.max_read = n ? 128 : 0;
        io.max_write = n ? 0 : 128;
        ticks = 99'999'999;
        CHECK(s->service());
        ++ticks;
        CHECK(!s->service() && s->fault() == Fault::timeout && !s->running_ns());
    }
    {
        Memory io(mode);
        auto s = start(io, block);
        io.max_read = io.max_write = 1;
        for (ticks = 50'000'000; ticks < 2'000'000'000; ticks += 50'000'000) {
            CHECK(s->service());
        }
        --ticks;
        CHECK(s->service());
        ++ticks;
        CHECK(!s->service() && s->report().find("side=priming") != std::string::npos);
    }
}

bool replay(Mode mode, unsigned block, unsigned channels, bool timed) {
    const Route r{{48000, channels, 128, 512}, {48000, channels, 96, 384}};
    Memory io(mode, r);
    auto s = start(io, block, timed);
    if (!timed) io.limit = 96'000;
    unsigned passes = 0;
    while (io.out < io.limit + r.playback.period) {
        // Unequal device periods, split transfers and back pressure. Give
        // output more average capacity than input to bound FIFO occupancy.
        io.max_read = passes % 7 == 0 ? 0 : passes % 3 == 0 ? 128 : 23;
        io.max_write = passes % 7 == 0 ? 0 : passes % 3 == 1 ? 17 : 96;
        ++passes;
        if (!s->service()) {
            std::fprintf(stderr, "%s\n", s->report().c_str());
            return false;
        }
        CHECK(passes < io.limit && io.out <= io.limit + r.playback.period);
    }
    CHECK(s->stop() && io.in == io.limit && io.waits && io.drops == 1);
    std::printf("matched_frames=%u channels=%u\n%s\n", io.out, channels, s->report().c_str());
    return true;
}

} // namespace

int main(int argc, char** argv) {
    const bool timed = argc == 2 && std::strcmp(argv[1], "--time") == 0;
    CHECK(timed || argc == 1);
    if (!timed) reject();
    bool ok = true;
    for (auto mode : {Mode::bypass, Mode::unity}) {
        for (unsigned block : {48u, 96u}) {
            if (!timed) {
                faults(mode, block);
                timing(mode, block);
                CHECK(replay(mode, block, 1, false));
            }
            ok &= replay(mode, block, 2, timed);
        }
    }
    return ok ? 0 : 1;
}
