use serde::{Deserialize, Serialize};
use std::sync::Arc;

use crate::{
    engine::MAX_PATTERN,
    sequencing::{Schedule, SequenceAction, SequenceClock},
};
const MAX_BINDINGS: usize = 128;

pub const MAX_PATTERNS: usize = 256;
const STORES: usize = 8;
const MAX_TRANSFORMS: usize = 64;

fn one() -> f64 {
    1.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{sequencing::SequenceTarget, signals::SignalTime};

    fn raw(values: &[f64]) -> RawData {
        RawData {
            entries: values
                .iter()
                .map(|value| RawEntry {
                    values: vec![*value],
                    source: None,
                    gate: true,
                    masks: vec![],
                    seconds: false,
                    chord: false,
                })
                .collect(),
            start: 0,
            end: values.len() - 1,
        }
    }
    fn bank(values: &[f64]) -> Bank {
        let mut bank = Bank::new();
        let initial = RawInitial {
            current: raw(values),
            stored: (0..STORES)
                .map(|index| (index == 0).then(|| raw(values)))
                .collect(),
        }
        .compile()
        .unwrap();
        bank.bind(
            SequenceTarget::Note { id: 0 },
            0,
            Binding {
                values: Some(0),
                limits: (-28.0, 28.0),
                ..Default::default()
            },
            (1, values.len()),
        )
        .unwrap();
        bank.create(0, &initial).unwrap();
        bank
    }
    fn apply(bank: &mut Bank, raw: RawOperation) {
        let (operation, data) = raw.compile().unwrap();
        bank.apply(0, operation, data.as_ref()).unwrap();
    }
    fn sequence(bank: &mut Bank, operation: RawOperation, duration: f64, position: f64) {
        let kind = operation.compile().unwrap().0.kind;
        let sequence = RawSequence {
            operations: vec![operation],
            durations: vec![duration],
            schedule: Schedule::default(),
            random: Default::default(),
        }
        .compile(kind)
        .unwrap();
        bank.sequence(
            0,
            kind,
            &sequence,
            SignalTime {
                position,
                seconds: position * 2.0,
                quantize: 0.0,
            },
        )
        .unwrap();
    }
    #[test]
    fn t13_snapshots_and_ranges_restore_without_changing_absolute_phase() {
        let mut bank = bank(&[0.0, 1.0, 2.0, 3.0]);
        apply(&mut bank, RawOperation::Rotate { amount: 1 });
        apply(&mut bank, RawOperation::Range { start: 1, end: 2 });
        apply(&mut bank, RawOperation::Store { slot: 1 });
        apply(&mut bank, RawOperation::Transpose { amount: 2.0 });
        assert_eq!(bank.entry(Some(0), 5).unwrap().values[0], 3.0);
        apply(&mut bank, RawOperation::Switch { slot: 1 });
        assert_eq!(bank.entry(Some(0), 5).unwrap().values[0], 1.0);
        apply(&mut bank, RawOperation::Reset);
        assert_eq!(bank.entry(Some(0), 5).unwrap().values[0], 2.0);
        apply(
            &mut bank,
            RawOperation::Set {
                data: raw(&[4.0, 5.0, 6.0]),
            },
        );
        assert_eq!(bank.entry(Some(0), 5).unwrap().values[0], 6.0);
        assert_eq!(bank.length(Some(0), 4), 3);
    }
    #[test]
    fn t13_transform_replay_is_chronological_and_reused_slots_keep_registration_order() {
        let mut bank = bank(&[1.0]);
        sequence(&mut bank, RawOperation::Transpose { amount: 1.0 }, 1.0, 0.0);
        sequence(&mut bank, RawOperation::Scale { amount: 2.0 }, 2.0, 0.0);
        bank.tick(2.0, 4.0, 120.0, 0.0).unwrap();
        assert_eq!(bank.entry(Some(0), 0).unwrap().values[0], 12.0);
        bank.control(
            0,
            Kind::Transpose,
            Some(0),
            SequenceAction::Clear,
            0.0,
            SignalTime {
                position: 2.0,
                seconds: 4.0,
                quantize: 0.0,
            },
        )
        .unwrap();
        sequence(&mut bank, RawOperation::Transpose { amount: 1.0 }, 1.0, 4.0);
        bank.tick(4.0, 8.0, 120.0, 0.0).unwrap();
        assert_eq!(bank.entry(Some(0), 0).unwrap().values[0], 25.0);
    }
    #[test]
    fn t13_invalid_edits_are_atomic_and_clearing_a_consumer_releases_its_limits() {
        let mut bank = bank(&[0.0]);
        bank.bind(
            SequenceTarget::Param {
                id: 0,
                effect: false,
                parameter: crate::engine::Parameter::Gain,
            },
            0,
            Binding {
                values: Some(0),
                limits: (0.0, 1.0),
                ..Default::default()
            },
            (1, 1),
        )
        .unwrap();
        let (operation, data) = RawOperation::Set { data: raw(&[2.0]) }.compile().unwrap();
        assert!(bank.apply(0, operation, data.as_ref()).is_err());
        assert_eq!(bank.entry(Some(0), 0).unwrap().values[0], 0.0);
        bank.detach(
            SequenceTarget::Param {
                id: 0,
                effect: false,
                parameter: crate::engine::Parameter::Gain,
            },
            Some(0),
        )
        .unwrap();
        bank.apply(0, operation, data.as_ref()).unwrap();
        assert_eq!(bank.entry(Some(0), 0).unwrap().values[0], 2.0);
        let rest = RawData {
            entries: vec![RawEntry {
                values: vec![],
                source: None,
                gate: false,
                masks: vec![],
                seconds: false,
                chord: false,
            }],
            start: 0,
            end: 0,
        }
        .compile()
        .unwrap();
        let (operation, _) = RawOperation::Set { data: raw(&[1.0]) }.compile().unwrap();
        bank.bind(
            SequenceTarget::Note { id: 1 },
            0,
            Binding {
                timings: Some(0),
                ..Default::default()
            },
            (1, 1),
        )
        .unwrap();
        assert!(bank.apply(0, operation, Some(&rest)).is_err());
    }
    #[test]
    fn t13_sequenced_shuffle_advances_its_captured_seed_reproducibly() {
        let mut left = bank(&[0.0, 1.0, 2.0, 3.0]);
        let mut right = bank(&[0.0, 1.0, 2.0, 3.0]);
        for bank in [&mut left, &mut right] {
            sequence(bank, RawOperation::Shuffle { seed: 42 }, 1.0, 0.0);
            bank.tick(0.0, 0.0, 120.0, 0.0).unwrap();
        }
        let first: Vec<_> = (0..4)
            .map(|index| left.entry(Some(0), index).unwrap().values[0])
            .collect();
        for bank in [&mut left, &mut right] {
            apply(bank, RawOperation::Reset);
            bank.tick(1.0, 2.0, 120.0, 0.0).unwrap();
        }
        let second: Vec<_> = (0..4)
            .map(|index| left.entry(Some(0), index).unwrap().values[0])
            .collect();
        let repeated: Vec<_> = (0..4)
            .map(|index| right.entry(Some(0), index).unwrap().values[0])
            .collect();
        assert_ne!(first, second);
        assert_eq!(second, repeated);
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Binding {
    #[serde(default)]
    pub callback: Option<usize>,
    #[serde(default)]
    pub values: Option<u16>,
    #[serde(default)]
    pub timings: Option<u16>,
    #[serde(default = "one")]
    pub scale: f64,
    #[serde(default)]
    pub bias: f64,
    #[serde(default)]
    pub musical_time: bool,
    #[serde(skip)]
    pub limits: (f64, f64),
    #[serde(skip)]
    pub seconds_limits: Option<(f64, f64)>,
}
impl Default for Binding {
    fn default() -> Self {
        Self {
            callback: None,
            values: None,
            timings: None,
            scale: 1.0,
            bias: 0.0,
            musical_time: false,
            limits: (-1_000_000.0, 1_000_000.0),
            seconds_limits: None,
        }
    }
}

impl Binding {
    pub fn validate(self) -> Result<Self, String> {
        if self
            .callback
            .is_some_and(|id| id >= crate::callbacks::MAX_CALLBACKS)
            || self
                .values
                .into_iter()
                .chain(self.timings)
                .any(|id| usize::from(id) >= MAX_PATTERNS)
            || !self.scale.is_finite()
            || self.scale <= 0.0
            || !self.bias.is_finite()
        {
            return Err("Invalid live pattern binding".into());
        }
        Ok(self)
    }
    pub fn output(self, value: f64) -> f64 {
        value * self.scale + self.bias
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct RawEntry {
    pub values: Vec<f64>,
    #[serde(default)]
    pub source: Option<u8>,
    #[serde(default = "yes")]
    pub gate: bool,
    #[serde(default)]
    pub masks: Vec<bool>,
    #[serde(default)]
    pub seconds: bool,
    #[serde(default)]
    pub chord: bool,
}
fn yes() -> bool {
    true
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct RawData {
    pub entries: Vec<RawEntry>,
    #[serde(default)]
    pub start: usize,
    pub end: usize,
}

#[derive(Clone, Copy, Debug)]
pub struct Entry {
    pub values: [f64; 8],
    pub count: usize,
    pub source: Option<u8>,
    pub gate: bool,
    pub masks: [bool; 8],
    pub seconds: bool,
    pub chord: bool,
}
impl Default for Entry {
    fn default() -> Self {
        Self {
            values: [0.0; 8],
            count: 0,
            source: None,
            gate: true,
            masks: [false; 8],
            seconds: false,
            chord: false,
        }
    }
}
#[derive(Clone, Copy, Debug)]
pub struct Data {
    entries: [Entry; MAX_PATTERN],
    len: usize,
    start: usize,
    end: usize,
}
impl Default for Data {
    fn default() -> Self {
        Self {
            entries: [Entry::default(); MAX_PATTERN],
            len: 1,
            start: 0,
            end: 0,
        }
    }
}
impl Data {
    fn copy_from(&mut self, source: &Self) {
        self.entries.copy_from_slice(&source.entries);
        self.len = source.len;
        self.start = source.start;
        self.end = source.end;
    }
}
#[derive(Clone, Default)]
struct Snapshot {
    data: Data,
    active: bool,
}
impl Snapshot {
    fn get(&self) -> Option<&Data> {
        self.active.then_some(&self.data)
    }
    fn store(&mut self, data: &Data) {
        self.data.copy_from(data);
        self.active = true;
    }
}
impl RawData {
    pub fn compile(&self) -> Result<Data, String> {
        if self.entries.is_empty()
            || self.entries.len() > MAX_PATTERN
            || self.start > self.end
            || self.end >= self.entries.len()
        {
            return Err(
                "Live patterns require one to 64 entries and a valid inclusive range".into(),
            );
        }
        let mut data = Data {
            len: self.entries.len(),
            start: self.start,
            end: self.end,
            ..Default::default()
        };
        for (index, raw) in self.entries.iter().enumerate() {
            if raw.values.len() > 8
                || raw
                    .source
                    .is_some_and(|source| usize::from(source) >= MAX_PATTERN)
                || !raw.masks.is_empty()
                    && (raw.masks.len() != raw.values.len() || raw.source.is_none())
                || raw
                    .values
                    .iter()
                    .any(|value| !value.is_finite() || value.abs() > 1_000_000.0)
            {
                return Err("Live pattern entries require at most eight bounded numbers".into());
            }
            let entry = &mut data.entries[index];
            entry.values[..raw.values.len()].copy_from_slice(&raw.values);
            entry.count = raw.values.len();
            entry.source = raw.source;
            entry.gate = raw.gate;
            entry.seconds = raw.seconds;
            entry.chord = raw.chord;
            entry.masks.fill(raw.source.is_some());
            entry.masks[..raw.masks.len()].copy_from_slice(&raw.masks);
        }
        Ok(data)
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Range,
    Rotate,
    Transpose,
    Scale,
    Invert,
    Reverse,
    Store,
    Switch,
    Reset,
    Set,
    Shuffle,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "lowercase", deny_unknown_fields)]
pub enum RawOperation {
    Range { start: usize, end: usize },
    Rotate { amount: i32 },
    Transpose { amount: f64 },
    Scale { amount: f64 },
    Invert,
    Reverse,
    Store { slot: u8 },
    Switch { slot: u8 },
    Reset,
    Set { data: RawData },
    Shuffle { seed: u32 },
}
#[derive(Clone, Copy, Debug)]
pub struct Operation {
    pub kind: Kind,
    a: f64,
    b: f64,
    set: usize,
}
impl RawOperation {
    pub fn compile(&self) -> Result<(Operation, Option<Data>), String> {
        let (kind, a, b, data) = match self {
            Self::Range { start, end } if *start <= *end && *end < MAX_PATTERN => {
                (Kind::Range, *start as f64, *end as f64, None)
            }
            Self::Rotate { amount } => (Kind::Rotate, f64::from(*amount), 0.0, None),
            Self::Transpose { amount } if amount.is_finite() && amount.abs() <= 1_000_000.0 => {
                (Kind::Transpose, *amount, 0.0, None)
            }
            Self::Scale { amount } if amount.is_finite() && amount.abs() <= 1_000_000.0 => {
                (Kind::Scale, *amount, 0.0, None)
            }
            Self::Invert => (Kind::Invert, 0.0, 0.0, None),
            Self::Reverse => (Kind::Reverse, 0.0, 0.0, None),
            Self::Store { slot } if usize::from(*slot) < STORES && *slot != 0 => {
                (Kind::Store, f64::from(*slot), 0.0, None)
            }
            Self::Switch { slot } if usize::from(*slot) < STORES => {
                (Kind::Switch, f64::from(*slot), 0.0, None)
            }
            Self::Reset => (Kind::Reset, 0.0, 0.0, None),
            Self::Set { data } => (Kind::Set, 0.0, 0.0, Some(data.compile()?)),
            Self::Shuffle { seed } => (Kind::Shuffle, f64::from(*seed), 0.0, None),
            _ => return Err("Invalid pattern transformation argument".into()),
        };
        Ok((Operation { kind, a, b, set: 0 }, data))
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct RawInitial {
    pub current: RawData,
    pub stored: Vec<Option<RawData>>,
}
#[derive(Clone, Debug)]
pub struct Initial {
    current: Data,
    stored: Box<[Option<Data>]>,
}
impl RawInitial {
    pub fn compile(&self) -> Result<Arc<Initial>, String> {
        if self.stored.len() != STORES || self.stored[0].is_none() {
            return Err(
                "Live patterns require eight storage slots and an original snapshot".into(),
            );
        }
        Ok(Arc::new(Initial {
            current: self.current.compile()?,
            stored: self
                .stored
                .iter()
                .map(|data| data.as_ref().map(RawData::compile).transpose())
                .collect::<Result<Vec<_>, _>>()?
                .into_boxed_slice(),
        }))
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct RawSequence {
    pub operations: Vec<RawOperation>,
    pub durations: Vec<f64>,
    pub schedule: Schedule,
    #[serde(default)]
    pub random: crate::random::RawPattern,
}
#[derive(Clone, Debug)]
pub struct CompiledSequence {
    operations: [Operation; MAX_PATTERN],
    count: usize,
    sets: Box<[Data]>,
    durations: [f64; MAX_PATTERN],
    duration_count: usize,
    pub schedule: Schedule,
    random: crate::random::Pattern,
}
impl RawSequence {
    pub fn compile(&self, kind: Kind) -> Result<Arc<CompiledSequence>, String> {
        self.schedule.validate()?;
        if self.operations.is_empty()
            || self.operations.len() > MAX_PATTERN
            || self.durations.is_empty()
            || self.durations.len() > MAX_PATTERN
            || self
                .durations
                .iter()
                .any(|value| !value.is_finite() || !(1.0 / 1024.0..=16.0).contains(value))
        {
            return Err(
                "Pattern transformation sequences require one to 64 bounded entries".into(),
            );
        }
        let mut operations = [Operation {
            kind,
            a: 0.0,
            b: 0.0,
            set: 0,
        }; MAX_PATTERN];
        let mut sets = Vec::new();
        for (index, raw) in self.operations.iter().enumerate() {
            let (mut operation, data) = raw.compile()?;
            if operation.kind != kind {
                return Err("Pattern transformation sequence mixes methods".into());
            }
            if let Some(data) = data {
                operation.set = sets.len();
                sets.push(data);
            }
            operations[index] = operation;
        }
        if sets.len() > STORES {
            return Err("Set sequences support at most eight replacement patterns".into());
        }
        let mut durations = [0.0; MAX_PATTERN];
        durations[..self.durations.len()].copy_from_slice(&self.durations);
        Ok(Arc::new(CompiledSequence {
            operations,
            count: self.operations.len(),
            sets: sets.into_boxed_slice(),
            durations,
            duration_count: self.durations.len(),
            schedule: self.schedule,
            random: self
                .random
                .compile(self.operations.len(), -1_000_000.0, 1_000_000.0, 1)?,
        }))
    }
}

#[derive(Clone)]
struct Slot {
    current: Snapshot,
    stored: Box<[Snapshot]>,
    bounds: (f64, f64),
    seconds_limits: Option<(f64, f64)>,
    max_count: usize,
    sources: usize,
    timings: bool,
}
impl Slot {
    fn new() -> Self {
        Self {
            current: Snapshot::default(),
            stored: vec![Snapshot::default(); STORES].into_boxed_slice(),
            bounds: (-1_000_000.0, 1_000_000.0),
            seconds_limits: Some((-1_000_000.0, 1_000_000.0)),
            max_count: 8,
            sources: MAX_PATTERN,
            timings: false,
        }
    }
    fn validate(&self, data: &Data) -> Result<(), &'static str> {
        for entry in &data.entries[..data.len] {
            if entry.count > self.max_count
                || entry
                    .source
                    .is_some_and(|source| usize::from(source) >= self.sources)
            {
                return Err("Pattern entry exceeds its bound sequence capacity");
            }
            if entry.count == 0 {
                if self.timings {
                    return Err("Timing patterns require values; use gates for rests");
                }
                continue;
            }
            let bounds = if entry.seconds {
                self.seconds_limits
                    .ok_or("Explicit time requires a duration property")?
            } else {
                self.bounds
            };
            // Captured sources already enforce their own target bounds.
            let values = entry.values[..entry.count]
                .iter()
                .enumerate()
                .filter(|(index, _)| !entry.masks[*index]);
            let [low, high] = values.fold(
                [f64::INFINITY, f64::NEG_INFINITY],
                |[min, max], (_, value)| [min.min(*value), max.max(*value)],
            );
            if low == f64::INFINITY {
                continue;
            }
            if !low.is_finite() || !high.is_finite() || low < bounds.0 || high > bounds.1 {
                return Err("Pattern transformation exceeds its bound sequence limits");
            }
        }
        Ok(())
    }
}
#[derive(Clone)]
struct Running {
    id: usize,
    kind: Kind,
    clock: SequenceClock,
    operations: [Operation; MAX_PATTERN],
    count: usize,
    durations: [f64; MAX_PATTERN],
    duration_count: usize,
    index: usize,
    rhythm: usize,
    random: crate::random::Pattern,
    state: crate::random::State,
    order: u64,
    shuffle: u32,
}
#[derive(Clone, Copy)]
struct Use {
    target: crate::sequencing::SequenceTarget,
    number: u8,
    binding: Binding,
    capacity: (usize, usize),
}
#[derive(Clone)]
pub struct Bank {
    pub callbacks: Box<std::cell::RefCell<crate::callbacks::Bank>>,
    filters: Box<[[Option<usize>; 4]]>,
    slots: Box<[Slot]>,
    transforms: Box<[Option<Running>]>,
    sets: Box<[Box<[Data]>]>,
    next_order: u64,
    uses: Box<[Option<Use>]>,
    scratch: Box<Data>,
    transform_count: usize,
}
impl Default for Bank {
    fn default() -> Self {
        Self::new()
    }
}
impl Bank {
    pub fn new() -> Self {
        Self {
            callbacks: Box::new(std::cell::RefCell::new(crate::callbacks::Bank::new())),
            filters: vec![[None; 4]; MAX_PATTERNS].into_boxed_slice(),
            slots: (0..MAX_PATTERNS)
                .map(|_| Slot::new())
                .collect::<Vec<_>>()
                .into_boxed_slice(),
            transforms: vec![None; MAX_TRANSFORMS].into_boxed_slice(),
            sets: (0..MAX_TRANSFORMS)
                .map(|_| vec![Data::default(); STORES].into_boxed_slice())
                .collect::<Vec<_>>()
                .into_boxed_slice(),
            next_order: 0,
            uses: vec![None; MAX_BINDINGS].into_boxed_slice(),
            scratch: Box::new(Data::default()),
            transform_count: 0,
        }
    }
    pub fn reset(&mut self) {
        self.callbacks.get_mut().reset();
        self.filters.fill([None; 4]);
        for slot in &mut self.slots {
            slot.current.active = false;
            for snapshot in &mut slot.stored {
                snapshot.active = false;
            }
            slot.bounds = (-1_000_000.0, 1_000_000.0);
            slot.seconds_limits = Some(slot.bounds);
            slot.max_count = 8;
            slot.sources = MAX_PATTERN;
            slot.timings = false;
        }
        self.transforms.fill(None);
        self.transform_count = 0;
        self.next_order = 0;
        self.uses.fill(None);
    }
    pub fn bind(
        &mut self,
        target: crate::sequencing::SequenceTarget,
        number: u8,
        binding: Binding,
        capacity: (usize, usize),
    ) -> Result<(), &'static str> {
        let index = self
            .uses
            .iter()
            .position(|usage| {
                usage.is_some_and(|usage| usage.target == target && usage.number == number)
            })
            .or_else(|| self.uses.iter().position(Option::is_none))
            .ok_or("At most 128 live pattern bindings per output")?;
        let previous = self.uses[index];
        self.uses[index] = Some(Use {
            target,
            number,
            binding,
            capacity,
        });
        if let Err(error) = self.rebind() {
            self.uses[index] = previous;
            self.rebind().expect("previous live pattern bindings");
            return Err(error);
        }
        Ok(())
    }
    fn rebind(&mut self) -> Result<(), &'static str> {
        self.rebind_with_limits(None)
    }
    fn rebind_with_limits(
        &mut self,
        limits: Option<(crate::sequencing::SequenceTarget, (f64, f64))>,
    ) -> Result<(), &'static str> {
        for slot in &mut self.slots {
            slot.bounds = (-1_000_000.0, 1_000_000.0);
            slot.seconds_limits = Some(slot.bounds);
            slot.max_count = 8;
            slot.sources = MAX_PATTERN;
            slot.timings = false;
        }
        for index in 0..self.uses.len() {
            let Some(mut usage) = self.uses[index] else {
                continue;
            };
            if let Some((target, bounds)) = limits
                && usage.target == target
            {
                usage.binding.limits = bounds;
            }
            self.bind_usage(usage.binding, usage.capacity)?;
        }
        Ok(())
    }
    pub fn set_limits(
        &mut self,
        target: crate::sequencing::SequenceTarget,
        bounds: (f64, f64),
    ) -> Result<(), &'static str> {
        if let Err(error) = self.rebind_with_limits(Some((target, bounds))) {
            self.rebind().expect("previous live pattern bindings");
            return Err(error);
        }
        for usage in self.uses.iter_mut().flatten() {
            if usage.target == target {
                usage.binding.limits = bounds;
            }
        }
        Ok(())
    }
    pub fn detach(
        &mut self,
        target: crate::sequencing::SequenceTarget,
        number: Option<u8>,
    ) -> Result<(), &'static str> {
        for usage in &mut self.uses {
            if usage.is_some_and(|usage| {
                target.matches(usage.target) && number.is_none_or(|number| usage.number == number)
            }) {
                *usage = None;
            }
        }
        self.rebind()
    }
    fn bind_usage(
        &mut self,
        binding: Binding,
        (count, sources): (usize, usize),
    ) -> Result<(), &'static str> {
        let (min, max) = binding.limits;
        if let Some(id) = binding.values {
            self.bind_id(
                id,
                (
                    (min - binding.bias) / binding.scale,
                    (max - binding.bias) / binding.scale,
                ),
                (count, sources),
                binding.seconds_limits,
            )?;
        }
        if let Some(id) = binding.timings {
            let slot = self
                .slots
                .get_mut(usize::from(id))
                .ok_or("Live pattern identifier is outside native slots")?;
            slot.timings = true;
            self.bind_id(id, (1.0 / 1024.0, 16.0), (1, MAX_PATTERN), None)?;
        }
        Ok(())
    }
    fn bind_id(
        &mut self,
        id: u16,
        (min, max): (f64, f64),
        (count, sources): (usize, usize),
        seconds_limits: Option<(f64, f64)>,
    ) -> Result<(), &'static str> {
        let slot = self
            .slots
            .get_mut(usize::from(id))
            .ok_or("Live pattern identifier is outside native slots")?;
        let bounds = (slot.bounds.0.max(min), slot.bounds.1.min(max));
        if !bounds.0.is_finite() || !bounds.1.is_finite() || bounds.0 > bounds.1 {
            return Err("Live pattern bindings have incompatible bounds");
        }
        let previous = (
            slot.bounds,
            slot.max_count,
            slot.sources,
            slot.seconds_limits,
        );
        slot.seconds_limits = slot
            .seconds_limits
            .zip(seconds_limits)
            .map(|(a, b)| (a.0.max(b.0), a.1.min(b.1)));
        slot.bounds = bounds;
        slot.max_count = slot.max_count.min(count);
        slot.sources = slot.sources.min(sources);
        if let Some(current) = slot.current.get()
            && let Err(error) = slot.validate(current)
        {
            (
                slot.bounds,
                slot.max_count,
                slot.sources,
                slot.seconds_limits,
            ) = previous;
            return Err(error);
        }
        Ok(())
    }
    pub fn create(&mut self, id: u16, initial: &Initial) -> Result<(), &'static str> {
        let slot = self
            .slots
            .get_mut(usize::from(id))
            .ok_or("Live pattern identifier is outside native slots")?;
        if slot.current.active {
            return Err("Live pattern already exists");
        }
        slot.validate(&initial.current)?;
        slot.current.store(&initial.current);
        for (destination, source) in slot.stored.iter_mut().zip(initial.stored.iter()) {
            if let Some(source) = source {
                destination.store(source);
            } else {
                destination.active = false;
            }
        }
        Ok(())
    }
    pub fn release(&mut self, id: u16) -> Result<(), &'static str> {
        let index = usize::from(id);
        if let Some(filters) = self.filters.get_mut(index) {
            *filters = [None; 4];
        }
        let slot = self
            .slots
            .get_mut(index)
            .ok_or("Live pattern identifier is outside native slots")?;
        slot.current.active = false;
        for snapshot in &mut slot.stored {
            snapshot.active = false;
        }
        slot.bounds = (-1_000_000.0, 1_000_000.0);
        slot.seconds_limits = Some(slot.bounds);
        slot.max_count = 8;
        slot.sources = MAX_PATTERN;
        slot.timings = false;
        for transform in &mut self.transforms {
            if transform
                .as_ref()
                .is_some_and(|transform| transform.id == index)
            {
                *transform = None;
                self.transform_count -= 1;
            }
        }
        for usage in &mut self.uses {
            if usage.is_some_and(|usage| {
                usage.binding.values == Some(id) || usage.binding.timings == Some(id)
            }) {
                *usage = None;
            }
        }
        self.rebind()
    }
    pub fn length(&self, id: Option<u16>, fallback: usize) -> usize {
        id.and_then(|id| self.slots.get(usize::from(id)))
            .and_then(|slot| slot.current.get())
            .map_or(fallback, |data| data.end - data.start + 1)
    }
    pub fn entry(&self, id: Option<u16>, index: usize) -> Option<Entry> {
        let data = self.slots.get(usize::from(id?))?.current.get()?;
        Some(data.entries[data.start + index % (data.end - data.start + 1)])
    }
    pub fn add_filter(&mut self, id: u16, callback: Option<usize>) -> Result<(), &'static str> {
        let filters = self
            .filters
            .get_mut(usize::from(id))
            .ok_or("Invalid filtered pattern")?;
        if let Some(callback) = callback {
            if callback >= crate::callbacks::MAX_CALLBACKS {
                return Err("Invalid pattern callback");
            }
            *filters
                .iter_mut()
                .find(|filter| filter.is_none())
                .ok_or("Patterns allow four native filters")? = Some(callback);
        } else {
            filters.fill(None);
        }
        Ok(())
    }
    pub fn has_callbacks(&self, binding: Binding) -> bool {
        binding.callback.is_some()
            || binding
                .values
                .and_then(|id| self.filters.get(usize::from(id)))
                .is_some_and(|filters| filters.iter().any(Option::is_some))
    }
    pub fn filtered(&self, binding: Binding, value: f64, phase: f64) -> Option<(f64, f64)> {
        let mut bank = self.callbacks.borrow_mut();
        let mut arguments = [
            (value - binding.bias) / binding.scale,
            1.0,
            phase
                .floor()
                .rem_euclid(self.length(binding.values, 1) as f64),
        ];
        if let Some(callback) = binding.callback {
            let (value, _) = bank.execute(callback, arguments, &[])?;
            arguments[0] = value?;
        }
        if let Some(id) = binding.values
            && self
                .filters
                .get(usize::from(id))
                .is_some_and(|filters| filters.iter().any(Option::is_some))
        {
            let data = self.slots.get(usize::from(id))?.current.get()?;
            arguments[2] += data.start as f64;
            let mut values = [0.0; MAX_PATTERN];
            let length = data.len;
            for (destination, entry) in values.iter_mut().zip(&data.entries[..length]) {
                *destination = entry.values[0];
            }
            for callback in self.filters[usize::from(id)].iter().flatten() {
                if let Some((_, next)) = bank.execute(*callback, arguments, &values[..length]) {
                    arguments = next;
                }
            }
        }
        let value = binding.output(arguments[0]);
        if !binding.limits.0.is_finite()
            || !(binding.limits.0..=binding.limits.1).contains(&value)
            || arguments[1].abs() > 64.0
        {
            return None;
        }
        Some((value, arguments[1]))
    }
    pub fn duration(
        &self,
        id: Option<u16>,
        state: &mut crate::random::State,
        random: &crate::random::Pattern,
        (values, gates): (&[f64], &[bool]),
        sequential: usize,
    ) -> (f64, bool) {
        let count = self.length(id, values.len());
        let index = state.duration_index(random, sequential % count, count);
        if let Some(entry) = self.entry(id, index) {
            if entry.source.is_none() {
                return (entry.values[0], entry.gate);
            }
            return (
                state.generated_duration(random).unwrap_or(
                    values[usize::from(entry.source.expect("generated entry")) % values.len()],
                ),
                entry.gate,
            );
        }
        (
            state.generated_duration(random).unwrap_or(values[index]),
            gates[index],
        )
    }
    pub fn apply(
        &mut self,
        id: u16,
        operation: Operation,
        replacement: Option<&Data>,
    ) -> Result<(), &'static str> {
        Self::apply_to(
            &mut self.slots,
            &mut self.scratch,
            id,
            operation,
            replacement,
        )
    }
    // Preallocated copies keep large pattern values off the callback stack.
    #[inline(never)]
    fn apply_to(
        slots: &mut [Slot],
        candidate: &mut Data,
        id: u16,
        operation: Operation,
        replacement: Option<&Data>,
    ) -> Result<(), &'static str> {
        let slot = slots
            .get_mut(usize::from(id))
            .ok_or("Live pattern identifier is outside native slots")?;
        candidate.copy_from(slot.current.get().ok_or("Live pattern does not exist")?);
        match operation.kind {
            Kind::Range => {
                candidate.start = operation.a as usize;
                candidate.end = operation.b as usize;
                if candidate.start > candidate.end || candidate.end >= candidate.len {
                    return Err("Pattern range is outside its entries");
                }
            }
            Kind::Rotate => {
                let offset = (operation.a as i64).rem_euclid(candidate.len as i64) as usize;
                candidate.entries[..candidate.len].rotate_right(offset);
            }
            Kind::Reverse => candidate.entries[..candidate.len].reverse(),
            Kind::Transpose | Kind::Scale | Kind::Invert => {
                let prime = candidate.entries[..candidate.len]
                    .iter()
                    .find(|entry| {
                        entry.count == 1 && entry.source.is_none() && !entry.seconds && !entry.chord
                    })
                    .map_or(0.0, |entry| entry.values[0]);
                for entry in &mut candidate.entries[..candidate.len] {
                    if entry.seconds {
                        continue;
                    }
                    if operation.kind == Kind::Invert
                        && (entry.count != 1 || entry.masks[0] || entry.chord)
                    {
                        continue;
                    }
                    for (index, value) in entry.values[..entry.count].iter_mut().enumerate() {
                        if entry.masks[index] {
                            continue;
                        }
                        *value = match operation.kind {
                            Kind::Transpose => *value + operation.a,
                            Kind::Scale => *value * operation.a,
                            _ => 2.0 * prime - *value,
                        };
                    }
                }
            }
            Kind::Store => {
                slot.stored[operation.a as usize].store(candidate);
                return Ok(());
            }
            Kind::Switch | Kind::Reset => {
                let (start, end) = (candidate.start, candidate.end);
                candidate.copy_from(
                    slot.stored[if operation.kind == Kind::Reset {
                        0
                    } else {
                        operation.a as usize
                    }]
                    .get()
                    .ok_or("Pattern storage slot is empty")?,
                );
                candidate.start = start.min(candidate.len - 1);
                candidate.end = end.min(candidate.len - 1);
            }
            Kind::Set => candidate
                .copy_from(replacement.ok_or("Set transformation requires replacement values")?),
            Kind::Shuffle => {
                let mut seed = operation.a as u32;
                for index in (1..candidate.len).rev() {
                    let other = (crate::random::next(&mut seed) * (index + 1) as f64) as usize;
                    candidate.entries.swap(index, other);
                }
            }
        }
        slot.validate(candidate)?;
        slot.current.store(candidate);
        Ok(())
    }
    pub fn sequence(
        &mut self,
        id: u16,
        kind: Kind,
        compiled: &CompiledSequence,
        time: crate::signals::SignalTime,
    ) -> Result<(), &'static str> {
        if self
            .slots
            .get(usize::from(id))
            .is_none_or(|slot| !slot.current.active)
        {
            return Err("Live pattern does not exist");
        }
        let index = self
            .transforms
            .iter()
            .position(|running| {
                running.as_ref().is_some_and(|running| {
                    running.id == usize::from(id)
                        && running.kind == kind
                        && running.clock.number == compiled.schedule.number
                })
            })
            .or_else(|| self.transforms.iter().position(Option::is_none))
            .ok_or("At most 64 pattern transformation sequences are supported")?;
        for (destination, source) in self.sets[index].iter_mut().zip(compiled.sets.iter()) {
            *destination = *source;
        }
        if self.transforms[index].is_none() {
            self.transform_count += 1;
        }
        self.transforms[index] = Some(Running {
            id: usize::from(id),
            kind,
            clock: SequenceClock::new(
                compiled.schedule,
                time.position,
                time.seconds,
                time.quantize,
            ),
            operations: compiled.operations,
            count: compiled.count,
            durations: compiled.durations,
            duration_count: compiled.duration_count,
            index: 0,
            rhythm: 0,
            random: compiled.random,
            state: crate::random::State::new(&compiled.random),
            order: self.next_order,
            shuffle: compiled.operations[0].a as u32,
        });
        self.next_order = self.next_order.wrapping_add(1);
        Ok(())
    }
    pub fn control(
        &mut self,
        id: u16,
        kind: Kind,
        number: Option<u8>,
        action: SequenceAction,
        delay: f64,
        time: crate::signals::SignalTime,
    ) -> Result<(), &'static str> {
        Schedule {
            number: number.unwrap_or(0),
            delay,
        }
        .validate()?;
        let mut found = false;
        for running in self.transforms.iter_mut().flatten() {
            if running.id != usize::from(id)
                || running.kind != kind
                || number.is_some_and(|number| number != running.clock.number)
            {
                continue;
            }
            found = true;
            match action {
                SequenceAction::Start => {
                    running
                        .clock
                        .start(delay, time.position, time.seconds, time.quantize)
                }
                SequenceAction::Stop | SequenceAction::Clear => running.clock.running = false,
            }
        }
        if !found && number.is_some() {
            return Err("Pattern transformation sequence does not exist");
        }
        if matches!(action, SequenceAction::Clear) {
            for running in &mut self.transforms {
                if running.as_ref().is_some_and(|running| {
                    running.id == usize::from(id)
                        && running.kind == kind
                        && number.is_none_or(|number| number == running.clock.number)
                }) {
                    *running = None;
                    self.transform_count -= 1;
                }
            }
        }
        Ok(())
    }
    pub fn tick(
        &mut self,
        position: f64,
        seconds: f64,
        bpm: f64,
        grid: f64,
    ) -> Result<(), &'static str> {
        if self.transform_count == 0 {
            return Ok(());
        }
        let mut counts = [0; MAX_TRANSFORMS];
        loop {
            let mut next = None;
            for (index, transform) in self.transforms.iter_mut().enumerate() {
                let Some(running) = transform else {
                    continue;
                };
                if counts[index] == MAX_PATTERN || !running.clock.due(position, seconds, bpm, grid)
                {
                    continue;
                }
                let key = (running.clock.next_at, running.order, index);
                if next.is_none_or(|previous| key < previous) {
                    next = Some(key);
                }
            }
            let Some((_, _, index)) = next else {
                break;
            };
            counts[index] += 1;
            let (id, operation) = {
                let running = self.transforms[index].as_mut().expect("due transform");
                let selected = running
                    .state
                    .index(&running.random, running.index, running.count);
                let mut operation = running.operations[selected];
                if operation.kind == Kind::Shuffle {
                    operation.a = f64::from(running.shuffle);
                    crate::random::next(&mut running.shuffle);
                }
                let id = running.id as u16;
                let (duration, _) = running.state.duration(
                    &running.random,
                    &running.durations[..running.duration_count],
                    running.rhythm,
                );
                running.index = (running.index + 1) % running.count;
                running.rhythm = (running.rhythm + 1) % running.duration_count;
                running.clock.next_at += duration;
                (id, operation)
            };
            let replacement =
                (operation.kind == Kind::Set).then(|| &self.sets[index][operation.set]);
            Self::apply_to(
                &mut self.slots,
                &mut self.scratch,
                id,
                operation,
                replacement,
            )?;
        }
        Ok(())
    }
}
