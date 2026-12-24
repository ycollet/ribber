use std::collections::VecDeque;

use serde::{Deserialize, Serialize};

use crate::{engine::Parameter, inspection};

pub const MAX_ENTRIES: usize = 64;

pub fn notification(command: &crate::engine::AudioCommand) -> Option<String> {
    use crate::engine::{AudioCommand, Control};
    Some(match command {
        AudioCommand::Create { id, config } => format!("Created {:?} #{id}", config.instrument),
        AudioCommand::Effect { id, config } => format!("Created {:?} effect #{id}", config.kind),
        AudioCommand::Sequence {
            id,
            target,
            schedule,
            ..
        } => format!(
            "Started {target:?} sequence {} on instrument #{id}",
            schedule.number
        ),
        AudioCommand::ChordSequence { id, schedule, .. } => format!(
            "Started chord sequence {} on instrument #{id}",
            schedule.number
        ),
        AudioCommand::Harmony { schedule, .. } => {
            format!("Started harmony sequence {}", schedule.number)
        }
        AudioCommand::Param {
            id,
            parameter,
            control: Control::Pattern(pattern),
            ..
        } => format!(
            "Started {parameter:?} sequence {} on #{id}",
            pattern.schedule.number
        ),
        AudioCommand::Connect {
            id,
            effect,
            destination,
            ..
        } => {
            let source = if *effect { "effect" } else { "instrument" };
            let destination =
                destination.map_or_else(|| "master output".into(), |id| format!("effect #{id}"));
            format!("Connected {source} #{id} to {destination}")
        }
        _ => return None,
    })
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Property {
    pub name: String,
    pub parameter: Parameter,
    pub assigned: f64,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Inspection {
    pub request: u64,
    pub id: usize,
    pub effect: bool,
    pub compatibility: crate::engine::Compatibility,
    pub name: String,
    pub properties: Vec<Property>,
    pub methods: Vec<String>,
}

impl Inspection {
    pub fn validate(&self) -> Result<(), String> {
        self.native_request().validate().map_err(str::to_owned)?;
        if self.name.is_empty()
            || self.name.len() > 64
            || self.properties.is_empty()
            || self.properties.len() > 32
            || self.methods.len() > 24
        {
            return Err("Inspection supports 32 properties and 24 methods".into());
        }
        for (index, property) in self.properties.iter().enumerate() {
            property.parameter.target_bounds(self.effect)?;
            if property.name.is_empty()
                || property.name.len() > 64
                || !property.assigned.is_finite()
                || self.properties[..index]
                    .iter()
                    .any(|previous| previous.name == property.name)
            {
                return Err(
                    "Inspection property names and values must be bounded and unique".into(),
                );
            }
        }
        if self
            .methods
            .iter()
            .any(|name| name.is_empty() || name.len() > 64)
        {
            return Err("Inspection method names must contain at most 64 bytes".into());
        }
        Ok(())
    }
    pub fn native_request(&self) -> inspection::Request {
        inspection::Request {
            request: self.request,
            id: self.id,
            effect: self.effect,
            invalid: false,
        }
    }
}

#[derive(Clone, Debug)]
pub enum Event {
    Message { error: bool, text: String },
    Clear,
    Detail(u8),
    Inspect(Inspection),
}

#[derive(Debug)]
pub struct Message {
    pub error: bool,
    pub text: String,
    pub line: Option<usize>,
}

#[derive(Debug)]
pub enum Body {
    Message(Message),
    Group(Vec<Entry>),
    Inspection {
        data: Inspection,
        sample: Option<Box<inspection::Sample>>,
        pending: bool,
    },
}

#[derive(Debug)]
pub struct Entry {
    pub id: u64,
    pub body: Body,
}

impl Entry {
    fn size(&self) -> usize {
        match &self.body {
            Body::Group(children) => 1 + children.len(),
            _ => 1,
        }
    }
}

pub struct Console {
    pub entries: VecDeque<Entry>,
    detail: u8,
    next_id: u64,
}

impl Default for Console {
    fn default() -> Self {
        Self {
            entries: VecDeque::new(),
            detail: 2,
            next_id: 0,
        }
    }
}

impl Console {
    fn entry(&mut self, body: Body) -> Entry {
        self.next_id = self.next_id.wrapping_add(1);
        Entry {
            id: self.next_id,
            body,
        }
    }
    fn push(&mut self, mut entry: Entry) {
        if let Body::Group(children) = &mut entry.body
            && children.len() >= MAX_ENTRIES
        {
            children.drain(..children.len() - MAX_ENTRIES + 1);
        }
        while self.entries.iter().map(Entry::size).sum::<usize>() + entry.size() > MAX_ENTRIES {
            self.entries.pop_front();
        }
        self.entries.push_back(entry);
    }
    fn message(&mut self, error: bool, text: String, line: Option<usize>) -> Entry {
        let text: String = text.chars().take(4096).collect();
        self.entry(Body::Message(Message { error, text, line }))
    }
    pub fn log(&mut self, error: bool, text: String, line: Option<usize>) {
        let entry = self.message(error, text, line);
        self.push(entry);
    }
    pub fn clear(&mut self) {
        self.entries.clear();
    }
    pub fn reset(&mut self) {
        self.cancel_pending();
        self.detail = Self::default().detail;
    }
    fn flush(&mut self, batch: &mut Vec<Entry>) {
        if batch.len() >= usize::from(self.detail) {
            let entry = self.entry(Body::Group(std::mem::take(batch)));
            self.push(entry);
        } else {
            for entry in batch.drain(..) {
                self.push(entry);
            }
        }
    }
    pub fn apply(&mut self, events: Vec<Event>, source_line: usize) {
        let mut batch = Vec::new();
        for event in events {
            match event {
                Event::Clear => {
                    self.flush(&mut batch);
                    self.clear();
                }
                Event::Detail(detail) => {
                    self.flush(&mut batch);
                    self.detail = detail;
                }
                Event::Message { error, text } => {
                    let line = error
                        .then(|| crate::editor::diagnostic_line(&text))
                        .flatten()
                        .map(|line| line + source_line.saturating_sub(1));
                    batch.push(self.message(error, text, line));
                }
                Event::Inspect(data) => batch.push(self.entry(Body::Inspection {
                    data,
                    sample: None,
                    pending: true,
                })),
            }
        }
        self.flush(&mut batch);
    }
    pub fn samples(&mut self, snapshot: inspection::Snapshot) {
        fn update(entry: &mut Entry, snapshot: &inspection::Snapshot) {
            match &mut entry.body {
                Body::Group(children) => {
                    for child in children {
                        update(child, snapshot);
                    }
                }
                Body::Inspection {
                    data,
                    sample,
                    pending,
                } if *pending => {
                    if let Some(result) = snapshot
                        .samples
                        .iter()
                        .find(|result| result.request == data.request)
                    {
                        *sample = Some(Box::new(*result));
                        *pending = false;
                    }
                }
                _ => {}
            }
        }
        for entry in &mut self.entries {
            update(entry, &snapshot);
        }
    }
    pub fn cancel_pending(&mut self) {
        fn cancel(entry: &mut Entry) {
            match &mut entry.body {
                Body::Group(children) => {
                    for child in children {
                        cancel(child);
                    }
                }
                Body::Inspection { pending, .. } => *pending = false,
                _ => {}
            }
        }
        for entry in &mut self.entries {
            cancel(entry);
        }
    }
}
