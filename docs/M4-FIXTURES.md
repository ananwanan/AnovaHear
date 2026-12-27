# M4 · Synthetic Mandarin fixtures

[Frequency lowering](M4.md) · [Generator](../scripts/m4_mandarin.py) · [Comparison protocol](VALIDATION.md#m4-numerical-protocol)

Use these generated signals for local spectral comparisons. The probes use original combinations of Mandarin initials and finals. They contain no recordings, transcribed conversations or speaker data. A separate host script runs the [eSpeak NG](https://github.com/espeak-ng/espeak-ng/tree/1.52.0) formant synthesizer locally under its [GPLv3 license](https://github.com/espeak-ng/espeak-ng/blob/1.52.0/COPYING), using the built-in [Mandarin pinyin voice](https://github.com/espeak-ng/espeak-ng/blob/1.52.0/espeak-ng-data/lang/sit/cmn-Latn-pinyin). Keep the engine, its data and all audio out of version control and release packages. The Rust build does not depend on this tool.

## Generate locally

From the repository root on Windows x64 with CPython 3.14.7, use a fresh virtual environment and output directory. Only the package installation needs the network. The [loader wheel](https://pypi.org/project/espeakng-loader/0.2.4/) supplies eSpeak NG 1.52.0. The generator uses [synchronous memory output](https://github.com/espeak-ng/espeak-ng/blob/1.52.0/src/include/espeak-ng/speak_lib.h) without opening a device. It prints only probe IDs, frame counts and PCM hashes.

```powershell
python -m venv target/m4-tools-venv
target/m4-tools-venv/Scripts/python -m pip install --only-binary=:all: numpy==2.5.4 scipy==1.18.1 espeakng-loader==0.2.4
target/m4-tools-venv/Scripts/python scripts/m4_mandarin.py target/m4-mandarin
```

1. Select `cmn-latn-pinyin`, set volume to 50, leave other voice controls at defaults and seed the engine once with 4. Generate in table order in a single process.
2. Use nine tone-1 syllables with fricative or affricate initials and the written pinyin final `i`, then a tone-1 open vowel control. Synthesize all ten together in one additional call for the sequence. Each initial labels a whole syllable. The realized finals vary across initials. The sequence tests connected synthesis without providing sentence evidence.
3. Convert mono 22,050 Hz signed PCM16 to binary64. Use [polyphase resampling](https://docs.scipy.org/doc/scipy/reference/generated/scipy.signal.resample_poly.html) by 320/147 with a Kaiser window (β = 8.6) and zero extension. Round to nearest, ties to even, and save mono 48 kHz little-endian PCM16 without level normalization. The source Nyquist limit is 11,025 Hz. Use generated sweeps for higher frequencies.
4. Compare frame counts and SHA-256 digests of the headerless PCM with the table. Reuse the same WAV in both modes. If another environment produces different hashes, record the new inputs and repeat both modes before comparing results. Keep all WAVs, plots and derived samples private.

## Reference inputs

Three independent Windows x64 generations produced byte-identical WAVs on 2026-12-27. Total input was 257,951 frames (5.374 s). This single synthetic voice supports observations about spectral changes only. Natural talkers, consonant recognition and listener benefit remain untested.

| File | Frames | PCM SHA-256 |
| --- | ---: | --- |
| `s.wav` | 12,774 | `dfeacc8c5e565adbbb190b8454b60f6ad88320c0631f5e15223a6f78b405680c` |
| `sh.wav` | 13,689 | `328de907be1ee6a735ff65a5260f88483079f1c6c4f495a798b20e2db3228add` |
| `x.wav` | 14,002 | `4c6048131d3835403097b048f0fc78620e2861d1987600202eb097937476f9cb` |
| `z.wav` | 13,974 | `876daac13ece4d871be320c3667cafa4c5f9cd8262c5813ab1a3c503a193ec5a` |
| `zh.wav` | 14,760 | `6659bda1a78ce4218806d604165c73280a6191f2f1bef4b6eb44ad7cca627a6d` |
| `j.wav` | 13,919 | `1968b48c78a36ebb7e27c8b8155114523b0b0f25b0d934bee8f62967b38e1cbf` |
| `c.wav` | 14,836 | `bc5f0880e53a04c8010d1309bbff5b14c286015be819c7a7708c95c804029693` |
| `ch.wav` | 15,199 | `de1f8438c78568680b55bbae137977befb7726fbb604f186410b30e5aa7a923d` |
| `q.wav` | 15,252 | `80aebff2b1a60b1dff4ba312658759d3e05bc90807f97d53621b1ae104df6289` |
| `vowel.wav` | 8,242 | `2d2fc6f7153008948b5afc3a5d61ac6e6f96a1b380472d0b1008e6c09afcee56` |
| `sequence.wav` | 121,304 | `dd000f9856534c2eb595af376e6ca4c13cea7cce9e77eb0aa4d97bb25cc90f0a` |
