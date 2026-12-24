use std::{
    sync::{
        Arc,
        atomic::{AtomicU32, Ordering},
    },
    time::{Duration, Instant},
};

use eframe::{egui, egui_wgpu};
use wgpu::util::DeviceExt;

pub use crate::geometry::Scene;
use crate::geometry::Uniform;

pub(crate) const FRAME_INTERVAL: Duration = Duration::from_millis(33);

fn preview_size(size: egui::Vec2, pixels_per_point: f32, quality: u32, fractal: bool) -> [u32; 2] {
    let physical = size * pixels_per_point;
    let tier = quality.clamp(1, 3) as usize - 1;
    let limit = if fractal {
        [256.0, 384.0, 512.0][tier]
    } else {
        [384.0, 640.0, 960.0][tier]
    };
    let scale = (limit / physical.x.max(physical.y)).min(1.0);
    [
        (physical.x * scale).round().max(1.0) as u32,
        (physical.y * scale).round().max(1.0) as u32,
    ]
}

struct PreviewTarget {
    _texture: wgpu::Texture,
    view: wgpu::TextureView,
    bindings: wgpu::BindGroup,
    size: [u32; 2],
    uniform: Option<Uniform>,
    rendered_at: Option<Instant>,
    postprocess: wgpu::Buffer,
}

impl PreviewTarget {
    fn new(
        device: &wgpu::Device,
        layout: &wgpu::BindGroupLayout,
        sampler: &wgpu::Sampler,
        size: [u32; 2],
    ) -> Self {
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("Cached scene preview"),
            size: wgpu::Extent3d {
                width: size[0],
                height: size[1],
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let view = texture.create_view(&Default::default());
        let postprocess = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Preview postprocessing settings"),
            contents: bytemuck::bytes_of(&[0.0_f32; 4]),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });
        let bindings = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Preview texture bindings"),
            layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: postprocess.as_entire_binding(),
                },
            ],
        });
        Self {
            _texture: texture,
            view,
            bindings,
            size,
            uniform: None,
            rendered_at: None,
            postprocess,
        }
    }
}

struct PreviewUpdate {
    rendered: bool,
    repaint_in: Option<Duration>,
}

struct GraphicsResources {
    pipeline: wgpu::RenderPipeline,
    buffer: wgpu::Buffer,
    bindings: wgpu::BindGroup,
    blit: wgpu::RenderPipeline,
    preview_layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    preview: Option<PreviewTarget>,
}

impl GraphicsResources {
    fn new(device: &wgpu::Device, format: wgpu::TextureFormat) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Ribber ray marcher"),
            source: wgpu::ShaderSource::Wgsl(crate::geometry::SHADER.into()),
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
            bind_group_layouts: &[Some(&bindings_layout)],
            immediate_size: 0,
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
                targets: &[Some(wgpu::TextureFormat::Rgba8Unorm.into())],
                compilation_options: Default::default(),
            }),
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            multiview_mask: None,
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
        let preview_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("Preview texture layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: wgpu::BufferSize::new(16),
                    },
                    count: None,
                },
            ],
        });
        let preview_pipeline_layout =
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("Preview pipeline layout"),
                bind_group_layouts: &[Some(&preview_layout)],
                immediate_size: 0,
            });
        let preview_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Preview blit"),
            source: wgpu::ShaderSource::Wgsl(include_str!("preview.wgsl").into()),
        });
        let blit = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("Preview blit pipeline"),
            layout: Some(&preview_pipeline_layout),
            vertex: wgpu::VertexState {
                module: &preview_shader,
                entry_point: Some("vertex"),
                buffers: &[],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &preview_shader,
                entry_point: Some("fragment"),
                targets: &[Some(format.into())],
                compilation_options: Default::default(),
            }),
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("Preview sampler"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        Self {
            pipeline,
            buffer,
            bindings,
            blit,
            preview_layout,
            sampler,
            preview: None,
        }
    }

    fn draw(&self, pass: &mut wgpu::RenderPass<'_>) {
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.bindings, &[]);
        pass.draw(0..3, 0..1);
    }

    fn update_preview(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        uniform: Uniform,
        size: [u32; 2],
        now: Instant,
    ) -> PreviewUpdate {
        if self
            .preview
            .as_ref()
            .is_none_or(|preview| preview.size != size)
        {
            self.preview = Some(PreviewTarget::new(
                device,
                &self.preview_layout,
                &self.sampler,
                size,
            ));
        }
        let preview = self.preview.as_ref().expect("Preview target is allocated");
        queue.write_buffer(
            &preview.postprocess,
            0,
            bytemuck::bytes_of(&[uniform.lighting[1], uniform.lighting[2], 0.0, 0.0]),
        );
        let dirty = preview.uniform.as_ref().is_none_or(|previous| {
            let mut previous = *previous;
            // Postprocessing changes reuse the rendered geometry.
            previous.lighting[1..3].copy_from_slice(&uniform.lighting[1..3]);
            bytemuck::bytes_of(&previous) != bytemuck::bytes_of(&uniform)
        });
        let visibility_changed = preview
            .uniform
            .as_ref()
            .is_none_or(|previous| previous.settings[3] != uniform.settings[3]);
        let remaining = preview.rendered_at.map_or(Duration::ZERO, |previous| {
            FRAME_INTERVAL.saturating_sub(now.duration_since(previous))
        });
        if !dirty {
            return PreviewUpdate {
                rendered: false,
                repaint_in: None,
            };
        }
        if !visibility_changed && !remaining.is_zero() {
            return PreviewUpdate {
                rendered: false,
                repaint_in: Some(remaining),
            };
        }
        queue.write_buffer(&self.buffer, 0, bytemuck::bytes_of(&uniform));
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("Cached scene render"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &preview.view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            self.draw(&mut pass);
        }
        let preview = self.preview.as_mut().expect("Preview target is allocated");
        preview.uniform = Some(uniform);
        preview.rendered_at = Some(now);
        PreviewUpdate {
            rendered: true,
            repaint_in: None,
        }
    }

    fn paint_preview(&self, pass: &mut wgpu::RenderPass<'_>) {
        let preview = self
            .preview
            .as_ref()
            .expect("Preview is prepared before painting");
        pass.set_pipeline(&self.blit);
        pass.set_bind_group(0, &preview.bindings, &[]);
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
    size: [u32; 2],
    ctx: egui::Context,
    rendered_frames: Arc<AtomicU32>,
}

impl egui_wgpu::CallbackTrait for SceneCallback {
    fn prepare(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        _screen: &egui_wgpu::ScreenDescriptor,
        encoder: &mut wgpu::CommandEncoder,
        resources: &mut egui_wgpu::CallbackResources,
    ) -> Vec<wgpu::CommandBuffer> {
        let scene = resources
            .get_mut::<GraphicsResources>()
            .expect("Graphics resources are installed before the first frame");
        let update = scene.update_preview(
            device,
            queue,
            encoder,
            self.uniform,
            self.size,
            Instant::now(),
        );
        if update.rendered {
            self.rendered_frames.fetch_add(1, Ordering::Relaxed);
        }
        if let Some(delay) = update.repaint_in {
            self.ctx.request_repaint_after(delay);
        }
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
            .paint_preview(pass);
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
            uniform: scene.uniform(if scene.visible { time } else { 0.0 }, size.x / size.y)?,
            size: preview_size(
                size,
                ui.ctx().pixels_per_point(),
                scene.camera.quality,
                scene.uses_fractal_budget() || scene.uses_bump_budget(),
            ),
            ctx: ui.ctx().clone(),
            rendered_frames,
        },
    ));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn native_device() -> (wgpu::Device, wgpu::Queue) {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends: wgpu::Backends::PRIMARY,
            ..wgpu::InstanceDescriptor::new_without_display_handle()
        });
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions::default())
            .await
            .expect("A native GPU adapter is required for this test");
        adapter
            .request_device(&wgpu::DeviceDescriptor::default())
            .await
            .unwrap()
    }

    fn target(device: &wgpu::Device, size: u32) -> wgpu::Texture {
        device.create_texture(&wgpu::TextureDescriptor {
            label: Some("Graphics test target"),
            size: wgpu::Extent3d {
                width: size,
                height: size,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        })
    }

    fn read_buffer(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: wgpu::CommandEncoder,
        buffer: &wgpu::Buffer,
    ) -> Vec<u8> {
        queue.submit([encoder.finish()]);
        let slice = buffer.slice(..);
        let (tx, rx) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |result| tx.send(result).unwrap());
        device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
        rx.recv().unwrap().unwrap();
        let data = slice.get_mapped_range().to_vec();
        buffer.unmap();
        data
    }

    fn read_pixels(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        mut encoder: wgpu::CommandEncoder,
        texture: &wgpu::Texture,
    ) -> Vec<u8> {
        let row = texture.width() * 4;
        let padded = row.div_ceil(256) * 256;
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Graphics test readback"),
            size: u64::from(padded) * u64::from(texture.height()),
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        encoder.copy_texture_to_buffer(
            texture.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(padded),
                    rows_per_image: Some(texture.height()),
                },
            },
            texture.size(),
        );
        read_buffer(device, queue, encoder, &buffer)
            .chunks_exact(padded as usize)
            .flat_map(|line| line[..row as usize].iter().copied())
            .collect()
    }

    fn render_test_scene(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        resources: &GraphicsResources,
        scene: &Scene,
    ) -> Vec<u8> {
        queue.write_buffer(
            &resources.buffer,
            0,
            bytemuck::bytes_of(&scene.uniform(0.0, 1.0).unwrap()),
        );
        let texture = target(device, 64);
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
        read_pixels(device, queue, encoder, &texture)
    }

    fn test_scene(source: &str) -> Scene {
        test_world(source).scene
    }

    fn test_world(source: &str) -> crate::geometry::World {
        let program = crate::scripting::Runtime::new()
            .unwrap()
            .evaluate(source)
            .unwrap();
        let mut world = crate::geometry::World::default();
        for command in program.graphics {
            world.apply_at(command, 0.0, 0.0).unwrap();
        }
        world.tick(0.0, 0.0).unwrap();
        world
    }

    fn sample_graph_distances(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        resources: &GraphicsResources,
        scene: &Scene,
        points: &[[f32; 4]],
    ) -> Vec<f32> {
        let source = format!(
            "{}\n{}",
            crate::geometry::SHADER,
            r#"
@group(0) @binding(1) var<storage,read> sample_points:array<vec4<f32>>;
@group(0) @binding(2) var<storage,read_write> sample_distances:array<f32>;
@compute @workgroup_size(1)
fn sample_distance(@builtin(global_invocation_id) id:vec3<u32>) {
    if id.x<arrayLength(&sample_points) {sample_distances[id.x]=graph_distance(sample_points[id.x].xyz);}
}
"#
        );
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Geometric distance samples"),
            source: wgpu::ShaderSource::Wgsl(source.into()),
        });
        let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("Geometric distance samples"),
            layout: None,
            module: &module,
            entry_point: Some("sample_distance"),
            compilation_options: Default::default(),
            cache: None,
        });
        let input = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Geometric sample points"),
            contents: bytemuck::cast_slice(points),
            usage: wgpu::BufferUsages::STORAGE,
        });
        let size = points.len() as u64 * 4;
        let output = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Geometric sample distances"),
            size,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        });
        let readback = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Geometric sample readback"),
            size,
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bindings = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Geometric sample bindings"),
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: resources.buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: input.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: output.as_entire_binding(),
                },
            ],
        });
        queue.write_buffer(
            &resources.buffer,
            0,
            bytemuck::bytes_of(&scene.uniform(0.0, 1.0).unwrap()),
        );
        let mut encoder = device.create_command_encoder(&Default::default());
        {
            let mut pass = encoder.begin_compute_pass(&Default::default());
            pass.set_pipeline(&pipeline);
            pass.set_bind_group(0, &bindings, &[]);
            pass.dispatch_workgroups(points.len() as u32, 1, 1);
        }
        encoder.copy_buffer_to_buffer(&output, 0, &readback, 0, size);
        read_buffer(device, queue, encoder, &readback)
            .as_chunks::<4>()
            .0
            .iter()
            .map(|bytes| f32::from_le_bytes(*bytes))
            .collect()
    }

    #[test]
    #[ignore = "requires a working native GPU"]
    fn t27_native_gpu_draws_p5_and_hydra_without_a_browser() {
        pollster::block_on(async {
            let (device, queue) = native_device().await;
            let resources = GraphicsResources::new(&device, wgpu::TextureFormat::Rgba8Unorm);
            let canvas =
                test_scene("use('p5');background(0);fill(255,0,0);draw=()=>rect(350,250,100,100);");
            let pixels = render_test_scene(&device, &queue, &resources, &canvas);
            let center = (32 * 64 + 32) * 4;
            assert_eq!(&pixels[center..center + 3], &[255, 0, 0]);
            assert_eq!(&pixels[..3], &[0, 0, 0]);
            let plain = test_scene("use('hydra');osc(10,.1,1).out();");
            let original = render_test_scene(&device, &queue, &resources, &plain);
            for source in [
                "use('hydra');osc(10,.1,1).kaleid(4).out();",
                "use('hydra');noise(8,.1).out();",
                "use('hydra');osc(10,.1,1).modulate(noise(8,.1)).out();",
            ] {
                let scene = test_scene(source);
                let image = render_test_scene(&device, &queue, &resources, &scene);
                assert_ne!(image, original, "{source}");
                assert!(
                    image
                        .as_chunks::<4>()
                        .0
                        .iter()
                        .any(|v| v[..3] != image[..3])
                );
            }
            let mut animated = test_world("use('hydra');osc(10,.1,1).out();");
            animated.tick(0.5, 1.0).unwrap();
            assert_ne!(
                render_test_scene(&device, &queue, &resources, &animated.scene),
                original
            );
        });
    }

    #[test]
    #[ignore = "requires a working native GPU"]
    fn t19_native_gpu_textures_properties_and_bounded_bumps_change_pixels() {
        pollster::block_on(async {
            let (device, queue) = native_device().await;
            let resources = GraphicsResources::new(&device, wgpu::TextureFormat::Rgba8Unorm);
            let plain = test_scene("Sphere().render();");
            let original = render_test_scene(&device, &queue, &resources, &plain);
            let different = |a: &[u8], b: &[u8]| {
                a.as_chunks::<4>()
                    .0
                    .iter()
                    .zip(b.as_chunks::<4>().0)
                    .any(|(a, b)| a[..3] != b[..3])
            };
            let mut images = Vec::new();
            for name in [
                "truchet", "dots", "checkers", "zigzag", "stripes", "cellular", "noise",
            ] {
                let mut scene =
                    test_scene(&format!("Sphere().texture('{name}',{{scale:4}}).render();"));
                let image = render_test_scene(&device, &queue, &resources, &scene);
                assert!(
                    different(&image, &original),
                    "{name} must change surface colors"
                );
                assert!(!images.contains(&image), "{name} must have its own pattern");
                images.push(image);
                scene.textures[0].as_mut().unwrap().strength = 0.0;
                assert!(
                    render_test_scene(&device, &queue, &resources, &scene) == original,
                    "{name} strength zero must bypass color"
                );
            }
            let dots = test_scene("Sphere().texture('dots',{scale:4,radius:.2}).render();");
            let original_dots = render_test_scene(&device, &queue, &resources, &dots);
            for property in [
                crate::texture::Parameter::Scale,
                crate::texture::Parameter::Radius,
                crate::texture::Parameter::Time,
            ] {
                let mut scene = dots.clone();
                scene.textures[0]
                    .as_mut()
                    .unwrap()
                    .set(
                        property,
                        match property {
                            crate::texture::Parameter::Scale => 12.0,
                            crate::texture::Parameter::Radius => 0.4,
                            _ => 1.0,
                        },
                    )
                    .unwrap();
                assert!(
                    different(
                        &render_test_scene(&device, &queue, &resources, &scene),
                        &original_dots
                    ),
                    "{property:?} must change dots"
                );
            }
            for name in ["cellular", "noise"] {
                let mut scene = test_scene(&format!(
                    "Box().texture('{name}',{{scale:4,strength:.5}}).render();"
                ));
                let first = render_test_scene(&device, &queue, &resources, &scene);
                scene.textures[0].as_mut().unwrap().time = 1.0;
                assert!(
                    different(
                        &first,
                        &render_test_scene(&device, &queue, &resources, &scene)
                    ),
                    "{name} time must animate"
                );
            }
            let normal = test_scene("Sphere().material('normal').render();");
            let normal_texture =
                test_scene("Sphere().material('normal').texture('checkers').render();");
            assert!(different(
                &render_test_scene(&device, &queue, &resources, &normal),
                &render_test_scene(&device, &queue, &resources, &normal_texture)
            ));
            let plain_box = test_scene("Box(.5).render();");
            let box_image = render_test_scene(&device, &queue, &resources, &plain_box);
            let mut bumped =
                test_scene("t=Texture('noise',{scale:4,time:.25});Box(.5).bump(t,.05).render();");
            let bump_image = render_test_scene(&device, &queue, &resources, &bumped);
            assert!(
                different(&box_image, &bump_image),
                "Bumps must change shading or silhouettes"
            );
            let points = [
                [0.5, 0.0, 0.0, 0.0],
                [0.6, 0.0, 0.0, 0.0],
                [0.0, 0.5, 0.0, 0.0],
            ];
            let plain_distance =
                sample_graph_distances(&device, &queue, &resources, &plain_box, &points);
            let bump_distance =
                sample_graph_distances(&device, &queue, &resources, &bumped, &points);
            for (plain, bump) in plain_distance.iter().zip(&bump_distance) {
                assert!((plain - bump).abs() <= 0.02501);
            }
            assert!(
                plain_distance != bump_distance,
                "Bump mapping must change geometry distances"
            );
            bumped.textures[0].as_mut().unwrap().strength = 0.0;
            assert!(
                render_test_scene(&device, &queue, &resources, &bumped) == box_image,
                "Zero strength must bypass bumps"
            );
            let mut runtime = crate::scripting::Runtime::new().unwrap();
            let program = runtime
                .evaluate(include_str!("../compatibility/gibber/examples/meld.js"))
                .unwrap();
            let mut world = crate::geometry::World::default();
            for command in program.graphics {
                world.apply_at(command, 0.0, 0.0).unwrap();
            }
            let mut previous: Option<Vec<u8>> = None;
            for seconds in [0.0, 1.0] {
                let (commands, has_onframe) = runtime
                    .frame(seconds, seconds / 2.0, 120.0, 0.8, true)
                    .unwrap();
                let program = crate::scripting::Program::from_commands(
                    commands,
                    std::path::Path::new("."),
                    has_onframe,
                )
                .unwrap();
                for command in program.graphics {
                    world.apply_at(command, seconds / 2.0, seconds).unwrap();
                }
                world.tick(seconds / 2.0, seconds).unwrap();
                let image = render_test_scene(&device, &queue, &resources, &world.scene);
                if let Some(previous) = previous {
                    assert!(
                        different(&image, &previous),
                        "Unchanged meld frame callbacks must change native pixels"
                    );
                }
                previous = Some(image);
            }
        });
    }

    #[test]
    #[ignore = "requires a working native GPU"]
    fn t18_native_gpu_distances_and_images_cover_each_geometry_family() {
        pollster::block_on(async {
            let (device, queue) = native_device().await;
            let resources = GraphicsResources::new(&device, wgpu::TextureFormat::Rgba8Unorm);
            let ground = render_test_scene(
                &device,
                &queue,
                &resources,
                &test_scene("Sphere().translate(10,10,10).render();"),
            );
            type DistanceCase<'a> = (&'a str, &'a [[f32; 4]], &'a [f32]);
            let cases: &[DistanceCase<'_>] = &[
                (
                    "Plane().render();",
                    &[
                        [0.0, -1.0, 0.0, 0.0],
                        [0.0, 0.0, 0.0, 0.0],
                        [0.0, -2.0, 0.0, 0.0],
                    ],
                    &[0.0, 1.0, -1.0],
                ),
                (
                    "Torus82(.5,.1).render();",
                    &[
                        [0.5, 0.0, 0.0, 0.0],
                        [0.6, 0.0, 0.0, 0.0],
                        [0.55, 0.05, 0.0, 0.0],
                    ],
                    &[-0.1, 0.0, -0.04547462],
                ),
                (
                    "Twist(Box(.5,.3,.2),2).render();",
                    &[
                        [0.5, 0.0, 0.0, 0.0],
                        [0.4605305, 0.2, -0.19470917, 0.0],
                        [0.5526366, 0.2, -0.233651, 0.0],
                    ],
                    &[0.0, 0.0, 0.04545455],
                ),
                (
                    "Repeat(Sphere(.1),.5).render();",
                    &[
                        [1.0, 0.0, 0.0, 0.0],
                        [0.125, 0.0, 0.0, 0.0],
                        [0.25, 0.0, 0.0, 0.0],
                    ],
                    &[-0.1, 0.025, 0.15],
                ),
                (
                    "RoundUnion(Sphere(.5).translate(-.5),Sphere(.5).translate(.5),.2).render();",
                    &[[0.0, 0.0, 0.0, 0.0]],
                    &[-0.08284272],
                ),
                (
                    "RoundIntersection(Sphere(.5).translate(-.25),Sphere(.5).translate(.25),.2).render();",
                    &[[0.0, 0.4330127, 0.0, 0.0], [0.5, 0.0, 0.0, 0.0]],
                    &[0.08284272, 0.25],
                ),
                (
                    "StairsUnion2(Sphere(.5).translate(-.5),Sphere(.5).translate(.5),.5,5).render();",
                    &[[0.0, 0.0, 0.0, 0.0], [0.5, 0.0, 0.0, 0.0]],
                    &[-0.2, -0.5],
                ),
                (
                    "Repeat(Twist(Box(.2,.3,.1).translate(.1),1),1).scale(2).translate(1).render();",
                    &[[3.2, 0.0, 0.0, 0.0], [3.6, 0.0, 0.0, 0.0]],
                    &[-0.18181819, 0.0],
                ),
                (
                    "Twist(Repeat(Box(.2,.3,.1),1),1).render();",
                    &[[1.0, 0.2, 0.0, 0.0]],
                    &[0.04933466],
                ),
                (
                    "Twist(RoundUnion(Sphere(.5).translate(-.5),Sphere(.5).translate(.5),.2),1).render();",
                    &[[0.0, 0.0, 0.2, 0.0]],
                    &[-0.0236434],
                ),
            ];
            for (source, points, expected) in cases {
                let scene = test_scene(source);
                let samples = sample_graph_distances(&device, &queue, &resources, &scene, points);
                for (actual, expected) in samples.iter().zip(*expected) {
                    assert!(
                        (actual - expected).abs() < 0.00002,
                        "{source}: {actual} != {expected}"
                    );
                }
                let image = render_test_scene(&device, &queue, &resources, &scene);
                assert!(image != ground, "{source} must render visible geometry");
            }
            for source in [
                "Julia().render('fractal.low');",
                "Mandelbulb().render('fractal.low');",
            ] {
                let mut scene = test_scene(source);
                let samples = sample_graph_distances(
                    &device,
                    &queue,
                    &resources,
                    &scene,
                    &[[0.0; 4], [4.0, 0.0, 0.0, 0.0]],
                );
                assert!(samples.iter().all(|value| value.is_finite()));
                assert!(
                    samples[0] < 0.0 && samples[1] > 0.0,
                    "{source}: {samples:?}"
                );
                let image = render_test_scene(&device, &queue, &resources, &scene);
                assert!(image != ground, "{source} must render visible geometry");
                scene.nodes[0].parameters[0] = 5.0;
                assert!(
                    image != render_test_scene(&device, &queue, &resources, &scene),
                    "{source} fold must change pixels"
                );
            }
        });
    }

    #[test]
    fn ray_marching_shader_is_valid_wgsl() {
        for source in [crate::geometry::SHADER, include_str!("preview.wgsl")] {
            let module = naga::front::wgsl::parse_str(source).unwrap();
            naga::valid::Validator::new(
                naga::valid::ValidationFlags::all(),
                naga::valid::Capabilities::all(),
            )
            .validate(&module)
            .unwrap();
        }
    }

    fn render_test_preview(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        resources: &mut GraphicsResources,
        scene: &Scene,
    ) -> Vec<u8> {
        let texture = target(device, 64);
        let view = texture.create_view(&Default::default());
        let mut encoder = device.create_command_encoder(&Default::default());
        let time = resources
            .preview
            .as_ref()
            .and_then(|preview| preview.rendered_at)
            .unwrap_or_else(Instant::now)
            + FRAME_INTERVAL;
        resources.update_preview(
            device,
            queue,
            &mut encoder,
            scene.uniform(0.0, 1.0).unwrap(),
            [64, 64],
            time,
        );
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("Scene postprocessing test"),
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
            resources.paint_preview(&mut pass);
        }
        read_pixels(device, queue, encoder, &texture)
    }

    #[test]
    #[ignore = "requires a working native GPU"]
    fn t20_native_scene_sequences_change_cached_pixels_without_redundant_renders() {
        pollster::block_on(async {
            let (device, queue) = native_device().await;
            let mut resources = GraphicsResources::new(&device, wgpu::TextureFormat::Rgba8Unorm);
            for control in [
                "Blur(0).amount.seq([0,.8],1/4);",
                "Invert(0).threshold.seq([0,1],1/4);",
                "Graphics.fog.seq([.025,.4],1/4);",
                "camera.rotation.seq([0,.5],1/4);",
                "camera.pos.z.seq([5,7],1/4);",
                "camera.fov.seq([40,70],1/4);",
            ] {
                let mut world = test_world(&format!(
                    "Box(.5).translate(.6,0,0).texture('checkers').render();{control}"
                ));
                let first = render_test_preview(&device, &queue, &mut resources, &world.scene);
                let first_rendered_at = resources.preview.as_ref().unwrap().rendered_at;
                world.tick(0.25, 0.5).unwrap();
                let second = render_test_preview(&device, &queue, &mut resources, &world.scene);
                assert_ne!(first, second, "{control} must change native pixels");
                if control.starts_with("Blur") || control.starts_with("Invert") {
                    assert_eq!(
                        resources.preview.as_ref().unwrap().rendered_at,
                        first_rendered_at,
                        "Postprocessing must reuse cached geometry"
                    );
                }
                let rendered_at = resources.preview.as_ref().unwrap().rendered_at;
                assert_eq!(
                    second,
                    render_test_preview(&device, &queue, &mut resources, &world.scene)
                );
                assert_eq!(
                    resources.preview.as_ref().unwrap().rendered_at,
                    rendered_at,
                    "Unchanged scenes must reuse cached previews"
                );
            }
        });
    }

    #[test]
    #[ignore = "requires a working native GPU"]
    fn t17_native_gpu_materials_lights_fog_camera_and_postprocessing_change_pixels() {
        pollster::block_on(async {
            let (device, queue) = native_device().await;
            let mut resources = GraphicsResources::new(&device, wgpu::TextureFormat::Rgba8Unorm);
            let scene = test_scene;
            let baseline = scene("Sphere().material('white').render();");
            let original = render_test_preview(&device, &queue, &mut resources, &baseline);
            for (setting, source) in [
                ("normal", "Sphere().material('normal').render();"),
                (
                    "phong",
                    "Sphere().material(Material('phong',Vec3(.05),Vec3(.5),Vec3(1),8)).render();",
                ),
                (
                    "lights",
                    "Light(Vec3(2,2,3),Vec3(1,0,0));Light(Vec3(-2,2,3),Vec3(0,0,1));Sphere().material('white').render();",
                ),
                (
                    "background",
                    "Background(Vec3(0,0,.5));Sphere().material('white').render();",
                ),
                (
                    "fog",
                    "Fog(.5,Vec3(0,0,.5));Sphere().material('white').render();",
                ),
                (
                    "yaw",
                    "camera.rotation=.2;Sphere().material('white').render();",
                ),
                (
                    "fresnel",
                    "Sphere().material(Material('phong',Vec3(.05),Vec3(.5),Vec3(1),8,Vec3(0,4,5))).render();",
                ),
            ] {
                let mut reference = scene(source);
                let image = render_test_preview(&device, &queue, &mut resources, &reference);
                match setting {
                    "normal" => reference.nodes[0].material.mode = 0,
                    "phong" => reference.nodes[0].material = Default::default(),
                    "lights" => {
                        reference.settings.lights.pop();
                    }
                    "background" => reference.settings.background = None,
                    "fog" => {
                        reference.camera.fog = 0.025;
                        reference.settings.fog_color = None;
                    }
                    "yaw" => reference.camera.rotation = 0.0,
                    "fresnel" => reference.nodes[0].material.fresnel = [0.0, 0.0, 5.0],
                    _ => unreachable!(),
                }
                let control = render_test_preview(&device, &queue, &mut resources, &reference);
                assert_ne!(image, control, "{source}");
            }
            let green = render_test_preview(
                &device,
                &queue,
                &mut resources,
                &scene("Light(Vec3(2,2,3),Vec3(0,1,0));Sphere().material('white').render();"),
            );
            let center = (32 * 64 + 32) * 4;
            assert!(green[center + 1] > green[center] + 30);
            let mut modified = baseline.clone();
            modified.settings.invert = 1.0;
            let inverse = render_test_preview(&device, &queue, &mut resources, &modified);
            for (original, inverse) in original
                .as_chunks::<4>()
                .0
                .iter()
                .zip(inverse.as_chunks::<4>().0)
            {
                for index in 0..3 {
                    assert!(
                        (i16::from(original[index]) + i16::from(inverse[index]) - 255).abs() <= 2
                    );
                }
                assert_eq!(inverse[3], 255);
            }
            modified.settings.invert = 0.99;
            let threshold = render_test_preview(&device, &queue, &mut resources, &modified);
            assert_eq!(&threshold[..3], &original[..3]);
            assert_ne!(
                &threshold[center..center + 3],
                &original[center..center + 3]
            );
            modified.settings.invert = 0.0;
            modified.settings.blur = 1.0;
            let blurred = render_test_preview(&device, &queue, &mut resources, &modified);
            let variation = |image: &[u8]| {
                image
                    .as_chunks::<256>()
                    .0
                    .iter()
                    .map(|row| {
                        row.as_chunks::<4>()
                            .0
                            .windows(2)
                            .map(|pair| {
                                (0..3)
                                    .map(|channel| {
                                        (i32::from(pair[0][channel]) - i32::from(pair[1][channel]))
                                            .abs()
                                    })
                                    .sum::<i32>()
                            })
                            .sum::<i32>()
                    })
                    .sum::<i32>()
            };
            assert!(variation(&blurred) < variation(&original));
        });
    }

    #[test]
    fn preview_resolution_is_bounded_at_high_dpi_and_preserves_aspect() {
        assert_eq!(
            preview_size(egui::vec2(1000.0, 500.0), 2.0, 1, false),
            [384, 192]
        );
        assert_eq!(
            preview_size(egui::vec2(1000.0, 500.0), 2.0, 2, false),
            [640, 320]
        );
        assert_eq!(
            preview_size(egui::vec2(500.0, 1000.0), 2.0, 3, false),
            [480, 960]
        );
        assert_eq!(
            preview_size(egui::vec2(100.0, 50.0), 1.0, 2, false),
            [100, 50]
        );
        assert_eq!(
            preview_size(egui::vec2(1.0, 10000.0), 2.0, 2, false),
            [1, 640]
        );
        assert_eq!(
            preview_size(egui::vec2(1000.0, 500.0), 2.0, 3, true),
            [512, 256]
        );
    }

    #[test]
    #[ignore = "requires a working native GPU"]
    fn native_gpu_renders_a_sphere_and_csg_difference() {
        pollster::block_on(async {
            let (device, queue) = native_device().await;
            let resources = GraphicsResources::new(&device, wgpu::TextureFormat::Rgba8Unorm);
            let mut scene = Scene::default();
            scene.visible = true;
            let carved = crate::scripting::Runtime::new()
                .unwrap()
                .evaluate("Difference(Sphere(0.9),Box(0.3,0.3,2)).render();")
                .unwrap()
                .scene
                .unwrap();
            let stacked = crate::scripting::Runtime::new()
                .unwrap()
                .evaluate("var leaf=Sphere();var tree=leaf;for(var i=0;i<16;i++)tree=Union(leaf,tree);tree.render();")
                .unwrap()
                .scene
                .unwrap();
            let mut sphere_blue = 0;
            for (scene, hole) in [(scene, false), (carved, true), (stacked, false)] {
                let pixels = render_test_scene(&device, &queue, &resources, &scene);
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
            }
        });
    }

    #[test]
    #[ignore = "requires a working native GPU"]
    fn upstream_tutorial_renders_carved_geometry_and_frame_motion() {
        #[derive(serde::Deserialize)]
        struct Selection {
            id: String,
            path: String,
            ranges: Vec<[usize; 2]>,
        }
        #[derive(serde::Deserialize)]
        struct Manifest {
            cases: Vec<Selection>,
        }
        let manifest: Manifest =
            serde_json::from_str(include_str!("../compatibility/gibber/manifest.json")).unwrap();
        let lines: Vec<_> = include_str!("../compatibility/gibber/examples/graphics.intro.js")
            .lines()
            .collect();
        let selection = |id| {
            let case = manifest.cases.iter().find(|case| case.id == id).unwrap();
            assert_eq!(case.path, "playground/examples/graphics.intro.js");
            case.ranges
                .iter()
                .flat_map(|&[start, end]| lines[start - 1..end].iter().copied())
                .collect::<Vec<_>>()
                .join("\n")
        };
        pollster::block_on(async {
            let (device, queue) = native_device().await;
            let resources = GraphicsResources::new(&device, wgpu::TextureFormat::Rgba8Unorm);
            let mut runtime = crate::scripting::Runtime::new().unwrap();
            let sphere = runtime
                .evaluate(&selection("graphics-onframe"))
                .unwrap()
                .scene
                .unwrap();
            let initial = render_test_scene(&device, &queue, &resources, &sphere);
            let time = std::f64::consts::FRAC_PI_8;
            let (commands, has_onframe) =
                runtime.frame(time, time / 2.0, 120.0, 0.8, true).unwrap();
            let moved = crate::scripting::Program::from_commands(
                commands,
                std::path::Path::new("."),
                has_onframe,
            )
            .unwrap()
            .scene
            .unwrap();
            let moved = render_test_scene(&device, &queue, &resources, &moved);
            let footprint = |pixels: &[u8]| {
                let positions: Vec<_> = pixels
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .enumerate()
                    .filter(|(_, p)| p[2] > 80 && u16::from(p[2]) > u16::from(p[0]) * 2)
                    .map(|(index, _)| (index % 64) as f32)
                    .collect();
                assert!(
                    positions.len() > 20,
                    "The tutorial must render visible geometry"
                );
                positions.iter().sum::<f32>() / positions.len() as f32
            };
            assert!(footprint(&moved) > footprint(&initial) + 5.0);
            let carved = crate::scripting::Runtime::new()
                .unwrap()
                .evaluate(&selection("graphics-difference"))
                .unwrap()
                .scene
                .unwrap();
            let carved = render_test_scene(&device, &queue, &resources, &carved);
            footprint(&carved);
            let center_blue = |pixels: &[u8]| pixels[(32 * 64 + 32) * 4 + 2];
            assert!(center_blue(&carved) < center_blue(&initial) / 2);
        });
    }

    #[test]
    #[ignore = "requires a working native GPU"]
    fn native_gpu_preview_caches_limits_cadence_and_blits_without_flipping() {
        pollster::block_on(async {
            let (device, queue) = native_device().await;
            let mut resources = GraphicsResources::new(&device, wgpu::TextureFormat::Rgba8Unorm);
            let mut scene = Scene::default();
            scene.visible = true;
            let mut uniform = scene.uniform(0.0, 1.0).unwrap();
            let now = Instant::now();
            let mut update = |uniform, size, time| {
                let mut encoder = device.create_command_encoder(&Default::default());
                let result =
                    resources.update_preview(&device, &queue, &mut encoder, uniform, size, time);
                queue.submit([encoder.finish()]);
                device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
                result
            };
            assert!(update(uniform, [64, 64], now).rendered);
            assert!(!update(uniform, [64, 64], now + FRAME_INTERVAL).rendered);
            uniform.settings[2] = 1.0;
            let delayed = update(uniform, [64, 64], now + Duration::from_millis(5));
            assert!(!delayed.rendered);
            assert_eq!(delayed.repaint_in, Some(Duration::from_millis(28)));
            uniform.settings[2] = 2.0;
            assert!(update(uniform, [64, 64], now + FRAME_INTERVAL).rendered);
            uniform.settings[3] = 0.0;
            assert!(update(uniform, [64, 64], now + Duration::from_millis(34)).rendered);
            assert!(update(uniform, [128, 128], now + Duration::from_millis(35)).rendered);
            assert!(!update(uniform, [128, 128], now + FRAME_INTERVAL * 2).rendered);
            assert_eq!(
                resources
                    .preview
                    .as_ref()
                    .unwrap()
                    .uniform
                    .unwrap()
                    .settings[2],
                2.0
            );
            let texture = target(&device, 64);
            let view = texture.create_view(&Default::default());
            let mut encoder = device.create_command_encoder(&Default::default());
            {
                let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("Cached preview blit test"),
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
                resources.paint_preview(&mut pass);
            }
            let pixels = read_pixels(&device, &queue, encoder, &texture);
            assert!(
                pixels[2] > pixels[(63 * 64) * 4 + 2],
                "Background must stay brighter at the top"
            );
            assert!(
                pixels
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .all(|pixel| pixel[3] == 255)
            );

            for script in [
                "Sphere(.9).render();",
                include_str!("../examples/graphics.js"),
            ] {
                let program = crate::scripting::Runtime::new()
                    .unwrap()
                    .evaluate(script)
                    .unwrap();
                let mut world = crate::geometry::World::default();
                for command in program.graphics {
                    world.apply(command, 0.0).unwrap();
                }
                queue.write_buffer(
                    &resources.buffer,
                    0,
                    bytemuck::bytes_of(&world.scene.uniform(2.0, 1.0).unwrap()),
                );
                let texture = target(&device, 1024);
                let view = texture.create_view(&Default::default());
                let mut times = Vec::new();
                for iteration in 0..12 {
                    let start = Instant::now();
                    let mut encoder = device.create_command_encoder(&Default::default());
                    {
                        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                            label: Some("Optimized shader timing"),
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
                    queue.submit([encoder.finish()]);
                    device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
                    if iteration >= 3 {
                        times.push(start.elapsed());
                    }
                }
                times.sort();
                eprintln!(
                    "Optimized 1024x1024 {}: median {:.3} ms submit-and-wait",
                    if script.starts_with("Sphere") {
                        "sphere"
                    } else {
                        "CSG"
                    },
                    times[times.len() / 2].as_secs_f64() * 1000.0
                );
            }
        });
    }

    #[test]
    #[ignore = "requires a working native GPU"]
    fn native_gpu_distance_evaluator_matches_material_evaluator() {
        pollster::block_on(async {
            let (device, queue) = native_device().await;
            let source = format!(
                "{}\n{}",
                crate::geometry::SHADER,
                r#"
struct Distances { values:array<vec2<f32>,64>, }
@group(1) @binding(0) var<storage,read_write> distances:Distances;
@compute @workgroup_size(64)
fn compare(@builtin(global_invocation_id) id:vec3<u32>) {
    let point=vec3<f32>(f32(id.x%4u)-1.5,f32((id.x/4u)%4u)-1.5,f32(id.x/16u)-1.5)*0.8;
    distances.values[id.x]=vec2<f32>(distance_only(point),surface(point).distance);
}
"#
            );
            let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("Distance evaluator regression"),
                source: wgpu::ShaderSource::Wgsl(source.into()),
            });
            let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: None,
                layout: None,
                module: &shader,
                entry_point: Some("compare"),
                compilation_options: Default::default(),
                cache: None,
            });
            let uniform = device.create_buffer(&wgpu::BufferDescriptor {
                label: None,
                size: std::mem::size_of::<Uniform>() as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            let output = device.create_buffer(&wgpu::BufferDescriptor {
                label: None,
                size: 512,
                usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
                mapped_at_creation: false,
            });
            let read = device.create_buffer(&wgpu::BufferDescriptor {
                label: None,
                size: 512,
                usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            let scene_bindings = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: None,
                layout: &pipeline.get_bind_group_layout(0),
                entries: &[wgpu::BindGroupEntry {
                    binding: 0,
                    resource: uniform.as_entire_binding(),
                }],
            });
            let output_bindings = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: None,
                layout: &pipeline.get_bind_group_layout(1),
                entries: &[wgpu::BindGroupEntry {
                    binding: 0,
                    resource: output.as_entire_binding(),
                }],
            });
            for script in [
                "Sphere(.9).render();",
                "Box(.5,.7,.9).rotate(30,0,1,0).render();",
                "Torus(.7,.18).translate(.3,0,0).render();",
                "Union(Sphere(.7),Box(.6)).scale(.8).render();",
                "Difference(Box(.8),Sphere(.9)).render();",
                "Intersection(Box(.8),Sphere(.9)).render();",
                "SmoothUnion(Sphere(.7).translate(-.5,0,0),Torus(.7,.18),.3).scale(.8).render();",
                "var leaf=Sphere();var tree=leaf;for(var i=0;i<16;i++)tree=Union(leaf,tree);tree.render();",
            ] {
                let scene = crate::scripting::Runtime::new()
                    .unwrap()
                    .evaluate(script)
                    .unwrap()
                    .scene
                    .unwrap();
                queue.write_buffer(
                    &uniform,
                    0,
                    bytemuck::bytes_of(&scene.uniform(0.0, 1.0).unwrap()),
                );
                let mut encoder = device.create_command_encoder(&Default::default());
                {
                    let mut pass = encoder.begin_compute_pass(&Default::default());
                    pass.set_pipeline(&pipeline);
                    pass.set_bind_group(0, &scene_bindings, &[]);
                    pass.set_bind_group(1, &output_bindings, &[]);
                    pass.dispatch_workgroups(1, 1, 1);
                }
                encoder.copy_buffer_to_buffer(&output, 0, &read, 0, 512);
                let data = read_buffer(&device, &queue, encoder, &read);
                for pair in data.as_chunks::<8>().0 {
                    let distance = f32::from_le_bytes(pair[..4].try_into().unwrap());
                    let material_distance = f32::from_le_bytes(pair[4..].try_into().unwrap());
                    assert!(
                        (distance - material_distance).abs() < 1e-6,
                        "Distance/material mismatch for {script}: {distance} vs {material_distance}"
                    );
                }
            }
        });
    }
}
