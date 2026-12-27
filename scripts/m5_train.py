"""Fit the offline M5 gain table on generated hops. No recordings or external weights."""

import argparse
from bisect import bisect_right
from hashlib import sha256
from math import sin, tau
from pathlib import Path
from random import Random


HOP = 48
NOISE = 1 / 64
HOPS = 32768
SEED = 0x41480005


def source(rng):
    # Short independent probes of voiced harmonics or a high-frequency cue.
    amplitude = 2 ** rng.uniform(-8, -2)
    pitch = rng.uniform(90, 300)
    phase = tau * rng.random()
    harmonic = rng.choice((2, 3, 5, 9, 21, 31))
    return [
        amplitude * (sin(x) + 0.5 * sin(harmonic * x))
        for x in (phase + tau * pitch * i / 48000 for i in range(HOP))
    ]


def train():
    rng = Random(SEED)
    cross = [0.0] * 16
    power = [0.0] * 16
    for i in range(HOPS):
        target = source(rng) if i % 5 else [0.0] * HOP
        if i % 4 == 0:
            other = [0.0] * HOP
        elif i % 4 == 1:
            other = source(rng)
        else:
            peak = NOISE * 3 ** 0.5 * rng.choice((0.5, 1, 2, 4))
            other = [rng.uniform(-peak, peak) for _ in range(HOP)]

        mixture = [t + n for t, n in zip(target, other)]
        energy = sum(x * x for x in mixture)
        if not energy:
            continue
        differences = sum((x - y) ** 2 for x, y in zip(mixture, mixture[1:]))
        row = bisect_right((1, 2, 8), energy / (HOP * NOISE ** 2))
        col = bisect_right((0.125, 0.75, 1.5), differences / energy)
        cell = 4 * row + col
        cross[cell] += sum(x * t for x, t in zip(mixture, target))
        power[cell] += energy

    # Least squares per cell before smoothing, with a bounded linear gain.
    if not all(power):
        raise ValueError("Empty training cell")
    return b"AHM1" + bytes(
        min(255, max(64, round(255 * xy / xx))) for xy, xx in zip(cross, power)
    )


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path, help="new local AHM1 file")
    args = parser.parse_args()
    model = train()
    with args.output.open("xb") as file:
        file.write(model)
    print("AHM1", sha256(model).hexdigest(), list(model[4:]))
