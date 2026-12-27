//! Allocation-free bypass, offline experiments and output protection for interleaved PCM.

#![no_std]
#![forbid(unsafe_code)]

mod enhancement;
mod frequency;
mod multiband;
mod protection;
pub use enhancement::{ENHANCEMENT_HOP_FRAMES, Enhancer, GainModel, NOISE_RMS_FS};
pub use frequency::{FrequencyCompression, NFC_DELAY_FRAMES, NFC_HOP_FRAMES, NFC_WINDOW_FRAMES};
pub use multiband::{Channel, DELAY_FRAMES, Multiband, Wdrc};
pub use protection::{OutputProtection, ProtectionError};

/// Maximum samples per DSP block span (96 stereo frames). The final
/// render packet has a separate bound, [`OutputProtection::MAX_FRAMES`].
pub const MAX_SAMPLES: usize = 192;

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum Error {
    UnsupportedRate,
    UnsupportedChannels,
    UnsupportedFrames,
    InvalidLength,
    SpanTooLarge,
    Overflow,
    InvalidSample,
}

/// Rejected settings during offline processor construction.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConfigError {
    Format(Error),
    Crossover,
    Transition,
    Threshold,
    Ratio,
    Gain,
    Attack,
    Release,
}

/// One independent stream. The channel count is fixed for its lifetime.
#[derive(Debug)]
pub struct Stream {
    channels: u32,
}

impl Stream {
    /// Create a mono or stereo stream at 48,000 frames per second.
    pub fn new(sample_rate: u32, channels: u32) -> Result<Self, Error> {
        if sample_rate != 48_000 {
            return Err(Error::UnsupportedRate);
        }
        if !matches!(channels, 1 | 2) {
            return Err(Error::UnsupportedChannels);
        }
        Ok(Self { channels })
    }

    /// Return to the initial state for this format. Bypass has no signal history.
    pub fn reset(&mut self) {}

    /// Copy 48 or 96 frames bit for bit, returning the processed frame count.
    /// Each slice must contain exactly `frames * channels` samples.
    ///
    /// An error processes zero frames. If either span exceeds [`MAX_SAMPLES`],
    /// leave output untouched. For all other errors, clear the entire output.
    pub fn process(
        &mut self,
        frames: u32,
        input: &[f32],
        output: &mut [f32],
    ) -> Result<u32, Error> {
        self.check_pcm(frames, input, output)?;
        output.copy_from_slice(input);
        Ok(frames)
    }

    // Check even the last sample before advancing any processor's state.
    fn check_pcm(&self, frames: u32, input: &[f32], output: &mut [f32]) -> Result<(), Error> {
        if let Err(error) = self.validate_block(frames, input.len(), output.len()) {
            if error != Error::SpanTooLarge {
                output.fill(0.0);
            }
            return Err(error);
        }
        // The closed interval excludes infinities and unordered values (NaN).
        if input.iter().any(|sample| !(-1.0..=1.0).contains(sample)) {
            output.fill(0.0);
            return Err(Error::InvalidSample);
        }

        Ok(())
    }

    /// Check frame count and both lengths in samples without accessing buffers.
    /// Adapters must still verify the storage before constructing slices.
    #[inline]
    pub fn validate_block(
        &self,
        frames: u32,
        input_len: usize,
        output_len: usize,
    ) -> Result<(), Error> {
        if input_len > MAX_SAMPLES || output_len > MAX_SAMPLES {
            return Err(Error::SpanTooLarge);
        }
        let samples = frames.checked_mul(self.channels).ok_or(Error::Overflow)?;
        if !matches!(frames, 48 | 96) {
            return Err(Error::UnsupportedFrames);
        }
        if input_len != samples as usize || output_len != input_len {
            return Err(Error::InvalidLength);
        }
        Ok(())
    }
}
