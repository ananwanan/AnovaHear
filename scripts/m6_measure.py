"""Measure a single local load-monitor capture. See docs/M6-MEASURE.md."""

import argparse
import json
import math
from pathlib import Path
import re


class Window:
    def __init__(self, start):
        self.frames = 0
        self.peak = 0
        self.peak_frame = start
        self.energy = 0

    def add(self, frame, code):
        if abs(code) > self.peak:
            self.peak = abs(code)
            self.peak_frame = frame
        self.energy += code * code
        self.frames += 1

    def report(self, args):
        duration = self.frames / args.rate_hz
        peak = self.peak * args.volts_per_code
        rms = math.sqrt(self.energy / self.frames) * args.volts_per_code
        power = rms * rms / args.load_ohm
        if duration <= 0 or not math.isfinite(duration):
            raise ValueError
        if self.energy and not all(0 < x < math.inf for x in (peak, rms, power)):
            raise ValueError
        return dict(frames=self.frames, duration_s=duration, peak_v=peak,
                    peak_frame=self.peak_frame, rms_v=rms, mean_power_w=power)


def measure(args):
    if not (0 < args.event_frame < args.settled_frame < args.frames
            and 2 <= args.bits <= 32 and args.rate_hz > 0
            and 0 < args.volts_per_code < math.inf and 0 < args.load_ohm < math.inf
            and (args.residual_v is None or 0 <= args.residual_v < math.inf)):
        raise ValueError
    rail = 1 << (args.bits - 1)
    capture, before = Window(0), Window(0)
    transition, settled = Window(args.event_frame), Window(args.settled_frame)
    current = before
    quiet_from = args.event_frame
    with args.file.open("rb") as source:
        if source.readline(32) not in (b"frame,code\n", b"frame,code\r\n"):
            raise ValueError
        for frame in range(args.frames):
            # Require the final line ending too. A truncated decimal could
            # otherwise look like a smaller, valid measurement.
            match = re.fullmatch(rb"([0-9]+),(-?[0-9]+)\r?\n", source.readline(64))
            if not match or int(match[1]) != frame:
                raise ValueError
            code = int(match[2])
            if not -rail < code < rail - 1:
                raise ValueError
            if frame == args.event_frame:
                current = transition
            if frame == args.settled_frame:
                current = settled
            capture.add(frame, code)
            current.add(frame, code)
            # Include late excursions after a seemingly successful mute.
            if (args.residual_v is not None and frame >= args.event_frame
                    and abs(code) * args.volts_per_code > args.residual_v):
                quiet_from = frame + 1
        if source.read(1):
            raise ValueError
    result = dict(rate_hz=args.rate_hz, bits=args.bits, volts_per_code=args.volts_per_code,
                  load_ohm=args.load_ohm, event_frame=args.event_frame,
                  settled_frame=args.settled_frame, capture=capture.report(args),
                  before=before.report(args), transition=transition.report(args),
                  settled=settled.report(args))
    if args.residual_v is not None:
        if result["before"]["rms_v"] <= args.residual_v:
            raise ValueError  # A silent reference cannot demonstrate a mute.
        result["mute"] = dict(
            residual_v=args.residual_v,
            settled_within_limit=quiet_from <= args.settled_frame,
            quiet_after_frames=quiet_from - args.event_frame if quiet_from < args.frames else None,
        )
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    parser.add_argument("file", type=Path)
    for name in ("rate-hz", "frames", "bits", "event-frame", "settled-frame"):
        parser.add_argument("--" + name, type=int, required=True)
    parser.add_argument("--volts-per-code", type=float, required=True)
    parser.add_argument("--load-ohm", type=float, required=True)
    parser.add_argument("--residual-v", type=float,
                        help="For mute trials only, maximum absolute residual in volts")
    args = parser.parse_args()
    try:
        print(json.dumps(measure(args), allow_nan=False))
    except (OSError, ValueError, ArithmeticError):
        parser.exit(1, "Check capture format, length, range, calibration, load and windows.\n")


if __name__ == "__main__":
    main()
