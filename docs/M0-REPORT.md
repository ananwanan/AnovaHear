# M0 validation record

**2026-12-19** · [Implementation `cc139fc`](https://github.com/ananwanan/AnovaHear/commit/cc139fc52ae3e5db0afbd4b45b824dee3634e4c87cfd88f881ef3ebb837ab210) · [Actions run 50494984930](https://github.com/ananwanan/AnovaHear/actions/runs/50494984930) · [Build commands](M0.md#clean-checkout) · [Milestone register](MILESTONES.md#m0-portable-audio-foundation)

The reference was an independent snapshot of each generated input. The required tolerance was zero differing bits at the original sample positions. The experiment changed the path through the core, call boundaries or stream ordering while holding the input fixed. No recordings, devices, listeners or network audio were involved.

## Acceptance evidence

| Case | Test or observation | Result |
| --- | --- | --- |
| 1. Bypass and channel order | [Core fixtures](../crates/anovahear-core/tests/bypass.rs) exercise 26 blocks across 48 and 96 frames, mono and stereo at 48 kHz. Each channel gets its own impulse. | Pass. All sample bits matched and the other channel stayed silent. |
| 2. Partitioning and state | The core compares isolated 96-frame runs with interleaved 48-frame halves. Reset and a rejected call on A occur before B finishes. The C++ test also interleaves different formats. | Pass. Both streams matched their own references after partitioning and replay. |
| 3. Rejection and recovery | [ABI tests](../crates/anovahear-ffi/src/tests.rs), [integer range checks](../crates/anovahear-ffi/src/lib.rs) and core tests exercise the [error order](M0.md#processing-error-order). | Pass. All 45 rejected process calls in the Rust adapter tests returned the expected status and zero frames. Guards and input stayed intact. Output was cleared or preserved as specified. Immediate recovery and a second stream passed. |
| 4. C++17 integration | [Consumer](../tests/cpp/m0.cpp) checks version, creation, process, reset and destruction through the public header. Checks run under `NDEBUG`. | Pass. Both hosts linked the Rust library. Four deliberate faults failed as expected in an isolated Linux build. |
| 5. ARM library | [Cortex-M job](https://github.com/ananwanan/AnovaHear/actions/runs/50494984930/job/155805676266) and local builds compiled only `anovahear-core` for `thumbv7em-none-eabihf` in release mode. | Pass for cross-compilation. No device execution. |
| 6. Reproducibility | Fresh local clones on each platform and independent [Windows](https://github.com/ananwanan/AnovaHear/actions/runs/50494984930/job/155805676463) and [Linux](https://github.com/ananwanan/AnovaHear/actions/runs/50494984930/job/155805676475) hosted jobs at the linked revision. | Pass. Both clones started without build artifacts and ended with clean Git status. All three CI jobs succeeded. |

## Reproduction and versions

From the implementation checkout, each local run used `git clone --quiet --no-local --single-branch --branch feat/m0 . <empty-directory>`. The destination was a new temporary directory on the corresponding host filesystem. Each run checked `git rev-parse HEAD` and `git status --porcelain`, verified that `target/` and `build/` were absent, then ran the [host setup and shared commands](M0.md#clean-checkout). For historical reproduction, check out the linked revision in a fresh clone before running the commands.

| Environment | Rust and Cargo | C++ compiler | CMake / Ninja | Rust tests | Release CTest |
| --- | --- | --- | --- | --- | --- |
| Windows 11 x64, PowerShell 7.7 | 1.100.1 | MSVC 19.52.37032.0 | 4.5.0 / 1.13.2 | 14/14 | 1/1 |
| Ubuntu 24.04.5 x86-64 on WSL 2 | 1.100.0 | G++ 13.3.0 | 3.28.3 / 1.11.1 | 14/14 | 1/1 |
| Actions Windows x64 MSVC | 1.100.1 | MSVC 19.52.37032.0 | 4.5.0 / 1.13.2 | 14/14 | 1/1 |
| Actions Linux x86-64 GNU | 1.100.1 | G++ 15.2.0 | 4.5.1 / 1.13.2 | 14/14 | 1/1 |

All four host runs passed rustfmt, Clippy with warnings denied, seven core tests, seven adapter tests and the locked release static library build. The independent ARM runner used Rust and Cargo 1.100.1. Both local systems also passed `cargo test --workspace --locked --release` and a second CMake build using `build/dbg` and `Debug` throughout. MSVC and GCC accepted the header in C11 syntax checks.

The first Windows configure attempt selected Clang after a stray quote in the local `PATH` disrupted Visual Studio setup. [The setup script](../scripts/Enter-Msvc.ps1) trims entry quotes in the current process, verifies x64 and selects `cl`. A fresh configure identified MSVC. The clean Windows clone and hosted run reproduced that fix.

## Fixtures and failure checks

- Each fixture starts with +0.0, alternating signed zeros, constant +1.0 or −1.0, a single +1.0 impulse at frame index 17 on one channel, or deterministic noise. The seed is `0x41480001`. For each sample, update a 32-bit unsigned word with `x ^= x << 13`, `x ^= x >> 17`, then `x ^= x << 5`. Convert the high 16 bits to a signed calculation with `(int(x >> 16) - 32768) / 32768.0f`.
- The C++ fixture replaces its first four generated samples with −0.0, +0.0, −1.0 and +1.0, then reverses the mono sequence. Output starts outside the valid range. Snapshots, guard samples and bit comparisons detect leakage, incomplete writes and changed input.
- The fault matrix covers rate, channels, frames, wrong and excessive lengths, nulls, misalignment, full and bidirectional partial overlaps, a single overlapping excess sample, integer overflow, out-of-range finite samples, NaN and both infinities. Invalid samples occur at both ends. Adjacent spans succeed in both address orders. Extreme addresses are tested as integers without memory access.
- In a disposable Linux clone, `nm -g --defined-only build/m0/m0_consumer` showed all five `ah_` definitions. With the C++ source unchanged, four separate Rust edits returned version 2, changed the success status, replaced the first output −0.0 with +0.0, or returned zero frames on success. After each edit, the documented incremental build relinked and CTest exited 8 at the corresponding check. Restoring the source and rebuilding passed each time. No injected fault was retained.

## Audio path review

Only creation and destruction allocate or free the handle. Before any sample reference is formed, the adapter bounds the declared spans, checks representability and separation, verifies the pointers and validates block dimensions. A good block requires at most 192 sample checks and one copy. A bad final sample can require the same scan and one clear. Review found no allocation, lock, wait, logging, I/O, lazy initialization or retry in processing or reset. The adapter relies on the caller for valid backing storage, lifetime and exclusive access.

### Supplementary host timing

A separate local Linux Release probe measured elapsed time around one `ah_process` call with a steady clock, including timer overhead and scheduling. Each row used 100,000 consecutive stereo calls. The input was silence with the final sample set to −1 for success or +2 for rejection. Percentiles use nearest ranks. The 48- and 96-frame periods are 1 and 2 ms respectively.

| Frames | Final sample | Median ns | p95 ns | p99 ns | Maximum ns | Calls at or over period | Loop duration ns |
| --- | --- | --- | --- | --- | --- | --- | --- |
| 48 | −1 | 62 | 92 | 104 | 10,528 | 0 | 8,087,825 |
| 48 | +2 | 61 | 68 | 69 | 40,092 | 0 | 7,832,207 |
| 96 | −1 | 90 | 95 | 102 | 17,693 | 0 | 10,708,243 |
| 96 | +2 | 90 | 96 | 135 | 48,254 | 0 | 10,734,260 |

<details>
<summary>Reproduce the optional probe after the Linux Release build</summary>

```bash
g++ -std=c++17 -O3 -DNDEBUG -Iinclude -x c++ - -x none \
  build/m0/cargo/release/libanovahear_ffi.a -lgcc_s -lutil -lrt -lpthread -lm -ldl -lc \
  -o build/m0/timing <<'CPP'
#include <anovahear.h>
#include <algorithm>
#include <chrono>
#include <cstdio>
#include <vector>
using Clock = std::chrono::steady_clock;
using Ns = std::chrono::nanoseconds;
int main() {
    auto h = ah_create(48000, 2);
    if (h.status != AH_OK) return 1;
    float in[192]{}, out[192]{};
    for (unsigned frames : {48u, 96u}) {
        unsigned n = 2 * frames;
        for (bool invalid : {false, true}) {
            in[n-1] = invalid ? 2.0f : -1.0f;
            std::vector<long long> times(100000);
            auto start = Clock::now();
            for (auto& t : times) {
                auto a = Clock::now();
                auto r = ah_process(h.stream, frames, in, n, out, n);
                t = std::chrono::duration_cast<Ns>(Clock::now() - a).count();
                if (r.status != (invalid ? AH_INVALID_SAMPLE : AH_OK) ||
                    r.frames != (invalid ? 0u : frames)) return 2;
            }
            auto elapsed = std::chrono::duration_cast<Ns>(Clock::now() - start);
            std::sort(times.begin(), times.end());
            auto over = std::count_if(times.begin(), times.end(),
                [=](long long t) { return t >= (frames / 48) * 1000000; });
            std::printf("%u %d %lld %lld %lld %lld %lld %lld\n", frames, invalid,
                times[49999], times[94999], times[98999], times.back(),
                (long long)over, (long long)elapsed.count());
            in[n-1] = 0.0f;
        }
    }
    ah_destroy(h.stream);
}
CPP
./build/m0/timing
```

</details>

These observations describe one offline host run. They give no worst-case guarantee. There was no callback, capture, playback, DMA or physical load. Underruns, overruns, end-to-end delay, board timing, power and acoustic output remain unmeasured. No listening or clinical conclusion follows. If an adapter cannot trust output, it must suppress it. The rollback for this offline experiment is to stop the test process and release its handles.
