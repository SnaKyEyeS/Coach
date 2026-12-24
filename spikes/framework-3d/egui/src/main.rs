//! Candidate 2: eframe on wgpu. The scene is drawn on egui's own device in a
//! paint callback (`prepare` renders off screen with MSAA and depth, `paint`
//! copies the result into egui's pass).

#[path = "../../common/egui_overlay.rs"]
mod egui_overlay;
#[path = "../../common/live.rs"]
mod live;
#[path = "../../common/render.rs"]
mod render;
#[path = "../../common/scene.rs"]
mod scene;
#[path = "../../common/stats.rs"]
mod stats;

use std::time::Instant;

use eframe::egui_wgpu::{self, CallbackTrait};

/// wgpu 30 takes optional vertex buffer slots.
fn slot(layout: wgpu::VertexBufferLayout<'_>) -> Option<wgpu::VertexBufferLayout<'_>> {
    Some(layout)
}

const SCENE_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

fn texture(
    device: &wgpu::Device,
    size: (u32, u32),
    sample_count: u32,
    format: wgpu::TextureFormat,
    usage: wgpu::TextureUsages,
) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: wgpu::Extent3d { width: size.0, height: size.1, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage,
        view_formats: &[],
    })
}

const BLIT: &str = r#"
@group(0) @binding(0) var t: texture_2d<f32>;
@group(0) @binding(1) var s: sampler;
struct Out { @builtin(position) pos: vec4<f32>, @location(0) uv: vec2<f32> };
@vertex fn vs(@builtin(vertex_index) i: u32) -> Out {
    let uv = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    return Out(vec4<f32>(uv * vec2<f32>(2.0, -2.0) + vec2<f32>(-1.0, 1.0), 0.0, 1.0), uv);
}
@fragment fn fs(i: Out) -> @location(0) vec4<f32> { return textureSample(t, s, i.uv); }
"#;

struct Resources {
    scene: render::SceneRenderer,
    blit: wgpu::RenderPipeline,
    sampler: wgpu::Sampler,
    target: Option<((u32, u32), wgpu::TextureView, wgpu::BindGroup)>,
}

struct SceneCallback {
    size: (u32, u32),
    seconds: f32,
}

impl CallbackTrait for SceneCallback {
    fn prepare(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        _: &egui_wgpu::ScreenDescriptor,
        encoder: &mut wgpu::CommandEncoder,
        resources: &mut egui_wgpu::CallbackResources,
    ) -> Vec<wgpu::CommandBuffer> {
        let Some(r) = resources.get_mut::<Resources>() else { return Vec::new() };
        if r.target.as_ref().is_none_or(|t| t.0 != self.size) {
            let texture = texture(device, self.size, 1, SCENE_FORMAT, wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING);
            let view = texture.create_view(&Default::default());
            let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: None,
                layout: &r.blit.get_bind_group_layout(0),
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&view) },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&r.sampler) },
                ],
            });
            r.target = Some((self.size, view, bind));
        }
        if let Some((_, view, _)) = &r.target {
            r.scene.render(device, queue, encoder, view, self.size, self.seconds);
        }
        Vec::new()
    }

    fn paint(
        &self,
        _: eframe::egui::PaintCallbackInfo,
        pass: &mut wgpu::RenderPass<'static>,
        resources: &egui_wgpu::CallbackResources,
    ) {
        if let Some(r) = resources.get::<Resources>()
            && let Some((_, _, bind)) = &r.target
        {
            pass.set_pipeline(&r.blit);
            pass.set_bind_group(0, bind, &[]);
            pass.draw(0..3, 0..1);
        }
    }
}

struct Spike {
    stats: stats::Stats,
    adapter: String,
}

impl Spike {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        egui_overlay::fonts(&cc.egui_ctx);
        let state = cc.wgpu_render_state.as_ref().expect("wgpu");
        let device = &state.device;
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: None,
            source: wgpu::ShaderSource::Wgsl(BLIT.into()),
        });
        let blit = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: None,
            layout: None,
            vertex: wgpu::VertexState { module: &shader, entry_point: Some("vs"), compilation_options: Default::default(), buffers: &[] },
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs"),
                compilation_options: Default::default(),
                targets: &[Some(state.target_format.into())],
            }),
            multiview_mask: None,
            cache: None,
        });
        let info = state.adapter.get_info();
        let resources = Resources {
            scene: render::SceneRenderer::new(device, &state.queue, SCENE_FORMAT),
            blit,
            sampler: device.create_sampler(&Default::default()),
            target: None,
        };
        state.renderer.write().callback_resources.insert(resources);
        Self { stats: stats::Stats::new(), adapter: format!("{} {:?}", info.name, info.backend) }
    }
}

impl eframe::App for Spike {
    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let screen = ctx.content_rect();
        let ppp = ctx.pixels_per_point();
        let size = (
            ((screen.width() * ppp).round() as u32).max(1),
            ((screen.height() * ppp).round() as u32).max(1),
        );
        let seconds = self.stats.elapsed();
        let begin = Instant::now();
        ui.painter().add(egui_wgpu::Callback::new_paint_callback(screen, SceneCallback { size, seconds }));
        egui_overlay::draw(&ctx, &live::Live::at(seconds), screen.size());
        let work = begin.elapsed().as_secs_f32() * 1000.0;
        self.stats.info = format!("scene on {} (egui's device)", self.adapter);
        if self.stats.frame(size, work) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        ctx.request_repaint();
    }
}

fn main() -> eframe::Result {
    let mut options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([1920.0, 1080.0]).with_app_id("spike-framework"),
        ..Default::default()
    };
    let power = if std::env::var("SPIKE_GPU").as_deref() == Ok("dgpu") {
        wgpu::PowerPreference::HighPerformance
    } else {
        wgpu::PowerPreference::LowPower
    };
    if let egui_wgpu::WgpuSetup::CreateNew(setup) = &mut options.wgpu_options.wgpu_setup {
        setup.power_preference = power;
    }
    eframe::run_native("spike-egui", options, Box::new(|cc| Ok(Box::new(Spike::new(cc)))))
}
