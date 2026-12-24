use ribber::{engine::Engine, geometry::World, scripting::Runtime};

fn apply(runtime: &mut Runtime, world: &mut World, source: &str) {
    let program = runtime.evaluate(source).unwrap();
    for command in program.graphics {
        world.apply(command, 0.0).unwrap();
    }
}

#[test]
fn p5_static_drawing_preserves_order_colors_and_translation() {
    let mut runtime = Runtime::new().unwrap();
    let mut world = World::default();
    apply(
        &mut runtime,
        &mut world,
        "use('p5');background(0);fill(255,0,0);translate(20,30);rect(100,100,50,50);",
    );
    world.tick(0.0, 0.0).unwrap();
    let video = world.scene.uniform(0.0, 1.0).unwrap().video;
    assert_eq!(video.settings[0], 1.0);
    assert_eq!(video.settings[1], 1.0);
    assert_eq!(video.rects[0].bounds, [120.0, 130.0, 50.0, 50.0]);
    assert_eq!(video.rects[0].color, [1.0, 0.0, 0.0, 1.0]);
    apply(&mut runtime, &mut world, "background(64);rect(0,0,10,10);");
    assert_eq!(world.scene.video.uniform.settings[1], 1.0);
    assert!((world.scene.video.uniform.background[0] - 64.0 / 255.0).abs() < 1e-6);
}

#[test]
fn native_drawing_callbacks_keep_private_state_and_replace_cleanly() {
    let mut runtime = Runtime::new().unwrap();
    let mut world = World::default();
    apply(
        &mut runtime,
        &mut world,
        "use('p5');P5.draw((x)=>{background(0);fill(255,0,0);rect(x+=5,height/2,50,50);if(x>width)x=0},{x:0});",
    );
    for (frame, x) in [5.0, 10.0, 15.0].into_iter().enumerate() {
        world.tick(0.0, frame as f64 / 30.0).unwrap();
        assert_eq!(
            world.scene.video.uniform.rects[0].bounds,
            [x, 300.0, 50.0, 50.0]
        );
        assert_eq!(world.scene.video.uniform.settings[1], 1.0);
    }
    apply(&mut runtime, &mut world, "draw=()=>rect(100,100,50,50);");
    world.tick(0.0, 1.0).unwrap();
    assert_eq!(
        world.scene.video.uniform.rects[0].bounds,
        [100.0, 100.0, 50.0, 50.0]
    );
    apply(&mut runtime, &mut world, "draw=null;");
    world.tick(0.0, 2.0).unwrap();
    assert_eq!(
        world.scene.video.uniform.rects[0].bounds,
        [100.0, 100.0, 50.0, 50.0]
    );
}

#[test]
fn failed_native_drawing_keeps_the_last_frame_and_unrelated_audio() {
    let mut runtime = Runtime::new().unwrap();
    let mut world = World::default();
    let mut engine = Engine::new(8000).unwrap();
    let program=runtime.evaluate("use('p5');background(0);fill(255);rect(0,0,10,10);Synth().note(0);draw=()=>{rect(20,20,10,10);rect(0,0,-1,1)};").unwrap();
    for command in program.audio {
        engine.apply(command).unwrap();
    }
    for command in program.graphics {
        world.apply(command, 0.0).unwrap();
    }
    world.tick(0.0, 0.0).unwrap();
    assert!(
        world
            .take_video_error()
            .unwrap()
            .contains("drawing canceled")
    );
    assert_eq!(world.scene.video.uniform.settings[1], 1.0);
    assert_eq!(
        world.scene.video.uniform.rects[0].bounds,
        [0.0, 0.0, 10.0, 10.0]
    );
    world.tick(0.0, 1.0).unwrap();
    assert!(world.take_video_error().is_none());
    assert!((0..1000).any(|_| engine.next_frame().iter().any(|v| v.abs() > 0.001)));
}

#[test]
fn hydra_chains_compile_native_graphs_and_sample_callbacks_once_per_frame() {
    let mut runtime = Runtime::new().unwrap();
    let mut world = World::default();
    apply(
        &mut runtime,
        &mut world,
        "use('hydra').then(init=>init());osc(()=>10+Math.sin(time)*2,.1,1).kaleid(4).modulate(noise(10,.1)).out();",
    );
    world.tick(0.0, 0.0).unwrap();
    assert_eq!(world.scene.video.uniform.settings[0], 2.0);
    assert_eq!(world.scene.video.uniform.settings[2], 3.0);
    assert_eq!(world.scene.video.uniform.nodes[0].values[0], 10.0);
    assert_eq!(world.scene.video.uniform.nodes[3].links, [3, 1, 2, 0]);
    world.tick(0.0, std::f64::consts::FRAC_PI_2).unwrap();
    assert!((world.scene.video.uniform.nodes[0].values[0] - 12.0).abs() < 1e-6);
}

#[test]
fn hydra_inputs_reuse_native_audio_analysis_and_signals() {
    let mut runtime = Runtime::new().unwrap();
    let mut world = World::default();
    apply(
        &mut runtime,
        &mut world,
        "use('hydra');var k=Kick();osc(gen(10+cycle(1)),.1,1).kaleid(k.follow(25,2)).out();",
    );
    let mut snapshot = ribber::analysis::Snapshot::default();
    snapshot.versions[0] = 1;
    snapshot.values[0] = 0.2;
    world.set_analysis_snapshot(Some(snapshot));
    world.tick(0.0, 0.0).unwrap();
    assert_eq!(world.scene.video.uniform.nodes[1].values[0], 7.0);
    world.tick(0.0, 0.25).unwrap();
    assert!((world.scene.video.uniform.nodes[0].values[0] - 11.0).abs() < 1e-5);
}

#[test]
fn clearing_and_hush_invalidate_or_stop_video_without_clearing_audio() {
    let mut runtime = Runtime::new().unwrap();
    let mut world = World::default();
    apply(
        &mut runtime,
        &mut world,
        "use('hydra');var h=osc().out();hush();",
    );
    world.tick(0.0, 1.0).unwrap();
    assert_eq!(world.scene.video.uniform.settings[0], 0.0);
    apply(
        &mut runtime,
        &mut world,
        "osc().out();Graphics.clear();use('hydra');",
    );
    assert!(
        runtime
            .evaluate("h.out();")
            .err()
            .unwrap()
            .contains("cleared")
    );
    world.tick(0.0, 2.0).unwrap();
    assert_eq!(world.scene.video.uniform.settings[0], 0.0);
    apply(&mut runtime, &mut world, "osc(10).out();");
    world.tick(0.0, 3.0).unwrap();
    assert_eq!(world.scene.video.uniform.settings[0], 2.0);
}

#[test]
fn video_rejects_unknown_extensions_browser_callbacks_and_excess_capacity() {
    for (source, expected) in [
        (
            "use('https://example.org/library.js');",
            "only 'p5' and 'hydra'",
        ),
        ("rect(1,2,3,4);", "Call use('p5')"),
        (
            "use('p5');draw=()=>document.createElement('canvas');",
            "Native drawing cannot",
        ),
        (
            "use('p5');x=0;draw=()=>rect(x++,100,50,50);",
            "Inaccessible",
        ),
        (
            "use('hydra');osc(()=>{while(true){}return 1}).out();",
            "loops remain unsupported",
        ),
        ("use('hydra');osc().out(1);", "one output"),
        (
            "use('p5');for(let i=0;i<33;i++)rect(i,0,1,1);",
            "32 rectangles",
        ),
        (
            "use('hydra');let h=osc();for(let i=0;i<16;i++)h=h.kaleid(4);h.out();",
            "16 graph nodes",
        ),
    ] {
        let error = Runtime::new()
            .unwrap()
            .evaluate(source)
            .err()
            .expect("unsupported video must fail");
        assert!(error.contains(expected), "{source}: {error}");
    }
}

#[test]
fn hydra_fft_follow_uses_live_versioned_bands_instead_of_worker_snapshots() {
    let mut runtime = Runtime::new().unwrap();
    let mut world = World::default();
    apply(
        &mut runtime,
        &mut world,
        "use('hydra');FFT.start();osc(FFT.follow(0,20,2)).modulate(noise(FFT.follow(2,500))).out();",
    );
    let mut snapshot = ribber::analysis::Snapshot {
        fft_version: 1,
        ..Default::default()
    };
    snapshot.bands[0] = 0.25;
    snapshot.bands[2] = 0.5;
    world.set_analysis_snapshot(Some(snapshot));
    world.tick(0.0, 0.0).unwrap();
    assert_eq!(world.scene.video.uniform.nodes[0].values[0], 7.0);
    assert_eq!(world.scene.video.uniform.nodes[1].values[0], 250.0);
    snapshot.fft_version = 2;
    world.set_analysis_snapshot(Some(snapshot));
    world.tick(0.0, 1.0).unwrap();
    assert_eq!(world.scene.video.uniform.nodes[0].values[0], 2.0);
    assert_eq!(world.scene.video.uniform.nodes[1].values[0], 0.01);
}

#[test]
fn failed_video_parameters_keep_the_previous_frame_and_report_only_once() {
    let mut runtime = Runtime::new().unwrap();
    let mut world = World::default();
    apply(&mut runtime, &mut world, "use('hydra');osc(10).out();");
    world.tick(0.0, 0.0).unwrap();
    apply(&mut runtime, &mut world, "osc(()=>1/0).out();");
    world.tick(0.0, 1.0).unwrap();
    assert!(
        world
            .take_video_error()
            .unwrap()
            .contains("parameter callback")
    );
    assert_eq!(world.scene.video.uniform.nodes[0].values[0], 10.0);
    world.tick(0.0, 2.0).unwrap();
    assert!(world.take_video_error().is_none());
    assert_eq!(world.scene.video.uniform.nodes[0].values[0], 10.0);
}

#[test]
fn raw_video_graphs_reject_cycles_and_excess_expanded_work() {
    use ribber::{
        scripting::RawControl,
        video::{Kind, RawGraph, RawInput, RawNode},
    };
    let value = |value| RawInput::Control {
        control: Box::new(RawControl::Value { value }),
    };
    let source = RawNode {
        kind: Kind::Osc,
        inputs: vec![value(10.0), value(0.1), value(1.0)],
        children: vec![],
    };
    let cyclic = RawGraph {
        nodes: vec![
            source.clone(),
            RawNode {
                kind: Kind::Kaleid,
                inputs: vec![value(4.0)],
                children: vec![1],
            },
        ],
    };
    assert!(
        cyclic
            .compile()
            .err()
            .unwrap()
            .contains("Invalid native video graph")
    );
    let mut nodes = vec![source];
    for index in 0..5 {
        nodes.push(RawNode {
            kind: Kind::Modulate,
            inputs: vec![value(0.1)],
            children: vec![index, index],
        });
    }
    assert!(
        RawGraph { nodes }
            .compile()
            .err()
            .unwrap()
            .contains("32 expanded graph visits")
    );
}

#[test]
fn p5_dimensions_do_not_replace_existing_script_variables() {
    let mut runtime = Runtime::new().unwrap();
    runtime
        .evaluate("var width=3;var height=4;use('hydra');")
        .unwrap();
    assert!(
        runtime
            .evaluate("use('p5');")
            .err()
            .unwrap()
            .contains("existing variables are preserved")
    );
    runtime
        .evaluate("if(width!==3 || height!==4)throw new Error('changed variables');")
        .unwrap();
    let mut runtime = Runtime::new().unwrap();
    runtime.evaluate("use('p5');Graphics.clear();").unwrap();
    runtime.evaluate("var width=3;var height=4;").unwrap();
}

#[test]
fn loading_hydra_preserves_native_audio_noise() {
    let program = Runtime::new()
        .unwrap()
        .evaluate("use('hydra');var s=Synth();s.gain=gen(noise());")
        .unwrap();
    let mut engine = Engine::new(8000).unwrap();
    for command in program.audio {
        engine.apply(command).unwrap();
    }
    for _ in 0..100 {
        assert!(engine.next_frame().iter().all(|v| v.is_finite()));
    }
}
