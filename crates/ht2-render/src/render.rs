//! wgpu renderer. Holds any number of objects (loaded scenes) that each have a model matrix.
//! Works against a window surface or an offscreen texture.

use crate::scene::{Look, Scene};
use bytemuck::{Pod, Zeroable};
use glam::Mat4;
use ht2_formats::b3d::Batch;
use wgpu::util::DeviceExt;

/// Convert original Direct3D row-vector uploads to the shader's column-vector
/// convention. Both APIs use 0..1 depth; the original view already changes axes.
pub fn original_view_projection(view:&[f32;16],projection:&[f32;16])->Mat4 {
    Mat4::from_cols_array(projection)*Mat4::from_cols_array(view)
}

const SHADER: &str = r#"
struct Object { mvp: mat4x4<f32>, model: mat4x4<f32> };
@group(0) @binding(0) var<uniform> obj: Object;
@group(1) @binding(0) var tex: texture_2d<f32>;
@group(1) @binding(1) var smp: sampler;
@group(1) @binding(2) var<uniform> tint: vec4<f32>;

struct Env {
    fog_color: vec3<f32>,
    fog_start: f32,
    sun_color: vec3<f32>,
    fog_end: f32,
    cam_pos: vec3<f32>,
    head_on: f32,
    head_pos: vec3<f32>,
    head_range: f32,
    head_dir: vec3<f32>,
    ambient: f32,
    sun_dir: vec3<f32>,
    unlit: f32,
    sky_uv: vec2<f32>,
    _pad2: vec2<f32>,
};
@group(2) @binding(0) var<uniform> env: Env;

struct VOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) world_pos: vec3<f32>,
    @location(2) world_normal: vec3<f32>,
};

@vertex fn vs(@location(0) p: vec3<f32>, @location(1) uv: vec2<f32>, @location(2) n: vec3<f32>) -> VOut {
    var o: VOut;
    o.pos = obj.mvp * vec4<f32>(p, 1.0);
    o.uv = uv;
    o.world_pos = (obj.model * vec4<f32>(p, 1.0)).xyz;
    o.world_normal = (obj.model * vec4<f32>(n, 0.0)).xyz;
    return o;
}

fn shade(base: vec3<f32>, world_pos: vec3<f32>, world_normal: vec3<f32>, soft_norm: bool) -> vec3<f32> {
    let nlen = length(world_normal);
    let n = select(vec3<f32>(0.0, 0.0, 1.0), world_normal / nlen, nlen > 0.001);
    let sdir = normalize(env.sun_dir);
    let raw_ndl = dot(n, sdir);
    let ndl = select(max(raw_ndl, 0.0), abs(raw_ndl) * 0.5 + 0.5, soft_norm);
    // Direct3D-style directional sun + hemisphere ambient lift so shadow side keeps texture detail.
    let hemi = 0.88 + 0.12 * n.z;
    let diff = env.ambient * hemi + (1.0 - env.ambient) * (0.20 + 0.80 * ndl);
    var light = env.sun_color * mix(diff, 1.0, env.unlit);
    if (env.head_on > 0.5) {
        let to_pt = world_pos - env.head_pos;
        let dist = length(to_pt);
        if (dist > 0.5 && dist < env.head_range) {
            let dir = to_pt / dist;
            let cos_a = dot(dir, normalize(env.head_dir));
            let cone = smoothstep(0.80, 0.96, cos_a);
            let atten = 1.0 - dist / env.head_range;
            let beam = cone * atten * atten * 1.45;
            light = light + vec3<f32>(1.0, 0.96, 0.82) * beam;
        }
    }
    let lit = min(base * light, vec3<f32>(1.0, 1.0, 1.0));
    let cam_dist = length(world_pos - env.cam_pos);
    let fog_span = max(env.fog_end - env.fog_start, 1.0);
    let fog_f = clamp((cam_dist - env.fog_start) / fog_span, 0.0, 1.0);
    return mix(lit, env.fog_color, fog_f);
}

@fragment fn fs(i: VOut) -> @location(0) vec4<f32> {
    let c = textureSample(tex, smp, i.uv) * tint;
    if (c.a < 0.5) { discard; }
    return vec4<f32>(shade(c.rgb, i.world_pos, i.world_normal, false), 1.0);
}

@fragment fn fs_blend(i: VOut) -> @location(0) vec4<f32> {
    let c = textureSample(tex, smp, i.uv) * tint;
    if (c.a < 0.01) { discard; }
    return vec4<f32>(shade(c.rgb, i.world_pos, i.world_normal, true), c.a);
}

@fragment fn fs_sky(i: VOut) -> @location(0) vec4<f32> {
    let dir = normalize(i.world_pos - env.cam_pos);
    // Planar perspective cloud ceiling projection extending cleanly down to the horizon with zero cyan band.
    let p_uv = dir.xy / (max(dir.z, 0.015) + 0.26) * 0.44 + env.sky_uv;
    let c = textureSample(tex, smp, p_uv) * tint;
    let horizon = smoothstep(-0.02, 0.14, dir.z);
    let sky_lit = c.rgb * mix(env.sun_color, vec3<f32>(1.0, 1.0, 1.0), 0.15);
    let col = mix(env.fog_color, sky_lit, horizon);
    return vec4<f32>(col, 1.0);
}
"#;

/// 2D textured UI sprite / mirror layer in clip space.
const SPRITE_SHADER: &str = r#"
@group(0) @binding(0) var tex: texture_2d<f32>;
@group(0) @binding(1) var smp: sampler;
struct VOut { @builtin(position) pos: vec4<f32>, @location(0) uv: vec2<f32> };
@vertex fn vs(@location(0) p: vec2<f32>, @location(1) uv: vec2<f32>) -> VOut {
    var o: VOut;
    o.pos = vec4<f32>(p, 0.0, 1.0);
    o.uv = uv;
    return o;
}
@fragment fn fs(i: VOut) -> @location(0) vec4<f32> {
    let c = textureSample(tex, smp, i.uv);
    if (c.a < 0.01) { discard; }
    return c;
}
"#;

/// The 2D layer: coloured triangles already in clip space.
const HUD_SHADER: &str = r#"
struct VOut { @builtin(position) pos: vec4<f32>, @location(0) color: vec4<f32> };
@vertex fn vs(@location(0) p: vec2<f32>, @location(1) c: vec4<f32>) -> VOut {
    var o: VOut;
    o.pos = vec4<f32>(p, 0.0, 1.0);
    o.color = c;
    return o;
}
@fragment fn fs(i: VOut) -> @location(0) vec4<f32> { return i.color; }
"#;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct HudVertex {
    pos: [f32; 2],
    color: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct SpriteVertex {
    pos: [f32; 2],
    uv: [f32; 2],
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct SpriteId(usize);

/// A 2D textured rectangle drawn in window pixels (origin top-left).
#[derive(Clone, Copy, Debug)]
pub struct UiSprite {
    pub sprite: SpriteId,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub flip_x: bool,
}

struct SpriteEntry {
    bind: wgpu::BindGroup,
    render_target: Option<(wgpu::TextureView, (u32, u32))>,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct GpuVertex {
    pos: [f32; 3],
    uv: [f32; 2],
    normal: [f32; 3],
}

struct DrawBatch {
    /// Textures with partial transparency are drawn in a second, blended pass.
    blend: bool,
    vbuf: wgpu::Buffer,
    count: u32,
    bind: wgpu::BindGroup,
}

struct Object {
    batches: Vec<DrawBatch>,
    mvp: wgpu::Buffer,
    bind: wgpu::BindGroup,
    model: Mat4,
    visible: bool,
    cockpit: bool,
    sky: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ObjectId(usize);

/// The textures of a scene uploaded once, for objects made later with [`Renderer::add_parts`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct TexturesId(usize);

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct ObjectUniform {
    mvp: [f32; 16],
    model: [f32; 16],
}

/// Atmospheric fog, time-of-day directional sun + ambient light and vehicle headlight beam parameters.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable, Debug)]
pub struct EnvParams {
    pub fog_color: [f32; 3],
    pub fog_start: f32,
    pub sun_color: [f32; 3],
    pub fog_end: f32,
    pub cam_pos: [f32; 3],
    pub head_on: f32,
    pub head_pos: [f32; 3],
    pub head_range: f32,
    pub head_dir: [f32; 3],
    pub ambient: f32,
    pub sun_dir: [f32; 3],
    pub unlit: f32,
    pub sky_uv: [f32; 2],
    pub _pad2: [f32; 2],
}

impl Default for EnvParams {
    fn default() -> Self {
        Self {
            fog_color: [0.45, 0.6, 0.8],
            fog_start: 1.0e6,
            sun_color: [1.0, 1.0, 1.0],
            fog_end: 2.0e6,
            cam_pos: [0.0; 3],
            head_on: 0.0,
            head_pos: [0.0; 3],
            head_range: 95.0,
            head_dir: [1.0, 0.0, 0.0],
            ambient: 1.0,
            sun_dir: [0.4, 0.5, 0.77],
            unlit: 1.0,
            sky_uv: [0.0, 0.0],
            _pad2: [0.0, 0.0],
        }
    }
}

pub struct Renderer {
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    format: wgpu::TextureFormat,
    pipeline: wgpu::RenderPipeline,
    pipeline_blend: wgpu::RenderPipeline,
    pipeline_sky: wgpu::RenderPipeline,
    obj_layout: wgpu::BindGroupLayout,
    mat_layout: wgpu::BindGroupLayout,
    env_buf: wgpu::Buffer,
    env_bind: wgpu::BindGroup,
    env: EnvParams,
    sampler: wgpu::Sampler,
    white: wgpu::TextureView,
    objects: Vec<Object>,
    texture_sets: Vec<Vec<wgpu::TextureView>>,
    depth: Option<(wgpu::TextureView, (u32, u32))>,
    hud_pipeline: wgpu::RenderPipeline,
    hud: Vec<crate::hud::Rect>,
    sprite_layout: wgpu::BindGroupLayout,
    sprite_pipeline: wgpu::RenderPipeline,
    sprite_bank: Vec<SpriteEntry>,
    sprites: Vec<UiSprite>,
    movie: crate::movie::Layer,
    sky_color: [f64; 3],
}

fn uniform_entry(binding: u32, visibility: wgpu::ShaderStages) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility,
        ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None },
        count: None,
    }
}

impl Renderer {
    pub fn new(device: wgpu::Device, queue: wgpu::Queue, format: wgpu::TextureFormat) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("shader"),
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });
        let obj_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: None,
            entries: &[uniform_entry(0, wgpu::ShaderStages::VERTEX)],
        });
        let mat_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: None,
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
                uniform_entry(2, wgpu::ShaderStages::FRAGMENT),
            ],
        });
        let env_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("env_layout"),
            entries: &[uniform_entry(0, wgpu::ShaderStages::FRAGMENT)],
        });
        let env = EnvParams::default();
        let env_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("env"),
            contents: bytemuck::bytes_of(&env),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });
        let env_bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("env_bind"),
            layout: &env_layout,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: env_buf.as_entire_binding() }],
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: None,
            bind_group_layouts: &[&obj_layout, &mat_layout, &env_layout],
            push_constant_ranges: &[],
        });
        let make_pipeline = |entry: &str, blend: Option<wgpu::BlendState>, depth_write: bool, depth_cmp: wgpu::CompareFunction| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(entry),
                layout: Some(&layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("vs"),
                    compilation_options: Default::default(),
                    buffers: &[wgpu::VertexBufferLayout {
                        array_stride: std::mem::size_of::<GpuVertex>() as u64,
                        step_mode: wgpu::VertexStepMode::Vertex,
                        attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x2, 2 => Float32x3],
                    }],
                },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some(entry),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState { format, blend, write_mask: wgpu::ColorWrites::ALL })],
                }),
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: wgpu::TextureFormat::Depth32Float,
                    depth_write_enabled: depth_write,
                    depth_compare: depth_cmp,
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: Default::default(),
                multiview: None,
                cache: None,
            })
        };
        let pipeline = make_pipeline("fs", None, true, wgpu::CompareFunction::Less);
        let pipeline_blend = make_pipeline("fs_blend", Some(wgpu::BlendState::ALPHA_BLENDING), false, wgpu::CompareFunction::Less);
        let pipeline_sky = make_pipeline("fs_sky", None, false, wgpu::CompareFunction::Always);
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let white = upload(&device, &queue, 1, 1, &[255; 4]);
        let hud_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("hud"), source: wgpu::ShaderSource::Wgsl(HUD_SHADER.into()) });
        let hud_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: None, bind_group_layouts: &[], push_constant_ranges: &[] });
        let hud_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("hud"),
            layout: Some(&hud_layout),
            vertex: wgpu::VertexState {
                module: &hud_shader,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<HudVertex>() as u64,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![0 => Float32x2, 1 => Float32x4],
                }],
            },
            fragment: Some(wgpu::FragmentState {
                module: &hud_shader,
                entry_point: Some("fs"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState { format, blend: Some(wgpu::BlendState::ALPHA_BLENDING), write_mask: wgpu::ColorWrites::ALL })],
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: Default::default(),
            multiview: None,
            cache: None,
        });
        let sprite_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("sprite"),
            source: wgpu::ShaderSource::Wgsl(SPRITE_SHADER.into()),
        });
        let sprite_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("sprite_layout"),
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
            ],
        });
        let sprite_pl_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: None,
            bind_group_layouts: &[&sprite_layout],
            push_constant_ranges: &[],
        });
        let sprite_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("sprite"),
            layout: Some(&sprite_pl_layout),
            vertex: wgpu::VertexState {
                module: &sprite_shader,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<SpriteVertex>() as u64,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![0 => Float32x2, 1 => Float32x2],
                }],
            },
            fragment: Some(wgpu::FragmentState {
                module: &sprite_shader,
                entry_point: Some("fs"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: Default::default(),
            multiview: None,
            cache: None,
        });
        let movie = crate::movie::Layer::new(&device, format);
        Self { device, queue, format, pipeline, pipeline_blend, pipeline_sky, obj_layout, mat_layout, env_buf, env_bind, env, sampler, white, objects: Vec::new(), texture_sets: Vec::new(), depth: None, hud_pipeline, hud: Vec::new(), sprite_layout, sprite_pipeline, sprite_bank: Vec::new(), sprites: Vec::new(), movie, sky_color: [0.45, 0.6, 0.8] }
    }

    /// Upload a scene's geometry and textures and return a handle to place it with [`set_model`](Self::set_model).
    pub fn add(&mut self, scene: &Scene) -> ObjectId {
        self.add_many(scene, &[&scene.batches])[0]
    }

    /// Upload the textures of `scene` once and make one object per geometry part, all drawn
    /// with that scene's materials (e.g. a vehicle body and its wheels).
    pub fn add_many(&mut self, scene: &Scene, parts: &[&[Batch]]) -> Vec<ObjectId> {
        let tex_views: Vec<_> = scene.textures.iter().map(|t| upload(&self.device, &self.queue, t.width, t.height, &t.rgba)).collect();
        parts.iter().map(|part| self.build_object(scene, &tex_views, part)).collect()
    }

    /// Upload the textures of `scene` for [`add_parts`](Self::add_parts).
    pub fn upload_textures(&mut self, scene: &Scene) -> TexturesId {
        let views = scene.textures.iter().map(|t| upload(&self.device, &self.queue, t.width, t.height, &t.rgba)).collect();
        self.texture_sets.push(views);
        TexturesId(self.texture_sets.len() - 1)
    }

    /// Like [`add_many`](Self::add_many) with textures uploaded before (`scene` gives the
    /// materials).
    pub fn add_parts(&mut self, textures: TexturesId, scene: &Scene, parts: &[&[Batch]]) -> Vec<ObjectId> {
        let views = std::mem::take(&mut self.texture_sets[textures.0]);
        let ids = parts.iter().map(|part| self.build_object(scene, &views, part)).collect();
        self.texture_sets[textures.0] = views;
        ids
    }

    /// Draw the object or not.
    pub fn set_visible(&mut self, id: ObjectId, visible: bool) {
        self.objects[id.0].visible = visible;
    }

    fn build_object(&mut self, scene: &Scene, tex_views: &[wgpu::TextureView], part: &[Batch]) -> ObjectId {
        let batches = part
            .iter()
            .filter(|b| !b.verts.is_empty())
            .map(|b| {
                let verts: Vec<GpuVertex> = b.verts.iter().map(|v| GpuVertex { pos: v.pos, uv: v.uv, normal: v.normal }).collect();
                let mut blend = false;
                let (view, tint) = match scene.looks.get(b.material as usize) {
                    Some(Look::Texture(i)) => {
                        blend = scene.textures[*i].is_translucent();
                        (&tex_views[*i], [1.0; 4])
                    }
                    Some(Look::Flat(c)) => (&self.white, [c[0], c[1], c[2], 1.0]),
                    None => (&self.white, [1.0, 0.0, 1.0, 1.0]),
                };
                let tint_buf = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: None,
                    contents: bytemuck::cast_slice(&tint),
                    usage: wgpu::BufferUsages::UNIFORM,
                });
                let bind = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: None,
                    layout: &self.mat_layout,
                    entries: &[
                        wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(view) },
                        wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&self.sampler) },
                        wgpu::BindGroupEntry { binding: 2, resource: tint_buf.as_entire_binding() },
                    ],
                });
                DrawBatch {
                    blend,
                    vbuf: self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                        label: None,
                        contents: bytemuck::cast_slice(&verts),
                        usage: wgpu::BufferUsages::VERTEX,
                    }),
                    count: verts.len() as u32,
                    bind,
                }
            })
            .collect();
        let mvp = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("mvp"),
            size: std::mem::size_of::<ObjectUniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bind = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &self.obj_layout,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: mvp.as_entire_binding() }],
        });
        self.objects.push(Object { batches, mvp, bind, model: Mat4::IDENTITY, visible: true, cockpit: false, sky: false });
        ObjectId(self.objects.len() - 1)
    }

    /// Create a soft oval blob shadow quad in the XY plane (2x2 unit square, scaled by model matrix).
    pub fn add_shadow_quad(&mut self) -> ObjectId {
        let mut rgba = vec![0u8; 32 * 32 * 4];
        for y in 0..32 {
            for x in 0..32 {
                let u = (x as f32 + 0.5) / 16.0 - 1.0;
                let v = (y as f32 + 0.5) / 16.0 - 1.0;
                let r = (u * u + v * v).sqrt();
                let a = ((1.0 - r).clamp(0.0, 1.0).powf(1.5) * 165.0) as u8;
                let i = (y * 32 + x) * 4;
                rgba[i..i + 4].copy_from_slice(&[0, 0, 0, a]);
            }
        }
        let view = upload(&self.device, &self.queue, 32, 32, &rgba);
        let tint_buf = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: None,
            contents: bytemuck::cast_slice(&[1.0f32; 4]),
            usage: wgpu::BufferUsages::UNIFORM,
        });
        let bind = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &self.mat_layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&view) },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&self.sampler) },
                wgpu::BindGroupEntry { binding: 2, resource: tint_buf.as_entire_binding() },
            ],
        });
        let n = [0.0, 0.0, 1.0];
        let verts = [
            GpuVertex { pos: [-1.0, -1.0, 0.0], uv: [0.0, 0.0], normal: n },
            GpuVertex { pos: [1.0, -1.0, 0.0], uv: [1.0, 0.0], normal: n },
            GpuVertex { pos: [1.0, 1.0, 0.0], uv: [1.0, 1.0], normal: n },
            GpuVertex { pos: [-1.0, -1.0, 0.0], uv: [0.0, 0.0], normal: n },
            GpuVertex { pos: [1.0, 1.0, 0.0], uv: [1.0, 1.0], normal: n },
            GpuVertex { pos: [-1.0, 1.0, 0.0], uv: [0.0, 1.0], normal: n },
        ];
        let batch = DrawBatch {
            blend: true,
            vbuf: self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("shadow"),
                contents: bytemuck::cast_slice(&verts),
                usage: wgpu::BufferUsages::VERTEX,
            }),
            count: 6,
            bind,
        };
        let mvp = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("mvp"),
            size: std::mem::size_of::<ObjectUniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let obj_bind = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &self.obj_layout,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: mvp.as_entire_binding() }],
        });
        self.objects.push(Object { batches: vec![batch], mvp, bind: obj_bind, model: Mat4::IDENTITY, visible: true, cockpit: false, sky: false });
        ObjectId(self.objects.len() - 1)
    }

    /// Create a soft radial glow quad (for vehicle headlights and red brake lights).
    pub fn add_glow_quad(&mut self, rgb: [u8; 3]) -> ObjectId {
        let mut rgba = vec![0u8; 32 * 32 * 4];
        for y in 0..32 {
            for x in 0..32 {
                let u = (x as f32 + 0.5) / 16.0 - 1.0;
                let v = (y as f32 + 0.5) / 16.0 - 1.0;
                let r = (u * u + v * v).sqrt();
                let f = (1.0 - r).clamp(0.0, 1.0);
                let core = f.powf(2.2);
                let a = (f.powf(1.4) * 235.0) as u8;
                let r_c = (rgb[0] as f32 + (255.0 - rgb[0] as f32) * core * 0.65).min(255.0) as u8;
                let g_c = (rgb[1] as f32 + (255.0 - rgb[1] as f32) * core * 0.65).min(255.0) as u8;
                let b_c = (rgb[2] as f32 + (255.0 - rgb[2] as f32) * core * 0.65).min(255.0) as u8;
                let i = (y * 32 + x) * 4;
                rgba[i..i + 4].copy_from_slice(&[r_c, g_c, b_c, a]);
            }
        }
        let view = upload(&self.device, &self.queue, 32, 32, &rgba);
        let tint_buf = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: None,
            contents: bytemuck::cast_slice(&[2.5f32, 2.5, 2.5, 1.0]),
            usage: wgpu::BufferUsages::UNIFORM,
        });
        let bind = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("glow_mat"),
            layout: &self.mat_layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&view) },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&self.sampler) },
                wgpu::BindGroupEntry { binding: 2, resource: tint_buf.as_entire_binding() },
            ],
        });
        let n = [0.0, 0.0, 1.0];
        let verts = [
            GpuVertex { pos: [-1.0, -1.0, 0.0], uv: [0.0, 0.0], normal: n },
            GpuVertex { pos: [1.0, -1.0, 0.0], uv: [1.0, 0.0], normal: n },
            GpuVertex { pos: [1.0, 1.0, 0.0], uv: [1.0, 1.0], normal: n },
            GpuVertex { pos: [-1.0, -1.0, 0.0], uv: [0.0, 0.0], normal: n },
            GpuVertex { pos: [1.0, 1.0, 0.0], uv: [1.0, 1.0], normal: n },
            GpuVertex { pos: [-1.0, 1.0, 0.0], uv: [0.0, 1.0], normal: n },
        ];
        let batch = DrawBatch {
            blend: true,
            vbuf: self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("glow"),
                contents: bytemuck::cast_slice(&verts),
                usage: wgpu::BufferUsages::VERTEX,
            }),
            count: 6,
            bind,
        };
        let mvp = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("glow_mvp"),
            size: std::mem::size_of::<ObjectUniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let obj_bind = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &self.obj_layout,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: mvp.as_entire_binding() }],
        });
        self.objects.push(Object { batches: vec![batch], mvp, bind: obj_bind, model: Mat4::IDENTITY, visible: false, cockpit: false, sky: false });
        ObjectId(self.objects.len() - 1)
    }

    /// Mark an object as sky dome geometry (drawn first, no depth write, no fog/normal shading).
    pub fn set_sky(&mut self, id: ObjectId, sky: bool) {
        self.objects[id.0].sky = sky;
    }

    /// Build a smooth 3D sky dome hemisphere textured with an original cloud texture (e.g. `txr\sky2.txr`).
    pub fn add_sky_dome(&mut self, width: u32, height: u32, rgba: &[u8]) -> ObjectId {
        let view = upload(&self.device, &self.queue, width, height, rgba);
        let tint_buf = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: None,
            contents: bytemuck::cast_slice(&[1.0f32; 4]),
            usage: wgpu::BufferUsages::UNIFORM,
        });
        let bind = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("sky_dome_mat"),
            layout: &self.mat_layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&view) },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&self.sampler) },
                wgpu::BindGroupEntry { binding: 2, resource: tint_buf.as_entire_binding() },
            ],
        });
        let segs_az = 32usize;
        let segs_el = 12usize;
        let radius = 140.0f32;
        let pt = |ia: usize, ie: usize| -> GpuVertex {
            let az = (ia as f32 / segs_az as f32) * std::f32::consts::TAU;
            let el = -0.15 + (ie as f32 / segs_el as f32) * (std::f32::consts::FRAC_PI_2 + 0.14);
            let ce = el.cos();
            let pos = [radius * ce * az.cos(), radius * ce * az.sin(), radius * el.sin()];
            let u = (ia as f32 / segs_az as f32) * 3.0;
            let v = 1.0 - (ie as f32 / segs_el as f32);
            let uv = [u, v];
            GpuVertex { pos, uv, normal: [0.0, 0.0, 1.0] }
        };
        let mut verts = Vec::with_capacity(segs_az * segs_el * 6);
        for ie in 0..segs_el {
            for ia in 0..segs_az {
                let (v00, v10, v11, v01) = (pt(ia, ie), pt(ia + 1, ie), pt(ia + 1, ie + 1), pt(ia, ie + 1));
                verts.extend_from_slice(&[v00, v10, v11, v00, v11, v01]);
            }
        }
        let batch = DrawBatch {
            blend: false,
            vbuf: self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("sky_dome"),
                contents: bytemuck::cast_slice(&verts),
                usage: wgpu::BufferUsages::VERTEX,
            }),
            count: verts.len() as u32,
            bind,
        };
        let mvp = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("sky_mvp"),
            size: std::mem::size_of::<ObjectUniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let obj_bind = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &self.obj_layout,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: mvp.as_entire_binding() }],
        });
        self.objects.push(Object { batches: vec![batch], mvp, bind: obj_bind, model: Mat4::IDENTITY, visible: true, cockpit: false, sky: true });
        ObjectId(self.objects.len() - 1)
    }

    /// Upload an RGBA8 2D UI sprite texture (e.g. decoded `.msk` from `COMMON/esc16.RES`).
    pub fn upload_sprite(&mut self, width: u32, height: u32, rgba: &[u8]) -> SpriteId {
        let view = upload(&self.device, &self.queue, width, height, rgba);
        let bind = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("sprite_bind"),
            layout: &self.sprite_layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&view) },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&self.sampler) },
            ],
        });
        self.sprite_bank.push(SpriteEntry { bind, render_target: None });
        SpriteId(self.sprite_bank.len() - 1)
    }

    /// Allocate an offscreen texture that can be rendered into by [`render_mirror`] and drawn as a [`UiSprite`].
    pub fn create_mirror_target(&mut self, size: (u32, u32)) -> SpriteId {
        let tex = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("mirror_rt"),
            size: wgpu::Extent3d { width: size.0, height: size.1, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: self.format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let view = tex.create_view(&Default::default());
        let bind = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("mirror_bind"),
            layout: &self.sprite_layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&view) },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&self.sampler) },
            ],
        });
        self.sprite_bank.push(SpriteEntry { bind, render_target: Some((view, size)) });
        SpriteId(self.sprite_bank.len() - 1)
    }

    /// Render the 3D world (without cockpit or HUD) into a mirror render target.
    pub fn render_mirror(&mut self, mirror: SpriteId, view_proj: Mat4) {
        let Some((target_view, size)) = self.sprite_bank.get(mirror.0).and_then(|e| e.render_target.as_ref()).map(|(v, s)| (v.clone(), *s)) else { return };
        self.queue.write_buffer(&self.env_buf, 0, bytemuck::bytes_of(&self.env));
        for o in &self.objects {
            let mvp = view_proj * o.model;
            let u = ObjectUniform { mvp: mvp.to_cols_array(), model: o.model.to_cols_array() };
            self.queue.write_buffer(&o.mvp, 0, bytemuck::bytes_of(&u));
        }
        let depth_tex = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("mirror_depth"),
            size: wgpu::Extent3d { width: size.0, height: size.1, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Depth32Float,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        let depth_view = depth_tex.create_view(&Default::default());
        let mut enc = self.device.create_command_encoder(&Default::default());
        {
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("mirror"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &target_view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color { r: self.sky_color[0], g: self.sky_color[1], b: self.sky_color[2], a: 1.0 }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &depth_view,
                    depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Store }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            pass.set_pipeline(&self.pipeline_sky);
            pass.set_bind_group(2, &self.env_bind, &[]);
            for o in self.objects.iter().filter(|o| o.visible && o.sky) {
                pass.set_bind_group(0, &o.bind, &[]);
                for b in &o.batches {
                    pass.set_bind_group(1, &b.bind, &[]);
                    pass.set_vertex_buffer(0, b.vbuf.slice(..));
                    pass.draw(0..b.count, 0..1);
                }
            }
            for blended in [false, true] {
                pass.set_pipeline(if blended { &self.pipeline_blend } else { &self.pipeline });
                pass.set_bind_group(2, &self.env_bind, &[]);
                for o in self.objects.iter().filter(|o| o.visible && !o.sky && !o.cockpit) {
                    pass.set_bind_group(0, &o.bind, &[]);
                    for b in o.batches.iter().filter(|b| b.blend == blended) {
                        pass.set_bind_group(1, &b.bind, &[]);
                        pass.set_vertex_buffer(0, b.vbuf.slice(..));
                        pass.draw(0..b.count, 0..1);
                    }
                }
            }
        }
        self.queue.submit([enc.finish()]);
    }

    /// Set the 2D textured UI sprites (mirrors, pager, big digits) drawn over the scene.
    pub fn set_sprites(&mut self, sprites: Vec<UiSprite>) {
        self.sprites = sprites;
    }

    /// What the 2D layer shows over the scene from the next frame on (window pixels).
    pub fn set_hud(&mut self, rects: Vec<crate::hud::Rect>) {
        self.hud = rects;
    }

    pub fn set_model(&mut self, id: ObjectId, model: Mat4) {
        self.objects[id.0].model = model;
    }

    /// Draw cabin geometry after the world with its own depth buffer contents.
    pub fn set_cockpit(&mut self, id: ObjectId, cockpit: bool) {
        self.objects[id.0].cockpit = cockpit;
    }

    fn depth_view(&mut self, size: (u32, u32)) {
        if self.depth.as_ref().is_none_or(|(_, s)| *s != size) {
            let t = self.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("depth"),
                size: wgpu::Extent3d { width: size.0, height: size.1, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Depth32Float,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                view_formats: &[],
            });
            self.depth = Some((t.create_view(&Default::default()), size));
        }
    }

    /// Draw every object with the combined `proj * view` matrix.
    pub fn draw(&mut self, target: &wgpu::TextureView, size: (u32, u32), view_proj: Mat4) {
        self.draw_region(target,size,view_proj,None);
    }

    /// Draw the scene with an explicitly prepared viewport. HUD and movie layers
    /// retain their full-surface coordinates. Invalid regions are reported before
    /// issuing GPU commands instead of silently changing the original viewport.
    pub fn draw_viewport(&mut self,target:&wgpu::TextureView,size:(u32,u32),view_proj:Mat4,
        viewport:[u32;4])->Result<(),String> {
        let [x,y,w,h]=viewport;
        if w==0 || h==0 || x.checked_add(w).is_none_or(|end|end>size.0)
            || y.checked_add(h).is_none_or(|end|end>size.1) {
            return Err("scene viewport is outside the render target".into());
        }
        self.draw_region(target,size,view_proj,Some(viewport));Ok(())
    }

    /// Consume the original backend's view/projection commands and viewport.
    pub fn draw_original_view(&mut self,target:&wgpu::TextureView,size:(u32,u32),
        view:&[f32;16],projection:&[f32;16],viewport:[u32;4])->Result<(),String> {
        self.draw_viewport(target,size,original_view_projection(view,projection),viewport)
    }

    /// Update atmospheric fog, sun lighting and vehicle headlight beam parameters.
    pub fn set_environment(&mut self, env: EnvParams) {
        self.env = env;
        self.sky_color = [env.fog_color[0] as f64, env.fog_color[1] as f64, env.fog_color[2] as f64];
    }

    fn draw_region(&mut self, target: &wgpu::TextureView, size: (u32, u32), view_proj: Mat4, viewport:Option<[u32;4]>) {
        let mut movie_encoder = self.device.create_command_encoder(&Default::default());
        if self.movie.draw(&mut movie_encoder, target, size) {
            self.queue.submit([movie_encoder.finish()]);
            return;
        }
        self.queue.write_buffer(&self.env_buf, 0, bytemuck::bytes_of(&self.env));
        for o in &self.objects {
            let mvp = view_proj * o.model;
            let u = ObjectUniform { mvp: mvp.to_cols_array(), model: o.model.to_cols_array() };
            self.queue.write_buffer(&o.mvp, 0, bytemuck::bytes_of(&u));
        }
        self.depth_view(size);
        let depth = &self.depth.as_ref().unwrap().0;
        let mut enc = self.device.create_command_encoder(&Default::default());
        for cockpit in [false, true] {
            if cockpit && !self.objects.iter().any(|o| o.visible && o.cockpit) { continue; }
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some(if cockpit { "cockpit" } else { "world" }),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: target,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: if cockpit { wgpu::LoadOp::Load } else { wgpu::LoadOp::Clear(wgpu::Color { r: self.sky_color[0], g: self.sky_color[1], b: self.sky_color[2], a: 1.0 }) },
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: depth,
                    depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Store }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            if !cockpit {
                if let Some([x,y,w,h])=viewport {pass.set_viewport(x as f32,y as f32,w as f32,h as f32,0.,1.);}
                pass.set_pipeline(&self.pipeline_sky);
                pass.set_bind_group(2, &self.env_bind, &[]);
                for o in self.objects.iter().filter(|o| o.visible && o.sky) {
                    pass.set_bind_group(0, &o.bind, &[]);
                    for b in &o.batches {
                        pass.set_bind_group(1, &b.bind, &[]);
                        pass.set_vertex_buffer(0, b.vbuf.slice(..));
                        pass.draw(0..b.count, 0..1);
                    }
                }
            }
            for blended in [false, true] {
                pass.set_pipeline(if blended { &self.pipeline_blend } else { &self.pipeline });
                pass.set_bind_group(2, &self.env_bind, &[]);
                for o in self.objects.iter().filter(|o| o.visible && !o.sky && o.cockpit == cockpit) {
                    pass.set_bind_group(0, &o.bind, &[]);
                    for b in o.batches.iter().filter(|b| b.blend == blended) {
                        pass.set_bind_group(1, &b.bind, &[]);
                        pass.set_vertex_buffer(0, b.vbuf.slice(..));
                        pass.draw(0..b.count, 0..1);
                    }
                }
            }
        }
        if !self.hud.is_empty() {
            let (w, h) = (size.0 as f32, size.1 as f32);
            let clip = |x: f32, y: f32| [x / w * 2.0 - 1.0, 1.0 - y / h * 2.0];
            let mut verts = Vec::with_capacity(self.hud.len() * 6);
            for r in &self.hud {
                let (a, b, c, d) = (clip(r.x, r.y), clip(r.x + r.w, r.y), clip(r.x + r.w, r.y + r.h), clip(r.x, r.y + r.h));
                for p in [a, b, c, a, c, d] {
                    verts.push(HudVertex { pos: p, color: r.color });
                }
            }
            let vbuf = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some("hud"), contents: bytemuck::cast_slice(&verts), usage: wgpu::BufferUsages::VERTEX });
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("hud"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: target, resolve_target: None, ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store } })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            pass.set_pipeline(&self.hud_pipeline);
            pass.set_vertex_buffer(0, vbuf.slice(..));
            pass.draw(0..verts.len() as u32, 0..1);
        }
        if !self.sprites.is_empty() {
            let (w, h) = (size.0 as f32, size.1 as f32);
            let clip = |x: f32, y: f32| [x / w * 2.0 - 1.0, 1.0 - y / h * 2.0];
            let mut verts = Vec::with_capacity(self.sprites.len() * 6);
            for s in &self.sprites {
                let (u0, u1) = if s.flip_x { (1.0, 0.0) } else { (0.0, 1.0) };
                let (a, b, c, d) = (
                    SpriteVertex { pos: clip(s.x, s.y), uv: [u0, 0.0] },
                    SpriteVertex { pos: clip(s.x + s.w, s.y), uv: [u1, 0.0] },
                    SpriteVertex { pos: clip(s.x + s.w, s.y + s.h), uv: [u1, 1.0] },
                    SpriteVertex { pos: clip(s.x, s.y + s.h), uv: [u0, 1.0] },
                );
                verts.extend_from_slice(&[a, b, c, a, c, d]);
            }
            let vbuf = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("sprites"),
                contents: bytemuck::cast_slice(&verts),
                usage: wgpu::BufferUsages::VERTEX,
            });
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("sprites"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: target,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            pass.set_pipeline(&self.sprite_pipeline);
            pass.set_vertex_buffer(0, vbuf.slice(..));
            for (idx, s) in self.sprites.iter().enumerate() {
                if let Some(entry) = self.sprite_bank.get(s.sprite.0) {
                    pass.set_bind_group(0, &entry.bind, &[]);
                    let start = (idx * 6) as u32;
                    pass.draw(start..start + 6, 0..1);
                }
            }
        }
        self.queue.submit([enc.finish()]);
    }

    /// Render offscreen and return tightly packed RGBA8.
    pub fn set_movie_frame(&mut self, size: (u32, u32), rgba: &[u8]) -> Result<(), String> {
        self.movie.set_frame(&self.device, &self.queue, size, rgba)
    }
    pub fn clear_movie(&mut self) { self.movie.clear(); }

    /// Set the sky clear color (linear RGB in `0.0..=1.0`, e.g. sampled from `WEATHER.INI`).
    pub fn set_sky_color(&mut self, rgb: [f32; 3]) {
        self.sky_color = [rgb[0] as f64, rgb[1] as f64, rgb[2] as f64];
    }

    /// Render offscreen and return tightly packed RGBA8.
    pub fn screenshot(&mut self, size: (u32, u32), view_proj: Mat4) -> Vec<u8> {
        let tex = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("shot"),
            size: wgpu::Extent3d { width: size.0, height: size.1, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        self.draw(&tex.create_view(&Default::default()), size, view_proj);

        let row = (size.0 * 4).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let buf = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: (row * size.1) as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut enc = self.device.create_command_encoder(&Default::default());
        enc.copy_texture_to_buffer(
            tex.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buf,
                layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: Some(size.1) },
            },
            wgpu::Extent3d { width: size.0, height: size.1, depth_or_array_layers: 1 },
        );
        self.queue.submit([enc.finish()]);
        buf.slice(..).map_async(wgpu::MapMode::Read, |r| r.expect("map screenshot buffer"));
        self.device.poll(wgpu::Maintain::Wait);
        let mapped = buf.slice(..).get_mapped_range();
        mapped.chunks(row as usize).flat_map(|r| &r[..(size.0 * 4) as usize]).copied().collect()
    }
}

fn upload(device: &wgpu::Device, queue: &wgpu::Queue, w: u32, h: u32, rgba: &[u8]) -> wgpu::TextureView {
    device
        .create_texture_with_data(
            queue,
            &wgpu::TextureDescriptor {
                label: None,
                size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            },
            wgpu::util::TextureDataOrder::LayerMajor,
            rgba,
        )
        .create_view(&Default::default())
}

#[cfg(test)]
mod original_camera_tests {
    use super::*;
    #[test]
    fn uploaded_matrices_preserve_original_clip_coordinates() {
        let parse=|s:&str|-> [f32;16] {
            s.split(',').map(|v|f32::from_bits(v.parse().unwrap())).collect::<Vec<_>>().try_into().unwrap()
        };
        for (view,projection) in include_str!("../../../tools/emu/golden_scene_device_view.tsv").lines()
            .zip(include_str!("../../../tools/emu/golden_scene_projection.tsv").lines()) {
            let v=parse(view.split('\t').nth(1).unwrap());
            let p=parse(projection.split('\t').nth(6).unwrap());
            let combined=original_view_projection(&v,&p);
            for point in [[0.,0.,0.,1.],[1.,2.,3.,1.],[-30.,70.,12.,1.],[0.,1.,0.,0.]] {
                let row_mul=|x:[f32;4],m:&[f32;16]|-> [f64;4] {
                    std::array::from_fn(|col|(0..4).map(|row|x[row] as f64*m[row*4+col] as f64).sum())
                };
                let camera=row_mul(point,&v);
                let expected:[f64;4]=std::array::from_fn(|col|(0..4).map(|row|camera[row]*p[row*4+col] as f64).sum());
                let actual=(combined*glam::Vec4::from_array(point)).to_array();
                for i in 0..4 {
                    let scale=(0..4).flat_map(|r|(0..4).map(move |k| (point[r] as f64*v[r*4+k] as f64*p[k*4+i] as f64).abs())).sum::<f64>().max(1.);
                    assert!((actual[i] as f64-expected[i]).abs()<=scale*2e-6);
                }
            }
        }
    }
}
