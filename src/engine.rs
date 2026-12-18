use std::{
    f64::consts::{FRAC_PI_4, TAU},
    sync::Arc,
};

use serde::{Deserialize, Serialize};

use crate::music::Scale;

pub const MAX_SYNTHS: usize = 16;
pub const MAX_VOICES: usize = 8;
pub const MAX_EFFECTS: usize = 8;
pub const MAX_PATTERN: usize = 64;
pub const MAX_COMMANDS: usize = 64;

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Waveform {
    #[default]
    Sine,
    Saw,
    Square,
    Triangle,
}

impl Waveform {
    pub fn modulation(self, phase: f64) -> f64 {
        match self {
            Self::Sine => (phase * TAU).sin(),
            Self::Saw => 2.0 * phase.fract() - 1.0,
            Self::Square => {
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
    Kick,
    Snare,
    Hat,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct SynthConfig {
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
}

impl Default for SynthConfig {
    fn default() -> Self {
        Self {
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
    pub notes: [Option<i32>; MAX_PATTERN],
    pub note_count: usize,
    pub durations: [f64; MAX_PATTERN],
    pub duration_count: usize,
    pub gates: [bool; MAX_PATTERN],
    pub modulation: Option<Modulation>,
}

#[derive(Clone, Copy, Debug)]
pub struct ValuePattern {
    pub values: [f64; MAX_PATTERN],
    pub value_count: usize,
    pub durations: [f64; MAX_PATTERN],
    pub duration_count: usize,
}

#[derive(Clone, Copy, Debug)]
// Audio automation must not reclaim heap storage in the rendering callback.
#[allow(clippy::large_enum_variant)]
pub enum Control {
    Value(f64),
    Pattern(ValuePattern),
    Lfo(Modulation),
}

#[derive(Clone, Copy, Debug)]
pub struct Automation {
    pub source: Control,
    index: usize,
    rhythm: usize,
    next_at: f64,
    value: f64,
}

impl Automation {
    pub fn new(source: Control, at: f64) -> Self {
        Self {
            source,
            index: 0,
            rhythm: 0,
            next_at: at,
            value: 0.0,
        }
    }

    pub fn value(&mut self, whole_notes: f64, seconds: f64) -> f64 {
        match self.source {
            Control::Value(value) => value,
            Control::Lfo(modulation) => modulation.value(seconds),
            Control::Pattern(pattern) => {
                let cycle: f64 = pattern.durations[..pattern.duration_count].iter().sum();
                if whole_notes >= self.next_at + cycle {
                    let cycles = ((whole_notes - self.next_at) / cycle).floor() as u64;
                    self.next_at += cycles as f64 * cycle;
                    self.index = (self.index
                        + (cycles % pattern.value_count as u64) as usize * pattern.duration_count)
                        % pattern.value_count;
                    self.value = pattern.values
                        [(self.index + pattern.value_count - 1) % pattern.value_count];
                }
                for _ in 0..MAX_PATTERN {
                    if whole_notes + 1e-10 < self.next_at {
                        break;
                    }
                    self.value = pattern.values[self.index];
                    self.next_at += pattern.durations[self.rhythm];
                    self.index = (self.index + 1) % pattern.value_count;
                    self.rhythm = (self.rhythm + 1) % pattern.duration_count;
                }
                self.value
            }
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Parameter {
    Gain,
    Pan,
    Frequency,
    Cutoff,
    Feedback,
    Mix,
}

impl Parameter {
    pub fn bounds(self) -> (f64, f64) {
        match self {
            Self::Gain | Self::Mix => (0.0, 1.0),
            Self::Pan => (-1.0, 1.0),
            Self::Frequency => (20.0, 10_000.0),
            Self::Cutoff => (20.0, 20_000.0),
            Self::Feedback => (0.0, 0.95),
        }
    }
    fn index(self) -> usize {
        match self {
            Self::Gain | Self::Cutoff => 0,
            Self::Pan | Self::Feedback => 1,
            Self::Frequency | Self::Mix => 2,
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum EffectKind {
    Delay,
    Reverb,
    Filter,
    Distortion,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct EffectConfig {
    pub kind: EffectKind,
    pub time: f64,
    pub feedback: f64,
    pub mix: f64,
    pub cutoff: f64,
    pub drive: f64,
}

impl Default for EffectConfig {
    fn default() -> Self {
        Self {
            kind: EffectKind::Delay,
            time: 0.25,
            feedback: 0.35,
            mix: 0.5,
            cutoff: 1200.0,
            drive: 2.0,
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
    #[default]
    Clear,
    Tempo(f64),
    Root(u8),
    Scale(Scale),
    Quantize(f64),
    Transport(bool),
    Volume(f64),
    Create {
        id: usize,
        config: SynthConfig,
    },
    Sample {
        id: usize,
        data: Arc<SampleData>,
    },
    Note {
        id: usize,
        degree: i32,
    },
    Chord {
        id: usize,
        degrees: [i32; MAX_VOICES],
        count: usize,
    },
    Sequence {
        id: usize,
        pattern: Sequence,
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
}

#[derive(Clone, Debug)]
pub struct CommandBatch {
    pub generation: u64,
    commands: [AudioCommand; MAX_COMMANDS],
    len: usize,
}

impl CommandBatch {
    pub fn new(commands: &[AudioCommand]) -> Result<Self, String> {
        if commands.is_empty() || commands.len() > MAX_COMMANDS {
            return Err(format!(
                "An audio batch must contain 1 to {MAX_COMMANDS} commands"
            ));
        }
        let mut batch = Self {
            generation: 0,
            commands: [const { AudioCommand::Clear }; MAX_COMMANDS],
            len: commands.len(),
        };
        batch.commands[..commands.len()].clone_from_slice(commands);
        Ok(batch)
    }
    pub fn commands(&self) -> &[AudioCommand] {
        &self.commands[..self.len]
    }
}

#[derive(Clone, Copy)]
struct RunningSequence {
    pattern: Sequence,
    note_index: usize,
    duration_index: usize,
    next_at: f64,
}

#[derive(Clone, Copy)]
struct PendingChord {
    degrees: [i32; MAX_VOICES],
    count: usize,
    at: f64,
}

#[derive(Clone, Copy)]
struct Voice {
    phase: f64,
    frequency: f64,
    age: f64,
    gate: f64,
    level: f64,
    start: f64,
    release_start: f64,
    release_age: f64,
    active: bool,
    releasing: bool,
    sample_position: f64,
    noise: u32,
    previous_noise: f64,
}

impl Default for Voice {
    fn default() -> Self {
        Self {
            phase: 0.0,
            frequency: 0.0,
            age: 0.0,
            gate: 0.0,
            level: 0.0,
            start: 0.0,
            release_start: 0.0,
            release_age: 0.0,
            active: false,
            releasing: false,
            sample_position: 0.0,
            noise: 0x9e37_79b9,
            previous_noise: 0.0,
        }
    }
}

impl Voice {
    fn trigger(&mut self, frequency: f64, gate: f64) {
        self.frequency = frequency;
        self.age = 0.0;
        self.gate = gate;
        self.start = self.level;
        self.active = true;
        self.releasing = false;
        self.sample_position = 0.0;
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
    ) -> f64 {
        if !self.active {
            return 0.0;
        }
        let dt = 1.0 / rate;
        self.age += dt;
        if !self.releasing && self.age >= self.gate {
            self.stop();
        }
        if self.releasing {
            self.release_age += dt;
            self.level = self.release_start * (1.0 - self.release_age / config.release).max(0.0);
            if self.release_age >= config.release {
                self.active = false;
                self.level = 0.0;
            }
        } else if self.age <= config.attack {
            self.level = self.start + (1.0 - self.start) * self.age / config.attack;
        } else if config.decay > 0.0 && self.age < config.attack + config.decay {
            self.level = 1.0 - (1.0 - config.sustain) * (self.age - config.attack) / config.decay;
        } else {
            self.level = config.sustain;
        }

        let frequency = frequency.unwrap_or(self.frequency);
        let step = (frequency / rate).clamp(1e-9, 0.45);
        self.noise ^= self.noise << 13;
        self.noise ^= self.noise >> 17;
        self.noise ^= self.noise << 5;
        let noise = f64::from(self.noise) / f64::from(u32::MAX) * 2.0 - 1.0;
        let signal = if let Some(sample) = sample {
            let index = self.sample_position as usize;
            if index + 1 >= sample.samples.len() {
                self.active = false;
                0.0
            } else {
                let fraction = self.sample_position.fract();
                let value = f64::from(sample.samples[index]) * (1.0 - fraction)
                    + f64::from(sample.samples[index + 1]) * fraction;
                self.sample_position +=
                    f64::from(sample.sample_rate) / rate * frequency / 130.812_782_650_299_3;
                value
            }
        } else {
            match config.instrument {
                Instrument::Kick => {
                    self.phase =
                        (self.phase + (45.0 + 130.0 * (-self.age * 35.0).exp()) / rate) % 1.0;
                    (self.phase * TAU).sin()
                }
                Instrument::Snare => {
                    self.phase = (self.phase + 180.0 / rate) % 1.0;
                    noise * 0.7 + (self.phase * TAU).sin() * 0.3
                }
                Instrument::Hat => {
                    let high = noise - self.previous_noise;
                    self.previous_noise = noise;
                    high * 0.5
                }
                Instrument::Synth => {
                    let signal = match config.waveform {
                        Waveform::Sine => (self.phase * TAU).sin(),
                        Waveform::Saw => 2.0 * self.phase - 1.0 - poly_blep(self.phase, step),
                        Waveform::Square => {
                            (if self.phase < 0.5 { 1.0 } else { -1.0 })
                                + poly_blep(self.phase, step)
                                - poly_blep((self.phase + 0.5) % 1.0, step)
                        }
                        Waveform::Triangle => 1.0 - 4.0 * (self.phase - 0.5).abs(),
                    };
                    self.phase = (self.phase + step) % 1.0;
                    signal
                }
            }
        };
        signal * self.level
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
    config: SynthConfig,
    voices: [Voice; MAX_VOICES],
    next_voice: usize,
    sequence: Option<RunningSequence>,
    pending: Option<PendingChord>,
    controls: [Option<Automation>; 3],
    sample: Option<Arc<SampleData>>,
    destination: Option<usize>,
    send_gain: f64,
}

impl Default for SynthSlot {
    fn default() -> Self {
        Self {
            config: SynthConfig::default(),
            voices: [Voice::default(); MAX_VOICES],
            next_voice: 0,
            sequence: None,
            pending: None,
            controls: [None; 3],
            sample: None,
            destination: None,
            send_gain: 1.0,
        }
    }
}

impl SynthSlot {
    fn trigger(&mut self, degree: i32, gate: f64, root: u8, scale: Scale) {
        let gate = if self.config.sustain > 0.0 {
            gate.max(self.config.attack + self.config.decay + 1e-6)
        } else {
            self.config.attack + self.config.decay + 1e-6
        };
        self.voices[self.next_voice].trigger(scale.frequency(root, degree), gate);
        self.next_voice = (self.next_voice + 1) % self.config.voices;
    }

    fn sample(
        &mut self,
        position: f64,
        seconds: f64,
        rate: f64,
        bpm: f64,
        root: u8,
        scale: Scale,
    ) -> [f64; 2] {
        if let Some(chord) = self.pending
            && position + 1e-10 >= chord.at
        {
            self.pending = None;
            for degree in &chord.degrees[..chord.count] {
                self.trigger(*degree, self.config.hold, root, scale);
            }
        }
        if let Some(sequence) = &mut self.sequence
            && position + 1e-10 >= sequence.next_at
        {
            let duration = sequence.pattern.durations[sequence.duration_index];
            let gate = sequence.pattern.gates[sequence.duration_index];
            let note = if gate {
                let note = if let Some(modulation) = sequence.pattern.modulation {
                    Some(modulation.value(position).round().clamp(-28.0, 28.0) as i32)
                } else {
                    sequence.pattern.notes[sequence.note_index]
                };
                sequence.note_index = (sequence.note_index + 1) % sequence.pattern.note_count;
                note
            } else {
                None
            };
            sequence.next_at += duration;
            sequence.duration_index =
                (sequence.duration_index + 1) % sequence.pattern.duration_count;
            if let Some(degree) = note {
                self.trigger(degree, duration * 240.0 / bpm * 0.8, root, scale);
            }
        }
        let gain = self.controls[0]
            .as_mut()
            .map_or(self.config.gain, |control| control.value(position, seconds));
        let pan = self.controls[1]
            .as_mut()
            .map_or(self.config.pan, |control| control.value(position, seconds));
        let frequency = self.controls[2]
            .as_mut()
            .map(|control| control.value(position, seconds));
        let mut signal = 0.0;
        for voice in &mut self.voices[..self.config.voices] {
            signal += voice.sample(self.config, rate, frequency, self.sample.as_deref());
        }
        let signal = signal * gain * self.send_gain;
        [
            signal * ((pan + 1.0) * FRAC_PI_4).cos(),
            signal * ((pan + 1.0) * FRAC_PI_4).sin(),
        ]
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
    destination: Option<usize>,
    send_gain: f64,
    controls: [Option<Automation>; 3],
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
            destination: None,
            send_gain: 1.0,
            controls: [None; 3],
        }
    }
    fn reset(&mut self) {
        self.active = false;
        self.epoch = self.epoch.wrapping_add(1);
        self.cursor = 0;
        self.filter = [0.0; 2];
        self.destination = None;
        self.controls = [None; 3];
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
    fn sample(&mut self, input: [f64; 2], position: f64, seconds: f64, rate: f64) -> [f64; 2] {
        let cutoff = self.controls[0]
            .as_mut()
            .map_or(self.config.cutoff, |control| {
                control.value(position, seconds)
            });
        let feedback = self.controls[1]
            .as_mut()
            .map_or(self.config.feedback, |control| {
                control.value(position, seconds)
            });
        let mix = self.controls[2]
            .as_mut()
            .map_or(self.config.mix, |control| control.value(position, seconds));
        let wet = match self.config.kind {
            EffectKind::Delay => self.delayed((self.config.time * rate).round().max(1.0) as usize),
            EffectKind::Reverb => {
                let mut wet = [0.0; 2];
                for (index, time) in [0.0297, 0.0371, 0.0411, 0.0437].iter().enumerate() {
                    let delayed = self.delayed((time * rate).round() as usize);
                    wet[0] += delayed[index % 2] * 0.25;
                    wet[1] += delayed[(index + 1) % 2] * 0.25;
                }
                wet
            }
            EffectKind::Filter => {
                let coefficient = 1.0 - (-TAU * cutoff.min(rate * 0.45) / rate).exp();
                for channel in 0..2 {
                    self.filter[channel] += coefficient * (input[channel] - self.filter[channel]);
                }
                self.filter
            }
            EffectKind::Distortion => input.map(|sample| (sample * self.config.drive).tanh()),
        };
        self.buffer[self.cursor] = [input[0] + wet[0] * feedback, input[1] + wet[1] * feedback];
        self.tags[self.cursor] = self.epoch;
        self.cursor = (self.cursor + 1) % self.buffer.len();
        [0, 1].map(|channel| (input[channel] * (1.0 - mix) + wet[channel] * mix) * self.send_gain)
    }
}

pub struct Engine {
    sample_rate: f64,
    bpm: f64,
    whole_notes: f64,
    seconds: f64,
    root: u8,
    scale: Scale,
    quantize: f64,
    pub running: bool,
    pub volume: f64,
    synths: [SynthSlot; MAX_SYNTHS],
    effects: [Effect; MAX_EFFECTS],
}

impl Engine {
    pub fn new(sample_rate: u32) -> Result<Self, String> {
        if !(8_000..=384_000).contains(&sample_rate) {
            return Err("Sample rate must be from 8000 to 384000 Hz".into());
        }
        Ok(Self {
            sample_rate: f64::from(sample_rate),
            bpm: 120.0,
            whole_notes: 0.0,
            seconds: 0.0,
            root: 48,
            scale: Scale::Minor,
            quantize: 0.0,
            running: true,
            volume: 0.8,
            synths: std::array::from_fn(|_| SynthSlot::default()),
            effects: std::array::from_fn(|_| Effect::new(sample_rate)),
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
        if self.quantize > 0.0 {
            ((self.whole_notes - 1e-10) / self.quantize).ceil().max(0.0) * self.quantize
        } else {
            self.whole_notes
        }
    }
    pub fn emergency_stop(&mut self) {
        for synth in &mut self.synths {
            synth.sequence = None;
            synth.pending = None;
            synth.voices.fill(Voice::default());
        }
        for effect in &mut self.effects {
            effect.reset();
        }
    }
    pub fn reset(&mut self) {
        self.emergency_stop();
        for synth in &mut self.synths {
            *synth = SynthSlot::default();
        }
        self.bpm = 120.0;
        self.whole_notes = 0.0;
        self.seconds = 0.0;
        self.root = 48;
        self.scale = Scale::Minor;
        self.quantize = 0.0;
        self.running = true;
    }
    pub fn apply(&mut self, command: AudioCommand) {
        match command {
            AudioCommand::Clear => self.emergency_stop(),
            AudioCommand::Tempo(bpm) => self.bpm = bpm,
            AudioCommand::Root(root) => self.root = root,
            AudioCommand::Scale(scale) => self.scale = scale,
            AudioCommand::Quantize(quantize) => self.quantize = quantize,
            AudioCommand::Transport(running) => self.running = running,
            AudioCommand::Volume(volume) => self.volume = volume,
            AudioCommand::Create { id, config } => {
                self.synths[id] = SynthSlot {
                    config,
                    ..Default::default()
                }
            }
            AudioCommand::Sample { id, data } => self.synths[id].sample = Some(data),
            AudioCommand::Note { id, degree } => {
                let mut degrees = [0; MAX_VOICES];
                degrees[0] = degree;
                self.synths[id].pending = Some(PendingChord {
                    degrees,
                    count: 1,
                    at: self.start_at(),
                });
            }
            AudioCommand::Chord { id, degrees, count } => {
                self.synths[id].pending = Some(PendingChord {
                    degrees,
                    count,
                    at: self.start_at(),
                });
            }
            AudioCommand::Sequence { id, pattern } => {
                self.synths[id].sequence = Some(RunningSequence {
                    pattern,
                    note_index: 0,
                    duration_index: 0,
                    next_at: self.start_at(),
                });
            }
            AudioCommand::Stop { id } => {
                let synth = &mut self.synths[id];
                synth.sequence = None;
                synth.pending = None;
                for voice in &mut synth.voices {
                    voice.stop();
                }
            }
            AudioCommand::Dispose { id } => self.synths[id] = SynthSlot::default(),
            AudioCommand::Param {
                id,
                effect,
                parameter,
                control,
            } => {
                let controls = if effect {
                    &mut self.effects[id].controls
                } else {
                    &mut self.synths[id].controls
                };
                controls[parameter.index()] = Some(Automation::new(control, self.whole_notes));
            }
            AudioCommand::Effect { id, config } => {
                self.effects[id].reset();
                self.effects[id].active = true;
                self.effects[id].config = config;
            }
            AudioCommand::EffectStop { id } => {
                self.effects[id].reset();
                for synth in &mut self.synths {
                    if synth.destination == Some(id) {
                        synth.destination = None;
                    }
                }
                for effect in &mut self.effects {
                    if effect.destination == Some(id) {
                        effect.destination = None;
                    }
                }
            }
            AudioCommand::Connect {
                id,
                effect,
                destination,
                gain,
            } => {
                if effect {
                    self.effects[id].destination = destination;
                    self.effects[id].send_gain = gain;
                } else {
                    self.synths[id].destination = destination;
                    self.synths[id].send_gain = gain;
                }
            }
        }
    }
    pub fn next_frame(&mut self) -> [f32; 2] {
        if !self.running {
            return [0.0; 2];
        }
        let mut mix = [0.0; 2];
        let mut sends = [[0.0; 2]; MAX_EFFECTS];
        for synth in &mut self.synths {
            let signal = synth.sample(
                self.whole_notes,
                self.seconds,
                self.sample_rate,
                self.bpm,
                self.root,
                self.scale,
            );
            let destination = match synth.destination {
                Some(id) => &mut sends[id],
                None => &mut mix,
            };
            for channel in 0..2 {
                destination[channel] += signal[channel];
            }
        }
        for id in 0..MAX_EFFECTS {
            if !self.effects[id].active {
                continue;
            }
            let signal = self.effects[id].sample(
                sends[id],
                self.whole_notes,
                self.seconds,
                self.sample_rate,
            );
            let destination = match self.effects[id].destination {
                Some(next) => &mut sends[next],
                None => &mut mix,
            };
            for channel in 0..2 {
                destination[channel] += signal[channel];
            }
        }
        self.whole_notes += self.bpm / (240.0 * self.sample_rate);
        self.seconds += 1.0 / self.sample_rate;
        mix.map(|sample| (sample * self.volume).tanh() as f32)
    }
    pub fn next_sample(&mut self) -> f32 {
        let [left, right] = self.next_frame();
        (left + right) * 0.5
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scripting::Runtime;

    fn engine_with_script(script: &str) -> Engine {
        let program = Runtime::new().unwrap().evaluate(script).unwrap();
        let mut engine = Engine::new(48_000).unwrap();
        for command in program.audio {
            engine.apply(command);
        }
        engine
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
        engine.apply(AudioCommand::Tempo(240.0));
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
            let expected = ((sample as f64 / (96_000.0 / 7.0)).floor() as usize + 1) % 3;
            assert_eq!(
                engine.synths[0].sequence.unwrap().note_index,
                expected,
                "sample {sample}"
            );
        }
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
        engine.apply(AudioCommand::Stop { id: 0 });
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
            engine.apply(AudioCommand::Clear);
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
        engine.apply(AudioCommand::Transport(false));
        for _ in 0..100 {
            assert_eq!(engine.next_frame(), [0.0; 2]);
        }
        assert_eq!(engine.position(), position);
        engine.apply(AudioCommand::Transport(true));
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
            engine.apply(command);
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
}
