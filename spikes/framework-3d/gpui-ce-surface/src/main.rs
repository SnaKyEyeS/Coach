//! Candidate 1b: the community fork gpui-ce, whose `surface` element takes a
//! texture rendered on GPUI's own wgpu device. No CPU round trip.

#[path = "../../common/gpui_overlay.rs"]
mod gpui_overlay;
#[path = "../../common/live.rs"]
mod live;
#[path = "../../common/render.rs"]
mod render;
#[path = "../../common/scene.rs"]
mod scene;
#[path = "../../common/stats.rs"]
mod stats;

use std::time::Instant;

use gpui::{prelude::*, *};
use gpui_ce_wgpu::{WgpuContextHandle, WgpuRenderTarget};
use live::Live;

/// wgpu 29 takes plain vertex buffer layouts.
fn slot(layout: wgpu::VertexBufferLayout<'_>) -> wgpu::VertexBufferLayout<'_> {
    layout
}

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

struct Spike {
    gpu: Option<(WgpuContextHandle, render::SceneRenderer, WgpuRenderTarget)>,
    stats: stats::Stats,
}

impl Spike {
    fn draw(&mut self, window: &Window, size: (u32, u32), seconds: f32) {
        let Some(context) = WgpuContextHandle::from_window(window) else {
            self.gpu = None;
            return;
        };
        if self.gpu.as_ref().is_some_and(|g| !context.is_same_device(&g.0)) || context.device_lost() {
            self.gpu = None;
        }
        if context.device_lost() {
            return;
        }
        let device_size = gpui::size(DevicePixels(size.0 as i32), DevicePixels(size.1 as i32));
        let (context, scene, target) = self.gpu.get_or_insert_with(|| {
            let scene = render::SceneRenderer::new(context.device(), context.queue(), context.texture_format());
            let target = WgpuRenderTarget::new(&context, device_size);
            (context, scene, target)
        });
        target.resize(context, device_size);
        let mut encoder = context.device().create_command_encoder(&Default::default());
        scene.render(context.device(), context.queue(), &mut encoder, target.view(), size, seconds);
        context.queue().submit([encoder.finish()]);
    }
}

impl Render for Spike {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let viewport = window.viewport_size();
        let scale = window.scale_factor();
        let size = (
            ((f32::from(viewport.width) * scale).round() as u32).max(1),
            ((f32::from(viewport.height) * scale).round() as u32).max(1),
        );
        let seconds = self.stats.elapsed();
        let begin = Instant::now();
        self.draw(window, size, seconds);
        let work = begin.elapsed().as_secs_f32() * 1000.0;
        if let Some((context, ..)) = &self.gpu {
            let info = context.adapter_info();
            self.stats.info = format!("scene on {} {:?} (GPUI's device)", info.name, info.backend);
        }
        if self.stats.frame(size, work) {
            cx.quit();
        }
        window.request_animation_frame();

        let mut root = div().size_full().bg(rgb(0x000000));
        if let Some((.., target)) = &self.gpu {
            root = root.child(target.surface().absolute().size_full());
        }
        root.child(gpui_overlay::overlay(Live::at(seconds)))
    }
}

fn main() {
    gpui_platform::application().run(|cx: &mut App| {
        gpui_overlay::load_fonts(cx);
        cx.on_window_closed(|cx, _| cx.quit()).detach();
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds::centered(None, size(px(1920.), px(1080.)), cx))),
            app_id: Some("spike-framework".to_owned()),
            // Keep 60 fps while another window has the focus, so the run measures the renderer.
            inactive_frame_interval: None,
            ..Default::default()
        };
        if cx
            .open_window(options, |_, cx| cx.new(|_| Spike { gpu: None, stats: stats::Stats::new() }))
            .is_err()
        {
            cx.quit();
        }
    });
}
