use crate::{
    engine::{Automation, Control, MAX_SYNTHS, MAX_VOICES, Parameter, SynthConfig},
    signals::SignalSnapshot,
};

const PARAMETERS: [Parameter; 27] = [
    Parameter::Gain,
    Parameter::Pan,
    Parameter::Frequency,
    Parameter::Decay,
    Parameter::Glide,
    Parameter::Cutoff,
    Parameter::Q,
    Parameter::Saturation,
    Parameter::Attack,
    Parameter::Release,
    Parameter::Pick,
    Parameter::GainV,
    Parameter::CutoffV,
    Parameter::QV,
    Parameter::Sustain,
    Parameter::Hold,
    Parameter::Pulsewidth,
    Parameter::Detune2,
    Parameter::Detune3,
    Parameter::Index,
    Parameter::CmRatio,
    Parameter::Feedback,
    Parameter::Blend,
    Parameter::SustainTime,
    Parameter::FilterMult,
    Parameter::Loudness,
    Parameter::LoudnessV,
];
const WIDTH: usize = PARAMETERS.len();
const COUNT: usize = MAX_SYNTHS * MAX_VOICES;

impl Parameter {
    pub(crate) fn voice_bounds(self) -> Result<(f64, f64), &'static str> {
        match self {
            Self::Pick
            | Self::GainV
            | Self::CutoffV
            | Self::QV
            | Self::LoudnessV
            | Self::Rate
            | Self::Start
            | Self::End
            | Self::Loops => Err("Per-note controls belong to the parent instrument"),
            Self::Saturation => Ok((0.0, 1000.0)),
            _ => self
                .target_bounds(false)
                .map_err(|_| "Parameter does not belong to a voice"),
        }
    }
    pub(crate) fn voice_time(self) -> bool {
        matches!(
            self,
            Self::Attack | Self::Decay | Self::Release | Self::Hold | Self::SustainTime
        )
    }
}

#[derive(Clone, Copy, Default)]
pub(crate) struct Values {
    values: [Option<f64>; WIDTH],
    dynamic: u32,
    assigned: u32,
}
impl Values {
    pub fn get(&self, parameter: Parameter) -> Option<f64> {
        self.values[parameter.index(false)]
    }
    pub fn dynamic(&self, parameter: Parameter) -> bool {
        self.dynamic & (1 << parameter.index(false)) != 0
    }
    pub fn config(&self, mut config: SynthConfig) -> SynthConfig {
        if self.assigned & !7 == 0 {
            return config;
        }
        for (parameter, target) in [
            (Parameter::Decay, &mut config.decay),
            (Parameter::Glide, &mut config.glide),
            (Parameter::Cutoff, &mut config.cutoff),
            (Parameter::Q, &mut config.q),
            (Parameter::Saturation, &mut config.saturation),
            (Parameter::Attack, &mut config.attack),
            (Parameter::Release, &mut config.release),
            (Parameter::Sustain, &mut config.sustain),
            (Parameter::Hold, &mut config.hold),
            (Parameter::Pulsewidth, &mut config.pulsewidth),
            (Parameter::Detune2, &mut config.detune2),
            (Parameter::Detune3, &mut config.detune3),
            (Parameter::Index, &mut config.index),
            (Parameter::CmRatio, &mut config.cm_ratio),
            (Parameter::Feedback, &mut config.feedback),
            (Parameter::Blend, &mut config.blend),
            (Parameter::SustainTime, &mut config.sustain_time),
            (Parameter::FilterMult, &mut config.filter_mult),
            (Parameter::Loudness, &mut config.loudness),
        ] {
            if let Some(value) = self.get(parameter) {
                *target = value;
            }
        }
        if !config.filter_locked
            && (self.get(Parameter::Cutoff).is_some()
                || self.get(Parameter::Q).is_some()
                || self.get(Parameter::FilterMult).is_some())
        {
            config.filter = true;
        }
        config
    }
}

#[derive(Clone)]
pub(crate) struct Bank {
    values: Box<[Values]>,
    controls: Box<[Option<Automation>]>,
    active: Box<[usize]>,
    count: usize,
}
impl Bank {
    pub fn new() -> Self {
        Self {
            values: vec![Values::default(); COUNT].into_boxed_slice(),
            controls: vec![None; COUNT * WIDTH].into_boxed_slice(),
            active: vec![0; COUNT * WIDTH].into_boxed_slice(),
            count: 0,
        }
    }
    fn remove(&mut self, index: usize) {
        if let Some(position) = self.active[..self.count]
            .iter()
            .position(|active| *active == index)
        {
            self.count -= 1;
            self.active[position] = self.active[self.count];
        }
        self.controls[index] = None;
        self.values[index / WIDTH].dynamic &= !(1 << (index % WIDTH));
    }
    pub fn values(&self, id: usize, voice: usize) -> Values {
        self.values[id * MAX_VOICES + voice]
    }
    pub fn rows(&self, id: usize) -> &[Values] {
        &self.values[id * MAX_VOICES..(id + 1) * MAX_VOICES]
    }
    pub fn set_value(
        &mut self,
        id: usize,
        voice: usize,
        parameter: Parameter,
        value: f64,
    ) -> Result<(), &'static str> {
        let (min, max) = parameter.voice_bounds()?;
        if !value.is_finite() || value < min || value > max {
            return Err("Voice control exceeds its native bounds");
        }
        let index = (id * MAX_VOICES + voice) * WIDTH + parameter.index(false);
        self.remove(index);
        self.values[index / WIDTH].values[index % WIDTH] = Some(value);
        self.values[index / WIDTH].assigned |= 1 << (index % WIDTH);
        Ok(())
    }
    pub fn set(
        &mut self,
        id: usize,
        voice: usize,
        parameter: Parameter,
        control: &Control,
        seconds: f64,
    ) -> Result<(), &'static str> {
        if let Control::Value(value) = control {
            return self.set_value(id, voice, parameter, *value);
        }
        parameter.voice_bounds()?;
        let index = (id * MAX_VOICES + voice) * WIDTH + parameter.index(false);
        let mut automation = Automation::new_ref(control, 0.0)?;
        automation.start_at(seconds);
        if self.controls[index].is_none() {
            self.active[self.count] = index;
            self.count += 1;
        }
        self.controls[index] = Some(automation);
        self.values[index / WIDTH].dynamic |= 1 << (index % WIDTH);
        Ok(())
    }
    pub fn tick(
        &mut self,
        snapshot: SignalSnapshot,
        position: f64,
        seconds: f64,
        bpm: f64,
    ) -> Result<(), &'static str> {
        for index in &self.active[..self.count] {
            let control = self.controls[*index]
                .as_mut()
                .expect("active voice automation");
            control.resolve_shared(snapshot, seconds);
            let value = control.value_with_tempo(position, seconds, bpm);
            let (min, max) = PARAMETERS[*index % WIDTH].voice_bounds()?;
            if !value.is_finite() || value < min - 1e-9 || value > max + 1e-9 {
                return Err("Voice automation exceeds its native bounds");
            }
            self.values[*index / WIDTH].values[*index % WIDTH] = Some(value.clamp(min, max));
            self.values[*index / WIDTH].assigned |= 1 << (*index % WIDTH);
        }
        Ok(())
    }
    pub fn clear_pan(&mut self, id: usize) {
        for voice in 0..MAX_VOICES {
            let index = (id * MAX_VOICES + voice) * WIDTH + Parameter::Pan.index(false);
            self.remove(index);
            self.values[index / WIDTH].values[index % WIDTH] = None;
            self.values[index / WIDTH].assigned &= !(1 << (index % WIDTH));
        }
    }
    #[inline(never)]
    pub fn clear_synth(&mut self, id: usize) {
        for row in id * MAX_VOICES..(id + 1) * MAX_VOICES {
            for index in row * WIDTH..(row + 1) * WIDTH {
                self.remove(index);
            }
            self.values[row] = Values::default();
        }
    }
    #[inline(never)]
    pub fn reset(&mut self) {
        self.count = 0;
        self.values.fill(Values::default());
        self.controls.fill(None);
    }
}
