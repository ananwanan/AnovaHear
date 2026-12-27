#ifndef ANOVAHEAR_H
#define ANOVAHEAR_H

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

/* ABI v1, host C calling convention, natural alignment, no structure packing.
 * Each status field is uint32_t. No exceptions unwind through this API. */
enum {
    AH_ABI_VERSION = 1,
    AH_MAX_SAMPLES = 192,
    AH_MAX_RENDER_FRAMES = 4096
};

enum {
    AH_OK = 0,
    AH_UNSUPPORTED_RATE = 1,
    AH_UNSUPPORTED_CHANNELS = 2,
    AH_UNSUPPORTED_FRAMES = 3,
    AH_INVALID_LENGTH = 4,
    AH_SPAN_TOO_LARGE = 5,
    AH_OVERFLOW = 6,
    AH_INVALID_SAMPLE = 7,
    AH_NULL_POINTER = 8,
    AH_MISALIGNED = 9,
    AH_OVERLAP = 10,
    AH_MUTED = 11,
    AH_OVERLOAD = 12,
    AH_INVALID_CONFIG = 13
};

typedef struct ah_stream ah_stream;
typedef struct {
    uint32_t status;
    ah_stream *stream;
} ah_create_result;
typedef struct {
    uint32_t status;
    uint32_t frames;
} ah_result;

uint32_t ah_abi_version(void);

/* Create off the audio thread. Check sample_rate (48000 frames/s) first,
 * then channels (1 or 2). On error stream is NULL. On success the caller
 * owns one handle until ah_destroy. Serialize all uses of the same handle.
 * Use only live handles returned by this library. Never copy the object. */
ah_create_result ah_create(uint32_t sample_rate, uint32_t channels);

/* Optional unity reconstruction for the isolated M7.5 bench. Same format,
 * error order and ownership as ah_create. AH_INVALID_CONFIG and NULL if
 * preparation of the fixed 3000 Hz two-band filter bank fails. No gain,
 * compression or model. The mode is immutable until destruction. */
ah_create_result ah_create_unity(uint32_t sample_rate, uint32_t channels);

/* Process 48 or 96 frames. Both lengths count samples, exactly frames times
 * channels. Use interleaved IEEE 754 binary32 float, left before right.
 * Supply separate, naturally aligned, contiguous arrays of live objects.
 * Each declaration must fit its storage. Initialize input to readable values
 * and output to writable, initialized floats. Keep input immutable and output
 * exclusive for the call. Neither span may alias the stream. No array pointer
 * is retained. The library cannot verify allocation, lifetime or permissions.
 *
 * Success accepts finite input in [-1, 1] and returns AH_OK and frames.
 * ah_create copies every bit. ah_create_unity reconstructs each channel
 * with 32 frames of delay, zero initial history and binary32 rounding.
 * Neither mode provides final protection. Failure consumes no input and
 * returns zero frames. Checks in order:
 *   1. Either length > AH_MAX_SAMPLES, then an unrepresentable byte range,
 *      then null or misaligned output, then any overlap. No writes.
 *   2. Null or misaligned stream, then null or misaligned input, then
 *      uint32_t frame product overflow, unsupported frames, wrong lengths,
 *      invalid sample. Clear all output_len samples to +0.0 on failure.
 * Null pointers have no range. An empty span overlaps nothing. */
ah_result ah_process(ah_stream *stream, uint32_t frames, const float *input,
                     size_t input_len, float *output, size_t output_len);

/* Restore initial state without changing format or mode. Clear all filter
 * history on unity streams. Bypass has no history.
 * Returns AH_OK for a live handle or the corresponding pointer error. */
uint32_t ah_reset(ah_stream *stream);

/* Release once off the audio thread. NULL is a no-op. */
void ah_destroy(ah_stream *stream);

/* Final output protection is separate from ah_process and its bypass ABI.
 * One exclusive, serialized owner per route. A non-null, aligned handle
 * must always be a live result of ah_protection_create, even on errors. */
typedef struct ah_protection ah_protection;
typedef struct {
    uint32_t status;
    ah_protection *protection;
} ah_protection_create_result;
typedef struct {
    uint32_t status;
    uint32_t limited;
} ah_protection_result;

/* Allocate off the audio thread. Same format checks as ah_create.
 * Starts muted. On failure protection is NULL. */
ah_protection_create_result ah_protection_create(uint32_t sample_rate, uint32_t channels);

/* Arm once after route validation. Repeated arm latches mute and returns
 * AH_MUTED. Explicit mute is terminal and idempotent. Both return AH_OK on
 * success or a pointer error for a null or misaligned handle. */
uint32_t ah_protection_arm(ah_protection *protection);
uint32_t ah_protection_mute(ah_protection *protection);

/* Protect a complete render packet in place after all gain, even on bypass.
 * Supply 1..AH_MAX_RENDER_FRAMES frames and exactly frames * channels
 * initialized, exclusive, contiguous floats in ah_process channel order.
 * The array must be naturally aligned, live throughout the call and disjoint
 * from the handle. No array pointer is retained. Finite post-DSP values may
 * exceed 1 FS. AH_OK limits to +/-0.125 FS and counts changed samples in
 * limited. Non-finite samples are rejected (AH_INVALID_SAMPLE). Sustained
 * overload in either channel trips both (AH_OVERLOAD). A valid pre-arm
 * packet returns AH_MUTED and leaves the first arm available.
 *
 * On any error suppress device output independently. limited is zero.
 * Never access the array through a null, misaligned, wrapping, overlapping
 * or oversized (> 2 * AH_MAX_RENDER_FRAMES samples) span. Otherwise clear
 * all samples_len floats to +0.0 on failure, including AH_MUTED. A valid
 * handle latches mute on malformed packets or overload. Only a fresh
 * validated route and new handle allow recovery. */
ah_protection_result ah_protection_process(ah_protection *protection, uint32_t frames,
                                          float *samples, size_t samples_len);

/* Release once off the audio thread. NULL is a no-op. */
void ah_protection_destroy(ah_protection *protection);

#ifdef __cplusplus
}
#endif
#endif
