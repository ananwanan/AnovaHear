//! Render packets are exclusive, in-place spans with a separate route lifetime.

use super::{AH_OK, AH_OVERLAP, AH_SPAN_TOO_LARGE, check_pointer, overlaps, span, status};
use anovahear_core::{OutputProtection, ProtectionError};
use std::{ops::Range, ptr, slice};

const AH_MUTED: u32 = 11;
const AH_OVERLOAD: u32 = 12;

#[repr(C)]
pub struct ProtectionCreateResult {
    pub status: u32,
    pub protection: *mut OutputProtection,
}

#[repr(C)]
pub struct ProtectionResult {
    pub status: u32,
    pub limited: u32,
}

impl ProtectionResult {
    fn failure(status: u32) -> Self {
        Self { status, limited: 0 }
    }
}

// SAFETY: Unique definition of the header's ah_protection_create symbol.
#[unsafe(no_mangle)]
pub extern "C" fn ah_protection_create(sample_rate: u32, channels: u32) -> ProtectionCreateResult {
    match OutputProtection::new(sample_rate, channels) {
        Ok(protection) => ProtectionCreateResult {
            status: AH_OK,
            protection: Box::into_raw(Box::new(protection)),
        },
        Err(error) => ProtectionCreateResult {
            status: status(error),
            protection: ptr::null_mut(),
        },
    }
}

/// # Safety
/// A non-null aligned handle must be a live, exclusive ah_protection_create result.
// SAFETY: Unique definition of the header's ah_protection_arm symbol.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ah_protection_arm(protection: *mut OutputProtection) -> u32 {
    if let Err(code) = check_pointer(protection) {
        return code;
    }
    // SAFETY: Checked alignment and null. The caller serializes the live handle.
    if unsafe { (*protection).arm() } {
        AH_OK
    } else {
        AH_MUTED
    }
}

/// # Safety
/// A non-null aligned handle must be a live, exclusive ah_protection_create result.
// SAFETY: Unique definition of the header's ah_protection_mute symbol.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ah_protection_mute(protection: *mut OutputProtection) -> u32 {
    if let Err(code) = check_pointer(protection) {
        return code;
    }
    // SAFETY: Checked alignment and null. The caller serializes the live handle.
    unsafe { (*protection).mute() };
    AH_OK
}

fn check_packet(state: &Range<usize>, samples: *mut f32, samples_len: usize) -> Result<(), u32> {
    if samples_len > 2 * OutputProtection::MAX_FRAMES as usize {
        return Err(AH_SPAN_TOO_LARGE);
    }
    let packet = span::<f32>(samples.addr(), samples_len)?;
    check_pointer(samples)?;
    if overlaps(state, &packet) {
        return Err(AH_OVERLAP);
    }
    Ok(())
}

/// # Safety
/// A non-null aligned handle must be live and exclusive even when rejecting
/// a bad packet. If the packet passes structural checks, the caller provides
/// exclusive, contiguous, initialized floats covering the declared span
/// throughout the call, including when the handle is null or misaligned.
// SAFETY: Unique definition of the header's ah_protection_process symbol.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ah_protection_process(
    protection: *mut OutputProtection,
    frames: u32,
    samples: *mut f32,
    samples_len: usize,
) -> ProtectionResult {
    let state = match span::<OutputProtection>(protection.addr(), 1) {
        Ok(state) => state,
        Err(code) => return ProtectionResult::failure(code),
    };
    if let Err(code) = check_packet(&state, samples, samples_len) {
        // SAFETY: The caller still owns the exclusive handle. Mute checks
        // null and alignment. Never dereference the rejected packet pointer.
        unsafe { ah_protection_mute(protection) };
        return ProtectionResult::failure(code);
    }
    // SAFETY: The checked packet is aligned, non-null, bounded, non-wrapping
    // and disjoint from the handle. The caller guarantees exclusive storage.
    let packet = unsafe { slice::from_raw_parts_mut(samples, samples_len) };
    if let Err(code) = check_pointer(protection) {
        packet.fill(0.0);
        return ProtectionResult::failure(code);
    }
    // SAFETY: Alignment, separation and null checks above. The owner keeps
    // the allocation live and serializes access for this entire call.
    let protection = unsafe { &mut *protection };
    match protection.process(frames, packet) {
        Ok(limited) => ProtectionResult {
            status: AH_OK,
            limited,
        },
        Err(error) => ProtectionResult::failure(match error {
            ProtectionError::Muted => AH_MUTED,
            ProtectionError::Invalid(error) => status(error),
            ProtectionError::Overload => AH_OVERLOAD,
        }),
    }
}

/// # Safety
/// Return a live handle once, off the audio thread. Null is a no-op.
// SAFETY: Unique definition of the header's ah_protection_destroy symbol.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ah_protection_destroy(protection: *mut OutputProtection) {
    if check_pointer(protection).is_ok() {
        // SAFETY: The owner transfers back the original exclusive allocation.
        unsafe { drop(Box::from_raw(protection)) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        AH_INVALID_LENGTH, AH_INVALID_SAMPLE, AH_MISALIGNED, AH_NULL_POINTER, AH_OVERFLOW,
        AH_UNSUPPORTED_FRAMES,
    };

    #[test]
    fn invalid_handles_clear_only_a_trusted_packet() {
        let mut storage = [0_u64; 4];
        let misaligned = storage.as_mut_ptr().wrapping_byte_add(1).cast();
        for (handle, code) in [
            (ptr::null_mut(), AH_NULL_POINTER),
            (misaligned, AH_MISALIGNED),
        ] {
            let mut packet = [0.5; 4];
            // SAFETY: Both invalid handle shapes are explicitly rejected
            // before access. The center two samples are disjoint and live.
            unsafe {
                assert_eq!(ah_protection_arm(handle), code);
                assert_eq!(ah_protection_mute(handle), code);
                let result = ah_protection_process(handle, 1, packet.as_mut_ptr().add(1), 2);
                assert_eq!((result.status, result.limited), (code, 0));
            }
            assert_eq!(
                packet.map(f32::to_bits),
                [0.5_f32, 0.0, 0.0, 0.5].map(f32::to_bits)
            );
        }
        assert_eq!(storage, [0; 4]);
        // SAFETY: Null destruction is explicitly allowed.
        unsafe { ah_protection_destroy(ptr::null_mut()) };
    }

    #[test]
    fn malformed_packets_latch_without_writing_through_untrusted_spans() {
        const OVERSIZED: usize = 2 * OutputProtection::MAX_FRAMES as usize + 1;
        for (frames, len, code, clear) in [
            (1, 2, AH_NULL_POINTER, false),
            (1, 2, AH_MISALIGNED, false),
            (1, 2, AH_OVERLAP, false),
            (1, OVERSIZED, AH_SPAN_TOO_LARGE, false),
            (0, 2, AH_UNSUPPORTED_FRAMES, true),
            (u32::MAX, 2, AH_OVERFLOW, true),
            (1, 0, AH_INVALID_LENGTH, true),
            (1, 3, AH_INVALID_LENGTH, true),
            (2, 4, AH_INVALID_SAMPLE, true),
        ] {
            let created = ah_protection_create(48_000, 2);
            let handle = created.protection;
            assert!(created.status == AH_OK && !handle.is_null());
            let mut storage = [0.75; OVERSIZED + 2];
            if code == AH_INVALID_SAMPLE {
                storage[len] = f32::NEG_INFINITY;
            }
            let mut expected = storage;
            if clear {
                expected[1..1 + len].fill(0.0);
            }
            let start = storage.as_mut_ptr().wrapping_add(1);
            let packet = match code {
                AH_NULL_POINTER => ptr::null_mut(),
                AH_MISALIGNED => start.wrapping_byte_add(1),
                AH_OVERLAP => handle.cast(),
                _ => start,
            };
            // SAFETY: Handle ownership is exclusive, including for overlap
            // rejection. Invalid packet addresses are raw pointers only.
            // The array covers all declared lengths with sentinels.
            unsafe {
                assert_eq!(ah_protection_arm(handle), AH_OK);
                let result = ah_protection_process(handle, frames, packet, len);
                assert_eq!((result.status, result.limited), (code, 0));
                assert!(
                    storage
                        .iter()
                        .zip(expected)
                        .all(|(a, b)| a.to_bits() == b.to_bits())
                );
                let mut next = [0.5; 2];
                let stopped = ah_protection_process(handle, 1, next.as_mut_ptr(), 2);
                assert_eq!((stopped.status, stopped.limited), (AH_MUTED, 0));
                assert_eq!(next.map(f32::to_bits), [0; 2]);
                assert_eq!(ah_protection_arm(handle), AH_MUTED);
                ah_protection_destroy(handle);
            }
        }
    }
}
