"""Device-free checks using the real Release lab and generated PCM16 probes."""

import json
from pathlib import Path
import struct
import subprocess
import sys
import tempfile
import unittest


ROOT = Path(__file__).resolve().parents[1]
SCRIPT = ROOT / "scripts" / "m75_delay.py"
LAB = ROOT / "target" / "release" / (
    "anovahear-lab.exe" if sys.platform == "win32" else "anovahear-lab"
)


class Delay(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.folder = Path(folder.name)
        self.paths = {name: self.capture(name, lag) for name, lag in [
            ("split-before", 3), ("bypass", 243), ("unity", 275), ("split-after", 3)
        ]}

    def capture(self, name, lag):
        path = self.folder / f"private-{name}.wav"
        subprocess.run([LAB, "synthetic", path, str(lag), "2"], check=True)
        return path

    def run_cli(self, block=48, *, reject=False, **paths):
        args = [sys.executable, "-B", SCRIPT, "--source", "synthetic",
                "--block-frames", str(block)]
        for name, path in (self.paths | paths).items():
            args.extend(["--" + name, path])
        proc = subprocess.run(args, capture_output=True, text=True)
        for token in ("private-", "secret", "Traceback"):
            self.assertNotIn(token, proc.stdout + proc.stderr)
        if reject:
            self.assertNotEqual(proc.returncode, 0)
            self.assertEqual(proc.stdout, "")
            return
        self.assertEqual(proc.returncode, 0, proc.stderr)
        return json.loads(proc.stdout)

    def test_skew_and_delay_targets(self):
        for block, lag in [(48, 240), (96, 480)]:
            a = self.capture("a" + str(block), lag + 3)
            b = self.capture("b" + str(block), lag + 35)
            result = self.run_cli(block, bypass=a, unity=b)
            self.assertEqual(result["block_frames"], block)
            self.assertEqual(result["declared_source"], "synthetic")
            self.assertEqual(result["unity_minus_bypass_frames"], [32] * 5)
            self.assertAlmostEqual(result["median_delta_ms"], 32 / 48)
            for mode, frames in (("bypass", lag), ("unity", lag + 32)):
                run = result[mode]
                self.assertEqual(run["calibration_frames"], 3)
                self.assertEqual(run["rate_hz"], 48000)
                self.assertEqual(run["probe_seed"], 0x41484D32)
                self.assertEqual([t["corrected_delay_frames"] for t in run["trials"]],
                                 [frames] * 5)
                self.assertAlmostEqual(run["worst_ms"], frames / 48)
                for target in (5, 10):
                    self.assertAlmostEqual(run[f"excess_over_{target}_ms"],
                                           max(0, frames / 48 - target))

    def test_keep_per_burst_variation(self):
        path = self.paths["unity"]
        data = bytearray(path.read_bytes())
        late = self.capture("late", 291).read_bytes()
        # Keep the first four slots, replace only the final 12,000 stereo frames.
        data[-48000:] = late[-48000:]
        path.write_bytes(data)
        result = self.run_cli()
        self.assertEqual(result["unity_minus_bypass_frames"], [32] * 4 + [48])
        self.assertAlmostEqual(result["median_delta_ms"], 32 / 48)
        self.assertEqual(result["unity"]["range_frames"], 16)
        self.assertEqual(result["unity"]["last_minus_first_frames"], 16)
        self.assertEqual(result["unity"]["worst_ms"], 6)

    def test_signed_skew(self):
        for key in ("split-before", "split-after"):
            path = self.paths[key]
            data = bytearray(path.read_bytes())
            # Swap the recorder inputs in both 60,000-frame split fixtures.
            for offset in range(len(data) - 60000 * 4, len(data), 4):
                left, right = struct.unpack_from("<hh", data, offset)
                struct.pack_into("<hh", data, offset, right, left)
            path.write_bytes(data)
        result = self.run_cli()
        self.assertEqual(result["split_before"]["calibration_frames"], -3)
        self.assertEqual(result["bypass"]["worst_ms"], 246 / 48)
        self.assertEqual(result["unity"]["worst_ms"], 278 / 48)

    def test_reject_calibration_change_or_mismatched_drive(self):
        self.run_cli(reject=True, **{"split-after": self.capture("drift", 4)})
        self.run_cli(reject=True, bypass=self.capture("negative", 2))
        path = self.paths["unity"]
        data = bytearray(path.read_bytes())
        # Halve the reference on the last burst only.
        for offset in range(len(data) - 48000, len(data), 4):
            value, = struct.unpack_from("<h", data, offset)
            struct.pack_into("<h", data, offset, value // 2)
        path.write_bytes(data)
        self.run_cli(reject=True)

    def test_reject_unusable_capture_or_settings(self):
        self.run_cli(64, reject=True)
        self.run_cli(reject=True, unexpected=self.folder / "private-extra.wav")
        self.run_cli(reject=True, unity=self.paths["bypass"])
        self.run_cli(reject=True, bypass=self.folder / "private-missing.wav")
        path = self.paths["unity"]
        good = path.read_bytes()
        for data in (b"secret", good[:-1], good[:-2] + b"\xff\x7f",
                     good[:-48000] + bytes(48000)):
            path.write_bytes(data)
            self.run_cli(reject=True)


if __name__ == "__main__":
    unittest.main()
