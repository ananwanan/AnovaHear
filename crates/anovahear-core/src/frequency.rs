//! Offline nonlinear frequency compression with phase-coherent integer shifts.

use crate::{ConfigError, Error, Stream};
use core::f64::consts::TAU;
use microfft::{Complex32, complex::cfft_512, inverse::ifft_512};

/// Analysis and synthesis window length at 48 kHz.
pub const NFC_WINDOW_FRAMES: usize = 512;
/// Distance between successive transforms, independent of the caller's blocks.
pub const NFC_HOP_FRAMES: usize = NFC_WINDOW_FRAMES / 4;
/// Alignment of the unshifted path. Transients can spread to either side.
pub const NFC_DELAY_FRAMES: usize = NFC_WINDOW_FRAMES;

const N: usize = NFC_WINDOW_FRAMES;
const HOP: usize = NFC_HOP_FRAMES;
const NYQUIST: usize = N / 2;
const ZERO: Complex32 = Complex32::new(0.0, 0.0);

struct Mapping {
    window: [f32; N],
    first_high: usize,
    down: [usize; NYQUIST + 1],
}

impl Mapping {
    fn new(transition_hz: f32, ratio: f32) -> Self {
        let transition = f64::from(transition_hz) * N as f64 / 48_000.0;
        let first_high = transition as usize + 1;
        let mut down = [0; NYQUIST + 1];
        for (k, shift) in down.iter_mut().enumerate().skip(first_high) {
            let mapped = transition * libm::pow(k as f64 / transition, 1.0 / f64::from(ratio));
            *shift = k - (libm::round(mapped) as usize).clamp(first_high, k);
        }
        let window =
            core::array::from_fn(|i| (0.5 - 0.5 * libm::cos(TAU * i as f64 / N as f64)) as f32);
        Self {
            window,
            first_high,
            down,
        }
    }

    fn remap(&self, bins: &mut [Complex32; N], hop_phase: usize) {
        // Keep the center and both Hann neighbors of a resolved sinusoid
        // together. Cache the previous original power before overwriting it.
        // Every destination is <= its source, so no unread bin is changed.
        let mut left = bins[self.first_high - 1].norm_sqr();
        for k in self.first_high..=NYQUIST {
            let value = bins[k];
            let center = value.norm_sqr();
            let right = if k == NYQUIST {
                0.0
            } else {
                bins[k + 1].norm_sqr()
            };
            let anchor = if left > center && left >= right {
                k - 1
            } else if right > center {
                k + 1
            } else {
                k
            };
            left = center;
            let shift = self.down[anchor].min(k - self.first_high);
            if shift == 0 {
                continue;
            }
            // The window start advances by N/4. Multiply by
            // exp(-i * 2pi * shift * start / N) to avoid a phase restart.
            let rotated = match (shift * hop_phase) % 4 {
                0 => value,
                1 => Complex32::new(value.im, -value.re),
                2 => -value,
                _ => Complex32::new(-value.im, value.re),
            };
            bins[k] = ZERO;
            // A moved Nyquist coefficient acquires a conjugate partner.
            // Sum collisions as complex values, including any cancellation.
            bins[k - shift] += if k == NYQUIST { rotated * 0.5 } else { rotated };
        }
        for k in 1..NYQUIST {
            bins[N - k] = bins[k].conj();
        }
    }
}

struct Lane {
    input: [f32; N],
    overlap: [f32; N],
}

impl Lane {
    fn advance(&mut self, map: &Mapping, scratch: &mut [Complex32; N], phase: usize) {
        for ((bin, &x), &w) in scratch.iter_mut().zip(&self.input).zip(&map.window) {
            *bin = Complex32::new(x * w, 0.0);
        }
        map.remap(cfft_512(scratch), phase);
        self.input.copy_within(HOP.., 0);
        self.overlap.copy_within(HOP.., 0);
        self.overlap[N - HOP..].fill(0.0);
        // Four squared periodic Hann windows sum to 3/2 at every offset.
        for ((y, bin), &w) in self
            .overlap
            .iter_mut()
            .zip(ifft_512(scratch))
            .zip(&map.window)
        {
            *y += bin.re * w * (2.0 / 3.0);
        }
    }
}

/// One offline stream. Use [`Stream`] instead for immediate, bit-exact bypass.
/// Configuration is immutable. Prepare a new processor between experiments.
pub struct FrequencyCompression {
    format: Stream,
    map: Mapping,
    lanes: [Lane; 2],
    scratch: [Complex32; N],
    offset: usize,
    phase: usize,
}

impl core::fmt::Debug for FrequencyCompression {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("FrequencyCompression")
            .field("channels", &self.format.channels)
            .finish_non_exhaustive()
    }
}

impl FrequencyCompression {
    /// At 48 kHz, accept one or two channels, finite transition T in
    /// 1500..=10000 Hz and finite 1 < R <= 4. Above T, approximate
    /// T * (f / T)^(1 / R) on a 93.75 Hz grid. Lower bins stay in place.
    pub fn new(
        sample_rate: u32,
        channels: u32,
        transition_hz: f32,
        ratio: f32,
    ) -> Result<Self, ConfigError> {
        let format = Stream::new(sample_rate, channels).map_err(ConfigError::Format)?;
        if !(1500.0..=10000.0).contains(&transition_hz) {
            return Err(ConfigError::Transition);
        }
        if !(ratio > 1.0 && ratio <= 4.0) {
            return Err(ConfigError::Ratio);
        }
        Ok(Self {
            format,
            map: Mapping::new(transition_hz, ratio),
            lanes: [const {
                Lane {
                    input: [0.0; N],
                    overlap: [0.0; N],
                }
            }; 2],
            scratch: [ZERO; N],
            offset: 0,
            phase: 0,
        })
    }

    /// Discard pending audio and restore the initial window alignment.
    pub fn reset(&mut self) {
        for lane in &mut self.lanes {
            lane.input.fill(0.0);
            lane.overlap.fill(0.0);
        }
        self.scratch.fill(ZERO);
        self.offset = 0;
        self.phase = 0;
    }

    /// Process 48 or 96 interleaved frames with [`Stream::process`] input
    /// and error rules. Rejection consumes no history. Floating-point output
    /// can exceed full scale. Feed 2 * NFC_WINDOW_FRAMES zeros to drain all
    /// overlap, rounding up to a legal block. No physical protection is applied.
    pub fn process(
        &mut self,
        frames: u32,
        input: &[f32],
        output: &mut [f32],
    ) -> Result<u32, Error> {
        self.format.check_pcm(frames, input, output)?;
        let channels = self.format.channels as usize;
        for (src, dst) in input
            .chunks_exact(channels)
            .zip(output.chunks_exact_mut(channels))
        {
            for ((lane, &x), y) in self.lanes.iter_mut().zip(src).zip(dst) {
                lane.input[N - HOP + self.offset] = x;
                *y = lane.overlap[self.offset];
            }
            self.offset += 1;
            if self.offset == HOP {
                self.offset = 0;
                self.phase = (self.phase + 1) % 4;
                for lane in &mut self.lanes[..channels] {
                    lane.advance(&self.map, &mut self.scratch, self.phase);
                }
            }
        }
        Ok(frames)
    }
}
