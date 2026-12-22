# AnovaHear

AnovaHear is an open research project for making everyday conversation easier to follow. When two people talk across a table, which changes help the listener catch individual words with less effort?

**Planning stage.** The first engineering milestone is [M0 · Portable audio foundation](docs/M0.md). This repository currently contains the design and collaboration guides. There is no runnable application, firmware, or validated listening profile yet.

## What we plan to build

- **Windows audio lab.** Replay the same recording through different signal paths, inspect the differences and measure delay.
- **Mobile companion.** Try nearby speech capture, optional captions and device controls on Android and iOS.
- **[Standalone Raspberry Pi prototype](docs/M7.5.md).** Measure wired audio delay and test fault recovery on ARM Linux without a phone or PC.
- **Pocket processor.** Run the essential audio path locally on an embedded device with wired output. Keep the phone optional for everyday operation.

The planned core combines portable Rust DSP with C++17 audio and hardware adapters. One early experiment will compare a microphone near the speaker with one near the listener. Later experiments will measure the additional value of frequency lowering and noise reduction.

## Start here

| If you want to… | Read |
| --- | --- |
| Understand the use cases, alternatives and product decisions | [Project plan](docs/PROJECT_PLAN.md) |
| Check progress or pick a task | [Milestones M0–M12](docs/MILESTONES.md) |
| Start the first implementation | [M0 engineering brief](docs/M0.md) |
| Trace a block from capture to output | [Architecture](docs/ARCHITECTURE.md) |
| Design a comparison or review a safety claim | [Validation and safety](docs/VALIDATION.md) |
| Work with an AI coding assistant | [Agent instructions](AGENTS.md) and [skills](SKILLS.md) |

## Research boundaries

Early experiments use generated signals, licensed test material and instrumented loads. Keep personal hearing records, identifiable recordings and private conversations out of this public repository. AnovaHear has no established clinical benefit. Do not use experimental output for personal listening or derive gain settings from an audiogram.

## License

[Mozilla Public License 2.0](LICENSE)
