use serde::{Deserialize, Serialize};

use crate::{
    engine::{MAX_EFFECTS, MAX_PATTERN, MAX_SYNTHS, Parameter, ValuePattern},
    geometry::GraphicParameter,
    signals::SignalState,
};

pub const MAX_SEQUENCE_IDS: u8 = 8;
pub const MAX_SEQUENCES: usize = 64;

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Schedule {
    pub number: u8,
    pub delay: f64,
}

impl Schedule {
    pub fn validate(self) -> Result<(), &'static str> {
        if self.number >= MAX_SEQUENCE_IDS {
            return Err("Sequence identifiers must be integers from 0 to 7");
        }
        if !self.delay.is_finite() || !(0.0..=120.0).contains(&self.delay) {
            return Err("Sequence delay must be from 0 to 120 seconds");
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "lowercase", deny_unknown_fields)]
pub enum SequenceTarget {
    Rate {
        id: usize,
    },
    Pickplay {
        id: usize,
    },
    Step {
        id: usize,
        degree: i32,
    },
    Voice {
        id: usize,
        voice: usize,
        parameter: Parameter,
    },
    Pattern {
        id: u16,
        operation: crate::live_patterns::Kind,
        audio: bool,
        graphics: bool,
    },
    Note {
        id: usize,
    },
    Notef {
        id: usize,
    },
    Notec {
        id: usize,
    },
    Trigger {
        id: usize,
    },
    Chord {
        id: usize,
    },
    Tidal {
        id: usize,
    },
    Harmony,
    Param {
        id: usize,
        effect: bool,
        parameter: Parameter,
    },
    Graphic {
        id: u32,
        property: GraphicParameter,
    },
    Synth {
        id: usize,
    },
    Effect {
        id: usize,
    },
    Shape {
        id: u32,
    },
    Signal {
        id: usize,
        parameter: u8,
    },
}

impl SequenceTarget {
    pub fn matches(self, target: Self) -> bool {
        match self {
            Self::Synth { id } => matches!(target,
                Self::Note { id: other } | Self::Notef { id: other } | Self::Notec { id: other } | Self::Trigger { id: other } |
                Self::Chord { id: other } | Self::Tidal { id: other } | Self::Step{id:other,..} | Self::Rate{id:other} | Self::Pickplay{id:other} |
                Self::Param { id: other, effect: false, .. } | Self::Voice{id:other,..} if id == other),
            Self::Effect { id } => matches!(target,
                Self::Param { id: other, effect: true, .. } if id == other),
            Self::Shape { id } => matches!(target, Self::Graphic { id: other, .. } if id == other),
            _ => self == target,
        }
    }

    pub fn validate(self) -> Result<(), &'static str> {
        match self {
            Self::Graphic { id, property }
                if property.scene_parameter() != (id == crate::lighting::CONTROL_ID) =>
            {
                Err("Scene controls require the reserved scene identifier")
            }
            Self::Step { id, degree } if id >= MAX_SYNTHS || !(-128..=128).contains(&degree) => {
                Err("Step target exceeds native instrument or degree limits")
            }
            Self::Voice {
                id,
                voice,
                parameter,
            } => {
                if id >= MAX_SYNTHS || voice >= crate::engine::MAX_VOICES {
                    return Err("Voice target is outside the native slots");
                }
                parameter.voice_bounds().map(|_| ())
            }
            Self::Pattern { id, .. } if usize::from(id) >= crate::live_patterns::MAX_PATTERNS => {
                Err("Pattern target is outside the native slots")
            }
            Self::Signal { id, parameter }
                if id >= crate::signals::MAX_SIGNALS
                    || usize::from(parameter) >= crate::signals::MAX_NODES =>
            {
                Err("Sequence signal target is outside the native slots")
            }
            Self::Note { id }
            | Self::Rate { id }
            | Self::Pickplay { id }
            | Self::Notef { id }
            | Self::Notec { id }
            | Self::Trigger { id }
            | Self::Chord { id }
            | Self::Tidal { id }
            | Self::Synth { id }
                if id >= MAX_SYNTHS =>
            {
                Err("Sequence synth target is outside the native slots")
            }
            Self::Effect { id } if id >= MAX_EFFECTS => {
                Err("Sequence effect target is outside the native slots")
            }
            Self::Param {
                id,
                effect,
                parameter,
            } => {
                if id >= if effect { MAX_EFFECTS } else { MAX_SYNTHS } {
                    return Err("Sequence parameter target is outside the native slots");
                }
                parameter
                    .target_bounds(effect)
                    .map(|_| ())
                    .map_err(|_| "Sequence parameter does not belong to its target")
            }
            _ => Ok(()),
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum SequenceAction {
    Stop,
    Start,
    Clear,
}

pub fn quantized(position: f64, grid: f64) -> f64 {
    if grid > 0.0 {
        ((position - 1e-10) / grid).ceil().max(0.0) * grid
    } else {
        position
    }
}

#[derive(Clone, Copy, Debug)]
pub struct SequenceClock {
    pub number: u8,
    pub next_at: f64,
    pub running: bool,
    deadline: f64,
    waiting: bool,
}

impl SequenceClock {
    pub fn new(schedule: Schedule, position: f64, seconds: f64, grid: f64) -> Self {
        Self {
            number: schedule.number,
            next_at: quantized(position, grid),
            running: true,
            deadline: seconds + schedule.delay,
            waiting: schedule.delay > 0.0,
        }
    }

    pub fn due(&mut self, position: f64, seconds: f64, bpm: f64, grid: f64) -> bool {
        if !self.running || (self.waiting && seconds + 1e-10 < self.deadline) {
            return false;
        }
        if self.waiting {
            let start = position - (seconds - self.deadline).max(0.0) * bpm / 240.0;
            self.next_at = quantized(start, grid);
            self.waiting = false;
        }
        position + 1e-10 >= self.next_at
    }

    pub fn start(&mut self, delay: f64, position: f64, seconds: f64, grid: f64) {
        if !self.running {
            *self = Self::new(
                Schedule {
                    number: self.number,
                    delay,
                },
                position,
                seconds,
                grid,
            );
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct ValueSequence {
    pub pattern: ValuePattern,
    state: ValueSequenceState,
}

#[derive(Clone, Copy, Debug)]
struct ValueSequenceState {
    tidal: crate::tidal::Cursor,
    index: usize,
    phase: f64,
    rhythm: usize,
    signal_state: Option<SignalState>,
    current: [f64; 8],
    random: crate::random::State,
}

impl ValueSequenceState {
    fn new(pattern: &ValuePattern) -> Self {
        Self {
            tidal: crate::tidal::Cursor::default(),
            index: 0,
            phase: 0.0,
            rhythm: 0,
            signal_state: None,
            current: [0.0; 8],
            random: crate::random::State::new(&pattern.random),
        }
    }
}

impl ValueSequence {
    pub fn resolve_shared(&mut self, snapshot: crate::signals::SignalSnapshot, seconds: f64) {
        if let Some(signal) = self.pattern.signal {
            self.state
                .signal_state
                .get_or_insert_with(|| SignalState::new(seconds))
                .resolve_shared(signal, snapshot);
        }
    }
    pub fn new(pattern: ValuePattern) -> Self {
        Self {
            pattern,
            state: ValueSequenceState::new(&pattern),
        }
    }
    pub(crate) fn replace_ref(&mut self, pattern: &ValuePattern) {
        self.pattern = *pattern;
        self.state = ValueSequenceState::new(pattern);
    }
    fn advance(&mut self, seconds: f64) {
        if let Some(signal) = self.pattern.signal {
            self.state.current = self
                .state
                .signal_state
                .get_or_insert_with(|| SignalState::new(seconds))
                .values(signal, seconds);
        }
    }
    fn sample(&mut self, bpm: f64, patterns: Option<&crate::live_patterns::Bank>) -> Option<f64> {
        let count = patterns.map_or(self.pattern.value_count, |bank| {
            bank.length(self.pattern.binding.values, self.pattern.value_count)
        });
        let selected = self.state.random.index(
            &self.pattern.random,
            self.state.phase.floor().rem_euclid(count as f64) as usize,
            count,
        );
        self.state.index = self.state.index.wrapping_add(1);
        let entry = patterns.and_then(|bank| bank.entry(self.pattern.binding.values, selected));
        let index = entry
            .and_then(|entry| entry.source)
            .map_or(selected, usize::from);
        if entry.map_or(self.pattern.rests[index], |entry| {
            entry.count == 0 || entry.source.is_some() && self.pattern.rests[index]
        }) {
            self.state.phase += 1.0;
            return None;
        }
        let mut generated = [0.0; 8];
        let value = if let Some(entry) = entry.filter(|entry| entry.source.is_none()) {
            self.pattern.binding.output(entry.values[0])
        } else if self
            .state
            .random
            .sample(&self.pattern.random, index, &mut generated)
            .is_some()
        {
            generated[0]
        } else {
            self.pattern.signal_indices[index].map_or(self.pattern.values[index], |output| {
                self.state.current[usize::from(output)]
            })
        };
        let (value, increment) =
            if let Some(bank) = patterns.filter(|bank| bank.has_callbacks(self.pattern.binding)) {
                match bank.filtered(self.pattern.binding, value, self.state.phase) {
                    Some(value) => value,
                    None => {
                        self.state.phase += 1.0;
                        return None;
                    }
                }
            } else {
                (value, 1.0)
            };
        self.state.phase += increment;
        Some(
            value
                * if if let Some(entry) = entry.filter(|entry| entry.source.is_none()) {
                    self.pattern.binding.musical_time && !entry.seconds
                } else {
                    self.pattern.whole_notes[index]
                } {
                    240.0 / bpm
                } else {
                    1.0
                },
        )
    }
    pub fn fire(
        &mut self,
        clock: &mut SequenceClock,
        position: f64,
        seconds: f64,
        bpm: f64,
        grid: f64,
    ) -> Option<f64> {
        self.fire_with_patterns(
            clock,
            crate::signals::SignalTime {
                position,
                seconds,
                quantize: grid,
            },
            bpm,
            None,
        )
    }
    pub(crate) fn fire_with_patterns(
        &mut self,
        clock: &mut SequenceClock,
        time: crate::signals::SignalTime,
        bpm: f64,
        patterns: Option<&crate::live_patterns::Bank>,
    ) -> Option<f64> {
        self.advance(time.seconds);
        if self.pattern.note_triggered && clock.due(time.position, time.seconds, bpm, time.quantize)
        {
            self.sample(bpm, patterns)
        } else {
            None
        }
    }

    pub fn tick(
        &mut self,
        clock: &mut SequenceClock,
        position: f64,
        seconds: f64,
        bpm: f64,
        grid: f64,
    ) -> Option<f64> {
        self.tick_with_patterns(
            clock,
            crate::signals::SignalTime {
                position,
                seconds,
                quantize: grid,
            },
            bpm,
            None,
        )
    }
    pub(crate) fn tick_with_patterns(
        &mut self,
        clock: &mut SequenceClock,
        time: crate::signals::SignalTime,
        bpm: f64,
        patterns: Option<&crate::live_patterns::Bank>,
    ) -> Option<f64> {
        let crate::signals::SignalTime {
            position,
            seconds,
            quantize: grid,
        } = time;
        self.advance(seconds);
        if self.pattern.note_triggered || !clock.due(position, seconds, bpm, grid) {
            return None;
        }
        if let Some(program) = &self.pattern.tidal {
            let mut value = None;
            for _ in 0..MAX_PATTERN {
                if position + 1e-10 < clock.next_at {
                    break;
                }
                let step = self.state.tidal.next(program);
                if let Some(current) = step.value {
                    value = Some(if program.musical_time {
                        current * 240.0 / bpm
                    } else {
                        current
                    });
                }
                clock.next_at += step.duration;
            }
            return value;
        }
        let cycle: f64 = self.pattern.durations[..self.pattern.duration_count]
            .iter()
            .sum();
        let live = patterns.is_some_and(|bank| {
            bank.has_callbacks(self.pattern.binding)
                || bank.entry(self.pattern.binding.values, 0).is_some()
                || bank.entry(self.pattern.binding.timings, 0).is_some()
        });
        if !live && !self.pattern.random.active() && position >= clock.next_at + cycle {
            let cycles = ((position - clock.next_at) / cycle).floor() as u64;
            clock.next_at += cycles as f64 * cycle;
            self.state.index = self
                .state
                .index
                .wrapping_add((cycles as usize).wrapping_mul(self.pattern.duration_count));
            self.state.phase += (cycles as usize).wrapping_mul(self.pattern.duration_count) as f64;
        }
        let mut value = None;
        for _ in 0..MAX_PATTERN {
            if position + 1e-10 < clock.next_at {
                break;
            }
            let (duration, gate) = if let Some(bank) = patterns {
                bank.duration(
                    self.pattern.binding.timings,
                    &mut self.state.random,
                    &self.pattern.random,
                    (
                        &self.pattern.durations[..self.pattern.duration_count],
                        &self.pattern.gates[..self.pattern.duration_count],
                    ),
                    self.state.rhythm,
                )
            } else {
                let (duration, index) = self.state.random.duration(
                    &self.pattern.random,
                    &self.pattern.durations[..self.pattern.duration_count],
                    self.state.rhythm % self.pattern.duration_count,
                );
                (duration, self.pattern.gates[index])
            };
            if gate && let Some(sample) = self.sample(bpm, patterns) {
                value = Some(sample);
            }
            clock.next_at += duration;
            self.state.rhythm = self.state.rhythm.wrapping_add(1);
        }
        value
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replacing_preallocated_patterns_restarts_random_streams_and_tidal_cursors() {
        for source in [
            "Gibber.seed=42;Synth().gain.seq(Rndf(0,1),1/4);",
            "Synth().pan.tidal('0 .5 .99');",
        ] {
            let program = crate::scripting::Runtime::new()
                .unwrap()
                .evaluate(source)
                .unwrap();
            let pattern = program
                .audio
                .iter()
                .find_map(|command| match command {
                    crate::engine::AudioCommand::Param {
                        control: crate::engine::Control::Pattern(pattern),
                        ..
                    } => Some(*pattern),
                    _ => None,
                })
                .unwrap();
            let clock = || SequenceClock::new(pattern.schedule, 0.0, 0.0, 0.0);
            let mut reused = ValueSequence::new(pattern);
            let mut previous_clock = clock();
            for position in [0.0, 0.5] {
                reused.tick(&mut previous_clock, position, position * 2.0, 120.0, 0.0);
            }
            reused.replace_ref(&pattern);
            let mut fresh = ValueSequence::new(pattern);
            let mut reused_clock = clock();
            let mut fresh_clock = clock();
            for position in [0.0, 0.125, 0.25, 0.5, 1.0] {
                assert_eq!(
                    reused.tick(&mut reused_clock, position, position * 2.0, 120.0, 0.0),
                    fresh.tick(&mut fresh_clock, position, position * 2.0, 120.0, 0.0),
                    "{source}: {position}"
                );
            }
        }
    }

    #[test]
    fn random_catch_up_replays_a_bounded_number_of_events_instead_of_skipping_cycles() {
        let program = crate::scripting::Runtime::new()
            .unwrap()
            .evaluate("Gibber.seed=42;Synth().gain.seq(Rndf(0,1),1/64);")
            .unwrap();
        let pattern = program
            .audio
            .iter()
            .find_map(|command| match command {
                crate::engine::AudioCommand::Param {
                    control: crate::engine::Control::Pattern(pattern),
                    ..
                } => Some(*pattern),
                _ => None,
            })
            .unwrap();
        let mut sequence = ValueSequence::new(pattern);
        let mut clock = SequenceClock::new(pattern.schedule, 0.0, 0.0, 0.0);
        let actual = sequence.tick(&mut clock, 1.0, 2.0, 120.0, 0.0).unwrap();
        let mut expected = crate::random::State::new(&pattern.random);
        let mut output = [0.0; 8];
        for _ in 0..MAX_PATTERN {
            expected.sample(&pattern.random, 0, &mut output);
        }
        assert_eq!(actual, output[0]);
        assert_eq!(sequence.state.random, expected);
        assert_eq!(clock.next_at, 1.0);
    }
}
