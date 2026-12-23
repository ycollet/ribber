use std::cmp::Ordering;

pub const MAX_EVENTS: usize = 64;
const MAX_QUERY_WORK: usize = 4096;
const NONE: u8 = u8::MAX;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fraction {
    pub numerator: i64,
    pub denominator: u32,
}

impl Default for Fraction {
    fn default() -> Self {
        Self::new(0, 1)
    }
}

fn gcd(mut a: u64, mut b: u64) -> u64 {
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a
}

impl Fraction {
    fn new(numerator: i64, denominator: u32) -> Self {
        let divisor = gcd(numerator.unsigned_abs(), u64::from(denominator)).max(1);
        Self {
            numerator: numerator / divisor as i64,
            denominator: denominator / divisor as u32,
        }
    }
    fn add(self, other: Self) -> Self {
        let divisor = gcd(u64::from(self.denominator), u64::from(other.denominator)) as u32;
        Self::new(
            self.numerator * i64::from(other.denominator / divisor)
                + other.numerator * i64::from(self.denominator / divisor),
            self.denominator / divisor * other.denominator,
        )
    }
    fn scale(self, multiply: u32, divide: u32) -> Self {
        let cancel = gcd(self.numerator.unsigned_abs(), u64::from(divide)) as u32;
        let reduce = gcd(u64::from(multiply), u64::from(self.denominator)) as u32;
        Self::new(
            self.numerator / i64::from(cancel) * i64::from(multiply / reduce),
            self.denominator / reduce * (divide / cancel),
        )
    }
    pub fn value(self) -> f64 {
        self.numerator as f64 / f64::from(self.denominator)
    }
    fn compare(self, other: Self) -> Ordering {
        (self.numerator * i64::from(other.denominator))
            .cmp(&(other.numerator * i64::from(self.denominator)))
    }
}

#[derive(Clone, Copy, Debug)]
enum Op {
    Note(Option<f64>),
    Group,
    Alternate,
    Parallel,
    Choice,
    Fast(u8),
    Slow(u8),
    Euclidean(u8, u8, i8),
    Degrade(f64),
}

#[derive(Clone, Copy, Debug)]
struct Node {
    op: Op,
    child: u8,
    next: u8,
}

#[derive(Clone, Copy, Debug)]
pub struct Program {
    nodes: [Node; MAX_EVENTS],
    pub period: u8,
    pub cycle_duration: f64,
    seed: u32,
    pub musical_time: bool,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Event {
    pub at: Fraction,
    pub end: Fraction,
    pub value: Option<f64>,
}

struct Query<'a> {
    cycle: u64,
    events: &'a mut [Event; MAX_EVENTS],
    count: usize,
}

struct Tree {
    op: Op,
    children: Vec<Tree>,
}
struct Parser {
    tokens: Vec<(String, usize, usize)>,
    cursor: usize,
    bounds: (f64, f64),
    integer: bool,
    drum: Option<(usize, usize)>,
}

impl Parser {
    fn peek(&self) -> Option<&str> {
        self.tokens.get(self.cursor).map(|token| token.0.as_str())
    }
    fn take(&mut self) -> Result<String, String> {
        let token = self
            .tokens
            .get(self.cursor)
            .ok_or("Incomplete Tidal pattern")?
            .0
            .clone();
        self.cursor += 1;
        Ok(token)
    }
    fn count(&mut self) -> Result<u8, String> {
        let count = self
            .take()?
            .parse::<u8>()
            .map_err(|_| "Tidal counts must be integers")?;
        if !(1..=64).contains(&count) {
            return Err("Tidal counts must be from 1 to 64".into());
        }
        Ok(count)
    }
    fn list(&mut self, closing: Option<&str>, depth: usize) -> Result<Tree, String> {
        if depth > 16 {
            return Err("Tidal patterns may nest at most 16 levels".into());
        }
        let mut nodes = Vec::new();
        let mut branches = Vec::new();
        let mut separator: Option<String> = None;
        while let Some(token) = self.peek() {
            if Some(token) == closing {
                self.cursor += 1;
                break;
            }
            if ["]", ">", ")"].contains(&token) {
                return Err("Mismatched Tidal group".into());
            }
            if token == "," || token == "|" {
                if nodes.is_empty() || closing == Some(">") || token == "," && self.drum.is_none() {
                    return Err(
                        "Tidal branches require nonempty groups; parallel values require drums"
                            .into(),
                    );
                }
                if separator
                    .as_deref()
                    .is_some_and(|previous| previous != token)
                {
                    return Err("Nest mixed Tidal branch operators in separate groups".into());
                }
                separator = Some(self.take()?);
                branches.push(Tree {
                    op: Op::Group,
                    children: std::mem::take(&mut nodes),
                });
                continue;
            }
            let token = self.take()?;
            let mut node = match token.as_str() {
                "[" => self.list(Some("]"), depth + 1)?,
                "<" => self.list(Some(">"), depth + 1)?,
                "~" => Tree {
                    op: Op::Note(None),
                    children: vec![],
                },
                "*" | "/" | "?" | "(" => {
                    return Err("Tidal operators must follow a value or group".into());
                }
                value => {
                    let value = if let Some((drum, count)) = self.drum {
                        let index = match value {
                            "kd" => 0,
                            "sd" | "sn" => 1,
                            "ch" | "hh" => 2,
                            "oh" => 3,
                            "cp" => 4,
                            "cb" => 5,
                            _ => return Err(format!("Unsupported drum token: {value}")),
                        };
                        if index >= count {
                            return Err(format!("Drum token is unavailable in this kit: {value}"));
                        }
                        (index == drum).then_some(0.0)
                    } else {
                        let number = value
                            .parse::<f64>()
                            .map_err(|_| format!("Unsupported Tidal token: {value}"))?;
                        let (min, max) = self.bounds;
                        if !number.is_finite() || !(min..=max).contains(&number) {
                            return Err(format!("Tidal value {number} exceeds [{min}, {max}]"));
                        }
                        if self.integer && number.fract() != 0.0 {
                            return Err("Tidal notes require integer scale degrees".into());
                        }
                        Some(number)
                    };
                    Tree {
                        op: Op::Note(value),
                        children: vec![],
                    }
                }
            };
            while let Some(operator) = self
                .peek()
                .filter(|token| ["*", "/", "?", "("].contains(token))
            {
                let operator = operator.to_owned();
                self.cursor += 1;
                let op = match operator.as_str() {
                    "*" => Op::Fast(self.count()?),
                    "/" => Op::Slow(self.count()?),
                    "?" => {
                        let chance = if self
                            .peek()
                            .is_some_and(|value| value.parse::<f64>().is_ok())
                            && self.tokens[self.cursor].1 == self.tokens[self.cursor - 1].2
                        {
                            self.take()?.parse::<f64>().unwrap()
                        } else {
                            0.5
                        };
                        if !chance.is_finite() || !(0.0..=1.0).contains(&chance) {
                            return Err("Tidal probability must be from zero to one".into());
                        }
                        Op::Degrade(chance)
                    }
                    _ => {
                        let pulses = self
                            .take()?
                            .parse::<u8>()
                            .map_err(|_| "Euclidean pulses must be integers")?;
                        if self.take()? != "," {
                            return Err("Euclidean rhythms require pulses and steps".into());
                        }
                        let steps = self.count()?;
                        if pulses > steps {
                            return Err("Euclidean pulses must not exceed steps".into());
                        }
                        let rotation = if self.peek() == Some(",") {
                            self.cursor += 1;
                            self.take()?.parse::<i8>().map_err(
                                |_| "Euclidean rotation must be an integer from -64 to 64",
                            )?
                        } else {
                            0
                        };
                        if rotation.unsigned_abs() > 64 || self.take()? != ")" {
                            return Err("Invalid Euclidean rotation or closing parenthesis".into());
                        }
                        Op::Euclidean(pulses, steps, rotation)
                    }
                };
                node = Tree {
                    op,
                    children: vec![node],
                };
                if depth + wrapper_depth(&node) > 16 {
                    return Err("Tidal patterns may nest at most 16 levels".into());
                }
            }
            nodes.push(node);
            if nodes.len() > MAX_EVENTS {
                return Err("Tidal pattern contains too many nodes".into());
            }
        }
        if nodes.is_empty() {
            return Err("Empty Tidal group".into());
        }
        if closing.is_some()
            && self
                .tokens
                .get(self.cursor.wrapping_sub(1))
                .map(|token| token.0.as_str())
                != closing
        {
            return Err("Unclosed Tidal group".into());
        }
        if let Some(separator) = separator {
            branches.push(Tree {
                op: Op::Group,
                children: nodes,
            });
            Ok(Tree {
                op: if separator == "," {
                    Op::Parallel
                } else {
                    Op::Choice
                },
                children: branches,
            })
        } else {
            Ok(Tree {
                op: if closing == Some(">") {
                    Op::Alternate
                } else {
                    Op::Group
                },
                children: nodes,
            })
        }
    }
}

fn wrapper_depth(tree: &Tree) -> usize {
    1 + tree.children.iter().map(wrapper_depth).max().unwrap_or(0)
}

struct Limits {
    events: usize,
    period: u64,
    work: usize,
    grid: u64,
}

fn limits(tree: &Tree, width: f64, resolution: u64) -> Result<Limits, String> {
    if width < 1.0 / 1024.0 {
        return Err("Tidal event spacing must be at least 1/1024 whole notes".into());
    }
    let count = tree.children.len().max(1);
    let subdivisions = match tree.op {
        Op::Group => count as u64,
        Op::Fast(speed) => u64::from(speed),
        Op::Euclidean(_, steps, _) => u64::from(steps),
        _ => 1,
    };
    let resolution = resolution * subdivisions;
    if resolution > 65536 {
        return Err("Tidal rhythmic resolution exceeds 65536 subdivisions per cycle".into());
    }
    let child_width = match tree.op {
        Op::Group => width / count as f64,
        Op::Fast(speed) => width / f64::from(speed),
        Op::Slow(speed) => width * f64::from(speed),
        Op::Euclidean(_, steps, _) => width / f64::from(steps),
        _ => width,
    };
    let children = tree
        .children
        .iter()
        .map(|child| limits(child, child_width, resolution))
        .collect::<Result<Vec<_>, _>>()?;
    let mut period = 1u64;
    let mut grid = resolution;
    for child in &children {
        period = period / gcd(period, child.period) * child.period;
        grid = grid / gcd(grid, child.grid) * child.grid;
        if grid > 65536 {
            return Err("Tidal rhythmic resolution exceeds 65536 subdivisions per cycle".into());
        }
    }
    let events = match tree.op {
        Op::Note(_) => 1,
        Op::Alternate | Op::Choice => children.iter().map(|child| child.events).max().unwrap_or(1),
        Op::Fast(speed) => children[0].events * usize::from(speed),
        Op::Euclidean(pulses, _, _) => children[0].events * usize::from(pulses),
        _ => children.iter().map(|child| child.events).sum(),
    };
    period = match tree.op {
        Op::Alternate => period * count as u64,
        Op::Fast(speed) => period / gcd(period, u64::from(speed)),
        Op::Slow(speed) => period * u64::from(speed),
        _ => period,
    };
    if events > MAX_EVENTS || period > 16 {
        return Err(
            "Tidal patterns allow at most 64 events per cycle and a 16-cycle period".into(),
        );
    }
    let work = 1
        + tree.children.len()
        + match tree.op {
            Op::Note(_) => 0,
            Op::Choice | Op::Alternate => {
                children.iter().map(|child| child.work).max().unwrap_or(0)
            }
            Op::Fast(speed) => usize::from(speed) * (children[0].work + 1),
            Op::Euclidean(pulses, steps, _) => {
                usize::from(steps) + usize::from(pulses) * children[0].work
            }
            Op::Degrade(_) => children[0].work + children[0].events,
            Op::Slow(_) => children[0].work,
            Op::Group | Op::Parallel => {
                tree.children.len() + children.iter().map(|child| child.work).sum::<usize>()
            }
        };
    if work > MAX_QUERY_WORK {
        return Err("Tidal query budget exceeds 4096 node and slot visits".into());
    }
    Ok(Limits {
        events,
        period,
        work,
        grid,
    })
}

impl Program {
    pub(crate) fn map_values(
        &mut self,
        scale: f64,
        bias: f64,
        bounds: (f64, f64),
    ) -> Result<(), String> {
        for node in &mut self.nodes {
            if let Op::Note(Some(value)) = &mut node.op {
                let mapped = *value * scale + bias;
                if !mapped.is_finite() || !(bounds.0..=bounds.1).contains(&mapped) {
                    return Err(format!(
                        "Mapped Tidal value {mapped} exceeds [{}, {}]",
                        bounds.0, bounds.1
                    ));
                }
                *value = mapped;
            }
        }
        Ok(())
    }
    pub fn compile(
        source: &str,
        cycle_duration: f64,
        bounds: (f64, f64),
        integer: bool,
        drum: Option<(usize, usize)>,
        seed: u32,
        musical_time: bool,
    ) -> Result<Self, String> {
        if source.len() > 2048
            || !cycle_duration.is_finite()
            || !(1.0 / 64.0..=16.0).contains(&cycle_duration)
        {
            return Err(
                "Tidal patterns require at most 2048 bytes and a cycle duration from 1/64 to 16"
                    .into(),
            );
        }
        if let Some((drum, count)) = drum
            && (!matches!(count, 4 | 6) || drum >= count)
        {
            return Err("Drum track is outside its kit".into());
        }
        let mut tokens = Vec::new();
        let mut token = String::new();
        let mut begin = 0;
        for (offset, ch) in source
            .char_indices()
            .chain(std::iter::once((source.len(), ' ')))
        {
            if ch.is_whitespace() || "[]<>*/,|?()".contains(ch) {
                if !token.is_empty() {
                    tokens.push((std::mem::take(&mut token), begin, offset));
                }
                if !ch.is_whitespace() {
                    tokens.push((ch.to_string(), offset, offset + ch.len_utf8()));
                }
            } else {
                if token.is_empty() {
                    begin = offset;
                }
                token.push(ch);
            }
        }
        let mut parser = Parser {
            tokens,
            cursor: 0,
            bounds,
            integer,
            drum,
        };
        let tree = parser.list(None, 0)?;
        if wrapper_depth(&tree) > 17 {
            return Err("Tidal patterns may nest at most 16 levels".into());
        }
        let limits = limits(&tree, cycle_duration, 1)?;
        if cycle_duration / (limits.grid as f64) < 1.0 / 1024.0 {
            return Err(
                "Tidal combined onset grid spacing must be at least 1/1024 whole notes".into(),
            );
        }
        let mut program = Self {
            nodes: [Node {
                op: Op::Note(None),
                child: NONE,
                next: NONE,
            }; MAX_EVENTS],
            period: limits.period as u8,
            cycle_duration,
            seed,
            musical_time,
        };
        fn lower(
            tree: Tree,
            nodes: &mut [Node; MAX_EVENTS],
            count: &mut usize,
        ) -> Result<u8, String> {
            if *count == MAX_EVENTS {
                return Err("Tidal patterns allow at most 64 compiled nodes".into());
            }
            let index = *count as u8;
            *count += 1;
            nodes[index as usize].op = tree.op;
            let mut previous = None;
            for child in tree.children {
                let child = lower(child, nodes, count)?;
                if let Some(previous) = previous {
                    nodes[previous as usize].next = child;
                } else {
                    nodes[index as usize].child = child;
                }
                previous = Some(child);
            }
            Ok(index)
        }
        lower(tree, &mut program.nodes, &mut 0)?;
        Ok(program)
    }

    fn random(&self, node: u8, phase: u64) -> f64 {
        let mut seed = self.seed
            ^ (phase as u32).wrapping_mul(0x9e3779b9)
            ^ ((phase >> 32) as u32)
            ^ u32::from(node).wrapping_mul(0x85ebca6b);
        crate::random::next(&mut seed)
    }

    fn emit(&self, index: u8, phase: u64, start: Fraction, width: Fraction, query: &mut Query<'_>) {
        let node = self.nodes[index as usize];
        let mut children = [NONE; MAX_EVENTS];
        let mut length = 0;
        let mut child = node.child;
        while child != NONE {
            children[length] = child;
            length += 1;
            child = self.nodes[child as usize].next;
        }
        match node.op {
            Op::Note(value) => {
                if start.numerator >= 0 && start.compare(Fraction::new(1, 1)) == Ordering::Less {
                    query.events[query.count] = Event {
                        at: start,
                        end: start.add(width),
                        value,
                    };
                    query.count += 1;
                }
            }
            Op::Group => {
                let part = width.scale(1, length as u32);
                for (position, child) in children[..length].iter().enumerate() {
                    self.emit(
                        *child,
                        phase,
                        start.add(part.scale(position as u32, 1)),
                        part,
                        query,
                    );
                }
            }
            Op::Parallel => {
                for child in &children[..length] {
                    self.emit(*child, phase, start, width, query);
                }
            }
            Op::Alternate => self.emit(
                children[(phase % length as u64) as usize],
                phase / length as u64,
                start,
                width,
                query,
            ),
            Op::Choice => self.emit(
                children[(self.random(index, phase) * length as f64) as usize],
                phase,
                start,
                width,
                query,
            ),
            Op::Fast(speed) => {
                let part = width.scale(1, u32::from(speed));
                for position in 0..speed {
                    self.emit(
                        children[0],
                        phase
                            .wrapping_mul(u64::from(speed))
                            .wrapping_add(u64::from(position)),
                        start.add(part.scale(u32::from(position), 1)),
                        part,
                        query,
                    );
                }
            }
            Op::Slow(speed) => {
                let offset = width.scale((phase % u64::from(speed)) as u32, 1);
                let shifted = start.add(Fraction::new(-offset.numerator, offset.denominator));
                self.emit(
                    children[0],
                    phase / u64::from(speed),
                    shifted,
                    width.scale(u32::from(speed), 1),
                    query,
                );
            }
            Op::Euclidean(pulses, steps, rotation) => {
                let part = width.scale(1, u32::from(steps));
                for position in 0..steps {
                    let slot = (i32::from(position) - i32::from(rotation))
                        .rem_euclid(i32::from(steps)) as u32;
                    if slot * u32::from(pulses) % u32::from(steps) < u32::from(pulses) {
                        self.emit(
                            children[0],
                            phase
                                .wrapping_mul(u64::from(steps))
                                .wrapping_add(u64::from(position)),
                            start.add(part.scale(u32::from(position), 1)),
                            part,
                            query,
                        );
                    }
                }
            }
            Op::Degrade(chance) => {
                let first = query.count;
                self.emit(children[0], phase, start, width, query);
                let end = query.count;
                query.count = first;
                for position in first..end {
                    let event = query.events[position];
                    let salt = (event.at.numerator as u64).wrapping_mul(0x9e3779b9)
                        ^ u64::from(event.at.denominator);
                    if self.random(index, query.cycle ^ salt) >= chance {
                        query.events[query.count] = event;
                        query.count += 1;
                    }
                }
            }
        }
    }

    pub fn query(&self, cycle: u64, events: &mut [Event; MAX_EVENTS]) -> usize {
        let mut query = Query {
            cycle,
            events,
            count: 0,
        };
        self.emit(
            0,
            cycle,
            Fraction::new(0, 1),
            Fraction::new(1, 1),
            &mut query,
        );
        let count = query.count;
        events[..count].sort_unstable_by(|a, b| {
            a.at.compare(b.at)
                .then(a.value.is_some().cmp(&b.value.is_some()))
        });
        let mut merged = 0;
        for index in 0..count {
            let event = events[index];
            if merged > 0 && events[merged - 1].at == event.at {
                if event.value.is_some() {
                    if events[merged - 1].value.is_none()
                        || event.end.compare(events[merged - 1].end) == Ordering::Greater
                    {
                        events[merged - 1].end = event.end;
                    }
                    events[merged - 1].value = event.value;
                }
            } else {
                events[merged] = event;
                merged += 1;
            }
        }
        merged
    }

    fn next(&self, cycle: u64, offset: Fraction) -> (Step, Fraction) {
        let mut events = [Event::default(); MAX_EVENTS];
        let count = self.query(cycle, &mut events);
        let current = events[..count]
            .iter()
            .position(|event| event.at.compare(offset) != Ordering::Less);
        if let Some(index) = current {
            let event = events[index];
            if event.at.compare(offset) == Ordering::Greater {
                return (
                    Step {
                        value: None,
                        duration: event.at.value() - offset.value(),
                        span: 0.0,
                    },
                    event.at,
                );
            }
            let end = events
                .get(index + 1)
                .filter(|_| index + 1 < count)
                .map_or(Fraction::new(1, 1), |event| event.at);
            (
                Step {
                    value: event.value,
                    duration: end.value() - offset.value(),
                    span: event.end.value() - event.at.value(),
                },
                end,
            )
        } else {
            (
                Step {
                    value: None,
                    duration: 1.0 - offset.value(),
                    span: 0.0,
                },
                Fraction::new(1, 1),
            )
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Step {
    pub value: Option<f64>,
    pub duration: f64,
    pub span: f64,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Cursor {
    cycle: u64,
    offset: Fraction,
}

impl Cursor {
    pub fn next(&mut self, program: &Program) -> Step {
        let (mut step, next) = program.next(self.cycle, self.offset);
        self.offset = next;
        if self.offset.compare(Fraction::new(1, 1)) != Ordering::Less {
            self.offset = Fraction::default();
            self.cycle = self.cycle.wrapping_add(1);
        }
        step.duration *= program.cycle_duration;
        step.span *= program.cycle_duration;
        step
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn program(source: &str) -> Program {
        Program::compile(source, 1.0, (-128.0, 128.0), false, None, 7, false).unwrap()
    }

    fn trace(program: &Program, cycle: u64) -> Vec<(i64, u32, f64)> {
        let mut events = [Event::default(); MAX_EVENTS];
        let count = program.query(cycle, &mut events);
        events[..count]
            .iter()
            .filter_map(|event| {
                event
                    .value
                    .map(|value| (event.at.numerator, event.at.denominator, value))
            })
            .collect()
    }

    #[test]
    fn pinned_arcs_preserve_fast_alternation_euclidean_rotation_and_slowing() {
        let pattern = program("0 [2 4] ~ <7 9>*2");
        let expected = vec![
            (0, 1, 0.0),
            (1, 4, 2.0),
            (3, 8, 4.0),
            (3, 4, 7.0),
            (7, 8, 9.0),
        ];
        assert_eq!(trace(&pattern, 0), expected);
        assert_eq!(trace(&pattern, 1), expected);
        assert_eq!(
            trace(&program("0 [1 2]*2 <4 3>*2 5"), 0),
            [
                (0, 1, 0.0),
                (1, 4, 1.0),
                (5, 16, 2.0),
                (3, 8, 1.0),
                (7, 16, 2.0),
                (1, 2, 4.0),
                (5, 8, 3.0),
                (3, 4, 5.0)
            ]
        );
        assert_eq!(
            trace(&program("0(3,8)"), 0),
            [(0, 1, 0.0), (3, 8, 0.0), (3, 4, 0.0)]
        );
        assert_eq!(
            trace(&program("0(5,9)"), 0),
            [
                (0, 1, 0.0),
                (2, 9, 0.0),
                (4, 9, 0.0),
                (2, 3, 0.0),
                (8, 9, 0.0)
            ]
        );
        assert_eq!(
            trace(&program("0(3,8,1)"), 0),
            [(1, 8, 0.0), (1, 2, 0.0), (7, 8, 0.0)]
        );
        let slow = program("[0 1]/2");
        assert_eq!(trace(&slow, 0), [(0, 1, 0.0)]);
        assert_eq!(trace(&slow, 1), [(0, 1, 1.0)]);
        assert_eq!(trace(&slow, 2), trace(&slow, 0));
        let mut cursor = Cursor::default();
        let slow = program("0/2");
        assert_eq!(cursor.next(&slow).span, 2.0);
        assert!(cursor.next(&slow).value.is_none());
        assert_eq!(cursor.next(&slow).value, Some(0.0));
    }

    #[test]
    fn large_repetition_and_nested_cycles_stay_bounded_per_query() {
        let pattern = Program::compile(
            "<kd*16 kd*24> sd [kd*2 sd] <oh ch*3 ch*12>",
            1.0,
            (-28.0, 28.0),
            true,
            Some((0, 4)),
            0,
            false,
        )
        .unwrap();
        assert_eq!(pattern.period, 6);
        let mut events = [Event::default(); MAX_EVENTS];
        for cycle in 0..60 {
            let count = pattern.query(cycle, &mut events);
            assert!(count <= MAX_EVENTS);
            assert!(
                events[..count]
                    .windows(2)
                    .all(|pair| pair[0].at.compare(pair[1].at) == Ordering::Less)
            );
            assert!(events[..count].iter().all(|event| event.at.denominator > 0));
        }
        assert_eq!(trace(&program("<<0 1> 2>"), 0), [(0, 1, 0.0)]);
        assert_eq!(trace(&program("<<0 1> 2>"), 2), [(0, 1, 1.0)]);
    }

    #[test]
    fn stochastic_branches_share_track_choices_and_probability_is_event_local() {
        let compile = |drum| {
            Program::compile(
                "[kd | sd]*8",
                1.0,
                (-28.0, 28.0),
                true,
                Some((drum, 4)),
                19,
                false,
            )
            .unwrap()
        };
        let kick = compile(0);
        let snare = compile(1);
        let mut a = [Event::default(); MAX_EVENTS];
        let mut b = a;
        for cycle in 0..12 {
            assert_eq!(kick.query(cycle, &mut a), 8);
            assert_eq!(snare.query(cycle, &mut b), 8);
            for index in 0..8 {
                assert_eq!(a[index].at, b[index].at);
                assert_ne!(a[index].value.is_some(), b[index].value.is_some());
            }
        }
        assert_eq!(trace(&program("[0 1]?0"), 0).len(), 2);
        assert!(trace(&program("[0 1]?1"), 0).is_empty());
        let probability = program("[0 1 2 3]?0.5");
        assert!((0..32).any(|cycle| {
            let count = trace(&probability, cycle).len();
            count > 0 && count < 4
        }));
        assert!(trace(&program("0? 2"), 0).contains(&(1, 2, 2.0)));
        let duplicates = program("0/2?0.5*2");
        for cycle in 0..32 {
            let mut query = Query {
                cycle,
                events: &mut a,
                count: 0,
            };
            duplicates.emit(
                0,
                cycle,
                Fraction::new(0, 1),
                Fraction::new(1, 1),
                &mut query,
            );
            assert!(
                matches!(query.count, 0 | 2),
                "Repeated queries must not reroll the same onset"
            );
        }
    }

    #[test]
    fn bounds_reject_overloads_and_unsafe_rational_intermediates() {
        assert!(
            Program::compile(
                "kd(1,64,1), kd(1,63,1)",
                1.0,
                (-1.0, 1.0),
                true,
                Some((0, 4)),
                0,
                false
            )
            .unwrap_err()
            .contains("onset grid")
        );
        assert!(
            Program::compile(
                "kd(1,32,31)(1,32), kd(1,31,29)(1,31)",
                1.0,
                (-1.0, 1.0),
                true,
                Some((0, 4)),
                0,
                false
            )
            .is_err()
        );
        assert!(
            Program::compile("0(0,64)/16*64", 1.0, (-1.0, 1.0), false, None, 0, false)
                .unwrap_err()
                .contains("query budget")
        );
        for source in [
            "0*64*64",
            "0/64",
            "0?1.1",
            "0(9,8)",
            "0(3,8,65)",
            "[0 | ]",
            "[0,1]",
            "0*64*64/16",
        ] {
            assert!(
                Program::compile(source, 1.0, (-128.0, 128.0), false, None, 0, false).is_err(),
                "{source}"
            );
        }
        assert!(Program::compile("0*64", 1.0 / 64.0, (-1.0, 1.0), false, None, 0, false).is_err());
        assert!(
            Program::compile(".45 .95 .325 1.5", 1.0, (0.0, 1.0), false, None, 0, false)
                .unwrap_err()
                .contains("1.5")
        );
        let mut cursor = Cursor::default();
        let pattern = program("0*64");
        for _ in 0..1024 {
            assert_eq!(cursor.next(&pattern).duration, 1.0 / 64.0);
        }
    }
}
