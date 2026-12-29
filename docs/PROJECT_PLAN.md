# Project plan

[Home](../README.md) · [Milestones](MILESTONES.md) · [Architecture](ARCHITECTURE.md) · [Validation](VALIDATION.md)

## Product goal

Help a listener follow a conversation without continually guessing missed words, asking for repetition or looking down at a screen. Start with one familiar speaker. Evaluate Mandarin speech directly, including easily confused consonants in both words and sentences.

A successful prototype should preserve the parts of speech the listener already understands. A louder signal or a cleaner spectrogram alone cannot establish that outcome.

## Scenarios and comparisons

| Situation | First comparison | What would change the design |
| --- | --- | --- |
| Quiet conversation about one metre apart | Unprocessed speech versus one processing change at a time | If words become less distinct or the voice sounds less natural, keep the original path available. |
| Two people talking in a busy room | Microphone near the listener versus near the speaker, with processing held constant | If placement explains most of the improvement, prioritize a clip-on microphone. |
| One missed name, number or phrase | Optional recent captions versus continuous scrolling text | Keep the view brief if it reduces interruptions. Drop it if looking at the screen adds effort. |
| Conversation away from a phone | Standalone wired processor versus a phone-dependent route | Keep essential controls and processing local. Measure runtime, handling noise and cable comfort. |

The microphone comparison addresses one speaker at a time. Following several simultaneous speakers is a separate research problem. The [validation protocol](VALIDATION.md) separates bench comparisons from any future work with listeners.

## Delivery strategy

| Stage | Deliverable | Decision before expanding scope |
| --- | --- | --- |
| M0–M2 | Windows lab, reproducible files and a measured loopback path | Can a second developer reproduce the baseline, including timing and channel order? |
| M3–M6 | Switchable processing stages and a tested output protection path | Which changes preserve useful cues and fit the timing budget? Remove or leave off any stage with unresolved regressions. |
| [M7](M7.md) | Android and iOS experiments | Which routes are reliable enough for audio? A phone can still handle controls and captions when its audio path is too slow. |
| [M7.5](M7.5.md) | Standalone Raspberry Pi prototype with wired audio | Can the same DSP run locally on ARM Linux? How much delay do the audio interface and buffering add? |
| [M7.6](M7.6.md) | Android app, input analysis and offline Mandarin captions | Can the phone run local monitoring or captions independently of USB output? What latency and power costs does each task introduce? |
| M8–M9 | Microcontroller port, microphone comparison and measured power profile | Which processing stages fit the target board's timing, memory and power budgets? |
| M10–M12 | Battery-powered prototype, smaller PCB and documented evaluation | Decide whether to revise, stop or pursue a separately reviewed product. |

## First portable design

Build toward a pocket unit with two microphone inputs, a wired audio connector, physical mute and volume controls, USB-C charging and optional Bluetooth configuration. Start with one microphone and one wired output on the bench. Test the second microphone, a remote microphone and wireless audio independently so their costs are visible.

A remote microphone needs a compatible receiver for audio playback. For people who prefer to leave their ears uncovered, evaluate a separate caption view that retains the most recent phrase and keeps the speaker’s face visible.

The [initial runtime goal](VALIDATION.md#engineering-targets) is 8–12 hours in a declared everyday mode. Choose a battery after measuring the entire device. A hypothetical 300 mAh cell with 80% usable capacity gives an average battery-side budget of 30 mA over eight hours. Check peaks and brownouts separately.

## Decisions and open questions

- **Core languages.** Use Rust for the portable stateful DSP and C++17 for native integration. Keep one reference implementation per algorithm.
- **Platform order.** Start with Windows and use Linux for reproducible host checks. Evaluate Android and iOS before committing to a mobile audio route.
- **Standalone prototype.** After the mobile experiments, use a Raspberry Pi to test the wired path with the Linux build and a USB audio interface. This lets us measure a complete route before writing microcontroller drivers. Linux scheduling and USB buffering can affect the result.
- **Microcontroller.** At [M8](MILESTONES.md#m8-embedded-port), evaluate an STM32H7-class board against the measured workload. The [STM32H747I-DISCO](https://www.st.com/resource/en/data_brief/stm32h747i-disco.pdf) remains a reference design. Keep the Pi as a comparison platform if a useful stage exceeds the MCU budget. Consider wireless audio only after measuring radio and codec delay. No board purchase is needed for M0.
- **Models.** Start with deterministic DSP. A learned model must demonstrate an incremental benefit over the simpler baseline and fit the deployment budget. Record training data rights, model licensing and fallback behavior.
- **Independence.** Keep the firmware portable across bare metal and an RTOS. AnovaRT is a possible future integration. Early work has no dependency on it.

## Product boundaries

The first generation excludes a custom in-ear enclosure, a mandatory cloud service, automatic clinical fitting and autonomous emergency alerts. No public release claim about hearing benefit follows from completing a software milestone. Involve a qualified audiology partner when designing speech measures and reviewing acoustic risks. Revisit intended use, privacy, applicable regulation and human factors before any distribution for personal use.

Track progress in the [milestone register](MILESTONES.md). For a decision that changes the architecture, record the alternatives, evidence, trade-off and reason to revisit it alongside the affected design.
