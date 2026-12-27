# M5 validation record

**2026-12-27** · [Frozen protocol `04d5bd1`](https://github.com/ananwanan/AnovaHear/commit/04d5bd1cd98a5dbbdc5ec193bc46141e486f8041fefbc56011b06845ae2daa29) · [Implementation `6f57c39`](https://github.com/ananwanan/AnovaHear/commit/6f57c39e4b0f65c5c68b9bfe5794cebfa2ea7c464185c4e0b7ef071faf462cfd) · [Reproduction](M5.md) · [Milestone register](MILESTONES.md#m5-speech-enhancement)

**Keep bypass as the default.** With a competing voice the learned gain improved the target-to-error ratio by 0.738 dB over deterministic suppression at the listener position and reduced it by 6.982 dB at the close position. Both results missed the required 1 dB improvement. Both processors attenuated speech in quiet. Retain them only for explicit offline comparisons. Prioritize an isolated placement measurement before further algorithm work.

## Acceptance evidence

| Criterion | Result | Evidence |
| --- | --- | --- |
| Separate placement from algorithm effects | Pass for simulation | [Six mixtures and 48 file runs](#placement-and-processing), including a close microphone and a competing voice. No hardware used. |
| Establish a deterministic reference and compare a model | Comparison reproduced, model rejected | [Fixed-position changes](#placement-and-processing) and [quiet regressions](#quiet-speech). Placement and output scaling were held fixed for each algorithm pair. |
| Describe retained model and licensing | Pass | [AHM1 training, dimensions and license](M5.md#model-provenance-and-shape). Project-generated probes and weights under MPL-2.0. No external training data or model binaries. |
| Demonstrate operation without a model | Pass | [Absent, unreadable, invalid and removed tables](#fallback-and-numerical-checks) use the continuous deterministic baseline. Explicit bypass stays available. |
| Account for latency and resources | Pass for the offline paths | [Impulse alignment, bounded work, storage and two host traces](#timing-and-resources). Physical delay and device deadlines remain unverified. |

The [decision rules](VALIDATION.md#m5-numerical-protocol) allow a reproducible negative result. The quality failures below rule out enabling the candidate by default. They do not establish intelligibility, safety or listener benefit.

## Placement and processing

The [comparison](M5.md#reproduce-the-speech-comparison) used 48 kHz mono PCM16 with 169,304 frames (3.527 s) per mixture. The target was the 121,304-frame [synthetic Mandarin sequence](M4-FIXTURES.md#reference-inputs) plus 24,000 silent frames on each side. The interferer was either absent, uniform noise (PCG64 seed 5), or a faster, reordered sequence of individual syllables from the same synthesizer. No evaluation files entered training. There were no recordings, playback, WDRC, frequency lowering, output level matching or alignment shifts.

The simulated listener and close positions used the [same sources and fixed transfers](VALIDATION.md#m5-numerical-protocol). Moving close multiplies the target by four and halves the competing voice while keeping stationary noise unchanged, before PCM rounding. This directly predicts about +12 dB in noise and +18 dB with a competitor in bypass. The result quantifies the assumptions. It cannot predict the transfer of a real room, microphone or talker.

The ratio is `10 log10(sum(target²) / sum((output − target)²))` over the **entire** file. The clean target at each position includes its actual level and padding. Higher is better. The error combines residual interference and distortion, so suppressing speech also incurs a penalty. Differences below use unrounded values.

**Placement effect.** Each cell is the change in dB from listener to close with the algorithm fixed.

| Interference | Bypass | Denoise | Model |
| --- | ---: | ---: | ---: |
| Steady noise | +12.041 | +9.919 | +3.301 |
| Competing voice | +18.062 | +16.973 | +9.252 |

**Algorithm effect.** Each row holds the input PCM fixed. The first three columns of numbers are absolute target-to-error ratios in dB. The last three are changes in dB.

| Position | Interference | Bypass | Denoise | Model | Denoise − bypass | Model − bypass | Model − denoise |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Listener | Noise | 4.573 | 8.388 | 7.275 | +3.816 | +2.702 | −1.114 |
| Close | Noise | 16.614 | 18.307 | 10.575 | +1.693 | −6.039 | −7.732 |
| Listener | Voice | −1.448 | 0.323 | 1.061 | +1.771 | +2.509 | +0.738 |
| Close | Voice | 16.614 | 17.296 | 10.314 | +0.682 | −6.300 | −6.982 |

**Residual interference and levels.** Flank attenuation compares the RMS of the combined two target-free half seconds with the same interval in bypass. Positive values mean suppression. Levels cover the whole file in FS, ordered bypass / denoise / model.

| Position | Interference | Attenuation in dB, denoise / model | RMS in FS | Peak in FS |
| --- | --- | ---: | --- | --- |
| Listener | Noise | 11.957 / 11.715 | 0.030715 / 0.022559 / 0.019089 | 0.229736 / 0.214539 / 0.168243 |
| Close | Noise | 11.956 / 11.715 | 0.106946 / 0.102492 / 0.076630 | 0.856171 / 0.850525 / 0.611084 |
| Listener | Voice | 2.733 / 3.095 | 0.040785 / 0.032918 / 0.028789 | 0.269928 / 0.238007 / 0.190094 |
| Close | Voice | 5.530 / 3.246 | 0.106834 / 0.102476 / 0.076418 | 0.839294 / 0.835571 / 0.599030 |

Both algorithms reduced stationary noise in the flanks. The model still increased full-file error in both close mixtures relative to bypass. Neither a lower peak nor quieter pauses demonstrate separation during overlapping speech.

## Quiet speech

Bypass reproduced both clean targets exactly. Their respective RMS / peak levels were 0.026452 / 0.209442 FS and 0.105807 / 0.837830 FS. The table compares the same targets after processing. The high band integrates power at and above 3000 Hz in 1024-frame periodic Hann windows with 512-frame hops, including the edges. The frozen flag is a loss over 1 dB in either level or high-band power.

| Position | Mode | RMS (FS) | Peak (FS) | Error RMS (FS) | Target/error (dB) | RMS change (dB) | High-band change (dB) |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Listener | Denoise | 0.020109 | 0.194275 | 0.008444 | 9.918 | −2.381 | −3.733 |
| Listener | Model | 0.018553 | 0.148560 | 0.007908 | 10.488 | −3.081 | −3.096 |
| Close | Denoise | 0.101449 | 0.833527 | 0.007682 | 22.780 | −0.365 | −0.588 |
| Close | Model | 0.075665 | 0.597992 | 0.030222 | 10.884 | −2.912 | −2.586 |

The baseline crossed both quiet loss thresholds at the listener position. The model crossed both at both positions. Its largest fitted gain is 208/255, so even the strongest predicted cell keeps attenuating a sustained target after startup. The fixed baseline also treats weak speech as noise. Test a quiet-preserving rule on independent material before considering either approach again.

## Fallback and numerical checks

- The two positions, three conditions, four processing requests and two call sizes produced 48 complete outputs. Each contained exactly 169,304 frames. The 48-frame runs had 3,528 calls and 40 padding frames. The 96-frame runs had 1,764 calls and 40 padding frames. No missing frames, saturation or partition differences were detected. Bypass preserved every PCM code. All 12 missing-model outputs equaled the corresponding denoised PCM.
- [CLI tests](../crates/anovahear-lab/tests/cli.rs) covered omitted paths, missing files, directories, truncation, trailing bytes, wrong version and invalid weights. All seven cases reported the expected reason and wrote a WAV identical to the baseline. They exposed no filename in the manifest. Explicitly invalid command options were rejected.
- In a separate Windows check, hold the valid table open for reading with `FileShare.None` and repeat the [tone model command](M5.md#run-one-file) in a new output directory. The lab reported `unavailable`, recorded `effective_mode` as `denoise` with a null model digest, and wrote the same WAV as the 48-frame baseline. Release the file handle after the run.
- [Core tests](../crates/anovahear-core/tests/enhancement.rs) removed an active table after nine stereo calls at each size. Output on the next call was bit-identical to the continuous baseline and differed from a cold restart. Reset preserved model removal. The offline switch can step in level. Use fresh bypass for rollback and never connect this experiment to live output.
- Eight impulse positions at both call sizes and in both modes had one nonzero sample at lag zero, with no tail. Reset, mixed partitioning, stereo versus independent mono, silent channels, extreme levels, invalid samples, lengths and state preservation passed. The steady 1/64 FS control had at least 12.041 dB attenuation on hop 21 against a 6 dB requirement.
- The binary64 comparison covered 16 cells and six exact threshold cases with distinct test weights. Maximum sample errors were 1.575 × 10⁻⁷ FS or less for the baseline and 6.612 × 10⁻⁸ FS or less for the table against a 2 × 10⁻⁶ FS limit.

## Timing and resources

The [timer](M5.md#reproduce-the-tests-and-timing) ran twice on Windows 11 x64, Intel Core i5-12600KF, Rust 1.101.0 Release. Each row used the same generated interleaved stereo noise, seed `0x41480003`, with a 24,000-frame warmup and 1,440,000 measured frames (30 s of audio). The workload ran unpaced. Wall time covers the measured loop. Each call includes block validation. File I/O, setup, training and sorting are outside the timed calls. A miss means a call took at least 1000 µs for 48 frames or 2000 µs for 96.

| Run | Path | Frames/call | Calls | Wall (ms) | Median (µs) | p95 (µs) | p99 (µs) | Worst (µs) | Misses |
| ---: | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 1 | Bypass | 48 | 30,000 | 2.8877 | 0.1 | 0.1 | 0.1 | 0.8 | 0 |
| 1 | Denoise | 48 | 30,000 | 6.1065 | 0.2 | 0.2 | 0.2 | 6.4 | 0 |
| 1 | Model | 48 | 30,000 | 10.7524 | 0.3 | 0.4 | 0.4 | 38.6 | 0 |
| 1 | Bypass | 96 | 15,000 | 2.3949 | 0.1 | 0.2 | 0.2 | 6.5 | 0 |
| 1 | Denoise | 96 | 15,000 | 9.1761 | 0.6 | 0.7 | 0.8 | 10.5 | 0 |
| 1 | Model | 96 | 15,000 | 10.2719 | 0.6 | 0.9 | 1.0 | 23.1 | 0 |
| 2 | Bypass | 48 | 30,000 | 2.8904 | 0.1 | 0.1 | 0.1 | 7.1 | 0 |
| 2 | Denoise | 48 | 30,000 | 6.1039 | 0.2 | 0.2 | 0.3 | 8.0 | 0 |
| 2 | Model | 48 | 30,000 | 8.8303 | 0.2 | 0.4 | 0.5 | 89.5 | 0 |
| 2 | Bypass | 96 | 15,000 | 1.9882 | 0.1 | 0.1 | 0.2 | 9.6 | 0 |
| 2 | Denoise | 96 | 15,000 | 6.0368 | 0.3 | 0.5 | 0.6 | 84.7 | 0 |
| 2 | Model | 96 | 15,000 | 8.7546 | 0.4 | 0.6 | 3.0 | 48.2 | 0 |

Independent checks of both local traces reproduced call order, nearest-rank percentiles, worst times and zero misses across 270,000 calls. Short intervals show 0.1 µs timer granularity. This sample cannot exclude scheduling stalls or resolve earlier [M3](M3-REPORT.md#host-execution-time) and [M4](M4-REPORT.md#timing-and-resources) misses.

Host stream storage was 4 bytes for bypass and 40 bytes for either M5 mode, including room for the 16 weights and warm fallback state. The model file is 20 bytes. Each caller-owned stereo span holds 384 or 768 bytes. The [bounded-work review](M5.md#processing-and-fallback) found no per-call allocation, waiting, audio queue or model I/O. Sample lag is zero but analysis needs the complete 1 ms hop inside a 1 or 2 ms block. Device buffering, physical delay, underruns, overruns, stack high-water mark, firmware footprint and board power were not measured. No device or firmware ran.

## Reproduction and integration

Start from a fresh checkout of [`6f57c39`](https://github.com/ananwanan/AnovaHear/commit/6f57c39e4b0f65c5c68b9bfe5794cebfa2ea7c464185c4e0b7ef071faf462cfd). Follow the [build checks](M0.md#clean-checkout), [training and tone commands](M5.md#run-one-file), [speech comparison](M5.md#reproduce-the-speech-comparison) and [timing steps](M5.md#reproduce-the-tests-and-timing). The clean Windows clone and development checkout regenerated the same 11 reference inputs and [AHM1 fingerprint](M5.md#model-provenance-and-shape). Local CPython 3.14.7 used NumPy 2.5.4, SciPy 1.18.1 and eSpeak NG 1.52.0 via espeakng-loader 0.2.4. The comparison JSON matched byte for byte (SHA-256 `adc5ee0f1f772b781a2e14beefeccaf2ec4031461e27ff901c4caeeaeb6ac812`). Audio and derived sample files stayed local.

| Host | Rust / Cargo | C++ | CMake / Ninja | Workspace | Release core and lab | Release CTest |
| --- | --- | --- | --- | ---: | ---: | ---: |
| Local Windows 11 x64 | 1.101.0 | MSVC 19.52.37032.0 | 4.5.0 / 1.13.2 | 66/66 | 59/59 | 6/6 |
| [Actions Windows Server 2025](https://github.com/ananwanan/AnovaHear/actions/runs/52123488168/job/161173528221) | 1.100.1 | MSVC 19.52.37032.0 | 4.5.0 / 1.13.2 | 66/66 | 59/59 | 6/6 |
| [Actions Ubuntu 26.04.1](https://github.com/ananwanan/AnovaHear/actions/runs/52123488168/job/161173528672) | 1.100.1 | GNU 15.2.0 | 4.5.1 / 1.13.2 | 66/66 | 59/59 | 4/4 |

Formatting, Clippy with warnings denied, the Release static library and device-free C++ checks passed. Both host jobs rebuilt the model and verified a real model run on the generated tone. The [Cortex-M job](https://github.com/ananwanan/AnovaHear/actions/runs/52123488168/job/161173528599) and local check compiled the Release core for `thumbv7em-none-eabihf`. The speech matrix and unpaced timing ran locally only.

## Remaining risks

- **Failed quality criteria.** The optional model missed the incremental target at both placements and regressed in noise. Both processors weakened quiet speech. Keep them disabled by default.
- **Unverified speech outcomes.** One synthetic voice with altered timing cannot represent independent natural speakers, rooms or reverberation. Recognition, listening effort and benefit were never tested.
- **Blocked physical evidence.** [M2 hardware acceptance](M2-REPORT.md#physical-acceptance) still needs a wired trace, a 30-minute run, disconnect mute, recovery, physical delay and a placement comparison. Start with a protected isolated load, independent mute and simultaneous two-channel reference measurement on the bypass route. No listener should be connected.
