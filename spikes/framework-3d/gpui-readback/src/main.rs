//! Candidate 1: pinned GPUI 0.3.0; the scene is drawn by our own wgpu device
//! off screen, read back to the CPU and shown with `paint_image`.

#[path = "../../common/live.rs"]
mod live;
#[path = "../../common/gpui_overlay.rs"]
mod gpui_overlay;
#[path = "../../common/render.rs"]
mod render;
#[path = "../../common/scene.rs"]
mod scene;
#[path = "../../common/stats.rs"]
mod stats;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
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

struct Slot {
    buffer: wgpu::Buffer,
    ready: Arc<AtomicBool>,
    in_flight: Option<(u64, (u32, u32), u32)>, // sequence, size, row stride
}

struct Offscreen {
    device: wgpu::Device,
    queue: wgpu::Queue,
    scene: render::SceneRenderer,
    target: Option<((u32, u32), wgpu::Texture)>,
    slots: Vec<Slot>,
    sequence: u64,
    adapter: String,
}

const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Bgra8Unorm;

impl Offscreen {
    fn new() -> Self {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let power_preference = if std::env::var("SPIKE_GPU").as_deref() == Ok("dgpu") {
            wgpu::PowerPreference::HighPerformance
        } else {
            wgpu::PowerPreference::LowPower
        };
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference,
            ..Default::default()
        }))
        .expect("no adapter");
        let (device, queue) =
            pollster::block_on(adapter.request_device(&Default::default())).expect("no device");
        let scene = render::SceneRenderer::new(&device, &queue, FORMAT);
        let info = adapter.get_info();
        Self {
            scene,
            device,
            queue,
            target: None,
            slots: Vec::new(),
            sequence: 0,
            adapter: format!("{} {:?}", info.name, info.backend),
        }
    }

    /// Submits a new frame and returns the newest one that has arrived, if any.
    fn frame(&mut self, size: (u32, u32), seconds: f32) -> Option<Arc<RenderImage>> {
        let stride = (size.0 * 4).next_multiple_of(256);
        if self.target.as_ref().is_none_or(|t| t.0 != size) {
            let texture = texture(&self.device, size, 1, FORMAT, wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC);
            self.target = Some((size, texture));
            self.slots = (0..3)
                .map(|_| Slot {
                    buffer: self.device.create_buffer(&wgpu::BufferDescriptor {
                        label: None,
                        size: stride as u64 * size.1 as u64,
                        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
                        mapped_at_creation: false,
                    }),
                    ready: Arc::default(),
                    in_flight: None,
                })
                .collect();
        }

        // Collect what has arrived; keep the newest.
        let _ = self.device.poll(wgpu::PollType::Poll);
        let mut arrived: Vec<usize> = (0..self.slots.len())
            .filter(|&i| self.slots[i].in_flight.is_some() && self.slots[i].ready.load(Ordering::Acquire))
            .collect();
        arrived.sort_by_key(|&i| self.slots[i].in_flight.map(|f| f.0));
        let mut image = None;
        for (n, &i) in arrived.iter().enumerate() {
            let slot = &mut self.slots[i];
            let Some((_, (w, h), stride)) = slot.in_flight.take() else { continue };
            if n + 1 == arrived.len() {
                let data = slot.buffer.slice(..).get_mapped_range().expect("mapped");
                let mut pixels = Vec::with_capacity((w * h * 4) as usize);
                for row in data.chunks(stride as usize) {
                    pixels.extend_from_slice(&row[..(w * 4) as usize]);
                }
                drop(data);
                let buffer = image::RgbaImage::from_raw(w, h, pixels).expect("size");
                image = Some(Arc::new(RenderImage::new(vec![image::Frame::new(buffer)])));
            }
            slot.buffer.unmap();
            slot.ready.store(false, Ordering::Release);
        }

        if let Some(slot) = self.slots.iter_mut().find(|s| s.in_flight.is_none())
            && let Some((_, texture)) = &self.target
        {
            let view = texture.create_view(&Default::default());
            let mut encoder = self.device.create_command_encoder(&Default::default());
            self.scene.render(&self.device, &self.queue, &mut encoder, &view, size, seconds);
            encoder.copy_texture_to_buffer(
                texture.as_image_copy(),
                wgpu::TexelCopyBufferInfo {
                    buffer: &slot.buffer,
                    layout: wgpu::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(stride),
                        rows_per_image: None,
                    },
                },
                wgpu::Extent3d { width: size.0, height: size.1, depth_or_array_layers: 1 },
            );
            self.queue.submit([encoder.finish()]);
            let ready = slot.ready.clone();
            slot.buffer.slice(..).map_async(wgpu::MapMode::Read, move |result| {
                if result.is_ok() {
                    ready.store(true, Ordering::Release);
                }
            });
            self.sequence += 1;
            slot.in_flight = Some((self.sequence, size, stride));
        }
        image
    }
}

struct Spike {
    offscreen: Offscreen,
    stats: stats::Stats,
    image: Option<Arc<RenderImage>>,
    stale: u64,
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
        match self.offscreen.frame(size, seconds) {
            Some(image) => {
                if let Some(old) = self.image.replace(image) {
                    let _ = window.drop_image(old);
                }
            }
            None => self.stale += 1,
        }
        let work = begin.elapsed().as_secs_f32() * 1000.0;
        self.stats.info = format!("scene on {}; frames without a new 3D image: {}", self.offscreen.adapter, self.stale);
        if self.stats.frame(size, work) {
            cx.quit();
        }
        window.request_animation_frame();

        let image = self.image.clone();
        div()
            .size_full()
            .bg(rgb(0x000000))
            .child(
                canvas(
                    |_, _, _| (),
                    move |bounds, _, window, _| {
                        if let Some(image) = image {
                            let _ = window.paint_image(bounds, bounds, Corners::default(), image, 0, false);
                        }
                    },
                )
                .size_full(),
            )
            .child(gpui_overlay::overlay(Live::at(seconds)))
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
            low_power_frame_interval: None,
            ..Default::default()
        };
        let opened = cx.open_window(options, |_, cx| {
            cx.new(|_| Spike {
                offscreen: Offscreen::new(),
                stats: stats::Stats::new(),
                image: None,
                stale: 0,
            })
        });
        cx.spawn(async move |cx| {
            if opened.await.is_err() {
                cx.update(|cx| cx.quit());
            }
        })
        .detach();
    });
}
