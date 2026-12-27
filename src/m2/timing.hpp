#pragma once

#include <algorithm>
#include <array>
#include <cstdint>

namespace m2 {

// Upper bounds at 1 us resolution to 1 ms, then 10 us to 10 ms,
// then 100 us to 100 ms. Retain the exact worst observation.
struct Timing {
    std::array<std::uint64_t, 2802> bins{};
    std::uint64_t count = 0, misses = 0, worst = 0;
    void add(std::uint64_t elapsed, std::uint64_t budget) noexcept;
    std::uint64_t percentile(unsigned p) const noexcept;
};

inline void Timing::add(std::uint64_t elapsed, std::uint64_t budget) noexcept {
    ++count;
    misses += elapsed >= budget;
    worst = std::max(worst, elapsed);
    const auto us = (std::min<std::uint64_t>(elapsed, 100'001'000) + 999) / 1000;
    const auto index = us <= 1000 ? us : us <= 10000 ? 900 + (us + 9) / 10
                                                      : 1800 + (us + 99) / 100;
    ++bins[index];
}

inline std::uint64_t Timing::percentile(unsigned p) const noexcept {
    const auto rank = (count * p + 99) / 100;
    std::uint64_t total = 0;
    for (std::size_t i = 0; i < bins.size() - 1; ++i) {
        total += bins[i];
        if (total >= rank) {
            const auto us = i <= 1000 ? i : i <= 1900 ? (i - 900) * 10 : (i - 1800) * 100;
            return us * 1000;
        }
    }
    return worst;
}

} // namespace m2
