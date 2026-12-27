# M4 validation record

**2026-12-27** · [Frozen protocol `cb8078a`](https://github.com/ananwanan/AnovaHear/commit/cb8078a0bb2599fcc2047b0224b03c49bc763e6f09ff8ef5bb82131cce46a1b4) · [Processor `dedcee7`](https://github.com/ananwanan/AnovaHear/commit/dedcee7652d84ab33bfd075adc0efb59bccdb67b40d1f4b1895147b5274abcc7) · [Reproduction](M4.md#reproduce-the-measurements) · [Milestone register](MILESTONES.md#m4-frequency-lowering)

**Decision — disable for live use.** Preserve the candidate for explicit offline comparisons only. Two nearby components collapsed into one line or almost cancelled. All nine tested pairs of synthetic Mandarin syllables had smaller high-band centroid gaps. The algorithm adds 10.667 ms before device buffering. Return to immediate bypass by omitting `--mode nfc` and its two settings. No listener outcome can be inferred.

## Acceptance evidence

| Question | Observation | Result |
| --- | --- | --- |
| Does energy move as intended? | [Five tones and 19 sweep points](#mapping-and-sweep) matched the power law within the frozen limits. | Pass |
| What changes below the transition and at block boundaries? | [Three lower tones, six impulses and a pulse](#lower-bands-and-boundaries), reset and mixed partitions. The analysis window smears transients even with identical output across call sizes. | Pass for continuity and lower-band limits, transient regression recorded |
| Can the processor preserve two nearby cues? | [Equal and opposite signs](#nearby-tones) produced a single line and near silence respectively. | Failed separation |
| What happens to permitted Mandarin material? | [Eleven locally synthesized probes](#mandarin-comparison) had small lower-band changes and no clipping. All nine within-group centroid gaps shrank. | Comparison reproduced, separation regressed |
| Is this a live candidate? | [Delay, call times and storage](#timing-and-resources), plus clipping on extreme files. | Reject for live use |
| Is rollback available? | The [CLI](M4.md#compare-the-same-input) defaults to bypass. All reference comparisons were bit exact. The C ABI and Windows route remain bypass-only. | Pass |

The [published criteria](VALIDATION.md#m4-numerical-protocol) cover the comparison and the decision. They allow a negative result. The observations below use Windows x64 Release, 48 kHz mono unless stated. The only change from bypass is frequency compression with T = 3000 Hz and R = 2 unless specified. No WDRC, level matching, playback, device, acoustic calibration or human evaluation was involved.

## Mapping and sweep

The [numerical tests](../crates/anovahear-core/tests/lowering.rs) use deterministic binary32 fixtures with no random seed. They append at least 1024 zeros to complete 96-frame blocks. The comparisons retain the full causal output locally, align the candidate by 512 frames for analysis and use a separate binary64 direct DFT on 1024-frame periodic Hann windows. All raw outputs were finite and identical bit for bit across 48, 96 and repeated 48-frame calls with resets.

For each 4800-frame sine, measure the center window. Peak level changed by less than 0.000001 dB from 0.5 FS in every case. Residuals at the input frequency are relative to the corresponding bypass peak.

| Input (Hz) | T (Hz) | R | Law (Hz) | Measured (Hz) | Original line (dB) |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 6000 | 3000 | 2 | 4242.641 | 4218.75 | −146.92 |
| 12000 | 3000 | 2 | 6000.000 | 6000.00 | −171.78 |
| 18000 | 3000 | 2 | 7348.469 | 7312.50 | −165.81 |
| 12000 | 6000 | 2 | 8485.281 | 8531.25 | −176.21 |
| 12000 | 3000 | 3 | 4762.203 | 4781.25 | −171.22 |

An additional phase check compared every steady output sample with a 0.5 FS sine at the nearest 93.75 Hz grid point to the predicted frequency, with the same initial phase. Maximum absolute error was 8.95 × 10⁻⁸ FS or less. This covers hop seams including shifts requiring a quarter turn per hop.

The two-second chirp is `0.5 × sin(2π(240t + 4800t²))` with t in seconds. Inspect every 100 ms through 1.9 s. The largest bypass deviation from instantaneous frequency was 22.5 Hz. The largest candidate deviation from the law was 64.029 Hz at 1.7 s. Peak amplitudes ranged from 0.393827 to 0.438304 FS in bypass and 0.293273 to 0.474539 FS in NFC. The level dip near the transition is visible even with a passing frequency result.

| Time (s) | Instantaneous (Hz) | Bypass (Hz) | Law (Hz) | NFC (Hz) | Peak FS, bypass → NFC |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 0.1 | 1200 | 1218.750 | 1200.000 | 1218.750 | 0.406805 → 0.406805 |
| 0.3 | 3120 | 3140.625 | 3059.412 | 3093.750 | 0.400546 → 0.293273 |
| 0.6 | 6000 | 6000.000 | 4242.641 | 4218.750 | 0.438304 → 0.431564 |
| 1.0 | 9840 | 9843.750 | 5433.231 | 5390.625 | 0.436989 → 0.374338 |
| 1.3 | 12720 | 12703.125 | 6177.378 | 6234.375 | 0.412571 → 0.328605 |
| 1.7 | 16560 | 16546.875 | 7048.404 | 6984.375 | 0.422512 → 0.404043 |
| 1.9 | 18480 | 18468.750 | 7445.804 | 7453.125 | 0.426634 → 0.404612 |

## Lower bands and boundaries

For three 4800-frame 0.5 FS sines, exclude 512 frames at each end. Compare every remaining sample and the first difference across 48-frame input and causal output boundaries (including 96-frame boundaries) and 128-frame hops. Differences are in FS.

| Input (Hz) | Max aligned error | Max seam difference error |
| ---: | ---: | ---: |
| 1500 | 5.96 × 10⁻⁸ | 2.95 × 10⁻⁸ |
| 2718.75 | 8.94 × 10⁻⁸ | 8.94 × 10⁻⁸ |
| 2906.25 | 1.49 × 10⁻⁷ | 8.70 × 10⁻⁸ |

A Gaussian pulse of unit peak at frame 1024 with standard deviation 24 frames gave a 512-frame peak lag. A broadband impulse changes shape. Each row below uses one +1 FS impulse in 960 frames before tail padding. Bypass peaks at the input frame, with silence on either side. The last two columns measure the largest absolute samples strictly before and after the **aligned** frame. No output preceded the actual causal input. Impulse peaks need not follow the low-frequency lag.

| Input frame | Peak lag (frames) | Absolute peak (FS) | Before (FS) | After (FS) |
| ---: | ---: | ---: | ---: | ---: |
| 815 | 514 | 0.193026 | 0.110582 | 0.193026 |
| 816 | 515 | 0.187316 | 0.081954 | 0.187316 |
| 863 | 513 | 0.218657 | 0.103634 | 0.218657 |
| 864 | 512 | 0.176343 | 0.151362 | 0.158910 |
| 895 | 514 | 0.172123 | 0.171673 | 0.172123 |
| 896 | 514 | 0.130610 | 0.115106 | 0.130610 |

The [state tests](../crates/anovahear-core/tests/frequency.rs) verified zero leakage in silent lanes, independent interleaved streams, exact replay after reset with mixed calls, finite extreme settings and complete tail clearance. Invalid formats, ratios, transitions, lengths, overflow and non-finite or out-of-range samples were rejected with the expected output policy and no history change. Debug output excluded signal state.

## Nearby tones

Add or subtract 0.25 FS sines at 11906.25 and 12187.5 Hz. The reference resolves both lines at 0.25 FS. Both destinations round to bin 64 of 512. Each input line fell below 10⁻⁹ FS in the output. The central DFT window measures line amplitude. RMS uses all 3776 steady frames, which contain a fractional number of beat periods.

| Sign of second tone | Strongest output line (Hz) | Amplitude at 6000 Hz (FS) | Bypass RMS (FS) | NFC RMS (FS) | Change (dB) |
| --- | ---: | ---: | ---: | ---: | ---: |
| Positive | 6000 | 0.500000 | 0.250587 | 0.353553 | +2.9899 |
| Negative | 5906.25 | 5.02 × 10⁻⁹ | 0.249362 | 1.41 × 10⁻⁸ | −144.9419 |

The positive pair failed separation even though the RMS change stayed just below 3 dB. The negative pair also failed the level criterion. Its largest residual was only 7.61 × 10⁻⁹ FS. The regression test pins this failure mode to prompt review if the mapping changes.

## Mandarin comparison

The [paired example](M4.md#compare-the-same-input) kept all 12,774 frames of the s probe. In the inspection window starting at frame 1024, the strongest line moved from 5015.625 Hz at 0.00914 FS to 3937.5 Hz at 0.01222 FS. The saved candidate used 277 calls of 48 frames, 512 flush frames and 10 padding frames.

The [fixture record](M4-FIXTURES.md) identifies the engine, original tone-1 syllable construction, seed, resampling, lengths and PCM hashes. These are eleven permitted, locally synthesized mono probes from one voice, totaling 257,951 frames (5.374 s). The original 22.05 kHz synthesis carries no source information above 11025 Hz. Each row measures the **whole syllable** or sequence, including any silence. The labels refer to onsets. The vowel contexts vary. The sequence is a connected synthetic probe with no sentence-level interpretation.

The [comparison script](../scripts/m4_compare.py) ran 44 file experiments. It checked identical input hashes and lengths, bit-exact bypass and byte-identical PCM16 results with matching saturation counts across partitions. The lab trimmed 512 frames from the candidate, with no other alignment or gain correction. All 11 pairs had zero saturated codes. Separate [short-file tests](../crates/anovahear-lab/tests/cli.rs) with repeating full-scale codes +32767, +32767, −32768, −32768, −32768 produced 0, 20 and 217 saturated samples at 1, 49 and 511 input frames on this host. File saturation provides no physical protection.

Calculate unscaled squared DFT magnitudes with a 1024-sample periodic Hann, 512-frame stride and zero extension. Include all windows overlapping the file with centers at multiples of 512 starting at zero. Double interior one-sided powers, sum over time, then sum bins by band with inclusive lower boundaries. Band changes are 10 log10 of candidate over bypass power. RMS changes use 20 log10 of the full-file amplitude ratio. Centroids weight bin frequency by power at and above 3000 Hz. All peaks are absolute PCM16 amplitudes divided by 32768.

| Probe | Below 2500 (dB) | 2500–3000 (dB) | 3000–6000 (dB) | ≥6000 (dB) | RMS (dB) | Centroid (Hz), off → on | Peak (FS), off → on |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| s | +0.000011 | +0.002 | +0.884 | −39.057 | −0.102 | 5260.08 → 3847.22 | 0.16922 → 0.19147 |
| sh | −0.000013 | +0.009 | +0.794 | −37.464 | +0.060 | 3451.59 → 3195.78 | 0.20898 → 0.25192 |
| x | +0.000011 | −0.004 | −1.711 | −43.459 | −0.205 | 4088.05 → 3508.62 | 0.21994 → 0.24402 |
| z | −0.000011 | +0.003 | −0.262 | −45.712 | −0.081 | 4738.40 → 3850.45 | 0.17273 → 0.18015 |
| zh | −0.000003 | +0.004 | −0.343 | −45.195 | −0.043 | 3740.96 → 3289.69 | 0.20920 → 0.25085 |
| j | +0.000012 | −0.004 | −2.573 | −42.356 | −0.173 | 3465.01 → 3222.24 | 0.22049 → 0.21594 |
| c | +0.000001 | +0.001 | +0.506 | −37.471 | −0.040 | 4650.11 → 3646.40 | 0.17245 → 0.18893 |
| ch | +0.000006 | +0.007 | +0.546 | −40.710 | +0.026 | 3579.31 → 3240.75 | 0.20935 → 0.22458 |
| q | +0.000005 | −0.003 | +0.523 | −41.233 | −0.012 | 4137.58 → 3450.36 | 0.22018 → 0.25641 |
| Vowel | +0.000009 | <0.001 in magnitude | −0.391 | −32.058 | −0.005 | 3632.91 → 3274.48 | 0.34042 → 0.37415 |
| Sequence | +0.000003 | <0.001 in magnitude | −0.593 | −39.938 | −0.079 | 4142.90 → 3497.88 | 0.33575 → 0.38586 |

Neither lower band crossed the 1 dB flag. The largest change in 2500–3000 Hz was +0.00867 dB for sh. No overall level change exceeded 3 dB. Energy above 6000 Hz fell for every probe. The 3000–6000 Hz change ranged from −2.573 to +0.884 dB. Moving peaks down did not guarantee greater energy in the destination band.

| Pair | Absolute centroid gap (Hz), off → on | Pair | Gap (Hz), off → on | Pair | Gap (Hz), off → on |
| --- | ---: | --- | ---: | --- | ---: |
| s / sh | 1808.49 → 651.44 | z / zh | 997.43 → 560.75 | c / ch | 1070.81 → 405.64 |
| s / x | 1172.03 → 338.60 | z / j | 1273.39 → 628.20 | c / q | 512.53 → 196.04 |
| sh / x | 636.46 → 312.84 | zh / j | 275.96 → 67.45 | ch / q | 558.27 → 209.60 |

Compute gaps before rounding centroids. All nine pairs triggered the reduced-separation flag. The smallest remaining gap was 67.45 Hz for zh / j. These whole-file spectra cannot resolve consonant identification, natural speech quality, listening effort or clinical benefit.

## Timing and resources

Two runs of the [Release timer](../crates/anovahear-core/examples/timing.rs) used Windows 11 x64 build 26300 on an Intel Core i5-12600KF. The input was identical synthetic interleaved stereo noise. Start at `0x41480003`, iterate `s = 1664525 × s + 1013904223` modulo 2³² per sample, divide the upper 16 bits by 32768 and subtract 1. Each mode used 24,000 warm-up frames then 1,440,000 measured frames (30 s of signal). Runs were unpaced. Wall time includes loop bookkeeping. Per-call times include timer overhead. A miss means elapsed time ≥1 ms for 48 frames or ≥2 ms for 96 frames.

| Run | Mode | Frames/call | Calls | Wall (ms) | Median (µs) | p95 (µs) | p99 (µs) | Worst (µs) | Misses |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 1 | Bypass | 48 | 30,000 | 3.9533 | 0.1 | 0.2 | 0.4 | 11.4 | 0 |
| 1 | NFC | 48 | 30,000 | 239.8052 | 0.3 | 20.4 | 27.0 | 5238.8 | 6 |
| 1 | Bypass | 96 | 15,000 | 3.0263 | 0.1 | 0.3 | 0.5 | 19.6 | 0 |
| 1 | NFC | 96 | 15,000 | 283.7778 | 17.9 | 21.9 | 36.2 | 17202.3 | 7 |
| 2 | Bypass | 48 | 30,000 | 3.7691 | 0.1 | 0.1 | 0.4 | 14.2 | 0 |
| 2 | NFC | 48 | 30,000 | 422.4297 | 0.3 | 21.5 | 70.7 | 14894.9 | 36 |
| 2 | Bypass | 96 | 15,000 | 13.7405 | 0.2 | 0.4 | 0.6 | 2079.2 | 1 |
| 2 | NFC | 96 | 15,000 | 417.3604 | 18.0 | 24.3 | 217.6 | 20794.0 | 16 |

**Host period target missed.** Both traces were retained locally. Independent recomputation checked call order, nearest-rank percentiles, worst times and misses across 180,000 rows per run including the two M3 modes. All 65 NFC misses occurred on calls crossing a transform hop. With 48-frame blocks only three calls in eight execute a transform. With 96 frames six in eight do. This explains why the medians sample different workloads. It does not identify the cause of the long stalls. Bypass also missed once. Timer resolution limits short-call measurements. A scheduling trace under paced load would be needed to distinguish computation from preemption. The timer also observed unity and WDRC misses, consistent with the [open M3 timing question](M3-REPORT.md#host-execution-time).

The 512-frame **signal delay** of 10.667 ms exceeds the 5 ms wired goal and 10 ms initial embedded target even before capture and playback. Host stream storage was 16,424 bytes for NFC and 4 for bypass, excluding caller buffers and stack. The [bounded-work review](M4.md#processor-and-boundaries) found no allocation or waits in processing. No real device callbacks ran. Underruns, overruns, stack high-water mark, firmware size, physical delay and board execution were not measured.

## Reproduction and integration

Start with a new checkout of [`f7740d1`](https://github.com/ananwanan/AnovaHear/commit/f7740d1da0cd586610b041b8ea59d6b736428b55eef72c05e308ff4bc7613950) and use the [shared checks](M0.md#clean-checkout), [fixture generation](M4-FIXTURES.md#generate-locally), [paired lab commands](M4.md#compare-the-same-input) and [numerical, timing and speech commands](M4.md#reproduce-the-measurements). Choose a new trace directory for the repeat. No raw audio was committed or uploaded.

The [first CI run](https://github.com/ananwanan/AnovaHear/actions/runs/52117403720) failed both host jobs on Clippy's `manual_is_multiple_of` diagnostic in the seam test. Cortex-M compiled. Replacing modulo checks with `is_multiple_of` changed only the test expression. No algorithm or tolerance changed. Clippy passed locally on 1.100.0 and 1.101.0. The [corrected run](https://github.com/ananwanan/AnovaHear/actions/runs/52117633514) passed all three jobs.

The local Windows check started with a clean clone of `dedcee7` and no build artifacts. It ran the full integration and timing pass, fast-forwarded to `f7740d1` and repeated formatting, lint, both Rust suites, CTest, Cortex-M compilation and the numerical comparison. The measurement lines matched. Run 2 used the corrected checkout. The regenerated Mandarin files matched the reference digests. The comparison JSON matched the development run byte for byte. The clone ended with clean status.

| Host | Rust / Cargo | C++ | CMake / Ninja | Workspace | Release core and lab | Release CTest |
| --- | --- | --- | --- | ---: | ---: | ---: |
| Local Windows x64, PowerShell 7.7 | 1.101.0 | MSVC 19.52.37032.0 | 4.5.0 / 1.13.2 | 56/56 | 49/49 | 6/6 |
| [Actions Windows Server 2025](https://github.com/ananwanan/AnovaHear/actions/runs/52117633514/job/161154851875) | 1.100.1 | MSVC 19.52.37032.0 | 4.5.0 / 1.13.2 | 56/56 | 49/49 | 6/6 |
| [Actions Ubuntu 26.04.1](https://github.com/ananwanan/AnovaHear/actions/runs/52117633514/job/161154851547) | 1.100.1 | GNU 15.2.0 | 4.5.1 / 1.13.2 | 56/56 | 49/49 | 4/4 |

The workspace has 25 core, 7 FFI and 24 lab tests. Host checks include the Release static library, C++17 consumer and device-free stream tests. The [Cortex-M job](https://github.com/ananwanan/AnovaHear/actions/runs/52117633514/job/161154851909) and local build compiled the Release core for `thumbv7em-none-eabihf`. The Python comparisons and timing were local only.

## Remaining risks

Before reconsidering this candidate, compare a shorter window and a collision policy on the same signed pair, sweep and Mandarin fixtures. Recheck lower-band leakage, onset smearing and delay. Resolve host period misses separately. The single synthetic voice leaves natural talkers, connected sentences, recognition and listening benefit unverified.

The [M2 hardware checks](M2-REPORT.md#physical-acceptance) remain blocked. Wired timing, 30-minute stability, disconnect mute, recovery, loopback delay and microphone placement are all unverified. The next physical check requires an isolated protected load, independent mute and simultaneous reference measurement on the existing bypass route.
