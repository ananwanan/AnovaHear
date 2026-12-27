"""Compare placement and processing on the local M4 probes. No playback or uploads."""

import argparse
from hashlib import sha256
import json
from math import log10
from pathlib import Path
import re
import subprocess
import wave

import numpy as np

import m4_compare as m4


FLANK = 24_000
SEED = 5
MODES = ("bypass", "denoise", "model", "fallback")


def rms(x):
    return float(np.sqrt(np.mean(x * x)))


def scale(x, level):
    # Round the stem once. Keep the wide codes through addition.
    return np.rint(x * (32768 * level / rms(x))).astype(np.int32)


def mixtures(inputs):
    table = Path(__file__).resolve().parents[1] / "docs" / "M4-FIXTURES.md"
    hashes = dict(re.findall(r"`(\w+\.wav)`[^\n]*`([a-f0-9]{64})`", table.read_text("utf-8")))

    def probe(name):
        filename = f"{name}.wav"
        data = m4.pcm(inputs / filename)
        if sha256(data).hexdigest() != hashes.get(filename):
            raise ValueError(f"Unexpected M4 probe: {name}")
        return np.frombuffer(data, "<i2").astype(np.float64)

    target = probe("sequence")
    frames = target.size + 2 * FLANK
    syllables = np.concatenate([probe(name) for name in "q ch c j zh z x sh s vowel".split()])
    faster = np.interp(np.arange(0, syllables.size, 1.25), np.arange(syllables.size), syllables)
    competitor = np.resize(faster, frames)
    rng = np.random.Generator(np.random.PCG64(SEED))
    noise = scale(rng.uniform(-1, 1, frames), 1 / 64)
    for position, level, other in (("listener", 1 / 32, 1 / 32), ("close", 1 / 8, 1 / 64)):
        clean = np.pad(scale(target, level), FLANK)
        for condition, stem in (("quiet", 0), ("noise", noise), ("voice", scale(competitor, other))):
            mix = clean + stem
            if mix.min() < -32768 or mix.max() > 32767:
                raise ValueError("Insufficient PCM16 headroom")
            yield position, condition, clean.astype("<i2").tobytes(), mix.astype("<i2").tobytes()


def render(lab, source, mode, block, original, model, digest):
    out = source.parent / f"{source.stem}-{mode}-{block}"
    requested = "model" if mode == "fallback" else mode
    cmd = [lab, "run", source, out, "--source", "generated", "--mode", requested,
           "--block-frames", str(block)]
    if mode == "model":
        cmd.extend(["--model-file", model])
    subprocess.run(cmd, check=True, stdout=subprocess.DEVNULL)
    data = m4.pcm(out / f"{requested}.wav")
    manifest = json.loads((out / "manifest.json").read_text("utf-8"))
    fmt = manifest["format"]
    p = manifest["processing"]
    frames = len(original) // 2
    if (manifest["input"]["pcm_sha256"] != sha256(original).hexdigest()
            or manifest["input"]["source"] != "generated"
            or (fmt["channels"], fmt["sample_rate_hz"], fmt["encoding"]) != (1, 48000, "pcm_s16le")
            or fmt["frames"] != frames or len(data) != len(original)
            or p["mode"] != requested or p["block_frames"] != block
            or p["padding_frames"] != -frames % block or p["blocks"] != (frames + block - 1) // block):
        raise ValueError(f"Input, format or block mismatch: {out.name}")
    if mode == "bypass":
        if data != original:
            raise ValueError(f"Bypass changed samples: {out.name}")
    elif (p["effective_mode"] != ("model" if mode == "model" else "denoise")
          or p["model_sha256"] != (digest if mode == "model" else None)
          or p["fallback_reason"] != ("not_provided" if mode == "fallback" else None)
          or p["hop_frames"] != 48 or p["noise_rms_fs"] != 1 / 64
          or p["trimmed_delay_frames"] != 0 or p["saturated_samples"] != 0):
        raise ValueError(f"Unexpected processing settings or saturation: {out.name}")
    return data


def high_power(data):
    return sum(m4.metrics(data)["band_power"][2:])


def flanks(x):
    return np.concatenate((x[:FLANK], x[-FLANK:]))


def metrics(clean, mix, output):
    target, original, y = (np.frombuffer(raw, "<i2") / 32768.0 for raw in (clean, mix, output))
    error = rms(y - target)
    result = {
        "rms_fs": rms(y), "peak_fs": float(np.max(abs(y))), "error_rms_fs": error,
        "target_error_db": None if error == 0 else 20 * log10(rms(target) / error),
        "flags": [],
    }
    if clean == mix:
        result["quiet_rms_change_db"] = 20 * log10(rms(y) / rms(target))
        result["quiet_high_change_db"] = 10 * log10(high_power(output) / high_power(clean))
        if result["quiet_rms_change_db"] < -1:
            result["flags"].append("quiet RMS loss")
        if result["quiet_high_change_db"] < -1:
            result["flags"].append("quiet high-band loss")
    else:
        result["flank_attenuation_db"] = 20 * log10(rms(flanks(original)) / rms(flanks(y)))
    return result


def delta(row, ref):
    # Exact matches have infinite ratios. Leave differences involving them undefined.
    a, b = row["target_error_db"], ref["target_error_db"]
    return None if a is None or b is None else a - b


def compare(lab, inputs, model, directory):
    with model.open("rb") as file:
        weights = file.read(21)
    if len(weights) != 20:
        raise ValueError("Expected a 20-byte model")
    digest = sha256(weights).hexdigest()
    directory.mkdir()
    results = {}
    print("position condition mode RMS_FS peak_FS target/error_dB attenuation_dB quiet_RMS_dB quiet_high_dB flags")
    for position, condition, clean, mix in mixtures(inputs):
        source = directory / f"{position}-{condition}.wav"
        with source.open("xb") as file, wave.open(file, "wb") as wav:
            wav.setnchannels(1)
            wav.setsampwidth(2)
            wav.setframerate(48000)
            wav.writeframes(mix)
        outputs = {}
        for mode in MODES:
            a, b = (render(lab, source, mode, block, mix, model, digest) for block in (48, 96))
            if a != b:
                raise ValueError(f"Partition mismatch: {source.stem} {mode}")
            outputs[mode] = a
        if outputs["fallback"] != outputs["denoise"]:
            raise ValueError(f"Fallback differs from baseline: {source.stem}")

        rows = {mode: metrics(clean, mix, data) for mode, data in outputs.items()}
        results.setdefault(position, {})[condition] = rows
        for mode, row in rows.items():
            row["vs_bypass_db"] = delta(row, rows["bypass"])
            row["vs_denoise_db"] = delta(row, rows["denoise"])
            if position == "close":
                row["vs_listener_db"] = delta(row, results["listener"][condition][mode])
            if row["error_rms_fs"] > rows["bypass"]["error_rms_fs"]:
                row["flags"].append("more error than bypass")
            if mode == "model" and condition == "voice" and row["vs_denoise_db"] < 1:
                row["flags"].append("model misses 1 dB")
            if mode == "model" and condition != "voice" and row["error_rms_fs"] > rows["denoise"]["error_rms_fs"]:
                row["flags"].append("more error than baseline")
            ratio = row["target_error_db"]
            print(position, condition, mode, f"{row['rms_fs']:.6f}", f"{row['peak_fs']:.6f}",
                  "exact" if ratio is None else f"{ratio:.3f}",
                  *(f"{row[k]:+.3f}" if k in row else "-" for k in
                    ("flank_attenuation_db", "quiet_rms_change_db", "quiet_high_change_db")),
                  *row["flags"])

    with (directory / "comparison.json").open("x", encoding="utf-8") as file:
        json.dump({"model_sha256": digest, "noise_seed": SEED, "placements": results},
                  file, indent=2, allow_nan=False)
        file.write("\n")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("lab", type=Path, help="path to the anovahear-lab executable")
    parser.add_argument("inputs", type=Path, help="reference output of m4_mandarin.py")
    parser.add_argument("model", type=Path, help="trained M5 gain table")
    parser.add_argument("directory", type=Path, help="fresh local output directory")
    args = parser.parse_args()
    compare(args.lab.resolve(), args.inputs, args.model, args.directory)
