"""Compare two five-burst M7.5 captures. See docs/M7.5-MEASURE.md."""

import argparse
import json
from pathlib import Path
from statistics import median
import subprocess
import sys


LAB = Path(__file__).resolve().parents[1] / "target" / "release" / (
    "anovahear-lab.exe" if sys.platform == "win32" else "anovahear-lab"
)


class Parser(argparse.ArgumentParser):
    def error(self, message):
        # An unknown flag or mistyped value may contain a private file name.
        self.print_usage(sys.stderr)
        self.exit(2, "Check capture arguments, source and block size.\n")


def analyze(command, path, *params):
    # Keep the same PCM, correlation, clipping and ambiguity checks as M2.
    result = subprocess.run([LAB, command, path, *params], capture_output=True, check=True)
    return json.loads(result.stdout)


def compare(args):
    paths = [args.split_before, args.bypass, args.unity, args.split_after]
    for index, path in enumerate(paths):
        if any(path.samefile(other) for other in paths[:index]):
            raise ValueError("Expected four separate recordings.")
    before = analyze("calibrate", args.split_before)
    after = analyze("calibrate", args.split_after)
    skew = before["calibration_frames"]
    lags = [t["raw_delay_frames"] for split in (before, after) for t in split["trials"]]
    if skew != after["calibration_frames"] or max(lags) - min(lags) > 1:
        raise ValueError("Recorder skew changed. Check both split measurements.")

    bypass = analyze("delay", args.bypass, str(skew))
    unity = analyze("delay", args.unity, str(skew))
    delta = []
    for a, b in zip(bypass["trials"], unity["trials"], strict=True):
        if abs(a["reference"]["rms_dbfs"] - b["reference"]["rms_dbfs"]) > 0.5:
            raise ValueError("Paired reference levels differ by more than 0.5 dB.")
        delta.append(b["corrected_delay_frames"] - a["corrected_delay_frames"])
    return dict(declared_source=args.source, block_frames=args.block_frames,
                split_before=before, split_after=after, bypass=bypass, unity=unity,
                unity_minus_bypass_frames=delta, median_delta_ms=median(delta) / 48)


def main():
    parser = Parser(description=__doc__, allow_abbrev=False)
    parser.add_argument("--source", required=True, choices=("synthetic", "instrument"))
    parser.add_argument("--block-frames", required=True, type=int, choices=(48, 96))
    for name in ("split-before", "bypass", "unity", "split-after"):
        parser.add_argument("--" + name, type=Path, required=True)
    args = parser.parse_args()
    try:
        result = compare(args)
        print(json.dumps(result, allow_nan=False))
    except (OSError, subprocess.CalledProcessError):
        parser.exit(1, "Check the Release lab build and each split or delay capture.\n")
    except ValueError as error:
        parser.exit(1, f"{error}\n")


if __name__ == "__main__":
    main()
