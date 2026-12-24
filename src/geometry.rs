use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Quat, Vec3};
use serde::{Deserialize, Serialize};

use crate::{
    engine::{Automation, Control},
    sequencing::{
        MAX_SEQUENCES, Schedule, SequenceAction, SequenceClock, SequenceTarget, ValueSequence,
    },
};

pub const MAX_NODES: usize = 64;
pub(crate) const SHADER: &str = concat!(
    include_str!("texture.wgsl"),
    "\n",
    include_str!("video.wgsl"),
    "\n",
    include_str!("scene.wgsl")
);

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum GeometryKind {
    Sphere,
    Box,
    Torus,
    Union,
    Difference,
    Intersection,
    SmoothUnion,
    Plane,
    Torus82,
    Twist,
    Repeat,
    RoundUnion,
    RoundIntersection,
    StairsUnion,
    Julia,
    Mandelbulb,
}

impl GeometryKind {
    fn code(self) -> f32 {
        match self {
            Self::Sphere => 0.0,
            Self::Box => 1.0,
            Self::Torus => 2.0,
            Self::Union => 3.0,
            Self::Difference => 4.0,
            Self::Intersection => 5.0,
            Self::SmoothUnion => 6.0,
            Self::Plane => 7.0,
            Self::Torus82 => 8.0,
            Self::Twist => 9.0,
            Self::Repeat => 10.0,
            Self::RoundUnion => 11.0,
            Self::RoundIntersection => 12.0,
            Self::StairsUnion => 13.0,
            Self::Julia => 14.0,
            Self::Mandelbulb => 15.0,
        }
    }
    fn primitive(self) -> bool {
        matches!(
            self,
            Self::Sphere
                | Self::Box
                | Self::Torus
                | Self::Plane
                | Self::Torus82
                | Self::Julia
                | Self::Mandelbulb
        )
    }
    fn domain(self) -> bool {
        matches!(self, Self::Twist | Self::Repeat)
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct GeometryNode {
    pub id: u32,
    pub kind: GeometryKind,
    pub parameters: [f32; 3],
    pub position: [f32; 3],
    pub rotation: [f32; 4],
    pub scale: f32,
    pub color: [f32; 3],
    pub roughness: f32,
    pub emission: f32,
    #[serde(default)]
    pub material: crate::lighting::Material,
    #[serde(default)]
    pub offset: f32,
    #[serde(default)]
    pub texture: Option<u32>,
    #[serde(default)]
    pub bump: Option<u32>,
    #[serde(default)]
    pub bump_amount: f32,
    pub children: Vec<u32>,
}

fn bounded(value: f32, min: f32, max: f32, name: &str) -> Result<(), String> {
    if value.is_finite() && (min..=max).contains(&value) {
        Ok(())
    } else {
        Err(format!("{name} must be finite and in [{min}, {max}]"))
    }
}

impl GeometryNode {
    fn validate(&self) -> Result<(), String> {
        if self.id >= crate::texture::ID_BASE {
            return Err("Invalid geometry identifier".into());
        }
        for id in self.texture.iter().chain(&self.bump) {
            crate::texture::slot(*id)?;
        }
        bounded(self.bump_amount, -0.05, 0.05, "Bump amount")?;
        for value in self.position {
            bounded(value, -10.0, 10.0, "Geometry position")?;
        }
        for value in self.color {
            bounded(value, 0.0, 1.0, "Material color")?;
        }
        bounded(self.scale, 0.05, 4.0, "Geometry scale")?;
        bounded(self.roughness, 0.0, 1.0, "Material roughness")?;
        bounded(self.emission, 0.0, 1.0, "Material emission")?;
        self.material.validate()?;
        let rotation = Quat::from_array(self.rotation);
        if !rotation.is_finite() || (rotation.length_squared() - 1.0).abs() > 0.001 {
            return Err("Geometry rotation must be a normalized quaternion".into());
        }
        for value in self.parameters {
            bounded(value, -20.0, 32.0, "Geometry parameter")?;
        }
        match self.kind {
            GeometryKind::Sphere => bounded(self.parameters[0], 0.05, 4.0, "Sphere radius")?,
            GeometryKind::Box => {
                for size in self.parameters {
                    bounded(size, 0.05, 2.0, "Box half-size")?;
                }
            }
            GeometryKind::Torus | GeometryKind::Torus82 => {
                bounded(self.parameters[0], 0.05, 2.0, "Torus radius")?;
                bounded(self.parameters[1], 0.02, 1.0, "Torus thickness")?;
            }
            GeometryKind::SmoothUnion => bounded(self.parameters[0], 0.01, 2.0, "CSG smoothing")?,
            GeometryKind::RoundUnion
            | GeometryKind::RoundIntersection
            | GeometryKind::StairsUnion => bounded(self.parameters[0], 0.0, 2.0, "CSG rounding")?,
            GeometryKind::Twist => bounded(self.parameters[0], -8.0, 8.0, "Twist amount")?,
            GeometryKind::Repeat => {
                for value in self.parameters {
                    bounded(value, 0.0, 4.0, "Repeat distance")?;
                    if value > 0.0 && value < 0.05 {
                        return Err("Repeat distance must be zero or at least 0.05".into());
                    }
                }
            }
            GeometryKind::Julia => bounded(self.parameters[0], 0.0, 16.0, "Julia fold")?,
            GeometryKind::Mandelbulb => bounded(self.parameters[0], 1.0, 16.0, "Mandelbulb fold")?,
            GeometryKind::Plane => {
                bounded(self.offset, -20.0, 20.0, "Plane distance")?;
                if (Vec3::from_array(self.parameters).length_squared() - 1.0).abs() > 0.001 {
                    return Err("Plane normal must be normalized".into());
                }
            }
            _ => {}
        }
        if matches!(self.kind, GeometryKind::StairsUnion) {
            bounded(self.parameters[1], 1.0, 32.0, "Stair count")?;
            if self.parameters[1].fract() != 0.0 {
                return Err("Stair count must be an integer".into());
            }
        }
        if self.children.len()
            != if self.kind.primitive() {
                0
            } else if self.kind.domain() {
                1
            } else {
                2
            }
        {
            return Err(
                "Primitives require no children, domain operations one, and CSG operations two"
                    .into(),
            );
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct Camera {
    pub position: [f32; 3],
    pub target: [f32; 3],
    pub fov: f32,
    pub fog: f32,
    pub quality: u32,
    pub rotation: f32,
    pub fractal: bool,
}

impl Default for Camera {
    fn default() -> Self {
        Self {
            position: [0.0, 0.0, 5.0],
            target: [0.0; 3],
            fov: 50.0,
            fog: 0.025,
            quality: 2,
            rotation: 0.0,
            fractal: false,
        }
    }
}

impl Camera {
    pub(crate) fn validate_fields(self) -> Result<(), String> {
        for value in self.position.into_iter().chain(self.target) {
            bounded(value, -20.0, 20.0, "Camera coordinate")?;
        }
        bounded(self.fov, 10.0, 120.0, "Camera field of view")?;
        bounded(self.fog, 0.0, 1.0, "Fog")?;
        bounded(self.rotation, -1000.0, 1000.0, "Camera rotation")?;
        if !(1..=3).contains(&self.quality) {
            return Err("Graphics quality must be low, med, or high".into());
        }
        Ok(())
    }
    pub fn validate(self) -> Result<(), String> {
        self.validate_fields()?;
        let direction = Vec3::from_array(self.target) - Vec3::from_array(self.position);
        if direction.length_squared() < 1e-6
            || direction.normalize().cross(Vec3::Y).length_squared() < 1e-6
        {
            return Err(
                "Camera must look in a non-zero direction that is not parallel to the up axis"
                    .into(),
            );
        }
        Ok(())
    }
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct GpuNode {
    pub inverse: [[f32; 4]; 4],
    pub shape: [f32; 4],
    pub color: [f32; 4],
    pub extra: [f32; 4],
    pub ambient: [f32; 4],
    pub diffuse: [f32; 4],
    pub specular: [f32; 4],
    pub fresnel: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct GpuLight {
    pub position: [f32; 4],
    pub color: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct GpuTexture {
    pub settings: [f32; 4],
    pub time: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct Uniform {
    pub eye: [f32; 4],
    pub forward: [f32; 4],
    pub right: [f32; 4],
    pub up: [f32; 4],
    pub settings: [f32; 4],
    pub background: [f32; 4],
    pub fog_color: [f32; 4],
    pub lighting: [f32; 4],
    pub lights: [GpuLight; crate::lighting::MAX_LIGHTS],
    pub textures: [GpuTexture; crate::texture::MAX_TEXTURES],
    pub bumps: [[f32; 4]; MAX_NODES / 4],
    pub nodes: [GpuNode; MAX_NODES],
    pub video: crate::video::Uniform,
}

#[derive(Clone, Debug)]
pub struct Scene {
    pub radius: f32,
    pub position: [f32; 3],
    pub color: [f32; 3],
    pub visible: bool,
    pub camera: Camera,
    pub settings: Box<crate::lighting::Settings>,
    pub textures: Box<[Option<crate::texture::Texture>; crate::texture::MAX_TEXTURES]>,
    pub video: crate::video::Canvas,
    animation_time: f32,
    pub nodes: Vec<GeometryNode>,
    root: Option<u32>,
}

#[derive(Clone, Copy)]
struct DomainTransform {
    matrix: Mat4,
    scale: f32,
    link: u32,
}

impl Default for Scene {
    fn default() -> Self {
        Self {
            radius: 1.0,
            position: [0.0; 3],
            color: [0.3, 0.7, 1.0],
            visible: false,
            camera: Camera::default(),
            settings: Box::default(),
            textures: Box::new([None; crate::texture::MAX_TEXTURES]),
            video: Default::default(),
            animation_time: 0.0,
            nodes: Vec::new(),
            root: None,
        }
    }
}

impl Scene {
    pub(crate) fn uses_bump_budget(&self) -> bool {
        self.nodes.iter().any(|node| {
            node.bump_amount != 0.0
                && node
                    .bump
                    .and_then(|id| self.textures[crate::texture::slot(id).ok()?])
                    .is_some_and(|texture| texture.strength > 0.0)
        })
    }
    pub fn control_value(&self, id: u32, parameter: GraphicParameter) -> Option<f64> {
        if parameter.scene_parameter() {
            if id != crate::lighting::CONTROL_ID {
                return None;
            }
            Some(f64::from(match parameter {
                GraphicParameter::Blur => self.settings.blur,
                GraphicParameter::Invert => self.settings.invert,
                GraphicParameter::Fog => self.camera.fog,
                GraphicParameter::CameraX => self.camera.position[0],
                GraphicParameter::CameraY => self.camera.position[1],
                GraphicParameter::CameraZ => self.camera.position[2],
                GraphicParameter::CameraRotation => self.camera.rotation,
                GraphicParameter::CameraFov => self.camera.fov,
                _ => unreachable!(),
            }))
        } else if let Some(property) = parameter.texture_parameter() {
            self.textures
                .get(crate::texture::slot(id).ok()?)?
                .map(|texture| texture.value(property))
        } else {
            self.nodes
                .iter()
                .find(|node| node.id == id)
                .map(|node| parameter.value(node))
        }
    }
    fn apply_control(
        &mut self,
        id: u32,
        parameter: GraphicParameter,
        value: f64,
    ) -> Result<(), String> {
        if parameter.scene_parameter() {
            if id != crate::lighting::CONTROL_ID {
                return Err("Invalid scene control identifier".into());
            }
            let (min, max) = parameter.bounds();
            if !value.is_finite() || !(min..=max).contains(&value) {
                return Err("Scene control exceeds its bounds".into());
            }
            let value = value as f32;
            match parameter {
                GraphicParameter::Blur => self.settings.blur = value,
                GraphicParameter::Invert => self.settings.invert = value,
                GraphicParameter::Fog => self.camera.fog = value,
                GraphicParameter::CameraX => self.camera.position[0] = value,
                GraphicParameter::CameraY => self.camera.position[1] = value,
                GraphicParameter::CameraZ => self.camera.position[2] = value,
                GraphicParameter::CameraRotation => self.camera.rotation = value,
                GraphicParameter::CameraFov => self.camera.fov = value,
                _ => unreachable!(),
            }
        } else if let Some(property) = parameter.texture_parameter() {
            let texture = self.textures[crate::texture::slot(id)?]
                .as_mut()
                .ok_or("Texture was cleared or does not exist")?;
            texture.set(property, value)?;
        } else if let Some(node) = self.nodes.iter_mut().find(|node| node.id == id) {
            parameter.apply(node, value)?;
        }
        Ok(())
    }

    pub(crate) fn uses_fractal_budget(&self) -> bool {
        self.camera.fractal
            || self
                .nodes
                .iter()
                .any(|node| matches!(node.kind, GeometryKind::Julia | GeometryKind::Mandelbulb))
    }

    pub fn from_nodes(root: u32, nodes: Vec<GeometryNode>) -> Result<Self, String> {
        if nodes.is_empty() || nodes.len() > 32 {
            return Err("Scenes require 1 to 32 unique nodes".into());
        }
        for (index, node) in nodes.iter().enumerate() {
            node.validate()?;
            if nodes[..index].iter().any(|existing| existing.id == node.id) {
                return Err("Geometry ids must be unique".into());
            }
        }
        let mut scene = Self {
            nodes,
            root: Some(root),
            visible: true,
            ..Default::default()
        };
        scene.sync_preview();
        scene.uniform(0.0, 1.0)?;
        Ok(scene)
    }
    fn sync_preview(&mut self) {
        if let Some(root) = self
            .root
            .and_then(|id| self.nodes.iter().find(|node| node.id == id))
        {
            self.radius = root.parameters[0];
            self.position = root.position;
            self.color = root.color;
        }
    }
    fn compile(
        &self,
        id: u32,
        parent: DomainTransform,
        depth: usize,
        output: &mut Uniform,
        count: &mut usize,
    ) -> Result<(), String> {
        if depth > 16 {
            return Err("CSG graph is cyclic or deeper than 16 levels".into());
        }
        let node = self
            .nodes
            .iter()
            .find(|node| node.id == id)
            .ok_or("CSG graph refers to a missing node")?;
        let local = Mat4::from_scale_rotation_translation(
            Vec3::splat(node.scale),
            Quat::from_array(node.rotation),
            Vec3::from_array(node.position),
        );
        let transform = parent.matrix * local;
        let scale = transform.x_axis.truncate().length() * parent.scale;
        bounded(scale, 0.0001, 10000.0, "Combined geometry scale")?;
        if !node.kind.domain() {
            for child in &node.children {
                self.compile(
                    *child,
                    DomainTransform {
                        matrix: transform,
                        ..parent
                    },
                    depth + 1,
                    output,
                    count,
                )?;
            }
        }
        if *count == MAX_NODES {
            return Err("Expanded CSG graph exceeds 64 nodes".into());
        }
        output.nodes[*count] = GpuNode {
            inverse: transform.inverse().to_cols_array_2d(),
            shape: [
                node.parameters[0],
                node.parameters[1],
                node.parameters[2],
                node.kind.code(),
            ],
            color: [node.color[0], node.color[1], node.color[2], node.roughness],
            extra: [
                scale,
                if matches!(node.kind, GeometryKind::Plane) {
                    node.offset
                } else {
                    node.parameters[0]
                },
                node.emission,
                parent.link as f32,
            ],
            ambient: Vec3::from_array(node.material.ambient)
                .extend(node.material.mode as f32)
                .to_array(),
            diffuse: Vec3::from_array(node.material.diffuse)
                .extend(node.material.shininess)
                .to_array(),
            specular: Vec3::from_array(node.material.specular)
                .extend(
                    node.texture
                        .map_or(0.0, |id| (id - crate::texture::ID_BASE + 1) as f32),
                )
                .to_array(),
            fresnel: Vec3::from_array(node.material.fresnel)
                .extend(
                    node.bump
                        .map_or(0.0, |id| (id - crate::texture::ID_BASE + 1) as f32),
                )
                .to_array(),
        };
        output.bumps[*count / 4][*count % 4] = node.bump_amount;
        *count += 1;
        if node.kind.domain() {
            // Emit deformations first so children can reference their coordinate chain.
            let link = *count as u32;
            self.compile(
                node.children[0],
                DomainTransform {
                    matrix: Mat4::IDENTITY,
                    scale,
                    link,
                },
                depth + 1,
                output,
                count,
            )?;
        }
        Ok(())
    }
    pub fn uniform(&self, time: f32, aspect: f32) -> Result<Uniform, String> {
        self.camera.validate()?;
        self.settings.validate()?;
        let forward = Quat::from_rotation_y(self.camera.rotation)
            * (Vec3::from_array(self.camera.target) - Vec3::from_array(self.camera.position))
                .normalize();
        let right = forward.cross(Vec3::Y).normalize();
        let up = right.cross(forward);
        let lens = (self.camera.fov.to_radians() * 0.5).tan();
        let mut output = Uniform::zeroed();
        output.video = *self.video.uniform;
        output.eye = Vec3::from_array(self.camera.position)
            .extend([6.0, 8.0, 12.0][self.camera.quality as usize - 1])
            .to_array();
        output.forward = forward
            .extend(if self.uses_bump_budget() {
                [128.0, 192.0, 256.0][self.camera.quality as usize - 1]
            } else if self.uses_fractal_budget() {
                [48.0, 64.0, 96.0][self.camera.quality as usize - 1]
            } else {
                [48.0, 96.0, 192.0][self.camera.quality as usize - 1]
            })
            .to_array();
        output.right = (right * lens * aspect).extend(0.0).to_array();
        let slope = self
            .nodes
            .iter()
            .filter_map(|node| {
                node.bump
                    .and_then(|id| self.textures[crate::texture::slot(id).ok()?])
                    .map(|texture| {
                        node.bump_amount.abs() * texture.scale.min(16.0) * texture.strength * 32.0
                    })
            })
            .fold(0.0, f32::max);
        output.up = (up * lens).extend(1.0 / (1.0 + slope)).to_array();
        output.settings = [
            0.0,
            self.camera.fog,
            if self.settings.animate {
                time
            } else {
                self.animation_time
            },
            if self.visible { 1.0 } else { 0.0 },
        ];
        output.background = Vec3::from_array(self.settings.background.unwrap_or_default())
            .extend(f32::from(self.settings.background.is_some()))
            .to_array();
        output.fog_color = Vec3::from_array(self.settings.fog_color.unwrap_or_default())
            .extend(f32::from(self.settings.fog_color.is_some()))
            .to_array();
        output.lighting = [
            self.settings.lights.len() as f32,
            self.settings.blur,
            self.settings.invert,
            0.0,
        ];
        for (output, light) in output.lights.iter_mut().zip(&self.settings.lights) {
            output.position = Vec3::from_array(light.position).extend(1.0).to_array();
            output.color = Vec3::from_array(light.color).extend(0.0).to_array();
        }
        for (output, texture) in output.textures.iter_mut().zip(self.textures.iter()) {
            if let Some(texture) = texture {
                texture.validate()?;
                output.settings = [
                    texture.kind as f32,
                    texture.scale,
                    texture.radius,
                    texture.strength,
                ];
                output.time = [texture.time, 0.0, 0.0, 0.0];
            }
        }
        let mut count = 0;
        if let Some(root) = self.root {
            self.compile(
                root,
                DomainTransform {
                    matrix: Mat4::IDENTITY,
                    scale: 1.0,
                    link: 0,
                },
                0,
                &mut output,
                &mut count,
            )?;
        } else if self.visible {
            bounded(self.radius, 0.05, 2.0, "Sphere radius")?;
            output.nodes[0] = GpuNode {
                inverse: Mat4::from_translation(Vec3::from_array(self.position))
                    .inverse()
                    .to_cols_array_2d(),
                shape: [self.radius, 0.0, 0.0, 0.0],
                color: [self.color[0], self.color[1], self.color[2], 0.4],
                extra: [1.0, 0.0, 0.0, 0.0],
                ..GpuNode::zeroed()
            };
            count = 1;
        }
        output.settings[0] = count as f32;
        Ok(output)
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum GraphicParameter {
    Radius,
    Size,
    X,
    Y,
    Z,
    Rotation,
    Amount,
    DistanceX,
    DistanceY,
    DistanceZ,
    Fold,
    C,
    TextureScale,
    TextureRadius,
    TextureStrength,
    TextureTime,
    Blur,
    Invert,
    Fog,
    CameraX,
    CameraY,
    CameraZ,
    CameraRotation,
    CameraFov,
}

impl GraphicParameter {
    pub(crate) fn scene_parameter(self) -> bool {
        matches!(
            self,
            Self::Blur
                | Self::Invert
                | Self::Fog
                | Self::CameraX
                | Self::CameraY
                | Self::CameraZ
                | Self::CameraRotation
                | Self::CameraFov
        )
    }
    fn texture_parameter(self) -> Option<crate::texture::Parameter> {
        use crate::texture::Parameter;
        match self {
            Self::TextureScale => Some(Parameter::Scale),
            Self::TextureRadius => Some(Parameter::Radius),
            Self::TextureStrength => Some(Parameter::Strength),
            Self::TextureTime => Some(Parameter::Time),
            _ => None,
        }
    }
    pub fn bounds(self) -> (f64, f64) {
        match self {
            Self::Radius => (0.05, 4.0),
            Self::Size => (0.05, 2.0),
            Self::X | Self::Y | Self::Z => (-10.0, 10.0),
            Self::Rotation => (-36000.0, 36000.0),
            Self::Amount => (-8.0, 8.0),
            Self::DistanceX | Self::DistanceY | Self::DistanceZ => (0.05, 4.0),
            Self::Fold => (0.0, 16.0),
            Self::C => (0.0, 2.0),
            Self::Blur | Self::Invert | Self::Fog => (0.0, 1.0),
            Self::CameraX | Self::CameraY | Self::CameraZ => (-20.0, 20.0),
            Self::CameraRotation => (-1000.0, 1000.0),
            Self::CameraFov => (10.0, 120.0),
            Self::TextureScale
            | Self::TextureRadius
            | Self::TextureStrength
            | Self::TextureTime => self.texture_parameter().unwrap().bounds(),
        }
    }
    fn apply(self, node: &mut GeometryNode, value: f64) -> Result<(), String> {
        let value = value as f32;
        match self {
            Self::Radius
                if matches!(
                    node.kind,
                    GeometryKind::Sphere | GeometryKind::Torus | GeometryKind::Torus82
                ) =>
            {
                bounded(
                    value,
                    0.05,
                    if matches!(node.kind, GeometryKind::Sphere) {
                        4.0
                    } else {
                        2.0
                    },
                    "Radius",
                )?;
                node.parameters[0] = value
            }
            Self::Size if matches!(node.kind, GeometryKind::Box) => node.parameters = [value; 3],
            Self::X => node.position[0] = value,
            Self::Y => node.position[1] = value,
            Self::Z => node.position[2] = value,
            Self::Rotation => node.rotation = Quat::from_rotation_y(value.to_radians()).to_array(),
            Self::Amount if matches!(node.kind, GeometryKind::Twist) => node.parameters[0] = value,
            Self::DistanceX | Self::DistanceY | Self::DistanceZ
                if matches!(node.kind, GeometryKind::Repeat) =>
            {
                let index = match self {
                    Self::DistanceX => 0,
                    Self::DistanceY => 1,
                    _ => 2,
                };
                node.parameters[index] = value;
            }
            Self::Fold if matches!(node.kind, GeometryKind::Julia | GeometryKind::Mandelbulb) => {
                bounded(
                    value,
                    if matches!(node.kind, GeometryKind::Julia) {
                        0.0
                    } else {
                        1.0
                    },
                    16.0,
                    "Fractal fold",
                )?;
                node.parameters[0] = value;
            }
            Self::C
                if matches!(
                    node.kind,
                    GeometryKind::RoundUnion
                        | GeometryKind::RoundIntersection
                        | GeometryKind::StairsUnion
                ) =>
            {
                node.parameters[0] = value
            }
            _ => return Err("Graphics property is incompatible with its geometry".into()),
        }
        Ok(())
    }
    fn value(self, node: &GeometryNode) -> f64 {
        f64::from(match self {
            Self::Radius | Self::Size => node.parameters[0],
            Self::X => node.position[0],
            Self::Y => node.position[1],
            Self::Z => node.position[2],
            Self::Rotation => Quat::from_array(node.rotation)
                .to_euler(glam::EulerRot::YXZ)
                .0
                .to_degrees(),
            Self::Amount | Self::Fold | Self::C | Self::DistanceX => node.parameters[0],
            Self::DistanceY => node.parameters[1],
            Self::DistanceZ => node.parameters[2],
            Self::TextureScale
            | Self::TextureRadius
            | Self::TextureStrength
            | Self::TextureTime
            | Self::Blur
            | Self::Invert
            | Self::Fog
            | Self::CameraX
            | Self::CameraY
            | Self::CameraZ
            | Self::CameraRotation
            | Self::CameraFov => 0.0,
        })
    }
}

#[derive(Clone, Debug)]
pub enum GraphicsCommand {
    VideoDraw(crate::video::Draw),
    VideoDrawing(Option<std::sync::Arc<crate::callbacks::Program>>),
    VideoGraph(crate::video::Graph),
    VideoClear,
    AudioMap {
        id: u32,
        parameter: GraphicParameter,
        mapping: crate::analysis::Mapping,
    },
    TextureCreate {
        id: u32,
        texture: crate::texture::Texture,
    },
    Settings(crate::lighting::Settings),
    Stop,
    PatternCreate {
        id: u16,
        initial: std::sync::Arc<crate::live_patterns::Initial>,
    },
    PatternOperation {
        id: u16,
        operation: crate::live_patterns::Operation,
        data: Option<std::sync::Arc<crate::live_patterns::Data>>,
    },
    PatternSequence {
        id: u16,
        kind: crate::live_patterns::Kind,
        sequence: std::sync::Arc<crate::live_patterns::CompiledSequence>,
    },
    PatternRelease {
        ids: std::sync::Arc<[u16]>,
    },
    ResetSignals,
    Modulate {
        id: usize,
        target: SequenceTarget,
        scale: f64,
        connect: bool,
    },
    SignalCreate {
        id: usize,
        signal: crate::signals::Signal,
    },
    SignalUpdate {
        id: usize,
        signal: crate::signals::Signal,
        parameter: u8,
        control: Box<Control>,
    },
    Scene(Scene),
    Clear,
    Quantize(f64),
    Camera(Camera),
    CameraSnapshot {
        camera: Camera,
        target_changed: bool,
    },
    Control {
        id: u32,
        parameter: GraphicParameter,
        control: Box<Control>,
    },
    SequenceControl {
        target: SequenceTarget,
        number: Option<u8>,
        action: SequenceAction,
        delay: f64,
    },
}

#[derive(Clone, Default)]
pub struct World {
    pub scene: Scene,
    controls: Vec<(u32, GraphicParameter, Automation)>,
    sequences: Vec<(u32, GraphicParameter, SequenceClock, ValueSequence)>,
    seconds: f64,
    quantize: f64,
    signals: crate::signals::SignalBank,
    patterns: crate::live_patterns::Bank,
    signal_snapshot: Option<crate::signals::SignalSnapshot>,
    signal_routes: Vec<(usize, u32, GraphicParameter, f64)>,
    analysis_snapshot: Option<crate::analysis::Snapshot>,
    audio_maps: Vec<(u32, GraphicParameter, crate::analysis::Mapping, bool)>,
    video: crate::video::State,
    video_error: Option<String>,
    video_underlay_visible: bool,
}

impl World {
    fn controlled_values(&self) -> Vec<(u32, GraphicParameter, f64)> {
        self.controls
            .iter()
            .map(|(id, parameter, _)| (id, parameter))
            .chain(
                self.audio_maps
                    .iter()
                    .map(|(id, parameter, _, _)| (id, parameter)),
            )
            .filter_map(|(id, parameter)| {
                self.scene
                    .control_value(*id, *parameter)
                    .map(|value| (*id, *parameter, value))
            })
            .collect()
    }
    fn restore_controls(&mut self, values: &[(u32, GraphicParameter, f64)]) -> Result<(), String> {
        for (id, parameter, value) in values {
            self.scene.apply_control(*id, *parameter, *value)?;
        }
        self.scene.sync_preview();
        Ok(())
    }
    pub fn apply(&mut self, command: GraphicsCommand, position: f64) -> Result<(), String> {
        self.apply_at(command, position, self.seconds)
    }
    pub fn apply_at(
        &mut self,
        command: GraphicsCommand,
        position: f64,
        seconds: f64,
    ) -> Result<(), String> {
        self.seconds = seconds;
        match command {
            GraphicsCommand::VideoDraw(draw) => {
                let old_mode = self.scene.video.uniform.settings[0];
                let old_visible = self.scene.visible;
                self.scene.video.apply(draw)?;
                self.video.draw(None)?;
                if old_mode < 0.5 {
                    self.video_underlay_visible = old_visible;
                }
                self.video_error = None;
                self.scene.visible = true;
            }
            GraphicsCommand::VideoDrawing(program) => {
                self.video.draw(program)?;
                self.video_error = None;
            }
            GraphicsCommand::VideoGraph(graph) => {
                self.video.graph(graph)?;
                self.video_error = None;
            }
            GraphicsCommand::VideoClear => {
                if self.scene.video.uniform.settings[0] > 0.5 {
                    self.scene.visible = self.video_underlay_visible;
                }
                self.video.clear();
                self.scene.video = Default::default();
                self.video_error = None;
                self.video_underlay_visible = false;
            }
            GraphicsCommand::TextureCreate { id, texture } => {
                let slot = crate::texture::slot(id)?;
                texture.validate()?;
                if self.scene.textures[slot].is_some() {
                    return Err("Texture identifier is already in use".into());
                }
                self.scene.textures[slot] = Some(texture);
            }
            GraphicsCommand::Settings(settings) => {
                settings.validate()?;
                let values = self.controlled_values();
                if self.scene.settings.animate && !settings.animate {
                    self.scene.animation_time = seconds as f32;
                }
                *self.scene.settings = settings;
                self.restore_controls(&values)?;
            }
            GraphicsCommand::Stop => {
                self.video.stop();
                for (_, _, clock, _) in &mut self.sequences {
                    clock.running = false;
                }
                for (_, _, _, running) in &mut self.audio_maps {
                    *running = false;
                }
            }
            GraphicsCommand::PatternCreate { id, initial } => {
                self.patterns.create(id, &initial).map_err(str::to_owned)?
            }
            GraphicsCommand::PatternOperation {
                id,
                operation,
                data,
            } => self
                .patterns
                .apply(id, operation, data.as_deref())
                .map_err(str::to_owned)?,
            GraphicsCommand::PatternSequence { id, kind, sequence } => self
                .patterns
                .sequence(
                    id,
                    kind,
                    &sequence,
                    crate::signals::SignalTime {
                        position,
                        seconds,
                        quantize: self.quantize,
                    },
                )
                .map_err(str::to_owned)?,
            GraphicsCommand::PatternRelease { ids } => {
                for id in ids.iter() {
                    self.patterns.release(*id).map_err(str::to_owned)?;
                }
            }
            GraphicsCommand::ResetSignals => {
                self.patterns.reset();
                self.signals.reset();
                self.signal_snapshot = None;
            }
            GraphicsCommand::Modulate {
                id,
                target,
                scale,
                connect,
            } => {
                let SequenceTarget::Graphic {
                    id: target_id,
                    property,
                } = target
                else {
                    return Err("Signal connection requires a graphics property".into());
                };
                target.validate()?;
                if !scale.is_finite() || !(1.0..=2.0).contains(&scale) {
                    return Err("Invalid signal connection scale".into());
                }
                self.signals
                    .bind(id, -1000000.0, 1000000.0)
                    .map_err(str::to_owned)?;
                if !connect {
                    self.signal_routes.retain(|entry| {
                        !(entry.0 == id && entry.1 == target_id && entry.2 == property)
                    });
                    return Ok(());
                }
                let value = self
                    .scene
                    .control_value(target_id, property)
                    .ok_or("Signal connection target does not exist")?;
                if !self
                    .controls
                    .iter()
                    .any(|entry| entry.0 == target_id && entry.1 == property)
                {
                    if self.controls.len() == 64 {
                        return Err("At most 64 graphics property controls are supported".into());
                    }
                    self.controls
                        .push((target_id, property, Automation::constant(value)));
                }
                self.signal_routes.retain(|entry| {
                    !(entry.0 == id && entry.1 == target_id && entry.2 == property)
                });
                if connect {
                    if self.signal_routes.len() == 64 {
                        return Err("At most 64 signal connections are supported".into());
                    }
                    self.signal_routes.push((id, target_id, property, scale));
                }
            }
            GraphicsCommand::SignalCreate { id, signal } => self
                .signals
                .create(id, signal, seconds)
                .map_err(str::to_owned)?,
            GraphicsCommand::SignalUpdate {
                id,
                signal,
                parameter,
                control,
            } => {
                let bounds = signal
                    .parameter_bounds(parameter)
                    .ok_or("Signal parameter does not exist")?;
                let target = SequenceTarget::Signal { id, parameter };
                self.patterns
                    .set_limits(target, bounds)
                    .map_err(str::to_owned)?;
                if let Control::Pattern(pattern) = &*control {
                    let binding = crate::live_patterns::Binding {
                        limits: bounds,
                        ..pattern.binding
                    };
                    self.patterns
                        .bind(
                            target,
                            pattern.schedule.number,
                            binding,
                            (1, pattern.value_count),
                        )
                        .map_err(str::to_owned)?;
                }
                self.signals
                    .update(
                        id,
                        signal,
                        parameter,
                        &control,
                        crate::signals::SignalTime {
                            position,
                            seconds,
                            quantize: self.quantize,
                        },
                    )
                    .map_err(str::to_owned)?;
            }
            GraphicsCommand::Quantize(grid) => self.quantize = grid,
            GraphicsCommand::Scene(mut scene) => {
                if self.scene.video.uniform.settings[0] > 0.5 {
                    self.video_underlay_visible = scene.visible;
                    scene.visible = true;
                }
                let values = self.controlled_values();
                scene.camera = self.scene.camera;
                scene.settings = self.scene.settings.clone();
                scene.animation_time = self.scene.animation_time;
                scene.textures = self.scene.textures.clone();
                scene.video = self.scene.video.clone();
                for node in &scene.nodes {
                    for id in node.texture.iter().chain(&node.bump) {
                        if scene.textures[crate::texture::slot(*id)?].is_none() {
                            return Err("Geometry references a cleared or unknown texture".into());
                        }
                    }
                }
                self.scene = scene;
                self.restore_controls(&values)?;
            }
            GraphicsCommand::Clear => {
                self.video.clear();
                self.scene.video = Default::default();
                self.video_error = None;
                self.video_underlay_visible = false;
                self.audio_maps.clear();
                *self.scene.settings = Default::default();
                self.scene.animation_time = 0.0;
                self.scene.camera.fog = 0.025;
                self.scene.camera.rotation = 0.0;
                self.scene.textures.fill(None);
                self.signal_routes.clear();
                self.scene.visible = false;
                self.scene.nodes.clear();
                self.scene.root = None;
                self.controls.clear();
                self.sequences.clear();
            }
            GraphicsCommand::Camera(camera) => {
                camera.validate()?;
                let values = self.controlled_values();
                self.scene.camera = camera;
                self.restore_controls(&values)?;
            }
            GraphicsCommand::CameraSnapshot {
                mut camera,
                target_changed,
            } => {
                // Worker snapshots cannot describe native camera sequence progress.
                camera.position = self.scene.camera.position;
                if !target_changed {
                    camera.target = self.scene.camera.target;
                }
                camera.fov = self.scene.camera.fov;
                camera.fog = self.scene.camera.fog;
                camera.rotation = self.scene.camera.rotation;
                self.apply_at(GraphicsCommand::Camera(camera), position, seconds)?;
            }
            GraphicsCommand::Control {
                id,
                parameter,
                control,
            } => {
                SequenceTarget::Graphic {
                    id,
                    property: parameter,
                }
                .validate()?;
                if (parameter.texture_parameter().is_some() || parameter.scene_parameter())
                    && self.scene.control_value(id, parameter).is_none()
                {
                    return Err("Texture was cleared or does not exist".into());
                }
                let (min, max) = parameter.bounds();
                if let Control::Value(value) = *control {
                    self.scene.apply_control(id, parameter, value)?;
                }
                self.audio_maps
                    .retain(|entry| entry.0 != id || entry.1 != parameter);
                match &*control {
                    Control::Signal(signal) => self
                        .signals
                        .bind_source(*signal, min, max)
                        .map_err(str::to_owned)?,
                    Control::Pattern(pattern) => {
                        self.patterns
                            .bind(
                                SequenceTarget::Graphic {
                                    id,
                                    property: parameter,
                                },
                                pattern.schedule.number,
                                pattern.binding,
                                (1, pattern.value_count),
                            )
                            .map_err(str::to_owned)?;
                        if let Some(signal) = pattern.signal {
                            self.signals
                                .bind_source(signal, min, max)
                                .map_err(str::to_owned)?;
                        }
                    }
                    _ => {}
                }
                if let Control::Pattern(pattern) = *control {
                    pattern.schedule.validate()?;
                    let sequence = ValueSequence::new(pattern);
                    let clock =
                        SequenceClock::new(pattern.schedule, position, seconds, self.quantize);
                    if let Some(entry) = self.sequences.iter_mut().find(|entry| {
                        entry.0 == id
                            && entry.1 == parameter
                            && entry.2.number == pattern.schedule.number
                    }) {
                        entry.2 = clock;
                        entry.3 = sequence;
                    } else if self.sequences.len() < MAX_SEQUENCES {
                        self.sequences.push((id, parameter, clock, sequence));
                    } else {
                        return Err("At most 64 graphics sequences are supported".into());
                    }
                    return Ok(());
                }
                let mut automation = Automation::new(*control, position)?;
                automation.start_at(seconds);
                let entry = (id, parameter, automation);
                if let Some(existing) = self
                    .controls
                    .iter_mut()
                    .find(|entry| entry.0 == id && entry.1 == parameter)
                {
                    *existing = entry;
                } else if self.controls.len() < 64 {
                    self.controls.push(entry);
                } else {
                    return Err("At most 64 graphics property controls are supported".into());
                }
            }
            GraphicsCommand::AudioMap {
                id,
                parameter,
                mapping,
            } => {
                mapping.validate().map_err(str::to_owned)?;
                SequenceTarget::Graphic {
                    id,
                    property: parameter,
                }
                .validate()
                .map_err(str::to_owned)?;
                if (parameter.texture_parameter().is_some() || parameter.scene_parameter())
                    && self.scene.control_value(id, parameter).is_none()
                {
                    return Err("Audio mapping target was cleared or does not exist".into());
                }
                let replacing = self
                    .audio_maps
                    .iter()
                    .any(|entry| entry.0 == id && entry.1 == parameter);
                if !replacing && self.audio_maps.len() == 64 {
                    return Err("At most 64 audio-to-graphics mappings are supported".into());
                }
                self.scene.apply_control(
                    id,
                    parameter,
                    mapping.value(self.analysis_snapshot, parameter.bounds()),
                )?;
                self.controls
                    .retain(|entry| entry.0 != id || entry.1 != parameter);
                self.sequences
                    .retain(|entry| entry.0 != id || entry.1 != parameter);
                self.signal_routes
                    .retain(|entry| entry.1 != id || entry.2 != parameter);
                self.audio_maps
                    .retain(|entry| entry.0 != id || entry.1 != parameter);
                self.audio_maps.push((id, parameter, mapping, true));
                self.scene.sync_preview();
            }
            GraphicsCommand::SequenceControl {
                target,
                number,
                action,
                delay,
            } => {
                if let SequenceTarget::Pattern { id, operation, .. } = target {
                    self.patterns
                        .control(
                            id,
                            operation,
                            number,
                            action,
                            delay,
                            crate::signals::SignalTime {
                                position,
                                seconds,
                                quantize: self.quantize,
                            },
                        )
                        .map_err(str::to_owned)?;
                    return Ok(());
                }
                if matches!(target, SequenceTarget::Signal { .. }) {
                    self.signals
                        .control(
                            target,
                            number,
                            action,
                            delay,
                            crate::signals::SignalTime {
                                position,
                                seconds,
                                quantize: self.quantize,
                            },
                        )
                        .map_err(str::to_owned)?;
                    if matches!(action, SequenceAction::Clear) {
                        self.patterns
                            .detach(target, number)
                            .map_err(str::to_owned)?;
                    }
                    return Ok(());
                }
                let mut found = false;
                target.validate()?;
                Schedule {
                    number: number.unwrap_or(0),
                    delay,
                }
                .validate()?;
                if number.is_none() {
                    for (id, parameter, _, running) in &mut self.audio_maps {
                        if target.matches(SequenceTarget::Graphic {
                            id: *id,
                            property: *parameter,
                        }) {
                            *running = matches!(action, SequenceAction::Start);
                        }
                    }
                    if matches!(action, SequenceAction::Clear) {
                        self.audio_maps.retain(|(id, parameter, _, _)| {
                            !target.matches(SequenceTarget::Graphic {
                                id: *id,
                                property: *parameter,
                            })
                        });
                    }
                }
                for (id, parameter, clock, _) in &mut self.sequences {
                    if target.matches(SequenceTarget::Graphic {
                        id: *id,
                        property: *parameter,
                    }) && number.is_none_or(|number| number == clock.number)
                    {
                        found = true;
                        match action {
                            SequenceAction::Stop | SequenceAction::Clear => clock.running = false,
                            SequenceAction::Start => {
                                clock.start(delay, position, seconds, self.quantize)
                            }
                        }
                    }
                }
                if !found && number.is_some() {
                    return Err("Graphics sequence does not exist".into());
                }
                if matches!(action, SequenceAction::Clear) {
                    self.patterns
                        .detach(target, number)
                        .map_err(str::to_owned)?;
                    self.sequences.retain(|(id, parameter, clock, _)| {
                        !(target.matches(SequenceTarget::Graphic {
                            id: *id,
                            property: *parameter,
                        }) && number.is_none_or(|number| number == clock.number))
                    });
                }
            }
        }
        Ok(())
    }
    pub fn tick(&mut self, position: f64, seconds: f64) -> Result<(), String> {
        self.tick_with_tempo(position, seconds, 120.0)
    }
    pub fn tick_with_tempo(&mut self, position: f64, seconds: f64, bpm: f64) -> Result<(), String> {
        self.seconds = seconds;
        if !self.scene.settings.animate {
            return Ok(());
        }
        self.patterns
            .tick(position, seconds, bpm, self.quantize)
            .map_err(str::to_owned)?;
        self.signals
            .tick_with_patterns(position, seconds, bpm, self.quantize, Some(&self.patterns))
            .map_err(str::to_owned)?;
        if let Some(snapshot) = self.signal_snapshot {
            self.signals.use_snapshot(snapshot);
        }
        let snapshot = self.signals.snapshot();
        for (_, _, _, sequence) in &mut self.sequences {
            sequence.resolve_shared(snapshot, seconds);
        }
        for (id, parameter, clock, sequence) in &mut self.sequences {
            if let Some(value) = sequence.tick_with_patterns(
                clock,
                crate::signals::SignalTime {
                    position,
                    seconds,
                    quantize: self.quantize,
                },
                bpm,
                Some(&self.patterns),
            ) {
                let control = Automation::constant(value);
                if let Some(entry) = self
                    .controls
                    .iter_mut()
                    .find(|entry| entry.0 == *id && entry.1 == *parameter)
                {
                    entry.2 = control;
                } else if self.controls.len() < 64 {
                    self.controls.push((*id, *parameter, control));
                } else {
                    return Err("At most 64 graphics property controls are supported".into());
                }
            }
        }
        for (id, parameter, control) in &mut self.controls {
            control.resolve_shared(snapshot, seconds);
            self.scene
                .apply_control(*id, *parameter, control.value(position, seconds))?;
        }
        for (id, parameter, mapping, running) in &self.audio_maps {
            if *running {
                self.scene.apply_control(
                    *id,
                    *parameter,
                    mapping.value(self.analysis_snapshot, parameter.bounds()),
                )?;
            }
        }
        for (index, (_, id, parameter, _)) in self.signal_routes.iter().enumerate() {
            if self.signal_routes[..index]
                .iter()
                .any(|entry| entry.1 == *id && entry.2 == *parameter)
            {
                continue;
            }
            let delta: f64 = self
                .signal_routes
                .iter()
                .filter(|entry| entry.1 == *id && entry.2 == *parameter)
                .map(|entry| snapshot.values[entry.0].unwrap_or(0.0) * entry.3)
                .sum();
            if let Some(value) = self.scene.control_value(*id, *parameter) {
                let (min, max) = parameter.bounds();
                self.scene
                    .apply_control(*id, *parameter, (value + delta).clamp(min, max))?;
            }
        }
        self.scene.sync_preview();
        let old_mode = self.scene.video.uniform.settings[0];
        let old_visible = self.scene.visible;
        if let Err(error) = self.video.tick(
            &mut self.scene.video,
            crate::signals::SignalTime {
                position,
                seconds,
                quantize: self.quantize,
            },
            bpm,
            snapshot,
            self.analysis_snapshot,
        ) {
            self.video_error = Some(error);
        }
        if self.scene.video.uniform.settings[0] > 0.5 {
            if old_mode < 0.5 {
                self.video_underlay_visible = old_visible;
            }
            self.scene.visible = true;
        }
        self.scene.uniform(seconds as f32, 1.0)?;
        Ok(())
    }
    pub fn set_signal_snapshot(&mut self, snapshot: Option<crate::signals::SignalSnapshot>) {
        self.signal_snapshot = snapshot;
    }
    pub fn take_video_error(&mut self) -> Option<String> {
        self.video_error.take()
    }
    pub fn set_analysis_snapshot(&mut self, snapshot: Option<crate::analysis::Snapshot>) {
        self.analysis_snapshot = snapshot;
    }
    pub fn set_sample_rate(&mut self, rate: u32) {
        self.signals.set_sample_rate(rate);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scripting::Runtime;

    fn apply_graphics(runtime: &mut Runtime, world: &mut World, source: &str, seconds: f64) {
        let program = runtime.evaluate(source).unwrap();
        for command in program.graphics {
            world.apply_at(command, seconds / 2.0, seconds).unwrap();
        }
    }

    #[test]
    fn t21_fractional_tidal_controls_update_shared_textures_and_survive_snapshots() {
        let mut runtime = Runtime::new().unwrap();
        let mut world = World::default();
        apply_graphics(
            &mut runtime,
            &mut world,
            "s=Sphere().texture('checkers').render();\
                s.radius.tidal('.5 .75');s.texture.scale.tidal('1 2 [4 10]*2 50');\
                camera.pos.z.tidal('5 6');Blur().amount.tidal('0 .5');",
            0.0,
        );
        world.tick(0.0, 0.0).unwrap();
        assert_eq!(world.scene.nodes[0].parameters[0], 0.5);
        assert_eq!(world.scene.textures[0].unwrap().scale, 1.0);
        world.tick(0.5, 1.0).unwrap();
        assert_eq!(world.scene.nodes[0].parameters[0], 0.75);
        assert_eq!(world.scene.textures[0].unwrap().scale, 4.0);
        assert_eq!(world.scene.camera.position[2], 6.0);
        assert_eq!(world.scene.settings.blur, 0.5);
        apply_graphics(
            &mut runtime,
            &mut world,
            "Background(Vec3(.2));s.rotate(30);",
            1.0,
        );
        assert_eq!(world.scene.nodes[0].parameters[0], 0.75);
        assert_eq!(world.scene.textures[0].unwrap().scale, 4.0);
        apply_graphics(&mut runtime, &mut world, "s.radius[0].stop();", 1.0);
        world.tick(1.0, 2.0).unwrap();
        assert_eq!(world.scene.nodes[0].parameters[0], 0.75);
        apply_graphics(
            &mut runtime,
            &mut world,
            "s.radius[0].start();s.radius[0].clear();Graphics.clear();",
            2.0,
        );
        assert!(!world.scene.visible);
    }

    #[test]
    fn t20_scene_sequences_signals_and_edits_survive_snapshots_and_animation_freeze() {
        let mut runtime = Runtime::new().unwrap();
        let mut world = World::default();
        apply_graphics(
            &mut runtime,
            &mut world,
            "blur=Blur(0);inv=Invert(0);s=Sphere().texture('dots').render();\
                 blur.amount.seq([.1,.6],1/4);inv.threshold=gen(.5+cycle(.5)*.25);\
                 Graphics.fog.seq([.02,.2],1/4);camera.pos.z.seq([5,6],1/4);\
                 camera.pos.x=gen(cycle(.5)*.5);camera.pos.y.seq([0,.25],1/4);\
                 camera.rotation=gen(cycle(.5));camera.fov.seq([40,60],1/4);\
                 gen(.1).connect(blur.amount);\
                 s.radius.seq([.5,.8],1/4);s.texture.scale.seq([2,20],1/4);\
                 onframe=t=>{s.rotate(t*30);s.color(.3,.7,1);camera.lookAt(0,0,-1);Background(Vec3(.2));};",
            0.0,
        );
        world.tick(0.0, 0.0).unwrap();
        world.tick(0.25, 0.5).unwrap();
        let check = |world: &World| {
            assert!((world.scene.settings.blur - 0.7).abs() < 1e-6);
            assert_eq!(world.scene.settings.invert, 0.75);
            assert_eq!(world.scene.camera.fog, 0.2);
            assert_eq!(world.scene.camera.position[2], 6.0);
            assert_eq!(world.scene.camera.position[0], 0.5);
            assert_eq!(world.scene.camera.position[1], 0.25);
            assert_eq!(world.scene.camera.rotation, 1.0);
            assert_eq!(world.scene.camera.fov, 60.0);
            assert_eq!(world.scene.nodes[0].parameters[0], 0.8);
            assert_eq!(world.scene.textures[0].unwrap().scale, 20.0);
        };
        check(&world);
        let (commands, has_onframe) = runtime.frame(0.5, 0.25, 120.0, 0.8, true).unwrap();
        let program = crate::scripting::Program::from_commands(
            commands,
            std::path::Path::new("."),
            has_onframe,
        )
        .unwrap();
        assert_eq!(
            program
                .graphics
                .iter()
                .filter(|command| matches!(command, GraphicsCommand::Scene(_)))
                .count(),
            1
        );
        for command in program.graphics {
            world.apply_at(command, 0.25, 0.5).unwrap();
        }
        check(&world);
        apply_graphics(
            &mut runtime,
            &mut world,
            "Graphics.animate=false;Background(Vec3(.2));camera.lookAt(0,0,-1);s.rotate(30);",
            0.5,
        );
        check(&world);
        world.tick(1.0, 2.0).unwrap();
        check(&world);
        apply_graphics(
            &mut runtime,
            &mut world,
            "blur.amount=.3;s.radius=.7;camera.pos.z=7;camera.fov=70;s.texture.scale=12;",
            2.0,
        );
        assert_eq!(world.scene.settings.blur, 0.3);
        assert_eq!(world.scene.camera.position[2], 7.0);
        assert_eq!(world.scene.camera.fov, 70.0);
        assert_eq!(world.scene.nodes[0].parameters[0], 0.7);
        assert_eq!(world.scene.textures[0].unwrap().scale, 12.0);
    }

    #[test]
    fn t20_subtree_stop_stops_shared_textures_but_preserves_siblings_scene_and_audio() {
        let mut runtime = Runtime::new().unwrap();
        let mut world = World::default();
        let program = runtime
            .evaluate(
                "syn=Synth().note(0);t=Texture('dots');a=Sphere().texture(t);b=Box().texture(t);\
                 child=Union(a,b);other=Sphere().translate(2);root=Union(child,other).render();\
                 a.radius.seq([.5,1],1/4);b.size.seq([.2,.4],1/4);t.scale.seq([2,20],1/4);\
                 other.radius.seq([.7,.9],1/4);blur=Blur(0);blur.amount.seq([.1,.2],1/4);",
            )
            .unwrap();
        let mut engine = crate::engine::Engine::new(8000).unwrap();
        for command in program.audio {
            engine.apply(command).unwrap();
        }
        for command in program.graphics {
            world.apply_at(command, 0.0, 0.0).unwrap();
        }
        world.tick(0.0, 0.0).unwrap();
        apply_graphics(&mut runtime, &mut world, "child.stop();", 0.0);
        world.tick(0.25, 0.5).unwrap();
        assert_eq!(
            world
                .scene
                .nodes
                .iter()
                .find(|node| node.kind == GeometryKind::Sphere && node.position[0] == 0.0)
                .unwrap()
                .parameters[0],
            0.5
        );
        assert_eq!(
            world
                .scene
                .nodes
                .iter()
                .find(|node| node.kind == GeometryKind::Box)
                .unwrap()
                .parameters[0],
            0.2
        );
        assert_eq!(world.scene.textures[0].unwrap().scale, 2.0);
        assert_eq!(world.scene.settings.blur, 0.2);
        assert!(
            world
                .scene
                .nodes
                .iter()
                .any(|node| node.parameters[0] == 0.9)
        );
        let program = runtime.evaluate("Graphics.clear();").unwrap();
        assert!(program.audio.is_empty());
        for command in program.graphics {
            world.apply_at(command, 0.25, 0.5).unwrap();
        }
        assert!(!world.scene.visible);
        assert!(world.controls.is_empty() && world.sequences.is_empty());
        assert_eq!(world.scene.camera.fog, 0.025);
        assert_eq!(world.scene.camera.rotation, 0.0);
        assert!(runtime.evaluate("blur.amount.seq([.2],1/4)").is_err());
        assert!(runtime.evaluate("blur.amount").is_err());
        assert!((0..128).any(|_| {
            engine
                .next_frame()
                .iter()
                .any(|sample| sample.abs() > 0.001)
        }));
    }

    #[test]
    fn t20_scene_controls_validate_bounds_slots_and_keep_numbered_sequence_lifecycle() {
        assert!(
            SequenceTarget::Graphic {
                id: 1,
                property: GraphicParameter::Blur
            }
            .validate()
            .is_err()
        );
        assert!(
            SequenceTarget::Graphic {
                id: crate::lighting::CONTROL_ID,
                property: GraphicParameter::Radius
            }
            .validate()
            .is_err()
        );
        for source in [
            "Blur().amount.seq([1.1],1/4)",
            "Invert().threshold=gen(cycle(1))",
            "camera.pos.x.seq([21],1/4)",
            "camera.rotation=Infinity",
            "camera.fov.seq([9],1/4)",
            "Graphics.fog=-.1",
        ] {
            assert!(
                Runtime::new().unwrap().evaluate(source).is_err(),
                "{source}"
            );
        }
        let mut runtime = Runtime::new().unwrap();
        let mut world = World::default();
        apply_graphics(
            &mut runtime,
            &mut world,
            "blur=Blur();blur.amount.seq([.1,.2],1/4,1);",
            0.0,
        );
        world.tick(0.0, 0.0).unwrap();
        apply_graphics(&mut runtime, &mut world, "blur.amount[1].stop();", 0.0);
        world.tick(0.25, 0.5).unwrap();
        assert_eq!(world.scene.settings.blur, 0.1);
        apply_graphics(&mut runtime, &mut world, "blur.amount[1].start();", 0.5);
        world.tick(0.25, 0.5).unwrap();
        assert_eq!(world.scene.settings.blur, 0.2);
        apply_graphics(
            &mut runtime,
            &mut world,
            "blur.amount[1].clear();blur.amount.fade(.2,.6,ms(1000));",
            0.5,
        );
        world.tick(0.5, 1.0).unwrap();
        assert!((world.scene.settings.blur - 0.4).abs() < 1e-6);
        assert!(world.sequences.is_empty());
    }

    #[test]
    fn t20_clear_and_target_edits_preserve_native_camera_pose_and_lens() {
        let mut runtime = Runtime::new().unwrap();
        let mut world = World::default();
        apply_graphics(
            &mut runtime,
            &mut world,
            "Sphere().render();camera.pos.z.seq([5,6],1/4);camera.fov.seq([40,60],1/4);\
             camera.rotation=gen(cycle(.5));Graphics.fog.seq([.025,.2],1/4);Blur(.5);",
            0.0,
        );
        world.tick(0.0, 0.0).unwrap();
        world.tick(0.25, 0.5).unwrap();
        apply_graphics(
            &mut runtime,
            &mut world,
            "Graphics.clear();camera.lookAt(0,0,-2);",
            0.5,
        );
        assert_eq!(world.scene.camera.position, [0.0, 0.0, 6.0]);
        assert_eq!(world.scene.camera.fov, 60.0);
        assert_eq!(world.scene.camera.target, [0.0, 0.0, -2.0]);
        assert_eq!(world.scene.camera.fog, 0.025);
        assert_eq!(world.scene.camera.rotation, 0.0);
        apply_graphics(
            &mut runtime,
            &mut world,
            "camera.lookAt(0,0,-3);Sphere().render();",
            0.5,
        );
        assert_eq!(world.scene.camera.position, [0.0, 0.0, 6.0]);
        assert_eq!(world.scene.camera.fov, 60.0);
        assert_eq!(world.scene.camera.target, [0.0, 0.0, -3.0]);
        apply_graphics(&mut runtime, &mut world, "camera.lookAt(0,0,5);", 0.5);
        assert_eq!(world.scene.camera.target, [0.0, 0.0, 5.0]);
        assert_eq!(world.scene.camera.position, [0.0, 0.0, 6.0]);
        world.scene.camera.target = [1.0, 0.0, -1.0];
        apply_graphics(&mut runtime, &mut world, "Graphics.quality='high';", 0.5);
        assert_eq!(world.scene.camera.target, [1.0, 0.0, -1.0]);
        apply_graphics(
            &mut runtime,
            &mut world,
            "camera.lookAt(0,0,-4);Graphics.quality='med';",
            0.5,
        );
        assert_eq!(world.scene.camera.target, [0.0, 0.0, -4.0]);
    }

    #[test]
    fn t19_shared_texture_handles_and_scene_edits_preserve_native_properties() {
        let mut runtime = Runtime::new().unwrap();
        let mut world = World::default();
        apply_graphics(
            &mut runtime,
            &mut world,
            "t=Texture('dots',{scale:4,radius:.2,strength:.5});a=Sphere().texture(t);b=Box().texture(t);\
             join=Union(a,b).render();if(a.texture()!==t||b.texture()!==t)throw Error('Lost texture identity');",
            0.0,
        );
        let uniform = world.scene.uniform(0.0, 1.0).unwrap();
        assert_eq!(uniform.textures[0].settings, [2.0, 4.0, 0.2, 0.5]);
        assert_eq!(uniform.nodes[0].specular[3], 1.0);
        assert_eq!(uniform.nodes[1].specular[3], 1.0);
        apply_graphics(
            &mut runtime,
            &mut world,
            "Graphics.animate=false;t.scale=12;b.texture.radius=.4;join.a.texture.time=.5;camera.pos.z=6;join.render();",
            0.5,
        );
        assert_eq!(world.scene.textures[0].unwrap().scale, 12.0);
        assert_eq!(world.scene.textures[0].unwrap().radius, 0.4);
        assert_eq!(world.scene.textures[0].unwrap().time, 0.5);
        apply_graphics(
            &mut runtime,
            &mut world,
            "join.texture('checkers',{scale:8});if(a.texture()!==join.texture()||b.texture()!==join.texture())throw Error('Lost subtree texture');",
            0.5,
        );
        assert_eq!(world.scene.textures[1].unwrap().kind, 3);
        assert_eq!(
            world.scene.uniform(1.0, 1.0).unwrap().nodes[0].specular[3],
            2.0
        );
    }

    #[test]
    fn t19_texture_sequences_signals_modulation_and_animation_keep_audio_independent() {
        let mut runtime = Runtime::new().unwrap();
        let mut world = World::default();
        let program=runtime.evaluate("s=Synth().note(0);t=Texture('noise',{scale:4,strength:.4});b=Box().texture(t).render();\
            t.scale.seq([3,6],1/4);t.time=gen(cycle(.5));g=gen(.2);g.connect(t.strength);b.position.x=1;g.connect(b.position.x);").unwrap();
        let mut engine = crate::engine::Engine::new(8000).unwrap();
        for command in program.audio {
            engine.apply(command).unwrap();
        }
        for command in program.graphics {
            world.apply_at(command, 0.0, 0.0).unwrap();
        }
        for (position, seconds, scale, time) in [(0.0, 0.0, 3.0, 0.0), (0.25, 0.5, 6.0, 1.0)] {
            world.tick(position, seconds).unwrap();
            let texture = world.scene.textures[0].unwrap();
            assert_eq!(texture.scale, scale);
            assert!((texture.time - time).abs() < 1e-6);
            assert!((texture.strength - 0.6).abs() < 1e-6);
            assert!((world.scene.nodes[0].position[0] - 1.2).abs() < 1e-6);
        }
        apply_graphics(&mut runtime, &mut world, "Graphics.animate=false;", 0.5);
        world.tick(2.0, 4.0).unwrap();
        assert!((world.scene.textures[0].unwrap().time - 1.0).abs() < 1e-6);
        apply_graphics(&mut runtime, &mut world, "t.time=2;", 4.0);
        assert_eq!(world.scene.textures[0].unwrap().time, 2.0);
        assert!((0..128).any(|_| {
            engine
                .next_frame()
                .iter()
                .any(|sample| sample.abs() > 0.001)
        }));
    }

    #[test]
    fn t19_texture_limits_options_and_bump_strength_reject_invalid_inputs() {
        for source in [
            "Texture('unknown');",
            "Texture('noise',{radius:.2});",
            "Texture('dots',{radius:0});",
            "Texture('noise',{scale:129});",
            "Texture('noise',{time:Infinity});",
            "Texture('noise',{strength:1.1});",
            "Texture('noise').radius=.5;",
            "Texture('dots').scale.seq([129],1/4);",
            "Sphere().texture(Texture('dots'),{scale:2});",
            "Sphere().bump(Texture('noise'),.051);",
            "Texture('dots').custom=1;",
            "for(let i=0;i<33;i++)Texture('dots');",
        ] {
            assert!(
                Runtime::new().unwrap().evaluate(source).is_err(),
                "{source}"
            );
        }
        let mut runtime = Runtime::new().unwrap();
        let mut world = World::default();
        apply_graphics(
            &mut runtime,
            &mut world,
            "t=Texture('truchet',{scale:15});Box().bump(t,-.05).render();",
            0.0,
        );
        let uniform = world.scene.uniform(0.0, 1.0).unwrap();
        assert_eq!(uniform.bumps[0][0], -0.05);
        assert_eq!(uniform.nodes[0].fresnel[3], 1.0);
        assert!(uniform.up[3] > 0.0 && uniform.up[3] < 1.0);
        assert_eq!(uniform.forward[3], 192.0);
        assert!(std::mem::size_of::<Uniform>() <= 16384);
    }

    #[test]
    fn t19_clear_reclaims_textures_and_rejects_stale_handles_and_shapes() {
        let mut runtime = Runtime::new().unwrap();
        let mut world = World::default();
        apply_graphics(
            &mut runtime,
            &mut world,
            "t=Texture('noise');shape=Box().texture(t).bump(t,.025).render();",
            0.0,
        );
        let program = runtime
            .evaluate("Graphics.clear();u=Texture('dots');Sphere().texture(u).render();")
            .unwrap();
        assert!(program.audio.is_empty());
        for command in program.graphics {
            world.apply_at(command, 0.0, 0.0).unwrap();
        }
        assert_eq!(world.scene.textures[0].unwrap().kind, 2);
        assert!(world.scene.textures[1..].iter().all(Option::is_none));
        for source in ["t.time=1;", "shape.texture.time=1;", "shape.render();"] {
            assert!(
                runtime
                    .evaluate(source)
                    .err()
                    .unwrap()
                    .contains("texture was cleared"),
                "{source}"
            );
        }
    }

    #[test]
    fn t18_domain_links_controls_and_child_handles_survive_live_scene_edits() {
        let mut runtime = Runtime::new().unwrap();
        let mut world = World::default();
        apply_graphics(
            &mut runtime,
            &mut world,
            "leaf=Box(.4);twist=Twist(leaf,1);repeat=Repeat(twist,Vec3(.5,.6,.7));\
             ru=RoundUnion(repeat,Julia(2),.1).render('fractal.med');",
            0.0,
        );
        let uniform = world.scene.uniform(0.0, 1.0).unwrap();
        assert_eq!(uniform.settings[0], 5.0);
        assert_eq!(
            uniform.nodes[..5]
                .iter()
                .map(|node| node.shape[3] as u32)
                .collect::<Vec<_>>(),
            [10, 9, 1, 14, 11]
        );
        assert_eq!(
            uniform.nodes[..5]
                .iter()
                .map(|node| node.extra[3] as u32)
                .collect::<Vec<_>>(),
            [0, 1, 2, 0, 0]
        );
        apply_graphics(
            &mut runtime,
            &mut world,
            "if(ru.a!==repeat||repeat.child!==twist||twist.a!==leaf)throw new Error('Lost child identity');\
             repeat.distance.x=.8;twist.amount=3;ru.c=.2;ru.b.fold=5;ru.a.child.child.size=.2;",
            0.5,
        );
        for (kind, expected) in [
            (GeometryKind::Twist, 3.0),
            (GeometryKind::Julia, 5.0),
            (GeometryKind::RoundUnion, 0.2),
            (GeometryKind::Box, 0.2),
        ] {
            let actual = world
                .scene
                .nodes
                .iter()
                .find(|node| node.kind == kind)
                .unwrap();
            assert_eq!(actual.parameters[0], expected);
        }
        apply_graphics(
            &mut runtime,
            &mut world,
            "twist.amount.seq([0,2],1/4);repeat.distance.z=gen(.8+cycle(.5)*.1);ru.b.fold.seq([2,3],1/4);ru.c.seq([.1,.2],1/4);",
            0.0,
        );
        world.tick(0.0, 0.0).unwrap();
        world.tick(0.25, 0.5).unwrap();
        let find = |kind| {
            world
                .scene
                .nodes
                .iter()
                .find(|node| node.kind == kind)
                .unwrap()
                .parameters
        };
        assert_eq!(find(GeometryKind::Twist)[0], 2.0);
        assert_eq!(find(GeometryKind::Julia)[0], 3.0);
        assert_eq!(find(GeometryKind::RoundUnion)[0], 0.2);
        assert!((find(GeometryKind::Repeat)[2] - 0.9).abs() < 1e-6);
        assert_eq!(
            world.scene.uniform(0.5, 1.0).unwrap().nodes[2].extra[3],
            2.0
        );
    }

    #[test]
    fn t18_fractal_presets_bound_iterations_steps_and_reset_to_native_quality() {
        let mut runtime = Runtime::new().unwrap();
        let mut world = World::default();
        for (preset, steps, iterations) in
            [("low", 48.0, 6.0), ("med", 64.0, 8.0), ("high", 96.0, 12.0)]
        {
            apply_graphics(
                &mut runtime,
                &mut world,
                &format!("Julia().render('fractal.{preset}');"),
                0.0,
            );
            runtime
                .evaluate(&format!(
                    "if(Graphics.quality!=='fractal.{preset}')throw new Error('Wrong preset');"
                ))
                .unwrap();
            assert!(world.scene.camera.fractal);
            let uniform = world.scene.uniform(0.0, 1.0).unwrap();
            assert_eq!(uniform.forward[3], steps);
            assert_eq!(uniform.eye[3], iterations);
        }
        apply_graphics(&mut runtime, &mut world, "Sphere(3).render('high');", 0.0);
        assert!(!world.scene.camera.fractal);
        assert_eq!(world.scene.uniform(0.0, 1.0).unwrap().forward[3], 192.0);
        assert_eq!(world.scene.radius, 3.0);
        apply_graphics(&mut runtime, &mut world, "Julia().render('high');", 0.0);
        assert!(!world.scene.camera.fractal);
        assert_eq!(world.scene.uniform(0.0, 1.0).unwrap().forward[3], 96.0);
    }

    #[test]
    fn t18_geometry_bounds_and_domain_depth_are_validated_before_rendering() {
        for source in [
            "Plane(Vec3(0));",
            "Plane(Vec3(1),21);",
            "Torus82([.5]);",
            "Twist(Box(),9);",
            "Repeat(Sphere(),Vec3(.01));",
            "Mandelbulb(.5);",
            "Julia(17);",
            "Mandelbulb().fold=0;",
            "RoundUnion(Sphere(),1);",
            "RoundIntersection(Sphere(),Sphere(),-1);",
            "StairsUnion2(Sphere(),Sphere(),.5,0);",
            "StairsUnion2(Sphere(),Sphere(),.5,1.5);",
            "Twist(Box()).amount.seq([9],1/4);",
            "Repeat(Sphere()).distance.w=1;",
            "Sphere(4.01);",
            "Julia().render('fractal.ultra');",
            "let shape=Sphere();for(let i=0;i<17;i++)shape=Twist(shape);shape.render();",
        ] {
            assert!(
                Runtime::new().unwrap().evaluate(source).is_err(),
                "{source}"
            );
        }
        let program = Runtime::new()
            .unwrap()
            .evaluate(
                "let shape=Sphere();for(let i=0;i<16;i++)shape=Twist(shape,0);shape.render();",
            )
            .unwrap();
        assert_eq!(
            program.scene.unwrap().uniform(0.0, 1.0).unwrap().settings[0],
            17.0
        );
    }

    #[test]
    fn t17_material_lights_fog_quality_and_camera_reach_native_uniforms() {
        let mut runtime = Runtime::new().unwrap();
        let mut world = World::default();
        apply_graphics(
            &mut runtime,
            &mut world,
            "var mat=Material('phong',Vec3(.05),Vec3(.5),Vec3(1),8,Vec3(1,50,5));\
            Light(Vec3(2,2,3),Vec3(1,0,1));Light(Vec3(-2,2,3),Vec3(0,1,0));\
            Background(Vec3(0,0,.5));Fog(.5,Vec3(0,0,.25));\
            Union(Sphere().material(mat),Sphere().translate(2,0,0).material('normal')).render(3,false);\
            camera.rotation=Math.PI/2;",
            0.0,
        );
        let uniform = world.scene.uniform(10.0, 1.0).unwrap();
        assert_eq!(uniform.lighting[0], 2.0);
        assert_eq!(uniform.background, [0.0, 0.0, 0.5, 1.0]);
        assert_eq!(uniform.fog_color, [0.0, 0.0, 0.25, 1.0]);
        assert_eq!(uniform.settings[1], 0.5);
        assert_eq!(uniform.settings[2], 0.0);
        assert_eq!(uniform.forward[3], 192.0);
        assert!((uniform.forward[0] + 1.0).abs() < 1e-6);
        assert_eq!(uniform.nodes[0].ambient, [0.05, 0.05, 0.05, 2.0]);
        assert_eq!(uniform.nodes[0].fresnel, [1.0, 50.0, 5.0, 0.0]);
        assert_eq!(uniform.nodes[1].ambient[3], 1.0);
        apply_graphics(
            &mut runtime,
            &mut world,
            "Graphics.clear();Sphere().material('yellow').render('low');",
            1.0,
        );
        let uniform = world.scene.uniform(10.0, 1.0).unwrap();
        assert_eq!(uniform.nodes[0].color[..3], [1.0, 1.0, 0.0]);
        assert_eq!(uniform.forward[3], 48.0);
        assert_eq!(uniform.lighting[0], 0.0);
    }

    #[test]
    fn t17_animation_gate_freezes_graphics_but_keeps_native_audio_running() {
        let mut runtime = Runtime::new().unwrap();
        let program = runtime
            .evaluate(
                "var s=Synth();s.note.seq(0,1/16);\
            var b=Box().render();b.size.seq([.5,1],1/4);onframe=t=>b.translate(t,0,0);",
            )
            .unwrap();
        let mut world = World::default();
        let mut engine = crate::engine::Engine::new(8000).unwrap();
        for command in program.audio {
            engine.apply(command).unwrap();
        }
        for command in program.graphics {
            world.apply_at(command, 0.0, 0.0).unwrap();
        }
        world.tick(0.0, 0.0).unwrap();
        let size = world.scene.nodes[0].parameters[0];
        apply_graphics(&mut runtime, &mut world, "Graphics.animate=false;", 2.0);
        let (commands, _) = runtime.frame(4.0, 2.0, 120.0, 0.8, true).unwrap();
        assert!(commands.is_empty());
        world.tick(2.0, 4.0).unwrap();
        assert_eq!(world.scene.nodes[0].parameters[0], size);
        assert_eq!(world.scene.uniform(100.0, 1.0).unwrap().settings[2], 2.0);
        assert!((0..8000).any(|_| engine.next_sample().abs() > 0.001));
        apply_graphics(&mut runtime, &mut world, "Graphics.animate=true;", 4.0);
        let (commands, frame) = runtime.frame(4.0, 2.0, 120.0, 0.8, true).unwrap();
        let program =
            crate::scripting::Program::from_commands(commands, std::path::Path::new("."), frame)
                .unwrap();
        for command in program.graphics {
            world.apply_at(command, 2.0, 4.0).unwrap();
        }
        world.tick(2.0, 4.0).unwrap();
        assert_eq!(world.scene.nodes[0].position[0], 4.0);
    }

    #[test]
    fn t17_graphics_stop_and_clear_preserve_audio_and_retire_effect_handles() {
        let mut runtime = Runtime::new().unwrap();
        let mut world = World::default();
        apply_graphics(
            &mut runtime,
            &mut world,
            "var b=Box().render();b.size.seq([.5,1],1/4);\
            var blur=Blur(.5),inv=Invert(0);inv.threshold=1;Light(Vec3(2,2,3),Vec3(1));",
            0.0,
        );
        let stop = runtime
            .evaluate("Graphics.stop();if(b.size[0].isRunning)throw Error('still running');")
            .unwrap();
        assert!(stop.audio.is_empty());
        for command in stop.graphics {
            world.apply_at(command, 0.0, 0.0).unwrap();
        }
        assert!(!world.scene.settings.animate);
        assert!(world.sequences.iter().all(|entry| !entry.2.running));
        apply_graphics(
            &mut runtime,
            &mut world,
            "Graphics.animate=true;b.size[0].start();",
            1.0,
        );
        assert!(world.sequences[0].2.running);
        let clear = runtime.evaluate("Graphics.clear();").unwrap();
        assert!(clear.audio.is_empty());
        for command in clear.graphics {
            world.apply_at(command, 1.0, 2.0).unwrap();
        }
        assert!(!world.scene.visible);
        assert!(world.scene.settings.lights.is_empty());
        assert_eq!(world.scene.settings.blur, 0.0);
        assert!(runtime.evaluate("blur.amount=.1;").is_err());
        assert!(runtime.evaluate("inv.threshold=.1;").is_err());
    }

    #[test]
    fn t17_lighting_apis_validate_bounds_and_reject_unsupported_render_presets() {
        for source in [
            "Vec3(NaN);",
            "Light(Vec3(21),Vec3(1));",
            "Light(Vec3(0),Vec3(2));",
            "Material('phong',Vec3(.1),Vec3(.5),Vec3(1),257);",
            "Material('phong',Vec3(.1),Vec3(.5),Vec3(1),8,Vec3(2,50,5));",
            "Sphere().material('unknown');",
            "Sphere().render('fractal.ultra');",
            "Sphere().render(10,false);",
            "Sphere().render('high',1);",
            "Background(Vec3(-1));",
            "Fog(1.1,Vec3(0));",
            "Blur(1.1);",
            "Invert(-1);",
            "Graphics.animate=1;",
            "for(var i=0;i<9;i++)Light();",
        ] {
            assert!(
                Runtime::new().unwrap().evaluate(source).is_err(),
                "{source}"
            );
        }
        let mut runtime = Runtime::new().unwrap();
        runtime
            .evaluate(
                "for(var i=0;i<8;i++)Light();try{Light();}catch(e){}\
            if(__ribberSceneSettings.lights.length!==8)throw Error('partial light');",
            )
            .unwrap();
        assert!(std::mem::size_of::<Uniform>() <= 16 * 1024);
    }

    #[test]
    fn random_graphics_properties_reproduce_each_event_without_static_cycle_skipping() {
        let program=Runtime::new().unwrap().evaluate(
            "Gibber.seed=42;var b=Box().render();b.size.seq([Rndf(.5,1),1.5,1.5].rnd(),[1/64,1/128].rnd());").unwrap();
        let (mut first, mut second) = (World::default(), World::default());
        for command in program.graphics {
            first.apply(command.clone(), 0.0).unwrap();
            second.apply(command, 0.0).unwrap();
        }
        let mut generated = false;
        let mut weighted = false;
        for index in 0..1000 {
            let seconds = f64::from(index) * 0.01;
            first.tick(seconds / 2.0, seconds).unwrap();
            second.tick(seconds / 2.0, seconds).unwrap();
            let a = first.scene.nodes[0].parameters[0];
            assert_eq!(a, second.scene.nodes[0].parameters[0]);
            assert!((0.5..=1.5).contains(&a));
            generated |= a < 1.0;
            weighted |= a == 1.5;
        }
        assert!(generated && weighted);
        let program=Runtime::new().unwrap().evaluate(
            "Gibber.seed=42;var b=Box().render();var a=gen(1);b.size=a;a.p0.seq(Rndf(.5,1),1/8);").unwrap();
        let mut world = World::default();
        for command in program.graphics {
            world.apply(command, 0.0).unwrap();
        }
        for index in 0..100 {
            let seconds = f64::from(index) * 0.1;
            world.tick(seconds / 2.0, seconds).unwrap();
            assert!((0.5..=1.0).contains(&world.scene.nodes[0].parameters[0]));
        }
    }

    #[test]
    fn t11_audio_snapshots_share_phase_without_overriding_new_graph_versions() {
        let mut runtime = Runtime::new().unwrap();
        let program = runtime
            .evaluate("var a=gen(.5+cycle(1)*.25),s=Synth(),b=Box().render();s.gain=a;b.size=a;")
            .unwrap();
        let mut engine = crate::engine::Engine::new(8000).unwrap();
        let mut world = World::default();
        world.set_sample_rate(8000);
        for command in program.audio {
            engine.apply(command).unwrap();
        }
        for command in program.graphics {
            world.apply_at(command, 0.0, 0.0).unwrap();
        }
        for _ in 0..2001 {
            engine.next_frame();
        }
        let snapshot = engine.signal_snapshot();
        world.set_signal_snapshot(Some(snapshot));
        world.tick(0.0, 0.1).unwrap();
        assert!(
            (f64::from(world.scene.nodes[0].parameters[0]) - snapshot.values[0].unwrap()).abs()
                < 1e-6
        );
        let program = runtime
            .evaluate("Gibber.clear();a=gen(1);b=Box().render();b.size=a;")
            .unwrap();
        for command in program.graphics {
            world.apply_at(command, 0.0, 0.0).unwrap();
        }
        world.set_signal_snapshot(Some(snapshot));
        world.tick(0.0, 0.1).unwrap();
        assert_eq!(world.scene.nodes[0].parameters[0], 1.0);
    }

    #[test]
    fn t11_graphics_modulation_adds_to_sequences_without_accumulating() {
        let mut runtime = Runtime::new().unwrap();
        let program = runtime
            .evaluate("var b=Box().render();b.size.seq([1],1/16);var a=gen(.25);a.connect(b.size);")
            .unwrap();
        let mut world = World::default();
        for command in program.graphics {
            world.apply(command, 0.0).unwrap();
        }
        for seconds in [0.0, 0.01, 0.1, 0.5] {
            world.tick(seconds / 2.0, seconds).unwrap();
            assert_eq!(world.scene.nodes[0].parameters[0], 1.25);
        }
        for command in runtime
            .evaluate("Graphics.clear();b.render();a.connect(b.size);")
            .unwrap()
            .graphics
        {
            world.apply(command, 0.0).unwrap();
        }
        world.tick(0.0, 0.6).unwrap();
        assert_eq!(world.scene.nodes[0].parameters[0], 1.25);
        world.apply(GraphicsCommand::Clear, 0.0).unwrap();
        assert!(world.signal_routes.is_empty());
        world.tick(0.0, 0.6).unwrap();
        assert_eq!(world.signals.snapshot().values[0], Some(0.25));
    }

    #[test]
    fn csg_graphs_and_transforms_compile_in_postfix_order() {
        let program = Runtime::new()
            .unwrap()
            .evaluate("Difference(Box(),Sphere(.8)).rotate(30,0,1,0).render();")
            .unwrap();
        let scene = program.scene.unwrap();
        let uniform = scene.uniform(0.0, 1.0).unwrap();
        assert_eq!(uniform.settings[0], 3.0);
        assert_eq!(uniform.nodes[0].shape[3], 1.0);
        assert_eq!(uniform.nodes[1].shape[3], 0.0);
        assert_eq!(uniform.nodes[2].shape[3], 4.0);
        assert_ne!(uniform.nodes[0].inverse, Mat4::IDENTITY.to_cols_array_2d());
    }
    #[test]
    fn sequenced_graphics_and_lfos_use_the_supplied_musical_clock() {
        let program = Runtime::new()
            .unwrap()
            .evaluate("var b=Box().render();b.size.seq([.5,1],1/4);b.position.x=lfo(1,1,0);")
            .unwrap();
        let mut world = World::default();
        for command in program.graphics {
            world.apply(command, 0.0).unwrap();
        }
        world.tick(0.0, 0.0).unwrap();
        assert_eq!(world.scene.radius, 0.5);
        world.tick(0.25, 0.25).unwrap();
        assert_eq!(world.scene.radius, 1.0);
        assert!((world.scene.position[0] - 1.0).abs() < 1e-6);
        world.tick(10.25, 0.25).unwrap();
        assert_eq!(world.scene.radius, 1.0);
    }
    #[test]
    fn graphics_sequences_stop_independently_and_clear_keeps_audio_live() {
        let mut runtime = Runtime::new().unwrap();
        let mut world = World::default();
        let program=runtime.evaluate("var s=Synth();s.note.seq(0);var b=Box().render();b.size.seq([.5,1],1/4,0);b.size.seq(.75,1/4,1,1/8);").unwrap();
        for command in program.graphics {
            world.apply_at(command, 0.0, 0.0).unwrap();
        }
        world.tick_with_tempo(0.0, 0.0, 120.0).unwrap();
        assert_eq!(world.scene.radius, 0.5);
        for command in runtime.evaluate("b.size[0].stop();").unwrap().graphics {
            world.apply_at(command, 0.0, 0.0).unwrap();
        }
        world.tick_with_tempo(0.125, 0.25, 120.0).unwrap();
        assert_eq!(world.scene.radius, 0.75);
        for command in runtime
            .evaluate("b.size[0].clear();b.size[1].stop().start();")
            .unwrap()
            .graphics
        {
            world.apply_at(command, 0.125, 0.25).unwrap();
        }
        assert_eq!(world.sequences.len(), 1);
        let program = runtime.evaluate("Graphics.clear();").unwrap();
        assert!(program.audio.is_empty());
        for command in program.graphics {
            world.apply_at(command, 0.125, 0.25).unwrap();
        }
        assert!(!world.scene.visible);
        assert!(world.sequences.is_empty());
        runtime.evaluate("s.note[0].stop().start();").unwrap();
        assert!(runtime.evaluate("b.size[1].start();").is_err());
    }
    #[test]
    fn graphics_delays_capture_seconds_and_quantize_after_tempo_changes() {
        let mut world = World::default();
        let program = Runtime::new()
            .unwrap()
            .evaluate("Clock.quantize=1/4;var b=Box().render();b.size.seq(.5,1/4,0,1/8);")
            .unwrap();
        for command in program.graphics {
            world.apply_at(command, 0.0, 0.0).unwrap();
        }
        world.tick_with_tempo(0.0, 0.0, 120.0).unwrap();
        assert_eq!(world.scene.radius, 1.0);
        world.tick_with_tempo(0.125, 0.25, 240.0).unwrap();
        assert_eq!(world.scene.radius, 1.0);
        world.tick_with_tempo(0.25, 0.375, 240.0).unwrap();
        assert_eq!(world.scene.radius, 0.5);
    }
    #[test]
    fn t13_live_patterns_update_graphics_and_shared_signal_parameter_sequences() {
        let mut runtime = Runtime::new().unwrap();
        let mut world = World::default();
        for command in runtime
            .evaluate(
                "var b=Box().render(),sizes=[.5,1];b.size.seq(sizes,1/4);\
            sizes.rotate.seq(1,1/4);",
            )
            .unwrap()
            .graphics
        {
            world.apply_at(command, 0.0, 0.0).unwrap();
        }
        world.tick_with_tempo(0.0, 0.0, 120.0).unwrap();
        assert_eq!(world.scene.radius, 1.0);
        world.tick_with_tempo(0.25, 0.5, 120.0).unwrap();
        assert_eq!(world.scene.radius, 1.0);
        for command in runtime
            .evaluate("sizes.rotate[0].clear();sizes.set([.75,.25,.5]);")
            .unwrap()
            .graphics
        {
            world.apply_at(command, 0.25, 0.5).unwrap();
        }
        world.tick_with_tempo(0.5, 1.0, 120.0).unwrap();
        assert_eq!(world.scene.radius, 0.5);
        for command in runtime
            .evaluate(
                "b.size[0].clear();var g=gen(.5),values=[.25,.5];g.p0=1;g.p0=.5;\
            b.size=g;g.p0.seq(values,1/4);values.transpose.seq(.1,1/4);",
            )
            .unwrap()
            .graphics
        {
            world.apply_at(command, 0.5, 1.0).unwrap();
        }
        world.tick_with_tempo(0.5, 1.0, 120.0).unwrap();
        assert!((world.scene.radius - 0.35).abs() < 1e-6);
        world.tick_with_tempo(0.75, 1.5, 120.0).unwrap();
        assert!((world.scene.radius - 0.7).abs() < 1e-6);
    }
    #[test]
    fn malformed_graphs_and_invalid_cameras_are_rejected() {
        assert!(
            Runtime::new()
                .unwrap()
                .evaluate("Graphics.camera.pos.z=0;")
                .is_err()
        );
        assert!(
            Runtime::new()
                .unwrap()
                .evaluate("Sphere().scale(0).render();")
                .is_err()
        );
        let mut node = GeometryNode {
            id: 0,
            kind: GeometryKind::Union,
            parameters: [0.2, 0.0, 0.0],
            position: [0.0; 3],
            rotation: [0.0, 0.0, 0.0, 1.0],
            scale: 1.0,
            color: [1.0; 3],
            roughness: 0.5,
            emission: 0.0,
            children: vec![0, 0],
            material: crate::lighting::Material::default(),
            offset: 0.0,
            texture: None,
            bump: None,
            bump_amount: 0.0,
        };
        assert!(Scene::from_nodes(0, vec![node.clone()]).is_err());
        node.children = vec![1, 2];
        assert!(Scene::from_nodes(0, vec![node]).is_err());
    }
}
