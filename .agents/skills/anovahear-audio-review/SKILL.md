---
name: anovahear-audio-review
description: Review AnovaHear Rust/C++ interoperability, real-time callbacks, output protection, mobile audio routes and MCU ports. Use for latency, memory safety, glitches, power or hardware-readiness reviews.
---

# Trace the audio path

Read the [agent instructions](../../../AGENTS.md), [audio contract](../../../docs/ARCHITECTURE.md#processing-contract) and [fault matrix](../../../docs/VALIDATION.md#fault-matrix). Inspect the requested diff and enough callers to follow one block from capture to output.

1. Trace buffer ownership across callbacks, C ABI calls and DMA. Check frame versus sample counts, length arithmetic, overlapping spans, alignment, lifetimes, status propagation and unwind behavior.
2. Inspect the worst execution path. Include lazy initialization, deallocation, lock contention, logging, queue growth, cache work, callbacks invoked from interrupts and optional model failures.
3. Compute the callback period from frames and rate. Check measured execution time, deadline misses and end-to-end delay independently. On a board, verify stack margin, DMA placement, cache maintenance, clock drift and measured current.
4. Trace startup, mute, bypass, overload, disconnection, battery loss and restart. Find any route that can produce stale or unprotected output. Identify the test that would catch it on an isolated load.
5. Check whether evidence covers the changed target and configuration. Separate measurement from estimates. Verify that logs and fixtures contain no private recordings or identifiers.

Lead with the highest-impact reproducible finding. For each issue give the file and location, trigger, consequence, proposed correction and regression test. If no defect is confirmed, state the reviewed scope and remaining gaps. Keep review-only work read-only.
