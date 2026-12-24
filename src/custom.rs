use std::collections::BTreeMap;

use boa_ast::{
    StatementListItem,
    declaration::{Binding, Declaration},
    expression::{Expression, literal::LiteralKind},
    function::FunctionBody,
    scope::Scope,
    statement::Statement,
};
use boa_interner::{Interner, ToInternedString};
use boa_parser::{Parser, Source};
use serde::Serialize;

use crate::signals::RawSignal;

pub const MAX_INPUTS: usize = 8;

#[derive(Serialize)]
pub struct Definition {
    pub graph: RawSignal,
    pub inputs: Vec<String>,
}

#[derive(Clone)]
enum Value {
    Namespace,
    Graph(RawSignal),
}

struct Compiler<'a> {
    interner: &'a Interner,
    properties: &'a BTreeMap<String, f64>,
    inputs: Vec<String>,
    bindings: BTreeMap<String, Value>,
    operations: usize,
}

impl Compiler<'_> {
    fn expression(&mut self, expression: &Expression, depth: usize) -> Result<Value, String> {
        self.operations += 1;
        if depth > 16 || self.operations > 128 {
            return Err("Make constructors allow 128 expressions and 16 nesting levels".into());
        }
        match expression {
            Expression::Parenthesized(value) => self.expression(value.expression(), depth + 1),
            Expression::Literal(value) => {
                let number = match value.kind() {
                    LiteralKind::Int(value) => f64::from(*value),
                    LiteralKind::Num(value) => *value,
                    _ => return Err("Make graph constants must be numbers".into()),
                };
                Ok(Value::Graph(RawSignal::Constant { value: number }))
            }
            Expression::Unary(value) if value.op().to_string() == "-" => {
                let RawSignal::Constant { value } = self.graph(value.target(), depth + 1)? else {
                    return Err("Make unary minus requires a numeric constant".into());
                };
                Ok(Value::Graph(RawSignal::Constant { value: -value }))
            }
            Expression::Identifier(value) => self
                .bindings
                .get(&value.to_interned_string(self.interner))
                .cloned()
                .ok_or_else(|| "Make constructors cannot capture external variables".into()),
            Expression::PropertyAccess(_)
                if expression.to_interned_string(self.interner) == "Gibberish.genish" =>
            {
                Ok(Value::Namespace)
            }
            Expression::Call(call) => {
                let name = call.function().to_interned_string(self.interner);
                let (receiver, method) = name
                    .rsplit_once('.')
                    .ok_or("Make supports only genish cycle, add, mul, and in calls")?;
                if receiver != "Gibberish.genish"
                    && !matches!(self.bindings.get(receiver), Some(Value::Namespace))
                {
                    return Err("Make calls must use Gibberish.genish or its local alias".into());
                }
                let args = call.args();
                let graph = match (method, args) {
                    ("in", [Expression::Literal(value)]) => {
                        let symbol = value
                            .as_string()
                            .ok_or("Make inputs require a literal property name")?;
                        let name = self.interner.resolve_expect(symbol).to_string();
                        let value = *self.properties.get(&name).ok_or_else(|| {
                            format!("Make input {name:?} has no property default")
                        })?;
                        let index = match self.inputs.iter().position(|input| *input == name) {
                            Some(index) => index,
                            None => {
                                self.inputs.push(name);
                                self.inputs.len() - 1
                            }
                        };
                        RawSignal::Input {
                            index: index as u8,
                            value,
                            min: value,
                            max: value,
                        }
                    }
                    ("cycle", [value]) => RawSignal::AudioCycle {
                        value: Box::new(self.graph(value, depth + 1)?),
                    },
                    ("add" | "mul", [left, right]) => {
                        let left = Box::new(self.graph(left, depth + 1)?);
                        let right = Box::new(self.graph(right, depth + 1)?);
                        if method == "add" {
                            RawSignal::Add { left, right }
                        } else {
                            RawSignal::Mul { left, right }
                        }
                    }
                    _ => {
                        return Err(
                            "Make supports in(name), cycle(value), add(a,b), and mul(a,b)".into(),
                        );
                    }
                };
                Ok(Value::Graph(graph))
            }
            _ => Err(
                "Unsupported Make graph construction; use constant bindings and genish operations"
                    .into(),
            ),
        }
    }

    fn graph(&mut self, expression: &Expression, depth: usize) -> Result<RawSignal, String> {
        let Value::Graph(graph) = self.expression(expression, depth)? else {
            return Err("Make constructors must return a graph, not a namespace".into());
        };
        // Expanding reused bindings must not bypass the native graph budget.
        graph.compile(-1_000_000.0, 1_000_000.0)?;
        Ok(graph)
    }

    fn body(&mut self, body: &FunctionBody) -> Result<RawSignal, String> {
        if body.statements().len() > 32 {
            return Err("Make constructors allow at most 32 statements".into());
        }
        for (index, item) in body.statements().iter().enumerate() {
            match item {
                StatementListItem::Declaration(declaration) => {
                    let Declaration::Lexical(declaration) = declaration.as_ref() else {
                        return Err("Make constructors support only constant declarations".into());
                    };
                    if !declaration.is_const() {
                        return Err("Make constructors require const bindings".into());
                    }
                    for variable in declaration.variable_list().as_ref() {
                        let Binding::Identifier(name) = variable.binding() else {
                            return Err("Make constructors do not support destructuring".into());
                        };
                        let name = name.to_interned_string(self.interner);
                        if self.bindings.len() == 32 || self.bindings.contains_key(&name) {
                            return Err(
                                "Make constructors allow 32 unique constant bindings".into()
                            );
                        }
                        let value = self.expression(
                            variable
                                .init()
                                .ok_or("Make bindings require an initializer")?,
                            0,
                        )?;
                        if let Value::Graph(graph) = &value {
                            graph.compile(-1_000_000.0, 1_000_000.0)?;
                        }
                        self.bindings.insert(name, value);
                    }
                }
                StatementListItem::Statement(statement) => {
                    let Statement::Return(value) = statement.as_ref() else {
                        return Err(
                            "Make constructors support only constants and a final return".into(),
                        );
                    };
                    if index + 1 != body.statements().len() {
                        return Err("Make requires a single final return".into());
                    }
                    return self.graph(value.target().ok_or("Make must return a graph")?, 0);
                }
            }
        }
        Err("Make constructors must return a graph".into())
    }
}

pub fn compile(source: &str, properties: &BTreeMap<String, f64>) -> Result<Definition, String> {
    if source.len() > 8192 || properties.len() > MAX_INPUTS {
        return Err("Make supports an 8 KiB constructor and at most eight properties".into());
    }
    for (name, value) in properties {
        if name.is_empty()
            || name.len() > 32
            || !name.bytes().enumerate().all(|(index, byte)| {
                byte.is_ascii_alphabetic() || byte == b'_' || index > 0 && byte.is_ascii_digit()
            })
            || matches!(
                name.as_str(),
                "connect" | "disconnect" | "stop" | "dispose" | "fx"
            )
            || name.starts_with("__")
            || !value.is_finite()
            || value.abs() > 1_000_000.0
        {
            return Err("Make properties require distinct public names and finite numeric defaults within +/-1000000".into());
        }
    }
    let mut interner = Interner::default();
    let script = Parser::new(Source::from_bytes(&format!("({source});")))
        .parse_script(&Scope::new_global(), &mut interner)
        .map_err(|error| format!("Unsupported Make constructor: {error}"))?;
    let [StatementListItem::Statement(statement)] = script.statements().statements() else {
        return Err("Make requires one constructor function".into());
    };
    let Statement::Expression(expression) = statement.as_ref() else {
        return Err("Make requires a constructor function".into());
    };
    let expression = if let Expression::Parenthesized(value) = expression {
        value.expression()
    } else {
        expression
    };
    let (parameters, body) = match expression {
        Expression::FunctionExpression(value) => (value.parameters(), value.body()),
        Expression::ArrowFunction(value) => (value.parameters(), value.body()),
        _ => return Err("Make requires a synchronous constructor function".into()),
    };
    if !parameters.as_ref().is_empty() {
        return Err("Make constructors do not accept arguments".into());
    }
    let mut compiler = Compiler {
        interner: &interner,
        properties,
        inputs: Vec::new(),
        bindings: BTreeMap::new(),
        operations: 0,
    };
    let mut graph = compiler.body(body)?;
    let mut inputs = Vec::new();
    fn compact(graph: &mut RawSignal, names: &[String], inputs: &mut Vec<String>) {
        match graph {
            RawSignal::Input { index, .. } => {
                let name = &names[usize::from(*index)];
                *index = inputs
                    .iter()
                    .position(|input| input == name)
                    .unwrap_or_else(|| {
                        inputs.push(name.clone());
                        inputs.len() - 1
                    }) as u8;
            }
            RawSignal::AudioCycle { value } => compact(value, names, inputs),
            RawSignal::Add { left, right } | RawSignal::Mul { left, right } => {
                compact(left, names, inputs);
                compact(right, names, inputs);
            }
            _ => {}
        }
    }
    compact(&mut graph, &compiler.inputs, &mut inputs);
    graph.compile(-1.0, 1.0)?;
    Ok(Definition { graph, inputs })
}
