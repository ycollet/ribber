use ribber::{
    engine::{AudioCommand, Compatibility, Control, Engine, Instrument, SynthSetting},
    sequencing::{SequenceAction, SequenceTarget},
    worker::{ClockSnapshot, Completion, Worker},
};
use std::{
    path::Path,
    thread,
    time::{Duration, Instant},
};

#[path = "common/soundfont.rs"]
mod soundfont_fixture;

#[test]
fn isolated_worker_prepares_local_soundfonts_and_reuses_loaded_handles() {
    let directory = tempfile::tempdir().unwrap();
    soundfont_fixture::create(directory.path());
    let mut worker = ready();
    let mut engine = Engine::new(8000).unwrap();
    for source in [
        "var piano=Soundfont(0,{bank:4});piano.chord.seq([0,2,4],1/16);",
        "piano.load('Timpani',3);piano.note(0);",
    ] {
        worker
            .submit(source.into(), directory.path().into())
            .unwrap();
        for command in finish(&mut worker).unwrap().program.audio {
            engine.apply(command).unwrap();
        }
        assert!((0..1000).any(|_| engine.next_frame()[0].abs() > 0.01));
    }
    worker
        .submit("Soundfont({maxVoices:20})".into(), directory.path().into())
        .unwrap();
    assert!(
        finish(&mut worker)
            .err()
            .unwrap()
            .contains("one to eight voices")
    );
}

fn ready() -> Worker {
    let mut worker = Worker::spawn(Path::new(env!("CARGO_BIN_EXE_ribber"))).unwrap();
    while !worker.ready() {
        worker.poll().unwrap();
        thread::sleep(Duration::from_millis(2));
    }
    worker
}
fn finish(worker: &mut Worker) -> Result<Completion, String> {
    loop {
        if let Some(completion) = worker.poll()? {
            return Ok(completion);
        }
        thread::sleep(Duration::from_millis(2));
    }
}
#[test]
fn uncached_remote_constructors_only_emit_bounded_native_requests() {
    let mut worker = ready();
    worker.submit("var a=Freesound[3](4048);a.note.seq([1,-.5],1/4);a.loops=1;\
                var b=Freesound('crickets');var c=Freesound({query:'atari -loop',sort:'downloads',max:2,count:5});\
                var d=Freesound('query=kick&sort=rating_desc&filter=duration:[0 TO .25]',{count:2});\
                if(a.length!==1||a.maxVoices!==3||c.length!==5||d.length!==2)throw Error('bank');".into(),".".into()).unwrap();
    let program = finish(&mut worker).unwrap().program;
    assert_eq!(program.remote_samples.len(), 4);
    assert!(
        program
            .audio
            .iter()
            .any(|command| matches!(command, AudioCommand::SampleTicket { ticket: 1, .. }))
    );
    assert!(
        !program
            .audio
            .iter()
            .any(|command| matches!(command, AudioCommand::SampleSlot { .. }))
    );
    for source in [
        "Freesound({query:'beat',count:50})",
        "Freesound(0)",
        "Freesound('query=kick&token=secret')",
        "Freesound({query:'kick',max:11})",
        "Freesound[3]('kick',{voices:2})",
    ] {
        worker.submit(source.into(), ".".into()).unwrap();
        assert!(finish(&mut worker).is_err(), "{source}");
    }
}
#[test]
fn isolated_worker_serializes_native_video_without_a_javascript_frame_handler() {
    let mut worker = ready();
    worker
        .submit(
            "use('p5');P5.draw((x)=>{background(0);rect(x+=5,100,50,50)},{x:0});".into(),
            ".".into(),
        )
        .unwrap();
    let program = finish(&mut worker).unwrap().program;
    assert!(!program.has_onframe && program.audio.is_empty());
    let mut world = ribber::geometry::World::default();
    for command in program.graphics {
        world.apply(command, 0.0).unwrap();
    }
    world.tick(0.0, 0.0).unwrap();
    world.tick(0.0, 1.0 / 30.0).unwrap();
    assert_eq!(world.scene.video.uniform.rects[0].bounds[0], 10.0);
    worker
        .submit(
            "use('hydra');osc(10).kaleid(4).modulate(noise(8)).out();".into(),
            ".".into(),
        )
        .unwrap();
    let program = finish(&mut worker).unwrap().program;
    assert!(!program.has_onframe);
    for command in program.graphics {
        world.apply(command, 0.0).unwrap();
    }
    world.tick(0.0, 1.0).unwrap();
    assert_eq!(world.scene.video.uniform.settings[0], 2.0);
}

#[test]
fn isolated_worker_serializes_callbacks_and_failure_reset_cancels_native_work() {
    let mut worker = ready();
    worker
        .submit(
            "var k=Kick();var t=tr(()=>{k.trigger(.5);console.log(time);return 1/4},'native',{k});"
                .into(),
            ".".into(),
        )
        .unwrap();
    let mut engine = Engine::new(8000).unwrap();
    for command in finish(&mut worker).unwrap().program.audio {
        engine.apply(command).unwrap();
    }
    for _ in 0..4001 {
        assert!(engine.next_frame().iter().all(|sample| sample.is_finite()));
    }
    assert_eq!(engine.callback_snapshot().logs, 2);
    worker
        .submit(
            "var t=tr(()=>{console.log(7);return 1/4},'native');".into(),
            ".".into(),
        )
        .unwrap();
    for command in finish(&mut worker).unwrap().program.audio {
        engine.apply(command).unwrap();
    }
    engine.next_frame();
    assert_eq!(engine.callback_snapshot().log[0], 7.0);
    worker
        .submit("var phase=0;fn(()=>phase++);".into(), ".".into())
        .unwrap();
    assert!(
        finish(&mut worker)
            .err()
            .unwrap()
            .contains("Inaccessible callback capture")
    );
    engine.reset();
    for _ in 0..8000 {
        assert_eq!(engine.next_frame(), [0.0; 2]);
    }
    assert_eq!(engine.callback_snapshot().calls, 0);
}

#[test]
fn isolated_worker_compiles_make_graphs_and_keeps_custom_controls_live() {
    let mut worker = ready();
    worker.submit(
        "var Tone=Make({name:'Tone',type:'Ugen',properties:{frequency:220,gain:.15},\
        constructor:function(){const g=Gibberish.genish;return g.mul(g.cycle(g.in('frequency')),g.in('gain'));}});\
        var s=Tone().connect();s.frequency.seq([110,220],1/4);".into(), ".".into()).unwrap();
    let first = finish(&mut worker).unwrap().program;
    assert!(!first.has_onframe && first.graphics.is_empty());
    let mut engine = Engine::new(8000).unwrap();
    for command in first.audio {
        engine.apply(command).unwrap();
    }
    assert!((0..800).any(|_| engine.next_sample().abs() > 0.01));
    worker
        .submit(
            "s.frequency[0].stop();s.frequency=330;s.gain.fade(0,.2,1/4);".into(),
            ".".into(),
        )
        .unwrap();
    let next = finish(&mut worker).unwrap().program;
    assert!(next.graphics.is_empty());
    for command in next.audio {
        engine.apply(command).unwrap();
    }
    for _ in 0..4000 {
        assert!(engine.next_frame().iter().all(|value| value.is_finite()));
    }
    worker.submit("s.dispose();".into(), ".".into()).unwrap();
    for command in finish(&mut worker).unwrap().program.audio {
        engine.apply(command).unwrap();
    }
    assert_eq!(engine.next_frame(), [0.0; 2]);
}

#[test]
fn isolated_worker_returns_bounded_ordered_console_inspections() {
    use ribber::console::{Body, Console, Event};
    let mut worker = ready();
    worker.submit("s=Sine();s.inspect();Console.clear();Console.detail=5;for(var i=0;i<7;i++)s.inspect();".into(), ".".into()).unwrap();
    let program = finish(&mut worker).unwrap().program;
    assert_eq!(
        program
            .console
            .iter()
            .filter(|event| matches!(event, Event::Inspect(_)))
            .count(),
        8
    );
    let mut engine = Engine::new(8000).unwrap();
    for command in &program.audio {
        engine.apply_ref(command).unwrap();
    }
    engine.next_frame();
    let mut console = Console::default();
    console.apply(program.console, 1);
    console.samples(engine.inspection_snapshot());
    let Body::Group(entries) = &console.entries[0].body else {
        panic!("Seven inspections should group together");
    };
    assert_eq!(entries.len(), 7);
    assert!(entries.iter().all(|entry| matches!(
        entry.body,
        Body::Inspection {
            sample: Some(_),
            pending: false,
            ..
        }
    )));
    worker
        .submit(
            "console.log(Number(s.gain));console.clear();".into(),
            ".".into(),
        )
        .unwrap();
    let program = finish(&mut worker).unwrap().program;
    assert_eq!(program.logs.len(), 1);
    console.apply(program.console, 1);
    assert!(console.entries.is_empty());
}

#[test]
fn isolated_worker_preserves_globals_and_returns_validated_commands() {
    let mut worker = ready();
    worker
        .submit("var s=Synth();console.log('ready');".into(), ".".into())
        .unwrap();
    let first = finish(&mut worker).unwrap();
    assert_eq!(first.program.logs[0].1, "ready");
    worker
        .submit(
            "s.note.seq([0,2,4],1/4);s.note.seq(()=>7,1/8,1,ms(250));s.loudnessV.seq(gen(.5+cycle(1)*.25));".into(),
            ".".into(),
        )
        .unwrap();
    let commands = finish(&mut worker).unwrap().program.audio;
    assert!(
        matches!(commands[0], AudioCommand::Sequence { id: 0, schedule,.. } if schedule.number==0 && schedule.delay==0.0)
    );
    assert!(
        matches!(commands[1], AudioCommand::Sequence { id: 0, schedule,.. } if schedule.number==1 && schedule.delay==0.25)
    );
    assert!(matches!(commands[1],AudioCommand::Sequence{pattern,..} if pattern.signal.is_some()));
    assert!(
        matches!(commands[3],AudioCommand::Param{control:Control::Pattern(pattern),..} if pattern.signal.is_some() && pattern.note_triggered)
    );
    worker
        .submit("s.stop();s.note[1].start(ms(125));".into(), ".".into())
        .unwrap();
    let commands = finish(&mut worker).unwrap().program.audio;
    assert!(matches!(
        commands[0],
        AudioCommand::SequenceControl {
            target: SequenceTarget::Synth { id: 0 },
            number: None,
            action: SequenceAction::Stop,
            ..
        }
    ));
    assert!(matches!(commands[1],AudioCommand::SequenceControl {
        target:SequenceTarget::Note{id:0},number:Some(1),action:SequenceAction::Start,delay} if delay==0.125));
    worker
        .submit("s.note(0);throw new Error('abort');".into(), ".".into())
        .unwrap();
    assert!(finish(&mut worker).is_err());
}

#[test]
fn isolated_worker_preserves_seed_progression_and_returns_native_random_patterns() {
    let mut worker = ready();
    let source = "Gibber.seed=42;console.log(rndf());var s=Synth[4]();s.chord.seq(Rndi(0,10,4),2);";
    worker.submit(source.into(), ".".into()).unwrap();
    let first = finish(&mut worker).unwrap().program;
    assert!(first.audio.iter().any(|command| matches!(command,
        AudioCommand::ChordSequence{pattern,..} if pattern.random.active())));
    worker
        .submit("console.log(rndf());".into(), ".".into())
        .unwrap();
    let next = finish(&mut worker).unwrap().program;
    assert_ne!(first.logs, next.logs);
    worker
        .submit(
            "Gibber.clear();Gibber.seed=42;console.log(rndf());".into(),
            ".".into(),
        )
        .unwrap();
    let replay = finish(&mut worker).unwrap().program;
    assert_eq!(first.logs, replay.logs);
}

#[test]
fn isolated_worker_converts_samples_using_the_audio_clock_snapshot() {
    let mut worker = ready();
    let clock = ClockSnapshot {
        sample_rate: 96_000,
        bpm: 60.0,
        ..Default::default()
    };
    worker
        .submit_with_clock(
            "console.log([Clock.sampleRate,btos(2)]);Synth({decay:samples(24000)});".into(),
            ".".into(),
            clock,
        )
        .unwrap();
    let program = finish(&mut worker).unwrap().program;
    assert_eq!(program.logs[0].1, "[96000,192000]");
    assert!(matches!(program.audio[0],AudioCommand::Create {config,..} if config.decay==0.25));
}

#[test]
fn isolated_worker_observes_generation_checked_audio_analysis() {
    let mut worker = ready();
    worker
        .submit(
            "s=Sine();s.out();FFT.start();onframe=()=>console.log([s.__out,s.out(4,1),FFT.mid]);"
                .into(),
            ".".into(),
        )
        .unwrap();
    let program = finish(&mut worker).unwrap().program;
    let source = program
        .audio
        .iter()
        .find_map(|command| {
            if let AudioCommand::Analyze { source, .. } = command {
                Some(*source)
            } else {
                None
            }
        })
        .unwrap();
    let fft = program
        .audio
        .iter()
        .find_map(|command| {
            if let AudioCommand::Fft(config) = command {
                Some(*config)
            } else {
                None
            }
        })
        .unwrap();
    let mut snapshot = ribber::analysis::Snapshot {
        fft_version: fft.version,
        ..Default::default()
    };
    snapshot.versions[source.slot()] = source.version;
    snapshot.values[source.slot()] = 0.25;
    snapshot.bands[1] = 0.5;
    worker
        .frame(
            ClockSnapshot {
                analysis: Some(snapshot),
                ..Default::default()
            },
            ".".into(),
        )
        .unwrap();
    let frame = finish(&mut worker).unwrap().program;
    assert!(frame.audio.is_empty());
    assert_eq!(frame.logs[0].1, "[0.25,2,0.5]");
    worker.frame(ClockSnapshot::default(), ".".into()).unwrap();
    assert_eq!(finish(&mut worker).unwrap().program.logs[0].1, "[0,1,0]");
}
#[test]
fn isolated_worker_serializes_extended_synthesis_settings_and_controls() {
    let mut worker = ready();
    worker
        .submit(
            "var s=Monosynth({waveform:'pwm',useADSR:true,shape:'exponential',\
         sustain:ms(50),sustainLevel:.5,detune2:-.5,detune3:1,filterModel:2,filterMult:2});\
         s.pulsewidth=gen(.5+cycle(1)*.4);s.antialias=false;s.filterModel=4;\
         s.loudnessV.seq([.5,2]);s.note.seq([0,2],1/8);\
         var f=FM();f.index.seq([1,8],1/8);f.feedback=gen(.5);f.note(0);\
         Pluck({blend:.8}).note(0);"
                .into(),
            ".".into(),
        )
        .unwrap();
    let program = finish(&mut worker).unwrap().program;
    assert!(matches!(program.audio[0], AudioCommand::Create {config,..}
        if matches!(config.instrument,Instrument::Mono) && config.use_adsr &&
        config.sustain_time==0.05 && config.filter_model==2 && config.detune2 == -0.5));
    assert!(program.audio.iter().any(|command| matches!(
        command,
        AudioCommand::SynthSetting {
            setting: SynthSetting::FilterModel(4),
            ..
        }
    )));
    let mut engine = Engine::new(8000).unwrap();
    for command in program.audio {
        engine.apply(command).unwrap();
    }
    let mut peak = 0.0_f32;
    for _ in 0..4000 {
        for sample in engine.next_frame() {
            assert!(sample.is_finite() && sample.abs() <= 1.0);
            peak = peak.max(sample.abs());
        }
    }
    assert!(peak > 0.001);
}
#[test]
fn isolated_worker_preserves_tuning_and_distinct_pitch_sequence_targets() {
    let mut worker = ready();
    worker
        .submit(
            "Theory.root='A4';Theory.mode=null;Theory.tuning='slendro';\
        var s=Synth[3]({decay:1});s.notec.seq([0,.5,5],1/8);\
        Synth().notef.seq([100,gen(200),_],1/8);"
                .into(),
            ".".into(),
        )
        .unwrap();
    let program = finish(&mut worker).unwrap().program;
    assert!(program.audio.iter().any(|command| matches!(
        command,
        AudioCommand::Sequence {
            target: SequenceTarget::Notec { id: 0 },
            ..
        }
    )));
    assert!(program.audio.iter().any(|command| matches!(
        command,
        AudioCommand::Sequence {
            target: SequenceTarget::Notef { id: 1 },
            ..
        }
    )));
    let mut engine = Engine::new(8000).unwrap();
    for command in program.audio {
        engine.apply(command).unwrap();
    }
    assert!((0..4000).any(|_| engine.next_sample().abs() > 0.001));
    worker
        .submit(
            "console.log([Theory.tuning,Theory.mode]);s.notec[0].stop();s.notef(300);".into(),
            ".".into(),
        )
        .unwrap();
    let program = finish(&mut worker).unwrap().program;
    assert_eq!(program.logs[0].1, "[\"slendro\",null]");
    assert!(program.audio.iter().any(|command| matches!(
        command,
        AudioCommand::SequenceControl {
            target: SequenceTarget::Notec { id: 0 },
            ..
        }
    )));
}
#[test]
fn isolated_worker_returns_renderable_bus_chains_and_bus_controls() {
    let mut worker = ready();
    worker
        .submit(
            "var bus=Bus2({gain:.5,pan:-1}).fx.add(Distortion(),Delay({time:ms(1),mix:.25}));\
         bus.gain.seq(.25,1/4);Synth().connect(bus).note(0);"
                .into(),
            ".".into(),
        )
        .unwrap();
    let program = finish(&mut worker).unwrap().program;
    let mut engine = Engine::new(8000).unwrap();
    for command in program.audio {
        engine.apply(command).unwrap();
    }
    let mut peak = 0.0_f32;
    for _ in 0..1000 {
        let [left, right] = engine.next_frame();
        assert!(right.abs() < 1e-12);
        peak = peak.max(left.abs());
    }
    assert!(peak > 0.001);
}
#[test]
fn isolated_worker_preserves_compatibility_and_native_settings_across_submissions() {
    let mut worker = ready();
    worker
        .submit(
            "Gibber.compatibility='upstream';var s=Synth({pan:.25}),k=Kick();".into(),
            ".".into(),
        )
        .unwrap();
    let first = finish(&mut worker).unwrap().program;
    assert!(matches!(first.audio[0],AudioCommand::Create{config,..}
        if matches!(config.compatibility,Compatibility::Upstream)&&config.pan== -0.5));
    let mut engine = Engine::new(8000).unwrap();
    for command in first.audio {
        engine.apply(command).unwrap();
    }
    worker
        .submit(
            "Gibber.compatibility='native';s.octave=-2;s.waveform='square';\
         s.filterModel=3;s.filterMode=2;s.cutoff=.2;s.Q=.5;s.pan=0;s.saturation=150;\
         s.note(32);k.trigger(2);console.log([Number(s.pan),s.octave,s.filterModel]);"
                .into(),
            ".".into(),
        )
        .unwrap();
    let second = finish(&mut worker).unwrap().program;
    assert_eq!(second.logs[0].1, "[0,-2,3]");
    assert!(second.audio.iter().any(|command| matches!(
        command,
        AudioCommand::SynthSetting {
            id: 0,
            setting: SynthSetting::Octave(-2)
        }
    )));
    assert!(
        second
            .audio
            .iter()
            .any(|command| matches!(command, AudioCommand::Note { id: 0, degree: 32 }))
    );
    let mut peak = 0.0_f32;
    for command in second.audio {
        engine.apply(command).unwrap();
    }
    for _ in 0..2000 {
        for sample in engine.next_frame() {
            assert!(sample.is_finite() && sample.abs() <= 1.0);
            peak = peak.max(sample.abs());
        }
    }
    assert!(peak > 0.001);
    for (source, expected) in [
        ("Synth().note(32);", "28"),
        ("Kick().trigger(2);", "1"),
        ("s.pan=-.1;", "0"),
        ("s.filterMult=17;", "[0, 16]"),
        ("s.note(0,1,1/4,0);", "accepts at most 3"),
    ] {
        worker.submit(source.into(), ".".into()).unwrap();
        let error = finish(&mut worker)
            .err()
            .expect("unsupported native input must fail");
        assert!(error.contains(expected), "{source}: {error}");
    }
}
#[test]
fn isolated_worker_returns_native_families_spread_and_owned_preset_effects() {
    let mut worker = ready();
    worker
        .submit(
            "var fm=FM[3]('perc').spread(.975).fx.add(Reverb.space);fm.chord([0,2,4]);\
         Pluck().note(0);Conga().note(2);var oscillator=Sine({gain:.01});"
                .into(),
            ".".into(),
        )
        .unwrap();
    let program = finish(&mut worker).unwrap().program;
    assert!(
        program
            .audio
            .iter()
            .any(|command| matches!(command,AudioCommand::Create{config,..}
        if matches!(config.instrument,Instrument::Fm)&&config.voices==3&&config.index==0.5))
    );
    for instrument in [Instrument::Pluck, Instrument::Conga, Instrument::Sine] {
        assert!(
            program
                .audio
                .iter()
                .any(|command| matches!(command,AudioCommand::Create{config,..}
            if std::mem::discriminant(&config.instrument)==std::mem::discriminant(&instrument)))
        );
    }
    let mut engine = Engine::new(8000).unwrap();
    for command in program.audio {
        engine.apply(command).unwrap();
    }
    let mut difference = 0.0_f32;
    for _ in 0..2000 {
        let [left, right] = engine.next_frame();
        assert!(left.is_finite() && right.is_finite() && left.abs() <= 1.0 && right.abs() <= 1.0);
        difference = difference.max((left - right).abs());
    }
    assert!(difference > 0.001);
    worker
        .submit(
            "fm.dispose();oscillator.stop();Gibber.clear();".into(),
            ".".into(),
        )
        .unwrap();
    for command in finish(&mut worker).unwrap().program.audio {
        engine.apply(command).unwrap();
    }
    for _ in 0..1000 {
        assert_eq!(engine.next_frame(), [0.0; 2]);
    }
}
#[test]
fn cancelling_pending_javascript_is_prompt_and_a_new_session_has_no_stale_objects() {
    let mut worker = ready();
    worker.submit("var s=Synth();".into(), ".".into()).unwrap();
    finish(&mut worker).unwrap();
    worker
        .submit("/^(a+)+$/.test('a'.repeat(42)+'!');".into(), ".".into())
        .unwrap();
    let start = Instant::now();
    worker.cancel().unwrap();
    assert!(start.elapsed() < Duration::from_secs(1));
    drop(worker);
    let mut fresh = ready();
    fresh.submit("s.note(0);".into(), ".".into()).unwrap();
    assert!(
        finish(&mut fresh)
            .err()
            .expect("fresh session must reject the old synth")
            .contains("not defined")
    );
}
#[test]
fn expensive_builtin_execution_is_cancelled_at_the_worker_deadline() {
    let mut worker = ready();
    worker
        .submit("/^(a+)+$/.test('a'.repeat(42)+'!');".into(), ".".into())
        .unwrap();
    let start = Instant::now();
    let error = finish(&mut worker)
        .err()
        .expect("catastrophic backtracking must be cancelled");
    assert!(error.contains("deadline"), "{error}");
    assert!(start.elapsed() < Duration::from_secs(4));
}
