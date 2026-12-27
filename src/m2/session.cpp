#include "session.hpp"

#include <cstring>
#include <limits>
#include <stdexcept>

namespace m2 {
namespace {

// WASAPI packet flag values, checked against the SDK in the adapter.
constexpr unsigned discontinuity = 1, silent = 2, timestamp_error = 4;
constexpr std::uint64_t watchdog_ns = 100'000'000;
static_assert(sizeof(float) == 4 && std::numeric_limits<float>::is_iec559);
static_assert(std::atomic<bool>::is_always_lock_free);

} // namespace

Session::Session(Route route, Port& port, Bridge::Clock clock, const std::atomic<bool>& cancel)
    : route_(route), port_(port), now_(clock), cancel_(cancel), trace_(route),
      bridge_(route.channels, route.block, route.prefill, &trace_, Trace::on_block, clock) {
    if (!clock || route.capture_period_ns >= watchdog_ns || route.render_period_ns >= watchdog_ns) {
        throw std::invalid_argument("unsupported session clock or period");
    }
}

bool Session::start() noexcept {
    if (cancel_.load() || !bridge_.arm()) {
        return false;
    }
    origin_ = last_capture_ = last_render_ = now_();
    return true;
}

void Session::stop() noexcept {
    if (!stopped_) {
        stopped_at_ = now_();
        stopped_ = true;
        bridge_.mute(Fault::none);
    }
}

std::uint64_t Session::running_ns() const noexcept {
    return running_ ? (stopped_ ? stopped_at_ : now_()) - running_since_ : 0;
}

void Session::record(Event& event) noexcept {
    event.state = bridge_.state();
    event.fault = bridge_.fault();
    event.queued = bridge_.queued();
    if (!trace_.record(event)) {
        bridge_.mute(Fault::trace);
    }
}

void Session::fail(Side side, Fault reason, Port::Error error) noexcept {
    bridge_.mute(reason);
    Event event{};
    event.control = true;
    event.at_ns = now_() - origin_;
    event.side = side;
    event.error = error;
    record(event);
}

bool Session::ok(Event& event, Port::Error error) noexcept {
    if (error) {
        event.error = error;
        bridge_.mute(Fault::device);
    }
    return !error;
}

void Session::capture(Event& event) noexcept {
    // Limit both packet calls and accumulated work even for a faulty driver.
    for (unsigned count = 0; count < 32; ++count) {
        Packet packet{};
        if (!ok(event, port_.read(packet)) || !packet.frames) {
            return;
        }
        if (!event.frames) {
            event.position = packet.position;
        }
        event.flags |= packet.flags;
        const bool silence = (packet.flags & silent) != 0;
        if (packet.frames > route_.capture_buffer - event.frames) {
            bridge_.mute(Fault::overrun);
        } else if ((packet.flags & timestamp_error) ||
                   (received_ && ((packet.flags & discontinuity) || packet.position != expected_)) ||
                   packet.position > UINT64_MAX - packet.frames) {
            bridge_.mute(Fault::discontinuity);
        } else if ((!silence && !packet.data) || (packet.flags & ~7u)) {
            bridge_.mute(Fault::invalid);
        } else {
            // No alignment or C++ float lifetime assumptions about OS bytes.
            // Trace validated both channel count and capacity before arming.
            if (!silence) {
                std::memcpy(scratch_.data(), packet.data,
                            packet.frames * route_.channels * sizeof(float));
            }
            bridge_.capture(scratch_.data(), packet.frames, silence);
            expected_ = packet.position + packet.frames;
            received_ = true;
        }
        if (!ok(event, port_.release_input(packet.frames))) {
            return;
        }
        if (packet.frames <= route_.capture_buffer - event.frames) {
            event.frames += packet.frames;
        }
        if (bridge_.fault() != Fault::none || event.frames == route_.capture_buffer) {
            return;
        }
    }
    bridge_.mute(Fault::overrun);
}

void Session::render(Event& event, std::uint64_t start) noexcept {
    event.position = submitted_;
    if (!ok(event, port_.padding(event.padding))) {
        return;
    }
    if (event.padding > route_.render_buffer) {
        bridge_.mute(Fault::invalid);
        return;
    }
    event.frames = route_.render_buffer - event.padding;
    if (!event.frames) {
        return;
    }
    // After priming, exhausted hardware padding leaves no timing margin.
    if (!event.padding && running_) {
        bridge_.mute(Fault::underrun);
        return;
    }
    unsigned char* data = nullptr;
    if (!ok(event, port_.write(event.frames, data))) {
        return;
    }
    if (!data) {
        bridge_.mute(Fault::invalid);
    } else if (bridge_.render(scratch_.data(), event.frames)) {
        std::memcpy(data, scratch_.data(), event.frames * route_.channels * sizeof(float));
    }
    if (now_() - start >= route_.render_period_ns) {
        bridge_.mute(Fault::deadline);
    }
    const bool silence = cancel_.load() || bridge_.state() != State::running;
    event.flags = silence ? silent : 0;
    if (ok(event, port_.release_output(event.frames, silence))) {
        submitted_ += event.frames;
        if (!silence && !running_) {
            running_since_ = now_();
            running_ = true;
        }
    }
}

bool Session::service(bool input) noexcept {
    if (cancel_.load()) {
        stop();
        return false;
    }
    if (bridge_.state() == State::fault || bridge_.state() == State::muted) {
        return false;
    }
    const auto start = now_();
    if (start - last_capture_ >= watchdog_ns || start - last_render_ >= watchdog_ns) {
        fail(last_capture_ == last_render_ ? Side::duplex
             : last_capture_ < last_render_ ? Side::capture : Side::render, Fault::timeout);
        return false;
    }
    Event event{};
    event.side = input ? Side::capture : Side::render;
    event.at_ns = start - origin_;
    if (input) {
        capture(event);
    } else {
        render(event, start);
    }
    if (event.frames) {
        (input ? last_capture_ : last_render_) = start;
    }
    event.elapsed_ns = now_() - start;
    if (event.elapsed_ns >= (input ? route_.capture_period_ns : route_.render_period_ns)) {
        bridge_.mute(Fault::deadline);
    }
    if (cancel_.load()) {
        stop();
    }
    record(event);
    return bridge_.fault() == Fault::none && !stopped_;
}

} // namespace m2
