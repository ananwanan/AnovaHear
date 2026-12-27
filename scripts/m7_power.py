"""Compare matched external DC meter traces. See docs/M7-POWER.md."""

import argparse
from fractions import Fraction
import json
from pathlib import Path
import re


ROW = re.compile(rb"([0-9]{1,15}),([0-9]{1,9}),([0-9]{1,9})\r?\n")


def measure(path, period_us, samples):
    current_sum = power_sum = peak_ua = peak_pw = 0
    with path.open("rb") as source:
        if source.readline(64) not in (b"t_us,voltage_uv,current_ua\n",
                                        b"t_us,voltage_uv,current_ua\r\n"):
            raise ValueError
        for index in range(samples):
            row = ROW.fullmatch(source.readline(64))
            if not row:
                raise ValueError
            time_us, voltage_uv, current_ua = map(int, row.groups())
            if time_us != index * period_us or voltage_uv == 0:
                raise ValueError
            power_pw = voltage_uv * current_ua
            peak_ua = max(peak_ua, current_ua)
            peak_pw = max(peak_pw, power_pw)
            # Twice the trapezoidal sum, retaining integer precision.
            weight = 1 if index == 0 or index == samples - 1 else 2
            current_sum += weight * current_ua
            power_sum += weight * power_pw
        if source.read(1) or not peak_ua:
            raise ValueError
    weight = 2 * (samples - 1)
    return dict(mean_current_a=Fraction(current_sum, weight * 10**6),
                peak_current_a=Fraction(peak_ua, 10**6),
                mean_power_w=Fraction(power_sum, weight * 10**12),
                peak_power_w=Fraction(peak_pw, 10**12),
                energy_j=Fraction(power_sum * period_us, 2 * 10**18))


def compare(args):
    period, samples = args.period_us, args.samples
    if not (1 <= period <= 1_000_000 and samples >= 2
            and (samples - 1) * period < 10**15):
        raise ValueError
    baseline = measure(args.baseline, period, samples)
    candidate = measure(args.candidate, period, samples)
    delta = {k: candidate[k] - baseline[k] for k in baseline}
    return dict(period_us=period, samples=samples, duration_s=(samples - 1) * period / 10**6,
                baseline=baseline, candidate=candidate, delta=delta)


def main():
    parser = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    parser.add_argument("baseline", type=Path)
    parser.add_argument("candidate", type=Path)
    parser.add_argument("--period-us", type=int, required=True)
    parser.add_argument("--samples", type=int, required=True, help="Include both endpoints")
    args = parser.parse_args()
    try:
        print(json.dumps(compare(args), default=float, allow_nan=False))
    except (OSError, ValueError):
        parser.exit(1, "Check both meter exports, units, period and sample count.\n")


if __name__ == "__main__":
    main()
