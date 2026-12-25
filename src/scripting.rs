use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

use boa_engine::{Context, JsNativeError, JsString, JsValue, NativeFunction, Source, js_string};
use serde::{Deserialize, Serialize};

use crate::{
    engine::{
        AudioCommand, Chord, ChordPattern, Compatibility, Control, EffectConfig, Harmony,
        HarmonyPattern, MAX_COMMANDS, MAX_EFFECTS, MAX_PATTERN, MAX_SYNTHS, MAX_VOICES, Modulation,
        Parameter, SampleData, Sequence, SynthConfig, SynthSetting, ValuePattern, validate_routing,
    },
    geometry::{Camera, GeometryNode, GraphicParameter, GraphicsCommand, Scene},
    music::{PitchKind, Scale, Tuning, parse_root},
    sampler::load_sample,
    sequencing::{Schedule, SequenceAction, SequenceTarget},
    signals::{self, RawSignal, Signal},
};

fn default_drum_kit_size() -> usize {
    4
}

pub struct Program {
    pub remote_samples: Vec<crate::remote_samples::Request>,
    pub audio: Vec<AudioCommand>,
    pub graphics: Vec<GraphicsCommand>,
    pub scene: Option<Scene>,
    pub logs: Vec<(bool, String)>,
    pub console: Vec<crate::console::Event>,
    pub has_onframe: bool,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "lowercase", deny_unknown_fields)]
pub enum RawControl {
    Tidal {
        source: String,
        duration: f64,
        seed: u32,
        #[serde(default)]
        musical_time: bool,
        #[serde(default = "unit_scale")]
        scale: f64,
        #[serde(default)]
        bias: f64,
    },
    Value {
        value: f64,
    },
    Pattern {
        values: Vec<Option<f64>>,
        durations: Vec<f64>,
        #[serde(default)]
        whole_notes: Vec<bool>,
        #[serde(default)]
        schedule: Schedule,
        #[serde(default)]
        signal: Option<RawSignal>,
        #[serde(default)]
        signals: Vec<RawSignal>,
        #[serde(default)]
        signal_indices: Vec<Option<u8>>,
        #[serde(default)]
        note_triggered: bool,
        #[serde(default)]
        random: Box<crate::random::RawPattern>,
        #[serde(default)]
        binding: Box<crate::live_patterns::Binding>,
        #[serde(default)]
        gates: Vec<bool>,
    },
    Lfo {
        modulation: Modulation,
    },
    Signal {
        expression: RawSignal,
    },
    Fade {
        from: f64,
        to: f64,
        seconds: f64,
    },
}

fn unit_scale() -> f64 {
    1.0
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(untagged)]
pub enum Root {
    Name(String),
    Midi(u8),
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(tag = "op", rename_all = "lowercase", deny_unknown_fields)]
pub enum ScriptCommand {
    Performance {
        id: usize,
        values: Vec<f64>,
        pitch: PitchKind,
        velocity: f64,
        duration: f64,
    },
    CallbackDefine {
        id: usize,
        program: crate::callbacks::Raw,
        recurring: bool,
        run: bool,
    },
    CallbackSchedule {
        id: usize,
        timings: Vec<f64>,
    },
    CallbackControl {
        id: usize,
        action: SequenceAction,
    },
    PatternFilter {
        id: u16,
        callback: Option<usize>,
    },
    Inspect {
        inspection: crate::console::Inspection,
    },
    ConsoleClear,
    ConsoleDetail {
        detail: u8,
    },
    Analyze {
        source: crate::analysis::Source,
        window: usize,
    },
    Fft {
        config: crate::analysis::FftConfig,
    },
    FftStop,
    AudioMap {
        id: u32,
        parameter: GraphicParameter,
        source: crate::analysis::Source,
        multiplier: f64,
        offset: f64,
    },
    TextureCreate {
        id: u32,
        texture: crate::texture::Texture,
    },
    VideoDraw {
        draw: crate::video::Draw,
    },
    VideoDrawing {
        program: Option<crate::callbacks::Raw>,
    },
    VideoGraph {
        graph: crate::video::RawGraph,
    },
    VideoClear,
    SceneSettings {
        settings: crate::lighting::Settings,
    },
    GraphicStop,
    PatternCreate {
        id: u16,
        initial: crate::live_patterns::RawInitial,
        audio: bool,
        graphics: bool,
    },
    PatternOperation {
        id: u16,
        operation: crate::live_patterns::RawOperation,
        audio: bool,
        graphics: bool,
    },
    PatternSequence {
        id: u16,
        kind: crate::live_patterns::Kind,
        sequence: crate::live_patterns::RawSequence,
        audio: bool,
        graphics: bool,
    },
    PatternRelease {
        ids: Vec<u16>,
        audio: bool,
        graphics: bool,
    },
    Modulate {
        id: usize,
        target: SequenceTarget,
        scale: f64,
        connect: bool,
    },
    SignalCreate {
        id: usize,
        expression: RawSignal,
        #[serde(default)]
        custom: bool,
    },
    SignalBounds {
        id: usize,
        expression: RawSignal,
    },
    SignalRelease {
        id: usize,
    },
    SignalUpdate {
        id: usize,
        expression: RawSignal,
        parameter: u8,
        control: RawControl,
        #[serde(default)]
        custom: bool,
    },
    Tempo {
        bpm: f64,
    },
    Root {
        value: Root,
    },
    Scale {
        value: Option<Scale>,
    },
    Tuning {
        value: Tuning,
    },
    Degree {
        value: Harmony,
    },
    Quantize {
        value: f64,
    },
    Transport {
        running: bool,
    },
    Volume {
        value: f64,
    },
    Create {
        id: usize,
        config: SynthConfig,
    },
    SynthSetting {
        id: usize,
        setting: SynthSetting,
    },
    VoiceParam {
        id: usize,
        voice: usize,
        parameter: Parameter,
        control: RawControl,
        #[serde(default)]
        compatibility: Compatibility,
    },
    Sample {
        id: usize,
        path: PathBuf,
    },
    SampleSlot {
        id: usize,
        index: usize,
        path: PathBuf,
        #[serde(skip)]
        data: Option<Arc<SampleData>>,
    },
    RemoteSample {
        request: crate::remote_samples::Request,
    },
    Soundfont {
        id: usize,
        spec: Option<crate::soundfont::Spec>,
        #[serde(skip)]
        data: Option<Arc<crate::soundfont::Instrument>>,
    },
    Note {
        id: usize,
        value: i32,
        #[serde(default)]
        compatibility: Compatibility,
    },
    PitchNote {
        id: usize,
        value: f64,
        kind: PitchKind,
        #[serde(default)]
        compatibility: Compatibility,
    },
    Chord {
        id: usize,
        values: Vec<i32>,
        #[serde(default)]
        compatibility: Compatibility,
    },
    Trigger {
        id: usize,
        value: f64,
        #[serde(default)]
        compatibility: Compatibility,
    },
    ChordSequence {
        id: usize,
        values: Vec<Vec<i32>>,
        durations: Vec<f64>,
        #[serde(default)]
        schedule: Schedule,
        #[serde(default)]
        signals: Vec<RawSignal>,
        #[serde(default)]
        compatibility: Compatibility,
        #[serde(default)]
        random: crate::random::RawPattern,
        #[serde(default)]
        binding: crate::live_patterns::Binding,
        #[serde(default)]
        gates: Vec<bool>,
    },
    Harmony {
        values: Vec<Harmony>,
        durations: Vec<f64>,
        #[serde(default)]
        schedule: Schedule,
    },
    Sequence {
        id: usize,
        values: Vec<Option<f64>>,
        durations: Vec<f64>,
        #[serde(default)]
        gates: Vec<bool>,
        #[serde(default)]
        modulation: Option<Modulation>,
        #[serde(default)]
        velocities: Vec<f64>,
        #[serde(default)]
        schedule: Schedule,
        #[serde(default)]
        target: Option<SequenceTarget>,
        #[serde(default)]
        signal: Option<RawSignal>,
        #[serde(default)]
        signals: Vec<RawSignal>,
        #[serde(default)]
        signal_indices: Vec<Option<u8>>,
        #[serde(default)]
        compatibility: Compatibility,
        #[serde(default)]
        random: crate::random::RawPattern,
        #[serde(default)]
        binding: crate::live_patterns::Binding,
    },
    SequenceControl {
        target: SequenceTarget,
        number: Option<u8>,
        action: SequenceAction,
        delay: f64,
        #[serde(default)]
        custom: bool,
    },
    Tidal {
        id: usize,
        pattern: String,
        duration: f64,
        #[serde(default)]
        compatibility: Compatibility,
        #[serde(default)]
        seed: u32,
        #[serde(default)]
        trigger: bool,
    },
    DrumTidal {
        id: usize,
        drum: usize,
        pattern: String,
        duration: f64,
        #[serde(default = "default_drum_kit_size")]
        kit_size: usize,
        #[serde(default)]
        seed: u32,
    },
    Stop {
        id: usize,
    },
    Dispose {
        id: usize,
    },
    Param {
        id: usize,
        effect: bool,
        parameter: Parameter,
        control: RawControl,
        #[serde(default)]
        compatibility: Compatibility,
    },
    Effect {
        id: usize,
        config: EffectConfig,
    },
    EffectStop {
        id: usize,
    },
    Connect {
        id: usize,
        effect: bool,
        destination: Option<usize>,
        gain: f64,
    },
    Disconnect {
        id: usize,
        effect: bool,
    },
    Scene {
        root: u32,
        nodes: Vec<GeometryNode>,
    },
    GraphicParam {
        id: u32,
        property: GraphicParameter,
        control: RawControl,
    },
    Camera {
        camera: Camera,
        #[serde(default)]
        snapshot: bool,
        #[serde(default)]
        validate_pose: bool,
        #[serde(default)]
        target_changed: bool,
    },
    Log {
        message: String,
        error: bool,
    },
    Clear,
    GraphicClear,
}

pub fn range(value: f64, min: f64, max: f64, name: &str) -> Result<(), String> {
    if value.is_finite() && (min..=max).contains(&value) {
        Ok(())
    } else {
        Err(format!("{name} must be a finite number in [{min}, {max}]"))
    }
}
fn compile_gates(values: &[bool], count: usize) -> Result<[bool; MAX_PATTERN], String> {
    if !values.is_empty() && values.len() != count {
        return Err("Rhythm gates must match their timing entries".into());
    }
    let mut gates = [true; MAX_PATTERN];
    gates[..values.len()].copy_from_slice(values);
    Ok(gates)
}
fn id(value: usize, max: usize, name: &str) -> Result<(), String> {
    if value < max {
        Ok(())
    } else {
        Err(format!("{name} id must be below {max}"))
    }
}

impl RawControl {
    pub fn compile(self, min: f64, max: f64) -> Result<Control, String> {
        match self {
            Self::Tidal {
                source,
                duration,
                seed,
                musical_time,
                scale,
                bias,
            } => {
                if !scale.is_finite() || scale <= 0.0 || !bias.is_finite() {
                    return Err(
                        "Tidal value mappings require a finite positive scale and finite bias"
                            .into(),
                    );
                }
                let (low, high) = if musical_time {
                    (min * 400.0 / 240.0, max * 20.0 / 240.0)
                } else {
                    (min, max)
                };
                let bounds = ((low - bias) / scale, (high - bias) / scale);
                let mut tidal = crate::tidal::Program::compile(
                    &source,
                    duration,
                    bounds,
                    false,
                    None,
                    seed,
                    musical_time,
                )?;
                tidal.map_values(scale, bias, (low, high))?;
                let mut control = Self::Pattern {
                    values: vec![Some(0.0f64.clamp(min, max))],
                    durations: vec![duration],
                    whole_notes: vec![],
                    schedule: Schedule::default(),
                    signal: None,
                    signals: vec![],
                    signal_indices: vec![],
                    note_triggered: false,
                    random: Box::default(),
                    binding: Box::default(),
                    gates: vec![],
                }
                .compile(min, max)?;
                if let Control::Pattern(pattern) = &mut control {
                    pattern.tidal = Some(tidal);
                }
                Ok(control)
            }
            Self::Value { value } => {
                range(value, min, max, "Property")?;
                Ok(Control::Value(value))
            }
            Self::Signal { expression } => Ok(Control::Signal(expression.compile(min, max)?)),
            Self::Fade { from, to, seconds } => {
                range(from, min, max, "Fade start")?;
                range(to, min, max, "Fade end")?;
                range(seconds, 1.0 / 384_000.0, 120.0, "Fade seconds")?;
                Ok(Control::Fade { from, to, seconds })
            }
            Self::Lfo { modulation } => {
                range(modulation.frequency, 0.0, 100.0, "LFO frequency")?;
                range(
                    modulation.offset - modulation.amplitude.abs(),
                    min,
                    max,
                    "LFO minimum",
                )?;
                range(
                    modulation.offset + modulation.amplitude.abs(),
                    min,
                    max,
                    "LFO maximum",
                )?;
                Ok(Control::Lfo(modulation))
            }
            Self::Pattern {
                values,
                durations,
                whole_notes,
                schedule,
                signal,
                signals,
                signal_indices,
                note_triggered,
                random,
                binding,
                gates,
            } => {
                let mut binding = *binding;
                schedule.validate()?;
                if values.is_empty()
                    || values.len() > MAX_PATTERN
                    || durations.is_empty()
                    || durations.len() > MAX_PATTERN
                    || (!whole_notes.is_empty() && whole_notes.len() != values.len())
                {
                    return Err("Property patterns must contain 1 to 64 entries".into());
                }
                for (index, value) in values.iter().enumerate() {
                    let Some(value) = value else { continue };
                    if random.indices.get(index).is_some_and(Option::is_some)
                        || signal_indices.get(index).is_some_and(Option::is_some)
                        || (signal.is_some() && signal_indices.is_empty())
                    {
                        continue;
                    }
                    if whole_notes.get(index).copied().unwrap_or(false) {
                        range(
                            *value * 240.0 / 20.0,
                            min,
                            max,
                            "Slow-tempo property duration",
                        )?;
                        range(
                            *value * 240.0 / 400.0,
                            min,
                            max,
                            "Fast-tempo property duration",
                        )?;
                    } else {
                        range(*value, min, max, "Property pattern")?;
                    }
                }
                for value in &durations {
                    range(*value, 1.0 / 1024.0, 16.0, "Property duration")?;
                }
                let signal_whole_notes = if signal_indices.is_empty() {
                    whole_notes.first() == Some(&true)
                } else {
                    signal_indices.iter().enumerate().any(|(index, output)| {
                        output.is_some() && whole_notes.get(index) == Some(&true)
                    })
                };
                let (compiled, compiled_indices) = compile_generators(
                    signal,
                    &signals,
                    &signal_indices,
                    values.len(),
                    if signal_whole_notes {
                        min * if min >= 0.0 { 400.0 } else { 20.0 } / 240.0
                    } else {
                        min
                    },
                    if signal_whole_notes {
                        max * if max >= 0.0 { 20.0 } else { 400.0 } / 240.0
                    } else {
                        max
                    },
                )?;
                let mut pattern = ValuePattern {
                    tidal: None,
                    values: [0.0; MAX_PATTERN],
                    value_count: values.len(),
                    durations: [0.0; MAX_PATTERN],
                    duration_count: durations.len(),
                    whole_notes: [false; MAX_PATTERN],
                    schedule,
                    signal: compiled,
                    signal_indices: compiled_indices,
                    note_triggered,
                    rests: [false; MAX_PATTERN],
                    binding: {
                        binding = binding.validate()?;
                        binding.seconds_limits = binding.musical_time.then_some((min, max));
                        binding.limits =
                            if whole_notes.iter().any(|value| *value) || binding.musical_time {
                                (
                                    min * if min >= 0.0 { 400.0 } else { 20.0 } / 240.0,
                                    max * if max >= 0.0 { 20.0 } else { 400.0 } / 240.0,
                                )
                            } else {
                                (min, max)
                            };
                        binding
                    },
                    gates: compile_gates(&gates, durations.len())?,
                    random: random.compile(
                        values.len(),
                        if whole_notes.iter().any(|value| *value) {
                            min * if min >= 0.0 { 400.0 } else { 20.0 } / 240.0
                        } else {
                            min
                        },
                        if whole_notes.iter().any(|value| *value) {
                            max * if max >= 0.0 { 20.0 } else { 400.0 } / 240.0
                        } else {
                            max
                        },
                        1,
                    )?,
                };
                for (index, value) in values.into_iter().enumerate() {
                    pattern.values[index] = value.unwrap_or(0.0);
                    pattern.rests[index] = value.is_none();
                }
                pattern.durations[..durations.len()].copy_from_slice(&durations);
                pattern.whole_notes[..whole_notes.len()].copy_from_slice(&whole_notes);
                Ok(Control::Pattern(pattern))
            }
        }
    }
}

fn compile_generators(
    signal: Option<RawSignal>,
    signals: &[RawSignal],
    indices: &[Option<u8>],
    count: usize,
    min: f64,
    max: f64,
) -> Result<(Option<Signal>, [Option<u8>; MAX_PATTERN]), String> {
    if signal.is_some() && !signals.is_empty() {
        return Err("Sequence generators require one signal representation".into());
    }
    let outputs = if signal.is_some() { 1 } else { signals.len() };
    let compiled = if let Some(signal) = signal {
        Some(signal.compile(min, max)?)
    } else if !signals.is_empty() {
        Some(RawSignal::compile_many(signals, min, max)?)
    } else {
        None
    };
    let mut mapping = [None; MAX_PATTERN];
    if indices.is_empty() && outputs == 1 {
        mapping[..count].fill(Some(0));
    } else if !indices.is_empty() {
        if indices.len() != count {
            return Err("Generator entries must match the value pattern".into());
        }
        for (index, output) in indices.iter().enumerate() {
            if output.is_some_and(|output| usize::from(output) >= outputs) {
                return Err("Generator entry is outside the compiled outputs".into());
            }
            mapping[index] = *output;
        }
    } else if outputs > 0 {
        return Err("Generated arrays require output entries".into());
    }
    Ok((compiled, mapping))
}

fn sequence(
    values: Vec<Option<f64>>,
    durations: Vec<f64>,
    gates: Vec<bool>,
    modulation: Option<Modulation>,
    velocities: Vec<f64>,
    compatibility: Compatibility,
    kind: PitchKind,
) -> Result<Sequence, String> {
    if values.is_empty()
        || values.len() > MAX_PATTERN
        || durations.is_empty()
        || durations.len() > MAX_PATTERN
    {
        return Err("Patterns must contain 1 to 64 entries".into());
    }
    let (minimum, maximum) = kind.bounds(compatibility.degree_limit());
    for degree in values.iter().flatten() {
        range(*degree, minimum, maximum, "Note pitch")?;
        if matches!(kind, PitchKind::Degree) && degree.fract() != 0.0 {
            return Err("Notes must be integer scale degrees".into());
        }
    }
    for duration in &durations {
        range(*duration, 1.0 / 1024.0, 16.0, "Duration")?;
    }
    if !gates.is_empty() && gates.len() != durations.len() {
        return Err("Euclidean gates must match the duration pattern".into());
    }
    if let Some(modulation) = modulation {
        RawControl::Lfo { modulation }.compile(minimum, maximum)?;
    }
    if !velocities.is_empty() && velocities.len() != values.len() {
        return Err("Trigger velocities must match the note pattern".into());
    }
    for velocity in &velocities {
        range(
            *velocity,
            0.0,
            compatibility.trigger_limit(),
            "Trigger velocity",
        )?;
    }
    let mut pattern = Sequence {
        tidal: None,
        notes: [None; MAX_PATTERN],
        note_count: values.len(),
        durations: [0.0; MAX_PATTERN],
        duration_count: durations.len(),
        gates: [true; MAX_PATTERN],
        modulation,
        velocities: [1.0; MAX_PATTERN],
        signal: None,
        signal_indices: [None; MAX_PATTERN],
        random: crate::random::Pattern::default(),
        binding: crate::live_patterns::Binding::default(),
    };
    pattern.notes[..values.len()].copy_from_slice(&values);
    pattern.durations[..durations.len()].copy_from_slice(&durations);
    if !gates.is_empty() {
        pattern.gates[..gates.len()].copy_from_slice(&gates);
    }
    if !velocities.is_empty() {
        pattern.velocities[..velocities.len()].copy_from_slice(&velocities);
    }
    Ok(pattern)
}

fn validate_harmony(value: Harmony) -> Result<(), String> {
    range(f64::from(value.offset), -24.0, 35.0, "Harmony offset")?;
    if value.degree.is_some_and(|degree| degree > 6) {
        return Err("Roman degrees must select indices 0 to 6".into());
    }
    if value.degree.is_some() && (value.offset.abs() > 24 || value.offset % 12 != 0) {
        return Err("Roman octave offsets must be -24, -12, 0, 12, or 24".into());
    }
    Ok(())
}

fn durations(values: &[f64]) -> Result<[f64; MAX_PATTERN], String> {
    if values.is_empty() || values.len() > MAX_PATTERN {
        return Err("Duration patterns must contain 1 to 64 entries".into());
    }
    let mut result = [0.0; MAX_PATTERN];
    for (index, value) in values.iter().enumerate() {
        range(*value, 1.0 / 1024.0, 16.0, "Duration")?;
        result[index] = *value;
    }
    Ok(result)
}

impl Program {
    pub fn from_commands(
        commands: Vec<ScriptCommand>,
        base_dir: &Path,
        has_onframe: bool,
    ) -> Result<Self, String> {
        if commands.len() > MAX_COMMANDS {
            return Err(format!(
                "A script may emit at most {MAX_COMMANDS} commands per evaluation"
            ));
        }
        let mut program = Self {
            remote_samples: Vec::new(),
            audio: Vec::new(),
            graphics: Vec::new(),
            scene: None,
            logs: Vec::new(),
            console: Vec::new(),
            has_onframe,
        };
        let mut last_camera = None;
        let mut camera_target_changed = false;
        let mut soundfonts = crate::soundfont::Budget::default();
        for command in commands {
            let audio = match command {
                ScriptCommand::Performance {
                    id,
                    values,
                    pitch,
                    velocity,
                    duration,
                } => {
                    self::id(id, MAX_SYNTHS, "Synth")?;
                    if values.is_empty() || values.len() > MAX_VOICES {
                        return Err("Performance notes require one to eight pitches".into());
                    }
                    range(velocity, 0.0, 16.0, "Note loudness")?;
                    range(duration, 1.0 / 1024.0, 16.0, "Note duration")?;
                    let mut degrees = [0.0; MAX_VOICES];
                    for (destination, value) in degrees.iter_mut().zip(&values) {
                        range(
                            *value,
                            if matches!(pitch, PitchKind::Frequency) {
                                20.0
                            } else {
                                -128.0
                            },
                            if matches!(pitch, PitchKind::Frequency) {
                                10000.0
                            } else {
                                128.0
                            },
                            "Note pitch",
                        )?;
                        *destination = *value;
                    }
                    Some(AudioCommand::Performance {
                        id,
                        degrees,
                        count: values.len(),
                        kind: pitch,
                        velocity,
                        duration,
                    })
                }
                ScriptCommand::CallbackDefine {
                    id,
                    program,
                    recurring,
                    run,
                } => {
                    if program
                        .code
                        .iter()
                        .any(|op| matches!(op, crate::callbacks::Op::Draw(..)))
                    {
                        return Err(
                            "Drawing instructions belong to native video, not audio callbacks"
                                .into(),
                        );
                    }
                    if id >= crate::callbacks::MAX_CALLBACKS
                        && !(run && id == crate::callbacks::MAX_CALLBACKS)
                    {
                        return Err("Callbacks require one of sixteen native slots".into());
                    }
                    Some(AudioCommand::CallbackDefine {
                        id,
                        program: Arc::new(program.compile()?),
                        recurring,
                        run,
                    })
                }
                ScriptCommand::CallbackSchedule { id, timings } => {
                    if id >= crate::callbacks::MAX_CALLBACKS {
                        return Err("Invalid callback slot".into());
                    }
                    durations(&timings)?;
                    Some(AudioCommand::CallbackSchedule {
                        id,
                        timings: timings.into(),
                    })
                }
                ScriptCommand::CallbackControl { id, action } => {
                    if id >= crate::callbacks::MAX_CALLBACKS {
                        return Err("Invalid callback slot".into());
                    }
                    Some(AudioCommand::CallbackControl { id, action })
                }
                ScriptCommand::PatternFilter { id, callback } => {
                    if usize::from(id) >= crate::live_patterns::MAX_PATTERNS
                        || callback.is_some_and(|id| id >= crate::callbacks::MAX_CALLBACKS)
                    {
                        return Err("Invalid native pattern filter".into());
                    }
                    Some(AudioCommand::PatternFilter { id, callback })
                }
                ScriptCommand::Inspect { inspection } => {
                    inspection.validate()?;
                    if program.console.iter().any(|event| matches!(event, crate::console::Event::Inspect(previous) if previous.request == inspection.request)) {
                        return Err("Inspection request identifiers must be unique".into());
                    }
                    if program
                        .console
                        .iter()
                        .filter(|event| matches!(event, crate::console::Event::Inspect(_)))
                        .count()
                        == 8
                    {
                        return Err("At most eight inspections per evaluation".into());
                    }
                    let request = inspection.native_request();
                    program
                        .console
                        .push(crate::console::Event::Inspect(inspection));
                    Some(AudioCommand::Inspect(request))
                }
                ScriptCommand::ConsoleClear => {
                    program.console.push(crate::console::Event::Clear);
                    None
                }
                ScriptCommand::ConsoleDetail { detail } => {
                    if !(1..=64).contains(&detail) {
                        return Err("Console.detail must be from 1 to 64".into());
                    }
                    program.console.push(crate::console::Event::Detail(detail));
                    None
                }
                ScriptCommand::Analyze { source, window } => {
                    source.validate().map_err(str::to_owned)?;
                    crate::analysis::validate_window(window).map_err(str::to_owned)?;
                    Some(AudioCommand::Analyze { source, window })
                }
                ScriptCommand::Fft { config } => {
                    config.validate(384_000).map_err(str::to_owned)?;
                    Some(AudioCommand::Fft(config))
                }
                ScriptCommand::FftStop => Some(AudioCommand::FftStop),
                ScriptCommand::AudioMap {
                    id,
                    parameter,
                    source,
                    multiplier,
                    offset,
                } => {
                    let mapping = crate::analysis::Mapping {
                        source,
                        multiplier,
                        offset,
                    };
                    mapping.validate().map_err(str::to_owned)?;
                    SequenceTarget::Graphic {
                        id,
                        property: parameter,
                    }
                    .validate()
                    .map_err(str::to_owned)?;
                    program.graphics.push(GraphicsCommand::AudioMap {
                        id,
                        parameter,
                        mapping,
                    });
                    None
                }
                ScriptCommand::PatternCreate {
                    id: slot,
                    initial,
                    audio,
                    graphics,
                } => {
                    id(
                        usize::from(slot),
                        crate::live_patterns::MAX_PATTERNS,
                        "Pattern",
                    )?;
                    if !audio && !graphics {
                        return Err("Pattern commands require an output".into());
                    }
                    let initial = initial.compile()?;
                    if graphics {
                        program.graphics.push(GraphicsCommand::PatternCreate {
                            id: slot,
                            initial: initial.clone(),
                        });
                    }
                    audio.then_some(AudioCommand::PatternCreate { id: slot, initial })
                }
                ScriptCommand::PatternOperation {
                    id: slot,
                    operation,
                    audio,
                    graphics,
                } => {
                    id(
                        usize::from(slot),
                        crate::live_patterns::MAX_PATTERNS,
                        "Pattern",
                    )?;
                    if !audio && !graphics {
                        return Err("Pattern commands require an output".into());
                    }
                    let (operation, data) = operation.compile()?;
                    let data = data.map(Arc::new);
                    if graphics {
                        program.graphics.push(GraphicsCommand::PatternOperation {
                            id: slot,
                            operation,
                            data: data.clone(),
                        });
                    }
                    audio.then_some(AudioCommand::PatternOperation {
                        id: slot,
                        operation,
                        data,
                    })
                }
                ScriptCommand::PatternSequence {
                    id: slot,
                    kind,
                    sequence,
                    audio,
                    graphics,
                } => {
                    id(
                        usize::from(slot),
                        crate::live_patterns::MAX_PATTERNS,
                        "Pattern",
                    )?;
                    if !audio && !graphics {
                        return Err("Pattern commands require an output".into());
                    }
                    let sequence = sequence.compile(kind)?;
                    if graphics {
                        program.graphics.push(GraphicsCommand::PatternSequence {
                            id: slot,
                            kind,
                            sequence: sequence.clone(),
                        });
                    }
                    audio.then_some(AudioCommand::PatternSequence {
                        id: slot,
                        kind,
                        sequence,
                    })
                }
                ScriptCommand::PatternRelease {
                    ids,
                    audio,
                    graphics,
                } => {
                    if ids.is_empty() || ids.len() > crate::live_patterns::MAX_PATTERNS {
                        return Err("Pattern release requires one to 256 identifiers".into());
                    }
                    for slot in &ids {
                        id(
                            usize::from(*slot),
                            crate::live_patterns::MAX_PATTERNS,
                            "Pattern",
                        )?;
                    }
                    let ids: Arc<[u16]> = ids.into();
                    if graphics {
                        program
                            .graphics
                            .push(GraphicsCommand::PatternRelease { ids: ids.clone() });
                    }
                    audio.then_some(AudioCommand::PatternRelease { ids })
                }
                ScriptCommand::Modulate {
                    id: slot,
                    target,
                    scale,
                    connect,
                } => {
                    id(slot, crate::signals::MAX_SIGNALS, "Signal")?;
                    target.validate()?;
                    range(scale, 1.0, 2.0, "Signal connection scale")?;
                    match target {
                        SequenceTarget::Signal { .. } => Some(AudioCommand::Modulate {
                            id: slot,
                            target,
                            scale,
                            connect,
                        }),
                        SequenceTarget::Param {
                            effect, parameter, ..
                        } if matches!(parameter, Parameter::Gain | Parameter::Pan)
                            || !effect && matches!(parameter, Parameter::Frequency) =>
                        {
                            Some(AudioCommand::Modulate {
                                id: slot,
                                target,
                                scale,
                                connect,
                            })
                        }
                        SequenceTarget::Graphic { .. } => {
                            program.graphics.push(GraphicsCommand::Modulate {
                                id: slot,
                                target,
                                scale,
                                connect,
                            });
                            None
                        }
                        _ => return Err("Unsupported signal connection target".into()),
                    }
                }
                ScriptCommand::SignalCreate {
                    id: slot,
                    expression,
                    custom,
                } => {
                    id(slot, crate::signals::MAX_SIGNALS, "Signal")?;
                    let signal = expression.compile(-1_000_000.0, 1_000_000.0)?;
                    if !custom {
                        program
                            .graphics
                            .push(GraphicsCommand::SignalCreate { id: slot, signal });
                    }
                    Some(AudioCommand::SignalCreate {
                        id: slot,
                        signal,
                        custom,
                    })
                }
                ScriptCommand::SignalBounds {
                    id: slot,
                    expression,
                } => {
                    id(slot, crate::signals::MAX_SIGNALS, "Signal")?;
                    Some(AudioCommand::SignalBounds {
                        id: slot,
                        signal: expression.compile(-1.0, 1.0)?,
                    })
                }
                ScriptCommand::SignalRelease { id: slot } => {
                    id(slot, crate::signals::MAX_SIGNALS, "Signal")?;
                    Some(AudioCommand::SignalRelease { id: slot })
                }
                ScriptCommand::SignalUpdate {
                    id: slot,
                    expression,
                    parameter,
                    control,
                    custom,
                } => {
                    id(slot, crate::signals::MAX_SIGNALS, "Signal")?;
                    id(
                        usize::from(parameter),
                        crate::signals::MAX_NODES,
                        "Signal parameter",
                    )?;
                    let signal = expression.compile(-1_000_000.0, 1_000_000.0)?;
                    let control = control.compile(-1_000_000.0, 1_000_000.0)?;
                    if !custom {
                        program.graphics.push(GraphicsCommand::SignalUpdate {
                            id: slot,
                            signal,
                            parameter,
                            control: Box::new(control),
                        });
                    }
                    Some(AudioCommand::SignalUpdate {
                        id: slot,
                        signal,
                        parameter,
                        control,
                    })
                }
                ScriptCommand::Tempo { bpm } => {
                    range(bpm, 20.0, 400.0, "BPM")?;
                    Some(AudioCommand::Tempo(bpm))
                }
                ScriptCommand::Root { value } => Some(AudioCommand::Root(match value {
                    Root::Name(name) => parse_root(&name)?,
                    Root::Midi(note) if note <= 127 => note,
                    Root::Midi(_) => return Err("MIDI root must be from 0 to 127".into()),
                })),
                ScriptCommand::Scale { value } => {
                    Some(AudioCommand::Scale(value.unwrap_or(Scale::Unmapped)))
                }
                ScriptCommand::Tuning { value } => Some(AudioCommand::Tuning(value)),
                ScriptCommand::Degree { value } => {
                    validate_harmony(value)?;
                    Some(AudioCommand::Degree(value))
                }
                ScriptCommand::Quantize { value } => {
                    range(value, 0.0, 4.0, "Quantization")?;
                    if value > 0.0 && value < 1.0 / 1024.0 {
                        return Err("Quantization must be zero or at least 1/1024".into());
                    }
                    program.graphics.push(GraphicsCommand::Quantize(value));
                    Some(AudioCommand::Quantize(value))
                }
                ScriptCommand::Transport { running } => Some(AudioCommand::Transport(running)),
                ScriptCommand::Volume { value } => {
                    range(value, 0.0, 1.0, "Master volume")?;
                    Some(AudioCommand::Volume(value))
                }
                ScriptCommand::Create { id: slot, config } => {
                    id(slot, MAX_SYNTHS, "Synth")?;
                    if let Some(signal) = config.custom_signal {
                        id(signal, crate::signals::MAX_SIGNALS, "Custom signal")?;
                    }
                    range(config.gain, 0.0, 1.0, "Gain")?;
                    range(config.pan, -1.0, 1.0, "Pan")?;
                    range(config.cm_ratio, 0.1, 20.0, "FM ratio")?;
                    range(config.index, 0.0, 20.0, "FM index")?;
                    range(config.feedback, 0.0, 0.95, "FM feedback")?;
                    range(config.spread, 0.0, 1.0, "Voice spread")?;
                    range(config.pulsewidth, 0.01, 0.99, "Pulse width")?;
                    range(config.detune2, -0.99, 4.0, "Second oscillator detune")?;
                    range(config.detune3, -0.99, 4.0, "Third oscillator detune")?;
                    range(config.blend, 0.0, 1.0, "Pluck blend")?;
                    range(config.sustain_time, 0.0, 120.0, "Sustain time")?;
                    range(f64::from(config.filter_model), 0.0, 4.0, "Filter model")?;
                    range(config.filter_mult, 0.0, 16.0, "Filter envelope multiplier")?;
                    range(config.loudness, 0.0, 16.0, "Loudness")?;
                    if config.filter && config.filter_model == 0 {
                        return Err("Filter model 0 must disable filtering".into());
                    }
                    if let Some(frequency) = config.frequency {
                        range(frequency, 20.0, 10000.0, "Frequency")?;
                    }
                    range(config.attack, 1.0 / 384_000.0, 120.0, "Attack seconds")?;
                    range(config.decay, 0.0, 120.0, "Decay seconds")?;
                    range(config.sustain, 0.0, 1.0, "Sustain")?;
                    range(config.release, 1.0 / 384_000.0, 120.0, "Release seconds")?;
                    range(config.hold, 0.0, 10.0, "Hold")?;
                    range(
                        config.saturation,
                        0.0,
                        config.compatibility.saturation_limit(),
                        "Saturation",
                    )?;
                    range(f64::from(config.octave), -8.0, 8.0, "Octave")?;
                    range(f64::from(config.filter_mode), 0.0, 3.0, "Filter mode")?;
                    range(config.glide, 0.0, 1000.0, "Glide milliseconds")?;
                    range(config.cutoff, 0.0, 1.0, "Synth cutoff")?;
                    range(config.q, 0.0, 1.0, "Synth Q")?;
                    if !(1..=MAX_VOICES).contains(&config.voices) {
                        return Err("Synths require 1 to 8 voices".into());
                    }
                    Some(AudioCommand::Create { id: slot, config })
                }
                ScriptCommand::SynthSetting { id: slot, setting } => {
                    id(slot, MAX_SYNTHS, "Synth setting")?;
                    match setting {
                        SynthSetting::Octave(value) => {
                            range(f64::from(value), -8.0, 8.0, "Octave")?
                        }
                        SynthSetting::FilterMode(value) => {
                            range(f64::from(value), 0.0, 3.0, "Filter mode")?
                        }
                        SynthSetting::Spread(value) => range(value, 0.0, 1.0, "Voice spread")?,
                        SynthSetting::FilterModel(value) => {
                            range(f64::from(value), 0.0, 4.0, "Filter model")?
                        }
                        _ => {}
                    }
                    Some(AudioCommand::SynthSetting { id: slot, setting })
                }
                ScriptCommand::Sample { id: slot, path } => {
                    id(slot, MAX_SYNTHS, "Synth")?;
                    if path.as_os_str().is_empty() {
                        return Err("Sampler requires a WAV path".into());
                    }
                    let path = if path.is_absolute() {
                        path
                    } else {
                        base_dir.join(path)
                    };
                    Some(AudioCommand::Sample {
                        id: slot,
                        data: load_sample(&path)?,
                    })
                }
                ScriptCommand::Soundfont {
                    id: slot,
                    spec,
                    data,
                } => {
                    id(slot, MAX_SYNTHS, "Synth")?;
                    let data = match (data, spec) {
                        (Some(data), _) => Some(data),
                        (None, Some(spec)) => Some(crate::soundfont::prepare(&spec)?),
                        (None, None) => None,
                    };
                    if let Some(data) = &data {
                        soundfonts.admit(data)?;
                    }
                    Some(AudioCommand::Soundfont { id: slot, data })
                }
                ScriptCommand::RemoteSample { request } => {
                    id(request.id, MAX_SYNTHS, "Synth")?;
                    request.query.validate()?;
                    if request.ticket == 0
                        || request.ticket > 9_007_199_254_740_991
                        || program.remote_samples.len() >= 4
                    {
                        return Err("Remote sample requests require valid tickets and at most four pending banks".into());
                    }
                    let command = AudioCommand::SampleTicket {
                        id: request.id,
                        ticket: request.ticket,
                    };
                    program.remote_samples.push(request);
                    Some(command)
                }
                ScriptCommand::SampleSlot {
                    id: slot,
                    index,
                    path,
                    data,
                } => {
                    id(slot, MAX_SYNTHS, "Synth")?;
                    if index >= 8 || path.as_os_str().is_empty() {
                        return Err("Sample bank requires slots 0 to 7 and local WAV paths".into());
                    }
                    let path = if path.is_absolute() {
                        path
                    } else {
                        base_dir.join(path)
                    };
                    Some(AudioCommand::SampleSlot {
                        id: slot,
                        index,
                        data: match data {
                            Some(data) => data,
                            None => load_sample(&path)?,
                        },
                    })
                }
                ScriptCommand::Note {
                    id: slot,
                    value,
                    compatibility,
                } => {
                    id(slot, MAX_SYNTHS, "Synth")?;
                    range(
                        f64::from(value),
                        -compatibility.degree_limit(),
                        compatibility.degree_limit(),
                        "Scale degree",
                    )?;
                    Some(AudioCommand::Note {
                        id: slot,
                        degree: value,
                    })
                }
                ScriptCommand::PitchNote {
                    id: slot,
                    value,
                    kind,
                    compatibility,
                } => {
                    id(slot, MAX_SYNTHS, "Synth")?;
                    let (minimum, maximum) = kind.bounds(compatibility.degree_limit());
                    range(value, minimum, maximum, "Note pitch")?;
                    if matches!(kind, PitchKind::Degree) && value.fract() != 0.0 {
                        return Err("Notes must be integer scale degrees".into());
                    }
                    Some(AudioCommand::PitchNote {
                        id: slot,
                        value,
                        kind,
                    })
                }
                ScriptCommand::Chord {
                    id: slot,
                    values,
                    compatibility,
                } => {
                    id(slot, MAX_SYNTHS, "Synth")?;
                    if values.is_empty() || values.len() > MAX_VOICES {
                        return Err("Chords require 1 to 8 notes".into());
                    }
                    for value in &values {
                        range(
                            f64::from(*value),
                            -compatibility.degree_limit(),
                            compatibility.degree_limit(),
                            "Chord degree",
                        )?;
                    }
                    let mut degrees = [0; MAX_VOICES];
                    degrees[..values.len()].copy_from_slice(&values);
                    Some(AudioCommand::Chord {
                        id: slot,
                        degrees,
                        count: values.len(),
                    })
                }
                ScriptCommand::Trigger {
                    id: slot,
                    value,
                    compatibility,
                } => {
                    id(slot, MAX_SYNTHS, "Synth")?;
                    range(
                        value,
                        0.0,
                        compatibility.trigger_limit(),
                        "Trigger velocity",
                    )?;
                    Some(AudioCommand::Trigger {
                        id: slot,
                        velocity: value,
                    })
                }
                ScriptCommand::ChordSequence {
                    id: slot,
                    values,
                    durations: rhythm,
                    schedule,
                    signals,
                    compatibility,
                    random,
                    mut binding,
                    gates,
                } => {
                    schedule.validate()?;
                    id(slot, MAX_SYNTHS, "Synth")?;
                    if values.is_empty() || values.len() > MAX_PATTERN {
                        return Err("Chord patterns must contain 1 to 64 chords".into());
                    }
                    if signals.len() > MAX_VOICES {
                        return Err("Generated chords require at most eight voices".into());
                    }
                    if !signals.is_empty()
                        && (values.len() != 1 || values[0].len() != signals.len())
                    {
                        return Err("Generated chords require one matching chord template".into());
                    }
                    let compiled_signals = if signals.is_empty() {
                        None
                    } else {
                        Some(RawSignal::compile_many(
                            &signals,
                            -compatibility.degree_limit(),
                            compatibility.degree_limit(),
                        )?)
                    };
                    let mut chords = [Chord::default(); MAX_PATTERN];
                    for (index, notes) in values.iter().enumerate() {
                        if notes.len() > MAX_VOICES {
                            return Err("Chords require 1 to 8 notes".into());
                        }
                        for note in notes {
                            range(
                                f64::from(*note),
                                -compatibility.degree_limit(),
                                compatibility.degree_limit(),
                                "Chord degree",
                            )?;
                        }
                        chords[index].degrees[..notes.len()].copy_from_slice(notes);
                        chords[index].count = notes.len();
                    }
                    Some(AudioCommand::ChordSequence {
                        id: slot,
                        schedule,
                        pattern: ChordPattern {
                            chords,
                            count: values.len(),
                            durations: durations(&rhythm)?,
                            duration_count: rhythm.len(),
                            signals: compiled_signals,
                            random: random.compile(
                                values.len(),
                                -compatibility.degree_limit(),
                                compatibility.degree_limit(),
                                MAX_VOICES,
                            )?,
                            binding: {
                                binding = binding.validate()?;
                                binding.limits =
                                    (-compatibility.degree_limit(), compatibility.degree_limit());
                                binding
                            },
                            gates: compile_gates(&gates, rhythm.len())?,
                        },
                    })
                }
                ScriptCommand::Harmony {
                    values,
                    durations: rhythm,
                    schedule,
                } => {
                    schedule.validate()?;
                    if values.is_empty() || values.len() > MAX_PATTERN {
                        return Err("Harmony patterns must contain 1 to 64 entries".into());
                    }
                    let mut entries = [Harmony {
                        offset: 0,
                        scale: Scale::Minor,
                        degree: None,
                    }; MAX_PATTERN];
                    for (index, value) in values.iter().enumerate() {
                        validate_harmony(*value)?;
                        entries[index] = *value;
                    }
                    Some(AudioCommand::Harmony {
                        schedule,
                        pattern: HarmonyPattern {
                            values: entries,
                            count: values.len(),
                            durations: durations(&rhythm)?,
                            duration_count: rhythm.len(),
                        },
                    })
                }
                ScriptCommand::Sequence {
                    id: slot,
                    values,
                    durations,
                    gates,
                    modulation,
                    velocities,
                    schedule,
                    target,
                    signal,
                    signals,
                    signal_indices,
                    compatibility,
                    random,
                    mut binding,
                } => {
                    schedule.validate()?;
                    id(slot, MAX_SYNTHS, "Synth")?;
                    let target = target.unwrap_or(SequenceTarget::Note { id: slot });
                    if !matches!(target,SequenceTarget::Note {id} | SequenceTarget::Trigger {id} |
                        SequenceTarget::Tidal {id} | SequenceTarget::Notef {id} | SequenceTarget::Notec {id} | SequenceTarget::Step{id,..} | SequenceTarget::Rate{id} | SequenceTarget::Pickplay{id} if id==slot)
                    {
                        return Err("Note sequence target does not match its instrument".into());
                    }
                    target.validate()?;
                    let velocity_target = matches!(
                        target,
                        SequenceTarget::Trigger { .. } | SequenceTarget::Step { .. }
                    );
                    let kind = match target {
                        SequenceTarget::Rate { .. } => PitchKind::Rate,
                        SequenceTarget::Pickplay { .. } => PitchKind::Pick,
                        SequenceTarget::Notef { .. } => PitchKind::Frequency,
                        SequenceTarget::Notec { .. } => PitchKind::Continuous,
                        _ => PitchKind::Degree,
                    };
                    let (minimum, maximum) = kind.bounds(compatibility.degree_limit());
                    Some(AudioCommand::Sequence {
                        id: slot,
                        schedule,
                        target,
                        pattern: {
                            let mut pattern = sequence(
                                values,
                                durations,
                                gates,
                                modulation,
                                velocities,
                                compatibility,
                                kind,
                            )?;
                            let (signal, indices) = compile_generators(
                                signal,
                                &signals,
                                &signal_indices,
                                pattern.note_count,
                                if velocity_target { 0.0 } else { minimum },
                                if velocity_target {
                                    compatibility.trigger_limit()
                                } else {
                                    maximum
                                },
                            )?;
                            pattern.signal = signal;
                            pattern.signal_indices = indices;
                            pattern.random = random.compile(
                                pattern.note_count,
                                if velocity_target { 0.0 } else { minimum },
                                if velocity_target {
                                    compatibility.trigger_limit()
                                } else {
                                    maximum
                                },
                                1,
                            )?;
                            binding = binding.validate()?;
                            binding.limits = if velocity_target {
                                (0.0, compatibility.trigger_limit())
                            } else {
                                (minimum, maximum)
                            };
                            pattern.binding = binding;
                            pattern
                        },
                    })
                }
                ScriptCommand::Tidal {
                    id: slot,
                    pattern,
                    duration,
                    compatibility,
                    seed,
                    trigger,
                } => {
                    id(slot, MAX_SYNTHS, "Synth")?;
                    let bounds = if trigger {
                        (0.0, compatibility.trigger_limit())
                    } else {
                        let limit = compatibility.degree_limit();
                        (-limit, limit)
                    };
                    let tidal = crate::tidal::Program::compile(
                        &pattern, duration, bounds, !trigger, None, seed, false,
                    )?;
                    let mut pattern = sequence(
                        vec![Some(0.0)],
                        vec![duration],
                        vec![],
                        None,
                        vec![],
                        compatibility,
                        PitchKind::Degree,
                    )?;
                    pattern.tidal = Some(tidal);
                    Some(AudioCommand::Sequence {
                        id: slot,
                        schedule: Schedule::default(),
                        target: if trigger {
                            SequenceTarget::Trigger { id: slot }
                        } else {
                            SequenceTarget::Tidal { id: slot }
                        },
                        pattern,
                    })
                }
                ScriptCommand::DrumTidal {
                    id: slot,
                    drum,
                    pattern,
                    duration,
                    kit_size,
                    seed,
                } => {
                    id(slot, MAX_SYNTHS, "Synth")?;
                    let tidal = crate::tidal::Program::compile(
                        &pattern,
                        duration,
                        (-28.0, 28.0),
                        true,
                        Some((drum, kit_size)),
                        seed,
                        false,
                    )?;
                    let mut pattern = sequence(
                        vec![Some(0.0)],
                        vec![duration],
                        vec![],
                        None,
                        vec![],
                        Compatibility::Native,
                        PitchKind::Degree,
                    )?;
                    pattern.tidal = Some(tidal);
                    Some(AudioCommand::Sequence {
                        id: slot,
                        schedule: Schedule::default(),
                        target: SequenceTarget::Tidal { id: slot },
                        pattern,
                    })
                }
                ScriptCommand::Stop { id: slot } => {
                    id(slot, MAX_SYNTHS, "Synth")?;
                    Some(AudioCommand::Stop { id: slot })
                }
                ScriptCommand::SequenceControl {
                    target,
                    number,
                    action,
                    delay,
                    custom,
                } => {
                    target.validate()?;
                    Schedule {
                        number: number.unwrap_or(0),
                        delay,
                    }
                    .validate()?;
                    if let SequenceTarget::Pattern {
                        audio, graphics, ..
                    } = target
                    {
                        if graphics {
                            program.graphics.push(GraphicsCommand::SequenceControl {
                                target,
                                number,
                                action,
                                delay,
                            });
                        }
                        if audio {
                            program.audio.push(AudioCommand::SequenceControl {
                                target,
                                number,
                                action,
                                delay,
                            });
                        }
                        continue;
                    }
                    if !custom && matches!(target, SequenceTarget::Signal { .. }) {
                        program.graphics.push(GraphicsCommand::SequenceControl {
                            target,
                            number,
                            action,
                            delay,
                        });
                    }
                    if matches!(
                        target,
                        SequenceTarget::Graphic { .. } | SequenceTarget::Shape { .. }
                    ) {
                        program.graphics.push(GraphicsCommand::SequenceControl {
                            target,
                            number,
                            action,
                            delay,
                        });
                        None
                    } else {
                        Some(AudioCommand::SequenceControl {
                            target,
                            number,
                            action,
                            delay,
                        })
                    }
                }
                ScriptCommand::Dispose { id: slot } => {
                    id(slot, MAX_SYNTHS, "Synth")?;
                    Some(AudioCommand::Dispose { id: slot })
                }
                ScriptCommand::Param {
                    id: slot,
                    effect,
                    parameter,
                    control,
                    compatibility,
                } => {
                    id(
                        slot,
                        if effect { MAX_EFFECTS } else { MAX_SYNTHS },
                        "Parameter target",
                    )?;
                    let (min, mut max) = parameter.target_bounds(effect)?;
                    if matches!(parameter, Parameter::Saturation) {
                        max = compatibility.saturation_limit();
                    }
                    Some(AudioCommand::Param {
                        id: slot,
                        effect,
                        parameter,
                        control: control.compile(min, max)?,
                    })
                }
                ScriptCommand::VoiceParam {
                    id: slot,
                    voice,
                    parameter,
                    control,
                    compatibility,
                } => {
                    id(slot, MAX_SYNTHS, "Voice instrument")?;
                    id(voice, crate::engine::MAX_VOICES, "Voice")?;
                    let (min, mut max) = parameter.voice_bounds().map_err(str::to_owned)?;
                    if matches!(parameter, Parameter::Saturation) {
                        max = compatibility.saturation_limit();
                    }
                    let control = control.compile(min, max)?;
                    if matches!(&control,Control::Pattern(pattern) if pattern.note_triggered) {
                        return Err("Voice sequences require timed property events".into());
                    }
                    Some(AudioCommand::VoiceParam {
                        id: slot,
                        voice,
                        parameter,
                        control,
                    })
                }
                ScriptCommand::Effect { id: slot, config } => {
                    id(slot, MAX_EFFECTS, "Effect")?;
                    range(config.gain, 0.0, 1.0, "Bus gain")?;
                    range(config.pan, -1.0, 1.0, "Bus pan")?;
                    range(config.time, 1.0 / 384_000.0, 2.0, "Delay seconds")?;
                    range(config.feedback, 0.0, 0.95, "Feedback")?;
                    range(config.mix, 0.0, 1.0, "Effect mix")?;
                    range(config.cutoff, 20.0, 20000.0, "Filter cutoff")?;
                    range(config.drive, 1.0, 20.0, "Distortion drive")?;
                    range(config.pregain, 0.0, 100.0, "Distortion pregain")?;
                    range(config.postgain, 0.0, 10.0, "Distortion postgain")?;
                    range(config.sample_rate, 0.0, 1.0, "BitCrusher sampleRate")?;
                    range(config.bit_depth, 1.0 / 16.0, 1.0, "BitCrusher bitDepth")?;
                    range(config.damping, 0.0, 1.0, "Reverb damping")?;
                    range(config.wet2, 0.0, 1.0, "Reverb wet2")?;
                    for (name, value) in [
                        ("roomSize", config.room_size),
                        ("dry", config.dry),
                        ("wet1", config.wet1),
                    ] {
                        if let Some(value) = value {
                            range(value, 0.0, 1.0, name)?;
                        }
                    }
                    Some(AudioCommand::Effect { id: slot, config })
                }
                ScriptCommand::EffectStop { id: slot } => {
                    id(slot, MAX_EFFECTS, "Effect")?;
                    Some(AudioCommand::EffectStop { id: slot })
                }
                ScriptCommand::Connect {
                    id: slot,
                    effect,
                    destination,
                    gain,
                } => {
                    id(
                        slot,
                        if effect { MAX_EFFECTS } else { MAX_SYNTHS },
                        "Connection",
                    )?;
                    if let Some(destination) = destination {
                        id(destination, MAX_EFFECTS, "Destination")?;
                    }
                    range(gain, 0.0, 1.0, "Connection gain")?;
                    Some(AudioCommand::Connect {
                        id: slot,
                        effect,
                        destination,
                        gain,
                    })
                }
                ScriptCommand::Disconnect { id: slot, effect } => {
                    id(
                        slot,
                        if effect { MAX_EFFECTS } else { MAX_SYNTHS },
                        "Disconnection",
                    )?;
                    Some(AudioCommand::Disconnect { id: slot, effect })
                }
                ScriptCommand::SceneSettings { settings } => {
                    settings.validate()?;
                    program.graphics.push(GraphicsCommand::Settings(settings));
                    None
                }
                ScriptCommand::VideoDraw { draw } => {
                    draw.validate()?;
                    program.graphics.push(GraphicsCommand::VideoDraw(draw));
                    None
                }
                ScriptCommand::VideoDrawing { program: raw } => {
                    let drawing = raw
                        .as_ref()
                        .map(|raw| crate::video::validate_program(raw, true))
                        .transpose()?
                        .map(Arc::new);
                    program
                        .graphics
                        .push(GraphicsCommand::VideoDrawing(drawing));
                    None
                }
                ScriptCommand::VideoGraph { graph } => {
                    program
                        .graphics
                        .push(GraphicsCommand::VideoGraph(graph.compile()?));
                    None
                }
                ScriptCommand::VideoClear => {
                    program.graphics.push(GraphicsCommand::VideoClear);
                    None
                }
                ScriptCommand::TextureCreate { id, texture } => {
                    crate::texture::slot(id)?;
                    texture.validate()?;
                    program
                        .graphics
                        .push(GraphicsCommand::TextureCreate { id, texture });
                    None
                }
                ScriptCommand::GraphicStop => {
                    program.graphics.push(GraphicsCommand::Stop);
                    None
                }
                ScriptCommand::Scene { root, nodes } => {
                    let scene = Scene::from_nodes(root, nodes)?;
                    program.scene = Some(scene.clone());
                    program.graphics.push(GraphicsCommand::Scene(scene));
                    None
                }
                ScriptCommand::GraphicParam {
                    id,
                    property,
                    control,
                } => {
                    SequenceTarget::Graphic { id, property }.validate()?;
                    let (min, max) = property.bounds();
                    program.graphics.push(GraphicsCommand::Control {
                        id,
                        parameter: property,
                        control: Box::new(control.compile(min, max)?),
                    });
                    None
                }
                ScriptCommand::Camera {
                    camera,
                    snapshot,
                    validate_pose,
                    target_changed,
                } => {
                    camera_target_changed |= target_changed || !snapshot;
                    last_camera = Some((camera, snapshot, validate_pose));
                    None
                }
                ScriptCommand::Log { message, error } => {
                    if message.len() > 16 * 1024 {
                        return Err(
                            "Console messages may contain at most 4096 Unicode characters".into(),
                        );
                    }
                    program.console.push(crate::console::Event::Message {
                        error,
                        text: message.clone(),
                    });
                    program.logs.push((error, message));
                    None
                }
                ScriptCommand::Clear => {
                    program.scene = Some(Scene::default());
                    program.graphics.push(GraphicsCommand::Clear);
                    program.graphics.push(GraphicsCommand::ResetSignals);
                    Some(AudioCommand::Clear)
                }
                ScriptCommand::GraphicClear => {
                    program.scene = Some(Scene::default());
                    program.graphics.push(GraphicsCommand::Clear);
                    None
                }
            };
            if let Some(command) = audio {
                if let Some(text) = crate::console::notification(&command) {
                    program
                        .console
                        .push(crate::console::Event::Message { error: false, text });
                }
                program.audio.push(command);
            }
        }
        if let Some((camera, snapshot, validate_pose)) = last_camera {
            if !snapshot || validate_pose {
                camera.validate()?;
            } else {
                camera.validate_fields()?;
            }
            program.graphics.push(if snapshot {
                GraphicsCommand::CameraSnapshot {
                    camera,
                    target_changed: camera_target_changed,
                }
            } else {
                GraphicsCommand::Camera(camera)
            });
        }
        validate_routing(&program.audio)?;
        crate::sampler::validate_batch(&program.audio)?;
        Ok(program)
    }
}

pub struct Runtime {
    context: Context,
    base_dir: PathBuf,
}

impl Runtime {
    pub fn new() -> Result<Self, String> {
        let mut context = Context::default();
        context
            .runtime_limits_mut()
            .set_loop_iteration_limit(10_000);
        context.runtime_limits_mut().set_recursion_limit(128);
        context
            .register_global_builtin_callable(
                js_string!("__ribberCompileCallback"),
                4,
                NativeFunction::from_fn_ptr(|_, args, context| {
                    let text = |index: usize, context: &mut Context| {
                        args.get(index)
                            .ok_or_else(|| {
                                JsNativeError::typ()
                                    .with_message("Callback compiler arguments are required")
                                    .into()
                            })
                            .and_then(|value| value.to_string(context))
                            .map(|value| value.to_std_string_escaped())
                    };
                    let source = text(0, context)?;
                    let captures =
                        serde_json::from_str::<Vec<crate::callbacks::Capture>>(&text(1, context)?)
                            .map_err(|error| {
                                JsNativeError::typ().with_message(error.to_string())
                            })?;
                    let globals = serde_json::from_str(&text(2, context)?)
                        .map_err(|error| JsNativeError::typ().with_message(error.to_string()))?;
                    let compiled = if args.get(4).is_some_and(JsValue::to_boolean) {
                        crate::callbacks::compile_drawing(&source, &captures)
                    } else {
                        crate::callbacks::compile(
                            &source,
                            &captures,
                            globals,
                            args.get(3).is_some_and(JsValue::to_boolean),
                        )
                    }
                    .map_err(|error| JsNativeError::typ().with_message(error))?;
                    let json = serde_json::to_string(&compiled)
                        .map_err(|error| JsNativeError::typ().with_message(error.to_string()))?;
                    Ok(JsValue::from(JsString::from(json)))
                }),
            )
            .map_err(|error| format!("Cannot initialize callback compilation: {error}"))?;
        context
            .register_global_builtin_callable(
                js_string!("__ribberValidateTidal"),
                4,
                NativeFunction::from_fn_ptr(|_, args, context| {
                    let source = args
                        .first()
                        .ok_or_else(|| {
                            JsNativeError::typ().with_message("Tidal source is required")
                        })?
                        .to_string(context)?
                        .to_std_string_escaped();
                    let number = |index: usize, context: &mut Context| {
                        args.get(index)
                            .ok_or_else(|| {
                                JsNativeError::typ()
                                    .with_message("Tidal bounds and duration are required")
                                    .into()
                            })
                            .and_then(|value| value.to_number(context))
                    };
                    let min = number(1, context)?;
                    let max = number(2, context)?;
                    let duration = number(3, context)?;
                    crate::tidal::Program::compile(
                        &source,
                        duration,
                        (min, max),
                        false,
                        None,
                        0,
                        false,
                    )
                    .map_err(|error| JsNativeError::range().with_message(error))?;
                    Ok(JsValue::undefined())
                }),
            )
            .map_err(|error| format!("Cannot initialize Tidal validation: {error}"))?;
        context
            .register_global_builtin_callable(
                js_string!("__ribberMakeGraph"),
                2,
                NativeFunction::from_fn_ptr(|_, args, context| {
                    let text = |index: usize, context: &mut Context| {
                        args.get(index)
                            .ok_or_else(|| {
                                JsNativeError::typ()
                                    .with_message("Make requires a constructor and properties")
                                    .into()
                            })
                            .and_then(|value| value.to_string(context))
                            .map(|value| value.to_std_string_escaped())
                    };
                    let source = text(0, context)?;
                    let properties = text(1, context)?;
                    let properties = serde_json::from_str(&properties).map_err(|error| {
                        JsNativeError::typ().with_message(format!("Make properties: {error}"))
                    })?;
                    let definition = crate::custom::compile(&source, &properties)
                        .map_err(|error| JsNativeError::typ().with_message(error))?;
                    let json = serde_json::to_string(&definition)
                        .map_err(|error| JsNativeError::typ().with_message(error.to_string()))?;
                    Ok(JsValue::from(JsString::from(json)))
                }),
            )
            .map_err(|error| format!("Cannot initialize Make validation: {error}"))?;
        context
            .register_global_builtin_callable(
                js_string!("__ribberSignalBounds"),
                3,
                NativeFunction::from_fn_ptr(|_, args, context| {
                    let source = args
                        .first()
                        .ok_or_else(|| {
                            JsNativeError::typ().with_message("Signal expression is required")
                        })?
                        .to_string(context)?
                        .to_std_string_escaped();
                    let min = args
                        .get(1)
                        .map_or(Ok(-1_000_000.0), |value| value.to_number(context))?;
                    let max = args
                        .get(2)
                        .map_or(Ok(1_000_000.0), |value| value.to_number(context))?;
                    let raw: RawSignal = serde_json::from_str(&source)
                        .map_err(|error| JsNativeError::typ().with_message(error.to_string()))?;
                    let signal = raw
                        .compile(min, max)
                        .map_err(|error| JsNativeError::range().with_message(error))?;
                    let bounds = serde_json::to_string(&signal.bounds)
                        .map_err(|error| JsNativeError::typ().with_message(error.to_string()))?;
                    Ok(JsValue::from(JsString::from(bounds)))
                }),
            )
            .map_err(|error| format!("Cannot initialize signal validation: {error}"))?;
        context
            .register_global_builtin_callable(
                js_string!("__ribberRandom"),
                4,
                NativeFunction::from_fn_ptr(|_, args, context| {
                    let source = args
                        .first()
                        .ok_or_else(|| {
                            JsNativeError::typ().with_message("Random descriptor is required")
                        })?
                        .to_string(context)?
                        .to_std_string_escaped();
                    let generator: crate::random::Generator = serde_json::from_str(&source)
                        .map_err(|error| JsNativeError::typ().with_message(error.to_string()))?;
                    let min = args
                        .get(2)
                        .map_or(Ok(-1_000_000.0), |value| value.to_number(context))?;
                    let max = args
                        .get(3)
                        .map_or(Ok(1_000_000.0), |value| value.to_number(context))?;
                    generator
                        .validate(min, max, MAX_PATTERN)
                        .map_err(|error| JsNativeError::range().with_message(error))?;
                    if !args.get(1).is_some_and(JsValue::to_boolean) {
                        return Ok(JsValue::undefined());
                    }
                    let mut state = generator.seed;
                    let mut values = [0.0; MAX_PATTERN];
                    generator.sample(&mut state, &mut values);
                    let result = serde_json::to_string(&(&values[..generator.count], state))
                        .map_err(|error| JsNativeError::typ().with_message(error.to_string()))?;
                    Ok(JsValue::from(JsString::from(result)))
                }),
            )
            .map_err(|error| format!("Cannot initialize random generators: {error}"))?;
        crate::sampler::register(&mut context)?;
        crate::soundfont::register(&mut context)?;
        context
            .eval(Source::from_bytes(concat!(
                include_str!("bootstrap.js"),
                "\n",
                include_str!("analysis.js"),
                "\n",
                include_str!("console.js"),
                "\n",
                include_str!("callbacks.js"),
                "\n",
                include_str!("drums.js"),
                "\n",
                include_str!("sampler.js"),
                "\n",
                include_str!("soundfont.js"),
                "\n",
                include_str!("geometry.js"),
                "\n",
                include_str!("texture.js"),
                "\n",
                include_str!("lighting.js"),
                "\n",
                include_str!("video.js")
            )))
            .map_err(|error| format!("Cannot initialize JavaScript: {error}"))?;
        Ok(Self {
            context,
            base_dir: PathBuf::from("."),
        })
    }
    pub fn set_base_dir(&mut self, path: PathBuf) {
        crate::sampler::set_base_dir(&self.context, path.clone());
        crate::soundfont::set_base_dir(&self.context, path.clone());
        self.base_dir = path;
    }
    pub fn set_sample_rate(&mut self, sample_rate: u32) -> Result<(), String> {
        if !(8_000..=384_000).contains(&sample_rate) {
            return Err("Sample rate must be from 8000 to 384000 Hz".into());
        }
        self.context
            .eval(Source::from_bytes(&format!(
                "Clock.__sampleRate={sample_rate};"
            )))
            .map_err(|error| format!("Cannot synchronize JavaScript sample rate: {error}"))?;
        Ok(())
    }
    pub fn evaluate_raw(&mut self, source: &str) -> Result<(Vec<ScriptCommand>, bool), String> {
        crate::sampler::begin(&self.context);
        crate::soundfont::begin(&self.context);
        if source.len() > 64 * 1024 {
            return Err("Scripts must be at most 64 KiB".into());
        }
        self.context
            .eval(Source::from_bytes("__ribberBegin();"))
            .map_err(|error| format!("Cannot start JavaScript evaluation: {error}"))?;
        self.context
            .eval(Source::from_bytes(&signals::transform(source)?))
            .map_err(|error| format!("JavaScript: {error}"))?;
        self.collect()
    }
    fn collect(&mut self) -> Result<(Vec<ScriptCommand>, bool), String> {
        let json = self
            .context
            .eval(Source::from_bytes(
                "__ribberFlushScene();JSON.stringify(__ribberCommands)",
            ))
            .map_err(|error| format!("Cannot collect JavaScript commands: {error}"))?
            .as_string()
            .ok_or("Command serialization did not return a string")?
            .to_std_string_escaped();
        if json.len() > 2 * 1024 * 1024 {
            return Err("Native command payload exceeds 2 MiB".into());
        }
        let mut commands: Vec<ScriptCommand> = serde_json::from_str(&json)
            .map_err(|error| format!("Invalid native command: {error}"))?;
        for command in &mut commands {
            if let ScriptCommand::SampleSlot { path, data, .. } = command {
                *data = crate::sampler::prepared(&self.context, path);
            }
            if let ScriptCommand::Soundfont {
                spec: Some(spec),
                data,
                ..
            } = command
            {
                *data = crate::soundfont::prepared(&self.context, spec);
            }
        }
        crate::sampler::begin(&self.context);
        crate::soundfont::begin(&self.context);
        if commands.len() > MAX_COMMANDS {
            return Err(format!(
                "A script may emit at most {MAX_COMMANDS} commands per evaluation"
            ));
        }
        let has_onframe = self
            .context
            .eval(Source::from_bytes("typeof onframe==='function'"))
            .map_err(|error| format!("Cannot inspect frame callback: {error}"))?
            .as_boolean()
            .ok_or("Frame callback check did not return a boolean")?;
        Ok((commands, has_onframe))
    }
    pub fn frame(
        &mut self,
        time: f64,
        position: f64,
        bpm: f64,
        volume: f64,
        running: bool,
    ) -> Result<(Vec<ScriptCommand>, bool), String> {
        crate::sampler::begin(&self.context);
        let source = format!(
            "__ribberBegin();Clock.__time={time};Clock.__position={position};Clock.__bpm={bpm};Clock.__running={running};Out.__gain={volume};if(Clock.__running && Graphics.animate && typeof onframe==='function')onframe(Clock.__time);"
        );
        self.context
            .eval(Source::from_bytes(&source))
            .map_err(|error| format!("JavaScript onframe: {error}"))?;
        self.collect()
    }
    pub fn set_analysis_snapshot(
        &mut self,
        snapshot: Option<crate::analysis::Snapshot>,
    ) -> Result<(), String> {
        let snapshot = serde_json::to_string(&snapshot.unwrap_or_default())
            .map_err(|error| format!("Cannot serialize audio analysis: {error}"))?;
        self.context
            .eval(Source::from_bytes(&format!(
                "__ribberAnalysisSnapshot={snapshot};"
            )))
            .map_err(|error| format!("Cannot synchronize audio analysis: {error}"))?;
        Ok(())
    }
    pub fn sync_clock(
        &mut self,
        time: f64,
        position: f64,
        bpm: f64,
        volume: f64,
        running: bool,
    ) -> Result<(), String> {
        let source = format!(
            "Clock.__time={time};Clock.__position={position};Clock.__bpm={bpm};Clock.__running={running};Out.__gain={volume};"
        );
        self.context
            .eval(Source::from_bytes(&source))
            .map_err(|error| format!("Cannot synchronize JavaScript clock: {error}"))?;
        Ok(())
    }
    pub fn evaluate(&mut self, source: &str) -> Result<Program, String> {
        let (commands, has_onframe) = self.evaluate_raw(source)?;
        Program::from_commands(commands, &self.base_dir, has_onframe)
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn t15_kit_aliases_masks_and_steps_validate_before_consuming_resources() {
        let mut runtime = super::Runtime::new().unwrap();
        runtime.evaluate("var d=EDrums(),s=Synth();if(d.kick!==d.kd||d.snare!==d[1]||d.hat!==d.ch||d.openHat!==d.oh)\
            throw Error('unstable kit');d.play('kd');d.play(5);d.play('0');\
            if(Hex(1).gates.length!==16||Hex('1').gates.length!==4||Hex('ffffffffffffffff').gates.length!==64)\
            throw Error('mask width');var h=Hex('8');h.set('4');if(!h.gates[1]||h.gates[0])throw Error('mask set');").unwrap();
        runtime.evaluate("var e=Euclid(1,4),shared=Steps({kd:e,cp:e},d);shared.reverse();\
            if(e.gates[0]||!e.gates[3])throw Error('repeated shared transformation');shared.clear();").unwrap();
        for source in [
            "Hex(-1);",
            "Hex(1.5);",
            "Hex('zz');",
            "Hex('f'.repeat(17));",
            "Hex(1,0);",
            "Steps({kd:'z'},d);",
            "Steps({kd:'x'.repeat(65)},d);",
            "Steps({missing:'x'},d);",
            "Steps({kd:'x',0:'x'},d);",
            "Steps({0:[0]},s);",
            "Steps({},s);",
            "Steps({0:'x'},Sphere());",
            "d.play(6);",
        ] {
            assert!(runtime.evaluate(source).is_err(), "{source}");
        }
        runtime.evaluate("var count=__ribberSequences.length;try{Steps({kd:'x',cp:'z'},d);}catch(e){}\
            if(__ribberSequences.length!==count)throw Error('partial steps');\
            for(var i=0;i<8;i++)Synth();var slots=__ribberSynths.filter(v=>v!==null).length;\
            try{EDrums();}catch(e){}if(__ribberSynths.filter(v=>v!==null).length!==slots)throw Error('partial kit');").unwrap();
    }
    #[test]
    fn random_helpers_preserve_shapes_defaults_and_seeded_worker_state() {
        let mut runtime = Runtime::new().unwrap();
        let source = "Gibber.seed=42;console.log([rndf(),rndi(0,7,4),rndf(0,1,1),rndi(0,1,1),Rndi(0,7,4)(),Rndf()()]);";
        let first = runtime.evaluate(source).unwrap();
        let second = runtime.evaluate(source).unwrap();
        assert_eq!(first.logs, second.logs);
        let values: serde_json::Value = serde_json::from_str(&first.logs[0].1).unwrap();
        assert!(values[0].is_number() && values[5].is_number());
        assert_eq!(values[2].as_array().unwrap().len(), 1);
        assert_eq!(values[3].as_array().unwrap().len(), 1);
        let chord = values[4].as_array().unwrap();
        for (index, value) in chord.iter().enumerate() {
            assert!(!chord[..index].contains(value));
        }
        let first = runtime.evaluate("console.log(rndf());").unwrap();
        let second = runtime.evaluate("console.log(rndf());").unwrap();
        assert_ne!(first.logs, second.logs);
        let program = runtime
            .evaluate("console.log(rndi(0,0,4));console.log(Rndi(0,0,4,true)());")
            .unwrap();
        assert_eq!(program.logs[0].1, "[0,0,0,0]");
        assert_eq!(program.logs[1].1, "[0,0,0,0]");
    }

    #[test]
    fn random_sequences_distinguish_shuffle_immediate_values_and_native_generators() {
        let mut runtime = Runtime::new().unwrap();
        let program = runtime
            .evaluate(
                "Gibber.seed=4;var s=Synth[4]();var a=[0,0,7];a.rnd();console.log(a);\
             s.note.seq(Pattern([0,2,4]).shuffle(),1/4);\
             s.note.seq(rndi(0,7,4),1/4,1);\
             s.notef.seq([Rndf(220,880),330].rnd(),[1/8,1/16].rnd());\
             s.chord.seq(Rndi(0,10,4),Rndf(1/8,1/4));\
             var g=Rndf(0,1);s.note.seq(g,1/4,2);s.note.seq([g,g],1/4,3);",
            )
            .unwrap();
        assert_eq!(program.logs[0].1, "[0,0,7]");
        let patterns: Vec<_> = program
            .audio
            .iter()
            .filter_map(|command| match command {
                AudioCommand::Sequence { pattern, .. } => Some(pattern),
                _ => None,
            })
            .collect();
        assert!(!patterns[0].random.active());
        assert!(!patterns[1].random.active());
        assert!(patterns[2].random.active());
        let mut first = crate::random::State::new(&patterns[3].random);
        let mut repeated = crate::random::State::new(&patterns[4].random);
        for index in 0..8 {
            let (mut a, mut b) = ([0.0; 8], [0.0; 8]);
            first.sample(&patterns[3].random, 0, &mut a);
            repeated.sample(&patterns[4].random, index % 2, &mut b);
            assert_eq!(a, b);
        }
        assert!(program.audio.iter().any(|command| matches!(command,
            AudioCommand::ChordSequence{pattern,..} if pattern.random.active())));
    }

    #[test]
    fn random_requests_validate_uniqueness_target_bounds_counts_and_arguments() {
        let mut runtime = Runtime::new().unwrap();
        for source in ["rndi(0,1,3,false);", "Rndf(1,1,2,false);", "Rndi(0,1,3);"] {
            assert!(
                runtime
                    .evaluate(source)
                    .err()
                    .expect("Invalid uniqueness accepted")
                    .contains("unique"),
                "{source}"
            );
        }
        for source in [
            "rndf(2,1);",
            "rndf(NaN);",
            "rndi(.5,2);",
            "rndf(0,1,0);",
            "Rndi(0,7,65,true);",
            "rndf(0,1,2,'yes');",
            "[0,1].rnd(1);",
            "[].rnd();",
            "Gibber.seed=-1;",
            "Synth().note.seq(Rndi(0,7,2));",
            "Synth().gain.seq(Rndf(0,2));",
            "Synth().decay.seq(Rndf(1,11));",
            "Synth[2]().chord.seq(Rndi(0,7,3));",
            "Synth().note.seq(0,Rndf(0,1));",
            "var a=gen(cycle(2));a.p0.seq(Rndf(0,1000000));",
            "var b=Box().render();var a=gen(.5);b.size=a;a.p0.seq(Rndf(0,1));",
        ] {
            assert!(runtime.evaluate(source).is_err(), "{source}");
        }
        let program = runtime
            .evaluate(
                "var s=Synth();try{s.gain.seq(Rndf(0,2));}catch(error){console.log(error.message);}\
             console.log(s.gain[0]===undefined);",
            )
            .unwrap();
        assert!(program.logs[0].1.contains("exceeds"));
        assert_eq!(program.logs[1].1, "true");
    }
    use super::*;

    #[test]
    fn preset_catalogs_are_inspectable_and_static_accessors_create_fresh_objects() {
        let mut runtime = Runtime::new().unwrap();
        let program = runtime
            .evaluate(
                "console.log([Synth.list().includes('bleep'),FM.list().includes('gong'),\
             Object.isFrozen(FM.presets.perc.settings),Synth.presets['bleep.echo'].effects.length,\
             Monosynth.presets.easyfx.effects.length]);",
            )
            .unwrap();
        assert_eq!(program.logs.last().unwrap().1, "[true,true,true,1,2]");
        let program = runtime
            .evaluate(
                "var a=Reverb.space,b=Reverb.space;console.log(a!==b);a.dispose();b.dispose();",
            )
            .unwrap();
        assert_eq!(program.logs[0].1, "true");
        assert_eq!(
            program
                .audio
                .iter()
                .filter(|command| matches!(command, AudioCommand::Effect { .. }))
                .count(),
            2
        );
        assert!(
            runtime
                .evaluate("FM.presets.perc.settings.index=8;")
                .is_err()
        );
        assert!(runtime.evaluate("FM.presets={};").is_err());
        assert!(runtime.evaluate("FM.list=()=>[];").is_err());
        for source in [
            "FM('missing');",
            "Monosynth('missing');",
            "Kick('missing');",
            "Distortion('missing');",
            "FM({index:21});",
            "FM({cmRatio:0});",
            "FM({feedback:1});",
            "Synth({maxVoices:9});",
            "PolyFM({voices:2,maxVoices:2});",
            "FM[3]('perc',{maxVoices:4});",
            "Pluck({waveform:'saw'});",
            "Conga({waveform:'square'});",
            "Sine({waveform:'square'});",
            "FM().spread(1.01);",
            "FM().index=21;",
            "FM.list(1);",
            "PolyComplex();",
        ] {
            assert!(
                Runtime::new().unwrap().evaluate(source).is_err(),
                "{source}"
            );
        }
        let program = runtime
            .evaluate("PolySynth({maxVoices:4}).chord([0,2,3,5]);PolyFM();PolyMono();PolyConga();")
            .unwrap();
        assert!(
            program
                .audio
                .iter()
                .filter(
                    |command| matches!(command,AudioCommand::Create{config,..} if config.voices==4)
                )
                .count()
                == 4
        );
    }
    #[test]
    fn failing_preset_effect_preflight_does_not_consume_native_slots() {
        let mut runtime = Runtime::new().unwrap();
        runtime.evaluate("for(var i=0;i<8;i++)Delay();").unwrap();
        for source in [
            "Synth('bleep.echo');",
            "Monosynth('easyfx');",
            "Monosynth('pluckEcho');",
        ] {
            assert!(
                runtime
                    .evaluate(source)
                    .err()
                    .expect("preset must reject exhausted effects")
                    .contains("effect slots"),
                "{source}"
            );
        }
        runtime.evaluate("for(var i=0;i<16;i++)Synth();").unwrap();
        let mut runtime = Runtime::new().unwrap();
        assert!(
            runtime
                .evaluate("for(var i=0;i<61;i++)Clock.bpm=120;Synth('bleep.echo');")
                .is_err()
        );
        runtime
            .evaluate("for(var i=0;i<16;i++)Synth();for(var i=0;i<8;i++)Delay();")
            .unwrap();
    }
    #[test]
    fn unsupported_assignments_and_extra_arguments_are_explicit_errors() {
        for source in [
            "Synth().filterMult=17;",
            "Synth().shape='invalid';",
            "Synth().unknown=1;",
            "Synth().filterModel=5;",
            "Synth().filterMode=4;",
            "Synth().waveform='invalid';",
            "Reverb().roomSize=1.01;",
            "Delay().cutoff=100;",
            "Graphics.animate=1;",
            "Theory.tuning='unsupported';",
            "Sphere().position.w=1;",
            "Synth().note=()=>{};",
            "Synth().note.unknown=1;",
            "Synth().note.seq=()=>{};",
            "Synth().gain.unknown=1;",
            "Synth().gain.seq=()=>{};",
            "Kick().trigger.unknown=1;",
            "Object.defineProperty(Synth(),'gain',{value:.5});",
            "var s=Synth();s.note.seq(0,1/4);s.note[0].number=2;",
            "Synth().note(0,1,1/4,0);",
            "Synth().connect(Out,1,0);",
            "Synth().dispose(1);",
            "Synth({},{});",
            "Synth('sine',null);",
            "Synth[2]({},{});",
            "Synth[2]('sine',false);",
            "Delay({},1);",
            "Drums().tidal('kd',1,2);",
            "Gibber.clear(1);",
            "Sphere().render(4);",
            "cycle(1,2);",
            "sine(1,7,0,1);",
            "Pattern([0]).rotate(1,2);",
            "Synth().gain.seq.stop(1);",
            "Gibber.compatibility='invalid';",
        ] {
            assert!(
                Runtime::new().unwrap().evaluate(source).is_err(),
                "{source}"
            );
        }
        let mut runtime = Runtime::new().unwrap();
        for source in [
            "Synth({unknown:1});",
            "Synth({gain:Infinity});",
            "Reverb({time:1});",
            "Synth({waveform:'invalid'});",
            "Synth({Q:.5,q:.5});",
            "Synth({filterModel:5});",
            "Synth({octave:.5});",
            "Kick({frequency:440});",
            "Synth('rhodes',{waveform:'saw'});",
        ] {
            assert!(runtime.evaluate(source).is_err(), "{source}");
        }
        runtime.evaluate("for(var i=0;i<16;i++)Synth();").unwrap();
        runtime.evaluate("for(var i=0;i<8;i++)Delay();").unwrap();
    }
    #[test]
    fn expanded_synthesis_controls_validate_types_bounds_and_sustain_aliases() {
        let program = Runtime::new()
            .unwrap()
            .evaluate(
                "var s=Synth({sustain:.3});console.log(Number(s.sustain));s.useADSR=true;\
             s.sustain=ms(50);console.log([Number(s.sustain),Number(s.sustainLevel)]);\
             s.filterModel=0;s.cutoff=.2;console.log([s.filter,s.filterModel]);\
             s.filter=true;console.log([s.filter,s.filterModel]);\
             var u=Synth({useADSR:true,sustain:1/8,sustainLevel:.5});\
             console.log([Number(u.sustain),Number(u.sustainLevel)]);",
            )
            .unwrap();
        assert_eq!(
            program
                .logs
                .iter()
                .map(|log| log.1.as_str())
                .collect::<Vec<_>>(),
            ["0.3", "[0.05,0.3]", "[false,0]", "[true,3]", "[0.25,0.5]"]
        );
        for source in [
            "Synth({pulsewidth:0});",
            "Synth().pulsewidth=1;",
            "Synth({antialias:1});",
            "Monosynth({detune2:-1});",
            "Monosynth().detune3=4.1;",
            "Synth({detune2:.1});",
            "FM().feedback=1;",
            "FM({cmRatio:0});",
            "Pluck().blend=1.1;",
            "Synth({useADSR:1});",
            "Synth({shape:'logarithmic'});",
            "Synth().sustainTime=-1;",
            "Synth({sustain:.2,sustainLevel:.5});",
            "Synth({useADSR:true,sustain:.2,sustainTime:.3});",
            "Synth().loudness=17;",
            "Synth().loudnessV=17;",
            "Synth().filterMult=-1;",
            "Synth().filterModel=4.5;",
            "Synth({filterModel:0,filter:true});",
        ] {
            assert!(
                Runtime::new().unwrap().evaluate(source).is_err(),
                "{source}"
            );
        }
    }
    #[test]
    fn pitch_entry_methods_and_tuning_settings_validate_inputs_and_preserve_handles() {
        for source in [
            "Theory.tuning='unknown';",
            "Theory.mode=1;",
            "Theory.degree='IIo';",
            "Theory.degree='+++I';",
            "Synth().notef(0);",
            "Synth().notef(10001);",
            "Synth().notef(440,1,1/4,0);",
            "Synth().notec(Infinity);",
            "Synth().notec(29);",
            "Synth().notec.seq([0,.5],1/4,8);",
            "Kick().notef(100);",
            "Synth().notef.seq([100,_,-1],1/4);",
            "__ribberCommands.push({op:'sequence',id:0,values:[.5],durations:[.25]});",
            "__ribberCommands.push({op:'sequence',id:0,values:[100],durations:[.25],target:{kind:'notef',id:1}});",
        ] {
            assert!(
                Runtime::new().unwrap().evaluate(source).is_err(),
                "{source}"
            );
        }
        let mut runtime = Runtime::new().unwrap();
        let program = runtime
            .evaluate(
                "Theory.tuning='slendro';Theory.mode=null;var s=Synth();\
                 console.log([Theory.tuning,Theory.mode,s.notec.seq([0,.5,1],1/8)===s]);\
                 s.notef.seq([100,200],1/8);s.notef[0].stop();s.stop();s.notec[0].start(ms(20));",
            )
            .unwrap();
        assert_eq!(program.logs[0].1, "[\"slendro\",null,true]");
        assert!(program.audio.iter().any(|command| matches!(
            command,
            AudioCommand::SequenceControl {
                target: SequenceTarget::Notef { id: 0 },
                ..
            }
        )));
    }
    #[test]
    fn compatibility_is_explicit_and_captured_by_each_instrument() {
        let mut runtime = Runtime::new().unwrap();
        let program = runtime
            .evaluate(
                "var native=Synth();Gibber.compatibility='upstream';var upstream=Synth({pan:.25});\
             console.log([Number(native.pan),Number(upstream.pan)]);\
             Gibber.compatibility='native';upstream.note(32);upstream.saturation=150;",
            )
            .unwrap();
        assert_eq!(program.logs[0].1, "[0,0.25]");
        assert!(
            program.audio.iter().any(
                |command| matches!(command,AudioCommand::Create{config,..} if config.pan== -0.5)
            )
        );
        assert!(runtime.evaluate("native.note(32);").is_err());
        assert!(
            runtime
                .evaluate("native.pan=.5;native.saturation=150;")
                .is_err()
        );
        let ownership = runtime
            .evaluate("console.log(upstream.gain.seq(.5,1/4)===upstream);")
            .unwrap();
        assert_eq!(ownership.logs[0].1, "true");
        for source in [
            "Gibber.compatibility='upstream';Synth().note(129);",
            "Gibber.compatibility='upstream';Kick().trigger(17);",
            "Gibber.compatibility='upstream';Synth().saturation=1001;",
            "Gibber.compatibility='upstream';Synth({pan:-.1});",
            "Gibber.compatibility='upstream';Synth({sustain:121});",
        ] {
            assert!(
                Runtime::new().unwrap().evaluate(source).is_err(),
                "{source}"
            );
        }
        let program=Runtime::new().unwrap().evaluate(
            "Gibber.compatibility='upstream';var s=Synth({voices:4,saturation:150,sustainLevel:.5});\
             s.chord.seq(()=>[32,64,96,128],1/4);s.note.tidal('32 -32');Kick().trigger.seq(gen(2),1/8);").unwrap();
        assert!(!program.audio.is_empty());
        for source in [
            "__ribberCommands.push({op:'note',id:0,value:32});",
            "__ribberCommands.push({op:'trigger',id:0,value:2});",
            "__ribberCommands.push({op:'synthsetting',id:0,setting:{parameter:'filtermode',value:4}});",
        ] {
            assert!(
                Runtime::new().unwrap().evaluate(source).is_err(),
                "{source}"
            );
        }
    }
    #[test]
    fn time_conversions_use_quarter_notes_whole_notes_and_the_native_sample_rate() {
        for rate in [8_000, 48_000, 96_000] {
            let mut runtime = Runtime::new().unwrap();
            runtime.set_sample_rate(rate).unwrap();
            let program = runtime
                .evaluate(
                    "Clock.bpm=120;console.log([btos(2),Clock.btos(2),btof(4),stob(btos(2)),\
                 time(1/4),time(ms(500)),time(samples(Clock.sampleRate)),mstos(500),\
                 btoms(2),Clock.toSamples(1/4),Clock.sampleRate]);",
                )
                .unwrap();
            let values: Vec<f64> = serde_json::from_str(&program.logs[0].1).unwrap();
            let rate = f64::from(rate);
            assert_eq!(
                values,
                [
                    rate,
                    rate,
                    0.5,
                    0.5,
                    rate / 2.0,
                    rate / 2.0,
                    rate,
                    rate / 2.0,
                    1000.0,
                    rate / 2.0,
                    rate
                ]
            );
            let program = runtime
                .evaluate("Clock.bpm=60;console.log([btos(1),btof(4),time(1/4),btoms(1)]);")
                .unwrap();
            let values: Vec<f64> = serde_json::from_str(&program.logs[0].1).unwrap();
            assert_eq!(values, [rate, 0.25, rate, 1000.0]);
        }
        for source in [
            "btos(-1);",
            "btof(0);",
            "beats(null);",
            "Clock.mstos(Infinity);",
            "samples(NaN);",
            "time({type:'seconds',value:1});",
            "Delay({time:3});",
            "Synth({decay:ms(121000)});",
            "Synth().gain.fade(0,1,0);",
            "Synth().gain.fade(0,1,1,2);",
            "Synth().gain=gen(cycle(btof(Math.random())));",
        ] {
            assert!(
                Runtime::new().unwrap().evaluate(source).is_err(),
                "{source}"
            );
        }
    }

    #[test]
    fn t10_effect_controls_and_fade_endpoints_are_validated_before_commit() {
        let program = Runtime::new()
            .unwrap()
            .evaluate(
                "Gibber.compatibility='upstream';var s=Synth({gain:.4});s.gain.fade();\
             console.log(Number(s.gain));s.gain.fade(null,.2,1);s.gain.fade(0,null,1);\
             var b=BitCrusher({sampleRate:.25,bitDepth:.5});b.sampleRate.seq([.25,.5],1/2);\
             b.bitDepth.seq([.25,.5],1/2);b.mix.fade(null,.75,1);\
             var d=Delay({wetdry:.3});d.wetdry=.5;\
             var r=Reverb({roomSize:.985,damping:.5,dry:1,wet1:.5,wet2:.1});\
             r.roomSize.seq([.5,.8],1);r.damping=gen(.5);r.dry.fade(null,0,1);\
             var x=Distortion();x.drive.seq([2,4],1);x.pregain=10;x.postgain.fade(null,.2,1);",
            )
            .unwrap();
        assert_eq!(program.logs[0].1, "1");
        assert!(program.audio.iter().any(|command| matches!(
            command,
            AudioCommand::Param {
                parameter: Parameter::Gain,
                control: Control::Fade {
                    from: 0.0,
                    to: 1.0,
                    seconds: 8.0
                },
                ..
            }
        )));
        for (from, to) in [(1.0, 0.2), (0.0, 0.2)] {
            assert!(program.audio.iter().any(|command| matches!(command,
                AudioCommand::Param { parameter: Parameter::Gain,
                    control: Control::Fade { from: start, to: end, .. }, .. }
                    if *start == from && *end == to
            )));
        }
        for source in [
            "BitCrusher({},1);",
            "BitCrusher({sampleRate:1.01});",
            "BitCrusher({bitDepth:0});",
            "BitCrusher({sampleRate:NaN});",
            "BitCrusher({inputGain:2});",
            "BitCrusher().bitDepth.seq([.5,0],1);",
            "Delay({mix:.5,wetdry:.5});",
            "Reverb({roomSize:.5,feedback:.5});",
            "Reverb({roomSize:null});",
            "Reverb({dry:null});",
            "Reverb().damping=2;",
            "Distortion().pregain=-1;",
            "Distortion().postgain.seq([1,11],1);",
            "var s=Synth();s.dispose();s.gain.fade(0,1,1);",
            "var b=BitCrusher();b.dispose();b.bitDepth.fade(.5,1,1);",
        ] {
            assert!(
                Runtime::new().unwrap().evaluate(source).is_err(),
                "{source}"
            );
        }
    }

    #[test]
    fn frame_callbacks_use_transport_seconds_and_do_not_run_while_paused() {
        let mut runtime = Runtime::new().unwrap();
        runtime.set_sample_rate(96_000).unwrap();
        runtime
            .evaluate("onframe=t=>console.log([t,Clock.time,Clock.position,Clock.bpm,btos(1)]);")
            .unwrap();
        for (time, position, bpm) in [(0.5, 0.25, 120.0), (0.75, 0.5, 240.0)] {
            let (commands, has_onframe) = runtime.frame(time, position, bpm, 0.8, true).unwrap();
            let program = Program::from_commands(commands, Path::new("."), has_onframe).unwrap();
            let values: Vec<f64> = serde_json::from_str(&program.logs[0].1).unwrap();
            assert_eq!(values, [time, time, position, bpm, 96_000.0 * 60.0 / bpm]);
            let (commands, has_onframe) = runtime.frame(time, position, bpm, 0.8, false).unwrap();
            assert!(commands.is_empty());
            assert!(has_onframe);
        }
    }

    #[test]
    fn demo_produces_native_audio_and_graphics_commands() {
        let program = Runtime::new()
            .unwrap()
            .evaluate(include_str!("../examples/demo.js"))
            .unwrap();
        assert_eq!(program.audio.len(), 6);
        assert!(matches!(program.audio[1], AudioCommand::Tempo(110.0)));
        let scene = program.scene.unwrap();
        assert!(scene.visible);
        assert_eq!(scene.radius, 0.9);
    }
    #[test]
    fn live_objects_persist_and_disposed_synth_slots_are_reclaimed() {
        let mut runtime = Runtime::new().unwrap();
        runtime
            .evaluate("var s=Synth();var sphere=Sphere().render();")
            .unwrap();
        let program = runtime
            .evaluate("s.note.seq([-1,null,7],[1/4,1/8]);sphere.translate(1,0,0);")
            .unwrap();
        assert!(matches!(
            program.audio[0],
            AudioCommand::Sequence { id: 0, .. }
        ));
        assert_eq!(program.scene.unwrap().position, [1.0, 0.0, 0.0]);
        runtime.evaluate("s.dispose();").unwrap();
        for _ in 0..40 {
            runtime.evaluate("var n=Synth();n.dispose();").unwrap();
        }
        assert!(runtime.evaluate("s.note(0);").is_err());
    }

    #[test]
    fn instrument_disposal_reclaims_owned_effects_but_keeps_shared_effects_live() {
        let mut runtime = Runtime::new().unwrap();
        for _ in 0..20 {
            runtime
                .evaluate("var p=Synth('rhodes');p.dispose();")
                .unwrap();
        }
        runtime.evaluate(
            "var a=Synth(),b=Synth(),fx=Distortion();a.fx.add(fx);b.fx.add(fx);a.dispose();fx.mix=.5;"
        ).unwrap();
        runtime.evaluate("b.dispose();").unwrap();
        assert!(runtime.evaluate("fx.mix=.5;").is_err());
        for _ in 0..10 {
            runtime
                .evaluate("var d=Drums();d.fx.add(Distortion());d.dispose();")
                .unwrap();
        }
    }
    #[test]
    fn variadic_effect_chains_return_their_owners_and_reject_invalid_plans_atomically() {
        let mut runtime = Runtime::new().unwrap();
        let program = runtime
            .evaluate(
                "var s=Synth(),d=Drums(),bus=Bus2();console.log([\
             s.fx.add(Delay(),Reverb())===s,d.fx.add(Filter())===d,\
             bus.fx.add(Distortion())===bus]);",
            )
            .unwrap();
        assert_eq!(program.logs[0].1, "[true,true,true]");
        let mut runtime = Runtime::new().unwrap();
        runtime
            .evaluate("var s=Synth(),a=Delay(),b=Reverb(),c=Filter();s.fx.add(a);b.connect(a);")
            .unwrap();
        for source in [
            "s.fx.add();",
            "s.fx.add(c,null);",
            "s.fx.add(c,c);",
            "s.fx.add(c,b);",
            "s.fx.add(Bus2());",
            "s.connect(Synth());",
        ] {
            assert!(runtime.evaluate(source).is_err(), "{source}");
            assert_eq!(
                runtime
                    .evaluate(
                        "console.log([s.fx.length,s.fx[0]===a,a.__routes[0].destination===Out]);"
                    )
                    .unwrap()
                    .logs[0]
                    .1,
                "[1,true,true]"
            );
        }
        runtime
            .evaluate("a.dispose();s.fx.add(c).note(0);")
            .unwrap();
        assert_eq!(
            runtime.evaluate("console.log(s.fx.length);").unwrap().logs[0].1,
            "1"
        );
        let mut runtime = Runtime::new().unwrap();
        runtime
            .evaluate("var s=Synth(),b=Synth(),a=Delay(),c=Filter();s.fx.add(a);b.connect(a);")
            .unwrap();
        assert!(runtime.evaluate("s.fx.add(c);").is_err());
        assert_eq!(
            runtime
                .evaluate("console.log(a.__routes[0].destination===Out);")
                .unwrap()
                .logs[0]
                .1,
            "true"
        );
        let mut runtime = Runtime::new().unwrap();
        runtime.evaluate("var s=Synth(),a=Delay();").unwrap();
        assert!(
            runtime
                .evaluate("for(var i=0;i<63;i++)Clock.bpm=120;s.fx.add(a);")
                .is_err()
        );
        assert_eq!(
            runtime.evaluate("console.log(s.fx.length);").unwrap().logs[0].1,
            "0"
        );
        let mut runtime = Runtime::new().unwrap();
        runtime.evaluate("var fx=Delay(),owners=[];for(var i=0;i<16;i++){var s=Synth();owners.push(s);s.fx.add(fx);}").unwrap();
        assert!(
            runtime
                .evaluate("for(var i=0;i<32;i++)Clock.bpm=120;fx.dispose();")
                .is_err()
        );
        assert_eq!(
            runtime
                .evaluate("console.log(fx.__alive() && owners.every(s=>s.fx.length===1));")
                .unwrap()
                .logs[0]
                .1,
            "true"
        );
        runtime.evaluate("fx.dispose();").unwrap();
    }
    #[test]
    fn bus_presets_input_routing_and_shared_effect_cleanup_preserve_live_sources() {
        for preset in [
            "spaceverb",
            "echoverb.1/3",
            "echoverb.1/6",
            "delay.1/3",
            "delay.1/6",
            "delay.1/3.fb",
            "delay.1/6.fb",
            "delay.1/5",
            "delay.1/8",
            "delay.1/9",
        ] {
            let mut runtime = Runtime::new().unwrap();
            for _ in 0..10 {
                runtime
                    .evaluate(&format!("var bus=Bus2('{preset}');bus.dispose();"))
                    .unwrap();
            }
        }
        let mut runtime = Runtime::new().unwrap();
        runtime
            .evaluate(
                "var a=Synth(),b=Synth(),second=Delay(),first=Filter();\
             a.fx.add(first,second);b.fx.add(first,second);a.dispose();\
             first.mix=.5;second.mix=.5;b.note(0);",
            )
            .unwrap();
        runtime.evaluate("b.dispose();").unwrap();
        assert!(runtime.evaluate("first.mix=.5;").is_err());
        assert!(runtime.evaluate("second.mix=.5;").is_err());
        runtime
            .evaluate(
                "var a=Synth(),b=Synth(),fx=Distortion();a.fx.add(fx);b.connect(fx);\
             a.dispose();fx.mix=.5;b.note(0);",
            )
            .unwrap();
        runtime.evaluate("b.dispose();").unwrap();
        assert!(runtime.evaluate("fx.mix=.5;").is_err());
        for constructor in ["Drums", "EDrums"] {
            let mut runtime = Runtime::new().unwrap();
            runtime.evaluate(&format!("var s=Synth();var effect=Reverb({{input:s}});var kit={constructor}();var bus=Bus2({{inputs:[effect,kit]}});")).unwrap();
            let program = runtime
                .evaluate(
                    "bus.fx.add(Delay(),Filter());kit.disconnect().connect(bus);bus.dispose();",
                )
                .unwrap();
            assert!(
                program
                    .audio
                    .iter()
                    .filter(|command| matches!(command, AudioCommand::EffectStop { .. }))
                    .count()
                    >= 3
            );
        }
    }
    #[test]
    fn buses_reject_unknown_presets_invalid_inputs_and_cycles() {
        for source in [
            "Bus2('missing');",
            "Delay({kind:'bus'});",
            "Bus2('echoverb.1/3.fb');",
            "Bus2('delay.1/5.fb');",
            "Bus2({gain:2});",
            "Bus2({pan:2});",
            "Bus2({unknown:1});",
            "Bus2({},{});",
            "Bus2({inputs:1});",
            "Reverb({input:{}});",
            "Reverb({input:Out});",
            "Reverb({inputs:[Synth()]});",
            "Bus2({input:Synth(),inputs:[]});",
            "var s=Synth();s.dispose();Reverb({input:s});",
            "var a=Bus2(),b=Bus2();a.connect(b);b.connect(a);",
            "var a=Bus2().fx.add(Delay());a.connect(a);",
        ] {
            assert!(
                Runtime::new().unwrap().evaluate(source).is_err(),
                "{source}"
            );
        }
        let mut runtime = Runtime::new().unwrap();
        runtime
            .evaluate(
                "var s=Synth();var b=Bus2('delay.1/3');s.connect(b);var seq=b.gain.seq(.5,1/4);",
            )
            .unwrap();
        runtime.evaluate("Gibber.clear();").unwrap();
        assert!(runtime.evaluate("b.connect();").is_err());
        assert!(runtime.evaluate("b.gain[0].start();").is_err());
        let mut runtime = Runtime::new().unwrap();
        runtime
            .evaluate("for(var index=0;index<7;index++)Bus2();")
            .unwrap();
        assert!(runtime.evaluate("Bus2('spaceverb');").is_err());
        runtime.evaluate("Bus2();").unwrap();
    }
    #[test]
    fn generated_sequences_reject_unsafe_callbacks_without_changing_regular_functions() {
        let mut runtime = Runtime::new().unwrap();
        let program=runtime.evaluate("var a=()=>3,b=function(){return 4;};function c(){return 5;}console.log([a(),b(),c()]);").unwrap();
        assert_eq!(program.logs[0].1, "[3,4,5]");
        runtime
            .evaluate("var count=0;var stateful=()=>++count;")
            .unwrap();
        assert!(runtime.evaluate("Synth().note.seq(stateful,1/4);").is_err());
        assert_eq!(
            runtime.evaluate("console.log(count);").unwrap().logs[0].1,
            "0"
        );
        for source in [
            "Synth().note.seq(gen(100),1/4);",
            "Synth().gain.seq(gen(2),1/4);",
            "Hat().trigger.seq(gen(-1),1/4);",
            "Synth({voices:2}).chord.seq(()=>[40,0],1/4);",
            "Synth().note.seq(x=>x,1/4);",
            "Synth({voices:8}).chord.seq(()=>[cycle(1)*2,cycle(2)*2,cycle(3)*2,cycle(4)*2,cycle(5)*2,cycle(6)*2,cycle(7)*2,cycle(8)*2],1/4);",
            "Sampler([]);",
        ] {
            assert!(
                Runtime::new().unwrap().evaluate(source).is_err(),
                "{source}"
            );
        }
    }
    #[test]
    fn sequence_handles_validate_arguments_and_survive_owner_stop() {
        let mut runtime = Runtime::new().unwrap();
        runtime.evaluate("var s=Synth();s.note.seq(0,1/4);s.note.seq(7,1/8,1);s.stop();s.note(2);s.note[1].start();").unwrap();
        runtime.evaluate("s.gain.seq(.1,1/4,0);s.gain.seq(.2,1/4,1);var cleared=s.gain[0];s.gain[0].clear();s.gain[1].stop().start();").unwrap();
        assert!(runtime.evaluate("cleared.start();").is_err());
        for script in [
            "Synth().note.seq(0,1/4,-1);",
            "Synth().note.seq(0,1/4,8);",
            "Synth().note.seq(0,1/4,.5);",
            "Synth().note.seq(0,1/4,0,-1);",
            "Synth().note.seq(0,1/4,0,1,2);",
            "var s=Synth();s.note.seq(0);s.note[0].stop(1);",
            "var s=Synth();s.note.seq(0);s.note[0].stop();s.note[0].start(-1);",
            "var s=Synth();for(var n=0;n<9;n++)s.note.seq(0,1/4,n);",
        ] {
            assert!(
                Runtime::new().unwrap().evaluate(script).is_err(),
                "{script}"
            );
        }
        runtime.evaluate("Gibber.clear();").unwrap();
        assert!(runtime.evaluate("s.note[1].start();").is_err());
    }
    #[test]
    fn invalid_scripts_never_return_partial_native_commands() {
        for script in [
            "Clock.bpm=120;Synth().note.seq([],1/4);",
            "Synth().note.seq([0],0);",
            "Synth().note.seq([0.5],1/4);",
            "Synth().note.seq([29],1/4);",
            "Synth({gain:NaN});",
            "Sphere(Infinity).render();",
            "Clock.bpm=0;",
            "throw new Error('broken');",
            "var = ;",
            "__ribberCommands.push({op:'note',id:100,value:0});",
            "__ribberCommands.push({op:'sequence',id:0,values:[0],durations:[0]});",
            "Synth({voices:9});",
            "var a=Delay();a.connect(a);",
            "Synth().gain=lfo(1,1,0);",
        ] {
            assert!(
                Runtime::new().unwrap().evaluate(script).is_err(),
                "{script}"
            );
        }
    }
    #[test]
    fn execution_and_command_counts_are_bounded() {
        let mut runtime = Runtime::new().unwrap();
        assert!(runtime.evaluate("while(true){}").is_err());
        assert!(runtime.evaluate("Clock.bpm=140;").is_ok());
        assert!(
            runtime
                .evaluate("for(var i=0;i<65;i++)Clock.bpm=120;")
                .is_err()
        );
        assert!(
            Runtime::new()
                .unwrap()
                .evaluate("for(var i=0;i<17;i++)Synth();")
                .is_err()
        );
    }
    #[test]
    fn clear_retires_handles_and_keeps_graphics_command_order() {
        let mut runtime = Runtime::new().unwrap();
        let cleared = runtime
            .evaluate("var s=Synth();Sphere().render();Gibber.clear();")
            .unwrap();
        assert!(!cleared.scene.unwrap().visible);
        assert!(runtime.evaluate("s.note(0);").is_err());
        let rendered = runtime
            .evaluate("Gibber.clear();Sphere().render();")
            .unwrap();
        assert!(rendered.scene.unwrap().visible);
    }
    #[test]
    fn t21_invalid_tidal_controls_preserve_existing_sequence_handles() {
        assert!(
            RawControl::Tidal {
                source: "-2.3333333333333335".into(),
                duration: 1.0,
                seed: 0,
                musical_time: false,
                scale: 0.3,
                bias: 0.7
            }
            .compile(0.0, 0.0)
            .is_err()
        );
        Runtime::new().unwrap().evaluate(
            "var s=Synth();s.pan.tidal('0 .5');var old=s.pan[0];\
             for(var duration of ['1',0,Infinity,NaN]){\
               var rejected=false;try{s.pan.tidal('0',duration);}catch(e){rejected=true;}\
               if(!rejected||s.pan[0]!==old||!old.isRunning)throw Error('invalid duration changed a handle');\
             }\
             var h=Hat();h.trigger.tidal('.5 .25');var previous=h.trigger[0];\
             var rejected=false;try{h.trigger.tidal('2');}catch(e){rejected=true;}\
             if(!rejected||h.trigger[0]!==previous||!previous.isRunning)throw Error('invalid trigger changed a handle');"
        ).unwrap();
        let error = Runtime::new()
            .unwrap()
            .evaluate("Synth().cutoff.tidal('.45 .95 .325 1.5');")
            .err()
            .unwrap();
        assert!(error.contains("Tidal value 1.5 exceeds [0, 1]"));
    }

    #[test]
    fn patterns_euclid_tidal_presets_and_console_are_available() {
        let program=Runtime::new().unwrap().evaluate("Theory.root='F#3';Theory.mode='dorian';var s=Synth[4]('bassPad');s.note.seq(Pattern([0,2,4]).reverse().rotate(1),Euclid(3,8));console.log('ready',Theory.root);s.note.tidal('0 [2 4] ~ <7 9>');").unwrap();
        assert_eq!(program.logs[0].1, "ready F#3");
        let AudioCommand::Sequence { pattern, .. } = &program.audio[3] else {
            panic!("missing sequence");
        };
        assert_eq!(&pattern.notes[..3], &[Some(0.0), Some(4.0), Some(2.0)]);
        assert_eq!(pattern.gates[..8].iter().filter(|gate| **gate).count(), 3);
    }
    #[test]
    fn t13_arrays_euclid_and_sequence_handles_preserve_identity_and_storage() {
        let mut runtime = Runtime::new().unwrap();
        let program=runtime.evaluate("var s=Synth(),notes=[0,1,4,5],timings=Euclid(3,8);\
            s.note.seq(notes,timings);\
            console.log(JSON.stringify([notes===s.note[0].values,timings===s.note[0].timings,notes.values===notes]));\
            notes.range(3,1).rotate(1).transpose(1).scale(2).reverse().store();\
            notes.set([8,9]).switch(1);console.log(JSON.stringify(notes));\
            notes.reset();console.log(JSON.stringify(notes));\
            notes.rotate.seq(1,1,1);notes.rotate[1].stop().start().clear();").unwrap();
        assert_eq!(
            program
                .logs
                .iter()
                .map(|log| log.1.as_str())
                .collect::<Vec<_>>(),
            ["[true,true,true]", "[10,4,2,12]", "[0,1,4,5]"]
        );
        let program = runtime
            .evaluate(
                "var old=s.note[0];old.clear();s.note.seq(notes,timings);\
            console.log(JSON.stringify([old.isRunning,notes===s.note[0].values]));\
            notes.store.seq(1,1);notes.switch.seq(1,1);",
            )
            .unwrap();
        assert_eq!(program.logs[0].1, "[false,true]");
    }
    #[test]
    fn t13_live_edits_reject_invalid_ranges_values_storage_and_new_generators() {
        for edit in [
            "notes.range(-1,1)",
            "notes.scale(100)",
            "notes.switch(7)",
            "notes.set([])",
            "s.note[0].timings.set([null])",
            "notes.set([Rndi(0,7)])",
        ] {
            let mut runtime = Runtime::new().unwrap();
            runtime
                .evaluate("var s=Synth(),notes=[0,1];s.note.seq(notes,1/8);")
                .unwrap();
            assert!(runtime.evaluate(edit).is_err(), "{edit}");
            assert_eq!(
                runtime
                    .evaluate("console.log(JSON.stringify(notes));")
                    .unwrap()
                    .logs[0]
                    .1,
                "[0,1]"
            );
        }
    }
    #[test]
    fn frame_callbacks_are_evaluated_with_native_clock_time() {
        let mut runtime = Runtime::new().unwrap();
        runtime
            .evaluate("var s=Sphere().render();onframe=t=>s.translate(Math.sin(t),0,0);")
            .unwrap();
        let (commands, has_onframe) = runtime
            .frame(std::f64::consts::FRAC_PI_2, 1.0, 120.0, 0.8, true)
            .unwrap();
        assert!(has_onframe);
        let program = Program::from_commands(commands, Path::new("."), has_onframe).unwrap();
        assert!((program.scene.unwrap().position[0] - 1.0).abs() < 1e-6);
    }
}
