//! Host-only inspection of one bounded span of the output PCM.

use std::f64::consts::TAU;
use std::fs::File;
use std::io::{self, BufWriter, Write};
use std::path::Path;

pub(crate) const WINDOW: usize = 1024;

#[derive(Clone, Copy, Debug)]
pub(crate) struct Peak {
    pub bin: usize,
    pub amplitude: f64,
}

pub(crate) fn bin_hz(bin: usize) -> f64 {
    bin as f64 * 48_000.0 / WINDOW as f64
}

// A direct DFT of a single short window keeps the reference formula visible.
// Omitting the missing terms is equivalent to appending zeros before windowing.
fn spectrum(wave: &[f64]) -> Vec<f64> {
    let roots: Vec<_> = (0..WINDOW)
        .map(|i| (TAU * i as f64 / WINDOW as f64).sin_cos())
        .collect();
    let windowed: Vec<_> = wave
        .iter()
        .zip(&roots)
        .map(|(sample, (_, cos))| sample * (1.0 - cos) * 0.5)
        .collect();
    let window_sum = WINDOW as f64 / 2.0; // Periodic Hann.
    (0..=WINDOW / 2)
        .map(|bin| {
            let (mut re, mut im) = (0.0, 0.0);
            for (n, sample) in windowed.iter().enumerate() {
                let (sin, cos) = roots[(bin * n) % WINDOW];
                re += sample * cos;
                im -= sample * sin;
            }
            let sides = if bin == 0 || bin == WINDOW / 2 {
                1.0
            } else {
                2.0
            };
            sides * re.hypot(im) / window_sum
        })
        .collect()
}

fn peak(bins: &[f64]) -> Peak {
    let mut result = Peak {
        bin: 0,
        amplitude: 0.0,
    };
    for (bin, &amplitude) in bins.iter().enumerate() {
        if amplitude > result.amplitude {
            result = Peak { bin, amplitude };
        }
    }
    result
}

pub(crate) fn inspect(
    dir: &Path,
    first_frame: u32,
    channels: u16,
    samples: &[i16],
) -> io::Result<Vec<Peak>> {
    let channels = usize::from(channels);
    if !matches!(channels, 1 | 2)
        || samples.is_empty()
        || samples.len() > WINDOW * channels
        || !samples.len().is_multiple_of(channels)
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "invalid inspection span",
        ));
    }
    let frames = samples.len() / channels;
    let waves: Vec<Vec<_>> = (0..channels)
        .map(|ch| {
            samples
                .chunks_exact(channels)
                .map(|frame| f64::from(frame[ch]) / 32768.0)
                .collect()
        })
        .collect();
    let spectra: Vec<_> = waves.iter().map(|wave| spectrum(wave)).collect();
    let peaks: Vec<_> = spectra.iter().map(|bins| peak(bins)).collect();

    let create = |name: &str| File::create_new(dir.join(name)).map(BufWriter::new);
    let mut waveform = create("waveform.csv")?;
    writeln!(waveform, "frame,channel,sample_i16,amplitude_fs")?;
    for (n, frame) in samples.chunks_exact(channels).enumerate() {
        let index = u64::from(first_frame) + n as u64;
        for (ch, sample) in frame.iter().enumerate() {
            writeln!(waveform, "{index},{ch},{sample},{}", waves[ch][n])?;
        }
    }
    waveform.flush()?;

    let mut spectrum = create("spectrum.csv")?;
    writeln!(spectrum, "bin,frequency_hz,channel,amplitude_fs")?;
    for bin in 0..=WINDOW / 2 {
        for (ch, bins) in spectra.iter().enumerate() {
            writeln!(spectrum, "{bin},{},{ch},{}", bin_hz(bin), bins[bin])?;
        }
    }
    spectrum.flush()?;

    let mut svg = create("inspection.svg")?;
    let height = 176 + channels * 440;
    let layout = if channels == 1 { "Mono" } else { "Stereo" };
    let unit = if frames == 1 { "frame" } else { "frames" };
    writeln!(
        svg,
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1200 {height}">
<title>AnovaHear signal inspection</title>
<style>
text {{ font: 15px "Segoe UI",sans-serif; fill: #465a70; font-variant-numeric: tabular-nums }}
.heading {{ font-size: 19px; font-weight: bold; fill: #10263d }}
.grid {{ stroke: #d8e1ea }}
</style>
<rect width="100%" height="100%" fill="white"/>
<text x="88" y="38" letter-spacing="2">ANOVAHEAR / OFFLINE LAB</text>
<text x="88" y="75" class="heading" style="font-size:31px">Signal inspection</text>
<text x="1112" y="47" text-anchor="end" class="heading">{layout} · 48 kHz · PCM16</text>
<text x="1112" y="74" text-anchor="end">{frames} {unit} · {:.3} ms</text>
<path class="grid" d="M48 100H1152"/>"##,
        frames as f64 / 48.0
    )?;
    for ch in 0..channels {
        let (name, color) = match (channels, ch) {
            (1, _) => ("Mono", "#00796d"),
            (_, 0) => ("Left", "#00796d"),
            _ => ("Right", "#ae4618"),
        };
        let y = 166 + ch * 440;
        plot(
            &mut svg,
            y,
            name,
            color,
            &waves[ch],
            Plot::Waveform(first_frame),
        )?;
        plot(
            &mut svg,
            y + 220,
            name,
            color,
            &spectra[ch],
            Plot::Spectrum(peaks[ch]),
        )?;
    }
    writeln!(
        svg,
        r#"<text x="88" y="{}">Periodic Hann · {WINDOW} frames · {} Hz/bin · Zero padding (frames) {} · Display floor −100 dBFS</text>
</svg>"#,
        height - 26,
        bin_hz(1),
        WINDOW - frames
    )?;
    svg.flush()?;
    Ok(peaks)
}

#[derive(Clone, Copy)]
enum Plot {
    Waveform(u32),
    Spectrum(Peak),
}

fn plot(
    svg: &mut impl Write,
    y: usize,
    name: &str,
    color: &str,
    values: &[f64],
    kind: Plot,
) -> io::Result<()> {
    let (title, note, ticks): (_, _, &[i32]) = match kind {
        Plot::Waveform(_) => ("Waveform (FS)", "Frame index".to_owned(), &[1, 0, -1]),
        Plot::Spectrum(p) => {
            let note = if p.amplitude == 0.0 {
                "No spectral energy".to_owned()
            } else {
                format!(
                    "Peak {:.3} Hz · {:.2} dBFS",
                    bin_hz(p.bin),
                    20.0 * p.amplitude.log10()
                )
            };
            ("Magnitude spectrum (dBFS)", note, &[0, -25, -50, -75, -100])
        }
    };
    writeln!(
        svg,
        r##"<g transform="translate(88 {y})">
<rect x="-16" y="-38" width="5" height="20" fill="{color}"/>
<text class="heading" y="-21">{name} · {title}</text>
<text text-anchor="end" x="1024" y="-21">{note}</text>
<rect width="1024" height="132" fill="#f7f9fb"/>"##
    )?;

    // Include positive headroom for one-sided magnitudes above full scale.
    let y_for = |v: f64| match kind {
        Plot::Waveform(_) => (1.0 - v) * 66.0,
        Plot::Spectrum(_) => (10.0 - v) * 1.2,
    };
    for &level in ticks {
        let y = y_for(f64::from(level));
        writeln!(
            svg,
            r#"<path class="grid" d="M0 {y}h1024"/><text text-anchor="end" x="-12" y="{y}" dy="5">{level}</text>"#
        )?;
    }
    let last = values.len() - 1;
    let x_for = |i: usize| i as f64 * 1024.0 / last.max(1) as f64;
    let divisions = last.min(4);
    for step in 0..=divisions {
        let i = (step * last).div_ceil(divisions.max(1));
        let x = x_for(i);
        let label = match kind {
            Plot::Waveform(start) => (u64::from(start) + i as u64).to_string(),
            Plot::Spectrum(_) => format!("{} kHz", bin_hz(i) / 1000.0),
        };
        writeln!(
            svg,
            r#"<path class="grid" d="M{x:.2} 0v132"/><text text-anchor="middle" x="{x:.2}" y="156">{label}</text>"#
        )?;
    }
    if last == 0 {
        writeln!(
            svg,
            r#"<circle r="4" fill="{color}" cy="{}"/>"#,
            y_for(values[0])
        )?;
    } else {
        write!(
            svg,
            r#"<polyline fill="none" stroke="{color}" stroke-width="1.6" stroke-linejoin="round" points=""#
        )?;
        for (i, &value) in values.iter().enumerate() {
            let level = match kind {
                Plot::Waveform(_) => value,
                Plot::Spectrum(_) => (20.0 * value.log10()).max(-100.0),
            };
            write!(svg, "{:.2},{:.2} ", x_for(i), y_for(level))?;
        }
        writeln!(svg, r#""/>"#)?;
    }
    writeln!(svg, "</g>")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_pcm16_tone_has_expected_peak_and_hann_neighbors() {
        let wave: Vec<_> = (0..WINDOW)
            .map(|n| (16384.0 * (TAU * n as f64 / 32.0).sin()).round() / 32768.0)
            .collect();
        let bins = spectrum(&wave);
        let p = peak(&bins);
        assert_eq!(p.bin, 32);
        assert_eq!(bin_hz(p.bin), 1500.0);
        assert!((p.amplitude - 0.5).abs() <= 0.00005);
        for bin in [31, 33] {
            assert!((bins[bin] - 0.25).abs() <= 0.00005);
        }
    }

    #[test]
    fn dc_and_nyquist_are_single_sided() {
        let constant = spectrum(&[0.5; WINDOW]);
        let alternating = spectrum(&[0.5, -0.5].repeat(WINDOW / 2));
        assert!((constant[0] - 0.5).abs() < 1e-12);
        assert!((alternating[WINDOW / 2] - 0.5).abs() < 1e-12);
    }

    #[test]
    fn short_spans_keep_fixed_window_and_first_bin_wins_ties() {
        let mut impulse = [0.0; WINDOW];
        impulse[WINDOW / 2] = -1.0;
        let short = spectrum(&impulse[..=WINDOW / 2]);
        assert_eq!(short, spectrum(&impulse));
        assert!((short[1] - 4.0 / WINDOW as f64).abs() < 1e-12);
        let first = spectrum(&[1.0]);
        assert!(first.iter().all(|&v| v == 0.0));
        assert_eq!(peak(&first).bin, 0);
        assert_eq!(peak(&[0.0, 0.5, 0.5]).bin, 1);
    }

    #[test]
    fn isolated_stereo_impulse_leaves_other_channel_silent() {
        let dir = tempfile::tempdir().unwrap();
        let mut samples = [0; 2 * WINDOW];
        samples[WINDOW + 1] = i16::MIN;
        let peaks = inspect(dir.path(), 42, 2, &samples).unwrap();
        assert_eq!(peaks.len(), 2);
        assert_eq!(peaks[0].amplitude, 0.0);
        assert!((peaks[1].amplitude - 4.0 / WINDOW as f64).abs() < 1e-12);
    }
}
