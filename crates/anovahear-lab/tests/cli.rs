//! Exercise the shipped CLI with independent fixtures. Keep PCM out of failure logs.

use std::{f64::consts::TAU, fmt::Write, fs, path::Path, process::Command};

use serde_json::Value;
use sha2::{Digest, Sha256};
use tempfile::tempdir;

const INPUT: &str = "canary input.wav";
const OUTPUT: &str = "canary result";

fn cli(dir: &Path, args: &[&str], success: bool) -> Vec<u8> {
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
    result.stdout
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

fn pcm_hash(pcm: &[u8]) -> String {
    let mut hash = String::new();
    for byte in Sha256::digest(pcm) {
        write!(hash, "{byte:02x}").unwrap();
    }
    hash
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
    assert_eq!(record["schema_version"], 1);
    assert_eq!(record["input"]["source"], source);
    assert_eq!(record["input"]["pcm_sha256"], pcm_hash(pcm));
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
fn unity_reconstructs_stereo_impulse_and_sweep_including_the_last_frame() {
    let temp = tempdir().unwrap();
    let dir = temp.path();
    let stereo: Vec<i16> = (0..48_000)
        .flat_map(|frame| {
            let t = frame as f64 / 48_000.0;
            let phase = TAU * (20.0 * t + 0.5 * (20_000.0 - 20.0) * t * t);
            let impulse = if frame == 47 { i16::MIN } else { 0 };
            [impulse, (24_576.0 * phase.sin()).round() as i16]
        })
        .collect();
    let expected = wave(2, &stereo);
    fs::write(dir.join(INPUT), &expected).unwrap();
    for hz in [1500, 3000, 10000] {
        for block in [48, 96] {
            let name = format!("{hz}-{block}");
            cli(
                dir,
                &[
                    "run",
                    INPUT,
                    &name,
                    "--source",
                    "generated",
                    "--mode",
                    "unity",
                    "--block-frames",
                    &block.to_string(),
                    "--crossover-hz",
                    &hz.to_string(),
                ],
                true,
            );
            let output = dir.join(name);
            assert!(fs::read(output.join("unity.wav")).unwrap() == expected);
            let record: Value =
                serde_json::from_slice(&fs::read(output.join("manifest.json")).unwrap()).unwrap();
            let path = &record["processing"];
            assert_eq!(path["mode"], "unity");
            assert_eq!(path["crossover_hz"], hz);
            assert_eq!(path["blocks"], 48_000 / block + 1);
            assert_eq!(path["padding_frames"], block - 32);
            assert_eq!(path["saturated_samples"], 0);
            for band in ["low", "high"] {
                assert_eq!(path["bands"][band]["gain_db"], 0.0);
                assert_eq!(path["bands"][band]["ratio"], 1.0);
            }
        }
    }
}

#[test]
fn wdrc_compensates_delay_and_counts_clips_only_in_the_saved_interval() {
    let temp = tempdir().unwrap();
    let dir = temp.path();
    let mut stereo = [0; 192];
    stereo[0] = 8192;
    stereo[191] = i16::MIN;
    let expected = wave(2, &stereo);
    fs::write(dir.join(INPUT), &expected).unwrap();
    let mut results = Vec::new();
    for (name, block, hz) in [("short", 48, 3000), ("long", 96, 3000), ("other", 96, 6000)] {
        let frames = block.to_string();
        let crossover = hz.to_string();
        let mut args = vec![
            "run",
            INPUT,
            name,
            "--source",
            "generated",
            "--mode",
            "wdrc",
            "--block-frames",
            &frames,
            "--start-frame",
            "95",
        ];
        if hz != 3000 {
            args.extend(["--crossover-hz", &crossover]);
        }
        let status = cli(dir, &args, true);
        assert!(String::from_utf8_lossy(&status).contains("saturated 1 sample"));
        let out = dir.join(name);
        let bytes = fs::read(out.join("wdrc.wav")).unwrap();
        assert_eq!(bytes.len(), expected.len());
        assert!(bytes[..44] == expected[..44]);
        assert!(i16::from_le_bytes([bytes[44], bytes[45]]) > stereo[0]);
        assert!(bytes[bytes.len() - 4..] == expected[expected.len() - 4..]);
        results.push(bytes);
        let manifest = fs::read_to_string(out.join("manifest.json")).unwrap();
        assert!(!manifest.contains("canary"));
        let record: Value = serde_json::from_str(&manifest).unwrap();
        assert_eq!(record["input"]["pcm_sha256"], pcm_hash(&expected[44..]));
        let path = &record["processing"];
        assert_eq!(path["mode"], "wdrc");
        assert_eq!(path["crossover_hz"], hz);
        assert_eq!(path["blocks"], 96 / block + 1);
        assert_eq!(path["padding_frames"], block - 32);
        assert_eq!(path["flush_frames"], 32);
        assert_eq!(path["trimmed_delay_frames"], 32);
        assert_eq!(path["saturated_samples"], 1);
        assert_eq!(path["bands"]["low"]["threshold_dbfs"], -42.0);
        assert_eq!(path["bands"]["high"]["ratio"], 3.0);
        assert_eq!(record["inspection"]["frames"], 1);
        let csv = fs::read_to_string(out.join("waveform.csv")).unwrap();
        assert!(csv.lines().nth(2).unwrap().starts_with("95,1,-32768,"));
    }
    assert!(results[0] == results[1]);
    assert!(results[1] != results[2]);
    assert!(fs::read(dir.join(INPUT)).unwrap() == expected);
}

#[test]
fn nfc_moves_only_the_high_tone_and_repeats_across_partitions() {
    let temp = tempdir().unwrap();
    let dir = temp.path();
    let frames = 2065usize;
    let stereo: Vec<_> = (0..frames)
        .flat_map(|n| {
            [1500.0, 12_000.0]
                .map(|hz| (16_384.0 * (TAU * hz * n as f64 / 48_000.0).sin()).round() as i16)
        })
        .collect();
    let input = wave(2, &stereo);
    fs::write(dir.join(INPUT), &input).unwrap();
    let mut results = Vec::new();
    for (name, block, source) in [
        ("short", 48, "generated"),
        ("long", 96, "generated"),
        ("custom", 96, "licensed"),
    ] {
        let size = block.to_string();
        let mut args = vec![
            "run",
            INPUT,
            name,
            "--source",
            source,
            "--mode",
            "nfc",
            "--block-frames",
            &size,
            "--start-frame",
            "512",
        ];
        let (transition, ratio) = if name == "custom" {
            args.extend(["--transition-hz", "6000", "--ratio", "2.5"]);
            (6000, 2.5)
        } else {
            (3000, 2.0)
        };
        cli(dir, &args, true);
        let out = dir.join(name);
        let bytes = fs::read(out.join("nfc.wav")).unwrap();
        assert_eq!(bytes.len(), input.len());
        assert!(bytes[..44] == input[..44]);
        results.push(bytes);
        let manifest = fs::read_to_string(out.join("manifest.json")).unwrap();
        assert!(!manifest.contains("canary"));
        let record: Value = serde_json::from_str(&manifest).unwrap();
        assert_eq!(record["input"]["source"], source);
        assert_eq!(record["input"]["pcm_sha256"], pcm_hash(&input[44..]));
        let path = &record["processing"];
        let blocks = (frames + 512).div_ceil(block);
        assert_eq!(path["mode"], "nfc");
        assert_eq!(path["transition_hz"], transition);
        assert_eq!(path["ratio"], ratio);
        assert_eq!(path["mapping_above_transition"], "T * (f / T)^(1 / ratio)");
        assert_eq!(path["window"], "periodic-hann");
        assert_eq!(path["window_frames"], 512);
        assert_eq!(path["hop_frames"], 128);
        assert_eq!(path["block_frames"], block);
        assert_eq!(path["blocks"], blocks);
        assert_eq!(path["padding_frames"], blocks * block - frames - 512);
        assert_eq!(path["trimmed_delay_frames"], 512);
        assert_eq!(path["flush_frames"], 512);
        assert_eq!(path["saturated_samples"], 0);
        let peaks = &record["inspection"]["peaks"];
        assert_eq!(peaks[0]["frequency_hz"], 1500.0);
        let hz = f64::from(transition);
        let target = hz * (12_000.0 / hz).powf(1.0 / ratio);
        assert!((peaks[1]["frequency_hz"].as_f64().unwrap() - target).abs() <= 93.75);
    }
    assert!(results[0] == results[1]);
    assert!(results[1] != results[2]);
    assert!(fs::read(dir.join(INPUT)).unwrap() == input);
}

#[test]
fn nfc_flushes_files_shorter_than_the_window_and_keeps_the_aligned_interval() {
    // Render independently in full blocks and compare the exact saved codes,
    // including the first and last frames when clipping and trimming overlap.
    for frames in [1, 49, 511] {
        let temp = tempdir().unwrap();
        let dir = temp.path();
        let pcm: Vec<_> = (0..frames)
            .map(|n| if n % 5 < 2 { i16::MAX } else { i16::MIN })
            .collect();
        fs::write(dir.join(INPUT), wave(1, &pcm)).unwrap();
        cli(
            dir,
            &[
                "run",
                INPUT,
                OUTPUT,
                "--source",
                "generated",
                "--mode",
                "nfc",
                "--start-frame",
                &(frames - 1).to_string(),
            ],
            true,
        );
        let mut stream = anovahear_core::FrequencyCompression::new(48_000, 1, 3000.0, 2.0).unwrap();
        let mut input = vec![0.0; (frames + 512usize).div_ceil(96) * 96];
        for (sample, &code) in input.iter_mut().zip(&pcm) {
            *sample = f32::from(code) / 32768.0;
        }
        let mut raw = vec![0.0; input.len()];
        for (src, dst) in input
            .as_chunks::<96>()
            .0
            .iter()
            .zip(raw.as_chunks_mut::<96>().0)
        {
            stream.process(96, src, dst).unwrap();
        }
        let mut clipped = 0;
        let expected: Vec<_> = raw[512..512 + frames]
            .iter()
            .map(|sample| {
                let code = (sample * 32768.0).round();
                clipped += usize::from(!(-32768.0..=32767.0).contains(&code));
                code as i16
            })
            .collect();
        let out = dir.join(OUTPUT);
        assert!(fs::read(out.join("nfc.wav")).unwrap() == wave(1, &expected));
        let record: Value =
            serde_json::from_slice(&fs::read(out.join("manifest.json")).unwrap()).unwrap();
        assert_eq!(clipped > 0, frames > 1);
        assert_eq!(record["processing"]["saturated_samples"], clipped);
        assert_eq!(record["inspection"]["frames"], 1);
    }
}

#[test]
fn enhancement_preserves_stereo_boundaries_and_records_the_effective_processor() {
    let temp = tempdir().unwrap();
    let dir = temp.path();
    let table = [b"AHM1".as_slice(), &[64; 16]].concat();
    let file = "canary table.ahm";
    fs::write(dir.join(file), &table).unwrap();
    let frames = 193usize;
    let stereo: Vec<_> = (0..frames)
        .flat_map(|n| [0, if n.is_multiple_of(2) { 2048 } else { -8192 }])
        .collect();
    let input = wave(2, &stereo);
    fs::write(dir.join(INPUT), &input).unwrap();
    let mut results = Vec::new();
    for mode in ["denoise", "model"] {
        for (block, source) in [(48, "generated"), (96, "licensed")] {
            let name = format!("{mode}-{block}");
            let size = block.to_string();
            let mut args = vec![
                "run",
                INPUT,
                &name,
                "--source",
                source,
                "--mode",
                mode,
                "--block-frames",
                &size,
                "--start-frame",
                "192",
            ];
            if mode == "model" {
                args.extend(["--model-file", file]);
            }
            let status = cli(dir, &args, true);
            assert!(!String::from_utf8_lossy(&status).contains("fallback"));
            let out = dir.join(name);
            let output = fs::read(out.join(format!("{mode}.wav"))).unwrap();
            assert_eq!(output.len(), input.len());
            assert!(output[..44] == input[..44]);
            for (frame, pair) in output[44..].as_chunks::<4>().0.iter().enumerate() {
                assert!(pair[..2] == [0, 0]);
                let active = i16::from_le_bytes([pair[2], pair[3]]);
                assert!(active.signum() == stereo[2 * frame + 1].signum());
            }
            assert!(output != input);
            results.push(output);
            let manifest = fs::read_to_string(out.join("manifest.json")).unwrap();
            assert!(!manifest.contains("canary"));
            let record: Value = serde_json::from_str(&manifest).unwrap();
            assert_eq!(record["input"]["source"], source);
            assert_eq!(record["input"]["pcm_sha256"], pcm_hash(&input[44..]));
            assert_eq!(record["inspection"]["frames"], 1);
            let path = &record["processing"];
            assert_eq!(path["mode"], mode);
            assert_eq!(path["effective_mode"], mode);
            assert_eq!(path.get("fallback_reason"), Some(&Value::Null));
            if mode == "model" {
                assert_eq!(path["model_sha256"], pcm_hash(&table));
            } else {
                assert_eq!(path.get("model_sha256"), Some(&Value::Null));
            }
            assert_eq!(path["noise_rms_fs"], 0.015625);
            assert_eq!(path["hop_frames"], 48);
            assert_eq!(path["block_frames"], block);
            assert_eq!(path["blocks"], frames.div_ceil(block));
            assert_eq!(path["padding_frames"], block - 1);
            assert_eq!(path["trimmed_delay_frames"], 0);
            assert_eq!(path["flush_frames"], 0);
            assert_eq!(path["saturated_samples"], 0);
        }
    }
    assert!(results[0] == results[1]);
    assert!(results[2] == results[3]);
    assert!(results[0] != results[2]);
    assert!(fs::read(dir.join(INPUT)).unwrap() == input);
    assert_eq!(fs::read(dir.join(file)).unwrap(), table);
}

#[test]
fn missing_or_invalid_models_run_the_exact_denoise_path_and_explain_fallback() {
    let temp = tempdir().unwrap();
    let dir = temp.path();
    let input = wave(1, &[512; 145]);
    fs::write(dir.join(INPUT), &input).unwrap();
    cli(
        dir,
        &[
            "run",
            INPUT,
            OUTPUT,
            "--source",
            "generated",
            "--mode",
            "denoise",
        ],
        true,
    );
    let baseline = fs::read(dir.join(OUTPUT).join("denoise.wav")).unwrap();
    assert!(baseline != input);
    let valid = [b"AHM1".as_slice(), &[255; 16]].concat();
    fs::write(dir.join("canary short"), &valid[..19]).unwrap();
    fs::write(
        dir.join("canary long"),
        [valid.as_slice(), &[255; 4096]].concat(),
    )
    .unwrap();
    fs::write(dir.join("canary magic"), [255; 20]).unwrap();
    fs::write(
        dir.join("canary weight"),
        [b"AHM1".as_slice(), &[63; 16]].concat(),
    )
    .unwrap();
    for (i, (file, reason)) in [
        (None, "not_provided"),
        (Some("canary missing"), "unavailable"),
        (Some(OUTPUT), "unavailable"),
        (Some("canary short"), "invalid"),
        (Some("canary long"), "invalid"),
        (Some("canary magic"), "invalid"),
        (Some("canary weight"), "invalid"),
    ]
    .into_iter()
    .enumerate()
    {
        let name = format!("fallback-{i}");
        let mut args = vec![
            "run",
            INPUT,
            &name,
            "--mode",
            "model",
            "--source",
            "generated",
            "--block-frames",
            "96",
        ];
        if let Some(path) = file {
            args.extend(["--model-file", path]);
        }
        let status = cli(dir, &args, true);
        assert!(String::from_utf8_lossy(&status).contains(&format!("denoise fallback ({reason})")));
        let out = dir.join(name);
        assert!(fs::read(out.join("model.wav")).unwrap() == baseline);
        let manifest = fs::read_to_string(out.join("manifest.json")).unwrap();
        assert!(!manifest.contains("canary"));
        let record: Value = serde_json::from_str(&manifest).unwrap();
        let path = &record["processing"];
        assert_eq!(path["mode"], "model");
        assert_eq!(path["effective_mode"], "denoise");
        assert_eq!(path["fallback_reason"], reason);
        assert_eq!(path.get("model_sha256"), Some(&Value::Null));
    }
}

#[test]
fn invalid_modes_and_parameters_publish_nothing() {
    let temp = tempdir().unwrap();
    let dir = temp.path();
    let input = wave(1, &[i16::MAX]);
    fs::write(dir.join(INPUT), &input).unwrap();
    for (source, options) in [
        ("licensed", &["--mode", "wdrc"][..]),
        ("licensed", &["--mode", "unity"]),
        ("generated", &["--mode", "canary"]),
        ("generated", &["--mode", "wdrc", "--mode", "unity"]),
        ("generated", &["--crossover-hz", "3000"]),
        ("generated", &["--mode", "bypass", "--crossover-hz", "3000"]),
        ("generated", &["--mode", "wdrc", "--crossover-hz", "1499"]),
        ("generated", &["--mode", "unity", "--crossover-hz", "10001"]),
        ("generated", &["--mode", "wdrc", "--crossover-hz", "3000.5"]),
        ("generated", &["--ratio", "2"]),
        ("generated", &["--mode", "unity", "--ratio", "2"]),
        ("generated", &["--mode", "wdrc", "--transition-hz", "3000"]),
        ("generated", &["--mode", "nfc", "--crossover-hz", "3000"]),
        ("generated", &["--mode", "nfc", "--transition-hz", "1499"]),
        ("generated", &["--mode", "nfc", "--transition-hz", "3000.5"]),
        ("generated", &["--mode", "nfc", "--transition-hz", "10001"]),
        ("generated", &["--mode", "nfc", "--ratio", "NaN"]),
        ("generated", &["--mode", "nfc", "--ratio", "inf"]),
        ("licensed", &["--mode", "nfc", "--ratio", "1"]),
        ("generated", &["--mode", "nfc", "--ratio", "4.1"]),
        ("generated", &["--model-file", INPUT]),
        ("generated", &["--mode", "nfc", "--model-file", INPUT]),
        ("generated", &["--mode", "denoise", "--model-file", INPUT]),
        (
            "generated",
            &["--mode", "denoise", "--crossover-hz", "3000"],
        ),
        (
            "generated",
            &["--mode", "denoise", "--transition-hz", "3000"],
        ),
        ("licensed", &["--mode", "model", "--ratio", "2"]),
        ("generated", &["--mode", "model", "--model-file"]),
        ("generated", &["--mode", "model", "--model-file", ""]),
        (
            "generated",
            &[
                "--mode",
                "model",
                "--model-file",
                INPUT,
                "--model-file",
                INPUT,
            ],
        ),
        (
            "generated",
            &["--mode", "nfc", "--ratio", "2", "--ratio", "3"],
        ),
    ] {
        let args = ["run", INPUT, OUTPUT, "--source", source];
        cli(dir, &[args.as_slice(), options].concat(), false);
        assert!(!dir.join(OUTPUT).exists());
    }
    let args = [
        "run",
        INPUT,
        OUTPUT,
        "--source",
        "generated",
        "--mode",
        "wdrc",
    ];
    cli(dir, &args, true);
    cli(dir, &args, false);
    assert!(fs::read(dir.join(OUTPUT).join("wdrc.wav")).unwrap() == input);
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

fn measurement(dir: &Path, args: &[&str]) -> Value {
    serde_json::from_slice(&cli(dir, args, true)).unwrap()
}

#[test]
fn generated_probe_recovers_known_lag_and_paired_level_difference() {
    let temp = tempdir().unwrap();
    let dir = temp.path();
    cli(dir, &["synthetic", INPUT, "288", "4"], true);
    cli(dir, &["synthetic", OUTPUT, "144", "2"], true);
    let results = measurement(dir, &["delay", INPUT, "0"]);
    assert_eq!(results["median_ms"], 6.0);
    assert_eq!(results["worst_ms"], 6.0);
    assert_eq!(results["excess_over_5_ms"], 1.0);
    assert_eq!(results["excess_over_10_ms"], 0.0);
    assert_eq!(results["range_frames"], 0);
    assert_eq!(results["last_minus_first_frames"], 0);
    let trials = results["trials"].as_array().unwrap();
    assert_eq!(trials.len(), 5);
    assert!(trials.iter().all(|t| t["raw_delay_frames"] == 288));

    let levels = measurement(dir, &["placement", INPUT, OUTPUT]);
    let gain = levels["median_speaker_minus_listener_db"].as_f64().unwrap();
    assert!((gain - 20.0 * 2.0_f64.log10()).abs() < 1e-6);
    assert_eq!(levels["trials"][0]["speaker"]["raw_delay_frames"], 144);
    // Changing reference gain between placements invalidates the comparison.
    let mut changed = fs::read(dir.join(OUTPUT)).unwrap();
    for frame in changed[44..].as_chunks_mut::<4>().0 {
        let x = i16::from_le_bytes([frame[0], frame[1]]);
        frame[..2].copy_from_slice(&(x / 2).to_le_bytes());
    }
    fs::write(dir.join(OUTPUT), changed).unwrap();
    cli(dir, &["placement", INPUT, OUTPUT], false);
}

// Construct a two-channel instrument record independently of the simulator.
fn instrument(dir: &Path, offsets: [i32; 5], echo: bool) -> Vec<u8> {
    let mono = fs::read(dir.join("probe.wav")).unwrap();
    let mut samples = vec![0_i16; 60_000 * 2];
    for (i, &pair) in mono[44..].as_chunks::<2>().0.iter().enumerate() {
        let x = i16::from_le_bytes(pair);
        if x != 0 {
            // Include 400 frames of extra pre-roll in both channels.
            let left = i + 400;
            let right = (left as i32 + offsets[i / 12_000]) as usize;
            samples[2 * left] = x;
            samples[2 * right + 1] = -x / 2;
            if echo {
                samples[2 * (right + 800) + 1] = -x / 2;
            }
        }
    }
    wave(2, &samples)
}

#[test]
fn split_calibration_and_inverted_drifting_return_preserve_raw_offsets() {
    let temp = tempdir().unwrap();
    let dir = temp.path();
    cli(dir, &["probe", "probe.wav"], true);
    let path = dir.join(INPUT);
    fs::write(&path, instrument(dir, [-3; 5], false)).unwrap();
    let split = measurement(dir, &["calibrate", INPUT]);
    assert_eq!(split["calibration_frames"], -3);
    fs::write(&path, instrument(dir, [477, 478, 479, 480, 481], false)).unwrap();
    let results = measurement(dir, &["delay", INPUT, "-3"]);
    assert_eq!(results["last_minus_first_frames"], 4);
    assert_eq!(results["range_frames"], 4);
    assert_eq!(results["trials"][0]["raw_delay_frames"], 477);
    assert_eq!(results["trials"][0]["corrected_delay_frames"], 480);
    assert_eq!(results["trials"][0]["return"]["correlation"], -1.0);
    assert!((results["excess_over_10_ms"].as_f64().unwrap() - 4.0 / 48.0).abs() < 1e-9);
    fs::write(&path, instrument(dir, [1, 1, 3, 1, 1], false)).unwrap();
    cli(dir, &["calibrate", INPUT], false);
}

#[test]
fn ambiguous_missing_clipped_or_invalid_measurements_publish_nothing() {
    let temp = tempdir().unwrap();
    let dir = temp.path();
    for args in [
        ["synthetic", INPUT, "7201", "1"],
        ["synthetic", INPUT, "2", "0"],
        ["synthetic", INPUT, "-1", "2"],
    ] {
        cli(dir, &args, false);
        assert!(!dir.join(INPUT).exists());
    }
    cli(dir, &["probe", "probe.wav"], true);
    let mono = fs::read(dir.join("probe.wav")).unwrap();
    cli(dir, &["probe", "probe.wav"], false);
    assert!(fs::read(dir.join("probe.wav")).unwrap() == mono);
    let path = dir.join(INPUT);
    let mut clipped = instrument(dir, [480; 5], false);
    clipped[44..46].copy_from_slice(&i16::MAX.to_le_bytes());
    let mut missing = instrument(dir, [480; 5], false);
    for frame in missing[44..].as_chunks_mut::<4>().0 {
        frame[2..].fill(0);
    }
    for bytes in [
        mono,
        instrument(dir, [480; 5], true),
        clipped,
        missing,
        wave(2, &[0; 20]),
    ] {
        fs::write(&path, &bytes).unwrap();
        assert!(cli(dir, &["delay", INPUT, "0"], false).is_empty());
        assert!(fs::read(&path).unwrap() == bytes);
    }
    cli(dir, &["delay", INPUT, "49"], false);
}
