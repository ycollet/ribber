use ribber::{engine::Engine, geometry::World, scripting::Runtime};

const VIBRATO: &str = "var Tone=Make({name:'Tone',type:'Ugen',\
    properties:{frequency:220,modFrequency:4,modDepth:10,gain:.15},\
    constructor:function(){const g=Gibberish.genish;\
    const graph=g.mul(g.cycle(g.add(g.in('frequency'),\
    g.mul(g.cycle(g.in('modFrequency')),g.in('modDepth')))),g.in('gain'));return graph;}});";

fn apply(runtime: &mut Runtime, engine: &mut Engine, source: &str) {
    let program = runtime.evaluate(source).unwrap();
    let mut graphics = World::default();
    for command in program.graphics {
        graphics.apply(command, engine.seconds()).unwrap();
    }
    for command in program.audio {
        engine.apply(command).unwrap();
    }
}

#[test]
fn vibrato_graph_matches_a_native_sample_reference_without_worker_callbacks() {
    let mut runtime = Runtime::new().unwrap();
    let mut engine = Engine::new(8000).unwrap();
    apply(
        &mut runtime,
        &mut engine,
        &format!("{VIBRATO}var s=Tone();"),
    );
    assert_eq!(engine.next_frame(), [0.0; 2]);
    apply(&mut runtime, &mut engine, "s.connect();");
    let mut phase = 0.0;
    let mut modulation = 0.0_f64;
    for _ in 0..8000 {
        let dt = 1.0 / 8000.0;
        modulation = (modulation + 4.0 * dt).fract();
        let frequency = 220.0 + (modulation * std::f64::consts::TAU).sin() * 10.0;
        phase = (phase + frequency * dt).fract();
        let expected =
            ((phase * std::f64::consts::TAU).sin() * 0.15 * std::f64::consts::FRAC_1_SQRT_2 * 0.8)
                .tanh() as f32;
        let frame = engine.next_frame();
        assert!(
            (frame[0] - expected).abs() < 1e-6,
            "{frame:?} != {expected}"
        );
        assert_eq!(frame[0], frame[1]);
    }
    assert!(!runtime.evaluate("s.frequency=330;").unwrap().has_onframe);
}

#[test]
fn inputs_sequence_fade_and_share_repeated_names_without_resetting_other_inputs() {
    let mut runtime = Runtime::new().unwrap();
    let mut engine = Engine::new(8000).unwrap();
    apply(
        &mut runtime,
        &mut engine,
        "var Tone=Make({name:'Level',type:'Ugen',properties:{level:.1,unused:5},\
        constructor:function(){const g=Gibberish.genish;return g.add(g.in('level'),g.in('level'));}});\
        var s=Tone().connect();if(s.unused!==undefined)throw Error('Unused property');\
        s.level.seq([.1,.2],1/4);",
    );
    engine.next_frame();
    assert_eq!(engine.signal_snapshot().values[0], Some(0.2));
    for _ in 0..4000 {
        engine.next_frame();
    }
    assert_eq!(engine.signal_snapshot().values[0], Some(0.4));
    assert!(runtime.evaluate("s.level=1;").is_err());
    runtime
        .evaluate("if(Number(s.level)!==.1)throw Error('Rejected assignment changed the getter');")
        .unwrap();
    apply(
        &mut runtime,
        &mut engine,
        "s.level[0].stop();s.level[0].start();s.level[0].clear();s.level.fade(0,.2,1/4);",
    );
    for _ in 0..2001 {
        engine.next_frame();
    }
    assert!((engine.signal_snapshot().values[0].unwrap() - 0.2).abs() < 1e-6);
    apply(&mut runtime, &mut engine, "s.stop();");
    assert_eq!(engine.next_frame(), [0.0; 2]);
}

#[test]
fn later_created_signals_connect_additively_and_disconnect_without_losing_the_base() {
    let mut runtime = Runtime::new().unwrap();
    let mut engine = Engine::new(8000).unwrap();
    apply(
        &mut runtime,
        &mut engine,
        "var Tone=Make({name:'Level',type:'Ugen',properties:{level:.2},\
        constructor:()=>{const g=Gibberish.genish;return g.mul(g.in('level'),.5);}});\
        var s=Tone().connect();var modulation=gen(.1);modulation.connect(s.level);",
    );
    engine.next_frame();
    assert!((engine.signal_snapshot().values[0].unwrap() - 0.15).abs() < 1e-9);
    apply(&mut runtime, &mut engine, "modulation.disconnect(s.level);");
    engine.next_frame();
    assert_eq!(engine.signal_snapshot().values[0], Some(0.1));
    apply(&mut runtime, &mut engine, "s.level=gen(.4);");
    engine.next_frame();
    assert_eq!(engine.signal_snapshot().values[0], Some(0.2));
    apply(&mut runtime, &mut engine, "s.dispose();");
    assert_eq!(engine.next_frame(), [0.0; 2]);
    assert!(runtime.evaluate("s.level=1;").is_err());
}

#[test]
fn unsupported_constructors_and_excessive_graphs_fail_without_running_the_constructor() {
    let mut runtime = Runtime::new().unwrap();
    runtime.evaluate("var calls=0;").unwrap();
    for constructor in [
        "function(){calls++;return 0;}",
        "function(){while(true){}return 0;}",
        "function(){return Math.sin(1);}",
        "function(){const g=Gibberish.genish;return g.noise();}",
        "function(){return captured;}",
        "function(x){return x;}",
        "async function(){return 0;}",
        "function(){const g=Gibberish.genish;return g.in('missing');}",
        "function(){const g=Gibberish.genish;const a=g.cycle(220);\
        const b=g.add(a,a);const c=g.add(b,b);const d=g.add(c,c);\
        return g.mul(g.add(d,d),.01);}",
    ] {
        let source = format!("Make({{name:'Bad',type:'Ugen',constructor:{constructor}}});");
        assert!(runtime.evaluate(&source).is_err(), "{source}");
    }
    runtime
        .evaluate("if(calls!==0||__ribberSynths.some(x=>x!==null))throw Error('Constructor ran');")
        .unwrap();
    assert!(
        runtime
            .evaluate("Gibberish.genish.noise();")
            .err()
            .unwrap()
            .contains("only inside Make")
    );
    assert!(
        runtime
            .evaluate("Make({name:'Bad',type:'Synth',constructor:()=>0});")
            .is_err()
    );
    for source in [
        "Make({name:'Bad',type:'Ugen',properties:{connect:0},constructor:()=>0});",
        "Make({name:'Bad',type:'Ugen',properties:{a:0,b:0,c:0,d:0,e:0,f:0,g:0,h:0,i:0},constructor:()=>0});",
        "Make({name:'Bad',type:'Ugen',constructor:()=>2});",
    ] {
        assert!(runtime.evaluate(source).is_err(), "{source}");
    }
}

#[test]
fn instances_keep_independent_inputs_and_disposal_reclaims_native_slots() {
    let mut runtime = Runtime::new().unwrap();
    let mut engine = Engine::new(8000).unwrap();
    apply(
        &mut runtime,
        &mut engine,
        "var Tone=Make({name:'Level',type:'Ugen',properties:{level:.1},\
        constructor:()=>{const g=Gibberish.genish;return g.in('level');}});\
        var a=Tone({level:.2}).connect();var b=Tone({level:.4}).connect();a.level=.3;",
    );
    engine.next_frame();
    assert_eq!(engine.signal_snapshot().values[..2], [Some(0.3), Some(0.4)]);
    apply(&mut runtime, &mut engine, "a.dispose();b.dispose();");
    for _ in 0..20 {
        apply(
            &mut runtime,
            &mut engine,
            "for(let i=0;i<4;i++){var s=Tone().connect();s.dispose();}",
        );
        assert_eq!(engine.next_frame(), [0.0; 2]);
        assert!(engine.signal_snapshot().values.iter().all(Option::is_none));
    }
    apply(
        &mut runtime,
        &mut engine,
        "var last=Tone().connect();Gibber.clear();",
    );
    assert!(runtime.evaluate("last.level.valueOf();").is_err());
    assert_eq!(engine.next_frame(), [0.0; 2]);
}

#[test]
fn unchanged_upstream_make_tutorial_builds_and_renders_native_graphs() {
    let source = include_str!("../compatibility/gibber/examples/make.js");
    let mut runtime = Runtime::new().unwrap();
    let program = runtime.evaluate(source).unwrap();
    assert!(!program.has_onframe);
    let mut engine = Engine::new(8000).unwrap();
    for command in program.audio {
        engine.apply(command).unwrap();
    }
    let mut audible = false;
    for _ in 0..8000 {
        let frame = engine.next_frame();
        assert!(
            frame
                .iter()
                .all(|value| value.is_finite() && value.abs() <= 1.0)
        );
        audible |= frame[0].abs() > 0.01;
    }
    assert!(audible);
}
