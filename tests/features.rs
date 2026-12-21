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
        engine.apply(command).unwrap();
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
fn generated_sample_selection_plays_distinct_local_buffers() {
    let dir = tempfile::tempdir().unwrap();
    for (name, value) in [("positive.wav", 0.5_f32), ("negative.wav", -0.5)] {
        let mut writer = hound::WavWriter::create(
            dir.path().join(name),
            hound::WavSpec {
                channels: 1,
                sample_rate: 8000,
                bits_per_sample: 32,
                sample_format: hound::SampleFormat::Float,
            },
        )
        .unwrap();
        for _ in 0..8000 {
            writer.write_sample(value).unwrap();
        }
        writer.finalize().unwrap();
    }
    let mut runtime = Runtime::new().unwrap();
    runtime.set_base_dir(dir.path().into());
    let program = runtime
        .evaluate(
            "var s=Sampler(['positive.wav','negative.wav'],{voices:2});\
         s.pick.seq(gen(beats(1)*s.length),null);s.trigger.seq(1,1/8);",
        )
        .unwrap();
    assert!(!program.has_onframe);
    let mut engine = Engine::new(8000).unwrap();
    for command in program.audio {
        engine.apply(command).unwrap();
    }
    let audio = (0..5000).map(|_| engine.next_sample()).collect::<Vec<_>>();
    assert!(audio[100..500].iter().all(|value| *value > 0.01));
    assert!(audio[2100..2500].iter().all(|value| *value < -0.01));
    assert!(audio[4100..4500].iter().all(|value| *value > 0.01));
    runtime
        .evaluate("s.pick[0].stop();s.pick(1);s.pick[0].start();s.dispose();")
        .unwrap();
    assert!(runtime.evaluate("s.pick[0].start();").is_err());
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
        include_str!("../examples/acid-dorian.js"),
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

#[test]
fn repeated_shape_mutations_emit_one_final_scene_per_evaluation_and_frame() {
    let mut runtime = Runtime::new().unwrap();
    let program = runtime
        .evaluate("var s=Sphere().render();for(var i=0;i<80;i++){s.translate(i/10,0,0);s.rotate(i);}onframe=t=>{s.translate(t,0,0);s.rotate(t*30);s.color(.3,.7,1);};")
        .unwrap();
    assert_eq!(program.graphics.len(), 1);
    assert!((program.scene.unwrap().position[0] - 7.9).abs() < 1e-6);
    let (commands, has_onframe) = runtime.frame(2.0, 1.0, 120.0, 0.8, true).unwrap();
    let program =
        ribber::scripting::Program::from_commands(commands, std::path::Path::new("."), has_onframe)
            .unwrap();
    assert_eq!(program.graphics.len(), 1);
    assert_eq!(program.scene.unwrap().position, [2.0, 0.0, 0.0]);
}

#[test]
fn scene_coalescing_preserves_root_changes_clear_and_property_controls() {
    use ribber::geometry::{GraphicsCommand, World};
    let mut runtime = Runtime::new().unwrap();
    let program = runtime.evaluate("var s=Sphere().render();s.translate(1,0,0);var b=Box().render();b.translate(2,0,0);Gibber.clear();var t=Torus().render();t.translate(3,0,0);t.position.x.seq([4,5],1/4);").unwrap();
    assert_eq!(program.graphics.len(), 5);
    assert!(matches!(program.graphics[2], GraphicsCommand::Clear));
    let positions: Vec<_> = program
        .graphics
        .iter()
        .filter_map(|command| {
            if let GraphicsCommand::Scene(scene) = command {
                Some(scene.position[0])
            } else {
                None
            }
        })
        .collect();
    assert_eq!(positions, [1.0, 2.0, 3.0]);
    let mut world = World::default();
    for command in program.graphics {
        world.apply(command, 0.0).unwrap();
    }
    world.tick(0.0, 0.0).unwrap();
    assert_eq!(world.scene.position[0], 4.0);
    world.tick(0.25, 0.5).unwrap();
    assert_eq!(world.scene.position[0], 5.0);
}

#[test]
fn csg_depth_limit_bounds_the_gpu_evaluation_stack() {
    let mut runtime = Runtime::new().unwrap();
    let scene = runtime.evaluate("var leaf=Sphere();var tree=leaf;for(var i=0;i<16;i++)tree=Union(leaf,tree);tree.render();").unwrap().scene.unwrap();
    assert_eq!(scene.uniform(0.0, 1.0).unwrap().settings[0], 33.0);
    assert!(
        runtime
            .evaluate("tree=Union(leaf,tree);tree.render();")
            .is_err()
    );
}

#[test]
fn original_acid_dorian_script_renders_through_the_full_harmony_cycle() {
    let source = include_str!("../compatibility/gibber/examples/acid.js");
    let program = Runtime::new().unwrap().evaluate(source).unwrap();
    let mut engine = Engine::new(8000).unwrap();
    for command in program.audio {
        engine.apply(command).unwrap();
    }
    let mut peaks = [0.0_f32; 33];
    for frame in 0..33 * 8000 {
        for sample in engine.next_frame() {
            assert!(sample.is_finite() && sample.abs() <= 1.0);
            peaks[frame / 8000] = peaks[frame / 8000].max(sample.abs());
        }
    }
    assert!(peaks.iter().all(|peak| *peak > 0.001), "{peaks:?}");
    assert!((engine.seconds() - 33.0).abs() < 1e-8);
    assert!((engine.position() - 16.5).abs() < 1e-8);
    engine.emergency_stop();
    assert_eq!(engine.next_frame(), [0.0; 2]);
    assert!(
        Command::new(env!("CARGO_BIN_EXE_ribber"))
            .args(["check", "examples/acid-dorian.js"])
            .status()
            .unwrap()
            .success()
    );
}
