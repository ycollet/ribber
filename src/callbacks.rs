mod compiler;
pub use compiler::{Capture, compile, compile_drawing};

use serde::{Deserialize, Serialize};

pub const MAX_CALLBACKS: usize = 16;
pub const MAX_CODE: usize = 128;
pub const MAX_STATE: usize = 64;
const STACK: usize = 32;
const CALLS: usize = 32;
const EVENTS: usize = 64;
pub fn error_message(code: u8) -> &'static str {
    match code {
        1 => "Native callback exceeded the 32-call budget",
        2 => "Native callback returned an invalid recursion interval",
        3 => "Native callback captured a disposed or replaced instrument",
        4 => "Native callback produced an invalid number, index, or phase increment",
        5 => {
            "Native callback exceeded the 64-event budget or produced an invalid instrument action"
        }
        6 => "Native callback was canceled; redefine it before restarting",
        _ => "Unknown native callback error",
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Action {
    Note,
    Trigger,
    Frequency,
    Continuous,
    Pick,
    Rate,
    Start,
    Pan,
    Gain,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Math {
    Sin,
    Cos,
    Abs,
    Floor,
    Ceil,
    Round,
    Min,
    Max,
    Random,
    SinClock,
    CosClock,
    SinNormal,
    CosNormal,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Binary {
    Add,
    Sub,
    Mul,
    Div,
    Rem,
    Greater,
    Less,
    Ge,
    Le,
    Equal,
    NotEqual,
    Or,
    And,
    BitOr,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize)]
#[serde(
    tag = "op",
    content = "args",
    rename_all = "lowercase",
    deny_unknown_fields
)]
pub enum Op {
    #[default]
    End,
    Constant(f64),
    Local(u8),
    Global(u8),
    Argument(u8),
    StoreLocal(u8),
    StoreGlobal(u8),
    StoreArgument(u8),
    Array(u8, u8),
    Pattern,
    PatternLength,
    Time,
    Position,
    Drop,
    Dup,
    Negate,
    Not,
    Binary(Binary),
    Math(Math, u8),
    Jump(u8),
    Unless(u8),
    Return,
    Void,
    Emit(Action, u8),
    Draw(crate::video::DrawKind, u8),
    Log(u8),
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Raw {
    #[serde(default)]
    pub filter: bool,
    pub code: Vec<Op>,
    pub state: Vec<f64>,
    pub captures: Vec<usize>,
}

#[derive(Clone, Debug)]
pub struct Program {
    filter: bool,
    code: [Op; MAX_CODE],
    len: usize,
    state: [f64; MAX_STATE],
    captures: [bool; crate::engine::MAX_SYNTHS],
}

impl Default for Program {
    fn default() -> Self {
        Self {
            filter: false,
            code: [Op::End; MAX_CODE],
            len: 0,
            state: [0.0; MAX_STATE],
            captures: [false; crate::engine::MAX_SYNTHS],
        }
    }
}

impl Raw {
    pub fn compile(&self) -> Result<Program, String> {
        if self.code.is_empty()
            || self.code.len() > MAX_CODE
            || self.state.len() > MAX_STATE
            || self
                .state
                .iter()
                .any(|value| !value.is_finite() || value.abs() > 1_000_000.0)
            || self.captures.len() > crate::engine::MAX_SYNTHS
            || self
                .captures
                .iter()
                .any(|id| *id >= crate::engine::MAX_SYNTHS)
        {
            return Err("Callbacks allow 128 instructions, 64 finite state values, and sixteen instrument captures".into());
        }
        let mut depths = [None; MAX_CODE + 1];
        depths[0] = Some(0usize);
        for (index, op) in self.code.iter().enumerate() {
            if self.filter && matches!(op, Op::Emit(..)) {
                return Err("Pattern filters cannot emit instrument events".into());
            }
            let (pop, push) = match op {
                Op::Local(id) | Op::StoreLocal(id) if usize::from(*id) >= self.state.len() => {
                    return Err("Invalid callback state index".into());
                }
                Op::Global(id) | Op::StoreGlobal(id) if usize::from(*id) >= MAX_STATE => {
                    return Err("Invalid callback global index".into());
                }
                Op::Argument(id) | Op::StoreArgument(id) if *id >= 3 => {
                    return Err("Invalid filter argument index".into());
                }
                Op::Array(start, len)
                    if *len == 0 || usize::from(*start) + usize::from(*len) > self.state.len() =>
                {
                    return Err("Invalid callback array".into());
                }
                Op::Constant(value) if !value.is_finite() || value.abs() > 1_000_000.0 => {
                    return Err("Invalid callback constant".into());
                }
                Op::Math(math, count)
                    if !match math {
                        Math::Random => *count == 0,
                        Math::Min | Math::Max => *count == 2,
                        Math::SinClock | Math::CosClock | Math::SinNormal | Math::CosNormal => {
                            *count <= 3
                        }
                        _ => *count == 1,
                    } =>
                {
                    return Err("Invalid callback math arity".into());
                }
                Op::Emit(action, count)
                    if !match action {
                        Action::Note | Action::Frequency | Action::Continuous => {
                            (1..=3).contains(count)
                        }
                        _ => *count == 1,
                    } =>
                {
                    return Err("Invalid callback event arity".into());
                }
                Op::Log(count) if *count > 3 => {
                    return Err("Callbacks log at most three numeric values".into());
                }
                Op::Draw(kind, count) => {
                    if self.filter || !kind.arity(usize::from(*count)) {
                        return Err("Invalid native drawing instruction".into());
                    }
                    (usize::from(*count), 1)
                }
                Op::Drop | Op::Return | Op::Unless(_) => (1, 0),
                Op::StoreLocal(_)
                | Op::StoreGlobal(_)
                | Op::StoreArgument(_)
                | Op::Negate
                | Op::Not
                | Op::Array(_, _)
                | Op::Pattern => (1, 1),
                Op::Dup => (1, 2),
                Op::Binary(_) => (2, 1),
                Op::Math(_, count) => (usize::from(*count), 1),
                Op::Emit(_, count) => (usize::from(*count) + 1, 1),
                Op::Log(count) => (usize::from(*count), 1),
                Op::Jump(_) | Op::Void | Op::End => (0, 0),
                _ => (0, 1),
            };
            if let Op::Jump(target) | Op::Unless(target) = op
                && (usize::from(*target) <= index || usize::from(*target) > self.code.len())
            {
                return Err("Callbacks cannot contain backward jumps".into());
            }
            let Some(depth) = depths[index] else { continue };
            if depth < pop || depth - pop + push > STACK {
                return Err("Callback stack must remain within 32 values".into());
            }
            let next = depth - pop + push;
            let mut merge = |target: usize| -> Result<(), String> {
                if depths[target].is_some_and(|depth| depth != next) {
                    return Err("Callback branches must preserve stack depth".into());
                }
                depths[target] = Some(next);
                Ok(())
            };
            match op {
                Op::Return | Op::Void | Op::End => {}
                Op::Jump(target) => merge(usize::from(*target))?,
                Op::Unless(target) => {
                    merge(usize::from(*target))?;
                    merge(index + 1)?;
                }
                _ => merge(index + 1)?,
            }
        }
        let mut program = Program {
            filter: self.filter,
            ..Program::default()
        };
        program.code[..self.code.len()].copy_from_slice(&self.code);
        program.len = self.code.len();
        program.state[..self.state.len()].copy_from_slice(&self.state);
        for id in &self.captures {
            program.captures[*id] = true;
        }
        Ok(program)
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Event {
    pub id: usize,
    pub action: Action,
    pub values: [f64; 3],
    pub count: u8,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Snapshot {
    pub calls: u64,
    pub logs: u64,
    pub log: [f64; 3],
    pub log_len: u8,
    pub filter: [f64; 3],
    pub error: u8,
}

#[derive(Clone)]
struct Slot {
    program: Program,
    present: bool,
    running: bool,
    recurring: bool,
    clock: crate::sequencing::SequenceClock,
    epochs: [u64; crate::engine::MAX_SYNTHS],
    timings: [f64; crate::engine::MAX_PATTERN],
    timing_len: usize,
    rhythm: usize,
}

impl Default for Slot {
    fn default() -> Self {
        Self {
            program: Program::default(),
            present: false,
            running: false,
            recurring: false,
            clock: crate::sequencing::SequenceClock::new(Default::default(), 0.0, 0.0, 0.0),
            epochs: [0; crate::engine::MAX_SYNTHS],
            timings: [0.0; crate::engine::MAX_PATTERN],
            timing_len: 0,
            rhythm: 0,
        }
    }
}

#[derive(Clone)]
pub struct Bank {
    slots: Box<[Slot]>,
    globals: [f64; MAX_STATE],
    epochs: [u64; crate::engine::MAX_SYNTHS],
    time: crate::signals::SignalTime,
    bpm: f64,
    calls: usize,
    events: Box<[Option<Event>]>,
    event_len: usize,
    event_read: usize,
    events_used: usize,
    draws: Vec<crate::video::Draw>,
    seed: u32,
    snapshot: Snapshot,
}

impl Default for Bank {
    fn default() -> Self {
        Self::new()
    }
}
impl Bank {
    pub fn new() -> Self {
        Self {
            slots: (0..=MAX_CALLBACKS)
                .map(|_| Slot::default())
                .collect::<Vec<_>>()
                .into_boxed_slice(),
            globals: [0.0; MAX_STATE],
            epochs: [0; crate::engine::MAX_SYNTHS],
            time: crate::signals::SignalTime {
                position: 0.0,
                seconds: 0.0,
                quantize: 0.0,
            },
            bpm: 120.0,
            calls: 0,
            events: vec![None; EVENTS].into_boxed_slice(),
            event_len: 0,
            event_read: 0,
            events_used: 0,
            draws: Vec::with_capacity(crate::video::MAX_RECTS),
            seed: 0,
            snapshot: Snapshot::default(),
        }
    }
    pub fn reset(&mut self) {
        for slot in &mut self.slots {
            slot.present = false;
            slot.running = false;
        }
        self.globals.fill(0.0);
        self.events.fill(None);
        self.event_len = 0;
        self.event_read = 0;
        self.events_used = 0;
        self.draws.clear();
        self.calls = 0;
        self.seed = 0;
        self.snapshot = Snapshot::default();
    }
    pub fn begin(
        &mut self,
        time: crate::signals::SignalTime,
        bpm: f64,
        epochs: [u64; crate::engine::MAX_SYNTHS],
    ) {
        self.context(time, bpm, epochs);
        self.calls = 0;
        self.events_used = 0;
    }
    pub fn context(
        &mut self,
        time: crate::signals::SignalTime,
        bpm: f64,
        epochs: [u64; crate::engine::MAX_SYNTHS],
    ) {
        self.time = time;
        self.bpm = bpm;
        self.epochs = epochs;
    }
    pub fn define(
        &mut self,
        id: usize,
        program: &Program,
        recurring: bool,
    ) -> Result<(), &'static str> {
        if id > MAX_CALLBACKS
            || program
                .captures
                .iter()
                .zip(self.epochs)
                .any(|(capture, epoch)| *capture && epoch == 0)
        {
            return Err("Callback requires a valid slot and live instrument captures");
        }
        let slot = &mut self.slots[id];
        slot.program.clone_from(program);
        slot.present = true;
        slot.running = true;
        slot.recurring = recurring;
        slot.epochs = self.epochs;
        slot.timing_len = 0;
        slot.rhythm = 0;
        slot.clock = crate::sequencing::SequenceClock::new(
            Default::default(),
            self.time.position,
            self.time.seconds,
            self.time.quantize,
        );
        Ok(())
    }
    pub fn schedule(&mut self, id: usize, timings: &[f64]) -> Result<(), &'static str> {
        if timings.is_empty()
            || timings.len() > crate::engine::MAX_PATTERN
            || timings
                .iter()
                .any(|value| !value.is_finite() || !(1.0 / 1024.0..=16.0).contains(value))
        {
            return Err(
                "Callback timings require one to 64 whole-note fractions within [1/1024,16]",
            );
        }
        let slot = self.slots.get_mut(id).ok_or("Callback does not exist")?;
        if !slot.present {
            self.snapshot.error = 6;
            return Ok(());
        }
        slot.timings[..timings.len()].copy_from_slice(timings);
        slot.timing_len = timings.len();
        slot.recurring = true;
        slot.running = true;
        slot.rhythm = 0;
        slot.clock = crate::sequencing::SequenceClock::new(
            Default::default(),
            self.time.position,
            self.time.seconds,
            self.time.quantize,
        );
        Ok(())
    }
    pub fn control(
        &mut self,
        id: usize,
        action: crate::sequencing::SequenceAction,
    ) -> Result<(), &'static str> {
        let slot = self.slots.get_mut(id).ok_or("Callback does not exist")?;
        if !slot.present {
            if matches!(action, crate::sequencing::SequenceAction::Start) {
                self.snapshot.error = 6;
            }
            return Ok(());
        }
        match action {
            crate::sequencing::SequenceAction::Stop => slot.running = false,
            crate::sequencing::SequenceAction::Clear => {
                slot.running = false;
                slot.present = false;
            }
            crate::sequencing::SequenceAction::Start => {
                slot.running = true;
                slot.clock.start(
                    0.0,
                    self.time.position,
                    self.time.seconds,
                    self.time.quantize,
                );
            }
        }
        Ok(())
    }
    pub fn tick(&mut self) {
        for id in 0..MAX_CALLBACKS {
            if self.slots[id].present
                && self.slots[id].running
                && self.slots[id].recurring
                && self.slots[id].clock.due(
                    self.time.position,
                    self.time.seconds,
                    self.bpm,
                    self.time.quantize,
                )
            {
                let result = self.execute(id, [0.0, 1.0, 0.0], &[]);
                if self.slots[id].running {
                    let slot = &mut self.slots[id];
                    let duration = if slot.timing_len > 0 {
                        let value = slot.timings[slot.rhythm % slot.timing_len];
                        slot.rhythm = slot.rhythm.wrapping_add(1);
                        value
                    } else {
                        result.and_then(|result| result.0).unwrap_or(1.0)
                    };
                    if !duration.is_finite() || !(1.0 / 1024.0..=16.0).contains(&duration) {
                        self.fail(id, 2);
                    } else {
                        slot.clock.next_at += duration;
                    }
                }
            }
        }
    }
    fn fail(&mut self, id: usize, error: u8) {
        self.slots[id].running = false;
        self.slots[id].present = false;
        self.snapshot.error = error;
    }
    pub fn execute(
        &mut self,
        id: usize,
        mut arguments: [f64; 3],
        pattern: &[f64],
    ) -> Option<(Option<f64>, [f64; 3])> {
        if id > MAX_CALLBACKS || !self.slots[id].present || !self.slots[id].running {
            return None;
        }
        if arguments
            .iter()
            .chain(pattern)
            .any(|value| !value.is_finite() || value.abs() > 1_000_000.0)
        {
            self.fail(id, 4);
            return None;
        }
        if self.calls == CALLS {
            self.fail(id, 1);
            return None;
        }
        self.calls += 1;
        if self.slots[id]
            .program
            .captures
            .iter()
            .enumerate()
            .any(|(capture_id, capture)| {
                *capture
                    && (self.epochs[capture_id] == 0
                        || self.slots[id].epochs[capture_id] != self.epochs[capture_id])
            })
        {
            self.fail(id, 3);
            return None;
        }
        let event_start = self.event_len;
        let draw_start = self.draws.len();
        let used_start = self.events_used;
        let mut state = self.slots[id].program.state;
        let mut globals = self.globals;
        let mut seed = self.seed;
        let mut stack = [0.0; STACK];
        let mut depth = 0usize;
        let mut pc = 0usize;
        let mut result = None;
        let mut log = None;
        let program = &self.slots[id].program;
        let mut error = None;
        for _ in 0..MAX_CODE {
            if pc >= program.len {
                break;
            }
            let op = program.code[pc];
            pc += 1;
            let mut pop = || {
                depth -= 1;
                stack[depth]
            };
            let value = match op {
                Op::Constant(value) => Some(value),
                Op::Local(id) => Some(state[usize::from(id)]),
                Op::Global(id) => Some(globals[usize::from(id)]),
                Op::Argument(id) => Some(arguments[usize::from(id)]),
                Op::Time => Some(self.time.seconds),
                Op::Position => Some(self.time.position),
                Op::PatternLength => Some(pattern.len() as f64),
                Op::StoreLocal(id) => {
                    state[usize::from(id)] = stack[depth - 1];
                    None
                }
                Op::StoreGlobal(id) => {
                    globals[usize::from(id)] = stack[depth - 1];
                    None
                }
                Op::StoreArgument(id) => {
                    arguments[usize::from(id)] = stack[depth - 1];
                    None
                }
                Op::Array(start, len) => {
                    let index = pop();
                    if index < 0.0 || index.fract() != 0.0 || index >= f64::from(len) {
                        error = Some(4);
                        break;
                    }
                    Some(state[usize::from(start) + index as usize])
                }
                Op::Pattern => {
                    let index = pop();
                    if index < 0.0 || index.fract() != 0.0 || index >= pattern.len() as f64 {
                        error = Some(4);
                        break;
                    }
                    Some(pattern[index as usize])
                }
                Op::Drop => {
                    pop();
                    None
                }
                Op::Dup => Some(stack[depth - 1]),
                Op::Negate => Some(-pop()),
                Op::Not => Some(f64::from(pop() == 0.0)),
                Op::Binary(operation) => {
                    let right = pop();
                    let left = pop();
                    Some(match operation {
                        Binary::Add => left + right,
                        Binary::Sub => left - right,
                        Binary::Mul => left * right,
                        Binary::Div => left / right,
                        Binary::Rem => left % right,
                        Binary::Greater => f64::from(left > right),
                        Binary::Less => f64::from(left < right),
                        Binary::Ge => f64::from(left >= right),
                        Binary::Le => f64::from(left <= right),
                        Binary::Equal => f64::from(left == right),
                        Binary::NotEqual => f64::from(left != right),
                        Binary::Or => {
                            if left != 0.0 {
                                left
                            } else {
                                right
                            }
                        }
                        Binary::And => {
                            if left != 0.0 {
                                right
                            } else {
                                left
                            }
                        }
                        Binary::BitOr => f64::from((left as i32) | (right as i32)),
                    })
                }
                Op::Math(operation, count) => {
                    let mut args = [0.0; 3];
                    for index in (0..usize::from(count)).rev() {
                        args[index] = pop();
                    }
                    let [first, second, third] = args;
                    Some(match operation {
                        Math::Sin => first.sin(),
                        Math::Cos => first.cos(),
                        Math::Abs => first.abs(),
                        Math::Floor => first.floor(),
                        Math::Ceil => first.ceil(),
                        Math::Round => (first + 0.5).floor(),
                        Math::Min => first.min(second),
                        Math::Max => first.max(second),
                        Math::Random => crate::random::next(&mut seed),
                        Math::SinClock | Math::CosClock | Math::SinNormal | Math::CosNormal => {
                            let phase = self.time.position / if count == 0 { 1.0 } else { first };
                            let value = if matches!(operation, Math::SinClock | Math::SinNormal) {
                                (phase * std::f64::consts::TAU).sin()
                            } else {
                                (phase * std::f64::consts::TAU).cos()
                            };
                            let value = if matches!(operation, Math::SinNormal | Math::CosNormal) {
                                (value + 1.0) * 0.5
                            } else {
                                value
                            };
                            value * if count < 2 { 1.0 } else { second }
                                + if count < 3 { 0.0 } else { third }
                        }
                    })
                }
                Op::Jump(target) => {
                    pc = usize::from(target);
                    None
                }
                Op::Unless(target) => {
                    if pop() == 0.0 {
                        pc = usize::from(target);
                    }
                    None
                }
                Op::Return => {
                    result = Some(pop());
                    break;
                }
                Op::Void | Op::End => break,
                Op::Emit(action, count) => {
                    let mut values = [0.0, 1.0, 1.0];
                    for index in (0..usize::from(count)).rev() {
                        values[index] = pop();
                    }
                    let target = pop();
                    let bounds = match action {
                        Action::Frequency => (20.0, 10000.0),
                        Action::Note | Action::Continuous => (-128.0, 128.0),
                        Action::Trigger => (0.0, 16.0),
                        Action::Pick => (0.0, 7.0),
                        Action::Rate => (-16.0, 16.0),
                        Action::Pan => (-1.0, 1.0),
                        Action::Start | Action::Gain => (0.0, 1.0),
                    };
                    if target.fract() != 0.0
                        || !(0.0..crate::engine::MAX_SYNTHS as f64).contains(&target)
                        || !program.captures[target as usize]
                        || self.event_len == EVENTS
                        || self.events_used == EVENTS
                        || !(bounds.0..=bounds.1).contains(&values[0])
                        || count >= 2 && !(0.0..=16.0).contains(&values[1])
                        || count == 3 && !(1.0 / 1024.0..=16.0).contains(&values[2])
                        || matches!(action, Action::Pick) && values[0].fract() != 0.0
                    {
                        error = Some(5);
                        break;
                    }
                    self.events[self.event_len] = Some(Event {
                        id: target as usize,
                        action,
                        values,
                        count,
                    });
                    self.event_len += 1;
                    self.events_used += 1;
                    Some(0.0)
                }
                Op::Log(count) => {
                    let mut values = [0.0; 3];
                    for index in (0..usize::from(count)).rev() {
                        values[index] = pop();
                    }
                    log = Some((values, count));
                    Some(0.0)
                }
                Op::Draw(kind, count) => {
                    let mut values = [0.0; 4];
                    for index in (0..usize::from(count)).rev() {
                        values[index] = pop();
                    }
                    let draw = crate::video::Draw {
                        kind,
                        values,
                        count,
                    };
                    if draw.validate().is_err()
                        || self.draws.len() == crate::video::MAX_RECTS
                        || self.events_used == EVENTS
                    {
                        error = Some(5);
                        break;
                    }
                    self.draws.push(draw);
                    self.events_used += 1;
                    Some(0.0)
                }
            };
            if let Some(value) = value {
                if !value.is_finite() || value.abs() > 1_000_000.0 {
                    error = Some(4);
                    break;
                }
                stack[depth] = value;
                depth += 1;
            }
        }
        if self.slots[id].recurring
            && self.slots[id].timing_len == 0
            && result.is_some_and(|value| !(1.0 / 1024.0..=16.0).contains(&value))
        {
            error = Some(2);
        }
        if self.slots[id].program.filter && arguments[1].abs() > 64.0 {
            error = Some(4);
        }
        if let Some(error) = error {
            self.events[event_start..self.event_len].fill(None);
            self.event_len = event_start;
            self.events_used = used_start;
            self.draws.truncate(draw_start);
            self.fail(id, error);
            return None;
        }
        self.slots[id].program.state = state;
        self.globals = globals;
        self.seed = seed;
        self.snapshot.calls += 1;
        if let Some((values, count)) = log {
            self.snapshot.log = values;
            self.snapshot.log_len = count;
            self.snapshot.logs += 1;
        }
        if self.slots[id].program.filter {
            self.snapshot.filter = arguments;
        }
        Some((result, arguments))
    }
    pub fn pop_event(&mut self) -> Option<Event> {
        while self.event_read < self.event_len {
            let event = self.events[self.event_read].take();
            self.event_read += 1;
            if event.is_some() {
                return event;
            }
        }
        None
    }
    pub fn take_draws(&mut self) -> impl Iterator<Item = crate::video::Draw> + '_ {
        self.draws.drain(..)
    }
    pub fn finish_events(&mut self) {
        self.event_len = 0;
        self.event_read = 0;
    }
    pub fn snapshot(&self) -> Snapshot {
        self.snapshot
    }
    pub fn take_error(&mut self) -> u8 {
        std::mem::take(&mut self.snapshot.error)
    }
    pub fn seed(&mut self, seed: u32) {
        self.seed = seed;
    }
}
