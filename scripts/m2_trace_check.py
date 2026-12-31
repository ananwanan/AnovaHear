"""Check a local M2 trace offline; never certify a physical route or load."""

import argparse
from collections import Counter
import json
from pathlib import Path
import re


UINT64 = (1 << 64) - 1
STABILITY_NS = 1_800_000_000_000
WATCHDOG_NS = 100_000_000
PRIMING_NS = 2_000_000_000
STATES = {"muted", "priming", "running", "fault"}
FAULTS = {"none", "config", "invalid", "dsp", "overflow", "overrun", "underrun",
          "discontinuity", "deadline", "device", "timeout", "trace", "protection", "overload"}
BASE_NUMBERS = """rate_hz channels block_frames requested_seconds running_ns
capture_buffer_frames render_buffer_frames prefill_frames capture_period_ns
render_period_ns block_period_ns trace_bytes trace_exhausted cancelled latched_faults
watchdog_trips overload_trips protected_frames capture_frames render_requested_frames
frame_balance_ok last_queue_frames capture_remainder_frames capture_silent_events
render_silent_frames capture_discontinuities startup_discontinuities capture_timestamp_errors
capture_gap_frames capture_overruns render_underruns queue_peak_frames abi_calls limited_samples""".split()
TEXT_FIELDS = {"mode": {"simulation", "wasapi"}, "state": STATES, "fault": FAULTS,
               "fault_direction": {"none", "unknown", "capture", "render", "duplex"}}
EVENT_HEADER = ("at_ns,direction,elapsed_ns,position,frames,padding,queued,flags,"
                "state,fault,error,control")


def number(value):
    if not re.fullmatch(r"(?:0|[1-9][0-9]{0,19})", value):
        raise ValueError
    result = int(value)
    if result > UINT64:
        raise ValueError
    return result


def lines(path):
    # A final newline is part of the format. A truncated integer must not be
    # accepted as a smaller valid counter or duration. Never echo file data.
    with path.open("rb") as source:
        while row := source.readline(1024):
            if not row.endswith(b"\n"):
                raise ValueError
            yield row.removesuffix(b"\n").removesuffix(b"\r").decode("ascii")


def summary(path):
    result = {}
    for row in lines(path):
        key, value = row.split("=")
        if key in result:
            raise ValueError
        if key in TEXT_FIELDS:
            if value not in TEXT_FIELDS[key]:
                raise ValueError
            result[key] = value
        else:
            result[key] = number(value)
    expected = set(BASE_NUMBERS) | TEXT_FIELDS.keys()
    for name in ("capture", "render", "block"):
        expected.update((name + "_count", name + "_deadline_misses"))
        if result.get(name + "_count", 0):
            expected.update(name + "_" + suffix for suffix in
                            ("median_ns", "p95_ns", "p99_ns", "max_ns"))
    if result.keys() != expected:
        raise ValueError
    return result


def timing(histogram, period):
    count = sum(histogram.values())
    result = dict(count=count, deadline_misses=sum(n for ns, n in histogram.items() if ns >= period))
    if count:
        ranks = {"median_ns": (count - 1) // 2, "p95_ns": (95 * count - 1) // 100,
                 "p99_ns": (99 * count - 1) // 100}
        seen = 0
        for ns, n in sorted(histogram.items()):
            for key, rank in ranks.items():
                if seen <= rank < seen + n:
                    result[key] = ns
            seen += n
        result["max_ns"] = max(histogram)
    return result


def check(directory, require_stability=False):
    s = summary(directory / "summary.txt")
    failures = set()

    def require(condition, name):
        if not condition:
            failures.add(name)

    require(s["rate_hz"] == 48000 and s["channels"] in (1, 2)
            and s["block_frames"] in (48, 96) and 1 <= s["requested_seconds"] <= 3600
            and 1 <= s["capture_buffer_frames"] <= 4096
            and 1 <= s["render_buffer_frames"] <= 4096
            and 1 <= s["prefill_frames"] <= 12288
            and 1_000_000 <= s["capture_period_ns"] < 100_000_000
            and 1_000_000 <= s["render_period_ns"] < 100_000_000
            and s["block_period_ns"] == s["block_frames"] * 1_000_000 // 48,
            "route_configuration")
    histograms = {name: Counter() for name in ("capture", "render", "block")}
    block_rows = lines(directory / "blocks.csv")
    if next(block_rows, None) != "index,elapsed_ns":
        raise ValueError
    block_count = 0
    for row in block_rows:
        index, elapsed = map(number, row.split(","))
        if index != block_count:
            raise ValueError
        histograms["block"][elapsed] += 1
        block_count += 1
    require(block_count == s["abi_calls"], "abi_call_count")

    totals = Counter()
    last_end = 0
    next_capture = None
    first_running_at = first_running_end = None
    progress = {"capture": 0, "render": 0}
    model_state, model_queue, model_remainder = "priming", 0, 0
    queued = 0
    event_rows = lines(directory / "events.csv")
    if next(event_rows, None) != EVENT_HEADER:
        raise ValueError
    for row in event_rows:
        fields = row.split(",")
        if len(fields) != 12:
            raise ValueError
        at, side, elapsed, position, frames, padding, queue, flags, state, fault, error, control = fields
        at, elapsed, position, frames, padding, queue, flags, error, control = map(
            number, (at, elapsed, position, frames, padding, queue, flags, error, control))
        if (side not in {"capture", "render", "duplex"} or state not in STATES
                or fault not in FAULTS or control not in (0, 1) or flags > 7 or error > 0xffffffff
                or (side == "duplex" and not control) or queue > 16384):
            raise ValueError
        totals["event_rows"] += 1
        require(at >= last_end, "event_time_order")
        last_end = at + elapsed
        require(not error and fault == "none" and state in {"priming", "running"},
                "event_fault_or_state")
        if control:
            require(not any((elapsed, position, frames, padding, flags)), "control_record")
            require(False, "control_event_present")
            continue
        # Session checks both directional deadlines before servicing and
        # again at completion, then renews only the side with actual frames.
        # Zero-frame wakes do not demonstrate capture or render progress.
        for direction, last_progress in progress.items():
            require(at - last_progress < WATCHDOG_NS and last_end - last_progress < WATCHDOG_NS,
                    direction + "_progress_watchdog")
        require(model_state != "priming" or at < PRIMING_NS, "priming_deadline")
        if side == "capture":
            if s["block_frames"] in (48, 96):
                blocks, model_remainder = divmod(model_remainder + frames, s["block_frames"])
                model_queue += blocks * s["block_frames"]
            require(model_queue <= 16384, "queue_capacity")
        elif frames:
            priming = model_state == "priming" and (
                model_queue < s["prefill_frames"] or model_queue < frames)
            require(flags == (2 if priming else 0), "render_silence_state")
            if not priming:
                require(model_queue >= frames, "render_queue_available")
                model_queue -= frames
                model_state = "running"
                if first_running_at is None:
                    first_running_at, first_running_end = at, last_end
        else:
            require(flags == 0, "empty_render_flags")
        require(queue == model_queue, "event_queue_matches_frames")
        require(state == model_state, "state_sequence")
        # A first running release occurs inside its event. Its exact release
        # timestamp is not exported; before it, every observable priming
        # event must still finish inside the two-second startup deadline.
        require(model_state != "priming" or last_end < PRIMING_NS, "priming_deadline")
        if frames:
            progress[side] = at
        require(frames <= s[side + "_buffer_frames"], "packet_capacity")
        histograms[side][elapsed] += 1
        totals["queue_peak_frames"] = max(totals["queue_peak_frames"], queue)
        queued = queue
        if side == "capture":
            totals["capture_discontinuities"] += bool(flags & 1 or fault == "discontinuity")
            totals["capture_timestamp_errors"] += bool(flags & 4)
            totals["capture_silent_events"] += bool(flags & 2)
            if frames:
                valid = not flags & 4
                if valid and next_capture is not None:
                    require(position == next_capture, "capture_position_sequence")
                    totals["capture_gap_frames"] += max(0, position - next_capture)
                next_capture = position + frames if valid else None
                totals["startup_discontinuities"] += bool(
                    not totals["capture_frames"] and valid and flags & 1 and fault == "none")
                totals["capture_frames"] += frames
        else:
            require(position == totals["render_requested_frames"], "render_position_sequence")
            require(padding <= s["render_buffer_frames"]
                    and frames == s["render_buffer_frames"] - padding, "render_padding")
            require(flags in (0, 2), "render_flags")
            totals["render_requested_frames"] += frames
            if flags & 2:
                totals["render_silent_frames"] += frames
                require(first_running_at is None, "silence_after_running")
    for name in ("capture_frames", "render_requested_frames", "render_silent_frames",
                 "capture_discontinuities", "startup_discontinuities", "capture_timestamp_errors",
                 "capture_silent_events", "capture_gap_frames", "queue_peak_frames"):
        require(s[name] == totals[name], name + "_matches_rows")
    distributions = {}
    for name, histogram in histograms.items():
        distributions[name] = timing(histogram, s[name + "_period_ns"])
        for key, value in distributions[name].items():
            require(s.get(name + "_" + key) == value, name + "_timing_matches_rows")
        require(distributions[name]["count"] > 0, name + "_trace_not_empty")
        require(distributions[name]["deadline_misses"] == 0, name + "_deadline")

    # Recompute clean-stop accounting instead of trusting frame_balance_ok.
    processed = block_count * s["block_frames"]
    nonsilent = totals["render_requested_frames"] - totals["render_silent_frames"]
    remainder = totals["capture_frames"] % s["block_frames"] if s["block_frames"] else -1
    require(nonsilent > 0 and processed + remainder == totals["capture_frames"]
            and processed == nonsilent + queued and s["protected_frames"] == nonsilent
            and s["last_queue_frames"] == queued and s["capture_remainder_frames"] == remainder
            and s["frame_balance_ok"] == 1, "frame_balance")
    require(s["state"] == "muted" and s["fault"] == "none" and s["fault_direction"] == "none",
            "clean_stop")
    for key in ("cancelled", "trace_exhausted", "latched_faults", "watchdog_trips", "overload_trips",
                "capture_timestamp_errors", "capture_gap_frames", "capture_overruns",
                "render_underruns", "limited_samples"):
        require(s[key] == 0, key)
    require(s["capture_discontinuities"] == s["startup_discontinuities"] <= 1,
            "post_startup_discontinuity")
    span = 0
    if first_running_at is not None:
        span = max(0, last_end - first_running_end)
        require(span <= s["running_ns"], "running_duration_matches_events")
        # Running start is inside the first non-silent event. Bound stop by
        # its latest possible timestamp; the trace must demonstrate both
        # directional watchdog margins through the untraced stop interval.
        latest_stop = first_running_end + s["running_ns"]
        for direction, last_progress in progress.items():
            require(latest_stop - last_progress < WATCHDOG_NS, direction + "_stop_watchdog")
    else:
        require(False, "running_render_present")
    if s["mode"] == "wasapi":
        require(s["running_ns"] >= s["requested_seconds"] * 1_000_000_000,
                "requested_wasapi_duration")
    digital_pass = not failures
    stability = (digital_pass and s["mode"] == "wasapi" and s["running_ns"] >= STABILITY_NS)
    if require_stability:
        require(stability, "wasapi_30_minute_trace_required")
    return dict(
        schema_version=1, mode=s["mode"], block_frames=s["block_frames"],
        digital_baseline="pass" if digital_pass else "fail",
        requested_gate="wasapi_30_minute_trace" if require_stability else "digital_baseline",
        gate_pass=not failures, failures=sorted(failures),
        wasapi_stability_trace_eligible=stability, physical_acceptance="unverified",
        running_ns=s["running_ns"], observed_running_span_ns=span,
        source_audio_duration_s=totals["capture_frames"] / 48000,
        capture_frames=totals["capture_frames"], event_rows=totals["event_rows"],
        block_rows=block_count, timing=distributions,
        observations_to_review=[
            "startup_discontinuity" if s["startup_discontinuities"] else "no_startup_discontinuity",
            "source_and_return_on_independent_instruments",
            "independent_limit_mute_watchdog_and_load",
            "wired_delay_drift_and_resource_use",
        ],
    )


def main():
    parser = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    parser.add_argument("directory", type=Path)
    parser.add_argument("--require-wasapi-stability", action="store_true",
                        help="Also require a clean WASAPI trace lasting at least 1,800 seconds")
    args = parser.parse_args()
    try:
        result = check(args.directory, args.require_wasapi_stability)
    except (OSError, ValueError, UnicodeError, ArithmeticError):
        parser.exit(1, "Trace is missing, malformed, truncated or uses an unsupported schema.\n")
    print(json.dumps(result, allow_nan=False))
    return 0 if result["gate_pass"] else 1


if __name__ == "__main__":
    raise SystemExit(main())
