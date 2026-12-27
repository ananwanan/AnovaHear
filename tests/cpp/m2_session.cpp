#include "session.hpp"

#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <stdexcept>

namespace {

using namespace m2;

void check(bool ok, const char* condition, int line) {
    if (!ok) {
        std::fprintf(stderr, "m2_session.cpp line %d failed: %s\n", line, condition);
        std::exit(EXIT_FAILURE);
    }
}

#define CHECK(condition) check((condition), #condition, __LINE__)

constexpr std::uint64_t ms = 1'000'000;
constexpr Route route{2, 48, 1, 192, 96, 48, ms, ms};
std::uint64_t time_ns = 0;
std::uint64_t now() noexcept { return time_ns; }

enum class Failure { none, read, release_input, padding, write, release_output };

struct Fake final : Port {
    static constexpr Error disconnected = 0x88890004;
    std::atomic<bool> cancelled{false};
    Failure fail = Failure::none;
    std::array<float, 2 * 192> source{0.0625f, -0.03125f};
    std::array<Packet, 2> packets{{
        {reinterpret_cast<const unsigned char*>(source.data()), 48, 0, 400},
        {nullptr, 0, 0, 0}
    }};
    unsigned next = 0, borrowed = 0, input_releases = 0, output_releases = 0;
    unsigned padded = 48;
    bool silent = false, cancel_on_write = false, null_output = false;
    std::uint64_t write_ns = 0, release_ns = 0;
    std::array<float, 2 * 96> output{};
    Session session{route, *this, now, cancelled};

    Error read(Packet& packet) noexcept override {
        CHECK(!borrowed);
        if (fail == Failure::read) {
            return disconnected;
        }
        if (next < packets.size()) {
            packet = packets[next++];
            borrowed = packet.frames;
        }
        return 0;
    }

    Error release_input(unsigned frames) noexcept override {
        CHECK(frames && frames == borrowed);
        ++input_releases;
        borrowed = 0;
        source.fill(2.0f); // The consumer may no longer use the borrowed bytes.
        return fail == Failure::release_input ? disconnected : 0;
    }

    Error padding(unsigned& frames) noexcept override {
        CHECK(!borrowed);
        frames = padded;
        return fail == Failure::padding ? disconnected : 0;
    }

    Error write(unsigned frames, unsigned char*& data) noexcept override {
        CHECK(!borrowed && frames && frames == route.render_buffer - padded);
        if (fail == Failure::write) {
            return disconnected;
        }
        borrowed = frames;
        time_ns += write_ns;
        if (!null_output) {
            data = reinterpret_cast<unsigned char*>(output.data());
        }
        if (cancel_on_write) {
            cancelled = true;
        }
        return 0;
    }

    Error release_output(unsigned frames, bool silence) noexcept override {
        CHECK(frames && frames == borrowed);
        ++output_releases;
        borrowed = 0;
        silent = silence;
        time_ns += release_ns;
        return fail == Failure::release_output ? disconnected : 0;
    }

    void latched(Fault fault) {
        CHECK(!borrowed && session.bridge().queued() == 0);
        CHECK(!session.service(true) && !session.service(false) && !session.start());
        session.stop();
        CHECK(session.bridge().fault() == fault);
    }
};

void invalid_timing() {
    Fake port;
    for (bool missing_clock : {true, false}) {
        Route invalid = route;
        if (!missing_clock) {
            invalid.capture_period_ns = 100 * ms;
        }
        try {
            Session session(invalid, port, missing_clock ? nullptr : now, port.cancelled);
            CHECK(false);
        } catch (const std::invalid_argument&) {
            CHECK(!port.borrowed);
        }
    }
}

void round_trip() {
    Fake port;
    auto& session = port.session;
    port.packets[0].frames = 23;
    port.packets[0].flags = 1; // Startup discontinuity.
    port.packets[1] = {nullptr, 25, 2, 423}; // Silent tail.
    const auto original = port.source;
    CHECK(!session.service(true) && session.start());
    CHECK(session.service(false) && port.silent && session.running_ns() == 0);
    CHECK(session.service(true) && port.input_releases == 2);
    CHECK(session.service(false) && port.output_releases == 2 && !port.silent);
    CHECK(std::memcmp(port.output.data(), original.data(), 96 * sizeof(float)) == 0);
    CHECK(session.bridge().blocks() == 1 && session.bridge().state() == State::running);
    time_ns += 3 * ms;
    session.stop();
    time_ns += ms;
    CHECK(session.running_ns() == 3 * ms);
    port.latched(Fault::none);
}

void capture_fault(Packet packet, Fault expected) {
    Fake port;
    port.packets[1] = packet;
    CHECK(port.session.start() && !port.session.service(true));
    CHECK(port.input_releases == 2);
    port.latched(expected);
}

void device_loss() {
    for (auto failure : {Failure::read, Failure::release_input, Failure::padding,
                         Failure::write, Failure::release_output}) {
        Fake port;
        auto& session = port.session;
        CHECK(session.start() && session.service(true) && session.service(false));
        CHECK(!port.silent && port.output[0] == 0.0625f);
        port.fail = failure;
        port.next = 0;
        port.packets[0] = {nullptr, 96, 2, 448};
        const bool capture = failure == Failure::read || failure == Failure::release_input;
        if (!capture) {
            CHECK(session.service(true));
        }
        CHECK(!session.service(capture));
        CHECK(port.output_releases == (failure == Failure::release_output ? 2u : 1u));
        port.latched(Fault::device);
    }
    // A new, explicitly started session must begin empty and muted.
    Fake fresh;
    CHECK(fresh.session.start() && fresh.session.service(false) && fresh.silent);
    fresh.packets[0] = {nullptr, 48, 2, 0};
    CHECK(fresh.session.service(true) && fresh.session.service(false));
    CHECK(!fresh.silent && fresh.output[0] == 0.0f);
}

void timing() {
    for (bool before : {true, false}) {
        Fake port;
        CHECK(port.session.start() && port.session.service(true));
        (before ? port.write_ns : port.release_ns) = ms;
        CHECK(!port.session.service(false) && port.output_releases == 1);
        // A deadline reached in ReleaseBuffer cannot retract a submission.
        CHECK(port.silent == before);
        port.latched(Fault::deadline);
    }
    Fake idle;
    CHECK(idle.session.start());
    time_ns += 100 * ms;
    CHECK(!idle.session.service(true) && idle.next == 0);
    idle.latched(Fault::timeout);
}

void render_faults() {
    Fake bad_padding;
    bad_padding.padded = 97;
    CHECK(bad_padding.session.start() && !bad_padding.session.service(false));
    CHECK(bad_padding.output_releases == 0);
    bad_padding.latched(Fault::invalid);
    for (bool starved : {true, false}) {
        Fake port;
        CHECK(port.session.start() && port.session.service(true) && port.session.service(false));
        port.null_output = !starved;
        CHECK(!port.session.service(false) && port.output_releases == 2 && port.silent);
        port.latched(starved ? Fault::underrun : Fault::invalid);
    }
    Fake empty;
    CHECK(empty.session.start() && empty.session.service(true) && empty.session.service(false));
    empty.padded = 0;
    CHECK(!empty.session.service(false) && empty.output_releases == 1);
    empty.latched(Fault::underrun);
}

void padding_margin() {
    for (bool before : {false, true}) {
        for (auto delay : {20'832u, 20'833u}) {
            Fake port;
            auto& session = port.session;
            port.packets[0].frames = 144;
            port.source[96] = -0.0625f;
            CHECK(session.start() && session.service(true) && session.service(false));
            port.padded = 1; // 20,833 ns rounded down, much less than the 1 ms period.
            (before ? port.write_ns : port.release_ns) = delay;
            const bool in_time = delay < 20'833;
            CHECK(session.service(false) == in_time);
            CHECK(port.silent == (before && !in_time));
            CHECK(port.output.front() == (port.silent ? 0.0f : -0.0625f));
            session.stop();
            port.latched(in_time ? Fault::none : Fault::underrun);
        }
    }
}

void cancel() {
    for (bool during : {false, true}) {
        Fake port;
        port.packets[0].frames = 96;
        CHECK(port.session.start() && port.session.service(true));
        port.cancel_on_write = during;
        port.cancelled = !during;
        CHECK(!port.session.service(false));
        CHECK(port.silent == during && port.output_releases == (during ? 1u : 0u));
        port.cancelled = false;
        CHECK(port.session.bridge().state() == State::muted);
        port.latched(Fault::none);
    }
    Fake cancelled;
    cancelled.cancelled = true;
    CHECK(!cancelled.session.start() && !cancelled.session.service(false));
    CHECK(cancelled.output_releases == 0);
}

} // namespace

int main() {
    invalid_timing();
    round_trip();
    capture_fault({nullptr, 48, 2, 449}, Fault::discontinuity); // Gap.
    capture_fault({nullptr, 48, 2, 447}, Fault::discontinuity); // Overlap.
    capture_fault({nullptr, 48, 3, 448}, Fault::discontinuity);
    capture_fault({nullptr, 48, 6, 448}, Fault::discontinuity);
    capture_fault({nullptr, 48, 0, 448}, Fault::invalid);
    capture_fault({nullptr, 48, 10, 448}, Fault::invalid);
    capture_fault({nullptr, 145, 2, 448}, Fault::overrun);
    timing();
    device_loss();
    render_faults();
    padding_margin();
    cancel();
    return EXIT_SUCCESS;
}
