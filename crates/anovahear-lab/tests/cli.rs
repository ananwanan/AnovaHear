//! Exercise the shipped CLI with independent fixtures. Keep PCM out of failure logs.

use std::{f64::consts::TAU, fmt::Write, fs, path::Path, process::Command};

use serde_json::Value;
use sha2::{Digest, Sha256};
use tempfile::tempdir;

const INPUT: &str = "canary input.wav";
const OUTPUT: &str = "canary result";

fn cli(dir: &Path, args: &[&str], success: bool) {
    let result = Command::new(env!("CARGO_BIN_EXE_anovahear-lab"))
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap();
    for stream in [&result.stdout, &result.stderr] {
        let text = String::from_utf8_lossy(stream);
        assert!(!text.contains("canary"));
        assert!(!text.contains("panicked"));
    }
    assert_eq!(result.status.success(), success, "{args:?}");
    if !success {
        assert!(result.status.code().is_some());
        assert!(!result.stderr.is_empty());
    }
}

// Canonical PCM header built without the lab's own writer or reader.
fn wave(channels: u16, samples: &[i16]) -> Vec<u8> {
    let size = 2 * samples.len() as u32;
    let mut bytes = b"RIFF".to_vec();
    bytes.extend((36 + size).to_le_bytes());
    bytes.extend(b"WAVEfmt \x10\0\0\0\x01\0");
    bytes.extend(channels.to_le_bytes());
    bytes.extend(48_000u32.to_le_bytes());
    bytes.extend((96_000 * u32::from(channels)).to_le_bytes());
    bytes.extend((2 * channels).to_le_bytes());
    bytes.extend(b"\x10\0data");
    bytes.extend(size.to_le_bytes());
    bytes.extend(samples.iter().flat_map(|x| x.to_le_bytes()));
    bytes
}

fn check_result(dir: &Path, expected: &[u8], block: usize, start: usize, source: &str) -> Value {
    let actual = fs::read(dir.join("bypass.wav")).unwrap();
    assert_eq!(actual.len(), expected.len());
    assert!(actual == expected, "header or sample bytes differ");
    let manifest = fs::read_to_string(dir.join("manifest.json")).unwrap();
    assert!(!manifest.contains("canary"));
    let record: Value = serde_json::from_str(&manifest).unwrap();
    let pcm = &expected[44..];
    let channels = expected[22] as usize;
    let frames = pcm.len() / (2 * channels);
    let blocks = frames.div_ceil(block);
    let mut hash = String::new();
    for byte in Sha256::digest(pcm) {
        write!(hash, "{byte:02x}").unwrap();
    }
    assert_eq!(record["schema_version"], 1);
    assert_eq!(record["input"]["source"], source);
    assert_eq!(record["input"]["pcm_sha256"], hash);
    assert_eq!(record["format"]["encoding"], "pcm_s16le");
    let layout = if channels == 1 {
        "mono"
    } else {
        "interleaved-left-right"
    };
    assert_eq!(record["format"]["layout"], layout);
    assert_eq!(record["format"]["sample_rate_hz"], 48_000);
    assert_eq!(record["format"]["bits_per_sample"], 16);
    assert_eq!(record["format"]["channels"], channels);
    assert_eq!(record["format"]["frames"], frames);
    assert_eq!(record["processing"]["mode"], "bypass");
    assert_eq!(record["processing"]["block_frames"], block);
    assert_eq!(record["processing"]["blocks"], blocks);
    assert_eq!(
        record["processing"]["padding_frames"],
        blocks * block - frames
    );
    let view = &record["inspection"];
    let visible = (frames - start).min(1024);
    assert_eq!(view["start_frame"], start);
    assert_eq!(view["frames"], visible);
    assert_eq!(view["padding_frames"], 1024 - visible);
    assert_eq!(view["window"], "periodic-hann");
    assert_eq!(view["dft_size"], 1024);
    assert_eq!(view["bin_width_hz"].as_f64(), Some(46.875));
    assert_eq!(view["peaks"].as_array().unwrap().len(), channels);
    for channel in 0..channels {
        assert_eq!(view["peaks"][channel]["channel"], channel);
    }
    let svg = fs::read_to_string(dir.join("inspection.svg")).unwrap();
    assert!(svg.contains("<svg") && svg.contains("</svg>"));
    assert!(!svg.contains("canary"));
    record
}

#[test]
fn generated_tone_matches_reference_and_hann_peak_across_partitions_and_replay() {
    let temp = tempdir().unwrap();
    let dir = temp.path();
    cli(dir, &["tone", INPUT], true);
    let sine: Vec<i16> = (0..2065)
        .map(|frame| (16_384.0 * (TAU * frame as f64 / 32.0).sin()).round() as i16)
        .collect();
    let expected = wave(1, &sine);
    assert!(fs::read(dir.join(INPUT)).unwrap() == expected);

    for (name, block) in [("default", 48), ("larger", 96), ("replay", 48)] {
        let mut args = vec!["run", INPUT, name, "--source", "generated"];
        if block == 96 {
            args.extend(["--block-frames", "96"]);
        }
        cli(dir, &args, true);
        let out = dir.join(name);
        let record = check_result(&out, &expected, block, 0, "generated");
        let peak = &record["inspection"]["peaks"][0];
        assert_eq!(peak["bin"], 32);
        assert_eq!(peak["frequency_hz"].as_f64(), Some(1500.0));
        assert!((peak["amplitude_fs"].as_f64().unwrap() - 0.5).abs() <= 0.00005);

        let csv = fs::read_to_string(out.join("spectrum.csv")).unwrap();
        let mut lines = csv.lines();
        assert!(lines.next() == Some("bin,frequency_hz,channel,amplitude_fs"));
        for bin in 0..=512 {
            let row: Vec<_> = lines.next().unwrap().split(',').collect();
            assert_eq!(row[0].parse::<usize>().unwrap(), bin);
            assert_eq!(row[1].parse::<f64>().unwrap(), bin as f64 * 46.875);
            assert_eq!(row[2], "0");
            // Periodic Hann places half the coherent amplitude in each neighbor.
            let target = match bin {
                32 => 0.5,
                31 | 33 => 0.25,
                _ => 0.0,
            };
            assert!((row[3].parse::<f64>().unwrap() - target).abs() <= 0.00005);
        }
        assert!(lines.next().is_none());
    }
}

#[test]
fn all_pcm_codes_survive_stereo_bypass_and_only_real_frames_appear_in_the_view() {
    let temp = tempdir().unwrap();
    let dir = temp.path();
    let stereo: Vec<i16> = (i16::MIN..=i16::MAX).flat_map(|x| [0, x]).collect();
    let expected = wave(2, &stereo);
    let mut input = expected.clone();
    // A padded odd-sized chunk must affect neither the output nor PCM identity.
    input.splice(36..36, *b"JUNK\x07\0\0\0canary!\0");
    let riff_size = (input.len() - 8) as u32;
    input[4..8].copy_from_slice(&riff_size.to_le_bytes());
    fs::write(dir.join(INPUT), &input).unwrap();
    let start = 65_536 - 97;
    for block in [48, 96] {
        let name = block.to_string();
        cli(
            dir,
            &[
                "run",
                INPUT,
                &name,
                "--source",
                "licensed",
                "--block-frames",
                &name,
                "--start-frame",
                &start.to_string(),
            ],
            true,
        );
        let out = dir.join(name);
        let record = check_result(&out, &expected, block, start, "licensed");
        let peaks = &record["inspection"]["peaks"];
        assert_eq!(peaks[0]["amplitude_fs"].as_f64(), Some(0.0));
        assert!(peaks[1]["amplitude_fs"].as_f64().unwrap() > 0.0);
        let csv = fs::read_to_string(out.join("waveform.csv")).unwrap();
        let mut lines = csv.lines();
        assert!(lines.next() == Some("frame,channel,sample_i16,amplitude_fs"));
        for (i, sample) in stereo[2 * start..].iter().enumerate() {
            let row: Vec<_> = lines.next().unwrap().split(',').collect();
            assert_eq!(row[0].parse::<usize>().unwrap(), start + i / 2);
            assert_eq!(row[1].parse::<usize>().unwrap(), i % 2);
            assert!(row[2].parse::<i16>().unwrap() == *sample);
            assert!((row[3].parse::<f64>().unwrap() - f64::from(*sample) / 32768.0).abs() <= 1e-6);
        }
        assert!(lines.next().is_none());
    }
    assert!(fs::read(dir.join(INPUT)).unwrap() == input);
}

#[test]
fn one_frame_and_exact_blocks_have_correct_lengths_and_padding() {
    for (frames, block) in [(1, 48), (48, 48), (96, 96)] {
        let temp = tempdir().unwrap();
        let dir = temp.path();
        let expected = wave(1, &vec![i16::MIN; frames]);
        fs::write(dir.join(INPUT), &expected).unwrap();
        let options = [
            "--source",
            "generated",
            "--block-frames",
            &block.to_string(),
        ];
        cli(dir, &[&["run", INPUT, OUTPUT][..], &options].concat(), true);
        check_result(&dir.join(OUTPUT), &expected, block, 0, "generated");
    }
}

#[test]
fn missing_malformed_truncated_and_unsupported_inputs_publish_nothing() {
    let temp = tempdir().unwrap();
    let dir = temp.path();
    let args = ["run", INPUT, OUTPUT, "--source", "generated"];
    cli(dir, &args, false);
    assert!(!dir.join(OUTPUT).exists());
    let mut malformed = wave(2, &[0, 1]);
    malformed[32..34].copy_from_slice(&2u16.to_le_bytes()); // Wrong stereo alignment.
    let mut truncated = wave(2, &[0, 1]);
    truncated.pop();
    let mut unsupported = wave(1, &[0]);
    unsupported[24..28].copy_from_slice(&44_100u32.to_le_bytes());
    unsupported[28..32].copy_from_slice(&88_200u32.to_le_bytes());
    for bad in [malformed, truncated, unsupported] {
        fs::write(dir.join(INPUT), &bad).unwrap();
        cli(dir, &args, false);
        assert!(!dir.join(OUTPUT).exists());
        assert!(fs::read(dir.join(INPUT)).unwrap() == bad);
    }
}

#[test]
fn help_never_creates_a_fixture() {
    let temp = tempdir().unwrap();
    for args in [&["--help"][..], &["tone", "--help"], &["run", "-h"]] {
        cli(temp.path(), args, true);
    }
    assert_eq!(fs::read_dir(temp.path()).unwrap().count(), 0);
}

#[test]
fn invalid_parameters_and_collisions_preserve_existing_files() {
    let temp = tempdir().unwrap();
    let dir = temp.path();
    let expected = wave(1, &[1, -1]);
    fs::write(dir.join(INPUT), &expected).unwrap();
    cli(dir, &["run", INPUT, OUTPUT], false);
    cli(dir, &["run", INPUT, OUTPUT, "--source", "canary"], false);
    let args = ["run", INPUT, OUTPUT, "--source", "generated"];
    for invalid in [
        ["--block-frames", "47"],
        ["--start-frame", "2"],
        ["--start-frame", "4294967296"],
        ["--source", "licensed"],
        ["--unknown", "1"],
    ] {
        cli(dir, &[args.as_slice(), &invalid].concat(), false);
        assert!(!dir.join(OUTPUT).exists());
    }
    cli(dir, &["tone", INPUT], false);
    cli(dir, &["run", INPUT, INPUT, "--source", "generated"], false);
    assert!(fs::read(dir.join(INPUT)).unwrap() == expected);
    let out = dir.join(OUTPUT);
    fs::create_dir(&out).unwrap();
    fs::write(out.join("bypass.wav"), b"existing").unwrap();
    cli(dir, &args, false);
    assert_eq!(fs::read_dir(&out).unwrap().count(), 1);
    assert!(fs::read(out.join("bypass.wav")).unwrap() == b"existing");
}
