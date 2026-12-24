use serde::{Deserialize, Serialize};

pub const MAX_TEXTURES: usize = 32;
// Separate texture controls from geometry sequence targets.
pub const ID_BASE: u32 = 0x8000_0000;

pub fn slot(id: u32) -> Result<usize, String> {
    let slot = id
        .checked_sub(ID_BASE)
        .ok_or("Invalid texture identifier")? as usize;
    if slot < MAX_TEXTURES {
        Ok(slot)
    } else {
        Err("Scenes support at most 32 textures".into())
    }
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Parameter {
    Scale,
    Radius,
    Strength,
    Time,
}

impl Parameter {
    pub fn bounds(self) -> (f64, f64) {
        match self {
            Self::Scale => (0.1, 128.0),
            Self::Radius => (0.01, 1.0),
            Self::Strength => (0.0, 1.0),
            Self::Time => (-1000.0, 1000.0),
        }
    }
    fn validate(self, value: f64) -> Result<(), String> {
        let (min, max) = self.bounds();
        // Stored precision keeps clipped mappings and restored snapshots inside their rounded bounds.
        let value = value as f32;
        if !value.is_finite() || !(min as f32..=max as f32).contains(&value) {
            return Err(format!(
                "Texture property must be finite and in [{min}, {max}]"
            ));
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Texture {
    pub kind: u32,
    pub scale: f32,
    pub radius: f32,
    pub strength: f32,
    pub time: f32,
}

impl Texture {
    pub fn value(self, parameter: Parameter) -> f64 {
        f64::from(match parameter {
            Parameter::Scale => self.scale,
            Parameter::Radius => self.radius,
            Parameter::Strength => self.strength,
            Parameter::Time => self.time,
        })
    }
    pub fn set(&mut self, parameter: Parameter, value: f64) -> Result<(), String> {
        if matches!(parameter, Parameter::Radius) && self.kind != 2 {
            return Err("Only dots textures support radius".into());
        }
        parameter.validate(value)?;
        let value = value as f32;
        match parameter {
            Parameter::Scale => self.scale = value,
            Parameter::Radius => self.radius = value,
            Parameter::Strength => self.strength = value,
            Parameter::Time => self.time = value,
        }
        Ok(())
    }
    pub fn validate(self) -> Result<(), String> {
        if !(1..=7).contains(&self.kind) {
            return Err("Unsupported native texture preset".into());
        }
        for parameter in [
            Parameter::Scale,
            Parameter::Radius,
            Parameter::Strength,
            Parameter::Time,
        ] {
            parameter
                .validate(self.value(parameter))
                .map_err(|_| "Invalid texture coefficient".to_string())?;
        }
        Ok(())
    }
}
