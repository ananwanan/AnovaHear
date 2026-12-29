#include "window.hpp"

#include <cstdio>
#include <cstdlib>
#include <limits>

#define CHECK(condition) do { if (!(condition)) { \
    std::fprintf(stderr, "m76_input.cpp failed at %d: %s\n", __LINE__, #condition); \
    std::exit(EXIT_FAILURE); \
} } while (false)

int main() {
    CHECK(!mobile::stalled(1'999'999'999, false) && mobile::stalled(2'000'000'000, false));
    CHECK(!mobile::stalled(99'999'999, true) && mobile::stalled(100'000'000, true));
    mobile::Window window;
    std::array<float, mobile::Window::size> samples{}, copy{};
    samples[0] = -1;
    samples.back() = 1;
    CHECK(!window.append(nullptr, 1, 0));
    CHECK(!window.append(samples.data(), 4097, 0));
    CHECK(!window.append(samples.data(), 0, 0));
    for (float bad : {1.1f, std::numeric_limits<float>::quiet_NaN(),
                      std::numeric_limits<float>::infinity()}) {
        samples[1023] = bad;
        CHECK(!window.append(samples.data(), 1024, 0));
    }
    samples[1023] = 1;
    CHECK(window.append(samples.data(), 191, 0));
    CHECK(!window.take(copy, 0));
    CHECK(window.append(samples.data() + 191, 833, 1));
    CHECK(window.append(copy.data(), 1024, 2));
    CHECK(window.skipped() == 1);
    CHECK(window.take(copy, 100'000'000) && copy == samples);
    CHECK(!window.take(copy, 100'000'000));
    CHECK(window.append(samples.data(), 1024, 100'000'000));
    CHECK(!window.take(copy, 200'000'000));

    mobile::SpeechQueue feed;
    std::array<float, mobile::SpeechQueue::chunk> chunk{};
    CHECK(!feed.pop(chunk));
    CHECK(!feed.push(nullptr, 1));
    CHECK(!feed.push(samples.data(), mobile::SpeechQueue::capacity + 1));
    for (int n = 0; n < 25; ++n) {
        for (unsigned i = 0; i < 960; ++i) samples[i] = static_cast<float>(n * 960 + i);
        CHECK(feed.push(samples.data(), 960));
    }
    CHECK(!feed.push(samples.data(), 1));
    CHECK(feed.pop(chunk) && chunk.front() == 0 && chunk.back() == 4799);
    samples.fill(-1);
    for (unsigned i = 0; i < 5; ++i) CHECK(feed.push(samples.data(), 960));
    for (unsigned j = 1; j < 5; ++j) {
        CHECK(feed.pop(chunk));
        for (unsigned i = 0; i < chunk.size(); ++i)
            CHECK(chunk[i] == static_cast<float>(4800 * j + i));
    }
    CHECK(feed.pop(chunk) && std::all_of(chunk.begin(), chunk.end(), [](float x) { return x == -1; }));
    CHECK(!feed.pop(chunk));
}
