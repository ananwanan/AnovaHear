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
    AH_MAX_SAMPLES = 192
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
    AH_OVERLAP = 10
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

/* Process 48 or 96 frames. Both lengths count samples, exactly frames times
 * channels. Use interleaved IEEE 754 binary32 float, left before right.
 * Supply separate, naturally aligned, contiguous arrays of live objects.
 * Each declaration must fit its storage. Initialize input to readable values
 * and output to writable, initialized floats. Keep input immutable and output
 * exclusive for the call. Neither span may alias the stream. No array pointer
 * is retained. The library cannot verify allocation, lifetime or permissions.
 *
 * Success copies finite samples in [-1, 1] bit for bit and returns AH_OK and
 * frames. Failure returns zero frames. Checks in order:
 *   1. Either length > AH_MAX_SAMPLES, then an unrepresentable byte range,
 *      then null or misaligned output, then any overlap. No writes.
 *   2. Null or misaligned stream, then null or misaligned input, then
 *      uint32_t frame product overflow, unsupported frames, wrong lengths,
 *      invalid sample. Clear all output_len samples to +0.0 on failure.
 * Null pointers have no range. An empty span overlaps nothing. */
ah_result ah_process(ah_stream *stream, uint32_t frames, const float *input,
                     size_t input_len, float *output, size_t output_len);

/* Restore the initial state without changing format. Bypass has no history.
 * Returns AH_OK for a live handle or the corresponding pointer error. */
uint32_t ah_reset(ah_stream *stream);

/* Release once off the audio thread. NULL is a no-op. */
void ah_destroy(ah_stream *stream);

#ifdef __cplusplus
}
#endif
#endif
