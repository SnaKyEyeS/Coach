//! Candidate 3: Bevy draws the scene; bevy_egui draws the overlay.

#[path = "../../common/egui_overlay.rs"]
mod egui_overlay;
#[path = "../../common/live.rs"]
mod live;
#[path = "../../common/scene.rs"]
mod scene;
#[path = "../../common/stats.rs"]
mod stats;

use bevy::asset::RenderAssetUsages;
use bevy::core_pipeline::tonemapping::Tonemapping;
use bevy::mesh::PrimitiveTopology;
use bevy::pbr::{DistanceFog, FogFalloff};
use bevy::prelude::*;
use bevy::render::RenderPlugin;
use bevy::render::renderer::RenderAdapterInfo;
use bevy::render::settings::{PowerPreference, RenderCreation, WgpuSettings};
use bevy::render::view::Msaa;
use bevy::window::{PrimaryWindow, WindowResolution};
use bevy::winit::{UpdateMode, WinitSettings};
use bevy_egui::{EguiContexts, EguiPlugin, EguiPrimaryContextPass};

#[derive(Resource)]
struct Run(stats::Stats);

fn srgb(c: [f32; 3]) -> Color {
    Color::srgb(c[0], c[1], c[2])
}

fn setup(mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>, mut materials: ResMut<Assets<StandardMaterial>>) {
    let vertices = scene::mesh();
    let positions: Vec<[f32; 3]> = vertices.iter().map(|v| v.pos).collect();
    let colors: Vec<[f32; 4]> = vertices.iter().map(|v| srgb(v.color).to_linear().to_f32_array()).collect();
    let mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors);
    let material = StandardMaterial { unlit: true, cull_mode: None, ..default() };
    commands.spawn((Mesh3d(meshes.add(mesh)), MeshMaterial3d(materials.add(material))));
    commands.spawn((
        Camera3d::default(),
        Projection::Perspective(PerspectiveProjection { fov: scene::FOV_Y, near: 0.3, far: 600.0, ..default() }),
        Msaa::Sample4,
        Tonemapping::None,
        DistanceFog { color: srgb(scene::SKY), falloff: FogFalloff::Linear { start: 90.0, end: 320.0 }, ..default() },
    ));
}

fn drive(run: Res<Run>, mut camera: Single<&mut Transform, With<Camera3d>>) {
    let cam = scene::camera(run.0.elapsed());
    **camera = Transform::from_translation(Vec3::from_array(cam.eye)).looking_at(Vec3::from_array(cam.target), Vec3::Y);
}

fn overlay(mut contexts: EguiContexts, run: Res<Run>, mut fonts_set: Local<u32>) -> Result {
    let ctx = contexts.ctx_mut()?;
    // New fonts take effect on the following pass, so draw from the one after.
    if *fonts_set < 2 {
        if *fonts_set == 0 {
            egui_overlay::fonts(ctx);
        }
        *fonts_set += 1;
        return Ok(());
    }
    let screen = ctx.content_rect().size();
    egui_overlay::draw(ctx, &live::Live::at(run.0.elapsed()), screen);
    Ok(())
}

fn measure(
    mut run: ResMut<Run>,
    window: Single<&Window, With<PrimaryWindow>>,
    adapter: Res<RenderAdapterInfo>,
    mut exit: MessageWriter<AppExit>,
) {
    let size = (window.physical_width(), window.physical_height());
    run.0.info = format!("scene on {} {:?} (Bevy's device); work_ms not instrumented", adapter.name, adapter.backend);
    if run.0.frame(size, 0.0) {
        exit.write(AppExit::Success);
    }
}

fn main() {
    let power = if std::env::var("SPIKE_GPU").as_deref() == Ok("dgpu") {
        PowerPreference::HighPerformance
    } else {
        PowerPreference::LowPower
    };
    App::new()
        .insert_resource(ClearColor(srgb(scene::SKY)))
        .insert_resource(Run(stats::Stats::new()))
        .insert_resource(WinitSettings { focused_mode: UpdateMode::Continuous, unfocused_mode: UpdateMode::Continuous })
        .add_plugins(
            DefaultPlugins
                .set(RenderPlugin {
                    render_creation: RenderCreation::Automatic(Box::new(WgpuSettings { power_preference: power, ..default() })),
                    ..default()
                })
                .set(WindowPlugin {
                    primary_window: Some(Window {
                        title: "spike-bevy".into(),
                        name: Some("spike-framework".into()),
                        resolution: WindowResolution::new(1920, 1080),
                        ..default()
                    }),
                    ..default()
                }),
        )
        .add_plugins(EguiPlugin::default())
        .add_systems(Startup, setup)
        .add_systems(Update, (drive, measure))
        .add_systems(EguiPrimaryContextPass, overlay)
        .run();
}
