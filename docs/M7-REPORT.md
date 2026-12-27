# M7 validation record

**2026-12-28** · [Protocol 458d345](https://github.com/ananwanan/AnovaHear/commit/458d345) · [Reproduction](M7.md) · [Milestone register](MILESTONES.md#m7-mobile-experiments)

**Decision.** No phone route qualifies for bench audio yet. Keep the USB implementation for isolated measurements, wireless probes silent and companion features optional. The host checks exercise generated data in memory. No selected physical phone, accessory, calibrated meter, independent interlock or isolated load was available for qualification. There is no listening clearance.

## Route decisions

These are use restrictions for the experiment. A supported code path is not a device result. The proposed reference phones are an Android 15 arm64 Pixel 8 and an iPhone 15 on iOS 18. Neither was confirmed available. Record the actual model and OS build before testing. A different phone, OS build, accessory, profile or gain chain needs a separate record.

| Platform and route | Current classification | Reason and open measurement |
| --- | --- | --- |
| Android USB device duplex | Unsupported | Open bench audio candidate with one selected port pair, 48 kHz mono float client and final protection. Verify hardware conversion, fault isolation, delay, sustained operation and power. |
| Android Bluetooth SCO | Companion only | Silent duplex probe if matching ports and format are available. Profile activation, scheduling and power untested. |
| Android Bluetooth LE headset | Companion only | Same silent policy. Verify availability, negotiated rate, interruptions and power independently of SCO. |
| Android A2DP | Companion only | Count outputs in inventory. No matching capture profile in this adapter. No playback test. |
| iOS USB audio duplex | Unsupported | Open bench audio candidate with selected USB input and output, 48 kHz session and mono RemoteIO client. Verify actual mapping, fault isolation, delay, sustained operation and power. |
| iOS Bluetooth HFP | Companion only | A matching 48 kHz duplex session may run the silent probe. Reject other negotiated rates. Availability, timing and power remain open. |
| iOS A2DP and Bluetooth LE | Companion only | Report current port type if visible. Neither profile is selected for duplex. Availability unverified. |
| Both platforms, built-ins, analog headsets, mixed or ambiguous ports and other untested profiles | Unsupported | No approved isolation or verified pairing. Reject instead of selecting a default output. Revisit only with a separate route record. |

## Acceptance evidence

The [host checks](../tests/cpp/m7.cpp) use the same session, bridge, C ABI and Rust protection as both apps. The mobile client is mono. The existing [stereo bridge](../tests/cpp/m2_bridge.cpp) and [guard tests](../crates/anovahear-core/tests/protection.rs) cover channel isolation. No stereo mobile support is implied.

| Criterion | Device-free observation | Remaining device evidence |
| --- | --- | --- |
| Permission and selection | Denied permission, missing isolation, unverified route, incorrect rate and stereo configuration refused arm. A failed or repeated arm stayed muted. | Actual denial, revocation, grant and port negotiation on each phone. |
| Interruption and controls | Local mute, remote mute, loss of permission, interruption, background and endpoint faults prevented queued output. A stop injected inside capture cleared the staged packet. No implicit restart. | OS delivery, latency to physical mute and behavior across process termination. |
| Route changes | A fresh session after route loss emitted the new marker without old queued or partial samples. A large first packet followed by 128 and 352 frames retained order after adding a block of priming reserve. | Unplug, change profile and reattach. Check alternate destinations and deliberate rearm with instruments. |
| Malformed input and overload | Non-finite or out-of-range samples including a partial tail, short or untrusted buffers, starvation and overflow stopped the session. Nine protected packets of 480 samples at −1 FS limited to −0.125 FS on USB. High frame 4,800 suppressed the tenth packet. Wireless returned only zeros and tripped at the same point. | Independent protection, transient, load and loss-of-power tests per route. |
| Timing and continuity | The injected clock accepted 999,999 ns and rejected 1 ms for a 48-frame callback. A DSP call at 1 ms, no progress at 100 ms and priming at 2 s stopped the session. See [host timings](#host-timing). | OS scheduling, xrun and drift traces, sustained operation and calibrated USB loopback. Wireless transport delay is outside the silent probe. |
| Power | The [four meter tests](../tests/m7_power_test.py) passed. The 1 s synthetic pair gave 1 W and 2.125 W, a +1.125 J difference. Reversing the order negated the deltas. Gaps and malformed traces were rejected. | Collect matched, calibrated [battery-side measurements](M7-POWER.md) for idle, USB, wireless and companion activity separately. |
| Recent captions and controls | Synthetic examples and status or mute commands use no PCM. The entire replay ran without the UI, recognizer, keyboard or radio. | Physical remote key delivery, disconnect behavior and UI timing. Recognition, attention and user outcomes were not evaluated. |

## Host timing

One unpaced Windows x64 Release [timing run](M7.md#reproduce-without-phones) at [96677e3](https://github.com/ananwanan/AnovaHear/commit/96677e3025c40a6ad0f45e74b54fb59e77909a30e7d566b8b8a31d94b75e988f) used the generated seed `0x41480007` and a 528-frame prefill. Each route requested 86,400,000 frames across 359,999 callbacks and made 1,800,000 DSP calls. Both returned 480 frames of initial silence and protected 86,399,520 frames without a clamp, fault or observed miss. USB matched the reference bits after the initial packet. Wireless output stayed positive zero. The remaining 480 captured frames were discarded on stop.

| Memory route | Timed section | p50 ≤ µs | p95 ≤ µs | p99 ≤ µs | Worst µs | Misses |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| USB | Callback through staging | 2 | 2 | 3 | 140.0 | 0 |
| USB | DSP call | 0 | 1 | 1 | 92.7 | 0 |
| Wireless probe | Callback through staging | 2 | 3 | 3 | 93.6 | 0 |
| Wireless probe | DSP call | 0 | 1 | 1 | 68.7 | 0 |

The 1,800 s input took 0.624 s and 0.603 s respectively from arm to last measured callback. Render budgets ranged from 2.667 to 10 ms, DSP budget 1 ms. The [histogram](M7.md#read-a-run) rounds percentiles up. A zero observation means the clock did not advance. The session occupied 194,072 bytes on this host, excluding Rust allocations, adapter buffers and OS resources. The 480-frame offset equals 10 ms of fixture data before accounting for devices. It is specific to this partition and prefill. These times establish neither physical delay nor a worst-case guarantee.

## Build and simulator checks

The [workflow](../.github/workflows/ci.yml) runs the [reproduction commands](M7.md#reproduce-without-phones) on clean runners. Local Windows x64 checks used Rust and Cargo 1.101.0, MSVC 19.52.37032, CMake 4.5.0, Python 3.14.7 and JDK 25.0.4.1. Windows clones at `96677e3` and [e2c7c37](https://github.com/ananwanan/AnovaHear/commit/e2c7c376a984ea70accb473a967644084d62e2722de4d8caac204a339a8ccac9) started with no build outputs and finished with clean Git status. Both profiles passed 76 Rust tests each. Formatting, Clippy, model reproduction, five M6 and four M7 Python tests, nine Release CTests and the Cortex-M core compile passed. Both local Android packages passed JVM checks, linking, alignment and signature verification.

At [a2937dc](https://github.com/ananwanan/AnovaHear/commit/a2937dc2c83f8405870c0322e831df7c0a9fe0272dce034ddbeed755f11394f5), the [Windows](https://github.com/ananwanan/AnovaHear/actions/runs/52134314853/job/161208203493) and [Ubuntu](https://github.com/ananwanan/AnovaHear/actions/runs/52134314853/job/161208203160) jobs passed the Rust and Python suites and nine and seven CTests respectively. The [Cortex-M job](https://github.com/ananwanan/AnovaHear/actions/runs/52134314853/job/161208203315) compiled the portable library only.

The [Android emulator job](https://github.com/ananwanan/AnovaHear/actions/runs/52134314853/job/161208202873) verified arm64 and x86-64 APKs. On an audio-disabled API 35 x86-64 emulator, the installed app started muted, stayed muted after denying the microphone request, responded to a status key, replaced the first synthetic caption with the second and processed a mute key. The JVM fixture separately checked expiry, ambiguous and missing ports, and inventory redaction. No AAudio stream was opened.

The [iOS job at 4512b47](https://github.com/ananwanan/AnovaHear/actions/runs/52133947493/job/161207065538) passed with Xcode 26.6. The macOS callback fixture checked sample position discontinuities using a frozen clock, early failure, protection and silent output. Xcode linked the unsigned device and simulator apps with a duplicate Objective-C runtime library warning. The iOS 26.5 simulator verified denied microphone access, replacement and removal of a generated caption, keyboard action dispatch and teardown after isolated synthetic route change, interruption and background notifications. No Audio Unit was opened in the simulator. The later Android CI repair at `a2937dc` left this iOS code unchanged.

### Earlier CI failures

The first [Android job](https://github.com/ananwanan/AnovaHear/actions/runs/52132950050/job/161203846207) could not find `sdkmanager`. Pinning the Android job to Ubuntu 24.04 with explicit SDK paths restored the build. The [next emulator attempt](https://github.com/ananwanan/AnovaHear/actions/runs/52133273196/job/161204889521) timed out waiting for ADB. [Startup diagnostics](https://github.com/ananwanan/AnovaHear/actions/runs/52133947493/job/161207065446) showed a missing virtual device definition. The workflow now shares an explicit device directory and checks the virtual device before boot.

The first [iOS job](https://github.com/ananwanan/AnovaHear/actions/runs/52132364976/job/161201979759) built the app but failed the post-link architecture check. The fix placed the input before the architecture list in `lipo`.

## Physical acceptance

**First dependency.** Select the actual phone and a single suitable duplex accessory for each platform. With the phone disconnected, have the bench owner verify independent limiting, hard mute, isolation of every output and calibrated instrumentation. Run the [device procedure](M7.md#measure-on-the-bench) one route at a time. No M2 or M6 hardware evidence carries over.

| Missing result | Android | iOS | Smallest next observation |
| --- | --- | --- | --- |
| Permission denial and revocation | Unverified | Unverified | Deny on first use, grant separately, revoke during a session and check external silence. |
| Interruption and return | Unverified | Unverified | Take audio focus or interrupt the session. Background and return. Require deliberate recovery. |
| Route change | Unverified | Unverified | Capture upstream and load output on disconnect, replacement and reconnect. Check built-in and other alternate outputs. |
| Timing and stability | Not measured | Not measured | Record negotiated formats, callback tails, overruns, underruns and a 30-minute run per candidate. |
| Physical delay | Not measured | Not measured | On USB, record simultaneous reference and return, skew checks and repeated delays. |
| Wireless comparison | Not measured | Not measured | Inventory actual profiles and rate rejections. Match the source and workload and verify silence. |
| Power and heat | Not measured | Not measured | Supply calibrated paired traces, thermal state and uncertainty. Repeat in reverse order. |
| Safety and recovery | Unverified | Unverified | Repeat the [fault matrix](VALIDATION.md#fault-matrix) and [load measurements](M6-MEASURE.md), including power faults. |

Record new evidence by device and route. On a rejection or unknown output state, leave the hardware disconnected. Host timing, simulator behavior and debug package signatures cannot authorize listening.
