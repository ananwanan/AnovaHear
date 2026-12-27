use crate::{Error, Stream};
use core::f64::consts::PI;

/// Linear-phase bank delay at 48 kHz, before any block or device buffering.
pub const DELAY_FRAMES: usize = 32;
const TAPS: usize = 2 * DELAY_FRAMES + 1;

/// Independent hard-knee compression settings for one band.
#[derive(Clone, Copy, Debug)]
pub struct Wdrc {
    /// Peak threshold in dBFS, -80 to 0.
    pub threshold_dbfs: f32,
    /// Input dB per output dB above threshold, 1 to 10.
    pub ratio: f32,
    /// Gain below threshold in dB, -12 to +12.
    pub gain_db: f32,
    /// Rising linear envelope time constant in ms, 1 to 100.
    pub attack_ms: f32,
    /// Falling linear envelope time constant in ms, 1 to 500.
    pub release_ms: f32,
}

impl Wdrc {
    pub const UNITY: Self = Self {
        threshold_dbfs: 0.0,
        ratio: 1.0,
        gain_db: 0.0,
        attack_ms: 1.0,
        release_ms: 1.0,
    };
}

#[derive(Clone, Copy, Debug)]
pub struct Channel {
    pub low: Wdrc,
    pub high: Wdrc,
}

impl Channel {
    /// Analyze and recombine both bands with no gain change.
    pub const UNITY: Self = Self {
        low: Wdrc::UNITY,
        high: Wdrc::UNITY,
    };

    /// Synthetic measurement fixture for offline experiments only.
    pub const SYNTHETIC: Self = Self {
        low: Wdrc {
            threshold_dbfs: -42.0,
            ratio: 2.0,
            gain_db: 6.0,
            attack_ms: 5.0,
            release_ms: 25.0,
        },
        high: Wdrc {
            threshold_dbfs: -36.0,
            ratio: 3.0,
            gain_db: 3.0,
            attack_ms: 10.0,
            release_ms: 50.0,
        },
    };
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConfigError {
    Format(Error),
    Crossover,
    Threshold,
    Ratio,
    Gain,
    Attack,
    Release,
}

#[derive(Default)]
struct Detector {
    level: f32,
    residual: f32,
}

struct Compressor {
    threshold: f32,
    slope: f32,
    gain: f32,
    attack: f32,
    release: f32,
    detector: Detector,
}

impl Compressor {
    fn new(settings: Wdrc) -> Result<Self, ConfigError> {
        if !(-80.0..=0.0).contains(&settings.threshold_dbfs) {
            return Err(ConfigError::Threshold);
        }
        if !(1.0..=10.0).contains(&settings.ratio) {
            return Err(ConfigError::Ratio);
        }
        if !(-12.0..=12.0).contains(&settings.gain_db) {
            return Err(ConfigError::Gain);
        }
        if !(1.0..=100.0).contains(&settings.attack_ms) {
            return Err(ConfigError::Attack);
        }
        if !(1.0..=500.0).contains(&settings.release_ms) {
            return Err(ConfigError::Release);
        }
        let amplitude = |db: f32| libm::pow(10.0, f64::from(db) / 20.0) as f32;
        let coefficient = |ms: f32| -libm::expm1(-1.0 / (48.0 * f64::from(ms))) as f32;
        Ok(Self {
            threshold: amplitude(settings.threshold_dbfs),
            slope: 1.0 - settings.ratio.recip(),
            gain: amplitude(settings.gain_db),
            attack: coefficient(settings.attack_ms),
            release: coefficient(settings.release_ms),
            detector: Detector::default(),
        })
    }

    fn process(&mut self, sample: f32) -> f32 {
        if self.slope == 0.0 {
            return sample * self.gain;
        }
        let d = &mut self.detector;
        let delta = sample.abs() - d.level;
        let rate = if delta > 0.0 {
            self.attack
        } else {
            self.release
        };
        // Carry rounding error so slow releases do not stall near a plateau.
        let step = delta * rate + d.residual;
        let next = d.level + step;
        d.residual = step - (next - d.level);
        d.level = next;
        if next < 1e-20 {
            // End the decay far below the lowest knee before it goes subnormal.
            *d = Detector::default();
        }
        let mut gain = self.gain;
        if next > self.threshold {
            // Linear equivalent of subtracting slope * dB above the knee.
            gain *= libm::powf(self.threshold / next, self.slope);
        }
        sample * gain
    }
}

// Only the center and positive offsets are needed for a symmetric FIR.
type Kernel = [f32; DELAY_FRAMES + 1];

fn kernel(crossover_hz: f32) -> Kernel {
    let omega = 2.0 * PI * f64::from(crossover_hz) / 48_000.0;
    let mut taps = [0.0; DELAY_FRAMES + 1];
    taps[0] = omega / PI;
    for (offset, tap) in taps.iter_mut().enumerate().skip(1) {
        let k = offset as f64;
        let angle = PI * k / DELAY_FRAMES as f64;
        let blackman = 0.42 + 0.5 * libm::cos(angle) + 0.08 * libm::cos(2.0 * angle);
        *tap = blackman * libm::sin(omega * k) / (PI * k);
    }
    let dc = taps[0] + 2.0 * taps[1..].iter().sum::<f64>();
    taps.map(|tap| (tap / dc) as f32)
}

struct Lane {
    history: [f32; TAPS],
    low: Compressor,
    high: Compressor,
}

impl Lane {
    fn new(settings: Channel) -> Result<Self, ConfigError> {
        Ok(Self {
            history: [0.0; TAPS],
            low: Compressor::new(settings.low)?,
            high: Compressor::new(settings.high)?,
        })
    }

    fn process(&mut self, taps: &Kernel, sample: f32) -> f32 {
        self.history.copy_within(..TAPS - 1, 1);
        self.history[0] = sample;
        let delayed = self.history[DELAY_FRAMES];
        let mut low = taps[0] * delayed;
        for (k, &tap) in taps.iter().enumerate().skip(1) {
            low += tap * (self.history[DELAY_FRAMES - k] + self.history[DELAY_FRAMES + k]);
        }
        let high = delayed - low;
        self.low.process(low) + self.high.process(high)
    }
}

/// One independent two-band stream. Prepare off the processing thread.
/// Use [`Stream`] instead for immediate, bit-preserving bypass.
pub struct Multiband {
    format: Stream,
    taps: Kernel,
    lanes: [Lane; 2],
}

impl core::fmt::Debug for Multiband {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        // Neither sample history nor signal-derived levels belong in logs.
        f.debug_struct("Multiband")
            .field("channels", &self.format.channels)
            .finish_non_exhaustive()
    }
}

impl Multiband {
    /// Supply one mono or two left/right settings at 48 kHz. The common
    /// crossover must be finite and in 1500..=10000 Hz. No references retained.
    pub fn new(
        sample_rate: u32,
        channels: &[Channel],
        crossover_hz: f32,
    ) -> Result<Self, ConfigError> {
        let count = u32::try_from(channels.len()).unwrap_or(0);
        let format = Stream::new(sample_rate, count).map_err(ConfigError::Format)?;
        if !(1500.0..=10000.0).contains(&crossover_hz) {
            return Err(ConfigError::Crossover);
        }
        let left = Lane::new(channels[0])?;
        let right = Lane::new(channels.get(1).copied().unwrap_or(Channel::UNITY))?;
        Ok(Self {
            format,
            taps: kernel(crossover_hz),
            lanes: [left, right],
        })
    }

    /// Discard pending audio and detector history, retaining the configuration.
    pub fn reset(&mut self) {
        for lane in &mut self.lanes {
            lane.history.fill(0.0);
            lane.low.detector = Detector::default();
            lane.high.detector = Detector::default();
        }
    }

    /// Process 48 or 96 interleaved frames. Input and error/clearing rules
    /// match [`Stream::process`]. Rejection leaves all history unchanged.
    /// Output retains floating-point headroom and can exceed ±1 FS. No limiter
    /// or physical protection is provided. Supply zeros to drain the FIR.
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
            for ((lane, &sample), out) in self.lanes.iter_mut().zip(src).zip(dst) {
                *out = lane.process(&self.taps, sample);
            }
        }
        Ok(frames)
    }
}
