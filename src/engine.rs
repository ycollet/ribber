use std::{
    f64::consts::{FRAC_PI_4, TAU},
    sync::Arc,
};

use serde::{Deserialize, Serialize};

use crate::{
    music::{PitchKind, Scale, Tuning},
    sequencing::{
        MAX_SEQUENCES, Schedule, SequenceAction, SequenceClock, SequenceTarget, ValueSequence,
        quantized,
    },
    signals::{Signal, SignalState},
};

pub const MAX_SYNTHS: usize = 16;
pub const MAX_VOICES: usize = 8;
pub const MAX_EFFECTS: usize = 8;
pub const MAX_PATTERN: usize = 64;
pub const MAX_COMMANDS: usize = 64;

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Compatibility {
    #[default]
    Native,
    Upstream,
}

impl Compatibility {
    pub fn degree_limit(self) -> f64 {
        match self {
            Self::Native => 28.0,
            Self::Upstream => 128.0,
        }
    }
    pub fn trigger_limit(self) -> f64 {
        match self {
            Self::Native => 1.0,
            Self::Upstream => 16.0,
        }
    }
    pub fn saturation_limit(self) -> f64 {
        match self {
            Self::Native => 100.0,
            Self::Upstream => 1000.0,
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(tag = "parameter", content = "value", rename_all = "lowercase")]
pub enum SynthSetting {
    Waveform(Waveform),
    Octave(i8),
    Filter(bool),
    FilterMode(u8),
    Spread(f64),
    FilterModel(u8),
    Antialias(bool),
    UseAdsr(bool),
    Shape(EnvelopeShape),
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum EnvelopeShape {
    #[default]
    Linear,
    Exponential,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Waveform {
    #[default]
    Sine,
    Saw,
    Square,
    Triangle,
    Pwm,
}

impl Waveform {
    pub fn modulation(self, phase: f64) -> f64 {
        match self {
            Self::Sine => (phase * TAU).sin(),
            Self::Saw => 2.0 * phase.fract() - 1.0,
            Self::Square | Self::Pwm => {
                if phase.fract() < 0.5 {
                    1.0
                } else {
                    -1.0
                }
            }
            Self::Triangle => 1.0 - 4.0 * (phase.fract() - 0.5).abs(),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Instrument {
    #[default]
    Synth,
    Mono,
    Sine,
    Fm,
    Pluck,
    Conga,
    Rhodes,
    Kick,
    Snare,
    Hat,
    Clap,
    Clave,
    Cowbell,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct SynthConfig {
    pub custom_signal: Option<usize>,
    pub pulsewidth: f64,
    pub antialias: bool,
    pub detune2: f64,
    pub detune3: f64,
    pub blend: f64,
    pub sustain_time: f64,
    pub use_adsr: bool,
    pub shape: EnvelopeShape,
    pub filter_model: u8,
    pub filter_mult: f64,
    pub loudness: f64,
    pub cm_ratio: f64,
    pub index: f64,
    pub feedback: f64,
    pub spread: f64,
    pub compatibility: Compatibility,
    pub octave: i8,
    pub filter_mode: u8,
    pub filter_locked: bool,
    pub frequency: Option<f64>,
    pub waveform: Waveform,
    pub instrument: Instrument,
    pub gain: f64,
    pub pan: f64,
    pub attack: f64,
    pub decay: f64,
    pub sustain: f64,
    pub release: f64,
    pub hold: f64,
    pub voices: usize,
    pub saturation: f64,
    pub glide: f64,
    pub cutoff: f64,
    pub q: f64,
    pub filter: bool,
}

impl Default for SynthConfig {
    fn default() -> Self {
        Self {
            custom_signal: None,
            pulsewidth: 0.5,
            antialias: true,
            detune2: 0.0,
            detune3: 0.0,
            blend: 0.0,
            sustain_time: 0.2,
            use_adsr: false,
            shape: EnvelopeShape::Linear,
            filter_model: 3,
            filter_mult: 0.0,
            loudness: 1.0,
            cm_ratio: 2.0,
            index: 2.0,
            feedback: 0.0,
            spread: 0.0,
            compatibility: Compatibility::Native,
            octave: 0,
            filter_mode: 0,
            filter_locked: false,
            frequency: None,
            waveform: Waveform::Sine,
            instrument: Instrument::Synth,
            gain: 0.15,
            pan: 0.0,
            attack: 0.01,
            decay: 0.0,
            sustain: 0.0,
            release: 0.15,
            hold: 0.2,
            voices: 1,
            saturation: 0.0,
            glide: 0.0,
            cutoff: 1.0,
            q: 0.0,
            filter: false,
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Modulation {
    pub frequency: f64,
    pub amplitude: f64,
    pub offset: f64,
    #[serde(default)]
    pub waveform: Waveform,
}

impl Modulation {
    pub fn value(self, time: f64) -> f64 {
        self.offset + self.amplitude * self.waveform.modulation(time * self.frequency)
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Sequence {
    pub tidal: Option<crate::tidal::Program>,
    pub notes: [Option<f64>; MAX_PATTERN],
    pub note_count: usize,
    pub durations: [f64; MAX_PATTERN],
    pub duration_count: usize,
    pub gates: [bool; MAX_PATTERN],
    pub modulation: Option<Modulation>,
    pub velocities: [f64; MAX_PATTERN],
    pub signal: Option<Signal>,
    pub signal_indices: [Option<u8>; MAX_PATTERN],
    pub random: crate::random::Pattern,
    pub binding: crate::live_patterns::Binding,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Chord {
    pub degrees: [i32; MAX_VOICES],
    pub count: usize,
}

#[derive(Clone, Copy, Debug)]
pub struct ChordPattern {
    pub chords: [Chord; MAX_PATTERN],
    pub count: usize,
    pub durations: [f64; MAX_PATTERN],
    pub duration_count: usize,
    pub signals: Option<Signal>,
    pub random: crate::random::Pattern,
    pub binding: crate::live_patterns::Binding,
    pub gates: [bool; MAX_PATTERN],
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Harmony {
    pub offset: i32,
    pub scale: Scale,
    #[serde(default)]
    pub degree: Option<u8>,
}

impl Harmony {
    fn resolve(self, base: Scale) -> (i32, i32, Scale) {
        (
            self.degree
                .map_or(self.offset, |degree| base.degree_offset(i32::from(degree))),
            if self.degree.is_some() {
                self.offset / 12
            } else {
                0
            },
            self.scale,
        )
    }
}

#[derive(Clone, Copy, Debug)]
pub struct HarmonyPattern {
    pub values: [Harmony; MAX_PATTERN],
    pub count: usize,
    pub durations: [f64; MAX_PATTERN],
    pub duration_count: usize,
}

#[derive(Clone, Copy, Debug)]
pub struct ValuePattern {
    pub tidal: Option<crate::tidal::Program>,
    pub values: [f64; MAX_PATTERN],
    pub value_count: usize,
    pub durations: [f64; MAX_PATTERN],
    pub duration_count: usize,
    pub whole_notes: [bool; MAX_PATTERN],
    pub schedule: Schedule,
    pub signal: Option<Signal>,
    pub signal_indices: [Option<u8>; MAX_PATTERN],
    pub note_triggered: bool,
    pub rests: [bool; MAX_PATTERN],
    pub random: crate::random::Pattern,
    pub binding: crate::live_patterns::Binding,
    pub gates: [bool; MAX_PATTERN],
}

impl Default for ValuePattern {
    fn default() -> Self {
        Self {
            tidal: None,
            values: [0.0; MAX_PATTERN],
            value_count: 1,
            durations: [1.0; MAX_PATTERN],
            duration_count: 1,
            whole_notes: [false; MAX_PATTERN],
            schedule: Schedule::default(),
            signal: None,
            signal_indices: [None; MAX_PATTERN],
            note_triggered: false,
            rests: [false; MAX_PATTERN],
            random: crate::random::Pattern::default(),
            binding: crate::live_patterns::Binding::default(),
            gates: [true; MAX_PATTERN],
        }
    }
}

#[derive(Clone, Copy, Debug)]
// Audio automation must not reclaim heap storage in the rendering callback.
#[allow(clippy::large_enum_variant)]
pub enum Control {
    Value(f64),
    Pattern(ValuePattern),
    Lfo(Modulation),
    Signal(Signal),
    Fade { from: f64, to: f64, seconds: f64 },
}

#[derive(Clone, Copy, Debug)]
// Keep patterns in sequencers to avoid large audio-thread stack frames.
// Inline signals prevent allocation and reclamation in the audio callback.
#[allow(clippy::large_enum_variant)]
pub enum AutomationSource {
    Value(f64),
    Lfo(Modulation),
    Signal(Signal),
    Fade { from: f64, to: f64, seconds: f64 },
}

#[derive(Clone, Copy, Debug)]
pub struct Automation {
    pub source: AutomationSource,
    signal_state: Option<SignalState>,
    started_seconds: Option<f64>,
}

impl Automation {
    pub fn resolve_shared(&mut self, snapshot: crate::signals::SignalSnapshot, seconds: f64) {
        if let AutomationSource::Signal(signal) = self.source {
            self.signal_state
                .get_or_insert_with(|| SignalState::new(seconds))
                .resolve_shared(signal, snapshot);
        }
    }
    pub fn new(source: Control, _at: f64) -> Result<Self, &'static str> {
        Self::new_ref(&source, _at)
    }
    pub fn new_ref(source: &Control, _at: f64) -> Result<Self, &'static str> {
        let source = match *source {
            Control::Value(value) => AutomationSource::Value(value),
            Control::Lfo(value) => AutomationSource::Lfo(value),
            Control::Signal(value) => AutomationSource::Signal(value),
            Control::Fade { from, to, seconds } => AutomationSource::Fade { from, to, seconds },
            Control::Pattern(_) => return Err("Patterns require the native sequence scheduler"),
        };
        Ok(Self {
            source,
            signal_state: None,
            started_seconds: None,
        })
    }
    pub fn start_at(&mut self, seconds: f64) {
        if matches!(self.source, AutomationSource::Fade { .. }) {
            self.started_seconds = Some(seconds);
        }
    }
    pub fn constant(value: f64) -> Self {
        Self {
            source: AutomationSource::Value(value),
            signal_state: None,
            started_seconds: None,
        }
    }

    pub fn value(&mut self, whole_notes: f64, seconds: f64) -> f64 {
        self.value_with_tempo(whole_notes, seconds, 120.0)
    }

    pub fn value_with_tempo(&mut self, _whole_notes: f64, seconds: f64, _bpm: f64) -> f64 {
        match self.source {
            AutomationSource::Value(value) => value,
            AutomationSource::Lfo(modulation) => {
                let start = *self.started_seconds.get_or_insert(seconds);
                modulation.value(seconds - start)
            }
            AutomationSource::Signal(signal) => self
                .signal_state
                .get_or_insert_with(|| SignalState::new(seconds))
                .value(signal, seconds),
            AutomationSource::Fade {
                from,
                to,
                seconds: duration,
            } => {
                let start = *self.started_seconds.get_or_insert(seconds);
                if seconds - start + 1e-10 >= duration {
                    to
                } else {
                    from + (to - from) * ((seconds - start) / duration).clamp(0.0, 1.0)
                }
            }
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Parameter {
    Rate,
    Start,
    End,
    Loops,
    Gain,
    Pan,
    Frequency,
    Cutoff,
    Feedback,
    Mix,
    Decay,
    Glide,
    Q,
    Saturation,
    Attack,
    Release,
    Time,
    Pick,
    GainV,
    CutoffV,
    QV,
    Sustain,
    Hold,
    Pulsewidth,
    Detune2,
    Detune3,
    Index,
    CmRatio,
    Blend,
    SustainTime,
    FilterMult,
    Loudness,
    LoudnessV,
    SampleRate,
    BitDepth,
    Drive,
    Pregain,
    Postgain,
    RoomSize,
    Damping,
    Dry,
    Wet1,
    Wet2,
}

impl Parameter {
    pub fn bounds(self) -> (f64, f64) {
        match self {
            Self::Rate => (-16.0, 16.0),
            Self::Start | Self::End | Self::Loops => (0.0, 1.0),
            Self::Gain | Self::Mix | Self::CutoffV | Self::QV | Self::Sustain => (0.0, 1.0),
            Self::Hold => (0.0, 10.0),
            Self::GainV => (0.0, 2.0),
            Self::Pulsewidth => (0.01, 0.99),
            Self::Detune2 | Self::Detune3 => (-0.99, 4.0),
            Self::Index => (0.0, 20.0),
            Self::CmRatio => (0.1, 20.0),
            Self::Blend => (0.0, 1.0),
            Self::SustainTime => (0.0, 120.0),
            Self::FilterMult | Self::Loudness | Self::LoudnessV => (0.0, 16.0),
            Self::Pick => (0.0, 8.0),
            Self::Pan => (-1.0, 1.0),
            Self::Frequency => (20.0, 10_000.0),
            Self::Cutoff => (20.0, 20_000.0),
            Self::Feedback => (0.0, 0.95),
            Self::Decay => (0.0, 120.0),
            Self::Attack | Self::Release => (1.0 / 384_000.0, 120.0),
            Self::Time => (1.0 / 384_000.0, 2.0),
            Self::Glide => (0.0, 1000.0),
            Self::Q => (0.0, 1.0),
            Self::Saturation => (0.0, 100.0),
            Self::SampleRate | Self::RoomSize | Self::Damping => (0.0, 1.0),
            Self::BitDepth => (1.0 / 16.0, 1.0),
            Self::Drive => (1.0, 20.0),
            Self::Pregain => (0.0, 100.0),
            Self::Postgain => (0.0, 10.0),
            Self::Dry | Self::Wet1 | Self::Wet2 => (0.0, 1.0),
        }
    }
    pub fn target_bounds(self, effect: bool) -> Result<(f64, f64), String> {
        let valid = if effect {
            matches!(
                self,
                Self::Cutoff
                    | Self::Feedback
                    | Self::Mix
                    | Self::Time
                    | Self::Gain
                    | Self::Pan
                    | Self::SampleRate
                    | Self::BitDepth
                    | Self::Drive
                    | Self::Pregain
                    | Self::Postgain
                    | Self::RoomSize
                    | Self::Damping
                    | Self::Dry
                    | Self::Wet1
                    | Self::Wet2
            )
        } else {
            !matches!(
                self,
                Self::Mix
                    | Self::Time
                    | Self::SampleRate
                    | Self::BitDepth
                    | Self::Drive
                    | Self::Pregain
                    | Self::Postgain
                    | Self::RoomSize
                    | Self::Damping
                    | Self::Dry
                    | Self::Wet1
                    | Self::Wet2
            )
        };
        if !valid {
            return Err("Parameter does not belong to its target".into());
        }
        Ok(if !effect && matches!(self, Self::Cutoff) {
            (0.0, 1.0)
        } else {
            self.bounds()
        })
    }
    pub(crate) fn index(self, effect: bool) -> usize {
        if effect {
            match self {
                Self::Cutoff => 0,
                Self::Feedback => 1,
                Self::Mix => 2,
                Self::Time => 3,
                Self::Gain => 4,
                Self::Pan => 5,
                Self::SampleRate => 6,
                Self::BitDepth => 7,
                Self::Drive => 8,
                Self::Pregain => 9,
                Self::Postgain => 10,
                Self::RoomSize => 11,
                Self::Damping => 12,
                Self::Dry => 13,
                Self::Wet1 => 14,
                Self::Wet2 => 15,
                _ => unreachable!("validated effect parameter"),
            }
        } else {
            match self {
                Self::Gain => 0,
                Self::Pan => 1,
                Self::Frequency => 2,
                Self::Decay => 3,
                Self::Glide => 4,
                Self::Cutoff => 5,
                Self::Q => 6,
                Self::Saturation => 7,
                Self::Attack => 8,
                Self::Release => 9,
                Self::Pick => 10,
                Self::GainV => 11,
                Self::CutoffV => 12,
                Self::QV => 13,
                Self::Sustain => 14,
                Self::Hold => 15,
                Self::Pulsewidth => 16,
                Self::Rate => 27,
                Self::Start => 28,
                Self::End => 29,
                Self::Loops => 30,
                Self::Detune2 => 17,
                Self::Detune3 => 18,
                Self::Index => 19,
                Self::CmRatio => 20,
                Self::Feedback => 21,
                Self::Blend => 22,
                Self::SustainTime => 23,
                Self::FilterMult => 24,
                Self::Loudness => 25,
                Self::LoudnessV => 26,
                _ => unreachable!("validated synth parameter"),
            }
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum EffectKind {
    Bus,
    Delay,
    Reverb,
    Filter,
    Distortion,
    BitCrusher,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct EffectConfig {
    pub kind: EffectKind,
    pub gain: f64,
    pub pan: f64,
    pub time: f64,
    pub feedback: f64,
    pub mix: f64,
    pub cutoff: f64,
    pub drive: f64,
    pub pregain: f64,
    pub postgain: f64,
    pub sample_rate: f64,
    pub bit_depth: f64,
    pub room_size: Option<f64>,
    pub damping: f64,
    pub dry: Option<f64>,
    pub wet1: Option<f64>,
    pub wet2: f64,
}

impl Default for EffectConfig {
    fn default() -> Self {
        Self {
            kind: EffectKind::Delay,
            gain: 1.0,
            pan: 0.0,
            time: 0.25,
            feedback: 0.35,
            mix: 0.5,
            cutoff: 1200.0,
            drive: 2.0,
            pregain: 1.0,
            postgain: 1.0,
            sample_rate: 0.5,
            bit_depth: 0.5,
            room_size: None,
            damping: 0.0,
            dry: None,
            wet1: None,
            wet2: 0.0,
        }
    }
}

#[derive(Debug)]
pub struct SampleData {
    pub samples: Box<[f32]>,
    pub sample_rate: u32,
}

#[derive(Clone, Debug, Default)]
// Patterns remain inline; boxing them would deallocate on the audio thread.
#[allow(clippy::large_enum_variant)]
pub enum AudioCommand {
    CallbackDefine {
        id: usize,
        program: Arc<crate::callbacks::Program>,
        recurring: bool,
        run: bool,
    },
    CallbackSchedule {
        id: usize,
        timings: Arc<[f64]>,
    },
    CallbackControl {
        id: usize,
        action: SequenceAction,
    },
    PatternFilter {
        id: u16,
        callback: Option<usize>,
    },
    Performance {
        id: usize,
        degrees: [f64; MAX_VOICES],
        count: usize,
        kind: PitchKind,
        velocity: f64,
        duration: f64,
    },
    Inspect(crate::inspection::Request),
    Analyze {
        source: crate::analysis::Source,
        window: usize,
    },
    Fft(crate::analysis::FftConfig),
    FftStop,
    VoiceParam {
        id: usize,
        voice: usize,
        parameter: Parameter,
        control: Control,
    },
    PatternCreate {
        id: u16,
        initial: Arc<crate::live_patterns::Initial>,
    },
    PatternOperation {
        id: u16,
        operation: crate::live_patterns::Operation,
        data: Option<Arc<crate::live_patterns::Data>>,
    },
    PatternSequence {
        id: u16,
        kind: crate::live_patterns::Kind,
        sequence: Arc<crate::live_patterns::CompiledSequence>,
    },
    PatternRelease {
        ids: Arc<[u16]>,
    },
    Modulate {
        id: usize,
        target: SequenceTarget,
        scale: f64,
        connect: bool,
    },
    SignalCreate {
        id: usize,
        signal: Signal,
        custom: bool,
    },
    SignalBounds {
        id: usize,
        signal: Signal,
    },
    SignalRelease {
        id: usize,
    },
    SignalUpdate {
        id: usize,
        signal: Signal,
        parameter: u8,
        control: Control,
    },
    #[default]
    Clear,
    Tempo(f64),
    Root(u8),
    Scale(Scale),
    Tuning(Tuning),
    Degree(Harmony),
    Quantize(f64),
    Transport(bool),
    Volume(f64),
    Create {
        id: usize,
        config: SynthConfig,
    },
    SynthSetting {
        id: usize,
        setting: SynthSetting,
    },
    Sample {
        id: usize,
        data: Arc<SampleData>,
    },
    SampleSlot {
        id: usize,
        index: usize,
        data: Arc<SampleData>,
    },
    SampleTicket {
        id: usize,
        ticket: u64,
    },
    RemoteSampleSlot {
        id: usize,
        index: usize,
        ticket: u64,
        data: Arc<SampleData>,
    },
    Soundfont {
        id: usize,
        data: Option<Arc<crate::soundfont::Instrument>>,
    },
    Note {
        id: usize,
        degree: i32,
    },
    PitchNote {
        id: usize,
        value: f64,
        kind: PitchKind,
    },
    Chord {
        id: usize,
        degrees: [i32; MAX_VOICES],
        count: usize,
    },
    Trigger {
        id: usize,
        velocity: f64,
    },
    ChordSequence {
        id: usize,
        pattern: ChordPattern,
        schedule: Schedule,
    },
    Harmony {
        pattern: HarmonyPattern,
        schedule: Schedule,
    },
    Sequence {
        id: usize,
        pattern: Sequence,
        target: SequenceTarget,
        schedule: Schedule,
    },
    SequenceControl {
        target: SequenceTarget,
        number: Option<u8>,
        action: SequenceAction,
        delay: f64,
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
        control: Control,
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
}

#[derive(Clone, Debug)]
pub struct CommandBatch {
    pub generation: u64,
    pub start_at: Option<f64>,
    pub master_revision: [u64; 2],
    commands: Box<[AudioCommand]>,
}

impl CommandBatch {
    pub fn new(commands: &[AudioCommand]) -> Result<Self, String> {
        if commands.is_empty() || commands.len() > MAX_COMMANDS {
            return Err(format!(
                "An audio batch must contain 1 to {MAX_COMMANDS} commands"
            ));
        }
        Ok(Self {
            generation: 0,
            start_at: None,
            master_revision: [0; 2],
            commands: commands.to_vec().into_boxed_slice(),
        })
    }
    pub fn commands(&self) -> &[AudioCommand] {
        &self.commands
    }
}

#[derive(Clone, Copy)]
struct RunningSequence {
    tidal: crate::tidal::Cursor,
    pattern: Sequence,
    note_index: usize,
    phase: f64,
    duration_index: usize,
    started_seconds: f64,
    signal_state: SignalState,
    current: [f64; MAX_VOICES],
    random: crate::random::State,
}

#[derive(Clone, Copy)]
struct PendingChord {
    degrees: [f64; MAX_VOICES],
    kind: PitchKind,
    count: usize,
    at: f64,
    velocity: f64,
    gate: Option<f64>,
}

#[derive(Clone, Copy)]
struct RunningChords {
    pattern: ChordPattern,
    index: usize,
    rhythm: usize,
    signal_state: SignalState,
    current: [f64; MAX_VOICES],
    random: crate::random::State,
}

#[derive(Clone, Copy)]
struct RunningHarmony {
    pattern: HarmonyPattern,
    index: usize,
    rhythm: usize,
}

#[derive(Clone, Copy)]
// Keep patterns inline so clearing never deallocates on the audio thread.
#[allow(clippy::large_enum_variant)]
enum SequenceBody {
    Notes(RunningSequence),
    Chords(RunningChords),
    Harmony(RunningHarmony),
    Values(ValueSequence),
}

#[derive(Clone, Copy)]
struct ScheduledSequence {
    target: SequenceTarget,
    clock: SequenceClock,
    body: SequenceBody,
}
#[derive(Clone, Copy)]
struct NoteEvent {
    id: usize,
    degrees: [f64; MAX_VOICES],
    kind: PitchKind,
    count: usize,
    gate: Option<f64>,
    velocity: f64,
}

#[derive(Clone, Copy)]
struct Pitch {
    root: u8,
    scale: Scale,
    tuning: Tuning,
    offset: i32,
    octave: i32,
}

#[derive(Clone, Copy)]
struct Routes {
    gains: [Option<f64>; MAX_EFFECTS + 1],
    explicit: bool,
}

impl Default for Routes {
    fn default() -> Self {
        let mut gains = [None; MAX_EFFECTS + 1];
        gains[MAX_EFFECTS] = Some(1.0);
        Self {
            gains,
            explicit: false,
        }
    }
}

impl Routes {
    fn clear(&mut self) {
        self.gains.fill(None);
        self.explicit = true;
    }
    fn connect(&mut self, destination: Option<usize>, gain: f64) {
        if !self.explicit {
            self.clear();
        }
        self.gains[destination.unwrap_or(MAX_EFFECTS)] = Some(gain);
    }
    fn retire(&mut self, id: usize) {
        if self.gains[id].take().is_some() && self.gains.iter().all(Option::is_none) {
            *self = Self::default();
        }
    }
    fn send(self, signal: [f64; 2], sends: &mut [[f64; 2]; MAX_EFFECTS], mix: &mut [f64; 2]) {
        for (index, gain) in self.gains.iter().enumerate() {
            if let Some(gain) = gain {
                let destination = if index == MAX_EFFECTS {
                    &mut *mix
                } else {
                    &mut sends[index]
                };
                for channel in 0..2 {
                    destination[channel] += signal[channel] * gain;
                }
            }
        }
    }
}

fn effect_order(routes: &[Routes; MAX_EFFECTS]) -> Result<[usize; MAX_EFFECTS], &'static str> {
    let mut incoming = [0; MAX_EFFECTS];
    for route in routes {
        for (index, gain) in route.gains[..MAX_EFFECTS].iter().enumerate() {
            if gain.is_some() {
                incoming[index] += 1;
            }
        }
    }
    let mut seen = [false; MAX_EFFECTS];
    let mut order = [0; MAX_EFFECTS];
    for entry in &mut order {
        let id = (0..MAX_EFFECTS)
            .find(|&id| !seen[id] && incoming[id] == 0)
            .ok_or("Effect routing must not contain cycles")?;
        *entry = id;
        seen[id] = true;
        for (index, gain) in routes[id].gains[..MAX_EFFECTS].iter().enumerate() {
            if gain.is_some() {
                incoming[index] -= 1;
            }
        }
    }
    Ok(order)
}

pub fn validate_routing(commands: &[AudioCommand]) -> Result<(), String> {
    let mut routes = [Routes::default(); MAX_EFFECTS];
    for command in commands {
        match *command {
            AudioCommand::Effect { id, .. } => routes[id] = Routes::default(),
            AudioCommand::EffectStop { id } => {
                routes[id] = Routes::default();
                for route in &mut routes {
                    route.retire(id);
                }
            }
            AudioCommand::Connect {
                id,
                effect: true,
                destination,
                gain,
            } => {
                routes[id].connect(destination, gain);
                effect_order(&routes)?;
            }
            AudioCommand::Disconnect { id, effect: true } => routes[id].clear(),
            AudioCommand::Clear => routes.fill(Routes::default()),
            _ => {}
        }
    }
    Ok(())
}

#[derive(Clone, Copy)]
struct Voice {
    soundfont: crate::soundfont::Voice,
    phase: f64,
    mod_phase: f64,
    fm_memory: f64,
    mono_phases: [f64; 2],
    use_adsr: bool,
    shape: EnvelopeShape,
    loudness_v: f64,
    frequency: f64,
    direct_frequency: bool,
    age: f64,
    gate: f64,
    level: f64,
    start: f64,
    release_start: f64,
    release_age: f64,
    active: bool,
    releasing: bool,
    sample_cursor: crate::sampler::Cursor,
    noise: u32,
    previous_noise: f64,
    velocity: f64,
    glide_frequency: f64,
    sample_index: usize,
    gain_v: f64,
    cutoff_v: Option<f64>,
    q_v: Option<f64>,
    filter: [f64; 4],
    envelope: Option<[f64; 4]>,
}

impl Default for Voice {
    fn default() -> Self {
        Self {
            soundfont: crate::soundfont::Voice::default(),
            phase: 0.0,
            mod_phase: 0.0,
            fm_memory: 0.0,
            mono_phases: [0.0; 2],
            use_adsr: false,
            shape: EnvelopeShape::Linear,
            loudness_v: 1.0,
            frequency: 0.0,
            direct_frequency: false,
            age: 0.0,
            gate: 0.0,
            level: 0.0,
            start: 0.0,
            release_start: 0.0,
            release_age: 0.0,
            active: false,
            releasing: false,
            sample_cursor: crate::sampler::Cursor::default(),
            noise: 0x9e37_79b9,
            previous_noise: 0.0,
            velocity: 1.0,
            glide_frequency: 0.0,
            sample_index: 0,
            gain_v: 1.0,
            cutoff_v: None,
            q_v: None,
            filter: [0.0; 4],
            envelope: None,
        }
    }
}

impl Voice {
    fn trigger(&mut self, frequency: f64, gate: f64, velocity: f64) {
        if self.glide_frequency == 0.0 {
            self.glide_frequency = frequency;
        }
        self.frequency = frequency;
        self.velocity = velocity;
        self.age = 0.0;
        self.gate = gate;
        self.start = self.level;
        self.active = true;
        self.releasing = false;
        self.sample_cursor = crate::sampler::Cursor::default();
    }

    fn stop(&mut self) {
        self.releasing = true;
        self.release_start = self.level;
        self.release_age = 0.0;
    }

    fn sample(
        &mut self,
        config: SynthConfig,
        rate: f64,
        frequency: Option<f64>,
        sample: Option<&SampleData>,
        playback: crate::sampler::Playback,
        soundfont: Option<&crate::soundfont::Instrument>,
    ) -> f64 {
        if !self.active {
            return 0.0;
        }
        let mut config = config;
        if let Some([attack, decay, sustain, release]) = self.envelope {
            config.attack = attack;
            config.decay = decay;
            config.sustain = sustain;
            config.release = release;
        }
        config.use_adsr = self.use_adsr;
        config.shape = self.shape;
        let dt = 1.0 / rate;
        self.age += dt;
        if !self.releasing
            && self.age >= self.gate
            && !(sample.is_some() && playback.loops > 0.0)
            && (!matches!(config.instrument, Instrument::Sine) || config.use_adsr)
        {
            self.stop();
        }
        if self.releasing {
            self.release_age += dt;
            self.level =
                self.release_start * envelope_fall(self.release_age / config.release, config.shape);
            if self.release_age >= config.release {
                self.active = false;
                self.level = 0.0;
            }
        } else if self.age <= config.attack {
            self.level = self.start
                + (1.0 - self.start) * envelope_rise(self.age / config.attack, config.shape);
        } else if config.decay > 0.0 && self.age < config.attack + config.decay {
            self.level = config.sustain
                + (1.0 - config.sustain)
                    * envelope_fall((self.age - config.attack) / config.decay, config.shape);
        } else {
            self.level = config.sustain;
        }

        let target = if self.direct_frequency {
            self.frequency
        } else {
            frequency.unwrap_or(self.frequency)
        };
        if config.glide > 0.0 {
            self.glide_frequency +=
                (target - self.glide_frequency) * (1.0 - (-dt * 1000.0 / config.glide).exp());
        } else {
            self.glide_frequency = target;
        }
        let frequency = self.glide_frequency;
        let step = (frequency / rate).clamp(1e-9, 0.45);
        self.noise ^= self.noise << 13;
        self.noise ^= self.noise >> 17;
        self.noise ^= self.noise << 5;
        let noise = f64::from(self.noise) / f64::from(u32::MAX) * 2.0 - 1.0;
        let strength = self.level * self.velocity * config.loudness * self.loudness_v;
        let signal = if let Some(soundfont) = soundfont {
            match self
                .soundfont
                .sample(soundfont, rate, frequency, self.releasing)
            {
                Some(value) => value,
                None => {
                    self.active = false;
                    0.0
                }
            }
        } else if let Some(sample) = sample {
            match self
                .sample_cursor
                .sample(sample, playback, rate, self.frequency)
            {
                Some(value) => value,
                None => {
                    self.active = false;
                    0.0
                }
            }
        } else {
            match config.instrument {
                Instrument::Kick
                | Instrument::Snare
                | Instrument::Hat
                | Instrument::Clap
                | Instrument::Clave
                | Instrument::Cowbell => crate::percussion::sample(
                    config.instrument,
                    self.age,
                    rate,
                    noise,
                    &mut self.phase,
                    &mut self.previous_noise,
                ),
                Instrument::Synth => {
                    let signal = oscillator(self.phase, step, config);
                    self.phase = (self.phase + step) % 1.0;
                    signal
                }
                Instrument::Mono => {
                    let mut signal = oscillator(self.phase, step, config);
                    self.phase = (self.phase + step) % 1.0;
                    for (phase, detune) in self
                        .mono_phases
                        .iter_mut()
                        .zip([config.detune2, config.detune3])
                    {
                        let step = (frequency / rate * (1.0 + detune)).clamp(1e-9, 0.45);
                        signal += oscillator(*phase, step, config);
                        *phase = (*phase + step) % 1.0;
                    }
                    signal / 3.0
                }
                Instrument::Rhodes => {
                    let phase = self.phase * TAU;
                    let signal =
                        (phase + (phase * 2.0).sin() * 2.0 * (-self.age * 3.0).exp()).sin() * 0.8
                            + (phase * 3.0).sin() * 0.2 * (-self.age * 4.0).exp();
                    self.phase = (self.phase + step) % 1.0;
                    signal
                }
                Instrument::Sine => {
                    let signal = (self.phase * TAU).sin();
                    self.phase = (self.phase + step) % 1.0;
                    signal
                }
                Instrument::Fm => {
                    let modulation = (self.mod_phase * TAU
                        + self.fm_memory * config.feedback * strength * TAU)
                        .sin();
                    self.fm_memory = modulation;
                    let index =
                        config.index * strength * (-self.age / config.decay.max(0.01)).exp();
                    let signal = (self.phase * TAU + modulation * index).sin();
                    self.phase = (self.phase + step) % 1.0;
                    self.mod_phase = (self.mod_phase + (step * config.cm_ratio).min(0.45)) % 1.0;
                    signal
                }
                Instrument::Pluck => {
                    let mut signal = 0.0;
                    for harmonic in 1..=8 {
                        let harmonic = f64::from(harmonic);
                        if step * harmonic <= 0.45 {
                            signal += (self.phase * harmonic * TAU).sin()
                                * (-self.age * harmonic / config.decay.max(0.01)).exp()
                                * ((1.0 - config.blend) / harmonic.powi(2)
                                    + config.blend / harmonic);
                        }
                    }
                    self.phase = (self.phase + step) % 1.0;
                    signal / 1.6
                }
                Instrument::Conga => {
                    let phase = self.phase * TAU;
                    let signal = phase.sin() * (-self.age * 8.0).exp()
                        + (self.age * frequency.min(rate * 0.2) * 1.59 * TAU).sin()
                            * 0.35
                            * (-self.age * 18.0).exp()
                        + noise * 0.08 * (-self.age * 80.0).exp();
                    self.phase = (self.phase + step) % 1.0;
                    signal / 1.43
                }
            }
        };
        signal * strength
    }
}

fn envelope_rise(position: f64, shape: EnvelopeShape) -> f64 {
    let position = position.clamp(0.0, 1.0);
    match shape {
        EnvelopeShape::Linear => position,
        EnvelopeShape::Exponential => ((position * 4.0).exp() - 1.0) / (4.0_f64.exp() - 1.0),
    }
}
fn envelope_fall(position: f64, shape: EnvelopeShape) -> f64 {
    let position = position.clamp(0.0, 1.0);
    match shape {
        EnvelopeShape::Linear => 1.0 - position,
        EnvelopeShape::Exponential => {
            ((-6.0 * position).exp() - (-6.0_f64).exp()) / (1.0 - (-6.0_f64).exp())
        }
    }
}
fn oscillator(phase: f64, step: f64, config: SynthConfig) -> f64 {
    match config.waveform {
        Waveform::Sine => (phase * TAU).sin(),
        Waveform::Triangle => 1.0 - 4.0 * (phase - 0.5).abs(),
        Waveform::Saw => {
            2.0 * phase
                - 1.0
                - if config.antialias {
                    poly_blep(phase, step)
                } else {
                    0.0
                }
        }
        Waveform::Square | Waveform::Pwm => {
            let width = if matches!(config.waveform, Waveform::Pwm) {
                config.pulsewidth
            } else {
                0.5
            };
            (if phase < width { 1.0 } else { -1.0 })
                + if config.antialias {
                    poly_blep(phase, step) - poly_blep((phase + 1.0 - width) % 1.0, step)
                } else {
                    0.0
                }
        }
    }
}
fn poly_blep(phase: f64, step: f64) -> f64 {
    if phase < step {
        let t = phase / step;
        2.0 * t - t * t - 1.0
    } else if phase > 1.0 - step {
        let t = (phase - 1.0) / step;
        t * t + 2.0 * t + 1.0
    } else {
        0.0
    }
}

#[derive(Clone)]
struct SynthSlot {
    soundfont: Option<Arc<crate::soundfont::Instrument>>,
    waiting_samples: bool,
    config: SynthConfig,
    voices: [Voice; MAX_VOICES],
    next_voice: usize,
    pending: Option<PendingChord>,
    controls: [Option<Automation>; 16],
    samples: [Option<Arc<SampleData>>; 8],
    sampled: [f64; 4],
    sampled_loudness_v: f64,
    routes: Routes,
    filter: [[f64; 4]; 2],
    filter_per_note: bool,
    playback: crate::sampler::Playback,
    observed: Option<(f64, f64, Option<f64>)>,
}

impl Default for SynthSlot {
    fn default() -> Self {
        Self {
            soundfont: None,
            waiting_samples: false,
            config: SynthConfig::default(),
            voices: [Voice::default(); MAX_VOICES],
            next_voice: 0,
            pending: None,
            controls: [None; 16],
            samples: std::array::from_fn(|_| None),
            sampled: [0.0, 1.0, 1.0, 0.0],
            sampled_loudness_v: 1.0,
            routes: Routes::default(),
            filter: [[0.0; 4]; 2],
            filter_per_note: false,
            playback: crate::sampler::Playback::default(),
            observed: None,
        }
    }
}

impl SynthSlot {
    fn enable_filter(&mut self, parameter: Parameter) {
        if matches!(parameter, Parameter::CutoffV | Parameter::QV) {
            if !self.config.filter {
                self.filter_per_note = true;
            }
        } else {
            self.filter_per_note = false;
        }
        self.config.filter = true;
    }
    fn reset(&mut self, config: SynthConfig) {
        self.soundfont = None;
        self.waiting_samples = false;
        self.config = config;
        self.voices.fill(Voice::default());
        self.next_voice = 0;
        self.pending = None;
        self.controls.fill(None);
        self.samples.fill(None);
        self.sampled = [0.0, 1.0, 1.0, 0.0];
        self.sampled_loudness_v = 1.0;
        self.routes = Routes::default();
        if config.custom_signal.is_some() {
            self.routes.clear();
        }
        self.filter = [[0.0; 4]; 2];
        self.filter_per_note = false;
        self.playback = crate::sampler::Playback::default();
        self.observed = None;
    }
    fn trigger(
        &mut self,
        degree: f64,
        kind: PitchKind,
        gate: f64,
        pitch: Pitch,
        velocity: f64,
        values: crate::voices::Values,
    ) {
        if self.waiting_samples {
            return;
        }
        let config = values.config(self.config);
        let gate = values.get(Parameter::Hold).unwrap_or(gate);
        let gate = if config.use_adsr {
            config.attack + config.decay + config.sustain_time
        } else if config.sustain > 0.0 {
            gate.max(config.attack + config.decay + 1e-6)
        } else {
            config.attack + config.decay + 1e-6
        };
        let frequency = if self.samples[0].is_some() {
            if matches!(kind, PitchKind::Rate) {
                degree
            } else {
                1.0
            }
        } else {
            match kind {
                PitchKind::Rate | PitchKind::Pick => return,
                PitchKind::Frequency => degree,
                PitchKind::Degree => {
                    pitch
                        .tuning
                        .frequency(pitch.root, pitch.scale, degree as i32, pitch.offset)
                        * 2.0_f64.powi(i32::from(self.config.octave) + pitch.octave)
                }
                PitchKind::Continuous => {
                    pitch
                        .tuning
                        .continuous_frequency(pitch.root, pitch.scale, degree, pitch.offset)
                        * 2.0_f64.powi(i32::from(self.config.octave) + pitch.octave)
                }
            }
        };
        self.voices[self.next_voice].trigger(frequency, gate, velocity);
        let voice = &mut self.voices[self.next_voice];
        if let Some(soundfont) = &self.soundfont {
            voice.soundfont.trigger(soundfont, frequency, velocity);
        }
        voice.direct_frequency = matches!(kind, PitchKind::Frequency);
        if matches!(kind, PitchKind::Pick) {
            self.sampled[0] = degree;
        }
        let length = self
            .samples
            .iter()
            .take_while(|sample| sample.is_some())
            .count()
            .max(1);
        // Match musical boundary tolerance when a ramp lands just below an integer.
        voice.sample_index = ((self.sampled[0] + 1e-10).floor() as usize) % length;
        voice.gain_v = self.sampled[1];
        voice.loudness_v = self.sampled_loudness_v;
        voice.use_adsr = self.config.use_adsr;
        voice.shape = self.config.shape;
        voice.envelope = Some([config.attack, config.decay, config.sustain, config.release]);
        voice.cutoff_v = self.controls[12].is_some().then_some(self.sampled[2]);
        voice.q_v = self.controls[13].is_some().then_some(self.sampled[3]);
        self.next_voice = (self.next_voice + 1) % self.config.voices;
    }

    fn extra_parameter_value(&mut self, index: usize) -> &mut f64 {
        match index {
            0 => &mut self.config.pulsewidth,
            1 => &mut self.config.detune2,
            2 => &mut self.config.detune3,
            3 => &mut self.config.index,
            4 => &mut self.config.cm_ratio,
            5 => &mut self.config.feedback,
            6 => &mut self.config.blend,
            7 => &mut self.config.sustain_time,
            8 => &mut self.config.filter_mult,
            9 => &mut self.config.loudness,
            10 => &mut self.sampled_loudness_v,
            11 => &mut self.playback.rate,
            12 => &mut self.playback.start,
            13 => &mut self.playback.end,
            14 => &mut self.playback.loops,
            _ => unreachable!("validated extended parameter"),
        }
    }
    fn update_controls(
        &mut self,
        position: f64,
        seconds: f64,
        bpm: f64,
        extra: &mut [Option<Automation>; 15],
    ) {
        for (index, value) in self.sampled.iter_mut().enumerate() {
            if let Some(control) = &mut self.controls[index + 10] {
                *value = control.value_with_tempo(position, seconds, bpm);
            }
        }
        for (index, control) in extra.iter_mut().enumerate() {
            if let Some(control) = control {
                *self.extra_parameter_value(index) =
                    control.value_with_tempo(position, seconds, bpm);
            }
        }
        for (index, value) in [
            (3, &mut self.config.decay),
            (4, &mut self.config.glide),
            (5, &mut self.config.cutoff),
            (6, &mut self.config.q),
            (7, &mut self.config.saturation),
            (8, &mut self.config.attack),
            (9, &mut self.config.release),
            (14, &mut self.config.sustain),
            (15, &mut self.config.hold),
        ] {
            if let Some(control) = &mut self.controls[index] {
                *value = control.value_with_tempo(position, seconds, bpm);
            }
        }
    }

    fn sample(
        &mut self,
        position: f64,
        seconds: f64,
        rate: f64,
        bpm: f64,
        modulation: ([f64; 3], bool, Option<f64>),
        voice_values: &[crate::voices::Values],
    ) -> [f64; 2] {
        let (modulation, frequency_modulated, custom) = modulation;
        let gain = self.controls[0]
            .as_mut()
            .map_or(self.config.gain, |control| {
                control.value_with_tempo(position, seconds, bpm)
            });
        let gain = (gain + modulation[0]).clamp(0.0, 1.0);
        let pan = self.controls[1]
            .as_mut()
            .map_or(self.config.pan, |control| {
                control.value_with_tempo(position, seconds, bpm)
            });
        let pan = (pan + modulation[1]).clamp(-1.0, 1.0);
        let frequency = self.controls[2]
            .as_mut()
            .map(|control| control.value_with_tempo(position, seconds, bpm))
            .or(self.config.frequency);
        self.observed = Some((gain, pan, frequency));
        let mut signals = [custom.unwrap_or(0.0); 2];
        let separate_filter = self.config.voices > 1
            || self.config.filter_mult > 0.0
            || self.controls[12].is_some()
            || self.controls[13].is_some()
            || voice_values.iter().any(|values| {
                [Parameter::Cutoff, Parameter::Q, Parameter::FilterMult]
                    .iter()
                    .any(|parameter| values.get(*parameter).is_some())
            });
        for (index, voice) in self.voices[..self.config.voices].iter_mut().enumerate() {
            let values = voice_values[index];
            let config = values.config(self.config);
            if let Some(envelope) = &mut voice.envelope {
                let sustain_time = values
                    .get(Parameter::SustainTime)
                    .unwrap_or((voice.gate - envelope[0] - envelope[1]).max(0.0));
                let edited = [
                    Parameter::Attack,
                    Parameter::Decay,
                    Parameter::Sustain,
                    Parameter::Hold,
                    Parameter::SustainTime,
                ]
                .iter()
                .any(|parameter| values.get(*parameter).is_some());
                for (index, parameter) in [
                    Parameter::Attack,
                    Parameter::Decay,
                    Parameter::Sustain,
                    Parameter::Release,
                ]
                .iter()
                .enumerate()
                {
                    if let Some(value) = values.get(*parameter) {
                        envelope[index] = value;
                    }
                }
                if edited && voice.use_adsr {
                    voice.gate = envelope[0] + envelope[1] + sustain_time;
                } else if edited && envelope[2] == 0.0 {
                    voice.gate = envelope[0] + envelope[1] + 1e-6;
                } else if let Some(hold) = values.get(Parameter::Hold) {
                    voice.gate = hold.max(envelope[0] + envelope[1] + 1e-6);
                }
            }
            if let Some(frequency) = values.get(Parameter::Frequency) {
                voice.frequency = frequency;
            }
            let frequency = if let Some(frequency) = values.get(Parameter::Frequency) {
                Some(frequency)
            } else if frequency_modulated {
                Some((frequency.unwrap_or(voice.frequency) + modulation[2]).clamp(20.0, 10000.0))
            } else {
                frequency
            };
            let mut value = voice.sample(
                config,
                rate,
                frequency,
                self.samples[voice.sample_index].as_deref(),
                self.playback,
                self.soundfont.as_deref(),
            ) * voice.gain_v
                * values.get(Parameter::Gain).unwrap_or(1.0);
            if values.get(Parameter::Saturation).is_some() && config.saturation > 0.0 {
                value = (value * config.saturation.max(1.0)).tanh();
            }
            let filter_voice = !self.filter_per_note
                || voice.cutoff_v.is_some()
                || voice.q_v.is_some()
                || [Parameter::Cutoff, Parameter::Q, Parameter::FilterMult]
                    .iter()
                    .any(|parameter| values.get(*parameter).is_some());
            if config.filter && separate_filter && filter_voice {
                let strength = voice.level * voice.velocity * config.loudness * voice.loudness_v;
                let cutoff = (if values.dynamic(Parameter::Cutoff) {
                    config.cutoff
                } else {
                    voice.cutoff_v.unwrap_or(config.cutoff)
                } * (1.0 + config.filter_mult * strength))
                    .clamp(0.0, 1.0);
                let q = if values.dynamic(Parameter::Q) {
                    config.q
                } else {
                    voice.q_v.unwrap_or(config.q)
                };
                value = synth_filter(&mut voice.filter, config, value, cutoff, q, rate);
            }
            let voice_pan = if self.config.voices > 1 {
                (2.0 * index as f64 / (self.config.voices - 1) as f64 - 1.0) * self.config.spread
            } else {
                0.0
            };
            let voice_pan = values.get(Parameter::Pan).unwrap_or(voice_pan);
            let balance = if voice_pan == 0.0 {
                [1.0; 2]
            } else {
                [
                    ((voice_pan + 1.0) * FRAC_PI_4).cos() * std::f64::consts::SQRT_2,
                    ((voice_pan + 1.0) * FRAC_PI_4).sin() * std::f64::consts::SQRT_2,
                ]
            };
            for channel in 0..2 {
                signals[channel] += value * balance[channel];
            }
        }
        for (signal, filter) in signals.iter_mut().zip(&mut self.filter) {
            if self.config.saturation > 0.0 {
                *signal = (*signal * self.config.saturation.max(1.0)).tanh();
            }
            if self.config.filter && !separate_filter {
                *signal = synth_filter(
                    filter,
                    self.config,
                    *signal,
                    self.config.cutoff,
                    self.config.q,
                    rate,
                );
            }
        }
        [
            signals[0] * gain * ((pan + 1.0) * FRAC_PI_4).cos(),
            signals[1] * gain * ((pan + 1.0) * FRAC_PI_4).sin(),
        ]
    }
}

fn filter_output(mode: u8, input: f64, low: f64, band: f64, damping: f64) -> f64 {
    match mode {
        0 => low,
        1 => input - damping * band - low,
        2 => band,
        3 => input - damping * band,
        _ => unreachable!("validated filter mode"),
    }
}

fn synth_filter(
    state: &mut [f64; 4],
    config: SynthConfig,
    input: f64,
    cutoff: f64,
    q: f64,
    rate: f64,
) -> f64 {
    let frequency = (20.0 * 1000.0_f64.powf(cutoff)).min(rate * 0.45);
    match config.filter_model {
        0 => input,
        1 | 2 => {
            let poles = if config.filter_model == 1 { 4 } else { 3 };
            let coefficient = 1.0 - (-TAU * frequency / rate).exp();
            let mut value = (input - state[poles - 1] * q * 3.5).tanh();
            for stage in &mut state[..poles] {
                let driven = if config.filter_model == 2 {
                    (value * 1.5).tanh() / 1.5
                } else {
                    value
                };
                *stage += coefficient * (driven - *stage);
                value = *stage;
            }
            let low = state[poles - 1];
            let band = state[0] - low;
            match config.filter_mode {
                0 => low,
                1 => input - low,
                2 => band,
                3 => input - band,
                _ => unreachable!("validated filter mode"),
            }
        }
        3 => {
            let g = (std::f64::consts::PI * frequency / rate).tan();
            let damping = 2.0 - 1.9 * q;
            let band = (state[0] + g * (input - state[1])) / (1.0 + g * (g + damping));
            let low = state[1] + g * band;
            state[0] = 2.0 * band - state[0];
            state[1] = 2.0 * low - state[1];
            filter_output(config.filter_mode, input, low, band, damping)
        }
        4 => {
            let omega = TAU * frequency / rate;
            let cosine = omega.cos();
            let alpha = omega.sin() / (2.0 * (0.5 + 19.5 * q));
            let [b0, b1, b2] = match config.filter_mode {
                0 => [(1.0 - cosine) / 2.0, 1.0 - cosine, (1.0 - cosine) / 2.0],
                1 => [(1.0 + cosine) / 2.0, -(1.0 + cosine), (1.0 + cosine) / 2.0],
                2 => [alpha, 0.0, -alpha],
                3 => [1.0, -2.0 * cosine, 1.0],
                _ => unreachable!("validated filter mode"),
            };
            let a0 = 1.0 + alpha;
            let output = (input * b0 / a0 + state[0]).clamp(-32.0, 32.0);
            state[0] = (input * b1 / a0 + 2.0 * cosine / a0 * output + state[1]).clamp(-32.0, 32.0);
            state[1] = (input * b2 / a0 - (1.0 - alpha) / a0 * output).clamp(-32.0, 32.0);
            output
        }
        _ => unreachable!("validated filter model"),
    }
}

struct Effect {
    active: bool,
    config: EffectConfig,
    buffer: Box<[[f64; 2]]>,
    tags: Box<[u64]>,
    epoch: u64,
    cursor: usize,
    filter: [f64; 2],
    routes: Routes,
    controls: [Option<Automation>; 16],
    held: [f64; 2],
    phase: f64,
    observed: Option<[f64; 16]>,
}

impl Effect {
    fn new(sample_rate: u32) -> Self {
        let len = sample_rate as usize * 2 + 1;
        Self {
            active: false,
            config: EffectConfig::default(),
            buffer: vec![[0.0; 2]; len].into_boxed_slice(),
            tags: vec![0; len].into_boxed_slice(),
            epoch: 1,
            cursor: 0,
            filter: [0.0; 2],
            routes: Routes::default(),
            controls: [None; 16],
            held: [0.0; 2],
            phase: 0.0,
            observed: None,
        }
    }
    fn reset(&mut self) {
        self.active = false;
        self.epoch = self.epoch.wrapping_add(1);
        self.cursor = 0;
        self.filter = [0.0; 2];
        self.routes = Routes::default();
        self.controls.fill(None);
        self.held = [0.0; 2];
        self.phase = 0.0;
        self.observed = None;
    }
    fn set_control(&mut self, parameter: Parameter, control: Automation) {
        match parameter {
            Parameter::Feedback => {
                self.config.room_size = None;
                self.controls[11] = None;
            }
            Parameter::RoomSize => self.controls[1] = None,
            Parameter::Mix => {
                self.config.dry = None;
                self.config.wet1 = None;
                self.config.wet2 = 0.0;
                self.controls[13..16].fill(None);
            }
            _ => {}
        }
        self.controls[parameter.index(true)] = Some(control);
    }
    fn delayed(&self, offset: usize) -> [f64; 2] {
        let index = (self.cursor + self.buffer.len() - offset.min(self.buffer.len() - 1))
            % self.buffer.len();
        if self.tags[index] == self.epoch {
            self.buffer[index]
        } else {
            [0.0; 2]
        }
    }
    #[cfg(test)]
    fn sample(
        &mut self,
        input: [f64; 2],
        position: f64,
        seconds: f64,
        rate: f64,
        bpm: f64,
    ) -> [f64; 2] {
        self.sample_modulated(input, position, seconds, rate, bpm, [0.0; 2])
    }
    fn parameter_values(&self) -> [f64; 16] {
        [
            self.config.cutoff,
            self.config.feedback,
            self.config.mix,
            self.config.time,
            self.config.gain,
            self.config.pan,
            self.config.sample_rate,
            self.config.bit_depth,
            self.config.drive,
            self.config.pregain,
            self.config.postgain,
            self.config.room_size.unwrap_or(self.config.feedback / 0.98),
            self.config.damping,
            self.config.dry.unwrap_or(1.0 - self.config.mix),
            self.config.wet1.unwrap_or(self.config.mix),
            self.config.wet2,
        ]
    }
    fn sample_modulated(
        &mut self,
        input: [f64; 2],
        position: f64,
        seconds: f64,
        rate: f64,
        bpm: f64,
        modulation: [f64; 2],
    ) -> [f64; 2] {
        let mut values = self.parameter_values();
        for (value, control) in values.iter_mut().zip(self.controls.iter_mut()) {
            if let Some(control) = control {
                *value = control.value_with_tempo(position, seconds, bpm);
            }
        }
        values[4] = (values[4] + modulation[0]).clamp(0.0, 1.0);
        values[5] = (values[5] + modulation[1]).clamp(-1.0, 1.0);
        let [
            cutoff,
            feedback,
            mix,
            time,
            gain,
            pan,
            sample_rate,
            bit_depth,
            drive,
            pregain,
            postgain,
            room_size,
            damping,
            mut dry,
            mut wet1,
            wet2,
        ] = values;
        if self.config.dry.is_none() && self.controls[13].is_none() {
            dry = 1.0 - mix;
        }
        if self.config.wet1.is_none() && self.controls[14].is_none() {
            wet1 = mix;
        }
        let feedback = if self.config.room_size.is_some() || self.controls[11].is_some() {
            room_size * 0.98
        } else {
            feedback
        };
        self.observed = Some([
            cutoff,
            feedback,
            mix,
            time,
            gain,
            pan,
            sample_rate,
            bit_depth,
            drive,
            pregain,
            postgain,
            room_size,
            damping,
            dry,
            wet1,
            wet2,
        ]);
        if matches!(self.config.kind, EffectKind::Bus) {
            return [
                input[0] * gain * ((pan + 1.0) * FRAC_PI_4).cos(),
                input[1] * gain * ((pan + 1.0) * FRAC_PI_4).sin(),
            ];
        }
        let wet = match self.config.kind {
            EffectKind::Bus => unreachable!("buses bypass effect processing"),
            EffectKind::Delay => self.delayed((time * rate).round().max(1.0) as usize),
            EffectKind::Reverb => {
                let mut wet = [0.0; 2];
                for (index, time) in [0.0297, 0.0371, 0.0411, 0.0437].iter().enumerate() {
                    let delayed = self.delayed((time * rate).round() as usize);
                    wet[0] += delayed[index % 2] * 0.25;
                    wet[1] += delayed[(index + 1) % 2] * 0.25;
                }
                if damping > 0.0 {
                    for (state, sample) in self.filter.iter_mut().zip(wet) {
                        *state += (1.0 - damping * 0.9) * (sample - *state);
                    }
                    self.filter
                } else {
                    self.filter = wet;
                    wet
                }
            }
            EffectKind::Filter => {
                let coefficient = 1.0 - (-TAU * cutoff.min(rate * 0.45) / rate).exp();
                for channel in 0..2 {
                    self.filter[channel] += coefficient * (input[channel] - self.filter[channel]);
                }
                self.filter
            }
            EffectKind::Distortion => {
                input.map(|sample| (sample * drive * pregain).tanh() * postgain)
            }
            EffectKind::BitCrusher => {
                self.phase += sample_rate;
                if self.phase >= 1.0 {
                    self.phase -= 1.0;
                    let steps = (bit_depth * 16.0).powi(2);
                    self.held = input.map(|sample| (sample * steps).floor() / steps);
                }
                self.held
            }
        };
        self.buffer[self.cursor] = [input[0] + wet[0] * feedback, input[1] + wet[1] * feedback];
        self.tags[self.cursor] = self.epoch;
        self.cursor = (self.cursor + 1) % self.buffer.len();
        let balance = if pan == 0.0 {
            [1.0; 2]
        } else {
            [
                ((pan + 1.0) * FRAC_PI_4).cos(),
                ((pan + 1.0) * FRAC_PI_4).sin(),
            ]
        };
        [0, 1].map(|channel| {
            let output = if matches!(self.config.kind, EffectKind::Reverb) {
                input[channel] * dry + wet[channel] * wet1 + wet[1 - channel] * wet2
            } else {
                input[channel] * (1.0 - mix) + wet[channel] * mix
            };
            output * gain * balance[channel]
        })
    }
}

pub struct Engine {
    sample_tickets: [u64; MAX_SYNTHS],
    callback_epochs: [u64; MAX_SYNTHS],
    callback_epoch: u64,
    sample_rate: f64,
    bpm: f64,
    whole_notes: f64,
    seconds: f64,
    root: u8,
    scale: Scale,
    base_scale: Scale,
    tuning: Tuning,
    quantize: f64,
    pub running: bool,
    pub volume: f64,
    synths: Box<[SynthSlot; MAX_SYNTHS]>,
    extra_controls: Box<[[Option<Automation>; 15]; MAX_SYNTHS]>,
    effects: Box<[Effect; MAX_EFFECTS]>,
    effect_order: [usize; MAX_EFFECTS],
    sequences: Box<[Option<ScheduledSequence>; MAX_SEQUENCES]>,
    events: Box<[Option<NoteEvent>; MAX_SEQUENCES + MAX_SYNTHS]>,
    sequence_order: [usize; MAX_SEQUENCES],
    sequence_count: usize,
    offset: i32,
    harmony_octave: i32,
    signals: crate::signals::SignalBank,
    patterns: crate::live_patterns::Bank,
    voice_controls: crate::voices::Bank,
    signal_error: bool,
    analysis: crate::analysis::Bank,
    inspections: crate::inspection::Bank,
    signal_routes: Box<[Option<(usize, SequenceTarget, f64)>]>,
}

impl Engine {
    pub fn new(sample_rate: u32) -> Result<Self, String> {
        if !(8_000..=384_000).contains(&sample_rate) {
            return Err("Sample rate must be from 8000 to 384000 Hz".into());
        }
        let synths = (0..MAX_SYNTHS)
            .map(|_| SynthSlot::default())
            .collect::<Vec<_>>()
            .into_boxed_slice()
            .try_into()
            .map_err(|_| "Cannot initialize the fixed synth slots")?;
        let sequences = (0..MAX_SEQUENCES)
            .map(|_| None)
            .collect::<Vec<_>>()
            .into_boxed_slice()
            .try_into()
            .map_err(|_| "Cannot initialize the fixed sequence slots")?;
        let extra_controls = (0..MAX_SYNTHS)
            .map(|_| [None; 15])
            .collect::<Vec<_>>()
            .into_boxed_slice()
            .try_into()
            .map_err(|_| "Cannot initialize extended synth controls")?;
        let events = (0..MAX_SEQUENCES + MAX_SYNTHS)
            .map(|_| None)
            .collect::<Vec<_>>()
            .into_boxed_slice()
            .try_into()
            .map_err(|_| "Cannot initialize the fixed note events")?;
        let effects = (0..MAX_EFFECTS)
            .map(|_| Effect::new(sample_rate))
            .collect::<Vec<_>>()
            .into_boxed_slice()
            .try_into()
            .map_err(|_| "Cannot initialize the fixed effect slots")?;
        Ok(Self {
            callback_epochs: [0; MAX_SYNTHS],
            sample_tickets: [0; MAX_SYNTHS],
            callback_epoch: 0,
            sample_rate: f64::from(sample_rate),
            bpm: 120.0,
            whole_notes: 0.0,
            seconds: 0.0,
            root: 48,
            scale: Scale::Minor,
            base_scale: Scale::Minor,
            tuning: Tuning::Et,
            quantize: 0.0,
            running: true,
            volume: 0.8,
            synths,
            extra_controls,
            effects,
            effect_order: std::array::from_fn(|index| index),
            sequences,
            events,
            sequence_order: [0; MAX_SEQUENCES],
            sequence_count: 0,
            offset: 0,
            harmony_octave: 0,
            signals: crate::signals::SignalBank::new(sample_rate),
            patterns: crate::live_patterns::Bank::new(),
            voice_controls: crate::voices::Bank::new(),
            signal_error: false,
            analysis: crate::analysis::Bank::default(),
            inspections: crate::inspection::Bank::default(),
            signal_routes: vec![None; crate::signals::MAX_SIGNALS].into_boxed_slice(),
        })
    }
    pub fn position(&self) -> f64 {
        self.whole_notes
    }
    pub fn seconds(&self) -> f64 {
        self.seconds
    }
    pub fn bpm(&self) -> f64 {
        self.bpm
    }
    fn start_at(&self) -> f64 {
        quantized(self.whole_notes, self.quantize)
    }
    pub fn emergency_stop(&mut self) {
        self.callback_epochs.fill(0);
        self.sample_tickets.fill(0);
        self.analysis.reset();
        self.inspections.reset();
        self.signal_routes.fill(None);
        self.signals.reset();
        self.patterns.reset();
        self.voice_controls.reset();
        for synth in self.synths.iter_mut() {
            synth.soundfont = None;
            synth.waiting_samples = false;
            synth.pending = None;
            synth.voices.fill(Voice::default());
            synth.routes = Routes::default();
            synth.controls.fill(None);
            synth.sampled = [0.0, 1.0, 1.0, 0.0];
            synth.filter = [[0.0; 4]; 2];
            synth.samples.fill(None);
        }
        for controls in self.extra_controls.iter_mut() {
            controls.fill(None);
        }
        for effect in self.effects.iter_mut() {
            effect.reset();
        }
        self.sequences.fill(None);
        self.sequence_count = 0;
        self.offset = 0;
        self.harmony_octave = 0;
        self.effect_order = std::array::from_fn(|index| index);
    }
    pub fn reset(&mut self) {
        self.emergency_stop();
        for synth in self.synths.iter_mut() {
            synth.reset(SynthConfig::default());
        }
        self.bpm = 120.0;
        self.whole_notes = 0.0;
        self.seconds = 0.0;
        self.root = 48;
        self.scale = Scale::Minor;
        self.base_scale = Scale::Minor;
        self.tuning = Tuning::Et;
        self.quantize = 0.0;
        self.running = true;
    }
    fn add_sequence(
        &mut self,
        target: SequenceTarget,
        schedule: Schedule,
        body: SequenceBody,
    ) -> Result<(), &'static str> {
        schedule.validate()?;
        target.validate()?;
        if !matches!(
            (&body, target),
            (
                SequenceBody::Notes(_),
                SequenceTarget::Note { .. }
                    | SequenceTarget::Trigger { .. }
                    | SequenceTarget::Notef { .. }
                    | SequenceTarget::Notec { .. }
                    | SequenceTarget::Tidal { .. }
                    | SequenceTarget::Step { .. }
                    | SequenceTarget::Rate { .. }
                    | SequenceTarget::Pickplay { .. }
            ) | (SequenceBody::Chords(_), SequenceTarget::Chord { .. })
                | (SequenceBody::Harmony(_), SequenceTarget::Harmony)
                | (
                    SequenceBody::Values(_),
                    SequenceTarget::Param { .. } | SequenceTarget::Voice { .. }
                )
        ) {
            return Err("Sequence body does not match its target");
        }
        let index = self
            .sequences
            .iter()
            .position(|entry| {
                entry.as_ref().is_some_and(|entry| {
                    entry.target == target && entry.clock.number == schedule.number
                })
            })
            .or_else(|| self.sequences.iter().position(Option::is_none))
            .ok_or("At most 64 audio sequences; clear a sequence to reclaim it")?;
        if self.sequences[index].is_none() {
            self.sequence_order[self.sequence_count] = index;
            self.sequence_count += 1;
        }
        self.sequences[index] = Some(ScheduledSequence {
            target,
            clock: SequenceClock::new(schedule, self.whole_notes, self.seconds, self.quantize),
            body,
        });
        Ok(())
    }
    fn clear_sequences(&mut self, target: SequenceTarget) -> Result<(), &'static str> {
        for entry in self.sequences.iter_mut() {
            if entry
                .as_ref()
                .is_some_and(|entry| target.matches(entry.target))
            {
                *entry = None;
            }
        }
        self.prune_sequence_order();
        self.patterns.detach(target, None)
    }
    fn prune_sequence_order(&mut self) {
        let mut count = 0;
        for old in 0..self.sequence_count {
            let index = self.sequence_order[old];
            if self.sequences[index].is_some() {
                self.sequence_order[count] = index;
                count += 1;
            }
        }
        self.sequence_count = count;
    }
    // Keep large pattern temporaries out of the common callback dispatch frame.
    #[inline(never)]
    fn add_note_sequence(
        &mut self,
        pattern: &Sequence,
        target: SequenceTarget,
        schedule: Schedule,
    ) -> Result<(), &'static str> {
        self.patterns.bind(
            target,
            schedule.number,
            pattern.binding,
            (1, pattern.note_count),
        )?;
        if let Some(signal) = pattern.signal {
            let (min, max) = match target {
                SequenceTarget::Notef { .. } => (20.0, 10000.0),
                _ => signal.limits,
            };
            self.signals.bind_source(signal, min, max)?;
        }
        self.add_sequence(
            target,
            schedule,
            SequenceBody::Notes(RunningSequence {
                tidal: crate::tidal::Cursor::default(),
                pattern: *pattern,
                note_index: 0,
                phase: 0.0,
                duration_index: 0,
                started_seconds: self.seconds,
                signal_state: SignalState::new(self.seconds),
                current: [0.0; MAX_VOICES],
                random: crate::random::State::new(&pattern.random),
            }),
        )
    }

    #[inline(never)]
    fn add_chord_sequence(
        &mut self,
        id: usize,
        pattern: &ChordPattern,
        schedule: Schedule,
    ) -> Result<(), &'static str> {
        self.patterns.bind(
            SequenceTarget::Chord { id },
            schedule.number,
            pattern.binding,
            (self.synths[id].config.voices, pattern.count),
        )?;
        if let Some(signal) = pattern.signals {
            self.signals
                .bind_source(signal, signal.limits.0, signal.limits.1)?;
        }
        self.add_sequence(
            SequenceTarget::Chord { id },
            schedule,
            SequenceBody::Chords(RunningChords {
                pattern: *pattern,
                index: 0,
                rhythm: 0,
                signal_state: SignalState::new(self.seconds),
                current: [0.0; MAX_VOICES],
                random: crate::random::State::new(&pattern.random),
            }),
        )
    }

    #[inline(never)]
    fn add_harmony_sequence(
        &mut self,
        pattern: &HarmonyPattern,
        schedule: Schedule,
    ) -> Result<(), &'static str> {
        self.add_sequence(
            SequenceTarget::Harmony,
            schedule,
            SequenceBody::Harmony(RunningHarmony {
                pattern: *pattern,
                index: 0,
                rhythm: 0,
            }),
        )
    }

    #[inline(never)]
    fn apply_voice_parameter(
        &mut self,
        id: usize,
        voice: usize,
        parameter: Parameter,
        control: &Control,
    ) -> Result<(), &'static str> {
        SequenceTarget::Voice {
            id,
            voice,
            parameter,
        }
        .validate()?;
        if voice >= self.synths[id].config.voices {
            return Err("Voice exceeds the instrument's configured count");
        }
        let target = SequenceTarget::Voice {
            id,
            voice,
            parameter,
        };
        // Envelope sources use samples; the voice bank validates their converted output each frame.
        if !parameter.voice_time() {
            let (min, max) = parameter.voice_bounds()?;
            match control {
                Control::Signal(signal) => self.signals.bind_source(*signal, min, max)?,
                Control::Pattern(pattern) => {
                    if let Some(signal) = pattern.signal {
                        self.signals.bind_source(signal, min, max)?;
                    }
                }
                _ => {}
            }
        }
        if let Control::Pattern(pattern) = control {
            if pattern.note_triggered {
                return Err("Voice sequences require timed property events");
            }
            self.patterns.bind(
                target,
                pattern.schedule.number,
                pattern.binding,
                (1, pattern.value_count),
            )?;
            return self.add_sequence(
                target,
                pattern.schedule,
                SequenceBody::Values(ValueSequence::new(*pattern)),
            );
        }
        if matches!(control, Control::Fade { .. }) {
            self.control_sequences(target, None, SequenceAction::Stop, 0.0)?;
        }
        self.voice_controls
            .set(id, voice, parameter, control, self.seconds)?;
        match parameter {
            Parameter::Cutoff => self.synths[id].voices[voice].cutoff_v = None,
            Parameter::Q => self.synths[id].voices[voice].q_v = None,
            _ => {}
        }
        Ok(())
    }
    #[inline(never)]
    fn apply_parameter(
        &mut self,
        id: usize,
        effect: bool,
        parameter: Parameter,
        control: &Control,
    ) -> Result<(), &'static str> {
        if let Control::Pattern(pattern) = control {
            self.patterns.bind(
                SequenceTarget::Param {
                    id,
                    effect,
                    parameter,
                },
                pattern.schedule.number,
                pattern.binding,
                (1, pattern.value_count),
            )?;
        }
        let (min, max) = if !effect && matches!(parameter, Parameter::Cutoff | Parameter::Q) {
            (0.0, 1.0)
        } else {
            parameter.bounds()
        };
        match control {
            Control::Signal(signal) => self.signals.bind_source(*signal, min, max)?,
            Control::Pattern(pattern) => {
                if let Some(signal) = pattern.signal {
                    self.signals.bind_source(signal, min, max)?;
                }
            }
            _ => {}
        }
        if let Control::Pattern(pattern) = control {
            self.add_sequence(
                SequenceTarget::Param {
                    id,
                    effect,
                    parameter,
                },
                pattern.schedule,
                SequenceBody::Values(ValueSequence::new(*pattern)),
            )?;
            return Ok(());
        }
        let mut automation = Automation::new_ref(control, self.whole_notes)?;
        if matches!(automation.source, AutomationSource::Fade { .. }) {
            automation.started_seconds = Some(self.seconds);
            self.control_sequences(
                SequenceTarget::Param {
                    id,
                    effect,
                    parameter,
                },
                None,
                SequenceAction::Stop,
                0.0,
            )?;
        }
        self.set_parameter_automation(id, effect, parameter, automation);
        Ok(())
    }
    fn set_parameter_automation(
        &mut self,
        id: usize,
        effect: bool,
        parameter: Parameter,
        automation: Automation,
    ) {
        let index = parameter.index(effect);
        if effect {
            self.effects[id].set_control(parameter, automation);
        } else {
            if let AutomationSource::Value(value) = automation.source {
                if index >= 16 {
                    *self.synths[id].extra_parameter_value(index - 16) = value;
                } else if (10..14).contains(&index) {
                    self.synths[id].sampled[index - 10] = value;
                }
            }
            if matches!(
                parameter,
                Parameter::Cutoff
                    | Parameter::Q
                    | Parameter::FilterMult
                    | Parameter::CutoffV
                    | Parameter::QV
            ) && !self.synths[id].config.filter_locked
            {
                self.synths[id].enable_filter(parameter);
            }
            let target = if index < 16 {
                &mut self.synths[id].controls[index]
            } else {
                &mut self.extra_controls[id][index - 16]
            };
            *target = Some(automation);
        }
    }

    fn control_sequences(
        &mut self,
        target: SequenceTarget,
        number: Option<u8>,
        action: SequenceAction,
        delay: f64,
    ) -> Result<(), &'static str> {
        target.validate()?;
        Schedule {
            number: number.unwrap_or(0),
            delay,
        }
        .validate()?;
        let mut found = false;
        for entry in self.sequences.iter_mut() {
            if let Some(sequence) = entry
                && target.matches(sequence.target)
                && number.is_none_or(|number| sequence.clock.number == number)
            {
                found = true;
                match action {
                    SequenceAction::Stop => sequence.clock.running = false,
                    SequenceAction::Start => {
                        sequence
                            .clock
                            .start(delay, self.whole_notes, self.seconds, self.quantize)
                    }
                    SequenceAction::Clear => *entry = None,
                }
            }
        }
        if !found && number.is_some() {
            return Err("Sequence does not exist");
        }
        if matches!(action, SequenceAction::Clear) {
            self.prune_sequence_order();
            self.patterns.detach(target, number)?;
        }
        if let SequenceTarget::Synth { id } = target
            && matches!(action, SequenceAction::Stop | SequenceAction::Clear)
        {
            self.synths[id].pending = None;
            if number.is_none()
                && (matches!(self.synths[id].config.instrument, Instrument::Sine)
                    || self.synths[id].samples[0].is_some() && self.synths[id].playback.loops > 0.0)
            {
                for voice in &mut self.synths[id].voices {
                    if voice.active {
                        voice.stop();
                    }
                }
            }
        }
        Ok(())
    }

    pub fn apply(&mut self, command: AudioCommand) -> Result<(), &'static str> {
        self.apply_ref(&command)
    }

    pub fn apply_ref(&mut self, command: &AudioCommand) -> Result<(), &'static str> {
        self.patterns.callbacks.get_mut().context(
            crate::signals::SignalTime {
                position: self.whole_notes,
                seconds: self.seconds,
                quantize: self.quantize,
            },
            self.bpm,
            self.callback_epochs,
        );
        match *command {
            AudioCommand::CallbackDefine {
                id,
                ref program,
                recurring,
                run,
            } => {
                self.patterns
                    .callbacks
                    .get_mut()
                    .define(id, program, recurring)?;
                if run {
                    self.patterns
                        .callbacks
                        .get_mut()
                        .execute(id, [0.0, 1.0, 0.0], &[]);
                    self.drain_callbacks();
                }
            }
            AudioCommand::CallbackSchedule { id, ref timings } => {
                self.patterns.callbacks.get_mut().schedule(id, timings)?
            }
            AudioCommand::CallbackControl { id, action } => {
                self.patterns.callbacks.get_mut().control(id, action)?
            }
            AudioCommand::PatternFilter { id, callback } => {
                self.patterns.add_filter(id, callback)?
            }
            AudioCommand::Performance {
                id,
                degrees,
                count,
                kind,
                velocity,
                duration,
            } => {
                self.synths[id].pending = Some(PendingChord {
                    degrees,
                    count,
                    kind,
                    velocity,
                    at: self.start_at(),
                    gate: Some(duration * 240.0 / self.bpm),
                });
            }
            AudioCommand::PatternCreate { id, ref initial } => self.patterns.create(id, initial)?,
            AudioCommand::PatternOperation {
                id,
                operation,
                ref data,
            } => self.patterns.apply(id, operation, data.as_deref())?,
            AudioCommand::PatternSequence {
                id,
                kind,
                ref sequence,
            } => self.patterns.sequence(
                id,
                kind,
                sequence,
                crate::signals::SignalTime {
                    position: self.whole_notes,
                    seconds: self.seconds,
                    quantize: self.quantize,
                },
            )?,
            AudioCommand::PatternRelease { ref ids } => {
                for id in ids.iter() {
                    self.patterns.release(*id)?;
                }
            }
            AudioCommand::Modulate {
                id,
                target,
                scale,
                connect,
            } => {
                target.validate()?;
                if let SequenceTarget::Signal {
                    id: destination,
                    parameter,
                } = target
                {
                    return self.signals.modulate(id, destination, parameter, connect);
                }
                if !scale.is_finite()
                    || !(1.0..=2.0).contains(&scale)
                    || !matches!(target, SequenceTarget::Param { effect, parameter, .. }
                        if matches!(parameter, Parameter::Gain | Parameter::Pan) ||
                           !effect && matches!(parameter, Parameter::Frequency))
                {
                    return Err("Unsupported signal connection target");
                }
                self.signals.bind(id, -1000000.0, 1000000.0)?;
                if let Some(route) = self
                    .signal_routes
                    .iter_mut()
                    .find(|route| route.is_some_and(|route| route.0 == id && route.1 == target))
                {
                    *route = connect.then_some((id, target, scale));
                } else if connect {
                    *self
                        .signal_routes
                        .iter_mut()
                        .find(|route| route.is_none())
                        .ok_or("At most 64 signal connections are supported")? =
                        Some((id, target, scale));
                }
            }
            AudioCommand::SignalCreate { id, signal, custom } => {
                if custom {
                    self.signals.create_custom(id, signal, self.seconds)?;
                } else {
                    self.signals.create(id, signal, self.seconds)?;
                }
            }
            AudioCommand::SignalBounds { id, signal } => self.signals.expand(id, signal)?,
            AudioCommand::SignalRelease { id } => {
                for parameter in 0..crate::custom::MAX_INPUTS {
                    self.patterns.detach(
                        SequenceTarget::Signal {
                            id,
                            parameter: parameter as u8,
                        },
                        None,
                    )?;
                }
                self.signals.release_custom(id)?;
            }
            AudioCommand::SignalUpdate {
                id,
                ref signal,
                parameter,
                ref control,
            } => {
                let bounds = signal
                    .parameter_bounds(parameter)
                    .ok_or("Signal parameter does not exist")?;
                let target = SequenceTarget::Signal { id, parameter };
                self.patterns.set_limits(target, bounds)?;
                if let Control::Pattern(pattern) = control {
                    let binding = crate::live_patterns::Binding {
                        limits: bounds,
                        ..pattern.binding
                    };
                    self.patterns.bind(
                        target,
                        pattern.schedule.number,
                        binding,
                        (1, pattern.value_count),
                    )?;
                }
                self.signals.update_ref(
                    id,
                    signal,
                    parameter,
                    control,
                    crate::signals::SignalTime {
                        position: self.whole_notes,
                        seconds: self.seconds,
                        quantize: self.quantize,
                    },
                )?;
            }
            AudioCommand::Clear => {
                let pending = self.inspections.pending;
                self.emergency_stop();
                for request in pending.into_iter().flatten() {
                    self.inspections.publish(crate::inspection::Sample {
                        request: request.request,
                        seconds: self.seconds,
                        ..Default::default()
                    });
                }
            }
            AudioCommand::Inspect(request) => self.inspections.request(request)?,
            AudioCommand::Analyze { source, window } => self.analysis.configure(source, window)?,
            AudioCommand::Fft(config) => self
                .analysis
                .configure_fft(config, self.sample_rate as u32)?,
            AudioCommand::FftStop => self.analysis.stop_fft(),
            AudioCommand::Tempo(bpm) => self.bpm = bpm,
            AudioCommand::Root(root) => self.root = root,
            AudioCommand::Scale(scale) => {
                self.scale = scale;
                self.base_scale = scale;
            }
            AudioCommand::Tuning(tuning) => self.tuning = tuning,
            AudioCommand::Degree(value) => {
                (self.offset, self.harmony_octave, self.scale) = value.resolve(self.base_scale);
            }
            AudioCommand::Quantize(quantize) => self.quantize = quantize,
            AudioCommand::Transport(running) => self.running = running,
            AudioCommand::Volume(volume) => self.volume = volume,
            AudioCommand::Create { id, config } => {
                self.sample_tickets[id] = 0;
                self.callback_epoch = self.callback_epoch.wrapping_add(1).max(1);
                self.callback_epochs[id] = self.callback_epoch;
                if let Some(signal) = config.custom_signal {
                    self.signals.check_custom(signal)?;
                }
                self.analysis.clear_source(id, false);
                self.inspections.invalidate(id, false);
                self.clear_sequences(SequenceTarget::Synth { id })?;
                self.voice_controls.clear_synth(id);
                self.extra_controls[id].fill(None);
                self.synths[id].reset(config);
            }
            AudioCommand::SynthSetting { id, setting } => {
                let synth = self
                    .synths
                    .get_mut(id)
                    .ok_or("Synth setting target is outside the native slots")?;
                match setting {
                    SynthSetting::Waveform(waveform) => synth.config.waveform = waveform,
                    SynthSetting::Octave(octave) if (-8..=8).contains(&octave) => {
                        synth.config.octave = octave
                    }
                    SynthSetting::Filter(filter) => {
                        synth.config.filter = filter;
                        synth.filter_per_note = false;
                        if filter && synth.config.filter_model == 0 {
                            synth.config.filter_model = 3;
                        }
                        synth.config.filter_locked = true;
                        synth.filter = [[0.0; 4]; 2];
                        for voice in &mut synth.voices {
                            voice.filter = [0.0; 4];
                        }
                    }
                    SynthSetting::FilterMode(mode) if mode <= 3 => synth.config.filter_mode = mode,
                    SynthSetting::Spread(value)
                        if value.is_finite() && (0.0..=1.0).contains(&value) =>
                    {
                        synth.config.spread = value;
                        self.voice_controls.clear_pan(id);
                        for voice in 0..MAX_VOICES {
                            self.control_sequences(
                                SequenceTarget::Voice {
                                    id,
                                    voice,
                                    parameter: Parameter::Pan,
                                },
                                None,
                                SequenceAction::Stop,
                                0.0,
                            )?;
                        }
                    }
                    SynthSetting::FilterModel(model) if model <= 4 => {
                        synth.filter_per_note = false;
                        synth.config.filter_model = model;
                        synth.config.filter = model != 0;
                        synth.config.filter_locked = true;
                        synth.filter = [[0.0; 4]; 2];
                        for voice in &mut synth.voices {
                            voice.filter = [0.0; 4];
                        }
                    }
                    SynthSetting::Antialias(value) => synth.config.antialias = value,
                    SynthSetting::UseAdsr(value) => synth.config.use_adsr = value,
                    SynthSetting::Shape(value) => synth.config.shape = value,
                    _ => return Err("Synth setting is outside its native range"),
                }
            }
            AudioCommand::Sample { id, ref data } => {
                self.synths[id].samples[0] = Some(data.clone())
            }
            AudioCommand::Soundfont { id, ref data } => {
                if id >= MAX_SYNTHS {
                    return Err("Soundfont instrument is outside its native range");
                }
                let synth = &mut self.synths[id];
                synth.voices.fill(Voice::default());
                synth.pending = None;
                synth.samples.fill(None);
                synth.soundfont = data.clone();
                synth.waiting_samples = data.is_none();
                self.sample_tickets[id] = 0;
            }
            AudioCommand::SampleTicket { id, ticket } => {
                if id >= MAX_SYNTHS || ticket == 0 {
                    return Err("Invalid remote sample ticket");
                }
                self.sample_tickets[id] = ticket;
                self.synths[id].waiting_samples = true;
            }
            AudioCommand::RemoteSampleSlot {
                id,
                index,
                ticket,
                ref data,
            } => {
                if id >= MAX_SYNTHS || index >= 8 {
                    return Err("Invalid remote sample slot");
                }
                if ticket != 0 && self.sample_tickets[id] == ticket {
                    self.synths[id].samples[index] = Some(data.clone());
                    if index == 0 {
                        self.synths[id].waiting_samples = false;
                    }
                }
            }
            AudioCommand::SampleSlot {
                id,
                index,
                ref data,
            } => {
                if id >= MAX_SYNTHS || index >= 8 {
                    return Err("Sample slot is outside the native bank");
                }
                self.synths[id].samples[index] = Some(data.clone());
            }
            AudioCommand::Note { id, degree } => {
                let mut degrees = [0.0; MAX_VOICES];
                degrees[0] = f64::from(degree);
                self.synths[id].pending = Some(PendingChord {
                    gate: None,
                    degrees,
                    kind: PitchKind::Degree,
                    count: 1,
                    at: self.start_at(),
                    velocity: 1.0,
                });
            }
            AudioCommand::Chord { id, degrees, count } => {
                self.synths[id].pending = Some(PendingChord {
                    gate: None,
                    degrees: degrees.map(f64::from),
                    kind: PitchKind::Degree,
                    count,
                    at: self.start_at(),
                    velocity: 1.0,
                });
            }
            AudioCommand::Trigger { id, velocity } => {
                self.synths[id].pending = Some(PendingChord {
                    gate: None,
                    degrees: [0.0; MAX_VOICES],
                    kind: PitchKind::Degree,
                    count: 1,
                    at: self.start_at(),
                    velocity,
                });
            }
            AudioCommand::PitchNote { id, value, kind } => {
                let mut degrees = [0.0; MAX_VOICES];
                degrees[0] = value;
                self.synths[id].pending = Some(PendingChord {
                    gate: None,
                    degrees,
                    kind,
                    count: 1,
                    at: self.start_at(),
                    velocity: 1.0,
                });
            }
            AudioCommand::ChordSequence {
                id,
                ref pattern,
                schedule,
            } => {
                self.add_chord_sequence(id, pattern, schedule)?;
            }
            AudioCommand::Harmony {
                ref pattern,
                schedule,
            } => {
                self.add_harmony_sequence(pattern, schedule)?;
            }
            AudioCommand::Sequence {
                id: _,
                ref pattern,
                target,
                schedule,
            } => {
                self.add_note_sequence(pattern, target, schedule)?;
            }
            AudioCommand::Stop { id } => {
                self.control_sequences(
                    SequenceTarget::Synth { id },
                    None,
                    SequenceAction::Stop,
                    0.0,
                )?;
            }
            AudioCommand::SequenceControl {
                target,
                number,
                action,
                delay,
            } => {
                if let SequenceTarget::Pattern { id, operation, .. } = target {
                    self.patterns.control(
                        id,
                        operation,
                        number,
                        action,
                        delay,
                        crate::signals::SignalTime {
                            position: self.whole_notes,
                            seconds: self.seconds,
                            quantize: self.quantize,
                        },
                    )?;
                } else if matches!(target, SequenceTarget::Signal { .. }) {
                    self.signals.control(
                        target,
                        number,
                        action,
                        delay,
                        crate::signals::SignalTime {
                            position: self.whole_notes,
                            seconds: self.seconds,
                            quantize: self.quantize,
                        },
                    )?;
                    if matches!(action, SequenceAction::Clear) {
                        self.patterns.detach(target, number)?;
                    }
                } else {
                    self.control_sequences(target, number, action, delay)?;
                }
            }
            AudioCommand::Dispose { id } => {
                self.sample_tickets[id] = 0;
                self.callback_epochs[id] = 0;
                self.analysis.clear_source(id, false);
                self.inspections.invalidate(id, false);
                for route in &mut self.signal_routes {
                    if route.is_some_and(|route| matches!(route.1,SequenceTarget::Param { id: target, effect: false, .. } if target == id)) { *route = None; }
                }
                self.clear_sequences(SequenceTarget::Synth { id })?;
                self.synths[id].reset(SynthConfig::default());
                self.extra_controls[id].fill(None);
                self.voice_controls.clear_synth(id);
            }
            AudioCommand::VoiceParam {
                id,
                voice,
                parameter,
                ref control,
            } => self.apply_voice_parameter(id, voice, parameter, control)?,
            AudioCommand::Param {
                id,
                effect,
                parameter,
                ref control,
            } => {
                self.apply_parameter(id, effect, parameter, control)?;
            }
            AudioCommand::Effect { id, config } => {
                self.analysis.clear_source(id, true);
                self.inspections.invalidate(id, true);
                self.clear_sequences(SequenceTarget::Effect { id })?;
                self.effects[id].reset();
                self.effects[id].active = true;
                self.effects[id].config = config;
            }
            AudioCommand::EffectStop { id } => {
                self.analysis.clear_source(id, true);
                self.inspections.invalidate(id, true);
                for route in &mut self.signal_routes {
                    if route.is_some_and(|route| matches!(route.1,SequenceTarget::Param { id: target, effect: true, .. } if target == id)) { *route = None; }
                }
                self.clear_sequences(SequenceTarget::Effect { id })?;
                self.effects[id].reset();
                for synth in self.synths.iter_mut() {
                    synth.routes.retire(id);
                }
                for effect in self.effects.iter_mut() {
                    effect.routes.retire(id);
                }
                self.effect_order =
                    effect_order(&std::array::from_fn(|index| self.effects[index].routes))?;
            }
            AudioCommand::Connect {
                id,
                effect,
                destination,
                gain,
            } => {
                if effect {
                    let previous = self.effects[id].routes;
                    self.effects[id].routes.connect(destination, gain);
                    match effect_order(&std::array::from_fn(|index| self.effects[index].routes)) {
                        Ok(order) => self.effect_order = order,
                        Err(error) => {
                            self.effects[id].routes = previous;
                            return Err(error);
                        }
                    }
                } else {
                    self.synths[id].routes.connect(destination, gain);
                }
            }
            AudioCommand::Disconnect { id, effect } => {
                if effect {
                    self.effects[id].routes.clear();
                    self.effect_order =
                        effect_order(&std::array::from_fn(|index| self.effects[index].routes))?;
                } else {
                    self.synths[id].routes.clear();
                }
            }
        }
        Ok(())
    }
    pub fn next_frame(&mut self) -> [f32; 2] {
        if !self.running {
            self.capture_inspections();
            return [0.0; 2];
        }
        self.patterns.callbacks.get_mut().begin(
            crate::signals::SignalTime {
                position: self.whole_notes,
                seconds: self.seconds,
                quantize: self.quantize,
            },
            self.bpm,
            self.callback_epochs,
        );
        self.patterns.callbacks.get_mut().tick();
        self.drain_callbacks();
        if self
            .patterns
            .tick(self.whole_notes, self.seconds, self.bpm, self.quantize)
            .is_err()
        {
            self.emergency_stop();
            self.signal_error = true;
            return [0.0; 2];
        }
        if self
            .signals
            .tick_with_patterns(
                self.whole_notes,
                self.seconds,
                self.bpm,
                self.quantize,
                Some(&self.patterns),
            )
            .is_err()
        {
            self.emergency_stop();
            self.signal_error = true;
            return [0.0; 2];
        }
        let snapshot = self.signals.snapshot();
        if self
            .voice_controls
            .tick(snapshot, self.whole_notes, self.seconds, self.bpm)
            .is_err()
        {
            self.emergency_stop();
            self.signal_error = true;
            return [0.0; 2];
        }
        for synth in self.synths.iter_mut() {
            for control in synth.controls.iter_mut().flatten() {
                control.resolve_shared(snapshot, self.seconds);
            }
        }
        for controls in self.extra_controls.iter_mut() {
            for control in controls.iter_mut().flatten() {
                control.resolve_shared(snapshot, self.seconds);
            }
        }
        for effect in self.effects.iter_mut() {
            for control in effect.controls.iter_mut().flatten() {
                control.resolve_shared(snapshot, self.seconds);
            }
        }
        for sequence in self.sequences.iter_mut().flatten() {
            match &mut sequence.body {
                SequenceBody::Notes(notes) => {
                    if let Some(signal) = notes.pattern.signal {
                        notes.signal_state.resolve_shared(signal, snapshot);
                    }
                }
                SequenceBody::Chords(chords) => {
                    if let Some(signal) = chords.pattern.signals {
                        chords.signal_state.resolve_shared(signal, snapshot);
                    }
                }
                SequenceBody::Values(values) => values.resolve_shared(snapshot, self.seconds),
                _ => {}
            }
        }
        let mut mix = [0.0; 2];
        let mut sends = [[0.0; 2]; MAX_EFFECTS];
        self.events.fill(None);
        let mut event_count = 0;
        let mut voice_error = false;
        for index in &self.sequence_order[..self.sequence_count] {
            let sequence = self.sequences[*index]
                .as_mut()
                .expect("live sequence index");
            match &mut sequence.body {
                SequenceBody::Notes(notes) => {
                    if let Some(signal) = notes.pattern.signal {
                        notes.current = notes.signal_state.values(signal, self.seconds);
                    }
                }
                SequenceBody::Chords(chords) => {
                    if let Some(signal) = chords.pattern.signals {
                        chords.current = chords.signal_state.values(signal, self.seconds);
                    }
                }
                SequenceBody::Harmony(harmony)
                    if sequence.clock.due(
                        self.whole_notes,
                        self.seconds,
                        self.bpm,
                        self.quantize,
                    ) =>
                {
                    let value = harmony.pattern.values[harmony.index];
                    (self.offset, self.harmony_octave, self.scale) = value.resolve(self.base_scale);
                    sequence.clock.next_at += harmony.pattern.durations[harmony.rhythm];
                    harmony.index = (harmony.index + 1) % harmony.pattern.count;
                    harmony.rhythm = (harmony.rhythm + 1) % harmony.pattern.duration_count;
                }
                SequenceBody::Values(values) => {
                    if let Some(value) = values.tick_with_patterns(
                        &mut sequence.clock,
                        crate::signals::SignalTime {
                            position: self.whole_notes,
                            seconds: self.seconds,
                            quantize: self.quantize,
                        },
                        self.bpm,
                        Some(&self.patterns),
                    ) {
                        if let SequenceTarget::Voice {
                            id,
                            voice,
                            parameter,
                        } = sequence.target
                        {
                            if self
                                .voice_controls
                                .set_value(id, voice, parameter, value)
                                .is_err()
                            {
                                voice_error = true;
                            }
                            match parameter {
                                Parameter::Cutoff => self.synths[id].voices[voice].cutoff_v = None,
                                Parameter::Q => self.synths[id].voices[voice].q_v = None,
                                _ => {}
                            }
                        } else if let SequenceTarget::Param {
                            id,
                            effect,
                            parameter,
                        } = sequence.target
                        {
                            let control = Automation::constant(value);
                            if effect {
                                self.effects[id].set_control(parameter, control);
                            } else {
                                if matches!(
                                    parameter,
                                    Parameter::Cutoff
                                        | Parameter::Q
                                        | Parameter::FilterMult
                                        | Parameter::CutoffV
                                        | Parameter::QV
                                ) && !self.synths[id].config.filter_locked
                                {
                                    self.synths[id].enable_filter(parameter);
                                }
                                let index = parameter.index(false);
                                let target = if index < 16 {
                                    &mut self.synths[id].controls[index]
                                } else {
                                    &mut self.extra_controls[id][index - 16]
                                };
                                *target = Some(control);
                            }
                        }
                    }
                }
                _ => {}
            }
        }
        if voice_error {
            self.emergency_stop();
            self.signal_error = true;
            return [0.0; 2];
        }
        let pitch = Pitch {
            root: self.root,
            scale: self.scale,
            tuning: self.tuning,
            offset: self.offset,
            octave: self.harmony_octave,
        };
        for (id, synth) in self.synths.iter_mut().enumerate() {
            synth.update_controls(
                self.whole_notes,
                self.seconds,
                self.bpm,
                &mut self.extra_controls[id],
            );
            if let Some(chord) = synth.pending
                && self.whole_notes + 1e-10 >= chord.at
            {
                synth.pending = None;
                self.events[event_count] = Some(NoteEvent {
                    id,
                    degrees: chord.degrees,
                    kind: chord.kind,
                    count: chord.count,
                    gate: chord.gate,
                    velocity: chord.velocity,
                });
                event_count += 1;
            }
        }
        for index in &self.sequence_order[..self.sequence_count] {
            let sequence = self.sequences[*index]
                .as_mut()
                .expect("live sequence index");
            if matches!(
                sequence.body,
                SequenceBody::Notes(_) | SequenceBody::Chords(_)
            ) && sequence
                .clock
                .due(self.whole_notes, self.seconds, self.bpm, self.quantize)
            {
                match &mut sequence.body {
                    SequenceBody::Notes(notes) => {
                        let (SequenceTarget::Note { id }
                        | SequenceTarget::Trigger { id }
                        | SequenceTarget::Notef { id }
                        | SequenceTarget::Notec { id }
                        | SequenceTarget::Rate { id }
                        | SequenceTarget::Pickplay { id }
                        | SequenceTarget::Tidal { id }
                        | SequenceTarget::Step { id, .. }) = sequence.target
                        else {
                            unreachable!("validated note target")
                        };
                        let velocity_target = matches!(
                            sequence.target,
                            SequenceTarget::Trigger { .. } | SequenceTarget::Step { .. }
                        );
                        if let Some(program) = &notes.pattern.tidal {
                            let step = notes.tidal.next(program);
                            if let Some(value) =
                                step.value.filter(|value| !velocity_target || *value > 0.0)
                            {
                                let mut degrees = [0.0; MAX_VOICES];
                                degrees[0] = if velocity_target { 0.0 } else { value };
                                self.events[event_count] = Some(NoteEvent {
                                    id,
                                    degrees,
                                    kind: PitchKind::Degree,
                                    count: 1,
                                    gate: Some(step.span * 240.0 / self.bpm * 0.8),
                                    velocity: if velocity_target { value } else { 1.0 },
                                });
                                event_count += 1;
                            }
                            sequence.clock.next_at += step.duration;
                            continue;
                        }
                        let (duration, gate) = self.patterns.duration(
                            notes.pattern.binding.timings,
                            &mut notes.random,
                            &notes.pattern.random,
                            (
                                &notes.pattern.durations[..notes.pattern.duration_count],
                                &notes.pattern.gates[..notes.pattern.duration_count],
                            ),
                            notes.duration_index,
                        );
                        let kind = match sequence.target {
                            SequenceTarget::Rate { .. } => PitchKind::Rate,
                            SequenceTarget::Pickplay { .. } => PitchKind::Pick,
                            SequenceTarget::Notef { .. } => PitchKind::Frequency,
                            SequenceTarget::Notec { .. } => PitchKind::Continuous,
                            _ => PitchKind::Degree,
                        };
                        if gate {
                            let count = self
                                .patterns
                                .length(notes.pattern.binding.values, notes.pattern.note_count);
                            let selected = notes.random.index(
                                &notes.pattern.random,
                                notes.phase.floor().rem_euclid(count as f64) as usize,
                                count,
                            );
                            let entry = self.patterns.entry(notes.pattern.binding.values, selected);
                            let index = entry
                                .and_then(|entry| entry.source)
                                .map_or(selected, usize::from);
                            let velocity = if index < notes.pattern.note_count {
                                notes.pattern.velocities[index]
                            } else {
                                1.0
                            };
                            let degree = notes
                                .pattern
                                .modulation
                                .map(|modulation| {
                                    let value =
                                        modulation.value(self.seconds - notes.started_seconds);
                                    if matches!(kind, PitchKind::Degree) {
                                        value.round().clamp(-128.0, 128.0)
                                    } else {
                                        value
                                    }
                                })
                                .or(notes.pattern.notes[index]);
                            let (degree, velocity) =
                                if let Some(index) = notes.pattern.signal_indices[index] {
                                    let current = notes.current[usize::from(index)];
                                    if velocity_target {
                                        (if current > 0.0 { Some(0.0) } else { None }, current)
                                    } else {
                                        (
                                            Some(if matches!(kind, PitchKind::Degree) {
                                                (current + 0.5).floor()
                                            } else {
                                                current
                                            }),
                                            velocity,
                                        )
                                    }
                                } else {
                                    (degree, velocity)
                                };
                            let mut generated = [0.0; MAX_VOICES];
                            let (degree, velocity) = if !entry
                                .is_some_and(|entry| entry.source.is_none())
                                && notes
                                    .random
                                    .sample(&notes.pattern.random, index, &mut generated)
                                    .is_some()
                            {
                                let value = generated[0];
                                if velocity_target {
                                    (if value > 0.0 { Some(0.0) } else { None }, value)
                                } else {
                                    (
                                        Some(if matches!(kind, PitchKind::Degree) {
                                            (value + 0.5).floor()
                                        } else {
                                            value
                                        }),
                                        velocity,
                                    )
                                }
                            } else {
                                (degree, velocity)
                            };
                            let (degree, velocity) =
                                if let Some(entry) = entry.filter(|entry| entry.source.is_none()) {
                                    let value = entry.values[0];
                                    if entry.count == 0 {
                                        (None, velocity)
                                    } else if velocity_target {
                                        (if value > 0.0 { Some(0.0) } else { None }, value)
                                    } else {
                                        (
                                            Some(if matches!(kind, PitchKind::Degree) {
                                                (value + 0.5).floor()
                                            } else {
                                                value
                                            }),
                                            velocity,
                                        )
                                    }
                                } else {
                                    (degree, velocity)
                                };
                            let (degree, velocity) =
                                if degree.is_some() || notes.pattern.binding.callback.is_some() {
                                    let value = if velocity_target {
                                        velocity
                                    } else {
                                        degree.unwrap_or(0.0)
                                    };
                                    let filtered =
                                        if self.patterns.has_callbacks(notes.pattern.binding) {
                                            self.patterns.filtered(
                                                notes.pattern.binding,
                                                value,
                                                notes.phase,
                                            )
                                        } else {
                                            Some((value, 1.0))
                                        };
                                    if let Some((value, increment)) = filtered {
                                        notes.phase += increment;
                                        if velocity_target {
                                            (if value > 0.0 { Some(0.0) } else { None }, value)
                                        } else {
                                            (
                                                Some(if matches!(kind, PitchKind::Degree) {
                                                    (value + 0.5).floor()
                                                } else {
                                                    value
                                                }),
                                                velocity,
                                            )
                                        }
                                    } else {
                                        notes.phase += 1.0;
                                        (None, velocity)
                                    }
                                } else {
                                    notes.phase += 1.0;
                                    (None, velocity)
                                };
                            if let Some(degree) = degree {
                                let degree =
                                    if let SequenceTarget::Step { degree, .. } = sequence.target {
                                        f64::from(degree)
                                    } else {
                                        degree
                                    };
                                let mut degrees = [0.0; MAX_VOICES];
                                degrees[0] = degree;
                                self.events[event_count] = Some(NoteEvent {
                                    id,
                                    degrees,
                                    kind,
                                    count: 1,
                                    gate: Some(duration * 240.0 / self.bpm * 0.8),
                                    velocity,
                                });
                                event_count += 1;
                            }
                            notes.note_index = notes.note_index.wrapping_add(1);
                        }
                        sequence.clock.next_at += duration;
                        notes.duration_index = notes.duration_index.wrapping_add(1);
                    }
                    SequenceBody::Chords(chords) => {
                        let SequenceTarget::Chord { id } = sequence.target else {
                            unreachable!("validated chord target")
                        };
                        let (duration, gate) = self.patterns.duration(
                            chords.pattern.binding.timings,
                            &mut chords.random,
                            &chords.pattern.random,
                            (
                                &chords.pattern.durations[..chords.pattern.duration_count],
                                &chords.pattern.gates[..chords.pattern.duration_count],
                            ),
                            chords.rhythm,
                        );
                        sequence.clock.next_at += duration;
                        chords.rhythm = chords.rhythm.wrapping_add(1);
                        if !gate {
                            continue;
                        }
                        let count = self
                            .patterns
                            .length(chords.pattern.binding.values, chords.pattern.count);
                        let selected = chords.random.index(
                            &chords.pattern.random,
                            chords.index % count,
                            count,
                        );
                        let entry = self.patterns.entry(chords.pattern.binding.values, selected);
                        let index = entry
                            .and_then(|entry| entry.source)
                            .map_or(selected, usize::from);
                        let mut chord = chords.pattern.chords[index];
                        if chords.pattern.signals.is_some() {
                            for (index, degree) in
                                chord.degrees[..chord.count].iter_mut().enumerate()
                            {
                                *degree = (chords.current[index] + 0.5).floor() as i32;
                            }
                        }
                        let mut degrees = chord.degrees.map(f64::from);
                        if !entry.is_some_and(|entry| entry.source.is_none())
                            && let Some(count) =
                                chords
                                    .random
                                    .sample(&chords.pattern.random, index, &mut degrees)
                        {
                            chord.count = count;
                            for degree in &mut degrees[..count] {
                                *degree = (*degree + 0.5).floor();
                            }
                        }
                        if let Some(entry) = entry.filter(|entry| entry.source.is_none()) {
                            degrees = entry.values.map(|value| (value + 0.5).floor());
                            chord.count = entry.count;
                        } else if let Some(entry) = entry {
                            for (index, degree) in degrees[..chord.count].iter_mut().enumerate() {
                                if !entry.masks[index] {
                                    *degree = (entry.values[index] + 0.5).floor();
                                }
                            }
                        }
                        self.events[event_count] = Some(NoteEvent {
                            id,
                            degrees,
                            kind: PitchKind::Degree,
                            count: chord.count,
                            gate: Some(duration * 240.0 / self.bpm * 0.8),
                            velocity: 1.0,
                        });
                        event_count += 1;
                        chords.index = chords.index.wrapping_add(1);
                    }
                    _ => unreachable!("note or chord sequence"),
                }
            }
        }
        for index in 0..event_count {
            let event = self.events[index].expect("queued note event");
            for degree in &event.degrees[..event.count] {
                self.fire_note(
                    event.id,
                    *degree,
                    event.kind,
                    event.gate,
                    pitch,
                    event.velocity,
                );
            }
        }
        self.drain_callbacks();
        for (id, synth) in self.synths.iter_mut().enumerate() {
            let mut modulation = [0.0; 3];
            let mut frequency_modulated = false;
            for (graph, target, scale) in self.signal_routes.iter().flatten() {
                if let SequenceTarget::Param {
                    id: target_id,
                    effect: false,
                    parameter,
                } = *target
                    && target_id == id
                {
                    modulation[parameter.index(false)] +=
                        snapshot.values[*graph].unwrap_or(0.0) * scale;
                    frequency_modulated |= matches!(parameter, Parameter::Frequency);
                }
            }
            let signal = synth.sample(
                self.whole_notes,
                self.seconds,
                self.sample_rate,
                self.bpm,
                (
                    modulation,
                    frequency_modulated,
                    synth
                        .config
                        .custom_signal
                        .and_then(|id| snapshot.values[id]),
                ),
                self.voice_controls.rows(id),
            );
            self.analysis.tap(id, false, signal);
            synth.routes.send(signal, &mut sends, &mut mix);
        }
        for id in self.effect_order {
            if !self.effects[id].active {
                continue;
            }
            let mut modulation = [0.0; 2];
            for (graph, target, scale) in self.signal_routes.iter().flatten() {
                if let SequenceTarget::Param {
                    id: target_id,
                    effect: true,
                    parameter,
                } = *target
                    && target_id == id
                {
                    modulation[usize::from(matches!(parameter, Parameter::Pan))] +=
                        snapshot.values[*graph].unwrap_or(0.0) * scale;
                }
            }
            let signal = self.effects[id].sample_modulated(
                sends[id],
                self.whole_notes,
                self.seconds,
                self.sample_rate,
                self.bpm,
                modulation,
            );
            self.analysis.tap(id, true, signal);
            self.effects[id].routes.send(signal, &mut sends, &mut mix);
        }
        self.whole_notes += self.bpm / (240.0 * self.sample_rate);
        self.seconds += 1.0 / self.sample_rate;
        let frame = mix.map(|sample| (sample * self.volume).tanh() as f32);
        self.analysis.master(frame, self.sample_rate);
        self.capture_inspections();
        frame
    }
    pub fn next_sample(&mut self) -> f32 {
        let [left, right] = self.next_frame();
        (left + right) * 0.5
    }
    pub fn signal_snapshot(&self) -> crate::signals::SignalSnapshot {
        self.signals.snapshot()
    }
    pub fn analysis_snapshot(&self) -> crate::analysis::Snapshot {
        self.analysis.snapshot()
    }
    pub fn inspection_snapshot(&self) -> crate::inspection::Snapshot {
        self.inspections.snapshot()
    }
    fn capture_inspections(&mut self) {
        if !self.inspections.waiting {
            return;
        }
        for index in 0..crate::inspection::CAPACITY {
            let Some(request) = self.inspections.pending[index].take() else {
                continue;
            };
            let mut sample = crate::inspection::Sample {
                request: request.request,
                seconds: self.seconds,
                ..Default::default()
            };
            if !request.invalid {
                if request.effect {
                    let effect = &self.effects[request.id];
                    sample.values[..16].copy_from_slice(
                        &effect.observed.unwrap_or_else(|| effect.parameter_values()),
                    );
                    sample.mask = crate::inspection::VALID | 0xffff;
                } else {
                    let synth = &self.synths[request.id];
                    let config = synth.config;
                    let (gain, pan, frequency) =
                        synth
                            .observed
                            .unwrap_or((config.gain, config.pan, config.frequency));
                    sample.values = [
                        gain,
                        pan,
                        frequency.unwrap_or(0.0),
                        config.decay,
                        config.glide,
                        config.cutoff,
                        config.q,
                        config.saturation,
                        config.attack,
                        config.release,
                        synth.sampled[0],
                        synth.sampled[1],
                        synth.sampled[2],
                        synth.sampled[3],
                        config.sustain,
                        config.hold,
                        config.pulsewidth,
                        config.detune2,
                        config.detune3,
                        config.index,
                        config.cm_ratio,
                        config.feedback,
                        config.blend,
                        config.sustain_time,
                        config.filter_mult,
                        config.loudness,
                        synth.sampled_loudness_v,
                        synth.playback.rate,
                        synth.playback.start,
                        synth.playback.end,
                        synth.playback.loops,
                        synth.voices.iter().filter(|voice| voice.active).count() as f64,
                        config.waveform as u8 as f64,
                        f64::from(config.octave),
                        config.voices as f64,
                        f64::from(config.filter_model),
                        f64::from(config.filter_mode),
                        f64::from(config.use_adsr),
                        f64::from(config.antialias),
                        config.shape as u8 as f64,
                        f64::from(config.filter),
                    ];
                    sample.mask =
                        crate::inspection::VALID | ((1_u64 << crate::inspection::VALUES) - 1);
                    if frequency.is_none() {
                        sample.mask &= !(1 << 2);
                    }
                }
            }
            self.inspections.publish(sample);
        }
        self.inspections.waiting = false;
    }
    pub fn take_signal_error(&mut self) -> bool {
        std::mem::take(&mut self.signal_error)
    }
    pub fn callback_snapshot(&self) -> crate::callbacks::Snapshot {
        self.patterns.callbacks.borrow().snapshot()
    }
    pub fn take_callback_error(&mut self) -> u8 {
        self.patterns.callbacks.get_mut().take_error()
    }
    fn drain_callbacks(&mut self) {
        while let Some(event) = self.patterns.callbacks.get_mut().pop_event() {
            self.apply_callback_event(event);
        }
        self.patterns.callbacks.get_mut().finish_events();
    }
    #[inline(never)]
    fn apply_callback_event(&mut self, event: crate::callbacks::Event) {
        use crate::callbacks::Action;
        let [value, velocity, duration] = event.values;
        let parameter = match event.action {
            Action::Rate => Some(Parameter::Rate),
            Action::Start => Some(Parameter::Start),
            Action::Pan => Some(Parameter::Pan),
            Action::Gain => Some(Parameter::Gain),
            Action::Pick => Some(Parameter::Pick),
            _ => None,
        };
        if let Some(parameter) = parameter {
            self.set_parameter_automation(event.id, false, parameter, Automation::constant(value));
        } else {
            let kind = match event.action {
                Action::Frequency => PitchKind::Frequency,
                Action::Continuous => PitchKind::Continuous,
                _ => PitchKind::Degree,
            };
            let pitch = Pitch {
                root: self.root,
                scale: self.scale,
                tuning: self.tuning,
                offset: self.offset,
                octave: self.harmony_octave,
            };
            self.fire_note(
                event.id,
                if matches!(event.action, Action::Trigger) {
                    0.0
                } else if matches!(kind, PitchKind::Degree) {
                    (value + 0.5).floor()
                } else {
                    value
                },
                kind,
                (event.count == 3).then_some(duration * 240.0 / self.bpm),
                pitch,
                if matches!(event.action, Action::Trigger) {
                    value
                } else {
                    velocity
                },
            );
        }
    }
    fn fire_note(
        &mut self,
        id: usize,
        degree: f64,
        kind: PitchKind,
        gate: Option<f64>,
        pitch: Pitch,
        velocity: f64,
    ) {
        for index in &self.sequence_order[..self.sequence_count] {
            let sequence = self.sequences[*index]
                .as_mut()
                .expect("live sequence index");
            if let SequenceTarget::Param {
                id: owner,
                effect: false,
                parameter,
            } = sequence.target
                && owner == id
                && let SequenceBody::Values(values) = &mut sequence.body
                && let Some(value) = values.fire_with_patterns(
                    &mut sequence.clock,
                    crate::signals::SignalTime {
                        position: self.whole_notes,
                        seconds: self.seconds,
                        quantize: self.quantize,
                    },
                    self.bpm,
                    Some(&self.patterns),
                )
            {
                if matches!(
                    parameter,
                    Parameter::Cutoff
                        | Parameter::Q
                        | Parameter::FilterMult
                        | Parameter::CutoffV
                        | Parameter::QV
                ) && !self.synths[id].config.filter_locked
                {
                    self.synths[id].enable_filter(parameter);
                }
                let index = parameter.index(false);
                let target = if index < 16 {
                    &mut self.synths[id].controls[index]
                } else {
                    &mut self.extra_controls[id][index - 16]
                };
                *target = Some(Automation::constant(value));
            }
        }
        self.synths[id].update_controls(
            self.whole_notes,
            self.seconds,
            self.bpm,
            &mut self.extra_controls[id],
        );
        let gate = gate.unwrap_or(self.synths[id].config.hold);
        let values = self.voice_controls.values(id, self.synths[id].next_voice);
        self.synths[id].trigger(degree, kind, gate, pitch, velocity, values);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn remote_sample_tickets_reject_replaced_disposed_and_cleared_instruments() {
        let mut engine = engine_with_rate(
            "var s=Sampler('https://example.invalid/t28.wav');s.trigger(1);",
            8000,
        );
        assert!((0..100).all(|_| engine.next_frame().iter().all(|v| *v == 0.0)));
        let data = Arc::new(SampleData {
            sample_rate: 8000,
            samples: vec![0.5; 64].into_boxed_slice(),
        });
        let attach = |ticket| AudioCommand::RemoteSampleSlot {
            id: 0,
            index: 0,
            ticket,
            data: data.clone(),
        };
        engine.apply(attach(2)).unwrap();
        assert!(engine.synths[0].samples[0].is_none());
        engine.apply(attach(1)).unwrap();
        assert!(engine.synths[0].samples[0].is_some());
        assert!(engine.next_frame().iter().all(|v| *v == 0.0));
        engine
            .apply(AudioCommand::Trigger {
                id: 0,
                velocity: 1.0,
            })
            .unwrap();
        assert!((0..100).any(|_| engine.next_frame().iter().any(|v| v.abs() > 0.01)));
        engine
            .apply(AudioCommand::Create {
                id: 0,
                config: SynthConfig::default(),
            })
            .unwrap();
        engine.apply(attach(1)).unwrap();
        assert!(engine.synths[0].samples[0].is_none());
        engine
            .apply(AudioCommand::SampleTicket { id: 0, ticket: 3 })
            .unwrap();
        engine.apply(AudioCommand::Dispose { id: 0 }).unwrap();
        engine.apply(attach(3)).unwrap();
        assert!(engine.synths[0].samples[0].is_none());
        engine
            .apply(AudioCommand::SampleTicket { id: 0, ticket: 4 })
            .unwrap();
        engine.apply(AudioCommand::Clear).unwrap();
        engine.apply(attach(4)).unwrap();
        assert!(engine.synths[0].samples[0].is_none());
    }
    #[test]
    fn t21_native_tidal_events_match_pinned_positions_and_fractional_controls() {
        let mut engine = engine_with_rate(
            "var s=Synth[8]();s.note.tidal('0 [2 4] ~ <7 9>*2');\
            s.pan.tidal('0 .5 .99');var h=Hat();h.trigger.tidal('<.5 .35*3 [.5 .25] [.75 .25 .5 .25]>');",
            8000,
        );
        let mut events = Vec::new();
        let mut hats = Vec::new();
        for frame in 0..32000 {
            engine.next_frame();
            for voice in &engine.synths[0].voices[..8] {
                if voice.active && (voice.age - 1.0 / 8000.0).abs() < 1e-10 {
                    events.push((frame, voice.frequency));
                }
            }
            let voice = &engine.synths[1].voices[0];
            if voice.active && (voice.age - 1.0 / 8000.0).abs() < 1e-10 {
                hats.push((frame, voice.velocity));
            }
        }
        let expected = [
            (0, 0),
            (4000, 2),
            (6000, 4),
            (12000, 7),
            (14000, 9),
            (16000, 0),
            (20000, 2),
            (22000, 4),
            (28000, 7),
            (30000, 9),
        ];
        assert_eq!(events.len(), expected.len());
        for ((frame, frequency), (expected_frame, degree)) in events.into_iter().zip(expected) {
            assert_eq!(frame, expected_frame);
            assert!(
                (frequency
                    - engine
                        .tuning
                        .frequency(engine.root, engine.scale, degree, 0))
                .abs()
                    < 1e-6
            );
        }
        assert_eq!(
            hats,
            [(0, 0.5), (16000, 0.35), (21334, 0.35), (26667, 0.35)]
        );
        assert!(
            (engine.synths[0].controls[1]
                .as_mut()
                .unwrap()
                .value(0.0, 0.0)
                - 0.99)
                .abs()
                < 1e-6
        );
    }

    #[test]
    fn t21_tempo_transport_replacement_and_clear_keep_native_pattern_phase() {
        let mut runtime = crate::scripting::Runtime::new().unwrap();
        let mut engine = Engine::new(8000).unwrap();
        for command in runtime
            .evaluate("var s=Synth[8]();s.note.tidal('0 2 4 5');")
            .unwrap()
            .audio
        {
            engine.apply(command).unwrap();
        }

        for _ in 0..8000 {
            engine.next_frame();
        }
        let position = engine.whole_notes;
        engine.apply(AudioCommand::Transport(false)).unwrap();
        for _ in 0..1250 {
            assert_eq!(engine.next_frame(), [0.0; 2]);
        }
        assert_eq!(engine.whole_notes, position);
        engine.apply(AudioCommand::Tempo(240.0)).unwrap();
        engine.apply(AudioCommand::Transport(true)).unwrap();
        let mut events = Vec::new();
        for frame in 0..4000 {
            engine.next_frame();
            for voice in &engine.synths[0].voices[..8] {
                if voice.active && (voice.age - 1.0 / 8000.0).abs() < 1e-10 {
                    events.push(frame);
                }
            }
        }
        assert_eq!(events, [0, 2000]);
        for command in runtime.evaluate("s.note.tidal('7 9');").unwrap().audio {
            engine.apply(command).unwrap();
        }
        engine.next_frame();
        assert_eq!(
            engine
                .sequences
                .iter()
                .flatten()
                .filter(|sequence| matches!(sequence.target, SequenceTarget::Tidal { .. }))
                .count(),
            1
        );
        let voice = &engine.synths[0].voices[engine.synths[0].next_voice.wrapping_sub(1) % 8];
        assert!(
            (voice.frequency - engine.tuning.frequency(engine.root, engine.scale, 7, 0)).abs()
                < 1e-6
        );
        for command in runtime.evaluate("s.note.tidal[0].stop();").unwrap().audio {
            engine.apply(command).unwrap();
        }
        assert!(
            !engine
                .sequences
                .iter()
                .flatten()
                .next()
                .unwrap()
                .clock
                .running
        );
        for command in runtime
            .evaluate("s.note.tidal[0].start();s.note.tidal[0].clear();Gibber.clear();")
            .unwrap()
            .audio
        {
            engine.apply(command).unwrap();
        }
        assert!(engine.sequences.iter().all(Option::is_none));
        assert_eq!(engine.next_frame(), [0.0; 2]);
    }

    #[test]
    fn t21_property_tidal_preserves_upstream_pan_voice_samples_and_musical_time() {
        let mut runtime = crate::scripting::Runtime::new().unwrap();
        runtime.set_sample_rate(8000).unwrap();
        let mut engine = Engine::new(8000).unwrap();
        for command in runtime
            .evaluate(
                "Gibber.compatibility='upstream';var s=Synth();\
            s.pan.tidal('0 .5 .99');s.decay.tidal('.05 .1');s.voices[0].attack.tidal('80 160');",
            )
            .unwrap()
            .audio
        {
            engine.apply(command).unwrap();
        }
        engine.next_frame();
        assert_eq!(
            engine.synths[0].controls[1]
                .as_mut()
                .unwrap()
                .value(0.0, 0.0),
            -1.0
        );
        assert!((engine.synths[0].config.decay - 0.1).abs() < 1e-10);
        assert_eq!(
            engine.voice_controls.values(0, 0).get(Parameter::Attack),
            Some(0.01)
        );
        for _ in 1..8001 {
            engine.next_frame();
        }
        assert_eq!(
            engine.synths[0].controls[1]
                .as_mut()
                .unwrap()
                .value(0.0, 0.0),
            0.0
        );
        assert!((engine.synths[0].config.decay - 0.2).abs() < 1e-10);
        assert_eq!(
            engine.voice_controls.values(0, 0).get(Parameter::Attack),
            Some(0.02)
        );
        engine.apply(AudioCommand::Tempo(240.0)).unwrap();
        for _ in 0..4001 {
            engine.next_frame();
        }
        assert!((engine.synths[0].config.decay - 0.05).abs() < 1e-10);
    }

    #[test]
    fn t15_steps_play_independent_note_lengths_and_accent_strengths() {
        let mut engine = engine_with_rate(
            "var synth=Synth[8]({decay:1});var steps=Steps({0:'xX',2:'xxx'},synth);",
            8000,
        );
        let first = engine.tuning.frequency(engine.root, engine.scale, 0, 0);
        let second = engine.tuning.frequency(engine.root, engine.scale, 2, 0);
        let mut events = Vec::new();
        for frame in 0..16001 {
            engine.next_frame();
            for voice in &engine.synths[0].voices {
                if voice.active && (voice.age - 1.0 / 8000.0).abs() < 1e-10 {
                    events.push((
                        frame,
                        if (voice.frequency - first).abs() < 1e-6 {
                            0
                        } else {
                            assert!((voice.frequency - second).abs() < 1e-6);
                            2
                        },
                        voice.velocity,
                    ));
                }
            }
        }
        assert_eq!(
            events,
            vec![
                (0, 0, 1.0),
                (0, 2, 1.0),
                (5334, 2, 1.0),
                (8000, 0, 1.5),
                (10667, 2, 1.0),
                (16000, 0, 1.0),
                (16000, 2, 1.0)
            ]
        );
    }
    #[test]
    fn t15_steps_hexadecimal_strengths_rests_and_kit_play_reach_native_voices() {
        let mut engine = engine_with_rate(
            "var drums=EDrums();Steps({kd:'169f....'},drums);drums.play('cp');drums.play(5);",
            8000,
        );
        let mut events = Vec::new();
        for frame in 0..15999 {
            engine.next_frame();
            if frame == 0 {
                assert!(engine.synths[4].voices[0].active && engine.synths[5].voices[0].active);
                assert_eq!(engine.synths[4].voices[0].velocity, 0.5);
                assert_eq!(engine.synths[5].voices[0].velocity, 0.5);
            }
            let voice = engine.synths[0].voices[0];
            if voice.active && (voice.age - 1.0 / 8000.0).abs() < 1e-10 {
                events.push((frame, voice.velocity));
            }
        }
        assert_eq!(
            events,
            vec![
                (0, 1.0 / 15.0),
                (2000, 6.0 / 15.0),
                (4000, 9.0 / 15.0),
                (6000, 1.0)
            ]
        );
        assert_eq!(engine.synths[4].voices[0].velocity, 0.5);
        assert_eq!(engine.synths[5].voices[0].velocity, 0.5);
    }
    #[test]
    fn t15_hex_masks_and_live_rotation_change_native_hit_boundaries() {
        let mut runtime = crate::scripting::Runtime::new().unwrap();
        runtime.set_sample_rate(8000).unwrap();
        let mut engine = Engine::new(8000).unwrap();
        t14_update(
            &mut engine,
            &mut runtime,
            "var h=Hex('8',1/8);var k=Kick();k.trigger.seq(1,h);h.rotate(1);",
        );
        let mut hits = Vec::new();
        for frame in 0..8001 {
            engine.next_frame();
            let voice = engine.synths[0].voices[0];
            if voice.active && (voice.age - 1.0 / 8000.0).abs() < 1e-10 {
                hits.push(frame);
            }
        }
        assert_eq!(hits, vec![2000]);
        t14_update(&mut engine, &mut runtime, "h.reverse.seq(1,1/2);");
        let mut hits = Vec::new();
        for frame in 8001..12001 {
            engine.next_frame();
            let voice = engine.synths[0].voices[0];
            if voice.active && (voice.age - 1.0 / 8000.0).abs() < 1e-10 {
                hits.push(frame);
            }
        }
        assert_eq!(hits, vec![12000]);
        assert!(!engine.take_signal_error());
    }
    #[test]
    fn t15_step_transformations_are_live_and_parent_stop_retires_only_owned_sequences() {
        let mut runtime = crate::scripting::Runtime::new().unwrap();
        runtime.set_sample_rate(8000).unwrap();
        let mut engine = Engine::new(8000).unwrap();
        t14_update(
            &mut engine,
            &mut runtime,
            "var synth=Synth[4]({decay:1});var steps=Steps({0:'x...',2:'.x..'},synth);\
            steps.reverse.seq(1,1);steps[0].rotate.seq(1,1/2);",
        );
        engine.next_frame();
        assert_eq!(engine.synths[0].next_voice, 1);
        assert_eq!(engine.synths[0].voices[0].velocity, 1.0);
        t14_update(
            &mut engine,
            &mut runtime,
            "synth.stop();if(steps.seqs[0].isRunning||steps.seqs[2].isRunning)throw Error('not stopped');\
            steps.start();steps.stop();steps.reverse[0].stop();steps.reverse[0].start();steps.clear();",
        );
        assert_eq!(engine.sequence_count, 0);
        assert!(runtime.evaluate("steps.start();").is_err());
    }
    #[test]
    fn t15_native_percussion_models_and_hat_lengths_are_distinct_and_bounded() {
        let mut signals = Vec::new();
        for source in [
            "Kick()",
            "Snare()",
            "Hat('closed')",
            "Hat('open')",
            "Clap()",
            "Clave()",
            "Cowbell()",
            "Conga()",
        ] {
            let mut engine = engine_with_rate(&format!("{source}.trigger(1);"), 8000);
            let samples: Vec<_> = (0..4000).map(|_| engine.next_sample()).collect();
            assert!(
                samples
                    .iter()
                    .all(|sample| sample.is_finite() && sample.abs() <= 1.0)
            );
            assert!(samples.iter().any(|sample| sample.abs() > 1e-4), "{source}");
            signals.push(samples);
        }
        for left in 0..signals.len() {
            for right in left + 1..signals.len() {
                assert!(
                    signals[left]
                        .iter()
                        .zip(&signals[right])
                        .any(|(a, b)| (a - b).abs() > 1e-4)
                );
            }
        }
        let tail = |samples: &Vec<f32>| {
            samples[1600..]
                .iter()
                .map(|sample| sample.abs())
                .sum::<f32>()
        };
        assert!(tail(&signals[3]) > tail(&signals[2]) + 0.1);
    }
    fn t14_update(engine: &mut Engine, runtime: &mut crate::scripting::Runtime, source: &str) {
        for command in runtime.evaluate(source).unwrap().audio {
            engine.apply(command).unwrap();
        }
    }
    #[test]
    fn t14_voice_edits_preserve_other_notes_and_parent_envelope_snapshots() {
        let mut runtime = crate::scripting::Runtime::new().unwrap();
        runtime.set_sample_rate(8000).unwrap();
        let mut engine = Engine::new(8000).unwrap();
        t14_update(
            &mut engine,
            &mut runtime,
            "var s=Synth({maxVoices:2,attack:.01,decay:1});s.chord([0,2]);",
        );
        for _ in 0..80 {
            engine.next_frame();
        }
        let other = engine.synths[0].voices[1];
        t14_update(
            &mut engine,
            &mut runtime,
            "s.decay=.2;s.voices[0].decay=4000;s.voices[0].cutoff=.3;s.voices[0].Q=.7;s.voices[0].frequency=700;",
        );
        engine.next_frame();
        assert_eq!(engine.synths[0].voices[0].envelope.unwrap()[1], 0.5);
        assert_eq!(engine.synths[0].voices[1].envelope, other.envelope);
        assert_eq!(engine.synths[0].voices[1].frequency, other.frequency);
        assert_eq!(engine.synths[0].voices[1].filter, other.filter);
        assert_eq!(engine.synths[0].voices[0].frequency, 700.0);
        assert!(engine.synths[0].voices[1].age > other.age);
        assert!(
            engine.synths[0].voices[0]
                .filter
                .iter()
                .any(|value| *value != 0.0)
        );
    }
    #[test]
    fn t14_voice_pan_is_independent_and_spread_restores_native_positions() {
        let mut engine = engine_with_rate(
            "var s=Synth({maxVoices:2,decay:1,gain:.3});s.voices[0].pan=0;s.note(0);",
            8000,
        );
        for _ in 0..20 {
            let frame = engine.next_frame();
            assert!(frame[1].abs() < 1e-12);
        }
        assert!(engine.next_frame()[0].abs() > 1e-4);
        engine
            .apply(AudioCommand::VoiceParam {
                id: 0,
                voice: 1,
                parameter: Parameter::Pan,
                control: Control::Value(1.0),
            })
            .unwrap();
        engine
            .apply(AudioCommand::SynthSetting {
                id: 0,
                setting: SynthSetting::Spread(0.25),
            })
            .unwrap();
        assert_eq!(engine.voice_controls.values(0, 0).get(Parameter::Pan), None);
        let [left, right] = engine.next_frame();
        assert!(left.abs() > right.abs() && right.abs() > 1e-4);
        engine
            .apply(AudioCommand::Param {
                id: 0,
                effect: false,
                parameter: Parameter::Pan,
                control: Control::Value(1.0),
            })
            .unwrap();
        assert!(engine.next_frame()[0].abs() < 1e-12);
    }
    #[test]
    fn t14_raw_voice_times_follow_device_rate_not_tempo() {
        for rate in [8000, 48000, 96000] {
            let mut runtime = crate::scripting::Runtime::new().unwrap();
            runtime.set_sample_rate(rate).unwrap();
            let mut engine = Engine::new(rate).unwrap();
            t14_update(
                &mut engine,
                &mut runtime,
                "var s=Synth({maxVoices:2,attack:Clock.ms(5),decay:1,useADSR:true});s.voices[0].decay=Clock.sampleRate/2;\
                 s.voices[0].sustain=Clock.sampleRate/4;s.chord([0,2]);",
            );
            engine.next_frame();
            assert_eq!(engine.synths[0].voices[0].envelope.unwrap()[1], 0.5);
            assert!((engine.synths[0].voices[0].gate - 0.755).abs() < 1e-8);
            let gate = engine.synths[0].voices[1].gate;
            t14_update(
                &mut engine,
                &mut runtime,
                "Clock.bpm=240;s.decay=.2;s.sustainTime=.1;",
            );
            engine.next_frame();
            assert_eq!(engine.synths[0].voices[1].gate, gate);
            assert_eq!(engine.synths[0].voices[0].envelope.unwrap()[1], 0.5);
        }
    }
    #[test]
    fn t14_per_note_filter_values_win_on_allocation_until_voice_edits() {
        let mut runtime = crate::scripting::Runtime::new().unwrap();
        runtime.set_sample_rate(8000).unwrap();
        let mut engine = Engine::new(8000).unwrap();
        t14_update(
            &mut engine,
            &mut runtime,
            "var s=Synth({maxVoices:2,decay:1});s.voices[0].cutoff=.2;s.cutoffV=.8;s.QV=.6;s.chord([0,2]);",
        );
        engine.next_frame();
        assert_eq!(engine.synths[0].voices[0].cutoff_v, Some(0.8));
        assert_eq!(engine.synths[0].voices[1].cutoff_v, Some(0.8));
        t14_update(
            &mut engine,
            &mut runtime,
            "s.voices[0].cutoff=.3;s.voices[0].Q=.4;",
        );
        engine.next_frame();
        assert_eq!(engine.synths[0].voices[0].cutoff_v, None);
        assert_eq!(engine.synths[0].voices[0].q_v, None);
        assert_eq!(engine.synths[0].voices[1].q_v, Some(0.6));
        t14_update(&mut engine, &mut runtime, "s.cutoffV=.7;s.note(3);");
        engine.next_frame();
        assert_eq!(engine.synths[0].voices[0].cutoff_v, Some(0.7));
        assert_eq!(engine.synths[0].voices[1].cutoff_v, Some(0.8));
    }
    #[test]
    fn t14_enabling_per_note_filters_preserves_unfiltered_active_notes() {
        let mut runtime = crate::scripting::Runtime::new().unwrap();
        runtime.set_sample_rate(8000).unwrap();
        let mut engine = Engine::new(8000).unwrap();
        t14_update(
            &mut engine,
            &mut runtime,
            "var s=Synth[2]({decay:1});s.note(0);",
        );
        for _ in 0..80 {
            engine.next_frame();
        }
        t14_update(&mut engine, &mut runtime, "s.cutoffV=.3;s.QV=.7;s.note(2);");
        for _ in 0..80 {
            engine.next_frame();
        }
        assert_eq!(engine.synths[0].voices[0].filter, [0.0; 4]);
        assert!(
            engine.synths[0].voices[1]
                .filter
                .iter()
                .any(|value| *value != 0.0)
        );
        t14_update(&mut engine, &mut runtime, "s.cutoff=.4;");
        engine.next_frame();
        assert!(
            engine.synths[0].voices[0]
                .filter
                .iter()
                .any(|value| *value != 0.0)
        );
    }
    #[test]
    fn t14_voice_sequences_live_patterns_signals_fades_and_lifecycle() {
        let mut runtime = crate::scripting::Runtime::new().unwrap();
        runtime.set_sample_rate(8000).unwrap();
        let mut engine = Engine::new(8000).unwrap();
        t14_update(
            &mut engine,
            &mut runtime,
            "var s=Synth[2]();var a=[0,1];s.voices[0].pan.seq(a,1/64);a.reverse();\
            var g=gen(4000);s.voices[1].decay=g;",
        );
        engine.next_frame();
        assert_eq!(
            engine.voice_controls.values(0, 0).get(Parameter::Pan),
            Some(1.0)
        );
        assert_eq!(
            engine.voice_controls.values(0, 1).get(Parameter::Decay),
            Some(0.5)
        );
        t14_update(
            &mut engine,
            &mut runtime,
            "g.p0=2000;s.stop();if(s.voices[0].pan[0].isRunning)throw Error('still running');\
            s.voices[0].pan[0].start();s.spread(.5);if(s.voices[0].pan[0].isRunning)throw Error('spread did not stop');\
            if(Number(s.voices[0].pan)!==.25)throw Error('stale pan');",
        );
        engine.next_frame();
        assert_eq!(engine.voice_controls.values(0, 0).get(Parameter::Pan), None);
        assert_eq!(
            engine.voice_controls.values(0, 1).get(Parameter::Decay),
            Some(0.25)
        );
        t14_update(
            &mut engine,
            &mut runtime,
            "s.voices[0].pan[0].start();s.voices[0].pan.fade(0,1,Clock.ms(10));",
        );
        for _ in 0..81 {
            engine.next_frame();
        }
        assert_eq!(
            engine.voice_controls.values(0, 0).get(Parameter::Pan),
            Some(1.0)
        );
        t14_update(
            &mut engine,
            &mut runtime,
            "s.voices[0].pan[0].clear();var v=s.voices[0];s.dispose();\
            var rejected=false;try{v.pan=.5;}catch(e){rejected=true;}if(!rejected)throw Error('stale voice');\
            var s=Synth[2]();",
        );
        assert_eq!(engine.voice_controls.values(0, 0).get(Parameter::Pan), None);
        assert_eq!(engine.sequence_count, 0);
    }
    #[test]
    fn t14_voice_handles_and_counts_are_bounded_and_read_only() {
        let mut runtime = crate::scripting::Runtime::new().unwrap();
        runtime.evaluate("var s=PolySynth({maxVoices:8});if(s.voices!==s.voices||s.voices.length!==8||!Object.isFrozen(s.voices))\
            throw Error('unstable voices');s.voices.forEach((v,i)=>v.pan=i/7);").unwrap();
        for source in [
            "s.maxVoices=9;",
            "s.voices=[];",
            "s.voices.push({});",
            "s.voices[0].unknown=1;",
            "s.voices[0].pan=2;",
            "s.voices[0].decay=1000001;",
            "PolySynth({maxVoices:20});",
        ] {
            assert!(runtime.evaluate(source).is_err(), "{source}");
        }
        let mut engine = engine_with_rate("Synth[1]().spread(1);", 8000);
        assert!(
            engine
                .apply(AudioCommand::VoiceParam {
                    id: 0,
                    voice: 1,
                    parameter: Parameter::Gain,
                    control: Control::Value(0.5)
                })
                .is_err()
        );
    }
    #[test]
    fn direct_and_continuous_pitch_sequences_preserve_values_rests_and_theory_bypass() {
        let mut engine = engine_with_rate(
            "var s=Synth[4]({decay:1});s.notef.seq([100,200,gen(300),()=>400,_],1/64);",
            8000,
        );
        for _ in 0..1001 {
            engine.next_frame();
        }
        assert_eq!(engine.synths[0].next_voice, 0);
        for (voice, expected) in engine.synths[0]
            .voices
            .iter()
            .zip([100.0, 200.0, 300.0, 400.0])
        {
            assert_eq!(voice.frequency, expected);
        }
        let mut engine = engine_with_rate(
            "Theory.root='A4';Theory.mode='major';var s=Synth[4]({decay:1});\
             s.notec.seq([0,.25,.5,gen(.75)],1/64);",
            8000,
        );
        for _ in 0..751 {
            engine.next_frame();
        }
        for (voice, fraction) in engine.synths[0].voices.iter().zip([0.0, 0.25, 0.5, 0.75]) {
            let expected = 440.0 + (440.0 * 2.0_f64.powf(2.0 / 12.0) - 440.0) * fraction;
            assert!((voice.frequency - expected).abs() < 1e-9);
        }
        let mut engine = engine_with_rate(
            "Theory.root='C1';Theory.tuning='slendro';Theory.mode=null;\
             Synth({frequency:880,octave:3,decay:1}).notef(220);",
            8000,
        );
        let mut peak = 0.0_f32;
        for _ in 0..1000 {
            peak = peak.max(engine.next_sample().abs());
        }
        assert_eq!(engine.synths[0].voices[0].glide_frequency, 220.0);
        assert!(peak > 0.001);
    }
    #[test]
    fn roman_progressions_use_the_base_scale_and_change_modes_on_the_clock() {
        let mut engine = engine_with_rate(
            "Theory.root='C4';Theory.mode='ionian';var s=Synth[4]({decay:1});\
             Theory.degree.seq(['I','iii','VI','VI7'],1/16);s.note.seq(2,1/16);",
            8000,
        );
        for _ in 0..3001 {
            engine.next_frame();
        }
        for (voice, midi) in engine.synths[0].voices.iter().zip([64, 67, 73, 73]) {
            let expected = 440.0 * 2.0_f64.powf(f64::from(midi - 69) / 12.0);
            assert!((voice.frequency - expected).abs() < 1e-9);
        }
        assert!(matches!(engine.scale, Scale::Mixolydian));
        let mut engine = engine_with_rate(
            "Theory.root='C4';Theory.mode='major';Theory.degree.seq(['I','VI'],1/16);\
             Synth[2]({decay:1}).note.seq(0,1/16);",
            8000,
        );
        engine.next_frame();
        engine.apply(AudioCommand::Scale(Scale::Minor)).unwrap();
        for _ in 1..1001 {
            engine.next_frame();
        }
        assert_eq!(engine.offset, 8);
        for (degree, expected) in [
            ("iv7", Scale::Dorian),
            ("IV7", Scale::Mixolydian),
            ("ivo", Scale::Locrian),
            ("ivM7", Scale::Melodicminor),
        ] {
            let mut engine =
                engine_with_rate(&format!("Theory.degree='{degree}';Synth().note(0);"), 8000);
            engine.next_frame();
            assert_eq!(
                std::mem::discriminant(&engine.scale),
                std::mem::discriminant(&expected)
            );
        }
    }
    #[test]
    fn tuning_and_null_mode_drive_native_voice_frequencies() {
        let mut engine = engine_with_rate(
            "Theory.root='A4';Theory.mode=null;Theory.tuning='ji_12';\
             Synth[3]({decay:1}).note.seq([0,4,12],1/64);",
            8000,
        );
        for _ in 0..501 {
            engine.next_frame();
        }
        for (voice, expected) in engine.synths[0].voices.iter().zip([440.0, 550.0, 880.0]) {
            assert!((voice.frequency - expected).abs() < 1e-8);
        }
        let mut engine = engine_with_rate(
            "Theory.root='A4';Theory.mode=null;Theory.tuning='slendro';\
             Synth[2]({decay:1}).notec.seq([-.5,5],1/64);",
            8000,
        );
        for _ in 0..251 {
            engine.next_frame();
        }
        assert!((engine.synths[0].voices[1].frequency - 880.0).abs() < 1e-9);
        assert!(engine.synths[0].voices[0].frequency < 440.0);
        let mut engine = engine_with_rate(
            "Theory.root='A4';Theory.mode=null;Theory.tuning='slendro';Theory.degree='+I';Synth().note(0);",
            8000,
        );
        engine.next_frame();
        assert!((engine.synths[0].voices[0].frequency - 880.0).abs() < 1e-9);
        engine.reset();
        engine
            .apply(AudioCommand::Degree(Harmony {
                offset: 0,
                degree: Some(5),
                scale: Scale::Major,
            }))
            .unwrap();
        engine
            .apply(AudioCommand::Note { id: 0, degree: 0 })
            .unwrap();
        engine.next_frame();
        let expected = 440.0 * 2.0_f64.powf((48.0 + 8.0 - 69.0) / 12.0);
        assert!((engine.synths[0].voices[0].frequency - expected).abs() < 1e-9);
    }
    fn synthesis_audio(source: &str) -> Vec<f32> {
        let mut engine = engine_with_rate(source, 8000);
        (0..2000).map(|_| engine.next_sample()).collect()
    }
    #[test]
    fn fades_start_at_commit_and_finish_exactly_while_transport_pauses() {
        for bpm in [60, 120] {
            let mut engine =
                engine_with_rate(&format!("Clock.bpm={bpm};var s=Synth({{gain:.4}});"), 8000);
            for _ in 0..1000 {
                engine.next_frame();
            }
            let start = engine.seconds();
            let duration = 60.0 / f64::from(bpm);
            engine
                .apply(AudioCommand::Param {
                    id: 0,
                    effect: false,
                    parameter: Parameter::Gain,
                    control: Control::Fade {
                        from: 0.0,
                        to: 0.4,
                        seconds: duration,
                    },
                })
                .unwrap();
            let mut fade = engine.synths[0].controls[0].unwrap();
            assert_eq!(fade.value(0.0, start), 0.0);
            assert!((fade.value(0.0, start + duration / 2.0) - 0.2).abs() < 1e-12);
            assert_eq!(fade.value(0.0, start + duration), 0.4);
            assert_eq!(fade.value(0.0, start + duration * 2.0), 0.4);
            engine.apply(AudioCommand::Transport(false)).unwrap();
            for _ in 0..1000 {
                assert_eq!(engine.next_frame(), [0.0; 2]);
            }
            assert_eq!(engine.seconds(), start);
            engine.apply(AudioCommand::Transport(true)).unwrap();
            for _ in 0..(duration * 8000.0) as usize {
                engine.next_frame();
            }
            let mut fade = engine.synths[0].controls[0].unwrap();
            assert_eq!(fade.value(engine.position(), engine.seconds()), 0.4);
        }
    }

    #[test]
    fn fades_stop_conflicting_sequences_and_preserve_restart_handles() {
        let mut runtime = crate::scripting::Runtime::new().unwrap();
        let program = runtime
            .evaluate(
                "var s=Synth({gain:.4});s.gain.seq([.2,.8],1/64);s.gain.fade(null,0,1/4);\
             console.log(s.gain[0].isRunning);",
            )
            .unwrap();
        assert_eq!(program.logs[0].1, "false");
        let mut engine = Engine::new(8000).unwrap();
        for command in &program.audio {
            engine.apply_ref(command).unwrap();
        }
        let mut previous = 0.4;
        for _ in 0..4001 {
            engine.next_frame();
            let mut fade = engine.synths[0].controls[0].unwrap();
            let current = fade.value(engine.position(), engine.seconds());
            assert!(current <= previous && previous - current <= 0.000101);
            previous = current;
        }
        assert_eq!(previous, 0.0);
        let program = runtime.evaluate("s.gain[0].start();").unwrap();
        for command in &program.audio {
            engine.apply_ref(command).unwrap();
        }
        engine.next_frame();
        assert!(matches!(
            engine.synths[0].controls[0].unwrap().source,
            AutomationSource::Value(_)
        ));
        engine.reset();
        assert!(engine.synths[0].controls[0].is_none());
    }

    #[test]
    fn gain_and_loudness_fades_reach_identical_endpoints_with_distinct_timbres() {
        let mut gain = engine_with_rate(
            "var s=FM({gain:.1,index:3,feedback:.2,decay:2});s.note(0);s.gain.fade(0,null,1/4);",
            8000,
        );
        let mut loudness = engine_with_rate(
            "var s=FM({gain:.1,index:3,feedback:.2,decay:2});s.note(0);s.loudness.fade(0,null,1/4);",
            8000,
        );
        let mut difference = 0.0_f32;
        for _ in 0..4001 {
            difference += (gain.next_sample() - loudness.next_sample()).abs();
        }
        assert!(difference > 1.0);
        let mut fade = gain.synths[0].controls[0].unwrap();
        assert_eq!(fade.value(gain.position(), gain.seconds()), 0.1);
        assert_eq!(loudness.synths[0].config.loudness, 1.0);
    }

    #[test]
    fn bitcrusher_quantizes_and_holds_independent_stereo_samples() {
        let mut effect = Effect::new(8000);
        effect.config = EffectConfig {
            kind: EffectKind::BitCrusher,
            mix: 1.0,
            sample_rate: 0.5,
            ..Default::default()
        };
        assert_eq!(
            effect.sample([0.3, -0.2], 0.0, 0.0, 8000.0, 120.0),
            [0.0; 2]
        );
        let captured = [19.0 / 64.0, -13.0 / 64.0];
        assert_eq!(
            effect.sample([0.3, -0.2], 0.0, 0.0, 8000.0, 120.0),
            captured
        );
        assert_eq!(
            effect.sample([-0.4, 0.1], 0.0, 0.0, 8000.0, 120.0),
            captured
        );
        effect.set_control(Parameter::SampleRate, Automation::constant(0.0));
        effect.set_control(Parameter::BitDepth, Automation::constant(0.25));
        assert_eq!(
            effect.sample([-0.4, 0.1], 0.0, 0.0, 8000.0, 120.0),
            captured
        );
        effect.set_control(Parameter::SampleRate, Automation::constant(1.0));
        assert_eq!(
            effect.sample([0.3, -0.2], 0.0, 0.0, 8000.0, 120.0),
            [4.0 / 16.0, -4.0 / 16.0]
        );
        effect.reset();
        assert_eq!(effect.held, [0.0; 2]);
        assert_eq!(effect.phase, 0.0);
    }

    #[test]
    fn bitcrusher_sequences_update_both_native_controls_at_the_event_boundary() {
        let mut engine = engine_with_rate(
            "var b=BitCrusher({sampleRate:1,bitDepth:.5});\
             Synth({decay:1}).fx.add(b).note(0);\
             b.sampleRate.seq([1,.5],1/64);b.bitDepth.seq([.5,.25],1/64);",
            8000,
        );
        for _ in 0..250 {
            assert!(
                engine
                    .next_frame()
                    .iter()
                    .all(|sample| sample.is_finite() && sample.abs() <= 1.0)
            );
        }
        assert!(matches!(
            engine.effects[0].controls[6].unwrap().source,
            AutomationSource::Value(1.0)
        ));
        engine.next_frame();
        assert!(matches!(
            engine.effects[0].controls[6].unwrap().source,
            AutomationSource::Value(0.5)
        ));
        assert!(matches!(
            engine.effects[0].controls[7].unwrap().source,
            AutomationSource::Value(0.25)
        ));
    }

    #[test]
    fn mutable_distortion_and_reverb_controls_reach_native_processing() {
        let mut effect = Effect::new(8000);
        effect.config = EffectConfig {
            kind: EffectKind::Distortion,
            mix: 1.0,
            ..Default::default()
        };
        effect.set_control(Parameter::Drive, Automation::constant(2.0));
        effect.set_control(Parameter::Pregain, Automation::constant(10.0));
        effect.set_control(Parameter::Postgain, Automation::constant(0.2));
        assert_eq!(
            effect.sample([0.1; 2], 0.0, 0.0, 8000.0, 120.0),
            [2.0_f64.tanh() * 0.2; 2]
        );
        effect.reset();
        effect.config = EffectConfig {
            kind: EffectKind::Reverb,
            mix: 0.0,
            dry: Some(0.25),
            wet1: Some(0.0),
            ..Default::default()
        };
        assert_eq!(
            effect.sample([0.4, 0.2], 0.0, 0.0, 8000.0, 120.0),
            [0.1, 0.05]
        );
        effect.set_control(Parameter::Dry, Automation::constant(0.5));
        assert_eq!(
            effect.sample([0.4, 0.2], 0.0, 0.0, 8000.0, 120.0),
            [0.2, 0.1]
        );
        effect.set_control(Parameter::Mix, Automation::constant(0.25));
        let output = effect.sample([0.4, 0.2], 0.0, 0.0, 8000.0, 120.0);
        assert!((output[0] - 0.3).abs() < 1e-12 && (output[1] - 0.15).abs() < 1e-12);
        let render = |room_size, damping, wet2| {
            let mut effect = Effect::new(8000);
            effect.config = EffectConfig {
                kind: EffectKind::Reverb,
                mix: 1.0,
                room_size: Some(room_size),
                damping,
                wet2,
                ..Default::default()
            };
            (0..2000)
                .map(|index| {
                    effect.sample(
                        if index == 0 { [0.4, 0.0] } else { [0.0; 2] },
                        0.0,
                        0.0,
                        8000.0,
                        120.0,
                    )
                })
                .collect::<Vec<_>>()
        };
        let baseline = render(0.5, 0.0, 0.0);
        assert_ne!(baseline, render(0.9, 0.0, 0.0));
        assert_ne!(baseline, render(0.5, 0.9, 0.0));
        assert_ne!(baseline, render(0.5, 0.0, 0.5));
        effect.set_control(Parameter::RoomSize, Automation::constant(0.9));
        effect.set_control(Parameter::Feedback, Automation::constant(0.5));
        assert!(effect.controls[11].is_none() && effect.config.room_size.is_none());
        effect.set_control(Parameter::RoomSize, Automation::constant(0.9));
        assert!(effect.controls[1].is_none());
    }
    fn audio_difference(first: &[f32], second: &[f32]) -> f32 {
        first.iter().zip(second).map(|(a, b)| (a - b).abs()).sum()
    }
    #[test]
    fn pwm_antialias_and_three_oscillator_detuning_change_native_audio() {
        let narrow =
            synthesis_audio("Synth('blank',{waveform:'pwm',pulsewidth:.1,decay:1}).note(0);");
        let wide =
            synthesis_audio("Synth('blank',{waveform:'pwm',pulsewidth:.8,decay:1}).note(0);");
        assert!(audio_difference(&narrow, &wide) > 10.0);
        let assigned = synthesis_audio(
            "var s=Synth('blank',{decay:1}).note(0);s.waveform='pwm';s.pulsewidth=.1;",
        );
        assert_eq!(assigned, narrow);
        let moving = synthesis_audio(
            "var s=Synth('blank',{waveform:'pwm',decay:1}).note(0);s.pulsewidth.seq([.1,.8],1/64);",
        );
        assert_eq!(&moving[..250], &narrow[..250]);
        assert!(audio_difference(&moving[250..], &narrow[250..]) > 1.0);
        let aliased = synthesis_audio(
            "Synth({waveform:'saw',frequency:3000,antialias:false,decay:1}).note(0);",
        );
        let corrected = synthesis_audio(
            "Synth({waveform:'saw',frequency:3000,antialias:true,decay:1}).note(0);",
        );
        assert!(audio_difference(&aliased, &corrected) > 10.0);
        let single = synthesis_audio("Synth({decay:1}).note(0);");
        let unison = synthesis_audio("Monosynth({decay:1}).note(0);");
        assert!(audio_difference(&single, &unison) < 1e-5);
        let detuned = synthesis_audio("Monosynth({decay:1,detune2:-.5,detune3:1}).note(0);");
        assert!(audio_difference(&unison, &detuned) > 10.0);
    }
    #[test]
    fn fm_and_pluck_extended_sequences_reach_their_synthesis_stages() {
        for (constructor, options, controls) in [
            (
                "FM",
                "index:8,cmRatio:3,feedback:.6",
                "s.index.seq(gen(8),1/4);s.cmRatio.seq(gen(3),1/4);s.feedback.seq(gen(.6),1/4);",
            ),
            ("Pluck", "blend:1", "s.blend.seq(gen(1),1/4);"),
        ] {
            let base = synthesis_audio(&format!("{constructor}().note(0);"));
            let configured = synthesis_audio(&format!("{constructor}({{{options}}}).note(0);"));
            let sequenced = synthesis_audio(&format!("var s={constructor}().note(0);{controls}"));
            assert_eq!(sequenced, configured);
            assert!(audio_difference(&base, &configured) > 1.0);
        }
    }
    #[test]
    fn finite_adsr_shapes_and_duration_updates_preserve_existing_note_snapshots() {
        let source = "var s=Synth({voices:2,useADSR:true,attack:ms(10),decay:ms(20),\
                      sustain:ms(30),sustainLevel:.5,release:ms(40)});s.note.seq(0,1);";
        let mut engine = engine_with_rate(source, 8000);
        for _ in 0..400 {
            engine.next_frame();
        }
        let first = engine.synths[0].voices[0];
        assert!((first.level - 0.5).abs() < 1e-9);
        assert!((first.gate - 0.06).abs() < 1e-9);
        engine
            .apply(AudioCommand::Param {
                id: 0,
                effect: false,
                parameter: Parameter::SustainTime,
                control: Control::Value(0.2),
            })
            .unwrap();
        engine
            .apply(AudioCommand::SynthSetting {
                id: 0,
                setting: SynthSetting::Shape(EnvelopeShape::Exponential),
            })
            .unwrap();
        engine
            .apply(AudioCommand::Note { id: 0, degree: 2 })
            .unwrap();
        engine.next_frame();
        assert!(matches!(
            engine.synths[0].voices[0].shape,
            EnvelopeShape::Linear
        ));
        assert!(matches!(
            engine.synths[0].voices[1].shape,
            EnvelopeShape::Exponential
        ));
        assert!((engine.synths[0].voices[1].gate - 0.23).abs() < 1e-9);
        for _ in 401..810 {
            engine.next_frame();
        }
        assert!(!engine.synths[0].voices[0].active);
        assert!(engine.synths[0].voices[1].active);
        let linear = synthesis_audio(source);
        let exponential =
            synthesis_audio(&source.replace("useADSR:true", "useADSR:true,shape:'exponential'"));
        assert!(audio_difference(&linear, &exponential) > 1.0);
        assert!(linear[810..].iter().all(|sample| *sample == 0.0));
    }
    #[test]
    fn filter_models_modes_and_extremes_are_distinct_finite_and_bypassable() {
        let mut rendered = Vec::new();
        for model in 1..=4 {
            rendered.push(synthesis_audio(&format!(
                "Synth({{waveform:'saw',decay:1,filterModel:{model},cutoff:.3,Q:.8}}).note(0);"
            )));
            for mode in 0..=3 {
                for cutoff in [0.0, 1.0] {
                    let config = SynthConfig {
                        filter_model: model,
                        filter_mode: mode,
                        ..Default::default()
                    };
                    let mut state = [0.0; 4];
                    for frame in 0..4000 {
                        let value = synth_filter(
                            &mut state,
                            config,
                            (frame as f64 * 0.17).sin() * 16.0,
                            cutoff,
                            1.0,
                            8000.0,
                        );
                        assert!(value.is_finite() && value.abs() < 4096.0);
                        assert!(
                            state
                                .iter()
                                .all(|value| value.is_finite() && value.abs() < 4096.0)
                        );
                    }
                }
            }
        }
        for first in 0..4 {
            for second in first + 1..4 {
                assert!(audio_difference(&rendered[first], &rendered[second]) > 0.1);
            }
        }
        let bypassed = synthesis_audio(
            "var s=Synth({waveform:'saw',decay:1,filterModel:0}).note(0);s.cutoff=.2;s.Q=.9;s.filterMult=16;",
        );
        let dry = synthesis_audio("Synth({waveform:'saw',decay:1}).note(0);");
        assert_eq!(bypassed, dry);
        let disabled = synthesis_audio(
            "var s=Synth({waveform:'saw',decay:1,filter:false}).note(0);s.cutoff=.2;s.Q=.9;",
        );
        assert_eq!(disabled, dry);
        let fixed = synthesis_audio("Synth({waveform:'saw',decay:1,cutoff:.2}).note(0);");
        let enveloped =
            synthesis_audio("Synth({waveform:'saw',decay:1,cutoff:.2,filterMult:2}).note(0);");
        assert!(audio_difference(&fixed, &enveloped) > 1.0);
    }
    #[test]
    fn loudness_changes_timbre_while_gain_only_scales_final_output() {
        let base = synthesis_audio("FM({gain:.1,index:3,feedback:.2}).note(0);");
        let gain = synthesis_audio("FM({gain:.2,index:3,feedback:.2}).note(0);");
        let loudness = synthesis_audio("FM({gain:.1,loudness:2,index:3,feedback:.2}).note(0);");
        for (base, gain) in base.iter().zip(&gain) {
            assert!((gain.atanh() - 2.0 * base.atanh()).abs() < 1e-6);
        }
        assert!(audio_difference(&gain, &loudness) > 1.0);
        let sampled = synthesis_audio(
            "var s=FM({gain:.1,index:3,feedback:.2});s.loudnessV.seq(2);s.note(0);",
        );
        assert_eq!(sampled, loudness);
    }
    use crate::scripting::Runtime;

    fn engine_with_script(script: &str) -> Engine {
        engine_with_rate(script, 48_000)
    }
    fn engine_with_rate(script: &str, rate: u32) -> Engine {
        let mut runtime = Runtime::new().unwrap();
        runtime.set_sample_rate(rate).unwrap();
        let program = runtime.evaluate(script).unwrap();
        let mut engine = Engine::new(rate).unwrap();
        for command in program.audio {
            engine.apply(command).unwrap();
        }
        engine
    }
    #[test]
    fn seeded_random_notes_timings_and_properties_reproduce_native_audio() {
        let source = |seed| {
            format!(
                "Gibber.seed={seed};var s=Synth({{decay:.1,gain:.2}});\
            s.notef.seq([Rndf(220,880),330,440].rnd(),[1/64,1/128].rnd());\
            s.gain.seq(Rndf(.1,.3),1/128);"
            )
        };
        let mut first = engine_with_rate(&source(42), 8000);
        let mut second = engine_with_rate(&source(42), 8000);
        let mut different = engine_with_rate(&source(43), 8000);
        let mut changed = false;
        for _ in 0..8000 {
            let a = first.next_frame();
            assert_eq!(a, second.next_frame());
            changed |= a != different.next_frame();
            assert!(a.iter().all(|value| value.is_finite()));
        }
        assert!(changed);
    }

    #[test]
    fn random_chords_pan_time_properties_and_signal_parameters_sample_fresh_values() {
        let mut engine = engine_with_rate(
            "Gibber.seed=42;Gibber.compatibility='upstream';var s=Synth[4]({decay:.1});\
             s.chord.seq(Rndi(0,3,4),1/64);s.pan.seq(Rndi(0,1),1/64);\
             s.decay.seq(Rndf(.01,.02),1/64);var a=gen(cycle(2));a.p0.seq(Rndf(1,4),1/64);",
            8000,
        );
        let mut negative = false;
        let mut positive = false;
        let mut previous = None;
        let mut changed = false;
        for frame in 0..4001 {
            assert!(engine.next_frame().iter().all(|value| value.is_finite()));
            let pan = engine.synths[0].controls[1]
                .unwrap()
                .value(engine.position(), engine.seconds());
            assert!(pan == -1.0 || pan == 1.0, "{pan}");
            negative |= pan == -1.0;
            positive |= pan == 1.0;
            let decay = engine.synths[0].controls[3]
                .unwrap()
                .value(engine.position(), engine.seconds());
            assert!((0.02..=0.04).contains(&decay), "{decay}");
            if frame % 250 == 0 {
                let frequencies = engine.synths[0].voices.map(|voice| voice.frequency);
                let chord = &frequencies[..4];
                for (index, value) in chord.iter().enumerate() {
                    assert!(!chord[..index].contains(value));
                }
                changed |= previous.is_some_and(|last| last != frequencies);
                previous = Some(frequencies);
            }
        }
        assert!(negative && positive && changed);
        assert!(!engine.take_signal_error());
    }

    #[test]
    fn stopping_random_sequences_preserves_their_stream_until_restart_and_clear() {
        let mut engine = engine_with_rate("Gibber.seed=42;Synth().note.seq(Rndi(0,7),1/64);", 8000);
        engine.next_frame();
        let state = match engine.sequences[0].unwrap().body {
            SequenceBody::Notes(notes) => notes.random,
            _ => panic!("Expected a note sequence"),
        };
        engine
            .apply(AudioCommand::SequenceControl {
                target: SequenceTarget::Note { id: 0 },
                number: Some(0),
                action: SequenceAction::Stop,
                delay: 0.0,
            })
            .unwrap();
        for _ in 0..1000 {
            engine.next_frame();
        }
        let SequenceBody::Notes(notes) = engine.sequences[0].unwrap().body else {
            panic!("Expected notes");
        };
        assert_eq!(notes.random, state);
        engine
            .apply(AudioCommand::SequenceControl {
                target: SequenceTarget::Note { id: 0 },
                number: Some(0),
                action: SequenceAction::Start,
                delay: 0.0,
            })
            .unwrap();
        engine.next_frame();
        let SequenceBody::Notes(notes) = engine.sequences[0].unwrap().body else {
            panic!("Expected notes");
        };
        assert_ne!(notes.random, state);
        engine.reset();
        assert_eq!(engine.sequence_count, 0);
    }
    #[test]
    fn generated_notes_and_callable_chords_sample_native_graphs() {
        let mut engine = engine_with_rate(
            "var base=2;var pattern=()=>base+cycle(1)*2;Synth().note.seq(pattern,1/16);",
            8000,
        );
        engine.next_frame();
        assert_eq!(
            engine.synths[0].voices[0].frequency,
            Scale::Minor.frequency(48, 2)
        );
        for _ in 1..1000 {
            engine.next_frame();
        }
        engine.next_frame();
        assert_eq!(
            engine.synths[0].voices[0].frequency,
            Scale::Minor.frequency(48, 3)
        );
        let mut engine = engine_with_rate("Synth().note.seq(gen(-.5),1/4);", 8000);
        engine.next_frame();
        assert_eq!(
            engine.synths[0].voices[0].frequency,
            Scale::Minor.frequency(48, 0)
        );
        let mut engine = engine_with_rate(
            "Synth({voices:3}).chord.seq(()=>[cycle(1)*2,2,4],1/16);",
            8000,
        );
        engine.next_frame();
        for (voice, degree) in engine.synths[0].voices.iter().zip([0, 2, 4]) {
            assert_eq!(voice.frequency, Scale::Minor.frequency(48, degree));
        }
        for _ in 1..1000 {
            engine.next_frame();
        }
        engine.next_frame();
        assert_eq!(
            engine.synths[0].voices[0].frequency,
            Scale::Minor.frequency(48, 1)
        );
        for source in [
            "function pattern(){return 4;}Synth().note.seq(pattern,1/4);",
            "Synth().note.seq(function(){return 4;},1/4);",
            "Synth({voices:3}).chord.seq([[gen(4),2,0]],1/4);",
        ] {
            let mut engine = engine_with_rate(source, 8000);
            engine.next_frame();
            assert_eq!(
                engine.synths[0].voices[0].frequency,
                Scale::Minor.frequency(48, 4)
            );
        }
    }
    #[test]
    fn generated_entries_mix_with_static_values_and_rests() {
        let mut engine = engine_with_rate(
            "var s=Synth({voices:4});s.note.seq([gen(2),()=>4,_,0],1/16);\
             s.loudnessV.seq([gen(.25),()=>.5,.75]);",
            8000,
        );
        for _ in 0..3001 {
            engine.next_frame();
        }
        for (index, (degree, gain)) in [(2, 0.25), (4, 0.5), (0, 0.75)].into_iter().enumerate() {
            assert_eq!(
                engine.synths[0].voices[index].frequency,
                Scale::Minor.frequency(48, degree)
            );
            assert_eq!(engine.synths[0].voices[index].loudness_v, gain);
        }
        assert!(!engine.synths[0].voices[3].active);
        let mut engine = engine_with_rate(
            "var h=Hat({voices:2});h.trigger.seq([gen(0),()=>.5,1],1/16);",
            8000,
        );
        for _ in 0..2001 {
            engine.next_frame();
        }
        assert_eq!(engine.synths[0].voices[0].velocity, 0.5);
        assert_eq!(engine.synths[0].voices[1].velocity, 1.0);
        let mut engine = engine_with_rate(
            "var s=Synth({voices:2});s.loudnessV.seq([()=>null,()=>.5]);s.note.seq([()=>null,()=>_,0,2],1/16);",
            8000,
        );
        for _ in 0..3001 {
            engine.next_frame();
        }
        assert_eq!(
            engine.synths[0].voices[0].frequency,
            Scale::Minor.frequency(48, 0)
        );
        assert_eq!(engine.synths[0].voices[0].gain_v, 1.0);
        assert_eq!(
            engine.synths[0].voices[1].frequency,
            Scale::Minor.frequency(48, 2)
        );
        assert_eq!(engine.synths[0].voices[1].loudness_v, 0.5);
        let mut engine = engine_with_rate(
            "var chord=[0,2,4];Synth({voices:3}).chord.seq(()=>chord,1/4);",
            8000,
        );
        engine.next_frame();
        assert_eq!(
            engine.synths[0].voices[2].frequency,
            Scale::Minor.frequency(48, 4)
        );
    }
    #[test]
    fn mixed_generated_envelope_entries_keep_their_event_time_units() {
        let mut engine = engine_with_rate(
            "var s=Synth({voices:2});s.decay.seq([ms(50),gen(1/16)]);\
             s.note.seq([0,2],1/16);",
            8000,
        );
        for _ in 0..1001 {
            engine.next_frame();
        }
        assert_eq!(engine.synths[0].voices[0].envelope.unwrap()[1], 0.05);
        assert_eq!(engine.synths[0].voices[1].envelope.unwrap()[1], 0.125);
        assert!(
            Runtime::new()
                .unwrap()
                .evaluate("Synth().attack.seq([ms(50),gen(100)]);")
                .is_err()
        );
    }
    #[test]
    fn rests_do_not_consume_note_sampled_controls_and_zero_is_a_note() {
        let mut engine = engine_with_rate(
            "var s=Synth({voices:2});s.loudnessV.seq([.2,.8]);s.note.seq([_,0,null,1],1/16);",
            8000,
        );
        for _ in 0..1000 {
            engine.next_frame();
        }
        assert_eq!(engine.synths[0].next_voice, 0);
        engine.next_frame();
        assert_eq!(
            engine.synths[0].voices[0].frequency,
            Scale::Minor.frequency(48, 0)
        );
        assert_eq!(engine.synths[0].voices[0].loudness_v, 0.2);
        for _ in 1001..3000 {
            engine.next_frame();
        }
        engine.next_frame();
        assert_eq!(engine.synths[0].voices[1].loudness_v, 0.8);
        assert_eq!(
            engine.synths[0].voices[1].frequency,
            Scale::Minor.frequency(48, 1)
        );
        let mut engine = engine_with_rate(
            "var h=Hat({voices:2});h.loudnessV.seq([.2,.8]);h.trigger.seq([_,0,1,.5],1/16);",
            8000,
        );
        for _ in 0..2000 {
            engine.next_frame();
        }
        assert_eq!(engine.synths[0].next_voice, 0);
        engine.next_frame();
        assert_eq!(engine.synths[0].voices[0].loudness_v, 0.2);
    }
    #[test]
    fn note_sampled_controls_are_captured_by_each_voice() {
        let mut engine = engine_with_rate(
            "var s=Synth({voices:2,sustain:.7});s.loudnessV.seq([.25,.75]);\
             s.cutoffV.seq([.2,.8],null);s.QV.seq(gen(.5+cycle(1)*.25));\
             s.decay.seq([1/8,1/4]);s.note.seq([0,2],1/16);",
            8000,
        );
        engine.next_frame();
        assert_eq!(engine.synths[0].voices[0].loudness_v, 0.25);
        assert_eq!(engine.synths[0].voices[0].cutoff_v, Some(0.2));
        assert_eq!(engine.synths[0].voices[0].q_v, Some(0.5));
        assert_eq!(engine.synths[0].voices[0].envelope.unwrap()[1], 0.25);
        for _ in 1..1000 {
            engine.next_frame();
        }
        engine.next_frame();
        let [first, second, ..] = engine.synths[0].voices;
        assert_eq!(first.loudness_v, 0.25);
        assert_eq!(first.cutoff_v, Some(0.2));
        assert_eq!(first.q_v, Some(0.5));
        assert_eq!(first.envelope.unwrap()[1], 0.25);
        assert_eq!(second.loudness_v, 0.75);
        assert_eq!(second.cutoff_v, Some(0.8));
        assert!(
            (second.q_v.unwrap() - (0.5 + std::f64::consts::FRAC_1_SQRT_2 * 0.25)).abs() < 1e-9
        );
        assert_eq!(second.envelope.unwrap()[1], 0.5);
        assert!(first.filter.iter().any(|value| value.abs() > 1e-6));
    }
    #[test]
    fn simultaneous_notes_sample_controls_individually_after_timed_events() {
        let mut engine = engine_with_rate(
            "var s=Synth({voices:2});s.note.seq(0,1/4,0);s.note.seq(7,1/4,1);\
             s.gain.seq(.1,1/4);s.loudnessV.seq([.2,.8]);",
            8000,
        );
        engine.next_frame();
        assert_eq!(engine.synths[0].voices[0].loudness_v, 0.2);
        assert_eq!(engine.synths[0].voices[1].loudness_v, 0.8);
        assert_eq!(
            engine.synths[0].controls[0]
                .as_mut()
                .unwrap()
                .value(0.0, 0.0),
            0.1
        );
        let mut engine = engine_with_rate(
            "var s=Synth({voices:2});s.note.seq([0,2],1/16);s.loudnessV.seq([.2,.8],1/16);",
            8000,
        );
        engine.next_frame();
        assert_eq!(engine.synths[0].voices[0].loudness_v, 0.2);
        for _ in 1..1000 {
            engine.next_frame();
        }
        engine.next_frame();
        assert_eq!(engine.synths[0].voices[1].loudness_v, 0.8);
    }
    #[test]
    fn sample_choices_remain_bound_to_their_allocated_voices_and_clear_releases_banks() {
        let mut engine = engine_with_rate("Synth({voices:2,sustain:1,hold:1});", 8000);
        let first = Arc::new(SampleData {
            samples: vec![0.5; 8000].into_boxed_slice(),
            sample_rate: 8000,
        });
        let second = Arc::new(SampleData {
            samples: vec![-0.5; 8000].into_boxed_slice(),
            sample_rate: 8000,
        });
        for (index, data) in [first.clone(), second.clone()].into_iter().enumerate() {
            engine
                .apply(AudioCommand::SampleSlot { id: 0, index, data })
                .unwrap();
        }
        engine
            .apply(AudioCommand::Note { id: 0, degree: 0 })
            .unwrap();
        engine.next_frame();
        engine
            .apply(AudioCommand::Param {
                id: 0,
                effect: false,
                parameter: Parameter::Pick,
                control: Control::Value(1.0),
            })
            .unwrap();
        engine
            .apply(AudioCommand::Note { id: 0, degree: 0 })
            .unwrap();
        engine.next_frame();
        assert_eq!(engine.synths[0].voices[0].sample_index, 0);
        assert_eq!(engine.synths[0].voices[1].sample_index, 1);
        engine
            .apply(AudioCommand::Param {
                id: 0,
                effect: false,
                parameter: Parameter::Pick,
                control: Control::Value(0.0),
            })
            .unwrap();
        engine.next_frame();
        assert_eq!(engine.synths[0].voices[1].sample_index, 1);
        engine.reset();
        assert_eq!(Arc::strong_count(&first), 1);
        assert_eq!(Arc::strong_count(&second), 1);
    }
    #[test]
    fn delayed_note_sampled_controls_wait_for_an_eligible_note() {
        let mut engine = engine_with_rate(
            "var s=Synth({voices:4});s.loudnessV.seq([.2,.8],null,0,ms(125));s.note.seq(0,1/32);",
            8000,
        );
        for _ in 0..1501 {
            engine.next_frame();
        }
        assert_eq!(engine.synths[0].voices[0].gain_v, 1.0);
        assert_eq!(engine.synths[0].voices[1].gain_v, 1.0);
        assert_eq!(engine.synths[0].voices[2].loudness_v, 0.2);
        assert_eq!(engine.synths[0].voices[3].loudness_v, 0.8);
    }
    #[test]
    fn envelope_stages_and_delay_taps_use_their_documented_time_units() {
        for bpm in [60, 120] {
            let mut engine = engine_with_rate(
                &format!(
                    "Clock.bpm={bpm};var s=Synth({{attack:1/32,decay:1/4,release:ms(125),sustain:.5,hold:2}});\
                 s.note(0);Hat({{decay:.125}});Delay({{time:1/8,feedback:0,mix:1}});"
                ),
                8000,
            );
            let config = engine.synths[0].config;
            let whole_note = 240.0 / f64::from(bpm);
            assert_eq!(config.attack, whole_note / 32.0);
            assert_eq!(config.decay, whole_note / 4.0);
            assert_eq!(config.release, 0.125);
            assert_eq!(engine.synths[1].config.decay, 0.125);
            for _ in 0..(config.attack * 8000.0).round() as usize {
                engine.next_frame();
            }
            assert!((engine.synths[0].voices[0].level - 1.0).abs() < 1e-9);
            for _ in 0..(config.decay * 4000.0).round() as usize {
                engine.next_frame();
            }
            assert!((engine.synths[0].voices[0].level - 0.75).abs() < 1e-9);
            let delay_frames = (whole_note / 8.0 * 8000.0).round() as usize;
            let effect = &mut engine.effects[0];
            for frame in 0..=delay_frames {
                let input = if frame == 0 { [1.0; 2] } else { [0.0; 2] };
                let output =
                    effect.sample(input, 0.0, frame as f64 / 8000.0, 8000.0, f64::from(bpm));
                assert_eq!(
                    output,
                    if frame == delay_frames {
                        [1.0; 2]
                    } else {
                        [0.0; 2]
                    }
                );
            }
        }
    }

    #[test]
    fn time_property_sequences_convert_at_events_and_keep_explicit_sample_times() {
        let mut engine = engine_with_rate(
            "var s=Synth();s.decay.seq([1/8,1/8,ms(125),samples(1000)],1/4);",
            8000,
        );
        for _ in 0..4000 {
            engine.next_frame();
        }
        assert_eq!(engine.synths[0].config.decay, 0.25);
        engine.apply(AudioCommand::Tempo(240.0)).unwrap();
        assert_eq!(engine.synths[0].config.decay, 0.25);
        engine.next_frame();
        assert_eq!(engine.synths[0].config.decay, 0.125);
        for _ in 0..4000 {
            engine.next_frame();
        }
        assert_eq!(engine.synths[0].config.decay, 0.125);
    }

    #[test]
    fn generated_note_patterns_use_hertz_and_continue_at_their_captured_frequency() {
        for bpm in [60, 120] {
            let mut engine = engine_with_rate(
                &format!("Clock.bpm={bpm};Synth().note.seq(sine(btof(4),7,0),1/4);"),
                8000,
            );
            for _ in 0..(8000 * 60 / bpm) {
                engine.next_frame();
            }
            engine.apply(AudioCommand::Tempo(240.0)).unwrap();
            engine.next_frame();
            assert_eq!(
                engine.synths[0].voices[0].frequency,
                Scale::Minor.frequency(48, 7)
            );
            for _ in 0..2000 {
                engine.next_frame();
            }
            let degree = if bpm == 60 { 6 } else { 5 };
            assert_eq!(
                engine.synths[0].voices[0].frequency,
                Scale::Minor.frequency(48, degree)
            );
        }
        let mut engine = Engine::new(8000).unwrap();
        for _ in 0..2000 {
            engine.next_frame();
        }
        let program = Runtime::new()
            .unwrap()
            .evaluate("var s=Synth();s.gain=lfo(1,.1,.5);s.note.seq(sine(1,7,0),1/4);")
            .unwrap();
        for command in program.audio {
            engine.apply(command).unwrap();
        }
        let time = engine.seconds();
        let position = engine.position();
        engine.next_frame();
        assert_eq!(
            engine.synths[0].voices[0].frequency,
            Scale::Minor.frequency(48, 0)
        );
        assert_eq!(
            engine.synths[0].controls[0].unwrap().value(position, time),
            0.5
        );
    }

    #[test]
    fn native_signals_preserve_phase_through_tempo_changes_and_pause_but_reset_cleanly() {
        let source = "var s=Synth();s.gain=gen(beats(4));s.pan=gen(cycle(btof(4)));";
        let mut engine = engine_with_rate(source, 8000);
        for _ in 0..4001 {
            engine.next_frame();
        }
        let mut control = engine.synths[0].controls[0].unwrap();
        assert!((control.value(engine.position(), engine.seconds()) - 0.25).abs() < 1e-9);
        engine.apply(AudioCommand::Tempo(240.0)).unwrap();
        for _ in 0..2000 {
            engine.next_frame();
        }
        let clock = (engine.position(), engine.seconds());
        let before = engine.synths[0].controls[0].unwrap();
        let phase = before.signal_state.unwrap().value(
            match before.source {
                AutomationSource::Signal(signal) => signal,
                _ => unreachable!(),
            },
            clock.1,
        );
        assert!((phase - 0.375).abs() < 1e-9);
        engine.apply(AudioCommand::Transport(false)).unwrap();
        for _ in 0..1000 {
            assert_eq!(engine.next_frame(), [0.0; 2]);
        }
        assert_eq!((engine.position(), engine.seconds()), clock);
        engine.apply(AudioCommand::Transport(true)).unwrap();
        engine.next_frame();
        assert!(
            (engine.synths[0].controls[0]
                .unwrap()
                .value(engine.position(), engine.seconds())
                - phase
                - 0.0000625)
                .abs()
                < 1e-9
        );
        engine.reset();
        let program = Runtime::new().unwrap().evaluate(source).unwrap();
        for command in program.audio {
            engine.apply(command).unwrap();
        }
        engine.next_frame();
        let control = engine.synths[0].controls[0].as_mut().unwrap();
        assert_eq!(control.value(0.0, 0.0), 0.0);
    }

    #[test]
    fn acid_modulation_uses_a_ramp_and_fades_keep_their_captured_duration() {
        let mut engine = engine_with_rate(
            "var h=Hat();h.decay=gen(.02+cycle(beats(16)*4)*.0125);\
             var s=Synth({gain:.4});s.gain.fade(0,null,1/4);",
            8000,
        );
        for _ in 0..2001 {
            engine.next_frame();
        }
        let position = engine.position();
        let seconds = engine.seconds();
        let gain = engine.synths[1].controls[0]
            .as_mut()
            .unwrap()
            .value(position, seconds);
        assert!((gain - 0.2001).abs() < 1e-9);
        engine.apply(AudioCommand::Transport(false)).unwrap();
        for _ in 0..1000 {
            assert_eq!(engine.next_frame(), [0.0; 2]);
        }
        engine.apply(AudioCommand::Transport(true)).unwrap();
        engine.apply(AudioCommand::Tempo(240.0)).unwrap();
        for _ in 0..2000 {
            engine.next_frame();
        }
        assert!(
            (engine.synths[0].config.decay
                - (0.02 + 0.0125 * (std::f64::consts::TAU / 16.0).sin()))
            .abs()
                < 1e-5
        );
        let position = engine.position();
        let seconds = engine.seconds();
        assert_eq!(
            engine.synths[1].controls[0]
                .as_mut()
                .unwrap()
                .value(position, seconds),
            0.4
        );
    }
    #[test]
    fn sequence_targets_and_ids_coexist_and_replace_independently() {
        let mut runtime = Runtime::new().unwrap();
        let mut engine = Engine::new(8000).unwrap();
        let program=runtime.evaluate("var s=Synth({voices:4});s.note.seq(0,1/4,0);s.note.seq(7,1/4,1);s.chord.seq([[2,4]],1/4,0);").unwrap();
        for command in program.audio {
            engine.apply(command).unwrap();
        }
        engine.next_frame();
        for (voice, degree) in engine.synths[0].voices.iter().zip([0, 7, 2, 4]) {
            assert_eq!(voice.frequency, Scale::Minor.frequency(48, degree));
        }
        for command in runtime
            .evaluate("var old=s.note[0];s.note.seq(1,1/4,0);s.note[0].clear();")
            .unwrap()
            .audio
        {
            engine.apply(command).unwrap();
        }
        assert_eq!(engine.sequences.iter().flatten().count(), 2);
        assert!(
            engine
                .sequences
                .iter()
                .flatten()
                .all(|entry| entry.target != SequenceTarget::Note { id: 0 }
                    || entry.clock.number == 1)
        );
        assert!(runtime.evaluate("old.start();").is_err());
    }
    #[test]
    fn stopped_instruments_restart_sequences_without_resetting_indices() {
        let mut runtime = Runtime::new().unwrap();
        let mut engine = Engine::new(8000).unwrap();
        for command in runtime
            .evaluate("var s=Synth();s.note.seq([0,2],1/4);")
            .unwrap()
            .audio
        {
            engine.apply(command).unwrap();
        }
        engine.next_frame();
        for command in runtime.evaluate("s.stop();s.note(7);").unwrap().audio {
            engine.apply(command).unwrap();
        }
        engine.next_frame();
        assert_eq!(
            engine.synths[0].voices[0].frequency,
            Scale::Minor.frequency(48, 7)
        );
        for _ in 0..8000 {
            engine.next_frame();
        }
        for command in runtime.evaluate("s.note[0].start(ms(125));").unwrap().audio {
            engine.apply(command).unwrap();
        }
        for _ in 0..1000 {
            engine.next_frame();
        }
        assert_eq!(
            engine.synths[0].voices[0].frequency,
            Scale::Minor.frequency(48, 7)
        );
        engine.next_frame();
        assert_eq!(
            engine.synths[0].voices[0].frequency,
            Scale::Minor.frequency(48, 2)
        );
        for command in runtime.evaluate("s.dispose();").unwrap().audio {
            engine.apply(command).unwrap();
        }
        assert!(engine.sequences.iter().all(Option::is_none));
        assert_eq!(engine.next_frame(), [0.0, 0.0]);
    }
    #[test]
    fn captured_delays_survive_tempo_changes_and_obey_quantization() {
        let mut engine = engine_with_rate("Synth().note.seq(4,1/4,0,1/4);", 8000);
        for _ in 0..2000 {
            engine.next_frame();
        }
        engine.apply(AudioCommand::Tempo(240.0)).unwrap();
        for _ in 0..2000 {
            engine.next_frame();
        }
        assert_eq!(engine.synths[0].voices[0].frequency, 0.0);
        engine.next_frame();
        assert_eq!(
            engine.synths[0].voices[0].frequency,
            Scale::Minor.frequency(48, 4)
        );
        let mut engine = engine_with_rate(
            "Clock.quantize=1/4;Synth().note.seq(7,1/4,0,ms(125));",
            8000,
        );
        for _ in 0..4000 {
            engine.next_frame();
        }
        assert_eq!(engine.synths[0].voices[0].frequency, 0.0);
        engine.next_frame();
        assert_eq!(
            engine.synths[0].voices[0].frequency,
            Scale::Minor.frequency(48, 7)
        );
    }
    #[test]
    fn stopped_sequences_keep_capacity_until_explicit_clear() {
        let mut engine = Engine::new(8000).unwrap();
        let mut runtime = Runtime::new().unwrap();
        for command in runtime
            .evaluate("var synths=Array.from({length:9},()=>Synth());")
            .unwrap()
            .audio
        {
            engine.apply(command).unwrap();
        }
        for id in 0..8 {
            for command in runtime
                .evaluate(&format!(
                    "for(var n=0;n<8;n++)synths[{id}].note.seq(n,1/4,n);"
                ))
                .unwrap()
                .audio
            {
                engine.apply(command).unwrap();
            }
        }
        for command in runtime.evaluate("synths[0].stop();").unwrap().audio {
            engine.apply(command).unwrap();
        }
        assert!(
            runtime
                .evaluate("synths[8].note.seq(0);")
                .err()
                .unwrap()
                .contains("At most 64")
        );
        for command in runtime
            .evaluate("synths[0].note[0].clear();synths[8].note.seq(0);")
            .unwrap()
            .audio
        {
            engine.apply(command).unwrap();
        }
        assert_eq!(engine.sequences.iter().flatten().count(), 64);
    }
    #[test]
    fn reused_slots_keep_registration_order_for_simultaneous_property_events() {
        let mut engine = engine_with_rate(
            "var s=Synth();s.gain.seq(.1,1/4,0);s.gain.seq(.2,1/4,1);s.gain[0].clear();s.gain.seq(.3,1/4,0);",
            8000,
        );
        engine.next_frame();
        assert_eq!(engine.synths[0].controls[0].unwrap().value(0.0, 0.0), 0.3);
    }
    #[test]
    fn property_sequence_clear_preserves_siblings_and_effect_stop_preserves_bus() {
        let mut runtime = Runtime::new().unwrap();
        let mut engine = Engine::new(8000).unwrap();
        for command in runtime.evaluate("var s=Synth();s.gain.seq(.1,1/4,0);s.gain.seq(.2,1/4,1);var e=Delay();e.feedback.seq(.3,1/4);").unwrap().audio{
            engine.apply(command).unwrap();
        }
        engine.next_frame();
        assert_eq!(engine.synths[0].controls[0].unwrap().value(0.0, 0.0), 0.2);
        for command in runtime
            .evaluate("s.gain[0].clear();e.stop();e.mix=.25;")
            .unwrap()
            .audio
        {
            engine.apply(command).unwrap();
        }
        assert_eq!(engine.sequences.iter().flatten().count(), 2);
        assert!(engine.effects[0].active);
        for command in runtime
            .evaluate("s.gain[1].stop();s.gain[1].start();e.dispose();")
            .unwrap()
            .audio
        {
            engine.apply(command).unwrap();
        }
        assert_eq!(engine.sequences.iter().flatten().count(), 1);
        assert!(!engine.effects[0].active);
        engine.reset();
        assert!(engine.sequences.iter().all(Option::is_none));
    }
    #[test]
    fn sequence_is_sample_accurate_and_tempo_changes_preserve_musical_position() {
        let mut engine = engine_with_script("var s = Synth(); s.note.seq([0, 4, 7], 1/4);");
        engine.next_sample();
        assert_eq!(
            engine.synths[0].voices[0].frequency,
            Scale::Minor.frequency(48, 0)
        );
        for _ in 1..12_000 {
            engine.next_sample();
        }
        engine.apply(AudioCommand::Tempo(240.0)).unwrap();
        for _ in 0..6_000 {
            engine.next_sample();
        }
        assert_eq!(
            engine.synths[0].voices[0].frequency,
            Scale::Minor.frequency(48, 0)
        );
        engine.next_sample();
        assert_eq!(
            engine.synths[0].voices[0].frequency,
            Scale::Minor.frequency(48, 4)
        );
    }
    #[test]
    fn fractional_durations_do_not_accumulate_sample_rounding() {
        let mut engine = engine_with_script("var s = Synth(); s.note.seq([0, 1, 2], 1/7);");
        for sample in 0..200_000 {
            engine.next_sample();
            let expected = (sample as f64 / (96_000.0 / 7.0)).floor() as usize + 1;
            assert_eq!(
                match &engine.sequences[0].as_ref().unwrap().body {
                    SequenceBody::Notes(notes) => notes.note_index,
                    _ => panic!("expected a note sequence"),
                },
                expected,
                "sample {sample}"
            );
        }
    }
    #[test]
    fn t13_live_edits_preserve_phase_shared_consumers_and_unrelated_sequences() {
        let mut runtime = crate::scripting::Runtime::new().unwrap();
        let mut engine = Engine::new(8000).unwrap();
        for command in runtime
            .evaluate(
                "var a=Synth[1](),b=Synth[1](),c=Synth[1](),notes=[0,1,2,3];\
                a.note.seq(notes,1/64);b.note.seq(notes,1/64);c.note.seq([7],1/64);",
            )
            .unwrap()
            .audio
        {
            engine.apply(command).unwrap();
        }
        for _ in 0..751 {
            engine.next_frame();
        }
        for command in runtime.evaluate("notes.set([4,5,6]);").unwrap().audio {
            engine.apply(command).unwrap();
        }
        for _ in 0..250 {
            engine.next_frame();
        }
        for id in [0, 1] {
            assert_eq!(
                engine.synths[id].voices[0].frequency,
                Scale::Minor.frequency(48, 5)
            );
        }
        assert_eq!(
            engine.synths[2].voices[0].frequency,
            Scale::Minor.frequency(48, 7)
        );
        for command in runtime
            .evaluate("b.note[0].clear();notes.range(0,1).reverse();")
            .unwrap()
            .audio
        {
            engine.apply(command).unwrap();
        }
        for _ in 0..500 {
            engine.next_frame();
        }
        assert_eq!(
            engine.synths[0].voices[0].frequency,
            Scale::Minor.frequency(48, 6)
        );
        assert_eq!(
            engine.synths[2].voices[0].frequency,
            Scale::Minor.frequency(48, 7)
        );
        assert!(!engine.take_signal_error());
    }
    #[test]
    fn t13_transformations_run_before_notes_and_restore_native_snapshots() {
        let mut runtime = crate::scripting::Runtime::new().unwrap();
        let mut engine = Engine::new(8000).unwrap();
        for command in runtime
            .evaluate(
                "var s=Synth[1](),notes=[0,1];s.note.seq(notes,1/64);\
                notes.transpose.seq(1,1/64);notes.reset.seq(1,1/32);",
            )
            .unwrap()
            .audio
        {
            engine.apply(command).unwrap();
        }
        engine.next_frame();
        assert_eq!(
            engine.synths[0].voices[0].frequency,
            Scale::Minor.frequency(48, 0)
        );
        for _ in 0..250 {
            engine.next_frame();
        }
        assert_eq!(
            engine.synths[0].voices[0].frequency,
            Scale::Minor.frequency(48, 2)
        );
        for _ in 0..250 {
            engine.next_frame();
        }
        assert_eq!(
            engine.synths[0].voices[0].frequency,
            Scale::Minor.frequency(48, 0)
        );
        for command in runtime
            .evaluate(
                "notes.transpose[0].clear();notes.reset[0].clear();\
                notes.transpose.seq(3,1);notes.store.seq(1,1);",
            )
            .unwrap()
            .audio
        {
            engine.apply(command).unwrap();
        }
        engine.next_frame();
        for command in runtime
            .evaluate(
                "notes.transpose[0].clear();notes.store[0].clear();\
                notes.reset();notes.switch(1);",
            )
            .unwrap()
            .audio
        {
            engine.apply(command).unwrap();
        }
        for _ in 0..249 {
            engine.next_frame();
        }
        assert_eq!(
            engine.synths[0].voices[0].frequency,
            Scale::Minor.frequency(48, 4)
        );
        assert!(!engine.take_signal_error());
    }
    #[test]
    fn t13_generator_streams_survive_live_moves_and_static_replacements() {
        let mut a = crate::scripting::Runtime::new().unwrap();
        let mut b = crate::scripting::Runtime::new().unwrap();
        let mut left = Engine::new(8000).unwrap();
        let mut right = Engine::new(8000).unwrap();
        let source =
            "Gibber.seed=42;var notes=[Rndi(0,7),Rndi(0,7)],s=Synth[1]();s.note.seq(notes,1/64);";
        for command in a.evaluate(source).unwrap().audio {
            left.apply(command).unwrap();
        }
        for command in b.evaluate(source).unwrap().audio {
            right.apply(command).unwrap();
        }
        left.next_frame();
        right.next_frame();
        for command in a.evaluate("notes.rotate(1);").unwrap().audio {
            left.apply(command).unwrap();
        }
        for command in b.evaluate("notes.range(0,0);").unwrap().audio {
            right.apply(command).unwrap();
        }
        for _ in 0..250 {
            left.next_frame();
            right.next_frame();
        }
        assert_eq!(
            left.synths[0].voices[0].frequency,
            right.synths[0].voices[0].frequency
        );
        let SequenceBody::Notes(notes) = &left.sequences[0].as_ref().unwrap().body else {
            panic!("note sequence");
        };
        let state = notes.random;
        for command in a.evaluate("notes.set([7]);").unwrap().audio {
            left.apply(command).unwrap();
        }
        for _ in 0..250 {
            left.next_frame();
        }
        let SequenceBody::Notes(notes) = &left.sequences[0].as_ref().unwrap().body else {
            panic!("note sequence");
        };
        assert_eq!(notes.random, state);
        assert_eq!(
            left.synths[0].voices[0].frequency,
            Scale::Minor.frequency(48, 7)
        );
    }
    #[test]
    fn t13_euclidean_edits_rotate_gates_without_advancing_rested_values() {
        let mut runtime = crate::scripting::Runtime::new().unwrap();
        let mut engine = Engine::new(8000).unwrap();
        for command in runtime
            .evaluate(
                "var s=Hat(),e=Euclid(1,4);s.trigger.seq(1,e);\
            e.rotate(1).scale(1/16);",
            )
            .unwrap()
            .audio
        {
            engine.apply(command).unwrap();
        }
        for _ in 0..501 {
            engine.next_frame();
        }
        let SequenceBody::Notes(notes) = &engine.sequences[0].as_ref().unwrap().body else {
            panic!("trigger sequence");
        };
        assert_eq!(notes.note_index, 1);
        for command in runtime.evaluate("e.rotate(-1);").unwrap().audio {
            engine.apply(command).unwrap();
        }
        for _ in 0..500 {
            engine.next_frame();
        }
        let SequenceBody::Notes(notes) = &engine.sequences[0].as_ref().unwrap().body else {
            panic!("trigger sequence");
        };
        assert_eq!(notes.note_index, 2);
        assert!(!engine.take_signal_error());
    }
    #[test]
    fn t13_time_entries_and_mixed_generated_chords_keep_their_original_units_and_types() {
        let mut runtime = crate::scripting::Runtime::new().unwrap();
        let mut engine = Engine::new(8000).unwrap();
        for command in runtime
            .evaluate(
                "var s=Synth[3](),times=[1/8,ms(125)],chords=[[gen(2),2,4]];\
            s.decay.seq(times,1/64);s.chord.seq(chords,1/64);times.reverse();chords.transpose(1);",
            )
            .unwrap()
            .audio
        {
            engine.apply(command).unwrap();
        }
        engine.next_frame();
        assert_eq!(engine.synths[0].config.decay, 0.125);
        for (voice, degree) in engine.synths[0].voices.iter().zip([2, 3, 5]) {
            assert_eq!(voice.frequency, Scale::Minor.frequency(48, degree));
        }
        for _ in 0..250 {
            engine.next_frame();
        }
        assert_eq!(engine.synths[0].config.decay, 0.25);
        for command in runtime
            .evaluate("times.set([ms(50)]);chords.set([[2],[4]]).invert();")
            .unwrap()
            .audio
        {
            engine.apply(command).unwrap();
        }
        for _ in 0..250 {
            engine.next_frame();
        }
        assert_eq!(engine.synths[0].config.decay, 0.05);
        assert!(!engine.take_signal_error());
    }
    #[test]
    fn rests_skip_triggers_and_stop_finishes_release() {
        let mut engine =
            engine_with_script("var s = Synth({release: 0.01}); s.note.seq([0, null, 7], 1/4);");
        for _ in 0..24_001 {
            engine.next_sample();
        }
        assert_eq!(
            engine.synths[0].voices[0].frequency,
            Scale::Minor.frequency(48, 0)
        );
        assert_eq!(engine.synths[0].voices[0].level, 0.0);
        engine.apply(AudioCommand::Stop { id: 0 }).unwrap();
        for _ in 0..1_000 {
            assert_eq!(engine.next_sample(), 0.0);
        }
    }
    #[test]
    fn waveforms_and_drums_render_finite_bounded_audio_and_clear_is_silent() {
        for script in [
            "Synth({waveform:'sine',gain:1}).note.seq([0,-1,14],1/16);",
            "Synth({waveform:'saw',gain:1}).note.seq([0,-1,14],1/16);",
            "Synth({waveform:'square',gain:1}).note.seq([0,-1,14],1/16);",
            "Synth({waveform:'triangle',gain:1}).note.seq([0,-1,14],1/16);",
            "Kick().trigger.seq(1,1/4);",
            "Snare().trigger.seq(1,1/4);",
            "Hat().trigger.seq(1,1/8);",
        ] {
            let mut engine = engine_with_script(script);
            let mut peak = 0.0_f32;
            for _ in 0..48_000 {
                let sample = engine.next_sample();
                assert!(sample.is_finite() && sample.abs() <= 1.0);
                peak = peak.max(sample.abs());
            }
            assert!(peak > 0.01, "{script} was silent");
            engine.apply(AudioCommand::Clear).unwrap();
            assert_eq!(engine.next_sample(), 0.0);
        }
    }
    #[test]
    fn polyphony_panning_modulation_and_pause_are_native() {
        let mut engine = engine_with_script(
            "var s = Synth[4]({pan:-1,sustain:.6,hold:1}); s.chord([0,2,4,7]); s.gain = lfo(1,.05,.1);",
        );
        for _ in 0..1_000 {
            let [left, right] = engine.next_frame();
            assert_eq!(right, 0.0);
            assert!(left.abs() <= 1.0);
        }
        assert!(
            engine.synths[0].voices[..4]
                .iter()
                .all(|voice| voice.active)
        );
        let position = engine.position();
        engine.apply(AudioCommand::Transport(false)).unwrap();
        for _ in 0..100 {
            assert_eq!(engine.next_frame(), [0.0; 2]);
        }
        assert_eq!(engine.position(), position);
        engine.apply(AudioCommand::Transport(true)).unwrap();
        assert_ne!(engine.next_frame(), [0.0; 2]);
    }
    #[test]
    fn quantization_delays_start_to_the_next_grid_boundary() {
        let mut engine = Engine::new(48_000).unwrap();
        for _ in 0..10_000 {
            engine.next_sample();
        }
        let program = Runtime::new()
            .unwrap()
            .evaluate("Clock.quantize=1/4; Synth().note.seq([0],1/4);")
            .unwrap();
        for command in program.audio {
            engine.apply(command).unwrap();
        }
        for _ in 10_000..24_000 {
            assert_eq!(engine.next_sample(), 0.0);
        }
        engine.next_sample();
        assert!(engine.synths[0].voices[0].active);
    }
    #[test]
    fn effects_have_tails_and_emergency_stop_clears_them_without_buffer_fills() {
        let mut engine = engine_with_script(
            "var delay=Delay({time:.01,mix:1,feedback:.5}).bus(); var s=Synth({release:.01}); s.connect(delay); s.note(0);",
        );
        let mut peak = 0.0_f32;
        for _ in 0..4_000 {
            peak = peak.max(engine.next_sample().abs());
        }
        assert!(peak > 0.001);
        engine.emergency_stop();
        for _ in 0..4_000 {
            assert_eq!(engine.next_sample(), 0.0);
        }
    }

    #[test]
    fn chord_and_roman_degree_sequences_change_native_pitches_on_the_musical_clock() {
        let program = Runtime::new()
            .unwrap()
            .evaluate(
                "Theory.root='d#4';var p=Synth[4]({decay:1});\
             p.chord.seq([[0,2,4,6],[1,2,4,7]],1/4);\
             Theory.degree.seq(['i','-iv','-V'],1/4);",
            )
            .unwrap();
        let mut engine = Engine::new(8000).unwrap();
        for command in program.audio {
            engine.apply(command).unwrap();
        }
        engine.next_frame();
        assert_eq!(
            engine.synths[0].voices[0].frequency,
            Scale::Minor.frequency(63, 0)
        );
        assert!(
            engine.synths[0].voices[..4]
                .iter()
                .all(|voice| voice.active)
        );
        for _ in 1..4000 {
            engine.next_frame();
        }
        engine.next_frame();
        let second = Scale::Minor.frequency(63, 1) * 2.0_f64.powf(-7.0 / 12.0);
        assert!((engine.synths[0].voices[0].frequency - second).abs() < 1e-8);
        for _ in 4001..8000 {
            engine.next_frame();
        }
        engine.next_frame();
        let third = Scale::Major.frequency(63, 0) * 2.0_f64.powf(-5.0 / 12.0);
        assert!((engine.synths[0].voices[0].frequency - third).abs() < 1e-8);
    }

    #[test]
    fn multiple_sends_and_reverse_creation_order_effect_chains_render_both_routes() {
        let mut engine = engine_with_script(
            "var a=Filter({mix:1}), b=Filter({mix:1});\
             var s=Synth();s.connect(a,.25).connect(b,.125);s.note(0);",
        );
        for _ in 0..1000 {
            engine.next_frame();
        }
        assert!(engine.effects[0].filter[0].abs() > 1e-6);
        assert!((engine.effects[0].filter[0] / engine.effects[1].filter[0] - 2.0).abs() < 1e-8);
        let mut engine = engine_with_script(
            "var bus=Filter({mix:1});var s=Synth();\
             s.fx.add(Filter({mix:1}));s.connect(bus);s.note(0);",
        );
        for _ in 0..1000 {
            engine.next_frame();
        }
        assert!(engine.effects[0].filter[0].abs() > 1e-6);
        assert_eq!(engine.effects[1].routes.gains[MAX_EFFECTS], None);
        assert!(
            engine.effect_order.iter().position(|id| *id == 1).unwrap()
                < engine.effect_order.iter().position(|id| *id == 0).unwrap()
        );
        engine
            .apply(AudioCommand::Connect {
                id: 0,
                effect: true,
                destination: Some(1),
                gain: 1.0,
            })
            .unwrap_err();
        assert_eq!(engine.effects[0].routes.gains[1], None);
    }
    #[test]
    fn stereo_buses_apply_gain_in_topological_order_and_sequence_pan() {
        let mut direct = engine_with_script("Synth().note(0);");
        let mut routed = engine_with_script(
            "var out=Bus2({gain:.5}),input=Bus2({gain:.25}).connect(out);\
             Synth().disconnect().connect(input).note(0);",
        );
        assert!(
            routed.effect_order.iter().position(|id| *id == 1).unwrap()
                < routed.effect_order.iter().position(|id| *id == 0).unwrap()
        );
        let mut peak = 0.0_f32;
        for _ in 0..1000 {
            let expected = direct.next_frame();
            let actual = routed.next_frame();
            for channel in 0..2 {
                let expected = (f64::from(expected[channel]).atanh() * 0.0625).tanh() as f32;
                assert!((actual[channel] - expected).abs() < 1e-8);
                peak = peak.max(actual[channel].abs());
            }
        }
        assert!(peak > 0.001);
        let mut engine = engine_with_rate(
            "var bus=Bus2({gain:.5});bus.pan.seq([-1,1],1/8);\
             bus.gain.seq([.25,.75],1/8);Synth().connect(bus).note.seq(0,1/8);",
            8000,
        );
        for _ in 0..2000 {
            assert!(engine.next_frame()[1].abs() < 1e-12);
        }
        let mut right_peak = 0.0_f32;
        for _ in 0..100 {
            let [left, right] = engine.next_frame();
            assert!(left.abs() < 1e-12);
            right_peak = right_peak.max(right.abs());
        }
        assert!(right_peak > 0.001);
        let (position, seconds) = (engine.position(), engine.seconds());
        assert_eq!(
            engine.effects[0].sample([1.0, 2.0], position, seconds, 8000.0, 120.0)[1],
            1.5
        );
    }
    #[test]
    fn new_native_families_and_fm_constructor_controls_change_audio() {
        let envelope = "{attack:ms(1),decay:ms(300),sustainLevel:.5,hold:1,release:ms(100)}";
        let mut outputs = Vec::new();
        for family in ["Synth", "FM", "Pluck", "Conga"] {
            let mut engine = engine_with_script(&format!("{family}({envelope}).note(0);"));
            let samples = (0..4000).map(|_| engine.next_sample()).collect::<Vec<_>>();
            assert!(
                samples
                    .iter()
                    .all(|sample| sample.is_finite() && sample.abs() <= 1.0),
                "{family}"
            );
            assert!(
                samples.iter().any(|sample| sample.abs() > 0.001),
                "{family}"
            );
            assert!(
                outputs.iter().all(|previous| previous != &samples),
                "{family}"
            );
            outputs.push(samples);
        }
        let mut outputs = Vec::new();
        for options in [
            "index:0",
            "index:3",
            "index:3,cmRatio:1.4",
            "index:3,cmRatio:1.4,feedback:.9",
        ] {
            let mut engine =
                engine_with_script(&format!("FM({{{options},decay:ms(300)}}).note(0);"));
            let samples = (0..4000).map(|_| engine.next_sample()).collect::<Vec<_>>();
            assert!(
                samples
                    .iter()
                    .all(|sample| sample.is_finite() && sample.abs() <= 1.0)
            );
            assert!(
                outputs.iter().all(|previous| previous != &samples),
                "{options}"
            );
            outputs.push(samples);
        }
        let mut sine = engine_with_rate("Sine({frequency:440});", 8000);
        for _ in 0..160000 {
            sine.next_frame();
        }
        assert!((0..100).any(|_| sine.next_sample().abs() > 0.001));
        sine.apply(AudioCommand::Stop { id: 0 }).unwrap();
        for _ in 0..1000 {
            sine.next_frame();
        }
        assert_eq!(sine.next_frame(), [0.0; 2]);
        let mut stopped = engine_with_script("Sine().stop();");
        for _ in 0..1000 {
            assert_eq!(stopped.next_frame(), [0.0; 2]);
        }
    }
    #[test]
    fn new_families_render_at_capacity_on_a_small_audio_stack() {
        let program = crate::scripting::Runtime::new()
            .unwrap()
            .evaluate(
                "Gibber.compatibility='upstream';\
             PolyFM({maxVoices:8,cmRatio:20,index:20,feedback:.95,saturation:1000,cutoff:.8,Q:1})\
             .spread(1).chord([0,1,2,3,4,5,6,7]);\
             Pluck[8]().spread(1).chord([0,1,2,3,4,5,6,7]);\
             Conga[8]().spread(1).chord([0,1,2,3,4,5,6,7]);",
            )
            .unwrap();
        let mut engine = Box::new(Engine::new(8000).unwrap());
        std::thread::Builder::new()
            .name("t07-native-family-small-stack".into())
            .stack_size(128 * 1024)
            .spawn(move || {
                for command in program.audio {
                    engine.apply(command).unwrap();
                }
                let mut peak = 0.0_f32;
                for _ in 0..4000 {
                    for sample in engine.next_frame() {
                        assert!(sample.is_finite() && sample.abs() <= 1.0);
                        peak = peak.max(sample.abs());
                    }
                }
                assert!(peak > 0.001);
            })
            .unwrap()
            .join()
            .unwrap();
    }
    #[test]
    fn every_advertised_preset_renders_finite_non_silent_audio() {
        for family in [
            "Synth",
            "Monosynth",
            "FM",
            "Kick",
            "Snare",
            "Delay",
            "Reverb",
            "Freeverb",
            "Distortion",
            "Bus2",
        ] {
            let listing = crate::scripting::Runtime::new()
                .unwrap()
                .evaluate(&format!("console.log(Object.keys({family}.presets));"))
                .unwrap();
            let names: Vec<String> = serde_json::from_str(&listing.logs[0].1).unwrap();
            for name in names {
                let source = if ["Kick", "Snare"].contains(&family) {
                    format!("{family}('{name}').trigger(1);")
                } else if ["Synth", "Monosynth", "FM"].contains(&family) {
                    format!("{family}('{name}').note(0);")
                } else {
                    format!("var effect={family}('{name}');Synth().connect(effect).note(0);")
                };
                let mut engine = engine_with_rate(&source, 8000);
                let mut peak = 0.0_f32;
                for _ in 0..6000 {
                    for sample in engine.next_frame() {
                        assert!(sample.is_finite() && sample.abs() <= 1.0, "{source}");
                        peak = peak.max(sample.abs());
                    }
                }
                assert!(peak > 0.001, "{source}");
            }
        }
    }
    #[test]
    fn polyphonic_shorthand_and_spread_preserve_native_stereo_routing() {
        for family in [
            "Synth",
            "Monosynth",
            "FM",
            "PolySynth",
            "PolyMono",
            "PolyFM",
            "Conga",
            "PolyConga",
            "Pluck",
            "Sine",
        ] {
            let mut engine =
                engine_with_script(&format!("{family}[3]().spread(.975).chord([0,2,4]);"));
            let mut difference = 0.0_f32;
            for _ in 0..4000 {
                let [left, right] = engine.next_frame();
                assert!(
                    left.is_finite()
                        && right.is_finite()
                        && left.abs() <= 1.0
                        && right.abs() <= 1.0,
                    "{family}"
                );
                difference = difference.max((left - right).abs());
            }
            assert!(difference > 0.001, "{family}");
        }
        let mut mono =
            engine_with_script("PolyFM({maxVoices:3,cutoff:.3,Q:.7}).spread(0).chord([0,2,4]);");
        for _ in 0..4000 {
            let [left, right] = mono.next_frame();
            assert!((left - right).abs() < 1e-7);
        }
        let mut spread = engine_with_script("FM[3]('perc').spread(.975).chord([0,2,4]);");
        assert!((0..4000).any(|_| {
            let [left, right] = spread.next_frame();
            (left - right).abs() > 0.001
        }));
    }
    #[test]
    fn preset_owned_effects_are_reclaimed_unless_another_source_uses_them() {
        for constructor in [
            "Synth('bleep.echo')",
            "Monosynth('pluckEcho')",
            "Monosynth('easyfx')",
        ] {
            let mut runtime = crate::scripting::Runtime::new().unwrap();
            let mut engine = Engine::new(8000).unwrap();
            for command in runtime
                .evaluate(&format!("var s={constructor};s.note(0);"))
                .unwrap()
                .audio
            {
                engine.apply(command).unwrap();
            }
            assert!(
                engine.effects.iter().any(|effect| effect.active),
                "{constructor}"
            );
            for command in runtime.evaluate("s.dispose();").unwrap().audio {
                engine.apply(command).unwrap();
            }
            assert!(
                engine.effects.iter().all(|effect| !effect.active),
                "{constructor}"
            );
            for _ in 0..1000 {
                assert_eq!(engine.next_frame(), [0.0; 2]);
            }
        }
        let mut engine = engine_with_script(
            "var s=Synth('bleep.echo');Synth().connect(s.fx[0]).note(0);s.dispose();",
        );
        assert!(engine.effects[0].active);
        assert!((0..4000).any(|_| engine.next_sample().abs() > 0.001));
    }
    #[test]
    fn upstream_pan_maps_assignments_sequences_signals_lfos_and_fades_to_native_audio() {
        for (native, upstream) in [
            ("s.pan=-.5;", "s.pan=.25;"),
            ("s.pan.seq([-.5,.5],1/8);", "s.pan.seq([.25,.75],1/8);"),
            ("s.pan=gen(cycle(.5)*.5);", "s.pan=gen(.5+cycle(.5)*.25);"),
            ("s.pan=lfo(.5,.5,0);", "s.pan=lfo(.5,.25,.5);"),
            ("s.pan.fade(-.5,.5,1/4);", "s.pan.fade(.25,.75,1/4);"),
        ] {
            let mut expected =
                engine_with_script(&format!("var s=Synth();{native}s.note.seq(0,1/8);"));
            let mut actual = engine_with_script(&format!(
                "Gibber.compatibility='upstream';var s=Synth();{upstream}s.note.seq(0,1/8);"
            ));
            for _ in 0..5000 {
                let expected = expected.next_frame();
                let actual = actual.next_frame();
                for channel in 0..2 {
                    assert!(
                        (expected[channel] - actual[channel]).abs() < 1e-6,
                        "{upstream}"
                    );
                }
            }
        }
        let mut expected = engine_with_script("var b=Bus2({pan:-.5});Synth().connect(b).note(0);");
        let mut actual = engine_with_script(
            "Gibber.compatibility='upstream';var b=Bus2({pan:.25});Synth().connect(b).note(0);",
        );
        for _ in 0..1000 {
            assert_eq!(expected.next_frame(), actual.next_frame());
        }
    }
    #[test]
    fn octave_waveform_and_filter_settings_change_native_rendering() {
        let mut engine = engine_with_script("var s=Synth({octave:-2});s.note(0);");
        engine.next_frame();
        assert_eq!(
            engine.synths[0].voices[0].frequency,
            Scale::Minor.frequency(48, 0) / 4.0
        );
        engine
            .apply(AudioCommand::SynthSetting {
                id: 0,
                setting: SynthSetting::Octave(1),
            })
            .unwrap();
        engine
            .apply(AudioCommand::SynthSetting {
                id: 0,
                setting: SynthSetting::Waveform(Waveform::Square),
            })
            .unwrap();
        engine
            .apply(AudioCommand::Note { id: 0, degree: 0 })
            .unwrap();
        engine.next_frame();
        assert_eq!(
            engine.synths[0].voices[0].frequency,
            Scale::Minor.frequency(48, 0) * 2.0
        );
        let mut sine = engine_with_script("Synth({octave:1}).note(0);");
        assert!((0..100).any(|_| (engine.next_sample() - sine.next_sample()).abs() > 0.001));
        let mut outputs = Vec::new();
        for mode in 0..4 {
            let mut engine = engine_with_script(&format!(
                "Synth({{waveform:'saw',cutoff:.2,Q:.8,filterModel:3,filterMode:{mode}}}).note(0);"
            ));
            let samples = (0..1000).map(|_| engine.next_sample()).collect::<Vec<_>>();
            assert!(
                samples
                    .iter()
                    .all(|sample| sample.is_finite() && sample.abs() <= 1.0)
            );
            assert!(samples.iter().any(|sample| sample.abs() > 0.001));
            assert!(outputs.iter().all(|previous| previous != &samples));
            outputs.push(samples);
        }
        let mut bypass =
            engine_with_script("var s=Synth({filterModel:0});s.cutoff=.2;s.Q=.8;s.note(0);");
        let mut dry = engine_with_script("Synth().note(0);");
        for _ in 0..1000 {
            assert_eq!(bypass.next_frame(), dry.next_frame());
        }
        let mut frequency = engine_with_script("Synth({frequency:440}).note(0);");
        frequency.next_frame();
        assert_eq!(frequency.synths[0].voices[0].glide_frequency, 440.0);
    }
    #[test]
    fn wider_upstream_limits_render_finite_audio_without_expanding_storage() {
        for rate in [8000, 48000] {
            let mut engine = engine_with_rate(
                "Gibber.compatibility='upstream';Synth({voices:4,saturation:1000}).chord.seq([[-128,32,96,128]],1/8);\
                 Kick().trigger.seq([2,16],1/8);Synth().note.seq(gen(128),1/8);",
                rate,
            );
            let mut peak = 0.0_f32;
            for _ in 0..rate / 2 {
                for sample in engine.next_frame() {
                    assert!(sample.is_finite() && sample.abs() <= 1.0);
                    peak = peak.max(sample.abs());
                }
            }
            assert!(peak > 0.001);
        }
    }
    #[test]
    fn sustain_and_hold_sequences_are_sampled_before_direct_note_envelopes() {
        let mut engine = engine_with_script(
            "var s=Synth({voices:2});s.sustainLevel.seq([.2,.8]);s.hold.seq([.1,.5]);s.note(0);",
        );
        engine.next_frame();
        assert_eq!(engine.synths[0].voices[0].gate, 0.1);
        assert_eq!(engine.synths[0].voices[0].envelope.unwrap()[2], 0.2);
        engine
            .apply(AudioCommand::Note { id: 0, degree: 2 })
            .unwrap();
        engine.next_frame();
        assert_eq!(engine.synths[0].voices[1].gate, 0.5);
        assert_eq!(engine.synths[0].voices[1].envelope.unwrap()[2], 0.8);
    }
    #[test]
    fn variadic_chains_and_constructor_inputs_render_every_effect() {
        for source in [
            "var verb=Reverb(),echo=Delay({time:ms(1),mix:1}),drive=Distortion();\
             Synth().fx.add(drive,echo,verb).note(0);",
            "var s=Synth();var drive=Distortion({input:s});\
             var echo=Delay({input:drive,time:ms(1),mix:1});Reverb({input:echo});s.note(0);",
        ] {
            let mut engine = engine_with_script(source);
            let mut peak = 0.0_f32;
            for _ in 0..1000 {
                peak = peak.max(engine.next_sample().abs());
            }
            assert!(peak > 0.001);
            assert!(
                engine.effects[..3]
                    .iter()
                    .all(|effect| effect.buffer.iter().any(|frame| frame[0].abs() > 1e-6))
            );
        }
    }
    #[test]
    fn disconnecting_and_disposing_bus_chains_preserves_other_sends() {
        let mut engine = engine_with_script(
            "var a=Bus2(),b=Bus2(),s=Synth().connect(a,.25).connect(b,.125);\
             s.fx.add(Distortion(),Filter());s.disconnect();s.note(0);",
        );
        for _ in 0..100 {
            assert_eq!(engine.next_frame(), [0.0; 2]);
        }
        let program = crate::scripting::Runtime::new()
            .unwrap()
            .evaluate(
                "var a=Bus2(),b=Bus2(),s=Synth().connect(a,.25).connect(b,.125);\
             s.fx.add(Distortion(),Filter());a.dispose();s.note(0);",
            )
            .unwrap();
        let mut engine = Engine::new(8000).unwrap();
        for command in program.audio {
            engine.apply(command).unwrap();
        }
        assert_eq!(engine.effects[3].routes.gains[0], None);
        assert_eq!(engine.effects[3].routes.gains[1], Some(0.125));
        assert_eq!(engine.effects[3].routes.gains[MAX_EFFECTS], None);
        assert!((0..1000).any(|_| engine.next_sample().abs() > 0.001));
        let mut engine = engine_with_script(
            "var s=Synth().fx.add(Distortion(),Filter());s.fx[0].dispose();s.note(0);",
        );
        assert_eq!(engine.synths[0].routes.gains[1], Some(1.0));
        assert!((0..1000).any(|_| engine.next_sample().abs() > 0.001));
    }

    #[test]
    fn fractional_triggers_and_native_envelope_glide_and_filter_controls_are_effective() {
        let mut full = engine_with_script("Hat({gain:.075}).trigger(1);");
        let mut half = engine_with_script("Hat({gain:.075}).trigger(.5);");
        for _ in 0..100 {
            let a = full.next_frame()[0];
            let b = half.next_frame()[0];
            assert!((a - 2.0 * b).abs() < 0.001);
        }
        let mut engine = engine_with_script(
            "var s=Synth('acidBass2',{gain:.3,saturation:20});\
             s.note.seq([0,7],1/16);s.decay.seq([1/32,1/16],1/16);\
             s.glide=100;s.cutoff=gen(.5+cycle(.1)*.45);s.Q=gen(.5+cycle(.2)*.49);",
        );
        for _ in 0..6001 {
            assert!(engine.next_frame().iter().all(|sample| sample.is_finite()));
        }
        assert_eq!(engine.synths[0].config.decay, 1.0 / 8.0);
        let voice = engine.synths[0].voices[0];
        assert!(voice.glide_frequency < voice.frequency);
        assert!(engine.synths[0].config.cutoff > 0.5);
        assert!(engine.synths[0].config.q > 0.5);
        assert!(
            engine.synths[0]
                .filter
                .iter()
                .flatten()
                .any(|value| value.abs() > 1e-6)
        );
    }
    #[test]
    fn t11_shared_parameters_preserve_phase_and_validate_consumers() {
        let mut runtime = Runtime::new().unwrap();
        let mut engine = Engine::new(8000).unwrap();
        for command in runtime
            .evaluate("var s=Synth(),a=gen(7+accum(.00001)*7);s.note.seq(a,1/16);")
            .unwrap()
            .audio
        {
            engine.apply(command).unwrap();
        }

        for _ in 0..1000 {
            engine.next_frame();
        }
        let before = engine.signal_snapshot();
        for command in runtime
            .evaluate("a.p0=0;a.p1=.00005;a.p3=14;")
            .unwrap()
            .audio
        {
            engine.apply(command).unwrap();
        }
        engine.next_frame();
        let after = engine.signal_snapshot();
        assert!(after.versions[0] > before.versions[0]);
        assert!((after.values[0].unwrap() - (0.00999 + 0.00005) * 14.0).abs() < 1e-9);
        assert!(runtime.evaluate("a.p3=32;").is_err());
        assert!(!engine.take_signal_error());
        let mut runtime = Runtime::new().unwrap();
        let mut timed = Engine::new(8000).unwrap();
        for command in runtime
            .evaluate("var a=gen(.5),s=Synth(),b=Box().render();s.decay=a;b.size=a;")
            .unwrap()
            .audio
        {
            timed.apply(command).unwrap();
        }
        timed.next_frame();
        for command in runtime.evaluate("a.p0=.75;").unwrap().audio {
            timed.apply(command).unwrap();
        }
        timed.next_frame();
        assert_eq!(timed.synths[0].config.decay, 0.375);
        let mut scaled = engine_with_rate("var a=gen(200),s=Synth();s.decay=a;", 8000);
        scaled.next_frame();
        assert_eq!(scaled.synths[0].config.decay, 100.0);
        let mut runtime = Runtime::new().unwrap();
        for source in [
            "var a=gen(.5);var s=Synth();s.gain=a;a.p0=2;",
            "var a=gen(1);a.p1=2;",
            "var a=gen(1);Gibber.clear();a.p0=2;",
            "var a=gen(1/(2+cycle(1)));a.p1=0;",
            "lfo(1,.1,0,'sine',true);",
        ] {
            assert!(runtime.evaluate(source).is_err(), "{source}");
        }
    }

    #[test]
    fn t11_sharing_preserves_the_32_node_graph_limit() {
        let mut terms = vec!["0.03125".to_owned(); 16];
        while terms.len() > 1 {
            terms = terms
                .chunks(2)
                .map(|pair| format!("({}+{})", pair[0], pair[1]))
                .collect();
        }
        let expression = format!("abs({})", terms[0]);
        let mut engine = engine_with_rate(
            &format!("var a=gen({expression}),s=Synth();s.gain=a;"),
            8000,
        );
        engine.next_frame();
        assert_eq!(engine.signal_snapshot().values[0], Some(0.5));
        assert!(
            Runtime::new()
                .unwrap()
                .evaluate(&format!("gen(abs({expression}));"))
                .is_err()
        );
    }

    #[test]
    fn t11_waveform_first_aliases_parameter_sequences_and_fades_are_native() {
        let mut runtime = Runtime::new().unwrap();
        let mut engine = Engine::new(8000).unwrap();
        for command in runtime.evaluate("var a=lfo('sine',1,.25,.5);a.frequency.seq([1,2],1/16);a.gain.fade(.25,0,1/4);var s=Synth();s.gain=a;").unwrap().audio { engine.apply(command).unwrap(); }
        for _ in 0..4001 {
            engine.next_frame();
        }
        assert!((engine.signal_snapshot().values[0].unwrap() - 0.5).abs() < 1e-9);
        for command in runtime
            .evaluate("a.frequency[0].stop();a.gain=0;a.bias=.25;a.frequency[0].start();")
            .unwrap()
            .audio
        {
            engine.apply(command).unwrap();
        }
        engine.next_frame();
        assert!((engine.signal_snapshot().values[0].unwrap() - 0.25).abs() < 1e-9);
        assert!(!engine.take_signal_error());
        let mut sequenced = engine_with_rate(
            "var a=gen((1-beats(4))*16),s=Synth();s.note.seq(a,1/16);\
            a.p1.seq([1,2,4],1/16);a.p3.seq([16,24],1/16);a.p0.seq([null],1/16);",
            8000,
        );
        let program = Runtime::new().unwrap().evaluate("var a=lfo('sine',undefined,undefined,undefined,undefined);console.log([a.frequency,a.gain,a.bias]);").unwrap();
        let defaults: Vec<f64> = serde_json::from_str(&program.logs[0].1).unwrap();
        assert_eq!(defaults, [2.0, 0.5, 0.5]);
        for _ in 0..1000 {
            sequenced.next_frame();
        }
        assert!(!sequenced.take_signal_error());
        for (waveform, expected) in [
            ("sine", 1.0),
            ("saw", 0.5),
            ("square", 1.0),
            ("triangle", -1.0),
            ("tri", -1.0),
        ] {
            let mut signal = engine_with_rate(&format!("lfo('{waveform}',1,1,0);"), 8000);
            for _ in 0..2001 {
                signal.next_frame();
            }
            assert!(
                (signal.signal_snapshot().values[0].unwrap() - expected).abs() < 1e-8,
                "{waveform}"
            );
        }
    }

    #[test]
    fn t11_additive_connections_preserve_polyphonic_notes_and_sequenced_gain() {
        let mut base = engine_with_rate(
            "var s=Synth[2]({attack:.001,decay:1});s.chord([0,7]);s.gain.seq([.2],1/16);",
            8000,
        );
        let mut runtime = Runtime::new().unwrap();
        let mut modulated = Engine::new(8000).unwrap();
        for command in runtime.evaluate("var s=Synth[2]({attack:.001,decay:1});s.chord([0,7]);s.gain.seq([.2],1/16);var a=gen(10),g=gen(.1);a.connect(s.frequency);g.connect(s.gain);").unwrap().audio { modulated.apply(command).unwrap(); }
        for _ in 0..10 {
            base.next_frame();
            modulated.next_frame();
        }
        for index in 0..2 {
            assert_eq!(
                modulated.synths[0].voices[index].frequency,
                base.synths[0].voices[index].frequency
            );
            assert!(
                (modulated.synths[0].voices[index].phase
                    - base.synths[0].voices[index].phase
                    - 10.0 * 10.0 / 8000.0)
                    .abs()
                    < 1e-9
            );
        }
        assert_eq!(
            modulated.synths[0].controls[0].unwrap().value(0.0, 0.0),
            0.2
        );
        for command in runtime
            .evaluate("a.disconnect(s.frequency);g.disconnect();")
            .unwrap()
            .audio
        {
            modulated.apply(command).unwrap();
        }
        assert!(modulated.signal_routes.iter().all(Option::is_none));
        for command in runtime
            .evaluate("a.connect(s.frequency);s.dispose();s=Synth();a.connect(s.frequency);")
            .unwrap()
            .audio
        {
            modulated.apply(command).unwrap();
        }
        assert_eq!(modulated.signal_routes.iter().flatten().count(), 1);
    }

    #[test]
    fn t11_noise_is_repeatable_independent_and_shared_between_consumers() {
        let source = "var a=gen(noise()),b=gen(noise()),s=Synth(),t=Synth();s.gain=a;t.gain=a;";
        let mut left = engine_with_rate(source, 8000);
        let mut right = engine_with_rate(source, 8000);
        let mut previous = None;
        for _ in 0..10 {
            left.next_frame();
            right.next_frame();
            let snapshot = left.signal_snapshot();
            assert_eq!(snapshot.values, right.signal_snapshot().values);
            assert_ne!(snapshot.values[0], snapshot.values[1]);
            assert_ne!(snapshot.values[0], previous);
            previous = snapshot.values[0];
            assert_eq!(
                left.synths[0].controls[0]
                    .unwrap()
                    .value(left.position(), left.seconds()),
                left.synths[1].controls[0]
                    .unwrap()
                    .value(left.position(), left.seconds())
            );
        }
        let mut noise = engine_with_rate("var a=lfo('noise',4,.5,.5);", 8000);
        noise.next_frame();
        let first = noise.signal_snapshot().values[0];
        for _ in 0..1999 {
            noise.next_frame();
            assert_eq!(noise.signal_snapshot().values[0], first);
        }
        noise.next_frame();
        assert_ne!(noise.signal_snapshot().values[0], first);
    }
}
