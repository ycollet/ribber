use std::{fs, process::Command};

#[path = "common/soundfont.rs"]
mod soundfont_fixture;

#[test]
fn licensed_soundfonts_check_and_render_offline_through_the_cli() {
    let directory = tempfile::tempdir().unwrap();
    soundfont_fixture::create(directory.path());
    let script = directory.path().join("soundfont.js");
    let output = directory.path().join("soundfont.wav");
    fs::write(&script, include_str!("../examples/native-soundfont.js")).unwrap();
    let checked = cli().arg("check").arg(&script).output().unwrap();
    assert!(
        checked.status.success(),
        "{}",
        String::from_utf8_lossy(&checked.stderr)
    );
    let rendered = cli()
        .arg("render")
        .arg(&script)
        .arg("--output")
        .arg(&output)
        .args(["--seconds", "0.25"])
        .output()
        .unwrap();
    assert!(
        rendered.status.success(),
        "{}",
        String::from_utf8_lossy(&rendered.stderr)
    );
    let mut reader = hound::WavReader::open(output).unwrap();
    assert!(
        reader
            .samples::<f32>()
            .map(Result::unwrap)
            .any(|sample| sample.abs() > 0.01)
    );
}

fn cli() -> Command {
    Command::new(env!("CARGO_BIN_EXE_ribber"))
}

#[test]
fn remote_cli_requires_cache_or_explicit_approval() {
    let directory = tempfile::tempdir().unwrap();
    let script = directory.path().join("remote.js");
    fs::write(
        &script,
        "Sampler('https://example.invalid/t28.wav').trigger(1)",
    )
    .unwrap();
    for command in ["check", "render"] {
        let mut process = cli();
        process
            .env("RIBBER_SAMPLE_CACHE", directory.path().join("cache"))
            .arg(command)
            .arg(&script);
        if command == "render" {
            process
                .arg("--output")
                .arg(directory.path().join("remote.wav"));
        }
        let output = process.output().unwrap();
        assert!(!output.status.success());
        assert!(String::from_utf8_lossy(&output.stderr).contains("never downloads"));
    }
    let output = cli()
        .args(["samples", "4048", "--cache"])
        .arg(directory.path().join("cache"))
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("explicit approval"));
    assert!(!directory.path().join("remote.wav").exists());
    assert!(!directory.path().join("cache").exists());
    let output = cli()
        .env_remove("FREESOUND_API_KEY")
        .args(["samples", "4048", "--allow-network", "--cache"])
        .arg(directory.path().join("cache"))
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("FREESOUND_API_KEY outside scripts"));
}

#[test]
fn native_video_examples_validate_through_the_isolated_cli_worker() {
    for name in ["native-p5.js", "native-hydra.js"] {
        let output = cli()
            .arg("check")
            .arg(
                std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("examples")
                    .join(name),
            )
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{name}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(String::from_utf8_lossy(&output.stdout).contains("graphics update: true"));
    }
}

#[test]
fn demo_checks_and_renders_real_audio_without_a_device() {
    let directory = tempfile::tempdir().unwrap();
    let script = directory.path().join("demo.js");
    let output = directory.path().join("demo.wav");
    fs::write(&script, include_str!("../examples/demo.js")).unwrap();
    assert!(cli().arg("check").arg(&script).status().unwrap().success());
    assert!(
        cli()
            .arg("render")
            .arg(&script)
            .arg("--output")
            .arg(&output)
            .args(["--seconds", "0.25"])
            .status()
            .unwrap()
            .success()
    );
    let mut reader = hound::WavReader::open(&output).unwrap();
    assert_eq!(reader.spec().channels, 2);
    assert_eq!(reader.spec().sample_rate, 48_000);
    let samples: Vec<f32> = reader.samples().map(Result::unwrap).collect();
    assert_eq!(samples.len(), 24_000);
    assert!(samples.iter().any(|sample| sample.abs() > 0.01));
    assert!(samples.iter().all(|sample| sample.is_finite()));
    assert!(
        samples
            .as_chunks::<2>()
            .0
            .iter()
            .all(|frame| frame[0] == frame[1])
    );
}

#[test]
fn native_callback_example_renders_and_runtime_errors_remain_nonfatal() {
    let directory = tempfile::tempdir().unwrap();
    let script = directory.path().join("callbacks.js");
    let output = directory.path().join("callbacks.wav");
    fs::write(&script, include_str!("../examples/callbacks.js")).unwrap();
    assert!(
        cli()
            .arg("check")
            .arg(&script)
            .output()
            .unwrap()
            .status
            .success()
    );
    let rendered = cli()
        .arg("render")
        .arg(&script)
        .arg("--output")
        .arg(&output)
        .args(["--seconds", "1"])
        .output()
        .unwrap();
    assert!(rendered.status.success(), "{:?}", rendered);
    assert!(rendered.stderr.is_empty(), "{:?}", rendered);
    let mut reader = hound::WavReader::open(&output).unwrap();
    let samples = reader
        .samples::<f32>()
        .map(Result::unwrap)
        .collect::<Vec<_>>();
    assert_eq!(samples.len(), 96000);
    assert!(samples.iter().all(|sample| sample.is_finite()));
    assert!(samples.iter().any(|sample| sample.abs() > 0.01));
    let output = directory.path().join("callback-error.wav");
    fs::write(&script, "var s=Synth();s.note(0);tr(()=>0,'bad');").unwrap();
    let rendered = cli()
        .arg("render")
        .arg(&script)
        .arg("--output")
        .arg(&output)
        .args(["--seconds", "0.1"])
        .output()
        .unwrap();
    assert!(rendered.status.success());
    assert!(String::from_utf8_lossy(&rendered.stderr).contains("invalid recursion interval"));
    assert!(
        hound::WavReader::open(output)
            .unwrap()
            .samples::<f32>()
            .map(Result::unwrap)
            .any(|sample| sample.abs() > 0.01)
    );
}

#[test]
fn invalid_scripts_and_durations_fail_without_creating_output() {
    let directory = tempfile::tempdir().unwrap();
    let script = directory.path().join("bad.js");
    let output = directory.path().join("bad.wav");
    fs::write(&script, "Synth().note.seq([], 1/4);").unwrap();
    let checked = cli().arg("check").arg(&script).output().unwrap();
    assert_eq!(checked.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&checked.stderr).contains("patterns must contain"));
    let rendered = cli()
        .arg("render")
        .arg(&script)
        .arg("--output")
        .arg(&output)
        .output()
        .unwrap();
    assert_eq!(rendered.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&rendered.stderr).contains("patterns must contain"));
    assert!(!output.exists());
    fs::write(&script, "Synth().note(0);").unwrap();
    let rendered = cli()
        .arg("render")
        .arg(&script)
        .arg("--output")
        .arg(&output)
        .args(["--seconds", "0"])
        .output()
        .unwrap();
    assert_eq!(rendered.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&rendered.stderr).contains("--seconds"));
    assert!(!output.exists());
}

#[test]
fn rendering_never_overwrites_an_existing_file() {
    let directory = tempfile::tempdir().unwrap();
    let script = directory.path().join("demo.js");
    let output = directory.path().join("keep.wav");
    fs::write(&script, "Synth().note(0);").unwrap();
    fs::write(&output, b"keep this file").unwrap();
    let rendered = cli()
        .arg("render")
        .arg(&script)
        .arg("--output")
        .arg(&output)
        .output()
        .unwrap();
    assert_eq!(rendered.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&rendered.stderr).contains("Cannot create"));
    assert_eq!(fs::read(&output).unwrap(), b"keep this file");
}
