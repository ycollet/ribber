use ribber::{
    engine::AudioCommand,
    worker::{Completion, Worker},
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
        .submit("s.note.seq([0,2,4],1/4);".into(), ".".into())
        .unwrap();
    assert!(matches!(
        finish(&mut worker).unwrap().program.audio[0],
        AudioCommand::Sequence { id: 0, .. }
    ));
    worker
        .submit("s.note(0);throw new Error('abort');".into(), ".".into())
        .unwrap();
    assert!(finish(&mut worker).is_err());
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
