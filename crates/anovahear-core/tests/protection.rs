#![forbid(unsafe_code)]

use anovahear_core::{
    Channel, DELAY_FRAMES, Enhancer, Error, FrequencyCompression, GainModel, Multiband,
    OutputProtection, ProtectionError, Stream,
};

const LIMIT: f32 = 0.125;

fn armed(channels: u32) -> OutputProtection {
    let mut guard = OutputProtection::new(48_000, channels).unwrap();
    assert!(guard.arm());
    guard
}

fn silent(samples: &[f32]) {
    assert!(samples.iter().all(|x| x.to_bits() == 0));
}

fn stopped(guard: &mut OutputProtection, channels: u32) {
    let packet = &mut [1.0; 2][..channels as usize];
    assert_eq!(guard.process(1, packet), Err(ProtectionError::Muted));
    silent(packet);
    assert!(!guard.arm());
}

#[test]
fn only_a_fresh_valid_route_can_start() {
    println!(
        "OutputProtection state: {} bytes",
        size_of::<OutputProtection>()
    );
    for (rate, channels, error) in [
        (44_100, 1, Error::UnsupportedRate),
        (48_000, 0, Error::UnsupportedChannels),
        (48_000, 3, Error::UnsupportedChannels),
    ] {
        assert_eq!(OutputProtection::new(rate, channels).unwrap_err(), error);
    }
    for channels in [1, 2] {
        let mut duplicate = armed(channels);
        assert!(!duplicate.arm());
        stopped(&mut duplicate, channels);
        for start in [false, true] {
            let mut guard = OutputProtection::new(48_000, channels).unwrap();
            let mut samples = vec![-1.0; channels as usize];
            assert_eq!(guard.process(1, &mut samples), Err(ProtectionError::Muted));
            silent(&samples);
            if start {
                assert!(guard.arm());
                samples.fill(-1.0);
                assert_eq!(guard.process(1, &mut samples), Ok(channels));
                assert!(samples.iter().all(|&x| x == -LIMIT));
            }
            guard.mute();
            guard.mute();
            stopped(&mut guard, channels);
        }
    }
}

#[test]
fn malformed_packets_latch_even_before_arm_and_clear_only_trusted_spans() {
    for start in [false, true] {
        let reject = |frames, packet: &mut [f32], error| {
            let mut guard = OutputProtection::new(48_000, 2).unwrap();
            if start {
                assert!(guard.arm());
            }
            assert_eq!(
                guard.process(frames, packet),
                Err(ProtectionError::Invalid(error))
            );
            if error == Error::SpanTooLarge {
                assert!(packet.iter().all(|&x| x == -1.0));
            } else {
                silent(packet);
            }
            stopped(&mut guard, 2);
        };
        for (frames, len, error) in [
            (0, 2, Error::UnsupportedFrames),
            (4097, 8192, Error::UnsupportedFrames),
            (u32::MAX, 1, Error::Overflow),
            (u32::MAX, 8193, Error::SpanTooLarge),
            (4096, 8193, Error::SpanTooLarge),
            (1, 0, Error::InvalidLength),
            (48, 95, Error::InvalidLength),
            (48, 97, Error::InvalidLength),
        ] {
            let mut data = vec![-1.0; len + 2];
            reject(frames, &mut data[1..=len], error);
            assert_eq!([data[0], data[len + 1]], [-1.0; 2]);
        }
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            for i in [0, 47, 48, 8191] {
                let mut data = vec![1.0; 8192];
                data[i] = bad;
                reject(4096, &mut data, Error::InvalidSample);
            }
        }
    }
}

#[test]
fn clamp_preserves_in_range_bits_counts_samples_and_adds_no_delay() {
    let sequence = [
        0.0,
        -0.0,
        f32::from_bits(1),
        LIMIT.next_down(),
        -LIMIT,
        LIMIT,
        LIMIT.next_up(),
        -1.0,
        f32::MIN,
        f32::MAX,
    ];
    for channels in [1, 2] {
        for active in 0..channels {
            for partition in [&[48][..], &[96], &[1, 47, 17, 31]] {
                let mut guard = armed(channels);
                let mut position = 0;
                for &frames in partition.iter().cycle() {
                    let mut input = vec![-0.0; (frames * channels) as usize];
                    for frame in input.chunks_exact_mut(channels as usize) {
                        frame[active as usize] = sequence[position % sequence.len()];
                        position += 1;
                    }
                    let mut output = input.clone();
                    let count = input.iter().filter(|x| x.abs() > LIMIT).count() as u32;
                    assert_eq!(guard.process(frames, &mut output), Ok(count));
                    for (a, b) in input.iter().zip(output) {
                        assert_eq!(a.clamp(-LIMIT, LIMIT).to_bits(), b.to_bits());
                    }
                    if position >= 960 {
                        break;
                    }
                }
                assert_eq!(position, 960);
            }
        }
    }
}

#[test]
fn sustained_overload_cancels_the_entire_crossing_packet_on_both_channels() {
    for lane in [0, 1] {
        for frames in [1, 48, 96, 480, 4096] {
            let mut guard = armed(2);
            let mut frame = [0.0625; 2];
            // Exact negative ceiling contributes even without any clamping.
            frame[lane] = -LIMIT;
            let mut packet = frame.repeat(frames as usize);
            for _ in 0..4799 / frames {
                assert_eq!(guard.process(frames, &mut packet), Ok(0));
                assert_eq!(packet, frame.repeat(frames as usize));
            }
            assert_eq!(
                guard.process(frames, &mut packet),
                Err(ProtectionError::Overload)
            );
            silent(&packet);
            stopped(&mut guard, 2);
        }
    }
}

#[test]
fn counters_decay_independently_and_cannot_wrap() {
    let mut guard = armed(2);
    let mut other = armed(2);
    // Silence cannot take either counter below zero. The right burst cannot
    // top up the left counter. Resetting on a dip would miss the trip.
    assert_eq!(guard.process(4096, &mut [0.0; 8192]), Ok(0));
    for _ in 0..2 {
        assert_eq!(guard.process(2399, &mut [1.0, 0.0].repeat(2399)), Ok(2399));
    }
    assert_eq!(guard.process(6, &mut [0.0, 1.0].repeat(6)), Ok(6));
    assert_eq!(guard.process(3, &mut [1.0; 6]), Ok(6));
    assert_eq!(
        guard.process(1, &mut [1.0; 2]),
        Err(ProtectionError::Overload)
    );
    assert_eq!(other.process(1, &mut [1.0; 2]), Ok(2));
    stopped(&mut guard, 2);
}

#[test]
fn periodic_peaks_accumulate_even_with_zero_crossings() {
    // 12 kHz at 48 kHz. In each four-frame cycle the counter rises by
    // 3, 2, 5, 4 relative to its start. The first trip is frame 14399 (1-based).
    let cycle = [1.0_f32, 0.0, -1.0, 0.0];
    for frames in [1, 48, 96] {
        let mut guard = armed(1);
        let mut packet = vec![0.0; frames];
        for start in (0..14_399).step_by(frames) {
            for (i, x) in packet.iter_mut().enumerate() {
                *x = cycle[(start + i) % 4];
            }
            let result = guard.process(frames as u32, &mut packet);
            if start + frames >= 14_399 {
                assert_eq!(result, Err(ProtectionError::Overload));
                silent(&packet);
            } else {
                let peaks = (start..start + frames).filter(|i| i % 2 == 0).count();
                assert_eq!(result, Ok(peaks as u32));
                for (i, &x) in packet.iter().enumerate() {
                    assert_eq!(x, LIMIT * cycle[(start + i) % 4]);
                }
            }
        }
        stopped(&mut guard, 1);
    }
}

fn verify_peak(guard: &mut OutputProtection, samples: &mut [f32]) {
    let raw = samples.to_vec();
    let count = raw.iter().filter(|x| x.abs() > LIMIT).count() as u32;
    assert!(count > 0);
    assert_eq!(guard.process(samples.len() as u32, samples), Ok(count));
    for (before, after) in raw.into_iter().zip(samples) {
        assert_eq!(before.clamp(-LIMIT, LIMIT).to_bits(), after.to_bits());
    }
}

#[test]
fn bypass_and_offline_processors_share_the_same_final_limit() {
    for frames in [48, 96] {
        let mut bypass = Stream::new(48_000, 1).unwrap();
        let mut bank = Multiband::new(48_000, &[Channel::SYNTHETIC], 3000.0).unwrap();
        let mut lowering = FrequencyCompression::new(48_000, 1, 3000.0, 2.0).unwrap();
        let mut guard = armed(1);
        let mut impulse = vec![0.0; frames as usize];
        impulse[0] = 1.0;
        let mut output = vec![0.0; frames as usize];
        bypass.process(frames, &impulse, &mut output).unwrap();
        assert_eq!(output, impulse);
        verify_peak(&mut guard, &mut output);
        assert_eq!(output[0], LIMIT);
        bank.process(frames, &impulse, &mut output).unwrap();
        assert!(output[DELAY_FRAMES] > 1.0);
        println!(
            "{frames} frames, WDRC impulse at lag {DELAY_FRAMES}: {} FS before protection",
            output[DELAY_FRAMES]
        );
        verify_peak(&mut guard, &mut output);
        assert_eq!(output[DELAY_FRAMES], LIMIT);

        let steady = vec![-1.0; frames as usize];
        for _ in 0..1152 / frames {
            lowering.process(frames, &steady, &mut output).unwrap();
        }
        verify_peak(&mut guard, &mut output);
        assert!(output.iter().all(|&x| x == -LIMIT));
    }
}

#[test]
fn removing_the_model_preserves_warm_fallback_and_cannot_clear_overload_history() {
    let mut table = [64; GainModel::BYTE_LEN];
    table[..4].copy_from_slice(b"AHM1");
    for frames in [48, 96] {
        let mut subject = Enhancer::new(48_000, 1, GainModel::from_bytes(&table)).unwrap();
        let mut baseline = Enhancer::new(48_000, 1, None).unwrap();
        assert!(subject.model_active());
        let mut guard = armed(1);
        let input = vec![1.0; frames as usize];
        let mut output = input.clone();
        let mut control = input.clone();
        for start in (0..4800).step_by(frames as usize) {
            if start == 2400 {
                subject.disable_model();
            }
            subject.process(frames, &input, &mut output).unwrap();
            baseline.process(frames, &input, &mut control).unwrap();
            assert_eq!(output == control, start >= 2400);
            if start + frames == 4800 {
                assert_eq!(
                    guard.process(frames, &mut output),
                    Err(ProtectionError::Overload)
                );
                silent(&output);
            } else {
                verify_peak(&mut guard, &mut output);
                assert!(output.iter().all(|&x| x == LIMIT));
            }
        }
        stopped(&mut guard, 1);
    }
}
