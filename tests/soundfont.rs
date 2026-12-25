#[path = "common/soundfont.rs"]
mod fixture;

use ribber::{
    engine::{AudioCommand, Engine},
    scripting::{Program, Runtime, ScriptCommand},
    soundfont::{Spec, prepare},
};
use std::{fs, path::Path, sync::Arc};

fn runtime(directory: &Path) -> Runtime {
    let mut runtime = Runtime::new().unwrap();
    runtime.set_base_dir(directory.into());
    runtime
}
fn apply(runtime: &mut Runtime, engine: &mut Engine, source: &str) {
    for command in runtime.evaluate(source).unwrap().audio {
        engine.apply(command).unwrap();
    }
}
fn peak(engine: &mut Engine, frames: usize) -> f32 {
    (0..frames)
        .map(|_| {
            engine
                .next_frame()
                .into_iter()
                .map(f32::abs)
                .fold(0.0, f32::max)
        })
        .fold(0.0, f32::max)
}

#[test]
fn licensed_local_sf2_banks_select_presets_and_render_through_native_voices() {
    let directory = tempfile::tempdir().unwrap();
    fixture::create(directory.path());
    let mut runtime = runtime(directory.path());
    let mut engine = Engine::new(8000).unwrap();
    apply(
        &mut runtime,
        &mut engine,
        "var piano=Soundfont('Acoustic Grand Piano',{bank:4});\
        if(piano.maxVoices!==8||piano.soundfont.program!==0||piano.soundfont.name!=='Test bank 4'||!Object.isFrozen(piano.soundfont))throw Error('preset');\
        piano.note(0);",
    );
    let low = peak(&mut engine, 200);
    assert!(low > 0.01);
    apply(
        &mut runtime,
        &mut engine,
        "piano.load('String Ensemble 1',3);piano.note(12);",
    );
    assert!(peak(&mut engine, 200) > low * 1.2);
    apply(
        &mut runtime,
        &mut engine,
        "piano.load(47,0);piano.chord([0,2,4,6,8,10]);",
    );
    assert!(peak(&mut engine, 400) > 0.01);
    apply(&mut runtime, &mut engine, "piano.dispose();");
    assert_eq!(peak(&mut engine, 100), 0.0);
}

#[test]
fn unloaded_handles_listing_and_eight_voice_shorthand_are_explicit() {
    let directory = tempfile::tempdir().unwrap();
    fixture::create(directory.path());
    let mut runtime = runtime(directory.path());
    let mut engine = Engine::new(8000).unwrap();
    apply(
        &mut runtime,
        &mut engine,
        "var names=Soundfont.list();if(names.length!==128||names[0]!=='Acoustic Grand Piano')throw Error('names');\
        var presets=Soundfont.list({bank:4});if(presets.length!==4||Soundfont.list({bank:0}).length!==4||Soundfont.list({bank:4,presetBank:128}).length!==1)throw Error('presets');\
        var piano=Soundfont[4]({decay:2});piano.note(0);",
    );
    assert_eq!(peak(&mut engine, 200), 0.0);
    apply(
        &mut runtime,
        &mut engine,
        "piano.load(0,4).spread(.15).note.seq([0,2,4],1/16);",
    );
    assert!(peak(&mut engine, 4000) > 0.01);
    apply(
        &mut runtime,
        &mut engine,
        "piano.dispose();var drums=Soundfont(0,{bank:1,presetBank:128});drums.note(0);",
    );
    assert!(peak(&mut engine, 200) > 0.01);
}

#[test]
fn twenty_voices_missing_licenses_and_missing_assets_fail_before_publishing_handles() {
    let directory = tempfile::tempdir().unwrap();
    let mut runtime = runtime(directory.path());
    let error = runtime
        .evaluate("Soundfont({maxVoices:20,decay:btos(8),octave:-1}).load(0,4)")
        .err()
        .unwrap();
    assert!(error.contains("one to eight voices") && !error.contains("soundfonts.json"));
    fixture::create(directory.path());
    for source in [
        "Soundfont('Missing instrument')",
        "Soundfont(128)",
        "Soundfont[4]('Acoustic Grand Piano',{voices:2})",
        "Soundfont('Acoustic Grand Piano',{bank:5})",
        "Soundfont('Acoustic Grand Piano',{file:'test.sf2'})",
        "Soundfont('Acoustic Grand Piano',{decay:44100*8})",
    ] {
        assert!(runtime.evaluate(source).is_err(), "{source}");
    }
    fs::remove_file(directory.path().join("LICENSE.txt")).unwrap();
    assert!(
        runtime
            .evaluate("Soundfont('Acoustic Grand Piano')")
            .err()
            .unwrap()
            .contains("license")
    );
    fs::write(directory.path().join("LICENSE.txt"), "CC0").unwrap();
    fs::remove_file(directory.path().join("test.sf2")).unwrap();
    assert!(
        runtime
            .evaluate("Soundfont('Acoustic Grand Piano')")
            .err()
            .unwrap()
            .contains("sound bank")
    );
    runtime
        .evaluate("if(__ribberSynths.some(s=>s!==null))throw Error('partial handle')")
        .unwrap();
}

#[test]
fn sf2_data_is_shared_and_rejected_when_invalid_or_oversized() {
    let directory = tempfile::tempdir().unwrap();
    let file = fixture::create(directory.path());
    let spec = Spec {
        file: file.clone(),
        license: directory.path().join("LICENSE.txt"),
        name: "Test".into(),
        source: "https://example.invalid/bank".into(),
        program: 0,
        preset_bank: 0,
    };
    let first = prepare(&spec).unwrap();
    assert!(Arc::ptr_eq(&first, &prepare(&spec).unwrap()));
    fs::write(&file, b"not an sf2").unwrap();
    assert!(prepare(&spec).is_err());
    fs::write(&file, fixture::bytes()).unwrap();
    let file_handle = fs::OpenOptions::new().write(true).open(&file).unwrap();
    file_handle.set_len(65 * 1024 * 1024).unwrap();
    assert!(prepare(&spec).err().unwrap().contains("64 MiB"));
}

#[test]
fn native_command_admission_limits_distinct_presets_without_counting_repeated_loads() {
    let directory = tempfile::tempdir().unwrap();
    let file = fixture::create(directory.path());
    let spec = Spec {
        file,
        license: directory.path().join("LICENSE.txt"),
        name: "Test".into(),
        source: String::new(),
        program: 0,
        preset_bank: 0,
    };
    let commands = |distinct: bool| {
        (0..17)
            .map(|index| ScriptCommand::Soundfont {
                id: 0,
                spec: Some(Spec {
                    name: if distinct {
                        format!("Preset {index}")
                    } else {
                        spec.name.clone()
                    },
                    ..spec.clone()
                }),
                data: None,
            })
            .collect()
    };
    let error = Program::from_commands(commands(true), directory.path(), false)
        .err()
        .unwrap();
    assert!(error.contains("sixteen presets"));
    assert_eq!(
        Program::from_commands(commands(false), directory.path(), false)
            .unwrap()
            .audio
            .len(),
        17
    );
}

#[test]
fn native_decay_uses_seconds_and_loading_stops_old_notes() {
    let directory = tempfile::tempdir().unwrap();
    fixture::create(directory.path());
    let mut runtime = runtime(directory.path());
    let mut engine = Engine::new(8000).unwrap();
    let program = runtime
        .evaluate("var piano=Soundfont('Acoustic Grand Piano',{decay:.05});piano.note(0)")
        .unwrap();
    assert!(
        program
            .audio
            .iter()
            .any(|command| matches!(command,AudioCommand::Create{config,..} if config.decay==0.05))
    );
    for command in program.audio {
        engine.apply(command).unwrap();
    }
    assert!(peak(&mut engine, 200) > 0.01);
    peak(&mut engine, 1000);
    assert_eq!(peak(&mut engine, 1000), 0.0);
    apply(&mut runtime, &mut engine, "piano.decay=1;piano.note(0);");
    assert!(peak(&mut engine, 200) > 0.01);
    apply(&mut runtime, &mut engine, "piano.load(47,4);");
    assert_eq!(peak(&mut engine, 100), 0.0);
}
