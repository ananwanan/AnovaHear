//! Host-only, offline PCM experiments. No device or playback path.

#![forbid(unsafe_code)]

mod inspect;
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

tone writes a generated 1500 Hz mono fixture. run saves a bypass WAV, a JSON
manifest, inspection.svg and two CSV files. Defaults are 48 frames per call
and inspection from frame 0. Use only generated or permitted material.";

fn invalid(message: &'static str) -> io::Error {
    io::Error::new(ErrorKind::InvalidInput, message)
}

fn settings(args: &[OsString]) -> io::Result<runner::Settings> {
    let mut source = None;
    let mut block = None;
    let mut start = None;
    for pair in args.chunks(2) {
        let value = pair
            .get(1)
            .and_then(|v| v.to_str())
            .ok_or_else(|| invalid("expected a value after each option"))?;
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
            _ => return Err(invalid("unknown or repeated option")),
        }
    }
    Ok(runner::Settings {
        source: source.ok_or_else(|| invalid("declare --source generated or licensed"))?,
        block_frames: block.unwrap_or(48),
        start_frame: start.unwrap_or(0),
    })
}

fn execute(args: &[OsString]) -> io::Result<()> {
    let help = |arg: &OsString| arg == "--help" || arg == "-h";
    match args {
        [cmd] if help(cmd) => writeln!(io::stdout().lock(), "{USAGE}")?,
        [cmd, arg] if (cmd == "tone" || cmd == "run") && help(arg) => {
            writeln!(io::stdout().lock(), "{USAGE}")?;
        }
        [cmd, path] if cmd == "tone" => runner::tone(Path::new(path))?,
        [cmd, input, dir, options @ ..] if cmd == "run" => {
            runner::run(Path::new(input), Path::new(dir), settings(options)?)?;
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
