use std::sync::{
    Arc,
    atomic::{AtomicU32, Ordering},
};

use eframe::{egui, egui_wgpu};
use wgpu::util::DeviceExt;

pub use crate::geometry::Scene;
use crate::geometry::Uniform;

struct GraphicsResources {
    pipeline: wgpu::RenderPipeline,
    buffer: wgpu::Buffer,
    bindings: wgpu::BindGroup,
}

impl GraphicsResources {
    fn new(device: &wgpu::Device, format: wgpu::TextureFormat) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Ribber ray marcher"),
            source: wgpu::ShaderSource::Wgsl(include_str!("scene.wgsl").into()),
        });
        let bindings_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("Scene uniform layout"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: wgpu::BufferSize::new(std::mem::size_of::<Uniform>() as u64),
                },
                count: None,
            }],
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("Ray marcher pipeline layout"),
            bind_group_layouts: &[&bindings_layout],
            push_constant_ranges: &[],
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("Ray marcher pipeline"),
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vertex"),
                buffers: &[],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fragment"),
                targets: &[Some(format.into())],
                compilation_options: Default::default(),
            }),
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            multiview: None,
            cache: None,
        });
        let buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Scene uniform buffer"),
            contents: bytemuck::bytes_of(
                &Scene::default()
                    .uniform(0.0, 1.0)
                    .expect("Default camera is valid"),
            ),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });
        let bindings = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Scene uniform bindings"),
            layout: &bindings_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: buffer.as_entire_binding(),
            }],
        });
        Self {
            pipeline,
            buffer,
            bindings,
        }
    }

    fn draw(&self, pass: &mut wgpu::RenderPass<'_>) {
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.bindings, &[]);
        pass.draw(0..3, 0..1);
    }
}

pub fn initialize(cc: &eframe::CreationContext<'_>) -> Result<(), String> {
    let state = cc
        .wgpu_render_state
        .as_ref()
        .ok_or("Ribber requires the native WGPU renderer")?;
    let resources = GraphicsResources::new(&state.device, state.target_format);
    state.renderer.write().callback_resources.insert(resources);
    Ok(())
}

struct SceneCallback {
    uniform: Uniform,
    rendered_frames: Arc<AtomicU32>,
}

impl egui_wgpu::CallbackTrait for SceneCallback {
    fn prepare(
        &self,
        _device: &wgpu::Device,
        queue: &wgpu::Queue,
        _screen: &egui_wgpu::ScreenDescriptor,
        _encoder: &mut wgpu::CommandEncoder,
        resources: &mut egui_wgpu::CallbackResources,
    ) -> Vec<wgpu::CommandBuffer> {
        let scene = resources
            .get::<GraphicsResources>()
            .expect("Graphics resources are installed before the first frame");
        queue.write_buffer(&scene.buffer, 0, bytemuck::bytes_of(&self.uniform));
        Vec::new()
    }

    fn paint(
        &self,
        _info: egui::PaintCallbackInfo,
        pass: &mut wgpu::RenderPass<'static>,
        resources: &egui_wgpu::CallbackResources,
    ) {
        resources
            .get::<GraphicsResources>()
            .expect("Graphics resources are installed before the first frame")
            .draw(pass);
        self.rendered_frames.fetch_add(1, Ordering::Relaxed);
    }
}

pub fn show(
    ui: &mut egui::Ui,
    scene: &Scene,
    time: f32,
    rendered_frames: Arc<AtomicU32>,
) -> Result<(), String> {
    let size = ui.available_size().max(egui::vec2(1.0, 1.0));
    let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
    ui.painter().add(egui_wgpu::Callback::new_paint_callback(
        rect,
        SceneCallback {
            uniform: scene.uniform(time, size.x / size.y)?,
            rendered_frames,
        },
    ));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ray_marching_shader_is_valid_wgsl() {
        let module = naga::front::wgsl::parse_str(include_str!("scene.wgsl")).unwrap();
        naga::valid::Validator::new(
            naga::valid::ValidationFlags::all(),
            naga::valid::Capabilities::all(),
        )
        .validate(&module)
        .unwrap();
    }

    #[test]
    #[ignore = "requires a working native GPU"]
    fn native_gpu_renders_a_sphere_and_csg_difference() {
        pollster::block_on(async {
            let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor {
                backends: wgpu::Backends::PRIMARY,
                ..Default::default()
            });
            let adapter = instance
                .request_adapter(&wgpu::RequestAdapterOptions::default())
                .await
                .expect("A native GPU adapter is required for this test");
            let (device, queue) = adapter
                .request_device(&wgpu::DeviceDescriptor::default())
                .await
                .unwrap();
            let resources = GraphicsResources::new(&device, wgpu::TextureFormat::Rgba8Unorm);
            let mut scene = Scene::default();
            scene.visible = true;
            let carved = crate::scripting::Runtime::new()
                .unwrap()
                .evaluate("Difference(Sphere(0.9),Box(0.3,0.3,2)).render();")
                .unwrap()
                .scene
                .unwrap();
            let mut sphere_blue = 0;
            for (scene, hole) in [(scene, false), (carved, true)] {
                queue.write_buffer(
                    &resources.buffer,
                    0,
                    bytemuck::bytes_of(&scene.uniform(0.0, 1.0).unwrap()),
                );
                let texture = device.create_texture(&wgpu::TextureDescriptor {
                    label: Some("Ray marcher test target"),
                    size: wgpu::Extent3d {
                        width: 64,
                        height: 64,
                        depth_or_array_layers: 1,
                    },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format: wgpu::TextureFormat::Rgba8Unorm,
                    usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
                    view_formats: &[],
                });
                let output = device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("Ray marcher readback"),
                    size: 64 * 256,
                    usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                });
                let view = texture.create_view(&Default::default());
                let mut encoder = device.create_command_encoder(&Default::default());
                {
                    let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                        label: Some("Ray marcher test pass"),
                        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                            view: &view,
                            depth_slice: None,
                            resolve_target: None,
                            ops: wgpu::Operations {
                                load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                                store: wgpu::StoreOp::Store,
                            },
                        })],
                        ..Default::default()
                    });
                    resources.draw(&mut pass);
                }
                encoder.copy_texture_to_buffer(
                    texture.as_image_copy(),
                    wgpu::TexelCopyBufferInfo {
                        buffer: &output,
                        layout: wgpu::TexelCopyBufferLayout {
                            offset: 0,
                            bytes_per_row: Some(256),
                            rows_per_image: Some(64),
                        },
                    },
                    texture.size(),
                );
                queue.submit([encoder.finish()]);
                let slice = output.slice(..);
                let (tx, rx) = std::sync::mpsc::channel();
                slice.map_async(wgpu::MapMode::Read, move |result| tx.send(result).unwrap());
                device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
                rx.recv().unwrap().unwrap();
                let pixels = slice.get_mapped_range();
                let center = &pixels[32 * 256 + 32 * 4..32 * 256 + 32 * 4 + 4];
                if hole {
                    assert!(
                        center[2] < sphere_blue / 2,
                        "CSG should carve through the sphere: {center:?}"
                    );
                } else {
                    assert!(
                        center[2] > center[0] * 2,
                        "sphere should be blue: {center:?}"
                    );
                    assert!(center[2] > 80, "sphere should be lit: {center:?}");
                    assert_ne!(center, &pixels[..4]);
                    sphere_blue = center[2];
                }
                drop(pixels);
                output.unmap();
            }
        });
    }
}
