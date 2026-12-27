//! Numerical gates fixed in docs/VALIDATION.md before the first candidate run.

#![forbid(unsafe_code)]

use anovahear_core::{Channel, DELAY_FRAMES, Multiband, Stream, Wdrc};
use std::f64::consts::TAU;
use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::Path;

const RATE: usize = 48_000;
const DELAY: usize = 32;
const IMPULSE: usize = 47;

// Optional local evidence only. No fixture data on stdout or in CI artifacts.
fn capture(name: &str, data: &[f32]) {
    if let Some(dir) = std::env::var_os("M3_CAPTURE_DIR") {
        let path = Path::new(&dir).join(format!("{name}.f32le"));
        let mut file = BufWriter::new(File::create_new(path).unwrap());
        for sample in data {
            file.write_all(&sample.to_le_bytes()).unwrap();
        }
        file.flush().unwrap();
    }
}

fn render(name: &str, input: &[f32], channels: &[Channel], hz: f32) -> Vec<f32> {
    let mut bank = Multiband::new(RATE as u32, channels, hz).unwrap();
    let mut reference = Stream::new(RATE as u32, channels.len() as u32).unwrap();
    let mut first = Vec::new();
    for block in [48, 96, 48] {
        bank.reset();
        let samples = block * channels.len();
        assert!(input.len().is_multiple_of(samples));
        let mut output = vec![f32::NAN; input.len()];
        for (src, dst) in input
            .chunks_exact(samples)
            .zip(output.chunks_exact_mut(samples))
        {
            assert_eq!(reference.process(block as u32, src, dst), Ok(block as u32));
            assert!(
                src.iter()
                    .zip(&*dst)
                    .all(|(a, b)| a.to_bits() == b.to_bits())
            );
            dst.fill(f32::NAN);
            assert_eq!(bank.process(block as u32, src, dst), Ok(block as u32));
            assert!(dst.iter().all(|x| x.is_finite()));
        }
        if first.is_empty() {
            first = output;
        } else {
            for (i, (a, b)) in first.iter().zip(output).enumerate() {
                assert_eq!(
                    a.to_bits(),
                    b.to_bits(),
                    "{name}, {block} frames, sample {i}"
                );
            }
        }
    }
    capture(name, &first);
    first
}

fn impulse() -> Vec<f32> {
    let mut x = vec![0.0; 192];
    x[IMPULSE] = 1.0;
    x
}

fn sweep() -> Vec<f32> {
    let mut x = vec![0.0; RATE + 96];
    for (i, sample) in x[..RATE].iter_mut().enumerate() {
        let t = i as f64 / RATE as f64;
        *sample = (0.75 * (TAU * (20.0 * t + 9990.0 * t * t)).sin()) as f32;
    }
    x
}

fn response(impulse_output: &[f32], hz: f64) -> (f64, f64) {
    let (mut re, mut im) = (0.0, 0.0);
    for (i, &y) in impulse_output.iter().enumerate() {
        let phase = -TAU * hz * (i as f64 - IMPULSE as f64) / RATE as f64;
        re += f64::from(y) * phase.cos();
        im += f64::from(y) * phase.sin();
    }
    (re, im)
}

fn group_delay_error(output: &[f32]) -> f64 {
    let mut previous = response(output, 0.0);
    let mut worst = 0.0_f64;
    for bin in 1..=160 {
        let (re, im) = response(output, f64::from(bin * 125));
        let (a, b) = previous;
        // Phase of H[k] * conj(H[k-1]). The 125 Hz step avoids phase wraps.
        let angle = (im * a - re * b).atan2(re * a + im * b);
        let frames = -angle * RATE as f64 / (125.0 * TAU);
        let error = (frames - DELAY as f64).abs();
        assert!(error <= 0.01, "group delay {frames} at bin {bin}");
        worst = worst.max(error);
        previous = (re, im);
    }
    worst
}

fn unique_peak(values: impl Iterator<Item = f64>) -> usize {
    let scores: Vec<_> = values.collect();
    let peak = scores.iter().copied().reduce(f64::max).unwrap();
    assert_eq!(scores.iter().filter(|&&s| s == peak).count(), 1);
    scores.iter().position(|&s| s == peak).unwrap()
}

#[test]
fn reconstruction_isolation_and_delay() {
    assert_eq!(DELAY_FRAMES, DELAY);
    for (fixture, input) in [("impulse", impulse()), ("sweep", sweep())] {
        for active in 0..2 {
            let mut stereo = vec![0.0; input.len() * 2];
            for (frame, &x) in stereo.chunks_mut(2).zip(&input) {
                frame[active] = x;
            }
            capture(&format!("{fixture}-{active}-bypass"), &stereo);
            for hz in [1500.0, 3000.0, 10000.0] {
                let id = format!("{fixture}-{active}-{hz}");
                let isolated = |mode: &str, settings| {
                    let y = render(&format!("{id}-{mode}"), &stereo, &[settings; 2], hz);
                    assert!(
                        y[1 - active..].iter().step_by(2).all(|&x| x == 0.0),
                        "{id}-{mode}"
                    );
                    y[active..].iter().step_by(2).copied().collect::<Vec<_>>()
                };
                let unity = isolated("unity", Channel::UNITY);
                let wdrc = isolated("wdrc", Channel::SYNTHETIC);
                let difference = unity
                    .iter()
                    .zip(&wdrc)
                    .map(|(&x, &y)| (f64::from(x) - f64::from(y)).abs())
                    .fold(0.0, f64::max);
                let wdrc_peak = wdrc.iter().map(|x| x.abs()).fold(0.0, f32::max);
                assert!(difference > 0.0);
                println!("{id} wdrc_peak_fs={wdrc_peak:.8} wdrc_vs_unity_peak_fs={difference:.8}");
                let lag = if fixture == "impulse" {
                    let error = group_delay_error(&unity);
                    println!("{id} group_delay_max_error_frames={error:.4e}");
                    unique_peak(unity.iter().map(|v| f64::from(v.abs()))) - IMPULSE
                } else {
                    unique_peak((0..=64).map(|lag| {
                        input[..RATE]
                            .iter()
                            .zip(&unity[lag..])
                            .map(|(&x, &y)| f64::from(x) * f64::from(y))
                            .sum()
                    }))
                };
                assert_eq!(lag, DELAY);
                let mut peak = 0.0_f64;
                let mut energy = 0.0;
                let mut raw = 0.0_f64;
                for (i, &y) in unity.iter().enumerate() {
                    raw = raw.max((f64::from(y) - f64::from(input[i])).abs());
                    let aligned = if i < lag { 0.0 } else { input[i - lag] };
                    let error = f64::from(y) - f64::from(aligned);
                    peak = peak.max(error.abs());
                    energy += error * error;
                }
                let rms = (energy / unity.len() as f64).sqrt();
                println!(
                    "{id} lag={lag} raw_peak_error={raw:.8} peak_error={peak:.5e} rms={rms:.5e}"
                );
                assert!(peak <= 1e-6 && rms <= 1e-7);
            }
        }
    }
}

#[test]
fn the_crossover_moves_with_the_configured_frequency() {
    let channel = Channel {
        high: Wdrc {
            gain_db: -6.0206,
            ..Wdrc::UNITY
        },
        ..Channel::UNITY
    };
    for hz in [3000.0, 6000.0] {
        let output = render(&format!("split-{hz}"), &impulse(), &[channel], hz);
        for (offset, expected) in [(-3000.0, 1.0), (0.0, 0.75), (3000.0, 0.5)] {
            let frequency = f64::from(hz) + offset;
            let (re, im) = response(&output, frequency);
            let gain = re.hypot(im);
            println!("split={hz} Hz test={frequency} Hz gain={gain:.8}");
            assert!((gain - expected).abs() <= 0.002);
        }
    }
}

// Independent binary64 specification, including fixed preset values so a
// change to the production constants cannot move the measurement goalposts.
const STEP: usize = 28_800;
const LEVELS: [f64; 6] = [-60.0, -42.0, -36.0, -30.0, -12.0, -30.0];

struct Curve {
    knee: f64,
    ratio: f64,
    gain: f64,
    attack: f64,
    release: f64,
}

const LOW: Curve = Curve {
    knee: -42.0,
    ratio: 2.0,
    gain: 6.0,
    attack: 5.0,
    release: 25.0,
};
const HIGH: Curve = Curve {
    knee: -36.0,
    ratio: 3.0,
    gain: 3.0,
    attack: 10.0,
    release: 50.0,
};

fn amplitude(db: f64) -> f64 {
    10.0_f64.powf(db / 20.0)
}

fn db(value: f64) -> f64 {
    20.0 * value.log10()
}

impl Curve {
    fn output_db(&self, level: f64) -> f64 {
        level.min(self.knee) + self.gain + (level - self.knee).max(0.0) / self.ratio
    }

    fn model(&self, x: f64, envelope: &mut f64) -> f64 {
        let ms = if x.abs() > *envelope {
            self.attack
        } else {
            self.release
        };
        let decay = (-1.0 / (48.0 * ms)).exp();
        *envelope = *envelope * decay + (1.0 - decay) * x.abs();
        let level = db(*envelope);
        let gain = if level <= self.knee {
            self.gain
        } else {
            self.output_db(level) - level
        };
        x * amplitude(gain)
    }

    // With constant input above the knee, invert the static gain law on
    // measured output. Skip the FIR edge, but include it in elapsed time.
    fn crossing_ms(&self, output: &[f64], index: usize) -> f64 {
        let from = amplitude(LEVELS[index - 1]);
        let to = amplitude(LEVELS[index]);
        let start = STEP * index + DELAY;
        for elapsed in DELAY..STEP - DELAY {
            let reduction = self.gain - db(output[start + elapsed].abs() / to);
            let envelope = amplitude(self.knee + reduction / (1.0 - self.ratio.recip()));
            if (envelope - from) / (to - from) >= 1.0 - (-1.0_f64).exp() {
                return (elapsed + 1) as f64 / 48.0;
            }
        }
        panic!("missing envelope crossing on step {index}");
    }
}

fn model(input: &[f32]) -> Vec<f64> {
    // Direct 65-tap convolution, evaluating both sides of the window.
    let mut taps = [0.0; 65];
    for (n, tap) in taps.iter_mut().enumerate() {
        let phase = TAU * n as f64 / 64.0;
        let window = 0.42 - 0.5 * phase.cos() + 0.08 * (2.0 * phase).cos();
        let t = TAU * (n as f64 - 32.0) / 16.0;
        *tap = window * if t == 0.0 { 1.0 } else { t.sin() / t };
    }
    let norm: f64 = taps.iter().sum();
    let (mut low_level, mut high_level) = (0.0, 0.0);
    let mut result = Vec::with_capacity(input.len());
    for n in 0..input.len() {
        let low = taps
            .iter()
            .zip(input[..=n].iter().rev())
            .map(|(h, &x)| h * f64::from(x))
            .sum::<f64>()
            / norm;
        let delayed = if n < DELAY {
            0.0
        } else {
            f64::from(input[n - DELAY])
        };
        result.push(LOW.model(low, &mut low_level) + HIGH.model(delayed - low, &mut high_level));
    }
    result
}

fn peak(samples: &[f64]) -> f64 {
    samples.iter().map(|x| x.abs()).fold(0.0, f64::max)
}

#[test]
fn steady_curve_attack_release_overshoot_and_tail() {
    for (name, curve) in [("dc", LOW), ("nyquist", HIGH)] {
        let mut input = vec![0.0; STEP * (LEVELS.len() + 1)];
        for (plateau, level) in input.chunks_mut(STEP).zip(LEVELS) {
            plateau.fill(amplitude(level) as f32);
        }
        if name == "nyquist" {
            for x in input.iter_mut().skip(1).step_by(2) {
                *x = -*x;
            }
        }
        capture(&format!("{name}-input"), &input);
        let output: Vec<_> = render(name, &input, &[Channel::SYNTHETIC], 3000.0)
            .into_iter()
            .map(f64::from)
            .collect();
        let expected = model(&input);
        let error = output
            .iter()
            .zip(&expected)
            .map(|(a, b)| (a - b).abs())
            .fold(0.0, f64::max);
        let overshoot = |y: &[f64]| db(peak(&y[4 * STEP..5 * STEP])) - curve.output_db(-12.0);
        let (actual, reference) = (overshoot(&output), overshoot(&expected));
        let attack = curve.crossing_ms(&output, 4);
        let release = curve.crossing_ms(&output, 5);
        println!(
            "{name} attack_ms={attack:.6} release_ms={release:.6} overshoot_db={actual:.7} model_db={reference:.7} peak_fs={:.8} max_error_fs={error:.6e}",
            peak(&output)
        );

        for (i, level) in LEVELS.into_iter().enumerate() {
            let end = (i + 1) * STEP;
            let mean = output[end - 48..end].iter().map(|v| v.abs()).sum::<f64>() / 48.0;
            let measured = db(mean);
            let deviation = measured - curve.output_db(level);
            println!("{name} in={level} dBFS out={measured:.8} dBFS deviation={deviation:.6e} dB");
            assert!(deviation.abs() <= 0.01);
        }
        assert!((attack - curve.attack).abs() <= 0.25);
        assert!((release - curve.release).abs() <= 0.25);
        assert!((actual - reference).abs() <= 0.025);
        assert!(error <= 1e-4 && peak(&output) < 1.0);
        assert_eq!(peak(&output[LEVELS.len() * STEP + 64..]), 0.0);
    }
}
