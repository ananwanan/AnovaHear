# M6/M2 bench acceptance preparation

[Milestones](MILESTONES.md) · [Output protection](M6.md) · [Windows streaming](M2.md) · [Electrical analysis](M6-MEASURE.md) · [Delay and placement](M2-MEASURE.md)

This runbook prepares one Windows wired bypass route for M6 and M2. It does not close either milestone. Complete independent protection qualification with the host disconnected before opening a live route. Use an isolated instrumented load throughout; connect no listener, headphones or speakers to the experimental output. Keep M3–M5 processing disabled.

The [2027-01-01 preparation record](M2-M6-PREP-REPORT.md) separates reproduced software checks and anonymous endpoint inventory from the remaining physical measurements.

Software results, timed memory replay and physical observations are separate evidence classes. A replay of 1,800 seconds of generated samples is not a 30-minute stability run. Endpoint inventory establishes counts and reported mix formats only; it cannot establish wiring, a shared clock, calibration or independent protection.

## Work that can run without a bench

On Windows, run the [preparation script](../scripts/Prepare-M2M6Bench.ps1) from the repository root with PowerShell 7.3+, stable Rust, Python 3.10+, CMake 3.21+, Ninja, MSVC x64 C++ tools and a Windows SDK installed:

```powershell
pwsh -NoProfile -File scripts/Prepare-M2M6Bench.ps1
```

The script creates a unique `target/m2-m6-prep-<UTC>-<suffix>` directory. To choose a different fresh destination, supply `-OutputDirectory <new-directory>`; an existing destination is rejected. The build directory is `build/m2-m6-prep`.

It runs formatting, Clippy, Rust Debug/Release tests, the relevant M0/M2/M6 C++ checks and the Python measurement/trace-checker tests. It creates the [synthetic delay/placement fixtures](M2-MEASURE.md#verify-the-instrument-analysis-without-a-device) and [M6 electrical arithmetic fixture](M6-MEASURE.md#verify-the-analyzer), queries endpoint inventory without starting audio, then runs each 48/96-frame timed memory replay once and checks its trace. CLI rejection tests invoke invalid arguments that stop before device selection. Preparation never starts a valid live run, submits `ARM`, starts playback or records audio. Preserve every failed timing replay before investigating or repeating it.

| Local output | Meaning |
| --- | --- |
| `preparation.json` | Commands, checks and source provenance; physical acceptance remains blocked |
| `sources-before.json`, `sources-after.json` | SHA-256 content identities for tracked and untracked source files; a change during preparation invalidates the attempt |
| `logs/` | Local command logs; review and sanitize before sharing |
| `fixtures/` | Generated probe, synthetic recordings, M6 numeric capture and offline analysis results; no physical measurements |
| `simulation-48/`, `simulation-96/` | Timed memory replay traces, retained even on a failed attempt |
| `bench-record.json` | Unfilled route, limits and physical trial fields for the bench owner |

The separate [trace checker](../scripts/m2_trace_check.py) can inspect a saved attempt without accessing devices:

```powershell
python -B scripts/m2_trace_check.py target/m2-m6-prep-example/simulation-48
python -B scripts/m2_trace_check.py target/bench-48-stability-01 --require-wasapi-stability
```

Substitute the actual directories. Exit zero means the digital trace passed the selected checks; `physical_acceptance` remains `unverified`. A manually supplied `wasapi` trace must still be reconciled with instruments and the physical record. These checks do not authenticate where a file was acquired.

Keep generated fixtures and local evidence in a fresh directory below `target/`. Do not overwrite an earlier attempt. Record the Git revision, working-tree changes, toolchain, exact commands, exit codes and evidence class with each result. A software success does not change a physical check from `unverified` to `passed`.

## Hardware and conditions to establish

The following items have no confirmed physical evidence in the M2/M6 reports. `Unverified` means that the setup or observation has not been established; it is not a claim that the equipment is unavailable locally. A bench owner must identify the actual configuration before the dependent trial can proceed. Keep serial numbers, endpoint names and raw captures in private local records.

| Required item or condition | Minimum recorded evidence | What remains blocked without it |
| --- | --- | --- |
| Wired full-duplex interface | Model and driver revision; one verified clock domain; mapped input/output connectors; 48 kHz float32 Windows mix formats with equal mono or stereo channel counts | Live M2 routing, negotiated timing and drift |
| Isolated resistive load and wiring | Resistance and uncertainty, rated dissipation, connector map, isolation method and a reviewed gain/attenuation chain | All experimental output and electrical limits |
| Independent passive limit | Fixed limiting after the last adjustable analog gain; review of both polarities, tolerances, load range, worst-case DAC output and alternate feeds | Overload and stuck-disconnect protection |
| Independent hard mute | Normally open, energized-to-enable disconnect on both channels; physical stop independent of host, USB and application; observed contact state | Physical mute, host failure and recovery |
| Independent supervisor | Separately clocked validation of advancing source markers; declared cadence and timeout; rail monitoring; latched fail-open behavior and deliberate physical re-enable | Watchdog, stale replay, reset and brownout qualification |
| Independent source | Generated probe and fault-drive capability; documented level and marker sequence; continuing drive during mute trials | Delay, overload, mute and recovery observations |
| Simultaneous recorder and probes | Common-clock reference/return acquisition; calibrated ranges, bandwidth, coupling and probe ratios; no clipped samples | Actual wired delay and calibrated electrical output |
| Synchronized fault acquisition | Event marker, relevant rails/contact state and output captured on a common timebase; enough channels or a documented measurement arrangement for each trial | Fault-to-silence, restart and transient timing |
| Reviewed power/fault fixture | Controlled removal/restoration of interface and supervisor power, rail-fault injection within reviewed equipment ratings, observable enable state | Power loss, brownout and reset tests |
| Route isolation | Direct monitoring, AGC, effects, other clients and alternate outputs disabled; microphone/speaker feedback paths excluded | Attributing the measured return to the intended application |
| Calibration and declared limits | Before/after references, load and measurement uncertainty, accepted drift, electrical limits and observation windows fixed before acquisition | Any physical pass/fail decision |
| Placement fixture | Fixed source/room geometry, microphone positions, repeatable source/noise levels and licensed speech provenance | M2 microphone comparison |

A two-channel audio recorder can measure electrical reference-to-return delay. It may not provide the extra synchronized event, rail and contact channels or transient bandwidth needed for fault qualification. Specify the acquisition arrangement per trial rather than assuming one instrument covers every case. Do not use the experimental host as the sole recorder or stop mechanism for host-loss tests.

## Freeze the local test record

Complete these fields before energizing the load. Use `not measured` or `not established` until evidence exists. Leave unknown numerical limits unset; do not copy the synthetic analyzer examples, the digital ±0.125 FS ceiling or the software watchdog interval into physical acceptance limits.

| Record | Required contents |
| --- | --- |
| Identity | Local run ID, date, code revision and changes, toolchain, Windows build, interface/driver/firmware revision |
| Route | Physical connector map, measurement points, gain and attenuation, shared clock, channel layout, selected block size and bypass mode |
| Protection | Limit/disconnect/supervisor design revisions, stop path, expected marker cadence, timeout, open-state observation and deliberate recovery method |
| Measurement | Instrument/probe models, ranges, bandwidth, coupling, sample rate, ADC resolution, volts per code, load resistance, uncertainties and calibration dates |
| Limits | Maximum electrical sample/instrument peak, steady RMS and load power, transient allowance, mute residual, maximum time to silence and measurement uncertainty margin |
| Trial definition | Input generator/seed or permitted source ID, source levels, event marker, pre-event/transition/settled windows, repetitions and predetermined stopping criteria |
| Calibration | Split-reference skew and electrical reference before/after, allowed drift and rejection criteria |
| Result | Actual maxima and distributions, faults, missing observations, local artifact references, pass/fail/inconclusive decision and next action |

Choose limits from the reviewed instrument, load and protection design ratings. There is no universal voltage, load resistance or residual threshold supplied by this repository. Review the full waveform and the measurement uncertainty even when an analyzer exits successfully.

## Gate 1: qualify protection with the host disconnected

Keep the disconnect open initially. Use the reviewed independent source and instruments to validate the [M6 hardware strategy](M6.md#independent-hardware-strategy). Record both upstream drive and load output, and preserve an event marker on the instrument clock.

| Trial | Required observation |
| --- | --- |
| Cold power-up and restoration | Output remains isolated; rails and enable settle without an unaccepted transient; restoration alone never enables output |
| Independent limit and overload | Both polarities and channels remain within the declared electrical peak, steady RMS and power limits for isolated peaks, steps, sustained drive and periodic bursts |
| Physical stop with continuing drive | Stop opens independently of the host; contact state, transition peak, time to silence and settled residual meet the predeclared criteria |
| Disconnect failure case | The reviewed stuck-contact test confirms passive limiting remains effective; do not improvise a bypass of the protection chain |
| Missing, stuck, replayed or out-of-sequence markers | Supervisor removes and latches enable within the declared bound; a free-running heartbeat cannot substitute for advancing audio markers |
| Disabled monitor, reset and rail fault | Enable drops; both fault and restoration edges meet the predeclared limits; a held release button cannot automatically re-enable output |
| Deliberate recovery | Healthy inputs, observed open state and a new physical release action are all required |

Measure repeated trials as declared beforehand. Use the [M6 CSV procedure](M6-MEASURE.md#prepare-a-measurement) for each output channel and retain the original synchronized acquisition. The CSV analyzer cannot establish the source continued, the event frame is correct, the wiring is isolated or an analog transient was captured adequately.

If the hardware is missing, calibration is unknown, a required event cannot be observed or any check fails, record that criterion separately and retain the open disconnect. The software preparation remains usable while these conditions are resolved.

## Gate 2: establish short M2 baselines

After Gate 1 is supported by physical evidence, verify the selected capture/render connectors, shared clock, disabled direct monitoring and equal 48 kHz channel formats. Start with protected bypass only. Run endpoint selection locally; `ARM` follows the existing physical route verification and does not replace the independent interlock.

From the repository root after preparation, use new output names:

```powershell
./build/m2-m6-prep/anovahear-stream.exe run 48 60 target/bench-48-short-01 --isolated-bench
./build/m2-m6-prep/anovahear-stream.exe run 96 60 target/bench-96-short-01 --isolated-bench
```

These are manual live commands, not preparation commands. Run them separately. Keep the independent physical stop available throughout. Record the actual negotiated capacities and engine periods, startup flags, processing/service distributions, queue sizes and all counters. When the larger endpoint engine period is 480 frames, prefill is 960 frames, or 20 ms of input accumulation; measure the complete delay rather than interpreting the 1/2 ms DSP block period as path delay.

For each supported channel layout and block size, record a split-reference calibration, the simultaneous input reference and protected output, and a second split calibration afterward. Follow the exact [60,000-frame stereo PCM16 procedure](M2-MEASURE.md#capture-the-wired-route). Retain all five burst lags, median, maximum, spread, drift and ambiguity checks. Compare the measured maximum with both the 5 ms aim and the 10 ms embedded reference. A missed target remains a reported gap even if the stream runs successfully.

Verify that app mute removes the return; otherwise direct monitoring or reference leakage may be producing a false low delay. Repeat after a fresh restart. Never align the recorded channels independently or subtract converter/application buffering from the measured delay.

## Gate 3: physical fault and recovery matrix

Run fault trials separately from stability tests. Use 48- and 96-frame blocks, both output channels and each claimed mono/stereo layout; record unsupported configurations explicitly. Repeat applicable checks after a change to route, gain, driver, interface, processing or protection. The Windows route has no model or optional worker, so record those cases as not applicable with that reason; MCU DMA cases remain target-specific.

| Trial | Trigger and retained evidence |
| --- | --- |
| Startup and restart | Cold boot and stop/start; output before release, startup transient, distinguishable new marker and absence of old data |
| Invalid setup | Rejected selection/format with independent mute engaged; physical output remains suppressed |
| Invalid samples or buffer | Controlled test adapter and an observed suppression path; ordinary CLI operation does not exercise malformed spans |
| Manual mute | Continuing generated drive; software request and independent physical stop tested separately; marker, contact state, time to silence and residual |
| Endpoint loss or route change | Remove/disable each selected endpoint separately; no alternate endpoint takes over; retain terminal reason and instrument trace |
| Starvation, overrun and late service | Controlled, separately identified fault injection; no stale replay and measured response; simulations alone do not satisfy this row |
| Host stall and process loss | Stop advancing markers, stall the host and stop the process in separate trials; verify independent cutoff and latch |
| Gain and overload | Generated peaks, level steps, sustained and periodic drive at the reviewed input levels; both polarities/channels; no acoustic feedback loop |
| Power loss, brownout and reset | Reviewed fixture only; interface/supervisor power tested separately; fault/restoration edges, residual and no automatic re-enable |
| Recovery | Reconnect the original route while muted, revalidate it, create a new session and use a distinct marker; observe initial silence and no old marker |

The current production CLI has no command for every fault injection. Missing controlled adapters, source patterns or fault fixtures are blocked test conditions, not successful observations. Capture glitches shorter than the exported sample interval with appropriate independent instrumentation. On an unexplained transient, drift, alternate feed or lost isolation, engage independent mute, preserve diagnostics and resolve the cause before a new attempt.

## Gate 4: real elapsed stability

After short baselines and applicable fault behavior are understood, run an uninterrupted baseline on the selected route:

```powershell
./build/m2-m6-prep/anovahear-stream.exe run 48 1800 target/bench-48-stability-01 --isolated-bench
./build/m2-m6-prep/anovahear-stream.exe run 96 1800 target/bench-96-stability-01 --isolated-bench
```

Run each claimed block-size configuration separately. Each must contain at least 1,800 seconds of actual running time and an independent observation of the source and output. Memory replay, requested duration and process exit code alone cannot establish this result.

Apply all [M2 trace acceptance rules](M2.md#read-a-trace): `mode=wasapi`, at least `1800000000000` running ns, clean terminal mute, no fault/cancellation/exhausted trace, consistent frame accounting and zero unexplained interruptions, deadline misses, timestamp errors, gaps, underruns, overruns or clamps. Review startup flags. Retain worst observed execution times separately from measured end-to-end delay. Record drift and host resource use; deliberate fault trials do not belong in this trace.

## Gate 5: microphone placement

After the electrical route is qualified, use the [placement protocol](M2-MEASURE.md#compare-microphone-positions). Change only microphone geometry at fixed gain and processing, then repeat in reverse order. Record source/noise geometry and levels, room conditions and both raw reference/return recordings. The probe matcher is for generated bursts only. Permitted speech comparisons in quiet, steady noise and a competing voice require separate matched intervals and source-rights records.

Report electrical delay, acoustic travel, reference-relative level and recognition claims separately. These measurements do not establish a listening benefit or clearance for a listening trial.

## Handoff and milestone decision

Keep raw audio, endpoint names, serial numbers and private paths local. Share only sanitized configuration descriptions, numeric results and artifact identifiers after review. Preserve failed and incomplete attempts as well as passes. Populate each row in [M6 physical acceptance](M6-REPORT.md#physical-acceptance) and [M2 physical acceptance](M2-REPORT.md#physical-acceptance) with its own measured result or blocker; do not replace all open rows with one general success statement.

M6/M2 remain blocked until their respective physical exit criteria have evidence. The first unresolved dependency is a verified independent protection chain on an isolated calibrated load with the host disconnected. Successful software preparation makes that next trial reproducible; it cannot supply the missing physical observation.
