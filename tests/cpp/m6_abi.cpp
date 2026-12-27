#include <anovahear.h>

#include <algorithm>
#include <array>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <limits>

namespace {

void check(bool ok, const char* condition, int line) {
    if (!ok) {
        std::fprintf(stderr, "m6_abi.cpp line %d failed: %s\n", line, condition);
        std::exit(EXIT_FAILURE);
    }
}

#define CHECK(condition) check((condition), #condition, __LINE__)

static_assert(AH_ABI_VERSION == 1 && AH_MAX_RENDER_FRAMES == 4096);

ah_protection* create(unsigned channels) {
    const auto result = ah_protection_create(48000, channels);
    CHECK(result.status == AH_OK && result.protection);
    return result.protection;
}

void lifecycle() {
    const auto rate = ah_protection_create(44100, 2);
    const auto layout = ah_protection_create(48000, 3);
    CHECK(rate.status == AH_UNSUPPORTED_RATE && !rate.protection);
    CHECK(layout.status == AH_UNSUPPORTED_CHANNELS && !layout.protection);
    CHECK(ah_protection_mute(nullptr) == AH_NULL_POINTER);
    ah_protection_destroy(nullptr);

    auto* a = create(2);
    auto* b = create(2);
    auto check_muted = [](ah_protection* handle) {
        float pair[] = {0.75f, -0.5f};
        const auto muted = ah_protection_process(handle, 1, pair, 2);
        CHECK(muted.status == AH_MUTED && muted.limited == 0);
        CHECK(pair[0] == 0.0f && pair[1] == 0.0f);
    };
    check_muted(a);
    CHECK(ah_protection_arm(a) == AH_OK && ah_protection_arm(b) == AH_OK);
    CHECK(ah_protection_mute(a) == AH_OK && ah_protection_mute(a) == AH_OK);
    check_muted(a);
    CHECK(ah_protection_arm(a) == AH_MUTED);
    ah_protection_destroy(a);

    // A complete, irregular post-gain packet. Preserve sign bits and guards.
    float packet[] = {3.0f, -0.0f, 0.0f, 0.125f, -0.125f, 2.5f, -0.25f, 4.0f};
    const float expected[] = {3.0f, -0.0f, 0.0f, 0.125f, -0.125f, 0.125f, -0.125f, 4.0f};
    const auto result = ah_protection_process(b, 3, packet + 1, 6);
    CHECK(result.status == AH_OK && result.limited == 2);
    CHECK(std::memcmp(packet, expected, sizeof(packet)) == 0);
    CHECK(ah_protection_arm(b) == AH_MUTED);
    check_muted(b);
    ah_protection_destroy(b);
}

void overload() {
    auto* handle = create(1);
    CHECK(ah_protection_arm(handle) == AH_OK);
    std::array<float, AH_MAX_RENDER_FRAMES> packet;
    packet.fill(-1.0f);
    const auto first = ah_protection_process(handle, AH_MAX_RENDER_FRAMES, packet.data(), packet.size());
    CHECK(first.status == AH_OK && first.limited == packet.size());
    CHECK(std::all_of(packet.begin(), packet.end(), [](float x) { return x == -0.125f; }));
    // Samples already at the ceiling still count towards sustained overload.
    constexpr unsigned tail = 4800 - AH_MAX_RENDER_FRAMES;
    const auto trip = ah_protection_process(handle, tail, packet.data(), tail);
    CHECK(trip.status == AH_OVERLOAD && trip.limited == 0);
    CHECK(std::all_of(packet.begin(), packet.begin() + tail, [](float x) { return x == 0.0f; }));
    CHECK(packet[tail] == -0.125f && ah_protection_arm(handle) == AH_MUTED);
    ah_protection_destroy(handle);
}

void malformed() {
    auto* handle = create(1);
    float packet[] = {0.5f, std::numeric_limits<float>::quiet_NaN()};
    CHECK(ah_protection_arm(handle) == AH_OK);
    const auto invalid = ah_protection_process(handle, 2, packet, 2);
    CHECK(invalid.status == AH_INVALID_SAMPLE && invalid.limited == 0);
    CHECK(packet[0] == 0.0f && packet[1] == 0.0f);
    packet[0] = 0.5f;
    CHECK(ah_protection_process(handle, 2, packet, 2).status == AH_MUTED);
    CHECK(packet[0] == 0.0f);
    ah_protection_destroy(handle);
}

} // namespace

int main() {
    CHECK(ah_abi_version() == AH_ABI_VERSION);
    lifecycle();
    overload();
    malformed();
}
