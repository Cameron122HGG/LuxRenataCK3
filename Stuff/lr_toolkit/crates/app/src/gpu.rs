use eframe::{egui, egui_wgpu::{self, wgpu}};
use std::{collections::HashMap, sync::{Arc, Mutex, atomic::{AtomicU64, Ordering}}};
use wgpu::util::DeviceExt;

/// Colour (RGBA) and border group of each county; 0 is water, the last is wasteland.
pub type Table = Arc<(u64, Vec<[u32; 2]>)>;

pub fn table(v: Vec<[u32; 2]>) -> Table {
    static N: AtomicU64 = AtomicU64::new(1);
    Arc::new((N.fetch_add(1, Ordering::Relaxed), v))
}

/// A piece of the picture that has changed: left, top, width, height and the points.
pub struct Patch(pub [u32; 4], pub Vec<u16>);
/// Patches wait here until the card takes them, so none is lost if a frame is drawn twice or not at all.
pub type Patches = Arc<Mutex<Vec<Patch>>>;

/// One picture for the map of counties, one for the map of provinces.
#[derive(Default)]
struct All(HashMap<u8, Gpu>);
pub const COUNTIES: u8 = 0;
pub const PROVINCES: u8 = 1;

struct Gpu {
    tex: wgpu::Texture,
    pipe: wgpu::RenderPipeline,
    bind: wgpu::BindGroup,
    view: wgpu::Buffer,
    land: wgpu::Buffer,
    shown: u64,
}

/// `slots`: how many numbers the table of colours holds, water and wasteland included.
pub fn upload(rs: &egui_wgpu::RenderState, which: u8, (w, h): (usize, usize), px: &[u16], slots: usize) -> Result<(), String> {
    let d = &rs.device;
    let most = d.limits().max_texture_dimension_2d as usize;
    if w > most || h > most {
        return Err(format!("The map is {} x {}, more than this graphics card takes ({most}).", w, h));
    }
    let shader = d.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("map"), source: wgpu::ShaderSource::Wgsl(include_str!("map.wgsl").into()) });
    let pipe = d.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("map"),
        layout: None,
        vertex: wgpu::VertexState { module: &shader, entry_point: Some("vs"), compilation_options: Default::default(), buffers: &[] },
        primitive: Default::default(),
        depth_stencil: None,
        multisample: Default::default(),
        fragment: Some(wgpu::FragmentState { module: &shader, entry_point: Some("fs"), compilation_options: Default::default(), targets: &[Some(rs.target_format.into())] }),
        multiview_mask: None,
        cache: None,
    });
    let bytes: Vec<u8> = px.iter().flat_map(|v| v.to_le_bytes()).collect();
    let tex = d.create_texture_with_data(
        &rs.queue,
        &wgpu::TextureDescriptor {
            label: Some("counties"),
            size: wgpu::Extent3d { width: w as u32, height: h as u32, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::R16Uint,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        },
        Default::default(),
        &bytes,
    );
    let buf = |label, size, usage| d.create_buffer(&wgpu::BufferDescriptor { label: Some(label), size, usage: usage | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
    let view = buf("view", 48, wgpu::BufferUsages::UNIFORM);
    let land = buf("land", slots as u64 * 8, wgpu::BufferUsages::STORAGE);
    let tv = tex.create_view(&Default::default());
    let e = |binding, resource| wgpu::BindGroupEntry { binding, resource };
    let bind = d.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("map"),
        layout: &pipe.get_bind_group_layout(0),
        entries: &[e(0, view.as_entire_binding()), e(1, wgpu::BindingResource::TextureView(&tv)), e(2, land.as_entire_binding())],
    });
    rs.renderer.write().callback_resources.entry::<All>().or_insert_with(All::default).0.insert(which, Gpu { tex, pipe, bind, view, land, shown: 0 });
    Ok(())
}

#[derive(Default)]
pub struct Paint {
    pub which: u8,
    pub patches: Patches,
    pub origin: egui::Vec2,
    pub span: egui::Vec2,
    pub size: [f32; 2],
    pub rect: Option<egui::Rect>,
    pub selected: u32,
    pub hover: u32,
    pub county_lines: bool,
    pub srgb: bool,
    pub table: Table,
}

impl egui_wgpu::CallbackTrait for Paint {
    fn prepare(&self, _: &wgpu::Device, q: &wgpu::Queue, s: &egui_wgpu::ScreenDescriptor, _: &mut wgpu::CommandEncoder, res: &mut egui_wgpu::CallbackResources) -> Vec<wgpu::CommandBuffer> {
        let Some(g) = res.get_mut::<All>().and_then(|a| a.0.get_mut(&self.which)) else { return vec![] };
        for Patch([x, y, w, h], v) in self.patches.lock().unwrap().drain(..) {
            let b: Vec<u8> = v.iter().flat_map(|v| v.to_le_bytes()).collect();
            let to = wgpu::TexelCopyTextureInfo { texture: &g.tex, mip_level: 0, origin: wgpu::Origin3d { x, y, z: 0 }, aspect: wgpu::TextureAspect::All };
            q.write_texture(to, &b, wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(w * 2), rows_per_image: Some(h) }, wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 });
        }
        let px = self.rect.map_or(egui::Vec2::ONE, |r| r.size()) * s.pixels_per_point;
        let f = [self.origin.x, self.origin.y, self.span.x, self.span.y, self.size[0], self.size[1], px.x, px.y];
        let flags = self.county_lines as u32 | (self.srgb as u32) << 1;
        let bytes: Vec<u8> = f.iter().flat_map(|x| x.to_le_bytes()).chain([self.selected, self.hover, flags, 0].iter().flat_map(|x| x.to_le_bytes())).collect();
        q.write_buffer(&g.view, 0, &bytes);
        if g.shown != self.table.0 {
            let b: Vec<u8> = self.table.1.iter().flatten().flat_map(|x| x.to_le_bytes()).collect();
            if b.len() as u64 == g.land.size() {
                q.write_buffer(&g.land, 0, &b);
                g.shown = self.table.0;
            }
        }
        vec![]
    }
    fn paint(&self, _: egui::PaintCallbackInfo, pass: &mut wgpu::RenderPass<'static>, res: &egui_wgpu::CallbackResources) {
        if let Some(g) = res.get::<All>().and_then(|a| a.0.get(&self.which)) {
            pass.set_pipeline(&g.pipe);
            pass.set_bind_group(0, &g.bind, &[]);
            pass.draw(0..3, 0..1);
        }
    }
}
