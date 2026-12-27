"""Create the fixed offline M4 synthetic Mandarin probes. See docs/M4-FIXTURES.md."""

import argparse
import ctypes as c
import hashlib
from pathlib import Path
import wave

import espeakng_loader
import numpy as np
from scipy.signal import resample_poly


def write_probe(path, raw):
    samples = np.frombuffer(raw, dtype=np.int16).astype(np.float64)
    # 22,050 -> 48,000 Hz, zero extension, no per-file gain adjustment.
    pcm = np.rint(resample_poly(samples, 320, 147, window=("kaiser", 8.6)))
    if not np.any(pcm) or not np.all(np.abs(pcm) < 32767):
        raise ValueError("Missing speech or insufficient headroom")
    data = pcm.astype("<i2").tobytes()
    with path.open("xb") as file, wave.open(file, "wb") as wav:
        wav.setnchannels(1)
        wav.setsampwidth(2)
        wav.setframerate(48000)
        wav.writeframes(data)
    print(path.stem, pcm.size, hashlib.sha256(data).hexdigest())


def generate(directory):
    # eSpeak NG 1.52.0 speak_lib.h and espeak_ng.h. A synchronous callback
    # keeps all audio in this process. No C pointers survive a callback.
    lib = c.CDLL(espeakng_loader.get_library_path())
    callback = c.CFUNCTYPE(c.c_int, c.POINTER(c.c_short), c.c_int, c.c_void_p)
    lib.espeak_Info.argtypes = [c.POINTER(c.c_char_p)]
    lib.espeak_Info.restype = c.c_char_p
    lib.espeak_Initialize.argtypes = [c.c_int, c.c_int, c.c_char_p, c.c_int]
    lib.espeak_SetVoiceByName.argtypes = [c.c_char_p]
    lib.espeak_SetParameter.argtypes = [c.c_int, c.c_int, c.c_int]
    lib.espeak_ng_SetRandSeed.argtypes = [c.c_long]
    lib.espeak_SetSynthCallback.argtypes = [callback]
    lib.espeak_SetSynthCallback.restype = None
    lib.espeak_Synth.argtypes = [
        c.c_char_p, c.c_size_t, c.c_uint, c.c_int,
        c.c_uint, c.c_uint, c.POINTER(c.c_uint), c.c_void_p,
    ]
    lib.espeak_Terminate.argtypes = []
    audio = bytearray()
    failed = False

    @callback
    def collect(samples, count, events):
        nonlocal failed
        try:
            # Non-null buffers contain count native PCM16 samples owned by
            # the engine. Copy immediately. A null buffer marks completion.
            if samples and count > 0:
                audio.extend(c.string_at(samples, count * 2))
            return 0
        except BaseException:
            failed = True
            return 1  # Abort synthesis and report the failure outside C.

    if lib.espeak_Info(None) != b"1.52.0":
        raise RuntimeError("Expected eSpeak NG 1.52.0")
    parent = Path(espeakng_loader.get_data_path()).parent
    # AUDIO_OUTPUT_SYNCHRONOUS and espeakINITIALIZE_DONT_EXIT.
    if lib.espeak_Initialize(2, 0, bytes(parent), 0x8000) != 22050:
        raise RuntimeError("Expected a 22050 Hz eSpeak NG engine")
    try:
        if lib.espeak_SetVoiceByName(b"cmn-latn-pinyin"):
            raise RuntimeError("Mandarin pinyin voice unavailable")
        if lib.espeak_SetParameter(2, 50, 0) or lib.espeak_ng_SetRandSeed(4):
            raise RuntimeError("Cannot set volume and seed")
        lib.espeak_SetSynthCallback(collect)
        onsets = ("s", "sh", "x", "z", "zh", "j", "c", "ch", "q")
        probes = {onset: onset + "i1" for onset in onsets}
        probes["vowel"] = "a1"
        probes["sequence"] = " ".join(probes.values())
        directory.mkdir(parents=True)
        for name, syllables in probes.items():
            audio.clear()
            # UTF-8 NUL-terminated bytes and callback live through the entire
            # synchronous call. No playback, user data or phoneme logging.
            text = syllables.encode()
            if lib.espeak_Synth(text, len(text) + 1, 0, 1, 0, 1, None, None) or failed:
                raise RuntimeError("Speech synthesis failed")
            write_probe(directory / f"{name}.wav", audio)
    finally:
        lib.espeak_Terminate()


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory", type=Path, help="fresh local output directory")
    generate(parser.parse_args().directory)
