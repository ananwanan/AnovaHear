#include <anovahear.h>

#include <algorithm>
#include <array>
#include <cstddef>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <limits>

namespace {

static_assert(sizeof(float) == 4 && std::numeric_limits<float>::is_iec559);

// Keep every call and check active when the Release build defines NDEBUG.
void check(bool ok, const char* condition, int line) {
    if (!ok) {
        std::fprintf(stderr, "m0.cpp line %d failed: %s\n", line, condition);
        std::exit(EXIT_FAILURE);
    }
}

#define CHECK(condition) check((condition), #condition, __LINE__)

// Leave room for a real oversized span and guards on both sides.
using Buffer = std::array<float, 1 + 193 + 1>;
constexpr float poison = 2.0f;

Buffer fixture(std::size_t samples) {
    Buffer input;
    input.fill(-poison);
    std::uint32_t state = 0x41480001u;
    for (std::size_t i = 1; i <= samples; ++i) {
        state ^= state << 13;
        state ^= state >> 17;
        state ^= state << 5;
        input[i] = static_cast<float>(static_cast<int>(state >> 16) - 32768) / 32768.0f;
    }
    input[1] = -0.0f;
    input[2] = +0.0f;
    input[3] = -1.0f;
    input[4] = +1.0f;
    return input;
}

bool identical(const Buffer& a, const Buffer& b) {
    return std::memcmp(a.data(), b.data(), a.size() * sizeof(float)) == 0;
}

void pass(ah_stream* stream, std::uint32_t frames, const Buffer& input, std::size_t samples) {
    const auto original = input;
    Buffer output;
    output.fill(poison);
    const auto result = ah_process(stream, frames, input.data() + 1, samples,
                                   output.data() + 1, samples);
    CHECK(result.status == AH_OK);
    CHECK(result.frames == frames);
    CHECK(identical(input, original));
    CHECK(std::memcmp(output.data() + 1, original.data() + 1, samples * sizeof(float)) == 0);
    CHECK(output.front() == poison);
    CHECK(std::all_of(output.data() + 1 + samples, output.data() + output.size(),
                      [](float value) { return value == poison; }));
}

void failures(ah_stream* stream, Buffer input) {
    auto valid = input;
    auto reject = [&](const float* source, std::size_t length, std::uint32_t status, bool clear) {
        const auto original = input;
        Buffer output;
        output.fill(poison);
        auto expected = output;
        if (clear) {
            std::fill_n(expected.data() + 1, length, 0.0f);
        }
        const auto result = ah_process(stream, 96, source, 192, output.data() + 1, length);
        CHECK(result.status == status);
        CHECK(result.frames == 0);
        CHECK(identical(input, original));
        CHECK(identical(output, expected));
        pass(stream, 96, valid, 192);
    };

    float* data = input.data() + 1;
    reject(nullptr, 192, AH_NULL_POINTER, true);
    reject(data, 191, AH_INVALID_LENGTH, true);
    reject(data, 193, AH_SPAN_TOO_LARGE, false);
    const auto overlap = ah_process(stream, 96, data, 192, data + 1, 192);
    CHECK(overlap.status == AH_OVERLAP);
    CHECK(overlap.frames == 0);
    CHECK(identical(input, valid));
    pass(stream, 96, valid, 192);

    data[191] = std::numeric_limits<float>::quiet_NaN();
    reject(data, 192, AH_INVALID_SAMPLE, true);
}

} // namespace

int main() {
    CHECK(AH_ABI_VERSION == 1);
    CHECK(ah_abi_version() == AH_ABI_VERSION);
    const auto invalid = ah_create(44100, 2);
    CHECK(invalid.status == AH_UNSUPPORTED_RATE && invalid.stream == nullptr);
    CHECK(ah_reset(nullptr) == AH_NULL_POINTER);
    ah_destroy(nullptr);

    const auto a = ah_create(48000, 2);
    const auto b = ah_create(48000, 1);
    CHECK(a.status == AH_OK && a.stream != nullptr);
    CHECK(b.status == AH_OK && b.stream != nullptr && b.stream != a.stream);
    auto stereo = fixture(192);
    auto mono = fixture(48);
    // A stale prefix from the other stream must also fail the byte comparison.
    std::reverse(mono.begin() + 1, mono.begin() + 49);
    pass(a.stream, 96, stereo, 192);
    pass(b.stream, 48, mono, 48);
    failures(a.stream, stereo);
    CHECK(ah_reset(a.stream) == AH_OK);
    pass(b.stream, 48, mono, 48);
    pass(a.stream, 96, stereo, 192);
    ah_destroy(a.stream);
    ah_destroy(b.stream);
    return EXIT_SUCCESS;
}
