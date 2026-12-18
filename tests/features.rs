use ribber::{engine::Engine, scripting::Runtime};
use std::{fs, process::Command};

#[test]
fn local_samples_load_relative_to_the_script_and_play_in_the_native_engine() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("tone.wav");
    let mut writer = hound::WavWriter::create(
        &path,
        hound::WavSpec {
            channels: 1,
            sample_rate: 8000,
            bits_per_sample: 32,
            sample_format: hound::SampleFormat::Float,
        },
    )
    .unwrap();
    for sample in 0..320 {
        writer
            .write_sample((sample as f32 * 0.1).sin() * 0.5)
            .unwrap();
    }
    writer.finalize().unwrap();
    let mut runtime = Runtime::new().unwrap();
    runtime.set_base_dir(dir.path().into());
    let program = runtime.evaluate("Sampler('tone.wav').trigger(1);").unwrap();
    let mut engine = Engine::new(48_000).unwrap();
    for command in program.audio {
        engine.apply(command);
    }
    assert!((0..1500).any(|_| engine.next_sample().abs() > 0.01));
    for _ in 0..5000 {
        engine.next_frame();
    }
    assert_eq!(engine.next_frame(), [0.0; 2]);
    let script = dir.path().join("sample.js");
    fs::write(&script, "Sampler('tone.wav').trigger(1);").unwrap();
    assert!(
        Command::new(env!("CARGO_BIN_EXE_ribber"))
            .arg("check")
            .arg(&script)
            .status()
            .unwrap()
            .success()
    );
}
#[test]
fn malformed_and_nonfinite_samples_are_rejected_before_commands_are_committed() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("bad.wav"), b"not a WAV").unwrap();
    let mut runtime = Runtime::new().unwrap();
    runtime.set_base_dir(dir.path().into());
    assert!(runtime.evaluate("Sampler('bad.wav').note(0);").is_err());
    let mut writer = hound::WavWriter::create(
        dir.path().join("nan.wav"),
        hound::WavSpec {
            channels: 1,
            sample_rate: 8000,
            bits_per_sample: 32,
            sample_format: hound::SampleFormat::Float,
        },
    )
    .unwrap();
    for _ in 0..10 {
        writer.write_sample(f32::NAN).unwrap();
    }
    writer.finalize().unwrap();
    assert!(runtime.evaluate("Sampler('nan.wav').note(0);").is_err());
}
#[test]
fn every_bundled_example_passes_native_validation() {
    for source in [
        include_str!("../examples/demo.js"),
        include_str!("../examples/polyphony.js"),
        include_str!("../examples/patterns.js"),
        include_str!("../examples/graphics.js"),
    ] {
        Runtime::new().unwrap().evaluate(source).unwrap();
    }
}
#[test]
fn script_saving_replaces_existing_content_and_preserves_readable_utf8() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("session.js");
    fs::write(&path, "old code").unwrap();
    ribber::editor::save_script(&path, "// café\nSynth().note(0);").unwrap();
    assert_eq!(
        ribber::editor::read_script(&path).unwrap(),
        "// café\nSynth().note(0);"
    );
    assert!(ribber::editor::save_script(&dir.path().join("missing/session.js"), "code").is_err());
    assert!(!dir.path().join("missing").exists());
    fs::write(&path, "x".repeat(64 * 1024 + 1)).unwrap();
    assert!(ribber::editor::read_script(&path).is_err());
}
#[test]
fn camera_updates_are_validated_as_a_complete_batch() {
    Runtime::new().unwrap().evaluate("Graphics.camera.pos.z=0;Graphics.camera.lookAt(0,0,-5);Graphics.quality='low';Sphere().render();").unwrap();
    assert!(
        Runtime::new()
            .unwrap()
            .evaluate("Graphics.camera.pos.z=0;")
            .is_err()
    );
    assert!(
        Runtime::new()
            .unwrap()
            .evaluate("Graphics.quality='ultra';")
            .is_err()
    );
}
