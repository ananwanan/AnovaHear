"""Device-free checks of the M7 external meter comparison."""

import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest


SCRIPT = Path(__file__).resolve().parents[1] / "scripts" / "m7_power.py"
HEADER = b"t_us,voltage_uv,current_ua\n"
IDLE = HEADER + b"0,4000000,250000\n500000,4000000,250000\n1000000,4000000,250000\n"
ACTIVE = HEADER + b"0,5000000,200000\n500000,4000000,750000\n1000000,3000000,500000\n"


class Power(unittest.TestCase):
    def compare(self, a, b, period=500000, samples=3, *, reject=False):
        with tempfile.TemporaryDirectory() as directory:
            paths = [Path(directory) / f"private-{i}.csv" for i in range(2)]
            for data, path in zip((a, b), paths):
                if data is not None:
                    path.write_bytes(data)
            result = subprocess.run([sys.executable, "-B", SCRIPT, *paths,
                                     "--period-us", str(period), "--samples", str(samples)],
                                    text=True, capture_output=True, check=False)
        for word in ("private", "secret", "Traceback"):
            self.assertNotIn(word, result.stdout + result.stderr)
        if reject:
            self.assertNotEqual(result.returncode, 0)
            self.assertEqual(result.stdout, "")
            return
        self.assertEqual(result.returncode, 0, result.stderr)
        return json.loads(result.stdout)

    def test_power_at_each_sample_then_integrate(self):
        result = self.compare(IDLE, ACTIVE.replace(b"\n", b"\r\n"))
        self.assertEqual(result, dict(
            samples=3, period_us=500000, duration_s=1,
            baseline=dict(mean_current_a=0.25, peak_current_a=0.25,
                          mean_power_w=1, peak_power_w=1, energy_j=1),
            candidate=dict(mean_current_a=0.55, peak_current_a=0.75,
                           mean_power_w=2.125, peak_power_w=3, energy_j=2.125),
            delta=dict(mean_current_a=0.3, peak_current_a=0.5,
                       mean_power_w=1.125, peak_power_w=2, energy_j=1.125)))
        reverse = self.compare(ACTIVE, IDLE)
        self.assertEqual(reverse["delta"], {k: -v for k, v in result["delta"].items()})

    def test_two_endpoints_and_nonunit_duration(self):
        trace = HEADER + b"0,2000000,0\n125000,4000000,500000\n"
        result = self.compare(trace, trace, 125000, 2)
        self.assertEqual(result["duration_s"], 0.125)
        self.assertEqual(result["candidate"]["energy_j"], 0.125)
        self.assertEqual(result["candidate"]["mean_power_w"], 1)
        self.assertTrue(all(value == 0 for value in result["delta"].values()))

    def test_skew_gaps_and_malformed_exports(self):
        for bad in (None, b"", ACTIVE[1:], ACTIVE[:-1], ACTIVE + b"\n",
                    ACTIVE.replace(b"500000,", b"500001,"),
                    ACTIVE.replace(b"500000,", b"0,"),
                    ACTIVE.replace(b"500000,4000000,750000\n", b""),
                    ACTIVE.replace(b"0,5000000", b"1,5000000"),
                    ACTIVE.replace(b"4000000", b"0"), IDLE.replace(b"250000", b"0")):
            with self.subTest(data=bad):
                self.compare(IDLE, bad, reject=True)
        for value in (b"", b"secret", b"nan", b"inf", b"-1", b"1.2", b"1,2", b"9" * 80):
            with self.subTest(value=value):
                self.compare(ACTIVE.replace(b"750000", value), IDLE, reject=True)

    def test_reject_wrong_settings(self):
        for period, samples in ((0, 3), (500000, 1), (500000, 2), (500000, 4), (1, 3)):
            self.compare(IDLE, ACTIVE, period, samples, reject=True)
        slow = HEADER + b"0,1,1\n1000001,1,1\n"
        self.compare(slow, slow, 1000001, 2, reject=True)


if __name__ == "__main__":
    unittest.main()
