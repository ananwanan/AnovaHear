//! Offline file adapter for fixed-block reference and candidate processing.

use crate::{inspect, wav};
use anovahear_core::{
    Channel, DELAY_FRAMES, ENHANCEMENT_HOP_FRAMES, Enhancer, FrequencyCompression, GainModel,
    MAX_SAMPLES, Multiband, NFC_DELAY_FRAMES, NFC_HOP_FRAMES, NFC_WINDOW_FRAMES, NOISE_RMS_FS,
    Stream, Wdrc,
};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::fmt::Write as _;
use std::fs::{self, File};
use std::io::{self, BufReader, BufWriter, Read, Write};
use std::path::Path;

pub(crate) struct Settings<'a> {
    pub source: &'static str,
    pub mode: Mode<'a>,
    pub block_frames: u32,
    pub start_frame: u32,
}

#[derive(Clone, Copy)]
pub(crate) enum Mode<'a> {
    Bypass,
    Unity(u32),
    Wdrc(u32),
    Nfc { transition_hz: u32, ratio: f32 },
    Denoise,
    Model(Option<&'a Path>),
}

// Large streams are allocated once on the host, before processing any blocks.
enum Processor {
    Bypass(Stream),
    Bank(Box<Multiband>),
    Nfc(Box<FrequencyCompression>),
    Enhance(Enhancer),
}

fn finish_hash(digest: Sha256) -> String {
    let mut hash = String::with_capacity(64);
    for byte in digest.finalize() {
        write!(hash, "{byte:02x}").expect("writing to a String is infallible");
    }
    hash
}

// Only a validated table and its fingerprint survive preparation. Do not
// copy paths, file contents or OS diagnostics into public-facing messages.
fn load_model(path: Option<&Path>) -> Result<(GainModel, String), &'static str> {
    let path = path.ok_or("not_provided")?;
    if !path.is_file() {
        return Err("unavailable");
    }
    let file = File::open(path).map_err(|_| "unavailable")?;
    // Permit one extra byte to detect trailing data, even if the file grows.
    let mut bytes = Vec::with_capacity(GainModel::BYTE_LEN + 1);
    file.take((GainModel::BYTE_LEN + 1) as u64)
        .read_to_end(&mut bytes)
        .map_err(|_| "unavailable")?;
    let model = GainModel::from_bytes(&bytes).ok_or("invalid")?;
    Ok((model, finish_hash(Sha256::new().chain_update(bytes))))
}

impl Mode<'_> {
    fn name(self) -> &'static str {
        match self {
            Self::Bypass => "Bypass",
            Self::Unity(_) => "Unity",
            Self::Wdrc(_) => "WDRC",
            Self::Nfc { .. } => "NFC",
            Self::Denoise => "Denoise",
            Self::Model(_) => "Model",
        }
    }

    fn delay_frames(self) -> u32 {
        match self {
            Self::Bypass | Self::Denoise | Self::Model(_) => 0,
            Self::Unity(_) | Self::Wdrc(_) => DELAY_FRAMES as u32,
            Self::Nfc { .. } => NFC_DELAY_FRAMES as u32,
        }
    }

    fn prepare(self, channels: u16) -> io::Result<(Processor, serde_json::Value)> {
        match self {
            Self::Bypass => {
                let stream = Stream::new(48_000, u32::from(channels))
                    .map_err(|_| io::Error::other("core rejected WAV format"))?;
                Ok((Processor::Bypass(stream), json!({})))
            }
            Self::Unity(hz) | Self::Wdrc(hz) => {
                let channel = if matches!(self, Self::Unity(_)) {
                    Channel::UNITY
                } else {
                    Channel::SYNTHETIC
                };
                let bank =
                    Multiband::new(48_000, &[channel; 2][..usize::from(channels)], hz as f32)
                        .map_err(|_| crate::invalid("invalid filter bank configuration"))?;
                let parameters = json!({
                    "crossover_hz": hz,
                    "bands": {
                        "low": band_settings(channel.low), "high": band_settings(channel.high),
                    },
                });
                Ok((Processor::Bank(Box::new(bank)), parameters))
            }
            Self::Nfc {
                transition_hz,
                ratio,
            } => {
                let stream = FrequencyCompression::new(
                    48_000,
                    u32::from(channels),
                    transition_hz as f32,
                    ratio,
                )
                .map_err(|_| crate::invalid("invalid frequency compression configuration"))?;
                let parameters = json!({
                    "transition_hz": transition_hz, "ratio": ratio,
                    "mapping_above_transition": "T * (f / T)^(1 / ratio)",
                    "window": "periodic-hann",
                    "window_frames": NFC_WINDOW_FRAMES, "hop_frames": NFC_HOP_FRAMES,
                });
                Ok((Processor::Nfc(Box::new(stream)), parameters))
            }
            Self::Denoise | Self::Model(_) => {
                let (model, hash, reason) = match self {
                    Self::Model(path) => match load_model(path) {
                        Ok((table, hash)) => (Some(table), Some(hash), None),
                        Err(reason) => (None, None, Some(reason)),
                    },
                    _ => (None, None, None),
                };
                let effective = if model.is_some() { "model" } else { "denoise" };
                let stream = Enhancer::new(48_000, u32::from(channels), model)
                    .map_err(|_| io::Error::other("core rejected WAV format"))?;
                let parameters = json!({
                    "effective_mode": effective, "fallback_reason": reason,
                    "model_sha256": hash, "hop_frames": ENHANCEMENT_HOP_FRAMES,
                    "noise_rms_fs": NOISE_RMS_FS,
                });
                Ok((Processor::Enhance(stream), parameters))
            }
        }
    }
}

pub(crate) fn tone(path: &Path) -> io::Result<()> {
    // One period of round(16384 * sin(2*pi*n/32)) at 48 kHz. Integer
    // constants make the fixture independent of the host math library.
    const PERIOD: [i16; 32] = [
        0, 3196, 6270, 9102, 11585, 13623, 15137, 16069, 16384, 16069, 15137, 13623, 11585, 9102,
        6270, 3196, 0, -3196, -6270, -9102, -11585, -13623, -15137, -16069, -16384, -16069, -15137,
        -13623, -11585, -9102, -6270, -3196,
    ];
    let format = wav::Format {
        channels: 1,
        frames: 2065,
    };
    let mut file = BufWriter::new(File::create_new(path)?);
    wav::write_header(&mut file, format)?;
    for sample in PERIOD.iter().cycle().take(format.frames as usize) {
        file.write_all(&sample.to_le_bytes())?;
    }
    file.flush()
}

struct Capture {
    pcm_sha256: String,
    samples: Vec<i16>,
    blocks: u32,
    saturated_samples: u32,
}

fn process(
    input: &mut impl Read,
    output: &mut impl Write,
    format: wav::Format,
    settings: &Settings<'_>,
    mut processor: Processor,
) -> io::Result<Capture> {
    let channels = usize::from(format.channels);
    let block = settings.block_frames;
    let block_samples = block as usize * channels;
    let delay = settings.mode.delay_frames();
    let mut digest = Sha256::new();
    let mut samples = Vec::with_capacity(inspect::WINDOW * channels);
    let mut bytes = [0u8; MAX_SAMPLES * 2];
    let mut decoded = [0f32; MAX_SAMPLES];
    let mut processed = [0f32; MAX_SAMPLES];

    wav::write_header(output, format)?;
    // PCM16 RIFF has fewer than 2^31 samples, leaving room in u32 for
    // the flush and a final partial block. Only hash actual input bytes.
    let mut blocks = 0;
    let mut saturated_samples = 0;
    while blocks * block < format.frames + delay {
        let position = blocks * block;
        let count = block.min(format.frames.saturating_sub(position)) as usize * channels;
        let payload = &mut bytes[..count * 2];
        input.read_exact(payload)?;
        digest.update(&*payload);
        let (pairs, _) = payload.as_chunks_mut::<2>();
        for (sample, &pair) in decoded.iter_mut().zip(pairs.iter()) {
            *sample = f32::from(i16::from_le_bytes(pair)) / 32768.0;
        }
        decoded[count..block_samples].fill(0.0);
        let src = &decoded[..block_samples];
        let dst = &mut processed[..block_samples];
        let written = match &mut processor {
            Processor::Bypass(stream) => stream.process(block, src, dst),
            Processor::Bank(stream) => stream.process(block, src, dst),
            Processor::Nfc(stream) => stream.process(block, src, dst),
            Processor::Enhance(stream) => stream.process(block, src, dst),
        }
        .map_err(|_| io::Error::other("core processing failed"))?;
        if written != block {
            return Err(io::Error::other("incomplete core block"));
        }
        blocks += 1;

        // Keep the output interval [delay, delay + input frames). Inspection
        // indices refer to this aligned file, even across a flush-only call.
        let trim = delay.saturating_sub(position).min(block);
        let first = position.saturating_sub(delay);
        let frames = (block - trim).min(format.frames - first);
        let skip = settings.start_frame.saturating_sub(first).min(frames) as usize * channels;
        let payload = &mut bytes[..frames as usize * channels * 2];
        let (pairs, _) = payload.as_chunks_mut::<2>();
        for (i, pair) in pairs.iter_mut().enumerate() {
            let value = processed[trim as usize * channels + i];
            // PCM16 divided by 2^15 is exactly representable as f32.
            if matches!(processor, Processor::Bypass(_)) && decoded[i].to_bits() != value.to_bits()
            {
                return Err(io::Error::other("bypass changed a sample"));
            }
            if !value.is_finite() {
                return Err(io::Error::other("non-finite core output"));
            }
            let rounded = (value * 32768.0).round();
            // The float-to-integer cast saturates at the PCM16 bounds.
            let sample = rounded as i16;
            saturated_samples += u32::from(f32::from(sample) != rounded);
            *pair = sample.to_le_bytes();
            if i >= skip && samples.len() < inspect::WINDOW * channels {
                samples.push(sample);
            }
        }
        output.write_all(payload)?;
    }
    output.flush()?;
    Ok(Capture {
        pcm_sha256: finish_hash(digest),
        samples,
        blocks,
        saturated_samples,
    })
}

fn band_settings(band: Wdrc) -> serde_json::Value {
    json!({
        "threshold_dbfs": band.threshold_dbfs, "ratio": band.ratio,
        "gain_db": band.gain_db, "attack_ms": band.attack_ms, "release_ms": band.release_ms,
    })
}

pub(crate) fn run(input: &Path, dir: &Path, settings: Settings<'_>) -> io::Result<()> {
    if !input.metadata()?.is_file() {
        return Err(crate::invalid("expected a regular WAV file"));
    }
    let mut reader = BufReader::new(File::open(input)?);
    let format = wav::read_header(&mut reader)?;
    if settings.start_frame >= format.frames {
        return Err(crate::invalid("inspection start is outside the input"));
    }
    let label = settings.mode.name();
    let mode = label.to_ascii_lowercase();
    let (processor, mut processing) = settings.mode.prepare(format.channels)?;

    // Reserve a new directory only after validating the complete container.
    // Never reuse a result directory or mix data from different runs.
    fs::create_dir(dir)?;
    let capture = process(
        &mut reader,
        &mut BufWriter::new(File::create_new(dir.join(format!("{mode}.wav")))?),
        format,
        &settings,
        processor,
    )?;
    let peaks = inspect::inspect(dir, settings.start_frame, format.channels, &capture.samples)?;
    let peaks: Vec<_> = peaks
        .iter()
        .enumerate()
        .map(|(channel, peak)| {
            json!({
                "channel": channel, "bin": peak.bin,
                "frequency_hz": inspect::bin_hz(peak.bin), "amplitude_fs": peak.amplitude,
            })
        })
        .collect();
    let frames = capture.samples.len() / usize::from(format.channels);
    let blocks = capture.blocks;
    let extension = blocks * settings.block_frames - format.frames;
    let delay = settings.mode.delay_frames();
    processing["mode"] = json!(mode);
    processing["block_frames"] = json!(settings.block_frames);
    processing["blocks"] = json!(blocks);
    processing["padding_frames"] = json!(extension - delay);
    if !matches!(settings.mode, Mode::Bypass) {
        processing["flush_frames"] = json!(delay);
        processing["trimmed_delay_frames"] = json!(delay);
        processing["saturated_samples"] = json!(capture.saturated_samples);
    }
    let manifest = json!({
        "schema_version": 1,
        "lab_version": env!("CARGO_PKG_VERSION"),
        "input": { "source": settings.source, "pcm_sha256": capture.pcm_sha256 },
        "format": {
            "encoding": "pcm_s16le", "sample_rate_hz": 48_000, "bits_per_sample": 16,
            "channels": format.channels, "frames": format.frames,
            "layout": if format.channels == 1 { "mono" } else { "interleaved-left-right" },
        },
        "processing": processing,
        "inspection": {
            "start_frame": settings.start_frame, "frames": frames,
            "window": "periodic-hann", "dft_size": inspect::WINDOW,
            "padding_frames": inspect::WINDOW - frames, "bin_width_hz": inspect::bin_hz(1),
            "peaks": peaks,
        },
    });

    // Write the manifest last. A run without a valid manifest is incomplete.
    let mut file = File::create_new(dir.join("manifest.json"))?;
    writeln!(file, "{manifest:#}")?;
    file.flush()?;
    // A closed diagnostic pipe cannot invalidate the completed artifacts.
    let mut report = io::stdout().lock();
    let completed = if let Some(reason) = processing["fallback_reason"].as_str() {
        let _ = writeln!(report, "Using denoise fallback ({reason}).");
        "Denoise"
    } else {
        label
    };
    let _ = writeln!(
        report,
        "{completed} complete: {} frames, {} channel(s), {blocks} blocks. See inspection.svg and manifest.json.",
        format.frames, format.channels
    );
    if capture.saturated_samples > 0 {
        let _ = writeln!(
            report,
            "PCM16 conversion saturated {} sample(s).",
            capture.saturated_samples
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn truncated_second_block_and_short_output_fail() {
        // Simulate truncation after the container check and a full disk.
        let format = wav::Format {
            channels: 2,
            frames: 49,
        };
        let settings = Settings {
            source: "generated",
            mode: Mode::Bypass,
            block_frames: 48,
            start_frame: 0,
        };
        let pcm = [0; 49 * 4];
        let mut output = Vec::new();
        let error = process(
            &mut &pcm[..pcm.len() - 1],
            &mut output,
            format,
            &settings,
            settings.mode.prepare(format.channels).unwrap().0,
        );
        assert_eq!(error.err().unwrap().kind(), io::ErrorKind::UnexpectedEof);
        assert_eq!(output.len(), 44 + 48 * 4);
        let mut short = [0; 44 + 48 * 4];
        let error = process(
            &mut &pcm[..],
            &mut &mut short[..],
            format,
            &settings,
            settings.mode.prepare(format.channels).unwrap().0,
        );
        assert_eq!(error.err().unwrap().kind(), io::ErrorKind::WriteZero);
    }
}
