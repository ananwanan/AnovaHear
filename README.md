# AnovaHear

AnovaHear is an open research project for making everyday conversation easier to follow. When two people talk across a table, which changes help the listener catch individual words with less effort?

The [offline audio lab](docs/M1.md) runs 48 kHz mono or stereo PCM16 WAV files through the [portable Rust bypass](docs/M0.md) by default. It also supports [unity reconstruction and two-band compression](docs/M3.md) on generated signals, [nonlinear frequency compression](docs/M4.md) and [speech enhancement](docs/M5.md) on generated or licensed material. It saves a new WAV, a waveform and spectrum plot, numeric data and an experiment manifest. A separate C++17 executable checks bypass through the [C header](include/anovahear.h). Neither path opens an audio device.

The [Windows streaming CLI](docs/M2.md) connects selected WASAPI endpoints through that same core. Its [final output protection](docs/M6.md) applies in bypass and latches mute on sustained overload or a stalled route. Start with the [device-free checks](docs/M6.md#reproduce-without-devices). Live output requires an isolated bench with independent protection and no listener. The [M2 report](docs/M2-REPORT.md) separates host results from outstanding physical measurements.

The [Android and iOS experiments](docs/M7.md) run the same protected bypass on a selected USB bench route. Wireless probes output silence. Both apps can show a recent synthetic caption and accept status and mute commands without microphone permission. See the [route decisions and missing device evidence](docs/M7-REPORT.md) before planning a run.

The [Raspberry Pi CLI](docs/M7.5.md) runs locally on Linux with one full-duplex USB audio interface. Compare protected bypass with fixed 3 kHz unity reconstruction on generated signals. Start with the [device-free fixtures](docs/M7.5.md#build-and-test-without-hardware). The [validation record](docs/M7.5-REPORT.md) identifies the outstanding board and instrument tests.

The [Android app](docs/M7.6.md) provides a Chinese interface for input monitoring, offline Rust comparisons, local Mandarin captions and device diagnostics. Open the lab without microphone access. Monitoring and captioning never play audio. Only the separately confirmed USB bench can render a protected signal.

## Quick start

From a clean checkout with stable Rust and a host linker, generate a test tone and inspect the first 1,024 frames. Run these commands from the repository root with the default Cargo target directory.

```sh
cargo run --quiet --locked --release -p anovahear-lab -- tone target/m1-tone.wav
cargo run --quiet --locked --release -p anovahear-lab -- run target/m1-tone.wav target/m1-48 --source generated
```

Open `target/m1-48/inspection.svg` locally. The spectrum should peak at 1500 Hz. Use [fresh output names](docs/M1.md#run-an-experiment) for each run. Keep the WAV and derived files private.

## Integration checks

For the full workspace, add CMake 3.21+, Ninja and an x64 C++17 compiler. On Windows, run `. ./scripts/Enter-Msvc.ps1` in PowerShell 7.3 or later first. On Linux, use a shell with G++ and Cargo on `PATH`.

```sh
cargo test --workspace --locked
cmake -S . -B build/m0 -G Ninja -DCMAKE_BUILD_TYPE=Release
cmake --build build/m0 --config Release
ctest --test-dir build/m0 -C Release --output-on-failure --no-tests=error
```

See the [full reproduction steps](docs/M0.md#clean-checkout) for prerequisites, lint and the Cortex-M compile check. The [M0 report](docs/M0-REPORT.md) records the original integration checks. The [M1 report](docs/M1-REPORT.md) covers WAV round trips, invalid inputs and spectral accuracy.

## What we plan to build

- **Wired baseline.** Measure loopback delay, sustained operation and disconnect recovery on an isolated Windows bench.
- **Mobile companion.** Measure interruptions, delay and power on selected phones and accessories.
- **Standalone Raspberry Pi prototype.** Measure wired audio delay and test fault recovery on the [isolated Pi bench](docs/M7.5-MEASURE.md) without a phone or PC.
- **Pocket processor.** Run the essential audio path locally on an embedded device with wired output. Keep the phone optional for everyday operation.

Future audio and hardware adapters will use the same portable Rust core. The [simulated placement comparison](docs/M5-REPORT.md) favors testing a microphone near the speaker on an isolated bench. Both noise suppressors reduced quiet speech energy. [Frequency lowering](docs/M4-REPORT.md) can cancel nearby cues and its delay exceeds the wired targets. All three experiments stay offline.

## Start here

| If you want to… | Read |
| --- | --- |
| Understand the use cases, alternatives and product decisions | [Project plan](docs/PROJECT_PLAN.md) |
| Check progress or pick a task | [Milestones M0–M12](docs/MILESTONES.md) |
| Reproduce the first integration | [M0 build and ABI contract](docs/M0.md) |
| Inspect a WAV and reproduce a known spectral peak | [M1 offline lab](docs/M1.md) |
| Build the Windows CLI and reproduce a timing trace | [M2 streaming](docs/M2.md) and [measurement protocol](docs/M2-MEASURE.md) |
| Measure filter delay, gain, attack, release and overshoot | [M3 experiments](docs/M3.md) and [validation record](docs/M3-REPORT.md) |
| Compare frequency lowering, collisions and lower bands | [M4 experiments](docs/M4.md), [synthetic Mandarin fixtures](docs/M4-FIXTURES.md) and [validation record](docs/M4-REPORT.md) |
| Separate microphone placement from noise suppression and test model removal | [M5 experiments](docs/M5.md) and [validation record](docs/M5-REPORT.md) |
| Check final limits, hard mute, watchdog and recovery | [M6 protection](docs/M6.md), [load measurements](docs/M6-MEASURE.md) and [fault results](docs/M6-REPORT.md) |
| Prepare the Windows protection and wired bench | [M6/M2 preparation and equipment checklist](docs/M2-M6-BENCH.md) |
| Build the mobile apps and compare USB with wireless probes | [M7 experiments](docs/M7.md), [power comparison](docs/M7-POWER.md) and [validation record](docs/M7-REPORT.md) |
| Run the standalone ALSA adapter and compare both modes | [M7.5 build](docs/M7.5.md), [measurements](docs/M7.5-MEASURE.md) and [validation record](docs/M7.5-REPORT.md) |
| Install the Android app and verify the offline model | [M7.6 app](docs/M7.6.md) and [validation record](docs/M7.6-REPORT.md) |
| Trace a block from capture to output | [Architecture](docs/ARCHITECTURE.md) |
| Design a comparison or review a safety claim | [Validation and safety](docs/VALIDATION.md) |
| Work with an AI coding assistant | [Agent instructions](AGENTS.md) and [skills](SKILLS.md) |

## Research boundaries

Early experiments use generated signals, licensed test material and instrumented loads. Keep personal hearing records, identifiable recordings and private conversations out of this public repository. AnovaHear has no established clinical benefit. Do not use experimental output for personal listening or derive gain settings from an audiogram.

## License

[Mozilla Public License 2.0](LICENSE)
