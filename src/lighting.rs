use serde::{Deserialize, Serialize};

pub const MAX_LIGHTS: usize = 8;
pub const CONTROL_ID: u32 = u32::MAX;

fn channel(value: f32, maximum: f32) -> Result<(), String> {
    if value.is_finite() && (0.0..=maximum).contains(&value) {
        Ok(())
    } else {
        Err(format!(
            "Scene coefficient must be finite and between 0 and {maximum}"
        ))
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct Material {
    pub mode: u32,
    pub ambient: [f32; 3],
    pub diffuse: [f32; 3],
    pub specular: [f32; 3],
    pub shininess: f32,
    pub fresnel: [f32; 3],
}

impl Default for Material {
    fn default() -> Self {
        Self {
            mode: 0,
            ambient: [0.18; 3],
            diffuse: [0.82; 3],
            specular: [0.35; 3],
            shininess: 32.0,
            fresnel: [0.0, 0.0, 5.0],
        }
    }
}

impl Material {
    pub(crate) fn validate(self) -> Result<(), String> {
        if self.mode > 2 {
            return Err("Material mode must be native, normal, or Phong".into());
        }
        for value in self
            .ambient
            .into_iter()
            .chain(self.diffuse)
            .chain(self.specular)
        {
            channel(value, 1.0)?;
        }
        channel(self.shininess, 256.0)?;
        channel(self.fresnel[0], 1.0)?;
        channel(self.fresnel[1], 100.0)?;
        channel(self.fresnel[2], 32.0)?;
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Light {
    pub position: [f32; 3],
    pub color: [f32; 3],
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct Settings {
    pub lights: Vec<Light>,
    pub background: Option<[f32; 3]>,
    pub fog_color: Option<[f32; 3]>,
    pub animate: bool,
    pub blur: f32,
    pub invert: f32,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            lights: Vec::new(),
            background: None,
            fog_color: None,
            animate: true,
            blur: 0.0,
            invert: 0.0,
        }
    }
}

impl Settings {
    pub(crate) fn validate(&self) -> Result<(), String> {
        if self.lights.len() > MAX_LIGHTS {
            return Err("Scenes support at most eight lights".into());
        }
        for light in &self.lights {
            for value in light.position {
                if !value.is_finite() || !(-20.0..=20.0).contains(&value) {
                    return Err("Light coordinates must be between -20 and 20".into());
                }
            }
            for value in light.color {
                channel(value, 1.0)?;
            }
        }
        for color in self.background.iter().chain(&self.fog_color) {
            for value in color {
                channel(*value, 1.0)?;
            }
        }
        channel(self.blur, 1.0)?;
        channel(self.invert, 1.0)
    }
}
