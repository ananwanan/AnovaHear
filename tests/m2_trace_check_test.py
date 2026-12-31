"""Generated checks for offline M2 trace integrity and evidence classification."""

import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest


SCRIPT = Path(__file__).resolve().parents[1] / "scripts" / "m2_trace_check.py"
EVENT_HEADER = ("at_ns,direction,elapsed_ns,position,frames,padding,queued,flags,"
                "state,fault,error,control\n")


def fixture(count=3, mode="simulation", startup=False):
    """A generated 48-frame trace with one priming render and a final drain."""
    events = []
    durations = dict(block=[], capture=[], render=[])
    for index in range(count):
        block = (100, 200, 400)[index % 3]
        capture = (1000, 2000, 3000)[index % 3]
        render = (4000, 5000, 6000, 7000)[index % 4]
        durations["block"].append(block)
        durations["capture"].append(capture)
        durations["render"].append(render)
        capture_state = "priming" if index < 2 else "running"
        render_state = "priming" if not index else "running"
        events.append(f"{index * 1_000_000 + 100},capture,{capture},{index * 48},48,0,"
                      f"{48 if not index else 96},{int(startup and not index)},{capture_state},none,0,0\n")
        events.append(f"{index * 1_000_000 + 20_000},render,{render},{index * 48},48,48,48,"
                      f"{2 if not index else 0},{render_state},none,0,0\n")
    final_time = count * 1_000_000 + 20_000
    events.append(f"{final_time},render,7000,{count * 48},48,48,0,0,running,none,0,0\n")
    durations["render"].append(7000)
    values = dict(
        mode=mode, rate_hz=48000, channels=2, block_frames=48, requested_seconds=1800,
        running_ns=final_time + 7000 - (1_020_000 + 5000) + 3000,
        capture_buffer_frames=96, render_buffer_frames=96, prefill_frames=96,
        capture_period_ns=1_000_000, render_period_ns=1_000_000, block_period_ns=1_000_000,
        trace_bytes=1000, trace_exhausted=0, cancelled=0, state="muted", fault="none",
        fault_direction="none", latched_faults=0, watchdog_trips=0, overload_trips=0,
        protected_frames=count * 48, capture_frames=count * 48,
        render_requested_frames=(count + 1) * 48, frame_balance_ok=1, last_queue_frames=0,
        capture_remainder_frames=0, capture_silent_events=0, render_silent_frames=48,
        capture_discontinuities=int(startup), startup_discontinuities=int(startup),
        capture_timestamp_errors=0, capture_gap_frames=0, capture_overruns=0, render_underruns=0,
        queue_peak_frames=96, abi_calls=count, limited_samples=0,
    )
    for name, samples in durations.items():
        samples = sorted(samples)
        n = len(samples)
        values.update({name + "_count": n, name + "_deadline_misses": 0,
                       name + "_median_ns": samples[(n - 1) // 2],
                       name + "_p95_ns": samples[(95 * n - 1) // 100],
                       name + "_p99_ns": samples[(99 * n - 1) // 100],
                       name + "_max_ns": samples[-1]})
    return {
        "summary.txt": "".join(f"{key}={value}\n" for key, value in values.items()).encode(),
        "events.csv": (EVENT_HEADER + "".join(events)).encode(),
        "blocks.csv": ("index,elapsed_ns\n" + "".join(
            f"{i},{ns}\n" for i, ns in enumerate(durations["block"]))).encode(),
    }


class TraceCheck(unittest.TestCase):
    def run_cli(self, files, *, gate=False, exit_code=0, malformed=False):
        with tempfile.TemporaryDirectory(prefix="private-secret-trace-") as directory:
            for name, data in files.items():
                (Path(directory) / name).write_bytes(data)
            command = [sys.executable, "-B", str(SCRIPT), directory]
            if gate:
                command.append("--require-wasapi-stability")
            result = subprocess.run(command, text=True, capture_output=True, check=False)
        self.assertEqual(result.returncode, exit_code, result.stderr + result.stdout)
        self.assertNotIn(directory, result.stdout + result.stderr)
        self.assertNotIn("secret", result.stdout + result.stderr)
        self.assertNotIn("Traceback", result.stderr)
        if malformed:
            self.assertEqual(result.stdout, "")
            return
        report = json.loads(result.stdout)
        self.assertEqual(report["physical_acceptance"], "unverified")
        return report

    def test_generated_simulation_counts_percentiles_and_priming(self):
        report = self.run_cli(fixture())
        self.assertEqual(report["digital_baseline"], "pass")
        self.assertEqual(report["event_rows"], 7)
        self.assertEqual(report["block_rows"], 3)
        self.assertEqual(report["capture_frames"], 144)
        self.assertEqual(report["source_audio_duration_s"], 0.003)
        self.assertEqual(report["timing"]["block"], dict(
            count=3, deadline_misses=0, median_ns=200, p95_ns=400, p99_ns=400, max_ns=400))
        self.assertFalse(report["wasapi_stability_trace_eligible"])
        self.assertTrue(report["gate_pass"])

    def test_simulation_requested_seconds_never_qualifies_as_elapsed_stability(self):
        report = self.run_cli(fixture(), gate=True, exit_code=1)
        self.assertEqual(report["digital_baseline"], "pass")
        self.assertFalse(report["wasapi_stability_trace_eligible"])
        self.assertEqual(report["failures"], ["wasapi_30_minute_trace_required"])

    def test_clean_short_wasapi_requires_its_requested_duration(self):
        files = fixture(count=1002, mode="wasapi")
        files["summary.txt"] = files["summary.txt"].replace(b"requested_seconds=1800", b"requested_seconds=1")
        report = self.run_cli(files)
        self.assertEqual(report["digital_baseline"], "pass")
        self.assertFalse(report["wasapi_stability_trace_eligible"])
        self.run_cli(files, gate=True, exit_code=1)
        short = fixture(mode="wasapi")
        short["summary.txt"] = short["summary.txt"].replace(b"requested_seconds=1800", b"requested_seconds=1")
        report = self.run_cli(short, exit_code=1)
        self.assertIn("requested_wasapi_duration", report["failures"])

    def test_startup_discontinuity_is_reported_for_external_review(self):
        report = self.run_cli(fixture(startup=True))
        self.assertIn("startup_discontinuity", report["observations_to_review"])

    def test_summary_and_csv_must_agree(self):
        cases = [
            ("summary.txt", b"capture_frames=144", b"capture_frames=143", "capture_frames_matches_rows"),
            ("summary.txt", b"block_p95_ns=400", b"block_p95_ns=401", "block_timing_matches_rows"),
            ("summary.txt", b"protected_frames=144", b"protected_frames=143", "frame_balance"),
            ("events.csv", b"2000100,capture", b"0,capture", "event_time_order"),
            ("events.csv", b"1000100,capture,2000,48", b"1000100,capture,2000,47", "capture_position_sequence"),
            ("events.csv", b"1020000,render,5000,48", b"1020000,render,5000,47", "render_position_sequence"),
        ]
        for name, old, new, failure in cases:
            with self.subTest(failure=failure):
                files = fixture()
                self.assertIn(old, files[name])
                files[name] = files[name].replace(old, new)
                self.assertIn(failure, self.run_cli(files, exit_code=1)["failures"])
        files = fixture()
        files["summary.txt"] = b"".join(row for row in files["summary.txt"].splitlines(keepends=True)
                                         if not row.startswith((b"block_median_", b"block_p95_",
                                                                b"block_p99_", b"block_max_")))
        files["summary.txt"] = files["summary.txt"].replace(b"block_count=3", b"block_count=0")
        self.assertIn("block_timing_matches_rows", self.run_cli(files, exit_code=1)["failures"])

    def test_faults_clamps_cancellation_and_deadline_are_not_baseline_passes(self):
        for key in ("cancelled", "trace_exhausted", "latched_faults", "watchdog_trips",
                    "overload_trips", "capture_overruns", "render_underruns", "limited_samples"):
            with self.subTest(key=key):
                files = fixture()
                files["summary.txt"] = files["summary.txt"].replace(f"{key}=0\n".encode(), f"{key}=1\n".encode())
                self.assertIn(key, self.run_cli(files, exit_code=1)["failures"])
        files = fixture()
        files["blocks.csv"] = files["blocks.csv"].replace(b"2,400", b"2,1000000")
        self.assertIn("block_deadline", self.run_cli(files, exit_code=1)["failures"])
        files = fixture()
        files["events.csv"] = files["events.csv"].replace(b"running,none,0,0", b"fault,device,1,0", 1)
        self.assertIn("event_fault_or_state", self.run_cli(files, exit_code=1)["failures"])

    def test_inflated_running_duration_is_rejected(self):
        files = fixture()
        files["summary.txt"] = files["summary.txt"].replace(b"running_ns=2005000", b"running_ns=1800000000000")
        self.assertIn(b"running_ns=1800000000000", files["summary.txt"])
        self.assertIn("capture_stop_watchdog", self.run_cli(files, exit_code=1)["failures"])

    def test_sparse_forged_wasapi_duration_cannot_qualify_for_stability(self):
        files = fixture(mode="wasapi")
        rows = files["events.csv"].splitlines(keepends=True)
        for i in range(5, len(rows)):
            timestamp, rest = rows[i].split(b",", 1)
            rows[i] = str(int(timestamp) + 1_800_000_000_000).encode() + b"," + rest
        files["events.csv"] = b"".join(rows)
        files["summary.txt"] = files["summary.txt"].replace(b"running_ns=2005000", b"running_ns=1800002005000")
        report = self.run_cli(files, gate=True, exit_code=1)
        self.assertEqual(report["digital_baseline"], "fail")
        self.assertFalse(report["wasapi_stability_trace_eligible"])
        self.assertEqual(report["source_audio_duration_s"], 0.003)
        self.assertIn("capture_progress_watchdog", report["failures"])
        self.assertIn("render_progress_watchdog", report["failures"])

    def test_empty_wakes_do_not_refresh_directional_progress(self):
        files = fixture()
        # The last captured frames arrived at 2,000,100 ns. Empty capture
        # wakes continue, while the final render was at 3,020,000 ns.
        for timestamp in (40_000_000, 70_000_000, 102_000_100):
            files["events.csv"] += f"{timestamp},capture,1000,0,0,0,0,0,running,none,0,0\n".encode()
        files["summary.txt"] = (files["summary.txt"]
                                .replace(b"capture_count=3", b"capture_count=6")
                                .replace(b"capture_median_ns=2000", b"capture_median_ns=1000")
                                .replace(b"running_ns=2005000", b"running_ns=100979100"))
        report = self.run_cli(files, exit_code=1)
        self.assertIn("capture_progress_watchdog", report["failures"])
        self.assertNotIn("render_progress_watchdog", report["failures"])
        self.assertNotIn("capture_timing_matches_rows", report["failures"])
        self.assertNotIn("event_queue_matches_frames", report["failures"])

    def test_watchdog_is_checked_at_event_completion_before_progress_refresh(self):
        files = fixture()
        # The first capture starts before 100 ms but finishes exactly at it.
        files["events.csv"] = files["events.csv"].replace(
            b"100,capture,1000", b"99999000,capture,1000")
        report = self.run_cli(files, exit_code=1)
        self.assertIn("capture_progress_watchdog", report["failures"])
        self.assertIn("render_progress_watchdog", report["failures"])

    def test_priming_deadline_even_with_both_directions_advancing(self):
        for count, expired in ((40, False), (41, True)):
            files = fixture()
            rows = [EVENT_HEADER]
            # Progress every 50 ms, but fewer than 48 captured frames. The
            # generated priming route never accumulates a complete block.
            for i in range(count):
                rows.append(f"{i * 50_000_000 + 100},capture,1000,{i},1,0,0,0,priming,none,0,0\n")
                rows.append(f"{i * 50_000_000 + 20_000},render,1000,{i * 48},48,48,0,2,priming,none,0,0\n")
            files["events.csv"] = "".join(rows).encode()
            report = self.run_cli(files, exit_code=1)
            self.assertEqual("priming_deadline" in report["failures"], expired)
            self.assertNotIn("capture_progress_watchdog", report["failures"])
            self.assertNotIn("render_progress_watchdog", report["failures"])
            self.assertNotIn("event_queue_matches_frames", report["failures"])

    def test_event_queue_and_render_state_follow_clean_bridge_semantics(self):
        for old, new, reason in [
            (b"100,capture,1000,0,48,0,48,0,priming",
             b"100,capture,1000,0,48,0,0,0,priming", "event_queue_matches_frames"),
            (b"20000,render,4000,0,48,48,48,2,priming",
             b"20000,render,4000,0,48,48,48,2,running", "state_sequence"),
            (b"2000100,capture,3000,96,48,0,96,0,running",
             b"2000100,capture,3000,96,48,0,96,0,priming", "state_sequence"),
            (b"1020000,render,5000,48,48,48,48,0,running",
             b"1020000,render,5000,48,48,48,48,2,running", "render_silence_state"),
        ]:
            with self.subTest(reason=reason):
                files = fixture()
                self.assertIn(old, files["events.csv"])
                files["events.csv"] = files["events.csv"].replace(old, new)
                self.assertIn(reason, self.run_cli(files, exit_code=1)["failures"])

    def test_input_remainder_is_carried_between_capture_events(self):
        files = fixture()
        files["events.csv"] = (files["events.csv"]
                               .replace(b"100,capture,1000,0,48,0,48,0,priming",
                                        b"100,capture,1000,0,47,0,0,0,priming")
                               .replace(b"20000,render,4000,0,48,48,48,2,priming",
                                        b"20000,render,4000,0,48,48,0,2,priming")
                               .replace(b"1000100,capture,2000,48,48,0,96,0,priming",
                                        b"1000100,capture,2000,47,49,0,96,0,priming"))
        self.run_cli(files)

    def test_missing_truncated_duplicate_or_unsupported_files(self):
        for name in ("summary.txt", "events.csv", "blocks.csv"):
            for operation in ("missing", "no_final_newline", "empty"):
                with self.subTest(name=name, operation=operation):
                    files = fixture()
                    if operation == "missing":
                        del files[name]
                    elif operation == "no_final_newline":
                        files[name] = files[name][:-1]
                    else:
                        files[name] = b""
                    self.run_cli(files, exit_code=1, malformed=True)
        for name, old, new in [
            ("summary.txt", b"mode=simulation\n", b"mode=simulation\nmode=simulation\n"),
            ("summary.txt", b"rate_hz=48000", b"rate_hz=18446744073709551616"),
            ("summary.txt", b"mode=simulation", b"mode=secret"),
            ("summary.txt", b"cancelled=0\n", b""),
            ("blocks.csv", b"1,200\n", b""),
            ("events.csv", b",priming,none,", b",secret,none,"),
        ]:
            files = fixture()
            files[name] = files[name].replace(old, new)
            self.run_cli(files, exit_code=1, malformed=True)

    def test_missing_last_rows_and_extra_rows_fail_counter_checks(self):
        for name in ("events.csv", "blocks.csv"):
            files = fixture()
            files[name] = files[name][:files[name].rfind(b"\n", 0, -1) + 1]
            self.run_cli(files, exit_code=1)
        files = fixture()
        files["blocks.csv"] += b"3,100\n"
        self.run_cli(files, exit_code=1)


if __name__ == "__main__":
    unittest.main()
