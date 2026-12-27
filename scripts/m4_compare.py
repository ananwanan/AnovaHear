"""Run the M4 lab on the fixed local Mandarin probes. No playback or uploads."""

import argparse
from hashlib import sha256
from itertools import combinations
import json
from pathlib import Path
import subprocess
import wave

import numpy as np


GROUPS = (("s", "sh", "x"), ("z", "zh", "j"), ("c", "ch", "q"))
PROBES = sum(GROUPS, ()) + ("vowel", "sequence")
WINDOW = 1024
HOP = WINDOW // 2
FREQ = np.fft.rfftfreq(WINDOW, 1 / 48000)


def pcm(path):
    with wave.open(str(path), "rb") as wav:
        if (wav.getframerate(), wav.getnchannels(), wav.getsampwidth()) != (48000, 1, 2):
            raise ValueError("Expected mono 48 kHz PCM16")
        data = wav.readframes(wav.getnframes())
        if len(data) != 2 * wav.getnframes() or not data:
            raise ValueError("Truncated or empty fixture")
        return data


def render(lab, source, out, mode, block, original):
    subprocess.run(
        [lab, "run", source, out, "--source", "generated", "--mode", mode,
         "--block-frames", str(block)],
        check=True, stdout=subprocess.DEVNULL,
    )
    manifest = json.loads((out / "manifest.json").read_text(encoding="utf-8"))
    params = manifest["processing"]
    data = pcm(out / f"{mode}.wav")
    if (manifest["input"]["pcm_sha256"] != sha256(original).hexdigest()
            or len(data) != len(original) or params["mode"] != mode
            or params["block_frames"] != block):
        raise ValueError("Input, mode or length mismatch")
    if mode == "bypass":
        if data != original:
            raise ValueError("Bypass changed the input")
        return data, 0
    if (params["transition_hz"], params["ratio"], params["trimmed_delay_frames"]) != (3000, 2, 512):
        raise ValueError("Unexpected NFC settings")
    return data, params["saturated_samples"]


def metrics(data):
    x = np.frombuffer(data, dtype="<i2").astype(np.float64) / 32768
    # Center the first frame at sample zero and include every overlapping
    # frame up to the one that starts in the final partial hop.
    padded = np.pad(x, (HOP, WINDOW - 1))
    frames = np.lib.stride_tricks.sliding_window_view(padded, WINDOW)[::HOP]
    spectrum = np.fft.rfft(frames * np.hanning(WINDOW + 1)[:-1])
    power = np.sum(abs(spectrum) ** 2, axis=0)
    power[1:-1] *= 2
    bands = np.split(power, np.searchsorted(FREQ, [2500, 3000, 6000]))
    high = FREQ >= 3000
    return {
        "band_power": [float(b.sum()) for b in bands],
        "centroid_hz": float(np.average(FREQ[high], weights=power[high])),
        "rms_fs": float(np.sqrt(np.mean(x * x))),
        "peak_fs": float(np.max(abs(x))),
    }


def compare(lab, inputs, directory):
    directory.mkdir()
    results = {}
    print("probe <2500_dB 2500-3000_dB 3000-6000_dB >=6000_dB RMS_dB "
          "centroids_Hz(off,on) peaks_FS(off,on) saturated_samples flags")
    for name in PROBES:
        source = inputs / f"{name}.wav"
        original = pcm(source)
        measured = {}
        for mode in ("bypass", "nfc"):
            a, b = (render(lab, source, directory / f"{name}-{mode}-{block}",
                           mode, block, original) for block in (48, 96))
            if a != b:
                raise ValueError(f"Partition mismatch in {name} {mode}")
            measured[mode] = metrics(a[0])
            measured[mode]["saturated_samples"] = a[1]
        ref, nfc = measured["bypass"], measured["nfc"]
        delta = 10 * np.log10(np.array(nfc["band_power"]) / ref["band_power"])
        rms_db = float(20 * np.log10(nfc["rms_fs"] / ref["rms_fs"]))
        flags = []
        if np.any(abs(delta[:2]) > 1):
            flags.append("lower band")
        if abs(rms_db) > 3:
            flags.append("overall level")
        if nfc["saturated_samples"]:
            flags.append("saturation")
        measured.update(pcm_sha256=sha256(original).hexdigest(), band_db=delta.tolist(),
                        rms_db=rms_db, flags=flags)
        results[name] = measured
        print(name, *[f"{d:+.3f}" for d in delta], f"{rms_db:+.3f}",
              *(f"{v['centroid_hz']:.2f}" for v in (ref, nfc)),
              *(f"{v['peak_fs']:.5f}" for v in (ref, nfc)), nfc["saturated_samples"], *flags)

    print("pair gaps_Hz(off,on) flags")
    pairs = {}
    for group in GROUPS:
        for a, b in combinations(group, 2):
            before, after = (
                abs(results[a][mode]["centroid_hz"] - results[b][mode]["centroid_hz"])
                for mode in ("bypass", "nfc")
            )
            pairs[f"{a}-{b}"] = {"before_hz": before, "after_hz": after, "reduced": after < before}
            print(f"{a}-{b} {before:.2f} {after:.2f}", "reduced" if after < before else "")
    with (directory / "comparison.json").open("x", encoding="utf-8") as file:
        json.dump({"probes": results, "centroid_gaps": pairs}, file, indent=2, allow_nan=False)
        file.write("\n")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("lab", type=Path, help="path to the anovahear-lab executable")
    parser.add_argument("inputs", type=Path, help="output of m4_mandarin.py")
    parser.add_argument("directory", type=Path, help="fresh local output directory")
    args = parser.parse_args()
    compare(args.lab.resolve(), args.inputs, args.directory)
