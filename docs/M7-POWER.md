# M7 · Mobile power comparison

[Mobile experiments](MILESTONES.md#m7-mobile-experiments) · [Evidence record](VALIDATION.md#evidence-record) · [Offline analyzer](../scripts/m7_power.py)

Measure the change in whole-device DC input power on one phone at a time. Use an external meter with simultaneous voltage and current readings. Keep the [independent interlock and isolated load](M6.md#independent-hardware-strategy) in place. No listener, private audio or persistent capture is needed.

## Verify the analyzer

Run the [generated checks](../tests/m7_power_test.py) from the repository root with Python 3.10+ and its standard library. Substitute `python3` as needed.

```sh
python -B tests/m7_power_test.py
```

The one-second fixture samples at 0, 0.5 and 1 s. Baseline is 4 V at 0.25 A throughout. Candidate readings are 5 V at 0.2 A, 4 V at 0.75 A and 3 V at 0.5 A. Require the following JSON values after conversion. The script must also reject skew, gaps, malformed exports and wrong sample counts.

| Series | Mean A | Peak A | Mean W | Peak W | Energy J |
| --- | ---: | ---: | ---: | ---: | ---: |
| Baseline | 0.25 | 0.25 | 1 | 1 | 1 |
| Candidate | 0.55 | 0.75 | 2.125 | 3 | 2.125 |
| Candidate minus baseline | +0.30 | +0.50 | +1.125 | +2 | +1.125 |

This example checks arithmetic only. It supplies no device readings or power budget.

## Collect matched trials

1. Choose one platform, phone model, OS, revision and workload. Compare foreground idle against the active session for each selected route. Separately compare wired and available wireless runs under the same workload where possible. Identify any silent probe, differing output policy or accessory supply explicitly. A comparison with different workloads describes total session cost only. Measure captions and controls separately with the same generated events and screen settings.
2. Use a calibrated supply fixture that accounts for all phone input current with charging and alternate power paths excluded. Identify the measurement boundary, including bus-powered accessories. Record separate accessory measurements if claiming a system total. A charging-port reading with unknown battery contribution cannot establish phone power. If the measurement boundary cannot be verified, leave power unverified.
3. Record meter model, range, resolution, bandwidth, sample period, calibration date and uncertainty. Before and after each pair, check current zero, polarity, voltage and current against independent references across the operating range. Freeze allowable drift and uncertainty before testing. Retain raw captures locally. Reject clipping, missing samples, reversed flow, unknown units or failed calibration.
4. Fix screen brightness, radio state except the route under test, background work, starting charge, ambient conditions, thermal state, generated input, gain and warm-up. Predeclare duration, rate and repetitions. Align each acquisition to the same workload marker on the meter clock. Repeat with the order reversed. Keep startup and injected faults separate from steady operation. Reject a steady trial with an interruption, missed start marker, route change or unmatched window. Record failures separately.

## Export and compare

Export two local ASCII CSV files with the exact header `t_us,voltage_uv,current_ua`. Supply elapsed microseconds from zero, positive microvolts and nonnegative microamps into the device. Use unsigned decimal integers without spaces or quotes, at most 15 digits for time and nine per reading. Terminate every line with LF or CRLF. Use calibrated simultaneous point samples with a fixed integer period of 1–1,000,000 µs. Choose a rate adequate for the workload. Both exports must include the two endpoints, at least two samples, and some positive current. Preserve the recorded timing. Never fill gaps or regenerate timestamps to force agreement.

Example for two 60 s windows with a 1 ms period, including the final sample.

```sh
python scripts/m7_power.py target/idle.csv target/active.csv --period-us 1000 --samples 60001
```

Each timestamp must equal its zero-based index times the declared period. A nonzero exit produces no comparison. The script multiplies voltage by current at each instant, integrates power by the trapezoidal rule and divides by elapsed seconds for mean watts. It averages current with the same weights. Peaks are the largest observed samples. Each `delta` is the candidate summary minus the corresponding baseline summary. The two peak times may differ. Between-sample peaks and physical marker alignment remain outside the analyzer.

Report the numeric JSON with sanitized conditions and pair order, the range across repetitions and measurement uncertainty. Keep serial numbers, private paths and raw logs out of reports. Treat changes within uncertainty or inconsistent across pairs as inconclusive. These windows cannot establish battery runtime, output protection or audio latency.
