#![forbid(unsafe_code)]

use anovahear_core::{Enhancer, Error, GainModel, MAX_SAMPLES};

// Synthetic test weights exercise both bounds and distinguish feature bins.
fn model_bytes() -> [u8; 20] {
    let mut bytes = [0; 20];
    bytes[..4].copy_from_slice(b"AHM1");
    for (i, gain) in bytes[4..].iter_mut().enumerate() {
        *gain = 64 + (191 * i / 15) as u8;
    }
    bytes
}

fn modes() -> [Option<GainModel>; 2] {
    [None, Some(GainModel::from_bytes(&model_bytes()).unwrap())]
}

fn block(stream: &mut Enhancer, frames: u32, input: &[f32]) -> Vec<f32> {
    let mut output = vec![f32::NAN; input.len()];
    assert_eq!(stream.process(frames, input, &mut output), Ok(frames));
    for (&x, &y) in input.iter().zip(&output) {
        assert!(y.is_finite());
        assert!((0.25 * x.abs()..=x.abs()).contains(&y.abs()));
        assert!(y == 0.0 || x.signum() == y.signum());
    }
    output
}

fn assert_bits(actual: &[f32], expected: &[f32]) {
    assert_eq!(actual.len(), expected.len());
    for (i, (a, b)) in actual.iter().zip(expected).enumerate() {
        assert_eq!(a.to_bits(), b.to_bits(), "sample {i}");
    }
}

#[test]
fn validates_format_and_the_entire_model_before_use() {
    for (rate, channels, error) in [
        (44_100, 1, Error::UnsupportedRate),
        (48_000, 0, Error::UnsupportedChannels),
        (48_000, 3, Error::UnsupportedChannels),
        (48_000, u32::MAX, Error::UnsupportedChannels),
    ] {
        for model in modes() {
            assert_eq!(Enhancer::new(rate, channels, model).unwrap_err(), error);
        }
    }
    let bytes = model_bytes();
    assert!(GainModel::from_bytes(&bytes).is_some());
    for len in 0..bytes.len() {
        assert!(GainModel::from_bytes(&bytes[..len]).is_none());
    }
    let mut extended = bytes.to_vec();
    extended.push(255);
    assert!(GainModel::from_bytes(&extended).is_none());
    for i in 0..bytes.len() {
        let mut invalid = bytes;
        invalid[i] = 63;
        assert!(GainModel::from_bytes(&invalid).is_none());
    }
}

#[test]
fn rejected_calls_preserve_both_gain_histories() {
    for model in modes() {
        let mut subject = Enhancer::new(48_000, 2, model).unwrap();
        let mut control = Enhancer::new(48_000, 2, model).unwrap();
        let warmup = [0.9, -0.02].repeat(96);
        block(&mut subject, 96, &warmup);
        block(&mut control, 96, &warmup);
        let mut reject = |frames, input: &[f32], len, error| {
            let mut output = vec![2.0; len];
            assert_eq!(subject.process(frames, input, &mut output), Err(error));
            let expected = if error == Error::SpanTooLarge {
                2.0
            } else {
                0.0
            };
            assert_bits(&output, &vec![expected; len]);
        };
        reject(u32::MAX, &[], 96, Error::Overflow);
        reject(47, &[0.0; 94], 94, Error::UnsupportedFrames);
        reject(48, &[0.0; 95], 96, Error::InvalidLength);
        reject(48, &[0.0; 96], 97, Error::InvalidLength);
        reject(
            96,
            &[0.0; MAX_SAMPLES + 1],
            MAX_SAMPLES,
            Error::SpanTooLarge,
        );
        reject(96, &warmup, MAX_SAMPLES + 1, Error::SpanTooLarge);
        for bad in [
            f32::NAN,
            f32::INFINITY,
            f32::NEG_INFINITY,
            1_f32.next_up(),
            -1_f32.next_up(),
        ] {
            for i in [0, 95, 96, 191] {
                // Invalid data in hop two must also cancel hop one.
                let mut input = [0.001; 192];
                input[i] = bad;
                reject(96, &input, 192, Error::InvalidSample);
            }
        }
        assert_eq!(subject.model_active(), model.is_some());
        for level in [0.003, -0.04] {
            assert_bits(
                &block(&mut subject, 48, &[level; 96]),
                &block(&mut control, 48, &[level; 96]),
            );
            subject.disable_model();
            control.disable_model();
        }
    }
}

#[test]
fn independent_mono_streams_match_stereo_after_reset_and_repartitioning() {
    for model in modes() {
        let mut left = Enhancer::new(48_000, 1, model).unwrap();
        let mut right = Enhancer::new(48_000, 1, model).unwrap();
        let mut stereo = Enhancer::new(48_000, 2, model).unwrap();
        let initial_debug = format!("{stereo:?}");
        let mut input = Vec::new();
        let mut expected = Vec::new();
        for (a, b) in [
            (0.001, 0.0),
            (0.0, -1.0),
            (-0.06, 0.02),
            (1.0, -0.001),
            (0.0, 0.0),
            (0.04, -0.04),
        ] {
            let alternating: [f32; 48] =
                std::array::from_fn(|i| if i.is_multiple_of(2) { a } else { -a });
            let l = block(&mut left, 48, &alternating);
            let r = block(&mut right, 48, &[b; 48]);
            for ((x, y), sample) in l.into_iter().zip(r).zip(alternating) {
                input.extend([sample, b]);
                expected.extend([x, y]);
            }
        }
        for pattern in [&[48][..], &[96], &[48, 96, 96, 48]] {
            block(&mut stereo, 96, &[0.123456; 192]);
            assert!(format!("{stereo:?}") == initial_debug);
            stereo.reset();
            assert_eq!(stereo.model_active(), model.is_some());
            let mut start = 0;
            for &frames in pattern.iter().cycle() {
                let end = start + 2 * frames;
                assert_bits(
                    &block(&mut stereo, frames as u32, &input[start..end]),
                    &expected[start..end],
                );
                start = end;
                if start == input.len() {
                    break;
                }
            }
        }
    }
}

#[test]
fn removing_the_model_resumes_the_warm_baseline_immediately() {
    let mut bytes = model_bytes();
    bytes[4..].fill(255);
    for frames in [48, 96] {
        let mut subject = Enhancer::new(48_000, 2, GainModel::from_bytes(&bytes)).unwrap();
        let mut baseline = Enhancer::new(48_000, 2, None).unwrap();
        let input = [0.004, -0.03].repeat(frames as usize);
        for _ in 0..8 {
            block(&mut subject, frames, &input);
            block(&mut baseline, frames, &input);
        }
        assert!(subject.model_active());
        assert!(block(&mut subject, frames, &input) != block(&mut baseline, frames, &input));
        subject.disable_model();
        assert!(!subject.model_active());
        let next = [0.05, -0.002].repeat(frames as usize);
        let expected = block(&mut baseline, frames, &next);
        let mut cold = Enhancer::new(48_000, 2, None).unwrap();
        assert!(expected != block(&mut cold, frames, &next));
        assert_bits(&block(&mut subject, frames, &next), &expected);
        subject.disable_model();
        subject.reset();
        baseline.reset();
        assert!(!subject.model_active());
        assert_bits(
            &block(&mut subject, frames, &input),
            &block(&mut baseline, frames, &input),
        );
    }
}

#[test]
fn impulses_have_zero_alignment_lag_and_no_tail() {
    for model in modes() {
        let mut stream = Enhancer::new(48_000, 1, model).unwrap();
        for peak in [0, 47, 48, 95, 96, 143, 144, 191] {
            let mut input = [0.0; 192];
            input[peak] = 1.0;
            let mut render = |frames| {
                stream.reset();
                input
                    .chunks_exact(frames)
                    .flat_map(|part| block(&mut stream, frames as u32, part))
                    .collect::<Vec<_>>()
            };
            let output = render(48);
            assert_bits(&output, &render(96));
            assert!(output[peak] >= 0.25);
            assert_eq!(output.iter().filter(|&&sample| sample != 0.0).count(), 1);
            assert_bits(&block(&mut stream, 48, &[0.0; 48]), &[0.0; 48]);
        }
    }
}

#[test]
fn extremes_and_silence_remain_bounded() {
    let mut bytes = model_bytes();
    bytes[4..].fill(64);
    for model in modes().into_iter().chain([GainModel::from_bytes(&bytes)]) {
        let mut stream = Enhancer::new(48_000, 2, model).unwrap();
        for level in [1.0, f32::MIN_POSITIVE, f32::from_bits(1), 0.0, 0.0001] {
            let input = [level, level, -level, level].repeat(48);
            for _ in 0..128 {
                block(&mut stream, 96, &input);
            }
        }
    }
}

#[test]
fn gains_match_an_independent_binary64_reference() {
    let weights = model_bytes();
    let mut hops = Vec::new();
    // Four power ranges and four difference-energy ranges. A sign
    // change contributes four times the squared amplitude.
    for level in [0.009, 0.019, 0.031, 0.89] {
        for flips in [0, 4, 12, 24] {
            hops.push(std::array::from_fn::<_, 48, _>(|i| {
                if i.min(flips).is_multiple_of(2) {
                    level
                } else {
                    -level
                }
            }));
        }
    }
    // Probe equality at the three power thresholds with exact binary fractions.
    for (length, level) in [(48, 1.0 / 64.0), (24, 1.0 / 32.0), (24, 1.0 / 16.0)] {
        let mut hop = [0.0; 48];
        hop[..length].fill(level);
        hops.push(hop);
    }
    // Two runs of 16 have four outer edges. (4 + 4 * flips) / 32
    // hits the three roughness thresholds exactly.
    for flips in [0, 5, 11] {
        let mut hop = [0.0; 48];
        hop[1..17].fill(0.25);
        hop[20..36].fill(0.25);
        for value in hop[1..=flips].iter_mut().rev().step_by(2) {
            *value = -0.25;
        }
        hops.push(hop);
    }

    for model in modes() {
        let mut stream = Enhancer::new(48_000, 1, model).unwrap();
        let mut start = 1.0;
        let mut worst = 0.0_f64;
        let mut visited = [false; 16];
        for hop in &hops {
            let x = hop.map(f64::from);
            let energy = x.iter().map(|s| s * s).sum::<f64>();
            let relative_power = energy * 4096.0 / 48.0;
            let estimate = if model.is_some() {
                let roughness = x.windows(2).map(|w| (w[0] - w[1]).powi(2)).sum::<f64>() / energy;
                let row = [1.0, 2.0, 8.0]
                    .iter()
                    .filter(|&&v| relative_power >= v)
                    .count();
                let col = [0.125, 0.75, 1.5]
                    .iter()
                    .filter(|&&v| roughness >= v)
                    .count();
                visited[row * 4 + col] = true;
                f64::from(weights[4 + row * 4 + col]) / 255.0
            } else {
                (1.0 - relative_power.recip()).max(0.25)
            };
            let end = 0.5 * (start + estimate);
            let output = block(&mut stream, 48, hop);
            for (i, y) in output.into_iter().enumerate() {
                let gain = (start * (47 - i) as f64 + end * (i + 1) as f64) / 48.0;
                worst = worst.max((f64::from(y) - gain * x[i]).abs());
            }
            start = end;
        }
        if model.is_some() {
            assert!(visited.into_iter().all(|hit| hit));
        }
        println!("model={} maximum error {worst:e} FS", model.is_some());
        assert!(worst <= 0.000002);
    }
}

#[test]
fn steady_reference_noise_is_attenuated() {
    let mut stream = Enhancer::new(48_000, 1, None).unwrap();
    let input = [1.0 / 64.0; 48];
    for _ in 0..20 {
        block(&mut stream, 48, &input);
    }
    let output = block(&mut stream, 48, &input);
    let peak = output.into_iter().fold(0.0_f32, f32::max);
    let attenuation = -20.0 * (peak / input[0]).log10();
    println!("minimum attenuation after 20 hops {attenuation:.6} dB");
    assert!(attenuation >= 6.0);
}
