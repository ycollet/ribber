use std::sync::Arc;

use bytemuck::{Pod, Zeroable};
use serde::{Deserialize, Serialize};

use crate::{
    callbacks,
    engine::{Automation, Control},
    signals::SignalTime,
};

pub const MAX_RECTS: usize = 32;
pub const MAX_NODES: usize = 16;

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum DrawKind {
    Background,
    Fill,
    Rect,
    Translate,
}

impl DrawKind {
    pub fn named(name: &str) -> Option<Self> {
        match name {
            "background" => Some(Self::Background),
            "fill" => Some(Self::Fill),
            "rect" => Some(Self::Rect),
            "translate" => Some(Self::Translate),
            _ => None,
        }
    }
    pub fn arity(self, count: usize) -> bool {
        match self {
            Self::Background | Self::Fill => count == 1 || count == 3,
            Self::Rect => count == 4,
            Self::Translate => count == 2,
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Draw {
    pub kind: DrawKind,
    pub values: [f64; 4],
    pub count: u8,
}

impl Draw {
    pub fn validate(self) -> Result<(), String> {
        if !self.kind.arity(usize::from(self.count))
            || self
                .values
                .iter()
                .any(|v| !v.is_finite() || v.abs() > 16384.0)
        {
            return Err("Invalid native drawing arguments".into());
        }
        if matches!(self.kind, DrawKind::Fill | DrawKind::Background)
            && self.values[..usize::from(self.count)]
                .iter()
                .any(|v| !(0.0..=255.0).contains(v))
            || matches!(self.kind, DrawKind::Rect) && (self.values[2] < 0.0 || self.values[3] < 0.0)
        {
            return Err(
                "Drawing colors require [0,255]; rectangle sizes must be nonnegative".into(),
            );
        }
        Ok(())
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct Rect {
    pub bounds: [f32; 4],
    pub color: [f32; 4],
}
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct Node {
    pub links: [u32; 4],
    pub values: [f32; 4],
}
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct Uniform {
    pub settings: [f32; 4],
    pub background: [f32; 4],
    pub rects: [Rect; MAX_RECTS],
    pub nodes: [Node; MAX_NODES],
}

#[derive(Clone, Debug)]
pub struct Canvas {
    pub uniform: Box<Uniform>,
    fill: [f32; 4],
    translation: [f32; 2],
}
impl Default for Canvas {
    fn default() -> Self {
        Self {
            uniform: Box::new(Uniform::zeroed()),
            fill: [1.0; 4],
            translation: [0.0; 2],
        }
    }
}
impl Canvas {
    pub fn apply(&mut self, draw: Draw) -> Result<(), String> {
        draw.validate()?;
        self.uniform.settings[0] = 1.0;
        let v = draw.values.map(|v| v as f32);
        match draw.kind {
            DrawKind::Background | DrawKind::Fill => {
                let color = if draw.count == 1 {
                    [v[0] / 255.0; 3]
                } else {
                    [v[0] / 255.0, v[1] / 255.0, v[2] / 255.0]
                };
                let color = [color[0], color[1], color[2], 1.0];
                if matches!(draw.kind, DrawKind::Background) {
                    self.uniform.background = color;
                    self.uniform.settings[1] = 0.0;
                } else {
                    self.fill = color;
                }
            }
            DrawKind::Translate => {
                for (target, value) in self.translation.iter_mut().zip(v) {
                    *target = (*target + value).clamp(-16384.0, 16384.0);
                }
            }
            DrawKind::Rect => {
                let index = self.uniform.settings[1] as usize;
                if index == MAX_RECTS {
                    return Err("Native drawing supports at most 32 rectangles".into());
                }
                self.uniform.rects[index] = Rect {
                    bounds: [
                        v[0] + self.translation[0],
                        v[1] + self.translation[1],
                        v[2],
                        v[3],
                    ],
                    color: self.fill,
                };
                self.uniform.settings[1] += 1.0;
            }
        }
        Ok(())
    }
    fn begin_frame(&mut self) {
        self.uniform.settings[0] = 1.0;
        self.uniform.settings[1] = 0.0;
        self.translation = [0.0; 2];
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Osc,
    Noise,
    Kaleid,
    Modulate,
}
impl Kind {
    fn bounds(self) -> &'static [(f64, f64)] {
        match self {
            Self::Osc => &[(-1000.0, 1000.0), (-16.0, 16.0), (-16.0, 16.0)],
            Self::Noise => &[(0.01, 1000.0), (-16.0, 16.0)],
            Self::Kaleid => &[(1.0, 64.0)],
            Self::Modulate => &[(0.0, 10.0)],
        }
    }
    fn children(self) -> usize {
        match self {
            Self::Osc | Self::Noise => 0,
            Self::Kaleid => 1,
            Self::Modulate => 2,
        }
    }
    fn code(self) -> u32 {
        match self {
            Self::Osc => 0,
            Self::Noise => 1,
            Self::Kaleid => 2,
            Self::Modulate => 3,
        }
    }
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "lowercase", deny_unknown_fields)]
pub enum RawInput {
    Band {
        mapping: crate::analysis::BandMapping,
    },
    Control {
        control: Box<crate::scripting::RawControl>,
    },
    Callback {
        program: callbacks::Raw,
    },
    Analysis {
        source: crate::analysis::Source,
        multiplier: f64,
        offset: f64,
    },
}
#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct RawNode {
    pub kind: Kind,
    pub inputs: Vec<RawInput>,
    pub children: Vec<usize>,
}
#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct RawGraph {
    pub nodes: Vec<RawNode>,
}

#[derive(Clone, Debug)]
enum Input {
    Band(crate::analysis::BandMapping),
    Control(Box<Automation>),
    Callback {
        id: usize,
        program: Arc<callbacks::Program>,
    },
    Analysis(crate::analysis::Mapping),
}
#[derive(Clone, Debug)]
pub struct Graph {
    nodes: Vec<(Kind, Vec<Input>, Vec<usize>)>,
}

pub fn validate_program(raw: &callbacks::Raw, drawing: bool) -> Result<callbacks::Program, String> {
    if raw.filter
        || !raw.captures.is_empty()
        || raw.code.iter().any(|op| {
            matches!(op, callbacks::Op::Emit(..))
                || matches!(op, callbacks::Op::Global(_) | callbacks::Op::StoreGlobal(_))
                || matches!(op, callbacks::Op::Log(_))
                || !drawing && matches!(op, callbacks::Op::Draw(..))
        })
    {
        return Err("Video callbacks require numeric captures; audio actions, logs, and shared globals are excluded".into());
    }
    raw.compile()
}

impl RawGraph {
    pub fn compile(self) -> Result<Graph, String> {
        if self.nodes.is_empty() || self.nodes.len() > MAX_NODES {
            return Err("Native video supports one to 16 graph nodes".into());
        }
        let mut costs = Vec::new();
        let mut nodes = Vec::new();
        let mut callbacks = 0;
        for (index, node) in self.nodes.into_iter().enumerate() {
            if node.children.len() != node.kind.children()
                || node.children.iter().any(|child| *child >= index)
                || node.inputs.len() != node.kind.bounds().len()
            {
                return Err("Invalid native video graph".into());
            }
            let cost = 1 + node
                .children
                .iter()
                .map(|child| costs[*child])
                .sum::<usize>();
            if cost > 32 {
                return Err("Native video supports at most 32 expanded graph visits".into());
            }
            costs.push(cost);
            let mut inputs = Vec::new();
            for (input, &(min, max)) in node.inputs.into_iter().zip(node.kind.bounds()) {
                inputs.push(match input {
                    RawInput::Band {mapping} => {
                        mapping.validate().map_err(str::to_owned)?;
                        Input::Band(mapping)
                    }
                    RawInput::Control { control } => {
                        let control = (*control).compile(min, max)?;
                        if !matches!(control,Control::Value(_) | Control::Signal(_)) { return Err("Video inputs require numbers, native signals, or compiled callbacks".into()); }
                        Input::Control(Box::new(Automation::new(control, 0.0)?))
                    }
                    RawInput::Analysis {source,multiplier,offset} => {
                        let mapping = crate::analysis::Mapping {source,multiplier,offset};
                        mapping.validate().map_err(str::to_owned)?;
                        Input::Analysis(mapping)
                    }
                    RawInput::Callback { program } => {
                        if callbacks == callbacks::MAX_CALLBACKS { return Err("Video supports at most 16 parameter callbacks".into()); }
                        let program = Arc::new(validate_program(&program,false)?);
                        let id = callbacks;
                        callbacks += 1;
                        Input::Callback {id,program}
                    }
                });
            }
            nodes.push((node.kind, inputs, node.children));
        }
        Ok(Graph { nodes })
    }
}

#[derive(Clone, Default)]
pub struct State {
    bank: callbacks::Bank,
    drawing: bool,
    graph: Option<Graph>,
    stopped: bool,
}
impl State {
    pub fn draw(&mut self, program: Option<Arc<callbacks::Program>>) -> Result<(), String> {
        self.graph = None;
        self.drawing = program.is_some();
        if let Some(program) = program {
            self.bank
                .define(callbacks::MAX_CALLBACKS, &program, false)
                .map_err(str::to_owned)?;
        }
        self.stopped = false;
        Ok(())
    }
    pub fn graph(&mut self, graph: Graph) -> Result<(), String> {
        self.bank.reset();
        self.drawing = false;
        for (_, inputs, _) in &graph.nodes {
            for input in inputs {
                if let Input::Callback { id, program } = input {
                    self.bank
                        .define(*id, program, false)
                        .map_err(str::to_owned)?;
                }
            }
        }
        self.graph = Some(graph);
        self.stopped = false;
        Ok(())
    }
    pub fn stop(&mut self) {
        self.stopped = true;
    }
    pub fn clear(&mut self) {
        self.bank.reset();
        self.drawing = false;
        self.graph = None;
        self.stopped = false;
    }
    pub fn tick(
        &mut self,
        canvas: &mut Canvas,
        time: SignalTime,
        bpm: f64,
        signals: crate::signals::SignalSnapshot,
        analysis: Option<crate::analysis::Snapshot>,
    ) -> Result<(), String> {
        if self.stopped {
            return Ok(());
        }
        self.bank.begin(time, bpm, [0; crate::engine::MAX_SYNTHS]);
        if self.drawing {
            if self
                .bank
                .execute(callbacks::MAX_CALLBACKS, [0.0; 3], &[])
                .is_some()
            {
                canvas.begin_frame();
                for draw in self.bank.take_draws() {
                    canvas.apply(draw)?;
                }
            }
        } else if let Some(graph) = &mut self.graph {
            let mut next = *canvas.uniform;
            next.settings = [
                2.0,
                0.0,
                (graph.nodes.len() - 1) as f32,
                (time.seconds % 10000.0) as f32,
            ];
            for (index, (kind, inputs, children)) in graph.nodes.iter_mut().enumerate() {
                let mut values = [0.0; 4];
                for (target, (input, &bounds)) in
                    values.iter_mut().zip(inputs.iter_mut().zip(kind.bounds()))
                {
                    let value = match input {
                        Input::Band(mapping) => mapping.value(analysis, bounds),
                        Input::Control(control) => {
                            control.resolve_shared(signals, time.seconds);
                            control.value(time.position, time.seconds)
                        }
                        Input::Analysis(mapping) => mapping.value(analysis, bounds),
                        Input::Callback { id, .. } => self
                            .bank
                            .execute(*id, [0.0; 3], &[])
                            .and_then(|v| v.0)
                            .unwrap_or(f64::NAN),
                    };
                    if !value.is_finite() {
                        self.stopped = true;
                        return Err(
                            "Native video parameter callback failed or returned no number".into(),
                        );
                    }
                    *target = value.clamp(bounds.0, bounds.1) as f32;
                }
                next.nodes[index] = Node {
                    links: [
                        kind.code(),
                        children.first().copied().unwrap_or(0) as u32,
                        children.get(1).copied().unwrap_or(0) as u32,
                        0,
                    ],
                    values,
                };
            }
            *canvas.uniform = next;
        }
        let error = self.bank.take_error();
        if error != 0 {
            self.drawing = false;
            return Err(format!("Native drawing canceled (code {error})"));
        }
        Ok(())
    }
}
