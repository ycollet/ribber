use std::{collections::BTreeSet, fs, path::PathBuf, process::Command};

use ribber::{
    engine::Engine,
    geometry::World,
    scripting::{Program, Runtime},
};
use serde::Deserialize;
use sha1::{Digest, Sha1};

#[path = "common/soundfont.rs"]
mod soundfont_fixture;

#[test]
fn unchanged_soundfont_tutorial_selections_play_with_licensed_local_banks() {
    let directory = tempfile::tempdir().unwrap();
    soundfont_fixture::create(directory.path());
    let mut runtime = Runtime::new().unwrap();
    runtime.set_base_dir(directory.path().into());
    let source = selection(
        "playground/examples/soundfont.js",
        &[[25, 29], [34, 35], [56, 59]],
    );
    let program = runtime.evaluate(&source).unwrap();
    let assets: Vec<_> = program
        .audio
        .iter()
        .filter_map(|command| {
            if let ribber::engine::AudioCommand::Soundfont {
                data: Some(data), ..
            } = command
            {
                Some(data.spec.clone())
            } else {
                None
            }
        })
        .collect();
    assert_eq!(assets.len(), 3);
    assert_eq!(
        assets.iter().map(|asset| asset.program).collect::<Vec<_>>(),
        [0, 0, 48]
    );
    let mut engine = Engine::new(8000).unwrap();
    for command in program.audio {
        engine.apply(command).unwrap();
    }
    assert!((0..1000).any(|_| engine.next_frame()[0].abs() > 0.001));
}

fn adapted_case(id: &str) -> Case {
    manifest()
        .cases
        .into_iter()
        .find(|case| case.id == id)
        .unwrap()
}

#[test]
fn soundfont_comma_defect_and_native_decay_conversion_remain_separate_changes() {
    let case = adapted_case("native-adapted-soundfont-strings");
    let directory = tempfile::tempdir().unwrap();
    soundfont_fixture::create(directory.path());
    let runtime = || {
        let mut runtime = Runtime::new().unwrap();
        runtime.set_base_dir(directory.path().into());
        runtime
    };
    let mut original = runtime();
    original
        .evaluate(&selection(&case.path, &case.ranges))
        .unwrap();
    original
        .evaluate("if(Number(s4.decay)!==1 || decay!==441000)throw Error('comma expression');")
        .unwrap();

    let mut property_only = adapted_case(&case.id);
    property_only
        .adaptation
        .as_mut()
        .unwrap()
        .changes
        .truncate(1);
    let error = runtime()
        .evaluate(&case_source(&property_only))
        .err()
        .unwrap();
    assert!(error.contains("120"), "{error}");

    let mut corrected = runtime();
    let program = corrected.evaluate(&case_source(&case)).unwrap();
    corrected
        .evaluate(
            "if(Number(s4.decay)!==10 || typeof decay!=='undefined')throw Error('corrected assignment');",
        )
        .unwrap();
    assert_audio(&render(program, 16000));
}

#[test]
fn soundfont_brace_correction_does_not_supply_licensed_assets() {
    let case = adapted_case("native-adapted-soundfont-timpani");
    let directory = tempfile::tempdir().unwrap();
    let mut runtime = Runtime::new().unwrap();
    runtime.set_base_dir(directory.path().into());
    assert!(
        runtime
            .evaluate(&selection(&case.path, &[[62, 62]]))
            .err()
            .unwrap()
            .contains("got ')'")
    );
    assert!(
        runtime
            .evaluate(&case_source(&case))
            .err()
            .unwrap()
            .contains("provide licensed local banks")
    );

    soundfont_fixture::create(directory.path());
    let mut runtime = Runtime::new().unwrap();
    runtime.set_base_dir(directory.path().into());
    let program = runtime.evaluate(&case_source(&case)).unwrap();
    runtime
        .evaluate(
            "if(Number(s5.decay)!==4 || s5.soundfont.program!==47)throw Error('native Timpani');",
        )
        .unwrap();
    assert_audio(&render(program, 16000));
}

#[test]
fn delayed_filter_installation_preserves_the_running_sequence_phase() {
    let mut runtime = Runtime::new().unwrap();
    let mut engine = Engine::new(8000).unwrap();
    for ranges in [[[16, 18]], [[23, 27]]] {
        let program = runtime
            .evaluate(&selection("playground/examples/patternfilters.js", &ranges))
            .unwrap();
        for command in program.audio {
            engine.apply(command).unwrap();
        }
        if ranges[0][0] == 16 {
            let samples = (0..8000).map(|_| engine.next_frame()).collect::<Vec<_>>();
            assert_audio(&samples);
            assert_eq!(engine.callback_snapshot().calls, 0);
        }
    }
    engine.next_frame();
    let snapshot = engine.callback_snapshot();
    assert_eq!(snapshot.calls, 1);
    assert_eq!(snapshot.filter, [2.0, 1.0, 1.0]);
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    schema_version: u32,
    repository: String,
    commit: String,
    license: License,
    examples: Vec<Example>,
    annotations: Vec<Annotation>,
    cases: Vec<Case>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct License {
    path: String,
    git_blob: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Example {
    path: String,
    git_blob: String,
    kind: ExampleKind,
    validation: Validation,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum ExampleKind {
    Script,
    Tutorial,
    Reference,
}

#[derive(Deserialize)]
#[serde(tag = "outcome", rename_all = "snake_case", deny_unknown_fields)]
enum Validation {
    Pass,
    ReferenceOnly,
    Unsupported {
        diagnostic: String,
        source_line: Option<usize>,
    },
    SourceError {
        diagnostic: String,
    },
}

impl Validation {
    fn assert_result(&self, name: &str, error: Option<&str>) {
        match self {
            Self::Pass => assert!(error.is_none(), "{name}: {error:?}"),
            Self::ReferenceOnly => panic!(
                "{name}: reference documents need native UI evidence, not executable validation"
            ),
            Self::Unsupported { diagnostic, .. } | Self::SourceError { diagnostic } => {
                let error = error.unwrap_or_else(|| {
                    panic!("{name} now validates; review its disposition and native behavior")
                });
                assert!(
                    error.contains(diagnostic),
                    "{name}: expected {diagnostic:?}, got {error}"
                );
                if let Self::Unsupported {
                    source_line: Some(line),
                    ..
                } = self
                {
                    assert!(
                        error.contains(&format!("at <main> (unknown at :{line}:")),
                        "{name}: the first blocker moved; review its disposition: {error}"
                    );
                }
            }
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Annotation {
    path: String,
    kind: AnnotationKind,
    tasks: Vec<String>,
    detail: String,
    source_line: Option<usize>,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum AnnotationKind {
    SemanticGap,
    TutorialState,
    ReferenceOnly,
    DeliberateFailure,
    SourceError,
    SourceDefect,
    ExternalAsset,
    UnsupportedIntegration,
    Placeholder,
    DelayedSection,
    IndependentBlock,
    NativeGuidance,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Coverage {
    Supported,
    KnownGap,
    Blocked,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Case {
    id: String,
    path: String,
    ranges: Vec<[usize; 2]>,
    coverage: Coverage,
    validation: Validation,
    oracle: Option<Oracle>,
    adaptation: Option<Adaptation>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Adaptation {
    prerequisites: Vec<String>,
    changes: Vec<SourceEdit>,
    boundaries: Vec<String>,
    assets: Assets,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum Assets {
    None,
    LocalWav,
    Soundfont,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SourceEdit {
    line: usize,
    from: String,
    to: String,
    reason: String,
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum Oracle {
    Video {
        mode: u8,
        rectangles: usize,
        nodes: usize,
    },
    Callbacks {
        frames: usize,
        calls: u64,
        #[serde(default)]
        error: u8,
        filter: Option<[f64; 3]>,
        log: Option<f64>,
    },
    Console {
        entries: usize,
        groups: usize,
        inspections: usize,
    },
    AudioMapping {
        property: ribber::geometry::GraphicParameter,
        multiplier: f64,
        offset: f64,
        #[serde(default)]
        effect: bool,
    },
    Fft {
        window: usize,
        edges: Vec<f64>,
    },
    AudioOutput {
        source: String,
        window: usize,
        multiplier: f64,
        offset: f64,
    },
    Textures {
        kinds: Vec<u32>,
        property: Option<ribber::texture::Parameter>,
        #[serde(default)]
        samples: Vec<[f64; 2]>,
        bump: Option<f32>,
    },
    Geometry {
        kinds: Vec<u32>,
        #[serde(default)]
        samples: Vec<[f64; 2]>,
    },
    SceneSettings {
        #[serde(default)]
        lights: Vec<ribber::lighting::Light>,
        animate: Option<bool>,
        quality: Option<u32>,
        background: Option<[f32; 3]>,
        fog_color: Option<[f32; 3]>,
        fog_density: Option<f32>,
        blur: Option<f32>,
        invert: Option<f32>,
        fresnel: Option<[f32; 3]>,
    },
    StepPatterns {
        lengths: Vec<usize>,
        velocities: Vec<Vec<f64>>,
        degrees: Option<Vec<i32>>,
    },
    VoiceControls {
        pans: Vec<f64>,
        decay_seconds: Option<f64>,
        spread: Option<f64>,
    },
    GraphicsSignal {
        samples: Vec<[f64; 2]>,
    },
    Audio {
        #[serde(default)]
        duration_seconds: Option<f64>,
    },
    Retrigger {
        period_seconds: f64,
    },
    Scene {
        nodes: usize,
        radius: f32,
    },
    SizeSequence,
    Onframe,
    Octave {
        control_ranges: Vec<[usize; 2]>,
    },
    SequenceIds {
        control_ranges: Vec<[usize; 2]>,
    },
}

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("compatibility/gibber")
}

fn manifest() -> Manifest {
    serde_json::from_str(include_str!("../compatibility/gibber/manifest.json")).unwrap()
}

fn fixture(path: &str) -> PathBuf {
    let name = path.strip_prefix("playground/examples/").unwrap();
    assert_eq!(std::path::Path::new(name).file_name().unwrap(), name);
    root().join("examples").join(name)
}

fn selection(path: &str, ranges: &[[usize; 2]]) -> String {
    let source = fs::read_to_string(fixture(path)).unwrap();
    select_source(path, &source, ranges)
}

fn select_source(path: &str, source: &str, ranges: &[[usize; 2]]) -> String {
    let lines: Vec<_> = source.lines().collect();
    let mut selected = String::new();
    assert!(
        !ranges.is_empty(),
        "A tutorial case needs explicit boundaries"
    );
    for &[start, end] in ranges {
        assert!(start > 0 && start <= end && end <= lines.len(), "{path}");
        for line in &lines[start - 1..end] {
            selected.push_str(line);
            selected.push('\n');
        }
    }
    selected
}

fn case_source(case: &Case) -> String {
    let source = fs::read_to_string(fixture(&case.path)).unwrap();
    let Some(adaptation) = &case.adaptation else {
        return select_source(&case.path, &source, &case.ranges);
    };
    assert!(
        !adaptation.prerequisites.is_empty() && !adaptation.boundaries.is_empty(),
        "{}",
        case.id
    );
    assert!(
        adaptation
            .prerequisites
            .iter()
            .chain(&adaptation.boundaries)
            .all(|text| !text.trim().is_empty()),
        "{}",
        case.id
    );
    let mut lines = source.lines().map(str::to_owned).collect::<Vec<_>>();
    for edit in &adaptation.changes {
        assert!(
            case.ranges
                .iter()
                .any(|[start, end]| (*start..=*end).contains(&edit.line)),
            "{}",
            case.id
        );
        assert!(
            !edit.reason.trim().is_empty() && edit.from != edit.to,
            "{}",
            case.id
        );
        assert!(
            !edit.from.contains('\n') && !edit.to.contains('\n'),
            "{}",
            case.id
        );
        assert_eq!(
            lines[edit.line - 1],
            edit.from,
            "{} at line {}",
            case.id,
            edit.line
        );
        lines[edit.line - 1].clone_from(&edit.to);
    }
    select_source(&case.path, &lines.join("\n"), &case.ranges)
}

fn assert_blob(path: PathBuf, expected: &str) {
    let bytes = fs::read(&path).unwrap();
    let mut hash = Sha1::new();
    hash.update(format!("blob {}\0", bytes.len()));
    hash.update(bytes);
    assert_eq!(
        format!("{:x}", hash.finalize()),
        expected,
        "{}",
        path.display()
    );
}

#[test]
fn corpus_preserves_all_pinned_sources_and_records_every_disposition() {
    let manifest = manifest();
    assert_eq!(manifest.schema_version, 2);
    let pin = include_str!("../compatibility/upstream.toml");
    assert!(pin.contains(&format!("repository = \"{}\"", manifest.repository)));
    assert!(pin.contains(&format!("commit = \"{}\"", manifest.commit)));
    assert_blob(
        root().join(&manifest.license.path),
        &manifest.license.git_blob,
    );
    let paths: BTreeSet<_> = manifest.examples.iter().map(|e| e.path.clone()).collect();
    assert_eq!(paths.len(), 37);
    assert_eq!(paths.len(), manifest.examples.len());
    let files: BTreeSet<_> = fs::read_dir(root().join("examples"))
        .unwrap()
        .map(|entry| {
            let entry = entry.unwrap();
            assert!(entry.file_type().unwrap().is_file());
            format!(
                "playground/examples/{}",
                entry.file_name().to_str().unwrap()
            )
        })
        .collect();
    assert_eq!(files, paths);
    for example in &manifest.examples {
        assert_blob(fixture(&example.path), &example.git_blob);
        if matches!(example.kind, ExampleKind::Reference) {
            assert!(matches!(example.validation, Validation::ReferenceOnly));
            assert!(
                manifest.annotations.iter().any(|a| {
                    a.path == example.path && matches!(a.kind, AnnotationKind::ReferenceOnly)
                }),
                "Reference-only files must not imply executable coverage"
            );
        } else {
            assert!(!matches!(example.validation, Validation::ReferenceOnly));
        }
        if matches!(example.validation, Validation::SourceError { .. }) {
            assert!(
                manifest.annotations.iter().any(|a| {
                    a.path == example.path && matches!(a.kind, AnnotationKind::SourceError)
                }),
                "Source errors need a separate explanation"
            );
        }
    }
    let tasks = include_str!("../TASKS.md");
    for annotation in &manifest.annotations {
        assert!(paths.contains(&annotation.path));
        assert!(!annotation.detail.is_empty() && !annotation.tasks.is_empty());
        if let Some(line) = annotation.source_line {
            selection(&annotation.path, &[[line, line]]);
        }
        for task in &annotation.tasks {
            assert!(tasks.contains(&format!("### {task}:")), "{task}");
        }
    }
    let mut ids = BTreeSet::new();
    for case in &manifest.cases {
        assert!(ids.insert(&case.id), "Duplicate case {}", case.id);
        assert!(paths.contains(&case.path));
        case_source(case);
        if case.adaptation.is_some() {
            assert!(
                include_str!("../DOCUMENTATION.md").contains(&case.id),
                "{} needs native guidance",
                case.id
            );
        }
        match case.coverage {
            Coverage::Supported | Coverage::KnownGap => {
                assert!(matches!(case.validation, Validation::Pass));
                assert!(case.oracle.is_some(), "{} needs a native oracle", case.id);
            }
            Coverage::Blocked => {
                assert!(!matches!(case.validation, Validation::Pass));
                assert!(case.oracle.is_none());
            }
        }
    }
}

#[test]
fn whole_files_match_recorded_validation_not_a_compatibility_percentage() {
    for example in manifest().examples {
        if matches!(example.kind, ExampleKind::Reference) {
            println!(
                "{}: reference only; native UI behavior needs separate evidence",
                example.path
            );
            continue;
        }
        if example.path == "playground/examples/random.js" {
            let error = seeded_whole_file(&example.path).err();
            example
                .validation
                .assert_result(&example.path, error.as_deref());
            continue;
        }
        let output = Command::new(env!("CARGO_BIN_EXE_ribber"))
            .arg("check")
            .arg(fixture(&example.path))
            .output()
            .unwrap();
        let error = String::from_utf8(output.stderr).unwrap();
        example.validation.assert_result(
            &example.path,
            (!output.status.success()).then_some(error.as_str()),
        );
        let expected_code = if matches!(example.validation, Validation::Pass) {
            0
        } else {
            1
        };
        assert_eq!(
            output.status.code(),
            Some(expected_code),
            "{}: {error}",
            example.path
        );
        println!(
            "{}: {}",
            example.path,
            if expected_code == 0 {
                "validates only"
            } else {
                "recorded blocker"
            }
        );
    }
}

fn seeded_whole_file(path: &str) -> Result<Program, String> {
    use std::{
        thread,
        time::{Duration, Instant},
    };
    let mut worker =
        ribber::worker::Worker::spawn(std::path::Path::new(env!("CARGO_BIN_EXE_ribber")))?;
    let deadline = Instant::now() + Duration::from_secs(30);
    while !worker.ready() {
        worker.poll()?;
        if Instant::now() > deadline {
            return Err("Seeded validation worker timed out".into());
        }
        thread::sleep(Duration::from_millis(2));
    }
    let mut result = None;
    for source in [
        "Gibber.seed=42;".to_owned(),
        fs::read_to_string(fixture(path)).unwrap(),
    ] {
        worker.submit(source, root().join("examples"))?;
        loop {
            if let Some(completion) = worker.poll()? {
                result = Some(completion.program);
                break;
            }
            if Instant::now() > deadline {
                return Err("Seeded validation worker timed out".into());
            }
            thread::sleep(Duration::from_millis(2));
        }
    }
    result.ok_or_else(|| "Seeded validation returned no program".into())
}

fn render(program: Program, frames: usize) -> Vec<[f32; 2]> {
    let mut engine = Engine::new(8000).unwrap();
    for command in program.audio {
        engine.apply(command).unwrap();
    }
    (0..frames).map(|_| engine.next_frame()).collect()
}

fn assert_audio(samples: &[[f32; 2]]) {
    assert!(
        samples
            .iter()
            .flatten()
            .all(|s| s.is_finite() && s.abs() <= 1.0)
    );
    assert!(samples.iter().flatten().any(|s| s.abs() > 0.001));
}

fn world(program: Program) -> World {
    let mut world = World::default();
    for command in program.graphics {
        world.apply(command, 0.0).unwrap();
    }
    world
}

fn assert_oracle(case: &Case, oracle: &Oracle, mut runtime: Runtime, program: Program) {
    match oracle {
        Oracle::Video {
            mode,
            rectangles,
            nodes,
        } => {
            assert!(!program.has_onframe);
            let mut world = world(program);
            world.tick(0.0, 0.0).unwrap();
            let video = world.scene.uniform(0.0, 1.0).unwrap().video;
            assert_eq!(video.settings[0], f32::from(*mode), "{}", case.id);
            assert_eq!(video.settings[1], *rectangles as f32, "{}", case.id);
            if *mode == 2 {
                assert_eq!(video.settings[2] + 1.0, *nodes as f32, "{}", case.id);
            }
        }
        Oracle::Callbacks {
            frames,
            calls,
            error,
            filter,
            log,
        } => {
            assert!(!program.has_onframe);
            let mut engine = Engine::new(8000).unwrap();
            for command in &program.audio {
                engine.apply_ref(command).unwrap();
            }
            for _ in 0..*frames {
                assert!(engine.next_frame().iter().all(|sample| sample.is_finite()));
            }
            let snapshot = engine.callback_snapshot();
            assert_eq!(snapshot.calls, *calls, "{}", case.id);
            assert_eq!(snapshot.error, *error, "{}", case.id);
            if let Some(filter) = filter {
                assert_eq!(snapshot.filter, *filter, "{}", case.id);
            }
            if let Some(log) = log {
                assert!((snapshot.log[0] - log).abs() < 1e-10, "{}", case.id);
            }
            assert!(engine.running);
        }
        Oracle::Console {
            entries,
            groups,
            inspections,
        } => {
            use ribber::console::Body;
            let mut engine = Engine::new(8000).unwrap();
            for command in &program.audio {
                engine.apply_ref(command).unwrap();
            }
            engine.next_frame();
            let mut console = ribber::console::Console::default();
            console.apply(program.console, 1);
            console.samples(engine.inspection_snapshot());
            assert_eq!(console.entries.len(), *entries, "{}", case.id);
            assert_eq!(
                console
                    .entries
                    .iter()
                    .filter(|entry| matches!(entry.body, Body::Group(_)))
                    .count(),
                *groups,
                "{}",
                case.id
            );
            let count = console
                .entries
                .iter()
                .flat_map(|entry| {
                    if let Body::Group(children) = &entry.body {
                        children.as_slice()
                    } else {
                        std::slice::from_ref(entry)
                    }
                })
                .filter(|entry| {
                    if let Body::Inspection {
                        data,
                        sample,
                        pending,
                    } = &entry.body
                    {
                        assert!(!pending);
                        let sample = sample.as_ref().unwrap();
                        assert!(data.properties.iter().any(|property| {
                            sample.value(property.parameter, data.effect).is_some()
                        }));
                        true
                    } else {
                        false
                    }
                })
                .count();
            assert_eq!(count, *inspections, "{}", case.id);
        }
        Oracle::AudioMapping {
            property,
            multiplier,
            offset,
            effect,
        } => {
            let (id, mapping) = program
                .graphics
                .iter()
                .filter_map(|command| {
                    if let ribber::geometry::GraphicsCommand::AudioMap {
                        id,
                        parameter,
                        mapping,
                    } = command
                        && parameter == property
                    {
                        Some((*id, *mapping))
                    } else {
                        None
                    }
                })
                .next_back()
                .expect("Selection must install a native audio mapping");
            assert_eq!(mapping.multiplier, *multiplier);
            assert_eq!(mapping.offset, *offset);
            assert_eq!(mapping.source.effect, *effect);
            let mut engine = Engine::new(48_000).unwrap();
            for command in &program.audio {
                engine.apply_ref(command).unwrap();
            }
            let mut world = world(program);
            let mut peak = 0.0_f64;
            let mut audible = false;
            for index in 0..4096 {
                audible |= engine.next_frame().iter().any(|value| value.abs() > 0.001);
                if index % 64 != 63 {
                    continue;
                }
                let snapshot = engine.analysis_snapshot();
                peak = peak.max(snapshot.value(mapping.source));
                world.set_analysis_snapshot(Some(snapshot));
                world
                    .tick_with_tempo(engine.position(), engine.seconds(), engine.bpm())
                    .unwrap();
                let expected = mapping.value(Some(snapshot), property.bounds());
                let actual = world.scene.control_value(id, *property).unwrap();
                assert!(
                    (actual - expected).abs() < 1e-5,
                    "{}: {actual} != {expected}",
                    case.id
                );
            }
            assert!(audible && peak > 0.001, "{}", case.id);
        }
        Oracle::Fft { window, edges } => {
            let config = program
                .audio
                .iter()
                .filter_map(|command| {
                    if let ribber::engine::AudioCommand::Fft(config) = command {
                        Some(*config)
                    } else {
                        None
                    }
                })
                .next_back()
                .unwrap();
            assert_eq!(config.window, *window);
            assert_eq!(&config.edges[..config.count], edges);
            let mut engine = Engine::new(48_000).unwrap();
            for command in program.audio {
                engine.apply(command).unwrap();
            }
            for command in runtime.evaluate("Sine();").unwrap().audio {
                engine.apply(command).unwrap();
            }
            for _ in 0..window * 2 {
                engine.next_frame();
            }
            let snapshot = engine.analysis_snapshot();
            assert_eq!(snapshot.fft_version, config.version);
            assert!(
                snapshot.bands[..edges.len()]
                    .iter()
                    .any(|value| *value > 0.001)
            );
            assert!(
                snapshot
                    .bands
                    .iter()
                    .all(|value| value.is_finite() && (0.0..=1.0).contains(value))
            );
        }
        Oracle::AudioOutput {
            source,
            window,
            multiplier,
            offset,
        } => {
            let analysis = program
                .audio
                .iter()
                .find_map(|command| {
                    if let ribber::engine::AudioCommand::Analyze {
                        source,
                        window: actual,
                    } = command
                    {
                        assert_eq!(actual, window);
                        Some(*source)
                    } else {
                        None
                    }
                })
                .unwrap();
            let mut engine = Engine::new(48_000).unwrap();
            for command in program.audio {
                engine.apply(command).unwrap();
            }
            for _ in 0..window * 2 {
                engine.next_frame();
            }
            let snapshot = engine.analysis_snapshot();
            assert!(snapshot.value(analysis) > 0.001);
            runtime.set_analysis_snapshot(Some(snapshot)).unwrap();
            let probe = runtime
                .evaluate(&format!(
                    "console.log([{source}.__out,{source}.out({multiplier},{offset},{window})]);"
                ))
                .unwrap();
            assert!(probe.audio.is_empty());
            let values: Vec<f64> = serde_json::from_str(&probe.logs[0].1).unwrap();
            assert_eq!(values[0], snapshot.value(analysis));
            assert_eq!(values[1], (values[0] * multiplier).abs() + offset);
        }
        Oracle::Textures {
            kinds,
            property,
            samples,
            bump,
        } => {
            let mut world = world(program);
            let defaults = [[0.0, 0.0], [0.5, 0.0]];
            let samples = if samples.is_empty() {
                &defaults[..]
            } else {
                samples.as_slice()
            };
            for [seconds, expected] in samples {
                let (commands, has_onframe) = runtime
                    .frame(*seconds, *seconds / 2.0, 120.0, 0.8, true)
                    .unwrap();
                let update =
                    Program::from_commands(commands, &root().join("examples"), has_onframe)
                        .unwrap();
                for command in update.graphics {
                    world.apply_at(command, *seconds / 2.0, *seconds).unwrap();
                }
                world.tick(*seconds / 2.0, *seconds).unwrap();
                let actual = world
                    .scene
                    .textures
                    .iter()
                    .flatten()
                    .map(|texture| texture.kind)
                    .collect::<Vec<_>>();
                assert_eq!(actual, *kinds, "{}", case.id);
                let uniform = world.scene.uniform(*seconds as f32, 1.0).unwrap();
                for (index, expected) in kinds.iter().enumerate() {
                    assert_eq!(uniform.textures[index].settings[0], *expected as f32);
                }
                if let Some(parameter) = property {
                    assert!(
                        (world.scene.textures[0].unwrap().value(*parameter) - expected).abs()
                            < 1e-6,
                        "{} at {seconds}",
                        case.id
                    );
                }
                if let Some(expected) = bump {
                    assert_eq!(uniform.bumps[0][0], *expected);
                    assert_eq!(uniform.nodes[0].fresnel[3], 1.0);
                }
            }
        }
        Oracle::Geometry { kinds, samples } => {
            let mut world = world(program);
            let check_samples = !samples.is_empty();
            let default = [[0.0, 0.0], [0.5, 0.0]];
            let samples = if samples.is_empty() {
                &default[..]
            } else {
                samples.as_slice()
            };
            for [seconds, expected] in samples {
                let (commands, has_onframe) = runtime
                    .frame(*seconds, *seconds / 2.0, 120.0, 0.8, true)
                    .unwrap();
                let update =
                    Program::from_commands(commands, &root().join("examples"), has_onframe)
                        .unwrap();
                if has_onframe {
                    assert!(
                        !update.graphics.is_empty(),
                        "{} must update its child",
                        case.id
                    );
                }
                for command in update.graphics {
                    world.apply_at(command, *seconds / 2.0, *seconds).unwrap();
                }
                world.tick(*seconds / 2.0, *seconds).unwrap();
                let uniform = world.scene.uniform(*seconds as f32, 1.0).unwrap();
                assert_eq!(uniform.settings[0], kinds.len() as f32, "{}", case.id);
                assert_eq!(
                    uniform.nodes[..kinds.len()]
                        .iter()
                        .map(|node| node.shape[3] as u32)
                        .collect::<Vec<_>>(),
                    *kinds,
                    "{}",
                    case.id
                );
                if check_samples {
                    assert!(
                        (f64::from(uniform.nodes[0].shape[0]) - expected).abs() < 1e-6,
                        "{} at {seconds}",
                        case.id
                    );
                }
            }
        }
        Oracle::SceneSettings {
            lights,
            animate,
            quality,
            background,
            fog_color,
            fog_density,
            blur,
            invert,
            fresnel,
        } => {
            let mut world = world(program);
            let probe = if fresnel.is_some() {
                "Sphere().material(mat1).render();"
            } else {
                "Sphere().render();"
            };
            for command in runtime.evaluate(probe).unwrap().graphics {
                world.apply(command, 0.0).unwrap();
            }
            let settings = &world.scene.settings;
            assert_eq!(settings.lights.len(), lights.len(), "{}", case.id);
            for (actual, expected) in settings.lights.iter().zip(lights) {
                assert_eq!(actual.position, expected.position);
                assert_eq!(actual.color, expected.color);
            }
            if let Some(expected) = animate {
                assert_eq!(settings.animate, *expected);
            }
            if let Some(expected) = quality {
                assert_eq!(world.scene.camera.quality, *expected);
            }
            assert_eq!(settings.background, *background);
            assert_eq!(settings.fog_color, *fog_color);
            if let Some(expected) = fog_density {
                assert_eq!(world.scene.camera.fog, *expected);
            }
            if let Some(expected) = blur {
                assert_eq!(settings.blur, *expected);
            }
            if let Some(expected) = invert {
                assert_eq!(settings.invert, *expected);
            }
            let uniform = world.scene.uniform(0.0, 1.0).unwrap();
            assert_eq!(uniform.lighting[0], lights.len() as f32);
            if let Some(expected) = fresnel {
                let material = world.scene.nodes[0].material;
                assert_eq!(material.mode, 2);
                assert_eq!(material.ambient, [0.05; 3]);
                assert_eq!(material.diffuse, [0.5; 3]);
                assert_eq!(material.specular, [1.0; 3]);
                assert_eq!(material.shininess, 8.0);
                assert_eq!(material.fresnel, *expected);
                assert_eq!(uniform.nodes[0].fresnel[..3], expected[..]);
            }
        }
        Oracle::StepPatterns {
            lengths,
            velocities,
            degrees,
        } => {
            use ribber::engine::AudioCommand;
            use ribber::sequencing::SequenceTarget;
            let sequences: Vec<_> = program
                .audio
                .iter()
                .filter_map(|command| match command {
                    AudioCommand::Sequence {
                        target, pattern, ..
                    } if matches!(
                        target,
                        SequenceTarget::Step { .. } | SequenceTarget::Trigger { .. }
                    ) =>
                    {
                        Some((target, pattern))
                    }
                    _ => None,
                })
                .collect();
            assert_eq!(sequences.len(), lengths.len());
            assert_eq!(velocities.len(), lengths.len());
            for ((_, pattern), (length, expected)) in
                sequences.iter().zip(lengths.iter().zip(velocities))
            {
                assert_eq!(pattern.note_count, *length);
                assert_eq!(pattern.velocities[..*length], expected[..]);
                assert_eq!(pattern.durations[0], 1.0 / (*length as f64));
            }
            if let Some(expected) = degrees {
                let actual: Vec<_> = sequences
                    .iter()
                    .map(|(target, _)| match target {
                        SequenceTarget::Step { degree, .. } => *degree,
                        _ => panic!("A note Step must retain its fixed pitch"),
                    })
                    .collect();
                assert_eq!(actual, *expected);
            }
            assert_audio(&render(program, 16000));
        }
        Oracle::VoiceControls {
            pans,
            decay_seconds,
            spread,
        } => {
            use ribber::engine::{AudioCommand, Control, Parameter, SynthSetting};
            let actual: Vec<_> = program
                .audio
                .iter()
                .filter_map(|command| match command {
                    AudioCommand::VoiceParam {
                        voice,
                        parameter: Parameter::Pan,
                        control: Control::Value(value),
                        ..
                    } => Some((*voice, *value)),
                    _ => None,
                })
                .collect();
            assert_eq!(
                actual,
                pans.iter()
                    .enumerate()
                    .map(|(index, value)| (index, *value))
                    .collect::<Vec<_>>()
            );
            if let Some(expected) = decay_seconds {
                assert!(program.audio.iter().any(|command|matches!(command,
                    AudioCommand::VoiceParam{voice:0,parameter:Parameter::Decay,control:Control::Value(value),..}
                    if (value-expected).abs()<1e-9)));
            }
            if let Some(expected) = spread {
                let actual = program
                    .audio
                    .iter()
                    .filter_map(|command| match command {
                        AudioCommand::SynthSetting {
                            setting: SynthSetting::Spread(value),
                            ..
                        } => Some(*value),
                        _ => None,
                    })
                    .next_back();
                assert_eq!(actual, Some(*expected));
            }
            let mut engine = Engine::new(8000).unwrap();
            for command in &program.audio {
                engine.apply_ref(command).unwrap();
            }
            engine
                .apply(AudioCommand::Chord {
                    id: 0,
                    degrees: [0, 2, 4, 7, 0, 0, 0, 0],
                    count: 4,
                })
                .unwrap();
            let frames: Vec<_> = (0..4000).map(|_| engine.next_frame()).collect();
            assert_audio(&frames);
            assert!(!engine.take_signal_error());
        }
        Oracle::GraphicsSignal { samples } => {
            let mut world = world(program);
            for [seconds, expected] in samples {
                world.tick(*seconds / 2.0, *seconds).unwrap();
                assert!(
                    (f64::from(world.scene.radius) - expected).abs() < 1e-6,
                    "{} at {seconds}",
                    case.id
                );
            }
        }
        Oracle::Audio { duration_seconds } => {
            let duration = duration_seconds.unwrap_or(2.0);
            assert!(duration.is_finite() && (0.125..=120.0).contains(&duration));
            assert_audio(&render(program, (duration * 8000.0).round() as usize));
        }
        Oracle::Retrigger { period_seconds } => {
            let period = (period_seconds * 8000.0).round() as usize;
            let samples = render(program, period * 2 + 128);
            assert_audio(&samples[..128]);
            for cycle in 1..=2 {
                let expected = cycle * period;
                let window = &samples[expected - 128..expected + 128];
                let onset = window
                    .iter()
                    .position(|frame| frame.iter().any(|s| s.abs() > 1e-9))
                    .expect("A scheduled hit must produce audio");
                // The native kick preserves oscillator phase, so compare onset timing rather than waveform identity.
                assert!(
                    (127..=129).contains(&onset),
                    "{}: no native retrigger at {expected}",
                    case.id
                );
                assert_audio(&samples[expected..expected + 128]);
            }
        }
        Oracle::Scene { nodes, radius } => {
            let mut world = world(program);
            world.tick(0.0, 0.0).unwrap();
            assert!(world.scene.visible);
            assert_eq!(world.scene.nodes.len(), *nodes);
            assert!((world.scene.radius - radius).abs() < 1e-6);
            assert_eq!(
                world.scene.uniform(0.0, 1.0).unwrap().settings[0],
                *nodes as f32
            );
        }
        Oracle::SizeSequence => {
            let mut world = world(program);
            for (position, radius) in [(0.0, 0.25), (0.125 - 1e-9, 0.25), (0.125, 0.5), (0.25, 1.0)]
            {
                world.tick(position, position * 2.0).unwrap();
                assert!(
                    (world.scene.radius - radius).abs() < 1e-6,
                    "position {position}"
                );
            }
        }
        Oracle::Onframe => {
            let mut world = world(program);
            for time in [
                0.0,
                std::f64::consts::FRAC_PI_8,
                std::f64::consts::FRAC_PI_4,
            ] {
                let (commands, has_onframe) =
                    runtime.frame(time, time / 2.0, 120.0, 0.8, true).unwrap();
                let update =
                    Program::from_commands(commands, &root().join("examples"), has_onframe)
                        .unwrap();
                for command in update.graphics {
                    world.apply(command, time / 2.0).unwrap();
                }
                world.tick(time / 2.0, time).unwrap();
                assert!((world.scene.position[0] - (time * 4.0).sin() as f32).abs() < 1e-6);
            }
        }
        Oracle::Octave { control_ranges } | Oracle::SequenceIds { control_ranges } => {
            let control = Runtime::new()
                .unwrap()
                .evaluate(&selection(&case.path, control_ranges))
                .unwrap();
            let actual = render(program, 24_000);
            let expected = render(control, 24_000);
            assert_audio(&actual);
            assert!(
                actual != expected,
                "{}: sequence identity or octave behavior changed",
                case.id
            );
            if matches!(oracle, Oracle::Octave { .. }) {
                let crossings = |samples: &[[f32; 2]]| {
                    samples[..1000]
                        .windows(2)
                        .filter(|pair| {
                            pair[0][0].is_sign_positive() != pair[1][0].is_sign_positive()
                        })
                        .count() as i32
                };
                assert!(
                    (crossings(&expected) - 4 * crossings(&actual)).abs() <= 4,
                    "{}: expected two octaves lower",
                    case.id
                );
            }
        }
    }
}

#[test]
fn isolated_tutorial_cases_check_native_behavior_and_expose_known_gaps() {
    for case in manifest()
        .cases
        .into_iter()
        .filter(|case| case.adaptation.is_none())
    {
        assert_case(&case);
    }
}

#[test]
fn native_tutorial_adaptations_declare_prerequisites_and_verify_behavior() {
    for case in manifest()
        .cases
        .iter()
        .filter(|case| case.adaptation.is_some())
    {
        assert_case(case);
    }
}

#[test]
fn unchanged_video_selections_verify_native_rendering_and_retained_gaps() {
    for case in manifest()
        .cases
        .iter()
        .filter(|case| case.id.starts_with("native-video-"))
    {
        assert_case(case);
    }
}

#[test]
fn unchanged_callback_selections_verify_native_state_timing_and_filters() {
    for case in manifest().cases.iter().filter(|case| {
        case.adaptation.is_none() && matches!(case.oracle, Some(Oracle::Callbacks { .. }))
    }) {
        assert_case(case);
    }
}

fn assert_case(case: &Case) {
    let mut runtime = Runtime::new().unwrap();
    let assets = case.adaptation.as_ref().map(|adaptation| {
        let directory = tempfile::tempdir().unwrap();
        match adaptation.assets {
            Assets::None => {}
            Assets::Soundfont => {
                soundfont_fixture::create(directory.path());
            }
            Assets::LocalWav => {
                let samples = render(
                    Runtime::new()
                        .unwrap()
                        .evaluate("Sine({frequency:220,gain:.5})")
                        .unwrap(),
                    2000,
                );
                let mut writer = hound::WavWriter::create(
                    directory.path().join("sample.wav"),
                    hound::WavSpec {
                        channels: 1,
                        sample_rate: 8000,
                        bits_per_sample: 32,
                        sample_format: hound::SampleFormat::Float,
                    },
                )
                .unwrap();
                for sample in samples {
                    writer.write_sample(sample[0]).unwrap();
                }
                writer.finalize().unwrap();
            }
        }
        directory
    });
    runtime.set_base_dir(assets.as_ref().map_or_else(
        || root().join("examples"),
        |directory| directory.path().into(),
    ));
    runtime.evaluate("Gibber.seed=42;").unwrap();
    let result = runtime.evaluate(&case_source(case));
    case.validation
        .assert_result(&case.id, result.as_ref().err().map(String::as_str));
    if let Some(oracle) = &case.oracle {
        assert_oracle(case, oracle, runtime, result.unwrap());
    }
    println!("{}: {:?}", case.id, case.coverage);
}

#[test]
fn unchanged_console_selections_verify_native_inspection_and_grouping() {
    for case in manifest()
        .cases
        .into_iter()
        .filter(|case| matches!(case.oracle, Some(Oracle::Console { .. })))
    {
        assert_case(&case);
    }
    Runtime::new()
        .unwrap()
        .evaluate(&fs::read_to_string(fixture("playground/examples/console.js")).unwrap())
        .unwrap();
}

#[test]
fn reference_comments_emit_no_native_program() {
    let program = Runtime::new()
        .unwrap()
        .evaluate(&fs::read_to_string(fixture("playground/examples/keymappings.js")).unwrap())
        .unwrap();
    assert!(program.audio.is_empty() && program.graphics.is_empty() && !program.has_onframe);
}

#[test]
fn unchanged_intro_code_supports_current_line_and_blank_line_block_execution() {
    use ribber::{controls::Scope, editor};
    let source = fs::read_to_string(fixture("playground/examples/intro.tutorial.js")).unwrap();
    for (needle, scope) in [
        ("Box().render()", Scope::Line),
        ("onframe = t => d.rotate", Scope::Block),
    ] {
        let byte = source.find(needle).unwrap();
        let cursor = source[..byte].chars().count();
        let (snippet, line) = editor::execution(&source, cursor, cursor, scope);
        assert!(line > 1);
        let program = Runtime::new().unwrap().evaluate(&snippet).unwrap();
        let scene = world(program);
        assert!(scene.scene.visible);
        if scope == Scope::Block {
            assert!(snippet.contains("d = Difference("));
            assert!(snippet.contains("j.fold = gen("));
            assert!(scene.scene.nodes.len() >= 3);
        }
    }
}
