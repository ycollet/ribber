use ribber::{
    analysis::{Snapshot, Source},
    engine::{AudioCommand, Engine},
    geometry::World,
    scripting::{Program, Runtime},
};
use std::{
    alloc::{GlobalAlloc, Layout, System},
    cell::Cell,
};

#[path = "common/soundfont.rs"]
mod soundfont_fixture;

#[test]
fn soundfont_voices_never_allocate_or_reclaim_on_the_small_audio_stack() {
    let directory = tempfile::tempdir().unwrap();
    soundfont_fixture::create(directory.path());
    let mut runtime = Runtime::new().unwrap();
    runtime.set_base_dir(directory.path().into());
    let mut engine = Box::new(Engine::new(8000).unwrap());
    let commands = runtime
        .evaluate(
            "for(var i=0;i<16;i++){var s=Soundfont(0);s.chord.seq([0,2,4,6,8,10,12,14],1/16);}",
        )
        .unwrap()
        .audio;
    std::thread::Builder::new()
        .stack_size(128 * 1024)
        .spawn(move || {
            TRACK_MEMORY.set(true);
            for command in &commands {
                engine.apply_ref(command).unwrap();
            }
            let mut audible = false;
            for _ in 0..5000 {
                let frame = engine.next_frame();
                assert!(frame.iter().all(|value| value.is_finite()));
                audible |= frame[0].abs() > 0.01;
            }
            engine.reset();
            TRACK_MEMORY.set(false);
            assert_eq!(MEMORY_EVENTS.get(), 0);
            assert!(audible);
            assert_eq!(engine.next_frame(), [0.0; 2]);
        })
        .unwrap()
        .join()
        .unwrap();
}

thread_local! {
    static TRACK_MEMORY: Cell<bool> = const { Cell::new(false) };
    static MEMORY_EVENTS: Cell<usize> = const { Cell::new(0) };
}

struct TrackedAllocator;

impl TrackedAllocator {
    fn record() {
        let _ = TRACK_MEMORY.try_with(|enabled| {
            if enabled.get() {
                let _ = MEMORY_EVENTS.try_with(|events| events.set(events.get() + 1));
            }
        });
    }
}

unsafe impl GlobalAlloc for TrackedAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        Self::record();
        unsafe { System.alloc(layout) }
    }
    unsafe fn dealloc(&self, pointer: *mut u8, layout: Layout) {
        Self::record();
        unsafe { System.dealloc(pointer, layout) }
    }
    unsafe fn realloc(&self, pointer: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        Self::record();
        unsafe { System.realloc(pointer, layout, size) }
    }
}

#[global_allocator]
static ALLOCATOR: TrackedAllocator = TrackedAllocator;

fn apply(program: Program, engine: &mut Engine, world: &mut World) {
    for command in program.audio {
        engine.apply(command).unwrap();
    }
    world.set_analysis_snapshot(Some(engine.analysis_snapshot()));
    for command in program.graphics {
        world
            .apply_at(command, engine.position(), engine.seconds())
            .unwrap();
    }
}

fn render(engine: &mut Engine, world: &mut World, count: usize) -> Snapshot {
    for _ in 0..count {
        engine.next_frame();
    }
    let snapshot = engine.analysis_snapshot();
    world.set_analysis_snapshot(Some(snapshot));
    world
        .tick_with_tempo(engine.position(), engine.seconds(), engine.bpm())
        .unwrap();
    snapshot
}

#[test]
fn native_analysis_drives_mappings_and_survives_worker_scene_snapshots() {
    let mut runtime = Runtime::new().unwrap();
    let mut engine = Engine::new(48_000).unwrap();
    let mut world = World::default();
    apply(
        runtime
            .evaluate(
                "s=Sine({gain:.5});sphere=Sphere().render();sphere.radius.map(s,4,1);FFT.start();",
            )
            .unwrap(),
        &mut engine,
        &mut world,
    );
    let snapshot = render(&mut engine, &mut world, 2048);
    let amplitude = snapshot.values[0];
    assert!(amplitude > 0.01 && amplitude <= 1.0);
    let expected = (amplitude * 4.0 + 1.0).clamp(0.05, 4.0);
    assert!((f64::from(world.scene.radius) - expected).abs() < 1e-6);
    runtime.set_analysis_snapshot(Some(snapshot)).unwrap();
    apply(
        runtime
            .evaluate("sphere.rotate(25);sphere.radius.multiplier=2;sphere.radius.offset=.5;")
            .unwrap(),
        &mut engine,
        &mut world,
    );
    world
        .tick_with_tempo(engine.position(), engine.seconds(), engine.bpm())
        .unwrap();
    assert!((f64::from(world.scene.radius) - (amplitude * 2.0 + 0.5)).abs() < 1e-6);
    apply(
        runtime.evaluate("sphere.radius=1.25;").unwrap(),
        &mut engine,
        &mut world,
    );
    render(&mut engine, &mut world, 64);
    assert_eq!(world.scene.radius, 1.25);
}

#[test]
fn mappings_support_unrendered_shapes_textures_camera_and_paused_edits() {
    let mut runtime = Runtime::new().unwrap();
    let mut engine = Engine::new(48_000).unwrap();
    let mut world = World::default();
    apply(runtime.evaluate(
        "s=Sine({gain:.2});leaf=Sphere();leaf.radius=s;t=Texture('noise');leaf.texture(t).render();t.time.map(s,20,0);Graphics.camera.pos.x.map(s,2,-1);Blur().amount.map(s,2,0);"
    ).unwrap(), &mut engine, &mut world);
    let snapshot = render(&mut engine, &mut world, 2048);
    let amplitude = snapshot.values[0];
    assert!((f64::from(world.scene.textures[0].unwrap().time) - amplitude * 20.0).abs() < 1e-6);
    assert!((f64::from(world.scene.camera.position[0]) - (amplitude * 2.0 - 1.0)).abs() < 1e-6);
    assert!((f64::from(world.scene.settings.blur) - amplitude * 2.0).abs() < 1e-6);
    runtime.set_analysis_snapshot(Some(snapshot)).unwrap();
    apply(
        runtime
            .evaluate(
                "Graphics.camera.lookAt(0,0,5);Graphics.animate=false;leaf.radius.map(s,100,1);",
            )
            .unwrap(),
        &mut engine,
        &mut world,
    );
    assert_eq!(world.scene.radius, 4.0);
    apply(
        runtime.evaluate("s.gain=0;").unwrap(),
        &mut engine,
        &mut world,
    );
    render(&mut engine, &mut world, 1024);
    assert_eq!(world.scene.radius, 4.0);
    apply(
        runtime.evaluate("Graphics.animate=true;").unwrap(),
        &mut engine,
        &mut world,
    );
    render(&mut engine, &mut world, 64);
    assert_eq!(world.scene.radius, 1.0);
}

#[test]
fn clipped_texture_mappings_preserve_stored_bounds_across_scene_snapshots() {
    let mut runtime = Runtime::new().unwrap();
    let mut engine = Engine::new(48_000).unwrap();
    let mut world = World::default();
    apply(
        runtime
            .evaluate(
                "s=Sine({gain:0});p=Plane().texture('dots').render();p.texture.radius.map(s,3,0);",
            )
            .unwrap(),
        &mut engine,
        &mut world,
    );
    render(&mut engine, &mut world, 1024);
    assert_eq!(world.scene.textures[0].unwrap().radius, 0.01);
    apply(
        runtime
            .evaluate("p.rotate(45);Graphics.camera.pos.z=4;")
            .unwrap(),
        &mut engine,
        &mut world,
    );
    render(&mut engine, &mut world, 64);
    assert_eq!(world.scene.textures[0].unwrap().radius, 0.01);
}

#[test]
fn out_numbers_callbacks_and_fft_observe_native_snapshots_without_redundant_commands() {
    let mut runtime = Runtime::new().unwrap();
    let mut engine = Engine::new(48_000).unwrap();
    let mut world = World::default();
    apply(
        runtime
            .evaluate(
                "s=Sine({gain:.5});s.out(1,0,64);f=s.follow(4,1);FFT.start([150,1400,24000]);",
            )
            .unwrap(),
        &mut engine,
        &mut world,
    );
    let snapshot = render(&mut engine, &mut world, 2048);
    runtime.set_analysis_snapshot(Some(snapshot)).unwrap();
    let program = runtime
        .evaluate("console.log([s.__out,s.out(-4,1),f(),+f,FFT.low,FFT[0],FFT[7]]);")
        .unwrap();
    assert!(program.audio.is_empty());
    let values: Vec<f64> = serde_json::from_str(&program.logs[0].1).unwrap();
    assert_eq!(values[0], snapshot.values[0]);
    assert_eq!(values[1], snapshot.values[0] * 4.0 + 1.0);
    assert_eq!(values[2], values[1]);
    assert_eq!(values[3], values[1]);
    assert_eq!(values[4], snapshot.bands[0]);
    assert_eq!(values[5], values[4]);
    assert_eq!(values[6], 0.0);
    assert!(snapshot.bands[..3].iter().any(|value| *value > 0.001));
    let program = runtime
        .evaluate("s.out(1,0,128);FFT.windowSize*=.25;")
        .unwrap();
    assert_eq!(program.audio.len(), 2);
    apply(program, &mut engine, &mut world);
    assert_eq!(engine.analysis_snapshot().values[0], 0.0);
    assert_eq!(engine.analysis_snapshot().bands, [0.0; 8]);
    assert_eq!(runtime.evaluate("s.out(1,0,128);").unwrap().audio.len(), 0);
}

#[test]
fn effect_bus_taps_sum_incoming_audio_before_master_gain_and_fft_uses_the_master() {
    let mut runtime = Runtime::new().unwrap();
    let mut engine = Engine::new(48_000).unwrap();
    let mut world = World::default();
    apply(runtime.evaluate(
        "bus=Bus2();s=Sine({gain:.5});s.disconnect().connect(bus);s.out(1,0,64);bus.out(1,0,64);FFT.start();Out.gain=0;"
    ).unwrap(), &mut engine, &mut world);
    for _ in 0..2048 {
        assert_eq!(engine.next_frame(), [0.0; 2]);
    }
    let snapshot = engine.analysis_snapshot();
    assert!(snapshot.values[0] > 0.01);
    assert!(snapshot.values[16] > 0.01);
    assert_eq!(snapshot.bands, [0.0; 8]);
    apply(
        runtime.evaluate("bus.gain=0;").unwrap(),
        &mut engine,
        &mut world,
    );
    let snapshot = render(&mut engine, &mut world, 64);
    assert!(snapshot.values[0] > 0.01);
    assert_eq!(snapshot.values[16], 0.0);
}

#[test]
fn subtree_stop_clear_and_source_reuse_do_not_leak_old_envelopes() {
    let mut runtime = Runtime::new().unwrap();
    let mut engine = Engine::new(48_000).unwrap();
    let mut world = World::default();
    apply(runtime.evaluate(
        "s=Sine();a=Sphere();b=Sphere();root=Union(a,b).render();a.radius.map(s,4,1);b.radius.map(s,2,1);"
    ).unwrap(), &mut engine, &mut world);
    let snapshot = render(&mut engine, &mut world, 2048);
    let source = Source {
        id: 0,
        effect: false,
        version: snapshot.versions[0],
    };
    let held = world
        .scene
        .nodes
        .iter()
        .find(|node| node.id == 0)
        .unwrap()
        .parameters[0];
    apply(
        runtime.evaluate("a.stop();s.gain=0;").unwrap(),
        &mut engine,
        &mut world,
    );
    render(&mut engine, &mut world, 1024);
    assert_eq!(
        world
            .scene
            .nodes
            .iter()
            .find(|node| node.id == 0)
            .unwrap()
            .parameters[0],
        held
    );
    assert_eq!(
        world
            .scene
            .nodes
            .iter()
            .find(|node| node.id == 1)
            .unwrap()
            .parameters[0],
        1.0
    );
    apply(
        runtime
            .evaluate("s.dispose();replacement=Sine();replacement.out();")
            .unwrap(),
        &mut engine,
        &mut world,
    );
    let snapshot = render(&mut engine, &mut world, 1024);
    assert!(snapshot.values[0] > 0.01);
    assert_ne!(snapshot.versions[0], source.version);
    assert_eq!(snapshot.value(source), 0.0);
    assert_eq!(
        world
            .scene
            .nodes
            .iter()
            .find(|node| node.id == 1)
            .unwrap()
            .parameters[0],
        1.0
    );
    apply(
        runtime
            .evaluate("Gibber.clear();console.log([FFT.low,FFT.windowSize]);")
            .unwrap(),
        &mut engine,
        &mut world,
    );
    assert_eq!(engine.analysis_snapshot(), Snapshot::default());
    assert!(world.scene.nodes.is_empty());
}

#[test]
fn invalid_mapping_or_fft_settings_leave_existing_handles_unchanged() {
    let mut runtime = Runtime::new().unwrap();
    runtime
        .evaluate("s=Sine();sphere=Sphere().render();sphere.radius.map(s,4,1);FFT.start();")
        .unwrap();
    let program = runtime.evaluate(
        "for(const f of [()=>sphere.radius.map(s,Infinity,0),()=>sphere.radius.map({},1,0),()=>sphere.radius.offset=NaN,()=>FFT.start([500,100]),()=>FFT.windowSize=65,()=>s.out(1,0,63)]){try{f()}catch(e){console.log(e.name)}}console.log([sphere.radius.multiplier,sphere.radius.offset,FFT.windowSize]);"
    ).unwrap();
    assert!(program.audio.is_empty());
    assert!(program.graphics.is_empty());
    assert_eq!(program.logs.len(), 7);
    assert_eq!(program.logs[6].1, "[4,1,512]");
}

#[test]
fn fft_analysis_does_not_change_audio_or_advance_while_transport_is_paused() {
    let mut runtime = Runtime::new().unwrap();
    let mut analyzed = Engine::new(48_000).unwrap();
    let mut plain = Engine::new(48_000).unwrap();
    for command in runtime
        .evaluate("s=Sine();s.out();FFT.start();")
        .unwrap()
        .audio
    {
        if !matches!(command, AudioCommand::Analyze { .. } | AudioCommand::Fft(_)) {
            plain.apply(command.clone()).unwrap();
        }
        analyzed.apply(command).unwrap();
    }
    for _ in 0..2048 {
        assert_eq!(analyzed.next_frame(), plain.next_frame());
    }
    let before = analyzed.analysis_snapshot();
    analyzed.apply(AudioCommand::Transport(false)).unwrap();
    for _ in 0..512 {
        assert_eq!(analyzed.next_frame(), [0.0; 2]);
    }
    assert_eq!(analyzed.analysis_snapshot(), before);
}

#[test]
fn analysis_at_capacity_never_allocates_or_reclaims_on_the_small_audio_stack() {
    let mut runtime = Runtime::new().unwrap();
    let mut engine = Box::new(Engine::new(8000).unwrap());
    runtime.set_sample_rate(8000).unwrap();
    let mut commands = runtime
        .evaluate("for(var i=0;i<16;i++){var s=Sine();s.out(1,0,8192);}")
        .unwrap()
        .audio;
    commands.extend(runtime.evaluate(
        "for(var i=0;i<8;i++)Bus2().out(1,0,8192);FFT.windowSize=8192;FFT.start([100,200,400,800,1600,2200,3000,4000]);"
    ).unwrap().audio);
    std::thread::Builder::new()
        .stack_size(128 * 1024)
        .spawn(move || {
            TRACK_MEMORY.set(true);
            for command in &commands {
                engine.apply_ref(command).unwrap();
            }

            for _ in 0..20_000 {
                assert!(engine.next_frame().iter().all(|value| value.is_finite()));
            }
            let snapshot = engine.analysis_snapshot();
            engine.reset();
            TRACK_MEMORY.set(false);
            assert_eq!(MEMORY_EVENTS.get(), 0);
            assert!(snapshot.versions.iter().all(|version| *version != 0));
            assert!(snapshot.bands.iter().any(|value| *value > 0.001));
            assert_eq!(engine.analysis_snapshot(), Snapshot::default());
        })
        .unwrap()
        .join()
        .unwrap();
}

#[test]
fn inspection_at_capacity_never_allocates_or_reclaims_on_the_small_audio_stack() {
    let mut runtime = Runtime::new().unwrap();
    let mut engine = Box::new(Engine::new(8000).unwrap());
    let commands = runtime.evaluate(
        "sources=[];for(var i=0;i<8;i++)sources.push(Sine({gain:.5}));for(var s of sources)s.inspect();"
    ).unwrap().audio;
    std::thread::Builder::new()
        .stack_size(128 * 1024)
        .spawn(move || {
            TRACK_MEMORY.set(true);
            for command in &commands {
                engine.apply_ref(command).unwrap();
            }
            engine.next_frame();
            let snapshot = engine.inspection_snapshot();
            engine.reset();
            TRACK_MEMORY.set(false);
            assert_eq!(MEMORY_EVENTS.get(), 0);
            assert!(snapshot.samples.iter().all(|sample| sample.request != 0
                && sample.value(ribber::engine::Parameter::Gain, false) == Some(0.5)));
            assert!(
                engine
                    .inspection_snapshot()
                    .samples
                    .iter()
                    .all(|sample| sample.request == 0)
            );
        })
        .unwrap()
        .join()
        .unwrap();
}
