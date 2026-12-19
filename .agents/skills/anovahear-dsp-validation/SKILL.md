---
name: anovahear-dsp-validation
description: Design or reproduce AnovaHear DSP comparisons for filters, compression, frequency lowering, denoising and microphone placement. Use for audio regressions, fixtures, numerical tolerances or benchmark reports.
---

# Compare signal paths

Read the [architecture](../../../docs/ARCHITECTURE.md) and [validation protocol](../../../docs/VALIDATION.md). Use offline output or isolated instrumentation.

1. Identify the baseline, the single variable under test and the expected invariant. Specify units and a pass criterion before measuring. Record the revision, rate, channels, block size, parameters and fixture seed.
2. Choose the minimum signal that exposes the behavior.

| Question | Fixture | Inspect |
| --- | --- | --- |
| Does stream state leak? | Impulse on one channel, silence on the other, two interleaved streams | Channel isolation, reset, block partitions |
| Is the filter bank transparent at unity? | Impulse and frequency sweep | Reconstruction error after accounting for measured delay |
| Does compression respond as intended? | Stepped levels followed by silence | Curve, attack, release, overshoot and tail |
| Does frequency lowering damage existing cues? | Two nearby tones, sweep and permitted speech | Collisions, lower-band changes, boundary artifacts |
| Did noise reduction or microphone placement help? | Repeatable voice and competing source | Compare each variable independently, including the disabled path |

3. Run the reference and candidate with recorded inputs and reproducible settings. Preserve raw outputs and timing in the authorized local test environment. Align separately for spectral analysis and report any alignment or level correction.
4. Repeat with different legal partitions and after reset. Compare the optimized path to the reference. Trace the first divergent block before changing tolerances.
5. Report the [evidence record](../../../docs/VALIDATION.md#evidence-record). Flag unavailable material and inconclusive results. Restrict conclusions to measured behavior. Leave listener outcomes to a supervised evaluation.
