//! Offline M2 measurements on simultaneous instrument channels. No device I/O.

use crate::{invalid, wav};
use serde_json::{Value, json};
use std::fs::File;
use std::io::{self, BufReader, BufWriter, Read, Write};
use std::path::Path;

const TRIALS: usize = 5;
const SLOT: usize = 12_000;
const FRAMES: usize = SLOT * TRIALS;
const OFFSET: usize = 1_200;
const ALIGNMENT: usize = 960;
const MAX_DELAY: usize = 7_200;
const GUARD: usize = 96;
const BURST: usize = 512;
const SEED: u32 = 0x4148_4d32;

// The reference search and every subsequent return window fit in one slot.
const _: () = assert!(OFFSET > ALIGNMENT + GUARD);
const _: () = assert!(OFFSET + ALIGNMENT + MAX_DELAY + GUARD + BURST <= SLOT);

fn probes() -> impl Iterator<Item = [i16; BURST]> {
    let mut state = SEED;
    (0..TRIALS).map(move |_| {
        std::array::from_fn(|_| {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            if state >> 31 == 0 { -2048 } else { 2048 }
        })
    })
}

pub(crate) fn generate(path: &Path, simulation: Option<(usize, i16)>) -> io::Result<()> {
    if let Some((delay, divisor)) = simulation
        && (delay > MAX_DELAY || !(1..=64).contains(&divisor))
    {
        return Err(invalid("expected 0..7200 frames and a divisor of 1..64"));
    }
    let mut output = BufWriter::new(File::create_new(path)?);
    wav::write_header(
        &mut output,
        wav::Format {
            channels: if simulation.is_some() { 2 } else { 1 },
            frames: FRAMES as u32,
        },
    )?;
    for probe in probes() {
        let mut slot = [0_i16; SLOT];
        slot[OFFSET..OFFSET + BURST].copy_from_slice(&probe);
        for (i, sample) in slot.iter().enumerate() {
            output.write_all(&sample.to_le_bytes())?;
            if let Some((delay, divisor)) = simulation {
                let returned = if i < delay {
                    0
                } else {
                    slot[i - delay] / divisor
                };
                output.write_all(&returned.to_le_bytes())?;
            }
        }
    }
    output.flush()
}

struct Peak {
    frame: usize,
    score: f64,
    runner_up: f64,
    dbfs: f64,
}

impl Peak {
    fn record(&self) -> Value {
        json!({
            "frame_in_slot": self.frame, "correlation": self.score,
            "runner_up_abs": self.runner_up, "rms_dbfs": self.dbfs,
        })
    }
}

// Normalized cross-correlation. Remove the local mean only for alignment.
// Search absolute scores so an inverted route retains its signed result.
fn locate(
    template: &[i16],
    samples: &[i16],
    first: usize,
    last: usize,
    trial: usize,
    channel: &str,
) -> io::Result<Peak> {
    let n = BURST as f64;
    let mean = template.iter().map(|&x| f64::from(x)).sum::<f64>() / n;
    let centered: Vec<_> = template.iter().map(|&x| f64::from(x) - mean).collect();
    let energy = centered.iter().map(|x| x * x).sum::<f64>();
    let mut scores = Vec::with_capacity(last - first + 1);
    for frame in first..=last {
        let mut sum = 0.0;
        let mut squares = 0.0;
        let mut dot = 0.0;
        for (x, &sample) in centered.iter().zip(&samples[frame..frame + BURST]) {
            let y = f64::from(sample);
            sum += y;
            squares += y * y;
            dot += x * y;
        }
        let norm = energy * (squares - sum * sum / n);
        let score = if norm > 0.0 { dot / norm.sqrt() } else { 0.0 };
        scores.push((frame, score, squares));
    }
    let &(frame, score, squares) = scores
        .iter()
        .max_by(|a, b| a.1.abs().total_cmp(&b.1.abs()))
        .expect("a reference and a return search both span multiple frames");
    let runner_up = scores
        .iter()
        .filter(|(i, ..)| i.abs_diff(frame) > 2)
        .map(|(_, r, _)| r.abs())
        .fold(0.0, f64::max);
    if score.abs() < 0.40 || runner_up >= score.abs() * 0.8 {
        return Err(io::Error::other(format!(
            "trial {trial} {channel}: weak or ambiguous peak ({score:.4}, runner-up {runner_up:.4})"
        )));
    }
    let dbfs = 10.0 * (squares / n / 32768.0_f64.powi(2)).log10();
    Ok(Peak {
        frame,
        score,
        runner_up,
        dbfs,
    })
}

struct Trial {
    reference: Peak,
    returned: Peak,
}

impl Trial {
    fn lag(&self) -> i32 {
        self.returned.frame as i32 - self.reference.frame as i32
    }

    fn gain_db(&self) -> f64 {
        self.returned.dbfs - self.reference.dbfs
    }

    fn record(&self) -> Value {
        json!({
            "reference": self.reference.record(), "return": self.returned.record(),
            "raw_delay_frames": self.lag(), "return_minus_reference_db": self.gain_db(),
        })
    }
}

fn analyze(path: &Path) -> io::Result<Vec<Trial>> {
    if !path.metadata()?.is_file() {
        return Err(invalid("expected a regular WAV file"));
    }
    let mut input = BufReader::new(File::open(path)?);
    let format = wav::read_header(&mut input)?;
    if format.channels != 2 || format.frames as usize != FRAMES {
        return Err(invalid("expected a 60000-frame stereo probe capture"));
    }
    let mut trials = Vec::with_capacity(TRIALS);
    let mut buf = vec![0; SLOT * 4];
    let mut left = vec![0; SLOT];
    let mut right = vec![0; SLOT];
    for (index, probe) in probes().enumerate() {
        input.read_exact(&mut buf)?;
        for (i, frame) in buf.as_chunks::<4>().0.iter().enumerate() {
            left[i] = i16::from_le_bytes([frame[0], frame[1]]);
            right[i] = i16::from_le_bytes([frame[2], frame[3]]);
        }
        if left
            .iter()
            .chain(&right)
            .any(|&x| matches!(x, i16::MIN | i16::MAX))
        {
            return Err(invalid("full-scale code in instrument capture"));
        }
        let reference = locate(
            &probe,
            &left,
            OFFSET - ALIGNMENT,
            OFFSET + ALIGNMENT,
            index + 1,
            "reference",
        )?;
        let start = reference.frame;
        let returned = locate(
            &left[start..start + BURST],
            &right,
            start - GUARD,
            start + MAX_DELAY + GUARD,
            index + 1,
            "return",
        )?;
        trials.push(Trial {
            reference,
            returned,
        });
    }
    Ok(trials)
}

pub(crate) fn calibrate(path: &Path) -> io::Result<Value> {
    let trials = analyze(path)?;
    let mut lags: Vec<_> = trials.iter().map(Trial::lag).collect();
    lags.sort_unstable();
    if lags[0] < -48 || lags[TRIALS - 1] > 48 || lags[TRIALS - 1] - lags[0] > 1 {
        return Err(invalid(
            "recorder skew exceeds ±48 frames or varies by more than one frame",
        ));
    }
    Ok(json!({
        "probe_seed": SEED, "rate_hz": 48000, "calibration_frames": lags[TRIALS / 2],
        "trials": trials.iter().map(Trial::record).collect::<Vec<_>>(),
    }))
}

pub(crate) fn delay(path: &Path, skew: i32) -> io::Result<Value> {
    if !(-48..=48).contains(&skew) {
        return Err(invalid("expected recorder skew in -48..48 frames"));
    }
    let trials = analyze(path)?;
    let mut corrected: Vec<_> = trials.iter().map(|trial| trial.lag() - skew).collect();
    corrected.sort_unstable();
    let worst = corrected[TRIALS - 1];
    if corrected[0] < 0 || worst > MAX_DELAY as i32 {
        return Err(invalid("calibrated lag outside 0..7200 frames"));
    }
    let worst_ms = f64::from(worst) / 48.0;
    let records: Vec<_> = trials
        .iter()
        .map(|trial| {
            let mut record = trial.record();
            record["corrected_delay_frames"] = json!(trial.lag() - skew);
            record["corrected_delay_ms"] = json!(f64::from(trial.lag() - skew) / 48.0);
            record
        })
        .collect();
    Ok(json!({
        "probe_seed": SEED, "rate_hz": 48000, "calibration_frames": skew,
        "trials": records, "last_minus_first_frames": trials[TRIALS - 1].lag() - trials[0].lag(),
        "range_frames": worst - corrected[0],
        "median_ms": f64::from(corrected[TRIALS / 2]) / 48.0, "worst_ms": worst_ms,
        "excess_over_5_ms": (worst_ms - 5.0).max(0.0),
        "excess_over_10_ms": (worst_ms - 10.0).max(0.0),
    }))
}

pub(crate) fn placement(listener: &Path, speaker: &Path) -> io::Result<Value> {
    let listener = analyze(listener)?;
    let speaker = analyze(speaker)?;
    let mut deltas = Vec::with_capacity(TRIALS);
    let mut records = Vec::with_capacity(TRIALS);
    for (a, b) in listener.iter().zip(&speaker) {
        if (b.reference.dbfs - a.reference.dbfs).abs() > 0.5 {
            return Err(invalid("paired source levels differ by more than 0.5 dB"));
        }
        let delta = b.gain_db() - a.gain_db();
        deltas.push(delta);
        records.push(json!({
            "listener": a.record(), "speaker": b.record(), "speaker_minus_listener_db": delta,
        }));
    }
    deltas.sort_by(f64::total_cmp);
    Ok(json!({
        "probe_seed": SEED, "rate_hz": 48000, "trials": records,
        "median_speaker_minus_listener_db": deltas[TRIALS / 2],
    }))
}
