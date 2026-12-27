//! Last digital stage for a single validated render route.

use crate::{Error, Stream};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProtectionError {
    /// Waiting for the initial arm or permanently stopped.
    Muted,
    /// Invalid packet. The route must be discarded.
    Invalid(Error),
    /// Sustained high level on either channel has stopped both.
    Overload,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum State {
    Ready,
    Armed,
    Stopped,
}

/// Fixed digital bench limits. This cannot bound analog output or mute
/// previously submitted packets. The adapter still needs independent mute.
pub struct OutputProtection {
    format: Stream,
    state: State,
    exposure: [u16; 2],
}

impl core::fmt::Debug for OutputProtection {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("OutputProtection")
            .field("channels", &self.format.channels)
            .finish_non_exhaustive()
    }
}

impl OutputProtection {
    /// Largest render request. Device packets can span partial DSP blocks.
    pub const MAX_FRAMES: u32 = 4096;
    /// Absolute sample ceiling in units of digital full scale.
    pub const CEILING: f32 = 0.125;

    /// Start muted. Only 48 kHz mono or interleaved stereo is supported.
    pub fn new(sample_rate: u32, channels: u32) -> Result<Self, Error> {
        Ok(Self {
            format: Stream::new(sample_rate, channels)?,
            state: State::Ready,
            exposure: [0; 2],
        })
    }

    /// Arm exactly once after the adapter validates the route and its state.
    /// Further attempts latch mute and return false.
    #[must_use]
    pub fn arm(&mut self) -> bool {
        if self.state != State::Ready {
            self.mute();
            return false;
        }
        self.state = State::Armed;
        true
    }

    /// Stop permanently. Recovery requires a fresh, revalidated route.
    pub fn mute(&mut self) {
        self.state = State::Stopped;
    }

    /// Protect 1..=4096 frames in place. Supply exactly frames × channels
    /// initialized samples, including any finite post-DSP headroom. Returns
    /// the number of samples clamped. In-range samples retain their bits.
    /// Each channel accumulates 3 per frame at or above the absolute ceiling
    /// and loses 1 otherwise, down to zero. Either reaching 14400 mutes both.
    ///
    /// Every error silences the entire packet, except that a span over 8192
    /// samples is untrusted and untouched. The adapter must suppress output
    /// independently on error. Invalid packets and overload latch mute.
    /// Valid packets before the initial arm are silent and leave arm available.
    pub fn process(&mut self, frames: u32, samples: &mut [f32]) -> Result<u32, ProtectionError> {
        if samples.len() > 2 * Self::MAX_FRAMES as usize {
            self.mute();
            return Err(ProtectionError::Invalid(Error::SpanTooLarge));
        }
        let result = self.apply(frames, samples);
        if let Err(error) = result {
            if error != ProtectionError::Muted {
                self.mute();
            }
            // No prefix can escape, even if the last frame trips the guard.
            samples.fill(0.0);
        }
        result
    }

    fn apply(&mut self, frames: u32, samples: &mut [f32]) -> Result<u32, ProtectionError> {
        use ProtectionError::Invalid;

        let channels = self.format.channels;
        let count = frames
            .checked_mul(channels)
            .ok_or(Invalid(Error::Overflow))?;
        if !(1..=Self::MAX_FRAMES).contains(&frames) {
            return Err(Invalid(Error::UnsupportedFrames));
        }
        if samples.len() != count as usize {
            return Err(Invalid(Error::InvalidLength));
        }
        if samples.iter().any(|x| !x.is_finite()) {
            return Err(Invalid(Error::InvalidSample));
        }
        if self.state != State::Armed {
            return Err(ProtectionError::Muted);
        }

        let mut limited = 0;
        for frame in samples.chunks_exact_mut(channels as usize) {
            for (x, level) in frame.iter_mut().zip(&mut self.exposure) {
                if x.abs() >= Self::CEILING {
                    // Trip at 4800 contiguous high frames (100 ms). Between
                    // successful packets each counter is strictly below 14400.
                    *level += 3;
                    if *level >= 14_400 {
                        return Err(ProtectionError::Overload);
                    }
                    if x.abs() > Self::CEILING {
                        *x = Self::CEILING.copysign(*x);
                        limited += 1;
                    }
                } else {
                    *level = level.saturating_sub(1);
                }
            }
        }
        Ok(limited)
    }
}
