#include "duplex.hpp"

#include <algorithm>
#include <cerrno>
#include <chrono>
#include <sstream>

namespace m75 {

using m2::Fault;

std::uint64_t now_ns() noexcept {
    using namespace std::chrono;
    return static_cast<std::uint64_t>(
        duration_cast<nanoseconds>(steady_clock::now().time_since_epoch()).count());
}

bool supported(Route route) noexcept {
    const auto valid = [](Format f) {
        return f.rate == 48000 && (f.channels == 1 || f.channels == 2) &&
               f.period >= 48 && f.period <= 1024 &&
               f.buffer >= 3 * f.period && f.buffer <= 8192;
    };
    return valid(route.capture) && valid(route.playback) &&
           route.capture.channels == route.playback.channels;
}

Duplex::Duplex(Device& device, Route route, unsigned block, m2::Mode mode,
               Cancel cancel, m2::Bridge::Clock clock) noexcept
    : device_(device), route_(route), block_(block), mode_(mode), cancel_(cancel), clock_(clock),
      bridge_(route.capture.channels, block, route.playback.period, this, observe, clock, mode) {}

Duplex::~Duplex() noexcept {
    stop();
}

bool Duplex::observe(void* self, std::uint64_t elapsed) noexcept {
    auto& session = *static_cast<Duplex*>(self);
    session.blocks_.add(elapsed, session.block_ * 1'000'000ULL / 48);
    return true;
}

bool Duplex::arm(bool isolated, bool verified) noexcept {
    if (stopped_) {
        return false;
    }
    if (armed_ || !isolated || !verified || !supported(route_) || !clock_ ||
        !cancel_ || cancel_() || !bridge_.arm()) {
        return fail(Fault::config, "setup");
    }
    armed_ = true;
    origin_ = last_in_ = last_out_ = clock_();
    pending_ = route_.playback.period; // Exactly one initialized silence packet.
    return device_.start() || fail(Fault::device, "start");
}

bool Duplex::stop() noexcept {
    if (!stopped_) {
        stopped_ = true;
        bridge_.mute(Fault::none);
        pending_ = 0;
        end_ = armed_ ? clock_() : 0;
        dropped_ = device_.drop();
        output_.fill(0);
        input_.fill(0);
        scratch_.fill(0);
    }
    return dropped_ && fault() == Fault::none;
}

bool Duplex::fail(Fault reason, const char* side, int error) noexcept {
    side_ = side;
    error_ = error;
    bridge_.mute(reason);
    stop();
    return false;
}

bool Duplex::check(std::uint64_t now) noexcept {
    if (cancel_()) {
        return fail(Fault::none, "operator");
    }
    const bool in = now - last_in_ >= 100'000'000;
    const bool out = now - last_out_ >= 100'000'000;
    if (in || out) {
        return fail(Fault::timeout, in && out ? "duplex" : in ? "capture" : "playback");
    }
    if (!running_ && now - origin_ >= 2'000'000'000) {
        return fail(Fault::timeout, "priming");
    }
    return true;
}

bool Duplex::capture(unsigned frames) noexcept {
    captured_ += frames;
    short_in_ += frames < route_.capture.period;
    for (unsigned i = 0; i < frames * route_.capture.channels; ++i) {
        scratch_[i] = static_cast<float>(input_[i]) / 32768.0f;
    }
    return bridge_.capture(scratch_.data(), frames, false);
}

bool Duplex::stage() noexcept {
    const auto frames = route_.playback.period;
    if (pending_ || bridge_.queued() < frames) {
        return true;
    }
    if (!bridge_.render(scratch_.data(), frames)) {
        return false;
    }
    // The final guard guarantees finite +/-0.125 FS. Round half away from
    // zero without adding dither or gain. No unchecked float-to-int casts.
    for (unsigned i = 0; i < frames * route_.playback.channels; ++i) {
        const float code = scratch_[i] * 32768.0f;
        output_[i] = static_cast<std::int16_t>(code + (code < 0 ? -0.5f : 0.5f));
    }
    pending_ = frames;
    return true;
}

bool Duplex::service() noexcept {
    if (!armed_ || stopped_) {
        return false;
    }
    const auto start = clock_();
    if (!check(start)) {
        return false;
    }
    const auto in = route_.capture.period;
    const auto out = route_.playback.period;
    const auto budget = std::min(in, out) * 1'000'000'000ULL / 48000;
    const auto failure = [&](Fault reason, const char* side, int error = 0) {
        services_.add(clock_() - start, budget);
        return fail(reason, side, error);
    };
    const int read = device_.read(input_.data(), in);
    if (read < 0) {
        return failure(read == -EPIPE ? Fault::overrun : Fault::device, "capture", read);
    }
    if (static_cast<unsigned>(read) > in) {
        return failure(Fault::invalid, "capture");
    }
    if ((read && !capture(static_cast<unsigned>(read))) || !stage()) {
        return failure(fault(), "processing");
    }
    int written = 0;
    if (pending_) {
        const auto before = clock_();
        if (before - start >= budget) {
            services_.add(before - start, budget);
            return fail(Fault::deadline, "service");
        }
        if (!check(before)) {
            services_.add(before - start, budget);
            return false;
        }
        const auto offset = (out - pending_) * route_.playback.channels;
        written = device_.write(output_.data() + offset, pending_);
        if (written < 0) {
            return failure(written == -EPIPE ? Fault::underrun : Fault::device, "playback", written);
        }
        if (static_cast<unsigned>(written) > pending_) {
            return failure(Fault::invalid, "playback");
        }
        if (written) {
            short_out_ += static_cast<unsigned>(written) < pending_;
            submitted_ += written;
            pending_ -= static_cast<unsigned>(written);
        }
    }
    const auto end = clock_();
    services_.add(end - start, budget);
    if (end - start >= budget) {
        return fail(Fault::deadline, "service");
    }
    if (!check(end)) {
        return false;
    }
    if (read) {
        last_in_ = end;
    }
    if (written) {
        last_out_ = end;
        if (!running_ && submitted_ >= 2 * out) {
            running_ = true;
            live_ = end;
        }
    }
    if (!read && !written) {
        const int status = device_.wait(pending_ != 0);
        if (status < 0) {
            return status == -EPIPE ? fail(Fault::underrun, "playback", status)
                                    : fail(Fault::device, "poll", status);
        }
        return check(clock_());
    }
    return true;
}

std::uint64_t Duplex::running_ns() const noexcept {
    // Wall time spent stalled after the last release must never complete a run.
    return running_ ? last_out_ - live_ : 0;
}

std::string Duplex::report() const {
    std::ostringstream out;
    const auto priming = std::min<std::uint64_t>(route_.playback.period, submitted_);
    out << "mode=" << (mode_ == m2::Mode::unity ? "unity" : "bypass")
        << " block=" << block_ << " fault=" << m2::name(fault())
        << " side=" << side_ << " error=" << error_ << " drop_ok=" << dropped_
        << "\nspan_ns=" << end_ - origin_ << " running_ns=" << running_ns()
        << " session_bytes=" << sizeof(Duplex)
        << "\nin=" << captured_ << " out=" << submitted_ << " priming=" << priming
        << " unsubmitted_input=" << captured_ - (submitted_ - priming)
        << " protected=" << bridge_.protected_frames() << " limited=" << bridge_.limited()
        << "\nshort_reads=" << short_in_ << " short_writes=" << short_out_
        << " capture_overruns=" << (fault() == Fault::overrun)
        << " playback_underruns=" << (fault() == Fault::underrun)
        << " fifo_overflows=" << (fault() == Fault::overflow);
    const auto timing = [&out](const m2::Timing& t) {
        out << " n=" << t.count << " misses=" << t.misses
            << " ns p50/p95/p99<=" << t.percentile(50) << '/' << t.percentile(95)
            << '/' << t.percentile(99) << " max=" << t.worst;
    };
    out << "\nService";
    timing(services_);
    out << "\nDSP";
    timing(blocks_);
    return out.str();
}

} // namespace m75
