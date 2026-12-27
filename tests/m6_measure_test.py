"""Device-free checks of the M6 load-monitor analyzer."""

import json
import math
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest


SCRIPT = Path(__file__).resolve().parents[1] / "scripts" / "m6_measure.py"
SHORT = b"frame,code\n0,1\n1,0\n2,-1\n"


class Measure(unittest.TestCase):
    def run_cli(self, data, *, reject=False, **settings):
        options = dict(rate_hz=48000, frames=3, bits=16, volts_per_code=0.25,
                       load_ohm=8, event_frame=1, settled_frame=2)
        options.update(settings)
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "private-monitor.csv"
            if data is not None:
                path.write_bytes(data)
            command = [sys.executable, "-B", SCRIPT, path]
            for key, value in options.items():
                command.extend(["--" + key.replace("_", "-"), str(value)])
            result = subprocess.run(command, text=True, capture_output=True, check=False)
        self.assertNotIn(path.name, result.stdout + result.stderr)
        self.assertNotIn("Traceback", result.stderr)
        if reject:
            self.assertNotEqual(result.returncode, 0)
            self.assertEqual(result.stdout, "")
            self.assertNotIn("secret", result.stderr)
            return
        self.assertEqual(result.returncode, 0, result.stderr)
        return json.loads(result.stdout)

    def test_calibrated_intervals(self):
        codes = [3, -4] * 2400 + [0] * 47 + [-8] + [1, -1] * 2400
        rows = "".join(f"{i},{x}\r\n" for i, x in enumerate(codes))
        result = self.run_cli(b"frame,code\r\n" + rows.encode(), frames=len(codes),
                              event_frame=4800, settled_frame=4848, residual_v=0.25)
        self.assertEqual(result["mute"], dict(residual_v=0.25, settled_within_limit=True,
                                              quiet_after_frames=48))
        for name, count, peak, at, rms in [
            ("before", 4800, 1, 1, math.sqrt(12.5) / 4),
            ("transition", 48, 2, 4847, 2 / math.sqrt(48)),
            ("settled", 4800, 0.25, 4848, 0.25),
            ("capture", 9648, 2, 4847, math.sqrt((3750 + 4 + 300) / 9648)),
        ]:
            window = result[name]
            self.assertEqual(window["frames"], count)
            self.assertEqual(window["duration_s"], count / 48000)
            self.assertEqual(window["peak_v"], peak)
            self.assertEqual(window["peak_frame"], at)
            self.assertTrue(math.isclose(window["rms_v"], rms, rel_tol=1e-12))
            self.assertTrue(math.isclose(window["mean_power_w"], rms * rms / 8, rel_tol=1e-12))

    def test_zero_and_dc(self):
        result = self.run_cli(SHORT, volts_per_code=2, load_ohm=4, rate_hz=96000)
        self.assertNotIn("mute", result)
        self.assertEqual(result["settled"]["duration_s"], 1 / 96000)
        self.assertEqual(result["settled"]["mean_power_w"], 1)
        for key in ("rms_v", "peak_v", "mean_power_w"):
            self.assertEqual(result["transition"][key], 0)

    def test_mute_detects_restart_spikes_and_requires_drive(self):
        for tail, offset, within in [(b"2,0\n3,0\n", 0, True),
                                     (b"2,-1\n3,0\n", 2, False),
                                     (b"2,0\n3,1\n", None, False)]:
            result = self.run_cli(SHORT[:-5] + tail, frames=4, residual_v=0)
            self.assertEqual(result["mute"]["quiet_after_frames"], offset)
            self.assertEqual(result["mute"]["settled_within_limit"], within)
        for threshold in [-1, "nan", "inf", 0.25]:
            self.run_cli(SHORT, residual_v=threshold, reject=True)

    def test_reject_bad_capture(self):
        for data in [None, b"", SHORT[1:], SHORT[:-1], SHORT[:-5], SHORT + b"3,0\n",
                     SHORT.replace(b"1,0", b"0,0"), SHORT.replace(b"1,0", b"3,0"),
                     SHORT.replace(b"1,0", b"1,0,0"), SHORT.replace(b"1,0", b"1," + b"0" * 70)]:
            with self.subTest(data=data):
                self.run_cli(data, reject=True)
        for code in (b"-32768", b"32767", b"65536", b"nan", b"inf", b"0.1", b"secret"):
            with self.subTest(code=code):
                self.run_cli(SHORT.replace(b"2,-1", b"2," + code), reject=True)
        self.run_cli(SHORT.replace(b"2,-1", b"2,127"), bits=8, reject=True)

    def test_reject_bad_settings(self):
        for setting in [dict(rate_hz=0), dict(frames=4), dict(bits=1), dict(bits=33),
                        dict(event_frame=0), dict(event_frame=2), dict(settled_frame=3),
                        dict(load_ohm=0), dict(load_ohm=-1), dict(load_ohm="inf"),
                        dict(volts_per_code="nan"), dict(volts_per_code=0),
                        dict(volts_per_code=1e-250), dict(volts_per_code=1e300)]:
            with self.subTest(setting=setting):
                self.run_cli(SHORT, reject=True, **setting)


if __name__ == "__main__":
    unittest.main()
