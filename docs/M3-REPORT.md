# M3 validation record

**2026-12-27** · [Frozen protocol `0c5f9a0`](https://github.com/ananwanan/AnovaHear/commit/0c5f9a07b67c713013e656de4525942b7bb6f480f2b5c990ebc7ba58bb634bf2) · [Implementation `8f1dba2`](https://github.com/ananwanan/AnovaHear/commit/8f1dba2e77e7b26331b6400cc07c54753787d5dce332f3414964acb3850847df) · [Actions run 52114594274](https://github.com/ananwanan/AnovaHear/actions/runs/52114594274) · [Milestone register](MILESTONES.md#m3-filter-bank-and-compression)

**Decision.** Retain the two-band processor as an opt-in offline experiment. The [predeclared signal tests](VALIDATION.md#m3-numerical-protocol) passed without changing a limit. Keep bypass as the default. Full-scale impulses exceeded 1 FS with compression and an exploratory timing run missed block periods. Keep the candidate disconnected from physical output.

## Acceptance evidence

| Criterion | Evidence | Decision |
| --- | --- | --- |
| Configurable split and unity sum | [Impulse transfer and reconstruction](#reconstruction-and-delay) at multiple crossovers. The asymmetric gain test changes the measured transfer with the split. | Pass |
| Channel isolation and continuity | [Numerical fixtures](../crates/anovahear-core/tests/acceptance.rs) in both stereo directions. [Independent streams](../crates/anovahear-core/tests/multiband.rs) compare distinct left/right settings against two mono processors with mixed partitions and resets. | Pass, zero leakage and exact replay |
| Group delay | Impulse peak, sweep correlation and 160 phase intervals per unity impulse. | Pass, 32 frames |
| Steady gain, attack, release and overshoot | [Two level sequences](#compression) against the analytical curve and independent double-precision model. | Pass for both bands |
| Faults and file integration | Invalid configurations, lengths, overflow, non-finite and out-of-range samples, unchanged history on rejection, debug redaction, reset, headroom and [CLI output checks](../crates/anovahear-lab/tests/cli.rs). | Pass |
| Deviations and limits | [Raw and aligned errors](#reconstruction-and-delay), level and peak differences, [execution times](#host-execution-time) and hardware gaps below. | Published |

All signals were generated locally at 48 kHz. The numerical fixtures have no random seed. Bypass was bit exact. The bank ran each numerical fixture with 48, 96 and again 48 frames per call, resetting between runs. Each pair of outputs matched bit for bit on its host. Measurements below use Windows x64 Release. The core comparisons retain the entire output including startup and tail with no gain correction. No microphone, speech, listener, audio device, load or acoustic calibration was involved.

## Reconstruction and delay

The 192-frame impulse has value +1 FS at frame 47. The 48,096-frame sweep contains one second of `0.75 × sin(2π(20t + 9990t²))` with time in seconds followed by 96 zero frames. Each ran in one stereo channel with silence in the other, then with channels reversed. Both directions yielded the same metrics. Every inactive sample was zero in unity and WDRC.

All unity impulse peaks and all sweep correlation maxima over lags 0–64 were unique at 32 frames (0.666667 ms). The largest absolute group-delay deviation was 1.06 × 10⁻¹² frame over 125 Hz intervals from DC through 20 kHz. Peak differences from immediate bypass were 1 FS for the impulse and 1.49998701 FS for the sweep. After delaying bypass by 32 frames, impulse error was zero throughout. The first two error columns below compare unity with that delayed reference. The last column compares the two bank modes without further alignment.

| Split (Hz) | Sweep max error (FS) | Sweep RMS error (FS) | WDRC impulse peak (FS) | WDRC sweep peak (FS) | Max absolute sweep difference from unity with WDRC (FS) |
| --- | --- | --- | --- | --- | --- |
| 1500 | 5.96046 × 10⁻⁸ | 2.49029 × 10⁻⁹ | 1.44975913 | 0.29451188 | 0.66241789 |
| 3000 | 5.96046 × 10⁻⁸ | 2.32566 × 10⁻⁹ | 1.48535311 | 0.29405919 | 0.65816784 |
| 10000 | 5.96046 × 10⁻⁸ | 2.34049 × 10⁻⁹ | 1.65534163 | 0.29406139 | 0.68250602 |

To distinguish a real split from a simple delay, the mono impulse test attenuated the high band by 6.0206 dB with both ratios at 1:1. Measured magnitudes 3000 Hz below, at and 3000 Hz above the crossover were 0.99999997, 0.74993019 and 0.49991903 at the 3000 Hz split. At the 6000 Hz split they were 1.00005862, 0.74998591 and 0.49991502. The largest absolute deviation from 1, 0.75 and 0.5 was 0.00008498.

A supplemental local cross-check used Python 3.14.7 and NumPy 2.5.4 on the saved stereo sweeps. For offsets `k = −32…32`, normalize `np.sinc(2 * split_hz * k / 48000) * np.blackman(65)` by its sum. Convolve with the active input in binary64, keep the first 48,096 samples and subtract from the 32-frame delayed input for the high band. Apply the [two detector laws](VALIDATION.md#m3-numerical-protocol) in double precision and sum. Maximum absolute WDRC differences were 3.12 × 10⁻⁷, 3.75 × 10⁻⁷ and 4.32 × 10⁻⁷ FS in ascending split order. This was an additional observation outside the frozen gates.

## Compression

The [synthetic preset](M3.md#processor-contract) at 3000 Hz ran on two mono sequences, DC and alternating sign at 24 kHz. Each had six 28,800-frame levels followed by 28,800 frames of silence, totaling 201,600 frames or 4.2 seconds. These signals hold the detector input magnitude nearly constant in the selected band. They do not represent speech. Each measurement averages the last 48 output magnitudes before the next input transition, then converts to dBFS.

| Input (dBFS) | Low target (dBFS) | Low measured (dBFS) | High target (dBFS) | High measured (dBFS) |
| --- | --- | --- | --- | --- |
| −60 | −54 | −53.999999 | −57 | −57.000002 |
| −42 | −36 | −36.000002 | −39 | −39.000003 |
| −36 | −33 | −33.000000 | −33 | −33.000008 |
| −30 rising | −30 | −30.000001 | −31 | −31.000014 |
| −12 | −21 | −20.999998 | −25 | −25.000064 |
| −30 falling | −30 | −30.000001 | −31 | −31.000267 |

The largest static error was 0.00026722 dB on the high-band return to −30 dBFS. At −12 dBFS the measured outputs were about 9 and 13 dB below bypass respectively. Both outputs were exactly silent from 64 frames after the final input transition.

The level test inverts measured gain above the knee to recover the envelope on −30 → −12 → −30 dBFS. It searches after the FIR transient, counting from the aligned edge to the first crossing of 1 − exp(−1) of the change. Overshoot includes the FIR edge and uses the analytical −12 dBFS plateau output as reference. The separate model evaluates all 65 taps in binary64, uses a weighted sum for the envelope and computes gain in dB.

| Band | Attack target / measured (ms) | Release target / measured (ms) | Peak (FS) | Overshoot model / measured (dB) | Max sample error vs model (FS) |
| --- | --- | --- | --- | --- | --- |
| Low | 5 / 5.000000 | 25 / 25.041667 | 0.28722411 | 10.1644181 / 10.1644180 | 8.624021 × 10⁻⁸ |
| High | 10 / 10.000000 | 50 / 50.020833 | 0.23682611 | 12.4885911 / 12.4885915 | 6.243586 × 10⁻⁸ |

The release crossings were two and one sample late respectively. Overshoot agreed with the model within 0.000001 dB. Substantial overshoot still occurs while gain reduction builds. The below-full-scale criterion applies only to these level sequences. The isolated impulses above show why the compressor cannot act as an output limiter.

## Host execution time

The [Release timer](../crates/anovahear-core/examples/timing.rs) used interleaved stereo noise on a Windows 11 x64 host, build 26300, Intel Core i5-12600KF. Start at seed `0x41480003`, advance by `s = 1664525 × s + 1013904223` modulo 2³² per sample and divide the upper 16 bits by 32768 before subtracting 1. Each path takes the same 24,000 warm-up frames and 1,440,000 measured frames (30 seconds of signal). Bank modes use a 3000 Hz split. A miss is a call taking at least 1 ms for 48 frames or 2 ms for 96 frames.

The table reports the clean checkout of `8f1dba2`. Wall time includes loop bookkeeping. The remaining times are per call, including timer overhead. Nearest-rank percentiles, maxima and misses were independently recomputed from all 135,000 local trace rows. Timer granularity limits interpretation of the short bypass calls.

| Mode | Frames/call | Calls | Wall (ms) | Median (µs) | p95 (µs) | p99 (µs) | Worst (µs) | Misses |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Bypass | 48 | 30,000 | 3.0783 | 0.1 | 0.1 | 0.1 | 15.5 | 0 |
| Unity | 48 | 30,000 | 37.0326 | 1.2 | 1.3 | 1.3 | 11.4 | 0 |
| WDRC | 48 | 30,000 | 167.3744 | 5.5 | 5.6 | 5.9 | 104.2 | 0 |
| Bypass | 96 | 15,000 | 1.9920 | 0.1 | 0.1 | 0.2 | 8.3 | 0 |
| Unity | 96 | 15,000 | 35.9369 | 2.4 | 2.4 | 2.6 | 47.6 | 0 |
| WDRC | 96 | 15,000 | 165.8495 | 10.9 | 11.0 | 13.1 | 72.9 | 0 |

**Missed engineering target in an earlier development run.** During concurrent work on this host the same unpaced fixture produced 10 and 6 WDRC misses at 48 and 96 frames, with maxima of 20.6669 and 22.2390 ms. Unity missed once at each size (3.5042 and 18.6912 ms). Bypass missed none. Wall-clock data cannot isolate the cause. The clean repeat leaves the earlier misses unresolved. Before considering a live candidate, investigate stalls with scheduling traces and measure the entire paced route under representative load.

Stream storage on this host was 4 bytes for bypass and 768 bytes for either bank mode, excluding caller buffers. The [bounded processing review](M3.md#processor-contract) found no allocation or waits in the sample path. The timer stores measurements on the host and writes them after each loop. No device callbacks ran, so underruns, overruns, physical delay and sustained wired performance were not measured. Target stack high-water mark, flash and board execution remain unverified.

## Reproduction and integration

A local `git clone --no-local --single-branch --branch feat/m3 . <new-directory>` started at the linked implementation with no build artifacts. To repeat later, check out `8f1dba2` in the new directory. Run the [shared checks](M0.md#clean-checkout), [numerical and timing commands](M3.md#verify-the-processor) and [three file experiments](M3.md#compare-three-files). Raw generated outputs and timings stayed under ignored local build paths. The clone ended with clean Git status.

| Host | Rust / Cargo | C++ | CMake / Ninja | Workspace | Release core and lab | Release CTest |
| --- | --- | --- | --- | --- | --- | --- |
| Local Windows x64, PowerShell 7.7 | 1.101.0 | MSVC 19.52.37032.0 | 4.5.0 / 1.13.2 | 45/45 | 38/38 | 6/6 |
| [Actions Windows Server 2025](https://github.com/ananwanan/AnovaHear/actions/runs/52114594274/job/161145172869) | 1.100.1 | MSVC 19.52.37032.0 | 4.5.0 / 1.13.2 | 45/45 | 38/38 | 6/6 |
| [Actions Ubuntu 26.04.1](https://github.com/ananwanan/AnovaHear/actions/runs/52114594274/job/161145172569) | 1.100.1 | GNU 15.2.0 | 4.5.1 / 1.13.2 | 45/45 | 38/38 | 4/4 |

Formatting, Clippy with warnings denied and the Release static library passed on each host. The workspace includes 16 core, 7 FFI and 22 lab tests. The [Cortex-M job](https://github.com/ananwanan/AnovaHear/actions/runs/52114594274/job/161145172979) and local Release build compiled the core for `thumbv7em-none-eabihf`. Neither ran firmware. Development Clippy findings about constant chunk sizes were fixed before the clean runs. Debug formatting now excludes filter and detector history.

The 2,065-frame mono tone retained its length in all three 48-frame runs. Bypass and unity WAVs matched the input byte for byte. WDRC changed the first window's 1500 Hz peak from 0.49999756 to 0.17269896 FS with zero saturations. Both bank modes used 44 calls, 32 flush frames and 15 padding frames. The CLI tests also reconstructed a 48,000-frame stereo impulse and sweep byte for byte at all three splits and both block sizes. An intentional full-scale final impulse in the 96-frame stereo WDRC test saturated one retained sample. Output and count matched across partitions.

All M3 exit criteria have results. To roll back an experiment, discard the candidate stream and run the same input in bypass. The [M2 physical criteria](M2-REPORT.md#physical-acceptance) remain open individually, including wired timing, 30-minute stability, disconnect mute, recovery, delay and microphone placement. The next physical check requires an isolated load, independent mute and a simultaneous reference measurement using the existing bypass route. No software result establishes acoustic protection or listener benefit.
