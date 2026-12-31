# Milestones

[Project plan](PROJECT_PLAN.md) · [Architecture](ARCHITECTURE.md) · [Validation](VALIDATION.md) · [Agent workflows](../SKILLS.md)

This register owns milestone status. Dates depend on evidence from the preceding stage.

| Stage | Scope | Status |
| --- | --- | --- |
| [M0](#m0-portable-audio-foundation) | Portable audio foundation | Complete |
| [M1](#m1-offline-audio-lab) | Offline audio lab | Complete |
| [M2](#m2-windows-streaming) | Windows streaming | Blocked |
| [M3](#m3-filter-bank-and-compression) | Filter bank and compression | Complete |
| [M4](#m4-frequency-lowering) | Frequency lowering | Complete |
| [M5](#m5-speech-enhancement) | Speech enhancement | Complete |
| [M6](#m6-output-protection) | Output protection | Blocked |
| [M7](#m7-mobile-experiments) | Mobile experiments | Blocked |
| [M7.5](#m75-standalone-raspberry-pi-prototype) | Standalone Raspberry Pi prototype | Blocked |
| [M7.6](#m76-android-application) | Android application | Blocked |
| [M8](#m8-embedded-port) | Embedded port | Planned |
| [M9](#m9-microphones-and-power) | Microphones and power | Planned |
| [M10](#m10-portable-prototype) | Portable prototype | Planned |
| [M11](#m11-custom-hardware) | Custom hardware | Planned |
| [M12](#m12-evaluation-and-reliability) | Evaluation and reliability | Planned |

Use **Planned**, **In progress**, **Blocked** or **Complete**. When changing status, add dated evidence under the relevant heading. Link the commit, test run or sanitized report. For a blocker, state the missing evidence and the smallest action that would resolve it. A rejected experiment can complete a research question if the comparison is reproducible and the fallback decision is recorded.

## M0 Portable audio foundation

Build the [first Rust and C++17 integration](M0.md). Keep the DSP core independent of the OS and demonstrate it with deterministic synthetic buffers.

**Exit when** the host tests pass on Windows and Linux, the C++ consumer calls the Rust implementation, the ARM core compiles, and clean-checkout instructions reproduce those checks.

**2026-12-19.** The [six acceptance cases](M0-REPORT.md#acceptance-evidence) passed at `cc139fc`. Fresh Windows x64 MSVC and Linux x86-64 clones each ran 14 Rust tests and a C++17 consumer linked to Rust. The [three CI jobs](https://github.com/ananwanan/AnovaHear/actions/runs/50494984930) passed, including the independent Cortex-M library compile check. Board execution remains unverified.

## M1 Offline audio lab

Add WAV input and output, a command-line experiment runner, waveform and spectrum inspection, and a manifest recording format, parameters and input provenance. Start with a documented PCM subset.

**Exit when** supported fixtures round-trip through bypass with the expected sample values and frame counts, including the final partial block. Reject malformed, truncated and unsupported files cleanly. Reproduce a known tone peak with a declared window and tolerance.

**2026-12-27.** The [offline lab](M1.md) met the [acceptance criteria](M1-REPORT.md#acceptance-evidence) at `4b484dd`. Mono and stereo PCM16 samples and lengths matched at both block sizes, invalid files were rejected, and the 1,024-frame periodic Hann analysis found the 1500 Hz tone at bin 32. The [Windows, Linux and Cortex-M jobs](https://github.com/ananwanan/AnovaHear/actions/runs/52108349233) passed. Streaming and physical measurements remain outside this file experiment.

## M2 Windows streaming

Connect capture and render through WASAPI on an isolated bench. Record callback timing, buffer sizes, discontinuities and measured loopback delay. Exercise microphone placement using a repeatable source.

**Exit when** a wired baseline has a timing trace, a 30-minute run with no unexplained dropped blocks, and a demonstrated mute and recovery sequence after disconnect. Document any gap to the [latency targets](VALIDATION.md#engineering-targets).

**2026-12-27.** The [Windows CLI](M2.md), memory simulations and [instrument analyzer](M2-MEASURE.md) passed the applicable [software checks](M2-REPORT.md#acceptance-evidence) at `ad68cf5`. The [Windows, Ubuntu and Cortex-M jobs](https://github.com/ananwanan/AnovaHear/actions/runs/52111682372) passed. No isolated wired bench was confirmed. Start with a protected load and a simultaneous two-channel reference measurement. The [wired trace, 30-minute run, disconnect mute, recovery, physical delay and placement comparison](M2-REPORT.md#physical-acceptance) remain unverified.

**2027-01-01.** The [bench preparation record](M2-M6-PREP-REPORT.md) adds device-free Windows checks, generated measurement fixtures, anonymous endpoint inventory and a [staged physical runbook](M2-M6-BENCH.md). M2 remains **Blocked**: no actual wired delay, sustained device run, physical mute/recovery or placement result was collected. First qualify independent protection with the host disconnected, then perform the short wired baseline.

## M3 Filter bank and compression

Add a configurable filter bank, per-channel WDRC and a unity reference. Keep configurations synthetic. Freeze numerical tolerances before evaluating a candidate.

**Exit when** sweeps and impulses verify reconstruction, channel isolation and group delay. Level steps verify the steady-state curve, attack, release and overshoot. Publish deviations from the reference.

**2026-12-27.** The [two-band offline processor](M3.md) met the [frozen limits](VALIDATION.md#m3-numerical-protocol) at `8f1dba2`. The [validation record](M3-REPORT.md#acceptance-evidence) reports 32 frames of unity delay, zero channel leakage, a maximum aligned sweep error of 5.96 × 10⁻⁸ FS and passing low/high compression tests. The [Windows, Ubuntu and Cortex-M jobs](https://github.com/ananwanan/AnovaHear/actions/runs/52114594274) passed. Full-scale impulses exceeded 1 FS with WDRC and [earlier host timing misses](M3-REPORT.md#host-execution-time) remain unexplained. Keep bypass as the default and the candidate offline.

## M4 Frequency lowering

Compare disabled and enabled nonlinear frequency compression using identical inputs. Examine what happens to nearby high-frequency cues, lower bands and block boundaries.

**Exit when** synthetic sweeps and permitted Mandarin material show where energy moves, what changes below the transition and which cases regress. Document a keep, revise or disable decision. Leave listener benefit unclaimed.

**2026-12-27.** The [offline comparison](M4.md) at `f7740d1` covered 19 sweep points, boundary and collision tests and [11 synthetic Mandarin probes](M4-FIXTURES.md). The [validation record](M4-REPORT.md#acceptance-evidence) shows a maximum steady lower-tone error of 1.49 × 10⁻⁷ FS. Two nearby high tones nearly cancelled and high-band centroid gaps narrowed in all nine syllable pairs. Keep nonlinear frequency compression disabled by default and off live routes. Its 512-frame delay exceeds both wired targets and host period misses remain unresolved. The [Windows, Ubuntu and Cortex-M jobs](https://github.com/ananwanan/AnovaHear/actions/runs/52117633514) passed. Listener benefit remains unverified.

## M5 Speech enhancement

Compare a deterministic noise-reduction baseline against optional model-based processing. Include a close microphone condition and a competing voice. Run a model only if there is a concrete question it can answer.

**Exit when** the report separates microphone placement from algorithm effects, lists latency and resource costs, and demonstrates the fallback with any model unavailable. Record quality regressions and licensing for every retained model.

**2026-12-27.** The [offline comparison](M5.md) at `6f57c39` separated two simulated placements from processing in quiet, steady noise and a competing voice. The [validation record](M5-REPORT.md#acceptance-evidence) covers 48 file runs, timing, memory, licensing and bit-exact fallback. With a competing voice the model changed the target-to-error ratio by +0.738 dB at the listener position and −6.982 dB at the close position relative to deterministic suppression. Both missed the [1 dB criterion](VALIDATION.md#m5-numerical-protocol). Keep bypass as the default. The [Windows, Ubuntu and Cortex-M jobs](https://github.com/ananwanan/AnovaHear/actions/runs/52123488168) passed. Physical placement and listener outcomes remain unverified.

## M6 Output protection

Integrate digital fault handling, output limits, hard mute, watchdog recovery and an independent hardware protection strategy on a reference bench route. Review the [fault matrix](VALIDATION.md#fault-matrix).

**Exit when** all listed faults have recorded results on the applicable reference path, including bypass. Document calibrated output measurements, equipment and unresolved hazards. Carry forward every route-specific check when hardware changes. This milestone grants no clearance for listening tests.

**2026-12-27.** The [final render guard](M6.md) and [device-free fault checks](M6-REPORT.md#acceptance-evidence) passed at `ce4c874`, including bypass, overload, latched mute and watchdog recovery. The [Windows, Ubuntu and Cortex-M jobs](https://github.com/ananwanan/AnovaHear/actions/runs/52129560541) passed. No isolated calibrated route was confirmed. Verify the independent limit and hard mute on an instrumented load with the host disconnected first. [Calibrated output, physical fault response, power loss, brownout and restart](M6-REPORT.md#physical-acceptance) remain unverified. Repeat the [route checks](M6.md#route-changes) after hardware or policy changes.

**2027-01-01.** The [M6/M2 preparation](M2-M6-PREP-REPORT.md) reproduces host protection checks and supplies a local test-record template with unset physical limits. M6 remains **Blocked**: the independent limit, hard mute, calibrated output, hardware watchdog, power loss and brownout criteria still need [instrumented evidence](M2-M6-BENCH.md#gate-1-qualify-protection-with-the-host-disconnected).

## M7 Mobile experiments

Evaluate Android and iOS adapters separately. Compare a wired path with available wireless routes. Explore recent captions and remote controls without making them dependencies of the core.

**Exit when** both platforms have reproducible evidence for the selected devices, including permission denial, interruptions, route changes, timing and power. Mark each route as bench audio, companion only or unsupported, with reasons. Keep untested routes explicitly open.

**2026-12-28.** The [mobile experiments](M7.md) share protected USB bypass and silent wireless probes. The [Android emulator](https://github.com/ananwanan/AnovaHear/actions/runs/52134314853/job/161208202873) and [iOS simulator](https://github.com/ananwanan/AnovaHear/actions/runs/52133947493/job/161207065538) passed permission denial and companion checks. The [validation record](M7-REPORT.md) separates host replay and route decisions from physical acceptance. No phone route was confirmed. Select one phone and duplex accessory per platform and verify independent limiting and mute on an isolated load with the phone disconnected. Permission, interruption, route change, timing and [power](M7-POWER.md) evidence remains open on both phones.

## M7.5 Standalone Raspberry Pi prototype

Run the shared Rust core on a [Raspberry Pi with wired audio](M7.5.md). Use a C++17 ALSA adapter for simultaneous capture and playback. Demonstrate local operation with the phone, PC and network disconnected. Keep the output on an isolated test load.

**Exit when** a physical Pi reproduces the host fixtures, the wired route meets the [stability target](VALIDATION.md#engineering-targets) and the applicable M6 fault checks pass in both bypass and processed modes. Publish the [Pi measurements](VALIDATION.md#raspberry-pi-bench-tests), any gap to the delay target and the workload to retest at M8.

**2026-12-28.** The [ALSA prototype](M7.5.md) at `0fcfb27` passed [native ARM64 Linux](https://github.com/ananwanan/AnovaHear/actions/runs/52151526253/job/161263334396) and host checks for protected bypass and fixed unity reconstruction. The [validation record](M7.5-REPORT.md) separates simulations from the [physical checks](M7.5-REPORT.md#physical-acceptance). No Pi and protected USB bench were confirmed. First repeat the digital fixtures on a Pi and verify independent protection on an isolated load with the Pi disconnected. Standalone operation, wired timing, stability, resource use and fault recovery in both modes remain unverified.

## M7.6 Android application

Build a separately installable Chinese Android app with input analysis, generated DSP comparisons, local Mandarin captions, guarded bench controls, diagnostics and an optional external status and stop link. Retain the M7 Java regression app.

**Exit when** the [Android protocol](VALIDATION.md#m76-android-protocol) passes on the host, emulator and a selected physical phone. Record the actual permission, route, interruption, timing, power, stability and protection observations. Report accessory compatibility separately.

**2026-12-29.** The [app](M7.6.md) passed host checks and API 35 x86-64 emulator tests, including packaged Rust comparisons and a generated Mandarin recognition check. The [validation record](M7.6-REPORT.md) distinguishes simulated input from phone and USB measurements. No physical phone or isolated bench was available. First repeat input-only capture and captions on a named Android phone with generated signals. Verify independent protection with the phone disconnected before testing a render path.

## M8 Embedded port

Select a microcontroller board from the measured compute and memory needs. Bring up the codec and DMA, port the same core, and keep output disconnected from listeners. Reuse the M7.5 fixtures and settings to measure timing and memory again on the selected MCU.

**Exit when** physical board output agrees with host fixtures within declared tolerances. Report flash, RAM, stack, worst observed block time, overruns and measured wired delay. Repeat the applicable M6 tests on the board.

## M9 Microphones and power

Evaluate one microphone, two microphones and a close remote microphone at fixed source levels. Profile the complete system under representative workloads and compare the cost of optional kernels.

**Exit when** recorded tests isolate placement, directionality and processing, and show battery-side current, peak load, thermal behavior and deadline margin. Select the simplest configuration that meets the documented criteria.

## M10 Portable prototype

Integrate battery operation, USB-C charging, tactile controls, independent mute and wired output. Verify standalone behavior with the phone off.

**Exit when** a full discharge run records usable runtime, mode and load against the 8–12 hour goal. Test startup, low battery, charging transitions and loss of control connectivity. Resolve or document a design revision for each missed target.

## M11 Custom hardware

Reduce board size after identifying the power and acoustic constraints. Document the PCB revision, parts, enclosure, microphone locations, connectors and repeatable test points.

**Exit when** the assembled revision has a bring-up record, a reproducible bill of materials and a comparison with the development board for noise, timing, power, heat and protection. Repeat calibration for the final transducer path.

## M12 Evaluation and reliability

Review the final device and evidence with qualified specialists. Complete reliability and recovery testing. Evaluate speech recognition, comfort and listening effort only under an appropriate supervised protocol.

**Exit when** the reviewed configuration has documented long-run results, fault retests, a permitted evaluation report, limitations and a decision on further development. If professional evaluation is unavailable, keep that part blocked. Publication or distribution requires a separate decision.
