use anovahear_core::{Channel, ConfigError, Error, MAX_SAMPLES, Multiband, Wdrc};

const RATE: u32 = 48_000;
const SPLIT: f32 = 3_000.0;

#[test]
fn debug_output_does_not_include_audio_history() {
    let mut bank = Multiband::new(RATE, &[Channel::SYNTHETIC; 2], SPLIT).unwrap();
    let empty = format!("{bank:?}");
    block(&mut bank, 96, &[0.123456, -0.765432].repeat(96));
    assert_eq!(empty, format!("{bank:?}"));
}

fn invalid_values(min: f32, max: f32) -> [f32; 5] {
    [
        min.next_down(),
        max.next_up(),
        f32::NEG_INFINITY,
        f32::INFINITY,
        f32::NAN,
    ]
}

#[test]
fn invalid_formats_and_crossovers_are_rejected() {
    for rate in [0, 44_100, 96_000, u32::MAX] {
        assert_eq!(
            Multiband::new(rate, &[Channel::UNITY], SPLIT).unwrap_err(),
            ConfigError::Format(Error::UnsupportedRate)
        );
    }
    for channels in [0, 3] {
        assert_eq!(
            Multiband::new(RATE, &[Channel::UNITY; 3][..channels], SPLIT).unwrap_err(),
            ConfigError::Format(Error::UnsupportedChannels)
        );
    }
    for hz in invalid_values(1_500.0, 10_000.0) {
        assert_eq!(
            Multiband::new(RATE, &[Channel::UNITY], hz).unwrap_err(),
            ConfigError::Crossover
        );
    }
}

#[test]
fn every_band_of_every_channel_is_validated() {
    fn check(min: f32, max: f32, expected: ConfigError, set: impl Fn(&mut Wdrc, f32)) {
        for value in invalid_values(min, max) {
            let mut band = Wdrc::UNITY;
            set(&mut band, value);
            for channel in [
                Channel {
                    low: band,
                    ..Channel::UNITY
                },
                Channel {
                    high: band,
                    ..Channel::UNITY
                },
            ] {
                for index in 0..2 {
                    let mut channels = [Channel::UNITY; 2];
                    channels[index] = channel;
                    assert_eq!(
                        Multiband::new(RATE, &channels, SPLIT).unwrap_err(),
                        expected
                    );
                }
            }
        }
    }
    check(-80.0, 0.0, ConfigError::Threshold, |b, v| {
        b.threshold_dbfs = v
    });
    check(1.0, 10.0, ConfigError::Ratio, |b, v| b.ratio = v);
    check(-12.0, 12.0, ConfigError::Gain, |b, v| b.gain_db = v);
    check(1.0, 100.0, ConfigError::Attack, |b, v| b.attack_ms = v);
    check(1.0, 500.0, ConfigError::Release, |b, v| b.release_ms = v);
}

fn block(stream: &mut Multiband, frames: u32, input: &[f32]) -> Vec<f32> {
    let mut output = vec![f32::NAN; input.len()];
    assert_eq!(stream.process(frames, input, &mut output), Ok(frames));
    assert!(output.iter().all(|v| v.is_finite()));
    output
}

fn assert_bits(a: &[f32], b: &[f32]) {
    assert_eq!(a.len(), b.len());
    for (i, (x, y)) in a.iter().zip(b).enumerate() {
        assert_eq!(x.to_bits(), y.to_bits(), "sample {i}");
    }
}

#[test]
fn invalid_calls_preserve_pending_audio_and_compressor_state() {
    let create = || Multiband::new(RATE, &[Channel::SYNTHETIC; 2], SPLIT).unwrap();
    let mut subject = create();
    let mut control = create();
    let loud = [1.0, -1.0, 1.0, 1.0].repeat(48);
    block(&mut subject, 96, &loud);
    block(&mut control, 96, &loud);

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
    reject(48, &[], 0, Error::InvalidLength);
    reject(
        96,
        &[0.0; MAX_SAMPLES + 1],
        MAX_SAMPLES,
        Error::SpanTooLarge,
    );
    reject(96, &loud, MAX_SAMPLES + 1, Error::SpanTooLarge);
    for value in invalid_values(-1.0, 1.0) {
        for index in [0, 95, 191] {
            let mut input = [0.0; 192];
            input[index] = value;
            reject(96, &input, 192, Error::InvalidSample);
        }
    }

    let quiet = [0.01, -0.01, -0.01, -0.01].repeat(48);
    assert_bits(
        &block(&mut subject, 96, &quiet),
        &block(&mut control, 96, &quiet),
    );
}

#[test]
fn mixed_partitions_and_independent_resets_match_mono_streams() {
    let left = Channel::SYNTHETIC;
    let right = Channel {
        low: left.high,
        high: left.low,
    };
    let mut stereo = Multiband::new(RATE, &[left, right], SPLIT).unwrap();
    let mut a = Multiband::new(RATE, &[left], SPLIT).unwrap();
    let mut b = Multiband::new(RATE, &[right], SPLIT).unwrap();

    // Identical first halves expose ignored channel settings. Different
    // second halves expose shared filter histories and linked detectors.
    let x = [0.75, -0.25, -1.0, 0.5, 0.0, -0.0].repeat(96);
    let mut y = x.clone();
    y[288..].fill(0.01);
    let interleaved: Vec<_> = x.iter().zip(&y).flat_map(|(&l, &r)| [l, r]).collect();
    let mut expected = Vec::new();
    for (i, (l, r)) in x.chunks(96).zip(y.chunks(96)).enumerate() {
        let lx = block(&mut a, 96, l);
        let ry: Vec<_> = r
            .chunks(48)
            .flat_map(|half| block(&mut b, 48, half))
            .collect();
        if i == 0 {
            assert_ne!(lx, ry);
        }
        expected.extend(lx.into_iter().zip(ry).flat_map(|(l, r)| [l, r]));
    }
    // Prime the stereo stream before the first reset. Disturb the two
    // mono streams at every block boundary without changing stereo output.
    block(&mut stereo, 96, &interleaved[..192]);
    for pattern in [[48, 48], [96, 96], [48, 96]] {
        stereo.reset();
        let mut start = 0;
        while start < interleaved.len() {
            for frames in pattern {
                let end = start + frames * 2;
                assert_bits(
                    &block(&mut stereo, frames as u32, &interleaved[start..end]),
                    &expected[start..end],
                );
                a.reset();
                block(&mut b, 48, &[1.0; 48]);
                start = end;
            }
        }
    }
}

#[test]
fn extreme_legal_settings_stay_finite_and_preserve_float_headroom() {
    let boost = Wdrc {
        threshold_dbfs: 0.0,
        ratio: 1.0,
        gain_db: 12.0,
        attack_ms: 100.0,
        release_ms: 500.0,
    };
    let cut = Wdrc {
        threshold_dbfs: -80.0,
        ratio: 10.0,
        gain_db: -12.0,
        attack_ms: 1.0,
        release_ms: 1.0,
    };
    for hz in [1_500.0, 10_000.0] {
        let channels = [
            Channel {
                low: boost,
                high: boost,
            },
            Channel {
                low: cut,
                high: cut,
            },
        ];
        let mut stream = Multiband::new(RATE, &channels, hz).unwrap();
        let tiny = f32::from_bits(1);
        block(&mut stream, 96, &[tiny, -tiny, 0.0, -0.0].repeat(48));
        for polarity in [1.0, -1.0] {
            let out = block(&mut stream, 96, &[polarity; 192]);
            assert!(polarity * out[190] > 1.0);
            assert!(polarity * out[191] > 0.0 && polarity * out[191] < 1.0);
        }
    }
}
