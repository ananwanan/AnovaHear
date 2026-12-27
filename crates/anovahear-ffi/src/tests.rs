use super::*;
use std::ptr;

const FRAMES: u32 = 48;
const STEREO: usize = 2 * FRAMES as usize;
// Allow one oversized sample, with a guard on each side.
type Buffer = [f32; MAX_SAMPLES + 3];

#[track_caller]
fn check_bits(actual: &Buffer, expected: &Buffer) {
    for (index, (a, b)) in actual.iter().zip(expected).enumerate() {
        assert!(
            a.to_bits() == b.to_bits(),
            "unexpected bits at index {index}"
        );
    }
}

struct Handle(*mut Processor);

impl Handle {
    fn new(channels: u32) -> Self {
        let result = ah_create(48_000, channels);
        assert_eq!(result.status, AH_OK);
        assert!(!result.stream.is_null());
        Self(result.stream)
    }

    // Also exercise legal, exactly adjacent spans in both address orders.
    fn check_block(&mut self, channels: usize, output_first: bool) {
        let n = FRAMES as usize * channels;
        let (src, dst) = if output_first { (1 + n, 1) } else { (1, 1 + n) };
        let mut data: Buffer = [2.0; MAX_SAMPLES + 3];
        for (i, x) in data[src..src + n].iter_mut().enumerate() {
            *x = if i % channels == 0 { -0.0 } else { 0.75 };
        }
        let mut expected = data;
        expected.copy_within(src..src + n, dst);
        let base = data.as_mut_ptr();
        // SAFETY: The live handle is exclusive. Both spans are initialized,
        // disjoint and bounded by the guards of the same allocation.
        let result = unsafe { ah_process(self.0, FRAMES, base.add(src), n, base.add(dst), n) };
        assert_eq!((result.status, result.frames), (AH_OK, FRAMES));
        check_bits(&data, &expected);
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: This handle uniquely owns one successful creation.
        unsafe { ah_destroy(self.0) };
    }
}

#[test]
fn lifecycle_and_stream_isolation() {
    assert_eq!(ah_abi_version(), 1);
    for (rate, channels, status) in [
        (44_100, 1, AH_UNSUPPORTED_RATE),
        (0, 0, AH_UNSUPPORTED_RATE),
        (48_000, 0, AH_UNSUPPORTED_CHANNELS),
        (48_000, 3, AH_UNSUPPORTED_CHANNELS),
    ] {
        for result in [ah_create(rate, channels), ah_create_unity(rate, channels)] {
            assert_eq!(result.status, status);
            assert!(result.stream.is_null());
        }
    }
    // SAFETY: Null is explicitly handled by both entry points.
    unsafe {
        assert_eq!(ah_reset(ptr::null_mut()), AH_NULL_POINTER);
        ah_destroy(ptr::null_mut());
    }
    let mut storage = [0_u32; 4];
    let misaligned = storage.as_mut_ptr().wrapping_byte_add(1).cast();
    // SAFETY: The ABI rejects this unaligned raw pointer before any access.
    assert_eq!(unsafe { ah_reset(misaligned) }, AH_MISALIGNED);
    assert_eq!(storage, [0; 4]);
    let mut a = Handle::new(1);
    let mut b = Handle::new(2);
    assert_ne!(a.0, b.0);
    a.check_block(1, false);
    b.check_block(2, true);
    // SAFETY: A is live and unused during reset.
    assert_eq!(unsafe { ah_reset(a.0) }, AH_OK);
    b.check_block(2, false);
    a.check_block(1, true);
}

#[test]
fn unity_rejection_preserves_history_and_reset_discards_it() {
    // Retain target-specific state sizes with the digital fixture results.
    println!(
        "stream_handle_bytes={} guard_handle_bytes={} core_bypass_bytes={} core_unity_bytes={}",
        size_of::<Processor>(),
        size_of::<anovahear_core::OutputProtection>(),
        size_of::<Stream>(),
        size_of::<Multiband>(),
    );
    let result = ah_create_unity(48_000, 1);
    assert_eq!(result.status, AH_OK);
    assert!(!result.stream.is_null());
    let handle = Handle(result.stream);
    let mut marker = [0.0; 48];
    marker[47] = 1.0;
    let mut output = [2.0; 48];
    let mut process = |input: &[f32], len: usize, expected: u32| {
        output.fill(2.0);
        // SAFETY: The exclusive handle is live. The two initialized, disjoint
        // arrays cover their declarations, even in the short-input test.
        assert!(len <= input.len());
        let result = unsafe {
            ah_process(
                handle.0,
                FRAMES,
                input.as_ptr(),
                len,
                output.as_mut_ptr(),
                output.len(),
            )
        };
        assert_eq!(result.status, expected);
        assert_eq!(result.frames, if expected == AH_OK { FRAMES } else { 0 });
        output
    };
    for reset in [false, true] {
        assert_eq!(process(&marker, 48, AH_OK), [0.0; 48]);
        let mut bad = marker;
        bad[47] = f32::NAN;
        assert_eq!(
            process(&bad, 48, AH_INVALID_SAMPLE).map(f32::to_bits),
            [0; 48]
        );
        assert_eq!(
            process(&marker, 47, AH_INVALID_LENGTH).map(f32::to_bits),
            [0; 48]
        );
        if reset {
            // SAFETY: No call is in progress and handle ownership is exclusive.
            assert_eq!(unsafe { ah_reset(handle.0) }, AH_OK);
        }
        let mut expected = [0.0; 48];
        if !reset {
            expected[31] = 1.0;
        }
        assert_eq!(process(&[0.0; 48], 48, AH_OK), expected);
    }
}

enum Fault {
    Frames(u32),
    Lengths(usize, usize),
    Sample(usize, f32),
    NullInput,
    NullOutput,
    NullStream,
    MisalignedInput,
    MisalignedOutput,
    MisalignedStream,
    OverlapBytes(usize, usize),
    OverlapTail,
    EmptyInputInsideOutput,
    EmptyOutputInsideInput,
    StreamInInput,
    StreamInOutput,
}

use Fault::*;

enum Writes {
    Clear,
    Preserve,
}

use Writes::*;

#[track_caller]
fn reject(fault: Fault, status: u32, writes: Writes) {
    let mut handle = Handle::new(2);
    let mut other = Handle::new(1);
    other.check_block(1, true);
    let mut input: Buffer = [0.25; MAX_SAMPLES + 3];
    // Distinct nonzero bits expose a mistaken copy even within one allocation.
    let mut output: Buffer = std::array::from_fn(|i| (i + 1) as f32 / 256.0);
    if let Sample(i, value) = fault {
        input[1 + i] = value;
    }
    let before = input;
    let mut expected = output;
    let mut stream = handle.0;
    let mut frames = FRAMES;
    let (mut ni, mut no) = (STEREO, STEREO);
    let mut src = input.as_mut_ptr().wrapping_add(1);
    let mut dst = output.as_mut_ptr().wrapping_add(1);
    // Keep the entire rejected handle range disjoint from both PCM buffers.
    let mut storage = std::mem::MaybeUninit::<[Processor; 2]>::uninit();
    match fault {
        Frames(n) => frames = n,
        Lengths(i, o) => (ni, no) = (i, o),
        Sample(..) => {}
        NullInput => src = ptr::null_mut(),
        NullOutput => dst = ptr::null_mut(),
        NullStream => stream = ptr::null_mut(),
        MisalignedInput => src = src.wrapping_byte_add(1),
        MisalignedOutput => dst = dst.wrapping_byte_add(1),
        MisalignedStream => stream = storage.as_mut_ptr().wrapping_byte_add(1).cast(),
        OverlapBytes(i, o) => {
            src = dst.wrapping_byte_add(i);
            dst = dst.wrapping_byte_add(o);
        }
        OverlapTail => {
            // Only the extra sample of the malformed input overlaps output.
            src = dst;
            ni += 1;
            dst = dst.wrapping_add(STEREO);
        }
        EmptyInputInsideOutput => {
            src = dst.wrapping_add(1);
            ni = 0;
        }
        EmptyOutputInsideInput => {
            dst = src.wrapping_add(1);
            no = 0;
        }
        StreamInInput => stream = src.cast(),
        StreamInOutput => stream = dst.cast(),
    }
    // SAFETY: Both allocations cover the declared spans, including the extra
    // sample and byte offsets. Invalid shapes are raw pointers only and the
    // ABI must reject them before dereference. No Rust references alias them.
    let result = unsafe { ah_process(stream, frames, src, ni, dst, no) };
    assert_eq!((result.status, result.frames), (status, 0));
    if matches!(writes, Clear) {
        expected[1..1 + no].fill(0.0);
    }
    check_bits(&input, &before);
    check_bits(&output, &expected);
    handle.check_block(2, false);
    other.check_block(1, true);
}

#[test]
fn malformed_blocks_and_declared_lengths() {
    for frames in [0, 47, 49, 97] {
        reject(Frames(frames), AH_UNSUPPORTED_FRAMES, Clear);
    }
    reject(Frames(u32::MAX), AH_OVERFLOW, Clear);
    for n in [0, STEREO - 1, STEREO + 1, MAX_SAMPLES] {
        reject(Lengths(n, STEREO), AH_INVALID_LENGTH, Clear);
        reject(Lengths(STEREO, n), AH_INVALID_LENGTH, Clear);
        reject(Lengths(n, n), AH_INVALID_LENGTH, Clear);
    }
    reject(
        Lengths(MAX_SAMPLES + 1, STEREO),
        AH_SPAN_TOO_LARGE,
        Preserve,
    );
    reject(
        Lengths(STEREO, MAX_SAMPLES + 1),
        AH_SPAN_TOO_LARGE,
        Preserve,
    );
}

#[test]
fn bad_samples_clear_the_entire_output() {
    for i in [0, STEREO - 1] {
        for x in [
            1.0 + f32::EPSILON,
            -1.0 - f32::EPSILON,
            f32::NAN,
            f32::INFINITY,
            f32::NEG_INFINITY,
        ] {
            reject(Sample(i, x), AH_INVALID_SAMPLE, Clear);
        }
    }
}

#[test]
fn nulls_and_misalignment() {
    reject(NullInput, AH_NULL_POINTER, Clear);
    reject(NullStream, AH_NULL_POINTER, Clear);
    reject(NullOutput, AH_NULL_POINTER, Preserve);
    reject(MisalignedInput, AH_MISALIGNED, Clear);
    reject(MisalignedOutput, AH_MISALIGNED, Preserve);
    reject(MisalignedStream, AH_MISALIGNED, Clear);
}

#[test]
fn overlap_precedes_any_write() {
    let bytes = STEREO * size_of::<f32>();
    for (i, o) in [(0, 0), (bytes - 4, 0), (0, bytes - 4), (bytes - 1, 0)] {
        reject(OverlapBytes(i, o), AH_OVERLAP, Preserve);
    }
    reject(StreamInInput, AH_OVERLAP, Preserve);
    reject(StreamInOutput, AH_OVERLAP, Preserve);
    reject(OverlapTail, AH_OVERLAP, Preserve);
    // Misaligned output takes precedence even over overlap.
    reject(OverlapBytes(0, 1), AH_MISALIGNED, Preserve);
}

#[test]
fn empty_spans_do_not_overlap() {
    reject(EmptyInputInsideOutput, AH_INVALID_LENGTH, Clear);
    reject(EmptyOutputInsideInput, AH_INVALID_LENGTH, Preserve);
}
