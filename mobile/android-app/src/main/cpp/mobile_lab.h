#pragma once

#include <stdint.h>

/* Optional mobile-lab feature. Fixed by-value result, no borrowed storage.
 * Scene 0..2: quiet, two tones, two tones with seeded noise.
 * Mode 0..4: bypass, unity, WDRC, frequency compression, suppression.
 * 48 kHz mono float32, frame 1024 onward, candidate aligned by delay frames.
 * AH_OK on success. AH_INVALID_CONFIG returns zero delay and cleared arrays. */
typedef struct {
    uint32_t status;
    uint32_t delay;
    float reference[1024];
    float candidate[1024];
} ah_mobile_window;

#ifdef __cplusplus
extern "C"
#endif
ah_mobile_window ah_mobile_compare(uint32_t scene, uint32_t mode);
