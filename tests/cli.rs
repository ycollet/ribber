use std::{fs, process::Command};

fn cli() -> Command {
    Command::new(env!("CARGO_BIN_EXE_ribber"))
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
