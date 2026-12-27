# M2 · Wired delay and microphone placement

[M2 criteria](MILESTONES.md#m2-windows-streaming) · [Measurement protocol](VALIDATION.md#repeatable-comparisons) · [Offline analyzer](../crates/anovahear-lab/src/measure.rs)

The lab generates a repeatable probe and analyzes simultaneous two-channel recordings from an external instrument. It opens no device. Keep the recorder and WAV files local. Use an isolated load with independent protection and no listener. Disable hardware direct monitoring, automatic gain, effects and acoustic feedback paths. Record the route, gain, load, calibration, revision, block size and timing trace with each trial. Identify simulations explicitly. The analyzer cannot infer whether data came from a physical instrument.

## Verify the instrument analysis without a device

From the repository root with stable Rust and the default Cargo target directory, use fresh output names. These commands work in PowerShell or a Linux shell.

```sh
cargo run --quiet --locked --release -p anovahear-lab -- probe target/m2-probe.wav
cargo run --quiet --locked --release -p anovahear-lab -- synthetic target/m2-split.wav 0 1
cargo run --quiet --locked --release -p anovahear-lab -- synthetic target/m2-a.wav 288 4
cargo run --quiet --locked --release -p anovahear-lab -- synthetic target/m2-b.wav 144 2
cargo run --quiet --locked --release -p anovahear-lab -- calibrate target/m2-split.wav
cargo run --quiet --locked --release -p anovahear-lab -- delay target/m2-a.wav 0
cargo run --quiet --locked --release -p anovahear-lab -- placement target/m2-a.wav target/m2-b.wav
```

The mono probe is 60,000 frames at 48 kHz. Each of five 12,000-frame slots contains 512 bipolar samples starting at offset 1,200, surrounded by silence. Start xorshift32 once at `0x41484d32`. For each sample apply XOR shifts left 13, right 17, left 5 and map the new high bit to −2048 or +2048 PCM16. The stereo simulator places this signal on the left and a delayed copy on the right. The arguments specify delay in frames (0–7,200) and integer amplitude divisor (1–64, division toward zero).

Require zero calibration, all five A delays equal to 288 frames (6 ms), zero delay variation and a 1 ms excess over 5 ms. B should have 144 frames of delay and a reference-relative level 6.020600 dB higher than A, within 0.000001 dB for the exact factor of two. The [CLI tests](../crates/anovahear-lab/tests/cli.rs) also insert signed recorder skew, polarity inversion, drift, echoes, clipping, a missing return and a source level mismatch. Run `cargo test --locked --release -p anovahear-lab`. These checks measure the analysis software only.

## Capture the wired route

1. Feed the mono probe from an independent source. Use a single clocked recorder for both channels. First split the same electrical reference into both recorder inputs. Then leave the reference on **left** at the input to the capture interface and connect **right** to the protected output at the load. Document any changes to probes, attenuation and measurement points. Check that muting the app eliminates the return. A direct monitor or reference leak can create a false low delay.
2. For each recording export one simultaneous, unscaled 60,000-frame stereo [PCM16 WAV](M1.md#pcm-subset) at 48 kHz. Trim only the common start and end. Leave about 1,200 frames of pre-roll before the first reference burst. Keep the original trace and both channels. Never align channels independently. Repeat for each supported block size and after restart on the same route.
3. Run the following on the external captures in PowerShell. Repeat the split calibration after the run and investigate any change. The delay command subtracts only the measured recorder skew. Keep all converter, buffering and processing delay in the result.

```powershell
cargo build --locked --release -p anovahear-lab
$lab = "./target/release/anovahear-lab.exe"
$split = & $lab calibrate target/bench-split.wav | ConvertFrom-Json
if ($LASTEXITCODE -ne 0) { throw "Check the split reference" }
& $lab delay target/bench-wired.wav $split.calibration_frames
```

### Interpreting a trace

The analyzer finds each known burst on the reference within ±960 frames of its nominal position. It then matches that recorded reference against the return from −96 through +7,296 frames relative to the reference. It uses mean-centered normalized cross-correlation and selects the strongest absolute peak. The JSON retains the sign, frame within the slot, largest competing magnitude outside ±2 frames and uncentered 512-frame RMS in dBFS. Raw delay is right minus left. Reject a peak below 0.40 in magnitude or a competing peak at least 80% as large. These fixed checks screen weak or repeated matches. They cannot resolve closely spaced paths or prove that the dominant peak is the intended route.

Any full-scale code, invalid input or failed burst invalidates a recording. A nonzero exit means no usable result. Keep the diagnostic and repeat after investigating. For calibration require all five lags within ±48 frames with a spread of at most one frame. Use their signed median. Calibrated delay must be 0–7,200 frames, with integer resolution of 1/48 ms. Report the five raw and corrected delays, median, maximum, range and last minus first lag. Compare the maximum with [5 and 10 ms](VALIDATION.md#engineering-targets). A successful command can still show a missed target. Check the corresponding stream trace for discontinuities, inspect surprising polarity, changing slot offsets or lag shifts and repeat suspect runs. Five short bursts cannot establish long-term clock stability. Keep acoustic travel time and electrical delay in separate records.

## Compare microphone positions

Use a fixed source on an isolated acoustic test fixture without a listener. Label the two microphone locations **listener** and **speaker** by geometry only. Record distances, orientation, room, source level and noise. Feed a split of the source drive to recorder left. Keep recorder right at the protected electrical output. Use one microphone and change only its location, with identical gain, bypass, block size and source. Repeat in reverse order. Reject overload, any clamped samples, route changes or capture gaps. Export both probe recordings with the same rules as above.

```sh
cargo run --quiet --locked --release -p anovahear-lab -- placement target/bench-listener.wav target/bench-speaker.wav
```

Each paired reference must agree within 0.5 dB. For each position subtract reference RMS dBFS from return RMS dBFS. The report includes both raw levels and delays and the five paired speaker-minus-listener differences with their median. Preserve the raw captures without level matching. A positive difference means a higher measured return relative to the drive. Propagation, reflections and background noise all affect this quantity.

The probe compares burst levels only. For the [voice comparison](VALIDATION.md#repeatable-comparisons), use permitted, repeatable target speech in quiet, then fixed steady noise and a fixed competing voice in separate matched runs. Keep the speech source, interferer locations, levels and interval boundaries constant across positions. Record rights and source identifiers locally. Compare the same marked intervals and separate target-only and interferer-only levels with the instrument. Do not feed speech into the probe matcher. Report inconclusive comparisons and unknowns separately. No level result establishes intelligibility, hearing benefit or clearance for listening.
