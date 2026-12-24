use eframe::egui::{self, Key, Modifiers as M};
use ribber::{
    controls::{self, Execution, Scope, Shortcut, Timing},
    editor,
    preload::Preload,
};

fn key(key: Key, modifiers: M, editor: bool, completing: bool) -> Option<Shortcut> {
    let ctx = egui::Context::default();
    let mut action = None;
    let _ = ctx.run_ui(
        egui::RawInput {
            modifiers,
            events: vec![egui::Event::Key {
                key,
                physical_key: Some(key),
                pressed: true,
                repeat: false,
                modifiers,
            }],
            ..Default::default()
        },
        |_| {
            action = controls::shortcut(&ctx, editor, completing);
        },
    );
    action
}

#[test]
fn execution_shortcuts_cover_platform_selection_line_block_and_timing() {
    for modifiers in [M::CTRL, M::COMMAND] {
        assert_eq!(
            key(Key::Enter, modifiers, true, false),
            Some(Shortcut::Execute(Execution {
                scope: Scope::Line,
                timing: Timing::Bar
            }))
        );
        for (extra, keycode, action) in [
            (M::NONE, Key::Period, Shortcut::Clear),
            (M::SHIFT, Key::Period, Shortcut::Clear),
            (M::NONE, Key::H, Shortcut::Hide),
            (M::ALT, Key::B, Shortcut::Background),
            (M::NONE, Key::Equals, Shortcut::Font(1)),
            (M::NONE, Key::Minus, Shortcut::Font(-1)),
            (M::SHIFT, Key::C, Shortcut::Camera),
            (M::SHIFT, Key::S, Shortcut::SavePreload),
            (M::SHIFT, Key::L, Shortcut::LoadPreload),
        ] {
            assert_eq!(key(keycode, modifiers | extra, true, false), Some(action));
        }
        assert_eq!(key(Key::Enter, modifiers, false, false), None);
        assert_eq!(key(Key::H, modifiers, false, false), None);
        assert_eq!(
            key(Key::Period, modifiers, false, false),
            Some(Shortcut::Clear)
        );
    }
    for (modifiers, scope, timing) in [
        (M::SHIFT, Scope::Line, Timing::Immediate),
        (M::ALT, Scope::Block, Timing::Bar),
        (M::ALT | M::SHIFT, Scope::Block, Timing::Immediate),
    ] {
        assert_eq!(
            key(Key::Enter, modifiers, true, false),
            Some(Shortcut::Execute(Execution { scope, timing }))
        );
        assert_eq!(key(Key::Enter, modifiers, false, false), None);
    }
    assert_eq!(key(Key::Enter, M::NONE, true, true), Some(Shortcut::Accept));
    assert_eq!(
        key(Key::ArrowDown, M::NONE, true, true),
        Some(Shortcut::Move(1))
    );
    assert_eq!(
        key(Key::ArrowUp, M::NONE, true, true),
        Some(Shortcut::Move(-1))
    );
    assert_eq!(
        key(Key::Escape, M::NONE, true, true),
        Some(Shortcut::Escape)
    );
}

#[test]
fn snippets_preserve_unicode_selection_and_upstream_space_only_block_lines() {
    let source = "// café\none()\n \ntwo()\n\nthree()\n";
    assert_eq!(
        editor::execution(source, 9, 9, Scope::Line),
        ("one()".into(), 2)
    );
    assert_eq!(
        editor::execution(source, 9, 9, Scope::Block),
        ("// café\none()\n \ntwo()".into(), 1)
    );
    assert_eq!(
        editor::execution(source, 9, 13, Scope::Block),
        ("ne()".into(), 2)
    );
    assert_eq!(
        editor::execution(source, 23, 23, Scope::Block),
        ("three()".into(), 6)
    );
    assert_eq!(
        editor::execution(source, 22, 22, Scope::Block),
        ("".into(), 5)
    );
    assert_eq!(
        editor::execution("a()\r\n\r\nb()", 8, 8, Scope::Block),
        ("b()".into(), 3)
    );
    assert_eq!(editor::line_cursor("a()\r\n\r\nb()", 3), 7);
    assert_eq!(controls::next_bar(0.0), 1.0);
    assert_eq!(controls::next_bar(1.0), 2.0);
}

#[test]
fn completion_uses_receivers_properties_and_constructor_families_without_evaluation() {
    for (source, expected, excluded) in [
        ("s=Synth();s.", "inspect()", "render()"),
        ("s=Sphere();s.", "render()", "note(0)"),
        ("fx=Delay();fx.", "mix", "render()"),
        ("t=Texture('noise');t.", "scale", "note(0)"),
        ("Graphics.camera.pos.", "x", "gain"),
        ("Clock.", "bpm", "note(0)"),
        ("Console.", "clear()", "note(0)"),
        ("s=Synth();s.gain.", "seq([0.1,0.2],1/4)", "render()"),
        ("s=Synth();s.decay.", "seq", "render()"),
        ("s=Synth();s.note[0].", "clear()", "render()"),
        ("s=Synth();s.voices[0].", "gain", "note(0)"),
    ] {
        let suggestions = editor::suggestions(source, source.chars().count());
        assert!(suggestions.contains(&expected), "{source}: {suggestions:?}");
        assert!(
            !suggestions.contains(&excluded),
            "{source}: {suggestions:?}"
        );
    }
    let mut source = "// café\ns=Synth();s.gain.se".to_string();
    let cursor = source.chars().count();
    let cursor = editor::insert(&mut source, cursor, "seq([0.1,0.2],1/4)");
    assert!(source.ends_with("s.gain.seq([0.1,0.2],1/4)"));
    assert_eq!(cursor, source.chars().count());
}

#[test]
fn preload_requires_fresh_consent_and_never_executes_during_save_or_load() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("preload.js");
    let mut preload = Preload::default();
    preload.save(&path, "globalThis.preloadRan=true;").unwrap();
    assert_eq!(preload.load().unwrap(), "globalThis.preloadRan=true;");
    assert!(preload.take_approved().is_none());
    let mut startup = Preload::restore(path.clone()).unwrap();
    assert!(startup.asking);
    assert!(startup.take_approved().is_none());
    startup.approved = true;
    assert_eq!(
        startup.take_approved().unwrap().0,
        "globalThis.preloadRan=true;"
    );
    assert!(startup.take_approved().is_none());
    assert!(Preload::restore(path).unwrap().take_approved().is_none());
    assert!(
        preload
            .save(&directory.path().join("large.js"), &"x".repeat(65537))
            .is_err()
    );
    assert!(!directory.path().join("large.js").exists());
    assert!(Preload::restore(directory.path().to_path_buf()).is_err());
    let mut pending = Preload::restore(preload.path.clone()).unwrap();
    pending.approved = true;
    pending.save(&preload.path, "Clock.bpm=100;").unwrap();
    assert!(pending.asking && !pending.approved);
    assert!(pending.take_approved().is_none());
    assert_eq!(pending.source.as_deref(), Some("Clock.bpm=100;"));
}

#[test]
fn camera_navigation_is_bounded_and_alt_moves_faster_without_changing_editor_focus() {
    let mut positions = Vec::new();
    for modifiers in [M::NONE, M::ALT] {
        let ctx = egui::Context::default();
        let mut camera = None;
        let _ = ctx.run_ui(
            egui::RawInput {
                modifiers,
                events: vec![egui::Event::Key {
                    key: Key::W,
                    physical_key: Some(Key::W),
                    pressed: true,
                    repeat: false,
                    modifiers,
                }],
                ..Default::default()
            },
            |_| {
                camera = controls::move_camera(&ctx, ribber::geometry::Camera::default());
            },
        );
        let camera = camera.unwrap();
        camera.validate().unwrap();
        positions.push(camera.position[2]);
        assert!(ctx.memory(|memory| memory.focused().is_none()));
    }
    assert!(positions[1] < positions[0] && positions[0] < 5.0);
    let mut world = ribber::geometry::World::default();
    let camera = ribber::geometry::Camera {
        target: [1.0, 0.0, 0.0],
        ..Default::default()
    };
    world
        .apply(ribber::geometry::GraphicsCommand::Camera(camera), 0.0)
        .unwrap();
    world
        .apply(
            ribber::geometry::GraphicsCommand::CameraSnapshot {
                camera: ribber::geometry::Camera::default(),
                target_changed: false,
            },
            0.0,
        )
        .unwrap();
    assert_eq!(world.scene.camera.target, camera.target);
}
