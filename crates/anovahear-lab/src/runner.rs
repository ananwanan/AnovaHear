//! Offline file adapter for fixed-block reference and multiband processing.

use crate::{inspect, wav};
use anovahear_core::{Channel, DELAY_FRAMES, MAX_SAMPLES, Multiband, Stream, Wdrc};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::fmt::Write as _;
use std::fs::{self, File};
use std::io::{self, BufReader, BufWriter, Read, Write};
use std::path::Path;

pub(crate) struct Settings {
    pub source: &'static str,
    pub mode: Mode,
    pub block_frames: u32,
    pub start_frame: u32,
}

#[derive(Clone, Copy)]
pub(crate) enum Mode {
    Bypass,
    Unity(u32),
    Wdrc(u32),
}

impl Mode {
    fn name(self) -> &'static str {
        match self {
            Self::Bypass => "Bypass",
            Self::Unity(_) => "Unity",
            Self::Wdrc(_) => "WDRC",
        }
    }

    fn candidate(self) -> Option<(Channel, u32)> {
        match self {
            Self::Bypass => None,
            Self::Unity(hz) => Some((Channel::UNITY, hz)),
            Self::Wdrc(hz) => Some((Channel::SYNTHETIC, hz)),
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
    settings: &Settings,
    mut bank: Option<Multiband>,
) -> io::Result<Capture> {
    let channels = usize::from(format.channels);
    let block = settings.block_frames;
    let block_samples = block as usize * channels;
    let mut bypass = Stream::new(48_000, u32::from(format.channels))
        .map_err(|_| io::Error::other("core rejected WAV format"))?;
    let delay = if bank.is_some() {
        DELAY_FRAMES as u32
    } else {
        0
    };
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
        let written = match bank.as_mut() {
            Some(stream) => stream.process(block, src, dst),
            None => bypass.process(block, src, dst),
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
            if bank.is_none() && decoded[i].to_bits() != value.to_bits() {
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
    let mut pcm_sha256 = String::with_capacity(64);
    for byte in digest.finalize() {
        write!(pcm_sha256, "{byte:02x}").expect("writing to a String is infallible");
    }
    Ok(Capture {
        pcm_sha256,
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

pub(crate) fn run(input: &Path, dir: &Path, settings: Settings) -> io::Result<()> {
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
    let candidate = settings.mode.candidate();
    let bank = candidate
        .map(|(channel, hz)| {
            let channels = [channel; 2];
            Multiband::new(48_000, &channels[..usize::from(format.channels)], hz as f32)
                .map_err(|_| crate::invalid("invalid filter bank configuration"))
        })
        .transpose()?;

    // Reserve a new directory only after validating the complete container.
    // Never reuse a result directory or mix data from different runs.
    fs::create_dir(dir)?;
    let capture = process(
        &mut reader,
        &mut BufWriter::new(File::create_new(dir.join(format!("{mode}.wav")))?),
        format,
        &settings,
        bank,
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
    let mut processing = json!({
        "mode": mode, "block_frames": settings.block_frames, "blocks": blocks,
        "padding_frames": extension,
    });
    if let Some((channel, hz)) = candidate {
        processing["padding_frames"] = json!(extension - DELAY_FRAMES as u32);
        processing["flush_frames"] = json!(DELAY_FRAMES);
        processing["trimmed_delay_frames"] = json!(DELAY_FRAMES);
        processing["saturated_samples"] = json!(capture.saturated_samples);
        processing["crossover_hz"] = json!(hz);
        processing["bands"] = json!({
            "low": band_settings(channel.low), "high": band_settings(channel.high),
        });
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
    let _ = writeln!(
        report,
        "{label} complete: {} frames, {} channel(s), {blocks} blocks. See inspection.svg and manifest.json.",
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
            None,
        );
        assert_eq!(error.err().unwrap().kind(), io::ErrorKind::UnexpectedEof);
        assert_eq!(output.len(), 44 + 48 * 4);
        let mut short = [0; 44 + 48 * 4];
        let error = process(&mut &pcm[..], &mut &mut short[..], format, &settings, None);
        assert_eq!(error.err().unwrap().kind(), io::ErrorKind::WriteZero);
    }
}
