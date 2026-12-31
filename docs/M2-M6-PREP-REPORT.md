# M6/M2 bench preparation record

**2027-01-01 (UTC+08)** · Base revision `f5717ab` plus local preparation tooling · [Runbook](M2-M6-BENCH.md) · [Milestones](MILESTONES.md)

**Decision.** Device-free preparation passed on Windows. M6 and M2 remain **Blocked** by physical evidence. No capture or playback stream was started, no route was armed and no load was energized by these checks. The first dependency remains independent limit and hard-mute qualification on an isolated instrumented load with the host disconnected.

## Scope and provenance

Added a [PowerShell preparation entry point](../scripts/Prepare-M2M6Bench.ps1), an [offline trace checker](../scripts/m2_trace_check.py), its [generated regressions](../tests/m2_trace_check_test.py) and the [bench runbook](M2-M6-BENCH.md). The host CI now includes the trace-checker tests. No DSP, ABI, streaming adapter, digital limit or fault policy changed. Remote CI was not run for these local changes.

The complete preparation command was:

```powershell
pwsh -NoProfile -File scripts/Prepare-M2M6Bench.ps1 -OutputDirectory target/m2-m6-prep-20270101-01
```

That private directory contains command logs, timestamps, exit codes, the base revision, dirty-tree state and before/after SHA-256 source identities. Source identities were unchanged during the run. The JSON physical result is `blocked`; physical trial fields remain unfilled in `bench-record.json`. Keep logs, generated WAVs and any later instrument captures local. The source manifests describe this preparation attempt, not a later commit or later documentation edits.

Independent review identified gaps in sparse-timestamp and per-event state/accounting checks. The corrected checker passed 15 generated regressions, including the reproduced false-pass cases. Both saved 48/96-frame replay traces passed rechecking; the timed simulations were not repeated. The local `trace-checker-review.json` identifies the final checker/test content and follow-up results separately from the initial preparation.

## Host checks

| Check | Result and scope |
| --- | --- |
| Environment | Windows x64 build 26300; PowerShell 7.7.0; Rust/Cargo 1.101.0; MSVC 19.52.37032.0; CMake 4.5.0; Ninja 1.13.2; Python 3.14.7 |
| Rust formatting and Clippy | `cargo fmt --all -- --check` and workspace/all-feature/all-target Clippy with warnings denied passed |
| Rust tests | Workspace/all-feature Debug and Release: 79 passed in each profile |
| C++ build and tests | Fresh `build/m2-m6-prep` configuration; the eight M0/M2/M6 ABI, bridge, session, trace, protection, route, format and CLI rejection tests passed |
| Electrical analyzer | Five generated Python tests passed, including invalid/truncated input, clipping, invalid calibration, continued drive and late restart spikes |
| Trace checker | The final 15 generated CLI regressions and both retained replay traces passed; simulation remains ineligible for WASAPI stability |
| Existing output protection | Reusing the preparation directory was rejected before execution; its manifest hash remained unchanged |
| Failed prerequisite record | A separate child process with an empty PATH failed before tool execution; the saved report recorded `preparation_completed=false`, stage `prerequisites` and the failure reason |

The preparation logs retain exact invocations. No Linux, ARM board, physical WASAPI run or instrument measurement was performed in this session. The C++ CLI rejection tests use invalid arguments that terminate before device selection.

## Generated measurement checks

The M2 fixture uses seed `0x41484d32`, 48 kHz and five 512-frame bipolar bursts in 60,000 frames. The split reference has zero lag and unit amplitude. Synthetic A has a 288-frame lag and divisor four; B has a 144-frame lag and divisor two. Calibration recovered zero frames, A recovered 6 ms with zero spread and a 1 ms excess over the 5 ms aim, and the paired level change was 6.020600 dB within the frozen 0.000001 dB tolerance. This verifies the analysis software, not a wired delay.

The 9,648-frame M6 arithmetic fixture recovered a 2 V sample peak at frame 4,847, 0.25 V settled RMS and a 48-frame quiet-tail interval under its deliberately synthetic settings. These are arithmetic expectations, not measured output or physical limits. Real volts-per-code calibration, load ratings, uncertainty and acceptable residual remain unknown.

## Timed memory replay

Both runs used generated stereo bypass, seed `0x41480002`, 480-frame service requests, 960-frame endpoint buffers and 960-frame prefill. Each matched **86,400,000 frames** bit for bit, with zero clamps, trips, gaps, underruns, overruns or observed deadline misses. The offline checker reproduced the summary counts, timing distributions and clean-stop frame balance from CSV data.

| Block frames | Running wall time (s) | ABI calls | Capture max (µs) | Render max (µs) | DSP max (µs) | DSP budget (µs) |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 48 | 0.9666582 | 1,800,000 | 145.8 | 119.8 | 75.1 | 1,000 |
| 96 | 1.0500064 | 900,000 | 708.6 | 548.0 | 705.6 | 2,000 |

Each file represents 1,800 seconds of source samples processed without pacing. Neither run is a 30-minute stability test. The observed maxima include host scheduling but do not establish a worst-case bound, a physical fault response or end-to-end latency. Raw timing rows are retained locally; no failed simulation was discarded or rerun.

## Anonymous endpoint inventory

| Direction | Active endpoints | Supported 48 kHz float mono | Supported 48 kHz float stereo | Query errors |
| --- | ---: | ---: | ---: | ---: |
| Capture | 1 | 0 | 1 | 0 |
| Render | 2 | 0 | 2 | 0 |

The inventory only queried active endpoints and mix formats. It did not initialize streams, select a pair, prove a common hardware clock, inspect physical connectors, verify a USB interface or establish isolation. Endpoint names and serial numbers were not collected.

## Unresolved physical criteria

| Criterion | Current evidence | Smallest next action |
| --- | --- | --- |
| Independent limit and hard mute | Unverified; no physical protection chain or instrument observation established | Identify the load, passive limiting, fail-open disconnect and independent stop; qualify them with the host disconnected |
| Hardware watchdog and rails | Unverified; software watchdog tests cannot establish cutoff or brownout behavior | Provide marker-aware independent supervision and a reviewed power/fault fixture; record synchronized event, rails, enable and load output |
| Calibrated electrical output | Not measured: peak, RMS, power, transient, residual and time to silence | Establish recorder/probe calibration, load uncertainty, observation windows and reviewed limits before acquisition |
| Actual wired delay | Not measured; only synthetic analyzer results exist | Select a shared-clock duplex interface; perform before/after split calibration and simultaneous reference/return capture for both block sizes |
| Actual stability | Not tested; memory replay is unpaced | After protection and short baselines, record each claimed 30-minute live configuration and independent source/output observations |
| Physical faults and recovery | Not tested: startup, route loss, malformed input suppression, starvation, late service, overload, host loss, power loss and restart | Use the runbook matrix; identify controlled injection adapters where the production CLI cannot inject the fault |
| Microphone placement | Not measured | Establish repeatable source/room geometry and permitted material after qualifying the electrical route |

These entries describe missing confirmation or measurement, not an inventory assertion that the user owns no such equipment. The complete [equipment and conditions checklist](M2-M6-BENCH.md#hardware-and-conditions-to-establish) separates the required capabilities. No physical criterion was waived or marked passed.
