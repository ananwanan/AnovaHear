# AnovaHear

AnovaHear is an open research project for making everyday conversation easier to follow. When two people talk across a table, which changes help the listener catch individual words with less effort?

The [portable audio foundation](docs/M0.md) passes synthetic PCM through a safe Rust core. A C++17 executable calls the host static library through the [C header](include/anovahear.h) and checks the returned bytes, frame counts and error behavior. The tests use no audio devices.

## Quick start

Use a clean checkout with stable Rust, CMake 3.21+, Ninja and an x64 C++17 compiler. On Windows, run `. ./scripts/Enter-Msvc.ps1` in PowerShell 7.3 or later first. On Linux, use a shell with G++ and Cargo on `PATH`. Run from the repository root.

```sh
cargo test --workspace --locked
cmake -S . -B build/m0 -G Ninja -DCMAKE_BUILD_TYPE=Release
cmake --build build/m0 --config Release
ctest --test-dir build/m0 -C Release --output-on-failure --no-tests=error
```

See the [full reproduction steps](docs/M0.md#clean-checkout) for prerequisites, lint and the Cortex-M compile check. The [validation report](docs/M0-REPORT.md) records test counts, tool versions and CI evidence.

## What we plan to build

- **Windows audio lab.** Replay the same recording through different signal paths, inspect the differences and measure delay.
- **Mobile companion.** Try nearby speech capture, optional captions and device controls on Android and iOS.
- **[Standalone Raspberry Pi prototype](docs/M7.5.md).** Measure wired audio delay and test fault recovery on ARM Linux without a phone or PC.
- **Pocket processor.** Run the essential audio path locally on an embedded device with wired output. Keep the phone optional for everyday operation.

Future audio and hardware adapters will use the same portable Rust core. One early experiment will compare a microphone near the speaker with one near the listener. Later experiments will measure the additional value of frequency lowering and noise reduction.

## Start here

| If you want to… | Read |
| --- | --- |
| Understand the use cases, alternatives and product decisions | [Project plan](docs/PROJECT_PLAN.md) |
| Check progress or pick a task | [Milestones M0–M12](docs/MILESTONES.md) |
| Reproduce the first integration | [M0 build and ABI contract](docs/M0.md) |
| Trace a block from capture to output | [Architecture](docs/ARCHITECTURE.md) |
| Design a comparison or review a safety claim | [Validation and safety](docs/VALIDATION.md) |
| Work with an AI coding assistant | [Agent instructions](AGENTS.md) and [skills](SKILLS.md) |

## Research boundaries

Early experiments use generated signals, licensed test material and instrumented loads. Keep personal hearing records, identifiable recordings and private conversations out of this public repository. AnovaHear has no established clinical benefit. Do not use experimental output for personal listening or derive gain settings from an audiogram.

## License

[Mozilla Public License 2.0](LICENSE)
