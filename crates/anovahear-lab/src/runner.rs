//! File adapter for the unmodified, fixed-block reference processor.

use crate::{inspect, wav};
use anovahear_core::{MAX_SAMPLES, Stream};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::fmt::Write as _;
use std::fs::{self, File};
use std::io::{self, BufReader, BufWriter, Read, Write};
use std::path::Path;

pub(crate) struct Settings {
    pub source: &'static str,
    pub block_frames: u32,
    pub start_frame: u32,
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
}

fn bypass(
    input: &mut impl Read,
    output: &mut impl Write,
    format: wav::Format,
    settings: &Settings,
) -> io::Result<Capture> {
    let channels = usize::from(format.channels);
    let block = settings.block_frames;
    let block_samples = block as usize * channels;
    let mut stream = Stream::new(48_000, u32::from(format.channels))
        .map_err(|_| io::Error::other("core rejected WAV format"))?;
    let mut digest = Sha256::new();
    let mut samples = Vec::with_capacity(inspect::WINDOW * channels);
    let mut bytes = [0u8; MAX_SAMPLES * 2];
    let mut decoded = [0f32; MAX_SAMPLES];
    let mut processed = [0f32; MAX_SAMPLES];

    wav::write_header(output, format)?;
    let mut position = 0;
    while position < format.frames {
        let frames = block.min(format.frames - position);
        let count = frames as usize * channels;
        let payload = &mut bytes[..count * 2];
        input.read_exact(payload)?;
        digest.update(&*payload);
        let (pairs, _) = payload.as_chunks_mut::<2>();
        for (sample, &pair) in decoded.iter_mut().zip(pairs.iter()) {
            *sample = f32::from(i16::from_le_bytes(pair)) / 32768.0;
        }
        // The final call still has the core's full span. Never emit, hash
        // or analyze the zero extension, even for a one-frame input.
        decoded[count..block_samples].fill(0.0);
        let written = stream
            .process(
                block,
                &decoded[..block_samples],
                &mut processed[..block_samples],
            )
            .map_err(|_| io::Error::other("bypass processing failed"))?;
        if written != block {
            return Err(io::Error::other("incomplete bypass block"));
        }

        let skip = settings.start_frame.saturating_sub(position).min(frames) as usize * channels;
        for (i, pair) in pairs.iter_mut().enumerate() {
            // PCM16 divided by 2^15 is exactly representable as f32.
            if decoded[i].to_bits() != processed[i].to_bits() {
                return Err(io::Error::other("bypass changed a sample"));
            }
            let sample = (processed[i] * 32768.0) as i16;
            *pair = sample.to_le_bytes();
            if i >= skip && samples.len() < inspect::WINDOW * channels {
                samples.push(sample);
            }
        }
        output.write_all(payload)?;
        position += frames;
    }
    output.flush()?;
    let mut pcm_sha256 = String::with_capacity(64);
    for byte in digest.finalize() {
        write!(pcm_sha256, "{byte:02x}").expect("writing to a String is infallible");
    }
    Ok(Capture {
        pcm_sha256,
        samples,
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

    // Reserve a new directory only after validating the complete container.
    // Never reuse a result directory or mix data from different runs.
    fs::create_dir(dir)?;
    let capture = bypass(
        &mut reader,
        &mut BufWriter::new(File::create_new(dir.join("bypass.wav"))?),
        format,
        &settings,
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
    let blocks = format.frames.div_ceil(settings.block_frames);
    let manifest = json!({
        "schema_version": 1,
        "lab_version": env!("CARGO_PKG_VERSION"),
        "input": { "source": settings.source, "pcm_sha256": capture.pcm_sha256 },
        "format": {
            "encoding": "pcm_s16le", "sample_rate_hz": 48_000, "bits_per_sample": 16,
            "channels": format.channels, "frames": format.frames,
            "layout": if format.channels == 1 { "mono" } else { "interleaved-left-right" },
        },
        "processing": {
            "mode": "bypass", "block_frames": settings.block_frames, "blocks": blocks,
            "padding_frames": blocks * settings.block_frames - format.frames,
        },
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
    let _ = writeln!(
        io::stdout().lock(),
        "Bypass complete: {} frames, {} channel(s), {blocks} blocks. See inspection.svg and manifest.json.",
        format.frames,
        format.channels
    );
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
            block_frames: 48,
            start_frame: 0,
        };
        let pcm = [0; 49 * 4];
        let mut output = Vec::new();
        let error = bypass(&mut &pcm[..pcm.len() - 1], &mut output, format, &settings);
        assert_eq!(error.err().unwrap().kind(), io::ErrorKind::UnexpectedEof);
        assert_eq!(output.len(), 44 + 48 * 4);
        let mut short = [0; 44 + 48 * 4];
        let error = bypass(&mut &pcm[..], &mut &mut short[..], format, &settings);
        assert_eq!(error.err().unwrap().kind(), io::ErrorKind::WriteZero);
    }
}
