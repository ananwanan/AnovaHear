use anovahear_core::{Error, MAX_SAMPLES, Stream};

fn seeded(len: usize) -> Vec<f32> {
    let mut state = 0x4148_0001_u32;
    (0..len)
        .map(|_| {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            ((state >> 16) as i32 - 32_768) as f32 / 32_768.0
        })
        .collect()
}

fn assert_bits(actual: &[f32], expected: &[f32]) {
    assert_eq!(actual.len(), expected.len());
    for (i, (a, b)) in actual.iter().zip(expected).enumerate() {
        assert_eq!(a.to_bits(), b.to_bits(), "sample {i}");
    }
}

fn guarded(samples: &[f32]) -> Vec<f32> {
    let mut storage = vec![3.25];
    storage.extend_from_slice(samples);
    storage.push(-4.25);
    storage
}

// Keep the guards immediately adjacent to each declared span, even for short
// or empty buffers. A missed write leaves a value outside the valid PCM range.
fn check_block(
    stream: &mut Stream,
    frames: u32,
    samples: &[f32],
    output_len: usize,
    expected: Result<u32, Error>,
) -> Vec<f32> {
    let input = guarded(samples);
    let snapshot = input.clone();
    let mut output = guarded(&vec![2.0; output_len]);
    let mut expected_output = output.clone();
    let span = 1..1 + output_len;
    match expected {
        Ok(_) => expected_output[span.clone()].copy_from_slice(&snapshot[1..1 + samples.len()]),
        Err(Error::SpanTooLarge) => {}
        Err(_) => expected_output[span.clone()].fill(0.0),
    }

    let result = stream.process(
        frames,
        &input[1..1 + samples.len()],
        &mut output[span.clone()],
    );
    assert_eq!(result, expected);
    assert_bits(&input, &snapshot);
    assert_bits(&output, &expected_output);
    output[span].to_vec()
}

fn pass(stream: &mut Stream, frames: u32, samples: &[f32]) -> Vec<f32> {
    check_block(stream, frames, samples, samples.len(), Ok(frames))
}

#[test]
fn bypass_preserves_sample_bits_and_channel_order() {
    for channels in [1, 2] {
        let mut stream = Stream::new(48_000, channels).unwrap();
        for frames in [48, 96] {
            let len = (frames * channels) as usize;
            for value in [0.0, 1.0, -1.0] {
                pass(&mut stream, frames, &vec![value; len]);
            }
            pass(&mut stream, frames, &[0.0, -0.0].repeat(len / 2));
            pass(&mut stream, frames, &seeded(len));
            for channel in 0..channels {
                let mut impulse = vec![0.0; len];
                impulse[(17 * channels + channel) as usize] = 1.0;
                pass(&mut stream, frames, &impulse);
            }
        }
    }
}

#[test]
fn partitions_interleaved_streams_and_reset_match_independent_runs() {
    for channels in [1, 2] {
        let make_stream = || Stream::new(48_000, channels).unwrap();
        let half = 48 * channels as usize;
        let a = seeded(2 * half);
        let b: Vec<_> = a.iter().rev().copied().collect();
        let reference_a = pass(&mut make_stream(), 96, &a);
        let reference_b = pass(&mut make_stream(), 96, &b);

        let (mut stream_a, mut stream_b) = (make_stream(), make_stream());
        let mut out_a = pass(&mut stream_a, 48, &a[..half]);
        let mut out_b = pass(&mut stream_b, 48, &b[..half]);
        out_a.extend(pass(&mut stream_a, 48, &a[half..]));
        assert_bits(&out_a, &reference_a);

        stream_a.reset();
        assert_bits(&pass(&mut stream_a, 96, &a), &reference_a);
        check_block(&mut stream_a, 48, &[], half, Err(Error::InvalidLength));
        pass(&mut stream_a, 48, &a[..half]);
        out_b.extend(pass(&mut stream_b, 48, &b[half..]));
        assert_bits(&out_b, &reference_b);
    }
}

#[test]
fn creation_rejects_rate_before_channels() {
    for rate in [0, 44_100, 96_000, u32::MAX] {
        for channels in [0, 1, 2] {
            assert_eq!(
                Stream::new(rate, channels).unwrap_err(),
                Error::UnsupportedRate
            );
        }
    }
    for channels in [0, 3, u32::MAX] {
        assert_eq!(
            Stream::new(48_000, channels).unwrap_err(),
            Error::UnsupportedChannels
        );
    }
}

fn reject_and_recover(channels: u32, frames: u32, input: &[f32], output_len: usize, error: Error) {
    let mut stream = Stream::new(48_000, channels).unwrap();
    check_block(&mut stream, frames, input, output_len, Err(error));
    pass(&mut stream, 48, &seeded(48 * channels as usize));
}

#[test]
fn frame_multiplication_is_checked_before_block_size() {
    for channels in [1, 2] {
        for frames in [0, 1, 47, 49, 95, 97, u32::MAX / 2] {
            reject_and_recover(channels, frames, &[0.0; 48], 96, Error::UnsupportedFrames);
        }
    }
    reject_and_recover(1, u32::MAX, &[0.0; 48], 48, Error::UnsupportedFrames);
    for frames in [u32::MAX / 2 + 1, u32::MAX] {
        reject_and_recover(2, frames, &[0.0; 96], 96, Error::Overflow);
    }
}

#[test]
fn length_errors_clear_exactly_the_declared_output() {
    for channels in [1, 2] {
        for frames in [48, 96] {
            let len = (frames * channels) as usize;
            for bad in [0, len - 1, len + 1, MAX_SAMPLES] {
                if bad == len || bad > MAX_SAMPLES {
                    continue;
                }
                for (i, o) in [(bad, len), (len, bad), (bad, bad)] {
                    reject_and_recover(channels, frames, &seeded(i), o, Error::InvalidLength);
                }
            }
        }
    }
}

#[test]
fn oversized_spans_prevent_all_writes_even_with_other_errors() {
    assert_eq!(MAX_SAMPLES, 192);
    let stereo = Stream::new(48_000, 2).unwrap();
    for (i, o) in [(usize::MAX, 192), (192, usize::MAX)] {
        assert_eq!(stereo.validate_block(96, i, o), Err(Error::SpanTooLarge));
    }
    for (i, o) in [(193, 192), (192, 193), (193, 193)] {
        for frames in [96, u32::MAX] {
            reject_and_recover(2, frames, &seeded(i), o, Error::SpanTooLarge);
        }
    }
}

#[test]
fn invalid_first_or_last_sample_clears_the_whole_block() {
    let above_one = f32::from_bits(1.0f32.to_bits() + 1);
    for channels in [1, 2] {
        for frames in [48, 96] {
            let len = (frames * channels) as usize;
            for invalid in [
                above_one,
                -above_one,
                f32::NAN,
                f32::INFINITY,
                f32::NEG_INFINITY,
            ] {
                for index in [0, len - 1] {
                    let mut input = seeded(len);
                    input[index] = invalid;
                    reject_and_recover(channels, frames, &input, len, Error::InvalidSample);
                }
            }
        }
    }
}
