//! Offline broadband noise suppression. No device, model loader or audio queue.

use crate::{Error, Stream};

/// Analysis and gain update interval at 48 kHz. Both legal calls contain whole hops.
pub const ENHANCEMENT_HOP_FRAMES: usize = 48;
/// Fixed synthetic noise reference in units of full scale.
pub const NOISE_RMS_FS: f32 = 1.0 / 64.0;
const NOISE_ENERGY: f32 = NOISE_RMS_FS * NOISE_RMS_FS * ENHANCEMENT_HOP_FRAMES as f32;

/// Optional regression table for one hop. Construct once outside processing.
#[derive(Clone, Copy)]
pub struct GainModel {
    weights: [u8; 16],
}

impl GainModel {
    /// Four version bytes and a row-major 4 × 4 matrix of unsigned gains.
    pub const BYTE_LEN: usize = 20;

    /// Copy an AHM1 table. Each coefficient must encode a gain of at least 1/4
    /// in units of 1/255. Return None for any other version, length or range.
    pub fn from_bytes(bytes: &[u8]) -> Option<Self> {
        let weights: [u8; 16] = bytes.strip_prefix(b"AHM1")?.try_into().ok()?;
        weights.iter().all(|&w| w >= 64).then_some(Self { weights })
    }

    fn estimate(&self, energy: f32, differences: f32) -> f32 {
        // Cross-multiply the feature thresholds. Silence occupies cell (0, 0).
        if energy == 0.0 {
            return f32::from(self.weights[0]) / 255.0;
        }
        let bin = |x: f32, edges: [f32; 3]| edges.partition_point(|&edge| edge <= x);
        let row = bin(
            energy,
            [NOISE_ENERGY, 2.0 * NOISE_ENERGY, 8.0 * NOISE_ENERGY],
        );
        let col = bin(differences, [0.125 * energy, 0.75 * energy, 1.5 * energy]);
        f32::from(self.weights[4 * row + col]) / 255.0
    }
}

#[derive(Clone, Copy)]
struct Lane {
    baseline: f32,
    learned: f32,
}

impl Lane {
    const INITIAL: Self = Self {
        baseline: 1.0,
        learned: 1.0,
    };

    fn ramp(&mut self, energy: f32, model: Option<(&GainModel, f32)>) -> (f32, f32) {
        // Always advance the baseline so removing the table costs no replay or warmup.
        let estimate = (1.0 - NOISE_ENERGY / energy.max(NOISE_ENERGY)).max(0.25);
        let start = self.baseline;
        self.baseline = (start + estimate) * 0.5;
        if let Some((table, differences)) = model {
            let start = self.learned;
            self.learned = (start + table.estimate(energy, differences)) * 0.5;
            (start, self.learned)
        } else {
            (start, self.baseline)
        }
    }
}

/// Per-channel suppression with an optional, removable gain estimator.
/// For unprocessed reference audio use [`Stream`].
pub struct Enhancer {
    format: Stream,
    model: Option<GainModel>,
    lanes: [Lane; 2],
}

impl core::fmt::Debug for Enhancer {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Enhancer")
            .field("channels", &self.format.channels)
            .field("model_active", &self.model_active())
            .finish_non_exhaustive()
    }
}

impl Enhancer {
    /// Create an independent 48 kHz mono or stereo stream. None selects the baseline.
    pub fn new(sample_rate: u32, channels: u32, model: Option<GainModel>) -> Result<Self, Error> {
        Ok(Self {
            format: Stream::new(sample_rate, channels)?,
            model,
            lanes: [Lane::INITIAL; 2],
        })
    }

    /// Restore unity initial gains without changing the selected estimator.
    pub fn reset(&mut self) {
        self.lanes = [Lane::INITIAL; 2];
    }

    pub fn model_active(&self) -> bool {
        self.model.is_some()
    }

    /// Switch to the continuous baseline on the next call. This offline
    /// comparison can step in gain at the switch. Recreate to enable a model.
    pub fn disable_model(&mut self) {
        self.model = None;
    }

    /// Process complete 48-frame hops in a 48- or 96-frame interleaved block.
    /// Each estimate uses the entire current hop. Output has zero sample shift
    /// and no tail. Rejection follows [`Stream::process`] and preserves all state.
    pub fn process(
        &mut self,
        frames: u32,
        input: &[f32],
        output: &mut [f32],
    ) -> Result<u32, Error> {
        self.format.check_pcm(frames, input, output)?;
        let channels = self.format.channels as usize;
        let hop = ENHANCEMENT_HOP_FRAMES * channels;
        for (src, dst) in input.chunks_exact(hop).zip(output.chunks_exact_mut(hop)) {
            for (ch, lane) in self.lanes[..channels].iter_mut().enumerate() {
                let samples = src[ch..].iter().step_by(channels).copied();
                let energy = samples.clone().map(|x| x * x).sum();
                let model = self.model.as_ref().map(|table| {
                    let differences = samples
                        .clone()
                        .zip(samples.clone().skip(1))
                        .map(|(x, y)| (x - y) * (x - y))
                        .sum();
                    (table, differences)
                });
                let (start, end) = lane.ramp(energy, model);
                for (i, x) in samples.enumerate() {
                    let t = (i + 1) as f32 / ENHANCEMENT_HOP_FRAMES as f32;
                    dst[i * channels + ch] = x * (start + (end - start) * t);
                }
            }
        }
        Ok(frames)
    }
}
