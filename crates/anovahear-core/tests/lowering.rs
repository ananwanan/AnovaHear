//! M4 numerical protocol. Analyze raw floating-point output independently of the FFT.

#![forbid(unsafe_code)]

use anovahear_core::{FrequencyCompression, NFC_DELAY_FRAMES, Stream};
use std::f64::consts::TAU;
use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::Path;

const RATE: f64 = 48_000.0;
const DELAY: usize = 512;
const WINDOW: usize = 1024;
const BIN: f64 = RATE / WINDOW as f64;
const TONE: usize = 4800;

fn capture(id: &str, mode: &str, data: &[f32]) {
    if let Some(dir) = std::env::var_os("M4_CAPTURE_DIR") {
        let path = Path::new(&dir).join(format!("{id}-{mode}.f32le"));
        let mut file = BufWriter::new(File::create_new(path).unwrap());
        for x in data {
            file.write_all(&x.to_le_bytes()).unwrap();
        }
        file.flush().unwrap();
    }
}

fn render(id: &str, input: &[f32], transition: f32, ratio: f32) -> Vec<f32> {
    let mut pcm = input.to_vec();
    pcm.resize((input.len() + 2 * DELAY).next_multiple_of(96), 0.0);
    let mut baseline = Stream::new(48_000, 1).unwrap();
    let mut candidate = FrequencyCompression::new(48_000, 1, transition, ratio).unwrap();
    let mut first = Vec::<f32>::new();
    for block in [48, 96, 48] {
        baseline.reset();
        candidate.reset();
        let mut output = vec![f32::NAN; pcm.len()];
        for (src, dst) in pcm.chunks_exact(block).zip(output.chunks_exact_mut(block)) {
            let n = block as u32;
            assert_eq!(baseline.process(n, src, dst), Ok(n));
            assert!(
                src.iter()
                    .zip(&*dst)
                    .all(|(a, b)| a.to_bits() == b.to_bits())
            );
            dst.fill(f32::NAN);
            assert_eq!(candidate.process(n, src, dst), Ok(n));
            assert!(dst.iter().all(|x| x.is_finite()));
        }
        if first.is_empty() {
            first = output;
        } else {
            for (i, (a, b)) in first.iter().zip(output).enumerate() {
                assert_eq!(a.to_bits(), b.to_bits(), "{id}, block {block}, frame {i}");
            }
        }
    }
    capture(id, "bypass", &pcm);
    capture(id, "nfc", &first);
    first
}

fn tone(hz: f64) -> Vec<f32> {
    (0..TONE)
        .map(|n| (0.5 * (TAU * hz * n as f64 / RATE).sin()) as f32)
        .collect()
}

fn maximum(x: &[f32]) -> (usize, f32) {
    let (i, value) = x
        .iter()
        .enumerate()
        .max_by(|a, b| a.1.abs().total_cmp(&b.1.abs()))
        .unwrap();
    (i, value.abs())
}

fn rms(x: &[f32]) -> f64 {
    (x.iter().map(|&v| f64::from(v).powi(2)).sum::<f64>() / x.len() as f64).sqrt()
}

#[test]
fn pulse_delay_and_impulse_spread() {
    assert_eq!(NFC_DELAY_FRAMES, DELAY);
    let pulse: Vec<_> = (0..2048)
        .map(|i| (-0.5 * ((f64::from(i) - 1024.0) / 24.0).powi(2)).exp() as f32)
        .collect();
    let y = render("pulse", &pulse, 3000.0, 2.0);
    let lag = maximum(&y).0 - maximum(&pulse).0;
    println!("pulse lag={lag} frames");
    assert_eq!(lag, DELAY);
    for edge in [47, 48, 95, 96, 127, 128] {
        let mut input = [0.0; 960];
        let at = 768 + edge; // 768 is a multiple of both call sizes and the hop.
        input[at] = 1.0;
        let y = render(&format!("impulse-{at}"), &input, 3000.0, 2.0);
        let (i, peak) = maximum(&y);
        let before = maximum(&y[..at + DELAY]).1;
        let after = maximum(&y[at + DELAY + 1..]).1;
        println!(
            "impulse at={at} lag={} peak={peak:.7} pre={before:.7} post={after:.7} FS",
            i - at
        );
        assert!(peak > 0.0 && y[..at].iter().all(|&v| v == 0.0));
        assert!(y[at + 2 * DELAY..].iter().all(|&v| v == 0.0));
    }
}

#[test]
fn lower_band_and_seams() {
    for hz in [1500.0, 2718.75, 2906.25] {
        let x = tone(hz);
        let y = render(&format!("low-{hz}"), &x, 3000.0, 2.0);
        let error = |i: usize| y[i + DELAY] - x[i];
        let mut worst = 0.0_f32;
        let mut seam = 0.0_f32;
        for i in DELAY..TONE - DELAY {
            worst = worst.max(error(i).abs());
            // Test both the input and the causal output block grids.
            if i > DELAY
                && (i.is_multiple_of(48) || (i + DELAY).is_multiple_of(48) || i.is_multiple_of(128))
            {
                seam = seam.max((error(i) - error(i - 1)).abs());
            }
        }
        println!("low={hz} Hz max={worst:.6e} seam_delta={seam:.6e} FS");
        assert!(worst <= 1e-5);
    }
}

// Binary64 direct DFT with a different window length from the processor.
fn spectrum(x: &[f32], center: usize) -> Vec<f64> {
    let roots: Vec<_> = (0..WINDOW)
        .map(|k| (TAU * k as f64 / WINDOW as f64).sin_cos())
        .collect();
    let frame = &x[center - WINDOW / 2..center + WINDOW / 2];
    let windowed: Vec<_> = frame
        .iter()
        .zip(&roots)
        .map(|(&x, &(_, c))| f64::from(x) * (1.0 - c) * 0.5)
        .collect();
    (0..=WINDOW / 2)
        .map(|k| {
            let (mut re, mut im) = (0.0, 0.0);
            for (n, sample) in windowed.iter().enumerate() {
                let (s, c) = roots[k * n % WINDOW];
                re += sample * c;
                im -= sample * s;
            }
            let scale = if k == 0 || k == WINDOW / 2 { 2.0 } else { 4.0 };
            re.hypot(im) * scale / WINDOW as f64
        })
        .collect()
}

fn peak(bins: &[f64]) -> (f64, f64) {
    let (k, &value) = bins
        .iter()
        .enumerate()
        .max_by(|a, b| a.1.total_cmp(b.1))
        .unwrap();
    (k as f64 * BIN, value)
}

fn target(hz: f64, t: f64, r: f64) -> f64 {
    if hz <= t {
        hz
    } else {
        t * (hz / t).powf(1.0 / r)
    }
}

#[test]
fn tone_mapping_and_original_suppression() {
    for (hz, t, r) in [
        (6000.0, 3000.0, 2.0),
        (12000.0, 3000.0, 2.0),
        (18000.0, 3000.0, 2.0),
        (12000.0, 6000.0, 2.0),
        (12000.0, 3000.0, 3.0),
    ] {
        let x = tone(hz);
        let y = render(&format!("tone-{hz}-{t}-{r}"), &x, t as f32, r as f32);
        let (source, level) = peak(&spectrum(&x, TONE / 2));
        let bins = spectrum(&y, TONE / 2 + DELAY);
        let (actual, amplitude) = peak(&bins);
        let expected = target(hz, t, r);
        let db = 20.0 * (amplitude / level).log10();
        let old_db = 20.0 * (bins[(hz / BIN) as usize] / level).log10();
        // A bin-centered sine should continue with the same initial phase
        // even for odd shifts, which require a quarter-turn on each hop.
        let ideal = tone((expected / 93.75).round() * 93.75);
        let worst = (DELAY..TONE - DELAY)
            .map(|i| (ideal[i] - y[i + DELAY]).abs())
            .fold(0.0_f32, f32::max);
        println!(
            "tone={source} T={t} R={r} expected={expected:.3} actual={actual} Hz change={db:.6} old={old_db:.2} dB max_error={worst:.6e} FS"
        );
        assert_eq!(source, hz);
        assert!(worst <= 1e-5);
        assert!((actual - expected).abs() <= 93.75 && db.abs() <= 1.0);
        assert!(old_db <= -30.0);
    }
}

#[test]
fn chirp_tracks_the_nonlinear_law() {
    let x: Vec<_> = (0..96_000)
        .map(|i| {
            let t = f64::from(i) / RATE;
            (0.5 * (TAU * (240.0 * t + 4800.0 * t * t)).sin()) as f32
        })
        .collect();
    let y = render("sweep", &x, 3000.0, 2.0);
    for step in 1..20 {
        let hz = 240.0 + 960.0 * step as f64;
        let expected = target(hz, 3000.0, 2.0);
        let (source, a) = peak(&spectrum(&x, step * 4800));
        let (actual, b) = peak(&spectrum(&y, step * 4800 + DELAY));
        println!(
            "sweep={hz} source={source} expected={expected:.3} actual={actual} Hz peaks={a:.6}/{b:.6} FS"
        );
        assert!((source - hz).abs() <= BIN && (actual - expected).abs() <= 187.5);
    }
}

#[test]
fn nearby_cues_can_merge_or_cancel() {
    let a = tone(11906.25);
    let b = tone(12187.5);
    for sign in [1.0, -1.0] {
        let x: Vec<_> = a
            .iter()
            .zip(&b)
            .map(|(a, b)| (a + sign * b) * 0.5)
            .collect();
        let y = render(&format!("pair-{sign}"), &x, 3000.0, 2.0);
        let input = spectrum(&x, TONE / 2);
        let output = spectrum(&y, TONE / 2 + DELAY);
        let original = rms(&x[DELAY..TONE - DELAY]);
        let lowered = rms(&y[2 * DELAY..TONE]);
        let mapped = output[128];
        let (strongest, amplitude) = peak(&output);
        let change = 20.0 * (lowered / original).log10();
        println!(
            "pair sign={sign} lines={:.6}/{:.6} -> {:.6e}/{:.6e} mapped_6000={mapped:.6e} peak={strongest} Hz {amplitude:.6e} FS rms={original:.6}/{lowered:.6e} FS change={change:.4} dB",
            input[254], input[260], output[254], output[260]
        );
        assert!((input[254] - 0.25).abs() < 1e-5 && (input[260] - 0.25).abs() < 1e-5);
        // Characterize this candidate's failure mode so changes prompt review.
        if sign > 0.0 {
            assert!((mapped - 0.5).abs() < 1e-5);
        } else {
            assert!(lowered < 1e-5);
        }
    }
}
