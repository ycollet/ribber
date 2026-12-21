use ribber::{
    engine::{AudioCommand, Control, Engine},
    sequencing::{SequenceAction, SequenceTarget},
    worker::{ClockSnapshot, Completion, Worker},
};
use std::{
    path::Path,
    thread,
    time::{Duration, Instant},
};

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
        matches!(commands[2],AudioCommand::Param{control:Control::Pattern(pattern),..} if pattern.signal.is_some() && pattern.note_triggered)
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
