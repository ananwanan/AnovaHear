//! Unpaced host measurements. Run in Release with an optional new trace directory.

#![forbid(unsafe_code)]

use anovahear_core::{Channel, Error, FrequencyCompression, MAX_SAMPLES, Multiband, Stream};
use std::fs::{self, File};
use std::hint::black_box;
use std::io::{self, BufWriter, Write};
use std::path::PathBuf;
use std::time::Instant;

const WARMUP: usize = 24_000;
const FRAMES: usize = 30 * 48_000;

fn measure<S>(
    mode: &str,
    block: u32,
    mut stream: S,
    process: impl Fn(&mut S, u32, &[f32], &mut [f32]) -> Result<u32, Error>,
    fixture: &[f32],
    raw: &mut Option<BufWriter<File>>,
) -> io::Result<()> {
    let samples = block as usize * 2;
    let output = &mut [0.0; MAX_SAMPLES][..samples];
    let (warmup, measured) = fixture.split_at(2 * WARMUP);
    for input in warmup.chunks_exact(samples) {
        assert_eq!(process(&mut stream, block, input, output), Ok(block));
        black_box(&*output);
    }

    let calls = FRAMES / block as usize;
    let mut times = Vec::with_capacity(calls);
    let run = Instant::now();
    for input in measured.chunks_exact(samples) {
        let start = Instant::now();
        let result = process(
            &mut stream,
            block,
            black_box(input),
            black_box(&mut *output),
        );
        let elapsed = start.elapsed();
        black_box(&*output);
        assert_eq!(result, Ok(block));
        times.push(elapsed.as_nanos());
    }
    let wall_ns = run.elapsed().as_nanos();
    assert_eq!(times.len(), calls);
    if let Some(file) = raw {
        for (index, ns) in times.iter().enumerate() {
            writeln!(file, "{mode},{block},{index},{ns}")?;
        }
        file.flush()?;
    }

    // Match the nearest-rank convention and strict deadline in the M2 trace.
    times.sort_unstable();
    let percentile = |p: usize| times[(p * calls).div_ceil(100) - 1];
    let period = u128::from(block) * 1_000_000_000 / 48_000;
    let misses = calls - times.partition_point(|&ns| ns < period);
    writeln!(
        io::stdout().lock(),
        "{mode},{block},{calls},{FRAMES},{},{wall_ns},{},{},{},{},{period},{misses},{}",
        measured.len(),
        percentile(50),
        percentile(95),
        percentile(99),
        percentile(100),
        size_of::<S>()
    )
}

fn main() -> io::Result<()> {
    let mut args = std::env::args_os().skip(1);
    let mut raw = match (args.next(), args.next()) {
        (None, None) => None,
        (Some(dir), None) => {
            let dir = PathBuf::from(dir);
            fs::create_dir(&dir)?;
            let mut file = BufWriter::new(File::create_new(dir.join("blocks.csv"))?);
            writeln!(file, "mode,block_frames,index,elapsed_ns")?;
            Some(file)
        }
        _ => return Err(io::Error::other("usage: timing [new-directory]")),
    };

    // Generate interleaved stereo noise once for all runs.
    let mut seed = 0x4148_0003_u32;
    let fixture: Vec<_> = (0..2 * (WARMUP + FRAMES))
        .map(|_| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 16) as f32 / 32768.0 - 1.0
        })
        .collect();
    writeln!(
        io::stdout().lock(),
        "mode,block_frames,calls,frames,samples,wall_ns,p50_ns,p95_ns,p99_ns,worst_ns,period_ns,misses,state_bytes"
    )?;
    for block in [48, 96] {
        measure(
            "bypass",
            block,
            Stream::new(48_000, 2).unwrap(),
            Stream::process,
            &fixture,
            &mut raw,
        )?;
        for (mode, channel) in [("unity", Channel::UNITY), ("wdrc", Channel::SYNTHETIC)] {
            let stream = Multiband::new(48_000, &[channel; 2], 3000.0).unwrap();
            measure(mode, block, stream, Multiband::process, &fixture, &mut raw)?;
        }
        measure(
            "nfc",
            block,
            FrequencyCompression::new(48_000, 2, 3000.0, 2.0).unwrap(),
            FrequencyCompression::process,
            &fixture,
            &mut raw,
        )?;
    }
    Ok(())
}
