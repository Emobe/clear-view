//! The GPU side of redrawn text (ADR 0062): the glyph masks in one atlas, and a texture as big as the
//! window that the runs are drawn into. shader.wgsl lays it over the picture. Which runs are drawn is
//! redraw.rs' to say.

use std::{ops::Range, sync::Arc};

use cv_core::{
    ScreenRect,
    screen_text::{GlyphMask, PlacedRun, TextScene},
};

use crate::magnifier::LayerView;

const SHADER: &str = include_str!("text_layer.wgsl");

/// The longest side of the atlas (ADR 0062), if the device allows it.
const ATLAS_SIDE_MAX: u32 = 8192;
/// The shortest one tried.
const ATLAS_SIDE_MIN: u32 = 512;
/// Empty texels around each mask, so that sampling next to one reads nothing of its neighbour.
const GAP: u32 = 1;

pub(crate) const LAYER_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

/// Made for the first scene and kept, as compiling it takes a moment; what is big is freed when no
/// text is to be redrawn.
pub(crate) struct TextLayer {
    pipeline:    wgpu::RenderPipeline,
    bgl:         wgpu::BindGroupLayout,
    uniform_buf: wgpu::Buffer,
    scene:       Option<SceneGpu>,
    layer:       Option<wgpu::Texture>,
}

/// A scene on the GPU.
struct SceneGpu {
    /// The view's uniforms, the atlas and the sampler.
    bind_group: wgpu::BindGroup,
    /// Every run's background, then every run's letters and underline.
    quads:      wgpu::Buffer,
    /// The quads of each run's letters; `None` for a run whose masks did not fit.
    letters:    Vec<Option<Range<u32>>>,
}

impl TextLayer {
    pub fn new(device: &wgpu::Device) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label:  Some("text-layer"),
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });
        let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label:   Some("text-layer-bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding:    0,
                    visibility: wgpu::ShaderStages::VERTEX,
                    ty: wgpu::BindingType::Buffer {
                        ty:                 wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size:   wgpu::BufferSize::new(16),
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding:    1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type:    wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled:   false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding:    2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty:         wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count:      None,
                },
            ],
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label:              Some("text-layer-pl"),
            bind_group_layouts: &[Some(&bgl)],
            immediate_size:     0,
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label:  Some("text-layer"),
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module:              &shader,
                entry_point:         Some("vs"),
                buffers:             &[Some(wgpu::VertexBufferLayout {
                    array_stride: Quad::SIZE as u64,
                    step_mode:    wgpu::VertexStepMode::Instance,
                    attributes:   &wgpu::vertex_attr_array![0 => Float32x4, 1 => Float32x4, 2 => Unorm8x4],
                })],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module:      &shader,
                entry_point: Some("fs"),
                targets: &[Some(wgpu::ColorTargetState {
                    format:     LAYER_FORMAT,
                    blend:      Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleStrip,
                ..Default::default()
            },
            depth_stencil:  None,
            multisample:    wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache:          None,
        });
        let uniform_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label:              Some("text-layer-view"),
            size:               16,
            usage:              wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        Self { pipeline, bgl, uniform_buf, scene: None, layer: None }
    }

    /// Puts a scene's masks in a new atlas, in place of the last scene's.
    pub fn upload(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, sampler: &wgpu::Sampler, scene: &TextScene) {
        // The old atlas first, so that there are never two.
        self.scene = None;
        let packed = pack(&scene.masks, ATLAS_SIDE_MAX.min(device.limits().max_texture_dimension_2d));
        let (quads, letters) = quads(scene, &packed);
        let atlas = device.create_texture(&wgpu::TextureDescriptor {
            label:           Some("text-atlas"),
            size:            wgpu::Extent3d { width: packed.width, height: packed.height, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count:    1,
            dimension:       wgpu::TextureDimension::D2,
            format:          wgpu::TextureFormat::R8Unorm,
            usage:           wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats:    &[],
        });
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture:   &atlas,
                mip_level: 0,
                origin:    wgpu::Origin3d::ZERO,
                aspect:    wgpu::TextureAspect::All,
            },
            &packed.texels(&scene.masks),
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(packed.width), rows_per_image: None },
            atlas.size(),
        );
        let bytes: Vec<u8> = quads.iter().flat_map(Quad::bytes).collect();
        let quads = device.create_buffer(&wgpu::BufferDescriptor {
            label:              Some("text-quads"),
            // One at least: a buffer of no size can't be used.
            size:               bytes.len().max(Quad::SIZE) as u64,
            usage:              wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        queue.write_buffer(&quads, 0, &bytes);
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label:   Some("text-layer-bg"),
            layout:  &self.bgl,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: self.uniform_buf.as_entire_binding() },
                wgpu::BindGroupEntry {
                    binding:  1,
                    resource: wgpu::BindingResource::TextureView(&atlas.create_view(&Default::default())),
                },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(sampler) },
            ],
        });
        self.scene = Some(SceneGpu { bind_group, quads, letters });
    }

    /// Makes the layer as big as the window. The view of a new one, `None` when it is that big.
    pub fn resize(&mut self, device: &wgpu::Device, (width, height): (u32, u32)) -> Option<wgpu::TextureView> {
        let (width, height) = (width.max(1), height.max(1));
        if self.layer.as_ref().is_some_and(|l| (l.width(), l.height()) == (width, height)) {
            return None;
        }
        self.layer = None;
        let layer = make_layer(device, width, height);
        let view = layer.create_view(&Default::default());
        self.layer = Some(layer);
        Some(view)
    }

    /// Draws the uploaded scene's runs that `view` shows into the layer; everything else in it is
    /// empty. Call `resize` first.
    pub fn encode(&self, queue: &wgpu::Queue, enc: &mut wgpu::CommandEncoder, view: &LayerView) {
        let (Some(scene), Some(layer)) = (&self.scene, &self.layer) else { return };
        let mut uniforms = [0; 16];
        for (to, value) in uniforms.as_chunks_mut::<4>().0.iter_mut().zip(view.view) {
            *to = value.to_ne_bytes();
        }
        queue.write_buffer(&self.uniform_buf, 0, &uniforms);

        let target = layer.create_view(&Default::default());
        let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("text-layer-pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view:           &target,
                depth_slice:    None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load:  wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes:         None,
            occlusion_query_set:      None,
            multiview_mask:           None,
        });
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &scene.bind_group, &[]);
        pass.set_vertex_buffer(0, scene.quads.slice(..));
        for quads in shown_quads(&scene.letters, &view.shown) {
            pass.draw(0..4, quads);
        }
    }

    /// Frees the atlas and the layer.
    pub fn free(&mut self) {
        self.scene = None;
        self.layer = None;
    }
}

/// A texture for the layer. One of a single pixel stands in for it while there is none.
pub(crate) fn make_layer(device: &wgpu::Device, width: u32, height: u32) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label:           Some("text-layer"),
        size:            wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count:    1,
        dimension:       wgpu::TextureDimension::D2,
        format:          LAYER_FORMAT,
        usage:           wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats:    &[],
    })
}

// ── The atlas ────────────────────────────────────────────────────────────────

/// Where each mask lies in the atlas.
struct Packed {
    width:  u32,
    height: u32,
    /// `None` for one that did not fit.
    at:     Vec<Option<(u32, u32)>>,
}

/// Lays the masks out in rows, the tallest first, in the narrowest atlas that holds them all. If not
/// even the largest does, what does not fit is left out.
fn pack(masks: &[Arc<GlyphMask>], side_max: u32) -> Packed {
    let mut order: Vec<usize> = (0..masks.len()).collect();
    order.sort_by_key(|i| std::cmp::Reverse(masks[*i].height));
    let mut side = ATLAS_SIDE_MIN.min(side_max);
    loop {
        let mut at = vec![None; masks.len()];
        let (mut x, mut top, mut bottom) = (GAP, GAP, GAP);
        for i in &order {
            let GlyphMask { width, height, .. } = &*masks[*i];
            if x + width + GAP > side && x > GAP {
                (x, top) = (GAP, bottom);
            }
            if x + width + GAP <= side && top + height + GAP <= side {
                at[*i] = Some((x, top));
                x += width + GAP;
                bottom = bottom.max(top + height + GAP);
            }
        }
        if side == side_max || at.iter().all(Option::is_some) {
            return Packed { width: side, height: bottom, at };
        }
        side = (side * 2).min(side_max);
    }
}

impl Packed {
    /// The atlas' contents, row by row.
    fn texels(&self, masks: &[Arc<GlyphMask>]) -> Vec<u8> {
        let mut texels = vec![0; self.width as usize * self.height as usize];
        for (mask, at) in masks.iter().zip(&self.at) {
            let Some((left, top)) = *at else { continue };
            for (y, row) in mask.data.chunks_exact(mask.width.max(1) as usize).enumerate() {
                let from = (top as usize + y) * self.width as usize + left as usize;
                texels[from..from + row.len()].copy_from_slice(row);
            }
        }
        texels
    }
}

// ── The quads ────────────────────────────────────────────────────────────────

/// What text_layer.wgsl calls a `Quad`.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Quad {
    rect:   [f32; 4],
    uv:     [f32; 4],
    colour: [u8; 3],
    plain:  bool,
}

impl Quad {
    const SIZE: usize = 36;

    fn plain(rect: &ScreenRect, colour: [u8; 3]) -> Self {
        Self { rect: edges(rect), uv: [0.0; 4], colour, plain: true }
    }

    fn bytes(&self) -> [u8; Self::SIZE] {
        let mut bytes = [0; Self::SIZE];
        for (to, value) in bytes.as_chunks_mut::<4>().0.iter_mut().zip(self.rect.iter().chain(&self.uv)) {
            *to = value.to_ne_bytes();
        }
        let [r, g, b] = self.colour;
        bytes[32..].copy_from_slice(&[r, g, b, if self.plain { 255 } else { 0 }]);
        bytes
    }
}

/// Left, top, right, bottom.
fn edges(rect: &ScreenRect) -> [f32; 4] {
    let (left, top) = (rect.left as f32, rect.top as f32);
    [left, top, left + rect.width as f32, top + rect.height as f32]
}

/// Every run's background, then the letters and underline of each: a letter that reaches into the row
/// next to it is not covered by that row's background. With them, the letters' part for each run.
fn quads(scene: &TextScene, packed: &Packed) -> (Vec<Quad>, Vec<Option<Range<u32>>>) {
    let mut quads: Vec<Quad> = scene.runs.iter().map(|run| Quad::plain(&run.rect, run.background)).collect();
    let mut letters = Vec::with_capacity(scene.runs.len());
    for run in &scene.runs {
        let from = quads.len();
        let all_fit = run.glyphs.iter().all(|g| packed.at.get(g.mask).is_some_and(Option::is_some));
        if !all_fit {
            letters.push(None);
            continue;
        }
        quads.extend(run.glyphs.iter().filter_map(|g| {
            let mask = &scene.masks[g.mask];
            glyph(run, (g.x, g.y), (mask.width, mask.height), packed.at[g.mask]?, scene.scale, packed)
        }));
        quads.extend(run.underline.and_then(|line| line.intersection(&run.rect)).map(|line| Quad::plain(&line, run.colour)));
        letters.push(Some(from as u32..quads.len() as u32));
    }
    (quads, letters)
}

/// A glyph inside its run's rectangle, which is all that was checked: what sticks out is still in the
/// picture. Half a texel more on each side, where linear sampling fades it out.
fn glyph(
    run: &PlacedRun,
    (x, y): (f32, f32),
    (width, height): (u32, u32),
    (atlas_x, atlas_y): (u32, u32),
    scale: f32,
    packed: &Packed,
) -> Option<Quad> {
    let clip = edges(&run.rect);
    let start = [clip[0] + x, clip[1] + y];
    let (sides, from, all) = ([width, height], [atlas_x, atlas_y], [packed.width, packed.height]);
    let mut quad = Quad { rect: [0.0; 4], uv: [0.0; 4], colour: run.colour, plain: false };
    for axis in 0..2 {
        let low = (start[axis] - 0.5 / scale).max(clip[axis]);
        let high = (start[axis] + (sides[axis] as f32 + 0.5) / scale).min(clip[axis + 2]);
        if low >= high {
            return None;
        }
        let texel = |at: f32| (from[axis] as f32 + (at - start[axis]) * scale) / all[axis] as f32;
        (quad.rect[axis], quad.rect[axis + 2]) = (low, high);
        (quad.uv[axis], quad.uv[axis + 2]) = (texel(low), texel(high));
    }
    Some(quad)
}

/// The quads to draw, backgrounds first, as few draws as can be.
fn shown_quads(letters: &[Option<Range<u32>>], shown: &[bool]) -> Vec<Range<u32>> {
    let runs = || letters.iter().zip(shown).enumerate().filter(|(_, (_, shown))| **shown);
    let backgrounds = runs().filter_map(|(i, (letters, _))| letters.is_some().then_some(i as u32..i as u32 + 1));
    let letters = runs().filter_map(|(_, (letters, _))| letters.clone());
    let mut draws: Vec<Range<u32>> = Vec::new();
    for quads in backgrounds.chain(letters).filter(|q| !q.is_empty()) {
        match draws.last_mut() {
            Some(last) if last.end == quads.start => last.end = quads.end,
            _ => draws.push(quads),
        }
    }
    draws
}

#[cfg(test)]
mod tests {
    use cv_core::{Frame, screen_text::PlacedGlyph};
    use wgpu::naga;

    use super::*;

    #[test]
    fn shader_parses_and_validates() {
        let module = naga::front::wgsl::parse_str(SHADER).unwrap_or_else(|e| panic!("{}", e.emit_to_string(SHADER)));
        naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::empty())
            .validate(&module)
            .unwrap_or_else(|e| panic!("{}", e.emit_to_string(SHADER)));
    }

    /// A mask with `value` in every pixel.
    fn mask(width: u32, height: u32, value: u8) -> Arc<GlyphMask> {
        Arc::new(GlyphMask { width, height, data: vec![value; (width * height) as usize] })
    }

    fn run(left: i32, glyphs: Vec<PlacedGlyph>) -> PlacedRun {
        PlacedRun {
            rect: ScreenRect { left, top: 0, width: 10, height: 4 },
            background: [1; 3],
            colour: [2; 3],
            glyphs,
            underline: None,
        }
    }

    fn scene(runs: Vec<PlacedRun>, masks: Vec<Arc<GlyphMask>>) -> TextScene {
        let frame = Arc::new(Frame { width: 1, height: 1, data: vec![0; 4], output: 0 });
        TextScene { id: 1, epoch: 1, output: 0, scale: 10.0, runs, masks, frame }
    }

    #[test]
    fn masks_lie_side_by_side_with_a_gap() {
        let masks: Vec<_> = (0..40).map(|i| mask(60 + i % 7, 100 + i % 11, i as u8 + 1)).collect();
        let packed = pack(&masks, 8192);
        // 40 of about 64x106 do not fit in 512x512.
        assert_eq!(packed.width, 1024);
        assert!(packed.height <= 1024);
        let texels = packed.texels(&masks);
        assert_eq!(texels.len(), (packed.width * packed.height) as usize);
        for (i, (m, at)) in masks.iter().zip(&packed.at).enumerate() {
            let (left, top) = at.unwrap();
            // The mask itself, and nothing but empty texels right around it.
            for y in top - 1..=top + m.height {
                for x in left - 1..=left + m.width {
                    let inside = (left..left + m.width).contains(&x) && (top..top + m.height).contains(&y);
                    let want = if inside { i as u8 + 1 } else { 0 };
                    assert_eq!(texels[(y * packed.width + x) as usize], want, "mask {i} at ({x}, {y})");
                }
            }
        }
    }

    #[test]
    fn the_atlas_is_no_larger_than_allowed_and_drops_what_does_not_fit() {
        let masks = [mask(300, 300, 1), mask(300, 300, 1), mask(1100, 10, 1), mask(20, 20, 1)];
        let packed = pack(&masks, 1000);
        assert_eq!((packed.width, packed.at[2]), (1000, None));
        assert!([0, 1, 3].iter().all(|i| packed.at[*i].is_some()));
        let packed = pack(&masks[..2], 512);
        assert_eq!(packed.at.iter().flatten().count(), 1);
        assert!(packed.height <= 512);
        // No masks at all: still a texture that can be made.
        let packed = pack(&[], 8192);
        assert!(packed.width > 0 && packed.height > 0);
    }

    #[test]
    fn a_run_whose_glyphs_do_not_all_fit_is_dropped() {
        let glyph = |mask| PlacedGlyph { mask, x: 1.0, y: 1.0 };
        let runs = vec![run(0, vec![glyph(0), glyph(1)]), run(20, vec![glyph(0)])];
        let scene = scene(runs, vec![mask(10, 10, 1), mask(600, 10, 1)]);
        let packed = pack(&scene.masks, 512);
        let (quads, letters) = quads(&scene, &packed);
        assert_eq!(letters, [None, Some(2..3)]);
        assert_eq!(quads.len(), 3);
        // Its background is not drawn either.
        assert_eq!(shown_quads(&letters, &[true, true]), vec![1..3]);
    }

    #[test]
    fn a_glyph_is_cut_off_at_its_runs_rectangle() {
        // 20x20 output pixels are 2x2 screen pixels: half of it hangs out at the left.
        let runs = vec![run(100, vec![PlacedGlyph { mask: 0, x: -1.0, y: 1.0 }, PlacedGlyph { mask: 0, x: 11.0, y: 0.0 }])];
        let scene = scene(runs, vec![mask(20, 20, 255)]);
        let packed = pack(&scene.masks, 8192);
        let (quads, letters) = quads(&scene, &packed);
        // The second lies outside altogether.
        assert_eq!(letters, [Some(1..2)]);
        let quad = quads[1];
        let near = |a: [f32; 4], b: [f32; 4]| a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-3);
        assert!(near(quad.rect, [100.0, 0.95, 101.05, 3.05]), "{quad:?}");
        let (width, height) = (packed.width as f32, packed.height as f32);
        let texels = [quad.uv[0] * width, quad.uv[1] * height, quad.uv[2] * width, quad.uv[3] * height];
        assert!(near(texels, [11.0, 0.5, 21.5, 21.5]), "{texels:?}");
    }

    #[test]
    fn only_the_shown_runs_are_drawn_backgrounds_first() {
        let letters = [Some(4..7), Some(7..9), Some(9..9), Some(9..12)];
        assert_eq!(shown_quads(&letters, &[true; 4]), vec![0..12]);
        assert_eq!(shown_quads(&letters, &[true, false, true, true]), [0..1, 2..7, 9..12]);
        assert_eq!(shown_quads(&letters, &[false; 4]), []);
    }
}
