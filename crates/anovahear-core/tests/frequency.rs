#![forbid(unsafe_code)]

use anovahear_core::{
    ConfigError, Error, FrequencyCompression, MAX_SAMPLES, NFC_DELAY_FRAMES, NFC_WINDOW_FRAMES,
};

fn stream(channels: u32) -> FrequencyCompression {
    FrequencyCompression::new(48_000, channels, 3000.0, 2.0).unwrap()
}

fn block(stream: &mut FrequencyCompression, frames: u32, input: &[f32]) -> Vec<f32> {
    let mut output = vec![f32::NAN; input.len()];
    assert_eq!(stream.process(frames, input, &mut output), Ok(frames));
    assert!(output.iter().all(|sample| sample.is_finite()));
    output
}

fn assert_bits(actual: &[f32], expected: &[f32]) {
    assert_eq!(actual.len(), expected.len());
    for (i, (a, b)) in actual.iter().zip(expected).enumerate() {
        assert_eq!(a.to_bits(), b.to_bits(), "sample {i}");
    }
}

#[test]
fn rejects_invalid_formats_and_settings() {
    for (rate, channels, error) in [
        (44_100, 1, Error::UnsupportedRate),
        (48_000, 0, Error::UnsupportedChannels),
        (48_000, 3, Error::UnsupportedChannels),
        (48_000, u32::MAX, Error::UnsupportedChannels),
    ] {
        assert_eq!(
            FrequencyCompression::new(rate, channels, 3000.0, 2.0).unwrap_err(),
            ConfigError::Format(error)
        );
    }
    let nonfinite = [f32::NAN, f32::INFINITY, f32::NEG_INFINITY];
    for hz in nonfinite
        .into_iter()
        .chain([1500_f32.next_down(), 10000_f32.next_up()])
    {
        assert_eq!(
            FrequencyCompression::new(48_000, 1, hz, 2.0).unwrap_err(),
            ConfigError::Transition
        );
    }
    for ratio in nonfinite
        .into_iter()
        .chain([-1.0, 0.0, 1.0, 4_f32.next_up()])
    {
        assert_eq!(
            FrequencyCompression::new(48_000, 1, 3000.0, ratio).unwrap_err(),
            ConfigError::Ratio
        );
    }
}

#[test]
fn rejected_calls_do_not_consume_history_or_pending_output() {
    let mut subject = stream(2);
    let mut control = stream(2);
    // Start 32 frames before the next hop, with several windows in flight.
    let active = [1.0, 0.0, 0.5, -1.0, -0.25, 0.75].repeat(32);
    for _ in 0..9 {
        block(&mut subject, 96, &active);
        block(&mut control, 96, &active);
    }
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
    reject(96, &active, MAX_SAMPLES + 1, Error::SpanTooLarge);
    for value in [
        f32::NAN,
        f32::INFINITY,
        f32::NEG_INFINITY,
        1_f32.next_up(),
        -1_f32.next_up(),
    ] {
        for index in [0, 95, 191] {
            let mut input = [0.0; 192];
            input[index] = value;
            reject(96, &input, 192, Error::InvalidSample);
        }
    }
    for _ in 0..12 {
        assert_bits(
            &block(&mut subject, 96, &[0.0; 192]),
            &block(&mut control, 96, &[0.0; 192]),
        );
    }
}

#[test]
fn stereo_matches_interleaved_mono_runs_across_partitions_and_resets() {
    let (mut left, mut right, mut stereo) = (stream(1), stream(1), stream(2));
    let initial_debug = format!("{stereo:?}");
    let mut input = Vec::new();
    let mut expected = Vec::new();
    for i in 0..24 {
        let mut a = [0.0; 96];
        let mut b = [0.0; 96];
        if i < 12 {
            a[95 - i] = 1.0;
        } else {
            b[i] = -0.75;
        }
        input.extend(a.into_iter().zip(b).flat_map(|(x, y)| [x, y]));
        let l = block(&mut left, 96, &a);
        let r = b.chunks(48).flat_map(|half| block(&mut right, 48, half));
        expected.extend(l.into_iter().zip(r).flat_map(|(x, y)| [x, y]));
    }
    let (first, second) = expected.split_at(expected.len() / 2);
    assert!(first.chunks(2).all(|pair| pair[1] == 0.0));
    assert!(first.chunks(2).any(|pair| pair[0] != 0.0));
    assert!(second.chunks(2).any(|pair| pair[1] != 0.0));
    let drained = 2 * (NFC_DELAY_FRAMES + NFC_WINDOW_FRAMES);
    assert!(second[drained..].chunks(2).all(|pair| pair[0] == 0.0));

    for pattern in [&[48][..], &[96], &[48, 96, 96, 48, 48, 48]] {
        // Reset while both the input window and overlap buffer contain audio.
        for _ in 0..9 {
            block(&mut stereo, 96, &[0.123456; 192]);
        }
        assert!(format!("{stereo:?}") == initial_debug);
        stereo.reset();
        let mut start = 0;
        for &frames in pattern.iter().cycle() {
            let end = start + 2 * frames;
            assert_bits(
                &block(&mut stereo, frames as u32, &input[start..end]),
                &expected[start..end],
            );
            left.reset();
            block(&mut right, 48, &[1.0; 48]);
            start = end;
            if start == input.len() {
                break;
            }
        }
    }
}

#[test]
fn extreme_settings_stay_finite_and_silence_drains_the_tail() {
    for hz in [1500.0, 10_000.0] {
        for ratio in [1_f32.next_up(), 4.0] {
            let mut processor = FrequencyCompression::new(48_000, 2, hz, ratio).unwrap();
            let full_scale = [1.0, 1.0, -1.0, 1.0].repeat(48);
            for _ in 0..12 {
                block(&mut processor, 96, &full_scale);
            }
            for _ in 0..(NFC_DELAY_FRAMES + NFC_WINDOW_FRAMES).div_ceil(96) {
                block(&mut processor, 96, &[0.0; 192]);
            }
            let silence = block(&mut processor, 96, &[0.0; 192]);
            assert!(silence.iter().all(|&sample| sample == 0.0));
        }
    }
}
