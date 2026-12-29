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

## M3 numerical protocol

Frozen on 2026-12-27 before evaluating the candidate. Use generated 48 kHz signals only, with no level matching, resampling, added noise, playback or random seed. Compare the unchanged bypass, a two-band unity sum and independent low/high WDRC. The proposed bank is a 65-tap symmetric, DC-normalized Blackman-windowed sinc and its complement relative to a 32-frame delay. Repeat the fixtures after reset and with 48- and 96-frame partitions. Compare sample bits across those runs on each host.

| Check | Fixture and metric | Required result |
| --- | --- | --- |
| Reference and isolation | One active stereo channel at a time, both directions. Unit impulse at frame 47 and one-second linear 20–20,000 Hz sine sweep at 0.75 FS peak. Append silence to retain the response. | Bypass bit exact. Inactive samples exactly zero in unity and WDRC. |
| Unity reconstruction | Compare both fixtures at 1,500, 3,000 and 10,000 Hz crossovers against bypass delayed by the measured lag. Include startup and tail. | Maximum absolute error ≤ 0.000001 FS, RMS error ≤ 0.0000001 FS. Unity WAV rounds back to the original PCM16 codes. |
| Delay | Locate the impulse peak and maximize the sweep dot product against the input for integer lags 0–64. Compute group delay from adjacent impulse DFT phase differences at 125 Hz spacing through 20 kHz. | Unique peaks at 32 frames. Each group delay within 0.01 frame of 32. |
| Band selection | Keep low gain at unity and set high gain to −6.0206 dB with 1:1 ratios. Measure impulse transfer magnitudes for 3,000 and 6,000 Hz splits. | At the split, 0.75 ± 0.002. At 3,000 Hz below and above it, respectively 1 and 0.5 ± 0.002. |
| Static WDRC | Use DC for low and alternating polarity at Nyquist for high to hold absolute level constant. Step through −60, −42, −36, −30, −12, −30 dBFS, then silence, 600 ms each. | Mean output magnitude over the last 48 output frames before the next input transition (32 frames before the next aligned edge) within 0.01 dB of the analytical curve on each nonzero plateau. Exact silence after the FIR clears. |
| Dynamics | For −30 → −12 → −30, recover the envelope from the measured gain above the knee. Measure the first 63.212% crossing of each linear envelope change after the FIR transition. Count from the delay-aligned step, including the crossing sample. | Attack and release each within 0.25 ms of their specified time constant. |
| Transient peaks | Compare both complete step responses with a separate binary64 convolution and detector. Measure maximum upward-step output relative to settled analytical output, in dB, including the FIR edge. | Overshoot within 0.025 dB of the model, maximum sample error ≤ 0.0001 FS, absolute output peak below 1 FS on these fixtures. |

Use a 3,000 Hz split for the level tests. In low/high order the knees are −42/−36 dBFS, ratios 2:1 and 3:1, gains +6/+3 dB, attack 5/10 ms and release 25/50 ms. For magnitude `x`, smooth linear peak level `e` by adding `(x - e) * (1 - exp(-1 / (48 * time_ms)))` to the previous value, using attack on rises. Start at zero. Gain in dB is the configured gain less `max(0, 20 log10(e) - knee) * (1 - 1/ratio)`, with no reduction at zero.

The unity limits allow binary32 rounding in subtraction and summation while staying well below half a PCM16 code. Phase and gain tolerances allow small residuals from the finite window and coefficient rounding while resolving a single frame or an incorrect band. Level and model tolerances allow accumulated rounding over thousands of detector updates. The crossing window allows 12 samples for edge ringing and discrete time measurement. These limits apply to the specified host fixtures. Preserve deviations and investigate failures before changing any threshold. Record host timing separately from filter delay and physical measurements.

## M4 numerical protocol

Frozen on 2026-12-27 before the first candidate measurement. Compare immediate bit-exact bypass with nonlinear frequency compression alone at 48 kHz. Use identical samples, no level matching, no playback and no added noise. The target for frequency `f` above transition `T` is `T × (f/T)^(1/R)`, otherwise `f`. Use T = 3000 Hz and R = 2 unless stated. The candidate uses a 512-frame periodic Hann analysis and synthesis window, 128-frame hop and integer-bin shifts. Retain raw startup and tail for core tests. Align by 512 frames for signal comparisons. Analyze spectra independently with a 1024-frame periodic Hann window (46.875 Hz per bin).

| Check | Fixture and metric | Required result or decision rule |
| --- | --- | --- |
| Continuity and isolation | Repeat after reset at 48 and 96 frames per call. Mix legal partitions, compare independent lanes and exercise both stereo directions. | Identical sample bits across partitions and reset on the same host. Silent channels and drained state stay zero. Reject bad blocks without consuming history. |
| Delay and edges | Place unit impulses around call and hop boundaries. Report peak position, spread before and after the aligned edge and peak level. Locate the peak of an isolated low-frequency Gaussian pulse (standard deviation 24 frames). | Pulse maximum at lag 512. Report impulse smearing separately. The transform can redistribute energy in time. |
| Lower band | Use 0.5 FS peak mono sines at 1500, 2718.75 and 2906.25 Hz. Compare the steady interior, at least 512 frames from either edge, including hop and call seams. | Maximum absolute aligned error ≤ 0.00001 FS. Report worst first-difference error across seams. |
| Mapping | Use steady bin-centered 6000, 12000 and 18000 Hz sines at 0.5 FS peak. Also change transition and ratio independently. | Dominant peak within 93.75 Hz of the law and within 1 dB of the input peak. Old tone at least 30 dB down when separated by over 375 Hz. |
| Sweep | Two-second 0.5 FS peak linear chirp from 240 to 19440 Hz. Locate the strongest bin every 100 ms from 0.1 to 1.9 s in centered windows. | Reference within 46.875 Hz of instantaneous frequency, candidate within 187.5 Hz of the law. Report levels and worst deviations. |
| Collision | Add 11906.25 and 12187.5 Hz sines, each 0.25 FS peak, with equal then opposite signs. Measure the two original lines, mapped peak and steady RMS. | Flag loss of separation or a level change over 3 dB. Report each sign, including cancellation. |
| Permitted Mandarin | Use locally synthesized Mandarin fricatives, affricates, a vowel control and connected material with documented provenance. Compare aligned PCM16 in both partitions. Sum Hann power with 50% overlap over the whole file. | Report changes below 2500 Hz, 2500–3000 Hz, 3000–6000 Hz and above, high-band centroid, peak and saturation. Flag changes over 1 dB below transition in either band, over 3 dB overall, saturation or reduced separation of cue centroids. |

The low-band tolerance allows FFT rounding below half a PCM16 code. A stationary peak has one analysis bin of allowance for mapping and inspection quantization. The sweep allowance includes motion across the window and changing peak assignment. The dB flags are engineering comparisons only. Keep the stage disabled by default if a regression appears, a numerical gate fails or processing delay exhausts the wired budget. A documented negative result can resolve this comparison. Measure host call times and memory separately. No spectral test establishes intelligibility or benefit.

## M5 numerical protocol

Frozen on 2026-12-27 before candidate measurements. Can a learned gain using short-term spectral information reduce error against a clean target beyond a fixed noise-power rule, especially with a second voice? How much changes just by moving a simulated microphone? Use only generated signals at 48 kHz. Keep the C ABI and live routes on bypass.

Use the [M4 reference inputs](M4-FIXTURES.md#reference-inputs) for evaluation only. Pad the mono sequence with 0.5 s of silence at each end. Concatenate the nine individual initial probes in reverse file order and append the vowel. Use linear interpolation at 1.25 times the original rate and repeat to length for the competing voice. This models a change of pitch and timing using one synthesizer. Mix either no interference, stationary uniform noise (NumPy PCG64 seed 5), or the competing voice. Reuse the same sources and timing throughout.

| Simulated placement | Target RMS over unpadded sequence | Noise RMS | Competing voice RMS |
| --- | ---: | ---: | ---: |
| Listener | 1/32 FS | 1/64 FS | 1/32 FS |
| Close to target | 1/8 FS | 1/64 FS | 1/64 FS |

These fixed linear transfers model direct sound only. Preserve gain differences. Round each scaled stem to PCM16 separately, sum exactly and reject overflow. Use the clean stem at that placement as the reference. Compare placements at fixed processing, then algorithms on byte-identical mixtures. No playback, output normalization or time shift. For each mixture repeat bypass, deterministic suppression, model and unavailable-model fallback at both 48 and 96 frames per call.

| Check | Method and requirement |
| --- | --- |
| Alignment and continuity | No sample displacement. Impulses around 48/96 boundaries retain a unique peak at lag zero. Account separately for the 48-frame analysis interval. Bit equality for bypass, partition changes, reset and independent lanes on the same host. No leakage, missing frames or saturation. Reject malformed blocks without consuming state. |
| Gain | For each channel and 48-frame hop let N = (1/64 FS)² and P = mean square. Baseline gain is max(0.25, 1 − N/max(P,N)). For the optional model use a fitted 4 × 4 gain table indexed by P/N at 1, 2, 8 and within-hop first-difference energy divided by signal energy at 0.125, 0.75, 1.5. Equality enters the higher bin. Both start at unity, move halfway to each estimate per hop and interpolate linearly over its 48 samples. Compare against binary64 calculations away from bin edges within 0.000002 FS to allow binary32 accumulation. No amplification. Require at least 6 dB steady attenuation of a 1/64 FS constant by the baseline after 20 hops. |
| Removal | Missing, unreadable or malformed optional weights must select the baseline. Require identical output to a continuous baseline from the first call after model removal, including warmed state. No file access on the processing path. |
| Quality | Report 10 log10 of full-file clean energy divided by squared error energy, higher is better. Mark exact matches separately. Report RMS and peak in FS, suppression over both interference-only flanks, and quiet RMS and high-band power changes (≥3000 Hz, [M4 Hann analysis](#m4-numerical-protocol)). Flag losses over 1 dB in either quiet measure and any reduction in error ratio versus bypass. |
| Decision | Require at least 1 dB improvement over the baseline in both competing-voice mixtures to justify the model, with no regression in noise or quiet. These are engineering flags, not perceptual thresholds. Keep bypass as default on any regression. Record a negative result and fallback even if neither processor is retained for live use. |

Report host execution times, misses, state and buffering apart from sample lag. Neither synthetic placement nor an unpaced timer provides physical evidence for M2.

## M6 digital protocol

Fixed on 2026-12-27 before evaluation. Use the 48 kHz mono and stereo reference route. Keep the raw M0 copy and M1 files unchanged. Test the last stage with both bypass and generated post-processor output. Keep M3–M5 experiments off devices. Use sample bits, no time shift or level matching. These are engineering choices for fault injection with no acoustic calibration.

| Check | Required result |
| --- | --- |
| Valid packets | Assemble 48 or 96 frame DSP calls. Protect 1–4,096 interleaved render frames at a time. Repartition across calls and repeat on fresh routes. Preserve every bit within ±0.125 FS, including signed zero, until a trip. No added frames or cross-channel gain. |
| Isolated peaks and gain steps | Clip finite excursions independently to ±0.125 FS, including post-DSP peaks above 1 FS. Count changed samples in successful protection calls. Reject capture outside ±1 FS. |
| Sustained level | For each channel start at zero, add 3 for each magnitude ≥0.125 FS and subtract 1 down to zero otherwise. At 14,400 on either channel, reject the entire current packet on both. Expect a trip on high frame 4,800 for a continuous full-scale input (100 ms). Verify mixed duty and alternating polarity. The trip frame is independent of packet size. Discarded prefixes can differ. |
| Suppression | Start muted. On invalid input, starvation, overrun, discontinuity, stop, deadline, watchdog or protection failure, latch off and discard pending data. Require positive zero throughout a trusted failed output. Suppress the device submission independently on any known failure. Never write through untrusted spans. A fresh validated session must start silent with no prior marker. |
| Time and load | Fail at or above a block or service period, 100 ms without progress in either direction or 2 s without leaving priming. Test just below and at cutoffs with a simulated clock. Separately time both unpaced [M2 fixtures](M2.md#build-and-verify-without-audio) with the protection stage included in render. Record misses even on failed runs. |

The peak limit retains the M2 sample ceiling. The accumulator catches prolonged limiting even with short gaps, while allowing isolated peaks to decay. Neither detects every feedback pattern, inter-sample peak or excessive downstream gain. Apply the [fault matrix](#fault-matrix) and predeclare independent instrument limits for each physical route. A missing calibration, load, external mute or physical observation leaves the corresponding acceptance blocked.

## M7 mobile protocol

Fixed on 2026-12-27 before evaluation. Can a phone sustain protected USB bypass through interruptions and route changes, and what changes on a wireless duplex route? Evaluate Android and iOS independently. Use generated samples and the [M6 digital protocol](#m6-digital-protocol). Keep optional controls and the most recent synthetic caption off the audio path. Test with both absent.

| Check | Required result or decision rule |
| --- | --- |
| Selection | Explicit permission, isolated load confirmation and one verified duplex route before arm. Use mono float32 at 48 kHz and 48-frame DSP calls. Reject other formats, ambiguous endpoints and missing permissions while muted. No automatic retry or fallback to built-in speakers. |
| Reference | After priming, require bit equality within the M6 ceiling with no drops or reordering. Vary callback sizes independently of DSP blocks. Test the same samples on a wireless probe with mandatory zero output, including after priming. Do not infer wireless audio delay from a silent sink. |
| Transitions | Deny and revoke permission, interrupt, background, unplug, replace the route, stop locally and simulate a remote mute. Require terminal silence once detected, even with a pending packet. Require fresh selection, validation and deliberate arm. Check a different marker after recovery. A caption or control stall must never stall audio. |
| Timing | Use monotonic time. Stop at or above 1 ms per DSP call or the requested render duration per callback, 100 ms without progress in either direction or 2 s still priming. Test the boundaries with an injected clock. Record distributions and the exact worst observation separately from the simultaneous two-channel delay test. Apply the [engineering targets](#engineering-targets) and [fault matrix](#fault-matrix) on each proposed bench audio route. |
| Power | Measure the same device at idle, on USB and on each available wireless probe under matched screen, thermal, radio and charge conditions. Repeat in reverse order. Compare calibrated battery-side energy per unit time and peak current. Record uncertainty and any changed accessory supply separately. Do not infer runtime from a short run. |
| Decision | Require physical timing, power, stability, transition and independent protection evidence for bench audio. Keep silent probes and caption or control trials companion only. Reject unsupported routes with reasons. Leave untested cases open, even if builds and memory tests pass. |

## Raspberry Pi bench tests

Use the [M7.5 setup](M7.5.md#bench-setup) and the [engineering targets](#engineering-targets). Record the Pi model, OS and kernel, audio interface, mixer settings, negotiated formats, period and buffer sizes, and power source. Keep the output on an instrumented load throughout.

### M7.5 digital protocol

Fixed on 2026-12-28 before measurements. Compare immediate bypass with the [M3 unity bank](M3.md#processor-contract) at 3000 Hz, using generated signals only. This is the only opt-in processed route for the Pi. Keep compression, frequency lowering, suppression and models off the device. Apply the [M6 digital rules](#m6-digital-protocol) after either mode.

- At the C ABI use the same xorshift32 sequence (seed `0x41480001`), extremes, silence and boundary impulse on host and target. For mono and each stereo lane compare bypass bits directly. Against the input delayed by 32 frames require unity peak error ≤ 0.000001 FS, RMS error ≤ 0.0000001 FS and zero leakage, using the M3 rounding allowances. Repeat after reset and at 48 and 96 frames with bit equality on each host.
- At the adapter use signed little-endian PCM16, mono or left/right stereo. Vary 48 kHz device periods independently of DSP calls. Split reads and writes, including zero progress, across block boundaries. Require silence for one playback period, then exact PCM codes after the declared delay, rounding and final ±4096-code ceiling. No skips, duplication or channel swaps. Count any remaining captured frames discarded at explicit shutdown separately.
- Exercise both modes with simulated faults. Reject unknown formats or a missing route confirmation before capture starts. Stop on the first fault, including at a DSP or service period, 100 ms without either direction advancing, or 2 s without completing priming. Suppress pending writes, drop both directions and require a fresh selection and arm. Time unpaced memory replays separately from deterministic checks.

### Physical evidence

| Test | Evidence to collect |
| --- | --- |
| Digital comparison | Compare identical fixtures at the DSP boundary on the host and Pi. Check bit equality in bypass and declared tolerances for each enabled stage. Measure the physical path separately. |
| Wired delay | Disable hardware direct monitoring. Record the generated reference and protected output simultaneously, first in bypass and then with the selected processing. Report the endpoints, repetitions and delays for each mode separately from DSP execution time. |
| Sustained operation | Run locally with no phone, PC or network dependency. Record block times, CPU and memory use, missed deadlines, dropped blocks, capture overruns and playback underruns. Separate deliberate fault tests from the stability run. |
| Protection and recovery | Repeat the applicable [M6 checks](#fault-matrix) in both modes. Unplug and reconnect the USB interface, force starvation and restart the process. Verify mute, absence of stale audio and deliberate recovery on the intended route. |

Keep native Pi measurements separate from host tests, cross-compilation and MCU results. A missing board or measurement setup leaves the corresponding physical checks unverified.

## M7.6 Android protocol

Apply the existing [M7 protocol](#m7-mobile-protocol) to the output bench without changing its limits. For input-only monitoring and captions use selected mono float input at 48 kHz. Reject an invalid or replaced selection. Allow 2 s for the first input callback, then require progress within 100 ms. Reject non-finite samples, out-of-range input, missed callback periods and queue overflow. Exercise full and empty queues, rollover, stale display rejection and stop on background. Test captions with the microphone denied first.

| Check | Decision rule |
| --- | --- |
| Display | Use the M1 1,024-point periodic Hann convention. Expect 1500 Hz at bin 32 for a 0.5 FS sine, peak −6.0206 dBFS and RMS −9.0309 dBFS within 0.001 dB. Silence reads at the −96 dBFS display floor. |
| Generated lab | Compare each of three [fixtures](M7.6.md#offline-lab) with every mode. Require bypass bit equality, the M3 unity error bounds after 32 frames, finite repeatable results and clean invalid-selection rejection. Compare the frequency compressor with the documented 512-frame alignment. |
| Local captions | The model must load without network or microphone access. Silence must produce no final text. Test the optional synthesized phrase separately. Bound text to 160 characters, keep only the latest phrase and clear after five seconds or on stop. Record omissions and recognition failures without transcripts. |
| Physical phone | Measure startup, input cadence, skips, callback budget, memory, CPU, thermal state, power and stability per task. Measure caption onset with permitted generated speech. Measure wired end-to-end delay, protection, disconnect and recovery separately on the isolated USB bench. A successful install or inference cannot qualify a route. |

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
