use super::{Action, Binary, MAX_CODE, MAX_STATE, Math, Op, Raw};
use boa_ast::{
    StatementListItem,
    declaration::{Binding, Declaration, VariableList},
    expression::{
        Expression,
        access::{PropertyAccess, PropertyAccessField},
        literal::LiteralKind,
        operator::{assign::AssignTarget, update::UpdateTarget},
    },
    statement::Statement,
};
use boa_interner::{Interner, ToInternedString};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Deserialize)]
pub struct Capture {
    pub name: String,
    pub value: serde_json::Value,
}
#[derive(Serialize)]
pub struct Compiled {
    pub program: Raw,
    pub globals: Vec<String>,
}

#[derive(Clone, Copy)]
enum Reference {
    Local(u8),
    Global(u8),
    Argument(u8),
    Array(u8, u8),
    Instrument(usize),
    Arguments,
    Pattern,
}

struct Compiler<'a> {
    interner: &'a Interner,
    code: Vec<Op>,
    state: Vec<f64>,
    captures: Vec<usize>,
    symbols: BTreeMap<String, Reference>,
    globals: Vec<String>,
    filter: bool,
    drawing: bool,
    expressions: usize,
    statement_depth: usize,
    readonly: BTreeSet<u8>,
}

fn binary(op: &str) -> Result<Binary, String> {
    Ok(match op {
        "+" => Binary::Add,
        "-" => Binary::Sub,
        "*" => Binary::Mul,
        "/" => Binary::Div,
        "%" => Binary::Rem,
        ">" => Binary::Greater,
        "<" => Binary::Less,
        ">=" => Binary::Ge,
        "<=" => Binary::Le,
        "==" | "===" => Binary::Equal,
        "!=" | "!==" => Binary::NotEqual,
        "||" => Binary::Or,
        "&&" => Binary::And,
        "|" => Binary::BitOr,
        _ => return Err(format!("Unsupported callback operator {op}")),
    })
}

impl Compiler<'_> {
    fn emit(&mut self, op: Op) -> Result<(), String> {
        if self.code.len() == MAX_CODE {
            return Err("Callbacks allow at most 128 native instructions".into());
        }
        self.code.push(op);
        Ok(())
    }
    fn scalar(&mut self, value: f64) -> Result<Reference, String> {
        if self.state.len() == MAX_STATE || !value.is_finite() || value.abs() > 1_000_000.0 {
            return Err("Callback state allows 64 finite numeric values within +/-1000000".into());
        }
        let id = self.state.len() as u8;
        self.state.push(value);
        Ok(Reference::Local(id))
    }
    fn capture(
        &mut self,
        name: String,
        value: &serde_json::Value,
        depth: usize,
    ) -> Result<Option<Reference>, String> {
        if depth > 4 || name.len() > 128 {
            return Err("Callback captures allow four nesting levels and bounded names".into());
        }
        let reference = match value {
            serde_json::Value::Number(value) => {
                Some(self.scalar(value.as_f64().ok_or("Invalid callback number")?)?)
            }
            serde_json::Value::Array(values) => {
                if values.is_empty()
                    || values.len() > 64
                    || self.state.len() + values.len() > MAX_STATE
                {
                    return Err("Callback arrays require one to 64 numeric values".into());
                }
                let start = self.state.len() as u8;
                for value in values {
                    self.scalar(
                        value
                            .as_f64()
                            .ok_or("Callback arrays must contain numbers")?,
                    )?;
                }
                Some(Reference::Array(start, values.len() as u8))
            }
            serde_json::Value::Object(values) => {
                if let Some(id) = values.get("__instrument") {
                    let id = id
                        .as_u64()
                        .filter(|id| *id < crate::engine::MAX_SYNTHS as u64)
                        .ok_or("Invalid instrument capture")? as usize;
                    if !self.captures.contains(&id) {
                        self.captures.push(id);
                    }
                    Some(Reference::Instrument(id))
                } else {
                    for (field, value) in values {
                        self.capture(format!("{name}.{field}"), value, depth + 1)?;
                    }
                    None
                }
            }
            _ => {
                return Err(
                    "Native callback state supports numbers, numeric arrays, and numeric objects"
                        .into(),
                );
            }
        };
        if let Some(reference) = reference {
            self.symbols.insert(name, reference);
        }
        Ok(reference)
    }
    fn reference(&mut self, name: &str, store: bool) -> Result<Reference, String> {
        if let Some(reference) = self.symbols.get(name) {
            return Ok(*reference);
        }
        if let Some(field) = name.strip_prefix("global.") {
            if field.is_empty() || field.len() > 32 || field.contains(['.', '[', ']']) {
                return Err("Native global state requires simple numeric property names".into());
            }
            let index = if let Some(index) = self.globals.iter().position(|name| name == field) {
                index
            } else if store && self.globals.len() < MAX_STATE {
                self.globals.push(field.into());
                self.globals.len() - 1
            } else {
                return Err(format!(
                    "Native global {field:?} must be initialized with run before use"
                ));
            };
            return Ok(Reference::Global(index as u8));
        }
        Err(format!(
            "Inaccessible callback capture {name:?}; pass it explicitly with fn or tr"
        ))
    }
    fn load(&mut self, reference: Reference) -> Result<(), String> {
        self.emit(match reference {
            Reference::Local(id) => Op::Local(id),
            Reference::Global(id) => Op::Global(id),
            Reference::Argument(id) => Op::Argument(id),
            Reference::Instrument(id) => Op::Constant(id as f64),
            _ => return Err("Callback expressions require scalar values or indexed arrays".into()),
        })
    }
    fn store(&mut self, reference: Reference) -> Result<(), String> {
        if let Reference::Local(id) = reference
            && self.readonly.contains(&id)
        {
            return Err("Cannot assign a const callback local".into());
        }
        self.emit(match reference {
            Reference::Local(id) => Op::StoreLocal(id),
            Reference::Global(id) => Op::StoreGlobal(id),
            Reference::Argument(id) => Op::StoreArgument(id),
            _ => return Err("Callbacks can assign only scalar state and filter arguments".into()),
        })
    }
    fn target(&mut self, expression: &Expression, store: bool) -> Result<Reference, String> {
        if let Expression::PropertyAccess(PropertyAccess::Simple(access)) = expression
            && let PropertyAccessField::Expr(index) = access.field()
        {
            let name = access.target().to_interned_string(self.interner);
            if matches!(self.symbols.get(&name), Some(Reference::Arguments))
                && let Expression::Literal(value) = index.as_ref()
                && let LiteralKind::Int(index) = value.kind()
                && (0..3).contains(index)
            {
                return Ok(Reference::Argument(*index as u8));
            }
            return Err("Callbacks cannot assign dynamic array indices".into());
        }
        self.reference(&expression.to_interned_string(self.interner), store)
    }
    fn expression(&mut self, expression: &Expression, depth: usize) -> Result<(), String> {
        self.expressions += 1;
        if depth > 16 || self.expressions > 256 {
            return Err("Callbacks allow 256 expressions and sixteen nesting levels".into());
        }
        match expression {
            Expression::Parenthesized(value)=>self.expression(value.expression(),depth+1),
            Expression::Literal(value)=>{
                let value=match value.kind() {
                    LiteralKind::Int(value)=>f64::from(*value),LiteralKind::Num(value)=>*value,
                    LiteralKind::Bool(value)=>f64::from(*value),
                    _=>return Err("Callback expressions support only numeric and boolean constants".into()),
                };
                self.emit(Op::Constant(value))
            }
            Expression::Identifier(value)=>{
                let name=value.to_interned_string(self.interner);
                match name.as_str() {"time"=>self.emit(Op::Time), "position"=>self.emit(Op::Position),
                    _=>{let reference=self.reference(&name,false)?;self.load(reference)}}
            }
            Expression::PropertyAccess(PropertyAccess::Simple(access))=>{
                let full=expression.to_interned_string(self.interner);
                if full=="Math.PI"{return self.emit(Op::Constant(std::f64::consts::PI));}
                if let Some(name)=full.strip_suffix(".length") {
                    if name.ends_with(".values") && self.filter {return self.emit(Op::PatternLength);}
                    if let Some(Reference::Array(_,len))=self.symbols.get(name){return self.emit(Op::Constant(f64::from(*len)));}
                }
                if let PropertyAccessField::Expr(index)=access.field() {
                    let name=access.target().to_interned_string(self.interner);
                    match self.symbols.get(&name).copied() {
                        Some(Reference::Arguments)=>{
                            let target=self.target(expression,false)?;self.load(target)
                        }
                        Some(Reference::Array(start,len))=>{
                            self.expression(index,depth+1)?;self.emit(Op::Array(start,len))
                        }
                        Some(Reference::Pattern)=>{
                            self.expression(index,depth+1)?;self.emit(Op::Pattern)
                        }
                        _=>Err(format!("Inaccessible callback array {name:?}")),
                    }
                } else {let reference=self.reference(&full,false)?;self.load(reference)}
            }
            Expression::Binary(value)=>{
                let op=value.op().to_string();
                if matches!(op.as_str(),"&&"|"||") {
                    self.expression(value.lhs(),depth+1)?;self.emit(Op::Dup)?;
                    if op=="||"{self.emit(Op::Not)?;}
                    let branch=self.code.len();self.emit(Op::Unless(0))?;
                    self.emit(Op::Drop)?;self.expression(value.rhs(),depth+1)?;
                    self.code[branch]=Op::Unless(self.code.len() as u8);return Ok(());
                }
                self.expression(value.lhs(),depth+1)?;self.expression(value.rhs(),depth+1)?;
                self.emit(Op::Binary(binary(&value.op().to_string())?))
            }
            Expression::Unary(value)=>{
                self.expression(value.target(),depth+1)?;
                match value.op().to_string().as_str() {
                    "-"=>self.emit(Op::Negate), "!"=>self.emit(Op::Not), "+"=>Ok(()),
                    _=>Err("Unsupported callback unary operator".into()),
                }
            }
            Expression::Assign(value)=>{
                let target=match value.lhs() {
                    AssignTarget::Identifier(value)=>Expression::Identifier(*value),
                    AssignTarget::Access(value)=>Expression::PropertyAccess(value.clone()),
                    _=>return Err("Callbacks do not support destructuring assignments".into()),
                };
                let op=value.op().to_string();
                if op=="=" && let Expression::PropertyAccess(PropertyAccess::Simple(access))=&target
                    && let PropertyAccessField::Const(field)=access.field()
                    && matches!(self.symbols.get(&access.target().to_interned_string(self.interner)),Some(Reference::Instrument(_)))
                {
                    if self.filter{return Err("Pattern filters cannot change instruments".into());}
                    let action=match field.to_interned_string(self.interner).as_str() {
                        "rate"=>Action::Rate,"start"=>Action::Start,"pan"=>Action::Pan,"gain"=>Action::Gain,
                        _=>return Err("Unsupported captured instrument property".into()),
                    };
                    let result=self.scalar(0.0)?;
                    self.expression(access.target(),depth+1)?;self.expression(value.rhs(),depth+1)?;
                    self.store(result)?;self.emit(Op::Emit(action,1))?;self.emit(Op::Drop)?;
                    return self.load(result);
                }
                let reference=self.target(&target,true)?;
                if op!="=" {self.load(reference)?;}
                self.expression(value.rhs(),depth+1)?;
                if op!="=" {self.emit(Op::Binary(binary(op.trim_end_matches('='))?))?;}
                self.store(reference)
            }
            Expression::Update(value)=>{
                let target=match value.target() {
                    UpdateTarget::Identifier(value)=>Expression::Identifier(*value),
                    UpdateTarget::PropertyAccess(value)=>Expression::PropertyAccess(value.clone()),
                };
                let reference=self.target(&target,false)?;
                let source=expression.to_interned_string(self.interner);
                let post=source.ends_with("++") || source.ends_with("--");
                self.load(reference)?;if post{self.emit(Op::Dup)?;}
                self.emit(Op::Constant(if value.op().to_string()=="++"{1.0}else{-1.0}))?;
                self.emit(Op::Binary(Binary::Add))?;self.store(reference)?;
                if post{self.emit(Op::Drop)?;}Ok(())
            }
            Expression::Conditional(value)=>{
                self.expression(value.condition(),depth+1)?;
                let branch=self.code.len();self.emit(Op::Unless(0))?;
                self.expression(value.if_true(),depth+1)?;
                let end=self.code.len();self.emit(Op::Jump(0))?;
                self.code[branch]=Op::Unless(self.code.len() as u8);
                self.expression(value.if_false(),depth+1)?;
                self.code[end]=Op::Jump(self.code.len() as u8);Ok(())
            }
            Expression::Call(call)=> {
                let name=call.function().to_interned_string(self.interner);
                let args=call.args();
                if self.drawing && let Some(kind)=crate::video::DrawKind::named(&name) {
                    if !kind.arity(args.len()) {return Err("Invalid native drawing arity".into());}
                    for arg in args {self.expression(arg,depth+1)?;}
                    return self.emit(Op::Draw(kind,args.len() as u8));
                }
                let math=match name.as_str() {
                    "Math.sin"=>Some((Math::Sin,1,1)),"Math.cos"=>Some((Math::Cos,1,1)),
                    "abs"|"Math.abs"=>Some((Math::Abs,1,1)),
                    "floor"|"Math.floor"=>Some((Math::Floor,1,1)),
                    "ceil"|"Math.ceil"=>Some((Math::Ceil,1,1)),
                    "round"|"Math.round"=>Some((Math::Round,1,1)),
                    "min"|"Math.min"=>Some((Math::Min,2,2)),"max"|"Math.max"=>Some((Math::Max,2,2)),
                    "random"|"Math.random"=>Some((Math::Random,0,0)),
                    "sin"=>Some((Math::SinClock,0,3)),"cos"=>Some((Math::CosClock,0,3)),
                    "sinn"=>Some((Math::SinNormal,0,3)),"cosn"=>Some((Math::CosNormal,0,3)),
                    _=>None,
                };
                if let Some((math,min,max))=math {
                    if !(min..=max).contains(&args.len()){return Err("Unsupported callback math arity".into());}
                    for arg in args {self.expression(arg,depth+1)?;}
                    return self.emit(Op::Math(math,args.len() as u8));
                }
                if name=="console.log" {
                    if args.len()>3{return Err("Native callbacks log at most three numeric values".into());}
                    for arg in args{self.expression(arg,depth+1)?;}
                    return self.emit(Op::Log(args.len() as u8));
                }
                if self.drawing{return Err("Native drawing cannot call instruments or arbitrary functions".into());}
                if self.filter{return Err("Pattern filters cannot call instruments or arbitrary functions".into());}
                let Expression::PropertyAccess(PropertyAccess::Simple(access))=call.function() else {
                    return Err("Unsupported callback call".into());
                };
                let PropertyAccessField::Const(method)=access.field() else{return Err("Callback methods require constant names".into());};
                let method=method.to_interned_string(self.interner);
                if method=="chord" {
                    if args.is_empty() || args.len()>3{return Err("Native callback chord expects pitches, loudness, and duration".into());}
                    let Expression::ArrayLiteral(array)=&args[0] else {
                        return Err("Native callback chords require a literal numeric array".into());
                    };
                    let elements=array.as_ref();
                    if elements.is_empty() || elements.len()>crate::engine::MAX_VOICES {
                        return Err("Native callback chords allow one to eight pitches".into());
                    }
                    let mut pitches=Vec::new();
                    for value in elements {
                        let value=value.as_ref().ok_or("Sparse callback chords are unsupported")?;
                        let local=self.scalar(0.0)?;self.expression(value,depth+1)?;
                        self.store(local)?;self.emit(Op::Drop)?;pitches.push(local);
                    }
                    let mut controls=Vec::new();
                    for value in &args[1..] {
                        let local=self.scalar(0.0)?;self.expression(value,depth+1)?;
                        self.store(local)?;self.emit(Op::Drop)?;controls.push(local);
                    }
                    for pitch in pitches {
                        self.expression(access.target(),depth+1)?;self.load(pitch)?;
                        for control in &controls {self.load(*control)?;}
                        self.emit(Op::Emit(Action::Note,args.len() as u8))?;self.emit(Op::Drop)?;
                    }
                    return self.emit(Op::Constant(0.0));
                }
                let action=match method.as_str() {
                    "note"=>Action::Note,"notef"=>Action::Frequency,"notec"=>Action::Continuous,
                    "trigger"=>Action::Trigger,"pick"=>Action::Pick,
                    _=>return Err(format!("Unsupported native callback method {method:?}")),
                };
                if args.is_empty() || args.len()>if matches!(action,Action::Note|Action::Frequency|Action::Continuous){3}else{1}
                    {return Err("Unsupported native callback argument count".into());}
                self.expression(access.target(),depth+1)?;
                for arg in args{self.expression(arg,depth+1)?;}
                self.emit(Op::Emit(action,args.len() as u8))
            }
            _=>Err("Unsupported native callback construction; loops, browser APIs, and arbitrary calls remain excluded".into()),
        }
    }
    fn declarations(&mut self, variables: &VariableList, readonly: bool) -> Result<(), String> {
        for variable in variables.as_ref() {
            let Binding::Identifier(name) = variable.binding() else {
                return Err("Callback destructuring is unsupported".into());
            };
            let name = name.to_interned_string(self.interner);
            if self.symbols.contains_key(&name) {
                return Err("Callback local bindings cannot shadow captured names".into());
            }
            let reference = self.scalar(0.0)?;
            self.symbols.insert(name, reference);
            if let Some(value) = variable.init() {
                self.expression(value, 0)?;
            } else {
                self.emit(Op::Constant(0.0))?;
            }
            self.store(reference)?;
            self.emit(Op::Drop)?;
            if readonly && let Reference::Local(id) = reference {
                self.readonly.insert(id);
            }
        }
        Ok(())
    }
    fn items(&mut self, items: &[StatementListItem]) -> Result<(), String> {
        if items.len() > 32 {
            return Err("Callbacks allow at most 32 statements per block".into());
        }
        for item in items {
            match item {
                StatementListItem::Declaration(declaration) => {
                    let Declaration::Lexical(value) = declaration.as_ref() else {
                        return Err(
                            "Callback function and class declarations are unsupported".into()
                        );
                    };
                    self.declarations(value.variable_list(), value.is_const())?;
                }
                StatementListItem::Statement(statement) => self.statement(statement)?,
            }
        }
        Ok(())
    }
    fn statement(&mut self, statement: &Statement) -> Result<(), String> {
        self.statement_depth += 1;
        if self.statement_depth > 16 {
            return Err("Callbacks allow sixteen nested statements".into());
        }
        let result=match statement {
            Statement::Expression(expression)=>{self.expression(expression,0)?;self.emit(Op::Drop)},
            Statement::Var(value)=>self.declarations(&value.0,false),
            Statement::Return(value)=>{
                if let Some(value)=value.target() {
                    if self.filter && matches!(self.symbols.get(&value.to_interned_string(self.interner)),Some(Reference::Arguments)) {
                        self.emit(Op::Argument(0))?;
                    } else {self.expression(value,0)?;}
                    self.emit(Op::Return)
                } else {self.emit(Op::Void)}
            }
            Statement::Block(block)=>{
                let scope=self.symbols.clone();
                let result=self.items(block.statement_list().statements());
                self.symbols=scope;
                result
            }
            Statement::If(value)=>{
                self.expression(value.cond(),0)?;
                let branch=self.code.len();self.emit(Op::Unless(0))?;
                self.statement(value.body())?;
                let end=self.code.len();self.emit(Op::Jump(0))?;
                self.code[branch]=Op::Unless(self.code.len() as u8);
                if let Some(statement)=value.else_node(){self.statement(statement)?;}
                self.code[end]=Op::Jump(self.code.len() as u8);Ok(())
            }
            _=>Err("Callbacks support scalar declarations, assignments, if, and return; loops remain unsupported".into()),
        };
        self.statement_depth -= 1;
        result
    }
}

pub fn compile(
    source: &str,
    captures: &[Capture],
    globals: Vec<String>,
    filter: bool,
) -> Result<Compiled, String> {
    compile_mode(source, captures, globals, filter, false)
}

pub fn compile_drawing(source: &str, captures: &[Capture]) -> Result<Compiled, String> {
    compile_mode(source, captures, Vec::new(), false, true)
}

fn compile_mode(
    source: &str,
    captures: &[Capture],
    globals: Vec<String>,
    filter: bool,
    drawing: bool,
) -> Result<Compiled, String> {
    if source.len() > 16384 || captures.len() > 16 || globals.len() > MAX_STATE {
        return Err(
            "Callbacks allow 16 KiB of source, sixteen captures, and 64 global names".into(),
        );
    }
    let mut interner = Interner::default();
    let expression = crate::syntax::function(source, &mut interner)?;
    let (parameters, body) = match &expression {
        Expression::FunctionExpression(value) => (value.parameters(), value.body()),
        Expression::ArrowFunction(value) => (value.parameters(), value.body()),
        _ => return Err("Native callbacks require synchronous functions".into()),
    };
    let mut compiler = Compiler {
        interner: &interner,
        code: Vec::new(),
        state: Vec::new(),
        captures: Vec::new(),
        symbols: BTreeMap::new(),
        globals,
        filter,
        drawing,
        expressions: 0,
        statement_depth: 0,
        readonly: BTreeSet::new(),
    };
    for capture in captures {
        if capture.name.len() > 32 || capture.name.starts_with("__") {
            return Err("Invalid callback capture name".into());
        }
        compiler.capture(capture.name.clone(), &capture.value, 0)?;
    }
    for (index, parameter) in parameters.as_ref().iter().enumerate() {
        let name = parameter.to_interned_string(&interner);
        if filter {
            if index == 0 {
                compiler.symbols.insert(name, Reference::Arguments);
            } else if index == 1 {
                compiler
                    .symbols
                    .insert(format!("{name}.values"), Reference::Pattern);
            } else {
                return Err("Pattern filters accept at most two parameters".into());
            }
        } else if let Some(name) = name.strip_prefix("...") {
            let start = compiler.state.len() as u8;
            for capture in captures {
                let Some(Reference::Instrument(id)) = compiler.symbols.get(&capture.name).copied()
                else {
                    return Err("Rest parameters support instrument captures only".into());
                };
                compiler.scalar(id as f64)?;
            }
            if captures.is_empty() {
                return Err("Rest parameters require explicit instrument captures".into());
            }
            compiler
                .symbols
                .insert(name.into(), Reference::Array(start, captures.len() as u8));
        } else {
            let capture = captures
                .get(index)
                .ok_or("Callback parameters require corresponding explicit captures")?;
            if let Some(reference) = compiler.symbols.get(&capture.name).copied() {
                compiler.symbols.insert(name, reference);
            } else {
                let aliases = compiler
                    .symbols
                    .iter()
                    .filter(|(name, _)| name.starts_with(&format!("{}.", capture.name)))
                    .map(|(key, value)| (format!("{name}{}", &key[capture.name.len()..]), *value))
                    .collect::<Vec<_>>();
                compiler.symbols.extend(aliases);
            }
        }
    }
    if drawing {
        for (name, value) in [("width", 800.0), ("height", 600.0)] {
            if compiler.symbols.contains_key(name) {
                return Err("Drawing dimensions cannot be captured or shadowed".into());
            }
            let reference = compiler.scalar(value)?;
            if let Reference::Local(id) = reference {
                compiler.readonly.insert(id);
            }
            compiler.symbols.insert(name.into(), reference);
        }
    }
    compiler.items(body.statements())?;
    compiler.emit(Op::Void)?;
    let program = Raw {
        filter,
        code: compiler.code,
        state: compiler.state,
        captures: compiler.captures,
    };
    program.compile()?;
    Ok(Compiled {
        program,
        globals: compiler.globals,
    })
}
