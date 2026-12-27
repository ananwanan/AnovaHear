#include "mobile.hpp"

#include <algorithm>
#include <chrono>
#include <sstream>

namespace m7 {
namespace {

static_assert(std::atomic<Stop>::is_always_lock_free &&
              std::atomic<std::uint64_t>::is_always_lock_free &&
              std::atomic<bool>::is_always_lock_free);

const char* name(Stop reason) noexcept {
    switch (reason) {
    case Stop::none: return "none";
    case Stop::manual: return "manual";
    case Stop::remote: return "remote";
    case Stop::permission: return "permission";
    case Stop::interruption: return "interruption";
    case Stop::route: return "route";
    case Stop::background: return "background";
    case Stop::device: return "device";
    case Stop::overrun: return "overrun";
    case Stop::underrun: return "underrun";
    case Stop::timeout: return "timeout";
    case Stop::deadline: return "deadline";
    case Stop::invalid: return "invalid";
    case Stop::overload: return "overload";
    case Stop::config: return "config";
    }
    return "unknown";
}

Stop failure(m2::Fault fault) noexcept {
    switch (fault) {
    case m2::Fault::deadline: return Stop::deadline;
    case m2::Fault::overflow: return Stop::overrun;
    case m2::Fault::underrun: return Stop::underrun;
    case m2::Fault::overload: return Stop::overload;
    case m2::Fault::invalid: return Stop::invalid;
    default: return Stop::device;
    }
}

bool valid(const float* samples, unsigned count) noexcept {
    const auto addr = reinterpret_cast<std::uintptr_t>(samples);
    return samples && addr % alignof(float) == 0 && count && count <= m2::Bridge::max_packet &&
           addr <= UINTPTR_MAX - count * sizeof(float);
}

} // namespace

std::uint64_t now_ns() noexcept {
    using namespace std::chrono;
    return static_cast<std::uint64_t>(
        duration_cast<nanoseconds>(steady_clock::now().time_since_epoch()).count());
}

Session::Session(Route route, unsigned prefill_frames, m2::Bridge::Clock clock) noexcept
    : route_(route), prefill_(prefill_frames), clock_(clock),
      bridge_(1, 48, prefill_, this, measure_block, clock) {}

bool Session::arm(bool permission, bool route_verified, bool isolated, unsigned rate,
                  unsigned channels) noexcept {
    if (!permission) {
        stop(Stop::permission);
    } else if (!route_verified || (route_ != Route::usb && route_ != Route::wireless)) {
        stop(Stop::route);
    } else if (armed_ || !isolated || rate != 48000 || channels != 1 || !clock_ ||
               prefill_ < 48 || prefill_ > m2::Bridge::max_packet) {
        stop(Stop::config);
    }
    if (reason() != Stop::none || !bridge_.arm()) {
        stop(Stop::config);
        return false;
    }
    origin_ = end_ = clock_();
    last_capture_ = last_render_ = origin_;
    armed_ = true;
    return active();
}

void Session::stop(Stop reason) noexcept {
    Stop expected = Stop::none;
    reason_.compare_exchange_strong(expected, reason == Stop::none ? Stop::manual : reason);
}

bool Session::check_progress(std::uint64_t now) noexcept {
    // A concurrent poll may see progress newer than its own time sample.
    const auto stalled = [now](std::uint64_t last) {
        return now >= last && now - last >= 100'000'000;
    };
    if (stalled(last_capture_) || stalled(last_render_) ||
        (!running_ && now - origin_ >= 2'000'000'000)) {
        stop(Stop::timeout);
    }
    return active();
}

bool Session::poll() noexcept {
    return active() && check_progress(clock_());
}

bool Session::process(const float* input, unsigned captured, float* output, unsigned frames,
                      std::uint64_t start_ns) noexcept {
    if (!valid(output, frames)) {
        stop(Stop::invalid);
        return false;
    }
    if (captured && !valid(input, captured)) {
        stop(Stop::invalid);
    } else if (captured) {
        const auto in = reinterpret_cast<std::uintptr_t>(input);
        const auto out = reinterpret_cast<std::uintptr_t>(output);
        if (in < out + frames * sizeof(float) && out < in + captured * sizeof(float)) {
            stop(Stop::invalid);
            return false; // Never write through an alias to immutable input.
        }
    }
    if (!active() || start_ns < end_ || !check_progress(start_ns)) {
        stop(Stop::invalid);
        std::fill_n(output, frames, 0.0f);
        return false;
    }

    // One callback exclusively owns the bridge and both Rust handles. No
    // probe sample can reach a wireless endpoint, even transiently.
    float* packet = output;
    if (route_ == Route::wireless) {
        packet = probe_.data();
        std::fill_n(output, frames, 0.0f);
    }
    if (captured && !bridge_.capture(input, captured, false)) {
        stop(failure(bridge_.fault()));
    } else if (bridge_.state() == m2::State::priming && bridge_.queued() < frames + 48) {
        // An unusually large first callback can satisfy prefill and drain
        // the FIFO in one shot. Keep a block for the next partial capture.
        std::fill_n(packet, frames, 0.0f);
    } else if (!bridge_.render(packet, frames)) {
        stop(failure(bridge_.fault()));
    }

    const auto end = clock_();
    const auto budget = frames * 1'000'000'000ULL / 48000;
    callbacks_.add(end - start_ns, budget);
    smallest_ = smallest_ ? std::min(smallest_, frames) : frames;
    largest_ = std::max(largest_, frames);
    end_ = end;
    if (end - start_ns >= budget) {
        stop(Stop::deadline);
    }
    if (check_progress(end)) {
        if (captured) {
            captured_ += captured;
            last_capture_ = end;
        }
        rendered_ += frames;
        last_render_ = end;
        if (bridge_.state() == m2::State::running) {
            running_ = true;
        } else {
            primed_ += frames;
        }
    }
    if (!active()) {
        std::fill_n(output, frames, 0.0f);
        return false;
    }
    return true;
}

bool Session::measure_block(void* self, std::uint64_t ns) noexcept {
    static_cast<Session*>(self)->blocks_.add(ns, 1'000'000);
    return true;
}

void Session::Timing::add(std::uint64_t elapsed, std::uint64_t budget) noexcept {
    ++count;
    misses += elapsed >= budget;
    worst = std::max(worst, elapsed);
    const auto us = (std::min<std::uint64_t>(elapsed, 100'001'000) + 999) / 1000;
    const auto index = us <= 1000 ? us : us <= 10000 ? 900 + (us + 9) / 10
                                                      : 1800 + (us + 99) / 100;
    ++bins[index];
}

std::uint64_t Session::Timing::percentile(unsigned p) const noexcept {
    const auto rank = (count * p + 99) / 100;
    std::uint64_t total = 0;
    for (std::size_t i = 0; i < bins.size() - 1; ++i) {
        total += bins[i];
        if (total >= rank) {
            const auto us = i <= 1000 ? i : i <= 1900 ? (i - 900) * 10 : (i - 1800) * 100;
            return us * 1000;
        }
    }
    return worst;
}

std::string Session::report() const {
    std::ostringstream out;
    out << (route_ == Route::usb ? "USB" : "Wireless silent probe")
        << " stop=" << name(reason()) << " bridge=" << m2::name(bridge_.fault())
        << "\nspan_ns=" << end_ - origin_ << " prefill=" << prefill_
        << " frames=" << smallest_ << ".." << largest_
        << "\nin=" << captured_ << " out=" << rendered_ << " priming=" << primed_
        << " protected=" << bridge_.protected_frames() << " limited=" << bridge_.limited();
    const auto timing = [&out](const Timing& t) {
        out << " n=" << t.count << " misses=" << t.misses
            << " ns p50/p95/p99<=" << t.percentile(50) << '/' << t.percentile(95)
            << '/' << t.percentile(99) << " max=" << t.worst;
    };
    out << "\nCallback";
    timing(callbacks_);
    out << "\nDSP";
    timing(blocks_);
    return out.str();
}

} // namespace m7
