# Audio architecture

[Project plan](PROJECT_PLAN.md) · [M0 contract](M0.md) · [Measurement protocol](VALIDATION.md)

This is the target design. M0 exercises the C boundary with synthetic data. The [M1 file adapter](M1.md) calls the same safe Rust core directly from a host process. WAV handling, hashing, plotting and the analysis window stay outside the core. The [M2 Windows adapter](M2.md#data-path-and-limits) bridges WASAPI packets to that core through the C ABI. Its device-free simulator substitutes memory buffers for endpoint I/O.

## Signal and control paths

```mermaid
flowchart TD
    A["File or capture adapter"] --> B["Format and channel checks"]
    B --> C["Input selection"]
    C --> D["Reference or candidate DSP"]
    D --> L["Offline file"]
    D --> E["Render packet protection"]
    E --> F["Endpoint and independent bench interlock"]
    F --> K["Isolated load"]
    B --> G["Bounded copy"]
    G --> H["Meters or local captions"]
    I["Controls"] --> J["Validate settings"]
    J --> D
    I -->|Mute| E
```

The reference path preserves the input for comparison. The [M3 filter bank](M3.md) also supplies a fixed unity reconstruction mode for the [Pi bench](M7.5.md). The Windows and mobile streams use bypass. WDRC, the [M4 frequency compressor](M4.md) and the [M5 noise suppressor](M5.md) stay offline. M5 accepts an optional gain table prepared by the host and maintains its deterministic fallback on every hop.

Every physical route, including bypass, must place [M6 protection](M6.md) after the last application gain. On Windows one exclusive guard spans the entire session. The bridge protects complete packets after FIFO assembly and before endpoint release. The M0 copy and offline file comparison retain the raw reference. Use independent protection on an isolated load with no listener. Mute takes priority over every mode. A stalled display, recorder or caption worker may lose updates but must never stall audio.

## Ownership

| Layer | Responsibilities | Isolation |
| --- | --- | --- |
| Rust DSP | Own filter history, block processing, configuration checks and deterministic reference behavior. Keep the core compatible with `no_std`. | No OS, heap, file, radio or GPU dependency in the core. |
| C ABI | Define sample representation, units, lengths, ownership, version and explicit status codes. | Keep Rust layouts and C++ objects private. No unwinding across the boundary. |
| C++17 adapters | Bridge native audio, vendor DSP libraries, codec drivers and DMA. Supply caller-owned buffers. | Keep device APIs outside the algorithms. Compare optimized kernels against the Rust reference. |
| Host application | Load fixtures, configure experiments, record metrics and display results. | UI and persistence run off the audio thread. |
| Optional workers | Handle captions, diagnostics and nonessential inference. | Bound queues and drop stale work. Keep private audio local and ephemeral by default. |

## Processing contract

- Count time in **frames**. A frame contains one sample per channel. The first format is 48 kHz, mono or stereo, interleaved normalized `f32`. Start with 48 and 96 frames per call. At 48 kHz these span 1 and 2 ms.
- Provide separate input and output slices with explicit lengths. Validate channel counts and check for arithmetic overflow before indexing. Keep state per stream and per channel unless a stage explicitly links channels.
- Prepare state and coefficients outside processing. Publish an immutable configuration at a block boundary. Smooth audible changes and reclaim old state away from the callback.
- Keep the callback bounded. Avoid allocation, locks, waits, file or network I/O, logging, model loading and unbounded retries. Count faults with bounded counters that a slower thread can read.
- Reject unsupported formats, invalid parameters and non-finite samples. Clear the valid output region on processing failure. When the buffer itself cannot be trusted, the adapter must suppress output through a separate mute path.
- Reset all history after discontinuity, rate or route changes. Start muted, validate the new route, then resume deliberately. Never replay stale audio after an underrun.

## Experiments

1. Capture a baseline with a single microphone. Compare microphone placement before adding digital processing.
2. Add a filter bank and multiband wide dynamic range compression (WDRC). Check reconstruction at unity and measure the transient response.
3. Make nonlinear frequency compression independently switchable. Track spectral collisions, low-band changes and the delay introduced by analysis windows.
4. Compare deterministic noise suppression with optional learned enhancement. Hold capture conditions and the output reference level constant. Expose model cost, missing frames and fallback behavior.
5. Measure the best candidates alone and in combination. Keep optional stages off until their incremental value is demonstrated.

Measure any model used in the live signal path against the block deadline and provide a deterministic fallback. Captioning never participates in that deadline.

## Platform candidates

| Platform | First integration to evaluate |
| --- | --- |
| Windows | [C++17 WASAPI CLI](M2.md) with a single wired clock domain and [external loopback measurement](M2-MEASURE.md). |
| Android | [Java activity and C++17 AAudio adapter](M7.md#android) with selected duplex ports and focus handling. |
| iOS | [UIKit and RemoteIO adapter](M7.md#ios) with explicit audio session, rate and route handling. |
| [Raspberry Pi (M7.5)](M7.5.md) | C++17 adapter for ALSA capture and playback through one full-duplex USB interface. Rebuild the host C ABI for ARM Linux. |
| Microcontroller (M8) | I2S or SAI with bounded DMA buffers and an external codec. Check cache coherency and clock drift. Evaluate [CMSIS-DSP](https://arm-software.github.io/CMSIS_6/latest/DSP/index.html) kernels where profiling warrants them. |

Start with one clock domain. If two devices use independent clocks, measure drift, account for any resampling delay and test long runs for buffer overrun or starvation. Bluetooth control and Bluetooth audio are independent decisions.

## Mobile audio adapters

Both apps give one render callback exclusive access to a [mobile session](../src/m7/mobile.hpp). It feeds a bounded capture packet into the existing [M2 bridge](../src/m2/bridge.cpp), which partitions input, calls the Rust reference and protects whole render packets. Only the USB experiment can release a guarded packet. The silent wireless probe routes it into separate application memory. The Windows event loop, filesystem trace and device APIs stay out of the mobile builds.

The control thread prepares ports and state. A stop from the callback, an interruption or an operator latches the first reason atomically. Stop both endpoints before reading the [timing summary](M7.md#read-a-run) and reclaiming storage. Recovery creates a fresh session. Neither keyboard commands nor the synthetic caption view enqueue audio or require changes to the Rust core. A missed OS notification, an already submitted packet and downstream mixing remain physical risks.

## Android application

The [M7.6 app](M7.6.md) uses a separate application ID. Its control thread admits one microphone owner at a time. A bench run uses the [same JNI entry points](../mobile/android/shared/BenchAudio.java) and M7 session as the Java regression app. A [monitor](../mobile/android-app/src/main/cpp/monitor.cpp) opens only input and bridges no samples to playback. Optional caption inference cannot attach to the bench. The [offline comparison](../crates/anovahear-ffi/src/mobile_lab.rs) accepts two integer selections and generates its own input.

The input callback publishes a single [display window](../mobile/android-app/src/main/cpp/window.hpp). The main thread copies a fresh window for worker analysis. A separate fixed FIFO is allocated at startup only for captions. On overload the caption session terminates. No sample, transcript, UI reference or JVM object is retained by a callback after the stream is closed. A failed close quarantines the callback context for process lifetime.

## Linux audio adapter

The [ALSA backend](../src/m75/alsa.cpp) checks a single USB card and opens direct, nonblocking [PCM](https://www.alsa-project.org/alsa-doc/alsa-lib/pcm.html) handles. The [local CLI](../src/m75/main.cpp) reports both negotiated formats before arm. The [duplex loop](../src/m75/duplex.cpp) owns the handles through a borrowed device, with one serialized read and at most one write per service. Only an idle pass can wait, outside processing. Instrumentation uses the [same fixed histograms](../src/m2/timing.hpp) as mobile.

One [bridge](../src/m2/bridge.cpp) collects normalized capture into blocks and queues processed frames. A 128-frame read can supply one 96-frame call and leave 32 frames for the next call. The bridge passes each complete output period to the guard once. Separate PCM16 buffers preserve the protected suffix across short writes while capture continues. Include startup, partial blocks, FIFO, device queues and conversion in [delay measurements](M7.5-MEASURE.md).

On a capture overrun, playback underrun or disconnect, latch mute, reset the processor, discard application queues and attempt to drop both directions. A fresh process must revalidate the selected device and receive an explicit arm. No alternate output is selected. Submitted frames and downstream hardware still require independent protection.

## Timing and memory

At 48 kHz a 48-frame callback must finish every millisecond. Its execution time is only one part of the delay. Include capture buffering, converters, framing, filter delay, look-ahead, queues, transport and playback in the end-to-end measurement. A fast benchmark on a desktop cannot certify an MCU deadline.

For each target, track static state, stack high-water mark, DMA buffers, model workspace, flash and remaining headroom. Compare resources for the reference path and each optional stage. Use the [validation record](VALIDATION.md#evidence-record) to report measured values and unknowns.
