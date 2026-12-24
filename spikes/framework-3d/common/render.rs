//! Draws the scene with wgpu into a caller-supplied view, with 4x MSAA and depth.

use super::scene::{self, Vertex};

const SHADER: &str = r#"
struct U { view_proj: mat4x4<f32>, eye: vec4<f32>, sky: vec4<f32> };
@group(0) @binding(0) var<uniform> u: U;
struct Out { @builtin(position) pos: vec4<f32>, @location(0) color: vec3<f32>, @location(1) world: vec3<f32> };
@vertex fn vs(@location(0) p: vec3<f32>, @location(1) c: vec3<f32>) -> Out {
    return Out(u.view_proj * vec4<f32>(p, 1.0), c, p);
}
@fragment fn fs(i: Out) -> @location(0) vec4<f32> {
    let fog = smoothstep(90.0, 320.0, distance(i.world, u.eye.xyz));
    var c = mix(i.color, u.sky.xyz, fog);
    // u.sky.w is 1 when the target encodes to sRGB itself.
    if (u.sky.w > 0.5) { c = pow(c, vec3<f32>(2.2)); }
    return vec4<f32>(c, 1.0);
}
"#;

const SAMPLES: u32 = 4;
const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;

pub struct SceneRenderer {
    pipeline: wgpu::RenderPipeline,
    uniforms: wgpu::Buffer,
    bind: wgpu::BindGroup,
    vertices: wgpu::Buffer,
    count: u32,
    format: wgpu::TextureFormat,
    attachments: Option<((u32, u32), wgpu::TextureView, wgpu::TextureView)>,
}

fn bytes(values: &[f32]) -> Vec<u8> {
    values.iter().flat_map(|f| f.to_le_bytes()).collect()
}

impl SceneRenderer {
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue, format: wgpu::TextureFormat) -> Self {
        let mesh = scene::mesh();
        let data: Vec<f32> = mesh
            .iter()
            .flat_map(|v: &Vertex| v.pos.into_iter().chain(v.color))
            .collect();
        let vertices = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("scene vertices"),
            size: (data.len() * 4) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        queue.write_buffer(&vertices, 0, &bytes(&data));
        let uniforms = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("scene uniforms"),
            size: 96,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("scene"),
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("scene"),
            layout: None,
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[super::slot(wgpu::VertexBufferLayout {
                    array_stride: 24,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3],
                })],
            },
            primitive: Default::default(),
            depth_stencil: Some(wgpu::DepthStencilState {
                format: DEPTH,
                depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::Less),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: wgpu::MultisampleState { count: SAMPLES, ..Default::default() },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs"),
                compilation_options: Default::default(),
                targets: &[Some(format.into())],
            }),
            multiview_mask: None,
            cache: None,
        });
        let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: uniforms.as_entire_binding() }],
        });
        Self { pipeline, uniforms, bind, vertices, count: mesh.len() as u32, format, attachments: None }
    }

    pub fn render(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        size: (u32, u32),
        seconds: f32,
    ) {
        if self.attachments.as_ref().is_none_or(|a| a.0 != size) {
            let make = |format| {
                super::texture(device, size, SAMPLES, format, wgpu::TextureUsages::RENDER_ATTACHMENT)
                    .create_view(&Default::default())
            };
            self.attachments = Some((size, make(self.format), make(DEPTH)));
        }
        let Some((_, color, depth)) = &self.attachments else { return };
        let cam = scene::camera(seconds);
        let view_proj = glam::Mat4::perspective_rh(scene::FOV_Y, size.0 as f32 / size.1 as f32, 0.3, 600.0)
            * glam::Mat4::look_at_rh(cam.eye.into(), cam.target.into(), glam::Vec3::Y);
        let srgb = matches!(self.format, wgpu::TextureFormat::Bgra8UnormSrgb | wgpu::TextureFormat::Rgba8UnormSrgb);
        let mut u = view_proj.to_cols_array().to_vec();
        u.extend([cam.eye[0], cam.eye[1], cam.eye[2], 0.0]);
        u.extend([scene::SKY[0], scene::SKY[1], scene::SKY[2], if srgb { 1.0 } else { 0.0 }]);
        queue.write_buffer(&self.uniforms, 0, &bytes(&u));
        let sky = scene::SKY.map(|c| if srgb { (c as f64).powf(2.2) } else { c as f64 });
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("scene"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: color,
                depth_slice: None,
                resolve_target: Some(target),
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color { r: sky[0], g: sky[1], b: sky[2], a: 1.0 }),
                    store: wgpu::StoreOp::Discard,
                },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: depth,
                depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Discard }),
                stencil_ops: None,
            }),
            ..Default::default()
        });
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.bind, &[]);
        pass.set_vertex_buffer(0, self.vertices.slice(..));
        pass.draw(0..self.count, 0..1);
    }
}
