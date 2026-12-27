#include "trace.hpp"

#include <algorithm>
#include <fstream>
#include <locale>
#include <stdexcept>
#include <string_view>
#include <utility>

namespace m2 {
namespace {

using Time = std::uint64_t;
constexpr Time ms = 1'000'000;
constexpr unsigned discontinuity = 1, silent = 2, timestamp_error = 4;

const char* direction_name(Side side) noexcept {
    return side == Side::duplex ? "duplex" : side == Side::capture ? "capture" : "render";
}

std::ofstream output(const std::filesystem::path& path) {
    std::ofstream file;
    file.exceptions(std::ios::failbit | std::ios::badbit);
    file.imbue(std::locale::classic());
    file.open(path);
    return file;
}

void timing(std::ostream& out, const char* key, std::vector<Time> samples, Time period) {
    std::sort(samples.begin(), samples.end());
    const auto count = samples.size();
    out << key << "_count=" << count << '\n'
        << key << "_deadline_misses="
        << (samples.end() - std::lower_bound(samples.begin(), samples.end(), period)) << '\n';
    if (count != 0) {
        // Nearest rank. Omit measurements for an empty trace.
        out << key << "_median_ns=" << samples[(count - 1) / 2] << '\n'
            << key << "_p95_ns=" << samples[(95 * count - 1) / 100] << '\n'
            << key << "_p99_ns=" << samples[(99 * count - 1) / 100] << '\n'
            << key << "_max_ns=" << samples.back() << '\n';
    }
}

} // namespace

Trace::Trace(Route route) : route_(route) {
    const auto valid_period = [](Time ns) { return ns >= ms && ns <= 1000 * ms; };
    if ((route.channels != 1 && route.channels != 2) ||
        (route.block != 48 && route.block != 96) || !route.seconds || route.seconds > 3600 ||
        !route.capture_buffer || route.capture_buffer > Bridge::max_packet ||
        !route.render_buffer || route.render_buffer > Bridge::max_packet ||
        !route.prefill || route.prefill > Bridge::capacity - Bridge::max_packet ||
        !valid_period(route.capture_period_ns) || !valid_period(route.render_period_ns)) {
        throw std::invalid_argument("unsupported trace configuration");
    }
    // Allow two seconds for priming and 12.5% extra wakes. At most 4,052,250
    // slots per direction even for the longest run at a 1 ms period.
    const Time budget = (route.seconds + 2) * 1125 * ms;
    const auto slots = [budget](Time period) {
        return static_cast<std::size_t>((budget + period - 1) / period);
    };
    events_.resize(slots(route.capture_period_ns) + slots(route.render_period_ns));
    blocks_.resize(slots(route.block / 48 * ms));
}

bool Trace::on_block(void* self, Time elapsed_ns) noexcept {
    if (!self) {
        return false;
    }
    auto& trace = *static_cast<Trace*>(self);
    if (trace.block_count_ == trace.blocks_.size()) {
        trace.exhausted_ = true;
        return false;
    }
    trace.blocks_[trace.block_count_++] = elapsed_ns;
    return true;
}

bool Trace::record(Event event) noexcept {
    if (event_count_ == events_.size()) {
        exhausted_ = true;
        return false;
    }
    events_[event_count_++] = event;
    return true;
}

bool Trace::save(const std::filesystem::path& directory, const char* mode, Time duration_ns,
                 const Bridge& bridge, bool cancelled) const {
    if (!mode || (std::string_view(mode) != "wasapi" && std::string_view(mode) != "simulation")) {
        return false;
    }
    std::error_code error;
    if (!std::filesystem::create_directory(directory, error)) {
        return false;
    }
    try {
        auto blocks = output(directory / "blocks.csv");
        blocks << "index,elapsed_ns\n";
        for (std::size_t i = 0; i < block_count_; ++i) {
            blocks << i << ',' << blocks_[i] << '\n';
        }
        blocks.close();

        std::vector<Time> capture, render;
        std::uint64_t captured = 0, requested = 0, silent_render = 0;
        unsigned peak = 0, queued = 0, silent_capture = 0, discontinuities = 0, startup = 0, errors = 0;
        std::uint64_t next_frame = 0, gaps = 0;
        bool position_valid = false;
        const char* fault_direction = nullptr;
        auto events = output(directory / "events.csv");
        events << "at_ns,direction,elapsed_ns,position,frames,padding,queued,flags,state,fault,error,control\n";
        for (std::size_t i = 0; i < event_count_; ++i) {
            const auto& e = events_[i];
            const char* direction = direction_name(e.side);
            events << e.at_ns << ',' << direction << ',' << e.elapsed_ns << ',' << e.position
                   << ',' << e.frames << ',' << e.padding << ',' << e.queued << ',' << e.flags
                   << ',' << name(e.state) << ',' << name(e.fault) << ',' << e.error
                   << ',' << e.control << '\n';
            if (!fault_direction && e.fault != Fault::none) {
                fault_direction = e.fault == Fault::timeout && stalled_
                                      ? direction_name(*stalled_) : direction;
            }
            if (e.control) {
                continue;
            }
            peak = std::max(peak, e.queued);
            queued = e.queued;
            if (e.side == Side::capture) {
                capture.push_back(e.elapsed_ns);
                discontinuities += (e.flags & discontinuity) || e.fault == Fault::discontinuity;
                errors += (e.flags & timestamp_error) != 0;
                silent_capture += (e.flags & silent) != 0;
                if (e.frames != 0) {
                    // Several packets can share one wake. Only gaps between
                    // events with valid positions can be quantified here.
                    const bool valid = !(e.flags & timestamp_error);
                    if (valid && position_valid && e.position > next_frame) {
                        gaps += e.position - next_frame;
                    }
                    position_valid = valid;
                    next_frame = e.position + e.frames;
                    startup += captured == 0 && valid && (e.flags & discontinuity) &&
                               e.fault == Fault::none;
                    captured += e.frames;
                }
            } else {
                render.push_back(e.elapsed_ns);
                requested += e.frames;
                if (e.flags & silent) {
                    silent_render += e.frames;
                }
            }
        }
        events.close();

        auto out = output(directory / "summary.txt");
        const auto fault = bridge.fault();
        if (!fault_direction) {
            fault_direction = fault == Fault::none ? "none" : "unknown";
        }
        // Account for partial input and queued output intentionally discarded
        // at a clean stop. A failed release does not prove delivery.
        const auto processed = bridge.blocks() * route_.block;
        const auto tail = captured % route_.block;
        const bool balanced = bridge.state() == State::muted && !exhausted_ && !cancelled &&
                              requested > silent_render && captured == processed + tail &&
                              processed == requested - silent_render + queued &&
                              block_count_ == bridge.blocks() &&
                              bridge.protected_frames() == requested - silent_render;
        out << "mode=" << mode << "\nrate_hz=48000\nchannels=" << route_.channels
            << "\nblock_frames=" << route_.block << "\nrequested_seconds=" << route_.seconds
            << "\nrunning_ns=" << duration_ns << "\ncapture_buffer_frames=" << route_.capture_buffer
            << "\nrender_buffer_frames=" << route_.render_buffer << "\nprefill_frames=" << route_.prefill
            << "\ncapture_period_ns=" << route_.capture_period_ns
            << "\nrender_period_ns=" << route_.render_period_ns
            << "\nblock_period_ns=" << route_.block / 48 * ms
            << "\ntrace_bytes=" << blocks_.size() * sizeof(Time) + events_.size() * sizeof(Event)
            << "\ntrace_exhausted=" << exhausted_ << "\ncancelled=" << cancelled
            << "\nstate=" << name(bridge.state())
            << "\nfault=" << name(fault) << "\nfault_direction=" << fault_direction
            << "\nlatched_faults=" << (fault != Fault::none)
            << "\nwatchdog_trips=" << (fault == Fault::timeout)
            << "\noverload_trips=" << (fault == Fault::overload)
            << "\nprotected_frames=" << bridge.protected_frames()
            << "\ncapture_frames=" << captured << "\nrender_requested_frames=" << requested
            << "\nframe_balance_ok=" << balanced << "\nlast_queue_frames=" << queued
            << "\ncapture_remainder_frames=" << tail
            << "\ncapture_silent_events=" << silent_capture << "\nrender_silent_frames=" << silent_render
            << "\ncapture_discontinuities=" << discontinuities << "\nstartup_discontinuities=" << startup
            << "\ncapture_timestamp_errors=" << errors << "\ncapture_gap_frames=" << gaps
            << "\ncapture_overruns=" << (fault == Fault::overrun || fault == Fault::overflow)
            << "\nrender_underruns=" << (fault == Fault::underrun) << "\nqueue_peak_frames=" << peak
            << "\nabi_calls=" << bridge.blocks() << "\nlimited_samples=" << bridge.limited() << '\n';
        timing(out, "capture", std::move(capture), route_.capture_period_ns);
        timing(out, "render", std::move(render), route_.render_period_ns);
        timing(out, "block", {blocks_.begin(), blocks_.begin() + block_count_}, route_.block / 48 * ms);
        out.close();
        return true;
    } catch (const std::ios_base::failure&) {
        return false;
    }
}

} // namespace m2
