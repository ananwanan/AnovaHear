//! Host-only, offline PCM experiments. No device or playback path.

#![forbid(unsafe_code)]

mod inspect;
mod measure;
mod runner;
mod wav;

use std::ffi::OsString;
use std::io::{self, ErrorKind, Write};
use std::path::Path;
use std::process::ExitCode;

const USAGE: &str = "\
AnovaHear offline lab (48 kHz mono/stereo PCM16 WAV)

  anovahear-lab tone <new.wav>
  anovahear-lab run <input.wav> <new-directory> --source generated|licensed
                    [--block-frames 48|96] [--start-frame N]
                    [--mode bypass|unity|wdrc|nfc|denoise|model] [--crossover-hz N]
                    [--transition-hz N] [--ratio R] [--model-file PATH]
  anovahear-lab probe <new.wav>
  anovahear-lab synthetic <new.wav> <delay-frames> <attenuation-divisor>
  anovahear-lab calibrate <split.wav>
  anovahear-lab delay <stereo.wav> <signed-calibration-frames>
  anovahear-lab placement <listener.wav> <speaker.wav>

tone writes a generated 1500 Hz mono fixture. run saves a WAV, a JSON manifest,
inspection.svg and two CSV files. Defaults are bypass, 48 frames per call and
inspection from frame 0. Use only generated or permitted material.
unity and wdrc require generated input and accept a crossover in whole Hz
from 1500 through 10000 (default 3000). nfc applies nonlinear frequency
compression with a transition in whole Hz from 1500 through 10000 (default
3000) and a ratio greater than 1 and at most 4 (default 2).
denoise applies deterministic noise reduction. model uses a local AHM1 gain
table and falls back to denoise if absent or invalid. Keep output offline.
probe writes five mono test bursts. synthetic creates a stereo simulation.
calibrate, delay and placement analyze simultaneous reference and return captures
as described in docs/M2-MEASURE.md. Isolated instruments only.";

fn invalid(message: &'static str) -> io::Error {
    io::Error::new(ErrorKind::InvalidInput, message)
}

fn integer<T: std::str::FromStr>(arg: &OsString) -> io::Result<T> {
    arg.to_str()
        .and_then(|s| s.parse().ok())
        .ok_or_else(|| invalid("expected an integer"))
}

fn settings(args: &[OsString]) -> io::Result<runner::Settings<'_>> {
    let mut source = None;
    let mut block = None;
    let mut start = None;
    let mut mode = None;
    let mut crossover = None;
    let mut transition = None;
    let mut ratio = None;
    let mut model_file = None;
    for pair in args.chunks(2) {
        let value = pair
            .get(1)
            .ok_or_else(|| invalid("expected a value after each option"))?;
        if pair[0] == "--model-file" && model_file.is_none() {
            if value.is_empty() {
                return Err(invalid("expected a model file path"));
            }
            model_file = Some(Path::new(value));
            continue;
        }
        let value = value
            .to_str()
            .ok_or_else(|| invalid("invalid option value"))?;
        match pair[0].to_str() {
            Some("--source") if source.is_none() => {
                source = Some(match value {
                    "generated" => "generated",
                    "licensed" => "licensed",
                    _ => return Err(invalid("source must be generated or licensed")),
                })
            }
            Some("--block-frames") if block.is_none() => {
                block = Some(match value {
                    "48" => 48,
                    "96" => 96,
                    _ => return Err(invalid("block size must be 48 or 96 frames")),
                })
            }
            Some("--start-frame") if start.is_none() => {
                start = Some(
                    value
                        .parse()
                        .map_err(|_| invalid("expected a nonnegative frame index"))?,
                );
            }
            Some("--mode") if mode.is_none() => mode = Some(value),
            Some("--crossover-hz") if crossover.is_none() => {
                crossover = Some(value.parse().map_err(|_| invalid("expected whole Hz"))?);
            }
            Some("--transition-hz") if transition.is_none() => {
                transition = Some(value.parse().map_err(|_| invalid("expected whole Hz"))?);
            }
            Some("--ratio") if ratio.is_none() => {
                ratio = Some(
                    value
                        .parse()
                        .map_err(|_| invalid("expected a numeric ratio"))?,
                );
            }
            _ => return Err(invalid("unknown or repeated option")),
        }
    }
    let source = source.ok_or_else(|| invalid("declare --source generated or licensed"))?;
    let mode = mode.unwrap_or("bypass");
    if model_file.is_some() && mode != "model" {
        return Err(invalid("--model-file requires model"));
    }
    if crossover.is_some() && !matches!(mode, "unity" | "wdrc") {
        return Err(invalid("--crossover-hz requires unity or wdrc"));
    }
    let mode = match mode {
        "nfc" => runner::Mode::Nfc {
            transition_hz: transition.unwrap_or(3000),
            ratio: ratio.unwrap_or(2.0),
        },
        _ if transition.is_some() || ratio.is_some() => {
            return Err(invalid("--transition-hz and --ratio require nfc"));
        }
        "bypass" => runner::Mode::Bypass,
        "denoise" => runner::Mode::Denoise,
        "model" => runner::Mode::Model(model_file),
        "unity" | "wdrc" if source != "generated" => {
            return Err(invalid("unity and wdrc require generated input"));
        }
        "unity" => runner::Mode::Unity(crossover.unwrap_or(3000)),
        "wdrc" => runner::Mode::Wdrc(crossover.unwrap_or(3000)),
        _ => {
            return Err(invalid(
                "mode must be bypass, unity, wdrc, nfc, denoise or model",
            ));
        }
    };
    Ok(runner::Settings {
        source,
        mode,
        block_frames: block.unwrap_or(48),
        start_frame: start.unwrap_or(0),
    })
}

fn execute(args: &[OsString]) -> io::Result<()> {
    let help = |arg: &OsString| arg == "--help" || arg == "-h";
    match args {
        [cmd] if help(cmd) => writeln!(io::stdout().lock(), "{USAGE}")?,
        [cmd, arg]
            if matches!(
                cmd.to_str(),
                Some("tone" | "run" | "probe" | "synthetic" | "calibrate" | "delay" | "placement")
            ) && help(arg) =>
        {
            writeln!(io::stdout().lock(), "{USAGE}")?;
        }
        [cmd, path] if cmd == "tone" => runner::tone(Path::new(path))?,
        [cmd, input, dir, options @ ..] if cmd == "run" => {
            runner::run(Path::new(input), Path::new(dir), settings(options)?)?;
        }
        [cmd, path] if cmd == "probe" => measure::generate(Path::new(path), None)?,
        [cmd, path, lag, divisor] if cmd == "synthetic" => {
            measure::generate(Path::new(path), Some((integer(lag)?, integer(divisor)?)))?;
        }
        [cmd, path] if cmd == "calibrate" => {
            let result = measure::calibrate(Path::new(path))?;
            writeln!(io::stdout().lock(), "{result:#}")?;
        }
        [cmd, path, skew] if cmd == "delay" => {
            let result = measure::delay(Path::new(path), integer(skew)?)?;
            writeln!(io::stdout().lock(), "{result:#}")?;
        }
        [cmd, listener, speaker] if cmd == "placement" => {
            let result = measure::placement(Path::new(listener), Path::new(speaker))?;
            writeln!(io::stdout().lock(), "{result:#}")?;
        }
        _ => return Err(invalid(USAGE)),
    }
    Ok(())
}

fn main() -> ExitCode {
    match execute(&std::env::args_os().skip(1).collect::<Vec<_>>()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            // File system errors can carry private paths. Only show our own
            // validation errors verbatim and keep OS diagnostics categorical.
            if error.raw_os_error().is_some() {
                let _ = writeln!(io::stderr().lock(), "anovahear-lab: {}", error.kind());
            } else {
                let _ = writeln!(io::stderr().lock(), "anovahear-lab: {error}");
            }
            ExitCode::FAILURE
        }
    }
}
