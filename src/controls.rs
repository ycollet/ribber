use eframe::egui;
use glam::Vec3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scope {
    Line,
    Block,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Timing {
    Immediate,
    Bar,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Execution {
    pub scope: Scope,
    pub timing: Timing,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shortcut {
    Execute(Execution),
    Clear,
    Hide,
    Background,
    Font(i8),
    Camera,
    SavePreload,
    LoadPreload,
    Complete,
    Move(i8),
    Accept,
    Escape,
}

pub struct Controls {
    pub scope: Scope,
    pub completion: Option<Shortcut>,
    pub hidden: bool,
    pub background: bool,
    pub font: f32,
    pub camera: bool,
    pub suggestion: usize,
}

impl Default for Controls {
    fn default() -> Self {
        Self {
            scope: Scope::Line,
            completion: None,
            hidden: false,
            background: true,
            font: 14.0,
            camera: false,
            suggestion: 0,
        }
    }
}

fn platform(input: &mut egui::InputState, extra: egui::Modifiers, key: egui::Key) -> bool {
    input.consume_key(egui::Modifiers::CTRL | extra, key)
        || input.consume_key(egui::Modifiers::COMMAND | extra, key)
}

pub fn shortcut(ctx: &egui::Context, editor: bool, completing: bool) -> Option<Shortcut> {
    use egui::{Key, Modifiers as M};
    ctx.input_mut(|input| {
        if platform(input, M::SHIFT, Key::Period) || platform(input, M::NONE, Key::Period) {
            return Some(Shortcut::Clear);
        }
        if !editor {
            return None;
        }
        if platform(input, M::NONE, Key::H) {
            return Some(Shortcut::Hide);
        }
        for (extra, key, action) in [
            (M::ALT, Key::B, Shortcut::Background),
            (M::SHIFT, Key::C, Shortcut::Camera),
            (M::SHIFT, Key::S, Shortcut::SavePreload),
            (M::SHIFT, Key::L, Shortcut::LoadPreload),
            (M::NONE, Key::Equals, Shortcut::Font(1)),
            (M::SHIFT, Key::Plus, Shortcut::Font(1)),
            (M::NONE, Key::Minus, Shortcut::Font(-1)),
        ] {
            if platform(input, extra, key) {
                return Some(action);
            }
        }
        if completing {
            for (key, action) in [
                (Key::ArrowDown, Shortcut::Move(1)),
                (Key::ArrowUp, Shortcut::Move(-1)),
                (Key::Enter, Shortcut::Accept),
                (Key::Tab, Shortcut::Accept),
                (Key::Escape, Shortcut::Escape),
            ] {
                if input.consume_key(M::NONE, key) {
                    return Some(action);
                }
            }
        }
        for (modifiers, scope, timing) in [
            (M::ALT | M::SHIFT, Scope::Block, Timing::Immediate),
            (M::ALT, Scope::Block, Timing::Bar),
            (M::SHIFT, Scope::Line, Timing::Immediate),
        ] {
            if input.consume_key(modifiers, Key::Enter) {
                return Some(Shortcut::Execute(Execution { scope, timing }));
            }
        }
        if platform(input, M::NONE, Key::Enter) {
            return Some(Shortcut::Execute(Execution {
                scope: Scope::Line,
                timing: Timing::Bar,
            }));
        }
        if input.consume_key(M::CTRL, Key::Space) {
            return Some(Shortcut::Complete);
        }
        None
    })
}

pub fn next_bar(position: f64) -> f64 {
    (position.floor() + 1.0).max(1.0)
}

pub fn move_camera(
    ctx: &egui::Context,
    camera: crate::geometry::Camera,
) -> Option<crate::geometry::Camera> {
    use egui::Key;
    ctx.input_mut(|input| {
        if input.modifiers.ctrl || input.modifiers.command {
            return None;
        }
        let axis = |positive, negative| {
            f32::from(input.key_down(positive)) - f32::from(input.key_down(negative))
        };
        let forward = axis(Key::W, Key::S);
        let sideways = axis(Key::D, Key::A);
        let yaw = axis(Key::ArrowLeft, Key::ArrowRight);
        let pitch = axis(Key::ArrowUp, Key::ArrowDown);
        if forward == 0.0 && sideways == 0.0 && yaw == 0.0 && pitch == 0.0 {
            return None;
        }
        let dt = input.stable_dt.min(0.05) * if input.modifiers.alt { 4.0 } else { 1.0 };
        let direction =
            (Vec3::from_array(camera.target) - Vec3::from_array(camera.position)).normalize();
        let angle = direction.x.atan2(direction.z) + yaw * dt;
        let elevation = (direction.y.asin() + pitch * dt).clamp(-1.4, 1.4);
        let direction = Vec3::new(
            angle.sin() * elevation.cos(),
            elevation.sin(),
            angle.cos() * elevation.cos(),
        );
        let right = direction.cross(Vec3::Y).normalize();
        let position = (Vec3::from_array(camera.position)
            + (direction * forward + right * sideways) * dt * 3.0)
            .clamp(Vec3::splat(-19.0), Vec3::splat(19.0));
        let mut camera = camera;
        camera.position = position.to_array();
        camera.target = (position + direction).to_array();
        for key in [
            Key::W,
            Key::A,
            Key::S,
            Key::D,
            Key::ArrowLeft,
            Key::ArrowRight,
            Key::ArrowUp,
            Key::ArrowDown,
        ] {
            input.consume_key(egui::Modifiers::NONE, key);
            input.consume_key(egui::Modifiers::ALT, key);
        }
        Some(camera)
    })
}
