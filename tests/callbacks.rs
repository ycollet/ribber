use ribber::{
    engine::{AudioCommand, Engine},
    scripting::Runtime,
};

fn apply(runtime: &mut Runtime, engine: &mut Engine, source: &str) {
    for command in runtime.evaluate(source).unwrap().audio {
        engine.apply(command).unwrap();
    }
}
fn render(engine: &mut Engine, count: usize) {
    for _ in 0..count {
        assert!(engine.next_frame().iter().all(|sample| sample.is_finite()));
    }
}

#[test]
fn recurring_callbacks_fire_on_exact_native_sample_boundaries() {
    let mut runtime = Runtime::new().unwrap();
    let mut engine = Engine::new(8000).unwrap();
    apply(
        &mut runtime,
        &mut engine,
        "var k=Kick();var t=tr(()=>{k.trigger(.5);console.log(time);return 1/4},'test',{k});",
    );
    render(&mut engine, 4000);
    assert_eq!(engine.callback_snapshot().logs, 1);
    assert_eq!(engine.callback_snapshot().log[0], 0.0);
    render(&mut engine, 1);
    assert_eq!(engine.callback_snapshot().logs, 2);
    assert!((engine.callback_snapshot().log[0] - 0.5).abs() < 1e-10);
    assert_eq!(engine.callback_snapshot().error, 0);
    apply(&mut runtime, &mut engine, "t.stop();");
    render(&mut engine, 4000);
    assert_eq!(engine.callback_snapshot().logs, 2);
    apply(&mut runtime, &mut engine, "t.start();");
    render(&mut engine, 1);
    assert_eq!(engine.callback_snapshot().logs, 3);
}

#[test]
fn recurring_callbacks_preserve_musical_deadlines_after_tempo_changes() {
    let mut runtime = Runtime::new().unwrap();
    let mut engine = Engine::new(8000).unwrap();
    apply(
        &mut runtime,
        &mut engine,
        "tr(()=>{console.log(time);return 1/4},'clock');",
    );
    render(&mut engine, 2000);
    assert_eq!(engine.callback_snapshot().logs, 1);
    engine.apply(AudioCommand::Tempo(240.0)).unwrap();
    render(&mut engine, 1000);
    assert_eq!(engine.callback_snapshot().logs, 1);
    render(&mut engine, 1);
    assert_eq!(engine.callback_snapshot().logs, 2);
    assert!((engine.callback_snapshot().log[0] - 0.375).abs() < 1e-10);
    assert_eq!(engine.callback_snapshot().error, 0);
}

#[test]
fn numeric_global_state_and_explicit_state_persist_without_worker_execution() {
    let mut runtime = Runtime::new().unwrap();
    let mut engine = Engine::new(8000).unwrap();
    apply(
        &mut runtime,
        &mut engine,
        "run(()=>{global.offset=0});var f=fn((phase,seq)=>{console.log(seq[phase++%seq.length]);return global.offset++},\
        {phase:0,seq:[2,4,6]});Seq({values:f,timings:1/4}).start();",
    );
    render(&mut engine, 8001);
    assert_eq!(engine.callback_snapshot().logs, 3);
    assert_eq!(engine.callback_snapshot().log[0], 6.0);
    assert_eq!(engine.callback_snapshot().error, 0);
    apply(
        &mut runtime,
        &mut engine,
        "run(()=>console.log(global.offset));",
    );
    assert_eq!(engine.callback_snapshot().log[0], 3.0);
}

#[test]
fn filtered_patterns_separate_output_increment_and_annotation_phase() {
    let mut runtime = Runtime::new().unwrap();
    let mut engine = Engine::new(8000).unwrap();
    apply(
        &mut runtime,
        &mut engine,
        "run(()=>{global.offset=1});var s=Synth();s.note.seq([0,1,2],1/4);\
        s.note[0].values.addFilter(args=>{args[0]+=global.offset;args[1]=.25;args[2]=2;return args});",
    );
    render(&mut engine, 12001);
    assert_eq!(engine.callback_snapshot().filter, [1.0, 0.25, 2.0]);
    render(&mut engine, 4000);
    assert_eq!(engine.callback_snapshot().filter, [2.0, 0.25, 2.0]);
    assert_eq!(engine.callback_snapshot().error, 0);
    apply(
        &mut runtime,
        &mut engine,
        "s.note[0].values.clearFilters();",
    );
    render(&mut engine, 4000);
    assert_eq!(engine.callback_snapshot().error, 0);
}

#[test]
fn callback_values_bind_to_native_instrument_sequences() {
    let mut runtime = Runtime::new().unwrap();
    let mut engine = Engine::new(8000).unwrap();
    apply(
        &mut runtime,
        &mut engine,
        "var s=Synth();var f=fn((phase,seq)=>{console.log(phase);return seq[phase++%seq.length]},\
        {phase:0,seq:[0,2,4]});s.note.seq(f,1/4);",
    );
    render(&mut engine, 8001);
    assert_eq!(engine.callback_snapshot().logs, 3);
    assert_eq!(engine.callback_snapshot().log[0], 2.0);
    assert_eq!(engine.callback_snapshot().error, 0);
}

#[test]
fn replacement_and_instrument_epochs_cancel_stale_callbacks() {
    let mut runtime = Runtime::new().unwrap();
    let mut engine = Engine::new(8000).unwrap();
    apply(
        &mut runtime,
        &mut engine,
        "var k=Kick();var old=tr(()=>{k.trigger(.5);return 1/4},'same',{k});",
    );
    render(&mut engine, 1);
    apply(
        &mut runtime,
        &mut engine,
        "var next=tr(()=>{k.trigger(.2);console.log(2);return 1/4},'same',{k});",
    );
    assert!(runtime.evaluate("old.stop();").is_err());
    render(&mut engine, 1);
    assert_eq!(engine.callback_snapshot().log[0], 2.0);
    apply(&mut runtime, &mut engine, "k.dispose();k=Kick();");
    render(&mut engine, 4000);
    assert_eq!(engine.callback_snapshot().error, 3);
    let calls = engine.callback_snapshot().calls;
    render(&mut engine, 8000);
    assert_eq!(engine.callback_snapshot().calls, calls);
    engine.reset();
    assert_eq!(engine.callback_snapshot().calls, 0);
}

#[test]
fn invalid_duration_rolls_back_state_and_events_without_stopping_audio() {
    let mut runtime = Runtime::new().unwrap();
    let mut engine = Engine::new(8000).unwrap();
    apply(
        &mut runtime,
        &mut engine,
        "run(()=>{global.offset=0});var k=Kick();var bad=tr(()=>{global.offset++;k.trigger(.5);return 0},'bad',{k});",
    );
    render(&mut engine, 1);
    assert_eq!(engine.callback_snapshot().error, 2);
    assert!(engine.running);
    apply(
        &mut runtime,
        &mut engine,
        "run(()=>console.log(global.offset));",
    );
    assert_eq!(engine.callback_snapshot().log[0], 0.0);
    assert_eq!(engine.next_frame(), [0.0; 2]);
    apply(
        &mut runtime,
        &mut engine,
        "bad.start();bad.stop();bad.clear();",
    );
    assert_eq!(engine.callback_snapshot().error, 6);
    assert!(!engine.take_signal_error());
}

#[test]
fn pause_freezes_musical_time_and_callbacks() {
    let mut runtime = Runtime::new().unwrap();
    let mut engine = Engine::new(8000).unwrap();
    apply(
        &mut runtime,
        &mut engine,
        "tr(()=>{console.log(time);return 1/4},'clock');",
    );
    render(&mut engine, 1);
    engine.apply(AudioCommand::Transport(false)).unwrap();
    render(&mut engine, 8000);
    assert_eq!(engine.callback_snapshot().logs, 1);
    engine.apply(AudioCommand::Transport(true)).unwrap();
    render(&mut engine, 4000);
    assert_eq!(engine.callback_snapshot().logs, 2);
}

#[test]
fn unsupported_captures_and_browser_constructions_fail_explicitly() {
    let mut runtime = Runtime::new().unwrap();
    for source in [
        "var phase=0;fn(()=>phase++);",
        "run(()=>console.log(this));",
        "run(async()=>1);",
        "tr(()=>{while(true){}},'loop');",
        "var s=Synth();s.note.seq([0,1],1/4);s.note[0].values.addFilter(args=>{phase++;return args});",
        "run(()=>global.main(()=>alert(1)));",
        "fn(()=>1,{bad:()=>1});",
        "fn(()=>{const phase=0;phase++;return phase});",
        "fn(()=>{if(true){let local=2}return local});",
        "fn(()=>1,{shape:Sphere()});",
    ] {
        assert!(runtime.evaluate(source).is_err(), "{source}");
    }
    assert!(
        runtime
            .evaluate("global.main(()=>{console.log('worker only')});")
            .is_ok()
    );
}

#[test]
fn direct_notes_chords_and_callback_notes_accept_loudness_and_duration() {
    let mut runtime = Runtime::new().unwrap();
    let mut engine = Engine::new(8000).unwrap();
    apply(
        &mut runtime,
        &mut engine,
        "var s=Synth({voices:3});s.note(0,.5,1/16);s.chord([0,2,4],.3,1/8);\
        tr(()=>{s.note(2,.2,1/16);s.chord([-2,0],.2,1/8);return 1/4},'notes',{s});",
    );
    render(&mut engine, 4001);
    assert_eq!(engine.callback_snapshot().error, 0);
    for source in ["s.note(0,-1);", "s.note(0,1,0);", "s.chord([0,1],1,17);"] {
        assert!(runtime.evaluate(source).is_err());
    }
}

#[test]
fn callback_overload_cancels_only_the_offending_program() {
    let mut runtime = Runtime::new().unwrap();
    let mut engine = Engine::new(8000).unwrap();
    apply(
        &mut runtime,
        &mut engine,
        "var f=fn(()=>{console.log(7);return 0});var s=Synth();",
    );
    for source in [
        "for(var i=0;i<8;i++)s.note.seq(f,1/4,i);",
        "for(var i=0;i<8;i++)s.gain.seq(f,1/4,i);",
        "for(var i=0;i<8;i++)s.pan.seq(f,1/4,i);",
        "for(var i=0;i<8;i++)s.cutoff.seq(f,1/4,i);",
        "s.Q.seq(f,1/4);",
    ] {
        apply(&mut runtime, &mut engine, source);
    }
    render(&mut engine, 1);
    assert_eq!(engine.callback_snapshot().error, 1);
    assert_eq!(engine.callback_snapshot().calls, 32);
    assert!(engine.running);
}

#[test]
fn explicit_object_state_aliases_rest_instruments_and_math_branches_compile() {
    let mut runtime = Runtime::new().unwrap();
    let mut engine = Engine::new(8000).unwrap();
    apply(
        &mut runtime,
        &mut engine,
        "var k=Kick();var c=Clave();tr(function(...args){const idx=floor(abs(sin(2,1,0)));\
            args[idx].trigger(.5+random()/2);return time%1>.75?1/16:1/8},'rest',{k,c});\
            tr((instrument,state)=>{if(state.i++>=2){state.num=++state.num%3;state.i=0}\
            instrument.pan=cosn(2,.2,0);console.log(state.i,state.num);return 1/8},'state',{k,state:{i:0,num:0}});",
    );
    render(&mut engine, 6001);
    assert_eq!(engine.callback_snapshot().error, 0);
    assert_eq!(engine.callback_snapshot().log[..2], [1.0, 1.0]);
}

#[test]
fn random_filter_reads_only_explicit_pattern_values() {
    let mut runtime = Runtime::new().unwrap();
    let mut engine = Engine::new(8000).unwrap();
    apply(
        &mut runtime,
        &mut engine,
        "var s=Synth();s.note.seq([0,2,4],1/4);s.note[0].values.addFilter((args,pattern)=>{\
            const index=Math.floor(Math.random()*pattern.values.length);\
            args[0]=pattern.values[index];args[2]=index;return args});",
    );
    render(&mut engine, 8001);
    let snapshot = engine.callback_snapshot();
    assert_eq!(snapshot.error, 0);
    assert_eq!(snapshot.filter[0], snapshot.filter[2] * 2.0);
}

#[test]
fn stopped_fn_bindings_hold_parameters_and_restart_without_losing_state() {
    let mut runtime = Runtime::new().unwrap();
    let mut engine = Engine::new(8000).unwrap();
    apply(
        &mut runtime,
        &mut engine,
        "var k=Kick();var f=fn(()=>{console.log(7);return .5});k.trigger.seq(f,1/4);",
    );
    render(&mut engine, 1);
    assert_eq!(engine.callback_snapshot().logs, 1);
    apply(&mut runtime, &mut engine, "f.stop();");
    render(&mut engine, 4000);
    assert_eq!(engine.callback_snapshot().logs, 1);
    apply(&mut runtime, &mut engine, "f.start();");
    render(&mut engine, 4000);
    assert_eq!(engine.callback_snapshot().logs, 2);
}

#[test]
fn maximum_native_programs_and_consumers_fit_a_128_kib_audio_stack() {
    use ribber::callbacks::{MAX_CALLBACKS, MAX_CODE, MAX_STATE, Op, Raw};
    use std::sync::Arc;
    let mut runtime = Runtime::new().unwrap();
    let mut engine = Engine::new(8000).unwrap();
    apply(
        &mut runtime,
        &mut engine,
        "var instruments=[];var callbacks=[];for(var i=0;i<16;i++){instruments.push(Synth());callbacks.push(fn(()=>0))}",
    );
    for i in 0..8 {
        apply(
            &mut runtime,
            &mut engine,
            &format!("for(var j=0;j<8;j++)instruments[{i}].note.seq(callbacks[j],1/1024,j);"),
        );
    }
    let mut code = Vec::new();
    for _ in 0..(MAX_CODE - 2) / 2 {
        code.extend([Op::Constant(0.0), Op::Drop]);
    }
    code.extend([Op::Constant(1.0 / 1024.0), Op::Return]);
    let program = Arc::new(
        Raw {
            filter: false,
            code,
            state: vec![0.0; MAX_STATE],
            captures: (0..16).collect(),
        }
        .compile()
        .unwrap(),
    );
    let commands = (0..MAX_CALLBACKS)
        .map(|id| AudioCommand::CallbackDefine {
            id,
            program: program.clone(),
            recurring: true,
            run: false,
        })
        .collect::<Vec<_>>();
    std::thread::Builder::new()
        .stack_size(128 * 1024)
        .spawn(move || {
            for command in &commands {
                engine.apply_ref(command).unwrap();
            }
            render(&mut engine, 200);
            assert_eq!(engine.callback_snapshot().error, 1);
            assert!(engine.running);
            engine.reset();
            assert_eq!(engine.callback_snapshot().calls, 0);
        })
        .unwrap()
        .join()
        .unwrap();
}

#[test]
fn malformed_native_programs_fail_validation_before_execution() {
    use ribber::callbacks::{Action, Math, Op, Raw};
    for code in [
        vec![Op::Return],
        vec![Op::Jump(0)],
        vec![Op::Global(64)],
        vec![Op::Constant(0.0), Op::Math(Math::Sin, 0)],
        vec![Op::Constant(0.0), Op::Emit(Action::Trigger, 3)],
        vec![Op::Constant(0.0), Op::Array(0, 0)],
    ] {
        assert!(
            Raw {
                filter: false,
                code,
                state: vec![0.0],
                captures: vec![]
            }
            .compile()
            .is_err()
        );
    }
}

#[test]
fn callbacks_capture_multiple_instruments_without_requiring_other_callback_slots() {
    let mut runtime = Runtime::new().unwrap();
    let mut engine = Engine::new(8000).unwrap();
    apply(
        &mut runtime,
        &mut engine,
        "var k=Kick(),h=Hat(),c=Clave();tr(()=>{k.trigger(.2);h.trigger(.2);c.trigger(.2);return 1/4},'kit',{k,h,c});",
    );
    render(&mut engine, 4001);
    assert_eq!(engine.callback_snapshot().error, 0);
    assert_eq!(engine.callback_snapshot().calls, 2);
}

#[test]
fn filtered_pan_keeps_original_units_and_callback_frequency_values_use_valid_placeholders() {
    let mut runtime = Runtime::new().unwrap();
    let mut engine = Engine::new(8000).unwrap();
    apply(
        &mut runtime,
        &mut engine,
        "Gibber.compatibility='upstream';var s=Synth();s.pan.seq([.25,.5],1/4);\
        s.pan[0].values.addFilter(args=>{args[0]+=.25;return args});\
        s.notef.seq(fn(()=>440),1/4);s.attack.seq(fn(()=>.01),1/4);s.frequency.seq(fn(()=>330),1/4);",
    );
    render(&mut engine, 1);
    assert_eq!(engine.callback_snapshot().filter, [0.5, 1.0, 0.0]);
    render(&mut engine, 4000);
    assert_eq!(engine.callback_snapshot().filter, [0.75, 1.0, 1.0]);
    assert_eq!(engine.callback_snapshot().error, 0);
}

#[test]
fn instrument_event_budget_reports_errors_without_stopping_other_callbacks() {
    let mut runtime = Runtime::new().unwrap();
    let mut engine = Engine::new(8000).unwrap();
    apply(&mut runtime, &mut engine, "var k=Kick();");
    let body = "k.trigger(.2);".repeat(8);
    for i in 0..16 {
        apply(
            &mut runtime,
            &mut engine,
            &format!("tr(()=>{{{body}return 1/4}},'events{i}',{{k}});"),
        );
    }
    render(&mut engine, 1);
    assert_eq!(engine.callback_snapshot().error, 5);
    assert_eq!(engine.callback_snapshot().calls, 8);
    assert!(engine.running);
}
