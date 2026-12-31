# M2 validation record

For the later device-free preparation and still-open physical criteria, see the [2027-01-01 M6/M2 preparation record](M2-M6-PREP-REPORT.md). The measurements below retain their original scope and date.

**2026-12-27** · [Implementation `ad68cf5`](https://github.com/ananwanan/AnovaHear/commit/ad68cf5fe5dc7bbbc219754220b5b14967bbc7a22d74fd7be01ac248d553810d) · [Actions run 52111682372](https://github.com/ananwanan/AnovaHear/actions/runs/52111682372) · [Milestone register](MILESTONES.md#m2-windows-streaming)

Windows builds the event-driven WASAPI application. The host checks exercised its stream logic through memory endpoints, the real Rust ABI and generated signals. Only the device inventory query ran against Windows audio services. **No isolated bench was confirmed. No microphone capture or physical playback ran.** The [wired exit criteria](#physical-acceptance) remain open.

## Acceptance evidence

| Check | Observation | Decision |
| --- | --- | --- |
| Windows adapter and opt-in | The [format tests](../tests/cpp/m2_format.cpp) exercise mono, stereo, extended float, layout, bit depth, alignment, rate and PCM rejection. [CLI tests](../tests/cpp/m2_cli.cmake) require the usage exit before device selection for nine invalid invocations. Local inventory found one capture and two render endpoints with stereo 48 kHz float mixes, with zero query errors. | Pass for compilation, argument handling, format checks and inventory. Endpoint initialization and routing unverified. |
| Stream order and isolation | [Bridge tests](../tests/cpp/m2_bridge.cpp) process 90,000 batches of 960 frames per configuration, mono/48 and stereo/96. Capture partitions are 383 + 1 + 576 and render partitions 267 + 693. The stereo fixture alternates the active channel, with negative zero on the other. | Pass. Bit equality for all 86,400,000 frames per configuration, no clamps or missing blocks. Deterministic clock. |
| Faults and recovery | [Session tests](../tests/cpp/m2_session.cpp) inject invalidation at read, input release, padding, write and output release. They also exercise cancellation, gaps, repeats, timestamps, malformed packets, starvation, deadline misses and timeout. The bridge tests additionally cover invalid samples, clamping, FIFO capacity and reset with a partial block. | Pass in simulation. A latched session cannot rearm. A new session starts silent and does not replay prior data. A deadline missed inside release cannot retract an earlier submission. |
| Accounting and statistics | [Trace tests](../tests/cpp/m2_trace.cpp) check known percentiles, capacity, first fault direction, excluded control events, clean-stop accounting, new destinations and existing directory refusal. | Pass. The clean-stop case reconciles 97 captured frames with 48 rendered, 48 queued and one pending frame. |
| Delay and placement analysis | [Analyzer tests](../crates/anovahear-lab/tests/cli.rs) include signed calibration, polarity inversion, drift, echoes, missing returns, clipping and a source level mismatch. | Pass for synthetic fixtures. Physical delay and microphone comparisons have no result. |

## Reproduction

A new local clone of the linked implementation started without `build/` or `target/`. Use `git clone --no-local --single-branch --branch feat/m2 . <new-directory>` from the repository, enter that clone and check out `ad68cf5`. Follow the [device-free commands](M2.md#build-and-verify-without-audio) and [instrument simulation](M2-MEASURE.md#verify-the-instrument-analysis-without-a-device). The Windows clone ended with clean Git status.

| Environment | Rust / Cargo | C++ compiler | CMake / Ninja | Workspace | Lab Release | Release CTest |
| --- | --- | --- | --- | --- | --- | --- |
| Local Windows 11 x64 build 26300, PowerShell 7.7 | 1.101.0 | MSVC 19.52.37032.0 | 4.5.0 / 1.13.2 | 33/33 | 19/19 | 6/6 |
| [Actions Windows](https://github.com/ananwanan/AnovaHear/actions/runs/52111682372/job/161135924908) | 1.100.1 | MSVC 19.52.37032.0 | 4.5.0 / 1.13.2 | 33/33 | 19/19 | 6/6 |
| [Actions Ubuntu](https://github.com/ananwanan/AnovaHear/actions/runs/52111682372/job/161135925209) | 1.100.1 | GNU 15.2.0 | 4.5.1 / 1.13.2 | 33/33 | 19/19 | 4/4 |

Each host passed formatting, Clippy with warnings denied, seven core tests, seven FFI tests, ten lab unit tests, nine CLI tests, the Release lab repeat and the Release FFI build. Linux runs the M0 consumer, bridge, session and trace tests. Windows adds format and CLI checks. Local and [hosted Cortex-M builds](https://github.com/ananwanan/AnovaHear/actions/runs/52111682372/job/161135925224) passed `cargo build --locked -p anovahear-core --lib --release --target thumbv7em-none-eabihf`. No board ran.

An initial MSVC syntax check exposed a missing Windows property-key definition. Including the endpoint API before the device property keys resolved the build. A development AddressSanitizer check exposed excessive stack use in a malformed-input test. Splitting its bridge instances across smaller cases resolved it. Those development failures did not recur in the clean Release checks.

## Timed memory simulation

One local Release run per block size used the stereo generator and [simulation settings](M2.md#build-and-verify-without-audio), seed `0x41480002`, 48 kHz float32 and fixed 480-frame requests. Change only the core block length. Require exact equality after one 480-frame silence prefix and zero reported faults. The clock here measures execution on the host with no pacing. No device, driver callbacks or physical loop were involved.

| Block frames | Timed region | Samples of time | Median (µs) | p95 (µs) | p99 (µs) | Max (µs) | Period (µs) | Misses |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 48 | Capture service | 180,000 | 2.6 | 3.6 | 5.2 | 163.1 | 10,000 | 0 |
| 48 | Render service | 180,001 | 1.4 | 2.1 | 3.0 | 181.0 | 10,000 | 0 |
| 48 | Rust ABI | 1,800,000 | 0.1 | 0.1 | 0.1 | 130.4 | 1,000 | 0 |
| 96 | Capture service | 180,000 | 4.1 | 5.2 | 19.4 | 1,274.2 | 10,000 | 0 |
| 96 | Render service | 180,001 | 2.7 | 3.1 | 9.2 | 1,025.7 | 10,000 | 0 |
| 96 | Rust ABI | 900,000 | 0.1 | 0.2 | 0.4 | 420.8 | 2,000 | 0 |

Each pass matched all 86,400,000 frames. Both queues peaked at 960 frames and ended empty. Both reports had `frame_balance_ok=1`, no capture gaps, discontinuities, timestamp errors, overruns, underruns, clamps or trace exhaustion. The measured running intervals were **0.9814425 s** and **1.4675863 s** respectively for 1,800 s of data. The two traces reserved 42,166,800 and 34,057,800 bytes before startup. Peak process memory and driver allocation were not measured. Review found fixed application buffers and no file operations, locks or dynamic growth inside servicing. The deadlines for actual callbacks remain unverified.

An independent Python 3.14.7 read of `blocks.csv` and `events.csv` checked 2,160,001 and 1,260,001 records respectively. It checked contiguous indices, positions in 480-frame increments per direction, initial silence, event order, errors and flags. Sorting each duration series and selecting zero-based index `(p * count - 1) // 100` at p = 50, 95, 99 and 100 reproduced every value above. Raw traces stay local. Short durations cluster at clock granularity and include timing overhead. One run cannot rank block sizes or establish a real-time guarantee.

## Synthetic instrument check

The generated 60,000-frame mono probe used seed `0x41484d32`. Its complete WAV SHA-256 was `e9d0e4f73d2161129f861524024fb574ec1a0f90ab4deea5587870d9d2aa61ad`. With a synthetic split at zero skew, all five A trials recovered the injected 288 frames exactly. Median and maximum were 6 ms, with zero range and zero last-minus-first drift. The tool reported 1 ms over 5 ms and no excess over 10 ms. The fixture deliberately exercises the target comparison. The real project's gap is unknown.

Changing the simulated divisor from four to two with the same source produced a median reference-relative difference of +6.020599913 dB. This agrees with the expected factor of two within 0.000001 dB. The 144-frame B delay was retained separately. These are generated levels and offsets. No acoustic measurement or speech evaluation took place.

## Physical acceptance

| Required observation | Result and missing evidence | Smallest next check |
| --- | --- | --- |
| Wired timing baseline | Blocked. No confirmed isolated load, independent mute, matched full-duplex route or instrument. Negotiated buffers, callback distributions and measured delay are unknown. | Verify the [bench setup](M2.md#start-an-isolated-bench-run) and collect a short baseline at each block size. |
| 30-minute stability | Unverified. No paced wired trace or external observation of dropped blocks. | Run the 1,800-second command uninterrupted. Reconcile the [trace](M2.md#read-a-trace), external reference, return and clock drift. Explain each interruption. |
| Disconnect mute | Unverified. No cable removal, transient record, time to silence or proof of no unintended route. | Monitor the isolated output through a separate [manual mute and disconnect test](M2.md#disconnect-and-recovery). |
| Recovery | Unverified. No observed physical restart or marker comparison. | Reconnect the same route, verify silence, deliberately rearm with a new marker and check for stale data. |
| Measured delay and target gap | Unverified for both the 5 ms aim and the 10 ms embedded reference. A 480-frame engine period would request 960 frames of prefill, or 20 ms of input accumulation. That setting warrants particular scrutiny. | Use [simultaneous channels](M2-MEASURE.md#capture-the-wired-route) and split calibration before and after. Report all trials, ambiguity, drift and both excesses. If delay misses, test a shorter supported engine period and recheck stability. |
| Microphone placement | Unverified. No physical source geometry, calibrated levels, licensed speech or matched noise conditions. | Perform the [paired comparison](M2-MEASURE.md#compare-microphone-positions) in both orders with fixed gain, source and processing. |

Do not treat successful software checks as listening clearance. Keep the route disconnected from people. On fault, engage independent mute, close the stream, retain private diagnostics and return to the offline lab. Add a dated, sanitized instrument record with the exact revision, device model and driver version, endpoints, gains, load, calibration, source, duration, trace counters and decision before revisiting the milestone.
