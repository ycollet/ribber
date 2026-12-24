use ribber::{
    console::{Body, Console, Event},
    engine::{AudioCommand, Engine, Parameter},
    inspection,
    scripting::Runtime,
};

fn apply(runtime: &mut Runtime, engine: &mut Engine, source: &str) -> ribber::scripting::Program {
    let program = runtime.evaluate(source).unwrap();
    for command in &program.audio {
        engine.apply_ref(command).unwrap();
    }
    program
}

#[test]
fn inspection_separates_processed_native_values_from_assignment_time_getters() {
    let mut runtime = Runtime::new().unwrap();
    let mut engine = Engine::new(8000).unwrap();
    apply(
        &mut runtime,
        &mut engine,
        "s=Sine({gain:.6});s.gain.seq([.2,.8],1/8);",
    );
    for _ in 0..2000 {
        engine.next_frame();
    }
    let program = apply(
        &mut runtime,
        &mut engine,
        "s.inspect();console.log(Number(s.gain));",
    );
    assert_eq!(program.logs[0].1, "0.6");
    let data = program
        .console
        .iter()
        .find_map(|event| {
            if let Event::Inspect(data) = event {
                Some(data)
            } else {
                None
            }
        })
        .unwrap();
    assert_eq!(
        data.properties
            .iter()
            .find(|property| property.parameter == Parameter::Gain)
            .unwrap()
            .assigned,
        0.6
    );
    engine.next_frame();
    let sample = engine
        .inspection_snapshot()
        .samples
        .into_iter()
        .find(|sample| sample.request == data.request)
        .unwrap();
    assert_eq!(sample.value(Parameter::Gain, false), Some(0.8));
    assert!(sample.seconds >= 0.25);
    let mut console = Console::default();
    console.apply(program.console, 1);
    console.samples(engine.inspection_snapshot());
    let Body::Group(children) = &console.entries[0].body else {
        panic!("Two messages must collapse together");
    };
    assert!(matches!(
        children[0].body,
        Body::Inspection {
            sample: Some(_),
            pending: false,
            ..
        }
    ));
}

#[test]
fn console_clear_detail_and_notifications_follow_execution_order() {
    let mut runtime = Runtime::new().unwrap();
    let mut console = Console::default();
    console.apply(
        runtime
            .evaluate("s=Synth().note.seq(0,1/4);")
            .unwrap()
            .console,
        1,
    );
    assert!(matches!(console.entries[0].body, Body::Group(_)));
    console.apply(
        runtime
            .evaluate(
                "console.log('discard');Console.clear();Console.detail=5;console.log('keep');",
            )
            .unwrap()
            .console,
        1,
    );
    assert_eq!(console.entries.len(), 1);
    assert!(matches!(&console.entries[0].body, Body::Message(message) if message.text=="keep"));
    console.apply(
        runtime
            .evaluate("s.note.seq(1,1/4);console.log('second');")
            .unwrap()
            .console,
        1,
    );
    assert_eq!(console.entries.len(), 3);
    console.apply(runtime.evaluate("console.clear();").unwrap().console, 1);
    assert!(console.entries.is_empty());
    console.reset();
    console.apply(
        runtime
            .evaluate("console.log('a');console.log('b');")
            .unwrap()
            .console,
        1,
    );
    assert!(matches!(console.entries[0].body, Body::Group(_)));
}

#[test]
fn clear_does_not_resurrect_delayed_inspections_and_reset_cancels_pending_results() {
    let mut runtime = Runtime::new().unwrap();
    let mut engine = Engine::new(8000).unwrap();
    apply(&mut runtime, &mut engine, "s=Sine();");
    let program = apply(&mut runtime, &mut engine, "s.inspect();");
    let mut console = Console::default();
    console.apply(program.console, 1);
    console.clear();
    engine.next_frame();
    console.samples(engine.inspection_snapshot());
    assert!(console.entries.is_empty());
    console.apply(apply(&mut runtime, &mut engine, "s.inspect();").console, 1);
    console.cancel_pending();
    engine.next_frame();
    console.samples(engine.inspection_snapshot());
    assert!(matches!(
        console.entries[0].body,
        Body::Inspection {
            sample: None,
            pending: false,
            ..
        }
    ));
}

#[test]
fn disposed_objects_and_reused_slots_cannot_supply_another_objects_inspection() {
    let mut runtime = Runtime::new().unwrap();
    let mut engine = Engine::new(8000).unwrap();
    let program = apply(
        &mut runtime,
        &mut engine,
        "s=Sine();s.inspect();s.dispose();replacement=Sine({gain:.9});",
    );
    let request = program
        .console
        .iter()
        .find_map(|event| {
            if let Event::Inspect(data) = event {
                Some(data.request)
            } else {
                None
            }
        })
        .unwrap();
    engine.next_frame();
    let sample = engine
        .inspection_snapshot()
        .samples
        .into_iter()
        .find(|sample| sample.request == request)
        .unwrap();
    assert_eq!(sample.mask, 0);
    assert!(
        runtime
            .evaluate("s.inspect();")
            .err()
            .unwrap()
            .contains("disposed")
    );
}

#[test]
fn clearing_audio_resolves_pending_inspections_as_unavailable() {
    let mut runtime = Runtime::new().unwrap();
    let mut engine = Engine::new(8000).unwrap();
    apply(
        &mut runtime,
        &mut engine,
        "s=Sine();s.inspect();Gibber.clear();t=Sine();t.inspect();",
    );
    engine.next_frame();
    let snapshot = engine.inspection_snapshot();
    assert_eq!(snapshot.samples[0].request, 1);
    assert_eq!(snapshot.samples[0].mask, 0);
    assert_eq!(snapshot.samples[1].request, 2);
    assert_ne!(snapshot.samples[1].mask & inspection::VALID, 0);
}

#[test]
fn effect_inspection_and_paused_capture_are_bounded_and_do_not_change_audio() {
    let mut runtime = Runtime::new().unwrap();
    let mut inspected = Engine::new(8000).unwrap();
    let mut plain = Engine::new(8000).unwrap();
    let program = runtime.evaluate("s=Sine({gain:.6});bus=Bus2({gain:.25});s.disconnect().connect(bus);s.gain=gen(.5+noise()*.1);").unwrap();
    for command in program.audio {
        inspected.apply_ref(&command).unwrap();
        plain.apply(command).unwrap();
    }
    apply(&mut runtime, &mut inspected, "s.inspect();bus.inspect();");
    for _ in 0..1000 {
        assert_eq!(inspected.next_frame(), plain.next_frame());
    }
    assert_eq!(
        inspected.inspection_snapshot().samples[1].value(Parameter::Gain, true),
        Some(0.25)
    );
    inspected.apply(AudioCommand::Transport(false)).unwrap();
    apply(&mut runtime, &mut inspected, "s.inspect();");
    let seconds = inspected.seconds();
    assert_eq!(inspected.next_frame(), [0.0; 2]);
    let samples = inspected.inspection_snapshot();
    assert_eq!(samples.samples[2].seconds, seconds);
    assert_ne!(samples.samples[2].mask & inspection::VALID, 0);
}

#[test]
fn inspection_and_console_limits_preserve_valid_state() {
    let mut runtime = Runtime::new().unwrap();
    let program = runtime.evaluate(
        "s=Sine();Console.detail=5;for(var i=0;i<8;i++)s.inspect();try{s.inspect()}catch(e){console.log(e.name)};for(const value of [0,1.5,65,Infinity])try{Console.detail=value}catch(e){}console.log(Console.detail);"
    ).unwrap();
    assert_eq!(
        program
            .audio
            .iter()
            .filter(|command| matches!(command, AudioCommand::Inspect(_)))
            .count(),
        8
    );
    assert_eq!(program.logs[0].1, "RangeError");
    assert_eq!(program.logs[1].1, "5");
    let mut console = Console::default();
    for _ in 0..100 {
        console.apply(
            vec![
                Event::Message {
                    error: false,
                    text: "x".repeat(5000)
                };
                4
            ],
            1,
        );
    }

    let count: usize = console
        .entries
        .iter()
        .map(|entry| {
            if let Body::Group(children) = &entry.body {
                children.len() + 1
            } else {
                1
            }
        })
        .sum();
    assert!(count <= 64);
    let Body::Group(children) = &console.entries.back().unwrap().body else {
        panic!("Batch should collapse");
    };
    assert!(matches!(&children[0].body, Body::Message(message) if message.text.len()==4096));
}

#[test]
fn supported_instruments_effects_and_inspection_arities_share_the_same_api() {
    let mut runtime = Runtime::new().unwrap();
    let program=runtime.evaluate(
        "for(const create of [Synth,Sine,Pluck,FM,Monosynth,Kick,Hat,Snare])create().inspect();"
    ).unwrap();
    assert_eq!(
        program
            .console
            .iter()
            .filter(|event| matches!(event, Event::Inspect(_)))
            .count(),
        8
    );
    let program = runtime
        .evaluate(
            "for(const create of [Bus2,Delay,Reverb,Distortion,BitCrusher])create().inspect();",
        )
        .unwrap();
    assert_eq!(
        program
            .console
            .iter()
            .filter(|event| matches!(event, Event::Inspect(_)))
            .count(),
        5
    );
    let program=runtime.evaluate(
        "s=Sine();for(const call of [()=>s.inspect(1),()=>Console.clear(1),()=>console.clear(1)])try{call()}catch(e){console.log(e.name)}"
    ).unwrap();
    assert_eq!(program.logs.len(), 3);
    assert!(program.logs.iter().all(|(_, text)| text == "TypeError"));
}

#[test]
fn effect_inspection_reports_sequenced_gain_and_native_pan_units() {
    let mut runtime = Runtime::new().unwrap();
    let mut engine = Engine::new(8000).unwrap();
    apply(
        &mut runtime,
        &mut engine,
        "Gibber.compatibility='upstream';fx=Reverb('space');fx.gain=.4;fx.pan=.75;fx.gain.seq([.2,.8],1/8);",
    );
    for _ in 0..2000 {
        engine.next_frame();
    }
    let program = apply(&mut runtime, &mut engine, "fx.inspect();");
    let Event::Inspect(data) = &program.console[0] else {
        panic!("Expected inspection metadata");
    };
    assert_eq!(
        data.properties
            .iter()
            .find(|property| property.parameter == Parameter::Gain)
            .unwrap()
            .assigned,
        0.4
    );
    assert_eq!(
        data.properties
            .iter()
            .find(|property| property.parameter == Parameter::Pan)
            .unwrap()
            .assigned,
        0.75
    );
    engine.next_frame();
    let sample = engine.inspection_snapshot().samples[0];
    assert_eq!(sample.value(Parameter::Gain, true), Some(0.8));
    assert_eq!(sample.value(Parameter::Pan, true), Some(0.5));
}
