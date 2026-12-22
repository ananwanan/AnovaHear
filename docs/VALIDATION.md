# Validation and safety

[Milestones](MILESTONES.md) · [Architecture](ARCHITECTURE.md) · [M0 test cases](M0.md#acceptance-cases)

A result is useful only when another developer can tell what was tested, on which signal path, and what remains unknown. Keep software, hardware and human outcomes separate.

## Engineering targets

| Quantity | Initial target | How to evaluate it |
| --- | --- | --- |
| Processing format | 48 kHz, 48 or 96 frames per block | Check the negotiated device format and record any conversion. |
| Callback | Finish inside the block period, with zero allocation and zero blocking | Report median, p95, p99, worst observed time, run duration, missed deadlines, underruns and overruns. |
| End-to-end wired delay | Aim for ≤5 ms. Use ≤10 ms as the initial embedded prototype target. | Measure capture through output on the actual route. Identify electrical and acoustic endpoints separately. |
| Stability | First wired run of 30 minutes with zero unexplained dropped blocks | Record count, direction and cause of every interruption. Report deliberate fault injection separately. |
| Runtime | Aim for 8–12 hours in a named operating mode | Measure the complete device from full charge to its defined shutdown point. Include radio, codec, controls and conversion losses. |

These figures are design targets. Meeting them does not establish comfort, safe sound pressure or improved speech recognition. Report each missed target and the next design decision. Keep the original target visible.

## Repeatable comparisons

1. State the question before collecting data. Pick a reference path, a single changed variable and the failure criteria. Specify the sample alignment and numerical tolerance in advance.
2. Begin with generated silence, impulses, tones, sweeps, steps, seeded noise and channel-isolated signals. Add only speech with documented usage rights. Prefer a generator or external dataset identifier to redistributing audio.
3. Use identical input for algorithm comparisons. For microphone comparisons, repeat the source, room geometry and noise with fixed gain and processing. Include a target voice in quiet, steady noise and a competing voice.
4. Preserve raw timing and level differences. For a level-matched analysis, keep the scaling and alignment offsets alongside the raw metrics. Inspect unexpected peaks, clipping, spectral changes, transient smearing and channel leakage.
5. Measure delay with a known reference signal and simultaneous capture of the input reference and output. Record calibration and the number of repeated trials. Report ambiguous correlation peaks, drift and discontinuities. A callback timer alone cannot measure end-to-end delay.
6. Compare the same fixtures after reset, across legal block partitions and against each optimized implementation. Use bit equality for bypass. For floating-point algorithms, justify tolerances by metric and platform.

## Raspberry Pi bench tests

Use the [M7.5 setup](M7.5.md#bench-setup) and the [engineering targets](#engineering-targets). Record the Pi model, OS and kernel, audio interface, mixer settings, negotiated formats, period and buffer sizes, and power source. Keep the output on an instrumented load throughout.

| Test | Evidence to collect |
| --- | --- |
| Digital comparison | Compare identical fixtures at the DSP boundary on the host and Pi. Check bit equality in bypass and declared tolerances for each enabled stage. Measure the physical path separately. |
| Wired delay | Disable hardware direct monitoring. Record the generated reference and protected output simultaneously, first in bypass and then with the selected processing. Report the endpoints, repetitions and delays for each mode separately from DSP execution time. |
| Sustained operation | Run locally with no phone, PC or network dependency. Record block times, CPU and memory use, missed deadlines, dropped blocks, capture overruns and playback underruns. Separate deliberate fault tests from the stability run. |
| Protection and recovery | Repeat the applicable [M6 checks](#fault-matrix) in both modes. Unplug and reconnect the USB interface, force starvation and restart the process. Verify mute, absence of stale audio and deliberate recovery on the intended route. |

Keep native Pi measurements separate from host tests, cross-compilation and MCU results. A missing board or measurement setup leaves the corresponding physical checks unverified.

## Fault matrix

Exercise applicable cases on an isolated bench before connecting any listener. Revisit them after changes to the codec, route, transducer, firmware or output policy.

| Fault | Required observation |
| --- | --- |
| Startup, restart or route change | Output remains muted until format, state and the selected route are valid. Capture any transient. |
| Bad lengths, invalid settings, NaN or infinity | Reject invalid input without invalid memory access. Suppress affected output and count the fault. |
| Starvation, DMA overrun or missed deadline | Prevent stale replay. Record the event and verify a bounded recovery or a latched mute. |
| Optional worker stalls or a model fails | Continue the validated fallback when available. Otherwise mute. No unbounded queue growth. |
| Gain change, overload or feedback risk | Verify final protection for every mode, including reference and bypass. Measure peak and sustained output under a calibrated load. |
| Mute, watchdog, power loss or brownout | Verify the independent mute path and recovery policy with instruments. Check for unintended output on reset. |

## Acoustic and human evaluation

Digital full scale (dBFS), acoustic sound pressure (dB SPL) and hearing thresholds (dB HL) have different references. Never copy an audiogram into a gain curve. A sample limiter alone cannot set an ear-level sound pressure limit.

Before considering a listening study, have qualified professionals review the device, transducer, calibration, maximum output, failures and applicable approvals. Document the exact configuration and unresolved risks. Use appropriate test equipment and real-ear verification where applicable. Keep unverified hardware on the bench.

For any permitted supervised study, plan comparisons in quiet and noise, word and sentence recognition, listening effort, comfort and preference. Include Mandarin consonant confusions and adverse effects. Use appropriate consent, stop criteria and confidentiality procedures. Report inconclusive or negative results. Never treat a spectral improvement as a clinical outcome.

## Evidence record

Copy these fields into a test report or pull request. Use `not measured` with a reason when a field is unknown.

| Field | Record |
| --- | --- |
| Identity | Milestone, revision, date, toolchain, build profile, platform and board or device revision |
| Setup | Input provenance and seed, channel layout, rate, frames, parameters, route, load and calibration |
| Method | Baseline, single change, expected result, tolerance, exact reproduction commands, sample size and duration |
| Results | Measured values with units, distribution, faults, resource use and a link to sanitized evidence |
| Decision | Pass, fail or inconclusive for each criterion, remaining risk, next action and rollback |

Never publish personal hearing data, voice samples, transcripts, device serial numbers, credentials or private paths. Keep capture and persistence opt-in. Use synthetic fixtures for automated testing. Remove identifying metadata from diagnostics and screenshots.

## Research references

- [OpenMHA research platform](https://pmc.ncbi.nlm.nih.gov/articles/PMC9022875/) covers the progression from offline experiments to real-time processing.
- [Delay preferences in open-fit devices](https://pubmed.ncbi.nlm.nih.gov/36319216/) explains why delay needs its own evaluation.
- [Mandarin speech and adaptive frequency compression](https://pmc.ncbi.nlm.nih.gov/articles/PMC8414550/) motivates measuring consonants and sentences separately.
- [Remote microphones and speech in noise](https://pmc.ncbi.nlm.nih.gov/articles/PMC8072043/) motivates the microphone placement comparison.
- [ASHA guidance on hearing aids for adults](https://www.asha.org/practice-portal/professional-issues/hearing-aids-for-adults/) describes verification of physical fit, actual output and speech outcomes.
