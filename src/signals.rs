use std::ops::ControlFlow;

use boa_ast::{
    Position, Spanned, StatementListItem,
    expression::Expression,
    function::{FunctionBody, FunctionDeclaration},
    scope::Scope,
    statement::Statement,
    visitor::{VisitWith, Visitor},
};
use boa_interner::{Interner, ToInternedString};
use boa_parser::{Parser, Source};
use serde::{Deserialize, Serialize};

pub const MAX_NODES: usize = 32;
pub const MAX_SIGNALS: usize = 64;
// Shared references do not consume the user's graph-node budget.
const MAX_OPERATIONS: usize = MAX_NODES + 8;

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(tag = "op", rename_all = "lowercase", deny_unknown_fields)]
pub enum RawSignal {
    Constant {
        value: f64,
    },
    Add {
        left: Box<Self>,
        right: Box<Self>,
    },
    Sub {
        left: Box<Self>,
        right: Box<Self>,
    },
    Mul {
        left: Box<Self>,
        right: Box<Self>,
    },
    Div {
        left: Box<Self>,
        right: Box<Self>,
    },
    Cycle {
        value: Box<Self>,
    },
    AudioCycle {
        value: Box<Self>,
    },
    Input {
        index: u8,
        value: f64,
        min: f64,
        max: f64,
    },
    Ramp {
        value: Box<Self>,
    },
    Phasor {
        value: Box<Self>,
    },
    Accum {
        value: Box<Self>,
        reset: Box<Self>,
    },
    Oscillator {
        value: Box<Self>,
        reset: Box<Self>,
        min: f64,
        max: f64,
    },
    Noise,
    Sah {
        value: Box<Self>,
        trigger: Box<Self>,
        threshold: Box<Self>,
    },
    Abs {
        value: Box<Self>,
    },
    Floor {
        value: Box<Self>,
    },
    Round {
        value: Box<Self>,
    },
    Min {
        left: Box<Self>,
        right: Box<Self>,
    },
    Max {
        left: Box<Self>,
        right: Box<Self>,
    },
    Parameter {
        value: f64,
        min: f64,
        max: f64,
    },
    Shared {
        id: usize,
        expression: Box<Self>,
    },
    Greater {
        left: Box<Self>,
        right: Box<Self>,
    },
    Wave {
        value: Box<Self>,
        waveform: SignalWave,
    },
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum SignalWave {
    Sine,
    Saw,
    Square,
    Triangle,
    Noise,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Operation {
    #[default]
    Add,
    Sub,
    Mul,
    Div,
    Constant(f64),
    Cycle,
    Ramp,
    Phasor,
    Output(usize),
    Accum,
    Oscillator {
        min: f64,
        max: f64,
    },
    Noise,
    Sah,
    Abs,
    Floor,
    Round,
    Min,
    Max,
    Parameter {
        index: usize,
        value: f64,
    },
    Shared {
        id: usize,
        index: usize,
    },
    Greater,
    Wave(SignalWave),
}

#[derive(Clone, Copy, Debug)]
pub struct Signal {
    operations: [Operation; MAX_OPERATIONS],
    len: usize,
    node_count: usize,
    parameters: [(f64, f64); MAX_NODES],
    parameter_count: usize,
    pub bounds: (f64, f64),
    pub limits: (f64, f64),
    shared_starts: [u8; 8],
}

impl RawSignal {
    pub fn compile_many(values: &[Self], min: f64, max: f64) -> Result<Signal, String> {
        if !min.is_finite() || !max.is_finite() || min > max {
            return Err("Signal limits must be finite and ordered".into());
        }
        if values.is_empty() || values.len() > 8 {
            return Err("Generated chords require one to eight values".into());
        }
        let mut signal = Signal {
            operations: [Operation::default(); MAX_OPERATIONS],
            len: 0,
            node_count: 0,
            parameters: [(0.0, 0.0); MAX_NODES],
            parameter_count: 0,
            bounds: (min, max),
            limits: (min, max),
            shared_starts: [0; 8],
        };
        for (index, value) in values.iter().enumerate() {
            let (low, high) = value.append(&mut signal, 0)?;
            if low < min || high > max {
                return Err("Generated chord degrees exceed their native range".into());
            }
            if signal.node_count == MAX_NODES {
                return Err(
                    "Generated chords allow at most 32 signal nodes including outputs".into(),
                );
            }
            signal.operations[signal.len] = Operation::Output(index);
            signal.len += 1;
            signal.node_count += 1;
        }
        Ok(signal)
    }
    pub fn compile(&self, min: f64, max: f64) -> Result<Signal, String> {
        if !min.is_finite() || !max.is_finite() || min > max {
            return Err("Signal limits must be finite and ordered".into());
        }
        let mut signal = Signal {
            operations: [Operation::default(); MAX_OPERATIONS],
            len: 0,
            node_count: 0,
            parameters: [(0.0, 0.0); MAX_NODES],
            parameter_count: 0,
            bounds: (min, max),
            limits: (min, max),
            shared_starts: [0; 8],
        };
        let (low, high) = self.append(&mut signal, 0)?;
        if low < min || high > max {
            return Err(format!(
                "Signal range [{low}, {high}] exceeds [{min}, {max}]"
            ));
        }
        signal.bounds = (low, high);
        Ok(signal)
    }

    fn append(&self, signal: &mut Signal, depth: usize) -> Result<(f64, f64), String> {
        if depth > 16 || signal.len == MAX_OPERATIONS {
            return Err("Signals allow at most 32 nodes and 16 nesting levels".into());
        }
        let (operation, bounds) = match self {
            Self::Constant { value } => {
                if !value.is_finite() || value.abs() > 1_000_000.0 {
                    return Err("Signal constants must be finite and within +/-1000000".into());
                }
                (Operation::Constant(*value), (*value, *value))
            }
            Self::Parameter { value, min, max }
            | Self::Input {
                value, min, max, ..
            } => {
                if !value.is_finite()
                    || !min.is_finite()
                    || !max.is_finite()
                    || min > max
                    || *value < *min
                    || *value > *max
                    || min.abs().max(max.abs()) > 1_000_000.0
                {
                    return Err(
                        "Signal parameter bounds must be finite and contain their value".into(),
                    );
                }
                let index = if let Self::Input { index, .. } = self {
                    if usize::from(*index) >= crate::custom::MAX_INPUTS {
                        return Err("Make supports at most eight named inputs".into());
                    }
                    usize::from(*index)
                } else {
                    signal.parameter_count
                };
                if index >= MAX_NODES {
                    return Err("Signals allow at most 32 parameters".into());
                }
                if let Self::Input { .. } = self
                    && signal.operations[..signal.len].iter().any(|operation|
                        matches!(operation, Operation::Parameter { index: other, value: previous }
                            if *other == index && (*previous != *value || signal.parameters[index] != (*min, *max))))
                {
                    return Err("Repeated Make inputs must share defaults and bounds".into());
                }
                signal.parameters[index] = (*min, *max);
                signal.parameter_count = signal.parameter_count.max(index + 1);
                (
                    Operation::Parameter {
                        index,
                        value: *value,
                    },
                    (*min, *max),
                )
            }
            Self::Shared { id, expression } => {
                if *id >= MAX_SIGNALS {
                    return Err("Shared signal id is outside the native slots".into());
                }
                let start = signal.len;
                let bounds = expression.append(signal, depth + 1)?;
                let index = signal.operations[..signal.len]
                    .iter()
                    .filter(|operation| matches!(operation, Operation::Shared { .. }))
                    .count();
                if index >= 8 {
                    return Err("Signals support at most eight shared inputs".into());
                }
                signal.shared_starts[index] = start as u8;
                (Operation::Shared { id: *id, index }, bounds)
            }
            Self::Noise => (Operation::Noise, (0.0, 1.0)),
            Self::Wave { value, waveform } => {
                let bounds = value.append(signal, depth + 1)?;
                if bounds.0 < 0.0 || bounds.1 > 100.0 {
                    return Err("LFO frequency must remain between zero and 100 Hz".into());
                }
                (Operation::Wave(*waveform), (-1.0, 1.0))
            }
            Self::Accum { value, reset } | Self::Oscillator { value, reset, .. } => {
                let increment = value.append(signal, depth + 1)?;
                let reset = reset.append(signal, depth + 1)?;
                if reset.0 < 0.0 || reset.1 > 1.0 {
                    return Err("Accumulator reset must remain between zero and one".into());
                }
                if let Self::Oscillator { min, max, .. } = self {
                    if !min.is_finite()
                        || !max.is_finite()
                        || min >= max
                        || min.abs().max(max.abs()) > 1_000_000.0
                    {
                        return Err("Phasor requires finite increasing bounds".into());
                    }
                    if increment.0 < 0.0 || increment.1 > 500.0 {
                        return Err("Ramp frequency must remain between 0 and 500 Hz".into());
                    }
                    (
                        Operation::Oscillator {
                            min: *min,
                            max: *max,
                        },
                        (*min, *max),
                    )
                } else {
                    if increment.0 < -1.0 || increment.1 > 1.0 {
                        return Err(
                            "Accumulator increment must remain between minus one and one".into(),
                        );
                    }
                    (Operation::Accum, (0.0, 1.0))
                }
            }
            Self::Sah {
                value,
                trigger,
                threshold,
            } => {
                let bounds = value.append(signal, depth + 1)?;
                trigger.append(signal, depth + 1)?;
                threshold.append(signal, depth + 1)?;
                (Operation::Sah, (bounds.0.min(0.0), bounds.1.max(0.0)))
            }
            Self::Abs { value } | Self::Floor { value } | Self::Round { value } => {
                let bounds = value.append(signal, depth + 1)?;
                match self {
                    Self::Abs { .. } => (
                        Operation::Abs,
                        (
                            if bounds.0 <= 0.0 && bounds.1 >= 0.0 {
                                0.0
                            } else {
                                bounds.0.abs().min(bounds.1.abs())
                            },
                            bounds.0.abs().max(bounds.1.abs()),
                        ),
                    ),
                    Self::Floor { .. } => (Operation::Floor, (bounds.0.floor(), bounds.1.floor())),
                    _ => (
                        Operation::Round,
                        ((bounds.0 + 0.5).floor(), (bounds.1 + 0.5).floor()),
                    ),
                }
            }
            Self::Cycle { value } => {
                let bounds = value.append(signal, depth + 1)?;
                if bounds.0 < 0.0 || bounds.1 > 100.0 {
                    return Err("cycle frequency must remain between 0 and 100 Hz".into());
                }
                (Operation::Cycle, (-1.0, 1.0))
            }
            Self::AudioCycle { value } => {
                let bounds = value.append(signal, depth + 1)?;
                if bounds.0 < -20000.0 || bounds.1 > 20000.0 {
                    return Err("Make cycle frequency must remain within +/-20000 Hz".into());
                }
                (Operation::Cycle, (-1.0, 1.0))
            }
            Self::Ramp { value } | Self::Phasor { value } => {
                let bounds = value.append(signal, depth + 1)?;
                if bounds.0 < 0.0 || bounds.1 > 500.0 {
                    return Err("Ramp frequency must remain between 0 and 500 Hz".into());
                }
                if matches!(self, Self::Ramp { .. }) {
                    (Operation::Ramp, (0.0, 1.0))
                } else {
                    (Operation::Phasor, (-1.0, 1.0))
                }
            }
            Self::Add { left, right }
            | Self::Sub { left, right }
            | Self::Mul { left, right }
            | Self::Div { left, right }
            | Self::Min { left, right }
            | Self::Max { left, right }
            | Self::Greater { left, right } => {
                let a = left.append(signal, depth + 1)?;
                let b = right.append(signal, depth + 1)?;
                match self {
                    Self::Add { .. } => (Operation::Add, (a.0 + b.0, a.1 + b.1)),
                    Self::Sub { .. } => (Operation::Sub, (a.0 - b.1, a.1 - b.0)),
                    Self::Min { .. } => (Operation::Min, (a.0.min(b.0), a.1.min(b.1))),
                    Self::Max { .. } => (Operation::Max, (a.0.max(b.0), a.1.max(b.1))),
                    Self::Greater { .. } => (Operation::Greater, (0.0, 1.0)),
                    Self::Mul { .. } | Self::Div { .. } => {
                        let (operation, b) = if matches!(self, Self::Div { .. }) {
                            if b.0 <= 0.0 && b.1 >= 0.0 {
                                return Err("Signal division cannot cross zero".into());
                            }
                            (Operation::Div, (1.0 / b.1, 1.0 / b.0))
                        } else {
                            (Operation::Mul, b)
                        };
                        let values = [a.0 * b.0, a.0 * b.1, a.1 * b.0, a.1 * b.1];
                        (
                            operation,
                            (
                                values.into_iter().fold(f64::INFINITY, f64::min),
                                values.into_iter().fold(f64::NEG_INFINITY, f64::max),
                            ),
                        )
                    }
                    _ => unreachable!(),
                }
            }
        };
        let shared = matches!(operation, Operation::Shared { .. });
        if !bounds.0.is_finite()
            || !bounds.1.is_finite()
            || signal.len == MAX_OPERATIONS
            || !shared && signal.node_count == MAX_NODES
        {
            return Err("Signal is too large or has non-finite bounds".into());
        }
        signal.operations[signal.len] = operation;
        signal.len += 1;
        if !shared {
            signal.node_count += 1;
        }
        Ok(bounds)
    }
}

#[derive(Clone, Copy, Debug)]
pub struct SignalState {
    phases: [f64; MAX_OPERATIONS],
    seconds: f64,
    started: f64,
    sample_rate: f64,
    held: [f64; MAX_OPERATIONS],
    shared: [Option<f64>; 8],
    initialized: [bool; MAX_OPERATIONS],
    seed: u64,
}

impl SignalState {
    pub fn new(seconds: f64) -> Self {
        Self {
            phases: [0.0; MAX_OPERATIONS],
            seconds,
            started: seconds,
            sample_rate: 48_000.0,
            held: [0.0; MAX_OPERATIONS],
            shared: [None; 8],
            initialized: [false; MAX_OPERATIONS],
            seed: 0,
        }
    }

    pub fn value(&mut self, signal: Signal, seconds: f64) -> f64 {
        self.values(signal, seconds)[0]
    }
    pub fn values(&mut self, signal: Signal, seconds: f64) -> [f64; 8] {
        let dt = (seconds - self.seconds).max(0.0);
        self.seconds = seconds;
        let mut stack = [0.0; MAX_OPERATIONS];
        let mut count = 0;
        let mut outputs = [0.0; 8];
        let mut multiple = false;
        let shared = self.shared.iter().any(Option::is_some);
        let mut index = 0;
        while index < signal.len {
            // Shared snapshots replace the fallback without advancing a second oscillator.
            if shared
                && let Some((end, value)) = signal.operations[index..signal.len]
                    .iter()
                    .enumerate()
                    .rev()
                    .find_map(|(offset, operation)| {
                        if let Operation::Shared { index: input, .. } = operation
                            && usize::from(signal.shared_starts[*input]) == index
                        {
                            self.shared[*input].map(|value| (index + offset, value))
                        } else {
                            None
                        }
                    })
            {
                stack[count] = value;
                count += 1;
                index = end + 1;
                continue;
            }
            let operation = &signal.operations[index];
            match *operation {
                Operation::Output(index) => {
                    outputs[index] = stack[count - 1];
                    count -= 1;
                    multiple = true;
                }
                Operation::Constant(value) | Operation::Parameter { value, .. } => {
                    stack[count] = value;
                    count += 1;
                }
                Operation::Shared { index, .. } => {
                    if let Some(value) = self.shared[index] {
                        stack[count - 1] = value;
                    }
                }
                Operation::Noise => {
                    let tick =
                        ((seconds - self.started).max(0.0) * self.sample_rate).round() as u64;
                    stack[count] = random_sample(
                        self.seed ^ tick ^ (index as u64).wrapping_mul(0x9e3779b97f4a7c15),
                    );
                    count += 1;
                }
                Operation::Wave(waveform) => {
                    let frequency = stack[count - 1];
                    self.phases[index] = (self.phases[index] + frequency * dt).fract();
                    let phasor = (self.phases[index] * 2.0 + 1.0).rem_euclid(2.0) - 1.0;
                    stack[count - 1] = match waveform {
                        SignalWave::Sine => (self.phases[index] * std::f64::consts::TAU).sin(),
                        SignalWave::Saw => phasor,
                        SignalWave::Square => {
                            if phasor > 0.0 {
                                1.0
                            } else {
                                -1.0
                            }
                        }
                        SignalWave::Triangle => 1.0 - 4.0 * (phasor.round() - phasor).abs(),
                        SignalWave::Noise => {
                            self.held[index] += frequency * dt;
                            // Compensate clock rounding at sample boundaries.
                            random_sample(
                                self.seed
                                    ^ (self.held[index] + 1e-10).floor() as u64
                                    ^ index as u64,
                            ) * 2.0
                                - 1.0
                        }
                    };
                }
                Operation::Accum | Operation::Oscillator { .. } => {
                    let reset = stack[count - 1];
                    count -= 1;
                    let increment = stack[count - 1];
                    if !self.initialized[index] {
                        if let Operation::Oscillator { min, max } = operation {
                            self.phases[index] = (-min / (max - min)).clamp(0.0, 1.0);
                        }
                        self.initialized[index] = true;
                    }
                    if reset >= 1.0 {
                        self.phases[index] = 0.0;
                    } else {
                        let amount = if matches!(operation, Operation::Accum) {
                            increment * self.sample_rate * dt
                        } else {
                            increment * dt
                        };
                        self.phases[index] = (self.phases[index] + amount).rem_euclid(1.0);
                    }
                    stack[count - 1] = match operation {
                        Operation::Oscillator { min, max } => {
                            min + self.phases[index] * (max - min)
                        }
                        _ => self.phases[index],
                    };
                }
                Operation::Sah => {
                    let threshold = stack[count - 1];
                    let trigger = stack[count - 2];
                    count -= 2;
                    let high = trigger > threshold;
                    if high && !self.initialized[index] {
                        self.held[index] = stack[count - 1];
                    }
                    self.initialized[index] = high;
                    stack[count - 1] = self.held[index];
                }
                Operation::Abs => stack[count - 1] = stack[count - 1].abs(),
                Operation::Floor => stack[count - 1] = stack[count - 1].floor(),
                Operation::Round => stack[count - 1] = (stack[count - 1] + 0.5).floor(),
                Operation::Cycle => {
                    self.phases[index] = (self.phases[index] + stack[count - 1] * dt).fract();
                    stack[count - 1] = (self.phases[index] * std::f64::consts::TAU).sin();
                }
                Operation::Ramp => {
                    self.phases[index] = (self.phases[index] + stack[count - 1] * dt).fract();
                    stack[count - 1] = self.phases[index];
                }
                Operation::Phasor => {
                    self.phases[index] = (self.phases[index] + 2.0 * stack[count - 1] * dt + 1.0)
                        .rem_euclid(2.0)
                        - 1.0;
                    stack[count - 1] = self.phases[index];
                }
                operation => {
                    let right = stack[count - 1];
                    count -= 1;
                    let left = &mut stack[count - 1];
                    *left = match operation {
                        Operation::Add => *left + right,
                        Operation::Sub => *left - right,
                        Operation::Mul => *left * right,
                        Operation::Div => *left / right,
                        Operation::Min => left.min(right),
                        Operation::Max => left.max(right),
                        Operation::Greater => {
                            if *left > right {
                                1.0
                            } else {
                                0.0
                            }
                        }
                        _ => unreachable!(),
                    };
                }
            }
            index += 1;
        }
        if !multiple {
            outputs[0] = stack[0];
        }
        outputs
    }
}

#[derive(Clone, Copy)]
pub struct SignalSnapshot {
    pub values: [Option<f64>; MAX_SIGNALS],
    pub versions: [u64; MAX_SIGNALS],
}
#[derive(Clone, Copy)]
pub struct SignalTime {
    pub position: f64,
    pub seconds: f64,
    pub quantize: f64,
}

#[derive(Clone)]
struct RunningSignal {
    signal: Option<Signal>,
    state: SignalState,
    controls: Box<[Option<crate::engine::Automation>; MAX_NODES]>,
    version: u64,
    bounds: (f64, f64),
    custom: bool,
    bases: [f64; MAX_NODES],
}

#[derive(Clone)]
struct SignalSequence {
    id: usize,
    parameter: u8,
    clock: crate::sequencing::SequenceClock,
}

#[derive(Clone)]
pub struct SignalBank {
    slots: Box<[RunningSignal]>,
    sequences: Box<[Option<SignalSequence>]>,
    sequence_values: Box<[crate::sequencing::ValueSequence]>,
    snapshot: SignalSnapshot,
    next_version: u64,
    modulations: Box<[Option<(usize, usize, u8)>]>,
}

impl Signal {
    pub(crate) fn parameter_bounds(&self, parameter: u8) -> Option<(f64, f64)> {
        (usize::from(parameter) < self.parameter_count)
            .then(|| self.parameters[usize::from(parameter)])
    }
    fn set_parameter(&mut self, parameter: usize, value: f64) -> Result<(), &'static str> {
        if parameter >= self.parameter_count {
            return Err("Signal parameter does not exist");
        }
        let (min, max) = self.parameters[parameter];
        if !value.is_finite() || value < min || value > max {
            return Err("Signal parameter exceeds its validated bounds");
        }
        for operation in &mut self.operations[..self.len] {
            if let Operation::Parameter {
                index,
                value: current,
            } = operation
                && *index == parameter
            {
                *current = value;
            }
        }
        Ok(())
    }
}

impl SignalState {
    pub fn resolve_shared(&mut self, signal: Signal, snapshot: SignalSnapshot) {
        self.shared.fill(None);
        for operation in &signal.operations[..signal.len] {
            if let Operation::Shared { id, index } = operation {
                self.shared[*index] = snapshot.values[*id];
            }
        }
    }
}

impl SignalBank {
    pub fn new(sample_rate: u32) -> Self {
        let slots = (0..MAX_SIGNALS)
            .map(|_| {
                let mut state = SignalState::new(0.0);
                state.sample_rate = f64::from(sample_rate);
                RunningSignal {
                    signal: None,
                    state,
                    version: 0,
                    bounds: (-1000000.0, 1000000.0),
                    custom: false,
                    bases: [0.0; MAX_NODES],
                    controls: vec![None; MAX_NODES]
                        .into_boxed_slice()
                        .try_into()
                        .expect("fixed signal control count"),
                }
            })
            .collect::<Vec<_>>()
            .into_boxed_slice();
        Self {
            next_version: 0,
            modulations: vec![None; MAX_SIGNALS].into_boxed_slice(),
            slots,
            sequences: (0..crate::sequencing::MAX_SEQUENCES)
                .map(|_| None)
                .collect::<Vec<_>>()
                .into_boxed_slice(),
            sequence_values: vec![
                crate::sequencing::ValueSequence::new(
                    crate::engine::ValuePattern::default()
                );
                crate::sequencing::MAX_SEQUENCES
            ]
            .into_boxed_slice(),
            snapshot: SignalSnapshot {
                values: [None; MAX_SIGNALS],
                versions: [0; MAX_SIGNALS],
            },
        }
    }
    pub fn reset(&mut self) {
        self.modulations.fill(None);
        for slot in &mut self.slots {
            slot.signal = None;
            slot.controls.fill(None);
            slot.version = 0;
            slot.bounds = (-1000000.0, 1000000.0);
            slot.custom = false;
            slot.bases.fill(0.0);
        }
        self.sequences.fill(None);
        self.snapshot.values.fill(None);
        self.snapshot.versions.fill(0);
    }
    pub fn create(&mut self, id: usize, signal: Signal, seconds: f64) -> Result<(), &'static str> {
        for operation in &signal.operations[..signal.len] {
            if let Operation::Shared { id: dependency, .. } = operation
                && (*dependency >= id
                    || self
                        .slots
                        .get(*dependency)
                        .is_none_or(|slot| slot.signal.is_none() || slot.custom))
            {
                return Err("Signal dependencies must reference earlier live graphs");
            }
        }
        let slot = self
            .slots
            .get_mut(id)
            .ok_or("Shared signal id is outside the native slots")?;
        if slot.signal.is_some() {
            return Err("Shared signal already exists");
        }
        slot.signal = Some(signal);
        for operation in &signal.operations[..signal.len] {
            if let Operation::Parameter { index, value } = operation {
                slot.bases[*index] = *value;
            }
        }
        let rate = slot.state.sample_rate;
        slot.state = SignalState::new(seconds);
        slot.state.sample_rate = rate;
        slot.state.seed = (id as u64).wrapping_mul(0x9e3779b97f4a7c15);
        self.next_version += 1;
        slot.version = self.next_version;
        Ok(())
    }
    pub fn create_custom(
        &mut self,
        id: usize,
        signal: Signal,
        seconds: f64,
    ) -> Result<(), &'static str> {
        if signal.operations[..signal.len]
            .iter()
            .any(|op| matches!(op, Operation::Shared { .. }))
            || signal.parameter_count > crate::custom::MAX_INPUTS
            || signal.bounds.0 < -1.0
            || signal.bounds.1 > 1.0
        {
            return Err(
                "Make graphs require eight inputs, no shared graph references, and output within +/-1",
            );
        }
        self.create(id, signal, seconds)?;
        self.slots[id].custom = true;
        self.slots[id].bounds = (-1.0, 1.0);
        Ok(())
    }
    pub fn check_custom(&self, id: usize) -> Result<(), &'static str> {
        if self
            .slots
            .get(id)
            .is_some_and(|slot| slot.custom && slot.signal.is_some())
        {
            Ok(())
        } else {
            Err("Custom source requires a live Make graph")
        }
    }
    pub fn release_custom(&mut self, id: usize) -> Result<(), &'static str> {
        self.check_custom(id)?;
        let slot = &mut self.slots[id];
        slot.signal = None;
        slot.controls.fill(None);
        slot.custom = false;
        slot.bounds = (-1000000.0, 1000000.0);
        slot.bases.fill(0.0);
        for sequence in &mut self.sequences {
            if sequence.as_ref().is_some_and(|entry| entry.id == id) {
                *sequence = None;
            }
        }
        for route in &mut self.modulations {
            if route.is_some_and(|route| route.0 == id || route.1 == id) {
                *route = None;
            }
        }
        self.snapshot.values[id] = None;
        self.snapshot.versions[id] = 0;
        Ok(())
    }
    fn same_structure(previous: &Signal, signal: &Signal) -> Result<(), &'static str> {
        if previous.len != signal.len || previous.parameter_count != signal.parameter_count
            || previous.operations[..previous.len].iter().zip(&signal.operations[..signal.len])
                .any(|(left, right)| !matches!((left,right),
                    (Operation::Parameter { index: a, .. },Operation::Parameter { index: b, .. }) if a == b)
                    && left != right)
        {
            Err("Signal updates must preserve their graph structure")
        } else {
            Ok(())
        }
    }
    pub fn expand(&mut self, id: usize, signal: Signal) -> Result<(), &'static str> {
        self.check_custom(id)?;
        let slot = &mut self.slots[id];
        Self::same_structure(
            slot.signal.as_ref().ok_or("Shared signal does not exist")?,
            &signal,
        )?;
        if signal.bounds.0 < slot.bounds.0 || signal.bounds.1 > slot.bounds.1 {
            return Err("Make graph exceeds its output bounds");
        }
        slot.signal = Some(signal);
        Ok(())
    }
    pub fn modulate(
        &mut self,
        source: usize,
        target: usize,
        parameter: u8,
        connect: bool,
    ) -> Result<(), &'static str> {
        self.check_custom(target)?;
        if self
            .slots
            .get(source)
            .is_none_or(|slot| slot.signal.is_none() || slot.custom)
            || self.slots[target]
                .signal
                .and_then(|signal| signal.parameter_bounds(parameter))
                .is_none()
        {
            return Err("Make connections require a live shared signal and a named input");
        }
        let value = (source, target, parameter);
        if let Some(route) = self
            .modulations
            .iter_mut()
            .find(|route| **route == Some(value))
        {
            *route = connect.then_some(value);
        } else if connect {
            *self
                .modulations
                .iter_mut()
                .find(|route| route.is_none())
                .ok_or("At most 64 Make input connections are supported")? = Some(value);
        }
        Ok(())
    }
    pub fn bind(&mut self, id: usize, min: f64, max: f64) -> Result<(), &'static str> {
        let slot = self
            .slots
            .get_mut(id)
            .ok_or("Shared signal id is outside the native slots")?;
        let signal = slot.signal.ok_or("Shared signal does not exist")?;
        let bounds = (slot.bounds.0.max(min), slot.bounds.1.min(max));
        if signal.bounds.0 < bounds.0 || signal.bounds.1 > bounds.1 {
            return Err("Shared signal exceeds its consumer bounds");
        }
        slot.bounds = bounds;
        Ok(())
    }
    pub fn bind_source(&mut self, signal: Signal, min: f64, max: f64) -> Result<(), &'static str> {
        for (index, operation) in signal.operations[..signal.len].iter().enumerate() {
            if let Operation::Shared { id, .. } = operation
                && !signal.operations[index+1..signal.len].iter().any(|outer|
                    matches!(outer,Operation::Shared { index: input, .. } if usize::from(signal.shared_starts[*input]) <= index)) {
                self.bind(*id, min, max)?;
            }
        }
        Ok(())
    }
    pub fn set_sample_rate(&mut self, rate: u32) {
        for slot in &mut self.slots {
            slot.state.sample_rate = f64::from(rate);
        }
    }
    #[inline(never)]
    pub fn update(
        &mut self,
        id: usize,
        signal: Signal,
        parameter: u8,
        control: &crate::engine::Control,
        time: SignalTime,
    ) -> Result<(), &'static str> {
        self.update_ref(id, &signal, parameter, control, time)
    }
    #[inline(never)]
    pub fn update_ref(
        &mut self,
        id: usize,
        signal: &Signal,
        parameter: u8,
        control: &crate::engine::Control,
        time: SignalTime,
    ) -> Result<(), &'static str> {
        let slot = self
            .slots
            .get_mut(id)
            .ok_or("Shared signal id is outside the native slots")?;
        let previous = slot.signal.as_ref().ok_or("Shared signal does not exist")?;
        Self::same_structure(previous, signal)?;
        if usize::from(parameter) >= signal.parameter_count {
            return Err("Signal parameter does not exist");
        }
        if signal.bounds.0 < slot.bounds.0 || signal.bounds.1 > slot.bounds.1 {
            return Err("Shared signal update exceeds its consumer bounds");
        }
        let parameter_bounds = signal.parameters[usize::from(parameter)];
        let (low, high) = match control {
            crate::engine::Control::Value(value) => (*value, *value),
            crate::engine::Control::Fade { from, to, .. } => (from.min(*to), from.max(*to)),
            crate::engine::Control::Lfo(value) => (
                value.offset - value.amplitude.abs(),
                value.offset + value.amplitude.abs(),
            ),
            crate::engine::Control::Signal(value) => value.bounds,
            crate::engine::Control::Pattern(pattern) => {
                pattern.schedule.validate()?;
                if pattern.signal.is_some() {
                    return Err("Signal parameters require numeric patterns");
                }
                pattern.values[..pattern.value_count]
                    .iter()
                    .enumerate()
                    .filter(|(index, _)| !pattern.rests[*index])
                    .fold(None, |bounds: Option<(f64, f64)>, (index, value)| {
                        let (low, high) = pattern.random.bounds(index).unwrap_or((*value, *value));
                        Some(bounds.map_or((low, high), |(min, max)| (min.min(low), max.max(high))))
                    })
                    .unwrap_or(parameter_bounds)
            }
        };
        if !low.is_finite()
            || !high.is_finite()
            || low < parameter_bounds.0
            || high > parameter_bounds.1
        {
            return Err("Signal parameter control exceeds its validated bounds");
        }
        if let crate::engine::Control::Pattern(pattern) = control
            && !self.sequences.iter().any(|entry| {
                entry.as_ref().is_none_or(|entry| {
                    entry.id == id
                        && entry.parameter == parameter
                        && entry.clock.number == pattern.schedule.number
                })
            })
        {
            return Err("At most 64 signal parameter sequences are supported");
        }
        slot.signal = Some(*signal);
        if let Some(value) = signal.operations[..signal.len]
            .iter()
            .find_map(|operation| {
                if let Operation::Parameter { index, value } = operation
                    && *index == usize::from(parameter)
                {
                    Some(*value)
                } else {
                    None
                }
            })
        {
            slot.bases[usize::from(parameter)] = value;
        }
        self.next_version += 1;
        slot.version = self.next_version;
        if let crate::engine::Control::Pattern(pattern) = control {
            self.set_sequence(id, parameter, pattern, time)
        } else {
            self.set_automation(id, parameter, control, time)
        }
    }
    // Reuse preallocated values so command application never constructs large sequences on the stack.
    #[inline(never)]
    fn set_sequence(
        &mut self,
        id: usize,
        parameter: u8,
        pattern: &crate::engine::ValuePattern,
        time: SignalTime,
    ) -> Result<(), &'static str> {
        let existing = self
            .sequences
            .iter()
            .position(|entry| {
                entry.as_ref().is_some_and(|entry| {
                    entry.id == id
                        && entry.parameter == parameter
                        && entry.clock.number == pattern.schedule.number
                })
            })
            .or_else(|| self.sequences.iter().position(Option::is_none))
            .ok_or("At most 64 signal parameter sequences are supported")?;
        self.sequence_values[existing].replace_ref(pattern);
        self.sequences[existing] = Some(SignalSequence {
            id,
            parameter,
            clock: crate::sequencing::SequenceClock::new(
                pattern.schedule,
                time.position,
                time.seconds,
                time.quantize,
            ),
        });
        Ok(())
    }
    #[inline(never)]
    fn set_automation(
        &mut self,
        id: usize,
        parameter: u8,
        control: &crate::engine::Control,
        time: SignalTime,
    ) -> Result<(), &'static str> {
        let mut automation = crate::engine::Automation::new_ref(control, time.position)?;
        automation.start_at(time.seconds);
        for sequence in self.sequences.iter_mut().flatten() {
            if sequence.id == id && sequence.parameter == parameter {
                sequence.clock.running = false;
            }
        }
        self.slots[id].controls[usize::from(parameter)] = Some(automation);
        Ok(())
    }
    pub fn control(
        &mut self,
        target: crate::sequencing::SequenceTarget,
        number: Option<u8>,
        action: crate::sequencing::SequenceAction,
        delay: f64,
        time: SignalTime,
    ) -> Result<(), &'static str> {
        let SignalTime {
            position,
            seconds,
            quantize,
        } = time;
        target.validate()?;
        crate::sequencing::Schedule {
            number: number.unwrap_or(0),
            delay,
        }
        .validate()?;
        let mut found = false;
        for entry in self.sequences.iter_mut() {
            if let Some(sequence) = entry
                && target.matches(crate::sequencing::SequenceTarget::Signal {
                    id: sequence.id,
                    parameter: sequence.parameter,
                })
                && number.is_none_or(|number| number == sequence.clock.number)
            {
                found = true;
                match action {
                    crate::sequencing::SequenceAction::Stop => sequence.clock.running = false,
                    crate::sequencing::SequenceAction::Start => {
                        sequence.clock.start(delay, position, seconds, quantize)
                    }
                    crate::sequencing::SequenceAction::Clear => *entry = None,
                }
            }
        }
        if !found && number.is_some() {
            return Err("Signal parameter sequence does not exist");
        }
        Ok(())
    }
    pub fn tick(
        &mut self,
        position: f64,
        seconds: f64,
        bpm: f64,
        quantize: f64,
    ) -> Result<(), &'static str> {
        self.tick_with_patterns(position, seconds, bpm, quantize, None)
    }
    pub(crate) fn tick_with_patterns(
        &mut self,
        position: f64,
        seconds: f64,
        bpm: f64,
        quantize: f64,
        patterns: Option<&crate::live_patterns::Bank>,
    ) -> Result<(), &'static str> {
        for (index, sequence) in self.sequences.iter_mut().enumerate() {
            let Some(sequence) = sequence else {
                continue;
            };
            if let Some(value) = self.sequence_values[index].tick_with_patterns(
                &mut sequence.clock,
                SignalTime {
                    position,
                    seconds,
                    quantize,
                },
                bpm,
                patterns,
            ) {
                self.slots[sequence.id].controls[usize::from(sequence.parameter)] =
                    Some(crate::engine::Automation::constant(value));
            }
        }
        // Shared graphs run first, so later-created modulation sources reach Make inputs in the same sample.
        for custom in [false, true] {
            let mut modulation = [[0.0; crate::custom::MAX_INPUTS]; MAX_SIGNALS];
            if custom {
                for (source, target, parameter) in self.modulations.iter().flatten() {
                    modulation[*target][usize::from(*parameter)] +=
                        self.snapshot.values[*source].unwrap_or(0.0);
                }
            }
            for (id, slot) in self
                .slots
                .iter_mut()
                .enumerate()
                .filter(|(_, slot)| slot.custom == custom)
            {
                if let Some(signal) = &mut slot.signal {
                    for (parameter, control) in slot.controls[..signal.parameter_count]
                        .iter_mut()
                        .enumerate()
                    {
                        if let Some(control) = control {
                            control.resolve_shared(self.snapshot, seconds);
                        }
                        if custom || control.is_some() {
                            let value = control.as_mut().map_or(slot.bases[parameter], |control| {
                                control.value_with_tempo(position, seconds, bpm)
                            });
                            let value = if custom {
                                let bounds = signal.parameters[parameter];
                                (value + modulation[id][parameter]).clamp(bounds.0, bounds.1)
                            } else {
                                value
                            };
                            signal.set_parameter(parameter, value)?;
                        }
                    }
                    slot.state.resolve_shared(*signal, self.snapshot);
                    let value = slot.state.value(*signal, seconds);
                    if !value.is_finite()
                        || value < slot.bounds.0 - 1e-9
                        || value > slot.bounds.1 + 1e-9
                    {
                        return Err("Shared signal output exceeds its consumer bounds");
                    }
                    self.snapshot.values[id] = Some(value);
                    self.snapshot.versions[id] = slot.version;
                }
            }
        }
        Ok(())
    }
    pub fn snapshot(&self) -> SignalSnapshot {
        self.snapshot
    }
    pub fn use_snapshot(&mut self, snapshot: SignalSnapshot) {
        for (id, slot) in self.slots.iter().enumerate() {
            if slot.signal.is_some() && slot.version == snapshot.versions[id] {
                self.snapshot.values[id] = snapshot.values[id];
            }
        }
    }
}

impl Default for SignalBank {
    fn default() -> Self {
        Self::new(48_000)
    }
}

pub fn random_sample(mut value: u64) -> f64 {
    value = value.wrapping_add(0x9e3779b97f4a7c15);
    value = (value ^ (value >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
    value = (value ^ (value >> 27)).wrapping_mul(0x94d049bb133111eb);
    ((value ^ (value >> 31)) >> 11) as f64 / (1_u64 << 53) as f64
}

fn numeric_expression(
    source: &Expression,
    interner: &Interner,
    depth: usize,
) -> Result<String, String> {
    if depth > 16 {
        return Err("gen expressions may nest at most 16 levels".into());
    }
    let child = |node: &Expression| numeric_expression(node, interner, depth + 1);
    match source {
        Expression::Binary(binary)
            if matches!(binary.op().to_string().as_str(), "+" | "-" | "*" | "/") =>
        {
            Ok(format!(
                "({} {} {})",
                child(binary.lhs())?,
                binary.op(),
                child(binary.rhs())?
            ))
        }
        Expression::Parenthesized(value) => child(value.expression()),
        Expression::Unary(value) if matches!(value.op().to_string().as_str(), "+" | "-") => {
            Ok(format!("({}{})", value.op(), child(value.target())?))
        }
        Expression::Literal(_) | Expression::Identifier(_) | Expression::PropertyAccess(_) => {
            Ok(source.to_interned_string(interner))
        }
        _ => Err("Time conversions inside gen require numeric expressions".into()),
    }
}

fn expression(source: &Expression, interner: &Interner, depth: usize) -> Result<String, String> {
    if depth > 16 {
        return Err("gen expressions may nest at most 16 levels".into());
    }
    let child = |node: &Expression| expression(node, interner, depth + 1);
    match source {
        Expression::Binary(binary) => {
            let op = match binary.op().to_string().as_str() {
                "+" => "add",
                "-" => "sub",
                "*" => "mul",
                "/" => "div",
                _ => return Err("gen supports only +, -, *, and / arithmetic".into()),
            };
            Ok(format!(
                "__ribberSignal('{op}',{}, {})",
                child(binary.lhs())?,
                child(binary.rhs())?
            ))
        }
        Expression::Parenthesized(value) => child(value.expression()),
        Expression::Unary(value) => match value.op().to_string().as_str() {
            "-" => Ok(format!(
                "__ribberSignal('sub',0,{})",
                child(value.target())?
            )),
            "+" => child(value.target()),
            _ => Err("Unsupported unary operator in gen expression".into()),
        },
        Expression::Call(call) => {
            let name = call.function().to_interned_string(interner);
            if name=="gen" && call.args().len()==1 {
                return child(&call.args()[0]);
            }
            if name == "noise" && call.args().is_empty() {
                return Ok("noise()".into());
            }
            if matches!(name.as_str(), "accum" | "phasor") && (1..=3).contains(&call.args().len()) {
                let value = child(&call.args()[0])?;
                let reset = if call.args().len() >= 2 { child(&call.args()[1])? } else { "0".into() };
                let options = if call.args().len() == 3 { call.args()[2].to_interned_string(interner) } else { "{}".into() };
                return Ok(format!("{name}({value},{reset},{options})"));
            }
            if name == "sah" && (2..=3).contains(&call.args().len()) {
                let threshold = if call.args().len() == 3 { child(&call.args()[2])? } else { "0".into() };
                return Ok(format!("sah({},{},{threshold})", child(&call.args()[0])?, child(&call.args()[1])?));
            }
            if matches!(name.as_str(), "abs" | "floor" | "round") && call.args().len() == 1 {
                return Ok(format!("__ribberSignal('{name}',{})", child(&call.args()[0])?));
            }
            if matches!(name.as_str(), "min" | "max" | "add" | "sub" | "mul" | "div" | "gt") && call.args().len() == 2 {
                let op = if name == "gt" { "greater" } else { &name };
                return Ok(format!("__ribberSignal('{op}',{},{})", child(&call.args()[0])?, child(&call.args()[1])?));
            }
            if !matches!(name.as_str(), "cycle" | "beats" | "phasor" | "btof") || call.args().len() != 1 {
                return Err("gen supports cycle(frequency), beats(period), phasor(frequency), and btof(period) calls".into());
            }

            if matches!(name.as_str(), "beats" | "btof") {
                return Ok(format!("{name}({})", numeric_expression(&call.args()[0], interner, depth + 1)?));
            }
            Ok(format!(
                "__ribberSignal('{name}',{})",
                child(&call.args()[0])?
            ))
        }
        Expression::Literal(_) | Expression::Identifier(_) | Expression::PropertyAccess(_) => {
            Ok(source.to_interned_string(interner))
        }
        _ => Err(
            "Unsupported gen expression; use numbers, properties, arithmetic, cycle, beats, phasor, and btof"
                .into(),
        ),
    }
}

fn generator_body(body: &FunctionBody, interner: &Interner) -> Result<String, String> {
    let [StatementListItem::Statement(statement)] = body.statements() else {
        return Err("Generators require a single return expression".into());
    };
    let Statement::Return(value) = statement.as_ref() else {
        return Err("Generators require a return expression".into());
    };
    let value = value.target().ok_or("Generators must return a value")?;
    if let Expression::ArrayLiteral(array) = value {
        let values = array
            .as_ref()
            .iter()
            .map(|value| {
                expression(
                    value
                        .as_ref()
                        .ok_or("Generated chords cannot contain empty entries")?,
                    interner,
                    0,
                )
                .map(|value| format!("__ribberGeneratedExpression({value})"))
            })
            .collect::<Result<Vec<_>, _>>()?;
        Ok(format!("[{}]", values.join(",")))
    } else {
        expression(value, interner, 0).map(|value| format!("__ribberGeneratedExpression({value})"))
    }
}

fn offset(source: &str, target: Position) -> Result<usize, String> {
    let (mut line, mut column) = (1, 1);
    let mut previous_cr = false;
    for (index, ch) in source
        .char_indices()
        .chain(std::iter::once((source.len(), '\0')))
    {
        if ch == '\n' && previous_cr {
            previous_cr = false;
            continue;
        }
        if line == target.line_number() && column == target.column_number() {
            return Ok(index);
        }
        if matches!(ch, '\n' | '\r' | '\u{2028}' | '\u{2029}') {
            line += 1;
            column = 1;
        } else {
            column += 1;
        }
        previous_cr = ch == '\r';
    }
    Err("Cannot locate gen expression in source".into())
}

pub fn transform(source: &str) -> Result<String, String> {
    transform_inner(source, true)
}
fn transform_inner(source: &str, callables: bool) -> Result<String, String> {
    if !source.contains("gen")
        && !source.contains("\\u")
        && !(callables && (source.contains("=>") || source.contains("function")))
    {
        return Ok(source.into());
    }
    let mut interner = Interner::default();
    let script = Parser::new(Source::from_bytes(source))
        .parse_script(&Scope::new_global(), &mut interner)
        .map_err(|error| format!("JavaScript: {error}"))?;
    struct Collector<'a> {
        interner: &'a Interner,
        source: &'a str,
        replacements: Vec<(usize, usize, String)>,
        callables: bool,
    }
    impl<'ast> Visitor<'ast> for Collector<'_> {
        type BreakTy = String;
        fn visit_function_declaration(
            &mut self,
            node: &'ast FunctionDeclaration,
        ) -> ControlFlow<String> {
            if self.callables
                && node.parameters().as_ref().is_empty()
                && let Ok(build) = generator_body(node.body(), self.interner)
            {
                match offset(self.source, node.body().span().end()) {
                    Ok(end) => self.replacements.push((
                        end,
                        end,
                        format!(
                            ";__ribberCallable({},()=>({build}));",
                            node.name().to_interned_string(self.interner)
                        ),
                    )),
                    Err(error) => return ControlFlow::Break(error),
                }
            }
            node.visit_with(self)
        }
        fn visit_expression(&mut self, node: &'ast Expression) -> ControlFlow<String> {
            if self.callables {
                let body = match node {
                    Expression::ArrowFunction(value) if value.parameters().as_ref().is_empty() => {
                        Some(value.body())
                    }
                    Expression::FunctionExpression(value)
                        if value.parameters().as_ref().is_empty() =>
                    {
                        Some(value.body())
                    }
                    _ => None,
                };
                if let Some(body) = body
                    && let Ok(build) = generator_body(body, self.interner)
                {
                    let rewrite = || -> Result<_, String> {
                        let start = offset(self.source, node.span().start())?;
                        let end = offset(self.source, node.span().end())?;
                        let original =
                            transform_inner(&format!("({})", &self.source[start..end]), false)?;
                        Ok((
                            start,
                            end,
                            format!("__ribberCallable({original},()=>({build}))"),
                        ))
                    };
                    match rewrite() {
                        Ok(replacement) => self.replacements.push(replacement),
                        Err(error) => return ControlFlow::Break(error),
                    }
                    return ControlFlow::Continue(());
                }
            }
            if let Expression::Call(call) = node
                && matches!(call.function(), Expression::Identifier(_))
                && call.function().to_interned_string(self.interner) == "gen"
            {
                let rewrite = || -> Result<_, String> {
                    if call.args().len() != 1 {
                        return Err("gen expects one signal expression".into());
                    }
                    let start = offset(self.source, call.function().span().start())?;
                    let end = offset(self.source, call.span().end())?;
                    let mut replacement =
                        format!("gen({})", expression(&call.args()[0], self.interner, 0)?);
                    for ch in self.source[start..end]
                        .chars()
                        .filter(|ch| matches!(ch, '\n' | '\r' | '\u{2028}' | '\u{2029}'))
                    {
                        replacement.push(ch);
                    }
                    Ok((start, end, replacement))
                };
                match rewrite() {
                    Ok(replacement) => self.replacements.push(replacement),
                    Err(error) => return ControlFlow::Break(error),
                }
                return ControlFlow::Continue(());
            }
            node.visit_with(self)
        }
    }
    let mut collector = Collector {
        interner: &interner,
        source,
        replacements: Vec::new(),
        callables,
    };
    if let ControlFlow::Break(error) = script.visit_with(&mut collector) {
        return Err(error);
    }
    collector
        .replacements
        .sort_by_key(|replacement| replacement.0);
    let mut result = source.to_owned();
    for (start, end, replacement) in collector.replacements.into_iter().rev() {
        result.replace_range(start..end, &replacement);
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scripting::Runtime;

    #[test]
    fn t11_accumulator_reset_wrap_and_phasor_options_follow_sample_time() {
        let raw: RawSignal = serde_json::from_str(r#"{"op":"accum","value":{"op":"parameter","value":0.25,"min":0.25,"max":0.25},"reset":{"op":"parameter","value":0,"min":0,"max":1}}"#).unwrap();
        let mut signal = raw.compile(0.0, 1.0).unwrap();
        let mut state = SignalState::new(0.0);
        state.sample_rate = 8000.0;
        for (index, expected) in [0.0, 0.25, 0.5, 0.75, 0.0].into_iter().enumerate() {
            assert_eq!(state.value(signal, index as f64 / 8000.0), expected);
        }
        signal.set_parameter(1, 1.0).unwrap();
        assert_eq!(state.value(signal, 5.0 / 8000.0), 0.0);
        signal.set_parameter(1, 0.0).unwrap();
        assert!((state.value(signal, 6.0 / 8000.0) - 0.25).abs() < 1e-12);
        let raw: RawSignal = serde_json::from_str(r#"{"op":"oscillator","value":{"op":"constant","value":1},"reset":{"op":"parameter","value":0,"min":0,"max":1},"min":-2,"max":2}"#).unwrap();
        let mut signal = raw.compile(-2.0, 2.0).unwrap();
        let mut state = SignalState::new(0.0);
        assert_eq!(state.value(signal, 0.0), 0.0);
        assert_eq!(state.value(signal, 0.25), 1.0);
        signal.set_parameter(0, 1.0).unwrap();
        assert_eq!(state.value(signal, 0.5), -2.0);
    }

    #[test]
    fn t11_sample_and_hold_captures_only_rising_edges_and_rounding_matches_javascript() {
        let raw: RawSignal = serde_json::from_str(r#"{"op":"sah","value":{"op":"parameter","value":2,"min":0,"max":10},"trigger":{"op":"parameter","value":0,"min":0,"max":1},"threshold":{"op":"constant","value":0.5}}"#).unwrap();
        let mut signal = raw.compile(0.0, 10.0).unwrap();
        let mut state = SignalState::new(0.0);
        assert_eq!(state.value(signal, 0.0), 0.0);
        signal.set_parameter(1, 1.0).unwrap();
        assert_eq!(state.value(signal, 0.1), 2.0);
        signal.set_parameter(0, 7.0).unwrap();
        assert_eq!(state.value(signal, 0.2), 2.0);
        signal.set_parameter(1, 0.0).unwrap();
        assert_eq!(state.value(signal, 0.3), 2.0);
        signal.set_parameter(1, 1.0).unwrap();
        assert_eq!(state.value(signal, 0.4), 7.0);
        let raw: RawSignal =
            serde_json::from_str(r#"{"op":"round","value":{"op":"constant","value":-0.5}}"#)
                .unwrap();
        assert_eq!(state.value(raw.compile(0.0, 0.0).unwrap(), 0.5), 0.0);
    }

    #[test]
    fn ramps_and_frequency_conversion_match_pinned_upstream_time_traces() {
        use crate::scripting::{RawControl, ScriptCommand};
        for bpm in [60.0, 120.0] {
            let mut runtime = Runtime::new().unwrap();
            let (commands, _) = runtime
                .evaluate_raw(&format!(
                    "Clock.bpm={bpm};var s=Synth();s.note.seq(gen((1-beats(2*2))*16));\
                 s.note.seq(gen(phasor(btof(4))));s.note.seq(gen(cycle(btof(4))));"
                ))
                .unwrap();
            let signals: Vec<_> = commands
                .into_iter()
                .filter_map(|command| {
                    if let ScriptCommand::Sequence {
                        signal: Some(expression),
                        ..
                    } = command
                    {
                        Some(expression.compile(-32.0, 32.0).unwrap())
                    } else {
                        None
                    }
                })
                .collect();
            let mut states = [SignalState::new(0.0); 3];
            let period = 4.0 * 60.0 / bpm;
            for (time, expected) in [
                (0.0, [16.0, 0.0, 0.0]),
                (period / 8.0, [14.0, 0.25, std::f64::consts::FRAC_1_SQRT_2]),
                (period / 4.0, [12.0, 0.5, 1.0]),
                (period / 2.0, [8.0, -1.0, 0.0]),
                (period * 0.75, [4.0, -0.5, -1.0]),
                (period, [16.0, 0.0, 0.0]),
            ] {
                if time == period / 2.0 {
                    runtime.evaluate("Clock.bpm=240;").unwrap();
                }
                for (index, expected) in expected.into_iter().enumerate() {
                    assert!(
                        (states[index].value(signals[index], time) - expected).abs() < 1e-10,
                        "tempo {bpm}, signal {index}, time {time}"
                    );
                    assert!((states[index].value(signals[index], time) - expected).abs() < 1e-10);
                }
            }
            let (commands, _) = runtime.evaluate_raw("s.pan=gen(beats(4));").unwrap();
            let ScriptCommand::Param {
                control: RawControl::Signal { expression },
                ..
            } = commands
                .into_iter()
                .find(|command| matches!(command, ScriptCommand::Param { .. }))
                .unwrap()
            else {
                panic!("Expected a native signal");
            };
            let mut state = SignalState::new(period);
            assert!(
                (state.value(expression.compile(0.0, 1.0).unwrap(), period + 0.25) - 0.25).abs()
                    < 1e-10
            );
        }
    }

    #[test]
    fn transformation_preserves_strings_comments_unicode_and_source_lines() {
        let source = "// gen(ignored)\r\nvar text='🎵 gen(1)';var regex=/gen\\(.*\\)/;\r\n\
            var s=Synth();s.gain=gen(\r\n0.1 + cycle(.1) * .05\r\n);\r\nconsole.log('after');";
        let rewritten = transform(source).unwrap();
        assert!(rewritten.contains("'🎵 gen(1)'"));
        assert!(rewritten.contains("/gen\\(.*\\)/"));
        assert_eq!(source.lines().count(), rewritten.lines().count());
        let program = Runtime::new().unwrap().evaluate(source).unwrap();
        assert_eq!(program.logs[0].1, "after");
        Runtime::new()
            .unwrap()
            .evaluate("var s=Synth();s.gain=gen(.1+cycle(.1)*.05);s.pan=gen(-cycle(.2)/2);s.pan=gen(cycle(btof(s.gain)));")
            .unwrap();
        let source = "// header\r\ngen(.5 + cycle(.1)*.2);\r\nconsole.log('after');";
        let rewritten = transform(source).unwrap();
        assert_eq!(source.lines().count(), rewritten.lines().count());
        Runtime::new().unwrap().evaluate(source).unwrap();
    }

    #[test]
    fn unsafe_or_unsupported_signal_expressions_are_explicit_errors() {
        for source in [
            "Synth().gain=gen(1/0);",
            "Synth().gain=gen(.5+cycle(.1));",
            "Synth().gain=gen(cycle(-1));",
            "Synth().gain=gen(cycle(101));",
            "Synth().gain=gen(cycle(beats(0)));",
            "Synth().gain=gen(Math.random());",
            "Synth().gain=gen(.2 ** 2);",
            "Synth().gain=gen(.2, .3);",
        ] {
            assert!(
                Runtime::new().unwrap().evaluate(source).is_err(),
                "{source}"
            );
        }
    }
}
