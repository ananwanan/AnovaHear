# M6 · Electrical measurements on an isolated load

[Output protection](MILESTONES.md#m6-output-protection) · [Fault matrix](VALIDATION.md#fault-matrix) · [Analyzer](../scripts/m6_measure.py)

Use an independent recorder across the [isolated resistive load](M6.md#independent-hardware-strategy), with no listener, headphones or speakers connected. Retain the original capture and synchronized event channel locally. The analyzer reads a single numeric channel offline and cannot verify the physical setup, calibration or timing markers. It has no device access or built-in voltage limits.

## Verify the analyzer

The [M6/M2 preparation runbook](M2-M6-BENCH.md) combines the checks below with the Windows build, synthetic delay analysis, anonymous endpoint inventory and an unfilled physical test record.

From the repository root with Python 3.10+ and its standard library, run the [generated checks](../tests/m6_measure_test.py).

```sh
python -B tests/m6_measure_test.py
```

Use 48,000 frames/s, signed 16-bit codes, 0.25 V/code and 8 Ω for the arithmetic fixture only. No random seed, alignment or level adjustment. Require the following results within 10⁻¹² relative error for nonzero values and exact zero for silence. Reject malformed rows, a missing frame, an extra frame, either ADC rail, invalid windows and nonpositive or nonfinite calibration and load values.

| Interval | Generated input | Expected absolute peak | Expected RMS |
| --- | --- | ---: | ---: |
| Before event | 2,400 repetitions of +3, −4 | 1 V | √12.5 / 4 V |
| Transition | 47 zeros and one −8 | 2 V at frame 4,847 | 2 / √48 V |
| Settled | 2,400 repetitions of +1, −1 | 0.25 V | 0.25 V |

The settled signal deliberately has a residual. With a synthetic 0.25 V threshold, require the last excursion at frame 4,847 and 48 frames from event to the start of the quiet tail. A spike on the last frame of a separate four-frame fixture must prevent a quiet-tail result. These synthetic numbers carry no route limits or physical evidence.

## Prepare a measurement

1. Freeze the route, block size, mode, source and gain. Record the output connector, all attenuation, independent protection, load resistance and uncertainty, instrument and probe models, capture range, bandwidth, coupling, sample rate and calibration date. Define acceptance limits, time windows, uncertainty margin and repetitions before recording. Keep serial numbers private.
2. With the same measurement chain, inject an independently measured, unclipped electrical reference at the measurement point. Derive **volts per code** from reference RMS volts divided by measured RMS codes. Include the probe ratio exactly once. Check zero, polarity, linearity, range and frequency response. Repeat the reference after the trial. Record uncertainty and drift. Reject clipping anywhere, gaps, range changes or invalid calibration even when the script succeeds.
3. Record before, during and after each event, including startup, mute, watchdog expiry, loss of power and restart. Capture the event marker on the instrument clock. Choose the event frame from that marker and the end of the transition from the predetermined time allowance. Do not select a quiet tail after seeing the result. For a mute trial use a sustained drive before the event and keep it present during the mute. For a gain step keep the new level steady through the settled window.
4. Export each output channel separately as ASCII CSV with header `frame,code`. Use one unsigned, zero-based contiguous frame index and one signed integer ADC code per row, decimal digits without spaces. End every row with LF or CRLF. Use the original signed two's complement resolution (2–32 bits), sample rate and exact expected capture length. Never normalize or resample. The tool rejects both full-scale codes and any out-of-range value.

## Inspect a local capture

Example invocation for a file with the **synthetic** settings above. Substitute the measured configuration and marker indices for each real capture. Use `python3` if required by the host.

```sh
python scripts/m6_measure.py target/load.csv --rate-hz 48000 --frames 9648 --bits 16 --volts-per-code 0.25 --load-ohm 8 --event-frame 4800 --settled-frame 4848 --residual-v 0.25
```

The JSON reports the full capture and three nonempty windows. The event frame starts the transition and the settled frame starts the final window. Each record gives frame count, duration in seconds, absolute sample peak in volts and its first frame, RMS volts including DC, and mean watts calculated as RMS voltage squared divided by resistance. The script sums squared codes exactly before conversion. A nonzero exit gives no result. Keep raw captures and private paths out of reports.

For mute trials only, supply `--residual-v` with the predeclared maximum absolute residual including the uncertainty margin. Require the pre-event RMS to exceed this value. `quiet_after_frames` counts from the event to the first frame after the last excursion above the limit, zero if none and null if no quiet tail remains. Divide by the sample rate for elapsed seconds. `settled_within_limit` is false if any excursion occurs at or after the settled frame. A successful command reports the measurement even when that check fails. Inspect the entire predeclared observation window, check that the source continued and reject a record too short to cover recovery.

Report the peak over the entire acquisition, the sustained RMS over the chosen steady window, the transition peak and the settled residual for mute trials. Inspect the full waveform locally for missed events and stale markers. Retain independent instrument measurements of short transients and any output between samples. The script cannot establish analog peak bounds, acoustic levels, the cause of a fault or listening clearance. Repeat both channels, all applicable modes including bypass, and every affected fault after changes to the physical path or output policy.
