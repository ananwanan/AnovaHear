#pragma once

#include <algorithm>
#include <array>
#include <atomic>
#include <cstdint>

namespace mobile {

// Input-only monitoring has no output at risk. Allow a cold microphone two
// seconds to start. Once started, require progress every 100 ms as in M7.
inline bool stalled(std::uint64_t elapsed, bool started) noexcept {
    return elapsed >= (started ? 100'000'000 : 2'000'000'000);
}

// One callback producer and one foreground consumer. The producer always
// advances its private window, even if the previous publication is unread.
// Never overwrite a borrowed slot or wait for a display refresh.
class Window {
public:
    static constexpr int size = 1024;
    bool append(const float* input, int count, std::uint64_t now) noexcept {
        if (!input || count <= 0 || count > 4096 ||
            reinterpret_cast<std::uintptr_t>(input) % alignof(float)) return false;
        for (int i = 0; i < count; ++i) {
            if (!(input[i] >= -1.0f && input[i] <= 1.0f)) return false;
        }
        for (int i = 0; i < count; ++i) {
            staging_[offset_++] = input[i];
            if (offset_ == size) {
                offset_ = 0;
                if (ready_.load(std::memory_order_acquire)) {
                    ++skipped_;
                } else {
                    published_ = staging_;
                    timestamp_ = now;
                    ready_.store(true, std::memory_order_release);
                }
            }
        }
        return true;
    }

    bool take(std::array<float, size>& copy, std::uint64_t now) noexcept {
        if (!ready_.load(std::memory_order_acquire)) return false;
        const bool fresh = now >= timestamp_ && now - timestamp_ < 100'000'000;
        if (fresh) copy = published_;
        ready_.store(false, std::memory_order_release);
        return fresh;
    }

    std::uint64_t skipped() const noexcept { return skipped_.load(); }

private:
    std::array<float, size> staging_{}, published_{};
    int offset_ = 0;
    std::uint64_t timestamp_ = 0;
    std::atomic<bool> ready_{false};
    std::atomic<std::uint64_t> skipped_{0};
};

// Optional single-producer / single-consumer speech feed. The producer owns
// write_ and the consumer owns read_. Never publish an incomplete write or
// reclaim samples before the consumer finishes copying them.
class SpeechQueue {
public:
    static constexpr unsigned chunk = 4800;
    static constexpr unsigned capacity = 5 * chunk;

    bool push(const float* samples, unsigned count) noexcept {
        const auto start = write_.load(std::memory_order_relaxed);
        const auto used = start - read_.load(std::memory_order_acquire);
        if (!samples || count > capacity - used) return false;
        for (unsigned i = 0; i < count; ++i) data_[(start + i) % capacity] = samples[i];
        write_.store(start + count, std::memory_order_release);
        return true;
    }

    bool pop(std::array<float, chunk>& output) noexcept {
        const auto start = read_.load(std::memory_order_relaxed);
        if (write_.load(std::memory_order_acquire) - start < chunk) return false;
        for (unsigned i = 0; i < chunk; ++i) output[i] = data_[(start + i) % capacity];
        read_.store(start + chunk, std::memory_order_release);
        return true;
    }

private:
    std::array<float, capacity> data_{};
    std::atomic<std::uint64_t> read_{0}, write_{0};
};

} // namespace mobile
