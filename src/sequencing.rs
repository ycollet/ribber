use serde::{Deserialize, Serialize};

use crate::{
    engine::{MAX_EFFECTS, MAX_PATTERN, MAX_SYNTHS, Parameter, ValuePattern},
    geometry::GraphicParameter,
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
    Note {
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
}

impl SequenceTarget {
    pub fn matches(self, target: Self) -> bool {
        match self {
            Self::Synth { id } => matches!(target,
                Self::Note { id: other } | Self::Trigger { id: other } |
                Self::Chord { id: other } | Self::Tidal { id: other } |
                Self::Param { id: other, effect: false, .. } if id == other),
            Self::Effect { id } => matches!(target,
                Self::Param { id: other, effect: true, .. } if id == other),
            Self::Shape { id } => matches!(target, Self::Graphic { id: other, .. } if id == other),
            _ => self == target,
        }
    }

    pub fn validate(self) -> Result<(), &'static str> {
        match self {
            Self::Note { id }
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
    index: usize,
    rhythm: usize,
}

impl ValueSequence {
    pub fn new(pattern: ValuePattern) -> Self {
        Self {
            pattern,
            index: 0,
            rhythm: 0,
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
        if !clock.due(position, seconds, bpm, grid) {
            return None;
        }
        let cycle: f64 = self.pattern.durations[..self.pattern.duration_count]
            .iter()
            .sum();
        if position >= clock.next_at + cycle {
            let cycles = ((position - clock.next_at) / cycle).floor() as u64;
            clock.next_at += cycles as f64 * cycle;
            self.index = (self.index
                + (cycles % self.pattern.value_count as u64) as usize
                    * self.pattern.duration_count)
                % self.pattern.value_count;
        }
        let mut value = None;
        for _ in 0..MAX_PATTERN {
            if position + 1e-10 < clock.next_at {
                break;
            }
            value = Some(
                self.pattern.values[self.index]
                    * if self.pattern.whole_notes[self.index] {
                        240.0 / bpm
                    } else {
                        1.0
                    },
            );
            clock.next_at += self.pattern.durations[self.rhythm];
            self.index = (self.index + 1) % self.pattern.value_count;
            self.rhythm = (self.rhythm + 1) % self.pattern.duration_count;
        }
        value
    }
}
