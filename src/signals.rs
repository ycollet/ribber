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

const MAX_NODES: usize = 32;

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(tag = "op", rename_all = "lowercase", deny_unknown_fields)]
pub enum RawSignal {
    Constant { value: f64 },
    Add { left: Box<Self>, right: Box<Self> },
    Sub { left: Box<Self>, right: Box<Self> },
    Mul { left: Box<Self>, right: Box<Self> },
    Div { left: Box<Self>, right: Box<Self> },
    Cycle { value: Box<Self> },
    Ramp { value: Box<Self> },
    Phasor { value: Box<Self> },
}

#[derive(Clone, Copy, Debug, Default)]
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
}

#[derive(Clone, Copy, Debug)]
pub struct Signal {
    operations: [Operation; MAX_NODES],
    len: usize,
}

impl RawSignal {
    pub fn compile_many(values: &[Self], min: f64, max: f64) -> Result<Signal, String> {
        if values.is_empty() || values.len() > 8 {
            return Err("Generated chords require one to eight values".into());
        }
        let mut signal = Signal {
            operations: [Operation::default(); MAX_NODES],
            len: 0,
        };
        for (index, value) in values.iter().enumerate() {
            let (low, high) = value.append(&mut signal, 0)?;
            if low < min || high > max {
                return Err("Generated chord degrees exceed their native range".into());
            }
            if signal.len == MAX_NODES {
                return Err(
                    "Generated chords allow at most 32 signal nodes including outputs".into(),
                );
            }
            signal.operations[signal.len] = Operation::Output(index);
            signal.len += 1;
        }
        Ok(signal)
    }
    pub fn compile(&self, min: f64, max: f64) -> Result<Signal, String> {
        let mut signal = Signal {
            operations: [Operation::default(); MAX_NODES],
            len: 0,
        };
        let (low, high) = self.append(&mut signal, 0)?;
        if low < min || high > max {
            return Err(format!(
                "Signal range [{low}, {high}] exceeds [{min}, {max}]"
            ));
        }
        Ok(signal)
    }

    fn append(&self, signal: &mut Signal, depth: usize) -> Result<(f64, f64), String> {
        if depth > 16 || signal.len == MAX_NODES {
            return Err("Signals allow at most 32 nodes and 16 nesting levels".into());
        }
        let (operation, bounds) = match self {
            Self::Constant { value } => {
                if !value.is_finite() || value.abs() > 1_000_000.0 {
                    return Err("Signal constants must be finite and within +/-1000000".into());
                }
                (Operation::Constant(*value), (*value, *value))
            }
            Self::Cycle { value } => {
                let bounds = value.append(signal, depth + 1)?;
                if bounds.0 < 0.0 || bounds.1 > 100.0 {
                    return Err("cycle frequency must remain between 0 and 100 Hz".into());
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
            | Self::Div { left, right } => {
                let a = left.append(signal, depth + 1)?;
                let b = right.append(signal, depth + 1)?;
                match self {
                    Self::Add { .. } => (Operation::Add, (a.0 + b.0, a.1 + b.1)),
                    Self::Sub { .. } => (Operation::Sub, (a.0 - b.1, a.1 - b.0)),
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
        if !bounds.0.is_finite() || !bounds.1.is_finite() || signal.len == MAX_NODES {
            return Err("Signal is too large or has non-finite bounds".into());
        }
        signal.operations[signal.len] = operation;
        signal.len += 1;
        Ok(bounds)
    }
}

#[derive(Clone, Copy, Debug)]
pub struct SignalState {
    phases: [f64; MAX_NODES],
    seconds: f64,
}

impl SignalState {
    pub fn new(seconds: f64) -> Self {
        Self {
            phases: [0.0; MAX_NODES],
            seconds,
        }
    }

    pub fn value(&mut self, signal: Signal, seconds: f64) -> f64 {
        self.values(signal, seconds)[0]
    }
    pub fn values(&mut self, signal: Signal, seconds: f64) -> [f64; 8] {
        let dt = (seconds - self.seconds).max(0.0);
        self.seconds = seconds;
        let mut stack = [0.0; MAX_NODES];
        let mut count = 0;
        let mut outputs = [0.0; 8];
        let mut multiple = false;
        for (index, operation) in signal.operations[..signal.len].iter().enumerate() {
            match *operation {
                Operation::Output(index) => {
                    outputs[index] = stack[count - 1];
                    count -= 1;
                    multiple = true;
                }
                Operation::Constant(value) => {
                    stack[count] = value;
                    count += 1;
                }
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
                        _ => unreachable!(),
                    };
                }
            }
        }
        if !multiple {
            outputs[0] = stack[0];
        }
        outputs
    }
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
    fn ramps_and_frequency_conversion_match_pinned_upstream_time_traces() {
        use crate::scripting::{RawControl, ScriptCommand};
        for bpm in [60.0, 120.0] {
            let mut runtime = Runtime::new().unwrap();
            let (commands, _) = runtime
                .evaluate_raw(&format!(
                    "Clock.bpm={bpm};var s=Synth();s.pan=gen((1-beats(2*2))*16);\
                 s.pan=gen(phasor(btof(4)));s.pan=gen(cycle(btof(4)));"
                ))
                .unwrap();
            let signals: Vec<_> = commands
                .into_iter()
                .filter_map(|command| {
                    if let ScriptCommand::Param {
                        control: RawControl::Signal { expression },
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
            } = commands.into_iter().next().unwrap()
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
