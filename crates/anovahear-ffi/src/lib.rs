//! Host C ABI for bypass, unity reconstruction and final output protection.
//! All exports use non-unwinding C linkage. A panic would abort the process.

#[cfg(feature = "mobile-lab")]
mod mobile_lab;
mod protection;

use anovahear_core::{Channel, Error, MAX_SAMPLES, Multiband, Stream};
use std::{ops::Range, ptr, slice};

const AH_OK: u32 = 0;
const AH_UNSUPPORTED_RATE: u32 = 1;
const AH_UNSUPPORTED_CHANNELS: u32 = 2;
const AH_UNSUPPORTED_FRAMES: u32 = 3;
const AH_INVALID_LENGTH: u32 = 4;
const AH_SPAN_TOO_LARGE: u32 = 5;
const AH_OVERFLOW: u32 = 6;
const AH_INVALID_SAMPLE: u32 = 7;
const AH_NULL_POINTER: u32 = 8;
const AH_MISALIGNED: u32 = 9;
const AH_OVERLAP: u32 = 10;
const AH_INVALID_CONFIG: u32 = 13;

fn status(error: Error) -> u32 {
    match error {
        Error::UnsupportedRate => AH_UNSUPPORTED_RATE,
        Error::UnsupportedChannels => AH_UNSUPPORTED_CHANNELS,
        Error::UnsupportedFrames => AH_UNSUPPORTED_FRAMES,
        Error::InvalidLength => AH_INVALID_LENGTH,
        Error::SpanTooLarge => AH_SPAN_TOO_LARGE,
        Error::Overflow => AH_OVERFLOW,
        Error::InvalidSample => AH_INVALID_SAMPLE,
    }
}

// One opaque allocation keeps all state inside the checked handle range.
// The format also validates both declared lengths before we borrow PCM.
pub struct Processor {
    format: Stream,
    unity: Option<Multiband>,
}

#[repr(C)]
pub struct CreateResult {
    pub status: u32,
    pub stream: *mut Processor,
}

#[repr(C)]
pub struct ProcessResult {
    pub status: u32,
    pub frames: u32,
}

impl ProcessResult {
    fn failure(status: u32) -> Self {
        Self { status, frames: 0 }
    }
}

// SAFETY: This is the unique definition of the header's ah_abi_version symbol.
#[unsafe(no_mangle)]
pub extern "C" fn ah_abi_version() -> u32 {
    1
}

// SAFETY: This is the unique definition of the header's ah_create symbol.
#[unsafe(no_mangle)]
pub extern "C" fn ah_create(sample_rate: u32, channels: u32) -> CreateResult {
    create(sample_rate, channels, false)
}

// SAFETY: Unique definition of the header's ah_create_unity symbol.
#[unsafe(no_mangle)]
pub extern "C" fn ah_create_unity(sample_rate: u32, channels: u32) -> CreateResult {
    create(sample_rate, channels, true)
}

fn create(sample_rate: u32, channels: u32, unity: bool) -> CreateResult {
    let failed = |status| CreateResult {
        status,
        stream: ptr::null_mut(),
    };
    let format = match Stream::new(sample_rate, channels) {
        Ok(stream) => stream,
        Err(error) => return failed(status(error)),
    };
    let unity = if unity {
        // Stream::new has validated that one or two channels were requested.
        let settings = &[Channel::UNITY; 2][..channels as usize];
        match Multiband::new(sample_rate, settings, 3000.0) {
            Ok(bank) => Some(bank),
            Err(_) => return failed(AH_INVALID_CONFIG),
        }
    } else {
        None
    };
    CreateResult {
        status: AH_OK,
        stream: Box::into_raw(Box::new(Processor { format, unity })),
    }
}

// Use addresses only for checks. Retain the original pointers for all accesses.
fn span<T>(start: usize, count: usize) -> Result<Range<usize>, u32> {
    if start == 0 {
        return Ok(0..0);
    }
    let bytes = count.checked_mul(size_of::<T>()).ok_or(AH_OVERFLOW)?;
    if bytes > isize::MAX as usize {
        return Err(AH_OVERFLOW);
    }
    Ok(start..start.checked_add(bytes).ok_or(AH_OVERFLOW)?)
}

fn overlaps(a: &Range<usize>, b: &Range<usize>) -> bool {
    a.start.max(b.start) < a.end.min(b.end)
}

fn check_pointer<T>(p: *const T) -> Result<(), u32> {
    if p.is_null() {
        Err(AH_NULL_POINTER)
    } else if !p.is_aligned() {
        Err(AH_MISALIGNED)
    } else {
        Ok(())
    }
}

// Establish whether even a failure may write to output. Check the complete
// declared ranges, including misaligned inputs and any extra trailing samples.
fn check_output(
    stream: *mut Processor,
    input: *const f32,
    input_len: usize,
    output: *mut f32,
    output_len: usize,
) -> Result<(), u32> {
    if input_len > MAX_SAMPLES || output_len > MAX_SAMPLES {
        return Err(AH_SPAN_TOO_LARGE);
    }
    let state = span::<Processor>(stream.addr(), 1)?;
    let src = span::<f32>(input.addr(), input_len)?;
    let dst = span::<f32>(output.addr(), output_len)?;
    check_pointer(output)?;
    if overlaps(&src, &dst) || overlaps(&state, &dst) || overlaps(&state, &src) {
        return Err(AH_OVERLAP);
    }
    Ok(())
}

/// Process one block, clearing only a trusted output on failure.
///
/// # Safety
/// For pointers passing the structural checks, the caller guarantees a live,
/// exclusive handle from either constructor and initialized contiguous arrays
/// covering the declared spans. Input stays immutable and output exclusive
/// until return. Rejected null, misaligned or overlapping ranges are never
/// dereferenced. Address arithmetic cannot establish allocation or lifetime.
// SAFETY: This is the unique definition of the header's ah_process symbol.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ah_process(
    stream: *mut Processor,
    frames: u32,
    input: *const f32,
    input_len: usize,
    output: *mut f32,
    output_len: usize,
) -> ProcessResult {
    if let Err(code) = check_output(stream, input, input_len, output, output_len) {
        return ProcessResult::failure(code);
    }

    let reject = |code| {
        // SAFETY: check_output proved alignment, size and separation. The
        // caller provides writable storage. All-zero bits encode +0.0f32.
        unsafe { output.write_bytes(0, output_len) };
        ProcessResult::failure(code)
    };
    if let Err(code) = check_pointer(stream).and_then(|()| check_pointer(input)) {
        return reject(code);
    }

    // SAFETY: Checked non-null, aligned and disjoint. The caller serializes
    // access to this live Box allocation and retains it until return.
    let stream = unsafe { &mut *stream };
    if let Err(error) = stream.format.validate_block(frames, input_len, output_len) {
        return reject(status(error));
    }

    // SAFETY: Both spans are aligned, non-null, bounded, non-wrapping and
    // disjoint from each other and the handle. The caller guarantees live
    // initialized storage, immutable input and exclusive output for the call.
    let (src, dst) = unsafe {
        (
            slice::from_raw_parts(input, input_len),
            slice::from_raw_parts_mut(output, output_len),
        )
    };
    let result = match &mut stream.unity {
        Some(bank) => bank.process(frames, src, dst),
        None => stream.format.process(frames, src, dst),
    };
    match result {
        Ok(frames) => ProcessResult {
            status: AH_OK,
            frames,
        },
        Err(error) => ProcessResult::failure(status(error)),
    }
}

/// # Safety
/// A non-null aligned handle must be a live, exclusive result of either constructor.
// SAFETY: This is the unique definition of the header's ah_reset symbol.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ah_reset(stream: *mut Processor) -> u32 {
    if let Err(code) = check_pointer(stream) {
        return code;
    }
    // SAFETY: Pointer checks above and the caller's exclusive handle contract.
    let stream = unsafe { &mut *stream };
    stream.format.reset();
    if let Some(bank) = &mut stream.unity {
        bank.reset();
    }
    AH_OK
}

/// # Safety
/// Pass null or a live, exclusive constructor result exactly once. No
/// pointer to the handle may be used after destruction.
// SAFETY: This is the unique definition of the header's ah_destroy symbol.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ah_destroy(stream: *mut Processor) {
    if check_pointer(stream).is_ok() {
        // SAFETY: The caller returns sole ownership of the constructor's Box.
        unsafe { drop(Box::from_raw(stream)) };
    }
}

#[test]
fn span_arithmetic_rejects_overflow_without_forming_pointers() {
    assert_eq!(span::<f32>(4, usize::MAX), Err(AH_OVERFLOW));
    assert_eq!(span::<u8>(1, isize::MAX as usize + 1), Err(AH_OVERFLOW));
    assert_eq!(span::<f32>(usize::MAX - 3, 1), Err(AH_OVERFLOW));
    assert_eq!(
        span::<f32>(usize::MAX - 4, 1),
        Ok(usize::MAX - 4..usize::MAX)
    );
    assert_eq!(span::<f32>(0, MAX_SAMPLES), Ok(0..0));
    assert!(!overlaps(&(4..12), &(8..8)));
}

#[cfg(test)]
mod tests;
