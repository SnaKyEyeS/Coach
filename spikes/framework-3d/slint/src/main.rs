//! Candidate 4: Slint on wgpu; the scene is rendered on Slint's device and
//! shown as an `Image` backed by that texture.

#[path = "../../common/live.rs"]
mod live;
#[path = "../../common/render.rs"]
mod render;
#[path = "../../common/scene.rs"]
mod scene;
#[path = "../../common/stats.rs"]
mod stats;

use std::time::Instant;

use slint::wgpu_30::WGPUConfiguration;

slint::slint! {
    import "../../../../crates/coach-app/assets/fonts/IBMPlexSans-Regular.ttf";
    import "../../../../crates/coach-app/assets/fonts/IBMPlexSans-SemiBold.ttf";

    component Metric inherits VerticalLayout {
        in property <string> name;
        in property <string> value;
        in property <string> unit;
        spacing: 4px;
        Text { text: root.name; font-size: 13px; color: #a0a6b0; }
        HorizontalLayout {
            alignment: start;
            spacing: 6px;
            v := Text { text: root.value; font-size: 40px; color: #eceff4; }
            Text { text: root.unit; font-size: 14px; color: #a0a6b0; y: v.y + v.font-metrics.ascent - self.font-metrics.ascent; }
        }
    }

    export component Spike inherits Window {
        title: "spike-slint";
        preferred-width: 1920px;
        preferred-height: 1080px;
        default-font-family: "IBM Plex Sans";
        background: black;
        in property <image> scene;
        in property <string> power;
        in property <string> heart-rate;
        in property <string> cadence;
        in property <string> speed;
        in property <string> line;
        in property <string> target-line;
        Image { width: 100%; height: 100%; source: root.scene; }
        Rectangle {
            x: 32px; y: 32px; width: 520px; height: top.preferred-height;
            border-radius: 14px; background: #1c1c1ecc;
            top := VerticalLayout {
                padding: 24px; spacing: 16px;
                Text { text: "POWER 3 S · PEDALS"; font-size: 13px; color: #a0a6b0; }
                HorizontalLayout {
                    alignment: start;
                    spacing: 12px;
                    p := Text { text: root.power; font-size: 160px; font-weight: 600; color: #eceff4; }
                    Text { text: "W"; font-size: 24px; color: #a0a6b0; y: p.y + p.font-metrics.ascent - self.font-metrics.ascent; }
                }
                HorizontalLayout {
                    alignment: space-between;
                    Metric { name: "HEART RATE"; value: root.heart-rate; unit: "bpm"; }
                    Metric { name: "CADENCE"; value: root.cadence; unit: "rpm"; }
                    Metric { name: "SPEED"; value: root.speed; unit: "km/h"; }
                }
            }
        }
        chart-panel := Rectangle {
            x: 32px; y: parent.height - 252px; width: parent.width - 64px; height: 220px;
            border-radius: 14px; background: #1c1c1ecc;
            Text { x: 16px; y: 16px; text: "POWER W · LAST 60 S · TARGET"; font-size: 13px; color: #a0a6b0; }
            Path {
                x: 16px; y: 42px; width: parent.width - 32px; height: 162px;
                viewbox-width: self.width / 1px; viewbox-height: self.height / 1px;
                commands: root.target-line; stroke: #a0a6b0; stroke-width: 1px;
            }
            Path {
                x: 16px; y: 42px; width: parent.width - 32px; height: 162px;
                viewbox-width: self.width / 1px; viewbox-height: self.height / 1px;
                commands: root.line; stroke: #ebcb8b; stroke-width: 2px;
            }
        }
    }
}

/// wgpu 30 takes optional vertex buffer slots.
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
    })
}

const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

struct Gpu {
    device: wgpu::Device,
    queue: wgpu::Queue,
    scene: render::SceneRenderer,
    // Two targets, so the one on screen is never the one being drawn.
    targets: Option<((u32, u32), [wgpu::Texture; 2])>,
    next: usize,
}

fn chart_y(value: f32) -> f32 {
    162.0 * (1.0 - (value - live::CHART_MIN) / (live::CHART_MAX - live::CHART_MIN))
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut configuration = WGPUConfiguration::default();
    if let WGPUConfiguration::Automatic(settings) = &mut configuration {
        settings.power_preference = if std::env::var("SPIKE_GPU").as_deref() == Ok("dgpu") {
            wgpu::PowerPreference::HighPerformance
        } else {
            wgpu::PowerPreference::LowPower
        };
    }
    slint::BackendSelector::new().require_wgpu_30(configuration).select()?;
    let app = Spike::new()?;

    let weak = app.as_weak();
    let mut stats = stats::Stats::new();
    let mut gpu: Option<Gpu> = None;
    let mut tick = 0;
    app.window().set_rendering_notifier(move |state, api| {
        let Some(app) = weak.upgrade() else { return };
        match state {
            slint::RenderingState::RenderingSetup => {
                if let slint::GraphicsAPI::WGPU30 { device, queue, .. } = api {
                    gpu = Some(Gpu {
                        scene: render::SceneRenderer::new(device, queue, FORMAT),
                        device: device.clone(),
                        queue: queue.clone(),
                        targets: None,
                        next: 0,
                    });
                }
            }
            slint::RenderingState::BeforeRendering => {
                let Some(g) = &mut gpu else { return };
                let physical = app.window().size();
                let size = (physical.width.max(1), physical.height.max(1));
                let seconds = stats.elapsed();
                let begin = Instant::now();
                if g.targets.as_ref().is_none_or(|t| t.0 != size) {
                    let make = || texture(&g.device, size, 1, FORMAT, wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING);
                    g.targets = Some((size, [make(), make()]));
                }
                if let Some((_, targets)) = &g.targets {
                    let target = &targets[g.next];
                    let mut encoder = g.device.create_command_encoder(&Default::default());
                    g.scene.render(&g.device, &g.queue, &mut encoder, &target.create_view(&Default::default()), size, seconds);
                    g.queue.submit([encoder.finish()]);
                    if let Ok(image) = slint::Image::try_from(target.clone()) {
                        app.set_scene(image);
                    }
                    g.next = 1 - g.next;
                }
                let live = live::Live::at(seconds);
                if live.tick != tick {
                    tick = live.tick;
                    app.set_power(live.power.to_string().into());
                    app.set_heart_rate(live.heart_rate.to_string().into());
                    app.set_cadence(live.cadence.to_string().into());
                    app.set_speed(format!("{:.1}", live.speed).into());
                    // Chart width in logical pixels: the window less the panel's margins and padding.
                    let width = size.0 as f32 / app.window().scale_factor() - 96.0;
                    app.set_target_line(format!("M 0 {0} L {width} {0}", chart_y(live::TARGET)).into());
                    let mut line = String::new();
                    for (i, v) in live.history.iter().enumerate() {
                        let command = if i == 0 { 'M' } else { 'L' };
                        let x = i as f32 * width / (live.history.len() - 1) as f32;
                        line.push_str(&format!("{command} {x:.1} {:.1} ", chart_y(*v)));
                    }
                    app.set_line(line.into());
                }
                let work = begin.elapsed().as_secs_f32() * 1000.0;
                stats.info = "scene on Slint's device".into();
                if stats.frame(size, work) {
                    let _ = slint::quit_event_loop();
                }
                app.window().request_redraw();
            }
            slint::RenderingState::RenderingTeardown => gpu = None,
            _ => {}
        }
    })?;
    app.run()?;
    Ok(())
}
