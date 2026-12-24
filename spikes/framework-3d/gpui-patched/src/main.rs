//! Candidate 1c: the pinned GPUI 0.3.0 with a small local patch
//! (`gpui-surface.patch`): the window hands out its wgpu device and paints a
//! texture rendered on it.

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

use std::sync::Arc;
use std::time::Instant;

use gpui::{prelude::*, *};
use live::Live;

/// wgpu 31 takes optional vertex buffer slots.
fn slot(layout: wgpu::VertexBufferLayout<'_>) -> Option<wgpu::VertexBufferLayout<'_>> {
    Some(layout)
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
        texture_binding_view_dimension: None,
    })
}

const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Bgra8Unorm;

type Context_ = (Arc<wgpu::Device>, Arc<wgpu::Queue>);

struct Gpu {
    context: Context_,
    scene: render::SceneRenderer,
    // Two targets, so the one on screen is never the one being drawn.
    targets: Option<((u32, u32), [Arc<wgpu::TextureView>; 2])>,
    next: usize,
}

struct Spike {
    gpu: Option<Gpu>,
    front: Option<Arc<wgpu::TextureView>>,
    stats: stats::Stats,
}

impl Spike {
    fn draw(&mut self, window: &Window, size: (u32, u32), seconds: f32) {
        let Some(context) = window.gpu_context().and_then(|c| c.downcast::<Context_>().ok()) else {
            self.gpu = None;
            return;
        };
        if self.gpu.as_ref().is_some_and(|g| !Arc::ptr_eq(&g.context.0, &context.0)) {
            self.gpu = None;
        }
        let g = self.gpu.get_or_insert_with(|| Gpu {
            scene: render::SceneRenderer::new(&context.0, &context.1, FORMAT),
            context: *context,
            targets: None,
            next: 0,
        });
        let (device, queue) = &g.context;
        if g.targets.as_ref().is_none_or(|t| t.0 != size) {
            let make = || {
                let usage = wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING;
                Arc::new(texture(device, size, 1, FORMAT, usage).create_view(&Default::default()))
            };
            g.targets = Some((size, [make(), make()]));
        }
        if let Some((_, targets)) = &g.targets {
            let target = &targets[g.next];
            let mut encoder = device.create_command_encoder(&Default::default());
            g.scene.render(device, queue, &mut encoder, target, size, seconds);
            queue.submit([encoder.finish()]);
            self.front = Some(target.clone());
            g.next = 1 - g.next;
        }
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
        self.stats.info = "scene on GPUI's device (patched 0.3.0)".into();
        if self.stats.frame(size, work) {
            cx.quit();
        }
        window.request_animation_frame();

        let mut root = div().size_full().bg(rgb(0x000000));
        if let Some(front) = self.front.clone() {
            root = root.child(
                canvas(|_, _, _| (), move |bounds, _, window, _| window.paint_texture(bounds, front))
                    .absolute()
                    .size_full(),
            );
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
        let opened = cx.open_window(options, |_, cx| cx.new(|_| Spike { gpu: None, front: None, stats: stats::Stats::new() }));
        cx.spawn(async move |cx| {
            if opened.await.is_err() {
                cx.update(|cx| cx.quit());
            }
        })
        .detach();
    });
}
