//! Generated comparisons only. No endpoint, caller PCM or persistent state.

use super::{AH_INVALID_CONFIG, AH_OK};
use anovahear_core::{
    Channel, DELAY_FRAMES, Enhancer, FrequencyCompression, Multiband, NFC_DELAY_FRAMES, Stream,
};
use std::f32::consts::TAU;

const WINDOW: usize = 1024;

#[repr(C)]
pub struct Comparison {
    status: u32,
    delay: u32,
    reference: [f32; WINDOW],
    candidate: [f32; WINDOW],
}

// SAFETY: Sole definition of the fixed-size, by-value C export in mobile_lab.h.
// All u32 inputs are valid to inspect. No caller pointers or unwinding.
#[unsafe(no_mangle)]
pub extern "C" fn ah_mobile_compare(scene: u32, mode: u32) -> Comparison {
    compare(scene, mode).unwrap_or(Comparison {
        status: AH_INVALID_CONFIG,
        delay: 0,
        reference: [0.0; WINDOW],
        candidate: [0.0; WINDOW],
    })
}

fn compare(scene: u32, mode: u32) -> Option<Comparison> {
    if scene > 2 || mode > 4 {
        return None;
    }
    let mut seed = 0x4148_0076_u32;
    let input: [f32; 3072] = std::array::from_fn(|i| {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        let noise = ((seed >> 16) as f32 - 32768.0) / 32768.0;
        let tone = |hz: f32| (TAU * i as f32 * hz / 48000.0_f32).sin();
        let voice = 0.04 * tone(750.0) + 0.02 * tone(6000.0);
        match scene {
            0 => 0.01 * tone(1500.0),
            1 => voice,
            _ => voice + noise * 0.06,
        }
    });
    let mut baseline = Stream::new(48000, 1).ok()?;
    let settings = if mode == 2 {
        Channel::SYNTHETIC
    } else {
        Channel::UNITY
    };
    let mut bank = Multiband::new(48000, &[settings], 3000.0).ok()?;
    let mut nfc = FrequencyCompression::new(48000, 1, 3000.0, 2.0).ok()?;
    let mut denoise = Enhancer::new(48000, 1, None).ok()?;
    let delay = match mode {
        1 | 2 => DELAY_FRAMES,
        3 => NFC_DELAY_FRAMES,
        _ => 0,
    };
    let mut output = [0.0; 3072];
    for (src, dst) in input
        .as_chunks::<48>()
        .0
        .iter()
        .zip(output.as_chunks_mut::<48>().0)
    {
        match mode {
            0 => baseline.process(48, src, dst),
            1 | 2 => bank.process(48, src, dst),
            3 => nfc.process(48, src, dst),
            _ => denoise.process(48, src, dst),
        }
        .ok()?;
    }
    Some(Comparison {
        status: AH_OK,
        delay: delay as u32,
        reference: input[WINDOW..2 * WINDOW].try_into().ok()?,
        candidate: output[WINDOW + delay..2 * WINDOW + delay].try_into().ok()?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_scene_restarts_and_aligns_to_the_same_reference() {
        for scene in 0..3 {
            let bypass = ah_mobile_compare(scene, 0);
            assert_eq!(bypass.status, AH_OK);
            assert_eq!(
                bypass.reference.map(f32::to_bits),
                bypass.candidate.map(f32::to_bits)
            );
            for (mode, delay) in [0, 32, 32, 512, 0].into_iter().enumerate() {
                let c = ah_mobile_compare(scene, mode as u32);
                assert_eq!((c.status, c.delay), (AH_OK, delay));
                assert_eq!(bypass.reference, c.reference);
                assert!(c.candidate.iter().all(|s| s.is_finite()));
                assert_eq!(c.candidate, ah_mobile_compare(scene, mode as u32).candidate);
                if mode == 1 {
                    let errors: [f32; WINDOW] =
                        std::array::from_fn(|i| c.reference[i] - c.candidate[i]);
                    assert!(errors.iter().all(|e| e.abs() <= 1e-6));
                    assert!(errors.iter().map(|e| e * e).sum::<f32>() / WINDOW as f32 <= 1e-14);
                } else if mode > 1 && scene == 2 {
                    assert_ne!(c.reference, c.candidate);
                }
            }
        }
    }

    #[test]
    fn unknown_requests_return_no_data() {
        for (scene, mode) in [(3, 0), (0, 5), (u32::MAX, u32::MAX)] {
            let c = ah_mobile_compare(scene, mode);
            assert_eq!(c.status, AH_INVALID_CONFIG);
            assert_eq!(c.reference, [0.0; WINDOW]);
            assert_eq!(c.candidate, [0.0; WINDOW]);
        }
    }
}
