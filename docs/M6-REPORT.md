# M6 validation record

For the later device-free preparation and still-open physical criteria, see the [2027-01-01 M6/M2 preparation record](M2-M6-PREP-REPORT.md). The measurements below retain their original scope and date.

**2026-12-27** · [Implementation ce4c874](https://github.com/ananwanan/AnovaHear/commit/ce4c8746842c1730624039ee57526ce8565c655e10e148057065a20538e2d913) · [Actions run 52129560541](https://github.com/ananwanan/AnovaHear/actions/runs/52129560541) · [Milestone register](MILESTONES.md#m6-output-protection)

**Decision.** Keep protection mandatory on the Windows render path. The host fault injections passed. No isolated calibrated bench or independent interlock was confirmed. No capture device, playback device, board or physical load ran. Electrical limits, hardware mute and power recovery remain unverified. Do not connect listeners.

## Acceptance evidence

Use the [predeclared digital criteria](VALIDATION.md#m6-digital-protocol) from [3100e0b](https://github.com/ananwanan/AnovaHear/commit/3100e0b) and the [fault matrix](VALIDATION.md#fault-matrix). The reference is the M0 bit copy. Compare it before and after the guard on identical generated samples, without alignment or level correction. Synthetic processed cases end in memory. Physical evidence for each row is [tracked separately below](#physical-acceptance).

| Fault or criterion | Reproduction and observation | Software result |
| --- | --- | --- |
| Startup, restart, route change | [Session](../tests/cpp/m2_session.cpp) and [route](../tests/cpp/m6_route.cpp) tests start with silence. Invalidation at read, input release, padding, write or output release stops the route. A duplicate arm stops it too. A new session rendered the new right-channel marker without old queued or partial data. Windows also checked unsupported formats and nine CLI rejection cases. | Pass in memory. Device changes represented by invalidation. |
| Lengths, settings, NaN, infinity | [Guard](../crates/anovahear-core/tests/protection.rs), [FFI](../crates/anovahear-ffi/src/protection.rs), [C++ consumer](../tests/cpp/m6_abi.cpp) and [bridge](../tests/cpp/m2_bridge.cpp) tests cover rate, channels, overflow, malformed spans, sentinels, non-finite first and last samples and invalid partial capture. Trusted packets cleared completely. No packet write through rejected pointers. Failed routes refused rearm. | Pass. Caller still owns storage lifetime. |
| Starvation, overrun, missed deadline | FIFO overflow, packet overrun, discontinuity, starvation and empty padding latched mute. Both DSP periods rejected equality and accepted one ns less. With one frame of padding, 20,832 ns passed and 20,833 ns stopped the running session. A fault known before release produced zero bytes and the silence flag. A late release could already have submitted audio. | Pass for the suppression and latch policy. No host DMA interface. |
| Worker stall or model failure | Windows has no optional worker, queue or model dependency. A full 676-event trace refused the next service before port write. The [M5 fallback test](../crates/anovahear-core/tests/protection.rs) removed a synthetic gain table after 2,400 frames. Output then matched the continuously running baseline. The guard still tripped at 4,800 frames. | Pass for bounded trace exhaustion and offline fallback. No live worker to stall. |
| Gain step, overload, feedback risk | [Peak and sustained results](#digital-loads) cover raw reference, protected bypass, post-processor excursions, alternating polarity and periodic peaks. The final clamp preserved inactive samples. The crossing packet was silent on both lanes. | Pass for digital limits. No acoustic feedback loop was tested. |
| Operator mute and watchdog | Cancellation before service or during a render borrow prevented non-silent submission. Empty wakes did not renew progress. A stalled direction at 100 ms and priming at 2 s locked mute. A capture timeout detected by a render was attributed to capture. Fresh arm required a new session. | Pass with simulated time. Console delivery and hardware interruption unverified. |
| Power loss, brownout and reset | A new software instance starts muted. The [hardware strategy](M6.md#independent-hardware-strategy) requires an independent path through loss and restoration of power. | Physical evidence required. Process recreation cannot test rail behavior. |

## Digital loads

Use 48 kHz interleaved float32. The deterministic boundary tests use literal samples without a seed. Mono and both stereo directions preserve in-range bits through partitions of 48, 96 and 1 + 47 + 17 + 31 frames. The signed-zero, smallest subnormal, exact-limit and adjacent binary32 cases matched. The guard added zero frames of sample displacement.

| Generated input | Observation at the guard |
| --- | --- |
| Single full-scale impulse, 48 and 96 frame calls | M0 copied 1 FS immediately. M3 synthetic WDRC at 3 kHz produced 1.4853531 FS at lag 32 on the local host. Both peaks became 0.125 FS at their original positions. |
| M4 negative full-scale DC | The final packet after 1,152 input frames was limited to −0.125 FS in both partitions. |
| M5 positive full-scale DC | An AHM1 test table with 16 bytes of value 64 produced a different gain before removal. The deterministic fallback retained its history and no switch reset the limiter. |
| 0.0625 FS to alternating ±1 FS on one channel | For both DSP sizes and either active lane, nine 480-frame high packets produced ±0.125 FS, with exactly 4,320 changed samples. The other lane stayed at 0.0625 FS. Packet ten was all positive zero, marked silent and recorded one overload. A continuous alternating limited lane has 0.125 FS RMS before the trip. |
| Exact −0.125 FS on one lane | The packet containing high frame 4,800 tripped even with zero clamps. Tested 1, 48, 96, 480 and 4,096 frame packets. Six low frames following 4,798 high frames postponed a separate trip by two additional high frames. |
| 12 kHz periodic proxy, repeating 1, 0, −1, 0 FS | With single-frame calls the first trip was frame 14,399, counting from one. Both larger partitions suppressed the packet ending at frame 14,400. This checks accumulation through zero crossings. |

The [analyzer tests](../tests/m6_measure_test.py) used the [9,648-frame arithmetic fixture](M6-MEASURE.md#verify-the-analyzer). They recovered a 2 V peak at frame 4,847, 0.25 V settled RMS, 0.0078125 W mean settled power and a 48-frame interval to the quiet tail at the **synthetic** 0.25 V threshold. A final restart spike left no quiet tail. Missing drive, malformed or truncated records, either ADC rail and invalid calibration were rejected. These values validate arithmetic only. No physical volts-per-code factor was measured.

## Verification environments

Start with `git clone --no-local --single-branch --branch feat/m6 . <new-directory>` from the repository, enter the clone and check out `ce4c874`. The local Windows clone began without `target/` or `build/` and finished with clean Git status. Use the [device-free commands](M6.md#reproduce-without-devices) and [CI model reproduction](../.github/workflows/ci.yml).

| Host | Rust and Cargo | C++ compiler | CMake | Rust Debug / Release | Python | Release CTest |
| --- | --- | --- | --- | --- | --- | --- |
| Windows 11 x64 build 26300, PowerShell 7.7, Ninja 1.13.2 | 1.101.0 | MSVC 19.52.37032.0 | 4.5.0 | 76 / 76 | 5 passed on 3.14.7 | 8/8 |
| [Actions Windows](https://github.com/ananwanan/AnovaHear/actions/runs/52129560541/job/161192934963) | 1.100.1 | MSVC 19.52.37032.0 | 4.5.0 | 76 / 76 | 5 passed | 8/8 |
| [Actions Ubuntu](https://github.com/ananwanan/AnovaHear/actions/runs/52129560541/job/161192934470) | 1.100.1 | GNU 15.2.0 | 4.5.1 | 76 / 76 | 5 passed | 6/6 |

Each profile passed 41 core, nine FFI and 26 lab and CLI tests per host. Formatting, Clippy with warnings denied, the M5 trained model fingerprint and mode, the Release static library and C++ consumers passed. The local and [hosted Cortex-M](https://github.com/ananwanan/AnovaHear/actions/runs/52129560541/job/161192934788) checks compiled the Release core for `thumbv7em-none-eabihf`. No firmware, interrupt timing or board output was tested.

## Host timing and resources

One local Release run per partition used the [memory simulator](../tests/cpp/m2_simulate.cpp) with stereo seed `0x41480002`, 480-frame service requests, 960-frame capacities and 960-frame prefill. The input spans 1,800 s per run, processed without pacing. The block clock measures the M0 call. Render service includes the Rust guard and endpoint copy. Wake timing excludes event wait and final trace append.

| Block frames | Timed section | Count | Median µs | p95 µs | p99 µs | Max µs | Budget µs | Misses |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 48 | Capture | 180,000 | 2.9 | 5.1 | 6.4 | 186.2 | 10,000 | 0 |
| 48 | Render | 180,001 | 1.5 | 3.0 | 4.1 | 224.5 | 10,000 | 0 |
| 48 | M0 call | 1,800,000 | 0.1 | 0.1 | 0.2 | 126.7 | 1,000 | 0 |
| 96 | Capture | 180,000 | 2.3 | 4.1 | 4.8 | 218.2 | 10,000 | 0 |
| 96 | Render | 180,001 | 1.4 | 2.8 | 3.4 | 326.3 | 10,000 | 0 |
| 96 | M0 call | 900,000 | 0.1 | 0.2 | 0.2 | 75.4 | 2,000 | 0 |

Each run matched 86,400,000 protected frames bit for bit after one 480-frame priming silence. Peak queue was 960 frames, ending empty. Both summaries had `frame_balance_ok=1`, zero clamps, trips, gaps, underruns, overruns and deadline misses. The running intervals were 1.1855305 s and 0.9594358 s, with 42,166,800 and 34,057,800 bytes of preallocated trace storage respectively. A separate Python read checked direction order, positions, state, flags, call indices and all 3,420,002 timing rows. Sorting each series and indexing `(p × count − 1) // 100` at p = 50, 95, 99 and 100 reproduced the table. Raw traces stay local.

The guard state occupied 12 bytes on local x64, excluding allocator overhead. Review found fixed storage and bounded loops in application servicing. Guard construction and trace allocation precede streaming. Destruction, sorting and file export follow it. Peak stack, driver allocations, blocking inside OS calls and paced callback tails were not measured. Short calls approach clock granularity. The table establishes neither a worst-case bound nor wired latency. The [M2 wired checks](M2-REPORT.md#physical-acceptance) remain open, including the uninterrupted 30-minute run.

## Physical acceptance

**First dependency.** Identify an isolated instrumented route and verify its independent hard mute and limit with the host disconnected. Record interface and driver revision, clock, routing, mixer settings, independent supervisor and disconnect, load and uncertainty, reference source, recorder, probes, ranges, bandwidth and calibration dates. None of that equipment was verified for this run. Electrical peak, sustained RMS, watts, residual, time to silence, transient and recovery measurements are all **not measured**.

| Physical check | Missing observation and next test |
| --- | --- |
| Startup and restart | Record both outputs through cold boot and stop/start. Check for a transient, silence before release and a new marker without replay. |
| Route change and disconnect | Disable or remove each selected endpoint. Verify isolation, no automatic reroute and explicit revalidation on reconnect. |
| Invalid configuration and data | With the load isolated, verify no output on rejected setup. Use a controlled test adapter for malformed input. Confirm suppression at the connector, including an unusable buffer. |
| Starvation, overrun and deadline | Force starvation and late service separately. Measure residual output and any stale marker. Repeat actual DMA faults on targets that expose DMA. |
| Worker and model | No such component runs in the Windows route. Repeat stall, removal and fallback with instruments before enabling one. |
| Gain, overload and feedback risk | Use generated steps, isolated peaks, sustained drive and periodic bursts. Check both polarities, channels, peak and sustained load values, distortion and independent limit action. Do not create an acoustic feedback loop. |
| Hard mute | With continuing drive and the host unable to intervene, open the separate physical stop. Capture contact state, transition and settled residual. Verify that software cannot reopen the gate. |
| Watchdog and loss of host | Interrupt marker progress, stall the host and stop the process separately. Confirm external timeout, no stale replay, latched isolation and deliberate recovery. |
| Power loss | Remove and restore interface and supervisor power separately on a reviewed fixture. Capture both edges and verify that restoration alone never enables output. |
| Brownout and reset | Exercise the reviewed rail fault window and controller reset. Observe enable, rails, load and recovery through repeated transitions. |

Follow the [measurement procedure](M6-MEASURE.md) for each trial and [repeat on every changed route](M6.md#route-changes). Retain uncertainty, failures and missing observations. Digital clipping can create distortion. A sustained signal below threshold can pass indefinitely. The sample guard cannot bound inter-sample peaks, external gain, unintended feeds, stuck contacts or acoustic pressure. If any check fails or cannot be observed, keep the hardware isolated and return to the offline reference. There is no listening clearance.
